//! Geometria da barra de tarefas (Windows 10/11) e detecção de tela cheia.
//!
//! - `Shell_TrayWnd` é a barra de tarefas principal.
//! - `TrayNotifyWnd` (filho dela) continua expondo o retângulo da área de
//!   notificação no Windows 11, mesmo com a barra em XAML.
//! - Barra com ocultação automática: só mostramos o visualizador quando a barra
//!   está realmente na tela.

use crate::config::{Anchor, Config};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{CUIAutomation8, IUIAutomation, IUIAutomationElement, TreeScope_Descendants, UIA_AutomationIdPropertyId};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GW_HWNDPREV, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowRect, IsWindow,
};
use windows::core::{PCWSTR, w};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub scale: f32,
    pub visible: bool,
    /// Por que está escondido (diagnóstico).
    pub why_hidden: Option<&'static str>,
    /// Barra na horizontal (painel de mídia só aparece nesse caso).
    pub horizontal: bool,
    /// Borda superior da barra (para o cartão de "próxima música" subir a partir dela).
    pub taskbar_top: i32,
    pub taskbar_bottom_edge: bool,
    pub mon_left: i32,
    pub mon_right: i32,
    pub mon_top: i32,
    pub mon_bottom: i32,
    /// Onde o widget ficaria sem o deslocamento do usuário (para gravar o
    /// deslocamento depois de arrastar).
    pub base_x: i32,
    /// Até onde dá para arrastar sem cobrir o botão Iniciar nem a bandeja.
    pub min_x: i32,
    pub max_x: i32,
}

/// Mantém `x` (largura `w`) dentro de `[lo, hi]` e fora dos retângulos
/// `avoid` (vai para o lado mais perto de cada um, se couber).
fn keep_clear(mut x: i32, w: i32, lo: i32, hi: i32, avoid: &[(i32, i32)], margin: i32) -> i32 {
    x = x.clamp(lo, hi.max(lo));
    for &(l, r) in avoid {
        if l < x + w + margin && r + margin > x {
            let left = l - margin - w;
            let right = r + margin;
            let go_left = (x - left).abs() <= (right - x).abs();
            x = match (go_left && left >= lo, right <= hi) {
                (true, _) => left,
                (false, true) => right,
                _ if left >= lo => left,
                _ => x,
            };
        }
    }
    x
}

/// A barra de tarefas principal. Guardada por até 2 s: este caminho roda em
/// todo quadro do widget, e o `FindWindowW` olha todas as janelas. Uma barra
/// fechada (Explorer reiniciando) cai na hora pelo `IsWindow`, e o
/// `TaskbarCreated` (tray.rs) também a descarta.
pub fn taskbar_hwnd() -> Option<HWND> {
    let mut c = taskbar_cache().lock().unwrap_or_else(|e| e.into_inner());
    if let Some((h, at)) = *c {
        let hwnd = HWND(h as *mut core::ffi::c_void);
        // SAFETY: o HWND guardado é de outro processo (Explorer) e pode ter morrido; é
        // isso que a chamada pergunta, e qualquer valor serve.
        if at.elapsed() < Duration::from_secs(2) && unsafe { IsWindow(Some(hwnd)).as_bool() } {
            return Some(hwnd);
        }
    }
    // SAFETY: a classe é um `w!` estático e o título nulo quer dizer "qualquer"; sem
    // barra (Explorer reiniciando) é erro, e vira `None`.
    let found = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).ok() };
    *c = found.map(|h| (h.0 as isize, Instant::now()));
    found
}

fn taskbar_cache() -> &'static Mutex<Option<(isize, Instant)>> {
    static CACHE: Mutex<Option<(isize, Instant)>> = Mutex::new(None);
    &CACHE
}

