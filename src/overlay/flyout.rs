//! O card expandido e o mixer dele.

use super::*;

/// Linhas do mixer na ordem `order` (a da abertura; os que não estão nela,
/// no fim), com os sons do sistema em cima, como no Mixer do Windows.
fn mix_arrange(apps: &mut [crate::shared::MixApp], order: &[String]) {
    apps.sort_by_key(|a| (!a.system, order.iter().position(|k| *k == a.key).unwrap_or(usize::MAX)));
}

/// Quanto tempo o valor mudado no mixer vale por cima do publicado.
const MIX_HOLD: Duration = Duration::from_millis(1200);

impl Overlay {
    /// Quantos atalhos vão no card e na barra.
    fn card_launchers(&self) -> usize {
        if self.cfg.card_launchers && self.cfg.launcher_place.card() { self.apps.len() } else { 0 }
    }

    pub(super) fn card_layout(&self) -> CLayout {
        let s = self.scale();
        let rows = self.cfg.card_mixer.then(|| self.shared.mixer.lock().unwrap().apps.len());
        let base = CLayout::build(s, &self.cfg, self.media.dur > 0.0).with_launchers(self.card_launchers(), s);
        // Linhas à vista: até 7, menos se o card aberto não couber na tela.
        let room = self.placement.map(|p| (p.mon_bottom - p.mon_top) as f32 - (p.h as f32) - 40.0 * s).unwrap_or(f32::MAX);
        let max_rows = ((room - base.h - 50.0 * s) / (36.0 * s)).floor().clamp(3.0, crate::shared::MIXER_ROWS as f32) as usize;
        base.with_mixer(rows, ui::ease_move(self.mixer_anim), self.mix_scroll, max_rows, s)
    }

    /// Abre ou fecha o mixer de volume (a thread dele só trabalha aberto).
    pub(super) fn set_mixer(&mut self, open: bool) {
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

    /// Lista das saídas de áudio (menu do app, embaixo do nome da saída no
    /// mixer); escolher uma a torna a padrão.
    pub(super) fn pick_output(&mut self, now: Instant) {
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
    pub(super) fn mix_row(&self, i: usize) -> Option<(String, f32, bool)> {
        self.mixer_view().apps.get(i).map(|a| (a.key.clone(), a.volume, a.muted))
    }

    /// Volume (ou mudo) do app `key`: mostra na hora e manda para a thread.
    pub(super) fn set_mix(&mut self, key: &str, volume: Option<f32>, mute: Option<bool>, now: Instant) {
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

    pub(super) fn open_flyout(&mut self, now: Instant) {
        self.probe_web(true);
        self.flyout_open = true;
        self.flyout_last_hover = now;
        self.popup_start = None;
        self.popup_wait = None;
    }

    // ------------------------------------------------------------ card expandido

    /// Desenha o card (abrindo, aberto ou fechando). Devolve se ele precisa
    /// de quadros seguidos (animação, barras tocando); parado, só é
    /// redesenhado quando algo nele muda.
    pub(super) fn update_flyout(&mut self, now: Instant, dt: f32, placement: Option<Placement>, pb: Playback, live_bars: bool) -> bool {
        self.flyout_decorative = false;
        let opening = self.flyout_open && placement.is_some();
        self.flyout_anim.step(opening, dt, self.cfg.card_anim, self.cfg.anim_speed, Which::Card);
        let Some(p) = placement.filter(|_| self.flyout_anim.visible()) else {
            if self.flyout.shown {
                ui::forget_layers(ui::LayerTag::Card);
            }
            self.flyout.hide();
            self.hover_f = None;
            self.flyout_anim = CardMotion::default();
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
        let pose = self.flyout_anim.pose(Ctx { bar_below: p.taskbar_bottom_edge, travel });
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
            anim: self.flyout_anim.moving(),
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
}

#[cfg(test)]
mod tests {
    use super::mix_arrange;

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
