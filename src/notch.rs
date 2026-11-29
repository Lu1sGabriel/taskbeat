//! Widget no notch do MacBook: desenho puro (sem janela), como `ui`.
//!
//! Uma "ilha" preta presa no topo da tela, emendada no notch, em três formas:
//! - **fechada**: capa à esquerda do notch e barras de áudio (ou o indicador
//!   "tocando agora") à direita; em telas sem notch o título fica no meio;
//! - **aberta** (mouse em cima ou clique): cresce para baixo com a capa grande,
//!   título, progresso, botões e volume;
//! - **"A seguir"**: abre pela metade com a próxima música e fecha sozinha.
//!
//! A janela (`mac/notch.rs`) só anima `open`/`peek` e mostra o quadro; as
//! prévias das configurações e as capturas usam as mesmas funções.

// No Windows o módulo só é usado pelas capturas e pelos GIFs.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use crate::config::{AccentSource, Config, NotchBg, NotchWing, ShuffleRepeat};
use crate::render::*;
use crate::shared::{Launcher, MediaInfo};
use crate::text::*;
use crate::ui::{self, DrawCtx, Hit, Ink, Interact, Playback, Theme};

/// Margem da sombra do card aberto (dos lados e embaixo), em pontos.
pub const SHADOW: f32 = 24.0;
const OPEN_W: f32 = 460.0;
const PEEK_W: f32 = 392.0;
/// Largura do título no meio da ilha em telas sem notch.
const CENTER_W: f32 = 190.0;
/// Botão da letra (SF Symbol no Mac; glifo do Segoe nas capturas do Windows).
const G_LYRICS: &str = if cfg!(target_os = "macos") { "quote.bubble" } else { "\u{E7F0}" };
/// Linha de atalhos dos apps de música: lado de cada ícone e espaço entre eles (pontos).
const LAUNCH_SLOT: f32 = 32.0;
const LAUNCH_GAP: f32 = 4.0;

/// Notch da tela, em pixels físicos. Largura 0 = tela sem notch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geom {
    pub notch_w: f32,
    pub notch_h: f32,
}

#[derive(Clone, Debug, Default)]
pub struct NLayout {
    pub s: f32,
    /// Tamanho da superfície (cabe o card aberto com a sombra).
    pub w: f32,
    pub h: f32,
    /// Altura da faixa do notch (o conteúdo aberto começa abaixo dela).
    pub band: f32,
    pub notch: RectF,
    pub closed: RectF,
    pub open: RectF,
    pub peek: RectF,
    // ---- fechada
    pub c_art: RectF,
    pub c_right: RectF,
    pub c_title: Option<RectF>,
    /// Ícone do app de música na ponta direita (`with_wing_app`); clique abre o app.
    pub c_app: Option<RectF>,
    // ---- aberta
    pub art: RectF,
    pub title: RectF,
    pub artist: RectF,
    pub viz: RectF,
    pub seek: Option<RectF>,
    pub shuffle: RectF,
    pub prev: RectF,
    pub play: RectF,
    pub play_size: f32,
    pub next: RectF,
    pub repeat: RectF,
    pub vol_btn: Option<RectF>,
    pub vol: Option<RectF>,
    /// Botão que mostra/esconde a letra na tela (Mac).
    pub lyrics: Option<RectF>,
    /// Atalhos dos apps de música (embaixo do card) e onde vai o nome do que
    /// está sob o mouse.
    pub launch: Vec<RectF>,
    pub launch_label: RectF,
    // ---- "A seguir"
    pub p_art: RectF,
    pub p_text: RectF,
}

impl NLayout {
    pub fn build(s: f32, g: Geom, cfg: &Config, has_seek: bool) -> Self {
        let band = g.notch_h.max(22.0 * s).round();
        let has_notch = g.notch_w > 1.0;
        let wing = (band + 8.0 * s).round();
        let center = if has_notch { g.notch_w } else { CENTER_W * s };
        let closed_w = center + 2.0 * wing;
        let open_w = (OPEN_W * s).max(closed_w + 48.0 * s).round();
        let pad = 20.0 * s;

        // Alturas do card aberto.
        let top = band + 12.0 * s;
        let art = 72.0 * s;
        let controls_y = top + art + 8.0 * s;
        let controls_h = 46.0 * s;
        let mut y = controls_y + controls_h;
        let vol_y = y + 2.0 * s;
        if cfg.show_volume {
            y = vol_y + 30.0 * s;
        }
        let open_h = (y + 12.0 * s).round();
        let peek_w = (PEEK_W * s).max(closed_w + 40.0 * s).round();
        let peek_h = (band + 8.0 * s + 64.0 * s + 14.0 * s).round();

        let m = SHADOW * s;
        let w = open_w + 2.0 * m;
        let h = open_h + m;
        let cx = (w / 2.0).round();
        let mut l = NLayout { s, w, h, band, ..Default::default() };
        l.notch = RectF::new(cx - g.notch_w / 2.0, 0.0, if has_notch { g.notch_w } else { 0.0 }, band);
        l.closed = RectF::new((cx - closed_w / 2.0).round(), 0.0, closed_w.round(), band);
        l.open = RectF::new(cx - open_w / 2.0, 0.0, open_w, open_h);
        l.peek = RectF::new(cx - peek_w / 2.0, 0.0, peek_w, peek_h);

        // Fechada: capa centrada na asa esquerda, barras na direita.
        let a = (band - 12.0 * s).max(14.0 * s).round();
        l.c_art = RectF::new((l.closed.x + (wing - a) / 2.0 + 3.0 * s).round(), ((band - a) / 2.0).round(), a, a);
        let rw = (wing - 16.0 * s).round();
        let rh = (a * 0.78).round();
        l.c_right = RectF::new((l.closed.right() - wing + (wing - rw) / 2.0 - 3.0 * s).round(), ((band - rh) / 2.0).round(), rw, rh);
        if !has_notch {
            l.c_title = Some(RectF::new(l.closed.x + wing, 0.0, center, band));
        }

        // Aberta.
        let ox = l.open.x;
        l.art = RectF::new(ox + pad, top, art, art);
        let col_x = l.art.right() + 16.0 * s;
        let col_w = l.open.right() - pad - col_x;
        let viz_w = 40.0 * s;
        l.viz = RectF::new(l.open.right() - pad - viz_w, top + 5.0 * s, viz_w, 24.0 * s);
        let text_w = col_w - viz_w - 10.0 * s;
        let seek = has_seek && cfg.card_seek;
        // Título e artista centralizados na capa quando não há progresso.
        let ty = if seek { top + 2.0 * s } else { top + (art - 43.0 * s) / 2.0 };
        l.title = RectF::new(col_x, ty.round(), text_w, 24.0 * s);
        l.artist = RectF::new(col_x, (ty + 24.0 * s).round(), text_w, 19.0 * s);
        if seek {
            l.seek = Some(RectF::new(col_x, top + art - 26.0 * s, col_w, 26.0 * s));
        }
        let slot = 58.0 * s;
        let x0 = l.open.cx() - 2.5 * slot;
        let sl = |k: f32| RectF::new((x0 + k * slot).round(), controls_y, slot, controls_h);
        (l.shuffle, l.prev, l.play, l.next, l.repeat) = (sl(0.0), sl(1.0), sl(2.0), sl(3.0), sl(4.0));
        l.play_size = 40.0 * s;
        if cfg.show_volume {
            l.vol_btn = Some(RectF::new(ox + pad - 7.0 * s, vol_y, 30.0 * s, 30.0 * s));
            let vx = ox + pad + 28.0 * s;
            l.vol = Some(RectF::new(vx, vol_y, l.open.right() - pad - vx, 30.0 * s));
        }

        // "A seguir".
        l.p_art = RectF::new(l.peek.x + 16.0 * s, band + 8.0 * s, 64.0 * s, 64.0 * s);
        let px = l.p_art.right() + 14.0 * s;
        l.p_text = RectF::new(px, l.p_art.y, l.peek.right() - 18.0 * s - px, l.p_art.h);
        l
    }

