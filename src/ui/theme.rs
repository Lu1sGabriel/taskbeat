//! Cores de cada componente: tema, cor de destaque e o fundo da barra.

use super::*;

pub(super) fn system_dark(colors: &Colors) -> bool {
    !colors.light_taskbar
}

fn card_is_dark(cfg: &Config, colors: &Colors) -> bool {
    match cfg.theme {
        ThemeMode::Auto => system_dark(colors),
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
    }
}

/// Fundo do estilo "Cor do álbum".
pub(super) fn album_bg(cfg: &Config, colors: &Colors, media: &MediaInfo) -> Rgb {
    let base = media.art.as_ref().map(|a| a.vibrant).unwrap_or(colors.accent);
    if card_is_dark(cfg, colors) { lerp3(readable(base, true), [0.0; 3], 0.52) } else { lerp3(base, [1.0; 3], 0.72) }
}

/// Cor de destaque escolhida ("Cor de destaque": capa, Windows ou uma cor
/// personalizada) para um fundo escuro ou claro. A da capa e a do Windows
/// ganham contraste; a personalizada vale como foi escolhida.
pub fn chosen_accent(cfg: &Config, colors: &Colors, media: &MediaInfo, dark: bool) -> Rgb {
    use crate::config::AccentSource;
    match (cfg.accent_source, &media.art) {
        (AccentSource::Album, Some(a)) => readable(a.vibrant, dark),
        (AccentSource::Custom, _) => crate::config::parse_hex(&cfg.accent_rgb).unwrap_or(colors.accent),
        _ => {
            if dark {
                colors.accent_light
            } else {
                colors.accent
            }
        }
    }
}

/// Cores do card expandido / "A seguir" / aviso de teclas.
pub fn card_theme(cfg: &Config, colors: &Colors, media: &MediaInfo) -> Theme {
    let has_art = media.art.is_some();
    let dark = match cfg.card_style {
        CardStyle::Artwork if has_art => true,
        _ => card_is_dark(cfg, colors),
    };
    let fg = if dark { [1.0; 3] } else { [0.08, 0.08, 0.09] };
    if cfg.card_style == CardStyle::AlbumColor {
        let bg = album_bg(cfg, colors, media);
        return Theme { fg, accent: fg, on_accent: readable(bg, !dark), dark, style: Style::of(cfg) };
    }
    let accent = chosen_accent(cfg, colors, media, dark);
    Theme { fg, accent, on_accent: on_color(accent), dark, style: Style::of(cfg) }
}

/// Cores do widget na barra. O texto segue o fundo de verdade (a barra com o
/// fundo do widget por cima): com um fundo forte e claro, o texto fica escuro
/// mesmo na barra escura. O destaque segue a capa ou o Windows.
pub fn widget_theme(cfg: &Config, colors: &Colors, media: &MediaInfo) -> Theme {
    let dark = luma(widget_bg_mean(cfg, colors, media)) < 0.47;
    let fg = if dark { [1.0; 3] } else { [0.10, 0.10, 0.10] };
    let accent = chosen_accent(cfg, colors, media, dark);
    Theme { fg, accent, on_accent: on_color(accent), dark, style: Style::of(cfg) }
}

/// Cores dos controles (aleatório, anterior, play, próximo, repetir) conforme
/// a opção "Cor dos controles". `fg`: os ícones; `accent`: o fundo do play
/// preenchido e os botões ligados; `on_accent`: o ícone sobre o play.
pub fn controls_theme(choice: crate::config::ControlColor, custom: &str, th: &Theme, m: &MediaInfo) -> Theme {
    use crate::config::ControlColor;
    let one = |c: Rgb| Theme { fg: c, accent: c, on_accent: on_color(c), dark: th.dark, style: th.style };
    match choice {
        // Branco no fundo escuro; no fundo claro (barra clara, gradiente pastel)
        // fica escuro, senão some.
        ControlColor::White => one(th.fg),
        ControlColor::WhiteAccent => *th,
        ControlColor::Album => one(m.art.as_ref().map(|a| readable(a.vibrant, th.dark)).unwrap_or(th.accent)),
        ControlColor::Accent => one(th.accent),
        ControlColor::Custom => one(crate::config::parse_hex(custom).unwrap_or(th.fg)),
    }
}

/// Cor aproximada da barra de tarefas atrás do widget.
fn taskbar_base(colors: &Colors) -> Rgb {
    if colors.light_taskbar { [0.93, 0.93, 0.94] } else { [0.11, 0.11, 0.12] }
}

/// Cor de destaque do Windows legível sobre a barra.
pub(super) fn taskbar_accent(colors: &Colors) -> Rgb {
    if colors.light_taskbar { colors.accent } else { colors.accent_light }
}

/// Cores do fundo "Gradiente da capa": começo, fim e o brilho atrás da capa.
/// Na barra escura, tons profundos (texto branco legível); na clara, pastéis.
pub(super) fn rich_gradient(base: Rgb, light: bool) -> (Rgb, Rgb, Rgb) {
    let (h, s, _) = crate::render::rgb_to_hsv(base);
    // Cores quase sem saturação (capa cinza): um gradiente neutro, sem inventar matiz.
    let s = if s < 0.12 { s } else { s.clamp(0.42, 0.85) };
    if light {
        let c0 = lerp3(hsv(h, s, 1.0), [1.0; 3], 0.50);
        let c1 = lerp3(hsv(h + 24.0, s, 0.95), [1.0; 3], 0.66);
        (c0, c1, lerp3(hsv(h, s, 1.0), [1.0; 3], 0.25))
    } else {
        (hsv(h, s, 0.52), hsv(h + 24.0, (s * 0.92).min(0.85), 0.30), hsv(h, (s * 0.8).min(0.75), 0.96))
    }
}

/// Película sobre a capa desfocada (cor e opacidade), para o texto ficar legível.
pub(super) fn artwork_scrim(light: bool) -> (Rgb, f32) {
    if light { ([1.0; 3], 0.46) } else { ([0.0; 3], 0.38) }
}

/// Cor média do fundo do widget já sobre a barra (decide texto claro ou escuro).
fn widget_bg_mean(cfg: &Config, colors: &Colors, media: &MediaInfo) -> Rgb {
    let base = taskbar_base(colors);
    if !cfg.widget_pill {
        return base;
    }
    let light = colors.light_taskbar;
    let vibrant = media.art.as_ref().map(|a| a.vibrant);
    let op = cfg.widget_opacity as f32 / 100.0;
    let rich = cfg.widget_intensity as f32 / 100.0;
    let (c, a) = match cfg.widget_tint {
        WidgetTint::Neutral | WidgetTint::Album | WidgetTint::Accent => (widget_tint(cfg, colors, media), op),
        WidgetTint::Artwork if media.art.is_some() => {
            let avg = media.art.as_ref().map(|a| a.avg).unwrap_or(base);
            let (sc, sa) = artwork_scrim(light);
            (lerp3(avg, sc, sa), rich)
        }
        WidgetTint::Gradient | WidgetTint::Artwork => {
            let (c0, c1, _) = rich_gradient(vibrant.unwrap_or(taskbar_accent(colors)), light);
            (lerp3(c0, c1, 0.45), rich)
        }
    };
    lerp3(base, c, a.clamp(0.0, 1.0))
}
