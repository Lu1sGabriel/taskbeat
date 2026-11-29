//! Widget da barra: layout e desenho.

use super::*;

// ---------------------------------------------------------------- widget da barra

/// Widget da barra: um único "quadrado" (o fundo) com tudo dentro — capa,
/// título/artista, indicador, botões e barras de áudio.
#[derive(Default, Clone, Debug)]
pub struct WLayout {
    pub width: f32,
    /// Fundo que envolve todo o conteúdo.
    pub bg: Option<RectF>,
    pub radius: f32,
    /// Área da música (clique abre o card).
    pub info: Option<RectF>,
    pub art: Option<RectF>,
    pub text: Option<RectF>,
    pub indicator: Option<RectF>,
    /// Separador vertical entre a música e os botões: (x, y0, y1).
    pub divider: Option<(f32, f32, f32)>,
    pub shuffle: Option<RectF>,
    pub prev: Option<RectF>,
    pub play: Option<RectF>,
    pub next: Option<RectF>,
    pub repeat: Option<RectF>,
    /// Atalhos dos apps de música dentro do widget (opção "Na barra").
    pub launch: Vec<RectF>,
    /// Separador antes dos atalhos: (x, y0, y1).
    pub launch_divider: Option<(f32, f32, f32)>,
    pub viz: Option<RectF>,
}

/// Raio dos cantos da capa em cada formato (o mesmo de `draw_art`).
pub(super) fn cover_radius(shape: Shape, side: f32, s: f32, st: Style) -> f32 {
    match shape {
        Shape::Circle => side / 2.0,
        Shape::Rounded => (side * st.cover()).max(st.scale(3.0 * s)),
        Shape::Square => 2.0 * s,
    }
}

/// Distância da borda esquerda da pílula (altura `bh`) até a capa (lado `art`,
/// cantos de raio `rc`) para o canto arredondado da capa ficar dentro da ponta
/// da pílula, com um respiro. Nunca mais perto que a capa centralizada no
/// círculo da ponta (o que já serve para a capa redonda).
fn pill_lead(bh: f32, art: f32, rc: f32, s: f32) -> f32 {
    let (r, half) = (bh / 2.0, art / 2.0);
    let centered = r - half;
    let room = r - 1.5 * s - rc;
    let dy = (half - rc).max(0.0);
    if room <= dy {
        return centered;
    }
    // Centro do arco do canto a `room` do centro do círculo da ponta.
    (r - rc - (room * room - dy * dy).sqrt()).max(centered)
}

/// Aleatório e repetir na barra: com a opção ligada, cada um aparece sempre ou
/// só quando o player deixa mudar, conforme a mesma escolha do card ("Sempre" /
/// "Quando o player permite"). Antes a barra mostrava os dois sempre, até
/// num vídeo do YouTube, que não tem nenhum dos dois.
pub fn bar_toggles(cfg: &Config, m: &MediaInfo) -> (bool, bool) {
    if !cfg.taskbar_shuffle_repeat {
        return (false, false);
    }
    let always = cfg.card_shuffle_repeat == ShuffleRepeat::Always;
    (always || m.can_shuffle, always || m.can_repeat)
}

impl WLayout {
    /// Sem atalhos dentro do widget (capturas e testes).
    #[cfg(test)]
    pub fn build(s: f32, h: f32, cfg: &Config, panel: bool, viz: bool) -> Self {
        Self::build_with(s, h, cfg, panel, viz, 0)
    }

    /// Como `build`, com `launchers` atalhos de apps de música dentro do widget
    /// (aleatório e repetir conforme a opção, sem olhar o player: capturas).
    #[cfg(test)]
    pub fn build_with(s: f32, h: f32, cfg: &Config, panel: bool, viz: bool, launchers: usize) -> Self {
        let sr = cfg.taskbar_shuffle_repeat;
        Self::build_for(s, h, cfg, panel, viz, launchers, (sr, sr))
    }

