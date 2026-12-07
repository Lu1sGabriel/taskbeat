//! Tela de configurações com identidade própria: o visual do app (Palco,
//! Estúdio ou Ilha, opção "Visual"; ver `look.rs`) e os cantos escolhidos.
//! Menu com busca, cada página em abas (uma por grupo de opções), linhas só
//! com o nome (o que a opção faz aparece na legenda da prévia ao passar o
//! mouse), "Ajuste fino" recolhido e a prévia num palco fixo ao lado (ou em
//! cima, com a janela estreita), que mostra cada opção na hora.
//!
//! Tudo é desenhado pelo próprio app (mesmo código do widget, em `ui`).
//! Mudanças valem na hora; sliders só gravam no disco ao soltar.
//!
//! Desempenho: a coluna de opções é uma camada desenhada uma vez e copiada
//! na posição da rolagem. O fundo da janela só muda na horizontal, então a
//! rolagem desloca os pixels já na tela (`ScrollWindowEx`) e só a faixa nova
//! é pintada; mudanças numa linha redesenham só ela. A prévia fica em cache e
//! só o componente é refeito. As animações seguem o vblank do monitor
//! (`vsync.rs`) e param quando nada mexe (0% de CPU).

use crate::anim::{self, Pose};
use crate::card_motion::CardMotion;
use crate::config::*;
use crate::i18n::tr;
use crate::look::Style as LookStyle;
use crate::menu;
use crate::overlay::Surface;
use crate::render::{self, Canvas, Colors, Edges, Image, RectF, Rgb, lerp3, on_color, premul};
use crate::shared::{MediaInfo, Shared};
use crate::system;
use crate::text::{Align, Font, TextRenderer};
use crate::ui::{self, DrawCtx, Ink, Interact, Playback};
use crate::vsync::{Pacer, Target};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

mod frames;
mod input;
mod layout;
mod model;
mod pages;
mod preview;
mod search;
mod window;

use input::*;
use model::*;
pub use pages::*;
use preview::*;
use search::*;
pub use window::*;

/// Quadro de animação (postado pela thread do vblank).
const WM_APP_FRAME: u32 = WM_APP + 20;

const NAV_W: f32 = 248.0;

/// Timer lento: prévias que mudam pouco (tempo da música) e reserva do vblank.
const SLOW_TIMER: usize = 1;
/// Pré-carrega, com a janela parada, os textos e prévias das outras páginas
/// (a primeira visita a cada página não engasga a animação).
const WARM_TIMER: usize = 2;
/// Espera antes de mostrar a dica de uma opção desativada.
const TIP_DELAY: f32 = 0.45;

// ---------------------------------------------------------------- modelo

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Key {
    ShowMedia,
    AlwaysShow,
    TaskbarControls,
    ShowArtist,
    SecondLine,
    Indicator,
    TaskbarProgress,
    TrackAnim,
    IconAnim,
    IconStyle,
    CardViz,
    CoverShape,
    CoverSize,
    TextSize,
    WidgetPill,
    WidgetShape,
    WidgetTint,
    WidgetOpacity,
    WidgetIntensity,
    WidgetGlow,
    WidgetBorder,
    WidgetDivider,
    TaskbarShuffle,
    TaskbarPlay,
    WidgetControls,
    WidgetControlsRgb,
    WidgetSides,
    WidgetSidesAlpha,
    CardShuffle,
    Marquee,
    TitleWidth,
    Anchor,
    Offset,
    WidgetDrag,
    ResetPos,
    CardStyle,
    CardLayout,
    Theme,
    Accent,
    Corners,
    PlayShape,
    CardControls,
    CardControlsRgb,
    CardSides,
    CardSidesAlpha,
    CardSeek,
    ShowVolume,
    CardMixer,
    Autoclose,
    Launchers,
    LauncherPlace,
    LauncherApps,
    Popup,
    PopupSecs,
    ShowSource,
    CapsOsd,
    NumOsd,
    OsdShowOff,
    OsdPos,
    OsdOffX,
    OsdOffY,
    OsdShape,
    OsdSize,
    OsdTheme,
    OsdDuration,
    OsdSwitch,
    OsdMaterial,
    OsdOpacity,
    OsdBlur,
    OsdIcon,
    OsdAnim,
    CardAnim,
    AnimSpeed,
    OsdTest,
    ShowViz,
    Style,
    Palette,
    Bars,
    Width,
    Sens,
    OnlyMedia,
    PlayerOnly,
    Peaks,
    Autostart,
    Language,
    Fullscreen,
    UpdateCheck,
    UpdateAuto,
    UpdateBeta,
    UpdateNow,
    Reset,
    Licenses,
    About,
    /// Cabeçalho "Avançado" (abre e fecha as opções raras da página).
    Advanced,
    AccentRgb,
    CardShadow,
    CardGrain,
    GlassBlur,
    GlassTint,
    ArtworkDim,
    BarShape,
    /// Situação da extensão do navegador (só texto, muda com a conexão).
    BrowserExt,

    /// Identidade visual do app (Palco, Estúdio ou Ilha).
    Look,
    /// Página "Letra" (opções em `lyrics_page`).
    Lyrics(lyrics_page::LK),
}

