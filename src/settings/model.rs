//! As opções: tabelas, páginas, ler e gravar cada uma na configuração.

use super::*;

/// Uma volta da animação do card na prévia: fechado, abre, fica aberto, fecha, fechado (s).
const DEMO_GAP: f32 = 0.25;
const DEMO_HOLD: f32 = 0.7;

const SHAPES: &[&str] = &["Arredondada", "Círculo", "Quadrada"];
const PLAY_SHAPES: &[&str] = &["Círculo", "Arredondado", "Quadrado"];
const ANCHORS: &[&str] = &["Ao lado do relógio", "À esquerda"];
const CARD_STYLES: &[&str] = &["Capa desfocada", "Cor do álbum", "Acrílico"];
const CARD_LAYOUTS: &[&str] = &["Horizontal", "Vertical"];
const THEMES: &[&str] = &["Automático", "Escuro", "Claro"];
const ACCENTS: &[&str] = &["Cor da capa", "Cor do Windows", "Personalizada"];
const CARD_SHADOWS: &[&str] = &["Forte", "Suave", "Nenhuma"];
const BAR_SHAPES: &[&str] = &["Arredondadas", "Retas"];
const OSD_POSITIONS: &[&str] = &["Embaixo", "Centro", "Topo", "Acima do player"];
const OSD_SHAPES: &[&str] = &["Iguais ao card", "Pílula", "Retos"];
const OSD_SIZES: &[&str] = &["Compacto", "Normal", "Grande"];
const WIDGET_SHAPES: &[&str] = &["Arredondado", "Pílula", "Reto"];
const TASKBAR_PLAYS: &[&str] = &["Preenchido", "Só o ícone"];
const SHUFFLE_MODES: &[&str] = &["Sempre", "Quando o player permite"];
const OSD_MATERIALS: &[&str] = &["Sólido", "Acrílico", "Cor de destaque"];
const OSD_ICONS: &[&str] = &["Letra", "Cadeado", "Teclado"];
const OSD_ANIMS: &[&str] = &["Deslizar", "Zoom", "Esmaecer"];
const CARD_ANIMS: &[&str] = &["Suave", "Deslizar da barra", "Subir", "Descer", "Estourar", "Zoom", "Esmaecer", "Nenhuma"];
const ANIM_SPEEDS: &[&str] = &["Rápida", "Normal", "Lenta"];
const VIZ_STYLES: &[&str] = &["Barras", "Espelhado", "Onda"];
const PALETTES: &[&str] = &["Cor da capa", "Cor de destaque do Windows", "Arco-íris", "Neon", "Monocromático"];
const LANGS: &[&str] = &["Automático (idioma do Windows)", "Português (Brasil)", "English", "Español", "Deutsch"];
const LANG_V: &[Language] = &[Language::Auto, Language::Pt, Language::En, Language::Es, Language::De];
const BAR_NAMES: &[&str] = &["6", "8", "10", "12", "16", "24", "32"];
const BARS: &[usize] = &[6, 8, 10, 12, 16, 24, 32];
pub(super) const SIZES: &[&str] = &["Pequeno", "Normal", "Grande"];
const COVER_SIZES: &[&str] = &["Pequena", "Normal", "Grande"];
const SECOND_LINES: &[&str] = &["Artista", "Artista · Álbum", "Álbum", "Tempo"];
const SOURCES: &[&str] = &["Só o selo", "Selo e nome", "Desligado"];
const CONTROL_COLORS: &[&str] = &["Branco", "Branco e destaque", "Cor da capa", "Cor de destaque", "Personalizada"];
const SIDE_COLORS: &[&str] = &["Igual ao botão do meio", "Branco", "Cor da capa", "Cor de destaque"];
/// Cores prontas do seletor de cor.
pub(super) const SWATCHES: [u32; 12] = [0xFFFFFF, 0xC8C8CC, 0xFF6B9A, 0xFF4D4D, 0xFF9F43, 0xFFD93D, 0x4CD964, 0x2ED3B7, 0x4CC9F0, 0x5EB1FF, 0x7C83FD, 0xC77DFF];
const LAUNCHER_PLACES: &[&str] = &["No card", "Na barra", "Nos dois"];
const ICON_STYLES: &[&str] = &["Preenchidos", "Contorno"];
const TINTS: &[&str] = &["Neutro", "Cor da capa", "Cor de destaque", "Gradiente da capa", "Capa desfocada"];

/// Nomes da opção "Visual do app" (ver `look.rs`) e os valores.
const LOOKS: &[&str] = &["Palco", "Estúdio", "Ilha"];
const LOOK_V: &[Look] = &[Look::Palco, Look::Estudio, Look::Ilha];
/// Nomes da opção "Cantos".
const ROUNDS: &[&str] = &["Menos", "Normal", "Mais"];
const ROUND_V: &[Corners] = &[Corners::Small, Corners::Medium, Corners::Large];

/// "Ajuste fino": recolhe as linhas que vêm depois dele (até o próximo grupo).
/// O texto ao lado do título é a lista delas.
const ADVANCED: Item = Row { icon: "\u{E712}", title: "Ajuste fino", desc: "", key: Key::Advanced, kind: Kind::Expander };

/// Página Início (a primeira do menu).
pub(super) const HOME: usize = 0;