    /// Põe o ícone do app de música na ilha fechada, na ponta direita (espelha
    /// a capa na esquerda). "Barras e app": a ilha cresce igual dos dois lados
    /// (continua centrada no notch) e as barras ficam por dentro; "Só o app":
    /// o ícone fica no lugar das barras.
    pub fn with_wing_app(mut self, mode: NotchWing) -> Self {
        let s = self.s;
        let a = self.c_art.w;
        match mode {
            NotchWing::Bars => return self,
            NotchWing::App => self.c_right = RectF::default(),
            NotchWing::BarsAndApp => {
                let extra = (a + 6.0 * s).round();
                self.closed.x -= extra;
                self.closed.w += 2.0 * extra;
                self.c_art.x -= extra;
            }
        }
        let inset = self.c_art.x - self.closed.x;
        self.c_app = Some(RectF::new(self.closed.right() - inset - a, self.c_art.y, a, a));
        self
    }

    /// Acrescenta o botão da letra na linha dos controles, à direita.
    pub fn with_lyrics_button(mut self) -> Self {
        let k = 32.0 * self.s;
        let pad = 20.0 * self.s;
        self.lyrics = Some(RectF::new((self.open.right() - pad - k + 4.0 * self.s).round(), (self.play.cy() - k / 2.0).round(), k, k));
        self
    }

    /// Acrescenta a linha de atalhos para `n` apps de música embaixo do card.
    pub fn with_launchers(mut self, n: usize) -> Self {
        if n == 0 {
            return self;
        }
        let s = self.s;
        let (size, gap) = (LAUNCH_SLOT * s, LAUNCH_GAP * s);
        let y = self.open.bottom() - 4.0 * s;
        let x0 = self.open.x + 14.0 * s;
        self.launch = (0..n).map(|i| RectF::new((x0 + i as f32 * (size + gap)).round(), y.round(), size, size)).collect();
        let lx = x0 + n as f32 * (size + gap) + 6.0 * s;
        self.launch_label = RectF::new(lx, y, (self.open.right() - 20.0 * s - lx).max(0.0), size);
        let extra = (size + 8.0 * s).round();
        self.open.h += extra;
        self.h += extra;
        self
    }

    /// O que está sob o mouse. Com a ilha fechada, tudo nela é `Info` (abre).
    pub fn hit(&self, x: f32, y: f32, open: bool) -> Option<Hit> {
        if !open {
            // O ícone do app abre o app; o resto da ilha abre o card.
            if self.c_app.is_some_and(|r| r.inset(-3.0 * self.s).contains(x, y)) {
                return Some(Hit::Launch(0));
            }
            return self.closed.inset(-2.0 * self.s).contains(x, y).then_some(Hit::Info);
        }
        if let Some(i) = self.launch.iter().position(|r| r.contains(x, y)) {
            return Some(Hit::Launch(i as u8));
        }
        let all = [
            (Some(self.shuffle), Hit::Shuffle),
            (Some(self.prev), Hit::Prev),
            (Some(self.play), Hit::Play),
            (Some(self.next), Hit::Next),
            (Some(self.repeat), Hit::Repeat),
            (self.seek, Hit::Seek),
            (self.vol_btn, Hit::VolBtn),
            (self.vol, Hit::Vol),
            (self.lyrics, Hit::Lyrics),
        ];
        if let Some(h) = all.iter().find(|(r, _)| r.is_some_and(|r| r.contains(x, y))).map(|(_, h)| *h) {
            return Some(h);
        }
        self.open.contains(x, y).then_some(Hit::Info)
    }

    pub fn vol_track(&self) -> Option<(f32, f32)> {
        self.vol.map(|r| (r.x + 4.0 * self.s, r.right() - 1.0 * self.s))
    }

    pub fn seek_track(&self) -> Option<(f32, f32)> {
        self.seek.map(|r| (r.x + 1.0 * self.s, r.right() - 1.0 * self.s))
    }

    /// Forma da ilha para o progresso dado (aberta ou "A seguir").
    pub fn shape(&self, open: f32, peek: f32) -> (RectF, f32) {
        let (target, p) = if open >= peek { (self.open, open) } else { (self.peek, peek) };
        let r = lerp_rect(self.closed, target, p);
        let rc = (self.band * 0.36).round();
        let ro = 22.0 * self.s;
        (r, rc + (ro - rc) * p.clamp(0.0, 1.0))
    }
}

/// Interpolação que aceita `t` um pouco acima de 1 (o "quique" da mola).
fn lerp_rect(a: RectF, b: RectF, t: f32) -> RectF {
    RectF::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.w + (b.w - a.w) * t, a.h + (b.h - a.h) * t)
}

/// Crescimento com um quique leve (mola amortecida): usado ao abrir.
pub fn grow(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let k = 0.9;
    1.0 + (1.0 + k) * (t - 1.0).powi(3) + k * (t - 1.0).powi(2)
}

/// Fechamento sem quique.
pub fn shrink(t: f32) -> f32 {
    ui::ease_move(t.clamp(0.0, 1.0))
}

/// Cores da ilha: sempre escura (emenda no notch preto).
pub fn theme(cfg: &Config, colors: &Colors, media: &MediaInfo) -> Theme {
    let accent = match (cfg.accent_source, &media.art) {
        (AccentSource::Album, Some(a)) => readable(a.vibrant, true),
        _ => colors.accent_light,
    };
    Theme { fg: [1.0; 3], accent, on_accent: on_color(accent), dark: true, style: crate::look::Style::of(cfg) }
}

