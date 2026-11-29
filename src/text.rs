//! Texto e ícones (glifos da fonte de ícones do Windows) rasterizados em
//! máscaras de cobertura e reaproveitados.
//!
//! Caminho principal: **DirectWrite** (via Direct2D em modo software, sem GPU)
//! com anti-aliasing em tons de cinza "natural symmetric": suaviza na
//! horizontal *e* na vertical e usa posicionamento subpixel, como o WinUI e o
//! WPF. O GDI antigo encaixava as letras na grade de pixels e deixava curvas
//! serrilhadas. Se o Direct2D não estiver disponível, cai no GDI (ícones com
//! supersampling 4x).

use crate::render::Mask;
use crate::text_cache::TextCache;
use std::collections::HashMap;
use std::rc::Rc;
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Globalization::GetUserDefaultLocaleName;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::core::HSTRING;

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
    /// Tela de configurações (tipografia Fluent / Segoe UI Variable).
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
    /// Sobreposição de letra: linha atual (`Lyric*`) e as outras (`LyricDim*`)
    /// nos tamanhos pequeno, normal, grande e tela cheia; título e artista da
    /// tela cheia.
    LyricSm,
    LyricMd,
    LyricLg,
    LyricXl,
    LyricDimSm,
    LyricDimMd,
    LyricDimLg,
    LyricDimXl,
    TitleXl,
    SubtitleXl,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Align {
    Left,
    Center,
}

// Glifos (Segoe Fluent Icons / Segoe MDL2 Assets).
pub const G_PREV: &str = "\u{E892}";
pub const G_NEXT: &str = "\u{E893}";
pub const G_PLAY: &str = "\u{E768}";
pub const G_PAUSE: &str = "\u{E769}";
pub const G_MUTE: &str = "\u{E74F}";
pub const G_VOL1: &str = "\u{E993}";
pub const G_VOL2: &str = "\u{E994}";
pub const G_VOL3: &str = "\u{E995}";
pub const G_MUSIC: &str = "\u{E8D6}";
pub const G_SHUFFLE: &str = "\u{E8B1}";
pub const G_REPEAT_ALL: &str = "\u{E8EE}";
pub const G_REPEAT_ONE: &str = "\u{E8ED}";
pub const G_LOCK: &str = "\u{E72E}";
pub const G_UNLOCK: &str = "\u{E785}";
pub const G_KEYBOARD: &str = "\u{E765}";
pub const G_NUMPAD: &str = "\u{E8EF}";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Face {
    Text,
    Display,
    Icon,
}

/// (tamanho em px a 96 DPI, peso, família)
fn spec(f: Font) -> (f32, i32, Face) {
    match f {
        Font::Title => (12.5, 600, Face::Text),
        Font::Subtitle => (11.5, 400, Face::Text),
        Font::Icon => (15.0, 400, Face::Icon),
        Font::IconSmall => (13.0, 400, Face::Icon),
        Font::Label => (10.0, 700, Face::Text),
        Font::Big => (14.5, 600, Face::Text),
        Font::Heading => (26.0, 600, Face::Display),
        Font::Body => (14.0, 400, Face::Text),
        Font::BodyStrong => (14.0, 600, Face::Text),
        Font::Caption => (12.0, 400, Face::Text),
        Font::IconMd => (16.0, 400, Face::Icon),
        Font::CardTitle => (16.5, 600, Face::Display),
        Font::Small => (11.0, 400, Face::Text),
        Font::Display => (18.0, 600, Face::Display),
        Font::IconLg => (18.0, 400, Face::Icon),
        Font::Hero => (24.0, 600, Face::Display),
        Font::IconXl => (40.0, 400, Face::Icon),
        Font::IconHero => (22.0, 400, Face::Icon),
        Font::TitleSm => (11.5, 600, Face::Text),
        Font::TitleLg => (14.0, 600, Face::Text),
        Font::SubtitleSm => (10.5, 400, Face::Text),
        Font::SubtitleLg => (12.5, 400, Face::Text),
        Font::CaptionStrong => (12.0, 600, Face::Text),
        Font::LyricSm => (19.0, 600, Face::Display),
        Font::LyricMd => (23.0, 600, Face::Display),
        Font::LyricLg => (29.0, 600, Face::Display),
        Font::LyricXl => (44.0, 700, Face::Display),
        Font::LyricDimSm => (14.5, 600, Face::Display),
        Font::LyricDimMd => (17.0, 600, Face::Display),
        Font::LyricDimLg => (21.0, 600, Face::Display),
        Font::LyricDimXl => (32.0, 600, Face::Display),
        Font::TitleXl => (34.0, 600, Face::Display),
        Font::SubtitleXl => (19.0, 400, Face::Text),
    }
}

