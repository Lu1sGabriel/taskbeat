//! Janelas sobre a barra de tarefas:
//! - widget compacto (capa + título/artista; botões opcionais),
//! - card expandido ao clicar (todos os controles, progresso e volume),
//! - cartão "A seguir" (só quando o player troca de faixa sozinho),
//! - aviso animado de Caps Lock / Num Lock (opcional).
//!
//! O desenho fica em `ui.rs`; aqui ficam estado, entrada, animação e janelas.
//! Janelas "layered" com alfa por pixel (UpdateLayeredWindow), topmost. O
//! widget não rouba foco; o card recebe foco para saber quando o usuário
//! clicou fora (WM_ACTIVATE). Thread própria com timer de alta resolução.

use crate::anim::{self, Ctx, Pose, Stage, Which};
use crate::audio::log;
use crate::clock;
use crate::config::{Config, OsdAnim, OsdPosition};
use crate::dsp::{Analyzer, FFT_SIZE};
use crate::i18n::tr;
use crate::render::{self, Canvas, Colors, Image, RectF};
use crate::shared::{Launcher, MediaCmd, MediaInfo, MixCmd, Shared, WebCmd};
use crate::system;
use crate::taskbar::{self, Placement};
use crate::text::TextRenderer;
use crate::ui::{self, CLayout, Hit, Interact, Playback, WLayout};
use crate::volume::Volume;
use crate::vsync::{Pacer, Target};
use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::COINIT_MULTITHREADED;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_CAPITAL, VK_ESCAPE, VK_NUMLOCK,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const WM_MOUSELEAVE: u32 = 0x02A3;
const ACTIVE_PERIOD_MS: i32 = 16;
const ANIM_PERIOD_MS: i32 = 33;
/// Com o ritmo do monitor ligado, o timer só serve de reserva (e para a
/// checagem periódica da posição da barra).
const FALLBACK_PERIOD_MS: i32 = 200;
/// Repouso: nada animando; só acompanha posição da barra e mudanças (4 fps).
const IDLE_PERIOD_MS: i32 = 250;
const SILENCE_HIDE_AFTER: Duration = Duration::from_millis(2500);

// ---------------------------------------------------------------- entrada

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Win {
    Widget,
    Flyout,
}

#[derive(Clone, Copy, Debug)]
enum Ev {
    /// (x, y) na janela e x na tela, na hora da mensagem.
    Move(f32, f32, i32),
    Leave,
    Down(f32, f32, i32),
    Up(f32, f32, i32),
    Wheel(i16),
    /// O card perdeu o foco; a janela que ganhou (0 se o Windows não disse).
    Deactivate(isize),
    Escape,
    /// Outra janela tomou a captura do mouse no meio de um arrasto (Alt+Tab,
    /// um aviso do sistema): sem o "soltar", o arrasto ficaria preso.
    CaptureLost,
}

impl Ev {
    /// O mesmo evento com o y `dy` mais para baixo.
    fn shifted(self, dy: f32) -> Ev {
        match self {
            Ev::Move(x, y, sx) => Ev::Move(x, y + dy, sx),
            Ev::Down(x, y, sx) => Ev::Down(x, y + dy, sx),
            Ev::Up(x, y, sx) => Ev::Up(x, y + dy, sx),
            e => e,
        }
    }
}

thread_local! {
    static EVENTS: RefCell<Vec<(Win, Ev)>> = const { RefCell::new(Vec::new()) };
    static TRACKING: Cell<[bool; 2]> = const { Cell::new([false, false]) };
    /// Teclas de bloqueio pressionadas (código virtual), vindas do hook.
    static LOCK_KEYS: RefCell<Vec<u16>> = const { RefCell::new(Vec::new()) };
    /// Estado "pressionada" para ignorar a repetição automática.
    static LOCK_DOWN: Cell<[bool; 2]> = const { Cell::new([false, false]) };
    /// O Windows avisou que tema/cor de destaque mudou (em vez de consultar sempre).
    static COLORS_DIRTY: Cell<bool> = const { Cell::new(false) };
    /// A ordem das janelas pode ter mudado (o widget mudou de posição na pilha
    /// ou outra janela ficou ativa): confere no próximo quadro se a barra de
    /// tarefas subiu por cima do widget.
    static Z_DIRTY: Cell<bool> = const { Cell::new(false) };
}

/// De quanto em quanto tempo conferir a ordem mesmo sem aviso (segurança).
const Z_CHECK: Duration = Duration::from_secs(2);

/// Outra janela veio para a frente (o menu Iniciar, a Pesquisa, o painel de
/// notificações, um clique na barra): a barra pode ter subido.
///
/// # Safety
/// Só o Windows a chama, pelo `SetWinEventHook` de `run` (fora de contexto: na
/// própria thread do overlay, dentro do laço de mensagens). Nenhum argumento é usado.
unsafe extern "system" fn foreground_changed(_h: HWINEVENTHOOK, _ev: u32, _hwnd: HWND, _obj: i32, _child: i32, _thread: u32, _time: u32) {
    Z_DIRTY.with(|z| z.set(true));
}

fn push(win: Win, ev: Ev) {
    EVENTS.with(|e| e.borrow_mut().push((win, ev)));
}

/// x do mouse na tela quando a mensagem atual foi gerada.
fn screen_x() -> i32 {
    // SAFETY: sem argumentos; devolve por valor a posição guardada na fila
    // desta thread (0 se nunca chegou mensagem).
    (unsafe { GetMessagePos() } & 0xffff) as u16 as i16 as i32
}

fn xy(lp: LPARAM) -> (f32, f32) {
    ((lp.0 & 0xffff) as i16 as f32, ((lp.0 >> 16) & 0xffff) as i16 as f32)
}

/// # Safety
/// `hwnd`, `msg`, `wp` e `lp` são os que o Windows passou ao procedimento da
/// janela `win`, na thread do overlay (chamada só por `widget_proc` e `flyout_proc`).
unsafe fn mouse(win: Win, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let idx = win as usize;
    match msg {
        WM_MOUSEMOVE => {
            let mut t = TRACKING.with(|t| t.get());
            if !t[idx] {
                let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                // SAFETY: `tme` é local, com o `cbSize` do próprio tipo, e o Windows
                // só mexe nele durante a chamada. `hwnd` vem da mensagem em curso.
                let _ = unsafe { TrackMouseEvent(&mut tme) };
                t[idx] = true;
                TRACKING.with(|c| c.set(t));
            }
            let (x, y) = xy(lp);
            push(win, Ev::Move(x, y, screen_x()));
        }
        WM_MOUSELEAVE => {
            let mut t = TRACKING.with(|t| t.get());
            t[idx] = false;
            TRACKING.with(|c| c.set(t));
            push(win, Ev::Leave);
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            // SAFETY: `hwnd` é a janela da mensagem, desta thread. O WM_CAPTURECHANGED
            // que sai daqui só empilha em EVENTS, que não está emprestado agora.
            unsafe { SetCapture(hwnd) };
            let (x, y) = xy(lp);
            push(win, Ev::Down(x, y, screen_x()));
        }
        WM_LBUTTONUP => {
            // O "soltar" vai antes: soltar a captura manda WM_CAPTURECHANGED
            // na hora, e ele não pode cancelar um arrasto que terminou bem.
            let (x, y) = xy(lp);
            push(win, Ev::Up(x, y, screen_x()));
            // SAFETY: sem argumentos; solta a captura desta thread. O
            // WM_CAPTURECHANGED reentra no procedimento com EVENTS já devolvido.
            let _ = unsafe { ReleaseCapture() };
        }
        WM_CAPTURECHANGED => push(win, Ev::CaptureLost),
        WM_MOUSEWHEEL => push(win, Ev::Wheel(((wp.0 >> 16) & 0xffff) as i16)),
        _ => return None,
    }
    Some(LRESULT(0))
}

/// # Safety
/// Só o Windows a chama, como procedimento da classe `TaskbeatWidget`, na thread do overlay.
unsafe extern "system" fn widget_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    if matches!(msg, WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED | WM_SYSCOLORCHANGE) {
        COLORS_DIRTY.with(|c| c.set(true));
    }
    // O `present` (UpdateLayeredWindow) não muda a ordem, mas mudar de
    // posição pode subir a janela junto com a barra.
    // SAFETY: no WM_WINDOWPOSCHANGED o `lp` aponta para o WINDOWPOS do sistema,
    // vivo até o procedimento voltar; só `flags` é lido, por cópia.
    if msg == WM_WINDOWPOSCHANGED && lp.0 != 0 && !unsafe { (*(lp.0 as *const WINDOWPOS)).flags }.contains(SWP_NOZORDER) {
        Z_DIRTY.with(|z| z.set(true));
    }
    // SAFETY: os quatro argumentos são os que o Windows passou para esta mesma
    // chamada, como `mouse` e o DefWindowProcW pedem.
    unsafe { mouse(Win::Widget, hwnd, msg, wp, lp).unwrap_or_else(|| DefWindowProcW(hwnd, msg, wp, lp)) }
}

/// # Safety
/// Só o Windows a chama, como procedimento da classe `TaskbeatFlyout`, na thread do overlay.
unsafe extern "system" fn flyout_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ACTIVATE if (wp.0 & 0xffff) as u32 == WA_INACTIVE => push(Win::Flyout, Ev::Deactivate(lp.0)),
        WM_KEYDOWN if wp.0 == VK_ESCAPE.0 as usize => push(Win::Flyout, Ev::Escape),
        _ => {
            // SAFETY: `mouse` pede os argumentos que o Windows deu ao procedimento
            // do card, e são estes, sem mudança.
            if let Some(r) = unsafe { mouse(Win::Flyout, hwnd, msg, wp, lp) } {
                return r;
            }
        }
    }
    // SAFETY: repassa a mensagem recebida do Windows; o `lp` do WM_ACTIVATE foi
    // guardado só como número.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// # Safety
/// Só o Windows a chama, como procedimento das janelas que não recebem mouse
/// ("A seguir" e o aviso de teclas), na thread que as criou.
unsafe extern "system" fn passive_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        // SAFETY: mensagem não tratada, devolvida ao Windows com os mesmos
        // argumentos; nada daqui lê o que o `lp` aponta.
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// Hook de teclado: só olha Caps Lock e Num Lock (nada mais é lido ou guardado).
///
/// # Safety
/// Só o Windows a chama, como hook WH_KEYBOARD_LL (`update_hook`), na thread do
/// overlay, que o instalou.
unsafe extern "system" fn keyboard_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: num WH_KEYBOARD_LL com `code >= 0` o `lp` aponta para um
        // KBDLLHOOKSTRUCT do sistema, vivo até o hook voltar; `k` não sai daqui.
        let k = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
        let slot = match k.vkCode as u16 {
            v if v == VK_CAPITAL.0 => Some(0),
            v if v == VK_NUMLOCK.0 => Some(1),
            _ => None,
        };
        if let Some(i) = slot {
            let msg = wp.0 as u32;
            let mut down = LOCK_DOWN.with(|d| d.get());
            if (msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN) && !down[i] {
                down[i] = true;
                LOCK_KEYS.with(|q| q.borrow_mut().push(k.vkCode as u16));
            } else if msg == WM_KEYUP || msg == WM_SYSKEYUP {
                down[i] = false;
            }
            LOCK_DOWN.with(|d| d.set(down));
        }
    }
    // SAFETY: passa adiante os argumentos do sistema intactos; o identificador do
    // hook é ignorado desde o Windows 2000, por isso `None`.
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

/// As janelas do overlay. Um tipo fechado: o nome e o procedimento de cada uma
/// valem o processo inteiro, sem depender de quem cria.
#[derive(Clone, Copy)]
enum Class {
    Widget,
    UpNext,
    LockKeys,
    Flyout,
    #[cfg(test)]
    Test,
}

impl Class {
    fn parts(self) -> (PCWSTR, WNDPROC, WINDOW_EX_STYLE) {
        match self {
            Class::Widget => (w!("TaskbeatWidget"), Some(widget_proc), WS_EX_NOACTIVATE),
            Class::UpNext => (w!("TaskbeatUpNext"), Some(passive_proc), WS_EX_NOACTIVATE | WS_EX_TRANSPARENT),
            Class::LockKeys => (w!("TaskbeatLockKeys"), Some(passive_proc), WS_EX_NOACTIVATE | WS_EX_TRANSPARENT),
            Class::Flyout => (w!("TaskbeatFlyout"), Some(flyout_proc), WINDOW_EX_STYLE(0)),
            #[cfg(test)]
            Class::Test => (w!("TaskbeatPresentTest"), Some(passive_proc), WS_EX_NOACTIVATE),
        }
    }
}

fn create_window(kind: Class) -> windows::core::Result<HWND> {
    let (class, proc_, ex_extra) = kind.parts();
    // SAFETY: sem nome, devolve o módulo do próprio .exe, carregado até o fim do
    // processo, e não conta referência (nada a soltar).
    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None) }?.into();
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: proc_,
        hInstance: hinst,
        lpszClassName: class,
        // SAFETY: IDC_ARROW é um número, não um ponteiro lido; o cursor do sistema é
        // compartilhado e não precisa ser destruído.
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }?,
        ..Default::default()
    };
    // SAFETY: `wc` é local, com o `cbSize` do tipo, e o Windows copia tudo. `class` é
    // sempre um `w!` (estático) e `proc_` uma fn deste .exe: valem até o fim do
    // processo, como a classe. Já registrada, só devolve erro.
    unsafe { RegisterClassExW(&wc) };
    let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | ex_extra;
    // SAFETY: os textos são `w!` estáticos e não há dado de criação (`None`): as
    // mensagens que chegam antes de voltar só tocam nos `thread_local`.
    unsafe { CreateWindowExW(ex, class, w!("Taskbeat"), WS_POPUP, 0, 0, 1, 1, None, None, Some(hinst), None) }
}

pub fn spawn(shared: Arc<Shared>) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("overlay".into())
        .spawn(move || {
            // SAFETY: primeira linha da thread; o `Overlay` é do `run`, que volta antes de ela cair.
            let _com = unsafe { crate::win::guard::ComInit::new(COINIT_MULTITHREADED) };
            if let Err(e) = run(shared) {
                log::warn(&format!("overlay terminou com erro: {e}"));
            }
        })
        .expect("thread do overlay")
}

// ---------------------------------------------------------------- superfície

/// DIB 32 bpp top-down selecionado em um DC de memória.
pub(crate) struct Surface {
    pub dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    w: i32,
    h: i32,
}