/// Esquece a barra guardada (`TaskbarCreated`: uma barra nova nasceu).
pub fn forget_taskbar() {
    *taskbar_cache().lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn rect_of(hwnd: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    // SAFETY: `r` é local e só escrito na chamada. As janelas são de outros processos e
    // podem sumir: aí é erro, e sai `None`.
    unsafe { GetWindowRect(hwnd, &mut r).ok()? };
    Some(r)
}

fn intersect(a: &RECT, b: &RECT) -> RECT {
    RECT { left: a.left.max(b.left), top: a.top.max(b.top), right: a.right.min(b.right), bottom: a.bottom.min(b.bottom) }
}

/// `length` = largura desejada em pixels lógicos (96 DPI).
/// Folga entre a barra e o widget, em cima e embaixo. Numa barra fina (Windows
/// 10 com botões pequenos: 30 px) a folga cai pela metade, para o widget
/// aproveitar a altura que tem.
fn bar_pad(thickness: i32, scale: f32) -> i32 {
    let k = if (thickness as f32) < 36.0 * scale { 2.0 } else { 4.0 };
    (k * scale).round() as i32
}

/// Altura do widget numa barra horizontal de `thickness` px (a mesma conta de `compute`).
pub fn widget_height(thickness: i32, scale: f32) -> i32 {
    (thickness - 2 * bar_pad(thickness, scale)).max(8)
}

pub fn compute(cfg: &Config, length: i32) -> Option<Placement> {
    let tray = taskbar_hwnd()?;
    let tb = rect_of(tray)?;
    // SAFETY: só recebe o HWND por valor; se a barra fechou, devolve 0, tratado abaixo.
    let dpi = unsafe { GetDpiForWindow(tray) };
    let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };

    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: nada é lido nem escrito na nossa memória; com DEFAULTTOPRIMARY uma barra
    // que sumiu dá o monitor principal.
    let mon = unsafe { MonitorFromWindow(tray, MONITOR_DEFAULTTOPRIMARY) };
    // SAFETY: `mi` é local e o `cbSize` de cima diz que é um MONITORINFO (sem o nome
    // do dispositivo). Se falhar, fica zerado.
    let _ = unsafe { GetMonitorInfoW(mon, &mut mi) };
    let screen = mi.rcMonitor;

    let horizontal = (tb.right - tb.left) >= (tb.bottom - tb.top);
    let on = intersect(&tb, &screen);
    let thickness = if horizontal { tb.bottom - tb.top } else { tb.right - tb.left };
    let on_thickness = if horizontal { on.bottom - on.top } else { on.right - on.left };
    // Barra com ocultação automática recolhida: só uma faixa de ~2px fica visível.
    let mut visible = thickness > 0 && on_thickness * 2 >= thickness;
    let mut why_hidden = (!visible).then_some("barra de tarefas recolhida (ocultar automaticamente)");

    // SAFETY: classe `w!` estática, título nulo (qualquer) e busca do primeiro filho
    // (`None`); uma barra que fechou no meio é erro, que vira `None`.
    let notify =
        unsafe { FindWindowExW(Some(tray), None, w!("TrayNotifyWnd"), PCWSTR::null()).ok() }.and_then(rect_of).filter(|r| r.right > r.left && r.bottom > r.top);

    let pad = bar_pad(on_thickness, scale);
    let margin = (8.0 * scale).round() as i32;
    let length = (length as f32 * scale).round() as i32;
    let offset = (cfg.offset as f32 * scale).round() as i32;

    let (x, y, w, h);
    let (mut base_x, mut min_x, mut max_x) = (0, 0, 0);
    if horizontal {
        h = widget_height(on.bottom - on.top, scale);
        y = on.top + pad;
        w = length;
        let tray_left = notify.map(|n| n.left).unwrap_or(tb.right - (400.0 * scale) as i32);
        let base = match cfg.anchor {
            Anchor::BeforeTray => tray_left - margin - w,
            Anchor::Left => tb.left + margin,
        };
        // Deslocamento gravado ao arrastar = posição final - este ponto.
        base_x = base;
        // Nunca sobre a bandeja nem para fora da barra.
        (min_x, max_x) = (on.left + margin, tray_left - margin - w);
        let on_bar = |r: &RECT| r.top < tb.bottom && r.bottom > tb.top;
        let mut avoid = Vec::new();
        // Botão Iniciar: lido só depois que o widget foi arrastado para longe do
        // lugar de sempre (o lugar padrão nunca chega nele).
        if offset != 0 {
            if let Some(sr) = start_rect().filter(on_bar) {
                avoid.push((sr.left, sr.right));
            }
        }
        // Botão de Widgets do Windows (o do tempo): com a barra alinhada à
        // esquerda ele fica ao lado da bandeja; centralizada, no canto
        // esquerdo. Se ficaria por baixo do nosso, passa para o lado dele
        // (no lugar padrão, sempre para o lado de dentro da barra).
        let mut want = base + offset;
        if let Some(wr) = widgets_rect().filter(on_bar) {
            if offset == 0 && wr.left < base + w + margin && wr.right + margin > base {
                want = match cfg.anchor {
                    Anchor::BeforeTray => wr.left - margin - w,
                    Anchor::Left => wr.right + margin,
                };
            }
            avoid.push((wr.left, wr.right));
        }
        x = keep_clear(want, w, min_x, max_x, &avoid, margin);
    } else {
        w = (on.right - on.left - 2 * pad).max(8);
        x = on.left + pad;
        h = (length / 3).max(24);
        y = match cfg.anchor {
            Anchor::BeforeTray => match notify {
                Some(n) => n.top - margin - h,
                None => tb.bottom - (300.0 * scale) as i32 - h,
            },
            Anchor::Left => tb.top + margin,
        } + offset;
    }

    if cfg.hide_on_fullscreen {
        if let Some(why) = fullscreen_active(&screen) {
            visible = false;
            why_hidden = Some(why);
        }
    }

    Some(Placement {
        x,
        y,
        w,
        h,
        scale,
        visible,
        why_hidden,
        horizontal,
        taskbar_top: on.top,
        taskbar_bottom_edge: tb.top > screen.top + (screen.bottom - screen.top) / 2,
        mon_left: screen.left,
        mon_right: screen.right,
        mon_top: screen.top,
        mon_bottom: screen.bottom,
        base_x,
        min_x,
        max_x,
    })
}