const ALL_FONTS: [Font; 33] = [
    Font::Title,
    Font::Subtitle,
    Font::Icon,
    Font::IconSmall,
    Font::Label,
    Font::Big,
    Font::Heading,
    Font::Body,
    Font::BodyStrong,
    Font::Caption,
    Font::IconMd,
    Font::CardTitle,
    Font::Small,
    Font::Display,
    Font::IconLg,
    Font::Hero,
    Font::IconXl,
    Font::IconHero,
    Font::TitleSm,
    Font::TitleLg,
    Font::SubtitleSm,
    Font::SubtitleLg,
    Font::CaptionStrong,
    Font::LyricSm,
    Font::LyricMd,
    Font::LyricLg,
    Font::LyricXl,
    Font::LyricDimSm,
    Font::LyricDimMd,
    Font::LyricDimLg,
    Font::LyricDimXl,
    Font::TitleXl,
    Font::SubtitleXl,
];

/// Direct2D (software) + DirectWrite.
struct Dw {
    factory: IDWriteFactory,
    _d2d: ID2D1Factory,
    rt: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    formats: HashMap<Font, IDWriteTextFormat>,
}

/// Idioma do usuário no Windows (ex.: `ja-JP`); sem ele, o português do Brasil.
fn user_locale() -> HSTRING {
    // 85 = LOCALE_NAME_MAX_LENGTH.
    let mut buf = [0u16; 85];
    // SAFETY: a chamada escreve no máximo `buf.len()` letras (o tamanho sai da fatia).
    let n = unsafe { GetUserDefaultLocaleName(&mut buf) };
    if n > 1 { HSTRING::from_wide(&buf[..n as usize - 1]) } else { HSTRING::from("pt-BR") }
}

impl Dw {
    fn new() -> Option<Self> {
        // SAFETY: `props`, a cor e os parâmetros são locais, lidos só durante cada
        // chamada, e nenhuma destas depende do COM da thread. A fábrica de uma thread
        // só fica no `TextRenderer`, que não é `Send` (tem um `HDC`).
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok()?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                // Software: não cria dispositivo de GPU (bem menos memória).
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let rt = d2d.CreateDCRenderTarget(&props).ok()?;
            let brush = rt.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None).ok()?;
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            if let Ok(def) = factory.CreateRenderingParams() {
                // Contraste um pouco maior: texto claro sobre fundo escuro com
                // alfa linear tende a parecer fino.
                let contrast = (def.GetEnhancedContrast() + 0.25).min(1.5);
                if let Ok(p) =
                    factory.CreateCustomRenderingParams(def.GetGamma(), contrast, 0.0, DWRITE_PIXEL_GEOMETRY_FLAT, DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC)
                {
                    rt.SetTextRenderingParams(&p);
                }
            }
            Some(Self { factory, _d2d: d2d, rt, brush, formats: HashMap::new() })
        }
    }

    fn family_exists(&self, name: &str) -> bool {
        // SAFETY: as saídas (`coll`, `idx`, `exists`) são locais, a coleção tem
        // referência própria até o fim do bloco e o `HSTRING` vive até a chamada voltar.
        unsafe {
            let mut coll: Option<IDWriteFontCollection> = None;
            if self.factory.GetSystemFontCollection(&mut coll, false).is_err() {
                return false;
            }
            let Some(coll) = coll else { return false };
            let (mut idx, mut exists) = (0u32, windows::core::BOOL(0));
            coll.FindFamilyName(&HSTRING::from(name), &mut idx, &mut exists).is_ok() && exists.as_bool()
        }
    }

    fn build_formats(&mut self, scale: f32) {
        self.formats.clear();
        let text = if self.family_exists("Segoe UI Variable Text") { "Segoe UI Variable Text" } else { "Segoe UI" };
        let display = if self.family_exists("Segoe UI Variable Display") { "Segoe UI Variable Display" } else { text };
        let icon = if self.family_exists("Segoe Fluent Icons") { "Segoe Fluent Icons" } else { "Segoe MDL2 Assets" };
        // O locale do usuário decide as fontes de reserva (um título em japonês
        // num sistema japonês usa os glifos de lá).
        let locale = user_locale();
        for f in ALL_FONTS {
            let (px, weight, face) = spec(f);
            let family = match face {
                Face::Text => text,
                Face::Display => display,
                Face::Icon => icon,
            };
            // SAFETY: a família, o `locale` e o `trim` vivem até as chamadas que os leem
            // voltarem. O formato e o sinal têm contagem própria: o formato segue
            // válido em `formats`, e ele segura o sinal.
            unsafe {
                let Ok(fmt) = self.factory.CreateTextFormat(
                    &HSTRING::from(family),
                    None::<&IDWriteFontCollection>,
                    DWRITE_FONT_WEIGHT(weight),
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    px * scale,
                    &locale,
                ) else {
                    continue;
                };
                let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if face != Face::Icon {
                    if let Ok(sign) = self.factory.CreateEllipsisTrimmingSign(&fmt) {
                        let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
                        let _ = fmt.SetTrimming(&trim, &sign);
                    }
                }
                self.formats.insert(f, fmt);
            }
        }
    }
}

