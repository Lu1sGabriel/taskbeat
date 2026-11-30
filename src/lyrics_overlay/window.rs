//! A janela: classe, procedimentos, o laço da thread, lugar na tela, tela cheia
//! e atalhos do teclado.

use super::*;

/// # Safety
/// Só o Windows a chama, como procedimento da classe `TaskbeatLyrics`, na thread da letra.
unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return LRESULT((if ACTIVATE.with(|a| a.get()) { MA_ACTIVATE } else { MA_NOACTIVATE }) as isize),
        WM_SETCURSOR if (lp.0 & 0xffff) as u32 == HTCLIENT => {
            let id = match CURSOR.with(|c| c.get()) {
                1 => IDC_SIZEALL,
                2 => IDC_HAND,
                3 => IDC_SIZEWE,
                4 => IDC_SIZENS,
                5 => IDC_SIZENWSE,
                6 => IDC_SIZENESW,
                _ => IDC_ARROW,
            };
            // SAFETY: `id` é um dos números IDC_* (não é lido como texto), e o cursor
            // do sistema é compartilhado, nunca destruído: pode ficar em uso.
            unsafe {
                if let Ok(c) = LoadCursorW(None, id) {
                    SetCursor(Some(c));
                }
            }
            return LRESULT(1);
        }
        WM_MOUSEMOVE => {
            if !TRACKING.with(|t| t.get()) {
                let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                // SAFETY: `tme` é local, com o `cbSize` do tipo, e só usado na chamada;
                // `hwnd` é a janela que está recebendo esta mensagem.
                let _ = unsafe { TrackMouseEvent(&mut tme) };
                TRACKING.with(|t| t.set(true));
            }
            let (x, y) = xy(lp);
            push(Ev::Move(x, y));
        }
        WM_MOUSELEAVE => {
            TRACKING.with(|t| t.set(false));
            push(Ev::Leave);
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            // SAFETY: captura para a janela da própria mensagem, desta thread; se isso
            // gerar WM_CAPTURECHANGED, ele entra em EVENTS, livre agora.
            unsafe { SetCapture(hwnd) };
            let (x, y) = xy(lp);
            push(Ev::Down(x, y));
        }
        WM_LBUTTONUP => {
            let (x, y) = xy(lp);
            push(Ev::Up(x, y));
            // SAFETY: sem argumentos; o WM_CAPTURECHANGED que volta para cá na hora
            // encontra EVENTS livre, porque o `push` de cima já acabou.
            let _ = unsafe { ReleaseCapture() };
        }
        WM_CAPTURECHANGED => push(Ev::CaptureLost),
        WM_MOUSEWHEEL => push(Ev::Wheel(((wp.0 >> 16) & 0xffff) as i16)),
        WM_KEYDOWN => push(Ev::Key(wp.0 as u32)),
        WM_HOTKEY => push(Ev::Hotkey(wp.0 as i32)),
        WM_TIMER => push(Ev::Timer(wp.0)),
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
            push(Ev::Display);
            // SAFETY: o `lp` destas mensagens (retângulo, nome da opção) vai intacto
            // para o Windows, que o mandou; aqui ninguém o lê.
            return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
        }
        m if (WM_APP_CONFIG..=WM_APP_HIRES).contains(&m) => push(Ev::App(m)),
        // SAFETY: mensagem que a letra não usa, devolvida com os argumentos que o
        // Windows passou a este procedimento.
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

/// Janela das guias do arrasto: só desenho, o mouse passa direto.
///
/// # Safety
/// Só o Windows a chama, como procedimento da classe `TaskbeatLyricsGuides`, na thread da letra.
unsafe extern "system" fn guides_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        // SAFETY: as guias não guardam estado na janela; tudo o mais segue para o
        // Windows como ele mandou.
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// Janela em primeiro plano mudou: reafirma "sempre por cima" e vê se um app em tela cheia cobriu o monitor.
///
/// # Safety
/// Só o Windows a chama, pelo `SetWinEventHook` de `update_visibility` (fora de
/// contexto: na thread da letra). Nenhum argumento é usado.
unsafe extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    // Vem de dentro do GetMessage (sem mensagem própria): posta uma para o laço acordar.
    post(WM_APP_FG);
}

