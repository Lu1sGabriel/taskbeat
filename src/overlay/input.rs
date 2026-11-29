//! Mouse e teclado: cliques, arrastos e as teclas de bloqueio.

use super::*;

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

impl Overlay {
    /// Instala/remove o hook de teclado conforme as opções de Caps/Num Lock.
    pub(super) fn update_hook(&mut self) {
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

    // ------------------------------------------------------------ teclas de bloqueio

    pub(super) fn process_lock_keys(&mut self, now: Instant) {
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

    fn frac(x: f32, track: Option<(f32, f32)>) -> Option<f32> {
        let (x0, x1) = track?;
        Some(((x - x0) / (x1 - x0)).clamp(0.0, 1.0))
    }

    pub(super) fn process_input(&mut self, now: Instant) -> bool {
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
}
