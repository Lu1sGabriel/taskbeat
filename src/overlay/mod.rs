//! Janelas sobre a barra de tarefas:
//! - widget compacto (capa + título/artista; botões opcionais),
//! - card expandido ao clicar (todos os controles, progresso e volume),
//! - cartão "A seguir" (só quando o player troca de faixa sozinho),
//! - aviso animado de Caps Lock / Num Lock (opcional).
//!
//! O desenho fica em `ui`; aqui ficam estado, entrada, animação e janelas.
//! Janelas "layered" com alfa por pixel (UpdateLayeredWindow), topmost. O
//! widget não rouba foco; o card recebe foco para saber quando o usuário
//! clicou fora (WM_ACTIVATE). Thread própria com timer de alta resolução.

use crate::anim::{self, Ctx, Pose, Stage, Which};
use crate::audio::log;
use crate::card_motion::{self, CardMotion};
use crate::clock;
use crate::config::{Config, OsdAnim, OsdPosition};
use crate::dsp::{Analyzer, FFT_SIZE};
use crate::i18n::tr;
use crate::render::{self, Canvas, Colors, Image, RectF};
use crate::shared::{Launcher, MediaCmd, MediaInfo, MixCmd, Shared, WebCmd};
use crate::system;
use crate::taskbar::{self, Placement};
use crate::text::TextRenderer;
use crate::ui::{self, CLayout, DrawCtx, Hit, Interact, Playback, WLayout};
use crate::volume::Volume;
use crate::vsync::{Pacer, Target};
use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::COINIT_MULTITHREADED;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_CAPITAL, VK_ESCAPE, VK_NUMLOCK,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

mod acrylic;
mod flyout;
mod frame_loop;
mod input;
mod window;

pub(crate) use acrylic::*;
use frame_loop::*;
use window::*;

const WM_MOUSELEAVE: u32 = 0x02A3;
const ACTIVE_PERIOD_MS: i32 = 16;
const ANIM_PERIOD_MS: i32 = 33;
/// Com o ritmo do monitor ligado, o timer só serve de reserva (e para a
/// checagem periódica da posição da barra).
const FALLBACK_PERIOD_MS: i32 = 200;
/// Repouso: nada animando; só acompanha posição da barra e mudanças (4 fps).
const IDLE_PERIOD_MS: i32 = 250;
const SILENCE_HIDE_AFTER: Duration = Duration::from_millis(2500);

// ---------------------------------------------------------------- entrada

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Win {
    Widget,
    Flyout,
}

#[derive(Clone, Copy, Debug)]
enum Ev {
    /// (x, y) na janela e x na tela, na hora da mensagem.
    Move(f32, f32, i32),
    Leave,
    Down(f32, f32, i32),
    Up(f32, f32, i32),
    Wheel(i16),
    /// O card perdeu o foco; a janela que ganhou (0 se o Windows não disse).
    Deactivate(isize),
    Escape,
    /// Outra janela tomou a captura do mouse no meio de um arrasto (Alt+Tab,
    /// um aviso do sistema): sem o "soltar", o arrasto ficaria preso.
    CaptureLost,
}

impl Ev {
    /// O mesmo evento com o y `dy` mais para baixo.
    fn shifted(self, dy: f32) -> Ev {
        match self {
            Ev::Move(x, y, sx) => Ev::Move(x, y + dy, sx),
            Ev::Down(x, y, sx) => Ev::Down(x, y + dy, sx),
            Ev::Up(x, y, sx) => Ev::Up(x, y + dy, sx),
            e => e,
        }
    }
}

