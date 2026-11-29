//! Ícone na área de notificação. Clique: configurações; botão direito: menu
//! rápido. Roda na thread principal (janela oculta + loop de mensagens).

use crate::i18n::tr;
use crate::menu::{self, Entry, Header};
use crate::render::{Canvas, RectF};
use crate::settings;
use crate::shared::MediaCmd;
use crate::shared::Shared;
use crate::system;
use std::ffi::c_void;
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

pub const WM_APP_TRAY: u32 = WM_APP + 1;
pub const WM_APP_MEDIA: u32 = WM_APP + 2;

static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
/// Os ícones (`HICON`), da thread principal; nulos depois de destruídos.
static ICON_SMALL: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ICON_LARGE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
/// Os ícones acima são nossos (recebem `DestroyIcon`)? O de reserva do
/// sistema (`LoadIconW(IDI_APPLICATION)`) é compartilhado e não pode.
static ICON_SMALL_OWNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static ICON_LARGE_OWNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

const ID_SETTINGS: usize = 100;
const ID_MEDIA: usize = 101;
const ID_CONTROLS: usize = 102;
const ID_VIZ: usize = 103;
const ID_POPUP: usize = 104;
const ID_CAPS: usize = 105;
const ID_AUTOSTART: usize = 106;
/// Sobreposição de letra: mostrar e travar/destravar.
const ID_LYRICS: usize = 107;
const ID_LYRICS_LOCK: usize = 108;
const ID_RESTART: usize = 198;
const ID_EXIT: usize = 199;

/// "Reiniciar o Taskbeat": ao sair, o `main` abre uma cópia nova.
pub static RESTART: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn icon(slot: &AtomicPtr<c_void>) -> HICON {
    HICON(slot.load(Ordering::Relaxed))
}

/// Solta o ícone, se for nosso. Primeiro sai da variável: quem o ler depois
/// acha nulo, e não um ícone destruído.
fn destroy_icon(slot: &AtomicPtr<c_void>, owned: &std::sync::atomic::AtomicBool) {
    let h = HICON(slot.swap(std::ptr::null_mut(), Ordering::Relaxed));
    // "Do not use this function to destroy a shared icon" (DestroyIcon).
    if owned.swap(false, Ordering::Relaxed) && !h.is_invalid() {
        // SAFETY: `owned` só é `true` para um ícone do `load_icon` sem `LR_SHARED`, e as
        // duas trocas acima tiraram o handle e a marca: ninguém o destrói outra vez.
        unsafe {
            let _ = DestroyIcon(h);
        }
    }
}

fn shared() -> &'static Arc<Shared> {
    SHARED.get().expect("estado compartilhado")
}

pub fn run(shared_state: Arc<Shared>) -> windows::core::Result<()> {
    let _ = SHARED.set(shared_state);
    // SAFETY: tudo roda na thread principal, dona da janela e do laço de mensagens.
    // `wc` (com o `cbSize` do tipo), `msg` e os textos de `w!` vivem além das
    // chamadas que os leem; o `hinst` do `load_icon` é o módulo deste exe. No
    // `remove_icon` a janela já caiu: o shell só recusa.
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("TaskbeatTray");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::Relaxed);
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, class, w!("Taskbeat"), WS_POPUP, 0, 0, 0, 0, None, None, Some(hinst), None)?;
        shared().tray_hwnd.store(hwnd.0 as isize, Ordering::Relaxed);
        let dpi = GetDpiForSystem().max(96);
        let (small, owned) = load_icon(hinst, GetSystemMetricsForDpi(SM_CXSMICON, dpi));
        ICON_SMALL.store(small.0, Ordering::Relaxed);
        ICON_SMALL_OWNED.store(owned, Ordering::Relaxed);
        let (large, owned) = load_icon(hinst, GetSystemMetricsForDpi(SM_CXICON, dpi));
        ICON_LARGE.store(large.0, Ordering::Relaxed);
        ICON_LARGE_OWNED.store(owned, Ordering::Relaxed);
        add_icon(hwnd);
        // Primeira abertura pelo instalador: mostra as configurações para a pessoa
        // saber que o app está rodando (o widget só aparece com música tocando).
        if std::env::args().any(|a| a == "--settings") {
            settings::open(shared().clone(), icon(&ICON_LARGE));
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        remove_icon(hwnd);
        destroy_icon(&ICON_SMALL, &ICON_SMALL_OWNED);
        destroy_icon(&ICON_LARGE, &ICON_LARGE_OWNED);
    }
    Ok(())
}

