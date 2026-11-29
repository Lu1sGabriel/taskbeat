//! Desenho dos componentes visuais (funções puras, sem estado de janela):
//! widget da barra, card expandido, cartão "A seguir" e aviso de Caps/Num Lock.
//! Usado pelas janelas reais (`overlay`) e pelas pré-visualizações ao vivo da
//! tela de configurações (`settings`).
//!
//! Referências de design: Fluent 2 (raios 4/8, elevação com sombra suave,
//! Segoe UI Variable) e cards de "now playing" populares no Dribbble (capa
//! desfocada como fundo, cor extraída da capa, vidro, play circular).

use crate::config::{
    CardLayout, CardShadow, CardStyle, Config, OsdIcon, OsdMaterial, OsdShape, OsdSize, SecondLine, Shape, ShuffleRepeat, Size3, TaskbarPlay, ThemeMode,
    WidgetShape, WidgetTint,
};
use crate::look::{self, Style};
use crate::render::*;
use crate::shared::MediaInfo;
use crate::text::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

mod card;
mod hit;
mod icons;
mod layers;
mod mixer;
mod osd;
mod parts;
mod theme;
mod widget;

pub use card::*;
pub use hit::*;
pub use icons::*;
pub use layers::*;
use mixer::*;
// O Linux não tem o aviso de teclas.
#[cfg_attr(target_os = "linux", allow(unused_imports))]
pub use osd::*;
pub use parts::*;
pub use theme::*;
pub use widget::*;

/// Margem (lógica) em volta dos cards para caber a sombra.
pub const SHADOW_MARGIN: f32 = 26.0;
/// Desfoque (px físicos) do fundo acrílico do card e do "A seguir", conforme
/// a opção "Desfoque do acrílico" (0% = 6 px lógicos, 50% = 30 px, o de
/// sempre, 100% = 54 px).
pub fn glass_blur_px(cfg: &Config, s: f32) -> f32 {
    (6.0 + cfg.glass_blur as f32 * 0.48) * s
}

/// O componente usa fundo acrílico (precisa da imagem do que está atrás)?
pub fn card_wants_backdrop(cfg: &Config) -> bool {
    cfg.card_style == CardStyle::Glass
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Info,
    Shuffle,
    Prev,
    Play,
    Next,
    Repeat,
    Seek,
    VolBtn,
    Vol,
    /// Atalho para abrir um app de música (índice na lista).
    Launch(u8),
    /// Setinha que abre/fecha o mixer de volume do card.
    MixToggle,
    /// Slider e mudo do app `i` no mixer.
    MixVol(u8),
    MixMute(u8),
    /// Saída de áudio no cabeçalho do mixer (abre a lista para trocar).
    MixDevice,
    /// Botão do card que mostra e esconde a letra na tela (Windows).
    Lyrics,
    /// Selo do app de origem na capa do card (a dica diz o nome do app).
    Source,
}

/// Ícone da letra (o mesmo da aba Letras e do menu da bandeja).
const G_LYRICS: &str = "\u{E7F0}";

/// Onde desenhar: o canvas, o texto e a escala. Vai por referência
/// (`&mut DrawCtx`); dentro de uma camada (`cached_layer`), que tem outro canvas,
/// monte um novo com o `cv` dela e o `tr` deste.
pub struct DrawCtx<'a, 'c> {
    pub cv: &'a mut Canvas<'c>,
    pub tr: &'a mut TextRenderer,
    pub s: f32,
}

/// Como o texto ou o ícone é pintado: fonte, cor e opacidade.
#[derive(Clone, Copy)]
pub struct Ink {
    pub font: Font,
    pub c: Rgb,
    pub a: f32,
}