/// Cache das máscaras (só a contagem limita (a tela de configurações usa 900)).
fn new_cache() -> TextCache<Font, Align, Mask> {
    TextCache::new(160, 0, |m| m.cov.len())
}

pub struct TextRenderer {
    dc: HDC,
    scale: f32,
    dw: Option<Dw>,
    /// Fallback GDI.
    fonts: HashMap<Font, HFONT>,
    /// Versões 4x das fontes de ícone (supersampling, só no fallback GDI).
    fonts_ss: HashMap<Font, HFONT>,
    /// Cache com descarte dos menos usados recentemente.
    cache: TextCache<Font, Align, Mask>,
}

impl TextRenderer {
    pub fn new() -> Self {
        // SAFETY: sem DC de referência nem ponteiros. O DC é só deste `TextRenderer`
        // (solto no `Drop`); um nulo só faz as chamadas do GDI e o `BindDC` falharem.
        let dc = unsafe { CreateCompatibleDC(None) };
        Self { dc, scale: 0.0, dw: Dw::new(), fonts: HashMap::new(), fonts_ss: HashMap::new(), cache: new_cache() }
    }

    /// Máximo de máscaras guardadas (a tela de configurações usa bem mais textos).
    pub fn set_capacity(&mut self, n: usize) {
        self.cache.set_capacity(n);
    }

    fn face_exists(&self, face: &str) -> bool {
        // SAFETY: a fonte nasce aqui e sai do DC (volta a antiga) antes do
        // `DeleteObject`; o DC é deste `TextRenderer`, na thread dele, e o
        // `GetTextFaceW` escreve no máximo as 64 letras de `buf`.
        unsafe {
            let f =
                CreateFontW(-12, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, &HSTRING::from(face));
            let old = SelectObject(self.dc, f.into());
            let mut buf = [0u16; 64];
            let n = GetTextFaceW(self.dc, Some(&mut buf));
            SelectObject(self.dc, old);
            let _ = DeleteObject(f.into());
            String::from_utf16_lossy(&buf[..n.max(1) as usize - 1]).eq_ignore_ascii_case(face)
        }
    }

    pub fn set_scale(&mut self, scale: f32) {
        if (scale - self.scale).abs() < 0.001 {
            return;
        }
        self.scale = scale;
        self.release_fonts();
        self.cache.clear();
        if let Some(dw) = &mut self.dw {
            dw.build_formats(scale);
            if dw.formats.len() == ALL_FONTS.len() {
                return;
            }
            self.dw = None;
        }
        let text_face = if self.face_exists("Segoe UI Variable Text") { "Segoe UI Variable Text" } else { "Segoe UI" };
        let display = if self.face_exists("Segoe UI Variable Display") { "Segoe UI Variable Display" } else { text_face };
        let icon_face = if self.face_exists("Segoe Fluent Icons") { "Segoe Fluent Icons" } else { "Segoe MDL2 Assets" };
        // SAFETY: o nome (`HSTRING`) vive até a chamada voltar e o GDI o copia; o
        // `HFONT` vai para os mapas abaixo, soltos só no `release_fonts`.
        let mk = |px: f32, weight: i32, face: &str| unsafe {
            CreateFontW(
                -((px * scale).round() as i32),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                0,
                &HSTRING::from(face),
            )
        };
        for f in ALL_FONTS {
            let (px, weight, face) = spec(f);
            let name = match face {
                Face::Text => text_face,
                Face::Display => display,
                Face::Icon => icon_face,
            };
            self.fonts.insert(f, mk(px, weight, name));
            if face == Face::Icon {
                self.fonts_ss.insert(f, mk(px * 4.0, weight, name));
            }
        }
    }