/// Monitores: o principal primeiro, depois os outros da esquerda para a direita.
pub(super) fn monitors() -> Vec<Mon> {
    /// # Safety
    /// Só o `EnumDisplayMonitors` de `monitors` a chama, com `lp` apontando para o
    /// `Vec<(Mon, bool)>` dele, que ninguém mais usa durante a enumeração.
    unsafe extern "system" fn each(h: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> windows::core::BOOL {
        // SAFETY: pelo contrato acima, `lp` é o `v` de `monitors`, vivo e sem outro
        // empréstimo até a enumeração acabar (na mesma thread, um monitor por vez).
        let v = unsafe { &mut *(lp.0 as *mut Vec<(Mon, bool)>) };
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: `mi` é local, com o `cbSize` do tipo; `h` veio do próprio Windows, e um
        // monitor tirado no meio devolve falso.
        if unsafe { GetMonitorInfoW(h, &mut mi) }.as_bool() {
            v.push((Mon { handle: h, rc: mi.rcMonitor, work: mi.rcWork }, mi.dwFlags & MONITORINFOF_PRIMARY != 0));
        }
        true.into()
    }
    let mut v: Vec<(Mon, bool)> = Vec::new();
    // SAFETY: `each` recebe o endereço de `v`, do tipo que ela espera, e só é chamada
    // antes de a função voltar; `v` não é usado até lá. Sem DC nem recorte (`None`).
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut v as *mut _ as isize));
    }
    v.sort_by_key(|(m, primary)| (!*primary, m.rc.left, m.rc.top));
    v.into_iter().map(|(m, _)| m).collect()
}

fn dpi_scale(m: HMONITOR) -> f32 {
    let (mut x, mut y) = (96u32, 96u32);
    // SAFETY: `x` e `y` são locais, escritos só na chamada. Um monitor desligado é
    // erro, e ficam os 96 do começo.
    unsafe {
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    (x as f32 / 96.0).clamp(1.0, 4.0)
}

/// As classes de janela da letra. Um tipo fechado: o nome e o procedimento valem
/// o processo inteiro, sem depender de quem registra.
#[derive(Clone, Copy)]
enum Class {
    Lyrics,
    Guides,
}

fn register_class(kind: Class) -> Option<HINSTANCE> {
    let (name, proc_): (windows::core::PCWSTR, WNDPROC) = match kind {
        Class::Lyrics => (w!("TaskbeatLyrics"), Some(wndproc)),
        Class::Guides => (w!("TaskbeatLyricsGuides"), Some(guides_proc)),
    };
    // SAFETY: com `None` é o módulo do .exe, que não descarrega e não tem referência a soltar.
    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None) }.ok()?.into();
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: proc_,
        hInstance: hinst,
        lpszClassName: name,
        // SAFETY: IDC_ARROW é um número reservado; sem o cursor, a classe fica com um nulo.
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
        ..Default::default()
    };
    // SAFETY: `wc` é copiada na chamada; `name` é um `w!` e `proc_` uma fn do .exe (os da
    // `Class`), válidos enquanto a classe existir (o processo inteiro). Na segunda vez
    // que a thread sobe, a classe já existe e isto é só um erro.
    unsafe { RegisterClassExW(&wc) };
    Some(hinst)
}