/// Ícone embutido no .exe (recurso 1) no tamanho exato; sem ele, desenha o
/// logo. `true`: o ícone é nosso (sem `LR_SHARED`) e recebe `DestroyIcon`.
///
/// # Safety
/// `hinst` é o módulo deste exe e `size` não é negativo (vai para o `draw_icon`).
unsafe fn load_icon(hinst: HINSTANCE, size: i32) -> (HICON, bool) {
    // SAFETY: o `resource_id(1)` é um número no lugar do ponteiro (`MAKEINTRESOURCE`),
    // que o `LoadImageW` procura no `hinst` do contrato; com `IMAGE_ICON`, o handle
    // devolvido é um `HICON`. O `size` do `draw_icon` é o do contrato.
    unsafe {
        match LoadImageW(Some(hinst), crate::win::resource_id(1), IMAGE_ICON, size, size, LR_DEFAULTCOLOR) {
            Ok(h) if !h.is_invalid() => (HICON(h.0), true),
            _ => match draw_icon(size) {
                Some(icon) => (icon, true),
                // Compartilhado: nunca recebe DestroyIcon.
                None => (LoadIconW(None, IDI_APPLICATION).unwrap_or_default(), false),
            },
        }
    }
}

/// # Safety
/// `size` não é negativo: o DIB e a fatia dos pixels saem dele.
unsafe fn draw_icon(size: i32) -> Option<HICON> {
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    // SAFETY: `bmi` e `bits` são locais e só são usados durante a chamada; o
    // bitmap é novo e este `Owned` é o único dono dele.
    let color = unsafe { windows::core::Owned::new(CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?) };
    if bits.is_null() {
        return None;
    }
    // SAFETY: o DIB criado acima tem `size`×`size` pixels de 32 bits, zerados e
    // alinhados, e `bits` vale enquanto `color` vive (até o fim da função). Ele
    // não está em nenhum DC: só esta fatia escreve nele.
    let px = unsafe { std::slice::from_raw_parts_mut(bits as *mut u32, (size * size) as usize) };
    let mut cv = Canvas::new(size as usize, size as usize, px);
    cv.clear();
    settings::draw_logo(&mut cv, RectF::new(0.0, 0.0, size as f32, size as f32));
    // O CreateIconIndirect copia os dois bitmaps: os nossos caem na saída.
    // SAFETY: sem bits iniciais, o `CreateBitmap` não lê memória nossa; a máscara é
    // nova e só deste `Owned` (uma nula não é solta).
    let mask = unsafe { windows::core::Owned::new(CreateBitmap(size, size, 1, 1, None)) };
    let info = ICONINFO { fIcon: TRUE, xHotspot: 0, yHotspot: 0, hbmMask: *mask, hbmColor: *color };
    // SAFETY: `info` e os dois bitmaps dele vivem até o fim da função; uma máscara
    // nula só faz a chamada falhar.
    unsafe { CreateIconIndirect(&info) }.ok().filter(|i| !i.is_invalid())
}

fn fill_wide(dst: &mut [u16], s: &str) {
    let mut n = 0;
    for (d, c) in dst.iter_mut().zip(s.encode_utf16()) {
        *d = c;
        n += 1;
    }
    let n = n.min(dst.len() - 1);
    dst[n] = 0;
}

fn tooltip() -> String {
    let m = shared().media.lock().unwrap().clone();
    let mut s = String::from("Taskbeat");
    if !m.title.is_empty() {
        let state = if m.playing { "▶" } else { "❚❚" };
        let who = if m.artist.is_empty() { m.title.clone() } else { format!("{} – {}", m.artist, m.title) };
        s.push_str(&format!("\n{state} {who}"));
        if !m.app.is_empty() {
            s.push_str(&format!("\n{}", m.app));
        }
    }
    // szTip tem 128 posições: corta com reticências se precisar.
    if s.encode_utf16().count() > 127 {
        let mut out = String::new();
        for ch in s.chars() {
            if out.encode_utf16().count() + ch.len_utf16() > 125 {
                break;
            }
            out.push(ch);
        }
        out.push('…');
        s = out;
    }
    s
}

fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_APP_TRAY,
        hIcon: icon(&ICON_SMALL),
        ..Default::default()
    };
    fill_wide(&mut nid.szTip, &tooltip());
    nid
}

fn add_icon(hwnd: HWND) {
    let nid = icon_data(hwnd);
    // SAFETY: `nid` é local, com o `cbSize` do tipo e o `szTip` terminado em zero
    // (`fill_wide`); o shell o copia antes de voltar.
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

fn update_icon(hwnd: HWND) {
    let nid = icon_data(hwnd);
    // SAFETY: `nid` vive até a chamada voltar. Vem do `wndproc`, com o ícone dele vivo:
    // o `run` só destrói os ícones depois do laço de mensagens.
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

fn remove_icon(hwnd: HWND) {
    let nid = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, ..Default::default() };
    // SAFETY: `nid` é local; o shell só usa a janela e o `uID` para achar o ícone, e
    // uma janela já destruída (fim do `run`) é erro dele, não memória inválida.
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

/// Itens do menu da bandeja (refeitos a cada clique em um interruptor).
fn menu_entries() -> Vec<Entry> {
    let cfg = shared().config();
    let media = shared().media.lock().unwrap().clone();
    let mut v = Vec::new();
    if !media.title.is_empty() {
        let subtitle = if media.artist.is_empty() { media.app.clone() } else { media.artist.clone() };
        v.push(Entry::Header(Header {
            art: media.art.clone(),
            title: media.title.clone(),
            subtitle,
            playing: media.playing,
            can_prev: media.can_prev,
            can_next: media.can_next,
            can_toggle: media.can_toggle,
        }));
        v.push(Entry::Separator);
    }
    v.push(Entry::action(ID_SETTINGS as u32, "\u{E713}", tr("Configurações…")));
    v.push(Entry::Separator);
    v.push(Entry::toggle(ID_MEDIA as u32, "\u{E8D6}", tr("Música na barra de tarefas"), cfg.show_media, true));
    // Sem a música na barra, os botões não têm onde aparecer: desligado e apagado.
    v.push(Entry::toggle(ID_CONTROLS as u32, "\u{E768}", tr("Botões de controle na barra"), cfg.show_media && cfg.taskbar_controls, cfg.show_media));
    v.push(Entry::toggle(ID_VIZ as u32, "\u{E9E9}", tr("Barras de áudio dinâmicas"), cfg.show_visualizer, true));
    v.push(Entry::toggle(ID_POPUP as u32, "\u{E893}", tr("Cartão \"A seguir\""), cfg.next_track_popup, true));
    v.push(Entry::toggle(ID_CAPS as u32, "\u{E765}", tr("Aviso de Caps Lock"), cfg.caps_lock_osd, true));
    v.push(Entry::toggle(ID_LYRICS as u32, "\u{E7F0}", tr("Letra na tela"), cfg.lyrics.show, true));
    if cfg.lyrics.show {
        let (icon, label) = if cfg.lyrics.locked { ("\u{E785}", "Destravar a letra") } else { ("\u{E72E}", "Travar a letra") };
        v.push(Entry::action(ID_LYRICS_LOCK as u32, icon, tr(label)));
    }
    v.push(Entry::Separator);
    v.push(Entry::toggle(ID_AUTOSTART as u32, "\u{E7E8}", tr("Iniciar com o Windows"), system::autostart_enabled(), true));
    v.push(Entry::Separator);
    v.push(Entry::action(ID_RESTART as u32, "\u{E72C}", tr("Reiniciar o Taskbeat")));
    v.push(Entry::action(ID_EXIT as u32, "\u{E8BB}", tr("Sair do Taskbeat")));
    v
}

fn show_menu(hwnd: HWND) {
    let mut pt = POINT::default();
    // SAFETY: a posição é escrita em `pt`, local e já iniciado.
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    // Menus da bandeja seguem o tema do sistema (o da barra de tarefas).
    let dark = !system::taskbar_is_light();
    let opts = menu::Options { dark, accent: system::app_accent(dark), min_width: 260.0, style: crate::look::Style::of(&shared().config()) };
    let mut playing_override: Option<bool> = None;
    let cmd = menu::popup(hwnd, menu_entries(), menu::Anchor::Cursor(pt), opts, &mut |id| {
        let s = shared();
        match id {
            menu::ID_PREV => s.send_media(MediaCmd::Previous),
            menu::ID_NEXT => s.send_media(MediaCmd::Next),
            menu::ID_PLAY => {
                // Mostra o novo estado na hora (o player confirma logo depois).
                let now = playing_override.unwrap_or_else(|| s.media.lock().unwrap().playing);
                playing_override = Some(!now);
                s.send_media(MediaCmd::PlayPause);
            }
            other => handle_command(hwnd, other as usize),
        }
        let mut e = menu_entries();
        if let (Some(p), Some(Entry::Header(h))) = (playing_override, e.first_mut()) {
            h.playing = p;
        }
        settings::refresh();
        Some(e)
    });
    if let Some(id) = cmd {
        handle_command(hwnd, id as usize);
    }
    settings::refresh();
}

fn handle_command(hwnd: HWND, cmd: usize) {
    let s = shared();
    match cmd {
        ID_SETTINGS => settings::open(s.clone(), icon(&ICON_LARGE)),
        ID_MEDIA => s.update_config(|c| c.show_media = !c.show_media),
        ID_CONTROLS => s.update_config(|c| c.taskbar_controls = !c.taskbar_controls),
        ID_VIZ => s.update_config(|c| c.show_visualizer = !c.show_visualizer),
        ID_POPUP => s.update_config(|c| c.next_track_popup = !c.next_track_popup),
        ID_CAPS => s.update_config(|c| c.caps_lock_osd = !c.caps_lock_osd),
        ID_AUTOSTART => system::set_autostart(!system::autostart_enabled()),
        ID_LYRICS => s.update_config(|c| c.lyrics.show = !c.lyrics.show),
        ID_LYRICS_LOCK => s.update_config(|c| c.lyrics.locked = !c.lyrics.locked),
        ID_RESTART | ID_EXIT => {
            if cmd == ID_RESTART {
                RESTART.store(true, Ordering::Relaxed);
            }
            settings::close();
            s.running.store(false, Ordering::Relaxed);
            // SAFETY: chega aqui pelo `wndproc` ou pelo menu dele, na thread principal, que
            // criou `hwnd` (o `DestroyWindow` exige a dona); já destruída, só falha.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
        _ => {}
    }
}

/// # Safety
/// Só o Windows a chama, como procedimento da janela criada no `run`.
unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let tc = TASKBAR_CREATED.load(Ordering::Relaxed);
    match msg {
        WM_APP_TRAY => {
            let ev = (lp.0 & 0xffff) as u32;
            if ev == WM_LBUTTONUP {
                settings::open(shared().clone(), icon(&ICON_LARGE));
            } else if ev == WM_RBUTTONUP || ev == WM_CONTEXTMENU {
                show_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_APP_MEDIA => {
            update_icon(hwnd);
            settings::media_changed();
            LRESULT(0)
        }
        // Comandos vindos de fora (ex.: o instalador pede para fechar com ID_EXIT).
        WM_COMMAND => {
            handle_command(hwnd, wp.0 & 0xffff);
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: sem ponteiros; o `WM_QUIT` vai para a fila desta thread, a do laço do
            // `run` (o procedimento roda na thread que criou a janela).
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // Explorer reiniciou: recoloca o ícone.
        m if m == tc && tc != 0 => {
            crate::taskbar::forget_taskbar();
            add_icon(hwnd);
            LRESULT(0)
        }
        // SAFETY: repassa sem mudança os quatro valores que o Windows entregou a este
        // procedimento; nenhum `lParam` é lido como ponteiro aqui.
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}