pub(super) const PAGES: &[Page] = &[
    Page {
        name: "Início",
        icon: "\u{E80F}",
        subtitle: "O que você mais usa, num lugar só",
        preview: Preview::Overview,
        header: None,
        items: &[
            Section("Ligado e desligado"),
            Row {
                icon: "\u{E7F4}",
                title: "Música na barra",
                desc: "O widget ao lado do relógio, com capa, título e botões",
                key: Key::ShowMedia,
                kind: Kind::Toggle,
            },
            Row {
                icon: "\u{E9E9}",
                title: "Barras de áudio",
                desc: "Mini visualizador ao lado da música; captura o som do PC",
                key: Key::ShowViz,
                kind: Kind::Toggle,
            },
            Row {
                icon: "\u{E7F0}",
                title: "Letra na tela",
                desc: "A letra sincronizada numa janela sempre por cima",
                key: Key::Lyrics(lyrics_page::LK::Show),
                kind: Kind::Toggle,
            },
            Row {
                icon: "\u{E765}",
                title: "Aviso de Caps Lock",
                desc: "Aviso na tela quando as maiúsculas ligam ou desligam",
                key: Key::CapsOsd,
                kind: Kind::Toggle,
            },
            Row { icon: "\u{E768}", title: "A seguir", desc: "Cartão com a próxima música quando a faixa termina", key: Key::Popup, kind: Kind::Toggle },
            Row {
                icon: "\u{E7E8}",
                title: "Iniciar com o Windows",
                desc: "Abre automaticamente quando você entra no Windows",
                key: Key::Autostart,
                kind: Kind::Toggle,
            },
            Section("Visual"),
            Row {
                icon: "\u{E771}",
                title: "Visual do app",
                desc: "Palco: escuro com a cor da música. Estúdio: grafite e linhas finas. Ilha: vidro fosco",
                key: Key::Look,
                kind: Kind::Segmented(LOOKS),
            },
            Row {
                icon: "\u{E7FB}",
                title: "Cantos",
                desc: "Menos ou mais arredondado: configurações, barra, card, aviso e letra",
                key: Key::Corners,
                kind: Kind::Segmented(ROUNDS),
            },
            Row {
                icon: "\u{E771}",
                title: "Fundo do card",
                desc: "Capa desfocada, cor extraída da capa ou acrílico (desfoca o que está atrás)",
                key: Key::CardStyle,
                kind: Kind::Segmented(CARD_STYLES),
            },
            Row {
                icon: "\u{E790}",
                title: "Cor de destaque",
                desc: "Play, progresso e botões ligados na barra, no card e no \"A seguir\"",
                key: Key::Accent,
                kind: Kind::Segmented(ACCENTS),
            },
            Section("Todas as opções"),
            Row {
                icon: "\u{E7F4}",
                title: "Barra de tarefas",
                desc: "Conteúdo, botões, fundo, posição e barras de áudio",
                key: Key::About,
                kind: Kind::Link(1),
            },
            Row { icon: "\u{E7C4}", title: "Card", desc: "Estilo, botões, animação e o \"A seguir\"", key: Key::About, kind: Kind::Link(2) },
            Row { icon: "\u{E7F0}", title: "Letras", desc: "Janela, posição, aparência e de onde vem a letra", key: Key::About, kind: Kind::Link(3) },
            Row { icon: "\u{E765}", title: "Caps Lock", desc: "Avisos, aparência e onde aparecem", key: Key::About, kind: Kind::Link(4) },
            Row { icon: "\u{E790}", title: "Visual", desc: "Visual do app, cantos, cor de destaque e ícones", key: Key::About, kind: Kind::Link(5) },
            Row { icon: "\u{E8F1}", title: "Apps de música", desc: "Atalhos para os players e o que vem de cada um", key: Key::About, kind: Kind::Link(6) },
            Row { icon: "\u{E713}", title: "Geral", desc: "Inicialização, atualizações e informações", key: Key::About, kind: Kind::Link(7) },
        ],
    },
    Page {
        name: "Barra de tarefas",
        icon: "\u{E7F4}",
        subtitle: "O widget compacto que fica ao lado do relógio",
        preview: Preview::Widget,
        header: None,
        items: &[
            Section("Conteúdo"),
            Row {
                icon: "\u{E8D6}",
                title: "Mostrar música na barra",
                desc: "Capa, título e artista; clique para abrir o card",
                key: Key::ShowMedia,
                kind: Kind::Toggle,
            },
            Row {
                icon: "\u{E7B3}",
                title: "Sempre visível",
                desc: "Fica na barra mesmo sem nada tocando (\"Nada tocando\")",
                key: Key::AlwaysShow,
                kind: Kind::Toggle,
            },
            Row { icon: "\u{E77B}", title: "Mostrar artista", desc: "Segunda linha embaixo do título", key: Key::ShowArtist, kind: Kind::Toggle },
            Row {
                icon: "\u{E8C4}",
                title: "Segunda linha",
                desc: "O que aparece embaixo do título",
                key: Key::SecondLine,
                kind: Kind::Segmented(SECOND_LINES),
            },
            Row {
                icon: "\u{E9E9}",
                title: "Indicador \"tocando agora\"",
                desc: "Mini equalizador animado ao lado do título",
                key: Key::Indicator,
                kind: Kind::Toggle,
            },
            Row { icon: "\u{E916}", title: "Barra de progresso", desc: "Linha fina com o andamento da música", key: Key::TaskbarProgress, kind: Kind::Toggle },
            Row {
                icon: "\u{E895}",
                title: "Animar troca de música",
                desc: "O título novo desliza e a capa nova aparece suavemente",
                key: Key::TrackAnim,
                kind: Kind::Toggle,
            },
            Section("Capa e texto"),
            Row { icon: "\u{E91B}", title: "Formato da capa", desc: "Como a capa aparece na barra", key: Key::CoverShape, kind: Kind::Segmented(SHAPES) },
            Row {
                icon: "\u{E740}",
                title: "Tamanho da capa",
                desc: "Capa menor deixa o widget mais discreto",
                key: Key::CoverSize,
                kind: Kind::Segmented(COVER_SIZES),
            },
            Row { icon: "\u{E8E9}", title: "Tamanho do texto", desc: "Título e segunda linha", key: Key::TextSize, kind: Kind::Segmented(SIZES) },
            Row { icon: "\u{E8C9}", title: "Rolar títulos longos", desc: "Letreiro suave quando o nome não cabe", key: Key::Marquee, kind: Kind::Toggle },
            ADVANCED,
            Row {
                icon: "\u{E8D2}",
                title: "Largura do título",
                desc: "Espaço para o nome da música e do artista",
                key: Key::TitleWidth,
                kind: Kind::Slider { min: 100, max: 280, step: 10, unit: "px" },
            },
            Section("Botões"),
            Row {
                icon: "\u{E768}",
                title: "Botões de controle na barra",
                desc: "Anterior, play e próximo dentro do widget; desligados, ficam só no card",
                key: Key::TaskbarControls,
                kind: Kind::Toggle,
            },
            Row {
                icon: "\u{E8B1}",
                title: "Aleatório e repetir na barra",
                desc: "Junto dos botões; somem quando o player não deixa mudar, se \"Aleatório e repetir\" (em Apps de música) estiver em \"Quando o player permite\". No YouTube Music do navegador eles apertam os botões da própria página",
                key: Key::TaskbarShuffle,
                kind: Kind::Toggle,
            },
            Row {
                icon: "\u{E768}",
                title: "Botão play",
                desc: "Preenchido, na cor dos controles, ou só o ícone, como os outros",
                key: Key::TaskbarPlay,
                kind: Kind::Segmented(TASKBAR_PLAYS),
            },
            Row {
                icon: "\u{E790}",
                title: "Cor dos controles",
                desc: "Aleatório, anterior, play, próximo e repetir; o branco fica escuro sobre fundos claros",
                key: Key::WidgetControls,
                kind: Kind::Choice(CONTROL_COLORS),
            },
            Row {
                icon: "\u{E2B1}",
                title: "Cor personalizada",
                desc: "Qualquer cor: amostras, matiz e saturação, brilho ou o código hex",
                key: Key::WidgetControlsRgb,
                kind: Kind::Color,
            },
            Row {
                icon: "\u{E892}",
                title: "Botões laterais",
                desc: "Cor do aleatório, anterior, próximo e repetir",
                key: Key::WidgetSides,
                kind: Kind::Choice(SIDE_COLORS),
            },
            ADVANCED,
            Row {
                icon: "\u{E706}",
                title: "Força dos botões laterais",
                desc: "100% é tão forte quanto o botão do meio; menos deixa os do lado mais suaves",
                key: Key::WidgetSidesAlpha,
                kind: Kind::Slider { min: 20, max: 100, step: 5, unit: "%" },
            },
            Row { icon: "\u{E7FB}", title: "Separador", desc: "Linha fina entre a música e os botões", key: Key::WidgetDivider, kind: Kind::Toggle },
            Section("Fundo"),
            Row {
                icon: "\u{E7B5}",
                title: "Fundo em pílula",
                desc: "Fundo sutil sempre visível, com a música e os botões dentro",
                key: Key::WidgetPill,
                kind: Kind::Toggle,
            },
            Row { icon: "\u{E7FB}", title: "Formato do fundo", desc: "Cantos do fundo do widget", key: Key::WidgetShape, kind: Kind::Segmented(WIDGET_SHAPES) },
            Row {
                icon: "\u{E790}",
                title: "Cor do fundo",
                desc: "Neutro, cor da capa ou de destaque; ou fundos fortes: gradiente vivo da capa ou a própria capa desfocada",
                key: Key::WidgetTint,
                kind: Kind::Choice(TINTS),
            },
            Row {
                icon: "\u{E706}",
                title: "Opacidade do fundo",
                desc: "Quanto o fundo aparece sobre a barra",
                key: Key::WidgetOpacity,
                kind: Kind::Slider { min: 0, max: 100, step: 2, unit: "%" },
            },
            Row {
                icon: "\u{E706}",
                title: "Intensidade da cor",
                desc: "Quanto o gradiente ou a capa desfocada cobrem a barra; o texto se ajusta para ficar legível",
                key: Key::WidgetIntensity,
                kind: Kind::Slider { min: 10, max: 100, step: 5, unit: "%" },
            },
            Row { icon: "\u{E9A9}", title: "Brilho da capa", desc: "Luz suave na cor da capa atrás dela", key: Key::WidgetGlow, kind: Kind::Toggle },
            Row { icon: "\u{E91B}", title: "Contorno", desc: "Borda fina em volta do fundo", key: Key::WidgetBorder, kind: Kind::Toggle },
            Section("Posição"),
            Row {
                icon: "\u{E7C4}",
                title: "Posição na barra",
                desc: "Onde o widget fica na barra de tarefas",
                key: Key::Anchor,
                kind: Kind::Segmented(ANCHORS),
            },
            Row {
                icon: "\u{E7C2}",
                title: "Arrastar para mover",
                desc: "Aperte e arraste o widget pela barra; um clique simples continua abrindo o card",
                key: Key::WidgetDrag,
                kind: Kind::Toggle,
            },
            Row {
                icon: "\u{E72C}",
                title: "Restaurar posição",
                desc: "Volta o widget para o lado do relógio",
                key: Key::ResetPos,
                kind: Kind::Button("Restaurar"),
            },
            ADVANCED,
            Row {
                icon: "\u{E8AB}",
                title: "Ajuste de posição",
                desc: "Desloca o widget ao longo da barra: para os lados ou, com a barra na vertical, para cima e para baixo",
                key: Key::Offset,
                kind: Kind::Slider { min: -4000, max: 4000, step: 10, unit: "px" },
            },
            Section("Barras de áudio"),
            Row {
                icon: "\u{E9E9}",
                title: "Mostrar barras dinâmicas",
                desc: "Mini visualizador ao lado da música; captura o som do PC",
                key: Key::ShowViz,
                kind: Kind::Toggle,
            },
            Row { icon: "\u{E771}", title: "Estilo", desc: "Formato das barras", key: Key::Style, kind: Kind::Segmented(VIZ_STYLES) },
            Row { icon: "\u{E7FB}", title: "Pontas das barras", desc: "Arredondadas ou retas", key: Key::BarShape, kind: Kind::Segmented(BAR_SHAPES) },
            Row { icon: "\u{E790}", title: "Cores", desc: "Cor da capa, do Windows ou paletas", key: Key::Palette, kind: Kind::Choice(PALETTES) },
            Row { icon: "\u{E8FD}", title: "Quantidade de barras", desc: "Mais barras = mais detalhe", key: Key::Bars, kind: Kind::Choice(BAR_NAMES) },
            Row {
                icon: "\u{E9A6}",
                title: "Largura",
                desc: "Tamanho do visualizador",
                key: Key::Width,
                kind: Kind::Slider { min: 20, max: 160, step: 4, unit: "px" },
            },
            Row { icon: "\u{E70E}", title: "Picos", desc: "Marcadores que caem devagar", key: Key::Peaks, kind: Kind::Toggle },
            ADVANCED,
            Row {
                icon: "\u{E9D9}",
                title: "Sensibilidade",
                desc: "Ganho extra aplicado ao espectro",
                key: Key::Sens,
                kind: Kind::Slider { min: -12, max: 18, step: 1, unit: "dB" },
            },
            Row {
                icon: "\u{E8D6}",
                title: "Só o som do player",
                desc: "As barras ouvem só o app que está tocando: chamadas, jogos e avisos não mexem nelas",
                key: Key::PlayerOnly,
                kind: Kind::Toggle,
            },
            Row {
                icon: "\u{E8B1}",
                title: "Só quando um player estiver tocando",
                desc: "Ignora jogos, chamadas e notificações",
                key: Key::OnlyMedia,
                kind: Kind::Toggle,
            },
        ],
    },
    Page {
        name: "Card",
        icon: "\u{E7C4}",
        subtitle: "Abre ao clicar na música, com todos os controles",
        preview: Preview::Card,
        header: None,
        items: &[
            Section("Estilo"),
            Row {
                icon: "\u{E771}",
                title: "Fundo",
                desc: "Capa desfocada, cor extraída da capa ou acrílico (desfoca o que está atrás); vale também para o \"A seguir\"",
                key: Key::CardStyle,
                kind: Kind::Segmented(CARD_STYLES),
            },
            Row { icon: "\u{E8A9}", title: "Layout", desc: "Capa ao lado ou capa grande em cima", key: Key::CardLayout, kind: Kind::Segmented(CARD_LAYOUTS) },
            Row { icon: "\u{E793}", title: "Tema", desc: "Segue o Windows ou fixa claro/escuro", key: Key::Theme, kind: Kind::Segmented(THEMES) },
            Row { icon: "\u{E768}", title: "Botão play", desc: "Formato do botão principal", key: Key::PlayShape, kind: Kind::Segmented(PLAY_SHAPES) },
            Row {
                icon: "\u{E81E}",
                title: "Sombra",
                desc: "Sombra do card e do \"A seguir\" sobre o que está atrás",
                key: Key::CardShadow,
                kind: Kind::Segmented(CARD_SHADOWS),
            },
            Row {
                icon: "\u{E8B3}",
                title: "Granulado",
                desc: "Textura fina no fundo, que tira o aspecto de plástico dos degradês",
                key: Key::CardGrain,
                kind: Kind::Toggle,
            },
            ADVANCED,
            Row {
                icon: "\u{E890}",
                title: "Desfoque do acrílico",
                desc: "Quanto o fundo Acrílico desfoca o que está atrás do card e do \"A seguir\"",
                key: Key::GlassBlur,
                kind: Kind::Slider { min: 0, max: 100, step: 5, unit: "%" },
            },
            Row {
                icon: "\u{E706}",
                title: "Película do acrílico",
                desc: "Quanto a cor do tema cobre o desfoque; menos deixa o card mais transparente",
                key: Key::GlassTint,
                kind: Kind::Slider { min: 20, max: 100, step: 2, unit: "%" },
            },
            Row {
                icon: "\u{E706}",
                title: "Escurecer a capa",
                desc: "Película escura sobre a capa desfocada; menos deixa a capa mais viva",
                key: Key::ArtworkDim,
                kind: Kind::Slider { min: 50, max: 150, step: 5, unit: "%" },
            },
            Section("Botões"),
            Row {
                icon: "\u{E790}",
                title: "Cor dos controles",
                desc: "Ícones, play e botões ligados do card; o branco fica escuro sobre fundos claros",
                key: Key::CardControls,
                kind: Kind::Choice(CONTROL_COLORS),
            },
            Row {
                icon: "\u{E2B1}",
                title: "Cor personalizada",
                desc: "Qualquer cor: amostras, matiz e saturação, brilho ou o código hex",
                key: Key::CardControlsRgb,
                kind: Kind::Color,
            },
            Row {
                icon: "\u{E892}",
                title: "Botões laterais",
                desc: "Cor do aleatório, anterior, próximo e repetir",
                key: Key::CardSides,
                kind: Kind::Choice(SIDE_COLORS),
            },
            ADVANCED,
            Row {
                icon: "\u{E706}",
                title: "Força dos botões laterais",
                desc: "100% é tão forte quanto o botão do meio; menos deixa os do lado mais suaves",
                key: Key::CardSidesAlpha,
                kind: Kind::Slider { min: 20, max: 100, step: 5, unit: "%" },
            },
            Section("No card"),
            Row {
                icon: "\u{E916}",
                title: "Barra de progresso",
                desc: "Tempo decorrido e restante; arraste para pular",
                key: Key::CardSeek,
                kind: Kind::Toggle,
            },
            Row { icon: "\u{E767}", title: "Volume", desc: "Slider de volume e botão de mudo", key: Key::ShowVolume, kind: Kind::Toggle },
            Row {
                icon: "\u{E9F5}",
                title: "Mixer de volume",
                desc: "Setinha embaixo do card que abre o volume de cada app com som",
                key: Key::CardMixer,
                kind: Kind::Toggle,
            },
            Row {
                icon: "\u{E9E9}",
                title: "Barras no card",
                desc: "Mini visualizador ao lado do título, reagindo ao som",
                key: Key::CardViz,
                kind: Kind::Toggle,
            },
            ADVANCED,
            Row {
                icon: "\u{E916}",
                title: "Fechar sozinho após",
                desc: "Tempo sem o mouse em cima do card",
                key: Key::Autoclose,
                kind: Kind::Slider { min: 2, max: 20, step: 1, unit: "s" },
            },
            Section("Animação"),
            Row {
                icon: "\u{E768}",
                title: "Abrir e fechar",
                desc: "Como o card e o \"A seguir\" entram e saem da tela (a prévia mostra ao mudar)",
                key: Key::CardAnim,
                kind: Kind::Choice(CARD_ANIMS),
            },
            Row {
                icon: "\u{E916}",
                title: "Velocidade",
                desc: "Duração das animações de abrir e fechar",
                key: Key::AnimSpeed,
                kind: Kind::Segmented(ANIM_SPEEDS),
            },
            Section("A seguir"),
            Row {
                icon: "\u{E768}",
                title: "Mostrar \"A seguir\"",
                desc: "Só quando o player troca de faixa sozinho; trocas manuais não mostram",
                key: Key::Popup,
                kind: Kind::Toggle,
            },
            Row {
                icon: "\u{E916}",
                title: "Duração",
                desc: "Quanto tempo o cartão fica na tela",
                key: Key::PopupSecs,
                kind: Kind::Slider { min: 2, max: 12, step: 1, unit: "s" },
            },
            Row { icon: "\u{E771}", title: "Visual do cartão", desc: "Usa o fundo, o tema, a sombra e os cantos do card", key: Key::About, kind: Kind::Info },
        ],
    },
    lyrics_page::PAGE,
    Page {
        name: "Caps Lock",
        icon: "\u{E765}",
        subtitle: "Aviso na tela ao ligar ou desligar Caps Lock e Num Lock",
        preview: Preview::LockKeys,
        header: None,
        items: &[
            Section("Avisos"),
            Row {
                icon: "\u{E765}",
                title: "Caps Lock",
                desc: "Mostra quando as maiúsculas forem ativadas ou desativadas",
                key: Key::CapsOsd,
                kind: Kind::Toggle,
            },
            Row { icon: "\u{E765}", title: "Num Lock", desc: "Mostra quando o teclado numérico mudar", key: Key::NumOsd, kind: Kind::Toggle },
            Row {
                icon: "\u{E7E8}",
                title: "Avisar também ao desligar",
                desc: "Desligado: só aparece quando a tecla é ativada",
                key: Key::OsdShowOff,
                kind: Kind::Toggle,
            },
            Row {
                icon: "\u{E768}",
                title: "Testar",
                desc: "Mostra o aviso agora, na posição escolhida",
                key: Key::OsdTest,
                kind: Kind::Button("Mostrar agora"),
            },
            Row {
                icon: "\u{E72E}",
                title: "Privacidade",
                desc: "Só essas duas teclas são observadas; nada do que você digita é lido ou guardado",
                key: Key::About,
                kind: Kind::Info,
            },
            Section("Aparência"),
            Row {
                icon: "\u{E771}",
                title: "Material",
                desc: "Sólido, acrílico (vidro fosco que desfoca o que está atrás) ou na cor de destaque",
                key: Key::OsdMaterial,
                kind: Kind::Segmented(OSD_MATERIALS),
            },
            Row {
                icon: "\u{E706}",
                title: "Opacidade",
                desc: "Quanto o fundo cobre o que está atrás",
                key: Key::OsdOpacity,
                kind: Kind::Slider { min: 20, max: 100, step: 2, unit: "%" },
            },
            Row {
                icon: "\u{E890}",
                title: "Desfoque",
                desc: "Intensidade do desfoque no fundo acrílico",
                key: Key::OsdBlur,
                kind: Kind::Slider { min: 0, max: 100, step: 5, unit: "%" },
            },
            Row {
                icon: "\u{E72E}",
                title: "Ícone",
                desc: "Letra (A / 1), cadeado que abre e fecha, ou teclado",
                key: Key::OsdIcon,
                kind: Kind::Segmented(OSD_ICONS),
            },
            Row {
                icon: "\u{E7FB}",
                title: "Cantos",
                desc: "Formato do aviso e do ícone (\"Iguais ao card\" segue a opção Cantos do Visual)",
                key: Key::OsdShape,
                kind: Kind::Segmented(OSD_SHAPES),
            },
            Row { icon: "\u{E8D3}", title: "Tamanho", desc: "Tamanho do aviso e do texto", key: Key::OsdSize, kind: Kind::Segmented(OSD_SIZES) },
            Row { icon: "\u{E793}", title: "Tema", desc: "Segue o Windows ou fixa claro/escuro", key: Key::OsdTheme, kind: Kind::Segmented(THEMES) },
            Row { icon: "\u{E7E8}", title: "Interruptor", desc: "Chave animada no lado direito", key: Key::OsdSwitch, kind: Kind::Toggle },
            Section("Na tela"),
            Row {
                icon: "\u{E7C4}",
                title: "Onde aparece",
                desc: "Predefinições rápidas; ajuste fino logo abaixo",
                key: Key::OsdPos,
                kind: Kind::Segmented(OSD_POSITIONS),
            },
            Row { icon: "\u{E768}", title: "Animação", desc: "Como o aviso entra e sai da tela", key: Key::OsdAnim, kind: Kind::Segmented(OSD_ANIMS) },
            Row {
                icon: "\u{E916}",
                title: "Duração",
                desc: "Quanto tempo o aviso fica na tela",
                key: Key::OsdDuration,
                kind: Kind::Slider { min: 8, max: 50, step: 1, unit: "s" },
            },
            ADVANCED,
            Row {
                icon: "\u{E8AB}",
                title: "Ajuste horizontal",
                desc: "Move o aviso para a esquerda ou para a direita",
                key: Key::OsdOffX,
                kind: Kind::Slider { min: -800, max: 800, step: 10, unit: "px" },
            },
            Row {
                icon: "\u{E8CB}",
                title: "Ajuste vertical",
                desc: "Move o aviso para cima ou para baixo",
                key: Key::OsdOffY,
                kind: Kind::Slider { min: -600, max: 600, step: 10, unit: "px" },
            },
        ],
    },
    Page {
        name: "Visual",
        icon: "\u{E790}",
        subtitle: "O jeito do app inteiro: configurações, barra, card, aviso e letra",
        preview: Preview::Overview,
        header: Some("Para todos"),
        items: &[
            Section("Visual"),
            Row {
                icon: "\u{E771}",
                title: "Visual do app",
                desc: "Palco: escuro com a cor da música. Estúdio: grafite e linhas finas. Ilha: vidro fosco",
                key: Key::Look,
                kind: Kind::Segmented(LOOKS),
            },
            Row {
                icon: "\u{E7FB}",
                title: "Cantos",
                desc: "Menos ou mais arredondado: configurações, barra, card, aviso e letra",
                key: Key::Corners,
                kind: Kind::Segmented(ROUNDS),
            },
            Row {
                icon: "\u{E790}",
                title: "Cor de destaque",
                desc: "Play, progresso e botões ligados na barra, no card e no \"A seguir\"",
                key: Key::Accent,
                kind: Kind::Segmented(ACCENTS),
            },
            Row {
                icon: "\u{E2B1}",
                title: "Cor personalizada",
                desc: "Qualquer cor: amostras, matiz e saturação, brilho ou o código hex",
                key: Key::AccentRgb,
                kind: Kind::Color,
            },
            Row {
                icon: "\u{E8D3}",
                title: "Estilo dos ícones",
                desc: "Formas preenchidas e encorpadas ou o contorno fino do Fluent (no card e na barra)",
                key: Key::IconStyle,
                kind: Kind::Segmented(ICON_STYLES),
            },
            Row {
                icon: "\u{E945}",
                title: "Animar ícones",
                desc: "Play/pausa, pular, aleatório, repetir e volume se mexem ao mudar (no card e na barra)",
                key: Key::IconAnim,
                kind: Kind::Toggle,
            },
        ],
    },
    Page {
        name: "Apps de música",
        icon: "\u{E8F1}",
        subtitle: "Atalhos para abrir os players e o que vem de cada um",
        preview: Preview::Overview,
        header: None,
        items: &[
            Section("Atalhos"),
            Row {
                icon: "\u{E71D}",
                title: "Atalhos dos apps de música",
                desc: "Ícones dos players instalados para abrir com um clique; vêm ligados só os de música (VLC e Media Player ficam desligados até você ligar)",
                key: Key::Launchers,
                kind: Kind::Toggle,
            },
            Row {
                icon: "\u{E7C4}",
                title: "Onde ficam os atalhos",
                desc: "Embaixo do card, dentro do widget na barra ou nos dois",
                key: Key::LauncherPlace,
                kind: Kind::Segmented(LAUNCHER_PLACES),
            },
            Row {
                icon: "\u{E8FD}",
                title: "Apps nos atalhos",
                desc: "Ligue só os que você quer; arraste para mudar a ordem (no card também dá para arrastar os ícones)",
                key: Key::LauncherApps,
                kind: Kind::AppList,
            },
            Section("Players"),
            Row {
                icon: "\u{E7F4}",
                title: "App de origem",
                desc: "Selo com o ícone do app (Spotify, Brave…) no canto da capa, na barra, no card e no \"A seguir\"; com o nome, ele aparece também na linha do artista",
                key: Key::ShowSource,
                kind: Kind::Segmented(SOURCES),
            },
            Row {
                icon: "\u{E8B1}",
                title: "Aleatório e repetir",
                desc: "No card e na barra: sempre (apagados quando o player não deixa mudar) ou só quando o player permite. No YouTube Music do navegador valem os botões da própria página",
                key: Key::CardShuffle,
                kind: Kind::Segmented(SHUFFLE_MODES),
            },
            Row { icon: "\u{E774}", title: "Extensão do navegador", desc: "", key: Key::BrowserExt, kind: Kind::Button("Instalar extensão") },
        ],
    },
    Page {
        name: "Geral",
        icon: "\u{E713}",
        subtitle: "Inicialização, atualizações e informações",
        preview: Preview::None,
        header: None,
        items: &[
            Section("Sistema"),
            Row {
                icon: "\u{E7E8}",
                title: "Iniciar com o Windows",
                desc: "Abre automaticamente quando você entra no Windows",
                key: Key::Autostart,
                kind: Kind::Toggle,
            },
            Row {
                icon: "\u{F2B7}",
                title: "Idioma",
                desc: "Automático segue o idioma do Windows (outros idiomas usam inglês)",
                key: Key::Language,
                kind: Kind::Choice(LANGS),
            },
            Row {
                icon: "\u{E740}",
                title: "Ocultar em tela cheia",
                desc: "Some durante jogos, vídeos e apresentações",
                key: Key::Fullscreen,
                kind: Kind::Toggle,
            },
            Row {
                icon: "\u{E72C}",
                title: "Restaurar padrões",
                desc: "Volta todas as opções para os valores originais",
                key: Key::Reset,
                kind: Kind::Button("Restaurar"),
            },
            Section("Atualizações"),
            Row {
                icon: "\u{E895}",
                title: "Procurar atualizações",
                desc: "Ao abrir e uma vez por dia, nas releases do Taskbeat no GitHub",
                key: Key::UpdateCheck,
                kind: Kind::Toggle,
            },
            Row {
                icon: "\u{E896}",
                title: "Instalar sozinho, sem perguntar",
                desc: "Baixa, confere a assinatura, instala e reabre o Taskbeat; desligado, pergunta antes",
                key: Key::UpdateAuto,
                kind: Kind::Toggle,
            },
            Row {
                icon: "\u{EBE8}",
                title: "Receber versões de teste",
                desc: "Também avisa dos betas, que podem ter defeitos",
                key: Key::UpdateBeta,
                kind: Kind::Toggle,
            },
            Row {
                icon: "\u{E72C}",
                title: "Procurar agora",
                desc: "O resultado aparece num aviso perto do relógio",
                key: Key::UpdateNow,
                kind: Kind::Button("Procurar"),
            },
            Row {
                icon: "\u{E72E}",
                title: "Privacidade",
                desc: "A consulta mostra o seu IP ao GitHub, como abrir qualquer site; nada mais é enviado",
                key: Key::About,
                kind: Kind::Info,
            },
            Section("Sobre"),
            Row {
                icon: "\u{E8A5}",
                title: "Licenças",
                desc: "Licença MIT e bibliotecas de código aberto usadas",
                key: Key::Licenses,
                kind: Kind::Button("Ver licenças"),
            },
            Row {
                icon: "\u{E946}",
                title: "Taskbeat",
                desc: "Feito em Rust · WASAPI loopback · System Media Transport Controls",
                key: Key::About,
                kind: Kind::Info,
            },
        ],
    },
];