impl Surface {
    /// `None` se o Windows não criar, ou com um tamanho que não é de imagem.
    pub fn new(w: i32, h: i32) -> Option<Self> {
        // Um lado negativo viraria uma DIB de baixo para cima, e a conta das
        // fatias daria um tamanho absurdo.
        if w < 1 || h < 1 || w.checked_mul(h).is_none() {
            return None;
        }
        // SAFETY: `None` pede um DC compatível com a tela; nenhum ponteiro. O DC é
        // desta thread (o `Surface` guarda ponteiros crus, então não é `Send`).
        let dc = unsafe { CreateCompatibleDC(None) };
        if dc.is_invalid() {
            return None;
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        // SAFETY: `bmi` e `bits` são locais e só usados na chamada; 32 bpp sem paleta,
        // então o cabeçalho basta. Sem seção de arquivo (`None`, 0), a memória é do GDI
        // e dura até o DeleteObject do `bmp` (no Drop).
        let Ok(bmp) = (unsafe { CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) }) else {
            // SAFETY: `dc` foi criado acima, não tem bitmap nosso selecionado e não
            // é mais usado: a função volta já.
            let _ = unsafe { DeleteDC(dc) };
            return None;
        };
        if bits.is_null() {
            // SAFETY: os dois nasceram acima, o bitmap não foi selecionado e ninguém
            // mais os tem.
            unsafe {
                let _ = DeleteObject(bmp.into());
                let _ = DeleteDC(dc);
            }
            return None;
        }
        // SAFETY: `dc` e `bmp` acabaram de nascer nesta thread e passam juntos para o
        // `Surface`, cujo Drop devolve `old` antes de apagar os dois.
        let old = unsafe { SelectObject(dc, bmp.into()) };
        Some(Self { dc, bmp, old, bits: bits as *mut u32, w, h })
    }

    pub fn ensure(slot: &mut Option<Surface>, w: i32, h: i32) {
        if slot.as_ref().map(|s| (s.w, s.h)) != Some((w, h)) {
            *slot = Surface::new(w.max(1), h.max(1));
        }
    }

    /// O DC com a DIB selecionada, para um `BitBlt`. Quem **desenha** nele chama
    /// `GdiFlush` antes do próximo `canvas` ou `pixels`.
    pub fn dc(&self) -> HDC {
        self.dc
    }

    pub fn canvas(&mut self) -> Canvas<'_> {
        // SAFETY: `bits` é a DIB de `new` (que confere os lados e o ponteiro), w x h de
        // 32 bpp sem sobra por linha, alinhada, viva até o Drop; `w` e `h` são privados
        // e não mudam. O `&mut self` deixa um acesso só, e o contrato do `dc()` é de quem
        // desenha por GDI.
        let px = unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) };
        Canvas::new(self.w as usize, self.h as usize, px)
    }

    pub fn pixels(&self) -> &[u32] {
        // SAFETY: a mesma DIB de w x h u32 do `canvas`, presa ao `&self`. Só um BitBlt
        // no `dc` a escreveria por fora, e quem o faz (`capture_backdrop`, capturas de
        // teste) chama GdiFlush antes de vir aqui.
        unsafe { std::slice::from_raw_parts(self.bits, (self.w * self.h) as usize) }
    }

    /// Desloca o conteúdo `frac` (0..1) de pixel para baixo, misturando linhas
    /// vizinhas: o cartão desliza em subpixel em vez de andar aos saltos de 1 px.
    fn shift_down(&mut self, frac: f32) {
        let k = (frac.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
        if k == 0 {
            return;
        }
        let (w, h) = (self.w as usize, self.h as usize);
        // SAFETY: w * h u32 é o tamanho da DIB criada em `new` com estes lados; com
        // `&mut self` nenhum `Canvas` nem `pixels()` está vivo, e aqui só o Rust desenha.
        let px = unsafe { std::slice::from_raw_parts_mut(self.bits, w * h) };
        for y in (1..h).rev() {
            let (top, bot) = px.split_at_mut(y * w);
            let above = &top[(y - 1) * w..];
            for (d, &a) in bot[..w].iter_mut().zip(above) {
                if *d != 0 || a != 0 {
                    *d = render::lerp_px(*d, a, k);
                }
            }
        }
        for d in &mut px[..w] {
            *d = render::scale_px(*d, 255 - k);
        }
    }

    /// Mostra na posição (x, y) com y fracionário (desliza em subpixel).
    pub(crate) fn present_at(&mut self, hwnd: HWND, x: i32, y: f32, alpha: f32) {
        let yi = y.floor();
        self.shift_down(y - yi);
        self.present(hwnd, x, yi as i32, alpha);
    }

    /// Mostra só a área `dirty` (coordenadas da janela) do que mudou: o
    /// Windows copia só ela, não a janela inteira (as barras do card, ~30x
    /// por segundo, eram ~3 a 5 MB por quadro a 2x).
    pub(crate) fn present_part(&self, hwnd: HWND, x: i32, y: i32, alpha: f32, dirty: RECT) {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (alpha.clamp(0.0, 1.0) * 255.0) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let (pos, size, src) = (POINT { x, y }, SIZE { cx: self.w, cy: self.h }, POINT { x: 0, y: 0 });
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: std::mem::size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            pptDst: &pos,
            psize: &size,
            hdcSrc: self.dc,
            pptSrc: &src,
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: &dirty,
            ..Default::default()
        };
        // SAFETY: `info` aponta para locais desta função (pos, size, src, blend, dirty),
        // vivos na chamada, que copia o quadro antes de voltar; `size` é o da DIB do
        // `dc`, que o `&self` mantém. Um `hwnd` morto devolve falso.
        let shown = unsafe { UpdateLayeredWindowIndirect(hwnd, &info).as_bool() };
        if !shown {
            // Sem a área parcial (algum caso do Windows): a janela inteira.
            self.present(hwnd, x, y, alpha);
        }
    }

    /// Como `present_at`, mas só com a parte do lado de cá da linha `edge` da
    /// tela (acima dela com `above`; abaixo, sem): o cartão passa por trás da
    /// barra. Devolve quantas linhas do topo ficaram de fora (a janela começa
    /// nelas: o mouse soma isso para achar o ponto no cartão).
    pub(crate) fn present_clipped(&mut self, hwnd: HWND, x: i32, y: f32, alpha: f32, clip: Option<(i32, bool)>) -> i32 {
        let Some((edge, above)) = clip else {
            self.present_at(hwnd, x, y, alpha);
            return 0;
        };
        let yf = y.floor();
        self.shift_down(y - yf);
        let yi = yf as i32;
        let cut = (edge - yi).clamp(0, self.h);
        let (r0, r1) = if above { (0, cut) } else { (cut, self.h) };
        if r1 <= r0 {
            // Inteiro atrás da barra: a janela fica, sem nada à mostra.
            self.present(hwnd, x, yi, 0.0);
            return 0;
        }
        self.present_rows(hwnd, x, yi + r0, alpha, r0, r1 - r0);
        r0
    }

    /// `false`: o Windows recusou (o quadro não apareceu).
    fn present(&self, hwnd: HWND, x: i32, y: i32, alpha: f32) -> bool {
        self.present_rows(hwnd, x, y, alpha, 0, self.h)
    }

    /// Mostra as linhas `row0..row0 + rows` da superfície com o topo em (x, y).
    fn present_rows(&self, hwnd: HWND, x: i32, y: i32, alpha: f32, row0: i32, rows: i32) -> bool {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (alpha.clamp(0.0, 1.0) * 255.0) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let pos = POINT { x, y };
        let size = SIZE { cx: self.w, cy: rows.clamp(1, self.h) };
        let src = POINT { x: 0, y: row0.clamp(0, self.h - 1) };
        // SAFETY: os ponteiros são de locais, lidos só na chamada; o `dc` vive com o
        // `&self` e a origem fora dele é erro, não leitura além. Janela que já não
        // existe também é só erro (o teste `present_diz_se_apareceu` confere).
        unsafe { UpdateLayeredWindow(hwnd, None, Some(&pos), Some(&size), Some(self.dc), Some(&src), COLORREF(0), Some(&blend), ULW_ALPHA).is_ok() }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: o `Surface` é o único dono de `dc` e `bmp` e cai uma vez, na thread
        // que os criou (não é `Send`). `old` volta ao DC antes, para o bitmap poder ser
        // apagado; as fatias de `bits` são presas a `self` e já acabaram.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// Fundo acrílico de uma janela: o que está atrás do cartão, já desfocado.
struct Backdrop {
    /// Retângulo do cartão na tela (x, y, w, h) e desfoque usados na captura.
    key: (i32, i32, i32, i32, i32),
    img: Option<Arc<Image>>,
}

/// Captura a tela em volta de `rect` (com folga para o desfoque) e monta o
/// fundo acrílico. Feita com a nossa janela escondida, então só pega o que está
/// atrás dela.
pub(crate) fn capture_backdrop((x, y, w, h): (i32, i32, i32, i32), blur: f32) -> Option<Image> {
    let margin = (blur * 1.2).ceil() as i32 + 2;
    // SAFETY: índices constantes de GetSystemMetrics; só devolve números.
    let (vx, vy, vw, vh) = unsafe {
        (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN))
    };
    let (x0, y0) = ((x - margin).max(vx), (y - margin).max(vy));
    let (x1, y1) = ((x + w + margin).min(vx + vw), (y + h + margin).min(vy + vh));
    if x1 - x0 < 2 || y1 - y0 < 2 {
        return None;
    }
    let surf = Surface::new(x1 - x0, y1 - y0)?;
    // SAFETY: o DC da tela é pego e solto aqui, na mesma thread, em todo caminho depois
    // de conferido. `surf` tem o tamanho copiado e é desta função; o GdiFlush termina a
    // cópia antes de `pixels()` ler os bits.
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return None;
        }
        let ok = BitBlt(surf.dc, 0, 0, x1 - x0, y1 - y0, Some(screen), x0, y0, SRCCOPY).is_ok();
        ReleaseDC(None, screen);
        let _ = GdiFlush();
        if !ok {
            return None;
        }
    }
    let rect = RectF::new((x - x0) as f32, (y - y0) as f32, w as f32, h as f32);
    Some(render::acrylic_backdrop(surf.pixels(), surf.w as usize, surf.h as usize, rect, blur))
}

/// Janela animada simples (card, "A seguir", aviso de teclas).
struct Layer {
    hwnd: HWND,
    surface: Option<Surface>,
    shown: bool,
    backdrop: Option<Backdrop>,
    /// Desde quando o cartão está num lugar diferente do fundo capturado.
    moved_at: Option<Instant>,
}

impl Layer {
    fn new(hwnd: HWND) -> Self {
        Self { hwnd, surface: None, shown: false, backdrop: None, moved_at: None }
    }

    fn hide(&mut self) {
        if self.shown {
            // SAFETY: janela criada em `run`, nesta thread. As mensagens que saem daqui
            // reentram num procedimento que só toca os `thread_local`, nunca neste `Layer`.
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.shown = false;
            self.surface = None;
            self.backdrop = None;
        }
    }

    /// Fundo acrílico para o cartão em `rect` (tela). Capturado antes de a
    /// janela aparecer. Se o cartão mudar de lugar com a janela visível (ajuste
    /// ao vivo nas configurações), espera parar de mexer e, se `may_hide`,
    /// esconde a janela por um quadro para capturar de novo.
    fn backdrop(&mut self, rect: (i32, i32, i32, i32), blur: f32, now: Instant, may_hide: bool) -> Option<Arc<Image>> {
        let key = (rect.0, rect.1, rect.2, rect.3, blur.round() as i32);
        let old = self.backdrop.as_ref().and_then(|b| b.img.clone());
        if self.backdrop.as_ref().is_some_and(|b| b.key == key) {
            self.moved_at = None;
            return old;
        }
        if self.shown {
            let since = *self.moved_at.get_or_insert(now);
            if !may_hide || now - since < Duration::from_millis(250) {
                return old;
            }
            self.hide();
            // SAFETY: sem argumentos; só espera o próximo quadro do DWM (ou devolve
            // erro sem composição).
            unsafe {
                let _ = DwmFlush();
            }
        }
        self.moved_at = None;
        let img = capture_backdrop(rect, blur).map(Arc::new);
        self.backdrop = Some(Backdrop { key, img: img.clone() });
        img
    }

    fn show(&mut self, activate: bool) {
        if !self.shown {
            // SAFETY: a janela é desta thread e só é destruída no fim de `run`. Ativar
            // chama o `flyout_proc` na hora, que só empilha em EVENTS (livre no quadro:
            // `process_input` tira a lista antes de tratar).
            unsafe {
                if activate {
                    let _ = ShowWindow(self.hwnd, SW_SHOW);
                    let _ = SetForegroundWindow(self.hwnd);
                } else {
                    let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                }
            }
            self.shown = true;
        }
    }
}

/// Valor "otimista": mostra o novo estado na hora, até o player confirmar (ou 2 s).
struct Pending<T: Copy + PartialEq> {
    v: Option<(T, Instant)>,
}

impl<T: Copy + PartialEq> Pending<T> {
    fn new() -> Self {
        Self { v: None }
    }
    fn set(&mut self, v: T) {
        self.v = Some((v, Instant::now()));
    }
    fn resolve(&mut self, actual: T) -> T {
        match self.v {
            Some((v, t)) if v != actual && t.elapsed() < Duration::from_secs(2) => v,
            _ => {
                self.v = None;
                actual
            }
        }
    }
}

// ---------------------------------------------------------------- estado

