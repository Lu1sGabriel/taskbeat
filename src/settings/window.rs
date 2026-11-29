//! A janela: abrir, fechar, procedimento, pintura e o tema do Windows.

use super::*;

const WM_MOUSELEAVE: u32 = 0x02A3;

const WIN_W: f32 = 1180.0;
const WIN_H: f32 = 780.0;

const MIN_W: f32 = 820.0;
const MIN_H: f32 = 560.0;

fn ui_hwnd() -> Option<HWND> {
    with_ui(|u| u.hwnd)
}

pub fn refresh() {
    if let Some(h) = ui_hwnd() {
        AUTOSTART.with(|a| a.set(system::autostart_enabled()));
        with_ui(|u| u.schedule());
        // SAFETY: `h` veio da `UI` desta thread, que a larga no `WM_DESTROY`; sem
        // retângulo, nenhum ponteiro é lido.
        unsafe {
            let _ = InvalidateRect(Some(h), None, false);
        }
    }
}

/// O player mudou (música, play/pausa): a prévia acompanha na hora, mesmo com
/// a tela parada (sem timer rodando), e o ritmo dela é recalculado.
pub fn media_changed() {
    if let Some(h) = ui_hwnd() {
        with_ui(|u| u.wake_preview());
        frame(h);
    }
}

/// Um quadro: pinta o que estava pendente (os pixels na tela ficam iguais ao
/// estado atual), desloca a lista com a rolagem (o Windows move os pixels;
/// só a faixa nova é pintada), avança o resto e pinta.
fn frame(hwnd: HWND) {
    // SAFETY: chamado na thread da janela (o `UpdateWindow` pinta na hora, pelo
    // `wndproc`), sempre fora do `with_ui`. O `rc` é uma cópia local, e o
    // `ScrollWindowEx` só o lê; sem região nem retângulo de saída.
    unsafe {
        let _ = UpdateWindow(hwnd);
        if let Some((rc, dy)) = with_ui(|u| {
            u.begin_frame();
            u.step_scroll()
        })
        .flatten()
        {
            let _ = ScrollWindowEx(hwnd, 0, dy, Some(&rc), Some(&rc), None, None, SW_INVALIDATE);
        }
        with_ui(|u| u.tick());
        let _ = UpdateWindow(hwnd);
    }
}

/// Retângulos da área a pintar. Rolando, ficam duas partes finas (a faixa
/// nova e a barra de rolagem): o retângulo que junta as duas cobriria a lista
/// inteira. Vazio: use o `rcPaint`.
fn update_rects(hwnd: HWND) -> Vec<RECT> {
    let mut out = Vec::new();
    // SAFETY: sem ponteiros; a região é desta função, que a solta no fim.
    let rgn = unsafe { CreateRectRgn(0, 0, 0, 0) };
    if rgn.is_invalid() {
        return out;
    }
    // SAFETY: a chamada só troca o conteúdo de `rgn`, que é nossa e não está em uso.
    if unsafe { GetUpdateRgn(hwnd, rgn, false) } == COMPLEXREGION {
        // SAFETY: sem buffer, devolve só o tamanho e não escreve nada.
        let n = unsafe { GetRegionData(rgn, 0, None) } as usize;
        let head = std::mem::size_of::<RGNDATAHEADER>();
        if n > head {
            // u64: alinhamento suficiente para o cabeçalho e os RECTs.
            let mut buf = vec![0u64; n.div_ceil(8)];
            // SAFETY: `buf` tem pelo menos os `n` bytes informados, alinhados a 8.
            if unsafe { GetRegionData(rgn, n as u32, Some(buf.as_mut_ptr() as *mut RGNDATA)) } as usize == n {
                // SAFETY: `n > head`, então o cabeçalho cabe em `buf`, que está todo
                // iniciado, alinhado e sem outro uso até o fim do bloco.
                let hdr = unsafe { &*(buf.as_ptr() as *const RGNDATAHEADER) };
                let count = (hdr.nCount as usize).min((n - head) / std::mem::size_of::<RECT>());
                // Muitos pedaços: um retângulo só sai mais barato.
                if count <= 8 {
                    // SAFETY: os RECTs começam logo depois do cabeçalho (32 bytes, múltiplo
                    // do alinhamento deles) e `count` foi limitado ao que cabe em `n`;
                    // a fatia é copiada antes de `buf` cair.
                    let rects = unsafe { std::slice::from_raw_parts((buf.as_ptr() as *const u8).add(head) as *const RECT, count) };
                    out.extend_from_slice(rects);
                }
            }
        }
    }
    // SAFETY: `rgn` nasceu aqui, nunca foi selecionada em um DC e é solta uma vez só.
    let _ = unsafe { DeleteObject(rgn.into()) };
    out
}