/// A extensão do navegador está conectada agora?
pub(super) fn ext_connected() -> bool {
    !crate::webext::connected().is_empty()
}

/// Texto da linha "Extensão do navegador": conectada (e em quais) ou não.
pub(super) fn browser_ext_status() -> String {
    let on = crate::webext::connected();
    if on.is_empty() {
        tr("Não conectada. Opcional: com ela, o aleatório, o repetir e a capa em alta do YouTube Music vêm da própria página. Chega em breve à Chrome Web Store; até lá, o botão abre a pasta dela, que vem com o Taskbeat, e o passo a passo para o Chrome, Brave ou Edge").to_string()
    } else {
        format!("{} ({}): {}", tr("Conectada"), on.join(", "), tr("o aleatório e o repetir do YouTube Music vêm da própria página"))
    }
}

pub(super) fn idx<T: PartialEq>(list: &[T], v: T) -> i32 {
    list.iter().position(|x| *x == v).unwrap_or(0) as i32
}

const SHAPE_V: &[Shape] = &[Shape::Rounded, Shape::Circle, Shape::Square];
const PLAY_V: &[Shape] = &[Shape::Circle, Shape::Rounded, Shape::Square];
const ANCHOR_V: &[Anchor] = &[Anchor::BeforeTray, Anchor::Left];
const STYLE_V: &[CardStyle] = &[CardStyle::Artwork, CardStyle::AlbumColor, CardStyle::Glass];
const LAYOUT_V: &[CardLayout] = &[CardLayout::Horizontal, CardLayout::Vertical];
const THEME_V: &[ThemeMode] = &[ThemeMode::Auto, ThemeMode::Dark, ThemeMode::Light];
const ACCENT_V: &[AccentSource] = &[AccentSource::Album, AccentSource::Windows, AccentSource::Custom];
const CARD_SHADOW_V: &[CardShadow] = &[CardShadow::Strong, CardShadow::Soft, CardShadow::None];
const BAR_SHAPE_V: &[BarShape] = &[BarShape::Rounded, BarShape::Square];
const VIZ_V: &[Style] = &[Style::Bars, Style::Mirror, Style::Wave];
const OSD_POS_V: &[OsdPosition] = &[OsdPosition::Bottom, OsdPosition::Center, OsdPosition::Top, OsdPosition::AbovePlayer];
const OSD_SHAPE_V: &[OsdShape] = &[OsdShape::Rounded, OsdShape::Pill, OsdShape::Square];
const OSD_SIZE_V: &[OsdSize] = &[OsdSize::Compact, OsdSize::Normal, OsdSize::Large];
const WIDGET_SHAPE_V: &[WidgetShape] = &[WidgetShape::Rounded, WidgetShape::Pill, WidgetShape::Square];
const TASKBAR_PLAY_V: &[TaskbarPlay] = &[TaskbarPlay::Filled, TaskbarPlay::Icon];
const SHUFFLE_V: &[ShuffleRepeat] = &[ShuffleRepeat::Always, ShuffleRepeat::WhenSupported];
const OSD_MATERIAL_V: &[OsdMaterial] = &[OsdMaterial::Solid, OsdMaterial::Acrylic, OsdMaterial::Accent];
const OSD_ICON_V: &[OsdIcon] = &[OsdIcon::Letter, OsdIcon::Lock, OsdIcon::Keyboard];
const OSD_ANIM_V: &[OsdAnim] = &[OsdAnim::Slide, OsdAnim::Zoom, OsdAnim::Fade];
const CARD_ANIM_V: &[CardAnim] =
    &[CardAnim::Smooth, CardAnim::Slide, CardAnim::Rise, CardAnim::Drop, CardAnim::Pop, CardAnim::Zoom, CardAnim::Fade, CardAnim::None];
