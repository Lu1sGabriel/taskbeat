//! Peças comuns aos componentes: texto, ícone, capa, botões e sliders.

use super::*;

impl Sides {
    pub(super) fn of(choice: crate::config::SideColor, alpha: i32, mid: Rgb, th: &Theme, m: &MediaInfo, it: Interact, s: f32) -> Self {
        use crate::config::SideColor;
        let c = match choice {
            // A cor do botão do meio (o fundo do play preenchido ou o ícone).
            SideColor::SameAsMiddle => mid,
            SideColor::White => th.fg,
            SideColor::Album => m.art.as_ref().map(|a| readable(a.vibrant, th.dark)).unwrap_or(th.accent),
            SideColor::Accent => th.accent,
        };
        // Sobre fundo claro, o branco do play fica escuro (como o próprio play).
        let c = if !th.dark && luma(c) > 0.85 { th.fg } else { c };
        Sides { c, a: (alpha as f32 / 100.0).clamp(0.2, 1.0), it, s, st: th.style }
    }

    pub(super) fn draw(&self, cv: &mut Canvas, tr: &mut TextRenderer, r: RectF, g: &str, font: Font, h: Hit) {
        ctrl_glyph(&mut DrawCtx { cv, tr, s: self.s }, r, g, Ink { font, c: self.c, a: self.a }, &self.it, h);
    }

    /// Aleatório/repetir: ligado, ganha o pontinho embaixo.
    pub(super) fn toggle(&self, cv: &mut Canvas, tr: &mut TextRenderer, r: RectF, g: &str, on: bool, h: Hit) {
        self.draw(cv, tr, r, g, Font::IconSmall, h);
        if on {
            // Numa barra fina o botão é baixo: o pontinho desce até sair de
            // baixo do ícone (sem passar da borda do fundo).
            let s = self.s;
            let y = (r.bottom() - 5.0 * s).max(r.cy() + 8.0 * s).min(r.bottom() - 2.0 * s);
            on_mark(cv, r.cx(), y, self.c, self.a, self.st, s);
        }
    }
}

pub fn glyph(ctx: &mut DrawCtx, r: RectF, g: &str, ink: Ink) {
    let m = ctx.tr.mask(g, ink.font, r.w.round().max(1.0) as i32, r.h.round().max(1.0) as i32, Align::Center);
    ctx.cv.blit_mask(r.x.round() as i32, r.y.round() as i32, &m, ink.c, ink.a);
}

pub fn text(ctx: &mut DrawCtx, t: &str, r: RectF, ink: Ink) {
    if t.is_empty() {
        return;
    }
    let m = ctx.tr.mask(t, ink.font, r.w.max(1.0) as i32, r.h.max(1.0) as i32, Align::Left);
    ctx.cv.blit_mask(r.x.round() as i32, r.y.round() as i32, &m, ink.c, ink.a);
}

pub fn text_center(ctx: &mut DrawCtx, t: &str, r: RectF, ink: Ink) {
    let m = ctx.tr.mask(t, ink.font, r.w.max(1.0) as i32, r.h.max(1.0) as i32, Align::Center);
    ctx.cv.blit_mask(r.x.round() as i32, r.y.round() as i32, &m, ink.c, ink.a);
}

pub fn text_right(ctx: &mut DrawCtx, t: &str, right: f32, y: f32, h: f32, ink: Ink) {
    let m = ctx.tr.mask(t, ink.font, (360.0 * ctx.s) as i32, h.max(1.0) as i32, Align::Left);
    let used = m.used_width();
    ctx.cv.blit_mask((right - used).round() as i32, y.round() as i32, &m, ink.c, ink.a);
}

