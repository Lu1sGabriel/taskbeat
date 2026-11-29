//! Mixer de volume do card.

use super::*;

impl CLayout {
    /// Acrescenta o mixer de volume embaixo do card: a setinha e, aberto
    /// (`open` de 0 a 1), as linhas de `rows` apps. `None`: opção desligada.
    /// Mixer com `rows` apps (`None`: sem mixer), aberto `open` (0..1), a lista
    /// rolada `scroll` px lógicos e no máximo `max_rows` linhas à vista.
    pub fn with_mixer(mut self, rows: Option<usize>, open: f32, scroll: f32, max_rows: usize, s: f32) -> Self {
        let Some(n) = rows else { return self };
        let pad = 16.0 * s;
        let top = self.card.bottom() - 4.0 * s;
        let visible = n.clamp(1, max_rows.clamp(1, crate::shared::MIXER_ROWS));
        let full = mixer_height(visible, s);
        let h = (full * open.clamp(0.0, 1.0)).round();
        self.mixer_open = open.clamp(0.0, 1.0);
        self.mixer_area = RectF::new(self.card.x, top, self.card.w, h);
        self.mixer_head = RectF::new(self.card.x + pad, top + 6.0 * s, self.card.w - 2.0 * pad, 22.0 * s);
        let hd = self.mixer_head;
        self.mixer_dev = RectF::new(hd.x + hd.w * 0.42, hd.y - 3.0 * s, hd.w * 0.58 + 6.0 * s, hd.h + 6.0 * s);
        self.mixer_list = RectF::new(self.card.x, top + 30.0 * s, self.card.w, visible as f32 * 36.0 * s + 2.0 * s);
        self.mixer_scroll_max = n.saturating_sub(visible) as f32 * 36.0;
        let off = (scroll.clamp(0.0, self.mixer_scroll_max) * s).round();
        self.mixer_scroll = off;
        self.mixer_rows = (0..n)
            .map(|i| {
                let row = RectF::new(self.card.x + pad, top + 32.0 * s + i as f32 * 36.0 * s - off, self.card.w - 2.0 * pad, 34.0 * s);
                let slider = RectF::new(row.x + 140.0 * s, row.y, row.w - 140.0 * s - 40.0 * s, row.h);
                let mute = RectF::new(row.right() - 34.0 * s, row.y, 34.0 * s, row.h);
                (row, slider, mute)
            })
            .collect();
        self.mixer_btn = Some(RectF::new(self.card.cx() - 24.0 * s, top + h, 48.0 * s, 20.0 * s));
        self.grown = h;
        let extra = h + 18.0 * s;
        self.card.h += extra;
        self.h += extra;
        self
    }
}

/// Altura do mixer aberto com `n` linhas à vista.
fn mixer_height(n: usize, s: f32) -> f32 {
    32.0 * s + n.max(1) as f32 * 36.0 * s + 6.0 * s
}