const ANIM_SPEED_V: &[AnimSpeed] = &[AnimSpeed::Fast, AnimSpeed::Normal, AnimSpeed::Slow];
const PALETTE_V: &[Palette] = &[Palette::Album, Palette::Accent, Palette::Rainbow, Palette::Neon, Palette::Mono];
pub(super) const SIZE_V: &[Size3] = &[Size3::Small, Size3::Normal, Size3::Large];
const SECOND_V: &[SecondLine] = &[SecondLine::Artist, SecondLine::ArtistAlbum, SecondLine::Album, SecondLine::Time];
const CONTROL_V: &[ControlColor] = &[ControlColor::White, ControlColor::WhiteAccent, ControlColor::Album, ControlColor::Accent, ControlColor::Custom];
const SIDE_V: &[SideColor] = &[SideColor::SameAsMiddle, SideColor::White, SideColor::Album, SideColor::Accent];
const LAUNCHER_PLACE_V: &[LauncherPlace] = &[LauncherPlace::Card, LauncherPlace::Taskbar, LauncherPlace::Both];
const ICON_STYLE_V: &[IconStyle] = &[IconStyle::Filled, IconStyle::Fluent];
const TINT_V: &[WidgetTint] = &[WidgetTint::Neutral, WidgetTint::Album, WidgetTint::Accent, WidgetTint::Gradient, WidgetTint::Artwork];