    /// Como `build_with`, com o aleatório e o repetir à vista ou não
    /// (`toggles`, ver `bar_toggles`).
    pub fn build_for(s: f32, h: f32, cfg: &Config, panel: bool, viz: bool, launchers: usize, toggles: (bool, bool)) -> Self {
        let mut l = WLayout::default();
        let (top, bh) = (3.0 * s, h - 6.0 * s);
        l.radius = match cfg.widget_shape {
            WidgetShape::Rounded => Style::of(cfg).scale(6.0 * s),
            WidgetShape::Pill => bh / 2.0,
            WidgetShape::Square => 2.0 * s,
        };
        let x0 = 2.0 * s;
        let mut x = x0;
        let pill = cfg.widget_shape == WidgetShape::Pill && cfg.widget_pill;
        let mut art = match cfg.cover_size {
            Size3::Small => (22.0 * s).min(h - 10.0 * s),
            Size3::Normal => (28.0 * s).min(h - 10.0 * s),
            Size3::Large => (32.0 * s).min(h - 8.0 * s),
        };
        if pill {
            // Cabe na altura da pílula com um respiro em cima e embaixo.
            art = art.min(bh - 3.5 * s);
        }
        // Na pílula a capa fica dentro da ponta arredondada: os cantos dela não
        // podem passar da curva (com a capa quadrada ou de cantos pequenos,
        // centralizar no círculo da ponta deixava o canto para fora).
        let lead = if pill { pill_lead(bh, art, cover_radius(cfg.cover_shape, art, s, Style::of(cfg)), s) } else { 7.0 * s };
        if panel {
            l.art = Some(RectF::new(x + lead, (h - art) * 0.5, art, art));
            let tx = x + lead + art + 10.0 * s;
            let tw = cfg.title_width as f32 * s;
            l.text = Some(RectF::new(tx, 0.0, tw, h));
            x = tx + tw + 4.0 * s;
            if cfg.playing_indicator && !viz {
                l.indicator = Some(RectF::new(x, 0.0, 18.0 * s, h));
                x += 18.0 * s;
            }
            x += 4.0 * s;
            l.info = Some(RectF::new(x0, top, x - x0, bh));
            if cfg.taskbar_controls {
                if cfg.widget_divider {
                    l.divider = Some((x.round() + 0.5, h * 0.3, h * 0.7));
                }
                x += 4.0 * s;
                let btn = 28.0 * s;
                let mut slot = |w: f32| {
                    let r = RectF::new(x, top, w, bh);
                    x += w;
                    Some(r)
                };
                if toggles.0 {
                    l.shuffle = slot(btn);
                }
                l.prev = slot(btn);
                l.play = slot(32.0 * s);
                l.next = slot(btn);
                if toggles.1 {
                    l.repeat = slot(btn);
                }
                x += 2.0 * s;
            }
            // Atalhos dos apps de música, pequenos, depois dos botões.
            if launchers > 0 {
                l.launch_divider = Some((x.round() + 0.5, h * 0.32, h * 0.68));
                x += 5.0 * s;
                for _ in 0..launchers {
                    l.launch.push(RectF::new(x, top, 26.0 * s, bh));
                    x += 26.0 * s;
                }
                x += 3.0 * s;
            }
        }
        if viz {
            let vw = cfg.width as f32 * s;
            let vh = (h * 0.5).round();
            l.viz = Some(RectF::new(x + 6.0 * s, (h - vh) * 0.5, vw, vh));
            x += vw + 12.0 * s;
        }
        // A ponta direita da pílula precisa do mesmo respiro da esquerda.
        if panel && cfg.widget_shape == WidgetShape::Pill && cfg.widget_pill {
            x += (lead - 7.0 * s).max(0.0);
        }
        if panel && cfg.widget_pill {
            l.bg = Some(RectF::new(x0, top, x - x0, bh));
        }
        l.width = if panel || viz { x + 2.0 * s } else { 0.0 };
        l
    }
}

pub struct WidgetFrame<'a> {
    pub cfg: &'a Config,
    pub media: &'a MediaInfo,
    pub theme: Theme,
    pub colors: &'a Colors,
    pub it: Interact,
    pub pb: Playback,
    pub time: f32,
    pub viz: Option<(&'a [f32], &'a [f32])>,
    pub flyout_open: bool,
    pub s: f32,
    /// Troca de música em andamento: (música anterior, progresso do texto e
    /// da capa, 0..1; 1 = sem animação).
    pub change: Option<(&'a MediaInfo, f32, f32)>,
    /// Atalhos dos apps de música à mostra no widget (em `l.launch`).
    pub launchers: &'a [crate::shared::Launcher],
}