/// Mixer de volume: cabeçalho com o dispositivo de saída, uma linha por app
/// (ícone, nome, slider, mudo) e a setinha que abre e fecha.
pub(super) fn mixer_section(cv: &mut Canvas, tr: &mut TextRenderer, l: &CLayout, f: &CardFrame, mx: &crate::shared::MixerState) {
    let (s, th) = (f.s, &f.theme);
    let it = f.it.styled(f.cfg);
    if l.mixer_area.h > 0.5 {
        let a = l.mixer_open;
        let clip = cv.clip_rect();
        cv.set_clip(clip.intersect(l.mixer_area));
        let top = l.mixer_area.y;
        cv.fill_rrect(
            Edges { x0: l.card.x + 16.0 * s, y0: top, x1: l.card.right() - 16.0 * s, y1: top + s },
            0.5 * s,
            (if th.dark { 0.10 } else { 0.08 }) * a,
            th.fg,
        );
        let hd = l.mixer_head;
        text(
            &mut DrawCtx { cv, tr, s },
            crate::i18n::tr("VOLUME POR APP"),
            RectF::new(hd.x, hd.y, hd.w * 0.5, hd.h),
            Ink { font: Font::Label, c: th.fg, a: 0.62 * a },
        );
        if !mx.device.is_empty() {
            // Saída padrão: clica para escolher outra (seta para baixo ao lado).
            let hot = f.it.hover == Some(Hit::MixDevice);
            let max_w = hd.w * 0.55 - 20.0 * s;
            let dev_w = tr.mask(&mx.device, Font::Small, max_w as i32, hd.h as i32, Align::Left).used_width().min(max_w);
            let chip = RectF::new(hd.right() - dev_w - 24.0 * s, hd.y - 2.0 * s, dev_w + 28.0 * s, hd.h + 4.0 * s);
            if hot {
                hover_bg(cv, chip, 6.0 * s, th, f.it.pressed == Some(Hit::MixDevice));
            }
            text(
                &mut DrawCtx { cv, tr, s },
                &mx.device,
                RectF::new(chip.x + 6.0 * s, hd.y, dev_w, hd.h),
                Ink { font: Font::Small, c: th.fg, a: (if hot { 0.85 } else { 0.6 }) * a },
            );
            let arrow = RectF::new(chip.right() - 21.0 * s, hd.y + 1.0 * s, 18.0 * s, hd.h - 2.0 * s);
            chevron(cv, arrow, 0.0, th.fg, (if hot { 0.85 } else { 0.55 }) * a, s * 0.75);
        }
        if mx.apps.is_empty() {
            if let Some((row, _, _)) =
                l.mixer_rows.first().copied().or(Some((RectF::new(hd.x, hd.bottom() + 4.0 * s, hd.w, 34.0 * s), RectF::default(), RectF::default())))
            {
                text(&mut DrawCtx { cv, tr, s }, crate::i18n::tr("Nenhum app com som agora"), row, Ink { font: Font::Caption, c: th.fg, a: 0.55 * a });
            }
        }
        // Linhas: só as que estão na faixa à vista (a lista rola).
        cv.set_clip(clip.intersect(l.mixer_area).intersect(l.mixer_list));
        for (i, (app, (row, slider_r, mute_r))) in mx.apps.iter().zip(&l.mixer_rows).enumerate() {
            if row.bottom() < l.mixer_list.y || row.y > l.mixer_list.bottom() {
                continue;
            }
            // Ícone, nome (apagado se o app não está tocando agora) e slider.
            let k = (18.0 * s).round();
            let ir = RectF::new(row.x.round(), (row.cy() - k / 2.0).round(), k, k);
            match (&app.icon, app.system) {
                (Some(img), _) => cv.draw_image(ir, img, 0.0, a),
                _ => glyph_pose(
                    &mut DrawCtx { cv, tr, s },
                    ir.inset(-2.0 * s),
                    G_VOL3,
                    Ink { font: Font::IconSmall, c: th.fg, a: 0.8 * a },
                    Pose::REST,
                    vec_em(&it, Font::IconSmall, s),
                ),
            }
            let name = if app.system { crate::i18n::tr("Sons do sistema") } else { app.name.as_str() };
            text(
                &mut DrawCtx { cv, tr, s },
                name,
                RectF::new(ir.right() + 10.0 * s, row.y, slider_r.x - ir.right() - 18.0 * s, row.h),
                Ink { font: Font::Caption, c: th.fg, a: (if app.active { 0.95 } else { 0.62 }) * a },
            );
            let hot = matches!(f.it.hover, Some(Hit::MixVol(h)) if h as usize == i) || matches!(f.it.drag, Some(Hit::MixVol(h)) if h as usize == i);
            if let Some((x0, x1)) = l.mix_track(i, s) {
                // Mesma cor do slider de volume principal, logo acima.
                let v = mx.fill.get(i).copied().unwrap_or(if app.muted { 0.0 } else { app.volume });
                slider(cv, SliderPos { x0, x1, cy: slider_r.cy(), t: v }, th, hot, hot, s);
            }
            let mh = Hit::MixMute(i as u8);
            if f.it.hover == Some(mh) {
                let kk = mute_r.h - 6.0 * s;
                hover_bg(cv, RectF::new(mute_r.cx() - kk / 2.0, mute_r.cy() - kk / 2.0, kk, kk), kk / 2.0, th, f.it.pressed == Some(mh));
            }
            let g = if app.muted || app.volume <= 0.0 { G_MUTE } else { G_VOL2 };
            ctrl_glyph(&mut DrawCtx { cv, tr, s }, *mute_r, g, Ink { font: Font::IconSmall, c: th.fg, a: 0.85 * a }, &it, mh);
        }
        // Barra fina de rolagem, com mais apps do que linhas.
        if l.mixer_scroll_max > 0.0 {
            let list = l.mixer_list;
            let track = RectF::new(l.card.right() - 8.0 * s, list.y + 4.0 * s, 3.0 * s, list.h - 8.0 * s);
            let n = mx.apps.len().max(1) as f32;
            let shown = (list.h / (36.0 * s)).floor().max(1.0);
            let th_h = (track.h * shown / n).max(18.0 * s).min(track.h);
            let t = l.mixer_scroll / (l.mixer_scroll_max * s).max(1.0);
            let y = track.y + (track.h - th_h) * t.clamp(0.0, 1.0);
            cv.fill_rrect(Edges { x0: track.x, y0: y, x1: track.right(), y1: y + th_h }, 1.5 * s, (if th.dark { 0.30 } else { 0.25 }) * a, th.fg);
        }
        cv.set_clip(clip);
    }
    // Setinha (vira para cima com o mixer aberto).
    if let Some(b) = l.mixer_btn {
        let hot = f.it.hover == Some(Hit::MixToggle);
        if hot {
            hover_bg(cv, b.inset(2.0 * s), b.h / 2.0, th, f.it.pressed == Some(Hit::MixToggle));
        }
        chevron(cv, b, l.mixer_open, th.fg, if hot { 0.9 } else { 0.55 }, s);
    }
}