pub fn close() {
    if let Some(h) = ui_hwnd() {
        // SAFETY: a `UI` é da thread, então só a dona da janela chega aqui (o
        // `DestroyWindow` exige isso); o empréstimo do `ui_hwnd` já acabou, e o
        // `WM_DESTROY` pode soltar a tela.
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
}

/// Tema da janela com Mica (o instalador usa).
pub(crate) fn apply_theme(hwnd: HWND, dark: bool) -> bool {
    // SAFETY: cada atributo aponta para um local de 4 bytes (um `BOOL` e dois enums
    // `i32`), copiado durante a chamada, como a `MARGINS`. Um atributo que este Windows
    // não conhece ou uma janela inválida é só um erro.
    unsafe {
        let d = windows::core::BOOL::from(dark);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &d as *const _ as _, 4);
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &corner as *const _ as _, 4);
        let backdrop = DWMSBT_MAINWINDOW;
        let mica = DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &backdrop as *const _ as _, 4).is_ok();
        if mica {
            let m = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &m);
        }
        mica
    }
}

/// Barra de título escura e na cor do fundo do visual (sem Mica: o fundo é o do visual).
pub(super) fn apply_look(hwnd: HWND, caption: Rgb) {
    // SAFETY: os quatro atributos têm 4 bytes (`BOOL`, dois enums `i32` e a cor em `u32`)
    // e apontam para locais vivos até o fim do bloco; o DWM só os lê.
    unsafe {
        let d = windows::core::BOOL::from(true);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &d as *const _ as _, 4);
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &corner as *const _ as _, 4);
        let none = DWMSBT_NONE;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &none as *const _ as _, 4);
        let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
        let cref = c(caption[0]) | (c(caption[1]) << 8) | (c(caption[2]) << 16);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, &cref as *const _ as _, 4);
    }
}

const STYLE: WINDOW_STYLE = WS_OVERLAPPEDWINDOW;

pub(super) fn perf_log() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("TASKBEAT_PERF").is_some())
}