pub(super) fn run(shared: Arc<Shared>) {
    // SAFETY: primeira linha da thread; o `St` é declarado depois e cai antes.
    let _com = unsafe { crate::win::guard::ComInit::new(COINIT_MULTITHREADED) };
    let Some(hinst) = register_class(Class::Lyrics) else { return finish() };
    let _ = register_class(Class::Guides);
    // SAFETY: classe e título são `w!` estáticos e não há dado de criação; as mensagens
    // da criação caem no `wndproc`, que só usa os `thread_local` (o `St` nem existe ainda).
    let made = unsafe {
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        CreateWindowExW(ex, w!("TaskbeatLyrics"), w!("Taskbeat — Letra"), WS_POPUP, 0, 0, 1, 1, None, None, Some(hinst), None)
    };
    let hwnd = match made {
        Ok(h) => h,
        Err(e) => {
            log::warn(&format!("letra: janela não criada: {e}"));
            return finish();
        }
    };
    // SAFETY: textos `w!` e nenhum ponteiro de criação. Se falhar, fica um HWND nulo, que
    // as chamadas de `Guides` recebem como erro.
    let guides = unsafe {
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
        CreateWindowExW(ex, w!("TaskbeatLyricsGuides"), w!("Taskbeat — Guias"), WS_POPUP, 0, 0, 1, 1, None, None, Some(hinst), None).unwrap_or_default()
    };
    WINDOW.store(hwnd.0 as isize, Ordering::Relaxed);
    let cfg = shared.config();
    let now = Instant::now();
    let mut st = St {
        card_cfg: view::card_config(&cfg, &cfg.lyrics),
        colors: crate::system::colors(cfg.palette),
        cfg_version: u64::MAX,
        cfg,
        media: MediaInfo::default(),
        media_version: u64::MAX,
        position_version: u64::MAX,
        track: Track::default(),
        track_key: String::new(),
        lyrics: Lyrics::Loading,
        lines: Vec::new(),
        fetcher: None,
        fetch_due: false,
        cur: -1,
        anim: None,
        scroll: 0.0,
        lyr_at: None,
        change: None,
        visible: false,
        surface: None,
        tr: None,
        pacer: Pacer::new(Target::Post(hwnd, WM_APP_FRAME)),
        geo: Geo::default(),
        pos: (0, 0),
        dpi: 1.0,
        scale: 1.0,
        mon: None,
        fullscreen: false,
        bg_clock: 0.0,
        bg: Default::default(),
        bg_frame: now,
        hires: None,
        hires_asked: None,
        covered: false,
        hook: None,
        hotkey: None,
        ex_style: 0,
        guides: Guides { hwnd: guides, surface: None, shown: false, key: None },
        volume: None,
        vol_drag: false,
        mixer_open: false,
        mixer_anim: 0.0,
        mix_scroll: 0.0,
        mix_hold: Vec::new(),
        mix_drag: None,
        mix_order: Vec::new(),
        hover: None,
        pressed: None,
        drag: None,
        resize: None,
        edge_hover: 0,
        seek: None,
        seek_sent: None,
        play_override: None,
        tools: 0.0,
        last_step: now,
        icons: ui::IconAnims::default(),
        last_sig: None,
        tip: None,
        toast: None,
        shared,
        hwnd,
    };
    if !st.reload_config() {
        // Desligada entre subir a thread e chegar aqui: ela já se deu por saída.
        return st.close();
    }
    st.reload_media();
    if FULL_REQ.swap(false, Ordering::Relaxed) {
        st.set_fullscreen(true);
    }
    let mut msg = MSG::default();
    'outer: loop {
        // SAFETY: `msg` é local e cada Dispatch usa a que o Get/Peek acabou de preencher.
        // O `wndproc` chamado daqui não alcança `st`: só empilha em EVENTS, que o `pump`
        // lê depois deste bloco.
        unsafe {
            if !GetMessageW(&mut msg, None, 0, 0).as_bool() {
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    break 'outer;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if !st.pump() {
            break;
        }
    }
    st.close();
}

/// A thread vai sair: marca que não está mais rodando.
fn finish() {
    WINDOW.store(0, Ordering::Relaxed);
    *RUNNING.lock().unwrap() = false;
}

impl St {
    pub(super) fn set_timer(&self, id: usize, ms: u32) {
        // SAFETY: sem função de aviso (`None`), o timer só gera WM_TIMER na janela desta
        // thread, e o Windows o apaga com ela.
        unsafe {
            SetTimer(Some(self.hwnd), id, ms, None);
        }
    }

