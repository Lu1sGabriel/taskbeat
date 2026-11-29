//! O laço da thread, o ritmo dos quadros e o quadro do widget.

use super::*;

/// Outra janela veio para a frente (o menu Iniciar, a Pesquisa, o painel de
/// notificações, um clique na barra): a barra pode ter subido.
///
/// # Safety
/// Só o Windows a chama, pelo `SetWinEventHook` de `run` (fora de contexto: na
/// própria thread do overlay, dentro do laço de mensagens). Nenhum argumento é usado.
unsafe extern "system" fn foreground_changed(_h: HWINEVENTHOOK, _ev: u32, _hwnd: HWND, _obj: i32, _child: i32, _thread: u32, _time: u32) {
    Z_DIRTY.with(|z| z.set(true));
}

/// Sinal de teste nas barras (variável de ambiente TASKBEAT_TEST_BARS=1):
/// para medir o card com as barras mexendo sem tocar música.
fn test_bars() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("TASKBEAT_TEST_BARS").is_some_and(|v| v == "1"))
}

pub(super) fn run(shared: Arc<Shared>) -> windows::core::Result<()> {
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

    pub(super) fn scale(&self) -> f32 {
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

    /// Aleatório e repetir à vista na barra, com o player de agora.
    pub(super) fn bar_toggles(&self) -> (bool, bool) {
        ui::bar_toggles(&self.cfg, &self.media)
    }

    pub(super) fn bar_launchers(&self) -> usize {
        if self.cfg.card_launchers && self.cfg.launcher_place.taskbar() { self.apps.len() } else { 0 }
    }

    pub(super) fn widget_layout(&self) -> Option<WLayout> {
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

    /// Uma vez, depois que tudo carregou: devolve a memória usada só na inicialização.
    fn maybe_trim(&mut self, now: Instant) {
        if !self.trimmed && now - self.started > Duration::from_secs(12) {
            self.trimmed = true;
            system::trim_memory();
        }
    }

    // ------------------------------------------------------------ entrada

    /// Pede para procurar os botões de aleatório/repetir na página do player
    /// (só nos players sem esses controles pelo Windows). `force`: mesmo que a
    /// música não tenha mudado (o card acabou de abrir: relê o repetir).
    pub(super) fn probe_web(&mut self, force: bool) {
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
}

fn same_art(a: &Option<Arc<Image>>, b: &Option<Arc<Image>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}