/// Texto que rola quando não cabe (letreiro), com bordas esmaecidas.
pub(crate) fn marquee(ctx: &mut DrawCtx, t: &str, r: RectF, ink: Ink, time: f32, enabled: bool) {
    let (s, Ink { font, c, a }) = (ctx.s, ink);
    if t.is_empty() {
        return;
    }
    let wide = ctx.tr.mask(t, font, (1600.0 * s) as i32, r.h.max(1.0) as i32, Align::Left);
    let used = wide.used_width();
    if used <= r.w || !enabled {
        let m = ctx.tr.mask(t, font, r.w.max(1.0) as i32, r.h.max(1.0) as i32, Align::Left);
        ctx.cv.blit_mask(r.x.round() as i32, r.y.round() as i32, &m, c, a);
        return;
    }
    let (pause, speed, gap) = (2.5f32, 30.0 * s, 42.0 * s);
    let cycle = pause + (used + gap) / speed;
    let phase = time.rem_euclid(cycle);
    let off = if phase < pause { 0.0 } else { (phase - pause) * speed };
    let fade = 12.0 * s;
    let fl = if off > 0.5 { fade } else { 0.0 };
    for k in [0.0, used + gap] {
        ctx.cv.blit_mask_faded(r.x - off + k, r.y.round() as i32, &wide, c, a, FadeClip { clip: r, fade_l: fl, fade_r: fade });
    }
}

pub(crate) fn hover_bg(cv: &mut Canvas, r: RectF, radius: f32, th: &Theme, pressed: bool) {
    let a = if pressed {
        0.06
    } else if th.dark {
        0.10
    } else {
        0.07
    };
    // Pedido redondo (raio = metade do lado): segue o nível de cantos.
    let side = r.w.min(r.h);
    let radius = if radius >= side * 0.5 - 0.5 { th.style.round_btn(side) } else { th.style.scale(radius) };
    cv.fill_round(r, radius, th.fg, a);
}

/// Capa com o formato escolhido (ou ícone do app / nota musical).
/// `source`: `None` esconde o app de origem; `Some(badge)` mostra o ícone do app
/// (sobre a capa quando `badge > 0`, ou no lugar dela quando não há capa).
pub fn draw_art(ctx: &mut DrawCtx, r: RectF, media: &MediaInfo, th: &Theme, shape: Shape, source: Option<f32>) {
    draw_art_a(ctx, r, media, th, shape, source, 1.0);
}

/// Selo do app de origem no canto da capa: círculo com o ícone do app e um vão
/// transparente em volta (recorte), como os selos de notificação do Windows/iOS.
fn source_badge(cv: &mut Canvas, art: RectF, icon: &Image, size: f32, th: &Theme, s: f32, alpha: f32) {
    let (cx, cy) = (art.right() - size * 0.22, art.bottom() - size * 0.22);
    let b = RectF::new(cx - size / 2.0, cy - size / 2.0, size, size);
    let gap = 1.6 * s;
    if alpha >= 0.999 {
        cv.erase_round(b.inset(-gap), size / 2.0 + gap);
    }
    let base: Rgb = if th.dark { [0.16, 0.16, 0.17] } else { [0.98, 0.98, 0.985] };
    cv.fill_circle(cx, cy, size / 2.0, base, alpha);
    cv.stroke_round(b, size / 2.0, (0.8 * s).max(0.8), th.fg, 0.12 * alpha);
    let k = size * 0.74;
    cv.draw_image(RectF::new(cx - k / 2.0, cy - k / 2.0, k, k), icon, k * 0.22, alpha);
}

/// Selo do app no canto da capa do card e do "A seguir": o mesmo da barra,
/// mas com um anel escuro em volta no lugar do recorte (lá o vão mostra a
/// barra; aqui furaria o fundo do card).
pub(super) fn card_badge(cv: &mut Canvas, b: RectF, media: &MediaInfo, th: &Theme, s: f32) {
    let Some(icon) = &media.icon else { return };
    let (cx, cy, r) = (b.cx(), b.cy(), b.w / 2.0);
    cv.fill_circle(cx, cy, r + 2.0 * s, [0.0; 3], 0.42);
    let base: Rgb = if th.dark { [0.16, 0.16, 0.17] } else { [0.98, 0.98, 0.985] };
    cv.fill_circle(cx, cy, r, base, 1.0);
    cv.stroke_round(b, r, (0.8 * s).max(0.8), th.fg, 0.12);
    let k = b.w * 0.74;
    cv.draw_image(RectF::new(cx - k / 2.0, cy - k / 2.0, k, k), icon, k * 0.22, 1.0);
}

