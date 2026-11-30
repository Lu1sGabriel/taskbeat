//! O quadro da janela.

use super::*;

impl St {
    // ------------------------------------------------------------ desenho
    pub(super) fn render(&mut self) {
        if !self.visible {
            return;
        }
        let now = Instant::now();
        let dt = (now - self.last_step).as_secs_f32().min(0.1);
        self.last_step = now;
        // Barrinha: aparece com o mouse em cima (com o clique atravessando, nunca há mouse).
        let tools_target = if self.hover.is_some() && !self.fullscreen { 1.0 } else { 0.0 };
        if self.tools != tools_target {
            let step = dt / TOOLS_ANIM;
            self.tools = if tools_target > self.tools { (self.tools + step).min(1.0) } else { (self.tools - step).max(0.0) };
        }
        let mixer_target = if self.mixer_open { 1.0 } else { 0.0 };
        if self.mixer_anim != mixer_target {
            let step = dt / MIXER_ANIM;
            self.mixer_anim = if mixer_target > self.mixer_anim { (self.mixer_anim + step).min(1.0) } else { (self.mixer_anim - step).max(0.0) };
        }
        if self.anim.is_some_and(|(_, t0)| t0.elapsed().as_secs_f32() >= LINE_ANIM) {
            self.anim = None;
        }
        if self.change.as_ref().is_some_and(|(t0, _)| t0.elapsed().as_secs_f32() >= TRACK_ANIM) {
            self.change = None;
        }
        let lyr_alpha = self.lyr_at.map(|t| (t.elapsed().as_secs_f32() / LYRIC_FADE).min(1.0)).unwrap_or(1.0);
        if self.has_volume() {
            self.volume.get_or_insert_with(Volume::new).poll();
        }
        let pb = self.playback();
        self.icons.observe(&pb);
        // Dica (aparece depois de um instante parado) e aviso (some sozinho).
        let tip_a = self.tip.map(|(_, t0)| ((t0.elapsed().as_secs_f32() - TIP_DELAY) / 0.12).clamp(0.0, 1.0)).unwrap_or(0.0);
        if self.toast.as_ref().is_some_and(|(_, t0)| t0.elapsed().as_secs_f32() >= TOAST_SECS) {
            self.toast = None;
        }
        let toast_a = self.toast.as_ref().map(|(_, t0)| {
            let e = t0.elapsed().as_secs_f32();
            (e / 0.15).min(1.0) * ((TOAST_SECS - e) / 0.4).clamp(0.0, 1.0)
        });
        let toast_moving = self.toast.as_ref().is_some_and(|(_, t0)| {
            let e = t0.elapsed().as_secs_f32();
            e < 0.15 || e > TOAST_SECS - 0.4
        });
        // Fundo animado da tela cheia: o relógio só anda tocando.
        let bg_anim = self.fullscreen && self.lc().animated_bg && pb.playing;
        if bg_anim {
            self.bg_clock += dt as f64;
        }
        let busy = self.anim.is_some()
            || self.tools != tools_target
            || self.mixer_anim != mixer_target
            || self.icons.running()
            || self.seek.is_some()
            || self.vol_drag
            || self.mix_drag.is_some()
            || (tip_a > 0.0 && tip_a < 1.0)
            || toast_moving
            || self.change.is_some()
            || lyr_alpha < 1.0;
        if let Some(p) = &self.pacer {
            p.set_active(busy || bg_anim);
        }
        let Some(mon) = self.mon else { return };
        // Só o fundo mexendo: ~24 quadros por segundo bastam (movimento lento).
        if bg_anim && !busy && self.surface.is_some() && now - self.bg_frame < BG_FRAME {
            return;
        }
        // Pula quadros iguais (ex.: o relógio sem mudar de segundo).
        let sig = (
            pb.pos.floor() as i64,
            ui::layer_key((
                (hcode(self.hover), hcode(self.pressed), self.cur, pb.playing, (pb.volume * 200.0) as i32, pb.muted),
                (self.tools.to_bits(), self.scroll.to_bits(), tip_a.to_bits(), toast_a.map(f32::to_bits), self.mixer_anim.to_bits(), self.mix_scroll.to_bits()),
                self.shared.mixer_version.load(Ordering::Relaxed),
            )),
        );
        if !busy && !bg_anim && self.last_sig == Some(sig) && self.surface.is_some() {
            return;
        }
        self.last_sig = Some(sig);
        self.bg_frame = now;
        let s = self.scale;
        let mut tr = self.tr.take().unwrap_or_else(TextRenderer::new);
        tr.set_scale(s);
        tr.set_capacity(260);
        let focus = self.focus();
        let mixer = (self.has_player() && self.lc().mixer).then(|| self.mixer_view());
        let mix_geo = mixer.as_ref().map(|m| (m.apps.len(), ui::ease_move(self.mixer_anim), self.mix_scroll));
        let geo = if self.fullscreen {
            view::fullscreen_geometry((mon.rc.right - mon.rc.left) as f32, (mon.rc.bottom - mon.rc.top) as f32, s)
        } else {
            let frame = LyricFrame { lyrics: &self.lyrics, lines: &self.lines, focus, scroll: self.scroll };
            let caption = if self.cfg.lyrics.layout == Layout::Caption { view::caption_content(&mut tr, &frame, &self.cfg.lyrics, s) } else { (0.0, 0.0) };
            view::geometry(&self.cfg.lyrics, &self.card_cfg, s, caption, mix_geo)
        };
        let pos = if self.drag.is_some_and(|d| d.moved) {
            self.pos
        } else if let Some(r) = self.resize.filter(|r| r.moved) {
            // As bordas que não estão sendo arrastadas ficam onde estavam.
            let x = if r.edge & view::EDGE_L != 0 { r.card0.right() - geo.card.w } else { r.card0.x };
            let y = if r.edge & view::EDGE_T != 0 { r.card0.bottom() - geo.card.h } else { r.card0.y };
            ((x - geo.card.x).round() as i32, (y - geo.card.y).round() as i32)
        } else {
            self.place(&geo, &mon)
        };
        let (w, h) = (geo.w as i32, geo.h as i32);
        let tip_text = self.tip.map(|(h, _)| self.tip_text(h)).filter(|_| tip_a > 0.0);
        let toast_text = self.toast.as_ref().map(|(m, _)| m.clone());
        let change = self.change.as_ref().map(|(t0, old)| (old, (t0.elapsed().as_secs_f32() / TRACK_ANIM).min(1.0)));
        let hires = self.hires.as_ref().filter(|(t, _)| *t == self.media.title).map(|(_, i)| i.clone());
        Surface::ensure(&mut self.surface, w, h);
        let Some(surface) = self.surface.as_mut() else {
            self.tr = Some(tr);
            return;
        };
        let card_hit = |h: Option<LHit>| match h {
            Some(LHit::Card(h)) => Some(h),
            _ => None,
        };
        let it = Interact {
            hover: card_hit(self.hover),
            pressed: card_hit(self.pressed),
            drag: if self.seek.is_some() {
                Some(Hit::Seek)
            } else if self.vol_drag {
                Some(Hit::Vol)
            } else {
                self.mix_drag.as_ref().map(|(i, _)| Hit::MixVol(*i as u8))
            },
            fx: self.icons.fx(self.cfg.icon_anim),
            ..Default::default()
        };
        {
            let mut cv = surface.canvas();
            cv.clear();
            let v = View {
                card_cfg: &self.card_cfg,
                lc: &self.cfg.lyrics,
                colors: &self.colors,
                media: &self.media,
                pb,
                it,
                hover: self.hover,
                tools: ui::ease_out_cubic(self.tools),
                bg_time: Some(self.bg_clock),
                hires: hires.as_deref(),
                change,
                mixer: mixer.as_ref(),
                lyr_alpha,
                tip: tip_text.as_deref().map(|t| (t, tip_a)),
                toast: toast_text.as_deref().zip(toast_a),
                frame: LyricFrame { lyrics: &self.lyrics, lines: &self.lines, focus, scroll: self.scroll },
                s,
            };
            view::draw(&mut cv, &mut tr, &geo, &v, &mut self.bg);
        }
        surface.present_at(self.hwnd, pos.0, pos.1 as f32, 1.0);
        if self.resize.is_none() && (pos != self.pos || self.geo.w != geo.w || self.geo.h != geo.h) {
            log::info(&format!("letra: janela em {pos:?}, {w}x{h}, escala {s}"));
        }
        self.tr = Some(tr);
        self.geo = geo;
        self.pos = pos;
        // SAFETY: só consulta e mostra a janela desta thread. O empréstimo da superfície
        // já acabou, e o `wndproc` chamado por ShowWindow/SetWindowPos não toca no `St`.
        unsafe {
            if !IsWindowVisible(self.hwnd).as_bool() {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }
}