    fn release_fonts(&mut self) {
        for (_, f) in self.fonts.drain().chain(self.fonts_ss.drain()) {
            // SAFETY: a fonte saiu do mapa no `drain`, então é solta uma vez só, e não
            // está no DC: quem a seleciona devolve a antiga antes de voltar.
            unsafe {
                let _ = DeleteObject(f.into());
            }
        }
    }

    /// Máscara do texto em uma caixa `w`×`h` (centralizado na vertical, com "…" se não couber).
    pub fn mask(&mut self, text: &str, font: Font, w: i32, h: i32, align: Align) -> Rc<Mask> {
        if let Some(m) = self.cache.get(text, font, w, h, align) {
            return m;
        }
        let mut m = self.rasterize(text, font, w.max(1), h.max(1), align);
        m.crop_right();
        let m = Rc::new(m);
        self.cache.insert(text, font, w, h, align, m.clone());
        m
    }

    /// Máscara do texto quebrado em até `max_lines` linhas na largura `w`
    /// (a última com "…" se não couber). A altura é a das linhas usadas.
    pub fn mask_wrapped(&mut self, text: &str, font: Font, w: i32, max_lines: i32, align: Align) -> Rc<Mask> {
        // Altura negativa na chave: "quebrado em N linhas".
        let key_h = -max_lines.max(1);
        if let Some(m) = self.cache.get(text, font, w, key_h, align) {
            return m;
        }
        let w = w.max(1);
        let m = self
            .dw
            .as_ref()
            .and_then(|dw| self.rasterize_dw_wrapped(dw, text, font, w, max_lines.max(1), align))
            .unwrap_or_else(|| self.rasterize_gdi_wrapped(text, font, w, max_lines.max(1), align));
        let mut m = m;
        m.crop_right();
        let m = Rc::new(m);
        self.cache.insert(text, font, w, key_h, align, m.clone());
        m
    }

    fn rasterize_dw_wrapped(&self, dw: &Dw, text: &str, font: Font, w: i32, max_lines: i32, align: Align) -> Option<Mask> {
        let fmt = dw.formats.get(&font)?;
        let wide: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: `wide` vive até a chamada voltar (o layout copia o texto) e o `fmt`
        // é do mapa de `dw`, emprestado por toda a função.
        let layout = unsafe { dw.factory.CreateTextLayout(&wide, fmt, w as f32, 1.0e6) }.ok()?;
        let mut n = 0u32;
        // SAFETY: o layout é novo e só desta função; sem vetor, o `GetLineMetrics` só
        // escreve a contagem em `n`.
        unsafe {
            let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
            let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
            let _ = layout.SetTextAlignment(if align == Align::Center { DWRITE_TEXT_ALIGNMENT_CENTER } else { DWRITE_TEXT_ALIGNMENT_LEADING });
            let _ = layout.GetLineMetrics(None, &mut n);
        }
        let mut lines = vec![DWRITE_LINE_METRICS::default(); n.max(1) as usize];
        // SAFETY: o tamanho passado é o da fatia `lines`; com mais linhas que isso, a
        // chamada falha em vez de escrever além.
        unsafe { layout.GetLineMetrics(Some(&mut lines), &mut n) }.ok()?;
        let used = (n as usize).min(max_lines as usize).max(1);
        let height: f32 = lines.iter().take(used).map(|l| l.height).sum();
        if n as usize > used {
            // Corta na última linha que cabe, com "…" (o formato já traz o sinal).
            // SAFETY: só um número no layout desta função, vivo até o fim dela.
            let _ = unsafe { layout.SetMaxHeight(height + 0.5) };
        }
        let h = height.ceil().max(1.0) as i32;
        let mut ok = false;
        let mask = self.with_dib(
            w,
            h,
            // SAFETY: o `with_dib` chama isto com o DIB `w`×`h` selecionado em
            // `self.dc`. O `layout` e o pincel vivem além do `EndDraw`, que
            // termina o desenho antes de o bitmap sair do DC.
            || unsafe {
                let rc = RECT { left: 0, top: 0, right: w, bottom: h };
                if dw.rt.BindDC(self.dc, &rc).is_err() {
                    return;
                }
                dw.rt.BeginDraw();
                dw.rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
                dw.rt.DrawTextLayout(windows_numerics::Vector2 { X: 0.0, Y: 0.0 }, &layout, &dw.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP);
                ok = dw.rt.EndDraw(None, None).is_ok();
            },
            |p| (p >> 24) as u8,
        )?;
        ok.then_some(mask)
    }