// ---------------------------------------------------------------- botão Iniciar

/// Retângulo do botão Iniciar e quando foi lido.
static START: Mutex<Option<(Option<RECT>, Instant)>> = Mutex::new(None);

/// Botão Iniciar na barra (para o widget arrastado não ficar por cima dele).
/// Lido pela UI Automation numa thread só (criada no primeiro pedido, parada
/// esperando os outros), no máximo uma vez por minuto, e só quando alguém
/// pede (o widget saiu do lugar padrão).
pub fn start_rect() -> Option<RECT> {
    let mut g = START.lock().unwrap_or_else(|e| e.into_inner());
    let stale = g.as_ref().is_none_or(|(_, t)| t.elapsed() > Duration::from_secs(60));
    let cur = g.as_ref().and_then(|(r, _)| *r);
    if stale {
        // Marca como lido agora (evita vários pedidos ao mesmo tempo).
        *g = Some((cur, Instant::now()));
        drop(g);
        let _ = start_reader().lock().unwrap_or_else(|e| e.into_inner()).send(());
    }
    cur
}

/// A thread que lê o botão Iniciar: espera um pedido (sem gastar nada) e lê.
fn start_reader() -> &'static Mutex<std::sync::mpsc::Sender<()>> {
    static TX: std::sync::OnceLock<Mutex<std::sync::mpsc::Sender<()>>> = std::sync::OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let _ = std::thread::Builder::new().name("taskbar-start".into()).spawn(move || {
            // SAFETY: primeira linha da thread; o `uia` e os elementos são declarados depois.
            let _com = unsafe { crate::win::guard::ComInit::new(COINIT_MULTITHREADED) };
            crate::system::background_thread();
            // SAFETY: o COM desta thread foi iniciado (MTA) pelo `_com` acima, que cai
            // depois do `uia`; o CLSID é estático e o tipo pedido dá o IID certo.
            let uia = unsafe { CoCreateInstance::<_, IUIAutomation>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.ok();
            while rx.recv().is_ok() {
                let r = uia
                    .as_ref()
                    .and_then(|uia| find_on_taskbar(uia, &VARIANT::from("StartButton")))
                    // SAFETY: `e` acabou de ser achado nesta thread e é nosso até o fim da
                    // closure; o botão que sumiu do Explorer é um HRESULT de erro.
                    .and_then(|e| unsafe { e.CurrentBoundingRectangle() }.ok())
                    .filter(|r| r.right > r.left);
                *START.lock().unwrap_or_else(|e| e.into_inner()) = Some((r, Instant::now()));
            }
        });
        Mutex::new(tx)
    })
}

// ---------------------------------------------------------------- botão de Widgets

