//! Configurações persistidas em %APPDATA%\Taskbeat\config.toml (Windows) ou
//! ~/Library/Application Support/Taskbeat/config.toml (Mac).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    Bars,
    Mirror,
    Wave,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Palette {
    Accent,
    /// Cor extraída da capa do álbum.
    Album,
    Rainbow,
    Neon,
    Mono,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    /// Logo à esquerda da área de notificação (relógio, ícones).
    BeforeTray,
    /// No canto esquerdo da barra de tarefas.
    Left,
}

/// Fundo do card expandido e do cartão "A seguir".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardStyle {
    /// Capa desfocada ocupando o fundo + gradiente escuro.
    Artwork,
    /// Cor extraída da capa.
    AlbumColor,
    /// Acrílico do Fluent: desfoca o que está atrás, com tinta clara/escura.
    Glass,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardLayout {
    /// Capa à esquerda, informações à direita.
    Horizontal,
    /// Capa grande em cima.
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Rounded,
    Circle,
    Square,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    Auto,
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccentSource {
    Windows,
    Album,
    /// Uma cor escolhida (`accent_rgb`).
    Custom,
}

/// Sombra do card expandido e do cartão "A seguir".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardShadow {
    /// A de sempre: larga e escura.
    Strong,
    Soft,
    None,
}

/// Pontas das barras de áudio.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BarShape {
    Rounded,
    Square,
}

/// Nível de cantos arredondados de tudo (opção "Cantos": Menos, Normal, Mais).
/// "Normal" é o desenho de antes da opção.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Corners {
    Small,
    #[default]
    Medium,
    Large,
}

/// Identidade visual do app inteiro (configurações, widget, card, "A seguir",
/// aviso de teclas e letra): ver `look.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    /// Escuro com a cor da música, seleção branca como o play do card (o visual de antes).
    #[default]
    Palco,
    /// Grafite liso, linhas finas, destaque em degradê, controles de mesa de som.
    Estudio,
    /// Vidro fosco sobre a capa desfocada, ícones coloridos.
    Ilha,
}

/// Onde o aviso de Caps/Num Lock aparece.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OsdPosition {
    /// Embaixo, centralizado, logo acima da barra de tarefas (padrão).
    Bottom,
    /// Centro da tela.
    Center,
    /// No alto da tela, centralizado.
    Top,
    /// Logo acima do widget da música na barra de tarefas.
    AbovePlayer,
}

/// Cantos do aviso de Caps/Num Lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OsdShape {
    /// Mesmos cantos do card expandido (opção "Cantos" do card).
    Rounded,
    Pill,
    Square,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OsdSize {
    Compact,
    Normal,
    Large,
}

impl OsdSize {
    pub fn factor(self) -> f32 {
        match self {
            OsdSize::Compact => 0.85,
            OsdSize::Normal => 1.0,
            OsdSize::Large => 1.2,
        }
    }
}

/// Cantos do fundo do widget da barra.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetShape {
    Rounded,
    /// Totalmente arredondado nas pontas.
    Pill,
    Square,
}

/// Cor dos controles (aleatório, anterior, play, próximo, repetir).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlColor {
    /// Tudo branco (escuro sobre fundos claros), play branco com o ícone escuro.
    White,
    /// Ícones brancos; play e botões ligados na cor de destaque.
    WhiteAccent,
    /// Tudo na cor viva da capa.
    Album,
    /// Tudo na cor de destaque (Windows ou capa, conforme "Cor de destaque").
    Accent,
    /// Tudo numa cor escolhida.
    Custom,
}

/// Cor dos botões laterais (aleatório, anterior, próximo, repetir).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SideColor {
    /// A mesma cor do botão do meio (play/pausa).
    SameAsMiddle,
    /// Branco (escuro sobre fundos claros).
    White,
    /// Cor viva da capa.
    Album,
    /// Cor de destaque.
    Accent,
}

/// Cor "#RRGGBB" (ou "#RGB") em 0..1.
pub fn parse_hex(s: &str) -> Option<[f32; 3]> {
    let h = s.trim().trim_start_matches('#');
    let full: String = match h.len() {
        3 => h.chars().flat_map(|c| [c, c]).collect(),
        6 => h.to_string(),
        _ => return None,
    };
    let v = u32::from_str_radix(&full, 16).ok()?;
    Some([((v >> 16) & 0xff) as f32 / 255.0, ((v >> 8) & 0xff) as f32 / 255.0, (v & 0xff) as f32 / 255.0])
}

/// Cor 0xRRGGBB como "#RRGGBB".
#[cfg(any(windows, test))]
pub fn hex_of(rgb: u32) -> String {
    format!("#{:06X}", rgb & 0xff_ffff)
}

/// "#RRGGBB" como 0xRRGGBB (preto se não der para ler).
#[cfg(any(windows, test))]
pub fn rgb_of(s: &str) -> u32 {
    parse_hex(s).map(|c| c.iter().fold(0u32, |a, v| (a << 8) | (v * 255.0).round() as u32)).unwrap_or(0)
}

/// Botão play no widget da barra.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskbarPlay {
    /// Círculo na cor de destaque.
    Filled,
    /// Só o ícone, como os outros botões.
    Icon,
}

/// Tamanho de um elemento do widget (texto, capa).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Size3 {
    Small,
    Normal,
    Large,
}

/// O que vai na segunda linha do widget (embaixo do título).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecondLine {
    Artist,
    /// "Artista · Álbum".
    ArtistAlbum,
    Album,
    /// Tempo decorrido e duração ("1:23 / 3:45").
    Time,
}

/// Cor do fundo do widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetTint {
    /// Branco/preto translúcido, como os botões da barra.
    Neutral,
    /// Cor viva da capa.
    Album,
    /// Cor de destaque (Windows ou capa, conforme "Cor de destaque").
    Accent,
    /// Gradiente vivo com a cor da capa: profundo na barra escura, pastel na
    /// clara, com um brilho atrás da capa.
    Gradient,
    /// A própria capa desfocada ocupando o fundo, sob uma película.
    Artwork,
}

impl WidgetTint {
    /// Fundos "fortes" (gradiente e capa desfocada), com intensidade própria.
    pub fn is_rich(self) -> bool {
        matches!(self, WidgetTint::Gradient | WidgetTint::Artwork)
    }
}

/// Desenho dos ícones de controle (anterior, play, próximo, aleatório...).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconStyle {
    /// Formas preenchidas e encorpadas, desenhadas em vetor.
    Filled,
    /// Ícones finos de contorno do Segoe Fluent.
    Fluent,
}

/// Onde ficam os atalhos dos apps de música.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LauncherPlace {
    /// Linha embaixo do card.
    Card,
    /// Botões pequenos dentro do widget da barra.
    Taskbar,
    /// Nos dois lugares.
    Both,
}

impl LauncherPlace {
    #[cfg(windows)]
    pub fn card(self) -> bool {
        matches!(self, LauncherPlace::Card | LauncherPlace::Both)
    }
    #[cfg(windows)]
    pub fn taskbar(self) -> bool {
        matches!(self, LauncherPlace::Taskbar | LauncherPlace::Both)
    }
}

/// Aleatório e repetir: sempre (apagados quando o player não deixa) ou só quando dá.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShuffleRepeat {
    Always,
    WhenSupported,
}

/// Fundo do aviso de Caps/Num Lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OsdMaterial {
    /// Cartão sólido claro/escuro.
    Solid,
    /// Vidro fosco: desfoca o que está atrás, com tinta do tema e granulado.
    Acrylic,
    /// Preenchido com a cor de destaque.
    Accent,
}

/// Símbolo do aviso de Caps/Num Lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OsdIcon {
    /// "A" para Caps Lock, "1" para Num Lock.
    Letter,
    /// Cadeado fechado (ligado) / aberto (desligado).
    Lock,
    /// Teclado (Caps) / teclado numérico (Num).
    Keyboard,
}

/// Animação de entrada e saída do aviso.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OsdAnim {
    /// Desliza alguns pixels enquanto aparece.
    Slide,
    /// Cresce a partir do centro.
    Zoom,
    /// Só esmaece.
    Fade,
}

/// Animação de abrir e fechar do card expandido (e do "A seguir").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardAnim {
    /// A de sempre (Fluent): sobe um pouco esmaecendo; fecha descendo um pouco.
    Smooth,
    /// Sai de trás da barra e volta para trás dela (recortado na borda).
    Slide,
    /// Entra subindo e sai subindo.
    Rise,
    /// Entra descendo e sai descendo.
    Drop,
    /// Cresce com um leve exagero e um brilho; fecha encolhendo.
    Pop,
    /// Cresce a partir do centro.
    Zoom,
    /// Só esmaece.
    Fade,
    /// Aparece e some na hora.
    None,
}

/// Velocidade das animações de abrir e fechar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimSpeed {
    Fast,
    Normal,
    Slow,
}

/// Idioma da interface. `Auto` segue o idioma de exibição do Windows (outros = inglês).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    Auto,
    Pt,
    En,
    Es,
    De,
}

/// O que fica à direita do notch com a ilha fechada (Mac).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotchWing {
    /// Barras de áudio (ou o indicador) e o ícone do app de música na ponta.
    BarsAndApp,
    Bars,
    /// Só o ícone do app (clique abre o app).
    App,
}

/// Atalhos dos apps de música embaixo do card aberto (Mac).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotchLaunchers {
    All,
    /// Só o app que está tocando (ou o primeiro).
    One,
    Off,
}

/// Fundo do notch aberto (Mac). O topo fica sempre preto, emendado no notch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotchBg {
    /// Preto puro, como o notch.
    Black,
    /// Preto em cima, cor da capa embaixo.
    Album,
    /// Capa desfocada, escurecendo até o preto em cima.
    Artwork,
}