    /// Reserva sem DirectWrite: o GDI quebra as palavras; até `max_lines` linhas.
    fn rasterize_gdi_wrapped(&self, text: &str, font: Font, w: i32, max_lines: i32, align: Align) -> Mask {
        let Some(&hfont) = self.fonts.get(&font) else { return Mask { w: w as usize, h: 1, cov: vec![0; w as usize] } };
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut fmt = DT_WORDBREAK | DT_NOPREFIX | DT_EDITCONTROL | DT_END_ELLIPSIS;
        fmt |= if align == Align::Center { DT_CENTER } else { DT_LEFT };
        // SAFETY: a fonte é do mapa (só o `release_fonts`, com `&mut self`, a solta) e
        // sai do DC no fim. `tm` e `rc` são locais e, sem `DT_MODIFYSTRING`, o
        // `DrawTextW` só lê as `wide.len()` letras.
        let h = unsafe {
            let old = SelectObject(self.dc, hfont.into());
            let mut tm = TEXTMETRICW::default();
            let _ = GetTextMetricsW(self.dc, &mut tm);
            let mut rc = RECT { left: 0, top: 0, right: w, bottom: 0 };
            DrawTextW(self.dc, &mut wide, &mut rc, fmt | DT_CALCRECT);
            SelectObject(self.dc, old);
            (rc.bottom - rc.top).clamp(1, tm.tmHeight.max(1) * max_lines)
        };
        let m = self.with_dib(
            w,
            h,
            // SAFETY: o DIB `w`×`h` está em `self.dc` (o `with_dib` o seleciona antes de
            // chamar isto); a fonte do mapa entra e sai do DC aqui dentro, e `wide` é
            // só lido (sem `DT_MODIFYSTRING`).
            || unsafe {
                let old = SelectObject(self.dc, hfont.into());
                SetTextColor(self.dc, COLORREF(0x00FF_FFFF));
                SetBkMode(self.dc, TRANSPARENT);
                let mut rc = RECT { left: 0, top: 0, right: w, bottom: h };
                DrawTextW(self.dc, &mut wide, &mut rc, fmt);
                SelectObject(self.dc, old);
            },
            |p| (((p >> 16) & 0xff).max((p >> 8) & 0xff).max(p & 0xff)) as u8,
        );
        m.unwrap_or(Mask { w: w as usize, h: h as usize, cov: vec![0; (w * h) as usize] })
    }

