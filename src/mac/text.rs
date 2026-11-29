//! Texto e ícones no Mac, com a mesma interface de `text.rs` (Windows).
//!
//! Texto: **CoreText** com a fonte do sistema (SF Pro; o macOS troca sozinho
//! entre as versões "Text" e "Display" conforme o tamanho), desenhado numa
//! máscara de 8 bits só de alfa (antialias em tons de cinza, posição subpixel
//! na horizontal e linha de base alinhada ao pixel, como o AppKit).
//!
//! Ícones: **SF Symbols**. As constantes `G_*` são os nomes dos símbolos
//! ("play.fill"…) e as fontes `Font::Icon*` definem o tamanho; o símbolo é
//! rasterizado com o mesmo peso do texto e centralizado na caixa.

use crate::render::Mask;
use crate::text_cache::TextCache;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSFont, NSFontWeight, NSFontWeightBold, NSFontWeightMedium, NSFontWeightRegular, NSFontWeightSemibold, NSGraphicsContext, NSImage,
    NSImageSymbolConfiguration,
};
use objc2_core_foundation::{CFAttributedString, CFBoolean, CFDictionary, CFRetained, CFString, CFType, CGFloat, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGAffineTransformIdentity, CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo, CGInterpolationQuality, kCGColorSpaceSRGB,
};
use objc2_core_text::{CTFont, CTLine, CTLineTruncationType, kCTFontAttributeName, kCTForegroundColorFromContextAttributeName};
use objc2_foundation::{NSRect, NSString};
use std::collections::HashMap;
use std::rc::Rc;