pub struct NotchFrame<'a> {
    pub cfg: &'a Config,
    pub colors: &'a Colors,
    pub media: &'a MediaInfo,
    pub theme: Theme,
    pub it: Interact,
    pub pb: Playback,
    pub time: f32,
    pub viz: Option<(&'a [f32], &'a [f32])>,
    /// Abertura já com a curva aplicada (0 = fechada, 1 = aberta; pode passar de 1 no quique).
    pub open: f32,
    /// "A seguir": abertura (com a curva), segundos desde que apareceu e duração.
    pub peek: f32,
    pub peek_t: f32,
    pub peek_total: f32,
    /// Aviso rápido no card aberto: (texto, opacidade).
    pub hint: Option<(&'a str, f32)>,
    /// Troca de música: (música anterior, progresso 0..1).
    pub change: Option<(&'a MediaInfo, f32)>,
    /// Apps de música da linha de atalhos (um por `NLayout::launch`).
    pub launchers: &'a [Launcher],
    /// App do ícone da ilha fechada (`NLayout::c_app`).
    pub wing_app: Option<&'a Launcher>,
}

/// `scratch`: rascunho da asa direita (as barras), reaproveitado entre quadros
/// para o quadro parado não alocar.
pub fn draw(cv: &mut Canvas, tr: &mut TextRenderer, l: &NLayout, f: &NotchFrame, scratch: &mut Vec<u32>) {
    let (s, th, m, cfg) = (l.s, &f.theme, f.media, f.cfg);
    let (shape, radius) = l.shape(f.open, f.peek);
    let p = f.open.max(f.peek).clamp(0.0, 1.0);
    let band = l.band;

    // Sombra só com a ilha aberta (fechada ela é parte do notch).
    if p > 0.01 {
        cv.drop_shadow(RectF::new(shape.x, shape.y - radius, shape.w, shape.h + radius).inset(2.0 * s), radius, 26.0 * s, 10.0 * s, 0.55 * p);
    }
    // Fundo preto: cantos de baixo arredondados, os de cima colados no topo da tela.
    cv.fill_rrect(Edges { x0: shape.x, y0: shape.y - radius, x1: shape.right(), y1: shape.bottom() }, radius, 1.0, [0.0; 3]);
    // "Orelhas" côncavas nos cantos de cima, como as do próprio notch.
    let ear = (5.0 + 5.0 * p) * s;
    for (x, dir) in [(shape.x, -1.0f32), (shape.right(), 1.0)] {
        // Quadradinho preto menos um círculo encostado nele (sem apagar a sombra).
        let ex = if dir < 0.0 { x - ear } else { x };
        let (cx, cy) = (x + dir * ear, ear);
        cv.fill_rrect_ca(ex, 0.0, ex + ear, ear, 0.0, |px, py| {
            let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
            ([0.0; 3], (d - ear + 0.5).clamp(0.0, 1.0))
        });
    }

    // Cor por baixo do conteúdo aberto (o topo continua preto).
    if p > 0.01 {
        let (y0, y1) = (band, shape.bottom());
        let ramp = move |y: f32| ((y - y0) / (y1 - y0).max(1.0)).clamp(0.0, 1.0);
        // Degradê escuro de quase 400 px em Retina (e a capa desfocada bem
        // ampliada): com 8 bits por canal viravam faixas. O pontilhado no
        // arredondamento as desfaz; texto, ícones e capa ficam exatos.
        let dither = cv.set_dither(true);
        match (cfg.notch_bg, &m.art) {
            (NotchBg::Album, _) => {
                let base = m.art.as_ref().map(|a| a.vibrant).unwrap_or(th.accent);
                let c = lerp3(readable(base, true), [0.0; 3], 0.42);
                cv.fill_rrect_ca(shape.x, shape.y, shape.right(), shape.bottom(), radius, |_, y| (c, 0.85 * p * ramp(y).powf(0.8)));
            }
            (NotchBg::Artwork, Some(art)) => {
                let b = ui::blurred(art);
                let clip = cv.clip_rect();
                cv.set_clip(clip.intersect(RectF::new(shape.x, band, shape.w, shape.h)));
                cv.draw_image_cover(shape, &b, radius, 0.9 * p);
                cv.set_clip(clip);
                cv.fill_rrect_ca(shape.x, shape.y, shape.right(), shape.bottom(), radius, |_, y| ([0.0; 3], 1.0 - 0.62 * ramp(y).powf(0.7)));
            }
            _ => {}
        }
        cv.set_dither(dither);
        // Contorno sutil só embaixo e dos lados (separa do papel de parede escuro).
        let clip = cv.clip_rect();
        cv.set_clip(clip.intersect(RectF::new(shape.x - 2.0, band, shape.w + 4.0, shape.h)));
        cv.stroke_round(RectF::new(shape.x, shape.y - radius, shape.w, shape.h + radius).inset(-0.5 * s), radius, s, [1.0; 3], 0.07 * p);
        cv.set_clip(clip);
    }

    let open_a = ((f.open - 0.45) / 0.55).clamp(0.0, 1.0);
    let peek_a = ((f.peek - 0.45) / 0.55).clamp(0.0, 1.0) * (1.0 - open_a);
    let closed_a = (1.0 - p * 3.0).clamp(0.0, 1.0);

    // Capa: sai da asa esquerda e vai para o lugar dela no card (ou no "A seguir").
    let target = if f.open >= f.peek { l.art } else { l.p_art };
    let art_r = lerp_rect(l.c_art, target, p);
    let rad = (l.c_art.w * 0.24) + (12.0 * s - l.c_art.w * 0.24) * p;
    if p > 0.5 {
        if let Some(a) = &m.art {
            cv.glow(art_r, rad, 22.0 * s, 7.0 * s, a.vibrant, 0.40 * (p - 0.5) * 2.0);
        }
    }
    match f.change {
        Some((old, t)) if t < 1.0 => {
            let e = ui::ease_enter(t);
            art(&mut DrawCtx { cv, tr, s }, art_r, rad, old, th, 1.0 - e * e);
            let k = 0.82 + 0.18 * e;
            let rr = RectF::new(art_r.cx() - art_r.w * k / 2.0, art_r.cy() - art_r.h * k / 2.0, art_r.w * k, art_r.h * k);
            art(&mut DrawCtx { cv, tr, s }, rr, rad * k, m, th, e);
        }
        _ => art(&mut DrawCtx { cv, tr, s }, art_r, rad, m, th, 1.0),
    }

    // ---- fechada
    if closed_a > 0.0 {
        if l.c_right.w > 0.0 {
            right_wing(cv, l.c_right, f, closed_a, s, scratch);
        }
        if let (Some(r), Some(app)) = (l.c_app, f.wing_app) {
            // Mouse em cima: um círculo claro atrás (é um botão, não abre o card).
            if f.it.hover == Some(Hit::Launch(0)) {
                let k = r.w / 2.0 + 3.0 * s;
                cv.fill_circle(r.cx(), r.cy(), k, th.fg, if f.it.pressed == Some(Hit::Launch(0)) { 0.12 } else { 0.18 } * closed_a);
            }
            ui::launcher_icon(&mut DrawCtx { cv, tr, s }, r, app, th, closed_a);
        }
        if let Some(r) = l.c_title {
            let title = title_of(m);
            ui::text_center(&mut DrawCtx { cv, tr, s }, &title, r.inset(6.0 * s), Ink { font: Font::TitleSm, c: th.fg, a: 0.92 * closed_a });
        }
    }

    // ---- aberta
    if open_a > 0.0 {
        draw_open(cv, tr, l, f, open_a, scratch);
    }

    // ---- "A seguir"
    if peek_a > 0.0 {
        draw_peek(cv, tr, l, f, peek_a);
    }
}

fn title_of(m: &MediaInfo) -> String {
    if !m.present() {
        crate::i18n::tr("Nada tocando").to_string()
    } else if m.title.is_empty() {
        m.app.clone()
    } else {
        m.title.clone()
    }
}

/// Capa (ou nota musical) num retângulo arredondado.
fn art(ctx: &mut DrawCtx, r: RectF, radius: f32, m: &MediaInfo, th: &Theme, alpha: f32) {
    let s = ctx.s;
    if alpha <= 0.0 {
        return;
    }
    match &m.art {
        Some(a) => {
            ctx.cv.draw_image_cover(r, a, radius, alpha);
            ctx.cv.stroke_round(r, radius, s.max(1.0), [1.0; 3], 0.10 * alpha);
        }
        None => {
            ctx.cv.fill_round(r, radius, th.fg, 0.14 * alpha);
            let font = if r.w > 48.0 * s {
                Font::IconXl
            } else if r.w > 26.0 * s {
                Font::Icon
            } else {
                Font::IconSmall
            };
            ui::glyph(ctx, r, G_MUSIC, Ink { font, c: th.fg, a: 0.85 * alpha });
        }
    }
}

/// Asa direita: barras de áudio ou, sem áudio, o indicador "tocando agora".
fn right_wing(cv: &mut Canvas, r: RectF, f: &NotchFrame, alpha: f32, s: f32, px: &mut Vec<u32>) {
    match f.viz {
        Some((values, peaks)) if f.cfg.show_visualizer && f.media.present() => {
            px.clear();
            px.resize((r.w.ceil() * r.h.ceil()) as usize, 0);
            {
                let mut layer = Canvas::new(r.w.ceil() as usize, r.h.ceil() as usize, px);
                crate::render::draw(
                    &mut layer,
                    RectF::new(0.0, 0.0, r.w, r.h),
                    &Frame {
                        style: f.cfg.style,
                        values,
                        peaks,
                        show_peaks: f.cfg.show_peaks,
                        colors: f.colors,
                        scale: s,
                        square: f.cfg.bar_shape == crate::config::BarShape::Square,
                    },
                );
            }
            cv.composite(r.x.round() as i32, r.y.round() as i32, px, r.w.ceil() as usize, r.h.ceil() as usize, alpha);
        }
        _ if f.cfg.playing_indicator && f.media.present() => {
            ui::eq_indicator(cv, r, f.theme.accent, f.pb.playing, f.time, s, alpha * if f.pb.playing { 1.0 } else { 0.5 });
        }
        _ => {}
    }
}

fn draw_open(cv: &mut Canvas, tr: &mut TextRenderer, l: &NLayout, f: &NotchFrame, a: f32, scratch: &mut Vec<u32>) {
    let (s, th, m, cfg) = (l.s, &f.theme, f.media, f.cfg);
    // Sobe um pouco ao aparecer.
    let dy = ((1.0 - a) * 6.0 * s).round();
    let title = title_of(m);
    let sub = ui::artist_album(m);
    match f.change {
        Some((old, t)) if t < 1.0 => {
            let gone = ui::ease_exit((t / 0.4).min(1.0));
            let e = ui::ease_enter(((t - 0.22) / 0.78).clamp(0.0, 1.0));
            let d = 10.0 * s;
            let clip = cv.clip_rect();
            cv.set_clip(clip.intersect(RectF::new(l.title.x - 2.0 * s, l.title.y, l.title.w + 4.0 * s, l.artist.bottom() - l.title.y)));
            text_pair(&mut DrawCtx { cv, tr, s }, l, &title_of(old), &ui::artist_album(old), th, -d * gone + dy, a * (1.0 - gone));
            text_pair(&mut DrawCtx { cv, tr, s }, l, &title, &sub, th, d * (1.0 - e) + dy, a * e);
            cv.set_clip(clip);
        }
        _ => text_pair(&mut DrawCtx { cv, tr, s }, l, &title, &sub, th, dy, a),
    }

    // Barras (ou indicador) à direita do título.
    right_wing(cv, l.viz.offset(0.0, dy), f, a, s, scratch);

    // Progresso com os tempos embaixo.
    if let (Some(r), Some((x0, x1))) = (l.seek, l.seek_track()) {
        let r = r.offset(0.0, dy);
        let mut pos = f.pb.pos;
        let mut t = if m.dur > 0.0 { (pos / m.dur) as f32 } else { 0.0 };
        if let Some(p) = f.pb.seek_preview {
            t = p;
            pos = p as f64 * m.dur;
        }
        let hot = (f.it.hover == Some(Hit::Seek) || f.it.drag == Some(Hit::Seek)) && m.can_seek;
        slider(cv, ui::SliderPos { x0, x1, cy: r.y + 7.0 * s, t }, th, hot, s, a);
        ui::text(
            &mut DrawCtx { cv, tr, s },
            &ui::fmt_time(pos),
            RectF::new(x0, r.y + 12.0 * s, 60.0 * s, 15.0 * s),
            Ink { font: Font::Small, c: th.fg, a: 0.6 * a },
        );
        let rem = format!("-{}", ui::fmt_time((m.dur - pos).max(0.0)));
        ui::text_right(&mut DrawCtx { cv, tr, s }, &rem, x1, r.y + 12.0 * s, 15.0 * s, Ink { font: Font::Small, c: th.fg, a: 0.6 * a });
    }

    // Botões.
    let always = cfg.card_shuffle_repeat == ShuffleRepeat::Always;
    let dim = |e: bool| if e { 1.0 } else { 0.3 };
    for h in [Hit::Shuffle, Hit::Prev, Hit::Next, Hit::Repeat, Hit::VolBtn] {
        if f.it.hover != Some(h) {
            continue;
        }
        let r = match h {
            Hit::Shuffle if m.can_shuffle || always => l.shuffle,
            Hit::Prev => l.prev,
            Hit::Next => l.next,
            Hit::Repeat if m.can_repeat || always => l.repeat,
            Hit::VolBtn => l.vol_btn.unwrap_or_default(),
            _ => continue,
        };
        let k = r.h.min(r.w) - 6.0 * s;
        let pressed = f.it.pressed == Some(h);
        cv.fill_circle(r.cx(), r.cy() + dy, k / 2.0, th.fg, if pressed { 0.08 } else { 0.12 } * a);
    }
    if a >= 0.999 {
        if m.can_shuffle || always {
            ui::toggle_glyph(
                &mut DrawCtx { cv, tr, s },
                l.shuffle,
                G_SHUFFLE,
                ui::ToggleState { on: f.pb.shuffle, enabled: m.can_shuffle },
                th,
                &f.it,
                Hit::Shuffle,
            );
        }
        ui::ctrl_glyph(&mut DrawCtx { cv, tr, s }, l.prev, G_PREV, Ink { font: Font::IconLg, c: th.fg, a: dim(m.can_prev) }, &f.it, Hit::Prev);
        ui::play_button(
            &mut DrawCtx { cv, tr, s },
            l.play,
            ui::PlayBtn { size: l.play_size, shape: cfg.play_shape, playing: f.pb.playing, enabled: m.can_toggle },
            th,
            &f.it,
        );
        ui::ctrl_glyph(&mut DrawCtx { cv, tr, s }, l.next, G_NEXT, Ink { font: Font::IconLg, c: th.fg, a: dim(m.can_next) }, &f.it, Hit::Next);
        if m.can_repeat || always {
            ui::toggle_glyph(
                &mut DrawCtx { cv, tr, s },
                l.repeat,
                if f.pb.repeat == 1 { G_REPEAT_ONE } else { G_REPEAT_ALL },
                ui::ToggleState { on: f.pb.repeat != 0, enabled: m.can_repeat },
                th,
                &f.it,
                Hit::Repeat,
            );
        }
    } else {
        // Durante a animação: só os ícones, esmaecendo (sem sombra do play).
        let o = |r: RectF| r.offset(0.0, dy);
        if m.can_shuffle || always {
            ui::glyph(&mut DrawCtx { cv, tr, s }, o(l.shuffle), G_SHUFFLE, Ink { font: Font::IconSmall, c: th.fg, a: 0.8 * a * dim(m.can_shuffle) });
        }
        ui::glyph(&mut DrawCtx { cv, tr, s }, o(l.prev), G_PREV, Ink { font: Font::IconLg, c: th.fg, a: a * dim(m.can_prev) });
        let pr = o(l.play);
        let k = l.play_size;
        let b = RectF::new(pr.cx() - k / 2.0, pr.cy() - k / 2.0, k, k);
        cv.fill_circle(b.cx(), b.cy(), k / 2.0, th.accent, a * dim(m.can_toggle));
        ui::glyph(&mut DrawCtx { cv, tr, s }, b, if f.pb.playing { G_PAUSE } else { G_PLAY }, Ink { font: Font::Icon, c: th.on_accent, a });
        ui::glyph(&mut DrawCtx { cv, tr, s }, o(l.next), G_NEXT, Ink { font: Font::IconLg, c: th.fg, a: a * dim(m.can_next) });
        if m.can_repeat || always {
            ui::glyph(&mut DrawCtx { cv, tr, s }, o(l.repeat), G_REPEAT_ALL, Ink { font: Font::IconSmall, c: th.fg, a: 0.8 * a * dim(m.can_repeat) });
        }
    }

    // Volume.
    if let (Some(b), Some(r), Some((x0, x1))) = (l.vol_btn, l.vol, l.vol_track()) {
        let (b, r) = (b.offset(0.0, dy), r.offset(0.0, dy));
        let v = f.pb.volume;
        let g = if f.pb.muted || v <= 0.0 {
            G_MUTE
        } else if v < 0.34 {
            G_VOL1
        } else if v < 0.67 {
            G_VOL2
        } else {
            G_VOL3
        };
        ui::ctrl_glyph(&mut DrawCtx { cv, tr, s }, b, g, Ink { font: Font::IconSmall, c: th.fg, a: 0.85 * a }, &f.it, Hit::VolBtn);
        let hot = f.it.hover == Some(Hit::Vol) || f.it.drag == Some(Hit::Vol);
        slider(cv, ui::SliderPos { x0, x1, cy: r.cy(), t: if f.pb.muted { 0.0 } else { v } }, th, hot, s, a);
    }

    // Letra na tela: o botão fica na cor de destaque com ela à mostra.
    if let Some(b) = l.lyrics {
        let b = b.offset(0.0, dy);
        let on = cfg.lyrics.show;
        if f.it.hover == Some(Hit::Lyrics) {
            cv.fill_circle(b.cx(), b.cy(), b.w / 2.0 - 2.0 * s, th.fg, if f.it.pressed == Some(Hit::Lyrics) { 0.08 } else { 0.12 } * a);
        }
        ui::glyph(
            &mut DrawCtx { cv, tr, s },
            b,
            G_LYRICS,
            Ink { font: Font::IconSmall, c: if on { th.accent } else { th.fg }, a: if on { a } else { 0.8 * a } },
        );
    }

    // Atalhos dos apps de música, com o nome do que está sob o mouse.
    let n = l.launch.len().min(f.launchers.len());
    if n > 0 {
        let y = (l.launch[0].y - 3.0 * s + dy).round();
        cv.fill_rrect(Edges { x0: l.open.x + 20.0 * s, y0: y, x1: l.open.right() - 20.0 * s, y1: y + 1.0 * s }, 0.5 * s, 0.10 * a, th.fg);
        let mut label = None;
        for (i, app) in f.launchers.iter().take(n).enumerate() {
            let r = l.launch[i].offset(0.0, dy);
            let h = Hit::Launch(i as u8);
            if f.it.hover == Some(h) {
                label = Some(app.name.as_str());
                cv.fill_round(r.inset(2.0 * s), 8.0 * s, th.fg, if f.it.pressed == Some(h) { 0.08 } else { 0.12 } * a);
            }
            let k = if f.it.pressed == Some(h) && f.it.hover == Some(h) { 18.0 * s } else { 20.0 * s };
            ui::launcher_icon(&mut DrawCtx { cv, tr, s }, RectF::new(r.cx() - k / 2.0, r.cy() - k / 2.0, k, k), app, th, a);
        }
        if let Some(name) = label {
            let r = l.launch_label.offset(0.0, dy);
            ui::text(&mut DrawCtx { cv, tr, s }, name, r, Ink { font: Font::Small, c: th.fg, a: 0.85 * a });
        }
    }

    // Aviso rápido (ex.: aleatório num player que não deixa).
    if let Some((msg, ha)) = f.hint {
        let ha = ha * a;
        let h = 26.0 * s;
        let tw = tr.mask(msg, Font::Caption, (l.open.w - 40.0 * s) as i32, h as i32, Align::Left).used_width();
        let w = (tw + 28.0 * s).min(l.open.w - 24.0 * s);
        let r = RectF::new((l.open.cx() - w / 2.0).round(), (l.shuffle.y - h - 2.0 * s).round(), w, h);
        cv.fill_round(r, h / 2.0, [0.16, 0.16, 0.17], 0.96 * ha);
        cv.stroke_round(r, h / 2.0, s, [1.0; 3], 0.12 * ha);
        ui::text_center(&mut DrawCtx { cv, tr, s }, msg, r, Ink { font: Font::Caption, c: [1.0; 3], a: ha });
    }
}

fn text_pair(ctx: &mut DrawCtx, l: &NLayout, title: &str, sub: &str, th: &Theme, dy: f32, a: f32) {
    if a <= 0.0 {
        return;
    }
    let (t, ar) = (l.title.offset(0.0, dy.round()), l.artist.offset(0.0, dy.round()));
    ui::text(ctx, title, t, Ink { font: Font::CardTitle, c: th.fg, a });
    ui::text(ctx, sub, ar, Ink { font: Font::Subtitle, c: th.fg, a: 0.68 * a });
}

/// Trilho fino do macOS: preenchido na cor de destaque; a bolinha só aparece com o mouse em cima.
fn slider(cv: &mut Canvas, at: ui::SliderPos, th: &Theme, hot: bool, s: f32, a: f32) {
    let ui::SliderPos { x0, x1, cy, t } = at;
    let h = if hot { 6.0 } else { 4.0 } * s;
    cv.fill_rrect(Edges { x0, y0: cy - h / 2.0, x1, y1: cy + h / 2.0 }, h / 2.0, 0.22 * a, th.fg);
    let xv = x0 + (x1 - x0) * t.clamp(0.0, 1.0);
    if xv > x0 + 0.5 {
        cv.fill_rrect(Edges { x0, y0: cy - h / 2.0, x1: xv.max(x0 + h), y1: cy + h / 2.0 }, h / 2.0, a, if hot { th.accent } else { th.fg });
    }
    if hot {
        cv.drop_shadow(RectF::new(xv - 6.0 * s, cy - 6.0 * s, 12.0 * s, 12.0 * s), 6.0 * s, 4.0 * s, 1.0 * s, 0.3 * a);
        cv.fill_circle(xv, cy, 6.5 * s, [1.0; 3], a);
    }
}

fn draw_peek(cv: &mut Canvas, tr: &mut TextRenderer, l: &NLayout, f: &NotchFrame, a: f32) {
    let (s, th, m) = (l.s, &f.theme, f.media);
    let r = l.p_text;
    let t = f.peek_t;
    let slide = ((1.0 - ui::ease_out_cubic((t - 0.1) / 0.5)) * 10.0 * s).round();
    // Selo "A SEGUIR" com o mini equalizador.
    let label = crate::i18n::tr("A SEGUIR");
    let lh = 17.0 * s;
    let lw = tr.mask(label, Font::Label, (160.0 * s) as i32, lh as i32, Align::Left).used_width();
    let badge = RectF::new(r.x, r.y + 2.0 * s, (22.0 * s + lw + 9.0 * s).round(), lh);
    cv.fill_round(badge, lh / 2.0, th.accent, 0.95 * a);
    ui::eq_indicator(cv, RectF::new(badge.x + 5.5 * s, badge.y - 1.5 * s, 13.0 * s, lh), th.on_accent, true, t, s * 0.85, a);
    ui::text(&mut DrawCtx { cv, tr, s }, label, RectF::new(badge.x + 20.0 * s, badge.y, lw + 4.0 * s, lh), Ink { font: Font::Label, c: th.on_accent, a });

    ui::text(&mut DrawCtx { cv, tr, s }, &title_of(m), RectF::new(r.x + slide, r.y + 22.0 * s, r.w - slide, 21.0 * s), Ink { font: Font::Big, c: th.fg, a });
    ui::text(
        &mut DrawCtx { cv, tr, s },
        &ui::artist_album(m),
        RectF::new(r.x + slide, r.y + 42.0 * s, r.w - slide, 17.0 * s),
        Ink { font: Font::Subtitle, c: th.fg, a: 0.68 * a },
    );

    // Tempo restante do "A seguir".
    let hold = ((t - 0.45) / (f.peek_total - 0.85).max(0.5)).clamp(0.0, 1.0);
    let (x0, x1) = (r.x, r.right());
    let y = r.bottom() - 3.0 * s;
    cv.fill_rrect(Edges { x0, y0: y, x1, y1: y + 3.0 * s }, 1.5 * s, 0.18 * a, th.fg);
    let xe = x0 + (x1 - x0) * (1.0 - hold);
    if xe > x0 + 1.0 {
        cv.fill_rrect(Edges { x0, y0: y, x1: xe, y1: y + 3.0 * s }, 1.5 * s, 0.95 * a, th.accent);
    }
}

/// O que a prévia da ilha mostra.
pub struct PreviewSpec<'a> {
    pub s: f32,
    pub g: Geom,
    pub cfg: &'a Config,
    pub colors: &'a Colors,
    pub media: &'a MediaInfo,
    /// Abertura do card e do "A seguir" (0..1, já com a curva).
    pub open: f32,
    pub peek: f32,
    /// Instante das animações (s).
    pub time: f32,
}