    pub(super) fn kill(&self, id: usize) {
        // SAFETY: só o número do timer desta janela; um que não está armado é erro.
        unsafe {
            let _ = KillTimer(Some(self.hwnd), id);
        }
    }

    // ------------------------------------------------------------ atalhos e avisos

    pub(super) fn register_hotkeys(&mut self) {
        let hk = self.lc().hotkey;
        if self.hotkey == Some(hk) {
            return;
        }
        self.hotkey = Some(hk);
        // SAFETY: janela e ids desta thread, por valor; o que ainda não foi registrado
        // (a primeira vez) é só um erro.
        unsafe {
            let _ = UnregisterHotKey(Some(self.hwnd), HK_SHOW);
            let _ = UnregisterHotKey(Some(self.hwnd), HK_LOCK);
        }
        let mods = match hk {
            Hotkey::WinAltL => MOD_WIN | MOD_ALT,
            Hotkey::CtrlAltL => MOD_CONTROL | MOD_ALT,
            Hotkey::CtrlShiftL => MOD_CONTROL | MOD_SHIFT,
            Hotkey::Off => {
                HOTKEY_REFUSED.store(0, Ordering::Relaxed);
                log::info("letra: atalho desligado");
                return;
            }
        };
        let lock = if mods.0 & MOD_SHIFT.0 != 0 { mods | MOD_ALT } else { mods | MOD_SHIFT };
        let key = 'L' as u32;
        // Resultado no log (com `TASKBEAT_LOG`): "registrado" ou o erro do Windows
        // (1409 = a combinação já é de outro programa).
        let reg = |id: i32, m: HOT_KEY_MODIFIERS, lock: bool| {
            let name = hotkey_label(hk, lock).unwrap_or("?");
            // SAFETY: só números; a janela é desta thread, como o RegisterHotKey exige, e
            // o atalho sai no `close` (ou com ela). Combinação já usada é um erro tratado.
            match unsafe { RegisterHotKey(Some(self.hwnd), id, m | MOD_NOREPEAT, key) } {
                Ok(()) => {
                    log::info(&format!("letra: atalho {name} registrado"));
                    true
                }
                Err(e) => {
                    log::warn(&format!("letra: atalho {name} recusado pelo Windows (erro {}: {})", e.code().0 & 0xffff, e.message()));
                    false
                }
            }
        };
        let ok = reg(HK_SHOW, mods, false);
        reg(HK_LOCK, lock, true);
        HOTKEY_REFUSED.store(if ok { 0 } else { hotkey_code(hk) }, Ordering::Relaxed);
    }

    pub(super) fn hotkey(&mut self, id: i32) {
        log::info(&format!("letra: atalho apertado ({})", if id == HK_SHOW { "mostrar/esconder" } else { "travar/destravar" }));
        match id {
            HK_SHOW => {
                if self.fullscreen {
                    self.set_fullscreen(false);
                }
                self.shared.update_config(|c| c.lyrics.show = !c.lyrics.show);
            }
            HK_LOCK => self.shared.update_config(|c| {
                if c.lyrics.show {
                    c.lyrics.locked = !c.lyrics.locked;
                } else {
                    c.lyrics.show = true;
                    c.lyrics.locked = false;
                }
            }),
            _ => {}
        }
    }

    // ------------------------------------------------------------ visibilidade e lugar