// A mesma interface nos três sistemas: algumas fontes só têm uso nos outros.
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Font {
    Title,
    Subtitle,
    Icon,
    IconSmall,
    /// Rótulo pequeno em negrito ("PRÓXIMA MÚSICA").
    Label,
    /// Título grande do cartão.
    Big,
    /// Tela de configurações.
    Heading,
    #[default]
    Body,
    BodyStrong,
    Caption,
    IconMd,
    /// Título do card expandido.
    CardTitle,
    /// Tempos da barra de progresso, rótulos pequenos.
    Small,
    /// Título grande das prévias / aviso de teclas.
    Display,
    IconLg,
    /// Símbolo grande do aviso de teclas (tamanho "Grande").
    Hero,
    /// Nota musical no lugar da capa grande.
    IconXl,
    /// Ícone do aviso de teclas no tamanho "Grande".
    IconHero,
    /// Título/segunda linha do widget nos tamanhos "Pequeno" e "Grande".
    TitleSm,
    TitleLg,
    SubtitleSm,
    SubtitleLg,
    /// Legenda em semibold (selos, cabeçalho do menu).
    CaptionStrong,
    /// Sobreposição de letra: linha atual (`Lyric*`) e as outras (`LyricDim*`).
    LyricSm,
    LyricMd,
    LyricLg,
    LyricXl,
    LyricDimSm,
    LyricDimMd,
    LyricDimLg,
    LyricDimXl,
    /// Título e artista da letra em tela cheia.
    TitleXl,
    SubtitleXl,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Align {
    Left,
    Center,
}

// Ícones: nomes do catálogo SF Symbols.
pub const G_PREV: &str = "backward.fill";
pub const G_NEXT: &str = "forward.fill";
pub const G_PLAY: &str = "play.fill";
pub const G_PAUSE: &str = "pause.fill";
pub const G_MUTE: &str = "speaker.slash.fill";
pub const G_VOL1: &str = "speaker.wave.1.fill";
pub const G_VOL2: &str = "speaker.wave.2.fill";
pub const G_VOL3: &str = "speaker.wave.3.fill";
pub const G_MUSIC: &str = "music.note";
pub const G_SHUFFLE: &str = "shuffle";
pub const G_REPEAT_ALL: &str = "repeat";
pub const G_REPEAT_ONE: &str = "repeat.1";
pub const G_LOCK: &str = "lock.fill";
pub const G_UNLOCK: &str = "lock.open.fill";
pub const G_KEYBOARD: &str = "keyboard";
pub const G_NUMPAD: &str = "number.square";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Face {
    Text,
    Icon,
}

/// (tamanho em pontos, peso, tipo) — os mesmos tamanhos do Windows (px a 96 DPI
/// = pontos do Mac a 1x).
fn spec(f: Font) -> (f32, i32, Face) {
    match f {
        Font::Title => (12.5, 600, Face::Text),
        Font::Subtitle => (11.5, 400, Face::Text),
        Font::Icon => (15.0, 500, Face::Icon),
        Font::IconSmall => (13.0, 500, Face::Icon),
        Font::Label => (10.0, 700, Face::Text),
        Font::Big => (14.5, 600, Face::Text),
        Font::Heading => (26.0, 700, Face::Text),
        Font::Body => (13.5, 400, Face::Text),
        Font::BodyStrong => (13.5, 600, Face::Text),
        Font::Caption => (11.5, 400, Face::Text),
        Font::IconMd => (16.0, 500, Face::Icon),
        Font::CardTitle => (16.5, 600, Face::Text),
        Font::Small => (11.0, 400, Face::Text),
        Font::Display => (18.0, 600, Face::Text),
        Font::IconLg => (18.0, 500, Face::Icon),
        Font::Hero => (24.0, 600, Face::Text),
        Font::IconXl => (40.0, 400, Face::Icon),
        Font::IconHero => (22.0, 500, Face::Icon),
        Font::TitleSm => (11.5, 600, Face::Text),
        Font::TitleLg => (14.0, 600, Face::Text),
        Font::SubtitleSm => (10.5, 400, Face::Text),
        Font::SubtitleLg => (12.5, 400, Face::Text),
        Font::CaptionStrong => (11.5, 600, Face::Text),
        // Mesmos tamanhos do Windows.
        Font::LyricSm => (19.0, 600, Face::Text),
        Font::LyricMd => (23.0, 600, Face::Text),
        Font::LyricLg => (29.0, 600, Face::Text),
        Font::LyricXl => (44.0, 700, Face::Text),
        Font::LyricDimSm => (14.5, 600, Face::Text),
        Font::LyricDimMd => (17.0, 600, Face::Text),
        Font::LyricDimLg => (21.0, 600, Face::Text),
        Font::LyricDimXl => (32.0, 600, Face::Text),
        Font::TitleXl => (34.0, 600, Face::Text),
        Font::SubtitleXl => (19.0, 400, Face::Text),
    }
}

/// Os SF Symbols ocupam menos da caixa que os glifos do Segoe Fluent Icons no
/// mesmo tamanho: este fator deixa os botões com o mesmo peso visual.
const SYMBOL_SCALE: f32 = 0.92;

fn weight(w: i32) -> NSFontWeight {
    // SAFETY: constantes do AppKit (números `CGFloat`), prontas desde a carga do
    // framework, antes do `main`, e que ninguém escreve.
    unsafe {
        match w {
            ..=450 => NSFontWeightRegular,
            451..=550 => NSFontWeightMedium,
            551..=650 => NSFontWeightSemibold,
            _ => NSFontWeightBold,
        }
    }
}

/// Cache das máscaras (16 MB de máscaras: a tela de configurações (900 textos) cabe com folga).
fn new_cache() -> TextCache<Font, Align, Mask> {
    TextCache::new(160, 16 << 20, |m| m.cov.len())
}

pub struct TextRenderer {
    scale: f32,
    fonts: HashMap<Font, Retained<NSFont>>,
    /// Cache com descarte dos menos usados recentemente.
    cache: TextCache<Font, Align, Mask>,
}

impl TextRenderer {
    pub fn new() -> Self {
        Self { scale: 0.0, fonts: HashMap::new(), cache: new_cache() }
    }

    /// Máximo de máscaras guardadas (a tela de configurações usa bem mais textos).
    pub fn set_capacity(&mut self, n: usize) {
        self.cache.set_capacity(n);
    }

    pub fn set_scale(&mut self, scale: f32) {
        if (scale - self.scale).abs() < 0.001 {
            return;
        }
        self.scale = scale;
        self.cache.clear();
        self.fonts.clear();
    }

    fn font(&mut self, f: Font) -> Retained<NSFont> {
        let scale = self.scale.max(1.0);
        self.fonts
            .entry(f)
            .or_insert_with(|| {
                let (pt, w, _) = spec(f);
                NSFont::systemFontOfSize_weight((pt * scale) as CGFloat, weight(w))
            })
            .clone()
    }

    /// Máscara do texto em uma caixa `w`×`h` (centralizado na vertical, com "…" se não couber).
    pub fn mask(&mut self, text: &str, font: Font, w: i32, h: i32, align: Align) -> Rc<Mask> {
        if let Some(m) = self.cache.get(text, font, w, h, align) {
            return m;
        }
        let (key_w, key_h) = (w, h);
        let (w, h) = (w.max(1) as usize, h.max(1) as usize);
        let mut m = match spec(font).2 {
            Face::Icon => self.rasterize_symbol(text, font, w, h),
            Face::Text => self.rasterize_text(text, font, w, h, align),
        }
        .unwrap_or_else(|| Mask { w, h, cov: vec![0; w * h] });
        m.crop_right();
        let m = Rc::new(m);
        self.cache.insert(text, font, key_w, key_h, align, m.clone());
        m
    }

    /// Máscara do texto quebrado em até `max_lines` linhas na largura `w`
    /// (a última com "…" se não couber). A altura é a das linhas usadas.
    pub fn mask_wrapped(&mut self, text: &str, font: Font, w: i32, max_lines: i32, align: Align) -> Rc<Mask> {
        // Altura negativa na chave: "quebrado em N linhas" (como no Windows).
        let (key_w, key_h) = (w, -max_lines.max(1));
        if let Some(m) = self.cache.get(text, font, key_w, key_h, align) {
            return m;
        }
        let w = w.max(1) as usize;
        let mut m = self.rasterize_wrapped(text, font, w, max_lines.max(1) as usize, align).unwrap_or_else(|| {
            let h = (spec(font).0 * self.scale.max(1.0) * 1.3).ceil() as usize;
            Mask { w, h: h.max(1), cov: vec![0; w * h.max(1)] }
        });
        m.crop_right();
        let m = Rc::new(m);
        self.cache.insert(text, font, key_w, key_h, align, m.clone());
        m
    }

    fn rasterize_wrapped(&mut self, text: &str, font: Font, w: usize, max_lines: usize, align: Align) -> Option<Mask> {
        use objc2_core_foundation::CFRange;
        use objc2_core_text::CTTypesetter;
        let nsfont = self.font(font);
        // SAFETY: NSFont e CTFont são o mesmo objeto (toll-free bridging); o
        // ponteiro é do `nsfont`, retido até o fim desta função, depois do último
        // uso do `ct`.
        let ct: &CTFont = unsafe { &*(Retained::as_ptr(&nsfont) as *const CTFont) };
        // SAFETY: o `unsafe` é só pela leitura das duas chaves, `CFString`
        // constantes do CoreText; o dicionário retém o que recebe.
        let attrs = unsafe {
            CFDictionary::<CFString, CFType>::from_slices(
                &[kCTFontAttributeName, kCTForegroundColorFromContextAttributeName],
                &[ct.as_ref(), CFBoolean::new(true).as_ref()],
            )
        };
        // SAFETY: o `attrs` tem, para cada chave, o tipo que o CoreText espera (um
        // CTFont e um CFBoolean). O texto e os atributos são copiados na chamada, e
        // a posse do resultado é nossa (regra Create).
        let attributed = |s: &str| unsafe { CFAttributedString::new(None, Some(&CFString::from_str(s)), Some(attrs.as_ref())) };
        let full = attributed(text)?;
        let len = full.length();
        // SAFETY: o `full` vive até o fim da função, e o typesetter, que é nosso
        // (Create), retém o que usa dele.
        let ts = unsafe { CTTypesetter::with_attributed_string(&full) };
        let dots = attributed("…")?;
        // SAFETY: o `dots` acabou de ser criado e vive até o fim da função; a linha
        // é nossa (Create).
        let ellipsis = unsafe { CTLine::with_attributed_string(&dots) };
        // Linhas: cada uma até onde o CoreText sugere quebrar.
        let mut lines: Vec<CFRetained<CTLine>> = Vec::new();
        let mut start = 0;
        while start < len && lines.len() < max_lines {
            let last = lines.len() + 1 == max_lines;
            // SAFETY: `start < len` pela condição do laço, na mesma unidade
            // (UTF-16) do texto que criou o `ts`; a largura é finita e de pelo
            // menos 1.
            let n = unsafe { ts.suggest_line_break(start, w as f64) }.max(1);
            let line = if last && start + n < len {
                // Última linha permitida e ainda sobra texto: o resto, com "…".
                // SAFETY: o trecho vai de `start` (menor que `len`) até o fim exato
                // do texto do `ts`.
                let rest = unsafe { ts.line(CFRange { location: start, length: len - start }) };
                // SAFETY: `rest` e `ellipsis` estão vivas, e a truncada é outro
                // objeto (Create): o `rest` só é movido depois, no `unwrap_or`.
                unsafe { rest.truncated_line(w as f64, CTLineTruncationType::End, Some(&ellipsis)) }.unwrap_or(rest)
            } else {
                // SAFETY: `start + n` não passa de `len`: a sugestão conta só o que
                // falta do texto, e o `max(1)` cabe porque `start < len`.
                unsafe { ts.line(CFRange { location: start, length: n }) }
            };
            lines.push(line);
            start += n;
        }
        if lines.is_empty() {
            return None;
        }
        // SAFETY: o `ct` é o `nsfont`, ainda retido; são só leituras das métricas.
        let (ascent, descent, leading) = unsafe { (ct.ascent(), ct.descent(), ct.leading()) };
        let lh = (ascent + descent + leading).ceil();
        let h = (lh * lines.len() as f64).ceil().max(1.0) as usize;
        // SAFETY: o `ctx` é o bitmap que o `alpha_bitmap` segura durante a chamada,
        // e as linhas são do `lines` desta função. Nos limites, nulo quer dizer que
        // o valor não interessa.
        alpha_bitmap(w, h, |ctx| unsafe {
            CGContext::set_text_matrix(Some(ctx), CGAffineTransformIdentity);
            for (i, line) in lines.iter().enumerate() {
                let width = line.typographic_bounds(std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
                // Espaço do fim da linha quebrada não conta para centralizar.
                let width = width - line.trailing_whitespace_width();
                let x = match align {
                    Align::Left => 0.0,
                    Align::Center => ((w as f64 - width) / 2.0).max(0.0),
                };
                // Origem embaixo: a primeira linha fica no alto do bitmap.
                let baseline = (h as f64 - lh * (i as f64 + 1.0) + descent + leading / 2.0).round();
                CGContext::set_text_position(Some(ctx), x, baseline);
                line.draw(ctx);
            }
        })
    }

    fn rasterize_text(&mut self, text: &str, font: Font, w: usize, h: usize, align: Align) -> Option<Mask> {
        let nsfont = self.font(font);
        // SAFETY: NSFont e CTFont são o mesmo objeto (toll-free bridging), e o
        // `nsfont` fica retido até o fim da função, depois do desenho.
        let ct: &CTFont = unsafe { &*(Retained::as_ptr(&nsfont) as *const CTFont) };
        // SAFETY: só a leitura das duas chaves constantes do CoreText pede o
        // `unsafe`; o dicionário retém a fonte e o booleano.
        let attrs = unsafe {
            CFDictionary::<CFString, CFType>::from_slices(
                &[kCTFontAttributeName, kCTForegroundColorFromContextAttributeName],
                &[ct.as_ref(), CFBoolean::new(true).as_ref()],
            )
        };
        let line = |s: &str| -> Option<CFRetained<CTLine>> {
            let cf = CFString::from_str(s);
            // SAFETY: o `cf` vive até o fim da closure e é copiado, como os
            // atributos, que têm os tipos das chaves do CoreText (CTFont e
            // CFBoolean).
            let attr = unsafe { CFAttributedString::new(None, Some(&cf), Some(attrs.as_ref())) }?;
            // SAFETY: o `attr` não é nulo (o `?` acima); a linha retém o que usa
            // dele e é nossa (Create).
            Some(unsafe { CTLine::with_attributed_string(&attr) })
        };
        let full = line(text)?;
        // SAFETY: a `full` é desta função; os três ponteiros podem ser nulos, e só
        // a largura volta.
        let width = unsafe { full.typographic_bounds(std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) };
        let line = if width > w as f64 {
            let ellipsis = line("…")?;
            // SAFETY: `full` e `ellipsis` estão vivas na chamada; a linha truncada
            // é um objeto novo, e a `full` só é movida depois, no `unwrap_or`.
            unsafe { full.truncated_line(w as f64, CTLineTruncationType::End, Some(&ellipsis)) }.unwrap_or(full)
        } else {
            full
        };
        // SAFETY: a `line` (inteira ou truncada) vive até o desenho; nulo nos três:
        // só a largura interessa.
        let width = unsafe { line.typographic_bounds(std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) };
        // SAFETY: o `nsfont` por trás do `ct` continua retido; as métricas são só
        // leitura.
        let (ascent, descent) = unsafe { (ct.ascent(), ct.descent()) };
        let x = match align {
            Align::Left => 0.0,
            Align::Center => ((w as f64 - width) / 2.0).max(0.0),
        };
        // Coordenadas do CoreGraphics: origem embaixo. Linha centralizada na
        // caixa, com a linha de base num pixel inteiro (nitidez).
        let baseline = ((h as f64 - (ascent + descent)) / 2.0 + descent).round();
        // SAFETY: o `alpha_bitmap` mantém o `ctx` vivo enquanto a closure roda, e a
        // `line` é desta função; a matriz é uma constante do CoreGraphics.
        alpha_bitmap(w, h, |ctx| unsafe {
            CGContext::set_text_matrix(Some(ctx), CGAffineTransformIdentity);
            CGContext::set_text_position(Some(ctx), x, baseline);
            line.draw(ctx);
        })
    }

    fn rasterize_symbol(&mut self, name: &str, font: Font, w: usize, h: usize) -> Option<Mask> {
        let (pt, wt, _) = spec(font);
        let size = (pt * self.scale.max(1.0) * SYMBOL_SCALE) as CGFloat;
        let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None)?;
        let config = NSImageSymbolConfiguration::configurationWithPointSize_weight(size, weight(wt));
        let image = image.imageWithSymbolConfiguration(&config)?;
        let sz = image.size();
        // Tamanho em pontos = pixels aqui (a escala já está no tamanho do símbolo).
        let (iw, ih) = (sz.width, sz.height);
        let x = ((w as f64 - iw) / 2.0).round();
        let y = ((h as f64 - ih) / 2.0).round();
        let dst = CGRect::new(CGPoint::new(x, y), CGSize::new(iw, ih));
        // O vetor do símbolo vai direto para o bitmap, já no tamanho final.
        // (Antes virava imagem e era reduzido: em telas Retina o NSImage a
        // gerava em 2x e a redução serrilhava as bordas dos ícones.) Precisa
        // de um contexto RGBA: num contexto só de alfa o AppKit não aplica a
        // máscara do símbolo e pinta o retângulo inteiro.
        let vector = rgba_alpha_bitmap(w, h, |ctx| {
            let gc = NSGraphicsContext::graphicsContextWithCGContext_flipped(ctx, false);
            NSGraphicsContext::saveGraphicsState_class();
            NSGraphicsContext::setCurrentContext(Some(&gc));
            image.drawInRect(dst);
            NSGraphicsContext::restoreGraphicsState_class();
        });
        if let Some(m) = vector.filter(|m| looks_like_symbol(m, dst)) {
            return Some(m);
        }
        // Reserva: imagem do símbolo gerada para este contexto (1 pixel por
        // ponto, sem depender da tela) e desenhada com interpolação de qualidade.
        alpha_bitmap(w, h, |ctx| {
            let gc = NSGraphicsContext::graphicsContextWithCGContext_flipped(ctx, false);
            let mut rect = NSRect::new(CGPoint::new(0.0, 0.0), sz);
            // SAFETY: o AppKit pode ajustar o `rect`, que é local, só durante a
            // chamada; o `gc` está vivo, e sem `hints` não há dicionário de tipo
            // errado. O `Retained` segura a imagem que volta (regra Get).
            if let Some(cg) = unsafe { image.CGImageForProposedRect_context_hints(&mut rect, Some(&gc), None) } {
                CGContext::set_interpolation_quality(Some(ctx), CGInterpolationQuality::High);
                CGContext::draw_image(Some(ctx), dst, Some(&cg));
            }
        })
    }
}

/// O desenho tem cara de símbolo: alguma cobertura e não o retângulo cheio.
fn looks_like_symbol(m: &Mask, dst: CGRect) -> bool {
    let inked = m.cov.iter().filter(|&&c| c > 0).count();
    let full = m.cov.iter().filter(|&&c| c == 255).count();
    let area = (dst.size.width * dst.size.height).max(1.0) as usize;
    inked > 0 && full * 100 < area * 97
}

/// Contexto RGBA (sRGB, alfa pré-multiplicado): desenha e devolve só o alfa.
fn rgba_alpha_bitmap(w: usize, h: usize, draw: impl FnOnce(&CGContext)) -> Option<Mask> {
    let mut px = vec![0u8; w * h * 4];
    {
        // SAFETY: o nome do espaço é uma `CFString` constante do CoreGraphics, que
        // vive o processo todo.
        let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
        // SAFETY: o `px` tem as `h` linhas de `w * 4` bytes pedidas e só o contexto
        // mexe nele até o fim do bloco. Se o `NSGraphicsContext` de quem desenha
        // ainda segurar o contexto depois disso, ninguém mais desenha por ele.
        let ctx = unsafe { CGBitmapContextCreate(px.as_mut_ptr().cast(), w, h, 8, w * 4, Some(&space), CGImageAlphaInfo::PremultipliedLast.0) }?;
        CGContext::set_should_antialias(Some(&ctx), true);
        CGContext::set_interpolation_quality(Some(&ctx), CGInterpolationQuality::High);
        draw(&ctx);
        CGContext::flush(Some(&ctx));
    }
    // RGBA na memória: o alfa é o quarto byte; a primeira linha é a de cima.
    Some(Mask { w, h, cov: px.as_chunks::<4>().0.iter().map(|p| p[3]).collect() })
}

/// Contexto de 8 bits só com alfa: o que for desenhado vira a cobertura.
fn alpha_bitmap(w: usize, h: usize, draw: impl FnOnce(&CGContext)) -> Option<Mask> {
    let mut cov = vec![0u8; w * h];
    {
        // SAFETY: o `cov` tem `h` linhas de `w` bytes, um por pixel (só alfa, sem
        // espaço de cor), e só o contexto mexe nele até o fim do bloco. Um contexto
        // que o AppKit ainda segure depois não desenha mais, e soltá-lo não toca
        // nos bytes, que são nossos.
        let ctx = unsafe { CGBitmapContextCreate(cov.as_mut_ptr().cast(), w, h, 8, w, None, CGImageAlphaInfo::Only.0) }?;
        CGContext::set_should_antialias(Some(&ctx), true);
        CGContext::set_allows_font_subpixel_positioning(Some(&ctx), true);
        CGContext::set_should_subpixel_position_fonts(Some(&ctx), true);
        CGContext::set_should_smooth_fonts(Some(&ctx), false);
        CGContext::set_gray_fill_color(Some(&ctx), 1.0, 1.0);
        draw(&ctx);
        CGContext::flush(Some(&ctx));
    }
    // A primeira linha da memória é a de cima da imagem.
    Some(Mask { w, h, cov })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Os ícones saem como símbolos: nem vazios nem o retângulo inteiro pintado
    /// (o que acontece se o AppKit não aplicar a máscara do símbolo).
    #[test]
    fn symbols_are_not_blocks() {
        for scale in [1.0, 2.0] {
            let mut tr = TextRenderer::new();
            tr.set_scale(scale);
            for (g, font) in [
                (G_PLAY, Font::Icon),
                (G_PAUSE, Font::Icon),
                (G_PREV, Font::IconLg),
                (G_SHUFFLE, Font::IconSmall),
                (G_REPEAT_ALL, Font::IconSmall),
                (G_VOL2, Font::IconSmall),
            ] {
                let side = (40.0 * scale) as i32;
                let m = tr.mask(g, font, side, side, Align::Center);
                let inked = m.cov.iter().filter(|&&c| c > 0).count();
                let solid = m.cov.iter().filter(|&&c| c > 250).count();
                let partial = inked - solid;
                assert!(inked > 20, "{g} @{scale}x vazio");
                // Bordas suavizadas (antialias) e bem menos que a caixa inteira.
                assert!(partial > 4, "{g} @{scale}x sem antialias");
                // Retângulo em volta do que foi pintado: um bloco o preenche todo.
                let (mut x0, mut y0, mut x1, mut y1) = (m.w, m.h, 0, 0);
                for (i, &c) in m.cov.iter().enumerate() {
                    if c > 0 {
                        let (x, y) = (i % m.w, i / m.w);
                        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
                    }
                }
                let bbox = (x1 - x0) * (y1 - y0);
                assert!(solid * 100 < bbox * 85, "{g} @{scale}x parece um bloco: {solid} de {bbox} px cheios");
            }
        }
    }
}