/// Clique na capa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtClick {
    /// Traz o app que está tocando para a frente.
    OpenPlayer,
    OpenCard,
    Nothing,
}

/// O widget (ou a ilha) sem nada tocando.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdleWidget {
    /// Inteiro, com "Nada tocando".
    Full,
    /// Pequeno. Até o widget compacto existir (PR-52), age como `Full`.
    Compact,
    Hidden,
}

/// Quanto o app se mexe.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    Full,
    Reduced,
    Off,
}

/// O que se mexe com a música junto da capa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverViz {
    Bars,
    Vinyl,
    None,
}

/// Quais apps de música contam.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceMode {
    #[default]
    All,
    /// Só os da lista.
    Only,
    /// Todos menos os da lista.
    Except,
}

/// Filtro dos apps ouvidos (tabela `[sources]`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SourceFilter {
    pub mode: SourceMode,
    /// Ids como o sistema dá (AUMID, bundle id, nome no MPRIS) ou `app:site`.
    #[serde(deserialize_with = "only_strings")]
    pub ids: Vec<String>,
}

impl SourceFilter {
    /// Quantos ids cabem na lista, e o tamanho (bytes) de cada um.
    pub const MAX_IDS: usize = 200;
    pub const MAX_ID_BYTES: usize = 256;

    /// Apara, tira controles, vazios e repetidos, e descarta o que é longo demais
    /// (um id cortado seria o de outro app).
    fn sanitize(&mut self) {
        let mut out: Vec<String> = Vec::new();
        for id in &self.ids {
            if out.len() >= Self::MAX_IDS {
                break;
            }
            let clean: String = id.chars().filter(|c| !c.is_control()).collect();
            let clean = clean.trim();
            if clean.is_empty() || clean.len() > Self::MAX_ID_BYTES || out.iter().any(|o| o == clean) {
                continue;
            }
            out.push(clean.to_string());
        }
        self.ids = out;
    }
}

/// Uma lista de textos em que um item de outro tipo cai sozinho, sem derrubar os
/// outros.
fn only_strings<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Item {
        Text(String),
        Other(serde::de::IgnoredAny),
    }
    let items = Vec::<Item>::deserialize(d)?;
    let text = |i| match i {
        Item::Text(s) => Some(s),
        Item::Other(_) => None,
    };
    Ok(items.into_iter().filter_map(text).collect())
}