/// Cores de um componente já resolvidas (tema + cor de destaque).
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub fg: Rgb,
    pub accent: Rgb,
    pub on_accent: Rgb,
    pub dark: bool,
    /// Identidade visual e cantos (ver `look.rs`).
    pub style: Style,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Interact {
    pub hover: Option<Hit>,
    pub pressed: Option<Hit>,
    pub drag: Option<Hit>,
    /// Animação dos ícones neste quadro.
    pub fx: IconFx,
    /// Ícones de controle desenhados como formas preenchidas (Windows, opção
    /// "Estilo dos ícones"); desligado, usa os glifos da fonte (o Mac sempre).
    pub vector: bool,
    /// Botão play com brilho na cor de destaque em vez da sombra preta (Windows).
    pub glow: bool,
    /// Posição x do mouse enquanto um atalho é arrastado (`drag` = `Launch`).
    pub drag_x: f32,
    /// Volume como a barra mostra agora (sobe e desce suave até o valor);
    /// `None`: o próprio volume.
    pub vol_fill: Option<f32>,
    /// Opacidade da dica (tooltip) do botão sob o mouse: aparece depois de
    /// um instante parado em cima, como as dicas do Windows.
    pub tip: f32,
}

impl Interact {
    /// O mesmo estado com o visual do Windows escolhido nas opções.
    pub(crate) fn styled(self, cfg: &Config) -> Interact {
        Interact { vector: cfg.icon_style == crate::config::IconStyle::Filled, glow: true, ..self }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Playback {
    pub playing: bool,
    pub shuffle: bool,
    pub repeat: u8,
    pub pos: f64,
    pub seek_preview: Option<f32>,
    pub volume: f32,
    pub muted: bool,
}

/// Botões laterais (aleatório, anterior, próximo, repetir): cor e força.
/// Ficam iguais estando ou não disponíveis (pedido do usuário: apagados,
/// pareciam fracos ao lado do botão do meio); aleatório/repetir ligados
/// ganham o pontinho embaixo.
#[derive(Clone, Copy)]
struct Sides {
    c: Rgb,
    a: f32,
    it: Interact,
    s: f32,
    st: Style,
}

// ---------------------------------------------------------------- guardados entre os quadros

/// Onde ficaram as mini barras do último card desenhado e o fundo debaixo
/// delas: só as barras mexendo, o quadro refaz só essa área (`card_bars_update`).
struct BarsSpot {
    rect: RectF,
    bg: Rc<Vec<u32>>,
    w: usize,
    h: usize,
}

thread_local! {
    static CARD_BARS: RefCell<Option<BarsSpot>> = const { RefCell::new(None) };
    /// Capas desfocadas mais recentes (a troca de música mostra a antiga e a nova juntas).
    static BLUR_CACHE: RefCell<Vec<(BlurKey, Arc<Image>)>> = const { RefCell::new(Vec::new()) };
    static LAYERS: RefCell<Vec<Layer>> = const { RefCell::new(Vec::new()) };
}

/// Chave do cache de desfoque: a identidade da capa e se é o "borrão de cor".
type BlurKey = (u64, bool);

/// Camada já desenhada (fundo do widget, do card, do "A seguir") guardada:
/// enquanto nada muda nela, os quadros seguintes só a copiam (sem refazer
/// gradientes, sombras e capa a cada quadro).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LayerTag {
    Widget,
    /// Fundo do card (com a capa), no tamanho do card fechado e sem o
    /// granulado da faixa que estica com o mixer.
    Card,
    /// O fundo do card na altura atual: esticado com o mixer aberto e com o
    /// granulado da faixa refeito (esticado, ele virava riscos verticais).
    CardFinal,
    UpNext,
}

struct Layer {
    tag: LayerTag,
    key: u64,
    w: usize,
    h: usize,
    px: Rc<Vec<u32>>,
}

// ---------------------------------------------------------------- animação

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0) - 1.0;
    t * t * t + 1.0
}

