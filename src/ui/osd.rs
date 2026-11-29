//! Aviso de Caps Lock e Num Lock.

use super::*;

/// Desfoque (px físicos) do fundo acrílico do aviso de teclas.
pub fn osd_blur_px(cfg: &Config, s: f32) -> f32 {
    (4.0 + cfg.osd_blur as f32 * 0.4) * s
}

pub fn osd_wants_backdrop(cfg: &Config) -> bool {
    cfg.osd_material == OsdMaterial::Acrylic
}

// ---------------------------------------------------------------- Caps Lock / Num Lock

/// Tamanho do cartão do aviso (sem a margem da sombra), em pixels físicos.
pub fn osd_card(s: f32, cfg: &Config) -> (f32, f32) {
    let k = s * cfg.osd_size.factor();
    let w = if cfg.osd_switch { 236.0 } else { 184.0 };
    (w * k, 64.0 * k)
}

pub fn osd_size(s: f32, cfg: &Config) -> (f32, f32) {
    let m = SHADOW_MARGIN * s;
    let (w, h) = osd_card(s, cfg);
    (w + 2.0 * m, h + 2.0 * m)
}

fn osd_dark(cfg: &Config, colors: &Colors) -> bool {
    match cfg.osd_theme {
        ThemeMode::Auto => system_dark(colors),
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
    }
}

/// Fundo do aviso no material "Cor de destaque".
fn osd_accent_bg(cfg: &Config, colors: &Colors) -> Rgb {
    if osd_dark(cfg, colors) { lerp3(colors.accent, [0.0; 3], 0.18) } else { colors.accent }
}

/// Cores do aviso de teclas (tema próprio; destaque do Windows). No material
/// "Cor de destaque" o cartão é a cor e o ícone aceso fica no contraste dela.
pub fn osd_theme(cfg: &Config, colors: &Colors) -> Theme {
    if cfg.osd_material == OsdMaterial::Accent {
        let bg = osd_accent_bg(cfg, colors);
        let fg = on_color(bg);
        return Theme { fg, accent: fg, on_accent: bg, dark: luma(bg) < 0.5, style: Style::of(cfg) };
    }
    let dark = osd_dark(cfg, colors);
    let fg = if dark { [1.0; 3] } else { [0.08, 0.08, 0.09] };
    let accent = if dark { colors.accent_light } else { colors.accent };
    Theme { fg, accent, on_accent: on_color(accent), dark, style: Style::of(cfg) }
}

/// Um quadro do aviso de teclas.
pub struct OsdFrame<'a> {
    pub cfg: &'a Config,
    pub colors: &'a Colors,
    pub th: &'a Theme,
    /// Nome da tecla.
    pub key: &'a str,
    /// Num Lock (senão Caps Lock).
    pub num: bool,
    pub on: bool,
    /// Segundos desde que apareceu.
    pub t: f32,
    /// O que está atrás, já desfocado (material acrílico).
    pub backdrop: Option<&'a Image>,
}