pub fn draw_art_a(ctx: &mut DrawCtx, r: RectF, media: &MediaInfo, th: &Theme, shape: Shape, source: Option<f32>, alpha: f32) {
    let s = ctx.s;
    let badge = source.unwrap_or(0.0);
    let icon = if source.is_some() { &media.icon } else { &None };
    let radius = cover_radius(shape, r.w, s, th.style);
    match (&media.art, icon) {
        (Some(a), icon) => {
            ctx.cv.draw_image_cover(r, a, radius, alpha);
            ctx.cv.stroke_round(r, radius, s, th.fg, 0.08 * alpha);
            if let (Some(i), true) = (icon, badge > 0.0) {
                source_badge(ctx.cv, r, i, badge, th, s, alpha);
            }
        }
        (None, Some(i)) => {
            ctx.cv.fill_round(r, radius, th.accent, 0.18 * alpha);
            let k = r.w * 0.6;
            ctx.cv.draw_image(RectF::new(r.cx() - k / 2.0, r.cy() - k / 2.0, k, k), i, 3.0 * s, alpha);
        }
        (None, None) => {
            ctx.cv.fill_round(r, radius, th.accent, 0.28 * alpha);
            glyph(ctx, r, G_MUSIC, Ink { font: if r.w > 64.0 * s { Font::IconXl } else { Font::Icon }, c: th.fg, a: 0.9 * alpha });
        }
    }
}

/// Mini equalizador animado ("tocando agora").
pub(crate) fn eq_indicator(cv: &mut Canvas, r: RectF, color: Rgb, playing: bool, time: f32, s: f32, alpha: f32) {
    let bw = 2.6 * s;
    let gap = 1.8 * s;
    let total = 3.0 * bw + 2.0 * gap;
    let x0 = r.cx() - total / 2.0;
    let base = r.cy() + 6.0 * s;
    for i in 0..3 {
        let h = if playing {
            let ph = time * (7.0 + i as f32 * 1.7) + i as f32 * 2.1;
            (0.3 + 0.7 * (0.5 + 0.5 * ph.sin())) * 12.0 * s
        } else {
            3.0 * s
        };
        let x = x0 + i as f32 * (bw + gap);
        cv.fill_rrect(Edges { x0: x, y0: base - h, x1: x + bw, y1: base }, bw / 2.0, alpha, color);
    }
}

/// Botão do meio (play/pausa): tamanho, formato e estado.
#[derive(Clone, Copy)]
pub(crate) struct PlayBtn {
    pub size: f32,
    pub shape: Shape,
    pub playing: bool,
    pub enabled: bool,
}