/// Fontes do título e da segunda linha do widget, e a altura de cada linha.
fn fonts_of(size: Size3, s: f32) -> (Font, Font, f32) {
    match size {
        Size3::Small => (Font::TitleSm, Font::SubtitleSm, (15.5 * s).round()),
        Size3::Normal => (Font::Title, Font::Subtitle, (17.0 * s).round()),
        Size3::Large => (Font::TitleLg, Font::SubtitleLg, (19.0 * s).round()),
    }
}

/// Letras do widget numa área de texto de altura `h`, e se cabem duas linhas.
/// Primeiro o tamanho escolhido; se as duas linhas não couberem (barra fina,
/// como a do Windows 10), um tamanho menor; se nem assim, só o título numa
/// linha. As linhas têm folga própria: duas cabem até 2 px além da área.
fn widget_fit(cfg: &Config, h: f32, s: f32) -> (Font, Font, f32, bool) {
    let sizes: &[Size3] = match cfg.text_size {
        Size3::Large => &[Size3::Large, Size3::Normal, Size3::Small],
        Size3::Normal => &[Size3::Normal, Size3::Small],
        Size3::Small => &[Size3::Small],
    };
    for &z in sizes {
        let (ft, fs, line) = fonts_of(z, s);
        if 2.0 * line <= h + 2.0 * s {
            return (ft, fs, line, true);
        }
    }
    let (ft, fs, line) = sizes.iter().map(|&z| fonts_of(z, s)).find(|f| f.2 <= h).unwrap_or(fonts_of(Size3::Small, s));
    (ft, fs, line, false)
}

/// Lado do círculo do play na barra, se ele cabe: numa barra fina o círculo
/// ficava menor que o próprio ícone (só se via o ícone escuro, que é feito
/// para ficar sobre a cor do círculo); aí o play vira só o ícone.
fn filled_play(cfg: &Config, r: RectF, s: f32) -> Option<f32> {
    let size = (24.0 * s).min(r.h - 6.0 * s);
    (cfg.taskbar_play == TaskbarPlay::Filled && size >= 18.0 * s).then_some(size)
}

/// Texto da segunda linha do widget, conforme a opção.
pub fn widget_second_line(m: &MediaInfo, cfg: &Config, pos: f64) -> String {
    if !cfg.show_artist || m.title.is_empty() {
        return String::new();
    }
    let artist = if m.artist.is_empty() { if cfg.show_source { m.app.clone() } else { String::new() } } else { m.artist.clone() };
    match cfg.second_line {
        SecondLine::Artist => artist,
        SecondLine::ArtistAlbum => {
            let a = artist_album(m);
            if a.is_empty() { artist } else { a }
        }
        SecondLine::Album => {
            let al = m.album.trim();
            if al.is_empty() || al == m.title.trim() { artist } else { al.to_string() }
        }
        SecondLine::Time if m.dur > 0.0 => format!("{} / {}", fmt_time(pos), fmt_time(m.dur)),
        SecondLine::Time => artist,
    }
}

/// Título e segunda linha do widget dentro de `r` (com opacidade `alpha`).
fn widget_text(cv: &mut Canvas, tr: &mut TextRenderer, r: RectF, m: &MediaInfo, f: &WidgetFrame, alpha: f32) {
    let (s, th, cfg) = (f.s, &f.theme, f.cfg);
    let title = if !m.present() {
        crate::i18n::tr("Nada tocando").to_string()
    } else if m.title.is_empty() {
        m.app.clone()
    } else {
        m.title.clone()
    };
    let (ft, fs, line, two) = widget_fit(cfg, r.h, s);
    let sub = if two { widget_second_line(m, cfg, f.pb.pos) } else { String::new() };
    let scroll = cfg.marquee && f.pb.playing;
    if sub.is_empty() {
        let rr = RectF::new(r.x, (r.y + (r.h - line) / 2.0).round(), r.w, line);
        marquee(&mut DrawCtx { cv, tr, s }, &title, rr, Ink { font: ft, c: th.fg, a: alpha }, f.time, scroll);
    } else {
        let top = (r.y + (r.h - 2.0 * line) / 2.0).round();
        marquee(&mut DrawCtx { cv, tr, s }, &title, RectF::new(r.x, top, r.w, line), Ink { font: ft, c: th.fg, a: alpha }, f.time, scroll);
        text(&mut DrawCtx { cv, tr, s }, &sub, RectF::new(r.x, top + line, r.w, line), Ink { font: fs, c: th.fg, a: 0.68 * alpha });
    }
}