/// Aviso de tecla de bloqueio: cartão (sólido, acrílico ou colorido) com ícone
/// que "acende" quando liga.
pub fn draw_osd(ctx: &mut DrawCtx, f: &OsdFrame) {
    let s = ctx.s;
    let OsdFrame { cfg, colors, th, key, num, on, t, backdrop } = *f;
    let m = SHADOW_MARGIN * s;
    let k = s * cfg.osd_size.factor();
    let (cw, ch) = osd_card(s, cfg);
    let card = RectF::new(m, m, cw, ch);
    let st = Style::of(cfg);
    let radius = match cfg.osd_shape {
        OsdShape::Pill => card.h / 2.0,
        OsdShape::Rounded => st.card_radius() * k,
        OsdShape::Square => 5.0 * k,
    };
    let opacity = cfg.osd_opacity as f32 / 100.0;
    ctx.cv.drop_shadow(card, radius, 22.0 * s, 7.0 * s, (if th.dark { 0.5 } else { 0.22 }) * (0.4 + 0.6 * opacity));
    let base: Rgb = if th.dark { [0.13, 0.13, 0.14] } else { [0.975, 0.975, 0.98] };
    match (cfg.osd_material, backdrop) {
        (OsdMaterial::Accent, _) => ctx.cv.fill_round(card, radius, osd_accent_bg(cfg, colors), opacity),
        (OsdMaterial::Acrylic, Some(b)) => {
            // Sem a sombra por baixo: no Mac o fundo é translúcido (desfoque do sistema).
            ctx.cv.erase_round(card, radius);
            acrylic(ctx.cv, card, radius, b, base, opacity * 0.78)
        }
        _ => ctx.cv.fill_round(card, radius, base, opacity),
    }
    match st.look {
        crate::config::Look::Palco => ctx.cv.stroke_round(card, radius, s, if th.dark { [1.0; 3] } else { [0.0; 3] }, if th.dark { 0.12 } else { 0.08 }),
        _ => {
            if st.look == crate::config::Look::Estudio && cfg.osd_material != OsdMaterial::Accent {
                look::graphite(ctx.cv, card, radius, th.dark, 0.18);
            }
            look::finish(ctx.cv, card, radius, st, th.dark, 0.0, s);
        }
    }

    let (f_sym, f_key, f_state, f_icon) = match cfg.osd_size {
        OsdSize::Compact => (Font::CardTitle, Font::Title, Font::Small, Font::Icon),
        OsdSize::Normal => (Font::Display, Font::BodyStrong, Font::Caption, Font::IconLg),
        OsdSize::Large => (Font::Hero, Font::CardTitle, Font::Body, Font::IconHero),
    };

    // Ícone: círculo (ou quadrado, seguindo os cantos) que acende na cor de destaque.
    let pop = ease_out_back(t / 0.45);
    let full = 40.0 * k;
    let d = full * (0.75 + 0.25 * pop);
    let c = RectF::new(card.x + 12.0 * k + (full - d) / 2.0, card.cy() - d / 2.0, d, d);
    let icon_r = match cfg.osd_shape {
        OsdShape::Pill => d / 2.0,
        OsdShape::Rounded => (st.card_radius() * 0.7).max(st.scale(6.0)) * k,
        OsdShape::Square => 4.0 * k,
    };
    let lit = if on { ease_out_cubic(t / 0.3) } else { 1.0 - ease_out_cubic(t / 0.3) };
    ctx.cv.fill_round(c, icon_r, th.fg, 0.10 * (1.0 - lit));
    ctx.cv.fill_round(c, icon_r, th.accent, lit);
    let sym_c = lerp3(th.fg, th.on_accent, lit);
    match cfg.osd_icon {
        OsdIcon::Letter => text_center(ctx, if num { "1" } else { "A" }, c, Ink { font: f_sym, c: sym_c, a: 1.0 }),
        OsdIcon::Lock => glyph(ctx, c, if on { G_LOCK } else { G_UNLOCK }, Ink { font: f_icon, c: sym_c, a: 1.0 }),
        OsdIcon::Keyboard => glyph(ctx, c, if num { G_NUMPAD } else { G_KEYBOARD }, Ink { font: f_icon, c: sym_c, a: 1.0 }),
    }

    let tx = card.x + 64.0 * k;
    let right = if cfg.osd_switch { card.right() - 64.0 * k } else { card.right() - 14.0 * k };
    text(ctx, key, RectF::new(tx, card.y + 11.0 * k, right - tx, 22.0 * k), Ink { font: f_key, c: th.fg, a: 1.0 });
    let state = crate::i18n::tr(if on { "Ativado" } else { "Desativado" });
    text(
        ctx,
        state,
        RectF::new(tx, card.y + 33.0 * k, right - tx, 19.0 * k),
        Ink { font: f_state, c: if on { th.accent } else { th.fg }, a: if on { 1.0 } else { 0.65 } },
    );

    if cfg.osd_switch {
        let sw = RectF::new(card.right() - 56.0 * k, card.cy() - 10.0 * k, 40.0 * k, 20.0 * k);
        let e = if on { ease_out_cubic(t / 0.35) } else { 1.0 - ease_out_cubic(t / 0.35) };
        look::switch(ctx.cv, sw, st, &look::Switch { e, on_c: th.accent, knob_on: th.on_accent, fg: th.fg, en: 1.0, hot: 0.0 }, k);
    }
}