/// Curva de Bézier cúbica de (0,0) a (1,1), como `cubic-bezier()` do CSS (as
/// curvas de movimento do Fluent são definidas assim).
pub fn bezier(t: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 || t >= 1.0 {
        return t;
    }
    let c = |a: f32, b: f32, u: f32| {
        let v = 1.0 - u;
        3.0 * v * v * u * a + 3.0 * v * u * u * b + u * u * u
    };
    let d = |a: f32, b: f32, u: f32| {
        let v = 1.0 - u;
        3.0 * v * v * a + 6.0 * v * u * (b - a) + 3.0 * u * u * (1.0 - b)
    };
    let mut u = t;
    for _ in 0..8 {
        let e = c(x1, x2, u) - t;
        if e.abs() < 1e-4 {
            return c(y1, y2, u);
        }
        let dv = d(x1, x2, u);
        if dv.abs() < 1e-6 {
            break;
        }
        u = (u - e / dv).clamp(0.0, 1.0);
    }
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let m = (lo + hi) / 2.0;
        if c(x1, x2, m) < t {
            lo = m;
        } else {
            hi = m;
        }
    }
    c(y1, y2, (lo + hi) / 2.0)
}

/// Entradas (Fluent "decelerate"): sai rápido e assenta devagar.
pub fn ease_enter(t: f32) -> f32 {
    bezier(t, 0.1, 0.9, 0.2, 1.0)
}

/// Saídas (Fluent "accelerate"): começa devagar e some rápido.
pub fn ease_exit(t: f32) -> f32 {
    bezier(t, 0.7, 0.0, 1.0, 0.5)
}

/// Movimento de um ponto a outro (Fluent "standard"), ex.: indicador que desliza.
pub fn ease_move(t: f32) -> f32 {
    bezier(t, 0.55, 0.0, 0.1, 1.0)
}

pub fn ease_out_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

// ---------------------------------------------------------------- prévias

/// Música de exemplo para as prévias quando nada está tocando.
pub fn sample_media() -> MediaInfo {
    thread_local! {
        static ART: Arc<Image> = Arc::new(sample_art());
    }
    MediaInfo {
        playing: true,
        aumid: "Spotify.exe".into(),
        app: "Spotify".into(),
        title: "Midnight City".into(),
        artist: "M83".into(),
        album: "Hurry Up, We're Dreaming".into(),
        can_prev: true,
        can_next: true,
        can_toggle: true,
        can_shuffle: true,
        can_repeat: true,
        shuffle: true,
        repeat: 0,
        art: Some(ART.with(|a| a.clone())),
        icon: None,
        auto_change_seq: 0,
        art_pending: false,
        pos: 110.0,
        dur: 243.0,
        pos_at: None,
        can_seek: true,
        web_shuffle: false,
        web_repeat: false,
    }
}

/// Capa de exemplo gerada: céu em gradiente com um sol e "montanhas".
fn sample_art() -> Image {
    // 384 px com bordas suaves: nítida também nas prévias e capturas em 2x.
    const N: usize = 384;
    let px_size = 1.0 / N as f32;
    let mut px = vec![0u32; N * N];
    for y in 0..N {
        for x in 0..N {
            let (fx, fy) = ((x as f32 + 0.5) / N as f32, (y as f32 + 0.5) / N as f32);
            let mut c = lerp3([0.35, 0.18, 0.62], [0.98, 0.45, 0.35], fy);
            let d = ((fx - 0.5).powi(2) + (fy - 0.52).powi(2)).sqrt();
            c = lerp3(c, [1.0, 0.86, 0.55], ((0.2 - d) / 0.03).clamp(0.0, 1.0));
            let ridge = 0.72 + 0.06 * (fx * 9.0).sin() + 0.03 * (fx * 23.0).cos();
            // Cobertura da montanha com 1 px de transição (sem serrilhado).
            let k = ((fy - ridge) / px_size + 0.5).clamp(0.0, 1.0);
            let hill = lerp3([0.16, 0.08, 0.28], [0.08, 0.04, 0.16], ((fy - ridge) * 3.0).clamp(0.0, 1.0));
            c = lerp3(c, hill, k);
            let p = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u32;
            px[y * N + x] = 0xff00_0000 | (p(c[0]) << 16) | (p(c[1]) << 8) | p(c[2]);
        }
    }
    Image::new(N, N, px)
}