    fn rasterize(&self, text: &str, font: Font, w: i32, h: i32, align: Align) -> Mask {
        if let Some(dw) = &self.dw {
            if let Some(m) = self.rasterize_dw(dw, text, font, w, h, align) {
                return m;
            }
        }
        // Ícones no GDI: desenha em 4x e reduz com média -> bordas suaves.
        if let Some(&big) = self.fonts_ss.get(&font) {
            const K: i32 = 4;
            let hi = self.rasterize_gdi(text, big, w * K, h * K, align);
            let mut out = Mask { w: w as usize, h: h as usize, cov: vec![0; (w * h) as usize] };
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let mut acc = 0u32;
                    for dy in 0..K as usize {
                        let row = (y * K as usize + dy) * hi.w;
                        for dx in 0..K as usize {
                            acc += hi.cov[row + x * K as usize + dx] as u32;
                        }
                    }
                    out.cov[y * w as usize + x] = (acc / (K * K) as u32) as u8;
                }
            }
            return out;
        }
        match self.fonts.get(&font).copied() {
            Some(f) => self.rasterize_gdi(text, f, w, h, align),
            None => Mask { w: w as usize, h: h as usize, cov: vec![0; (w * h) as usize] },
        }
    }

    /// Cria um DIB 32bpp `w`×`h` selecionado no DC, chama `draw` e converte os pixels.
    fn with_dib(&self, w: i32, h: i32, draw: impl FnOnce(), read: impl Fn(u32) -> u8) -> Option<Mask> {
        if w < 1 || h < 1 || w.checked_mul(h).is_none() {
            return None;
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        // SAFETY: `bmi` e `bits` são locais, usados só durante a chamada; o bitmap é
        // desta função, que o solta no fim.
        let bmp = unsafe { CreateDIBSection(Some(self.dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) }.ok()?;
        if bits.is_null() {
            // SAFETY: o bitmap é desta função e não foi selecionado em DC nenhum.
            let _ = unsafe { DeleteObject(bmp.into()) };
            return None;
        }
        // SAFETY: o DC é deste `TextRenderer`, na thread dele, e o bitmap é novo: não
        // está em outro DC.
        let old_bmp = unsafe { SelectObject(self.dc, bmp.into()) };
        draw();
        // SAFETY: `w` e `h` são pelo menos 1 e o produto cabe (conferidos acima), e o DIB
        // deu certo: `bits` tem `w`×`h` pixels de 32 bits, válidos até o `DeleteObject`. O `GdiFlush` termina o desenho antes da leitura.
        let px = unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts(bits as *const u32, (w * h) as usize)
        };
        let cov = px.iter().map(|&p| read(p)).collect();
        // SAFETY: o bitmap sai do DC antes de ser solto, uma vez só, e `px` já não é
        // mais usado (`cov` é uma cópia).
        unsafe {
            SelectObject(self.dc, old_bmp);
            let _ = DeleteObject(bmp.into());
        }
        Some(Mask { w: w as usize, h: h as usize, cov })
    }

    fn rasterize_dw(&self, dw: &Dw, text: &str, font: Font, w: i32, h: i32, align: Align) -> Option<Mask> {
        let fmt = dw.formats.get(&font)?;
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut ok = false;
        let mask = self.with_dib(
            w,
            h,
            // SAFETY: dentro do `with_dib`, `self.dc` tem um DIB `w`×`h` de 32 bits, o
            // formato do alvo. `wide`, `fmt` e o pincel são de fora da closure e vivem
            // até o `EndDraw` terminar o desenho.
            || unsafe {
                let rc = RECT { left: 0, top: 0, right: w, bottom: h };
                if dw.rt.BindDC(self.dc, &rc).is_err() {
                    return;
                }
                let _ = fmt.SetTextAlignment(if align == Align::Center { DWRITE_TEXT_ALIGNMENT_CENTER } else { DWRITE_TEXT_ALIGNMENT_LEADING });
                dw.rt.BeginDraw();
                dw.rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
                let rect = D2D_RECT_F { left: 0.0, top: 0.0, right: w as f32, bottom: h as f32 };
                dw.rt.DrawText(&wide, fmt, &rect, &dw.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
                ok = dw.rt.EndDraw(None, None).is_ok();
            },
            // Texto branco pré-multiplicado: o alfa é a cobertura.
            |p| (p >> 24) as u8,
        )?;
        ok.then_some(mask)
    }

    fn rasterize_gdi(&self, text: &str, hfont: HFONT, w: i32, h: i32, align: Align) -> Mask {
        let m = self.with_dib(
            w,
            h,
            // SAFETY: `hfont` vem dos mapas de `self`, que o `&self` mantém vivos, e sai
            // do DC antes de voltar; `rc` e `wide` são locais, e o `DrawTextW` não
            // escreve no texto sem `DT_MODIFYSTRING`.
            || unsafe {
                let old_font = SelectObject(self.dc, hfont.into());
                SetTextColor(self.dc, COLORREF(0x00FF_FFFF));
                SetBkMode(self.dc, TRANSPARENT);
                let mut rc = RECT { left: 0, top: 0, right: w, bottom: h };
                let mut wide: Vec<u16> = text.encode_utf16().collect();
                let mut fmt = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;
                fmt |= if align == Align::Center { DT_CENTER } else { DT_LEFT };
                DrawTextW(self.dc, &mut wide, &mut rc, fmt);
                SelectObject(self.dc, old_font);
            },
            |p| (((p >> 16) & 0xff).max((p >> 8) & 0xff).max(p & 0xff)) as u8,
        );
        m.unwrap_or(Mask { w: w as usize, h: h as usize, cov: vec![0; (w * h) as usize] })
    }
}

impl Drop for TextRenderer {
    fn drop(&mut self) {
        self.release_fonts();
        // SAFETY: o DC é só deste `TextRenderer` e este `Drop` roda na thread que o criou
        // (`HDC` não é `Send`); as fontes já caíram e o `with_dib` sempre devolve o
        // bitmap antigo, então nada nosso fica selecionado.
        unsafe {
            let _ = DeleteDC(self.dc);
        }
    }
}