pub(super) fn get(c: &Config, key: Key) -> i32 {
    match key {
        Key::ShowMedia => c.show_media as i32,
        Key::AlwaysShow => c.idle_visible() as i32,
        Key::TaskbarControls => c.taskbar_controls as i32,
        Key::ShowArtist => c.show_artist as i32,
        Key::SecondLine => idx(SECOND_V, c.second_line),
        Key::Indicator => c.playing_indicator as i32,
        Key::TaskbarProgress => c.taskbar_progress as i32,
        Key::TrackAnim => c.track_anim as i32,
        Key::IconAnim => c.icon_anim as i32,
        Key::IconStyle => idx(ICON_STYLE_V, c.icon_style),
        Key::CardViz => c.card_viz as i32,
        Key::CoverShape => idx(SHAPE_V, c.cover_shape),
        Key::CoverSize => idx(SIZE_V, c.cover_size),
        Key::TextSize => idx(SIZE_V, c.text_size),
        Key::WidgetPill => c.widget_pill as i32,
        Key::WidgetShape => idx(WIDGET_SHAPE_V, c.widget_shape),
        Key::WidgetTint => idx(TINT_V, c.widget_tint),
        Key::WidgetOpacity => c.widget_opacity,
        Key::WidgetIntensity => c.widget_intensity,
        Key::WidgetGlow => c.widget_glow as i32,
        Key::WidgetBorder => c.widget_border as i32,
        Key::WidgetDivider => c.widget_divider as i32,
        Key::TaskbarShuffle => c.taskbar_shuffle_repeat as i32,
        Key::TaskbarPlay => idx(TASKBAR_PLAY_V, c.taskbar_play),
        Key::WidgetControls => idx(CONTROL_V, c.widget_controls),
        Key::WidgetControlsRgb => rgb_of(&c.widget_controls_rgb) as i32,
        Key::WidgetSides => idx(SIDE_V, c.widget_sides),
        Key::WidgetSidesAlpha => c.widget_sides_alpha,
        Key::CardShuffle => idx(SHUFFLE_V, c.card_shuffle_repeat),
        Key::Marquee => c.marquee as i32,
        Key::TitleWidth => c.title_width,
        Key::Anchor => idx(ANCHOR_V, c.anchor),
        Key::Offset => c.offset,
        Key::WidgetDrag => c.widget_drag as i32,
        Key::CardStyle => idx(STYLE_V, c.card_style),
        Key::CardLayout => idx(LAYOUT_V, c.card_layout),
        Key::Theme => idx(THEME_V, c.theme),
        Key::Accent => idx(ACCENT_V, c.accent_source),
        Key::Corners => idx(ROUND_V, c.corners),
        Key::PlayShape => idx(PLAY_V, c.play_shape),
        Key::CardControls => idx(CONTROL_V, c.card_controls),
        Key::CardControlsRgb => rgb_of(&c.card_controls_rgb) as i32,
        Key::CardSides => idx(SIDE_V, c.card_sides),
        Key::CardSidesAlpha => c.card_sides_alpha,
        Key::CardSeek => c.card_seek as i32,
        Key::ShowVolume => c.show_volume as i32,
        Key::CardMixer => c.card_mixer as i32,
        Key::Autoclose => c.card_autoclose,
        Key::Launchers => c.card_launchers as i32,
        Key::LauncherPlace => idx(LAUNCHER_PLACE_V, c.launcher_place),
        Key::Popup => c.next_track_popup as i32,
        Key::PopupSecs => c.popup_secs,
        Key::ShowSource => match (c.show_source, c.source_name) {
            (false, _) => 2,
            (true, true) => 1,
            (true, false) => 0,
        },
        Key::CapsOsd => c.caps_lock_osd as i32,
        Key::NumOsd => c.num_lock_osd as i32,
        Key::OsdShowOff => c.osd_show_off as i32,
        Key::OsdPos => idx(OSD_POS_V, c.osd_position),
        Key::OsdOffX => c.osd_offset_x,
        Key::OsdOffY => c.osd_offset_y,
        Key::OsdShape => idx(OSD_SHAPE_V, c.osd_shape),
        Key::OsdSize => idx(OSD_SIZE_V, c.osd_size),
        Key::OsdTheme => idx(THEME_V, c.osd_theme),
        Key::OsdDuration => c.osd_duration,
        Key::OsdSwitch => c.osd_switch as i32,
        Key::OsdMaterial => idx(OSD_MATERIAL_V, c.osd_material),
        Key::OsdOpacity => c.osd_opacity,
        Key::OsdBlur => c.osd_blur,
        Key::OsdIcon => idx(OSD_ICON_V, c.osd_icon),
        Key::OsdAnim => idx(OSD_ANIM_V, c.osd_anim),
        Key::CardAnim => idx(CARD_ANIM_V, c.card_anim),
        Key::AnimSpeed => idx(ANIM_SPEED_V, c.anim_speed),
        Key::ShowViz => c.show_visualizer as i32,
        Key::Style => idx(VIZ_V, c.style),
        Key::Palette => idx(PALETTE_V, c.palette),
        Key::Bars => BARS.iter().position(|b| *b >= c.bars).unwrap_or(BARS.len() - 1) as i32,
        Key::Width => c.width,
        Key::Sens => c.sensitivity_db.round() as i32,
        Key::OnlyMedia => c.only_when_media as i32,
        Key::PlayerOnly => c.viz_player_only as i32,
        Key::Peaks => c.show_peaks as i32,
        Key::Autostart => AUTOSTART.with(|a| a.get()) as i32,
        Key::Fullscreen => c.hide_on_fullscreen as i32,
        Key::Language => idx(LANG_V, c.language),
        Key::AccentRgb => rgb_of(&c.accent_rgb) as i32,
        Key::CardShadow => idx(CARD_SHADOW_V, c.card_shadow),
        Key::CardGrain => c.card_grain as i32,
        Key::GlassBlur => c.glass_blur,
        Key::GlassTint => c.glass_tint,
        Key::ArtworkDim => c.artwork_dim,
        Key::BarShape => idx(BAR_SHAPE_V, c.bar_shape),
        Key::Look => idx(LOOK_V, c.look),
        Key::Reset | Key::About | Key::OsdTest | Key::Licenses | Key::LauncherApps | Key::ResetPos | Key::Advanced | Key::BrowserExt | Key::UpdateNow => 0,
        Key::Lyrics(k) => lyrics_page::get(c, k),
        Key::UpdateCheck => c.update_check as i32,
        Key::UpdateAuto => c.update_auto as i32,
        Key::UpdateBeta => c.update_beta as i32,
    }
}