pub fn open(shared: Arc<Shared>, icon: HICON) {
    // Chamado no meio de outra chamada da própria janela: ela já existe, e uma
    // segunda não teria onde ficar.
    if UI.with(|u| u.try_borrow().is_err()) {
        return;
    }
    if let Some(h) = ui_hwnd() {
        // SAFETY: só o `HWND` da `UI` desta thread, sem ponteiros, com o empréstimo já
        // devolvido: o `ShowWindow` chama o `wndproc` de volta.
        unsafe {
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            let _ = SetForegroundWindow(h);
        }
        return;
    }
    // SAFETY: a janela nasce nesta thread, a mesma do laço de mensagens, e o `wndproc`
    // tem a assinatura pedida. `wc` (com o `cbSize` do tipo) e os textos vivem além das
    // chamadas; o `icon` é do `tray::run`, que só o destrói depois do laço (ou nulo).
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return };
        let hinst: HINSTANCE = module.into();
        let class = w!("TaskbeatSettings");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            hIcon: icon,
            hIconSm: icon,
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let dpi = GetDpiForSystem().max(96);
        let (ww, wh) = window_size(dpi, WIN_W, WIN_H);
        let sx = (GetSystemMetrics(SM_CXSCREEN) - ww) / 2;
        let sy = ((GetSystemMetrics(SM_CYSCREEN) - wh) / 2).max(0);
        // Só as configurações (capturas): sem botão na barra de tarefas e sem
        // pegar o foco; com `TASKBEAT_SETTINGS_SHOW`, uma janela normal na frente
        // (para ver ao vivo sem fechar o Taskbeat que está rodando).
        let hidden = ALONE.with(|a| a.get()) && std::env::var_os("TASKBEAT_SETTINGS_SHOW").is_none();
        let ex = if hidden { WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE } else { WINDOW_EX_STYLE(0) };
        let Ok(hwnd) = CreateWindowExW(ex, class, &HSTRING::from(tr("Taskbeat — Configurações")), STYLE, sx, sy, ww, wh, None, None, Some(hinst), None)
        else {
            return;
        };
        let dpi = GetDpiForWindow(hwnd).max(96);
        let mut text = TextRenderer::new();
        // A tela tem bem mais textos que o widget: cache maior evita
        // rasterizar tudo de novo a cada quadro.
        text.set_capacity(900);
        let scale = dpi as f32 / 96.0;
        text.set_scale(scale);
        AUTOSTART.with(|a| a.set(system::autostart_enabled()));
        let pacer = Pacer::new(Target::Post(hwnd, WM_APP_FRAME));
        if let Some(p) = &pacer {
            p.set_monitor(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST));
        }
        // Capturas de tela: abre direto numa página (`TV_DEMO_SETTINGS_PAGE`,
        // como no Mac), numa aba (`TV_DEMO_SETTINGS_TAB`) e com o "Ajuste fino"
        // aberto (`TV_DEMO_SETTINGS_ADV`).
        let page = std::env::var("TV_DEMO_SETTINGS_PAGE").ok().and_then(|v| v.parse::<usize>().ok()).filter(|p| *p < PAGES.len()).unwrap_or(HOME);
        let mut ui = Ui::new(shared, hwnd, scale, page, text, pacer);
        if let Some(t) = std::env::var("TV_DEMO_SETTINGS_TAB").ok().and_then(|v| v.parse::<usize>().ok()) {
            ui.tabs[page] = t;
        }
        if std::env::var_os("TV_DEMO_SETTINGS_ADV").is_some() {
            for (pi, p) in PAGES.iter().enumerate() {
                for (i, it) in p.items.iter().enumerate() {
                    if matches!(it, Row { kind: Kind::Expander, .. }) {
                        ui.adv_open.insert((pi, i));
                    }
                }
            }
        }
        if let Ok(q) = std::env::var("TV_DEMO_SETTINGS_SEARCH") {
            ui.search = q;
        }
        apply_look(hwnd, ui.caption_color());
        // O `apply_look` e o `Ui::new` não atendem mensagens desta thread, então
        // ninguém está com a tela na mão; se estiver, a janela nova some.
        let stored = UI.with(|u| {
            u.try_borrow_mut().is_ok_and(|mut g| {
                *g = Some(ui);
                true
            })
        });
        if !stored {
            let _ = DestroyWindow(hwnd);
            return;
        }
        // Abre maximizada (ao restaurar, volta ao tamanho padrão, centralizada).
        // A 1ª chamada de ShowWindow do processo pode herdar o modo de exibição do
        // atalho/linha de comando (ex.: oculto); a 2ª garante que a janela apareça.
        if hidden {
            // Só as configurações (capturas e testes): atrás das outras janelas e
            // sem foco, para não cobrir a tela de quem está usando o PC.
            let _ = SetWindowPos(hwnd, Some(HWND_BOTTOM), sx, sy, ww, wh, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOWMAXIMIZED);
            let _ = ShowWindow(hwnd, SW_SHOWMAXIMIZED);
            let _ = SetForegroundWindow(hwnd);
        }
        with_ui(|u| u.schedule());
        SetTimer(Some(hwnd), WARM_TIMER, 150, None);
    }
}