impl Corners {
    /// Raio do card em pixels lógicos.
    pub fn radius(self) -> f32 {
        match self {
            Corners::Small => 8.0,
            Corners::Medium => 14.0,
            Corners::Large => 20.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    // ---- barra de tarefas
    /// Capa + título/artista na barra de tarefas.
    pub show_media: bool,
    /// **Espelho** de `idle_widget != Hidden`, gravado para a 1.4.x ler (e lido só
    /// de um arquivo sem `idle_widget`). Para saber se o widget aparece sem música,
    /// `idle_visible`; para mudar, `set_idle`.
    pub always_show_widget: bool,
    /// O widget (ou a ilha) sem nada tocando.
    pub idle_widget: IdleWidget,
    /// Minutos pausado até contar como "nada tocando" (0: só sem sessão de mídia).
    pub idle_after_min: i32,
    /// Clique na capa.
    pub art_click: ArtClick,
    /// Botões ⏮ ▶ ⏭ também na barra (por padrão só no card).
    pub taskbar_controls: bool,
    pub cover_shape: Shape,
    pub show_artist: bool,
    /// Rola títulos que não cabem.
    pub marquee: bool,
    /// Mini equalizador animado ao lado do título enquanto toca.
    pub playing_indicator: bool,
    /// Linha fina de progresso sob o widget.
    pub taskbar_progress: bool,
    /// Fundo em "pílula" sempre visível atrás do widget (envolve capa, texto e botões).
    pub widget_pill: bool,
    /// Cantos do fundo do widget.
    pub widget_shape: WidgetShape,
    /// Linha fina separando a música dos botões.
    pub widget_divider: bool,
    /// Aleatório e repetir também na barra (com os botões de controle ligados).
    pub taskbar_shuffle_repeat: bool,
    /// Botão play da barra: preenchido com a cor de destaque ou só o ícone.
    pub taskbar_play: TaskbarPlay,
    /// Cor dos controles do widget (padrão: branco).
    pub widget_controls: ControlColor,
    /// Cor dos controles do widget na opção "Personalizada" ("#RRGGBB").
    pub widget_controls_rgb: String,
    /// Cor dos botões laterais do widget (padrão: a do botão do meio).
    pub widget_sides: SideColor,
    /// Intensidade (%) dos botões laterais do widget (100 = tão fortes quanto o do meio).
    pub widget_sides_alpha: i32,
    /// O que aparece embaixo do título (com "Mostrar artista" ligado).
    pub second_line: SecondLine,
    /// Tamanho do título e da segunda linha.
    pub text_size: Size3,
    /// Tamanho da capa na barra.
    pub cover_size: Size3,
    /// Cor do fundo do widget.
    pub widget_tint: WidgetTint,
    /// Opacidade do fundo do widget (%), nas cores neutra, da capa e de destaque.
    pub widget_opacity: i32,
    /// Intensidade (%) dos fundos fortes (gradiente da capa, capa desfocada).
    pub widget_intensity: i32,
    /// Brilho na cor da capa atrás dela, nos fundos fortes.
    pub widget_glow: bool,
    /// Contorno fino em volta do fundo.
    pub widget_border: bool,
    /// Arrastar o widget para mudar o lugar dele na barra (clique simples abre o card).
    pub widget_drag: bool,
    /// Desenho dos ícones de controle (na barra e no card).
    pub icon_style: IconStyle,
    /// Anima a troca de música no widget (texto desliza, capa esmaece).
    pub track_anim: bool,
    /// Anima os ícones dos botões (play/pausa, pular, aleatório, repetir, volume).
    pub icon_anim: bool,
    /// Largura da área do título, em pixels lógicos.
    pub title_width: i32,
    pub anchor: Anchor,
    /// Deslocamento horizontal extra, em pixels lógicos (96 DPI).
    pub offset: i32,

    // ---- card expandido
    pub card_style: CardStyle,
    pub card_layout: CardLayout,
    pub theme: ThemeMode,
    pub accent_source: AccentSource,
    pub corners: Corners,
    /// Identidade visual (Palco, Estúdio ou Ilha).
    pub look: Look,
    pub play_shape: Shape,
    /// Cor dos controles do card (padrão: branco, como no widget).
    pub card_controls: ControlColor,
    /// Cor dos controles do card na opção "Personalizada" ("#RRGGBB").
    pub card_controls_rgb: String,
    /// Cor e intensidade (%) dos botões laterais do card.
    pub card_sides: SideColor,
    pub card_sides_alpha: i32,
    pub card_seek: bool,
    /// Mostra de qual app vem a música: selo com o ícone dele no canto da capa
    /// (barra, card e "A seguir").
    pub show_source: bool,
    /// Com o selo, o nome do app também no fim da linha do artista (card e "A seguir").
    pub source_name: bool,
    /// Volume no card expandido (slider + mudo).
    pub show_volume: bool,
    /// Setinha embaixo do card que abre o mixer de volume (volume de cada
    /// app; só no Windows).
    pub card_mixer: bool,
    /// Quando mostrar aleatório e repetir no card.
    pub card_shuffle_repeat: ShuffleRepeat,
    /// Segundos sem o mouse em cima até o card fechar sozinho.
    pub card_autoclose: i32,
    /// Atalhos para abrir os apps de música instalados (linha embaixo do card).
    pub card_launchers: bool,
    /// Onde os atalhos aparecem (card, barra ou os dois).
    pub launcher_place: LauncherPlace,
    /// Ordem escolhida dos atalhos (AUMID de cada app). Apps achados depois
    /// entram no fim, na ordem de sempre.
    pub launcher_order: Vec<String>,
    /// Atalhos escondidos (AUMID).
    pub launcher_hidden: Vec<String>,
    /// Mini barras de áudio no card, ao lado do título (com as barras ligadas).
    pub card_viz: bool,
    /// Cor de destaque na opção "Personalizada" ("#RRGGBB").
    pub accent_rgb: String,
    /// Sombra do card e do "A seguir".
    pub card_shadow: CardShadow,
    /// Granulado fino no fundo do card e do "A seguir".
    pub card_grain: bool,
    /// Desfoque do fundo acrílico do card e do "A seguir" (%; 50 = o de sempre).
    pub glass_blur: i32,
    /// Quanto a película do acrílico do card cobre o desfoque (%).
    pub glass_tint: i32,
    /// Película escura sobre a capa desfocada do card (% da de sempre).
    pub artwork_dim: i32,
    /// Como o card (e o "A seguir") abre e fecha, e em que velocidade.
    pub card_anim: CardAnim,
    pub anim_speed: AnimSpeed,
    /// Quanto o app se mexe.
    pub motion: Motion,
    /// O que se mexe com a música junto da capa.
    pub cover_viz: CoverViz,

    // ---- "A seguir"
    /// Cartão animado com a próxima música quando o player troca sozinho.
    pub next_track_popup: bool,
    pub popup_secs: i32,

    // ---- teclas de bloqueio
    /// Animação ao ligar/desligar o Caps Lock.
    pub caps_lock_osd: bool,
    /// Animação ao ligar/desligar o Num Lock.
    pub num_lock_osd: bool,
    pub osd_position: OsdPosition,
    /// Ajuste fino a partir da predefinição, em pixels lógicos.
    pub osd_offset_x: i32,
    pub osd_offset_y: i32,
    pub osd_shape: OsdShape,
    pub osd_size: OsdSize,
    pub osd_theme: ThemeMode,
    /// Duração do aviso, em décimos de segundo.
    pub osd_duration: i32,
    /// Também avisa quando a tecla é desligada.
    pub osd_show_off: bool,
    /// Interruptor animado no lado direito do aviso.
    pub osd_switch: bool,
    pub osd_material: OsdMaterial,
    /// Quanto o fundo cobre o que está atrás (%): opacidade do cartão sólido /
    /// colorido, ou da tinta sobre o desfoque no acrílico.
    pub osd_opacity: i32,
    /// Intensidade do desfoque do fundo acrílico (%).
    pub osd_blur: i32,
    pub osd_icon: OsdIcon,
    pub osd_anim: OsdAnim,

    // ---- visualizador
    /// Barras/onda reagindo ao som. Desligado por padrão.
    pub show_visualizer: bool,
    pub style: Style,
    pub palette: Palette,
    /// Largura do visualizador, em pixels lógicos.
    pub width: i32,
    pub bars: usize,
    /// Ganho extra em dB (negativo = menos sensível).
    pub sensitivity_db: f32,
    /// Só reage quando algum app de mídia (Spotify, navegador...) está tocando.
    pub only_when_media: bool,
    /// Barras ouvem só o app que está tocando (e não chamadas, jogos, avisos).
    pub viz_player_only: bool,
    pub show_peaks: bool,
    /// Pontas das barras (arredondadas ou retas).
    pub bar_shape: BarShape,

    // ---- notch (Mac)
    /// Abre o card ao passar o mouse no notch (desligado: só com clique).
    pub notch_hover: bool,
    /// Fundo do notch aberto.
    pub notch_bg: NotchBg,
    /// À direita do notch fechado: barras e/ou o ícone do app de música.
    pub notch_wing: NotchWing,
    /// Atalhos dos apps de música no card aberto: todos, só um ou nenhum.
    pub notch_launchers: NotchLaunchers,
    /// Ícone do Taskbeat na barra de menus (o menu também abre com o botão
    /// direito na ilha).
    pub menu_bar_icon: bool,

    /// O padrão "abrir ao iniciar a sessão" (ligado) já foi aplicado uma vez.
    /// Depois disso vale só a escolha do usuário.
    pub login_default_applied: bool,
    /// O tutorial da primeira abertura já passou (quem já tinha config não o vê).
    pub onboarding_done: bool,

    // ---- geral
    pub hide_on_fullscreen: bool,
    pub language: Language,

    // ---- atualizações (releases do GitHub)
    /// Procura versão nova ao abrir e uma vez por dia.
    pub update_check: bool,
    /// Instala a versão nova sozinho e reinicia (desligado: pergunta antes).
    pub update_auto: bool,
    /// Também oferece as versões de teste (pre-release).
    pub update_beta: bool,

    /// Versão do esquema (para migrar configs antigas para os novos padrões).
    /// Ausente no arquivo = 0 (config antiga).
    #[serde(default)]
    pub version: u32,

    /// Apps ouvidos (tabela `[sources]`: as tabelas ficam no fim, depois dos valores simples).
    pub sources: SourceFilter,

    /// Sobreposição de letra (tabela `[lyrics]`).
    pub lyrics: crate::lyrics::config::LyricsConfig,

    /// O arquivo existe, mas não deu para ler: estes são os padrões, só na
    /// memória, e **nada é gravado** por cima dele até a próxima carga.
    #[serde(skip)]
    pub unread: bool,
}

const CONFIG_VERSION: u32 = 6;

/// Padrões. No Windows: a configuração que o usuário deixou "certinha"
/// (2026-11-24 e 2026-11-25), sem o que é só da máquina dele (posição do
/// arrasto, a lista de atalhos escolhida, marcas internas). No Mac ficam os de
/// antes (decisão dele: "Mac keeps old ones"); ver `with_mac_defaults`.
impl Default for Config {
    fn default() -> Self {
        let c = Self::windows_defaults();
        // No Linux o widget é a mesma ilha do Mac: os padrões dela.
        if cfg!(any(target_os = "macos", target_os = "linux")) { c.with_mac_defaults() } else { c }
    }
}

impl Config {
    /// Os padrões do Mac: os de antes da config do usuário virar o padrão do
    /// Windows (f0746a0) em tudo que muda o Mac; o resto é igual.
    pub fn with_mac_defaults(self) -> Self {
        Self {
            playing_indicator: true,
            taskbar_shuffle_repeat: false,
            text_size: Size3::Normal,
            widget_tint: WidgetTint::Album,
            accent_source: AccentSource::Windows,
            show_visualizer: true,
            style: Style::Bars,
            bars: 6,
            show_source: false,
            // O Mac e o Linux ficam com o desenho de antes das opções de visual.
            corners: Corners::Medium,
            look: Look::Palco,
            ..self
        }
    }

    fn windows_defaults() -> Self {
        Self {
            show_media: true,
            always_show_widget: true,
            // Só a instalação nova (e o "Restaurar padrões"): quem já tem config fica
            // com o que escolheu (`Config::keep_choices`).
            idle_widget: IdleWidget::Compact,
            idle_after_min: 5,
            art_click: ArtClick::OpenPlayer,
            taskbar_controls: true,
            cover_shape: Shape::Rounded,
            show_artist: true,
            marquee: false,
            playing_indicator: false,
            taskbar_progress: false,
            widget_pill: true,
            widget_shape: WidgetShape::Rounded,
            widget_divider: false,
            taskbar_shuffle_repeat: true,
            taskbar_play: TaskbarPlay::Filled,
            widget_controls: ControlColor::White,
            widget_controls_rgb: "#5EB1FF".into(),
            widget_sides: SideColor::SameAsMiddle,
            widget_sides_alpha: 100,
            second_line: SecondLine::Artist,
            text_size: Size3::Small,
            cover_size: Size3::Normal,
            widget_tint: WidgetTint::Artwork,
            widget_opacity: 6,
            widget_intensity: 80,
            widget_glow: true,
            widget_border: true,
            widget_drag: true,
            icon_style: IconStyle::Filled,
            track_anim: true,
            icon_anim: true,
            title_width: 120,
            anchor: Anchor::BeforeTray,
            offset: 0,

            card_style: CardStyle::Artwork,
            card_layout: CardLayout::Horizontal,
            theme: ThemeMode::Dark,
            accent_source: AccentSource::Album,
            // 2026-11-26: cantos "Menos" e a identidade "Ilha" no Windows.
            corners: Corners::Small,
            look: Look::Ilha,
            play_shape: Shape::Rounded,
            card_controls: ControlColor::White,
            card_controls_rgb: "#5EB1FF".into(),
            card_sides: SideColor::SameAsMiddle,
            card_sides_alpha: 100,
            card_seek: true,
            show_source: true,
            source_name: false,
            show_volume: true,
            card_mixer: true,
            card_shuffle_repeat: ShuffleRepeat::Always,
            card_autoclose: 6,
            card_launchers: true,
            launcher_place: LauncherPlace::Taskbar,
            launcher_order: Vec::new(),
            launcher_hidden: Vec::new(),
            card_viz: true,
            // Opções de design de 2026-11-25: o padrão é o visual de antes delas.
            accent_rgb: "#5EB1FF".into(),
            card_shadow: CardShadow::Strong,
            card_grain: true,
            glass_blur: 50,
            glass_tint: 70,
            artwork_dim: 100,
            card_anim: CardAnim::Slide,
            anim_speed: AnimSpeed::Normal,
            motion: Motion::Full,
            cover_viz: CoverViz::Bars,

            next_track_popup: true,
            popup_secs: 5,

            caps_lock_osd: true,
            num_lock_osd: true,
            osd_position: OsdPosition::Bottom,
            osd_offset_x: 0,
            osd_offset_y: 0,
            osd_shape: OsdShape::Rounded,
            osd_size: OsdSize::Compact,
            osd_theme: ThemeMode::Auto,
            osd_duration: 18,
            osd_show_off: true,
            osd_switch: true,
            osd_material: OsdMaterial::Acrylic,
            osd_opacity: 96,
            osd_blur: 20,
            osd_icon: OsdIcon::Lock,
            osd_anim: OsdAnim::Zoom,

            show_visualizer: false,
            style: Style::Mirror,
            palette: Palette::Album,
            width: 52,
            bars: 32,
            sensitivity_db: 0.0,
            only_when_media: false,
            viz_player_only: true,
            show_peaks: true,
            bar_shape: BarShape::Rounded,

            notch_hover: true,
            notch_bg: NotchBg::Album,
            notch_wing: NotchWing::BarsAndApp,
            notch_launchers: NotchLaunchers::All,
            menu_bar_icon: true,
            login_default_applied: false,
            onboarding_done: false,

            hide_on_fullscreen: true,
            language: Language::Auto,
            update_check: true,
            update_auto: false,
            update_beta: false,
            version: CONFIG_VERSION,
            sources: SourceFilter::default(),
            lyrics: Default::default(),
            unread: false,
        }
    }
}

#[cfg(test)]
thread_local! {
    /// O `config.toml` dos testes desta thread (ver `Config::path`).
    static TEST_PATH: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

impl Config {
    /// Onde fica o `config.toml`. Nos testes **nunca** é o da pessoa: só o que o
    /// teste pôs em `TEST_PATH` (sem ele, nada é gravado).
    pub fn path() -> Option<PathBuf> {
        #[cfg(test)]
        return TEST_PATH.with(|p| p.borrow().clone());
        #[cfg(not(test))]
        Self::system_path()
    }

    #[cfg(all(windows, not(test)))]
    fn system_path() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(base).join("Taskbeat").join("config.toml"))
    }

    #[cfg(all(target_os = "macos", not(test)))]
    fn system_path() -> Option<PathBuf> {
        let home = std::env::var_os("HOME")?;
        Some(PathBuf::from(home).join("Library").join("Application Support").join("Taskbeat").join("config.toml"))
    }

    /// Linux: `$XDG_CONFIG_HOME/taskbeat/config.toml` (normalmente `~/.config`).
    #[cfg(all(target_os = "linux", not(test)))]
    fn system_path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("taskbeat").join("config.toml"))
    }

    /// Pasta do nome antigo do app (lida uma vez para migrar as preferências).
    #[cfg(windows)]
    fn legacy_path() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(base).join("TaskbarVisualizer").join("config.toml"))
    }

    #[cfg(not(windows))]
    fn legacy_path() -> Option<PathBuf> {
        None
    }

    /// Já existe configuração salva (desta versão ou do nome antigo do app)?
    pub fn exists() -> bool {
        Self::path().is_some_and(|p| p.exists()) || Self::legacy_path().is_some_and(|p| p.exists())
    }

    /// Abrir ao iniciar a sessão vem **ligado** por padrão. Aplicado uma vez:
    /// na primeira execução (sem configuração salva) ou, com `always`, também
    /// para quem já usava (o Mac, que ainda não tinha esse padrão). Quem
    /// desligar depois continua com a escolha. Devolve `true` quando a
    /// configuração mudou (quem chama grava).
    pub fn apply_login_default(&mut self, first_run: bool, always: bool, enabled: impl FnOnce() -> bool, enable: impl FnOnce()) -> bool {
        if self.login_default_applied {
            return false;
        }
        self.login_default_applied = true;
        if (first_run || always) && !enabled() {
            enable();
        }
        true
    }

    /// Os padrões para o "Restaurar padrões", com o que não é preferência: a
    /// `version` do arquivo (a de uma versão mais nova não é rebaixada) e as marcas
    /// de que o "abrir ao iniciar a sessão" e o tutorial já passaram. (Um arquivo que
    /// não deu para ler continua sem gravação.)
    #[cfg(any(windows, target_os = "macos", test))]
    fn reset_keeping(&self) -> Self {
        Self {
            version: self.version,
            login_default_applied: self.login_default_applied,
            onboarding_done: self.onboarding_done,
            unread: self.unread,
            ..Self::default()
        }
    }

    /// O botão "Restaurar padrões" das configurações, no Windows e no Mac: os padrões
    /// com o que `reset_keeping` guarda. O Mac guarda também a língua escolhida; no
    /// Windows ela volta ao automático. Os dois botões passam por aqui para o teste
    /// pegar o caminho deles.
    #[cfg(any(windows, target_os = "macos", test))]
    pub fn restore_defaults(&mut self) {
        let language = self.language;
        *self = self.reset_keeping();
        if cfg!(target_os = "macos") {
            self.language = language;
        }
    }

    /// O widget (ou a ilha) aparece sem nada tocando? (`Compact` ainda é `Full`.)
    pub fn idle_visible(&self) -> bool {
        self.idle_widget != IdleWidget::Hidden
    }

    /// Muda o que o widget faz sem música, com o espelho junto.
    pub fn set_idle(&mut self, w: IdleWidget) {
        self.idle_widget = w;
        self.always_show_widget = self.idle_visible();
    }

    /// O interruptor "Sempre visível" das telas: desligar esconde; ligar mostra
    /// inteiro, sem mexer em quem já escolheu o compacto.
    #[cfg(any(windows, target_os = "macos", test))]
    pub fn set_idle_visible(&mut self, on: bool) {
        match (on, self.idle_visible()) {
            (false, _) => self.set_idle(IdleWidget::Hidden),
            (true, false) => self.set_idle(IdleWidget::Full),
            (true, true) => {}
        }
    }

    /// Quem já tinha um arquivo mantém o que ele diz: as chaves da v6 que faltam
    /// vêm das de antes, e não dos padrões da instalação nova. Vale pela
    /// **ausência** da chave, e não pela `version`: a 1.4.x regrava a v6 sem elas.
    fn keep_choices(&mut self, table: Option<&toml::Table>) {
        let has = |k: &str| table.is_some_and(|t| t.contains_key(k));
        if !has("idle_widget") {
            self.set_idle(if self.always_show_widget { IdleWidget::Full } else { IdleWidget::Hidden });
        }
        if !has("onboarding_done") {
            self.onboarding_done = true;
        }
    }

    pub fn load() -> Self {
        let Some(path) = Self::path() else { return Self::default() };
        Self::load_from(&path, Self::legacy_path().as_deref()).0
    }

    /// Carga **tolerante**: um arquivo que não abre inteiro (erro de digitação,
    /// ou um valor que só uma versão mais nova conhece, como quem volta da 2.0)
    /// não vira os padrões calado. O arquivo lido é copiado para
    /// `config.toml.bad`, e ficam as chaves que ainda servem, uma a uma.
    ///
    /// Depois disso **não grava**: a próxima gravação é a da próxima mudança
    /// feita pela pessoa. E a `version` nunca é rebaixada: um arquivo de uma
    /// versão mais nova continua com o número dela.
    fn load_from(path: &Path, legacy: Option<&Path>) -> (Self, LoadReport) {
        let mut rep = LoadReport::default();
        // Só "não existe" passa para o nome antigo do app, e só os dois não
        // existirem é uma instalação nova.
        let missing = |e: &std::io::Error| e.kind() == std::io::ErrorKind::NotFound;
        let read = match (std::fs::read(path), legacy) {
            (Err(e), Some(l)) if missing(&e) => (std::fs::read(l), l),
            (r, _) => (r, path),
        };
        let mut cfg = match read {
            // Nada salvo ainda: os padrões (gravados logo abaixo).
            (Err(e), _) if missing(&e) => Config::default(),
            // Existe, mas não deu para ler (travado, sem permissão): os padrões só
            // na memória. Gravar agora, ou na próxima mudança, apagaria o que há
            // nele, e o "abrir ao iniciar a sessão" não é mais com ela.
            (Err(e), from) => {
                crate::files::warn(&format!("config: {} não foi lida ({e}); usando os padrões sem gravar", from.display()));
                rep.unread = true;
                let mut c = Config { login_default_applied: true, unread: true, ..Config::default() };
                c.keep_choices(None);
                c
            }
            (Ok(bytes), from) => {
                let text = std::str::from_utf8(&bytes).ok();
                match text.map(toml::from_str::<Config>) {
                    Some(Ok(mut c)) => {
                        c.keep_choices(text.and_then(|t| t.parse().ok()).as_ref());
                        c
                    }
                    other => {
                        rep.tolerant = true;
                        let why = match other {
                            Some(Err(e)) => e.to_string(),
                            _ => "não é UTF-8".to_string(),
                        };
                        crate::files::warn(&format!("config: {} não abriu inteira: {why}", from.display()));
                        rep.bad = keep_bad(from, path);
                        let (mut c, valid) = match text.and_then(|t| t.parse::<toml::Table>().ok()) {
                            Some(table) => {
                                let valid = tolerant(table, &mut rep.dropped);
                                (toml::Value::Table(valid.clone()).try_into().unwrap_or_default(), valid)
                            }
                            None => {
                                crate::files::warn("config: erro de sintaxe; usando os padrões até a próxima mudança");
                                (Config::default(), toml::Table::new())
                            }
                        };
                        // Só com as chaves que serviram (uma que caiu conta como ausente).
                        c.keep_choices(Some(&valid));
                        // Quem já tinha um arquivo já passou pelo padrão do "abrir ao
                        // iniciar a sessão". Sem isto, o `apply_login_default` de quem
                        // chama veria `false`, gravaria os padrões por cima na mesma
                        // abertura e, no Mac, religaria o item de login.
                        c.login_default_applied = true;
                        // A versão do arquivo vale mesmo quando ele não abre: nunca
                        // rebaixar (um arquivo da 2.0 com erro continua 6).
                        if let Some(v) = text.and_then(version_in) {
                            c.version = c.version.max(v);
                        }
                        c
                    }
                }
            }
        };
        if !rep.dropped.is_empty() {
            crate::files::warn(&format!("config: chaves que caíram para o padrão: {}", rep.dropped.join(", ")));
        }
        // Só migra para a frente: `version` maior que a nossa fica como está.
        let migrate = cfg.version < CONFIG_VERSION;
        if migrate {
            if cfg.version < 2 {
                // v2: widget compacto; barras dinâmicas desligadas e pequenas.
                cfg.show_visualizer = false;
                cfg.width = 44;
                cfg.bars = 10;
                cfg.show_peaks = false;
            }
            // v3: botões só no card por padrão; novo visual.
            if cfg.version < 3 {
                cfg.taskbar_controls = false;
                cfg.title_width = cfg.title_width.clamp(120, 200);
            }
            // v4: opções novas do aviso de teclas e da origem vêm dos padrões (serde).
            if cfg.version < 5 {
                // v5: aviso embaixo, no meio, com os cantos do card.
                cfg.osd_position = OsdPosition::Bottom;
                cfg.osd_shape = OsdShape::Rounded;
            }
            // v6: `idle_widget` e `onboarding_done` vêm pela ausência da chave
            // (`keep_choices`); o resto, dos padrões (serde).
            cfg.version = CONFIG_VERSION;
        }
        // Antes de gravar: a migração não grava valor fora da faixa (B5).
        cfg.sanitize();
        if (migrate || !path.exists()) && !rep.tolerant && !rep.unread {
            cfg.save_to(path);
            rep.saved = true;
        }
        (cfg, rep)
    }

    pub fn save(&self) {
        let Some(path) = Self::path() else { return };
        self.save_to(&path);
    }

    /// Grava num `.tmp` ao lado e troca com `rename`: uma gravação
    /// interrompida não deixa o `config.toml` pela metade.
    fn save_to(&self, path: &Path) {
        if self.unread {
            crate::files::warn("config: a mudança vale só até fechar (o arquivo não foi lido e não é gravado por cima)");
            return;
        }
        match toml::to_string_pretty(self) {
            Ok(text) => {
                if let Err(e) = crate::files::write_atomic(path, text.as_bytes()) {
                    crate::files::warn(&format!("config: não gravou {} ({e}); o arquivo anterior continua", path.display()));
                }
            }
            Err(e) => crate::files::warn(&format!("config: não serializou ({e})")),
        }
    }

    pub(crate) fn sanitize(&mut self) {
        // NaN e infinito passam pelo `clamp` (B6): voltam para o padrão.
        if !self.sensitivity_db.is_finite() {
            self.sensitivity_db = 0.0;
        }
        for c in [&mut self.widget_controls_rgb, &mut self.card_controls_rgb, &mut self.accent_rgb] {
            if parse_hex(c).is_none() {
                *c = "#5EB1FF".into();
            }
        }
        self.width = self.width.clamp(20, 600);
        self.bars = self.bars.clamp(4, 128);
        self.sensitivity_db = self.sensitivity_db.clamp(-24.0, 24.0);
        self.offset = self.offset.clamp(-4000, 4000);
        self.title_width = self.title_width.clamp(60, 400);
        self.card_autoclose = self.card_autoclose.clamp(2, 60);
        self.popup_secs = self.popup_secs.clamp(2, 20);
        self.osd_duration = self.osd_duration.clamp(8, 50);
        self.osd_offset_x = self.osd_offset_x.clamp(-2000, 2000);
        self.osd_offset_y = self.osd_offset_y.clamp(-1200, 1200);
        self.osd_opacity = self.osd_opacity.clamp(20, 100);
        self.osd_blur = self.osd_blur.clamp(0, 100);
        self.widget_opacity = self.widget_opacity.clamp(0, 100);
        self.widget_intensity = self.widget_intensity.clamp(10, 100);
        self.widget_sides_alpha = self.widget_sides_alpha.clamp(20, 100);
        self.card_sides_alpha = self.card_sides_alpha.clamp(20, 100);
        self.glass_blur = self.glass_blur.clamp(0, 100);
        self.glass_tint = self.glass_tint.clamp(20, 100);
        self.artwork_dim = self.artwork_dim.clamp(50, 150);
        self.idle_after_min = self.idle_after_min.clamp(0, 240);
        self.always_show_widget = self.idle_visible();
        self.sources.sanitize();
        self.lyrics.sanitize();
    }
}