pub(crate) fn play_button(ctx: &mut DrawCtx, r: RectF, btn: PlayBtn, th: &Theme, it: &Interact) {
    let s = ctx.s;
    let PlayBtn { size, shape, playing, enabled } = btn;
    let hot = it.hover == Some(Hit::Play);
    let pressed = it.pressed == Some(Hit::Play);
    let mut k = size
        * if pressed {
            0.94
        } else if hot {
            1.05
        } else {
            1.0
        };
    // Na troca play↔pausa o botão dá um pulsinho junto com o ícone.
    if let Some(u) = it.fx.progress(Hit::Play) {
        k *= 1.0 + 0.07 * (std::f32::consts::PI * u).sin();
    }
    let b = RectF::new(r.cx() - k / 2.0, r.cy() - k / 2.0, k, k);
    let radius = match shape {
        Shape::Circle => k / 2.0,
        Shape::Rounded => th.style.scale(8.0 * s),
        Shape::Square => 4.0 * s * th.style.scale(1.0).min(1.0),
    };
    let en = if enabled { 1.0 } else { 0.35 };
    if th.style.look == crate::config::Look::Estudio {
        // Estúdio: liso, sem brilho nem sombra; uma linha fina em volta.
        ctx.cv.fill_round(b, radius, if hot { lerp3(th.accent, [1.0; 3], 0.08) } else { th.accent }, en);
        ctx.cv.stroke_round(b, radius, s, if luma(th.accent) > 0.6 { [0.0; 3] } else { [1.0; 3] }, 0.14 * en);
    } else if th.style.look == crate::config::Look::Ilha {
        // Ilha: botão claro com sombra macia (sem brilho colorido) e reflexo no alto.
        if enabled {
            ctx.cv.drop_shadow(b, radius, 10.0 * s, 3.0 * s, if th.dark { 0.34 } else { 0.16 });
        }
        let (top, bot) = (lerp3(th.accent, [1.0; 3], 0.22), th.accent);
        let (y0, h) = (b.y, b.h);
        ctx.cv.fill_rrect_ca(b.x, b.y, b.right(), b.bottom(), radius, |_, y| (lerp3(top, bot, ((y - y0) / h).clamp(0.0, 1.0).sqrt()), en));
        ctx.cv.stroke_round(b, radius, s, [1.0; 3], 0.32 * en);
    } else if it.glow {
        // Windows: brilho suave na cor do botão por baixo dele e um degradê
        // discreto (mais claro em cima), como um botão com volume.
        if enabled {
            let big = size > 30.0 * s;
            let (blur, dy) = if big { (16.0 * s, 5.0 * s) } else { (9.0 * s, 2.5 * s) };
            ctx.cv.glow(b, radius, blur, dy, th.accent, (if th.dark { 0.55 } else { 0.42 }) * if hot { 1.25 } else { 1.0 });
            ctx.cv.drop_shadow(b, radius, 4.0 * s, 1.0 * s, if th.dark { 0.25 } else { 0.10 });
        }
        let (top, bot) = (lerp3(th.accent, [1.0; 3], 0.14), lerp3(th.accent, [0.0; 3], 0.06));
        let (y0, h) = (b.y, b.h);
        ctx.cv.fill_rrect_ca(b.x, b.y, b.right(), b.bottom(), radius, |_, y| (lerp3(top, bot, ((y - y0) / h).clamp(0.0, 1.0)), en));
        ctx.cv.stroke_round(b, radius, s, [1.0; 3], 0.12 * en);
    } else {
        if enabled {
            ctx.cv.drop_shadow(b, radius, 8.0 * s, 2.0 * s, if th.dark { 0.35 } else { 0.18 });
        }
        ctx.cv.fill_round(b, radius, th.accent, en);
    }
    // Caixa do ícone no tamanho normal (o mesmo desenho em cache em qualquer quadro).
    let font = if size > 30.0 * s { Font::Icon } else { Font::IconSmall };
    let gb = RectF::new(r.cx() - size / 2.0, r.cy() - size / 2.0, size, size);
    play_glyph(ctx, gb, playing, Ink { font, c: th.on_accent, a: en }, it);
}

/// Um botão de liga/desliga: ligado, e se o player deixa mudar.
#[derive(Clone, Copy)]
pub(crate) struct ToggleState {
    pub on: bool,
    pub enabled: bool,
}

pub(crate) fn toggle_glyph(ctx: &mut DrawCtx, r: RectF, g: &str, st: ToggleState, th: &Theme, it: &Interact, h: Hit) {
    let s = ctx.s;
    let ToggleState { on, enabled } = st;
    let c = if on && enabled { th.accent } else { th.fg };
    let a = if !enabled {
        0.3
    } else if on {
        1.0
    } else {
        0.8
    };
    ctrl_glyph(ctx, r, g, Ink { font: Font::IconSmall, c, a }, it, h);
    if on && enabled {
        on_mark(ctx.cv, r.cx(), r.bottom() - 5.0 * s, th.accent, 1.0, th.style, s);
    }
}