/// Cor do fundo translúcido do widget (cores neutra, da capa e de destaque),
/// escolhida pela barra (o texto é que se ajusta ao resultado).
pub(super) fn widget_tint(cfg: &Config, colors: &Colors, m: &MediaInfo) -> Rgb {
    let album = m.art.as_ref().map(|a| readable(a.vibrant, !colors.light_taskbar));
    match cfg.widget_tint {
        WidgetTint::Neutral => colors.foreground(),
        WidgetTint::Album | WidgetTint::Gradient | WidgetTint::Artwork => album.unwrap_or(taskbar_accent(colors)),
        WidgetTint::Accent => match (cfg.accent_source, album) {
            (crate::config::AccentSource::Album, Some(c)) => c,
            (crate::config::AccentSource::Custom, _) => crate::config::parse_hex(&cfg.accent_rgb).unwrap_or_else(|| taskbar_accent(colors)),
            _ => taskbar_accent(colors),
        },
    }
}

/// Fundo forte do widget (gradiente da capa ou capa desfocada) de uma música,
/// desenhado numa camada guardada: os quadros seguintes só a compõem.
fn rich_widget_bg(cv: &mut Canvas, l: &WLayout, f: &WidgetFrame, m: &MediaInfo, alpha: f32) {
    let (Some(bg), Some(_)) = (l.bg, l.art.or(l.text)) else { return };
    let (s, cfg, colors) = (f.s, f.cfg, f.colors);
    let light = colors.light_taskbar;
    let a = cfg.widget_intensity as f32 / 100.0;
    let art = m.art.clone().filter(|_| cfg.widget_tint == WidgetTint::Artwork);
    let base = m.art.as_ref().map(|a| a.vibrant).unwrap_or(taskbar_accent(colors));
    // Centro do brilho: a capa (ou o começo do texto).
    let glow_at = l.art.map(|r| (r.cx(), r.cy())).unwrap_or((bg.x + bg.h, bg.cy()));
    let key = layer_key((
        cfg.widget_tint as u8,
        art.as_ref().map(|a| a.id),
        base.map(f32::to_bits),
        rect_bits(bg),
        l.radius.to_bits(),
        (glow_at.0.to_bits(), glow_at.1.to_bits()),
        (cfg.widget_intensity, cfg.widget_glow, cfg.widget_border, light),
        Style::of(cfg),
    ));
    let radius = l.radius;
    cached_layer(cv, LayerTag::Widget, key, alpha, |cv| {
        let (c0, c1, glow) = rich_gradient(base, light);
        let reach = bg.h * 1.5;
        let glow_a = if cfg.widget_glow { if light { 0.55 } else { 0.62 } } else { 0.0 };
        let (gx, gy) = glow_at;
        let shade = move |x: f32, y: f32, c: Rgb| -> Rgb {
            // Brilho suave na cor da capa em volta dela e um reflexo claro no alto.
            let d2 = ((x - gx) / reach).powi(2) + ((y - gy) / (reach * 0.8)).powi(2);
            let g = glow_a * (-2.2 * d2).exp();
            let top = (1.0 - ((y - bg.y) / bg.h).clamp(0.0, 1.0)).powi(2);
            lerp3(lerp3(c, glow, g), [1.0; 3], 0.07 * top)
        };
        match &art {
            Some(img) => {
                // A capa inteira espalhada pela faixa (cores da esquerda à direita).
                let b = color_wash(img);
                cv.draw_image(bg, &b, radius, a);
                let (sc, sa) = artwork_scrim(light);
                // Película um pouco mais forte à direita (onde ficam os botões).
                cv.fill_rrect_ca(bg.x, bg.y, bg.right(), bg.bottom(), radius, |x, _| {
                    let t = ((x - bg.x) / bg.w).clamp(0.0, 1.0);
                    (sc, a * (sa + 0.10 * t))
                });
                if glow_a > 0.0 {
                    let gc = if light { lerp3(img.vibrant, [1.0; 3], 0.4) } else { readable(img.vibrant, true) };
                    cv.fill_rrect_ca(bg.x, bg.y, bg.right(), bg.bottom(), radius, |x, y| {
                        let d2 = ((x - gx) / reach).powi(2) + ((y - gy) / (reach * 0.8)).powi(2);
                        (gc, a * 0.42 * glow_a * (-2.2 * d2).exp())
                    });
                }
            }
            None => {
                cv.fill_rrect_ca(bg.x, bg.y, bg.right(), bg.bottom(), radius, |x, y| {
                    let t = ((x - bg.x) / bg.w).clamp(0.0, 1.0);
                    let t = t * t * (3.0 - 2.0 * t);
                    (shade(x, y, lerp3(c0, c1, t)), a)
                });
            }
        }
        // Brilho fino no topo e contorno (elevação do Fluent), no jeito do visual.
        let st = Style::of(cfg);
        match st.look {
            crate::config::Look::Palco => {
                cv.fill_rrect_ca(bg.x, bg.y, bg.right(), bg.bottom(), radius, |_, y| ([1.0; 3], if y < bg.y + 1.5 * s { 0.10 * a } else { 0.0 }));
                if cfg.widget_border {
                    cv.stroke_round(bg, radius, s, if light { [0.0; 3] } else { [1.0; 3] }, if light { 0.10 } else { 0.12 });
                }
            }
            _ => widget_finish(cv, bg, radius, Finish { st, border: cfg.widget_border, dark: !light, fg: if light { [0.0; 3] } else { [1.0; 3] }, a }, s),
        }
    });
}