pub(super) fn set(c: &mut Config, key: Key, v: i32) {
    let i = v.max(0) as usize;
    fn pick<T: Copy>(l: &[T], i: usize) -> T {
        l[i.min(l.len() - 1)]
    }
    match key {
        Key::ShowMedia => c.show_media = v != 0,
        Key::AlwaysShow => c.set_idle_visible(v != 0),
        Key::TaskbarControls => c.taskbar_controls = v != 0,
        Key::ShowArtist => c.show_artist = v != 0,
        Key::SecondLine => c.second_line = pick(SECOND_V, i),
        Key::Indicator => c.playing_indicator = v != 0,
        Key::TaskbarProgress => c.taskbar_progress = v != 0,
        Key::TrackAnim => c.track_anim = v != 0,
        Key::IconAnim => c.icon_anim = v != 0,
        Key::IconStyle => c.icon_style = pick(ICON_STYLE_V, i),
        Key::CardViz => c.card_viz = v != 0,
        Key::CoverShape => c.cover_shape = pick(SHAPE_V, i),
        Key::CoverSize => c.cover_size = pick(SIZE_V, i),
        Key::TextSize => c.text_size = pick(SIZE_V, i),
        Key::WidgetPill => c.widget_pill = v != 0,
        Key::WidgetShape => c.widget_shape = pick(WIDGET_SHAPE_V, i),
        Key::WidgetTint => c.widget_tint = pick(TINT_V, i),
        Key::WidgetOpacity => c.widget_opacity = v,
        Key::WidgetIntensity => c.widget_intensity = v,
        Key::WidgetGlow => c.widget_glow = v != 0,
        Key::WidgetBorder => c.widget_border = v != 0,
        Key::WidgetDivider => c.widget_divider = v != 0,
        Key::TaskbarShuffle => c.taskbar_shuffle_repeat = v != 0,
        Key::TaskbarPlay => c.taskbar_play = pick(TASKBAR_PLAY_V, i),
        Key::WidgetControls => c.widget_controls = pick(CONTROL_V, i),
        Key::WidgetControlsRgb => c.widget_controls_rgb = hex_of(v as u32),
        Key::WidgetSides => c.widget_sides = pick(SIDE_V, i),
        Key::WidgetSidesAlpha => c.widget_sides_alpha = v,
        Key::CardShuffle => c.card_shuffle_repeat = pick(SHUFFLE_V, i),
        Key::Marquee => c.marquee = v != 0,
        Key::TitleWidth => c.title_width = v,
        Key::Anchor => c.anchor = pick(ANCHOR_V, i),
        Key::Offset => c.offset = v,
        Key::WidgetDrag => c.widget_drag = v != 0,
        Key::CardStyle => c.card_style = pick(STYLE_V, i),
        Key::CardLayout => c.card_layout = pick(LAYOUT_V, i),
        Key::Theme => c.theme = pick(THEME_V, i),
        Key::Accent => c.accent_source = pick(ACCENT_V, i),
        Key::Corners => c.corners = pick(ROUND_V, i),
        Key::PlayShape => c.play_shape = pick(PLAY_V, i),
        Key::CardControls => c.card_controls = pick(CONTROL_V, i),
        Key::CardControlsRgb => c.card_controls_rgb = hex_of(v as u32),
        Key::CardSides => c.card_sides = pick(SIDE_V, i),
        Key::CardSidesAlpha => c.card_sides_alpha = v,
        Key::CardSeek => c.card_seek = v != 0,
        Key::ShowVolume => c.show_volume = v != 0,
        Key::CardMixer => c.card_mixer = v != 0,
        Key::Autoclose => c.card_autoclose = v,
        Key::Launchers => c.card_launchers = v != 0,
        Key::LauncherPlace => c.launcher_place = pick(LAUNCHER_PLACE_V, i),
        Key::Popup => c.next_track_popup = v != 0,
        Key::PopupSecs => c.popup_secs = v,
        Key::ShowSource => (c.show_source, c.source_name) = (v != 2, v == 1),
        Key::CapsOsd => c.caps_lock_osd = v != 0,
        Key::NumOsd => c.num_lock_osd = v != 0,
        Key::OsdShowOff => c.osd_show_off = v != 0,
        Key::OsdPos => c.osd_position = pick(OSD_POS_V, i),
        Key::OsdOffX => c.osd_offset_x = v,
        Key::OsdOffY => c.osd_offset_y = v,
        Key::OsdShape => c.osd_shape = pick(OSD_SHAPE_V, i),
        Key::OsdSize => c.osd_size = pick(OSD_SIZE_V, i),
        Key::OsdTheme => c.osd_theme = pick(THEME_V, i),
        Key::OsdDuration => c.osd_duration = v,
        Key::OsdSwitch => c.osd_switch = v != 0,
        Key::OsdMaterial => c.osd_material = pick(OSD_MATERIAL_V, i),
        Key::OsdOpacity => c.osd_opacity = v,
        Key::OsdBlur => c.osd_blur = v,
        Key::OsdIcon => c.osd_icon = pick(OSD_ICON_V, i),
        Key::OsdAnim => c.osd_anim = pick(OSD_ANIM_V, i),
        Key::CardAnim => c.card_anim = pick(CARD_ANIM_V, i),
        Key::AnimSpeed => c.anim_speed = pick(ANIM_SPEED_V, i),
        Key::ShowViz => c.show_visualizer = v != 0,
        Key::Style => c.style = pick(VIZ_V, i),
        Key::Palette => c.palette = pick(PALETTE_V, i),
        Key::Bars => c.bars = pick(BARS, i),
        Key::Width => c.width = v,
        Key::Sens => c.sensitivity_db = v as f32,
        Key::OnlyMedia => c.only_when_media = v != 0,
        Key::PlayerOnly => c.viz_player_only = v != 0,
        Key::Peaks => c.show_peaks = v != 0,
        Key::Fullscreen => c.hide_on_fullscreen = v != 0,
        Key::Language => {
            c.language = pick(LANG_V, i);
            crate::i18n::apply(c.language);
        }
        Key::AccentRgb => c.accent_rgb = hex_of(v as u32),
        Key::CardShadow => c.card_shadow = pick(CARD_SHADOW_V, i),
        Key::CardGrain => c.card_grain = v != 0,
        Key::GlassBlur => c.glass_blur = v,
        Key::GlassTint => c.glass_tint = v,
        Key::ArtworkDim => c.artwork_dim = v,
        Key::BarShape => c.bar_shape = pick(BAR_SHAPE_V, i),
        Key::Look => c.look = pick(LOOK_V, i),
        Key::Autostart
        | Key::Reset
        | Key::About
        | Key::OsdTest
        | Key::Licenses
        | Key::LauncherApps
        | Key::ResetPos
        | Key::Advanced
        | Key::BrowserExt
        | Key::UpdateNow => {}
        Key::Lyrics(k) => lyrics_page::set(c, k, v),
        Key::UpdateCheck => c.update_check = v != 0,
        Key::UpdateAuto => c.update_auto = v != 0,
        Key::UpdateBeta => c.update_beta = v != 0,
    }
}