/// O que a carga fez (para os testes e o registro).
#[derive(Debug, Default)]
struct LoadReport {
    /// O arquivo não abriu inteiro e passou pela carga tolerante.
    tolerant: bool,
    /// Chaves que caíram para o padrão (`lyrics.free_x` para as de tabela).
    dropped: Vec<String>,
    /// Onde ficou a cópia do arquivo que não abriu.
    bad: Option<PathBuf>,
    /// O arquivo existe e não deu para ler.
    unread: bool,
    /// Gravou o arquivo (primeira execução ou migração).
    saved: bool,
}

/// Quantas cópias `.bad` guardar além da primeira: `config.toml.bad`,
/// `.bad.1` … `.bad.5`.
const MAX_BAD: usize = 5;

/// Copia o arquivo que não abriu (`from`, que pode ser o do nome antigo do
/// app) para junto de `path`, sem sobrescrever uma cópia que já existe.
fn keep_bad(from: &Path, path: &Path) -> Option<PathBuf> {
    let base = path.file_name()?.to_string_lossy().into_owned();
    let dir = path.parent()?;
    let _ = std::fs::create_dir_all(dir);
    let slot = (0..=MAX_BAD).map(|i| dir.join(if i == 0 { format!("{base}.bad") } else { format!("{base}.bad.{i}") })).find(|p| !p.exists());
    let Some(dst) = slot else {
        crate::files::warn(&format!("config: já há {} cópias .bad; esta não foi guardada", MAX_BAD + 1));
        return None;
    };
    match std::fs::copy(from, &dst) {
        Ok(_) => {
            crate::files::warn(&format!("config: cópia do arquivo em {}", dst.display()));
            Some(dst)
        }
        Err(e) => {
            crate::files::warn(&format!("config: não copiou para {} ({e})", dst.display()));
            None
        }
    }
}