struct Overlay {
    shared: Arc<Shared>,
    hwnd: HWND,
    /// Barra de tarefas que é "dona" do widget (ver `attach_to_taskbar`).
    owner: Option<HWND>,
    timer: HANDLE,
    period: i32,
    /// Quadros no ritmo do monitor durante animações (None: só o timer).
    pacer: Option<Pacer>,
    /// Animação leve (letreiro, indicador): desenha a cada 2 quadros do monitor.
    half_rate: bool,
    pacer_skip: bool,
    last_pacer_frame: Instant,
    monitor: isize,
    surface: Option<Surface>,
    text: TextRenderer,
    analyzer: Analyzer,
    samples: Vec<f32>,
    cfg: Config,
    cfg_version: u64,
    colors: Colors,
    placement: Option<Placement>,
    panel: bool,
    viz: bool,
    volume: Volume,
    media: MediaInfo,
    seen_seq: u64,
    started: Instant,
    // card expandido
    flyout: Layer,
    flyout_open: bool,
    /// Abrindo/fechando: quanto e com qual curva (ver `anim`).
    flyout_anim: anim::Toggle,
    /// O card desenhado parado, para escalar (estilos "Estourar" e "Zoom");
    /// só existe durante a animação.
    flyout_tmp: Vec<u32>,
    /// Linhas do topo do card escondidas atrás da barra (no topo da tela)
    /// enquanto ele desliza: a janela começa nelas, o mouse soma.
    flyout_src_y: i32,
    flyout_last_hover: Instant,
    /// Superfície do card na posição final (x, y, largura, altura), quando visível.
    flyout_box: Option<(i32, i32, i32, i32)>,
    /// Aviso rápido no card ("o player não deixa", "fila embaralhada") e desde quando.
    hint: Option<(Instant, &'static str)>,
    /// Último estado registrado de visibilidade (barra visível, painel, música).
    vis_log: Option<(Option<bool>, bool, bool)>,
    // "A seguir"
    popup: Layer,
    popup_start: Option<Instant>,
    /// Troca automática detectada; esperando a capa nova chegar (no máximo ~1,5 s).
    popup_wait: Option<Instant>,
    /// Posição final (x, y), sentido da entrada e a borda por trás da qual ele
    /// desliza (barra ou card aberto), fixados quando o cartão aparece.
    popup_pos: Option<(i32, i32, i32, i32)>,
    /// Como `flyout_tmp`, para o "A seguir".
    popup_tmp: Vec<u32>,
    // Caps/Num Lock
    osd: Layer,
    osd_start: Option<Instant>,
    /// (nome da tecla, é Num Lock, ligada)
    osd_key: (&'static str, bool, bool),
    /// Buffer reaproveitado para a animação de zoom do aviso.
    osd_tmp: Vec<u32>,
    lock_state: [bool; 2],
    hook: Option<HHOOK>,
    // entrada
    hover_w: Option<Hit>,
    hover_f: Option<Hit>,
    pressed: Option<(Win, Hit)>,
    drag: Option<Hit>,
    seek_preview: Option<f32>,
    /// `None` = nunca.
    last_input: Option<Instant>,
    play_pending: Pending<bool>,
    shuffle_pending: Pending<bool>,
    repeat_pending: Pending<u8>,
    seek_pending: Option<(f64, Instant)>,
    // áudio / visibilidade
    last_written: u64,
    last_audio: Instant,
    /// A ordem das janelas pode ter mudado (`Z_DIRTY`, tirado pelo laço).
    z_dirty: bool,
    /// Última conferência da ordem Z (`keep_on_top`).
    last_z: Option<Instant>,
    /// `None` = nunca (ou forçar o silêncio).
    last_sound: Option<Instant>,
    /// `None` = refazer o layout no próximo tick.
    last_layout: Option<Instant>,
    last_colors: Instant,
    last_frame: Instant,
    fade: f32,
    shown: bool,
    demo_popup: bool,
    demo_flyout: bool,
    demo_osd: bool,
    media_version: u64,
    position_version: u64,
    /// Assinatura do último quadro desenhado do widget (pula se nada mudou).
    last_sig: Option<WidgetSig>,
    /// Assinatura do último quadro desenhado do card (pula se nada mudou).
    flyout_sig: Option<FlyoutSig>,
    /// Troca de música no widget: música anterior e quando o texto/a capa mudaram.
    prev_media: MediaInfo,
    text_change: Option<Instant>,
    art_change: Option<Instant>,
    trimmed: bool,
    /// Animação dos ícones dos botões (widget e card).
    icons: ui::IconAnims,
    /// Atalhos dos apps de música à mostra (ordem e escolhas do usuário).
    apps: Arc<Vec<Launcher>>,
    /// Atalho do card apertado: (índice, x) — vira arrasto se o mouse andar.
    launch_press: Option<(u8, f32)>,
    /// Posição x do mouse arrastando um atalho.
    drag_x: f32,
    /// Widget apertado/arrastado pela barra.
    wdrag: Option<WidgetDrag>,
    /// A sessão não tem aleatório/repetir pelo Windows (navegador): os botões
    /// da página do player podem servir. E a última música para a qual eles
    /// foram procurados.
    web_needed: bool,
    web_probed: Option<(String, String)>,
    /// Mixer de volume do card: aberto (alvo) e quanto já abriu (0..1).
    mixer_open: bool,
    mixer_anim: f32,
    /// O que o usuário acabou de mudar no mixer, por app: vale por cima do que
    /// a thread do mixer publica até ela alcançar. Sem isso, arrastando, uma
    /// leitura de um instante antes voltava o slider ("vai e volta").
    mix_hold: Vec<MixHold>,
    /// App cujo slider do mixer está sendo arrastado.
    mix_drag: Option<String>,
    /// Barras como aparecem agora: sobem e descem suaves até o volume (e
    /// enchem ao abrir, esvaziam ao fechar).
    vol_fill: f32,
    mix_fill: Vec<(String, f32)>,
    /// Dica do botão sob o mouse no card: qual, desde quando e se já foi
    /// clicado (aí some até o mouse sair, como as dicas do Windows).
    tip: Option<(Hit, Instant, bool)>,
    /// Ordem das linhas do mixer enquanto ele está aberto: a da abertura, com
    /// os apps novos no fim. A thread reordena a lista a cada aviso do Windows
    /// (tocando primeiro); se as linhas trocassem de lugar com o mouse em
    /// cima, o slider, a roda e o mudo passariam a valer para outro app.
    mix_order: Vec<String>,
    /// O mixer como aparece, refeito só quando algo muda (a thread publicou,
    /// o usuário mexeu, a ordem mudou): o card não clona o estado por quadro.
    mix_view: crate::shared::MixerState,
    mix_view_key: Option<(u64, usize, usize)>,
    /// Lista do mixer rolada (px lógicos): alvo e como aparece (anima).
    mix_scroll_to: f32,
    mix_scroll: f32,
    /// Último x, y do mouse no card (a roda rola a lista do mixer embaixo dele).
    mouse_f: (f32, f32),
    /// Falhas ao trocar a saída de áudio já avisadas.
    out_failed_seen: u64,
    /// Último clique em aleatório/repetir de um player de navegador: apertar
    /// o botão da página às vezes dá o primeiro plano ao navegador por um
    /// instante (ele é devolvido em seguida), e isso não pode fechar o card.
    web_click: Option<Instant>,
    /// Card aberto e parado, só as mini barras mexendo: o ritmo leve (~30 fps)
    /// basta, e cada quadro refaz só a área delas. Quando foi o último.
    flyout_decorative: bool,
    bars_frame: Instant,
}

/// Sinal de teste nas barras (variável de ambiente TASKBEAT_TEST_BARS=1):
/// para medir o card com as barras mexendo sem tocar música.
fn test_bars() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("TASKBEAT_TEST_BARS").is_some_and(|v| v == "1"))
}

/// Linhas do mixer na ordem `order` (a da abertura; os que não estão nela,
/// no fim), com os sons do sistema em cima, como no Mixer do Windows.
fn mix_arrange(apps: &mut [crate::shared::MixApp], order: &[String]) {
    apps.sort_by_key(|a| (!a.system, order.iter().position(|k| *k == a.key).unwrap_or(usize::MAX)));
}

/// Volume e/ou mudo que o usuário mudou num app do mixer, e quando.
struct MixHold {
    key: String,
    volume: Option<f32>,
    muted: Option<bool>,
    at: Instant,
}

/// Quanto tempo o valor mudado no mixer vale por cima do publicado.
const MIX_HOLD: Duration = Duration::from_millis(1200);

/// Arrasto do widget pela barra: começa ao apertar; vira arrasto quando o
/// mouse anda alguns pixels (antes disso, soltar é um clique normal).
#[derive(Clone, Copy, Debug)]
struct WidgetDrag {
    /// Mouse (x na tela) e widget (x) quando apertou.
    cursor0: i32,
    x0: i32,
    dx: i32,
    active: bool,
}

/// Tudo que muda a aparência do widget quando nada está animando.
#[derive(Clone, Copy, PartialEq, Debug)]
struct WidgetSig {
    media: u64,
    cfg: u64,
    colors: u64,
    place: (i32, i32, i32, i32),
    hover: Option<Hit>,
    pressed: Option<(Win, Hit)>,
    fade: u16,
    flyout_open: bool,
    playing: bool,
    /// Os botões da barra (o estado otimista deles expira sem evento).
    shuffle: bool,
    repeat: u8,
    progress_px: i32,
    /// Segundo atual quando a segunda linha mostra o tempo.
    clock: i64,
}

/// Tudo que muda a aparência do card aberto quando nada está animando.
#[derive(Clone, Copy, PartialEq, Debug)]
struct FlyoutSig {
    place: (i32, i32, i32, i32),
    media: u64,
    cfg: u64,
    colors: u64,
    hover: Option<Hit>,
    pressed: Option<(Win, Hit)>,
    drag: Option<Hit>,
    drag_x: i32,
    seek: Option<i32>,
    playing: bool,
    shuffle: bool,
    repeat: u8,
    /// Segundo da música (o tempo e a barra de progresso).
    clock: i64,
    volume: (u16, bool),
    /// Mixer: o que ele mostra e quanto está aberto.
    mixer: (u64, u16),
    /// Opacidade da dica do botão sob o mouse.
    tip: u8,
}

fn run(shared: Arc<Shared>) -> windows::core::Result<()> {
    let hwnd = create_window(Class::Widget)?;
    let popup = create_window(Class::UpNext)?;
    let osd = create_window(Class::LockKeys)?;
    let flyout = create_window(Class::Flyout)?;
    // SAFETY: sem atributos nem nome, nenhum ponteiro é lido. O handle vai para
    // `ov.timer` e é fechado uma vez, depois do laço.
    let timer = unsafe {
        CreateWaitableTimerExW(None, PCWSTR::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0)
            .or_else(|_| CreateWaitableTimerExW(None, PCWSTR::null(), 0, TIMER_ALL_ACCESS.0))?
    };
    let cfg = shared.config();
    let rate = shared.sample_rate.load(Ordering::Relaxed);
    let media = shared.media.lock().unwrap().clone();
    let now = Instant::now();
    // SAFETY: recebe o código da tecla por valor e devolve o estado visto pela fila
    // desta thread.
    let lock_state = unsafe { [GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0, GetKeyState(VK_NUMLOCK.0 as i32) & 1 != 0] };
    let mut ov = Overlay {
        hwnd,
        owner: None,
        timer,
        period: 0,
        pacer: Pacer::new(Target::Event),
        half_rate: false,
        pacer_skip: false,
        last_pacer_frame: now,
        monitor: 0,
        surface: None,
        text: TextRenderer::new(),
        analyzer: Analyzer::new(cfg.bars, rate),
        samples: vec![0.0; FFT_SIZE],
        colors: system::colors(cfg.palette),
        cfg_version: shared.config_version.load(Ordering::Relaxed),
        cfg,
        placement: None,
        panel: false,
        viz: false,
        volume: Volume::new(),
        seen_seq: media.auto_change_seq,
        media,
        started: now,
        flyout: Layer::new(flyout),
        flyout_open: false,
        flyout_anim: anim::Toggle::default(),
        flyout_tmp: Vec::new(),
        flyout_src_y: 0,
        flyout_last_hover: now,
        flyout_box: None,
        hint: None,
        vis_log: None,
        popup: Layer::new(popup),
        popup_start: None,
        popup_wait: None,
        popup_pos: None,
        popup_tmp: Vec::new(),
        osd: Layer::new(osd),
        osd_start: None,
        osd_key: (tr("Caps Lock"), false, false),
        osd_tmp: Vec::new(),
        lock_state,
        hook: None,
        hover_w: None,
        hover_f: None,
        pressed: None,
        drag: None,
        seek_preview: None,
        last_input: None,
        play_pending: Pending::new(),
        shuffle_pending: Pending::new(),
        repeat_pending: Pending::new(),
        seek_pending: None,
        last_written: 0,
        last_audio: now,
        z_dirty: true,
        last_z: None,
        last_sound: None,
        last_layout: None,
        last_colors: now,
        last_frame: now,
        fade: 0.0,
        shown: false,
        demo_popup: std::env::var_os("TV_DEMO_POPUP").is_some(),
        demo_flyout: std::env::var_os("TV_DEMO_FLYOUT").is_some(),
        demo_osd: std::env::var_os("TV_DEMO_CAPS").is_some(),
        media_version: u64::MAX,
        position_version: u64::MAX,
        last_sig: None,
        flyout_sig: None,
        prev_media: MediaInfo::default(),
        text_change: None,
        art_change: None,
        trimmed: false,
        icons: ui::IconAnims::default(),
        apps: Arc::new(Vec::new()),
        launch_press: None,
        drag_x: 0.0,
        wdrag: None,
        web_needed: false,
        web_probed: None,
        mixer_open: false,
        mixer_anim: 0.0,
        mix_hold: Vec::new(),
        mix_drag: None,
        vol_fill: 0.0,
        mix_fill: Vec::new(),
        tip: None,
        mix_order: Vec::new(),
        mix_view: Default::default(),
        mix_view_key: None,
        mix_scroll_to: 0.0,
        mix_scroll: 0.0,
        mouse_f: (0.0, 0.0),
        out_failed_seen: 0,
        web_click: None,
        flyout_decorative: false,
        bars_frame: Instant::now(),
        shared,
    };
    ov.refresh_launchers();
    ov.set_period(ACTIVE_PERIOD_MS);
    ov.update_hook();
    ov.attach_to_taskbar();
    // Uma janela ativada (o menu Iniciar, a Pesquisa, o painel de notificações)
    // pode fazer a barra subir: acorda o laço para conferir.
    // SAFETY: fora de contexto não há DLL (`None`): o aviso chega nesta thread, no laço
    // de mensagens, numa fn do .exe que só liga Z_DIRTY. Desfeito no fim de `run`.
    let fg_hook = unsafe { SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(foreground_changed), 0, 0, WINEVENT_OUTOFCONTEXT) };

    let mut msg = MSG::default();
    let handles: Vec<HANDLE> = std::iter::once(ov.timer).chain(ov.pacer.as_ref().map(|p| p.event())).collect();
    'outer: loop {
        // SAFETY: `handles` é o timer, fechado só depois do laço, e o evento do `Pacer`,
        // que `ov` guarda até o fim de `run` (nunca é trocado).
        let r = unsafe { MsgWaitForMultipleObjects(Some(&handles), false, 1000, QS_ALLINPUT) };
        // SAFETY: `msg` é local e preenchida pelo PeekMessageW antes de ser usada. Os
        // procedimentos que o DispatchMessageW chama não alcançam `ov`, só os
        // `thread_local`, que não estão emprestados aqui.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    break 'outer;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if !ov.shared.is_running() {
            break;
        }
        // Consumido aqui (e não no `keep_on_top`): com o widget escondido ele
        // não roda, e o aviso ficaria ligado para sempre.
        let z_dirty = Z_DIRTY.with(|z| z.replace(false));
        ov.z_dirty |= z_dirty;
        let has_input = EVENTS.with(|e| !e.borrow().is_empty()) || LOCK_KEYS.with(|q| !q.borrow().is_empty()) || z_dirty;
        let vblank = handles.len() > 1 && r.0 == WAIT_OBJECT_0.0 + 1;
        let pacing = ov.pacer.as_ref().is_some_and(|p| p.active());
        if vblank {
            // Animação leve: um quadro sim, outro não (~30 fps, alinhado ao monitor).
            ov.pacer_skip = ov.half_rate && !ov.pacer_skip;
            if !ov.pacer_skip || has_input {
                ov.last_pacer_frame = Instant::now();
                ov.frame();
            }
        } else if r == WAIT_OBJECT_0 || r == WAIT_TIMEOUT || has_input {
            // Com o ritmo do monitor ativo, o timer só entra se ele parou de bater.
            if !pacing || has_input || ov.last_pacer_frame.elapsed() > Duration::from_millis(120) {
                ov.frame();
            }
        }
    }

    // SAFETY: hooks, timer e janelas nasceram nesta thread e são soltos uma vez cada;
    // o laço acabou, então ninguém mais espera no timer nem usa `handles`. O DC de cada
    // superfície cai antes da janela, e uma janela já destruída só dá erro.
    unsafe {
        if !fg_hook.is_invalid() {
            let _ = UnhookWinEvent(fg_hook);
        }
        if let Some(h) = ov.hook.take() {
            let _ = UnhookWindowsHookEx(h);
        }
        let _ = CancelWaitableTimer(ov.timer);
        let _ = CloseHandle(ov.timer);
        ov.surface = None;
        for l in [&mut ov.flyout, &mut ov.popup, &mut ov.osd] {
            l.surface = None;
            let _ = DestroyWindow(l.hwnd);
        }
        let _ = DestroyWindow(ov.hwnd);
    }
    Ok(())
}