thread_local! {
    static EVENTS: RefCell<Vec<(Win, Ev)>> = const { RefCell::new(Vec::new()) };
    static TRACKING: Cell<[bool; 2]> = const { Cell::new([false, false]) };
    /// Teclas de bloqueio pressionadas (código virtual), vindas do hook.
    static LOCK_KEYS: RefCell<Vec<u16>> = const { RefCell::new(Vec::new()) };
    /// Estado "pressionada" para ignorar a repetição automática.
    static LOCK_DOWN: Cell<[bool; 2]> = const { Cell::new([false, false]) };
    /// O Windows avisou que tema/cor de destaque mudou (em vez de consultar sempre).
    static COLORS_DIRTY: Cell<bool> = const { Cell::new(false) };
    /// A ordem das janelas pode ter mudado (o widget mudou de posição na pilha
    /// ou outra janela ficou ativa): confere no próximo quadro se a barra de
    /// tarefas subiu por cima do widget.
    static Z_DIRTY: Cell<bool> = const { Cell::new(false) };
}

pub fn spawn(shared: Arc<Shared>) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("overlay".into())
        .spawn(move || {
            // SAFETY: primeira linha da thread; o `Overlay` é do `run`, que volta antes de ela cair.
            let _com = unsafe { crate::win::guard::ComInit::new(COINIT_MULTITHREADED) };
            if let Err(e) = run(shared) {
                log::warn(&format!("overlay terminou com erro: {e}"));
            }
        })
        .expect("thread do overlay")
}

/// Janela animada simples (card, "A seguir", aviso de teclas).
struct Layer {
    hwnd: HWND,
    surface: Option<Surface>,
    shown: bool,
    backdrop: Option<Backdrop>,
    /// Desde quando o cartão está num lugar diferente do fundo capturado.
    moved_at: Option<Instant>,
}

/// Valor "otimista": mostra o novo estado na hora, até o player confirmar (ou 2 s).
struct Pending<T: Copy + PartialEq> {
    v: Option<(T, Instant)>,
}

impl<T: Copy + PartialEq> Pending<T> {
    fn new() -> Self {
        Self { v: None }
    }
    fn set(&mut self, v: T) {
        self.v = Some((v, Instant::now()));
    }
    fn resolve(&mut self, actual: T) -> T {
        match self.v {
            Some((v, t)) if v != actual && t.elapsed() < Duration::from_secs(2) => v,
            _ => {
                self.v = None;
                actual
            }
        }
    }
}

// ---------------------------------------------------------------- estado