/// O `version = N` do topo de um texto que talvez nem seja TOML válido (antes
/// da primeira tabela).
fn version_in(text: &str) -> Option<u32> {
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            break;
        }
        let Some(r) = l.strip_prefix("version") else { continue };
        let Some(r) = r.trim_start().strip_prefix('=') else { continue };
        let digits: String = r.trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(v) = digits.parse() {
            return Some(v);
        }
    }
    None
}

/// `valid` com `k = v` ainda vira um `Config`?
fn accepts(valid: &toml::Table, k: &str, v: &toml::Value) -> bool {
    let mut t = valid.clone();
    t.insert(k.to_string(), v.clone());
    toml::Value::Table(t).try_into::<Config>().is_ok()
}

/// As chaves de `table` que, uma a uma, ainda servem a um `Config`. Uma
/// tabela que não serve inteira (como `[lyrics]`) fica com as chaves dela que
/// servem. O `try_into` consome o valor, daí os `clone()` por tentativa; a
/// ordem da `Table` é alfabética, o que só muda a ordem do registro.
fn tolerant(table: toml::Table, dropped: &mut Vec<String>) -> toml::Table {
    let mut valid = toml::Table::new();
    for (k, v) in table {
        if accepts(&valid, &k, &v) {
            valid.insert(k, v);
            continue;
        }
        let toml::Value::Table(sub) = v else {
            dropped.push(k);
            continue;
        };
        let mut part = toml::Table::new();
        for (sk, sv) in sub {
            let mut trial = part.clone();
            trial.insert(sk.clone(), sv);
            let trial = toml::Value::Table(trial);
            if accepts(&valid, &k, &trial) {
                if let toml::Value::Table(t) = trial {
                    part = t;
                }
            } else {
                dropped.push(format!("{k}.{sk}"));
            }
        }
        let part = toml::Value::Table(part);
        if accepts(&valid, &k, &part) {
            valid.insert(k, part);
        } else {
            dropped.push(k);
        }
    }
    valid
}

#[cfg(test)]
mod tests {
    use super::{Config, IdleWidget, Language, SourceFilter, SourceMode};
    use std::cell::Cell;