#[derive(Clone, Copy)]
enum Kind {
    Toggle,
    Segmented(&'static [&'static str]),
    Choice(&'static [&'static str]),
    Slider {
        min: i32,
        max: i32,
        step: i32,
        unit: &'static str,
    },
    Button(&'static str),
    Info,
    /// Lista dos apps de música achados: interruptor em cada um e arrastar para reordenar.
    AppList,
    /// Seletor de cor: amostras, matiz/saturação, brilho e código hex.
    Color,
    /// "Ajuste fino": abre e fecha as linhas raras que vêm logo depois dele.
    Expander,
    /// Atalho para outra página (Início).
    Link(usize),
}

enum Item {
    Section(&'static str),
    Row { icon: &'static str, title: &'static str, desc: &'static str, key: Key, kind: Kind },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
enum Preview {
    Widget,
    Card,
    UpNext,
    LockKeys,
    Visualizer,
    /// Card aberto sobre a barra com o widget (opções que valem para os dois).
    Overview,
    Lyrics,
    #[default]
    None,
}

/// Uma página do menu. Cada `Section` vira uma aba (no Início, um grupo com
/// título). Para criar uma página: um `Page` em `PAGES` (na ordem do menu),
/// as linhas dela (com `Key`s novas em `get`/`set`) e, se tiver prévia
/// própria, uma variante em `Preview` desenhada em `draw_preview`.
struct Page {
    name: &'static str,
    icon: &'static str,
    subtitle: &'static str,
    preview: Preview,
    /// Título pequeno no menu, acima desta página (começa um grupo).
    header: Option<&'static str>,
    items: &'static [Item],
}

use Item::{Row, Section};

/// Página da sobreposição de letra (módulo à parte, para mexer pouco aqui).
mod lyrics_page;

/// Controles nos três visuais.
mod controls;
use controls::{NavItem, Segments, Skin, WHITE, nav_color};

// ---------------------------------------------------------------- estado da janela

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hit {
    Nav(usize),
    /// Campo de busca do menu (e o "x" que limpa).
    Search,
    SearchClear,
    /// Aba `k` da página.
    Tab(usize),
    Row(usize),
    Seg(usize, usize),
    /// Linha desativada (mostra a dica do motivo).
    Off(usize),
    /// App `k` da lista de atalhos da linha `ri` (clique liga/desliga; arrastar reordena).
    App(usize, usize),
    /// Parte `k` do seletor de cor da linha `ri` (ver `PICK_*`).
    Pick(usize, usize),
    /// Botão `k` da prévia (`Layout::chips`).
    Chip(usize),
}

/// Botões no canto da prévia: como ela mostra o widget e o card, sem mexer
/// na configuração.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Chip {
    /// Tocando (0), pausado (1) ou sem música (2).
    Play(u8),
    /// Windows claro (`true`) ou escuro: barra, papel de parede e o tema "Automático".
    Light(bool),
}

/// Camada já desenhada guardada em memória.
struct Cached<K> {
    key: K,
    w: usize,
    h: usize,
    px: Vec<u32>,
}

/// O que obriga a redesenhar a coluna de opções inteira (a rolagem não entra:
/// a camada é copiada na posição da rolagem; mudanças numa linha redesenham só ela).
#[derive(Clone, Copy, PartialEq)]
struct ContentKey {
    /// Muda a cada layout novo (página, aba, busca, tamanho, opções...).
    layout: u64,
    skin: u64,
}

/// Estado visível de uma linha: se mudar, só ela é redesenhada.
#[derive(Clone, Copy, PartialEq, Debug)]
struct RowState {
    v: i32,
    enabled: bool,
    hot: bool,
    drag: bool,
    seg_hover: i8,
    hover: u8,
    toggle: u8,
    seg: i16,
    /// Lista de apps: ordem, escolhas, mouse e arrasto (resumidos).
    extra: u64,
}

/// Valores animados de uma linha.
#[derive(Clone, Copy, Default, Debug)]
struct RowAnim {
    /// Interruptor: posição da bolinha (0 = desligado, 1 = ligado).
    toggle: f32,
    /// Segmentado: posição da pílula (índice, fracionário durante a animação).
    seg: f32,
    /// Realce de "mouse em cima" (0..1).
    hover: f32,
}

/// Parte fixa da prévia: fundo da janela em volta, moldura do palco, "papel
/// de parede" e barra de tarefas simulada.
#[derive(Clone, Copy, PartialEq)]
struct HeroKey {
    preview: Preview,
    w: i32,
    h: i32,
    scale: u32,
    light_tb: bool,
    /// Papel de parede escuro (segue o Windows ou o botão "Escuro/Claro" da prévia).
    wall_dark: bool,
    /// Fundo da janela e visual (moldura do palco).
    skin: u64,
}

/// Quadro da prévia: só é desenhado de novo quando isto muda.
#[derive(Clone, Copy, PartialEq)]
struct HeroSig {
    key: HeroKey,
    cfg: u64,
    media: (u64, u64),
    frame: u64,
    /// Tocando / pausado / sem música e a demonstração em andamento.
    state: (u8, Option<Key>),
}

/// Retângulo do cartão dentro da prévia, desfoque e fundo usados no acrílico.
type BackdropKey = (i32, i32, i32, i32, i32, HeroKey);

#[derive(Clone, PartialEq, Hash)]
struct LayoutKey {
    /// Prévia escolhida pela opção sob o mouse (Início e busca).
    pick: Option<Preview>,
    page: usize,
    tab: usize,
    search: String,
    adv: u64,
    w: i32,
    h: i32,
    scale: u32,
    lang: u8,
    cfg: u64,
    skin: u64,
}

/// Como desenhar um app da lista de atalhos.
#[derive(Clone, Copy)]
struct AppRow {
    /// À mostra nos atalhos.
    on: bool,
    /// Mouse em cima.
    hot: bool,
    /// Sendo arrastado (por cima dos outros, com sombra).
    lifted: bool,
}

/// Arrastando um app da lista de atalhos (y da janela).
struct AppDrag {
    ri: usize,
    id: String,
    y0: f32,
    y: f32,
    /// Já andou o suficiente para ser arrasto (senão é clique).
    active: bool,
}

/// Dica de opção desativada.
struct Tip {
    ri: usize,
    x: f32,
    y: f32,
    since: Instant,
}

/// Uma linha da coluna: título de grupo ou opção (página, item).
#[derive(Clone, PartialEq)]
enum Entry {
    Head(String),
    Row(usize, usize),
}

/// O que a coluna mostra agora.
#[derive(Default)]
struct View {
    entries: Vec<Entry>,
    /// Só as opções, na ordem (o índice é o `ri` das `Hit`).
    rows: Vec<(usize, usize)>,
    /// Página e aba da prévia.
    page: usize,
    preview: Preview,
    /// Abas da página (vazio: sem abas) e a escolhida.
    tabs: Vec<&'static str>,
    tab: usize,
}

struct Ui {
    shared: Arc<Shared>,
    hwnd: HWND,
    scale: f32,
    /// Windows escuro (o papel de parede da prévia segue; a janela é sempre escura).
    dark: bool,
    /// Cor de destaque da janela (a escolhida em "Cor de destaque").
    accent: Rgb,
    page: usize,
    /// Aba escolhida de cada página.
    tabs: [usize; 16],
    /// Busca: o texto e se o campo está com o cursor.
    search: String,
    search_focus: bool,
    scroll: f32,
    scroll_target: f32,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    drag: Option<usize>,
    app_drag: Option<AppDrag>,
    /// Arrastando no quadro de matiz/saturação ou no brilho: (linha, parte).
    color_drag: Option<(usize, usize)>,
    /// Editando o código hex de um seletor: (linha, texto digitado).
    hex_edit: Option<(usize, String)>,
    tracking: bool,
    surface: Option<Surface>,
    text: TextRenderer,
    /// Texto da prévia (pode ter escala diferente da janela).
    preview_text: TextRenderer,
    /// Texto da prévia da letra (escala da prévia × tamanho da janela da letra):
    /// à parte, para a troca de escala não apagar o cache a cada quadro.
    lyrics_text: TextRenderer,
    /// Fundo animado da miniatura da tela cheia.
    lyrics_bg: crate::lyrics_bg::BgCache,
    t0: Instant,
    colors: Option<(Palette, Colors)>,
    view: Option<(LayoutKey, Rc<View>)>,
    layout: Option<(LayoutKey, Rc<Layout>)>,
    layout_gen: u64,
    content: Option<Cached<ContentKey>>,
    rows_drawn: Vec<RowState>,
    anims: Vec<RowAnim>,
    /// Fundo da janela: uma linha de pixels (só muda na horizontal).
    bg_row: Option<(u64, Rc<[u32]>)>,
    hero_bg: Option<Cached<HeroKey>>,
    hero_frame: Option<Cached<HeroSig>>,
    /// Onde o componente da prévia foi desenhado no último quadro (coordenadas da prévia).
    hero_comp: Option<RectF>,
    /// Fundo acrílico da prévia (o "papel de parede" desfocado atrás do componente).
    backdrop: Option<(BackdropKey, Arc<Image>)>,
    /// Indicador do menu lateral (posição animada, em índice de página).
    nav_pos: f32,
    /// Troca de página: quando a nova apareceu (entra deslizando e esmaecendo).
    page_anim: Option<Instant>,
    page_anim_pending: bool,
    tip: Option<Tip>,
    pacer: Option<Pacer>,
    slow_timer: bool,
    last_tick: Instant,
    /// Tempo desde o quadro anterior (s).
    dt: f32,
    /// Pré-carregamento: (página, aba) já feitas e onde parou (página, aba, linha).
    warmed: u64,
    warm_pos: Option<(usize, usize, usize)>,
    /// "Ajuste fino" abertos (página, item; valem enquanto a janela estiver aberta).
    adv_open: HashSet<(usize, usize)>,
    /// Demonstração na prévia da opção que acabou de mudar (ver `demo_secs`).
    demo: Option<(Key, Instant)>,
    /// Botões da prévia: tocando/pausado/sem música e Windows claro/escuro
    /// (`None`: segue o player e o Windows).
    pv_play: Option<u8>,
    pv_light: Option<bool>,
    /// Ícones animados da prévia (demonstração de "Animar ícones").
    icons: ui::IconAnims,
    /// Prévia parada neste instante (as animações em laço param depois de
    /// `PREVIEW_AWAKE` sem mudança; os testes também fixam o tempo aqui).
    frozen_t: Option<f32>,
    /// Até quando a prévia anima sozinha (acorda com mudanças, troca de
    /// página e o mouse em cima dela).
    awake_until: Instant,
    /// Última versão da configuração vista (mudou: a prévia acorda).
    seen_cfg: u64,
    /// No Início e na busca, o palco mostra a prévia da opção sob o mouse.
    pick: Option<Preview>,
    /// Tamanho fixo da área de desenho (testes: sem janela).
    fixed_size: Option<(f32, f32)>,
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
    /// "Iniciar com o Windows" (lido do registro ao abrir, não a cada quadro).
    static AUTOSTART: Cell<bool> = const { Cell::new(false) };
    /// Aberta sozinha (`run_alone`): fechar a janela encerra o programa.
    static ALONE: Cell<bool> = const { Cell::new(false) };
}

fn with_ui<R>(f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    UI.with(|u| u.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

impl Ui {
    fn new(shared: Arc<Shared>, hwnd: HWND, scale: f32, page: usize, text: TextRenderer, pacer: Option<Pacer>) -> Ui {
        let dark = system::apps_use_dark();
        Ui {
            shared,
            hwnd,
            scale,
            dark,
            accent: [0.6, 0.5, 1.0],
            page,
            tabs: [0; 16],
            search: String::new(),
            search_focus: false,
            scroll: 0.0,
            scroll_target: 0.0,
            hover: None,
            pressed: None,
            drag: None,
            app_drag: None,
            color_drag: None,
            hex_edit: None,
            tracking: false,
            surface: None,
            text,
            preview_text: TextRenderer::new(),
            lyrics_text: TextRenderer::new(),
            lyrics_bg: Default::default(),
            t0: Instant::now(),
            colors: None,
            view: None,
            layout: None,
            layout_gen: 0,
            content: None,
            rows_drawn: Vec::new(),
            anims: Vec::new(),
            bg_row: None,
            hero_bg: None,
            hero_frame: None,
            hero_comp: None,
            backdrop: None,
            nav_pos: page as f32,
            page_anim: None,
            page_anim_pending: false,
            tip: None,
            pacer,
            slow_timer: false,
            last_tick: Instant::now(),
            dt: 0.0,
            warmed: 0,
            warm_pos: None,
            adv_open: HashSet::new(),
            demo: None,
            pv_play: None,
            pv_light: None,
            icons: ui::IconAnims::default(),
            frozen_t: None,
            awake_until: Instant::now() + PREVIEW_AWAKE,
            seen_cfg: 0,
            pick: None,
            fixed_size: None,
        }
    }
}

// ---------------------------------------------------------------- layout

#[derive(Clone)]
struct RowL {
    item: usize,
    page: usize,
    card: RectF,
    ctl: RectF,
    segs: Vec<RectF>,
    /// Painel da linha (as linhas de um grupo ficam num painel só).
    group: RectF,
    first: bool,
    last: bool,
    /// Dentro de um "Ajuste fino" fechado: não aparece nem recebe clique.
    hidden: bool,
}

/// Posições na janela com a lista sem rolagem (a rolagem é aplicada ao usar).
struct Layout {
    nav: Vec<RectF>,
    /// Títulos dos grupos de páginas no menu (texto e topo).
    nav_heads: Vec<(&'static str, f32)>,
    search: RectF,
    /// Botões no canto da prévia.
    chips: Vec<(Chip, RectF)>,
    /// Coluna de opções (camada guardada) e a parte dela que rola.
    col: RectF,
    x0: f32,
    x1: f32,
    title_y: f32,
    /// Abas da página (fixas, acima da lista).
    tabs: Vec<RectF>,
    tab_labels: Vec<&'static str>,
    tab: usize,
    /// Palco da prévia: por fora (com a moldura), por dentro, e a área guardada
    /// em cache (o palco com a sombra da moldura).
    stage: Option<RectF>,
    inner: Option<RectF>,
    hero: Option<RectF>,
    /// Legenda da opção sob o mouse (dentro do palco).
    caption: Option<RectF>,
    /// Topo da área que rola.
    list_top: f32,
    heads: Vec<(String, f32)>,
    rows: Vec<RowL>,
    content_h: f32,
    /// Prévia mostrada e a escala dela.
    preview: Preview,
    pscale: f32,
    /// Assinatura do que a coluna mostra (a camada guardada só é refeita
    /// quando ela muda; a prévia escolhida pelo mouse não entra).
    content_sig: u64,
}

impl Ui {
    fn cfg(&self) -> Config {
        self.shared.config()
    }

    fn cfg_version(&self) -> u64 {
        self.shared.config_version.load(Ordering::Relaxed)
    }
}

/// Canvas temporário para desenhar um componente e compor sobre o principal.
struct SubCanvas {
    x: f32,
    y: f32,
    w: usize,
    h: usize,
    px: Vec<u32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A janela inteira nos três visuais, desenhada sem abrir janela: Início,
    /// abas da barra e do card (com o "Ajuste fino" aberto e a legenda de uma
    /// opção), letra, Caps Lock, Visual, busca e a janela estreita.
    /// `$env:TASKBEAT_SHOTS_DIR="..."; cargo test settings_shots -- --ignored`
    #[test]
    #[ignore]
    #[allow(clippy::type_complexity)]
    fn settings_shots() {
        let dir = std::env::var_os("TASKBEAT_SHOTS_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("taskbeat-settings"));
        std::fs::create_dir_all(&dir).unwrap();
        // (nome, página, aba, busca, ajuste fino aberto, linha sob o mouse, largura, altura)
        let cases: &[(&str, usize, usize, &str, bool, Option<usize>, f32, f32)] = &[
            ("inicio", 0, 0, "", false, Some(7), 1680.0, 1000.0),
            ("barra-fundo", 1, 3, "", false, Some(2), 1680.0, 1000.0),
            ("barra-conteudo", 1, 0, "", false, None, 1680.0, 1000.0),
            ("card-estilo", 2, 0, "", true, Some(0), 1680.0, 1000.0),
            ("card-aseguir", 2, 4, "", false, None, 1680.0, 1000.0),
            ("letras", 3, 2, "", false, None, 1680.0, 1000.0),
            ("capslock", 4, 1, "", false, None, 1680.0, 1000.0),
            ("visual", 5, 0, "", false, Some(0), 1680.0, 1000.0),
            ("apps", 6, 0, "", false, None, 1680.0, 1000.0),
            ("geral", 7, 1, "", false, None, 1680.0, 1000.0),
            ("busca", 1, 0, "cor", false, Some(2), 1680.0, 1000.0),
            ("estreita", 1, 1, "", false, None, 1060.0, 760.0),
        ];
        for look in [Look::Palco, Look::Estudio, Look::Ilha] {
            for &(name, page, tab, q, adv, hover, w, h) in cases {
                let cfg = Config { look, ..Config::default() };
                let shared = Arc::new(Shared::new(cfg));
                *shared.launchers.lock().unwrap() = Arc::new(vec![
                    crate::shared::Launcher { name: "Spotify".into(), id: "Spotify.exe".into(), icon: None },
                    crate::shared::Launcher { name: "VLC".into(), id: "vlc.exe".into(), icon: None },
                ]);
                let mut u = Ui::new(shared, HWND::default(), 1.0, page, TextRenderer::new(), None);
                u.text.set_scale(1.0);
                u.fixed_size = Some((w, h));
                u.tabs[page] = tab;
                u.search = q.to_string();
                u.frozen_t = Some(1.0);
                u.refresh_accent();
                if adv {
                    for (i, it) in PAGES[page].items.iter().enumerate() {
                        if matches!(it, Row { kind: Kind::Expander, .. }) {
                            u.adv_open.insert((page, i));
                        }
                    }
                }
                let _ = u.layout();
                u.hover = hover.map(|r| Hit::Seg(r, usize::MAX));
                let (wi, hi) = (w as usize, h as usize);
                let mut px = vec![0u32; wi * hi];
                {
                    let mut cv = Canvas::new(wi, hi, &mut px);
                    u.paint(&mut cv, w, h);
                }
                let px: Vec<u32> = px.iter().map(|p| p | 0xFF00_0000).collect();
                let look_name = match look {
                    Look::Palco => "palco",
                    Look::Estudio => "estudio",
                    Look::Ilha => "ilha",
                };
                let path = dir.join(format!("{look_name}-{name}.png"));
                crate::png::save(&path, wi, hi, &px);
                println!("{}", path.display());
            }
        }
    }

    /// Deixa a opção valendo (liga o que ela exige), para a prévia poder mostrá-la.
    fn satisfy(c: &mut Config, key: Key) {
        use crate::lyrics::config::{Background as LBg, Layout as LLayout};
        use lyrics_page::LK;
        c.show_media = true;
        c.taskbar_controls = true;
        c.widget_pill = true;
        c.show_artist = true;
        c.next_track_popup = true;
        c.caps_lock_osd = true;
        c.num_lock_osd = true;
        c.show_visualizer = true;
        c.card_launchers = true;
        c.lyrics.show = true;
        match key {
            Key::WidgetControlsRgb => c.widget_controls = ControlColor::Custom,
            Key::CardControlsRgb => c.card_controls = ControlColor::Custom,
            Key::WidgetIntensity | Key::WidgetGlow => c.widget_tint = WidgetTint::Gradient,
            Key::WidgetOpacity => c.widget_tint = WidgetTint::Neutral,
            Key::OsdBlur => c.osd_material = OsdMaterial::Acrylic,
            Key::BarShape => c.style = Style::Bars,
            Key::AccentRgb => c.accent_source = AccentSource::Custom,
            Key::GlassBlur | Key::GlassTint => c.card_style = CardStyle::Glass,
            Key::ArtworkDim => c.card_style = CardStyle::Artwork,
            Key::AnimSpeed => c.card_anim = CardAnim::Smooth,
            Key::Indicator => c.show_visualizer = false,
            Key::Theme => c.card_style = CardStyle::AlbumColor,
            Key::Peaks => c.style = Style::Bars,
            Key::Lyrics(LK::ClickThrough) => c.lyrics.locked = true,
            Key::Lyrics(LK::Opacity) => c.lyrics.background = LBg::Artwork,
            Key::Lyrics(LK::Volume | LK::Mixer) => c.lyrics.layout = LLayout::PlayerLyrics,
            Key::Lyrics(LK::TextAlign) => c.lyrics.layout = LLayout::Lyrics,
            _ => {}
        }
    }

    impl Ui {
        /// Prévia `preview` inteira (fundo + componente) no tempo `t`, sem janela.
        fn preview_pixels(&mut self, preview: Preview, t: f32) -> (usize, usize, Vec<u32>) {
            let cfg = self.cfg();
            let s = self.scale;
            let (w, h) = (900.0f32, self.hero_height_at(preview, &cfg, s).ceil().max(1.0) + 60.0 * s);
            let (hw, hh) = (w as usize, h as usize);
            let local = RectF::new(0.0, 0.0, w, h);
            let light_tb = self.preview_light(&cfg);
            let wall_dark = self.wall_dark();
            let mut bg = vec![0u32; hw * hh];
            self.hero_static(&mut Canvas::new(hw, hh, &mut bg), local, local, preview, Wall { light_tb, dark: wall_dark }, s);
            let key = HeroKey { preview, w: hw as i32, h: hh as i32, scale: s.to_bits(), light_tb, wall_dark, skin: 0 };
            self.hero_bg = Some(Cached { key, w: hw, h: hh, px: bg.clone() });
            self.backdrop = None;
            self.frozen_t = Some(t);
            let mut px = bg;
            self.draw_preview(&mut Canvas::new(hw, hh, &mut px), local, preview, &cfg, s);
            (hw, hh, px)
        }
    }

    /// Toda opção que muda o desenho muda a prévia da aba dela. Para cada
    /// linha, desenha a prévia com o valor de agora e com os outros (em alguns
    /// instantes, para as prévias animadas) e confere se algum pixel mudou.
    /// Demora (desenha centenas de prévias): `cargo test --release preview_follows
    /// -- --ignored --nocapture` lista cada opção e o que não muda.
    #[test]
    #[ignore]
    fn preview_follows_every_visual_option() {
        use lyrics_page::LK;
        // Comportamento, botões e textos: não têm o que mostrar na prévia.
        let not_visual = [
            Key::WidgetDrag,
            Key::Autoclose,
            Key::OnlyMedia,
            Key::PlayerOnly,
            Key::Autostart,
            Key::Language,
            Key::Fullscreen,
            Key::UpdateCheck,
            Key::UpdateAuto,
            Key::UpdateBeta,
            Key::Lyrics(LK::Shortcut),
            Key::Lyrics(LK::HideIdle),
            Key::Lyrics(LK::HideFullscreen),
            Key::Lyrics(LK::Online),
            Key::Lyrics(LK::Offset),
            Key::Lyrics(LK::ClickThrough),
        ];
        let times = [0.4f32, 1.0, 1.9, 2.6, 3.4, 5.2, 6.2];
        let shared = Arc::new(Shared::new(Config::default()));
        // Dois atalhos de mentira (a lista de verdade vem do Windows).
        *shared.launchers.lock().unwrap() = Arc::new(vec![
            crate::shared::Launcher { name: "Spotify".into(), id: "Spotify.exe".into(), icon: None },
            crate::shared::Launcher { name: "VLC".into(), id: "vlc.exe".into(), icon: None },
        ]);
        let mut u = Ui::new(shared.clone(), HWND::default(), 1.0, 0, TextRenderer::new(), None);
        u.text.set_scale(1.0);
        let mut report = Vec::new();
        let mut missing = Vec::new();
        let mut seen = HashSet::new();
        for (pi, page) in PAGES.iter().enumerate() {
            for (sec, a, b) in sections(page) {
                let preview = section_preview(pi, sec);
                if preview == Preview::None {
                    continue;
                }
                u.page = pi;
                for item in &page.items[a..b] {
                    let Row { key, kind, title, .. } = item else { continue };
                    let key = *key;
                    if matches!(kind, Kind::Info | Kind::Button(_) | Kind::Expander | Kind::Link(_))
                        || not_visual.contains(&key)
                        || !seen.insert((key, preview))
                    {
                        continue;
                    }
                    let mut base = Config::default();
                    satisfy(&mut base, key);
                    // Animações: a demonstração aparece ao ligar.
                    if demo_secs(key, &base) > 0.0 && matches!(kind, Kind::Toggle) {
                        set(&mut base, key, 0);
                    }
                    let v0 = get(&base, key);
                    let alts: Vec<i32> = match kind {
                        Kind::Toggle => vec![1 - v0.clamp(0, 1)],
                        Kind::Segmented(o) | Kind::Choice(o) => (0..o.len() as i32).filter(|v| *v != v0).collect(),
                        Kind::Slider { min, max, .. } => [*min, *max, (min + max) / 2].into_iter().filter(|v| *v != v0).collect(),
                        Kind::Color => vec![0xFF2020, 0x20FF40],
                        Kind::AppList => vec![-1],
                        _ => vec![],
                    };
                    let preview =
                        if pi == HOME { row_preview(pi, a + page.items[a..b].iter().position(|x| std::ptr::eq(x, item)).unwrap_or(0)) } else { preview };
                    let shots = |u: &mut Ui, c: &Config, demo: bool| {
                        // Direto na memória: nada é gravado no disco nem avisado a outras janelas.
                        *u.shared.config.lock().unwrap() = c.clone();
                        u.shared.config_version.fetch_add(1, Ordering::Relaxed);
                        u.demo = None;
                        if demo {
                            u.start_demo(key);
                        }
                        times.iter().map(|t| u.preview_pixels(preview, *t)).collect::<Vec<_>>()
                    };
                    // Opções que a prévia mostra com uma demonstração: a demonstração é a prévia.
                    let demo = demo_secs(key, &base) > 0.0;
                    let a = shots(&mut u, &base, false);
                    let mut changed = false;
                    for v in alts {
                        let mut c1 = base.clone();
                        if matches!(kind, Kind::AppList) {
                            c1.launcher_hidden = vec!["Spotify.exe".into()];
                        } else {
                            set(&mut c1, key, v);
                        }
                        if shots(&mut u, &c1, demo) != a {
                            changed = true;
                            break;
                        }
                    }
                    report.push(format!("{}  {} › {}", if changed { "ok   " } else { "NÃO " }, page.name, title));
                    if !changed {
                        missing.push(format!("{} › {}", page.name, title));
                    }
                }
            }
        }
        println!("{}", report.join("\n"));
        assert!(missing.is_empty(), "a prévia não acompanha: {missing:#?}");
    }
}