/// O acabamento do fundo do widget: visual, contorno, fundo escuro, cor do
/// contorno e opacidade.
#[derive(Clone, Copy)]
struct Finish {
    st: Style,
    border: bool,
    dark: bool,
    fg: Rgb,
    a: f32,
}

/// Acabamento do fundo do widget: reflexo fino e contorno (Palco), linha fina
/// e película grafite (Estúdio) ou vidro fosco (Ilha).
fn widget_finish(cv: &mut Canvas, bg: RectF, radius: f32, f: Finish, s: f32) {
    let Finish { st, border, dark, fg, a } = f;
    let y0 = bg.y;
    match st.look {
        crate::config::Look::Palco => {
            if border {
                cv.stroke_round(bg, radius, s, fg, if dark { 0.08 } else { 0.10 });
            }
            cv.fill_rrect_ca(bg.x, bg.y, bg.right(), bg.bottom(), radius, |_, y| ([1.0; 3], if y < y0 + 1.5 * s { 0.05 } else { 0.0 }));
        }
        crate::config::Look::Estudio => {
            look::graphite(cv, bg, radius, dark, 0.34 * a);
            if border {
                cv.stroke_round(bg, radius, s, fg, if dark { 0.13 } else { 0.14 });
            }
        }
        crate::config::Look::Ilha => {
            let h = bg.h.max(1.0);
            cv.fill_rrect_ca(bg.x, bg.y, bg.right(), bg.bottom(), radius, |_, y| {
                let t = ((y - y0) / (h * 0.55)).clamp(0.0, 1.0);
                ([1.0; 3], (if dark { 0.16 } else { 0.26 }) * a * (1.0 - t) * (1.0 - t))
            });
            if border {
                cv.stroke_round(bg, radius, s, [1.0; 3], (if dark { 0.28 } else { 0.60 }) * a.max(0.5));
            }
        }
    }
}