struct Overlay {
    shared: Arc<Shared>,
    hwnd: HWND,
    /// Barra de tarefas que é "dona" do widget (ver `attach_to_taskbar`).
    owner: Option<HWND>,
    timer: HANDLE,
    period: i32,
    /// Quadros no ritmo do monitor durante animações (None: só o timer).
    pacer: Option<Pacer>,
    /// Animação leve (letreiro, indicador): desenha a cada 2 quadros do monitor.
    half_rate: bool,
    pacer_skip: bool,
    last_pacer_frame: Instant,
    monitor: isize,
    surface: Option<Surface>,
    text: TextRenderer,
    analyzer: Analyzer,
    samples: Vec<f32>,
    cfg: Config,
    cfg_version: u64,
    colors: Colors,
    placement: Option<Placement>,
    panel: bool,
    viz: bool,
    volume: Volume,
    media: MediaInfo,
    seen_seq: u64,
    started: Instant,
    // card expandido
    flyout: Layer,
    flyout_open: bool,
    /// Abrindo, aberto ou fechando: as molas do movimento (ver `card_motion`).
    flyout_anim: CardMotion,
    /// O card desenhado parado, para escalar (estilos "Estourar" e "Zoom");
    /// só existe durante a animação.
    flyout_tmp: Vec<u32>,
    /// Linhas do topo do card escondidas atrás da barra (no topo da tela)
    /// enquanto ele desliza: a janela começa nelas, o mouse soma.
    flyout_src_y: i32,
    flyout_last_hover: Instant,
    /// Superfície do card na posição final (x, y, largura, altura), quando visível.
    flyout_box: Option<(i32, i32, i32, i32)>,
    /// Aviso rápido no card ("o player não deixa", "fila embaralhada") e desde quando.
    hint: Option<(Instant, &'static str)>,
    /// Último estado registrado de visibilidade (barra visível, painel, música).
    vis_log: Option<(Option<bool>, bool, bool)>,
    // "A seguir"
    popup: Layer,
    popup_start: Option<Instant>,
    /// Troca automática detectada; esperando a capa nova chegar (no máximo ~1,5 s).
    popup_wait: Option<Instant>,
    /// Posição final (x, y), sentido da entrada e a borda por trás da qual ele
    /// desliza (barra ou card aberto), fixados quando o cartão aparece.
    popup_pos: Option<(i32, i32, i32, i32)>,
    /// Como `flyout_tmp`, para o "A seguir".
    popup_tmp: Vec<u32>,
    // Caps/Num Lock
    osd: Layer,
    osd_start: Option<Instant>,
    /// (nome da tecla, é Num Lock, ligada)
    osd_key: (&'static str, bool, bool),
    /// Buffer reaproveitado para a animação de zoom do aviso.
    osd_tmp: Vec<u32>,
    lock_state: [bool; 2],
    hook: Option<HHOOK>,
    // entrada
    hover_w: Option<Hit>,
    hover_f: Option<Hit>,
    pressed: Option<(Win, Hit)>,
    drag: Option<Hit>,
    seek_preview: Option<f32>,
    /// `None` = nunca.
    last_input: Option<Instant>,
    play_pending: Pending<bool>,
    shuffle_pending: Pending<bool>,
    repeat_pending: Pending<u8>,
    seek_pending: Option<(f64, Instant)>,
    // áudio / visibilidade
    last_written: u64,
    last_audio: Instant,
    /// A ordem das janelas pode ter mudado (`Z_DIRTY`, tirado pelo laço).
    z_dirty: bool,
    /// Última conferência da ordem Z (`keep_on_top`).
    last_z: Option<Instant>,
    /// `None` = nunca (ou forçar o silêncio).
    last_sound: Option<Instant>,
    /// `None` = refazer o layout no próximo tick.
    last_layout: Option<Instant>,
    last_colors: Instant,
    last_frame: Instant,
    fade: f32,
    shown: bool,
    demo_popup: bool,
    demo_flyout: bool,
    demo_osd: bool,
    media_version: u64,
    position_version: u64,
    /// Assinatura do último quadro desenhado do widget (pula se nada mudou).
    last_sig: Option<WidgetSig>,
    /// Assinatura do último quadro desenhado do card (pula se nada mudou).
    flyout_sig: Option<FlyoutSig>,
    /// Troca de música no widget: música anterior e quando o texto/a capa mudaram.
    prev_media: MediaInfo,
    text_change: Option<Instant>,
    art_change: Option<Instant>,
    trimmed: bool,
    /// Animação dos ícones dos botões (widget e card).
    icons: ui::IconAnims,
    /// Atalhos dos apps de música à mostra (ordem e escolhas do usuário).
    apps: Arc<Vec<Launcher>>,
    /// Atalho do card apertado: (índice, x) — vira arrasto se o mouse andar.
    launch_press: Option<(u8, f32)>,
    /// Posição x do mouse arrastando um atalho.
    drag_x: f32,
    /// Widget apertado/arrastado pela barra.
    wdrag: Option<WidgetDrag>,
    /// A sessão não tem aleatório/repetir pelo Windows (navegador): os botões
    /// da página do player podem servir. E a última música para a qual eles
    /// foram procurados.
    web_needed: bool,
    web_probed: Option<(String, String)>,
    /// Mixer de volume do card: aberto (alvo) e quanto já abriu (0..1).
    mixer_open: bool,
    mixer_anim: f32,
    /// O que o usuário acabou de mudar no mixer, por app: vale por cima do que
    /// a thread do mixer publica até ela alcançar. Sem isso, arrastando, uma
    /// leitura de um instante antes voltava o slider ("vai e volta").
    mix_hold: Vec<MixHold>,
    /// App cujo slider do mixer está sendo arrastado.
    mix_drag: Option<String>,
    /// Barras como aparecem agora: sobem e descem suaves até o volume (e
    /// enchem ao abrir, esvaziam ao fechar).
    vol_fill: f32,
    mix_fill: Vec<(String, f32)>,
    /// Dica do botão sob o mouse no card: qual, desde quando e se já foi
    /// clicado (aí some até o mouse sair, como as dicas do Windows).
    tip: Option<(Hit, Instant, bool)>,
    /// Ordem das linhas do mixer enquanto ele está aberto: a da abertura, com
    /// os apps novos no fim. A thread reordena a lista a cada aviso do Windows
    /// (tocando primeiro); se as linhas trocassem de lugar com o mouse em
    /// cima, o slider, a roda e o mudo passariam a valer para outro app.
    mix_order: Vec<String>,
    /// O mixer como aparece, refeito só quando algo muda (a thread publicou,
    /// o usuário mexeu, a ordem mudou): o card não clona o estado por quadro.
    mix_view: crate::shared::MixerState,
    mix_view_key: Option<(u64, usize, usize)>,
    /// Lista do mixer rolada (px lógicos): alvo e como aparece (anima).
    mix_scroll_to: f32,
    mix_scroll: f32,
    /// Último x, y do mouse no card (a roda rola a lista do mixer embaixo dele).
    mouse_f: (f32, f32),
    /// Falhas ao trocar a saída de áudio já avisadas.
    out_failed_seen: u64,
    /// Último clique em aleatório/repetir de um player de navegador: apertar
    /// o botão da página às vezes dá o primeiro plano ao navegador por um
    /// instante (ele é devolvido em seguida), e isso não pode fechar o card.
    web_click: Option<Instant>,
    /// Card aberto e parado, só as mini barras mexendo: o ritmo leve (~30 fps)
    /// basta, e cada quadro refaz só a área delas. Quando foi o último.
    flyout_decorative: bool,
    bars_frame: Instant,
}

/// Volume e/ou mudo que o usuário mudou num app do mixer, e quando.
struct MixHold {
    key: String,
    volume: Option<f32>,
    muted: Option<bool>,
    at: Instant,
}

/// Arrasto do widget pela barra: começa ao apertar; vira arrasto quando o
/// mouse anda alguns pixels (antes disso, soltar é um clique normal).
#[derive(Clone, Copy, Debug)]
struct WidgetDrag {
    /// Mouse (x na tela) e widget (x) quando apertou.
    cursor0: i32,
    x0: i32,
    dx: i32,
    active: bool,
}

/// Tudo que muda a aparência do widget quando nada está animando.
#[derive(Clone, Copy, PartialEq, Debug)]
struct WidgetSig {
    media: u64,
    cfg: u64,
    colors: u64,
    place: (i32, i32, i32, i32),
    hover: Option<Hit>,
    pressed: Option<(Win, Hit)>,
    fade: u16,
    flyout_open: bool,
    playing: bool,
    /// Os botões da barra (o estado otimista deles expira sem evento).
    shuffle: bool,
    repeat: u8,
    progress_px: i32,
    /// Segundo atual quando a segunda linha mostra o tempo.
    clock: i64,
}

/// Tudo que muda a aparência do card aberto quando nada está animando.
#[derive(Clone, Copy, PartialEq, Debug)]
struct FlyoutSig {
    place: (i32, i32, i32, i32),
    media: u64,
    cfg: u64,
    colors: u64,
    hover: Option<Hit>,
    pressed: Option<(Win, Hit)>,
    drag: Option<Hit>,
    drag_x: i32,
    seek: Option<i32>,
    playing: bool,
    shuffle: bool,
    repeat: u8,
    /// Segundo da música (o tempo e a barra de progresso).
    clock: i64,
    volume: (u16, bool),
    /// Mixer: o que ele mostra e quanto está aberto.
    mixer: (u64, u16),
    /// Opacidade da dica do botão sob o mouse.
    tip: u8,
    /// Abrindo ou fechando. Muda no quadro em que o card assenta, para a pose parada
    /// ser desenhada: a mola para a até `eps` do alvo, e o último quadro em movimento
    /// ainda pode estar escalado ou quase opaco.
    anim: bool,
}