/// Só a tela de configurações, até ela fechar (`TASKBEAT_SETTINGS_ONLY`).
pub fn run_alone(shared: Arc<Shared>) {
    ALONE.with(|a| a.set(true));
    open(shared, HICON::default());
    // SAFETY: `msg` é local e cada mensagem vai ao `wndproc` da janela que o `open`
    // criou nesta mesma thread; o `PostQuitMessage` do `WM_DESTROY` encerra o laço.
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn window_size(dpi: u32, w: f32, h: f32) -> (i32, i32) {
    let s = dpi as f32 / 96.0;
    let mut rc = RECT { left: 0, top: 0, right: (w * s) as i32, bottom: (h * s) as i32 };
    // SAFETY: lê e escreve só em `rc`, local e já iniciado; o resto são números.
    unsafe {
        let _ = AdjustWindowRectExForDpi(&mut rc, STYLE, false, WINDOW_EX_STYLE(0), dpi);
    }
    (rc.right - rc.left, rc.bottom - rc.top)
}

fn xy(lp: LPARAM) -> (f32, f32) {
    ((lp.0 & 0xffff) as i16 as f32, ((lp.0 >> 16) & 0xffff) as i16 as f32)
}

pub(super) fn invalidate(hwnd: HWND) {
    // SAFETY: sem retângulo, a chamada não lê memória nossa; marca a janela inteira para
    // repintar depois, sem chamar o `wndproc` agora.
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

pub(super) fn invalidate_rect(hwnd: HWND, r: RectF) {
    if r.is_empty() {
        return;
    }
    let rc = RECT { left: r.x.floor() as i32 - 1, top: r.y.floor() as i32 - 1, right: r.right().ceil() as i32 + 1, bottom: r.bottom().ceil() as i32 + 1 };
    // SAFETY: `rc` é local e só lido durante a chamada, que apenas marca a área (o
    // `WM_PAINT` vem depois).
    unsafe {
        let _ = InvalidateRect(Some(hwnd), Some(&rc), false);
    }
}

/// # Safety
/// Só o Windows a chama, como procedimento da janela criada no `open`.
unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: roda na thread que criou `hwnd`, e só o `WM_GETMINMAXINFO` e o
    // `WM_DPICHANGED` leem o `lParam` como ponteiro (o do sistema, explicado lá). O `hdc`
    // vale do `BeginPaint` ao `EndPaint`, o DC da `surf` enquanto a `surf` vive, e `ps`,
    // `rc`, `tme` e os textos são locais, lidos só durante cada chamada.
    unsafe {
        match msg {
            WM_PAINT => {
                let parts = update_rects(hwnd);
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                with_ui(|u| {
                    let mut rc = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rc);
                    let (w, h) = (rc.right.max(1), rc.bottom.max(1));
                    Surface::ensure(&mut u.surface, w, h);
                    if let Some(mut surf) = u.surface.take() {
                        let parts = if parts.is_empty() { vec![ps.rcPaint] } else { parts };
                        for d in parts {
                            let (dx, dy) = (d.left.clamp(0, w), d.top.clamp(0, h));
                            let (dw, dh) = (d.right.clamp(0, w) - dx, d.bottom.clamp(0, h) - dy);
                            if dw <= 0 || dh <= 0 {
                                continue;
                            }
                            let t0 = Instant::now();
                            {
                                let mut cv = surf.canvas();
                                cv.set_clip(RectF::new(dx as f32, dy as f32, dw as f32, dh as f32));
                                u.paint(&mut cv, w as f32, h as f32);
                            }
                            let t1 = Instant::now();
                            let _ = BitBlt(hdc, dx, dy, dw, dh, Some(surf.dc()), dx, dy, SRCCOPY);
                            if perf_log() {
                                crate::audio::log::info(&format!(
                                    "PERF paint {dw}x{dh} page={} scroll={:.0} paint={:.2}ms blit={:.2}ms",
                                    u.page,
                                    u.scroll,
                                    (t1 - t0).as_secs_f64() * 1e3,
                                    t1.elapsed().as_secs_f64() * 1e3
                                ));
                            }
                        }
                        u.surface = Some(surf);
                    }
                });
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_APP_FRAME => {
                let t0 = Instant::now();
                let since = with_ui(|u| {
                    if let Some(p) = &u.pacer {
                        p.ack();
                    }
                    u.last_tick.elapsed()
                });
                frame(hwnd);
                if perf_log() {
                    let ms = |d: std::time::Duration| d.as_secs_f64() * 1e3;
                    crate::audio::log::info(&format!("PERF frame dt={:.2}ms tick=0.00ms paint={:.2}ms", since.map_or(0.0, ms), ms(t0.elapsed())));
                }
                LRESULT(0)
            }
            WM_TIMER if wp.0 == WARM_TIMER => {
                // Uma página por vez, só com a janela parada (sem animação rodando).
                let more = with_ui(|u| {
                    // Nada de interação em andamento (a prévia pode estar animando).
                    let busy = u.drag.is_some()
                        || (u.scroll_target - u.scroll).abs() > 0.5
                        || u.anims_moving()
                        || u.nav_moving()
                        || u.page_anim.is_some()
                        || u.page_anim_pending
                        || u.surface.is_none();
                    if busy {
                        return true;
                    }
                    u.warm_step()
                })
                .unwrap_or(false);
                if !more {
                    let _ = KillTimer(Some(hwnd), WARM_TIMER);
                }
                LRESULT(0)
            }
            WM_TIMER if wp.0 == SLOW_TIMER => {
                // Prévias lentas e reserva: com o vblank mandando quadros, não faz nada a mais.
                if with_ui(|u| u.last_tick.elapsed().as_millis() > 60).unwrap_or(false) {
                    frame(hwnd);
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let (x, y) = xy(lp);
                let mut drag_changed = false;
                with_ui(|u| {
                    if !u.tracking {
                        let mut tme =
                            TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                        let _ = TrackMouseEvent(&mut tme);
                        u.tracking = true;
                    }
                    if let Some((ri, part)) = u.color_drag {
                        u.pick_at(ri, part, x, y);
                        let r = u.row_window_rect(ri);
                        invalidate_rect(hwnd, r);
                        if let Some(hero) = u.layout().hero {
                            invalidate_rect(hwnd, hero);
                        }
                        drag_changed = true;
                        return;
                    }
                    if let Some(d) = u.app_drag.as_mut() {
                        d.y = y;
                        if !d.active && (y - d.y0).abs() > 4.0 * u.scale {
                            d.active = true;
                        }
                        if d.active {
                            let ri = d.ri;
                            u.drag_app_to(y);
                            let r = u.row_window_rect(ri);
                            invalidate_rect(hwnd, r);
                            if let Some(hero) = u.layout().hero {
                                invalidate_rect(hwnd, hero);
                            }
                            drag_changed = true;
                            return;
                        }
                    }
                    if let Some(ri) = u.drag {
                        if let (Some(v), Some((key, _))) = (u.slider_value(ri, x), u.row(ri)) {
                            if get(&u.cfg(), key) != v {
                                preview_slider(u, key, v);
                                drag_changed = true;
                                let r = u.row_window_rect(ri);
                                invalidate_rect(hwnd, r);
                                if let Some(hero) = u.layout().hero {
                                    invalidate_rect(hwnd, hero);
                                }
                            }
                        }
                        return;
                    }
                    // Mouse em cima da prévia: ela volta a animar.
                    if u.layout().hero.is_some_and(|r| r.contains(x, y)) && (u.frozen_t.is_some() || u.awake_until < Instant::now() + PREVIEW_AWAKE / 2) {
                        u.wake_preview();
                        u.schedule();
                    }
                    let h = u.hit(x, y);
                    u.set_hover(h, x, y);
                });
                if drag_changed {
                    let _ = UpdateWindow(hwnd);
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                with_ui(|u| {
                    u.tracking = false;
                    if u.drag.is_none() {
                        u.set_hover(None, 0.0, 0.0);
                    }
                });
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let (x, y) = xy(lp);
                SetCapture(hwnd);
                with_ui(|u| {
                    let h = u.hit(x, y);
                    u.pressed = h;
                    if u.search_focus && !matches!(h, Some(Hit::Search | Hit::SearchClear)) {
                        u.search_focus = false;
                        invalidate_rect(hwnd, RectF::new(0.0, 0.0, NAV_W * u.scale, u.client().1));
                    }
                    // Clicou fora do campo hex: termina a edição (grava se válido).
                    if u.hex_edit.is_some() && !matches!(h, Some(Hit::Pick(_, PICK_HEX))) {
                        u.end_hex_edit(true);
                    }
                    if let Some(Hit::Pick(ri, part @ (PICK_BOX | PICK_BRIGHT))) = h {
                        u.color_drag = Some((ri, part));
                        u.pick_at(ri, part, x, y);
                        let r = u.row_window_rect(ri);
                        invalidate_rect(hwnd, r);
                        if let Some(hero) = u.layout().hero {
                            invalidate_rect(hwnd, hero);
                        }
                    }
                    if let Some(Hit::App(ri, k)) = h {
                        let cfg = u.cfg();
                        if let Some((app, _)) = u.app_list(&cfg).get(k) {
                            u.app_drag = Some(AppDrag { ri, id: app.id.clone(), y0: y, y, active: false });
                        }
                    }
                    if let Some(Hit::Row(ri)) = h {
                        if let Some((key, Kind::Slider { .. })) = u.row(ri) {
                            u.drag = Some(ri);
                            if let Some(v) = u.slider_value(ri, x) {
                                preview_slider(u, key, v);
                            }
                            let r = u.row_window_rect(ri);
                            invalidate_rect(hwnd, r);
                            if let Some(hero) = u.layout().hero {
                                invalidate_rect(hwnd, hero);
                            }
                            u.schedule();
                        }
                    }
                });
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                let (x, y) = xy(lp);
                let action = with_ui(|u| {
                    if let Some((ri, _)) = u.color_drag.take() {
                        u.shared.save_config();
                        u.pressed = None;
                        let r = u.row_window_rect(ri);
                        invalidate_rect(hwnd, r);
                        return Action::None;
                    }
                    if let Some(d) = u.app_drag.take()
                        && d.active
                    {
                        u.shared.save_config();
                        u.pressed = None;
                        let r = u.row_window_rect(d.ri);
                        invalidate_rect(hwnd, r);
                        u.schedule();
                        return Action::None;
                    }
                    if let Some(ri) = u.drag.take() {
                        u.shared.save_config();
                        u.pressed = None;
                        let r = u.row_window_rect(ri);
                        invalidate_rect(hwnd, r);
                        u.schedule();
                        return Action::None;
                    }
                    let h = u.hit(x, y);
                    let pressed = u.pressed.take();
                    match h {
                        Some(h) if Some(h) == pressed => activate(u, h),
                        _ => Action::None,
                    }
                })
                .unwrap_or(Action::None);
                match action {
                    Action::Redraw => invalidate(hwnd),
                    Action::None => {}
                    // O `ShellExecuteW` pode atender mensagens desta thread (uma
                    // extensão do shell numa STA): nada de `borrow` aberto aqui.
                    Action::Open(f) => {
                        invalidate(hwnd);
                        f();
                    }
                    // O menu roda um loop modal: nada de `borrow` aberto aqui.
                    Action::Menu { ri, names, current, at } => {
                        let (dark, accent) = with_ui(|u| (true, u.accent)).unwrap_or((true, [0.6, 0.8, 1.0]));
                        let entries: Vec<menu::Entry> =
                            names.iter().enumerate().map(|(k, n)| menu::Entry::radio(k as u32 + 1, tr(n), k as i32 == current)).collect();
                        let opts = menu::Options { dark, accent, min_width: 0.0, style: with_ui(|u| crate::look::Style::of(&u.cfg())).unwrap_or_default() };
                        let pick = menu::popup(hwnd, entries, menu::Anchor::Below(at), opts, &mut |_| None);
                        if let Some(id) = pick {
                            with_ui(|u| {
                                if let Some((key, _)) = u.row(ri) {
                                    u.shared.update_config(|c| set(c, key, id as i32 - 1));
                                    if key == Key::Language {
                                        let _ = SetWindowTextW(hwnd, &HSTRING::from(tr("Taskbeat — Configurações")));
                                    }
                                }
                            });
                            invalidate(hwnd);
                        }
                        // O mouse pode ter saído da janela com o menu aberto.
                        with_ui(|u| {
                            u.set_hover(None, 0.0, 0.0);
                            u.tracking = false;
                            // Escolha nova (a miniatura da animação toca).
                            u.schedule();
                        });
                    }
                }
                LRESULT(0)
            }
            // Digitando o código hex de uma cor ou na busca.
            WM_CHAR => {
                let ch = wp.0 as u32;
                let used = with_ui(|u| {
                    if let Some((ri, t)) = u.hex_edit.as_mut() {
                        let ri = *ri;
                        match ch {
                            8 => {
                                t.pop();
                            }
                            13 => {
                                u.end_hex_edit(true);
                                return true;
                            }
                            27 => {
                                u.end_hex_edit(false);
                                return true;
                            }
                            _ => match char::from_u32(ch).filter(|c| c.is_ascii_hexdigit()) {
                                Some(c) if t.len() < 6 => t.push(c.to_ascii_uppercase()),
                                _ => return true,
                            },
                        }
                        let r = u.row_window_rect(ri);
                        invalidate_rect(hwnd, r);
                        return true;
                    }
                    if u.search_focus || (ch == 27 && !u.search.is_empty()) {
                        u.search_char(ch);
                        invalidate(hwnd);
                        return true;
                    }
                    false
                })
                .unwrap_or(false);
                if used { LRESULT(0) } else { DefWindowProcW(hwnd, msg, wp, lp) }
            }
            // Ctrl+F: busca.
            WM_KEYDOWN if wp.0 == 0x46 && GetKeyState(0x11) < 0 => {
                with_ui(|u| {
                    u.search_focus = true;
                });
                invalidate(hwnd);
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let delta = ((wp.0 >> 16) & 0xffff) as i16 as f32;
                with_ui(|u| {
                    let max = u.max_scroll();
                    u.scroll_target = (u.scroll_target - delta / 120.0 * 120.0 * u.scale).clamp(0.0, max);
                    // A dica some ao rolar (a linha sai de baixo do mouse).
                    if u.tip.is_some() {
                        u.invalidate_tip();
                        u.tip = None;
                    }
                    u.schedule();
                });
                LRESULT(0)
            }
            WM_SIZE => {
                with_ui(|u| {
                    u.layout = None;
                    let max = u.max_scroll();
                    u.scroll_target = u.scroll_target.clamp(0.0, max);
                    u.scroll = u.scroll.clamp(0.0, max);
                    if let Some(p) = &u.pacer {
                        p.set_monitor(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST));
                    }
                    u.schedule();
                });
                invalidate(hwnd);
                LRESULT(0)
            }
            WM_MOVE => {
                with_ui(|u| {
                    if let Some(p) = &u.pacer {
                        p.set_monitor(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST));
                    }
                });
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_GETMINMAXINFO => {
                let dpi = GetDpiForWindow(hwnd).max(96);
                let (mw, mh) = window_size(dpi, MIN_W, MIN_H);
                // Nesta mensagem o `lParam` é um `MINMAXINFO` que o Windows aloca e só
                // lê depois que o `wndproc` volta; ninguém mais o usa até lá.
                let mmi = &mut *(lp.0 as *mut MINMAXINFO);
                mmi.ptMinTrackSize = POINT { x: mw, y: mh };
                LRESULT(0)
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => {
                with_ui(|u| {
                    u.dark = system::apps_use_dark();
                    u.colors = None;
                    u.hero_bg = None;
                    u.hero_frame = None;
                    u.content = None;
                    u.bg_row = None;
                    let c = u.caption_color();
                    apply_look(hwnd, c);
                });
                invalidate(hwnd);
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_DPICHANGED => {
                let dpi = ((wp.0 >> 16) & 0xffff) as u32;
                with_ui(|u| {
                    u.scale = dpi as f32 / 96.0;
                    u.text.set_scale(u.scale);
                    u.layout = None;
                });
                // Nesta mensagem o `lParam` é o `RECT` sugerido, do Windows, vivo até o
                // `wndproc` voltar; o `SetWindowPos` recebe os números já copiados.
                let r = &*(lp.0 as *const RECT);
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                invalidate(hwnd);
                LRESULT(0)
            }
            WM_CLOSE => {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                let _ = KillTimer(Some(hwnd), SLOW_TIMER);
                let _ = KillTimer(Some(hwnd), WARM_TIMER);
                // Fora do `borrow`: parar o vblank espera a thread dele terminar.
                let ui = UI.with(|u| u.try_borrow_mut().ok().and_then(|mut g| g.take()));
                drop(ui);
                system::trim_memory();
                if ALONE.with(|a| a.get()) {
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Um pedido para abrir que chega com a tela na mão (uma extensão do shell
    /// atendendo mensagens no meio de um clique) não cria uma segunda janela.
    #[test]
    fn abrir_no_meio_de_outra_chamada_nao_faz_nada() {
        let shared = Arc::new(Shared::new(Config::default()));
        UI.with(|u| {
            let _na_mao = u.borrow_mut();
            open(shared, HICON::default());
        });
        assert!(ui_hwnd().is_none());
    }
}