pub fn draw_widget(cv: &mut Canvas, tr: &mut TextRenderer, l: &WLayout, f: &WidgetFrame) {
    let (s, th, m, cfg) = (f.s, &f.theme, f.media, f.cfg);
    let it = f.it.styled(cfg);
    // Fundo único com tudo dentro; o card aberto deixa o fundo um pouco mais forte.
    if let Some(bg) = l.bg {
        if cfg.widget_tint.is_rich() {
            // Troca de música: o fundo da capa antiga dá lugar ao da nova.
            match f.change.filter(|c| c.2 < 1.0) {
                Some((old, _, t)) => {
                    rich_widget_bg(cv, l, f, old, 1.0);
                    rich_widget_bg(cv, l, f, m, ease_enter(t));
                }
                None => rich_widget_bg(cv, l, f, m, 1.0),
            }
            if f.flyout_open {
                cv.fill_round(bg, l.radius, th.fg, 0.06);
            }
        } else {
            let a = cfg.widget_opacity as f32 / 100.0 + if f.flyout_open { 0.04 } else { 0.0 };
            cv.fill_round(bg, l.radius, widget_tint(cfg, f.colors, m), a.min(1.0));
            widget_finish(cv, bg, l.radius, Finish { st: th.style, border: cfg.widget_border, dark: th.dark, fg: th.fg, a: 1.0 }, s);
        }
    }
    // Hover dentro do fundo: a área da música e cada botão têm o próprio destaque.
    if let Some(r) = l.info {
        let hot = f.it.hover == Some(Hit::Info) || (f.flyout_open && l.bg.is_none());
        if hot {
            let inner = if l.bg.is_some() { r.inset(2.0 * s) } else { r };
            let rad = if l.bg.is_some() { (l.radius - 2.0 * s).max(3.0 * s) } else { 6.0 * s };
            hover_bg(cv, inner, rad, th, f.it.pressed == Some(Hit::Info));
        }
    }
    for h in [Hit::Shuffle, Hit::Prev, Hit::Next, Hit::Repeat, Hit::Play] {
        if h == Hit::Play && l.play.is_some_and(|r| filled_play(cfg, r, s).is_some()) {
            continue;
        }
        if f.it.hover == Some(h) {
            if let Some(r) = l.rect(h) {
                let k = (r.w.min(r.h) - 4.0 * s).max(1.0);
                hover_bg(cv, RectF::new(r.cx() - k / 2.0, r.cy() - k / 2.0, k, k), k / 2.0, th, f.it.pressed == Some(h));
            }
        }
    }
    if let Some((x, y0, y1)) = l.divider {
        cv.fill_rrect(Edges { x0: x - 0.5 * s, y0, x1: x + 0.5 * s, y1 }, 0.5 * s, 0.14, th.fg);
    }

    let badge = cfg.show_source.then_some((13.0 * s).round());
    let art_change = f.change.filter(|c| c.2 < 1.0).map(|c| (c.0, c.2));
    let text_change = f.change.filter(|c| c.1 < 1.0).map(|c| (c.0, c.1));
    if let Some(r) = l.art {
        match art_change {
            // Troca de música: a capa nova cresce um pouco e aparece sobre a antiga.
            Some((old, t)) => {
                let e = ease_enter(t);
                draw_art_a(&mut DrawCtx { cv, tr, s }, r, old, th, cfg.cover_shape, None, 1.0 - e * e);
                let k = 0.82 + 0.18 * e;
                let rr = RectF::new(r.cx() - r.w * k / 2.0, r.cy() - r.h * k / 2.0, r.w * k, r.h * k);
                draw_art_a(&mut DrawCtx { cv, tr, s }, rr, m, th, cfg.cover_shape, badge.filter(|_| t > 0.98), e);
            }
            None => draw_art(&mut DrawCtx { cv, tr, s }, r, m, th, cfg.cover_shape, badge),
        }
    }
    if let Some(r) = l.text {
        match text_change {
            // Texto antigo sobe e some; o novo entra de baixo.
            Some((old, t)) => {
                // O antigo sai primeiro; o novo entra logo atrás (pouca sobreposição).
                let gone = ease_exit((t / 0.4).min(1.0));
                let e = ease_enter(((t - 0.22) / 0.78).clamp(0.0, 1.0));
                let d = 12.0 * s;
                let clip = cv.clip_rect();
                cv.set_clip(clip.intersect(RectF::new(r.x - 2.0 * s, r.y + 2.0 * s, r.w + 4.0 * s, r.h - 4.0 * s)));
                widget_text(cv, tr, r.offset(0.0, (-d * gone).round()), old, f, 1.0 - gone);
                widget_text(cv, tr, r.offset(0.0, (d * (1.0 - e)).round()), m, f, e);
                cv.set_clip(clip);
            }
            None => widget_text(cv, tr, r, m, f, 1.0),
        }
        if cfg.taskbar_progress && m.dur > 0.0 {
            let (x0, x1) = (r.x, r.right());
            let y = r.bottom() - 6.0 * s;
            let t = (f.pb.pos / m.dur) as f32;
            cv.fill_rrect(Edges { x0, y0: y, x1, y1: y + 2.0 * s }, s, 0.16, th.fg);
            let xv = x0 + (x1 - x0) * t.clamp(0.0, 1.0);
            if xv > x0 {
                cv.fill_rrect(Edges { x0, y0: y, x1: xv, y1: y + 2.0 * s }, s, 1.0, th.accent);
            }
        }
    }
    if let Some(r) = l.indicator {
        eq_indicator(cv, r, th.accent, f.pb.playing, f.time, s, if f.pb.playing { 1.0 } else { 0.5 });
    }

    let dim = |e: bool| if e { 1.0 } else { 0.3 };
    // Controles na cor escolhida (padrão: branco).
    let ct = controls_theme(cfg.widget_controls, &cfg.widget_controls_rgb, th, m);
    // Botões laterais: por padrão tão fortes quanto o do meio, na mesma cor.
    // "Igual ao botão do meio": a cor do play; em "Branco e destaque" (play na
    // cor de destaque, ícones brancos) os laterais ficam brancos, senão essa
    // opção ficaria igual a "Cor de destaque".
    let white_accent = cfg.widget_controls == crate::config::ControlColor::WhiteAccent;
    let mid = if cfg.taskbar_play == TaskbarPlay::Icon || white_accent { ct.fg } else { ct.accent };
    let side = Sides::of(cfg.widget_sides, cfg.widget_sides_alpha, mid, th, m, it, s);
    if let Some(r) = l.shuffle {
        side.toggle(cv, tr, r, G_SHUFFLE, f.pb.shuffle && m.can_shuffle, Hit::Shuffle);
    }
    if let Some(r) = l.prev {
        side.draw(cv, tr, r, G_PREV, Font::IconSmall, Hit::Prev);
    }
    if let Some(r) = l.play {
        match filled_play(cfg, r, s) {
            Some(size) => {
                play_button(&mut DrawCtx { cv, tr, s }, r, PlayBtn { size, shape: f.cfg.play_shape, playing: f.pb.playing, enabled: m.can_toggle }, &ct, &it)
            }
            // Só o ícone (opção, ou barra fina sem lugar para o círculo): na
            // barra fina, na cor dos botões do lado, do tamanho deles.
            None if cfg.taskbar_play == TaskbarPlay::Filled => {
                play_glyph(&mut DrawCtx { cv, tr, s }, r, f.pb.playing, Ink { font: Font::Icon, c: side.c, a: dim(m.can_toggle) }, &it)
            }
            None => play_glyph(&mut DrawCtx { cv, tr, s }, r, f.pb.playing, Ink { font: Font::Icon, c: ct.fg, a: dim(m.can_toggle) }, &it),
        }
    }
    if let Some(r) = l.next {
        side.draw(cv, tr, r, G_NEXT, Font::IconSmall, Hit::Next);
    }
    if let Some(r) = l.repeat {
        let g = if f.pb.repeat == 1 { G_REPEAT_ONE } else { G_REPEAT_ALL };
        side.toggle(cv, tr, r, g, f.pb.repeat != 0 && m.can_repeat, Hit::Repeat);
    }
    // Atalhos dos apps de música (opção "Na barra").
    if let Some((x, y0, y1)) = l.launch_divider {
        cv.fill_rrect(Edges { x0: x - 0.5 * s, y0, x1: x + 0.5 * s, y1 }, 0.5 * s, 0.14, th.fg);
    }
    for (i, r) in l.launch.iter().enumerate() {
        let Some(app) = f.launchers.get(i) else { break };
        let h = Hit::Launch(i as u8);
        let hot = it.hover == Some(h);
        if hot {
            let k = (r.w.min(r.h) - 3.0 * s).max(1.0);
            hover_bg(cv, RectF::new(r.cx() - k / 2.0, r.cy() - k / 2.0, k, k), k / 2.0, th, it.pressed == Some(h));
        }
        let k = if hot && it.pressed == Some(h) { 15.0 * s } else { 17.0 * s };
        launcher_icon(&mut DrawCtx { cv, tr, s }, RectF::new(r.cx() - k / 2.0, r.cy() - k / 2.0, k, k), app, th, 1.0);
    }
    if let (Some(r), Some((values, peaks))) = (l.viz, f.viz) {
        draw(
            cv,
            r,
            &Frame {
                style: cfg.style,
                values,
                peaks,
                show_peaks: cfg.show_peaks,
                colors: f.colors,
                scale: s,
                square: cfg.bar_shape == crate::config::BarShape::Square,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Na barra, "Quando o player permite" esconde o aleatório e o repetir de
    /// um player que não deixa mudá-los (um vídeo do YouTube no navegador);
    /// "Sempre" os mantém; com a opção da barra desligada, nunca aparecem.
    #[test]
    fn aleatorio_e_repetir_na_barra_seguem_o_player() {
        let mut m = sample_media();
        (m.can_shuffle, m.can_repeat) = (false, false);
        let mut cfg = Config { taskbar_shuffle_repeat: true, card_shuffle_repeat: ShuffleRepeat::WhenSupported, ..Config::default() };
        assert_eq!(bar_toggles(&cfg, &m), (false, false));
        let l = WLayout::build_for(1.0, 40.0, &cfg, true, false, 0, bar_toggles(&cfg, &m));
        assert!(l.shuffle.is_none() && l.repeat.is_none() && l.prev.is_some());
        m.can_repeat = true;
        assert_eq!(bar_toggles(&cfg, &m), (false, true));
        cfg.card_shuffle_repeat = ShuffleRepeat::Always;
        assert_eq!(bar_toggles(&cfg, &m), (true, true));
        cfg.taskbar_shuffle_repeat = false;
        assert_eq!(bar_toggles(&cfg, &m), (false, false));
    }

    /// Na pílula, o canto da capa fica dentro da ponta arredondada em todos os
    /// formatos e tamanhos de capa, alturas de barra e escalas.
    #[test]
    fn pill_keeps_cover_inside() {
        use crate::config::WidgetShape;
        for s in [1.0f32, 1.25, 1.5, 2.0] {
            for bar in [40.0f32, 48.0, 56.0] {
                for shape in [Shape::Rounded, Shape::Square, Shape::Circle] {
                    for size in [Size3::Small, Size3::Normal, Size3::Large] {
                        let cfg = Config { widget_shape: WidgetShape::Pill, widget_pill: true, cover_shape: shape, cover_size: size, ..Config::default() };
                        let l = WLayout::build(s, bar * s, &cfg, true, false);
                        let (bg, art) = (l.bg.unwrap(), l.art.unwrap());
                        let rc = cover_radius(shape, art.w, s, Style::default());
                        // Pontos da borda da capa (arcos dos cantos) dentro da pílula.
                        for k in 0..=32 {
                            let t = k as f32 / 32.0 * std::f32::consts::FRAC_PI_2;
                            for (cx, cy, sx, sy) in [(art.x + rc, art.y + rc, -1.0, -1.0), (art.x + rc, art.bottom() - rc, -1.0, 1.0)] {
                                let (px, py) = (cx + sx * rc * t.cos(), cy + sy * rc * t.sin());
                                let q = ((px - bg.cx()).abs() - (bg.w / 2.0 - l.radius), (py - bg.cy()).abs() - (bg.h / 2.0 - l.radius));
                                let d = rrect_sd(q.0, q.1, l.radius);
                                assert!(d <= 0.01, "{shape:?} {size:?} @{s}x barra {bar}: canto {d:.2} px para fora");
                            }
                        }
                    }
                }
            }
        }
    }
}