/// Opções que só fazem sentido com outra ligada: devolve o motivo (texto da
/// dica) quando a opção está desativada. Desativada, ela aparece apagada e,
/// se for um interruptor, desligada.
pub(super) fn requirement(c: &Config, key: Key) -> Option<&'static str> {
    use Key::*;
    const MEDIA: &str = "Ligue \"Mostrar música na barra\" para usar esta opção";
    const CUSTOM: &str = "Escolha \"Personalizada\" em \"Cor dos controles\" para usar esta opção";
    const LAUNCH: &str = "Ligue \"Atalhos dos apps de música\" para usar esta opção";
    const CONTROLS: &str = "Os botões estão desligados: ligue \"Botões de controle na barra\" para usar esta opção";
    const PILL: &str = "Ligue \"Fundo em pílula\" para usar esta opção";
    const RICH: &str = "Escolha \"Gradiente da capa\" ou \"Capa desfocada\" em \"Cor do fundo\" para usar esta opção";
    const CLASSIC: &str = "Com o gradiente ou a capa desfocada, quem manda é \"Intensidade da cor\"";
    const ARTIST: &str = "Ligue \"Mostrar artista\" para escolher a segunda linha";
    const POPUP: &str = "Ligue \"Mostrar A seguir\" para usar esta opção";
    const OSD: &str = "Ligue o aviso de Caps Lock ou de Num Lock para usar esta opção";
    const BLUR: &str = "O desfoque só vale para o material Acrílico";
    const VIZ: &str = "Ligue \"Mostrar barras dinâmicas\" para usar esta opção";
    const ACCENT: &str = "Escolha \"Personalizada\" em \"Cor de destaque\" para usar esta opção";
    const GLASS: &str = "Só vale para o fundo \"Acrílico\" do card";
    const ARTWORK: &str = "Só vale para o fundo \"Capa desfocada\" do card";
    const WAVE: &str = "As pontas não valem para o estilo \"Onda\"";
    const NO_ANIM: &str = "Escolha uma animação em \"Abrir e fechar\" para usar esta opção";
    const INDICATOR: &str = "Com as barras de áudio ligadas, elas ficam no lugar do indicador";
    const DARK_ART: &str = "Com o fundo \"Capa desfocada\" o card é sempre escuro";
    const PEAKS: &str = "Os picos só aparecem no estilo \"Barras\"";
    const UPDATES: &str = "Ligue \"Procurar atualizações\" para usar esta opção";
    let osd_on = c.caps_lock_osd || c.num_lock_osd;
    match key {
        AlwaysShow | ShowArtist | SecondLine | Indicator | TaskbarProgress | TrackAnim | TaskbarControls | TaskbarShuffle | TaskbarPlay | WidgetControls
        | WidgetControlsRgb | WidgetSides | WidgetSidesAlpha | WidgetDivider | CoverShape | CoverSize | TextSize | Marquee | TitleWidth | WidgetPill
        | WidgetShape | WidgetTint | WidgetOpacity | WidgetIntensity | WidgetGlow | WidgetBorder
            if !c.show_media =>
        {
            Some(MEDIA)
        }
        TaskbarShuffle | TaskbarPlay | WidgetDivider | WidgetControls | WidgetControlsRgb | WidgetSides | WidgetSidesAlpha if !c.taskbar_controls => {
            Some(CONTROLS)
        }
        WidgetControlsRgb if c.widget_controls != ControlColor::Custom => Some(CUSTOM),
        CardControlsRgb if c.card_controls != ControlColor::Custom => Some(CUSTOM),
        WidgetShape | WidgetTint | WidgetOpacity | WidgetIntensity | WidgetGlow | WidgetBorder if !c.widget_pill => Some(PILL),
        WidgetIntensity | WidgetGlow if !c.widget_tint.is_rich() => Some(RICH),
        WidgetOpacity if c.widget_tint.is_rich() => Some(CLASSIC),
        SecondLine if !c.show_artist => Some(ARTIST),
        PopupSecs if !c.next_track_popup => Some(POPUP),
        LauncherPlace | LauncherApps if !c.card_launchers => Some(LAUNCH),
        OsdShowOff | OsdTest | OsdPos | OsdOffX | OsdOffY | OsdShape | OsdSize | OsdTheme | OsdDuration | OsdSwitch | OsdMaterial | OsdOpacity | OsdBlur
        | OsdIcon | OsdAnim
            if !osd_on =>
        {
            Some(OSD)
        }
        OsdBlur if c.osd_material != crate::config::OsdMaterial::Acrylic => Some(BLUR),
        Style | Palette | Bars | Width | Sens | OnlyMedia | Peaks | BarShape if !c.show_visualizer => Some(VIZ),
        BarShape if c.style == crate::config::Style::Wave => Some(WAVE),
        AccentRgb if c.accent_source != AccentSource::Custom => Some(ACCENT),
        GlassBlur | GlassTint if c.card_style != crate::config::CardStyle::Glass => Some(GLASS),
        ArtworkDim if c.card_style != crate::config::CardStyle::Artwork => Some(ARTWORK),
        Lyrics(k) => lyrics_page::requirement(c, k),
        AnimSpeed if c.card_anim == crate::config::CardAnim::None => Some(NO_ANIM),
        Indicator if c.show_visualizer => Some(INDICATOR),
        Theme if c.card_style == crate::config::CardStyle::Artwork => Some(DARK_ART),
        Peaks if c.style != crate::config::Style::Bars => Some(PEAKS),
        UpdateAuto if !c.update_check => Some(UPDATES),
        _ => None,
    }
}

/// Uma volta da miniatura da animação do card (s).
fn demo_len(cfg: &Config) -> f32 {
    let t = |open| CardMotion::time(open, cfg.card_anim, cfg.anim_speed, anim::Which::Card);
    DEMO_GAP + t(true) + DEMO_HOLD + t(false) + DEMO_GAP
}

/// Pose da miniatura `t` segundos depois de começar a volta: o mesmo movimento do
/// card, com o clique de abrir em `DEMO_GAP` e o de fechar quando ele já assentou
/// há `DEMO_HOLD`.
pub(super) fn demo_pose(cfg: &Config, t: f32, ctx: anim::Ctx) -> Pose {
    let (style, speed, which) = (cfg.card_anim, cfg.anim_speed, anim::Which::Card);
    let closing = DEMO_GAP + CardMotion::time(true, style, speed, which) + DEMO_HOLD;
    // No instante do clique, o card ainda não andou.
    if t <= DEMO_GAP {
        CardMotion::closed(style).pose(ctx)
    } else if t <= closing {
        CardMotion::at(true, t - DEMO_GAP, style, speed, which).pose(ctx)
    } else {
        CardMotion::at(false, t - closing, style, speed, which).pose(ctx)
    }
}

pub(super) fn value_label(kind: Kind, key: Key, v: i32) -> String {
    let Kind::Slider { unit, .. } = kind else { return String::new() };
    match key {
        Key::Sens | Key::Offset | Key::OsdOffX | Key::OsdOffY => format!("{v:+} {unit}"),
        Key::Lyrics(k) if lyrics_page::signed(k) => format!("{v:+} {unit}"),
        _ if unit == "%" => format!("{v}%"),
        Key::OsdDuration => format!("{},{} {unit}", v / 10, v % 10),
        _ => format!("{v} {unit}"),
    }
}

pub(super) fn chip_label(c: Chip) -> &'static str {
    match c {
        Chip::Play(0) => "Tocando",
        Chip::Play(1) => "Pausado",
        Chip::Play(_) => "Sem música",
        Chip::Light(true) => "Claro",
        Chip::Light(false) => "Escuro",
    }
}

/// Quanto dura a demonstração que a prévia faz quando a opção muda (s).
pub(super) fn demo_secs(key: Key, cfg: &Config) -> f32 {
    use lyrics_page::LK;
    match key {
        Key::AlwaysShow => 2.6,
        Key::TrackAnim => 1.3,
        Key::IconAnim => 1.0,
        Key::CardShuffle => 3.5,
        Key::Marquee | Key::TitleWidth => 6.0,
        Key::CardAnim | Key::AnimSpeed => demo_len(cfg),
        Key::Lyrics(LK::Locked) => 3.0,
        Key::Lyrics(LK::AnimatedBg) => 5.0,
        _ => 0.0,
    }
}