/// Marca de "ligado" embaixo do aleatório e do repetir: pontinho, ou um
/// risquinho no Estúdio.
fn on_mark(cv: &mut Canvas, cx: f32, cy: f32, c: Rgb, a: f32, st: Style, s: f32) {
    if st.look == crate::config::Look::Estudio {
        cv.fill_rrect(Edges { x0: cx - 4.0 * s, y0: cy - 0.9 * s, x1: cx + 4.0 * s, y1: cy + 0.9 * s }, 0.5 * s, a, c);
    } else {
        cv.fill_circle(cx, cy, 1.7 * s, c, a);
    }
}

/// Onde fica um slider (da ponta `x0` à `x1`, no meio `cy`) e o valor (0..1).
#[derive(Clone, Copy)]
pub(crate) struct SliderPos {
    pub x0: f32,
    pub x1: f32,
    pub cy: f32,
    pub t: f32,
}

pub(crate) fn slider(cv: &mut Canvas, at: SliderPos, th: &Theme, hot: bool, thumb: bool, s: f32) {
    let SliderPos { x0, x1, cy, t } = at;
    use crate::config::{Corners, Look};
    let st = th.style;
    let xv = x0 + (x1 - x0) * t.clamp(0.0, 1.0);
    match st.look {
        Look::Estudio => {
            // Fader: linha fina, parte cheia em degradê e o botão retangular com risco.
            let h = if hot { 3.0 * s } else { 2.0 * s };
            cv.fill_rrect(Edges { x0, y0: cy - h / 2.0, x1, y1: cy + h / 2.0 }, 0.0, if th.dark { 0.24 } else { 0.18 }, th.fg);
            if xv > x0 + 0.5 {
                look::fill_accent(cv, RectF::new(x0, cy - h / 2.0, xv - x0, h), 0.0, st, th.accent, 1.0);
            }
            if thumb {
                let k = RectF::new(xv - 4.5 * s, cy - 9.0 * s, 9.0 * s, 18.0 * s);
                cv.drop_shadow(k, 2.0 * s, 4.0 * s, 1.0 * s, 0.35);
                cv.fill_round(k, 2.0 * s, if th.dark { [1.0; 3] } else { [0.98; 3] }, 1.0);
                cv.fill_rrect(Edges { x0: k.x + 2.0 * s, y0: cy - 0.5 * s, x1: k.right() - 2.0 * s, y1: cy + 0.5 * s }, 0.0, 0.85, [0.06, 0.06, 0.08]);
            }
        }
        Look::Ilha => {
            // Trilho mais grosso, cheio na cor lisa, botão branco com sombra macia.
            let h = if hot { 7.0 * s } else { 6.0 * s };
            let tr_r = st.r(2.0, h, s);
            cv.fill_rrect(Edges { x0, y0: cy - h / 2.0, x1, y1: cy + h / 2.0 }, tr_r, if th.dark { 0.22 } else { 0.15 }, th.fg);
            if xv > x0 + 0.5 {
                cv.fill_rrect(Edges { x0, y0: cy - h / 2.0, x1: xv.max(x0 + h), y1: cy + h / 2.0 }, tr_r, 1.0, th.accent);
            }
            if thumb {
                let k = if st.round == Corners::Large {
                    RectF::new(xv - 9.0 * s, cy - 9.0 * s, 18.0 * s, 18.0 * s)
                } else {
                    RectF::new(xv - 7.0 * s, cy - 9.5 * s, 14.0 * s, 19.0 * s)
                };
                let kr = st.r(4.0, k.w, s);
                cv.drop_shadow(k, kr, 6.0 * s, 1.5 * s, if th.dark { 0.42 } else { 0.22 });
                cv.fill_round(k, kr, [1.0; 3], 1.0);
                cv.stroke_round(k, kr, s, [0.0; 3], 0.08);
            }
        }
        Look::Palco => {
            // Engrossa sob o mouse; a parte cheia tem um brilho suave da própria cor.
            let h = if hot { 6.0 * s } else { 4.0 * s };
            let tr_r = if st.round == Corners::Small { 1.5 * s } else { h / 2.0 };
            cv.fill_rrect(Edges { x0, y0: cy - h / 2.0, x1, y1: cy + h / 2.0 }, tr_r, if th.dark { 0.22 } else { 0.16 }, th.fg);
            if xv > x0 + 0.5 {
                let bar = RectF::new(x0, cy - h / 2.0, xv - x0, h);
                cv.glow(bar, tr_r, 7.0 * s, 0.0, th.accent, if th.dark { 0.30 } else { 0.18 });
                let (a, b) = (lerp3(th.accent, th.fg, 0.10), th.accent);
                cv.fill_rrect_ca(bar.x, bar.y, bar.right(), bar.bottom(), tr_r, |x, _| (lerp3(a, b, ((x - x0) / (xv - x0).max(1.0)).clamp(0.0, 1.0)), 1.0));
            }
            if thumb {
                let ring = if th.dark { [0.24, 0.24, 0.25] } else { [1.0; 3] };
                if st.round == Corners::Small {
                    // Cantos "Menos": botão retangular com a cor no meio.
                    let k = RectF::new(xv - 7.0 * s, cy - 9.0 * s, 14.0 * s, 18.0 * s);
                    cv.drop_shadow(k, 4.0 * s, 4.0 * s, 1.0 * s, 0.25);
                    cv.fill_round(k, 4.0 * s, ring, 1.0);
                    let d = if hot { 5.5 * s } else { 4.5 * s };
                    cv.fill_round(RectF::new(xv - d / 2.0, cy - d, d, 2.0 * d), 1.5 * s, th.accent, 1.0);
                } else {
                    cv.drop_shadow(RectF::new(xv - 8.0 * s, cy - 8.0 * s, 16.0 * s, 16.0 * s), 8.0 * s, 4.0 * s, 1.0 * s, 0.25);
                    cv.fill_circle(xv, cy, 8.5 * s, ring, 1.0);
                    cv.fill_circle(xv, cy, if hot { 5.2 * s } else { 4.2 * s }, th.accent, 1.0);
                }
            }
        }
    }
}