impl Overlay {
    /// Ritmo dos quadros: animação forte (cada vblank), leve (vblank sim, vblank
    /// não) ou repouso (timer lento). Sem o ritmo do monitor, volta aos timers.
    fn set_rate(&mut self, busy: bool, decorative: bool) {
        let Some(pacer) = &self.pacer else {
            self.set_period(if busy {
                ACTIVE_PERIOD_MS
            } else if decorative {
                ANIM_PERIOD_MS
            } else {
                IDLE_PERIOD_MS
            });
            return;
        };
        let on = busy || decorative;
        self.half_rate = !busy;
        pacer.set_active(on);
        self.set_period(if on { FALLBACK_PERIOD_MS } else { IDLE_PERIOD_MS });
    }

    fn set_period(&mut self, ms: i32) {
        if self.period == ms {
            return;
        }
        self.period = ms;
        let due: i64 = -(ms as i64) * 10_000; // relativo, em unidades de 100 ns
        // SAFETY: `due` é local e lido na chamada; sem rotina de conclusão (`None`), nada
        // é chamado depois. O timer só é fechado no fim de `run`.
        unsafe {
            let _ = SetWaitableTimer(self.timer, &due, ms, None, None, false);
        }
    }

    /// Instala/remove o hook de teclado conforme as opções de Caps/Num Lock.
    fn update_hook(&mut self) {
        let want = self.cfg.caps_lock_osd || self.cfg.num_lock_osd;
        // SAFETY: o hook LL roda nesta thread, na espera de mensagens, e `keyboard_hook` é
        // fn do .exe (vale até o fim do processo). Só um por vez fica em `self.hook`, e o
        // `take` garante um Unhook só; GetKeyState recebe só números.
        unsafe {
            if want && self.hook.is_none() {
                let hinst = GetModuleHandleW(None).ok().map(|m| HINSTANCE(m.0));
                self.hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), hinst, 0).ok();
                self.lock_state = [GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0, GetKeyState(VK_NUMLOCK.0 as i32) & 1 != 0];
            } else if !want {
                if let Some(h) = self.hook.take() {
                    let _ = UnhookWindowsHookEx(h);
                }
            }
        }
    }

    /// Faz a barra de tarefas ser a "dona" do widget. O Windows mantém janelas
    /// possuídas sempre acima da dona: quando a barra é ativada (abrir/fechar os
    /// ícones ocultos, clicar no relógio) ela sobe junto com o widget, em vez de
    /// cobri-lo até o próximo quadro (o widget "piscava"). Se o Explorer
    /// reiniciar, a barra nova vira a dona; se a janela tiver sido destruída
    /// junto com a barra antiga, é recriada.
    fn attach_to_taskbar(&mut self) {
        // SAFETY: feita para handles que podem ter morrido (a janela cai junto com a
        // barra dona): qualquer valor serve e vira só falso.
        let alive = unsafe { IsWindow(Some(self.hwnd)).as_bool() };
        if !alive {
            match create_window(Class::Widget) {
                Ok(h) => {
                    self.hwnd = h;
                    self.shown = false;
                    self.surface = None;
                    self.last_sig = None;
                    self.owner = None;
                }
                Err(e) => {
                    log::warn(&format!("widget: não deu para recriar a janela: {e}"));
                    return;
                }
            }
        }
        let tb = taskbar::taskbar_hwnd();
        if tb == self.owner {
            return;
        }
        if let Some(tb) = tb {
            // SAFETY: GWLP_HWNDPARENT guarda um HWND, não um ponteiro lido; `self.hwnd` é
            // desta thread e acabou de ser conferida. Uma barra que morreu no meio é erro.
            unsafe {
                SetWindowLongPtrW(self.hwnd, GWLP_HWNDPARENT, tb.0 as isize);
            }
        }
        self.owner = tb;
    }

    fn scale(&self) -> f32 {
        self.placement.map(|p| p.scale).unwrap_or(1.0)
    }

    fn playback(&mut self) -> Playback {
        let m = self.media.clone();
        let mut pos = m.position_now();
        if let Some((p, t)) = self.seek_pending {
            if t.elapsed() < Duration::from_millis(1500) {
                pos = p + if m.playing { t.elapsed().as_secs_f64() } else { 0.0 };
            } else {
                self.seek_pending = None;
            }
        }
        Playback {
            playing: self.play_pending.resolve(m.playing),
            shuffle: self.shuffle_pending.resolve(m.shuffle),
            repeat: self.repeat_pending.resolve(m.repeat),
            pos,
            seek_preview: self.seek_preview,
            volume: self.volume.level,
            muted: self.volume.muted,
        }
    }

    /// Atalhos à mostra, na ordem escolhida (a lista dos apps achados muda raramente).
    fn refresh_launchers(&mut self) {
        let found = self.shared.launchers.lock().unwrap().clone();
        self.apps = Arc::new(crate::launchers::shown(&found, &self.cfg));
    }

    /// Quantos atalhos vão no card e na barra.
    fn card_launchers(&self) -> usize {
        if self.cfg.card_launchers && self.cfg.launcher_place.card() { self.apps.len() } else { 0 }
    }

    /// Aleatório e repetir à vista na barra, com o player de agora.
    fn bar_toggles(&self) -> (bool, bool) {
        ui::bar_toggles(&self.cfg, &self.media)
    }

    fn bar_launchers(&self) -> usize {
        if self.cfg.card_launchers && self.cfg.launcher_place.taskbar() { self.apps.len() } else { 0 }
    }

    fn card_layout(&self) -> CLayout {
        let s = self.scale();
        let rows = self.cfg.card_mixer.then(|| self.shared.mixer.lock().unwrap().apps.len());
        let base = CLayout::build(s, &self.cfg, self.media.dur > 0.0).with_launchers(self.card_launchers(), s);
        // Linhas à vista: até 7, menos se o card aberto não couber na tela.
        let room = self.placement.map(|p| (p.mon_bottom - p.mon_top) as f32 - (p.h as f32) - 40.0 * s).unwrap_or(f32::MAX);
        let max_rows = ((room - base.h - 50.0 * s) / (36.0 * s)).floor().clamp(3.0, crate::shared::MIXER_ROWS as f32) as usize;
        base.with_mixer(rows, ui::ease_move(self.mixer_anim), self.mix_scroll, max_rows, s)
    }

    /// Abre ou fecha o mixer de volume (a thread dele só trabalha aberto).
    fn set_mixer(&mut self, open: bool) {
        if open != self.mixer_open {
            self.mixer_open = open;
            // Abre sempre do começo da lista.
            self.mix_scroll_to = 0.0;
            self.mix_scroll = 0.0;
            self.shared.send_mixer(if open { MixCmd::Open } else { MixCmd::Close });
        }
    }

    /// O mixer como aparece: o publicado pela thread com o que o usuário
    /// acabou de mudar por cima.
    fn mixer_view(&self) -> crate::shared::MixerState {
        let mut st = self.shared.mixer.lock().unwrap().clone();
        for a in &mut st.apps {
            if let Some(h) = self.mix_hold.iter().find(|h| h.key == a.key) {
                a.volume = h.volume.unwrap_or(a.volume);
                a.muted = h.muted.unwrap_or(a.muted);
            }
        }
        mix_arrange(&mut st.apps, &self.mix_order);
        st
    }

    /// Guarda a ordem das linhas do mixer aberto (e esquece ao fechar).
    fn keep_mix_order(&mut self) {
        if !self.mixer_open {
            self.mix_order.clear();
            return;
        }
        let st = self.shared.mixer.lock().unwrap();
        self.mix_order.retain(|k| st.apps.iter().any(|a| a.key == *k));
        for a in &st.apps {
            if !self.mix_order.contains(&a.key) {
                self.mix_order.push(a.key.clone());
            }
        }
    }

    /// Refaz só a área das mini barras do card e mostra. `false` se não deu
    /// (o quadro precisa ser o inteiro).
    fn redraw_card_bars(&mut self, x: i32, y: f32, alpha: f32, s: f32) -> bool {
        let Some(mut surf) = self.flyout.surface.take() else { return false };
        let th = ui::card_theme(&self.cfg, &self.colors, &self.media);
        let t_draw = crate::stats::enabled().then(Instant::now);
        let part = ui::card_bars_update(&mut surf.canvas(), &self.analyzer.values, &th, s);
        if let Some(r) = part {
            // Parado, o card está em y inteiro (sem o meio pixel da animação).
            let dirty = RECT { left: r.x.max(0.0) as i32, top: r.y.max(0.0) as i32, right: r.right().ceil() as i32, bottom: r.bottom().ceil() as i32 };
            let t_present = t_draw.map(|_| Instant::now());
            surf.present_part(self.flyout.hwnd, x, y.round() as i32, alpha, dirty);
            if let (Some(a), Some(b)) = (t_draw, t_present) {
                crate::stats::frame("card-barras", b - a, b.elapsed());
            }
        }
        self.flyout.surface = Some(surf);
        part.is_some()
    }

    /// O foco foi para o próprio player (o navegador, ao apertar o botão da
    /// página): é o clique do card, não a pessoa clicando fora dele.
    fn player_took_focus(&self, to: isize) -> bool {
        let h = if to != 0 {
            HWND(to as _)
        } else {
            // SAFETY: sem argumentos; devolve a janela à frente, ou nulo se não houver.
            unsafe { GetForegroundWindow() }
        };
        let mut pid = 0u32;
        // SAFETY: `pid` é local e escrito só na chamada. `h` pode ser nulo ou já ter
        // fechado: aí `pid` continua 0, tratado abaixo.
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        let Some(stem) = (pid != 0)
            .then(|| crate::appicon::exe_path(pid))
            .flatten()
            .and_then(|p| std::path::Path::new(&p).file_stem().map(|s| s.to_string_lossy().to_lowercase()))
        else {
            return false;
        };
        crate::audio::process::stems(&self.media.aumid).contains(&stem)
    }

    /// Lista das saídas de áudio (menu do app, embaixo do nome da saída no
    /// mixer); escolher uma a torna a padrão.
    fn pick_output(&mut self, now: Instant) {
        let (Some((x, y, _, _)), devices, current) = (self.flyout_box, self.mix_view.devices.clone(), self.mix_view.device_id.clone()) else { return };
        if devices.is_empty() {
            return;
        }
        let d = self.card_layout().mixer_dev;
        let at = RECT { left: x + d.x as i32, top: y + d.y as i32, right: x + d.right() as i32, bottom: y + d.bottom() as i32 };
        let th = ui::card_theme(&self.cfg, &self.colors, &self.media);
        let entries: Vec<crate::menu::Entry> =
            devices.iter().enumerate().map(|(k, o)| crate::menu::Entry::radio(k as u32 + 1, &o.name, o.id == current)).collect();
        // Largo o bastante para os nomes inteiros ("Speakers (Logitech G635/G633s Gaming Headset)").
        let opts = crate::menu::Options { dark: th.dark, accent: th.accent, min_width: 380.0, style: th.style };
        let pick = crate::menu::popup(self.flyout.hwnd, entries, crate::menu::Anchor::Below(at), opts, &mut |_| None);
        // O menu é modal e toma o foco: o "card perdeu o foco" que isso gerou
        // não pode fechar o card; o foco volta para ele.
        EVENTS.with(|e| e.borrow_mut().retain(|(_, ev)| !matches!(ev, Ev::Deactivate(_))));
        // SAFETY: a janela do card é desta thread e dura até o fim de `run`; o WM_ACTIVATE
        // que chega na hora só empilha em EVENTS, cujo empréstimo da linha de cima acabou.
        unsafe {
            let _ = SetForegroundWindow(self.flyout.hwnd);
        }
        self.flyout_last_hover = now;
        self.pressed = None;
        if let Some(o) = pick.and_then(|k| devices.get(k as usize - 1)).filter(|o| o.id != current) {
            log::info(&format!("trocando a saída de áudio para {}", o.name));
            self.shared.send_mixer(MixCmd::SetDevice(o.id.clone()));
        }
    }

    /// Chave, volume e mudo do app da linha `i` do mixer (como aparece).
    fn mix_row(&self, i: usize) -> Option<(String, f32, bool)> {
        self.mixer_view().apps.get(i).map(|a| (a.key.clone(), a.volume, a.muted))
    }

    /// Volume (ou mudo) do app `key`: mostra na hora e manda para a thread.
    fn set_mix(&mut self, key: &str, volume: Option<f32>, mute: Option<bool>, now: Instant) {
        let muted_now = self.mixer_view().apps.iter().find(|a| a.key == key).map(|a| a.muted).unwrap_or(false);
        let i = match self.mix_hold.iter().position(|h| h.key == key) {
            Some(i) => i,
            None => {
                self.mix_hold.push(MixHold { key: key.to_string(), volume: None, muted: None, at: now });
                self.mix_hold.len() - 1
            }
        };
        let h = &mut self.mix_hold[i];
        h.at = now;
        if let Some(v) = volume {
            let v = v.clamp(0.0, 1.0);
            h.volume = Some(v);
            self.shared.send_mixer(MixCmd::Volume(key.to_string(), v));
            // Mexer no volume tira o mudo, como no Mixer de Volume do Windows.
            if muted_now && v > 0.0 && mute.is_none() {
                h.muted = Some(false);
                self.shared.send_mixer(MixCmd::Mute(key.to_string(), false));
            }
        }
        if let Some(m) = mute {
            h.muted = Some(m);
            self.shared.send_mixer(MixCmd::Mute(key.to_string(), m));
        }
        self.shared.mixer_version.fetch_add(1, Ordering::Relaxed);
    }

    fn widget_layout(&self) -> Option<WLayout> {
        let p = self.placement?;
        Some(WLayout::build_for(p.scale, p.h as f32, &self.cfg, self.panel, self.viz, self.bar_launchers(), self.bar_toggles()))
    }

    fn frame(&mut self) {
        crate::stats::wake("overlay");
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.001, 0.1);
        self.last_frame = now;

        let ver = self.shared.config_version.load(Ordering::Relaxed);
        if ver != self.cfg_version {
            self.cfg_version = ver;
            self.cfg = self.shared.config();
            self.colors = system::colors(self.cfg.palette);
            self.last_layout = None;
            self.update_hook();
            self.refresh_launchers();
            // Os botões de aleatório/repetir podem ter aparecido agora (o
            // `media_version` não sobe mais sozinho a cada 2 s para levar isto).
            if self.flyout_open || (self.cfg.taskbar_controls && self.cfg.taskbar_shuffle_repeat) {
                self.probe_web(false);
            }
        }
        if COLORS_DIRTY.with(|c| c.replace(false)) || now - self.last_colors > Duration::from_secs(30) {
            self.last_colors = now;
            let new = system::colors(self.cfg.palette);
            // Iguais (quase sempre): nada a redesenhar (D6). O `album` é da
            // música, e não daqui.
            if (Colors { album: None, ..self.colors }) != new {
                self.last_sig = None;
            }
            self.colors = new;
        }

        // Mídia: só copia quando a thread de mídia publicou algo novo.
        let mv = self.shared.media_version.load(Ordering::Relaxed);
        if mv != self.media_version {
            self.media_version = mv;
            // Antes de copiar: um salto que chegue depois é pego no próximo quadro.
            self.position_version = self.shared.position_version.load(Ordering::Relaxed);
            let mut new = self.shared.media.lock().unwrap().clone();
            self.web_needed = new.present() && !(new.can_shuffle && new.can_repeat);
            self.shared.web.lock().unwrap().merge_into(&mut new);
            // Troca de música com o widget à vista: anima texto e capa.
            if self.cfg.track_anim && self.shown && self.fade > 0.99 {
                let old = &self.media;
                let text = old.present() && new.present() && (old.title != new.title || old.artist != new.artist);
                let art = !new.art_pending && !same_art(&old.art, &new.art) && (old.art.is_some() || new.art.is_some());
                // Texto e capa animam separados: o player costuma mandar a capa
                // nova um pouco depois do título.
                if text {
                    let art_shown = self.prev_media.art.take();
                    self.prev_media = old.clone();
                    self.prev_media.art = art_shown;
                    self.text_change = Some(now);
                }
                if art {
                    self.prev_media.art = old.art.clone();
                    self.art_change = Some(now);
                }
            }
            self.media = new;
            // Aleatório/repetir à vista (card aberto ou botões na barra): confere a página.
            if self.flyout_open || (self.cfg.taskbar_controls && self.cfg.taskbar_shuffle_repeat) {
                self.probe_web(false);
            }
        }
        // Só a posição mudou de rumo (seek, ou o player corrigiu): relê ela sem
        // refazer a música (o resto da assinatura não muda).
        let pv = self.shared.position_version.load(Ordering::Relaxed);
        if pv != self.position_version {
            self.position_version = pv;
            let m = self.shared.media.lock().unwrap();
            (self.media.pos, self.media.pos_at, self.media.dur, self.media.can_seek) = (m.pos, m.pos_at, m.dur, m.can_seek);
        }
        self.colors.album = self.media.art.as_ref().map(|a| a.vibrant);
        let visible = self.placement.is_some_and(|p| p.visible);

        // Cartão "A seguir": só troca automática. Também com o card aberto (aí
        // aparece empilhado acima dele). Espera um instante pela capa nova (o
        // player costuma publicar o título antes da imagem) e, se o widget
        // estiver escondido naquele instante, espera ele voltar.
        if self.media.auto_change_seq != self.seen_seq {
            self.seen_seq = self.media.auto_change_seq;
            if self.cfg.next_track_popup {
                self.popup_wait = Some(now);
                log::info(&format!("\"A seguir\": troca automática (widget visível={visible}, música={})", self.media.present()));
            }
        }
        if let Some(t0) = self.popup_wait {
            let waited = now - t0;
            let ready = !self.media.art_pending || waited > Duration::from_millis(1500);
            if ready && visible && self.media.present() {
                self.popup_wait = None;
                self.start_popup(now);
                log::info("\"A seguir\": mostrado");
            } else if waited > Duration::from_secs(5) {
                self.popup_wait = None;
                log::info(&format!("\"A seguir\": desistiu (widget visível={visible}, música={})", self.media.present()));
            }
        }
        // Demonstração (capturas de tela): o card abre antes, para dar para ver
        // o "A seguir" empilhado acima dele com as duas variáveis ligadas.
        if self.demo_flyout && self.media.present() && visible {
            self.demo_flyout = false;
            self.open_flyout(now);
        }
        if self.demo_popup && self.media.present() && visible {
            self.demo_popup = false;
            self.start_popup(now);
        }
        if self.demo_osd && visible {
            self.demo_osd = false;
            self.osd_key = (tr("Caps Lock"), false, true);
            self.osd_start = Some(now);
        }
        self.process_lock_keys(now);
        if self.shared.osd_test.swap(false, Ordering::Relaxed) {
            // Já visível (ex.: arrastando o ajuste de posição): mantém aberto sem
            // reiniciar a animação de entrada.
            let shown = self.osd_start.is_some_and(|t| (now - t).as_secs_f32() > 0.3);
            self.osd_key = (tr("Caps Lock"), false, self.lock_state[0]);
            self.osd_start = Some(if shown { clock::back(now, Duration::from_millis(350)) } else { now });
        }

        // Quais partes aparecem e onde.
        let horizontal = self.placement.map(|p| p.horizontal).unwrap_or(true);
        let panel = self.cfg.show_media && horizontal && (self.media.present() || self.cfg.always_show_widget);
        let viz = self.cfg.show_visualizer;
        let layout_every = Duration::from_millis(if self.period == IDLE_PERIOD_MS { 500 } else { 250 });
        if panel != self.panel || viz != self.viz || clock::since(now, self.last_layout) > layout_every {
            self.panel = panel;
            self.viz = viz;
            self.last_layout = Some(now);
            let logical = WLayout::build_for(1.0, 40.0, &self.cfg, panel, viz, self.bar_launchers(), self.bar_toggles()).width.ceil() as i32;
            self.placement = taskbar::compute(&self.cfg, logical.max(1));
            self.attach_to_taskbar();
            // SAFETY: sem ponteiros; com DEFAULTTOPRIMARY até uma janela que sumiu dá o
            // monitor principal.
            let mon = unsafe { MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTOPRIMARY) };
            if mon.0 as isize != self.monitor {
                self.monitor = mon.0 as isize;
                if let Some(p) = &self.pacer {
                    p.set_monitor(mon);
                }
            }
        }

        if let (Some(d), Some(p)) = (self.wdrag.filter(|d| d.active), self.placement.as_mut()) {
            p.x = (d.x0 + d.dx).clamp(p.min_x, p.max_x.max(p.min_x));
        }

        // Áudio -> espectro: com o visualizador da barra ligado ou com o card
        // aberto com as barras dele (aí a captura roda só enquanto ele está aberto).
        let card_bars = self.cfg.card_viz && self.flyout_open;
        if !self.shared.card_bars.swap(card_bars, Ordering::Relaxed) && card_bars {
            // O card abriu com as barras: a captura começa na hora.
            if let Some(t) = self.shared.audio_thread.get() {
                t.unpark();
            }
        }
        if viz || card_bars {
            let rate = self.shared.sample_rate.load(Ordering::Relaxed);
            self.analyzer.configure(self.cfg.bars, rate);
            {
                let ring = self.shared.audio.lock().unwrap();
                if ring.written != self.last_written {
                    self.last_written = ring.written;
                    self.last_audio = now;
                    ring.latest(&mut self.samples);
                }
            }
            // Sinal de teste (TASKBEAT_TEST_BARS=1, só para medir): as barras
            // mexem sem música tocando.
            if test_bars() {
                let t = (now - self.started).as_secs_f32();
                let n = self.samples.len() as f32;
                for (i, v) in self.samples.iter_mut().enumerate() {
                    let x = i as f32 / n;
                    *v = 0.35 * (x * (40.0 + 30.0 * (t * 1.3).sin()) * std::f32::consts::TAU).sin()
                        + 0.25 * (x * (300.0 + 200.0 * (t * 0.7).cos()) * std::f32::consts::TAU).sin() * (t * 3.0).sin().abs();
                }
                self.last_audio = now;
            }
            let media_ok = !self.cfg.only_when_media || self.media.playing;
            if now - self.last_audio > Duration::from_millis(150) || !media_ok {
                self.samples.fill(0.0);
            }
            self.analyzer.update(&self.samples, dt, self.cfg.sensitivity_db);
            if self.analyzer.energy() > 0.03 {
                self.last_sound = Some(now);
            }
        }
        let sound = clock::since(now, self.last_sound) < SILENCE_HIDE_AFTER;

        if self.flyout_open {
            self.volume.poll();
        }
        let had_input = self.process_input(now);

        let placement = self.placement.filter(|p| p.visible);
        let want = placement.is_some() && (panel || (viz && sound));
        // Diagnóstico: registra quando o widget some/volta e por quê.
        let vis = (self.placement.map(|p| p.visible), panel, self.media.present());
        if self.vis_log != Some(vis) {
            self.vis_log = Some(vis);
            let why = self.placement.and_then(|p| p.why_hidden).unwrap_or(if self.placement.is_none() { "barra de tarefas não encontrada" } else { "" });
            log::info(&format!("widget: {} [barra visível={:?}, painel={panel}, música={}] {why}", if want { "visível" } else { "escondido" }, vis.0, vis.2));
        }
        let target = if want { 1.0 } else { 0.0 };
        let speed = if want { 6.0 } else { 2.5 };
        self.fade += (target - self.fade).clamp(-speed * dt, speed * dt);

        let idle_close = Duration::from_secs(self.cfg.card_autoclose.max(2) as u64);
        if self.flyout_open && (!want || (self.hover_f.is_none() && self.drag.is_none() && !self.mixer_open && now - self.flyout_last_hover > idle_close)) {
            self.flyout_open = false;
        }
        let pb = self.playback();
        // Ícones: anima o que mudou (clique ou o próprio player).
        if self.media.present() {
            self.icons.observe(&pb);
        } else {
            self.icons.reset_seen();
        }
        let icons_active = self.cfg.icon_anim && self.icons.running();
        // Barras no card mexendo (card aberto, barras ligadas e som tocando).
        let live_bars = card_bars && sound;
        let flyout_active = self.update_flyout(now, dt, placement, pb, live_bars);
        let popup_active = self.update_popup(now, placement);
        let osd_active = self.update_osd(now, placement);

        // Ritmo: 60 fps quando há interação/animação forte, 30 fps para o
        // letreiro e o indicador, 10 fps em repouso.
        let busy = (viz && sound)
            || self.hover_w.is_some()
            || self.drag.is_some()
            || self.wdrag.is_some()
            || flyout_active
            || popup_active
            || self.popup_wait.is_some()
            || osd_active
            || had_input
            || icons_active
            || (self.fade > 0.0 && self.fade < 1.0)
            || clock::since(now, self.last_input) < Duration::from_millis(500);
        let changing = self.change_progress(now).is_some();
        let busy = busy || changing;
        let decorative = (panel && pb.playing && (self.cfg.playing_indicator || self.cfg.marquee || self.cfg.taskbar_progress)) || self.flyout_decorative;
        self.set_rate(busy, decorative);

        let Some(p) = placement.filter(|_| self.fade > 0.001) else {
            if self.shown {
                // SAFETY: `self.hwnd` é desta thread; se caiu com a barra antiga, é só um
                // erro. O `widget_proc` chamado daqui não toca no `Overlay`.
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
                self.shown = false;
                self.hover_w = None;
            }
            self.fade = 0.0;
            return;
        };

        // Nada animando e nada mudou desde o último quadro: não redesenha.
        let animating = (viz && sound) || decorative || changing || icons_active || (self.fade > 0.0 && self.fade < 1.0);
        let sig = WidgetSig {
            media: self.media_version,
            cfg: self.cfg_version,
            colors: self.last_colors.elapsed().as_secs() / 30,
            place: (p.x, p.y, p.w, p.h),
            hover: self.hover_w,
            pressed: self.pressed,
            fade: (self.fade * 255.0) as u16,
            flyout_open: self.flyout_open,
            playing: pb.playing,
            shuffle: pb.shuffle,
            repeat: pb.repeat,
            progress_px: if self.cfg.taskbar_progress && self.media.dur > 0.0 { (pb.pos / self.media.dur * 400.0) as i32 } else { 0 },
            clock: if self.cfg.second_line == crate::config::SecondLine::Time { pb.pos as i64 } else { 0 },
        };
        if !animating && self.shown && self.last_sig == Some(sig) {
            self.keep_on_top();
            self.maybe_trim(now);
            return;
        }
        // Só vale depois de um quadro que apareceu: um que falhe (sem superfície,
        // ou o Windows recusando) é tentado de novo no próximo tique.
        self.last_sig = None;

        self.text.set_scale(p.scale);
        Surface::ensure(&mut self.surface, p.w, p.h);
        let Some(mut surface) = self.surface.take() else { return };
        let layout = WLayout::build_for(p.scale, p.h as f32, &self.cfg, panel, viz, self.bar_launchers(), self.bar_toggles());
        let t_draw = crate::stats::enabled().then(Instant::now);
        {
            let mut cv = surface.canvas();
            cv.fill_raw(0x0100_0000); // alfa 1/255: invisível, mas recebe cliques
            let theme = ui::widget_theme(&self.cfg, &self.colors, &self.media);
            let pressed = self.pressed.filter(|(w, _)| *w == Win::Widget).map(|(_, h)| h);
            let change = self.change_progress(now);
            let f = ui::WidgetFrame {
                cfg: &self.cfg,
                media: &self.media,
                theme,
                colors: &self.colors,
                it: Interact { hover: self.hover_w, pressed, drag: None, fx: self.icons.fx(self.cfg.icon_anim), ..Default::default() },
                pb,
                time: (now - self.started).as_secs_f32(),
                viz: Some((&self.analyzer.values, &self.analyzer.peaks)),
                flyout_open: self.flyout_open,
                s: p.scale,
                change: change.map(|(a, b)| (&self.prev_media, a, b)),
                launchers: &self.apps,
            };
            ui::draw_widget(&mut cv, &mut self.text, &layout, &f);
        }
        let fade = self.fade.clamp(0.0, 1.0);
        let t_present = t_draw.map(|_| Instant::now());
        if surface.present(self.hwnd, p.x, p.y, fade * fade * (3.0 - 2.0 * fade)) {
            self.last_sig = Some(sig);
        }
        if let (Some(a), Some(b)) = (t_draw, t_present) {
            crate::stats::frame("widget", b - a, b.elapsed());
        }
        self.surface = Some(surface);

        if !self.shown {
            // SAFETY: mostra a janela do widget, criada nesta thread; as mensagens geradas
            // só mexem em EVENTS e Z_DIRTY, livres neste ponto do quadro.
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            self.shown = true;
        }
        self.keep_on_top();
        self.maybe_trim(now);
    }

    /// Progresso (0..1) da troca de música: (texto, capa); `None` se nada anima.
    fn change_progress(&mut self, now: Instant) -> Option<(f32, f32)> {
        let p = |t: &mut Option<Instant>| {
            let v = t.map(|t| ((now - t).as_secs_f32() / 0.42).min(1.0)).unwrap_or(1.0);
            if v >= 1.0 {
                *t = None;
            }
            v
        };
        let (a, b) = (p(&mut self.text_change), p(&mut self.art_change));
        (a < 1.0 || b < 1.0).then_some((a, b))
    }

    /// Se o usuário clicou na barra, ela subiu na ordem Z: voltamos para cima
    /// dela. Olhar a ordem custa até 256 `GetWindow`: só quando algo mudou
    /// (`Z_DIRTY`) ou a cada 2 s.
    fn keep_on_top(&mut self) {
        let dirty = std::mem::take(&mut self.z_dirty);
        if !dirty && self.last_z.is_some_and(|t| t.elapsed() < Z_CHECK) {
            return;
        }
        self.last_z = Some(Instant::now());
        if let Some(tray) = taskbar::taskbar_hwnd() {
            if taskbar::taskbar_is_above(self.hwnd, tray) {
                let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
                // SAFETY: só muda a ordem da janela desta thread (HWND_TOPMOST é um valor
                // reservado). O WM_WINDOWPOSCHANGED chega na hora e só liga Z_DIRTY.
                let _ = unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags) };
            }
        }
    }

    /// Uma vez, depois que tudo carregou: devolve a memória usada só na inicialização.
    fn maybe_trim(&mut self, now: Instant) {
        if !self.trimmed && now - self.started > Duration::from_secs(12) {
            self.trimmed = true;
            system::trim_memory();
        }
    }

    // ------------------------------------------------------------ teclas de bloqueio

    fn process_lock_keys(&mut self, now: Instant) {
        let keys: Vec<u16> = LOCK_KEYS.with(|q| std::mem::take(&mut *q.borrow_mut()));
        for vk in keys {
            let (i, name, num, enabled) =
                if vk == VK_CAPITAL.0 { (0, "Caps Lock", false, self.cfg.caps_lock_osd) } else { (1, tr("Num Lock"), true, self.cfg.num_lock_osd) };
            // A tecla alterna o estado; o hook vê a tecla antes do Windows aplicar.
            self.lock_state[i] = !self.lock_state[i];
            let show_state = self.lock_state[i] || self.cfg.osd_show_off;
            if enabled && show_state && self.placement.is_some_and(|p| p.visible) {
                self.osd_key = (name, num, self.lock_state[i]);
                self.osd_start = Some(now);
            }
        }
    }

    fn update_osd(&mut self, now: Instant, placement: Option<Placement>) -> bool {
        let Some(start) = self.osd_start else { return false };
        let t = (now - start).as_secs_f32();
        let secs = self.cfg.osd_duration as f32 / 10.0;
        let Some(p) = placement.filter(|_| t < secs) else {
            self.osd_start = None;
            self.osd.hide();
            return false;
        };
        let s = p.scale;
        let (w, h) = ui::osd_size(s, &self.cfg);
        let e = if t < 0.3 {
            ui::ease_enter(t / 0.3)
        } else if t > secs - 0.22 {
            1.0 - ui::ease_exit((t - (secs - 0.22)) / 0.22)
        } else {
            1.0
        };
        let m = ui::SHADOW_MARGIN * s;
        let gap = (12.0 * s) as i32;
        let (wi, hi, mi) = (w as i32, h as i32, m as i32);
        let center_x = (p.mon_left + p.mon_right) / 2 - wi / 2;
        // Posição final e de que lado o aviso entra (+1: de baixo, -1: de cima).
        let (x, y, dir) = match self.cfg.osd_position {
            OsdPosition::Bottom if p.taskbar_bottom_edge => (center_x, p.taskbar_top - hi + mi - (20.0 * s) as i32, 1),
            OsdPosition::Bottom => (center_x, p.mon_bottom - hi + mi - (60.0 * s) as i32, 1),
            OsdPosition::Center => (center_x, (p.mon_top + p.mon_bottom) / 2 - hi / 2, 1),
            OsdPosition::Top => (center_x, p.mon_top + (40.0 * s) as i32 - mi, -1),
            OsdPosition::AbovePlayer => {
                let x = p.x + p.w / 2 - wi / 2;
                if p.taskbar_bottom_edge { (x, p.taskbar_top - hi + mi - gap, 1) } else { (x, p.y + p.h + gap - mi, -1) }
            }
        };
        // Ajuste fino do usuário; nunca sai do monitor.
        let x = (x + (self.cfg.osd_offset_x as f32 * s) as i32).clamp(p.mon_left - mi, p.mon_right - wi + mi);
        let y = (y + (self.cfg.osd_offset_y as f32 * s) as i32).clamp(p.mon_top - mi, p.mon_bottom - hi + mi);
        let (slide, zoom) = match self.cfg.osd_anim {
            OsdAnim::Slide => ((1.0 - e) * 18.0 * s, 1.0),
            OsdAnim::Zoom => (0.0, 0.88 + 0.12 * e),
            OsdAnim::Fade => (0.0, 1.0),
        };

        // Acrílico: o que está atrás do cartão na posição final.
        let backdrop = if ui::osd_wants_backdrop(&self.cfg) {
            let (cw, ch) = ui::osd_card(s, &self.cfg);
            self.osd.backdrop((x + mi, y + mi, cw.round() as i32, ch.round() as i32), ui::osd_blur_px(&self.cfg, s), now, true)
        } else {
            None
        };

        self.text.set_scale(s);
        Surface::ensure(&mut self.osd.surface, w as i32, h as i32);
        let Some(mut surf) = self.osd.surface.take() else { return true };
        {
            let th = ui::osd_theme(&self.cfg, &self.colors);
            let (name, num, on) = self.osd_key;
            if zoom < 0.999 {
                // Zoom: desenha em tamanho normal e reduz a partir do centro.
                let (sw, sh) = (surf.w as usize, surf.h as usize);
                let mut px = std::mem::take(&mut self.osd_tmp);
                px.clear();
                px.resize(sw * sh, 0);
                ui::draw_osd(&mut Canvas::new(sw, sh, &mut px), &mut self.text, &self.cfg, &self.colors, &th, s, name, num, on, t, backdrop.as_deref());
                let img = Image::plain(sw, sh, px);
                let (zw, zh) = (sw as f32 * zoom, sh as f32 * zoom);
                let mut cv = surf.canvas();
                cv.clear();
                cv.draw_image(RectF::new((sw as f32 - zw) / 2.0, (sh as f32 - zh) / 2.0, zw, zh), &img, 0.0, 1.0);
                self.osd_tmp = img.px;
            } else {
                let mut cv = surf.canvas();
                cv.clear();
                ui::draw_osd(&mut cv, &mut self.text, &self.cfg, &self.colors, &th, s, name, num, on, t, backdrop.as_deref());
            }
        }
        surf.present_at(self.osd.hwnd, x, y as f32 + dir as f32 * slide, e);
        self.osd.surface = Some(surf);
        self.osd.show(false);
        true
    }

    // ------------------------------------------------------------ entrada

    /// Pede para procurar os botões de aleatório/repetir na página do player
    /// (só nos players sem esses controles pelo Windows). `force`: mesmo que a
    /// música não tenha mudado (o card acabou de abrir: relê o repetir).
    fn probe_web(&mut self, force: bool) {
        if !self.web_needed {
            return;
        }
        let key = (self.media.aumid.clone(), self.media.title.clone());
        if !force && self.web_probed.as_ref() == Some(&key) {
            return;
        }
        self.web_probed = Some(key.clone());
        self.shared.send_web(WebCmd::Probe { aumid: key.0, title: key.1 });
    }

    fn open_flyout(&mut self, now: Instant) {
        self.probe_web(true);
        self.flyout_open = true;
        self.flyout_last_hover = now;
        self.popup_start = None;
        self.popup_wait = None;
    }

    fn frac(x: f32, track: Option<(f32, f32)>) -> Option<f32> {
        let (x0, x1) = track?;
        Some(((x - x0) / (x1 - x0)).clamp(0.0, 1.0))
    }

    fn process_input(&mut self, now: Instant) -> bool {
        let events: Vec<(Win, Ev)> = EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()));
        if events.is_empty() {
            return false;
        }
        self.last_input = Some(now);
        let s = self.scale();
        let wl = self.widget_layout().unwrap_or_default();
        let cl = self.card_layout();
        for (win, ev) in events {
            if win == Win::Widget && self.widget_drag_event(ev, s) {
                continue;
            }
            // Card deslizando por trás da barra do topo: a janela começa
            // algumas linhas para dentro dele.
            let ev = if win == Win::Flyout { ev.shifted(self.flyout_src_y as f32) } else { ev };
            let hit_at = |x: f32, y: f32| match win {
                Win::Widget => wl.hit(x, y),
                Win::Flyout => cl.hit(x, y),
            };
            match ev {
                Ev::Move(x, y, _) => {
                    if win == Win::Flyout {
                        self.flyout_last_hover = now;
                        self.mouse_f = (x, y);
                        // Atalho apertado e o mouse andou: vira arrasto (reordena).
                        if let Some((i, x0)) = self.launch_press
                            && self.drag.is_none()
                            && (x - x0).abs() > 5.0 * s
                        {
                            self.drag = Some(Hit::Launch(i));
                        }
                    }
                    match self.drag {
                        Some(Hit::Launch(_)) => self.drag_x = x,
                        Some(Hit::MixVol(i)) => {
                            if let (Some(v), Some(key)) = (Self::frac(x, cl.mix_track(i as usize, s)), self.mix_drag.clone()) {
                                self.set_mix(&key, Some(v), None, now);
                            }
                        }
                        Some(Hit::Vol) => {
                            if let Some(v) = Self::frac(x, cl.vol_track(s)) {
                                self.volume.set(v);
                            }
                        }
                        Some(Hit::Seek) => self.seek_preview = Self::frac(x, cl.seek_track(s)),
                        _ => match win {
                            Win::Widget => self.hover_w = hit_at(x, y),
                            Win::Flyout => self.hover_f = hit_at(x, y).or(Some(Hit::Info)),
                        },
                    }
                }
                Ev::Leave => {
                    if self.drag.is_none() {
                        match win {
                            Win::Widget => self.hover_w = None,
                            Win::Flyout => self.hover_f = None,
                        }
                    }
                }
                Ev::Down(x, y, _) => {
                    let h = hit_at(x, y);
                    self.pressed = h.map(|h| (win, h));
                    // Apertou: a dica some (e só volta depois de o mouse sair).
                    if let Some(t) = &mut self.tip {
                        t.2 = true;
                    }
                    if win == Win::Flyout {
                        match h {
                            Some(Hit::Vol) => {
                                self.drag = Some(Hit::Vol);
                                if let Some(v) = Self::frac(x, cl.vol_track(s)) {
                                    self.volume.set(v);
                                }
                            }
                            Some(Hit::Seek) if self.media.can_seek => {
                                self.drag = Some(Hit::Seek);
                                self.seek_preview = Self::frac(x, cl.seek_track(s));
                            }
                            Some(Hit::Launch(i)) => {
                                self.launch_press = Some((i, x));
                                self.drag_x = x;
                            }
                            Some(Hit::MixVol(i)) => {
                                if let Some((key, _, _)) = self.mix_row(i as usize) {
                                    self.drag = Some(Hit::MixVol(i));
                                    self.mix_drag = Some(key.clone());
                                    if let Some(v) = Self::frac(x, cl.mix_track(i as usize, s)) {
                                        self.set_mix(&key, Some(v), None, now);
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Ev::Up(x, y, _) => {
                    let up = hit_at(x, y);
                    self.launch_press = None;
                    if let Some(key) = self.mix_drag.take() {
                        // O valor solto vale por mais um tempo, até a thread alcançar.
                        if let Some(h) = self.mix_hold.iter_mut().find(|h| h.key == key) {
                            h.at = now;
                        }
                    }
                    match self.drag.take() {
                        Some(Hit::Launch(i)) => self.drop_launcher(i, &cl.launch, x),
                        Some(Hit::Seek) => {
                            if let Some(f) = self.seek_preview.take() {
                                let secs = f as f64 * self.media.dur;
                                self.seek_pending = Some((secs, now));
                                self.shared.send_media(MediaCmd::Seek(secs));
                            }
                        }
                        Some(_) => {}
                        None => {
                            if let (Some(u), Some((pw, ph))) = (up, self.pressed) {
                                if pw == win && ph == u {
                                    self.click(win, u, now);
                                }
                            }
                        }
                    }
                    self.pressed = None;
                }
                Ev::Wheel(d) => match self.hover_f {
                    Some(Hit::MixVol(i)) if win == Win::Flyout => {
                        if let Some((key, v, _)) = self.mix_row(i as usize) {
                            self.set_mix(&key, Some(((v + d as f32 / 120.0 * 0.04) * 50.0).round() / 50.0), None, now);
                        }
                    }
                    // Sobre a lista do mixer (fora dos sliders): rola, uma linha por "clique".
                    _ if win == Win::Flyout && cl.mixer_open > 0.5 && cl.mixer_scroll_max > 0.0 && cl.mixer_list.contains(self.mouse_f.0, self.mouse_f.1) => {
                        self.mix_scroll_to = (self.mix_scroll_to - d as f32 / 120.0 * 36.0).clamp(0.0, cl.mixer_scroll_max);
                    }
                    _ => self.volume.step(d as f32 / 120.0 * 0.02),
                },
                // O navegador pegou o foco por um instante ao apertar o botão da
                // página (aleatório/repetir): o card continua aberto.
                Ev::Deactivate(to) if self.web_click.is_some_and(|t| now - t < Duration::from_secs(3)) && self.player_took_focus(to) => {}
                Ev::Deactivate(_) | Ev::Escape => {
                    if self.drag.is_none() {
                        self.flyout_open = false;
                    }
                }
                // Captura perdida no meio de um arrasto: termina sem aplicar o
                // que dependia de soltar (pular, mudar a ordem dos atalhos); o
                // volume já foi aplicado enquanto arrastava.
                Ev::CaptureLost => {
                    if self.drag.take().is_some() {
                        self.seek_preview = None;
                    }
                    if let Some(key) = self.mix_drag.take()
                        && let Some(h) = self.mix_hold.iter_mut().find(|h| h.key == key)
                    {
                        h.at = now;
                    }
                    self.launch_press = None;
                    self.pressed = None;
                }
            }
        }
        true
    }

    fn click(&mut self, win: Win, hit: Hit, now: Instant) {
        let m = self.media.clone();
        match hit {
            Hit::Info if win == Win::Widget => {
                if self.flyout_open {
                    self.flyout_open = false;
                } else {
                    self.open_flyout(now);
                }
            }
            Hit::Prev if m.can_prev => {
                self.icons.kick(Hit::Prev);
                self.shared.send_media(MediaCmd::Previous);
            }
            Hit::Next if m.can_next => {
                self.icons.kick(Hit::Next);
                self.shared.send_media(MediaCmd::Next);
            }
            Hit::Play if m.can_toggle => {
                let playing = self.play_pending.resolve(m.playing);
                self.play_pending.set(!playing);
                self.shared.send_media(MediaCmd::PlayPause);
            }
            // Navegador: aperta o botão da própria página do player.
            // O aleatório da página liga e desliga: a bolinha muda na hora e
            // depois segue a cor do botão lida na página.
            Hit::Shuffle if m.web_shuffle => {
                self.icons.kick(Hit::Shuffle);
                let on = !self.shuffle_pending.resolve(m.shuffle);
                self.shuffle_pending.set(on);
                self.web_click = Some(now);
                self.shared.send_web(WebCmd::Shuffle { aumid: m.aumid.clone(), title: m.title.clone() });
            }
            Hit::Repeat if m.web_repeat => {
                let next = crate::webplayer::next_repeat(self.repeat_pending.resolve(m.repeat));
                self.repeat_pending.set(next);
                self.web_click = Some(now);
                self.shared.send_web(WebCmd::Repeat { aumid: m.aumid.clone(), title: m.title.clone() });
            }
            Hit::Shuffle if m.can_shuffle => {
                let on = !self.shuffle_pending.resolve(m.shuffle);
                self.shuffle_pending.set(on);
                self.shared.send_media(MediaCmd::Shuffle(on));
            }
            Hit::Repeat if m.can_repeat => {
                // Ciclo igual ao Spotify: desligado -> playlist -> música -> desligado.
                let next = match self.repeat_pending.resolve(m.repeat) {
                    0 => 2,
                    2 => 1,
                    _ => 0,
                };
                self.repeat_pending.set(next);
                self.shared.send_media(MediaCmd::Repeat(next));
            }
            // O player não deixa (navegadores): traz o player para a frente,
            // para usar o botão dele. Sem achar a janela, explica no card.
            Hit::Shuffle | Hit::Repeat => {
                if crate::launchers::focus_player(&m.aumid, &m.title) {
                    self.flyout_open = false;
                } else {
                    if !self.flyout_open {
                        self.open_flyout(now);
                    }
                    self.hint = Some((now, tr("Este player não deixa mudar isso pelo Windows")));
                }
            }
            Hit::VolBtn => self.volume.toggle_mute(),
            // Selo do app: traz o player para a frente (a dica diz qual é).
            Hit::Source => {
                if crate::launchers::focus_player(&m.aumid, &m.title) {
                    self.flyout_open = false;
                }
            }
            // Mostra ou esconde a letra na tela; o card continua aberto.
            Hit::Lyrics => {
                self.shared.update_config(|c| c.lyrics.show = !c.lyrics.show);
                self.flyout_last_hover = now;
            }
            Hit::MixToggle => {
                let open = !self.mixer_open;
                self.set_mixer(open);
                self.flyout_last_hover = now;
            }
            Hit::MixDevice => self.pick_output(now),
            Hit::MixMute(i) => {
                if let Some((key, _, m)) = self.mix_row(i as usize) {
                    self.set_mix(&key, None, Some(!m), now);
                }
            }
            // Abre o app de música e fecha o card (a janela do app aparece).
            Hit::Launch(i) => {
                if let Some(app) = self.apps.get(i as usize) {
                    log::info(&format!("abrindo {} ({})", app.name, app.id));
                    crate::launchers::open(&app.id);
                }
                self.flyout_open = false;
            }
            _ => {}
        }
    }

    /// Arrastar o widget pela barra. Devolve `true` quando o evento foi do
    /// arrasto (não vira clique nem mexe no "mouse em cima").
    fn widget_drag_event(&mut self, ev: Ev, s: f32) -> bool {
        match ev {
            Ev::Down(_, _, sx) => {
                // Só com a barra na horizontal: na vertical (Windows 10) não há
                // limites calculados e o widget pularia para o canto.
                if let Some(p) = self.placement.filter(|p| self.cfg.widget_drag && p.horizontal) {
                    self.wdrag = Some(WidgetDrag { cursor0: sx, x0: p.x, dx: 0, active: false });
                }
                false
            }
            Ev::Move(_, _, sx) => {
                let Some(d) = self.wdrag.as_mut() else { return false };
                d.dx = sx - d.cursor0;
                if !d.active && d.dx.abs() as f32 > 6.0 * s {
                    d.active = true;
                    self.pressed = None;
                    self.flyout_open = false;
                    self.popup_start = None;
                }
                d.active
            }
            Ev::Up(_, _, sx) => {
                let Some(mut d) = self.wdrag.take() else { return false };
                d.dx = sx - d.cursor0;
                if !d.active {
                    return false;
                }
                self.pressed = None;
                if let Some(p) = self.placement {
                    let x = (d.x0 + d.dx).clamp(p.min_x, p.max_x.max(p.min_x));
                    let off = (((x - p.base_x) as f32) / p.scale).round() as i32;
                    log::info(&format!("widget arrastado para x={x} (deslocamento {off})"));
                    self.shared.update_config(|c| c.offset = off.clamp(-4000, 4000));
                    self.last_layout = None;
                }
                true
            }
            Ev::Leave => self.wdrag.is_some_and(|d| d.active),
            // Captura perdida: o widget volta para onde estava (nada é gravado).
            Ev::CaptureLost => {
                let was = self.wdrag.take().is_some_and(|d| d.active);
                if was {
                    self.pressed = None;
                    self.last_layout = None;
                }
                was
            }
            _ => false,
        }
    }

    /// Solta o atalho `i` arrastado na linha do card: muda a ordem e grava.
    fn drop_launcher(&mut self, i: u8, slots: &[RectF], x: f32) {
        let Some(app) = self.apps.get(i as usize).cloned() else { return };
        let to = ui::launch_drop_slot(&slots[..slots.len().min(self.apps.len())], x);
        if to == i as usize {
            return;
        }
        let found = self.shared.launchers.lock().unwrap().clone();
        let all = crate::launchers::arranged(&found, &self.cfg);
        let Some(full) = crate::launchers::full_index(&all, to) else { return };
        let order = crate::launchers::moved(&all, &app.id, full);
        let (_, hidden) = crate::launchers::lists_of(&all);
        log::info(&format!("atalho {} movido para a posição {}", app.name, to + 1));
        self.shared.update_config(|c| {
            c.launcher_order = order;
            c.launcher_hidden = hidden;
        });
    }

    // ------------------------------------------------------------ card expandido

    /// Desenha o card (abrindo, aberto ou fechando). Devolve se ele precisa
    /// de quadros seguidos (animação, barras tocando); parado, só é
    /// redesenhado quando algo nele muda.
    fn update_flyout(&mut self, now: Instant, dt: f32, placement: Option<Placement>, pb: Playback, live_bars: bool) -> bool {
        self.flyout_decorative = false;
        let opening = self.flyout_open && placement.is_some();
        self.flyout_anim.step(opening, dt, self.cfg.card_anim, self.cfg.anim_speed, Which::Card);
        let Some(p) = placement.filter(|_| self.flyout_anim.v > 0.0) else {
            if self.flyout.shown {
                ui::forget_layers(ui::LayerTag::Card);
            }
            self.flyout.hide();
            self.hover_f = None;
            self.flyout_anim = anim::Toggle::default();
            self.flyout_tmp = Vec::new();
            self.flyout_src_y = 0;
            self.flyout_open = false;
            self.flyout_box = None;
            self.flyout_sig = None;
            // O card fechou: o mixer fecha junto (abre recolhido da próxima vez).
            self.set_mixer(false);
            self.mixer_anim = 0.0;
            self.vol_fill = 0.0;
            self.mix_fill.clear();
            self.mix_hold.clear();
            self.mix_drag = None;
            self.mix_view = Default::default();
            self.mix_view_key = None;
            return false;
        };
        // Mixer abrindo/fechando: o card cresce ou encolhe junto.
        let target = if self.mixer_open && self.cfg.card_mixer { 1.0 } else { 0.0 };
        self.mixer_anim += (target - self.mixer_anim).clamp(-dt / 0.24, dt / 0.24);
        self.keep_mix_order();
        // Barras de volume: sobem e descem suaves até o valor (arrastando, na
        // hora); enchem ao abrir o card ou o mixer e esvaziam ao fechar.
        let drag_key = self.mix_drag.clone();
        self.mix_hold.retain(|h| now - h.at < MIX_HOLD || drag_key.as_deref() == Some(&h.key));
        let k = 1.0 - (-dt / 0.07).exp();
        let ease = |cur: &mut f32, target: f32, snap: bool| -> bool {
            if snap || (target - *cur).abs() < 0.002 {
                *cur = target;
                false
            } else {
                *cur += (target - *cur) * k;
                true
            }
        };
        let vol_target = if opening && !pb.muted { pb.volume } else { 0.0 };
        let mut fills_moving = ease(&mut self.vol_fill, vol_target, self.drag == Some(Hit::Vol));
        // O mixer só é copiado quando algo nele muda (e só com ele à vista).
        if self.cfg.card_mixer && (self.mixer_open || self.mixer_anim > 0.0) {
            let key = (self.shared.mixer_version.load(Ordering::Relaxed), self.mix_hold.len(), self.mix_order.len());
            if self.mix_view_key != Some(key) {
                self.mix_view = self.mixer_view();
                self.mix_view_key = Some(key);
            }
        }
        let mix_on = opening && self.mixer_open;
        let mut fill = std::mem::take(&mut self.mix_view.fill);
        fill.clear();
        for a in &self.mix_view.apps {
            let target = if mix_on && !a.muted { a.volume } else { 0.0 };
            let i = match self.mix_fill.iter().position(|(k, _)| *k == a.key) {
                Some(i) => i,
                None => {
                    self.mix_fill.push((a.key.clone(), 0.0));
                    self.mix_fill.len() - 1
                }
            };
            fills_moving |= ease(&mut self.mix_fill[i].1, target, drag_key.as_deref() == Some(&a.key));
            fill.push(self.mix_fill[i].1);
        }
        let apps = &self.mix_view.apps;
        self.mix_fill.retain(|(k, _)| apps.iter().any(|a| &a.key == k));
        self.mix_view.fill = fill;
        fills_moving |= ease(&mut self.mix_scroll, self.mix_scroll_to, false);
        // Trocar a saída de áudio falhou: aviso discreto no card.
        let failed = self.shared.output_failed.load(Ordering::Relaxed);
        if failed != self.out_failed_seen {
            self.out_failed_seen = failed;
            self.hint = Some((now, tr("Não deu para trocar a saída de áudio")));
        }
        // Dica da setinha do mixer e do botão da letra: quase na hora (um quarto de segundo em cima).
        let tip_hit = self.hover_f.filter(|h| matches!(h, Hit::MixToggle | Hit::Lyrics | Hit::Source) && self.drag.is_none());
        match (tip_hit, self.tip) {
            (Some(h), Some((t, _, _))) if t == h => {}
            (Some(h), _) => self.tip = Some((h, now, false)),
            (None, _) => self.tip = None,
        }
        let tip_a = match self.tip {
            Some((_, t0, false)) => (((now - t0).as_secs_f32() - 0.25) / 0.12).clamp(0.0, 1.0),
            _ => 0.0,
        };
        let tip_moving = matches!(self.tip, Some((_, _, false))) && tip_a < 1.0;
        let s = p.scale;
        let l = self.card_layout();
        let m = ui::SHADOW_MARGIN * s;
        let wl = WLayout::build_for(s, p.h as f32, &self.cfg, self.panel, self.viz, self.bar_launchers(), self.bar_toggles());
        let anchor = p.x + wl.art.map(|a| a.x as i32).unwrap_or(0) - m as i32 - (6.0 * s) as i32;
        let x = anchor.clamp(p.mon_left - m as i32 + (8.0 * s) as i32, p.mon_right - l.w as i32 + m as i32 - (8.0 * s) as i32);
        let y = if p.taskbar_bottom_edge { p.taskbar_top - (l.h - m) as i32 - (10.0 * s) as i32 } else { p.y + p.h + (10.0 * s) as i32 - m as i32 };
        self.flyout_box = Some((x, y, l.w.round() as i32, l.h.round() as i32));
        // Como ele está agora na animação de abrir/fechar (o estilo escolhido).
        let edge = bar_edge(&p);
        let travel = travel_to(edge, p.taskbar_bottom_edge, y as f32 + l.card.y, y as f32 + l.card.bottom(), s);
        let pose = self.flyout_anim.pose(self.cfg.card_anim, Which::Card, Ctx { bar_below: p.taskbar_bottom_edge, travel });
        let wy = y as f32 + pose.dy * s;
        // Parado (aberto, sem animação): só redesenha se algo mudou.
        let hint_on = self.hint.is_some_and(|(t, _)| (now - t).as_secs_f32() < 2.8);
        let mixer_moving = self.mixer_anim > 0.0 && self.mixer_anim < 1.0;
        // O que pede o card inteiro a cada quadro; as mini barras sozinhas não.
        let moving = self.flyout_anim.moving() || hint_on || mixer_moving || fills_moving || tip_moving || (self.cfg.icon_anim && self.icons.running());
        self.flyout_decorative = live_bars && !moving;
        let sig = FlyoutSig {
            place: (x, y, l.w.round() as i32, l.h.round() as i32),
            media: self.media_version,
            cfg: self.cfg_version,
            colors: self.last_colors.elapsed().as_secs() / 30,
            hover: self.hover_f,
            pressed: self.pressed,
            drag: self.drag,
            drag_x: self.drag_x.round() as i32,
            seek: self.seek_preview.map(|v| (v * 1000.0) as i32),
            playing: pb.playing,
            shuffle: pb.shuffle,
            repeat: pb.repeat,
            clock: pb.pos as i64,
            volume: ((pb.volume * 1000.0) as u16, pb.muted),
            mixer: (self.shared.mixer_version.load(Ordering::Relaxed), (self.mixer_anim * 1000.0) as u16),
            tip: (tip_a * 255.0) as u8,
        };
        if !moving && self.flyout.shown && self.flyout_sig == Some(sig) {
            // Parado, com as barras tocando: até ~30 quadros por segundo, cada
            // um só com a área delas (o card inteiro custava ~5 ms a 2x).
            if live_bars && now - self.bars_frame >= Duration::from_millis(33) && self.redraw_card_bars(x, wy, pose.alpha, s) {
                self.bars_frame = now;
            }
            if live_bars && now - self.bars_frame < Duration::from_millis(33) {
                return false;
            }
            if !live_bars {
                return false;
            }
        }
        self.bars_frame = now;
        self.flyout_sig = Some(sig);
        // Acrílico: captura antes de o card aparecer (o card tem o foco: escondê-lo
        // para recapturar o fecharia, então mudanças com ele aberto usam a mesma imagem).
        let backdrop = if ui::card_wants_backdrop(&self.cfg) {
            let c = l.card;
            let rect = (x + c.x.round() as i32, y + c.y.round() as i32, c.w.round() as i32, c.h.round() as i32);
            self.flyout.backdrop(rect, ui::glass_blur_px(&self.cfg, s), now, false)
        } else {
            None
        };

        self.text.set_scale(s);
        let t_draw = crate::stats::enabled().then(Instant::now);
        Surface::ensure(&mut self.flyout.surface, l.w.round() as i32, l.h.round() as i32);
        let Some(mut surf) = self.flyout.surface.take() else { return true };
        let theme = ui::card_theme(&self.cfg, &self.colors, &self.media);
        {
            let pressed = self.pressed.filter(|(w, _)| *w == Win::Flyout).map(|(_, h)| h);
            let launchers = self.apps.clone();
            let f = ui::CardFrame {
                cfg: &self.cfg,
                colors: &self.colors,
                media: &self.media,
                theme,
                it: Interact {
                    hover: self.hover_f,
                    pressed,
                    drag: self.drag,
                    drag_x: self.drag_x,
                    fx: self.icons.fx(self.cfg.icon_anim),
                    vol_fill: Some(self.vol_fill),
                    tip: tip_a,
                    ..Default::default()
                },
                pb,
                s,
                backdrop: backdrop.as_deref(),
                hint: self.hint.and_then(|(t, msg)| {
                    let k = (now - t).as_secs_f32();
                    (k < 2.8).then(|| (msg, (1.0 - (k - 2.4) / 0.4).clamp(0.0, 1.0)))
                }),
                launchers: &launchers,
                viz: self.cfg.card_viz.then_some(&self.analyzer.values[..]),
                mixer: self.cfg.card_mixer.then_some(&self.mix_view),
            };
            if pose.transforms() {
                // Escalado/com brilho: desenha parado à parte e compõe com a pose.
                let art_cx = p.x as f32 + wl.art.map(|a| a.cx()).unwrap_or(p.w as f32 / 2.0);
                let st = Stage { body: l.card, radius: l.radius, anchor_x: art_cx - x as f32, bar_below: p.taskbar_bottom_edge, accent: theme.accent, s };
                let mut tmp = std::mem::take(&mut self.flyout_tmp);
                posed(&mut surf, &mut tmp, &st, &pose, |cv| ui::draw_card(cv, &mut self.text, &l, &f));
                self.flyout_tmp = tmp;
            } else {
                let mut cv = surf.canvas();
                cv.clear();
                ui::draw_card(&mut cv, &mut self.text, &l, &f);
            }
        }
        if !self.flyout_anim.moving() {
            // Parado: o buffer da escala não fica ocupando memória.
            self.flyout_tmp = Vec::new();
        }
        let clip = pose.clip.then_some((edge, p.taskbar_bottom_edge));
        let t_present = t_draw.map(|_| Instant::now());
        self.flyout_src_y = surf.present_clipped(self.flyout.hwnd, x, wy, pose.alpha, clip);
        if let (Some(a), Some(b)) = (t_draw, t_present) {
            crate::stats::frame("card", b - a, b.elapsed());
        }
        self.flyout.surface = Some(surf);
        self.flyout.show(true);
        moving
    }

    // ------------------------------------------------------------ "A seguir"

    fn start_popup(&mut self, now: Instant) {
        self.popup_start = Some(now);
        self.popup_pos = None;
        self.popup.hide();
    }

    /// Onde o "A seguir" fica: acima da música na barra ou, com o card aberto,
    /// empilhado acima (ou abaixo, com a barra no topo) dele. Devolve (x, y,
    /// sentido, borda): ao deslizar, ele sai de trás da barra ou do card.
    fn popup_home(&self, p: &Placement, w: f32, h: f32) -> (i32, i32, i32, i32) {
        let s = p.scale;
        let m = ui::SHADOW_MARGIN * s;
        let gap = 10.0 * s;
        let wl = WLayout::build_for(s, p.h as f32, &self.cfg, self.panel, self.viz, self.bar_launchers(), self.bar_toggles());
        let anchor = p.x + wl.art.map(|a| a.x as i32).unwrap_or(0) - m as i32 - (6.0 * s) as i32;
        let x = anchor.clamp(p.mon_left - m as i32 + (8.0 * s) as i32, p.mon_right - w as i32 + m as i32 - (8.0 * s) as i32);
        let (y, dir, edge) = match (self.flyout_box, p.taskbar_bottom_edge) {
            (Some((_, fy, _, _)), true) => ((fy as f32 + m - gap - (h - m)) as i32, 1, fy + m as i32),
            (Some((_, fy, _, fh)), false) => ((fy as f32 + fh as f32 - m + gap - m) as i32, -1, fy + fh - m as i32),
            (None, true) => (p.taskbar_top - (h - m) as i32 - gap as i32, 1, bar_edge(p)),
            (None, false) => (p.y + p.h + gap as i32 - m as i32, -1, bar_edge(p)),
        };
        let y = y.clamp(p.mon_top - m as i32, p.mon_bottom - h as i32 + m as i32);
        (x, y, dir, edge)
    }

    fn update_popup(&mut self, now: Instant, placement: Option<Placement>) -> bool {
        let Some(start) = self.popup_start else {
            // Dispensado (ex.: o card foi aberto): some na hora, sem ficar congelado.
            self.popup.hide();
            return false;
        };
        let total = self.cfg.popup_secs.max(2) as f32 + 0.5;
        let t = (now - start).as_secs_f32();
        let Some(p) = placement.filter(|_| t < total) else {
            self.popup_start = None;
            self.popup_pos = None;
            self.popup_tmp = Vec::new();
            ui::forget_layers(ui::LayerTag::UpNext);
            self.popup.hide();
            return false;
        };
        let s = p.scale;
        let (w, h) = ui::upnext_size(s);
        // A posição é fixada quando o cartão aparece (não pula se o card fechar).
        let (x, y, dir, edge) = match self.popup_pos {
            Some(v) => v,
            None => {
                let v = self.popup_home(&p, w, h);
                self.popup_pos = Some(v);
                v
            }
        };
        // Entra e sai no estilo do card (o "Suave" com o ritmo de sempre dele).
        let body = ui::upnext_card(s);
        let below = dir > 0;
        let travel = travel_to(edge, below, y as f32 + body.y, y as f32 + body.bottom(), s);
        let pose = anim::timed_pose(self.cfg.card_anim, self.cfg.anim_speed, Which::UpNext, t, total, Ctx { bar_below: below, travel });
        let backdrop = if ui::card_wants_backdrop(&self.cfg) {
            let c = ui::upnext_card(s);
            let rect = (x + c.x.round() as i32, y + c.y.round() as i32, c.w.round() as i32, c.h.round() as i32);
            self.popup.backdrop(rect, ui::glass_blur_px(&self.cfg, s), now, false)
        } else {
            None
        };

        self.text.set_scale(s);
        Surface::ensure(&mut self.popup.surface, w as i32, h as i32);
        let Some(mut surf) = self.popup.surface.take() else { return true };
        {
            let th = ui::card_theme(&self.cfg, &self.colors, &self.media);
            let (cfg, colors, media) = (&self.cfg, &self.colors, &self.media);
            let draw = |cv: &mut Canvas, tr: &mut TextRenderer| ui::draw_upnext(cv, tr, cfg, colors, media, &th, s, t, total, backdrop.as_deref());
            if pose.transforms() {
                let wl = WLayout::build_for(s, p.h as f32, cfg, self.panel, self.viz, self.bar_launchers(), self.bar_toggles());
                let art_cx = p.x as f32 + wl.art.map(|a| a.cx()).unwrap_or(p.w as f32 / 2.0);
                let st = Stage { body, radius: cfg.corners.radius() * s, anchor_x: art_cx - x as f32, bar_below: below, accent: th.accent, s };
                let mut tmp = std::mem::take(&mut self.popup_tmp);
                posed(&mut surf, &mut tmp, &st, &pose, |cv| draw(cv, &mut self.text));
                self.popup_tmp = tmp;
            } else {
                self.popup_tmp = Vec::new();
                let mut cv = surf.canvas();
                cv.clear();
                draw(&mut cv, &mut self.text);
            }
        }
        // Atrás da barra ou do card só passa quem desliza; o mouse não pega
        // neste cartão, então o recorte do topo não importa aqui.
        let clip = pose.clip.then_some((edge, below));
        surf.present_clipped(self.popup.hwnd, x, y as f32 + pose.dy * s, pose.alpha, clip);
        self.popup.surface = Some(surf);
        self.popup.show(false);
        true
    }
}

/// Borda da barra de tarefas do lado dos cartões (y da tela): o topo dela,
/// com a barra embaixo; a base, com ela no topo.
fn bar_edge(p: &Placement) -> i32 {
    if p.taskbar_bottom_edge {
        p.taskbar_top
    } else {
        // O widget fica 4 px (lógicos) para dentro da borda de baixo da barra.
        p.y + p.h + (4.0 * p.scale).round() as i32
    }
}

/// Quanto (px lógicos) um cartão parado com o corpo em `top..bottom` (y da
/// tela) anda até sumir inteiro atrás de `edge`.
fn travel_to(edge: i32, below: bool, top: f32, bottom: f32, s: f32) -> f32 {
    (if below { edge as f32 - top } else { bottom - edge as f32 }).max(0.0) / s
}

/// Desenha um cartão com a escala e o brilho da pose na superfície: `draw`
/// desenha o cartão parado em `tmp` (reaproveitado durante a animação), que
/// é composto com a pose. Posição, recorte e opacidade ficam com a janela.
fn posed(surf: &mut Surface, tmp: &mut Vec<u32>, st: &Stage, pose: &Pose, draw: impl FnOnce(&mut Canvas)) {
    let (w, h) = (surf.w as usize, surf.h as usize);
    let mut px = std::mem::take(tmp);
    px.clear();
    px.resize(w * h, 0);
    draw(&mut Canvas::new(w, h, &mut px));
    let img = Image::plain(w, h, px);
    let mut cv = surf.canvas();
    cv.clear();
    anim::draw_posed(&mut cv, &img, 0.0, 0.0, st, &Pose { dy: 0.0, alpha: 1.0, clip: false, ..*pose }, None);
    *tmp = img.px;
}

fn same_art(a: &Option<Arc<Image>>, b: &Option<Arc<Image>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

#[cfg(test)]
mod present_cost {
    /// Mostrar a janela do card inteira contra só a área das barras (2x, card
    /// com o mixer aberto), numa janela fora da tela.
    /// `cargo test --release present_cost -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn present_cost() {
        use windows::Win32::Foundation::RECT;
        use windows::Win32::UI::WindowsAndMessaging::*;
        use windows::core::w;
        let (w, h) = (848, 1164);
        // SAFETY: classe do sistema ("STATIC") e textos `w!` estáticos, sem dado de
        // criação; a janela é desta thread e destruída no fim do teste.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("teste"),
                WS_POPUP,
                -6000,
                -6000,
                w,
                h,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        // SAFETY: `hwnd` foi criada na linha de cima, nesta thread.
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        let mut surf = super::Surface::new(w, h).unwrap();
        {
            let mut cv = surf.canvas();
            cv.fill_rrect(0.0, 0.0, w as f32, h as f32, 24.0, 0.95, [0.2, 0.1, 0.3]);
        }
        let dirty = RECT { left: 700, top: 60, right: 768, bottom: 110 };
        let n = 300;
        let cpu = || {
            let mut c = windows::Win32::Foundation::FILETIME::default();
            let (mut a, mut b, mut k, mut u) = (c, c, c, c);
            // SAFETY: GetCurrentThread é um pseudo-handle que sempre vale na própria
            // thread; os quatro FILETIME são locais e distintos.
            let _ = unsafe {
                windows::Win32::System::Threading::GetThreadTimes(windows::Win32::System::Threading::GetCurrentThread(), &mut a, &mut b, &mut k, &mut u)
            };
            c = k;
            ((c.dwHighDateTime as u64) << 32 | c.dwLowDateTime as u64) + ((u.dwHighDateTime as u64) << 32 | u.dwLowDateTime as u64)
        };
        surf.present(hwnd, -6000, -6000, 1.0);
        let (t, c0) = (std::time::Instant::now(), cpu());
        for _ in 0..n {
            surf.present(hwnd, -6000, -6000, 1.0);
        }
        let (full, full_cpu) = (t.elapsed().as_secs_f64() * 1000.0 / n as f64, (cpu() - c0) as f64 / 10_000.0 / n as f64);
        let (t, c0) = (std::time::Instant::now(), cpu());
        for _ in 0..n {
            surf.present_part(hwnd, -6000, -6000, 1.0, dirty);
        }
        let (part, part_cpu) = (t.elapsed().as_secs_f64() * 1000.0 / n as f64, (cpu() - c0) as f64 / 10_000.0 / n as f64);
        // SAFETY: a mesma janela do começo do teste, desta thread, destruída uma vez;
        // os `present` já voltaram e não guardam nada dela.
        let _ = unsafe { DestroyWindow(hwnd) };
        println!("janela {w}x{h}: inteira {full:.3} ms (CPU {full_cpu:.3} ms); só as barras {part:.3} ms (CPU {part_cpu:.3} ms)");
        println!("a 30 quadros/s: inteira {:.1}% de um núcleo; só as barras {:.2}%", full_cpu * 30.0 / 10.0, part_cpu * 30.0 / 10.0);
    }
}

#[cfg(test)]
mod tests {
    use super::mix_arrange;

    /// O `present` diz quando o quadro não apareceu (é o que segura a
    /// assinatura do widget): uma janela que não existe, e uma em camadas.
    #[test]
    fn superficie_so_com_tamanho_de_imagem() {
        use super::*;
        for (w, h) in [(0, 8), (8, 0), (-8, 8), (8, -8), (i32::MAX, 2), (65536, 65536)] {
            assert!(Surface::new(w, h).is_none(), "{w}x{h}");
        }
        assert_eq!(Surface::new(3, 5).unwrap().pixels().len(), 15);
    }

    #[test]
    fn present_diz_se_apareceu() {
        use super::*;
        let s = Surface::new(8, 8).unwrap();
        assert!(!s.present(HWND(std::ptr::null_mut()), 0, 0, 1.0), "sem janela");
        let h = create_window(Class::Test).unwrap();
        assert!(s.present(h, -6000, -6000, 1.0));
        // SAFETY: `h` foi criada por este teste, nesta thread, e só é destruída aqui; o
        // `present` seguinte usa o handle morto de propósito, o que é só erro da API.
        unsafe {
            let _ = DestroyWindow(h);
        }
        assert!(!s.present(h, -6000, -6000, 1.0), "janela destruída");
    }

    use crate::shared::MixApp;

    fn app(key: &str, system: bool) -> MixApp {
        MixApp { key: key.into(), name: key.into(), icon: None, volume: 1.0, muted: false, active: false, system }
    }

    fn keys(apps: &[MixApp]) -> Vec<&str> {
        apps.iter().map(|a| a.key.as_str()).collect()
    }

    /// Com o mixer aberto, as linhas não trocam de lugar quando a thread
    /// reordena (um app começou a tocar); app novo vai para o fim; os sons do
    /// sistema ficam em cima. Nenhum app é cortado (a lista rola).
    #[test]
    fn mixer_mantem_a_ordem_das_linhas() {
        let order: Vec<String> = ["system", "a", "b"].iter().map(|s| s.to_string()).collect();
        // A thread pôs "b" (que começou a tocar) e o novo "n" na frente.
        let mut apps = vec![app("n", false), app("b", false), app("system", true), app("a", false)];
        mix_arrange(&mut apps, &order);
        assert_eq!(keys(&apps), ["system", "a", "b", "n"]);
        let mut apps: Vec<MixApp> = (0..12).map(|i| app(&format!("p{i}"), false)).collect();
        apps.push(app("system", true));
        mix_arrange(&mut apps, &[]);
        assert_eq!((apps[0].key.as_str(), apps.len()), ("system", 13));
    }
}