/// Prévia da ilha sobre uma tela de mentira (papel de parede, barra de menus e
/// notch de hardware): usada na tela de configurações e nas capturas.
#[cfg(test)]
pub fn preview(tr: &mut TextRenderer, p: &PreviewSpec) -> (usize, usize, Vec<u32>) {
    preview_sized(tr, p, None)
}

/// Como `preview`, numa imagem de tamanho fixo (`size` em pixels) com a ilha
/// centralizada no topo: as prévias das configurações aparecem 1:1, sem
/// reamostrar (nítidas em telas Retina).
pub fn preview_sized(tr: &mut TextRenderer, p: &PreviewSpec, size: Option<(usize, usize)>) -> (usize, usize, Vec<u32>) {
    let PreviewSpec { s, g, cfg, colors, media, open, peek, time } = *p;
    let l = NLayout::build(s, g, cfg, true);
    let viz_v: Vec<f32> = (0..cfg.bars).map(|i| 0.35 + 0.6 * ((i as f32 * 1.7 + time * 3.0).sin() * 0.5 + 0.5)).collect();
    let peaks: Vec<f32> = viz_v.iter().map(|v| (v + 0.12).min(1.0)).collect();
    let colors = Colors { album: media.art.as_ref().map(|a| a.vibrant), ..*colors };
    let f = NotchFrame {
        cfg,
        colors: &colors,
        media,
        theme: theme(cfg, &colors, media),
        it: Interact::default(),
        pb: Playback { playing: true, shuffle: media.shuffle, repeat: media.repeat, pos: media.pos, seek_preview: None, volume: 0.62, muted: false },
        time,
        viz: Some((&viz_v, &peaks)),
        open,
        peek,
        peek_t: 2.0,
        peek_total: 5.0,
        hint: None,
        change: None,
        launchers: &[],
        wing_app: None,
    };
    let (sw, sh) = (l.w.ceil() as usize, l.h.ceil() as usize);
    let mut layer = vec![0u32; sw * sh];
    draw(&mut Canvas::new(sw, sh, &mut layer), tr, &l, &f, &mut Vec::new());

    let (iw, ih) = size.unwrap_or(((sw as f32 + 120.0 * s) as usize, sh + (24.0 * s) as usize));
    let mut px = vec![0u32; iw * ih];
    {
        let mut cv = Canvas::new(iw, ih, &mut px);
        let (fw, fh) = (iw as f32, ih as f32);
        // Papel de parede: degradê grande, com pontilhado (sem faixas).
        cv.set_dither(true);
        cv.fill_rrect_ca(0.0, 0.0, fw, fh, 0.0, |x, y| {
            let u = x / fw;
            let v = y / fh;
            let base = lerp3([0.16, 0.36, 0.78], [0.62, 0.30, 0.62], (u * 0.6 + v * 0.4).clamp(0.0, 1.0));
            (lerp3(base, [0.95, 0.62, 0.38], ((v - 0.5) * 1.6).clamp(0.0, 1.0) * 0.6), 1.0)
        });
        cv.set_dither(false);
        // Barra de menus (translúcida) com itens genéricos dos dois lados.
        let bar = l.band;
        cv.fill_rrect(Edges { x0: 0.0, y0: 0.0, x1: fw, y1: bar }, 0.0, 0.28, [0.0; 3]);
        ui::glyph(&mut DrawCtx { cv: &mut cv, tr, s }, RectF::new(12.0 * s, 0.0, 22.0 * s, bar), G_MUSIC, Ink { font: Font::IconSmall, c: [1.0; 3], a: 0.95 });
        ui::text(
            &mut DrawCtx { cv: &mut cv, tr, s },
            "Arquivo   Editar   Ver",
            RectF::new(44.0 * s, 0.0, 220.0 * s, bar),
            Ink { font: Font::Body, c: [1.0; 3], a: 0.95 },
        );
        ui::text_right(&mut DrawCtx { cv: &mut cv, tr, s }, "12:34", fw - 14.0 * s, 0.0, bar, Ink { font: Font::Body, c: [1.0; 3], a: 0.95 });
        let x0 = ((fw - sw as f32) / 2.0).round();
        if g.notch_w > 1.0 {
            let n = l.notch.offset(x0, 0.0);
            cv.fill_rrect(Edges { x0: n.x, y0: -12.0 * s, x1: n.right(), y1: n.bottom() }, 10.0 * s, 1.0, [0.0; 3]);
        }
        cv.composite(x0 as i32, 0, &layer, sw, sh, 1.0);
    }
    (iw, ih, px)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, NotchBg};

    const S: f32 = 2.0;

    /// Alocações de um quadro da ilha, com os caches já quentes.
    fn allocs_of_a_frame(open: f32, rounds: usize) -> u64 {
        let g = Geom { notch_w: 196.0 * S, notch_h: 32.0 * S };
        let cfg = Config::default();
        let l = NLayout::build(S, g, &cfg, true);
        let media = ui::sample_media();
        let colors = Colors {
            palette: crate::config::Palette::Album,
            accent: [0.0, 0.48, 1.0],
            accent_light: [0.25, 0.6, 1.0],
            light_taskbar: false,
            album: media.art.as_ref().map(|a| a.vibrant),
        };
        let mut tr = TextRenderer::new();
        tr.set_scale(S);
        let f = NotchFrame {
            cfg: &cfg,
            colors: &colors,
            media: &media,
            theme: theme(&cfg, &colors, &media),
            it: Interact::default(),
            pb: Playback { playing: true, pos: media.pos, volume: 0.62, ..Default::default() },
            time: 1.3,
            viz: None,
            open,
            peek: 0.0,
            peek_t: 0.0,
            peek_total: 5.0,
            hint: None,
            change: None,
            launchers: &[],
            wing_app: None,
        };
        let (w, h) = (l.w.ceil() as usize, l.h.ceil() as usize);
        let (mut px, mut scratch) = (vec![0u32; w * h], Vec::new());
        // Esquenta os caches (texto, formas, desfoque da capa).
        for _ in 0..3 {
            draw(&mut Canvas::new(w, h, &mut px), &mut tr, &l, &f, &mut scratch);
        }
        let mut total = 0;
        for _ in 0..rounds {
            total += crate::alloc_count::count(|| draw(&mut Canvas::new(w, h, &mut px), &mut tr, &l, &f, &mut scratch)).1;
        }
        total / rounds as u64
    }

    /// A ilha fechada, parada, desenha um quadro sem alocar nada. O card
    /// aberto aloca pouco: o texto do tempo (`fmt_time` e o `format!` do tempo
    /// que falta) muda a cada segundo.
    #[test]
    fn quadro_parado_nao_aloca() {
        assert_eq!(allocs_of_a_frame(0.0, 4), 0, "ilha fechada");
        let open = allocs_of_a_frame(1.0, 4);
        println!("card aberto parado: {open} alocações por quadro");
        assert!(open <= 7, "card aberto: {open} alocações por quadro");
    }

    fn out(name: &str) -> std::path::PathBuf {
        let d = std::env::var_os("TASKBEAT_SHOTS_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("notch-shots"));
        d.join(name)
    }

    fn scene(name: &str, g: Geom, cfg: &Config, media: &MediaInfo, open: f32, peek: f32) {
        let mut tr = TextRenderer::new();
        tr.set_scale(S);
        let c = Colors { palette: crate::config::Palette::Album, accent: [0.0, 0.48, 1.0], accent_light: [0.25, 0.6, 1.0], light_taskbar: false, album: None };
        let (w, h, px) = preview(&mut tr, &PreviewSpec { s: S, g, cfg, colors: &c, media, open, peek, time: 1.3 });
        crate::png::save(&out(name), w, h, &px);
    }

    /// Card aberto desenhado em 2x, sem a tela de mentira em volta.
    fn open_island(cfg: &Config) -> (NLayout, Vec<u32>) {
        let mut tr = TextRenderer::new();
        tr.set_scale(S);
        open_island_with(&mut tr, cfg)
    }

    fn open_island_with(tr: &mut TextRenderer, cfg: &Config) -> (NLayout, Vec<u32>) {
        let g = Geom { notch_w: 196.0 * S, notch_h: 32.0 * S };
        let l = NLayout::build(S, g, cfg, true);
        let media = ui::sample_media();
        let colors = Colors {
            palette: crate::config::Palette::Album,
            accent: [0.0, 0.48, 1.0],
            accent_light: [0.25, 0.6, 1.0],
            light_taskbar: false,
            album: media.art.as_ref().map(|a| a.vibrant),
        };
        let f = NotchFrame {
            cfg,
            colors: &colors,
            media: &media,
            theme: theme(cfg, &colors, &media),
            it: Interact::default(),
            pb: Playback { playing: true, pos: media.pos, volume: 0.62, ..Default::default() },
            time: 1.3,
            viz: None,
            open: 1.0,
            peek: 0.0,
            peek_t: 0.0,
            peek_total: 5.0,
            hint: None,
            change: None,
            launchers: &[],
            wing_app: None,
        };
        let (w, h) = (l.w.ceil() as usize, l.h.ceil() as usize);
        let mut px = vec![0u32; w * h];
        draw(&mut Canvas::new(w, h, &mut px), tr, &l, &f, &mut Vec::new());
        (l, px)
    }

    /// Faixas no fundo do card, numa tira vazia na borda direita: (mediana e
    /// máximo, entre as colunas, da maior sequência vertical de pixels iguais;
    /// linhas da tira com um valor só). Um degradê em 8 bits sem pontilhado
    /// anda em degraus: cada nível vira uma faixa lisa de vários pixels de
    /// altura, e cada linha é uma cor só.
    fn band_stats(l: &NLayout, px: &[u32]) -> (usize, usize, f32) {
        let w = l.w.ceil() as usize;
        let (x0, x1) = ((l.open.right() - 18.0 * S) as usize, (l.open.right() - 6.0 * S) as usize);
        let (y0, y1) = ((l.band + 4.0 * S) as usize, (l.open.bottom() - 26.0 * S) as usize);
        let rgb = |x: usize, y: usize| px[y * w + x] & 0x00ff_ffff;
        let mut runs: Vec<usize> = (x0..x1)
            .map(|x| {
                let (mut run, mut best) = (1, 1);
                for y in y0 + 1..y1 {
                    run = if rgb(x, y) == rgb(x, y - 1) { run + 1 } else { 1 };
                    best = best.max(run);
                }
                best
            })
            .collect();
        runs.sort_unstable();
        let flat_rows = (y0..y1).filter(|&y| (x0..x1).all(|x| rgb(x, y) == rgb(x0, y))).count();
        (runs[runs.len() / 2], runs[runs.len() - 1], flat_rows as f32 / (y1 - y0) as f32)
    }

    #[test]
    fn fundo_sem_faixas() {
        let base = Config::default().with_mac_defaults();
        for bg in [NotchBg::Album, NotchBg::Artwork] {
            let cfg = Config { notch_bg: bg, show_visualizer: false, ..base.clone() };
            let (l, px) = open_island(&cfg);
            let (median, max, flat) = band_stats(&l, &px);
            eprintln!("{bg:?}: sequência vertical igual: mediana {median}, máx. {max}; linhas lisas {:.0}%", flat * 100.0);
            // Sem o pontilhado: 100% (álbum) e 82% (capa) das linhas lisas,
            // sequência de até 24 px; com ele, 3% e 1%, até 7 px.
            assert!(flat < 0.25, "{bg:?}: {:.0}% das linhas são de uma cor só (faixas)", flat * 100.0);
            assert!(max <= 12, "{bg:?}: faixa de {max} px");
        }
    }

    /// Custos do visual do Mac em 2x (rode em release):
    /// `cargo test --release custo_visual_mac -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn custo_visual_mac() {
        use std::time::Instant;
        fn ms(n: usize, mut f: impl FnMut()) -> f64 {
            f();
            let t = Instant::now();
            for _ in 0..n {
                f();
            }
            t.elapsed().as_secs_f64() * 1000.0 / n as f64
        }
        // Pontilhado: o degradê do fundo do card aberto (920×364 px) e a capa
        // desfocada ampliada nele, com e sem.
        let (w, h) = (920usize, 364usize);
        let mut px = vec![0xff00_0000u32; w * h];
        let art = ui::sample_media().art.unwrap();
        let blur = ui::blurred(&art);
        // Alterna desligado/ligado várias vezes e fica com o menor tempo de
        // cada (a máquina tem outros processos).
        let mut best = [[f64::MAX; 2]; 2];
        for _ in 0..8 {
            for on in [false, true] {
                let grad = ms(10, || {
                    let mut cv = Canvas::new(w, h, &mut px);
                    cv.set_dither(on);
                    cv.fill_rrect_ca(0.0, 0.0, w as f32, h as f32, 44.0, |_, y| ([0.4, 0.2, 0.5], 0.85 * (y / h as f32).powf(0.8)));
                });
                let img = ms(10, || {
                    let mut cv = Canvas::new(w, h, &mut px);
                    cv.set_dither(on);
                    cv.draw_image_cover(RectF::new(0.0, 0.0, w as f32, h as f32), &blur, 44.0, 0.9);
                });
                let b = &mut best[on as usize];
                (b[0], b[1]) = (b[0].min(grad), b[1].min(img));
            }
        }
        for on in [false, true] {
            let [grad, img] = best[on as usize];
            println!("pontilhado {}: degradê {grad:.2} ms, capa desfocada ampliada {img:.2} ms", if on { "ligado   " } else { "desligado" });
        }
        let mut tr = TextRenderer::new();
        tr.set_scale(S);
        for bg in [NotchBg::Album, NotchBg::Artwork] {
            let cfg = Config { notch_bg: bg, ..Config::default().with_mac_defaults() };
            println!("card aberto inteiro ({bg:?}): {:.2} ms por quadro", ms(30, || drop(open_island_with(&mut tr, &cfg))));
        }
    }

    /// Card aberto com o botão da letra e a linha de atalhos (o mouse no segundo).
    /// `cargo test notch_atalhos -- --ignored`
    #[test]
    #[ignore]
    fn notch_atalhos() {
        let mut tr = TextRenderer::new();
        tr.set_scale(S);
        let cfg = Config { lyrics: crate::lyrics::config::LyricsConfig { show: true, ..Default::default() }, ..Config::default().with_mac_defaults() };
        let g = Geom { notch_w: 196.0 * S, notch_h: 32.0 * S };
        let apps: Vec<Launcher> =
            ["Spotify", "Música", "Deezer", "TIDAL"].iter().map(|n| Launcher { name: n.to_string(), id: n.to_string(), icon: None }).collect();
        let l = NLayout::build(S, g, &cfg, true).with_lyrics_button().with_launchers(apps.len());
        assert!(l.lyrics.is_some_and(|b| b.x >= l.repeat.right()), "botão da letra por cima do repetir");
        assert!(l.launch.iter().all(|r| r.bottom() <= l.open.bottom()), "atalhos fora do card");
        let media = ui::sample_media();
        let colors = Colors {
            palette: crate::config::Palette::Album,
            accent: [0.0, 0.48, 1.0],
            accent_light: [0.25, 0.6, 1.0],
            light_taskbar: false,
            album: media.art.as_ref().map(|a| a.vibrant),
        };
        let f = NotchFrame {
            cfg: &cfg,
            colors: &colors,
            media: &media,
            theme: theme(&cfg, &colors, &media),
            it: Interact { hover: Some(Hit::Launch(1)), ..Default::default() },
            pb: Playback { playing: true, pos: media.pos, volume: 0.62, ..Default::default() },
            time: 1.3,
            viz: None,
            open: 1.0,
            peek: 0.0,
            peek_t: 0.0,
            peek_total: 5.0,
            hint: None,
            change: None,
            launchers: &apps,
            wing_app: None,
        };
        let (w, h) = (l.w.ceil() as usize, l.h.ceil() as usize);
        let mut px = vec![0xff20_2020u32; w * h];
        draw(&mut Canvas::new(w, h, &mut px), &mut tr, &l, &f, &mut Vec::new());
        crate::png::save(&out("notch-open-atalhos.png"), w, h, &px);
    }

    /// Ícone de mentira para as capturas: círculo verde (como o do Spotify).
    fn fake_icon() -> std::sync::Arc<crate::render::Image> {
        let n = 64;
        let mut px = vec![0u32; n * n];
        Canvas::new(n, n, &mut px).fill_circle(32.0, 32.0, 31.0, [0.12, 0.84, 0.38], 1.0);
        std::sync::Arc::new(crate::render::Image::new(n, n, px))
    }

    /// Ilha fechada com o ícone do app ao lado do notch, nas três opções, com
    /// e sem notch, e o card com "Só um" atalho.
    /// `cargo test notch_lateral -- --ignored`
    #[test]
    #[ignore]
    fn notch_lateral() {
        let mut tr = TextRenderer::new();
        tr.set_scale(S);
        let app = Launcher { name: "Spotify".into(), id: "com.spotify.client".into(), icon: Some(fake_icon()) };
        let media = ui::sample_media();
        let colors = Colors {
            palette: crate::config::Palette::Album,
            accent: [0.0, 0.48, 1.0],
            accent_light: [0.25, 0.6, 1.0],
            light_taskbar: false,
            album: media.art.as_ref().map(|a| a.vibrant),
        };
        let viz_v: Vec<f32> = (0..6).map(|i| 0.35 + 0.6 * ((i as f32 * 1.7 + 3.9).sin() * 0.5 + 0.5)).collect();
        let notch = Geom { notch_w: 196.0 * S, notch_h: 32.0 * S };
        let flat = Geom { notch_w: 0.0, notch_h: 24.0 * S };
        let scenes = [
            ("notch-lateral-barras-app.png", notch, NotchWing::BarsAndApp, None, 0.0),
            ("notch-lateral-so-app.png", notch, NotchWing::App, None, 0.0),
            ("notch-lateral-so-barras.png", notch, NotchWing::Bars, None, 0.0),
            ("notch-lateral-mouse.png", notch, NotchWing::BarsAndApp, Some(Hit::Launch(0)), 0.0),
            ("notch-lateral-sem-notch.png", flat, NotchWing::BarsAndApp, None, 0.0),
            ("notch-lateral-card-um.png", notch, NotchWing::BarsAndApp, None, 1.0),
        ];
        for (name, g, wing, hover, open) in scenes {
            let cfg = Config { notch_wing: wing, ..Config::default().with_mac_defaults() };
            let l = NLayout::build(S, g, &cfg, true).with_wing_app(wing).with_launchers(1);
            let c = l.closed;
            if wing != NotchWing::Bars {
                let a = l.c_app.expect("ícone na ilha");
                assert!(a.x >= l.notch.right() && a.right() <= c.right(), "{name}: ícone fora da asa direita");
                assert!((a.x - l.notch.right()) > 0.0 && (l.c_art.x - c.x - (c.right() - a.right())).abs() < 1.0, "{name}: ícone não espelha a capa");
                assert_eq!(l.hit(a.cx(), a.cy(), false), Some(Hit::Launch(0)), "{name}: clique no ícone");
            }
            assert!((c.cx() - l.notch.cx()).abs() < 1.0, "{name}: ilha fora do centro do notch");
            assert!(c.w + 40.0 * S <= l.open.w, "{name}: ilha fechada mais larga que o card");
            let f = NotchFrame {
                cfg: &cfg,
                colors: &colors,
                media: &media,
                theme: theme(&cfg, &colors, &media),
                it: Interact { hover, ..Default::default() },
                pb: Playback { playing: true, pos: media.pos, volume: 0.62, ..Default::default() },
                time: 1.3,
                viz: Some((&viz_v, &viz_v)),
                open,
                peek: 0.0,
                peek_t: 0.0,
                peek_total: 5.0,
                hint: None,
                change: None,
                launchers: std::slice::from_ref(&app),
                wing_app: (wing != NotchWing::Bars).then_some(&app),
            };
            let (w, h) = (l.w.ceil() as usize, if open > 0.0 { l.h.ceil() as usize } else { (l.band + 12.0 * S) as usize });
            let mut px = vec![0xff8a_8f99u32; w * h];
            draw(&mut Canvas::new(w, h, &mut px), &mut tr, &l, &f, &mut Vec::new());
            crate::png::save(&out(name), w, h, &px);
        }
    }

    #[test]
    #[ignore]
    fn notch_shots() {
        let notch = Geom { notch_w: 196.0 * S, notch_h: 32.0 * S };
        let flat = Geom { notch_w: 0.0, notch_h: 24.0 * S };
        let media = ui::sample_media();
        // A ilha é do Mac: os padrões dele em qualquer sistema.
        let cfg = Config::default().with_mac_defaults();
        scene("notch-closed.png", notch, &cfg, &media, 0.0, 0.0);
        scene("notch-open.png", notch, &cfg, &media, 1.0, 0.0);
        scene("notch-opening.png", notch, &cfg, &media, grow(0.45), 0.0);
        scene("notch-peek.png", notch, &cfg, &media, 0.0, 1.0);
        for (name, bg) in [("notch-open-black.png", NotchBg::Black), ("notch-open-artwork.png", NotchBg::Artwork)] {
            scene(name, notch, &Config { notch_bg: bg, ..cfg.clone() }, &media, 1.0, 0.0);
        }
        scene("notch-open-novol.png", notch, &Config { show_volume: false, show_visualizer: false, ..cfg.clone() }, &media, 1.0, 0.0);
        scene("flat-closed.png", flat, &cfg, &media, 0.0, 0.0);
        scene("flat-open.png", flat, &cfg, &media, 1.0, 0.0);
        scene("notch-idle.png", notch, &cfg, &MediaInfo::default(), 0.0, 0.0);
        scene("notch-idle-open.png", notch, &cfg, &MediaInfo::default(), 1.0, 0.0);
    }
}