/// Acrílico do Fluent: o que está atrás (já desfocado) + tinta do tema + granulado.
pub fn acrylic(cv: &mut Canvas, r: RectF, radius: f32, backdrop: &Image, tint: Rgb, tint_alpha: f32) {
    cv.draw_image_cover(r, backdrop, radius, 1.0);
    cv.fill_round(r, radius, tint, tint_alpha);
    cv.grain(r, radius, 0.026);
}

/// "Artista · Álbum" (sem repetir o álbum quando ele é igual ao título/artista).
pub fn artist_album(m: &MediaInfo) -> String {
    let album = m.album.trim();
    let show_album = !album.is_empty() && album != m.title.trim() && album != m.artist.trim();
    match (m.artist.is_empty(), show_album) {
        (false, true) => format!("{} · {}", m.artist, album),
        (true, true) => album.to_string(),
        _ => m.artist.clone(),
    }
}

pub fn fmt_time(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// Sombra da capa: brilho na cor dela + sombra curta, como capas "flutuando".
pub(crate) fn art_shadow(cv: &mut Canvas, r: RectF, radius: f32, art: &Image, th: &Theme, s: f32) {
    cv.glow(r, radius, 22.0 * s, 7.0 * s, art.vibrant, if th.dark { 0.42 } else { 0.30 });
    cv.drop_shadow(r, radius, 12.0 * s, 4.0 * s, if th.dark { 0.40 } else { 0.22 });
}

/// Setinha do mixer (para baixo; vira para cima conforme `open` vai a 1).
pub(crate) fn chevron(cv: &mut Canvas, b: RectF, open: f32, c: Rgb, a: f32, s: f32) {
    // Vira como uma dobradiça: as pontas descem enquanto o bico sobe (fica
    // reta no meio do caminho), em vez de girar de lado.
    let k = (std::f32::consts::PI * open.clamp(0.0, 1.0)).cos();
    let em = 15.0 * s;
    let (w, h) = (b.w.round().max(1.0) as usize, b.h.round().max(1.0) as usize);
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0 + 0.02 * em);
    let (dx, dy, hw) = (0.34 * em, 0.16 * em * k, 0.075 * em);
    let pts = [(cx - dx, cy - dy), (cx, cy + dy), (cx + dx, cy - dy)];
    let mut cov = vec![0u8; w * h];
    let (y0, y1) = ((cy - 0.16 * em - hw - 1.0).floor().max(0.0) as usize, ((cy + 0.16 * em + hw + 1.0).ceil() as usize).min(h));
    let (x0, x1) = ((cx - dx - hw - 1.0).floor().max(0.0) as usize, ((cx + dx + hw + 1.0).ceil() as usize).min(w));
    for y in y0..y1 {
        for x in x0..x1 {
            let mut acc = 0.0;
            for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                acc += (0.5 - sd_path((x as f32 + ox, y as f32 + oy), &pts, hw)).clamp(0.0, 1.0);
            }
            cov[y * w + x] = (acc / 4.0 * 255.0 + 0.5) as u8;
        }
    }
    cv.blit_mask(b.x.round() as i32, b.y.round() as i32, &Mask { w, h, cov }, c, a);
}