/// Retângulo atual do botão de Widgets (o do tempo) do Windows 11, se visível.
static WIDGETS: Mutex<Option<RECT>> = Mutex::new(None);

/// Botão de Widgets na barra (lido em segundo plano; começa na primeira consulta).
fn widgets_rect() -> Option<RECT> {
    static START: Once = Once::new();
    START.call_once(|| {
        let _ = std::thread::Builder::new().name("taskbar-widgets".into()).spawn(watch_widgets);
    });
    *WIDGETS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Acompanha o botão de Widgets: o registro diz se ele está ligado
/// (`TaskbarDa`) e a UI Automation da barra diz onde está (ele muda de lugar
/// com o alinhamento da barra e de largura com o texto do tempo). Com o botão
/// desligado só o registro é lido; ligado, uma leitura do retângulo a cada 2 s.
fn watch_widgets() {
    // SAFETY: primeira linha da função (a thread inteira); `uia` e `el` caem antes.
    let _com = unsafe { crate::win::guard::ComInit::new(COINIT_MULTITHREADED) };
    crate::system::background_thread();
    // SAFETY: thread própria, com o COM em MTA pelo `_com` da primeira linha (declarado
    // antes, cai depois de `uia` e `el`); o IID sai do tipo IUIAutomation.
    let Ok(uia) = (unsafe { CoCreateInstance::<_, IUIAutomation>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }) else {
        crate::audio::log::warn("UI Automation indisponível: posição do botão de Widgets desconhecida");
        return;
    };
    let id = VARIANT::from("WidgetsButton");
    let mut el: Option<IUIAutomationElement> = None;
    let mut last_find: Option<Instant> = None;
    let mut last: Option<RECT> = None;
    loop {
        let enabled = crate::system::reg_dword("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced", "TaskbarDa") != Some(0);
        let rect = if enabled {
            // SAFETY: `e` é o `el` deste laço, com a referência contada por ele e usado só
            // nesta thread. Elemento de uma barra que já fechou devolve erro, não cai.
            let read = |e: &IUIAutomationElement| unsafe { e.CurrentBoundingRectangle() }.ok().filter(|r| r.right > r.left && r.bottom > r.top);
            let mut r = el.as_ref().and_then(read);
            // Sumiu (Explorer reiniciou, botão escondido): procura de novo, sem
            // pressa (a busca custa ~40 ms; ler o retângulo, menos de 1 ms).
            if r.is_none() && last_find.is_none_or(|t| t.elapsed() > Duration::from_secs(30)) {
                last_find = Some(Instant::now());
                el = find_on_taskbar(&uia, &id);
                r = el.as_ref().and_then(read);
            }
            r
        } else {
            // Ao religar, procura na hora.
            el = None;
            last_find = None;
            None
        };
        if rect != last {
            last = rect;
            crate::audio::log::info(&format!("botão de Widgets do Windows: {:?}", rect.map(|r| (r.left, r.top, r.right, r.bottom))));
            *WIDGETS.lock().unwrap_or_else(|e| e.into_inner()) = rect;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// Elemento da barra com este AutomationId (XAML: o `x:Name`).
fn find_on_taskbar(uia: &IUIAutomation, id: &VARIANT) -> Option<IUIAutomationElement> {
    let tray = taskbar_hwnd()?;
    // SAFETY: `uia` não é `Send`, então esta é a thread MTA que o criou. `id` vive na
    // chamada (a condição guarda a cópia dela), `root` e `cond` são referências nossas
    // soltas no fim, e uma barra que fechou é erro do ElementFromHandle.
    unsafe {
        let root = uia.ElementFromHandle(tray).ok()?;
        let cond = uia.CreatePropertyCondition(UIA_AutomationIdPropertyId, id).ok()?;
        root.FindFirst(TreeScope_Descendants, &cond).ok()
    }
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: o tamanho que o Windows recebe é o do próprio `buf` (a fatia), onde o nome
    // é cortado; com a janela já fechada devolve 0.
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Jogo/vídeo em tela cheia, apresentação, ou janela em primeiro plano cobrindo
/// o monitor da barra. Devolve o motivo (para o registro de diagnóstico).
fn fullscreen_active(screen: &RECT) -> Option<&'static str> {
    // SAFETY: sem argumentos nossos: o único ponteiro é o do resultado, uma local do
    // `windows`, lida só se o HRESULT for de sucesso. Não devolve objeto a soltar.
    if let Ok(state) = unsafe { SHQueryUserNotificationState() } {
        if state == QUNS_RUNNING_D3D_FULL_SCREEN {
            return Some("jogo/vídeo em tela cheia (D3D)");
        }
        if state == QUNS_PRESENTATION_MODE {
            return Some("modo de apresentação");
        }
        if state == QUNS_BUSY {
            // "Ocupado" vale para tela cheia em qualquer monitor: só conta se a
            // janela em primeiro plano estiver no monitor da barra.
            if foreground_covers(screen) {
                return Some("app em tela cheia");
            }
            return None;
        }
    }
    foreground_covers(screen).then_some("janela em primeiro plano cobrindo o monitor")
}

/// A janela em primeiro plano cobre o monitor inteiro (inclusive a barra)?
fn foreground_covers(screen: &RECT) -> bool {
    // SAFETY: não recebe nada; sem janela à frente devolve nulo, conferido já abaixo.
    let fg = unsafe { GetForegroundWindow() };
    if fg.is_invalid() {
        return false;
    }
    let cls = class_name(fg);
    // Área de trabalho, barra e janelas do próprio shell (menus, painéis) não contam.
    if matches!(
        cls.as_str(),
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "XamlExplorerHostIslandWindow"
            | "TopLevelWindowForOverflowXamlIsland"
    ) {
        return false;
    }
    match rect_of(fg) {
        Some(r) => r.left <= screen.left && r.top <= screen.top && r.right >= screen.right && r.bottom >= screen.bottom,
        None => false,
    }
}

/// `true` se a barra de tarefas estiver acima da nossa janela na ordem Z
/// (acontece quando o usuário clica nela, pois ela também é "topmost").
pub fn taskbar_is_above(ours: HWND, tray: HWND) -> bool {
    let mut cur = ours;
    for _ in 0..256 {
        // SAFETY: só HWNDs por valor; `cur` pode ser de outro processo e fechar entre uma
        // volta e outra, o que é erro e termina o laço (no máximo 256 voltas).
        match unsafe { GetWindow(cur, GW_HWNDPREV) } {
            Ok(prev) if !prev.is_invalid() => {
                if prev == tray {
                    return true;
                }
                cur = prev;
            }
            _ => return false,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O widget arrastado fica dentro dos limites e não cobre o que deve evitar.
    #[test]
    fn widget_arrastado_fica_livre() {
        // Barra de 0 a 1000, widget de 100, margem 8, botão em 400..440.
        let k = |x| keep_clear(x, 100, 8, 892, &[(400, 440)], 8);
        assert_eq!(k(-50), 8);
        assert_eq!(k(950), 892);
        assert_eq!(k(100), 100);
        // Por cima do botão: vai para o lado mais perto.
        assert_eq!(k(330), 292);
        assert_eq!(k(390), 448);
        // Sem espaço à esquerda: vai para a direita.
        assert_eq!(keep_clear(20, 100, 8, 892, &[(30, 60)], 8), 68);
    }

    /// Mede a busca e a leitura do retângulo pela UI Automation (com o botão
    /// Iniciar, que sempre existe). `cargo test --release uia_cost -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn uia_cost() {
        // SAFETY: o ponteiro reservado é nulo (`None`). Fica sem CoUninitialize: vale até
        // a thread do teste acabar, depois de `uia` e dos elementos.
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        // SAFETY: o COM desta thread acabou de ser iniciado acima, e ninguém o desfaz
        // enquanto `uia` vive.
        let uia: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.unwrap();
        for id in ["StartButton", "WidgetsButton"] {
            let t = Instant::now();
            let el = find_on_taskbar(&uia, &VARIANT::from(id));
            let found = t.elapsed();
            let t = Instant::now();
            // SAFETY: `el` segura a referência do elemento, achado nesta mesma thread logo
            // acima; o Explorer fora do ar vira erro.
            let r = el.as_ref().map(|e| unsafe { e.CurrentBoundingRectangle() });
            println!(
                "{id}: achou={} em {found:?}; retângulo {:?} em {:?}",
                el.is_some(),
                r.map(|r| r.map(|r| (r.left, r.top, r.right, r.bottom))),
                t.elapsed()
            );
        }
    }
}