    pub(super) fn update_visibility(&mut self) {
        let lc = self.lc();
        let want = lc.show && (self.fullscreen || !(lc.hide_idle && !self.media.present())) && !(self.covered && !self.fullscreen);
        if want == self.visible {
            return;
        }
        self.visible = want;
        if want {
            self.relayout();
            // SAFETY: fora de contexto e sem DLL: `on_foreground` (fn do .exe) é chamada
            // nesta thread, no laço, e só posta. Só se chega aqui escondida, com o gancho
            // anterior já solto no ramo abaixo.
            unsafe {
                self.hook = Some(SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    None,
                    Some(on_foreground),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                ));
            }
            if self.fetch_due {
                self.set_timer(T_FETCH, 10);
            }
            self.last_sig = None;
        } else {
            // SAFETY: a janela e o gancho são desta thread, e o `take` deixa um Unhook só
            // (um gancho nulo é erro). Esconder chama o `wndproc`, que não toca no `St`.
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
                if let Some(h) = self.hook.take() {
                    let _ = UnhookWinEvent(h);
                }
            }
            for t in [T_LINE, T_TICK] {
                self.kill(t);
            }
            if let Some(p) = &self.pacer {
                p.set_active(false);
            }
            self.set_mixer(false);
            self.hide_guides();
            self.surface = None;
            self.tr = None;
            self.fetcher = None;
            self.volume = None;
            self.hover = None;
            self.drag = None;
            self.change = None;
            self.hires = None;
            self.bg = Default::default();
            view::forget();
            crate::system::trim_memory();
        }
    }

    /// Monitor escolhido (o principal se ele não existir mais).
    pub(super) fn monitor(&self) -> (usize, Mon) {
        let mons = monitors();
        let i = (self.lc().monitor.max(0) as usize).min(mons.len().saturating_sub(1));
        match mons.get(i) {
            Some(m) => (i, *m),
            None => (
                0,
                Mon {
                    handle: HMONITOR::default(),
                    rc: RECT { left: 0, top: 0, right: 1920, bottom: 1080 },
                    work: RECT { left: 0, top: 0, right: 1920, bottom: 1040 },
                },
            ),
        }
    }

    /// Recalcula escala, monitor e estilo da janela (o tamanho vem no desenho).
    pub(super) fn relayout(&mut self) {
        let (_, mon) = self.monitor();
        self.mon = Some(mon);
        self.dpi = dpi_scale(mon.handle);
        self.scale = if self.fullscreen { self.dpi } else { self.dpi * self.lc().zoom as f32 / 100.0 };
        if let Some(p) = &self.pacer {
            p.set_monitor(mon.handle);
        }
        self.apply_style();
        self.last_sig = None;
    }

    /// Travada com "o clique atravessa": a janela não pega o mouse. Na tela
    /// cheia, sempre clicável e ativável (para o Esc).
    fn apply_style(&mut self) {
        let lc = self.lc();
        let click_through = lc.locked && lc.click_through && !self.fullscreen;
        let mut ex = (WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST).0;
        if click_through {
            ex |= WS_EX_TRANSPARENT.0;
        }
        if !self.fullscreen {
            ex |= WS_EX_NOACTIVATE.0;
        }
        ACTIVATE.with(|a| a.set(self.fullscreen));
        if ex != self.ex_style {
            self.ex_style = ex;
            // SAFETY: GWL_EXSTYLE recebe bits de estilo, não um ponteiro; as mensagens de
            // mudança de estilo chegam ao `wndproc`, que as repassa sem tocar no `St`.
            unsafe {
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex as isize);
            }
            if click_through {
                self.hover = None;
                self.pressed = None;
                self.drag = None;
            }
        }
    }

    /// Onde a superfície fica na tela para o painel ir ao lugar escolhido.
    pub(super) fn place(&self, g: &Geo, mon: &Mon) -> (i32, i32) {
        if g.fullscreen {
            return (mon.rc.left, mon.rc.top);
        }
        let lc = self.lc();
        let work = mon.work;
        let (ww, wh) = ((work.right - work.left) as f32, (work.bottom - work.top) as f32);
        let (cw, ch) = (g.card.w, g.card.h);
        let (cx, cy) = match self.grid_spot(mon, lc.position, cw, ch) {
            Some(p) => p,
            None => {
                let (mx, my) = (work.left as f32 + lc.free_x * ww, work.top as f32 + lc.free_y * wh);
                (
                    (mx - cw / 2.0).clamp(work.left as f32, (work.right as f32 - cw).max(work.left as f32)),
                    (my - ch / 2.0).clamp(work.top as f32, (work.bottom as f32 - ch).max(work.top as f32)),
                )
            }
        };
        ((cx - g.card.x).round() as i32, (cy - g.card.y).round() as i32)
    }

    pub(super) fn foreground_changed(&mut self) {
        if self.visible {
            // SAFETY: só a ordem da janela desta thread muda (HWND_TOPMOST é um valor
            // reservado, não uma janela); nenhum ponteiro.
            unsafe {
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
            }
        }
        let covered = self.lc().hide_fullscreen && self.fullscreen_app();
        if covered != self.covered {
            self.covered = covered;
            self.update_visibility();
        }
    }

    /// Um app (não o shell) cobre o monitor da sobreposição inteiro?
    fn fullscreen_app(&self) -> bool {
        let Some(mon) = self.mon else { return false };
        // SAFETY: sem argumentos; nulo quando não há janela à frente, conferido abaixo.
        let fg = unsafe { GetForegroundWindow() };
        if fg.is_invalid() || fg == self.hwnd {
            return false;
        }
        let mut buf = [0u16; 64];
        // SAFETY: o tamanho passado é o do próprio `buf` local, e o Windows corta o nome
        // nele. A janela é de outro processo e pode ter fechado: devolve 0.
        let n = unsafe { GetClassNameW(fg, &mut buf) } as usize;
        let cls = String::from_utf16_lossy(&buf[..n]);
        if matches!(
            cls.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow" | "XamlExplorerHostIslandWindow"
        ) {
            return false;
        }
        let mut r = RECT::default();
        // SAFETY: `r` é local e só escrito na chamada; janela que sumiu no meio é erro.
        if unsafe { GetWindowRect(fg, &mut r) }.is_err() {
            return false;
        }
        r.left <= mon.rc.left && r.top <= mon.rc.top && r.right >= mon.rc.right && r.bottom >= mon.rc.bottom
    }

    pub(super) fn set_fullscreen(&mut self, on: bool) {
        if on == self.fullscreen {
            return;
        }
        if on && !self.lc().show {
            self.shared.update_config(|c| c.lyrics.show = true);
        }
        self.fullscreen = on;
        // As máscaras de texto da tela cheia são enormes: não ficam guardadas
        // depois (nem as da janela durante ela).
        self.tr = None;
        self.anim = None;
        self.hover = None;
        self.pressed = None;
        self.drag = None;
        self.surface = None;
        self.change = None;
        self.last_sig = None;
        self.set_mixer(false);
        if !on {
            self.hires = None;
            self.bg = Default::default();
            view::forget();
        }
        self.update_visibility();
        self.relayout();
        if on {
            self.fetch_due |= self.lyrics == Lyrics::Loading;
            self.fetch_now();
            self.ask_hires();
        }
        self.render();
        if on {
            // SAFETY: a janela é desta thread (o SetFocus exige) e viva até o `close`; as
            // mensagens de ativação e foco vão ao `wndproc`, longe do `St` emprestado aqui.
            unsafe {
                let _ = SetForegroundWindow(self.hwnd);
                let _ = SetFocus(Some(self.hwnd));
            }
        }
        self.schedule_tick();
    }

    fn close(&mut self) {
        self.set_mixer(false);
        // SAFETY: atalhos, gancho e janelas são desta thread, que está saindo do laço; o
        // `take` garante um Unhook só. Guias nulas ou janela já destruída são erro da API,
        // e quem ainda postar para o HWND (busca, capa, `Pacer`) também só recebe erro.
        unsafe {
            let _ = UnregisterHotKey(Some(self.hwnd), HK_SHOW);
            let _ = UnregisterHotKey(Some(self.hwnd), HK_LOCK);
            if let Some(h) = self.hook.take() {
                let _ = UnhookWinEvent(h);
            }
            let _ = DestroyWindow(self.guides.hwnd);
            let _ = DestroyWindow(self.hwnd);
        }
        self.surface = None;
        self.guides.surface = None;
        self.fetcher = None;
        self.pacer = None;
        HOTKEY_REFUSED.store(0, Ordering::Relaxed);
        // `reload_config` já marcou a saída (com o lock); se foi outro motivo (WM_QUIT), marca aqui.
        if WINDOW.load(Ordering::Relaxed) == self.hwnd.0 as isize {
            finish();
        }
    }
}