/// Dica no estilo do Windows 11 acima de `anchor` (dentro do canvas), com
/// opacidade `a`: aparece subindo um pouco.
pub(super) fn tooltip(cv: &mut Canvas, tr: &mut TextRenderer, msg: &str, anchor: RectF, th: &Theme, a: f32, s: f32) {
    let h = 28.0 * s;
    let cw = cv.w as f32;
    let tw = tr.mask(msg, Font::Caption, (cw - 60.0 * s) as i32, h as i32, Align::Left).used_width();
    let w = (tw + 22.0 * s).round().min(cw - 16.0 * s);
    let x = (anchor.cx() - w / 2.0).clamp(8.0 * s, cw - 8.0 * s - w);
    let y = anchor.y - h - 4.0 * s + (1.0 - ease_enter(a)) * 4.0 * s;
    let r = RectF::new(x.round(), y.round(), w, h);
    let radius = 6.0 * s;
    cv.drop_shadow(r, radius, 12.0 * s, 3.0 * s, (if th.dark { 0.45 } else { 0.18 }) * a);
    cv.fill_round(r, radius, if th.dark { [0.17, 0.17, 0.18] } else { [0.985, 0.985, 0.99] }, a);
    let line: Rgb = if th.dark { [1.0; 3] } else { [0.0; 3] };
    cv.stroke_round(r, radius, s, line, (if th.dark { 0.12 } else { 0.10 }) * a);
    let fg: Rgb = if th.dark { [1.0; 3] } else { [0.1, 0.1, 0.1] };
    text_center(&mut DrawCtx { cv, tr, s }, msg, r, Ink { font: Font::Caption, c: fg, a: 0.92 * a });
}

/// Ícone de um app de música (ou a inicial dele num círculo).
pub(crate) fn launcher_icon(ctx: &mut DrawCtx, r: RectF, app: &crate::shared::Launcher, th: &Theme, a: f32) {
    let ir = RectF::new(r.x.round(), r.y.round(), r.w.round(), r.h.round());
    match &app.icon {
        Some(img) => ctx.cv.draw_image(ir, img, 0.0, a),
        None => {
            ctx.cv.fill_round(ir, ir.w / 2.0, th.accent, 0.9 * a);
            let first: String = app.name.chars().take(1).collect();
            text_center(ctx, &first, ir, Ink { font: Font::Caption, c: th.on_accent, a });
        }
    }
}