pub(super) fn lang_code() -> u8 {
    crate::i18n::lang() as u8
}

/// Grupos (abas) de uma página: (nome, primeiro item, fim).
pub(super) fn sections(page: &Page) -> Vec<(&'static str, usize, usize)> {
    let mut out: Vec<(&'static str, usize, usize)> = Vec::new();
    for (i, it) in page.items.iter().enumerate() {
        if let Section(n) = it {
            if let Some(last) = out.last_mut() {
                last.2 = i;
            }
            out.push((n, i + 1, page.items.len()));
        }
    }
    if out.is_empty() {
        out.push(("", 0, page.items.len()));
    }
    out
}

/// A página mostra os grupos em abas (o Início mostra todos, com título).
pub(super) fn uses_tabs(page: usize) -> bool {
    page != HOME && sections(&PAGES[page]).len() > 1
}

/// Prévia de um grupo: o "A seguir" e as barras de áudio têm a delas.
pub(super) fn section_preview(page: usize, section: &str) -> Preview {
    match section {
        "A seguir" if page != HOME => Preview::UpNext,
        "Barras de áudio" => Preview::Visualizer,
        _ => PAGES[page].preview,
    }
}

/// Prévia que mostra a opção (página, item): no Início, a do que ela liga.
pub(super) fn row_preview(page: usize, item: usize) -> Preview {
    use lyrics_page::LK;
    if page == HOME {
        return match &PAGES[page].items[item] {
            Row { key: Key::ShowMedia, .. } => Preview::Widget,
            Row { key: Key::ShowViz, .. } => Preview::Visualizer,
            Row { key: Key::Lyrics(LK::Show), .. } => Preview::Lyrics,
            Row { key: Key::CapsOsd, .. } => Preview::LockKeys,
            Row { key: Key::Popup, .. } => Preview::UpNext,
            Row { kind: Kind::Link(p), .. } => PAGES[*p].preview,
            _ => PAGES[page].preview,
        };
    }
    let sec = sections(&PAGES[page]).into_iter().find(|(_, a, b)| item >= *a && item < *b).map_or("", |s| s.0);
    section_preview(page, sec)
}

/// Texto do "Avançado": os títulos das linhas que ele guarda.
pub(super) fn adv_summary(page: usize, item: usize) -> String {
    let items = &PAGES[page].items[item + 1..];
    let titles: Vec<&str> =
        items.iter().take_while(|i| matches!(i, Row { .. })).filter_map(|i| if let Row { title, .. } = i { Some(tr(title)) } else { None }).collect();
    titles.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A miniatura é o card quadro a quadro: um card que recebe os mesmos cliques
    /// (abrir em `DEMO_GAP`, fechar depois de assentar e esperar `DEMO_HOLD`), a 60
    /// e a 144 quadros por segundo, está na mesma pose em cada quadro.
    #[test]
    fn previa_igual_ao_card() {
        let ctx = anim::Ctx { bar_below: true, travel: 180.0 };
        let styles = [CardAnim::Smooth, CardAnim::Slide, CardAnim::Rise, CardAnim::Drop, CardAnim::Pop, CardAnim::Zoom, CardAnim::Fade, CardAnim::None];
        for card_anim in styles {
            for anim_speed in [AnimSpeed::Fast, AnimSpeed::Normal, AnimSpeed::Slow] {
                let cfg = Config { card_anim, anim_speed, ..Config::default() };
                let closing = DEMO_GAP + CardMotion::time(true, card_anim, anim_speed, anim::Which::Card) + DEMO_HOLD;
                let len = demo_len(&cfg);
                // A volta começa e termina com o mesmo cartão fechado.
                assert_eq!(demo_pose(&cfg, 0.0, ctx), demo_pose(&cfg, len, ctx), "{card_anim:?}");
                for fps in [60.0f32, 144.0] {
                    // Os quadros do monitor, mais um em cada clique (o clique acorda o laço).
                    let mut times: Vec<f32> = (0..=(len * fps).ceil() as usize).map(|k| k as f32 / fps).chain([DEMO_GAP, closing]).collect();
                    times.sort_by(f32::total_cmp);
                    times.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
                    let mut card = CardMotion::default();
                    for w in times.windows(2) {
                        let (t0, t) = (w[0], w[1]);
                        let open = (DEMO_GAP..closing).contains(&t0);
                        card.step(open, t - t0, card_anim, anim_speed, anim::Which::Card);
                        let (p, q) = (card.pose(ctx), demo_pose(&cfg, t, ctx));
                        let hidden = |p: &Pose| p.alpha <= 0.003 || (p.clip && p.dy >= ctx.travel - 0.25);
                        let near = (p.dy - q.dy).abs() <= 0.25
                            && (p.scale - q.scale).abs() <= 1e-3
                            && (p.alpha - q.alpha).abs() <= 5e-3
                            && (p.glow - q.glow).abs() <= 0.02
                            && p.clip == q.clip
                            && p.origin == q.origin;
                        assert!(if card.visible() { near } else { hidden(&q) }, "{card_anim:?} {anim_speed:?} {fps} em {t}: card {p:?} prévia {q:?}");
                    }
                    assert!(!card.visible() && hidden_end(&cfg, len, ctx), "{card_anim:?} {anim_speed:?}: a volta não terminou fechada");
                }
            }
        }
    }

    fn hidden_end(cfg: &Config, len: f32, ctx: anim::Ctx) -> bool {
        let p = demo_pose(cfg, len, ctx);
        p.alpha <= 0.003 || (p.clip && p.dy >= ctx.travel - 0.25)
    }

    #[test]
    fn every_label_is_translated() {
        let mut missing = Vec::new();
        let mut check = |t: &'static str| {
            if !t.is_empty() && !t.chars().all(|c| c.is_ascii_digit()) && !crate::i18n::has(t) {
                missing.push(t);
            }
        };
        let off = Config { show_media: false, show_visualizer: false, caps_lock_osd: false, num_lock_osd: false, next_track_popup: false, ..Config::default() };
        let off2 = Config { taskbar_controls: false, widget_pill: false, show_artist: false, osd_material: OsdMaterial::Solid, ..Config::default() };
        let off3 = Config { widget_tint: WidgetTint::Gradient, style: Style::Wave, card_style: CardStyle::AlbumColor, ..Config::default() };
        let off4 = Config { show_visualizer: true, card_style: CardStyle::Artwork, style: Style::Mirror, ..Config::default() };
        for p in PAGES {
            check(p.name);
            check(p.subtitle);
            if let Some(h) = p.header {
                check(h);
            }
            for it in p.items {
                match it {
                    Section(n) => check(n),
                    Row { title, desc, kind, key, .. } => {
                        check(title);
                        check(desc);
                        match kind {
                            Kind::Segmented(o) | Kind::Choice(o) => o.iter().for_each(|t| check(t)),
                            Kind::Button(t) => check(t),
                            _ => {}
                        }
                        // As dicas de opção desativada também.
                        for c in [&off, &off2, &off3, &off4] {
                            if let Some(why) = requirement(c, *key) {
                                check(why);
                            }
                        }
                    }
                }
            }
        }
        check("Nenhum app de música encontrado");
        check("Clique e digite o código (ex.: FF6B9A)");
        for c in [Chip::Play(0), Chip::Play(1), Chip::Play(2), Chip::Light(true), Chip::Light(false)] {
            check(chip_label(c));
        }
        for t in [
            "O widget está desligado",
            "Sem música, o widget some da barra",
            "Exemplo: um player que não deixa mudar o aleatório e o repetir",
            "Desligado",
            "Desligada",
            "Onde aparece",
            "Onde fica",
            "Tela cheia",
            "PRÉVIA",
            "Buscar opção",
            "Resultados para",
            "Nada encontrado. Tente outra palavra",
            "Esc volta",
            "Configurações",
            "feito em Rust",
            "Principal",
            "Segundo monitor",
            "Terceiro monitor",
            "Quarto monitor",
        ] {
            check(t);
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "sem tradução: {missing:#?}");
    }

    #[test]
    fn requirements_follow_parents() {
        let c = Config { taskbar_controls: false, ..Config::default() };
        assert!(requirement(&c, Key::TaskbarShuffle).is_some());
        assert!(requirement(&c, Key::TaskbarPlay).is_some());
        assert!(requirement(&c, Key::WidgetDivider).is_some());
        let c = Config { taskbar_controls: true, show_media: true, ..Config::default() };
        assert!(requirement(&c, Key::TaskbarShuffle).is_none());
        let c = Config { show_media: false, ..Config::default() };
        assert!(requirement(&c, Key::TaskbarControls).is_some());
        assert!(requirement(&c, Key::Anchor).is_none());
    }

    /// Cada página com mais de um grupo vira abas; o Início mostra tudo.
    #[test]
    fn abas_por_grupo() {
        assert!(!uses_tabs(HOME));
        for (p, page) in PAGES.iter().enumerate().skip(1) {
            assert_eq!(uses_tabs(p), sections(page).len() > 1, "{}", page.name);
        }
        assert_eq!(section_preview(2, "A seguir"), Preview::UpNext);
    }
}