    /// Uma config fora da faixa, vinda de quem chama, nunca chega ao disco: nem
    /// pelo `update_config`, nem pelo `save_config` (fim do arrasto), e a da
    /// memória fica igual à gravada.
    #[test]
    fn gravar_passa_pelo_sanitize() {
        let (dir, p) = sandbox("gravar", None);
        super::TEST_PATH.with(|t| *t.borrow_mut() = Some(p.clone()));
        let shared = crate::shared::Shared::new(Config::default());
        let saved = || toml::from_str::<Config>(&std::fs::read_to_string(&p).unwrap()).unwrap();
        shared.update_config(|c| {
            c.width = 9999;
            c.sensitivity_db = f32::NAN;
            c.accent_rgb = "roxo".into();
        });
        assert_eq!((saved().width, saved().sensitivity_db, saved().accent_rgb.as_str()), (600, 0.0, "#5EB1FF"));
        assert_eq!(shared.config(), saved());
        shared.preview_config(|c| c.offset = 99_999);
        shared.save_config();
        assert_eq!(saved().offset, 4000);
        assert_eq!(shared.config(), saved());
        super::TEST_PATH.with(|t| *t.borrow_mut() = None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// "Restaurar padrões" não rebaixa a `version` de um arquivo mais novo.
    #[test]
    fn restaurar_padroes_mantem_a_version() {
        // Uma versão mais nova que esta, qualquer que seja a desta.
        let newer = super::CONFIG_VERSION + 1;
        let c = Config { version: newer, login_default_applied: true, width: 300, ..Config::default() };
        let r = c.reset_keeping();
        assert_eq!((r.version, r.login_default_applied, r.width), (newer, true, Config::default().width));
        assert_eq!(r, Config { version: newer, login_default_applied: true, ..Config::default() });
        // As marcas ficam como estão, ligadas ou não.
        let c = Config { onboarding_done: true, idle_widget: IdleWidget::Hidden, ..Config::default() };
        let r = c.reset_keeping();
        assert_eq!((r.onboarding_done, r.login_default_applied, r.idle_widget), (true, false, IdleWidget::Compact));
    }

    /// O caminho dos botões "Restaurar padrões" (Windows e Mac): antes eles faziam
    /// `Config { login_default_applied: true, ..Config::default() }`, que rebaixava a
    /// `version` e religava o tutorial.
    #[test]
    fn botao_restaurar_mantem_a_version() {
        let newer = super::CONFIG_VERSION + 1;
        let mut c = Config { version: newer, onboarding_done: true, width: 300, language: Language::Es, ..Config::default() };
        c.restore_defaults();
        let language = if cfg!(target_os = "macos") { Language::Es } else { Language::Auto };
        assert_eq!(c, Config { version: newer, onboarding_done: true, language, ..Config::default() });
        // Sem a marca do "abrir ao iniciar", ela não aparece ligada.
        assert!(!c.login_default_applied);
    }

    /// Um arquivo que existe mas não deu para ler (travado por outro programa, sem
    /// permissão) não é instalação nova: os padrões valem só na memória, e nada é
    /// gravado por cima, nem depois de o arquivo destravar.
    #[test]
    fn arquivo_que_nao_deu_para_ler_nao_e_gravado_por_cima() {
        let text = "width = 77
login_default_applied = false
version = 5
";
        let (dir, p) = sandbox("travado", Some(text));
        // Impede a leitura e devolve o que a libera.
        #[cfg(windows)]
        let lock = {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new().write(true).share_mode(0).open(&p).unwrap()
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o000)).unwrap();
            if std::fs::read(&p).is_ok() {
                return; // root lê tudo: não dá para simular
            }
        }
        let (mut c, rep) = Config::load_from(&p, None);
        assert!(rep.unread && !rep.saved && !rep.tolerant);
        // Quem chama não grava pelo "abrir ao iniciar" nem religa no Mac.
        assert!(!c.apply_login_default(false, true, || false, || panic!("religou")));
        #[cfg(windows)]
        drop(lock);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        c.width = 200;
        c.save_to(&p);
        c.reset_keeping().save_to(&p);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), text);
        // Na próxima abertura, a config da pessoa.
        assert_eq!(Config::load_from(&p, None).0.width, 77);
        let _ = std::fs::remove_dir_all(&dir);
        // O do nome antigo do app, ilegível (aqui, uma pasta): o mesmo.
        let (dir, p) = sandbox("legado-ilegivel", None);
        let antigo = dir.join("antigo.toml");
        std::fs::create_dir_all(&antigo).unwrap();
        let (c, rep) = Config::load_from(&p, Some(&antigo));
        c.save_to(&p);
        assert!(!rep.saved && !p.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn run(cfg: &mut Config, first_run: bool, always: bool, on: bool) -> (bool, bool) {
        let enabled = Cell::new(false);
        let changed = cfg.apply_login_default(first_run, always, || on, || enabled.set(true));
        (changed, enabled.get())
    }

    /// Config gravada antes das opções novas carrega (com os padrões delas) e
    /// as novas vão e voltam do arquivo.
    #[test]
    fn config_antiga_carrega_e_opcoes_novas_sao_gravadas() {
        use super::{IconStyle, LauncherPlace, WidgetTint};
        let old = "show_media = true\nwidget_tint = \"album\"\nwidget_opacity = 6\nversion = 5\n";
        let c: Config = toml::from_str(old).unwrap();
        // Atalhos: por padrão na barra (o lugar que o usuário escolheu).
        assert_eq!((c.widget_opacity, c.widget_intensity, c.icon_style, c.launcher_place), (6, 80, IconStyle::Filled, LauncherPlace::Taskbar));
        assert!(c.launcher_order.is_empty() && c.card_viz && c.widget_drag);
        let c2 = Config {
            launcher_order: vec!["Brave._crx_x".into(), "Spotify.exe".into()],
            launcher_hidden: vec!["VideoLAN.VLC".into()],
            widget_tint: WidgetTint::Gradient,
            launcher_place: LauncherPlace::Both,
            ..Config::default()
        };
        let text = toml::to_string_pretty(&c2).unwrap();
        assert_eq!(toml::from_str::<Config>(&text).unwrap(), c2);
    }

    /// As opções de design de 2026-11-25 vêm com o visual de antes delas,
    /// também para quem já tinha config (nada muda sem o usuário escolher).
    #[test]
    fn opcoes_de_design_vem_com_o_visual_de_antes() {
        use super::{BarShape, CardShadow};
        let c: Config = toml::from_str("card_style = \"glass\"\nversion = 5\n").unwrap();
        assert_eq!(
            (c.card_shadow, c.card_grain, c.glass_blur, c.glass_tint, c.artwork_dim, c.bar_shape),
            (CardShadow::Strong, true, 50, 70, 100, BarShape::Rounded)
        );
        assert_eq!(c.accent_rgb, "#5EB1FF");
        // 50% de desfoque = os 30 px de sempre.
        assert_eq!(crate::ui::glass_blur_px(&c, 1.0), 30.0);
        let mut c = Config { glass_blur: 500, glass_tint: 1, artwork_dim: 999, accent_rgb: "zz".into(), ..c };
        c.sanitize();
        assert_eq!((c.glass_blur, c.glass_tint, c.artwork_dim, c.accent_rgb.as_str()), (100, 20, 150, "#5EB1FF"));
    }

    /// Os controles vêm brancos (também para quem já tinha config). Cores em
    /// hex vão e voltam.
    #[test]
    fn cor_dos_controles() {
        use super::{ControlColor, hex_of, parse_hex, rgb_of};
        let c: Config = toml::from_str("widget_tint = \"artwork\"\nversion = 5\n").unwrap();
        assert_eq!((c.widget_controls, c.card_controls), (ControlColor::White, ControlColor::White));
        assert_eq!(parse_hex("#fff"), Some([1.0; 3]));
        assert_eq!(parse_hex("12"), None);
        assert_eq!(rgb_of("#5EB1FF"), 0x5EB1FF);
        assert_eq!(hex_of(0x5eb1ff), "#5EB1FF");
    }

    /// Padrões de antes (f0746a0, `toml::to_string(&Config::default())`),
    /// com que o Mac continua (decisão do usuário: "Mac keeps old ones").
    const DEFAULTS_F0746A0: &str = r#"
show_media = true
always_show_widget = true
taskbar_controls = true
cover_shape = "rounded"
show_artist = true
marquee = false
playing_indicator = true
taskbar_progress = false
widget_pill = true
widget_shape = "rounded"
widget_divider = false
taskbar_shuffle_repeat = false
taskbar_play = "filled"
second_line = "artist"
text_size = "normal"
cover_size = "normal"
widget_tint = "album"
widget_opacity = 6
widget_border = true
track_anim = true
icon_anim = true
title_width = 120
anchor = "before_tray"
offset = 0
card_style = "artwork"
card_layout = "horizontal"
theme = "dark"
accent_source = "windows"
corners = "medium"
play_shape = "rounded"
card_seek = true
show_source = false
show_volume = true
card_shuffle_repeat = "always"
card_autoclose = 6
card_launchers = true
next_track_popup = true
popup_secs = 5
caps_lock_osd = true
num_lock_osd = true
osd_position = "bottom"
osd_offset_x = 0
osd_offset_y = 0
osd_shape = "rounded"
osd_size = "compact"
osd_theme = "auto"
osd_duration = 18
osd_show_off = true
osd_switch = true
osd_material = "acrylic"
osd_opacity = 96
osd_blur = 20
osd_icon = "lock"
osd_anim = "zoom"
show_visualizer = true
style = "bars"
palette = "album"
width = 52
bars = 6
sensitivity_db = 0.0
only_when_media = false
viz_player_only = true
show_peaks = true
notch_hover = true
notch_bg = "album"
menu_bar_icon = true
login_default_applied = false
hide_on_fullscreen = true
language = "auto"
version = 5
"#;

    /// No Mac os padrões são os de f0746a0 em todo campo que já existia; no
    /// Windows só mudam os oito que vieram da config do usuário e o selo do
    /// app na capa (ligado desde 2026-11-26, a pedido dele).
    #[test]
    fn padroes_do_mac_sao_os_de_antes() {
        let mut old: toml::Table = toml::from_str(DEFAULTS_F0746A0).unwrap();
        // A versão do esquema não é preferência.
        old.remove("version");
        let table = |c: &Config| -> toml::Table { toml::from_str(&toml::to_string(c).unwrap()).unwrap() };
        let mac = table(&Config::windows_defaults().with_mac_defaults());
        for (k, v) in &old {
            assert_eq!(mac.get(k), Some(v), "padrão do Mac diferente do de antes em `{k}`");
        }
        let win = table(&Config::windows_defaults());
        let mut changed: Vec<&str> = old.iter().filter(|(k, v)| win.get(*k) != Some(*v)).map(|(k, _)| k.as_str()).collect();
        changed.sort();
        assert_eq!(
            changed,
            [
                "accent_source",
                "bars",
                "corners",
                "playing_indicator",
                "show_source",
                "show_visualizer",
                "style",
                "taskbar_shuffle_repeat",
                "text_size",
                "widget_tint"
            ]
        );
        let here = if cfg!(any(target_os = "macos", target_os = "linux")) { mac } else { win };
        assert_eq!(table(&Config::default()), here);
    }

    /// Botões laterais: na cor do botão do meio e tão fortes quanto ele (também
    /// para quem já tinha config); a intensidade fica entre 20 e 100%.
    #[test]
    fn botoes_laterais() {
        use super::SideColor;
        let mut c: Config = toml::from_str("widget_controls = \"white\"\ncard_sides_alpha = 5\nversion = 5\n").unwrap();
        assert_eq!((c.widget_sides, c.card_sides, c.widget_sides_alpha), (SideColor::SameAsMiddle, SideColor::SameAsMiddle, 100));
        c.sanitize();
        assert_eq!(c.card_sides_alpha, 20);
        let c: Config = toml::from_str("widget_sides = \"same_as_middle\"\ncard_sides = \"album\"\n").unwrap();
        assert_eq!((c.widget_sides, c.card_sides), (SideColor::SameAsMiddle, SideColor::Album));
    }

    #[test]
    fn iniciar_com_a_sessao_vem_ligado() {
        // Primeira execução: liga.
        assert_eq!(run(&mut Config::default(), true, false, false), (true, true));
        // Já estava ligado: só marca.
        assert_eq!(run(&mut Config::default(), true, false, true), (true, false));
        // Windows, quem já usava (pode ter desligado no instalador): respeita.
        assert_eq!(run(&mut Config::default(), false, false, false), (true, false));
        // Mac, quem já usava o beta: liga uma vez.
        assert_eq!(run(&mut Config::default(), false, true, false), (true, true));
        // Depois de aplicado, vale a escolha do usuário.
        let mut c = Config::default();
        run(&mut c, true, true, false);
        assert_eq!(run(&mut c, true, true, false), (false, false));
    }

    // ---------------------------------------------------------- carga tolerante

    /// Pasta temporária só deste teste, com um `config.toml` dentro.
    fn sandbox(name: &str, text: Option<&str>) -> (std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("taskbeat-cfg-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("config.toml");
        if let Some(t) = text {
            std::fs::write(&p, t).unwrap();
        }
        (dir, p)
    }

    #[test]
    fn variante_desconhecida_mantem_as_outras_chaves_e_nao_grava() {
        let text = "card_style = \"animated\"\nwidth = 77\nshow_peaks = true\nversion = 5\n";
        let (dir, p) = sandbox("variante", Some(text));
        let (c, rep) = Config::load_from(&p, None);
        assert!(rep.tolerant && !rep.saved);
        assert_eq!(rep.dropped, vec!["card_style".to_string()]);
        assert_eq!((c.width, c.show_peaks, c.version), (77, true, super::CONFIG_VERSION));
        assert_eq!(c.card_style, Config::default().card_style);
        // O arquivo fica como estava (sem `save()`), e a cópia vai para o `.bad`.
        assert_eq!(std::fs::read_to_string(&p).unwrap(), text);
        assert_eq!(std::fs::read_to_string(dir.join("config.toml.bad")).unwrap(), text);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tabela_com_uma_chave_ruim_fica_com_as_outras() {
        let text = "width = 90\nversion = 5\n[lyrics]\nfree_x = 0.25\nlayout = \"bogus\"\nzoom = 120\n";
        let (dir, p) = sandbox("tabela", Some(text));
        let (c, rep) = Config::load_from(&p, None);
        assert_eq!(rep.dropped, vec!["lyrics.layout".to_string()]);
        assert_eq!((c.width, c.lyrics.free_x, c.lyrics.zoom), (90, 0.25, 120));
        assert_eq!(c.lyrics.layout, Config::default().lyrics.layout);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn erro_de_sintaxe_usa_os_padroes_e_guarda_o_bad() {
        let text = "width = = 3\n[[[\n";
        let (dir, p) = sandbox("sintaxe", Some(text));
        let (c, rep) = Config::load_from(&p, None);
        assert!(rep.tolerant && !rep.saved);
        // Os padrões de quem já tinha arquivo: o "abrir ao iniciar" e o tutorial já
        // passaram, e o widget fica inteiro.
        assert_eq!(c, Config { login_default_applied: true, onboarding_done: true, idle_widget: IdleWidget::Full, ..Config::default() });
        assert_eq!(std::fs::read_to_string(&p).unwrap(), text);
        assert_eq!(rep.bad.as_deref(), Some(dir.join("config.toml.bad").as_path()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bad_que_ja_existe_nao_e_sobrescrito() {
        let (dir, p) = sandbox("bad", Some("width = \"x\"\n"));
        std::fs::write(dir.join("config.toml.bad"), "primeiro").unwrap();
        let (_, rep) = Config::load_from(&p, None);
        assert_eq!(std::fs::read_to_string(dir.join("config.toml.bad")).unwrap(), "primeiro");
        assert_eq!(rep.bad.as_deref(), Some(dir.join("config.toml.bad.1").as_path()));
        assert_eq!(std::fs::read_to_string(dir.join("config.toml.bad.1")).unwrap(), "width = \"x\"\n");
        // Com todas as vagas ocupadas, não copia (e não apaga nenhuma).
        for i in 2..=super::MAX_BAD {
            std::fs::write(dir.join(format!("config.toml.bad.{i}")), "cheio").unwrap();
        }
        let (_, rep) = Config::load_from(&p, None);
        assert!(rep.bad.is_none());
        assert_eq!(std::fs::read_to_string(dir.join("config.toml.bad")).unwrap(), "primeiro");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nan_e_infinito_voltam_ao_padrao() {
        let (dir, p) = sandbox("nan", Some("sensitivity_db = nan\nversion = 5\n[lyrics]\nfree_x = inf\nfree_y = -nan\n"));
        let (c, rep) = Config::load_from(&p, None);
        assert!(!rep.tolerant);
        assert_eq!(c.sensitivity_db, 0.0);
        assert_eq!((c.lyrics.free_x, c.lyrics.free_y), (0.5, 0.5));
        let (dir2, p2) = sandbox("inf", Some("sensitivity_db = -inf\nversion = 5\n"));
        assert_eq!(Config::load_from(&p2, None).0.sensitivity_db, 0.0);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    /// Um arquivo de uma versão mais nova (`CONFIG_VERSION + 1`, com valores que esta
    /// não conhece): o número é mantido, na carga e na próxima gravação.
    #[test]
    fn version_maior_nunca_e_rebaixada() {
        let newer = super::CONFIG_VERSION + 1;
        let (dir, p) = sandbox("v-nova", Some(&format!("version = {newer}\nwidth = 50\ncard_style = \"animated\"\nchave_nova = true\n")));
        let (c, rep) = Config::load_from(&p, None);
        assert_eq!((c.version, c.width), (newer, 50));
        assert!(!rep.saved);
        c.save_to(&p);
        let (c, rep) = Config::load_from(&p, None);
        assert_eq!(c.version, newer);
        assert!(!rep.tolerant && !rep.saved);
        // Uma config mais nova válida também não é "migrada" nem regravada.
        let (dir2, p2) = sandbox("v-nova-ok", Some(&format!("version = {newer}\nwidth = 51\n")));
        let (c, rep) = Config::load_from(&p2, None);
        assert_eq!((c.version, c.width, rep.saved), (newer, 51, false));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    // ------------------------------------------------------------------ v6

    /// Os arquivos de `tests/config`, de antes da v6 (e a v6 que a 1.4.3 regravou
    /// sem as chaves novas): nada se perde, e quem já tinha config fica com o
    /// comportamento de antes, que só a instalação nova não tem.
    #[test]
    fn configs_antigas_migram_para_a_v6() {
        use IdleWidget::{Full, Hidden};
        let all = [
            ("v0", include_str!("../tests/config/v0.toml"), Full),
            ("v1", include_str!("../tests/config/v1.toml"), Full),
            ("v2", include_str!("../tests/config/v2.toml"), Full),
            ("v3", include_str!("../tests/config/v3.toml"), Hidden),
            ("v4", include_str!("../tests/config/v4.toml"), Full),
            ("v5-escondido", include_str!("../tests/config/v5-escondido.toml"), Hidden),
            ("v5-sempre", include_str!("../tests/config/v5-sempre.toml"), Full),
            ("v5-ausente", include_str!("../tests/config/v5-ausente.toml"), Full),
            ("v6-1.4.3", include_str!("../tests/config/v6-regravada-pela-1.4.3.toml"), Hidden),
        ];
        for (name, text, idle) in all {
            let (dir, p) = sandbox(&format!("fixture-{name}"), Some(text));
            let (c, rep) = Config::load_from(&p, None);
            assert!(!rep.tolerant && rep.dropped.is_empty(), "{name}: {rep:?}");
            // Só a v6 da 1.4.3 já tem o número: nada a migrar, nada a gravar.
            assert_eq!(rep.saved, name != "v6-1.4.3", "{name}");
            assert_eq!((c.version, c.idle_widget, c.always_show_widget), (6, idle, idle != Hidden), "{name}");
            assert!(c.onboarding_done, "{name}");
            assert_eq!((c.idle_after_min, &c.sources), (5, &SourceFilter::default()), "{name}");
            // O que o arquivo dizia e a migração não muda continua igual.
            let raw: toml::Table = toml::from_str(text).unwrap();
            let now: toml::Table = toml::from_str(&toml::to_string(&c).unwrap()).unwrap();
            let moved = ["version", "show_visualizer", "width", "bars", "show_peaks", "taskbar_controls", "title_width", "osd_position", "osd_shape"];
            for (k, v) in raw.iter().filter(|(k, _)| *k != "lyrics" && (name.starts_with("v5") || !moved.contains(&k.as_str()))) {
                assert!(k == "version" || now.get(k) == Some(v), "{name}: `{k}` mudou de {v:?} para {:?}", now.get(k));
            }
            // Gravada e relida: a mesma coisa, sem migrar de novo.
            c.save_to(&p);
            let (c2, rep) = Config::load_from(&p, None);
            assert!(!rep.saved && !rep.tolerant, "{name}");
            assert_eq!(c2, c, "{name}");
            let _ = std::fs::remove_dir_all(&dir);
        }
        let (dir, p) = sandbox("v5-lyrics", Some(include_str!("../tests/config/v5-escondido.toml")));
        let c = Config::load_from(&p, None).0;
        assert_eq!((c.lyrics.show, c.lyrics.free_x, c.lyrics.zoom, c.launcher_order.len()), (true, 0.25, 130, 2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A escolha vai e volta entre a 2.0 e a 1.4.x sem se perder.
    #[test]
    fn voltar_para_a_1_4_e_de_novo_para_a_2_0() {
        for idle in [IdleWidget::Full, IdleWidget::Compact, IdleWidget::Hidden] {
            let mut c = Config { onboarding_done: true, ..Config::default() };
            c.set_idle(idle);
            let (dir, p) = sandbox(&format!("volta-{idle:?}"), None);
            c.save_to(&p);
            // A 1.4.x lê o espelho.
            let mut t: toml::Table = toml::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
            assert_eq!(t["always_show_widget"].as_bool(), Some(idle != IdleWidget::Hidden));
            assert_eq!(t["version"].as_integer(), Some(6));
            // E regrava sem as chaves que não conhece.
            for k in ["idle_widget", "idle_after_min", "art_click", "motion", "cover_viz", "onboarding_done", "sources"] {
                assert!(t.remove(k).is_some(), "{k} não foi gravada");
            }
            std::fs::write(&p, toml::to_string(&t).unwrap()).unwrap();
            let (c, rep) = Config::load_from(&p, None);
            // O compacto volta inteiro (a 1.4.x não guarda a diferença); escondido, escondido.
            let want = if idle == IdleWidget::Hidden { IdleWidget::Hidden } else { IdleWidget::Full };
            assert_eq!((c.idle_widget, c.onboarding_done, c.version, rep.saved), (want, true, 6, false));
            let _ = std::fs::remove_dir_all(&dir);
        }
        // Com as duas chaves, vale a nova, e o espelho é refeito.
        let (dir, p) = sandbox("duas", Some("always_show_widget = true\nidle_widget = \"hidden\"\nversion = 6\n"));
        let (c, _) = Config::load_from(&p, None);
        assert_eq!((c.idle_widget, c.always_show_widget), (IdleWidget::Hidden, false));
        let _ = std::fs::remove_dir_all(&dir);
        // Um valor que esta versão não conhece conta como ausente.
        let newer = super::CONFIG_VERSION + 1;
        let (dir, p) = sandbox("idle-novo", Some(&format!("always_show_widget = false\nidle_widget = \"tiny\"\nversion = {newer}\n")));
        let (c, rep) = Config::load_from(&p, None);
        assert_eq!((c.idle_widget, c.always_show_widget, c.version), (IdleWidget::Hidden, false, newer));
        assert_eq!(rep.dropped, vec!["idle_widget".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Só a instalação nova ganha o widget compacto e o tutorial.
    #[test]
    fn instalacao_nova_e_so_sem_arquivo() {
        let (dir, p) = sandbox("nova", None);
        let (c, rep) = Config::load_from(&p, Some(&dir.join("antigo.toml")));
        assert!(rep.saved);
        assert_eq!((c.idle_widget, c.onboarding_done, c.always_show_widget), (IdleWidget::Compact, false, true));
        // Na segunda abertura o arquivo diz tudo.
        let (c2, rep) = Config::load_from(&p, None);
        assert_eq!((c2, rep.saved), (c, false));
        let _ = std::fs::remove_dir_all(&dir);
        // Um arquivo, mesmo vazio ou que não é texto, é de quem já usava.
        for (name, bytes) in [("vazio", &b""[..]), ("binario", &b"\xff\xfe\x00"[..]), ("sintaxe2", &b"a = = b"[..])] {
            let (dir, p) = sandbox(name, None);
            std::fs::write(&p, bytes).unwrap();
            let (c, _) = Config::load_from(&p, None);
            assert_eq!((c.idle_widget, c.onboarding_done), (IdleWidget::Full, true), "{name}");
            let _ = std::fs::remove_dir_all(&dir);
        }
        // E o do nome antigo do app também.
        let (dir, p) = sandbox("nova-legado", None);
        let antigo = dir.join("antigo.toml");
        std::fs::write(&antigo, "always_show_widget = false\n").unwrap();
        let (c, rep) = Config::load_from(&p, Some(&antigo));
        assert_eq!((c.idle_widget, c.onboarding_done, rep.saved), (IdleWidget::Hidden, true, true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// O interruptor das telas, e o compacto que por enquanto é o inteiro.
    #[test]
    fn interruptor_sempre_visivel() {
        let mut c = Config::default();
        assert!(c.idle_widget == IdleWidget::Compact && c.idle_visible());
        c.set_idle_visible(true);
        assert_eq!(c.idle_widget, IdleWidget::Compact);
        c.set_idle_visible(false);
        assert_eq!((c.idle_widget, c.always_show_widget, c.idle_visible()), (IdleWidget::Hidden, false, false));
        c.set_idle_visible(true);
        assert_eq!((c.idle_widget, c.always_show_widget), (IdleWidget::Full, true));
        // O espelho mexido à parte não vale: o `sanitize` o refaz.
        c.always_show_widget = false;
        c.sanitize();
        assert!(c.always_show_widget);
    }

    /// As chaves novas vão e voltam, com as tabelas depois dos valores simples.
    #[test]
    fn v6_vai_e_volta() {
        use super::{ArtClick, CoverViz, Motion};
        let mut c = Config {
            idle_after_min: 0,
            art_click: ArtClick::Nothing,
            motion: Motion::Reduced,
            cover_viz: CoverViz::Vinyl,
            onboarding_done: true,
            sources: SourceFilter { mode: SourceMode::Except, ids: vec!["chrome:music.youtube.com".into(), "Spotify.exe".into()] },
            ..Config::default()
        };
        c.set_idle(IdleWidget::Compact);
        let (dir, p) = sandbox("v6", None);
        c.save_to(&p);
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.find("\nversion = 6").unwrap() < text.find("\n[sources]").unwrap());
        let (c2, rep) = Config::load_from(&p, None);
        assert!(!rep.tolerant && !rep.saved);
        assert_eq!(c2, c);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A lista de apps: um item ruim não derruba os outros, e os limites valem.
    #[test]
    fn filtro_de_apps_tem_limites() {
        let text = "version = 6\n[sources]\nmode = \"only\"\nids = [\" Spotify.exe \", 7, \"a\\u0007b\", \"\", \"Spotify.exe\", [\"x\"], { a = 1 }, 1979-05-27, \"   \"]\n";
        let (dir, p) = sandbox("fontes", Some(text));
        let (c, rep) = Config::load_from(&p, None);
        assert!(!rep.tolerant, "{rep:?}");
        assert_eq!((c.sources.mode, c.sources.ids), (SourceMode::Only, vec!["Spotify.exe".to_string(), "ab".to_string()]));
        // Modo desconhecido e chave a mais: só o modo cai.
        let (dir2, p2) = sandbox("fontes2", Some("[sources]\nmode = \"novo\"\nids = [\"a\"]\noutra = 1\n"));
        let (c, rep) = Config::load_from(&p2, None);
        assert_eq!((c.sources.mode, c.sources.ids.len(), rep.dropped), (SourceMode::All, 1, vec!["sources.mode".to_string()]));
        // Só um pedaço da tabela: o resto vem dos padrões.
        let c: Config = toml::from_str("[sources]\nmode = \"except\"\n").unwrap();
        assert_eq!((c.sources.mode, c.sources.ids.len()), (SourceMode::Except, 0));
        // Longo demais cai inteiro (nunca fatiado), também com acento; 200 no máximo.
        let max = SourceFilter::MAX_ID_BYTES;
        let mut f = SourceFilter { mode: SourceMode::Only, ids: vec!["x".repeat(max), "x".repeat(max + 1), "é".repeat(max / 2), "é".repeat(max / 2 + 1)] };
        f.sanitize();
        assert_eq!(f.ids.iter().map(|s| s.len()).collect::<Vec<_>>(), [max, max]);
        f.ids = (0..500).map(|i| format!("app{i}")).collect();
        f.sanitize();
        assert_eq!((f.ids.len(), f.ids.last().map(String::as_str)), (SourceFilter::MAX_IDS, Some("app199")));
        let mut c = Config { idle_after_min: -5, ..Config::default() };
        c.sanitize();
        assert_eq!(c.idle_after_min, 0);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    /// A migração grava já com os valores na faixa (B5).
    #[test]
    fn migracao_grava_valores_sanitizados() {
        let (dir, p) = sandbox("migra", Some("version = 4\ntitle_width = 9999\nsensitivity_db = 99.0\n"));
        let (c, rep) = Config::load_from(&p, None);
        assert!(rep.saved);
        assert_eq!((c.version, c.title_width, c.sensitivity_db), (super::CONFIG_VERSION, 400, 24.0));
        let saved: Config = toml::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!((saved.title_width, saved.sensitivity_db), (400, 24.0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tmp_de_outra_execucao_e_ignorado() {
        let (dir, p) = sandbox("tmp", Some("width = 61\nversion = 5\n"));
        let velho = dir.join("config.toml.4242.tmp");
        std::fs::write(&velho, "width = = pela metade").unwrap();
        let (c, rep) = Config::load_from(&p, None);
        assert_eq!(c.width, 61);
        assert!(!rep.tolerant);
        let mut c = c;
        c.width = 62;
        c.save_to(&p);
        assert_eq!(Config::load_from(&p, None).0.width, 62);
        // Só sobra o `.tmp` velho: o desta gravação virou o `config.toml`.
        let tmps = std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")).count();
        assert_eq!(tmps, 1);
        assert_eq!(std::fs::read_to_string(&velho).unwrap(), "width = = pela metade");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn primeira_execucao_grava_e_le_o_nome_antigo() {
        let (dir, p) = sandbox("primeira", None);
        let (c, rep) = Config::load_from(&p, None);
        assert!(rep.saved && p.exists());
        assert_eq!(c, Config::default());
        // Nome antigo do app: lido e gravado no novo.
        let (dir2, p2) = sandbox("legado", None);
        let antigo = dir2.join("antigo.toml");
        std::fs::write(&antigo, "width = 33\nversion = 5\n").unwrap();
        let (c, rep) = Config::load_from(&p2, Some(&antigo));
        assert!(rep.saved);
        assert_eq!(c.width, 33);
        assert_eq!(Config::load_from(&p2, None).0.width, 33);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    /// Arquivo com erro: o "abrir ao iniciar" não conta como pendente (quem
    /// chama não grava por cima nem religa no Mac), e a `version` do texto fica.
    #[test]
    fn arquivo_com_erro_nao_e_regravado_pelo_padrao_de_login() {
        let newer = super::CONFIG_VERSION + 1;
        let (dir, p) = sandbox("login", Some(&format!("version = {newer}\nlogin_default_applied = false\nwidth = = 3\n")));
        let (mut c, rep) = Config::load_from(&p, None);
        assert!(rep.tolerant && !rep.saved);
        assert_eq!(c.version, newer);
        assert!(c.login_default_applied);
        let mut ligou = false;
        assert!(!c.apply_login_default(false, true, || false, || ligou = true));
        assert!(!ligou);
        // Carga tolerante com a chave de login caída: o mesmo.
        let (dir2, p2) = sandbox("login2", Some("version = 5\nlogin_default_applied = \"x\"\ncard_style = \"animated\"\n"));
        let (c, _) = Config::load_from(&p2, None);
        assert!(c.login_default_applied);
        assert_eq!(super::version_in("# c\nversion = 7 # x\n[lyrics]\nversion = 9\n"), Some(7));
        assert_eq!(super::version_in("[lyrics]\nversion = 9\n"), None);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }
}
