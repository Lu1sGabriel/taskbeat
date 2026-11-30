//! Sobreposição de letra (Windows): janela fixa na tela, sempre por cima, no
//! estilo das sobreposições do Discord e da Steam. Mostra a letra
//! sincronizada, o player ou os dois (layouts em `lyrics_view.rs`), num dos
//! nove lugares prontos de um monitor ou onde o usuário soltar.
//!
//! - Destravada: arrasta pelo fundo; enquanto arrasta, os nove lugares
//!   aparecem tracejados no monitor e a janela gruda no mais perto (ímã).
//!   Travada: a posição fica presa e os botões continuam valendo. Opcional:
//!   travada, o clique atravessa a janela (WS_EX_TRANSPARENT), para jogos.
//! - Barrinha com o mouse em cima: travar, tela cheia e esconder.
//! - Ctrl+roda do mouse muda o tamanho; atalhos globais (padrão Win+Alt+L
//!   mostra/esconde; com Shift, trava/destrava).
//! - Thread própria, parada quando não há o que fazer: acorda na troca de
//!   linha (timer até a próxima), quando a música ou as opções mudam e com o
//!   mouse. Escondida, solta a superfície, o texto e a busca.
//!
//! Jogos em tela cheia exclusiva não deixam nada por cima (o Windows não
//! compõe outras janelas); em janela sem borda funciona.

use crate::audio::log;
use crate::config::Config;
use crate::lyrics::config::{Hotkey, Layout, LyricsConfig, Position, ZOOM_MAX, ZOOM_MIN};
use crate::lyrics::fetch::Fetcher;
use crate::lyrics::{self, Line, Lyrics, Track};
use crate::lyrics_view::{self as view, Geo, LHit, LyricFrame, View};
use crate::overlay::Surface;
use crate::render::{Colors, Image, RectF};
use crate::shared::{MediaCmd, MediaInfo, MixCmd, MixerState, Shared};
use crate::text::TextRenderer;
use crate::ui::{self, Hit, Interact, Playback};
use crate::volume::Volume;
use crate::vsync::{Pacer, Target};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::COINIT_MULTITHREADED;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

mod draw;
mod input;
mod window;

use input::*;
use window::*;

const WM_APP_CONFIG: u32 = WM_APP + 40;
const WM_APP_MEDIA: u32 = WM_APP + 41;
const WM_APP_LYRICS: u32 = WM_APP + 42;
const WM_APP_FRAME: u32 = WM_APP + 43;
const WM_APP_FG: u32 = WM_APP + 44;
const WM_APP_REFETCH: u32 = WM_APP + 45;
const WM_APP_FULL: u32 = WM_APP + 46;
const WM_APP_HIRES: u32 = WM_APP + 47;
const WM_MOUSELEAVE: u32 = 0x02A3;

/// Timers: a próxima linha, pedir a letra (a música parou de mudar), tentar
/// de novo depois de uma falha, o segundo do progresso, a dica do botão, o
/// fim do aviso e gravar o tamanho (Ctrl+roda).
const T_LINE: usize = 1;
const T_FETCH: usize = 2;
const T_RETRY: usize = 3;
const T_TICK: usize = 4;
const T_TIP: usize = 5;
const T_TOAST: usize = 6;
const T_SAVE: usize = 7;
/// Um clique em tocar ou um seek mostrados antes de o player confirmar: confere
/// quando o prazo deles acaba (antes, a releitura da música a cada 2 s levava).
const T_SETTLE: usize = 8;
const SETTLE_MS: u32 = 2100;

const HK_SHOW: i32 = 0x4C01;
const HK_LOCK: i32 = 0x4C02;

/// Troca de linha (a letra sobe e a ênfase passa para a próxima).
const LINE_ANIM: f32 = 0.30;
/// Troca de música (texto desliza, capa cruza).
const TRACK_ANIM: f32 = 0.45;
/// A letra que chega aparece em…
const LYRIC_FADE: f32 = 0.30;
/// A barrinha aparece/some.
const TOOLS_ANIM: f32 = 0.14;
/// Abre/fecha o mixer.
const MIXER_ANIM: f32 = 0.22;
/// Quanto o mouse fica parado no botão até a dica aparecer, e quanto o aviso dura.
const TIP_DELAY: f32 = 0.45;
const TOAST_SECS: f32 = 3.2;
/// Fundo animado da tela cheia: um quadro a cada… (≈ 12 fps: são manchas
/// grandes e desfocadas andando devagar; cada quadro reescreve a tela toda).
const BG_FRAME: Duration = Duration::from_millis(83);
/// Espera a música parar de mudar antes de pedir a letra.
const FETCH_DELAY_MS: u32 = 450;
/// Depois de uma falha (sem internet), tenta de novo.
const RETRY_MS: u32 = 60_000;
/// Quanto o valor mudado no mixer vale por cima do que a thread publica.
const MIX_HOLD: Duration = Duration::from_millis(1200);

// ---------------------------------------------------------------- controle de fora

static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();
/// Janela da thread (0 = não está rodando).
static WINDOW: AtomicIsize = AtomicIsize::new(0);
/// A thread está viva (mexido só com o lock: ninguém sobe duas).
static RUNNING: Mutex<bool> = Mutex::new(false);
/// Atalho que o Windows recusou (já é de outro programa): 0 = nenhum, senão
/// `hotkey_code` dele. Guarda qual foi para não valer para o escolhido depois.
static HOTKEY_REFUSED: AtomicU8 = AtomicU8::new(0);
/// Letra que a busca entregou: (chave da música, letra).
static FETCHED: Mutex<Option<(String, Lyrics)>> = Mutex::new(None);
/// Capa em alta resolução que chegou: (título, imagem).
static HIRES: Mutex<Option<(String, Image)>> = Mutex::new(None);

/// Guarda o estado compartilhado e sobe a thread se a sobreposição ou o atalho estiverem ligados.
pub fn init(shared: Arc<Shared>) {
    let lc = shared.config().lyrics;
    let _ = SHARED.set(shared);
    config_changed(&lc);
}

fn wanted(lc: &LyricsConfig) -> bool {
    lc.show || lc.hotkey != Hotkey::Off
}

/// As opções mudaram (chamado por `Shared::update_config` e `preview_config`):
/// sobe a thread se agora precisa, ou avisa a que está rodando.
pub fn config_changed(lc: &LyricsConfig) {
    let Some(shared) = SHARED.get() else { return };
    let mut running = RUNNING.lock().unwrap();
    if *running {
        post(WM_APP_CONFIG);
    } else if wanted(lc) {
        let shared = shared.clone();
        log::info(&format!("letra: subindo a thread (na tela: {}, atalho: {:?})", lc.show, lc.hotkey));
        match std::thread::Builder::new().name("lyrics".into()).spawn(move || run(shared)) {
            Ok(_) => *running = true,
            Err(e) => log::warn(&format!("letra: não deu para subir a thread: {e}")),
        }
    }
}

/// A música (ou a posição) mudou.
pub fn media_changed() {
    post(WM_APP_MEDIA);
}

/// Procura a letra de novo (cache limpo, pasta mudou).
pub fn refetch() {
    post(WM_APP_REFETCH);
}

/// Pedido de tela cheia que ainda não foi atendido (a thread pode estar subindo).
static FULL_REQ: AtomicBool = AtomicBool::new(false);

/// Abre a tela cheia (botão das configurações); liga a sobreposição se precisar.
pub fn open_fullscreen() {
    FULL_REQ.store(true, Ordering::Relaxed);
    if let Some(shared) = SHARED.get()
        && !shared.config().lyrics.show
    {
        shared.update_config(|c| c.lyrics.show = true);
    }
    post(WM_APP_FULL);
}

fn post(msg: u32) {
    let h = WINDOW.load(Ordering::Relaxed);
    if h != 0 {
        // SAFETY: postar vale de qualquer thread e só leva números. A janela pode ter
        // acabado de fechar (WINDOW lido sem lock): aí é um erro da API, ignorado.
        unsafe {
            let _ = PostMessageW(Some(HWND(h as _)), msg, WPARAM(0), LPARAM(0));
        }
    }
}

/// Nome do atalho escolhido (`lock`: o de travar/destravar).
pub fn hotkey_label(hk: Hotkey, lock: bool) -> Option<&'static str> {
    Some(match (hk, lock) {
        (Hotkey::WinAltL, false) => "Win+Alt+L",
        (Hotkey::WinAltL, true) => "Win+Alt+Shift+L",
        (Hotkey::CtrlAltL, false) => "Ctrl+Alt+L",
        (Hotkey::CtrlAltL, true) => "Ctrl+Alt+Shift+L",
        (Hotkey::CtrlShiftL, false) => "Ctrl+Shift+L",
        (Hotkey::CtrlShiftL, true) => "Ctrl+Shift+Alt+L",
        (Hotkey::Off, _) => return None,
    })
}

fn hotkey_code(hk: Hotkey) -> u8 {
    match hk {
        Hotkey::Off => 0,
        Hotkey::WinAltL => 1,
        Hotkey::CtrlAltL => 2,
        Hotkey::CtrlShiftL => 3,
    }
}

/// O Windows recusou o atalho `hk` (outro programa já usa a combinação)?
pub fn hotkey_refused(hk: Hotkey) -> bool {
    hk != Hotkey::Off && HOTKEY_REFUSED.load(Ordering::Relaxed) == hotkey_code(hk)
}

/// O atalho de mostrar/esconder que funciona agora (`None`: desligado ou recusado).
pub fn working_hotkey(hk: Hotkey) -> Option<&'static str> {
    hotkey_label(hk, false).filter(|_| !hotkey_refused(hk))
}

/// Nome de cada lugar pronto (guias do arrasto, configurações).
pub fn position_name(p: Position) -> &'static str {
    match p {
        Position::TopLeft => "Canto superior esquerdo",
        Position::Top => "Topo, no meio",
        Position::TopRight => "Canto superior direito",
        Position::Left => "Esquerda, no meio",
        Position::Center => "Centro",
        Position::Right => "Direita, no meio",
        Position::BottomLeft => "Canto inferior esquerdo",
        Position::Bottom => "Embaixo, no meio",
        Position::BottomRight => "Canto inferior direito",
        Position::Free => "Livre",
    }
}

// ---------------------------------------------------------------- janela

#[derive(Clone, Copy, Debug)]
enum Ev {
    App(u32),
    Hotkey(i32),
    Timer(usize),
    Move(f32, f32),
    Leave,
    Down(f32, f32),
    Up(f32, f32),
    Wheel(i16),
    Key(u32),
    CaptureLost,
    Display,
}

thread_local! {
    static EVENTS: RefCell<Vec<Ev>> = const { RefCell::new(Vec::new()) };
    static TRACKING: Cell<bool> = const { Cell::new(false) };
    /// Na tela cheia a janela pode ser ativada (para o Esc chegar).
    static ACTIVATE: Cell<bool> = const { Cell::new(false) };
    /// Cursor sob o mouse (mover, mão nos botões).
    static CURSOR: Cell<u8> = const { Cell::new(0) };
}

fn push(ev: Ev) {
    EVENTS.with(|e| e.borrow_mut().push(ev));
}

#[derive(Clone, Copy, Debug)]
struct Mon {
    handle: HMONITOR,
    rc: RECT,
    work: RECT,
}

/// Arrasto da janela pelo fundo.
#[derive(Clone, Copy, Debug)]
struct Drag {
    cursor0: POINT,
    pos0: (i32, i32),
    moved: bool,
    /// Grudou num lugar pronto: (índice do monitor, lugar).
    snap: Option<(usize, Position)>,
    /// Monitor (índice) sob o mouse.
    mon: usize,
}

/// Arrasto de uma borda (muda a largura e/ou a altura).
#[derive(Clone, Copy, Debug)]
struct Resize {
    /// Bordas presas ao mouse (`view::EDGE_*`); as opostas ficam paradas.
    edge: u8,
    cursor0: POINT,
    /// O painel na tela quando começou (px).
    card0: RectF,
    moved: bool,
}

/// Guias do arrasto (os nove lugares tracejados no monitor).
struct Guides {
    hwnd: HWND,
    surface: Option<Surface>,
    shown: bool,
    /// O que está desenhado: monitor, lugar destacado e tamanho do painel.
    key: Option<(usize, Option<Position>, i32, i32)>,
}

/// Volume ou mudo que o usuário mudou num app do mixer, e quando.
struct MixHold {
    key: String,
    volume: Option<f32>,
    muted: Option<bool>,
    at: Instant,
}

struct St {
    shared: Arc<Shared>,
    hwnd: HWND,
    cfg: Config,
    cfg_version: u64,
    card_cfg: Config,
    colors: Colors,
    media: MediaInfo,
    media_version: u64,
    position_version: u64,
    // letra
    track: Track,
    track_key: String,
    lyrics: Lyrics,
    lines: Vec<Line>,
    fetcher: Option<Fetcher>,
    /// A música mudou e a letra ainda não foi pedida (a janela estava escondida).
    fetch_due: bool,
    /// Linha atual (-1: antes da primeira / sem letra sincronizada).
    cur: i32,
    /// Troca de linha: de onde o foco vem e quando começou.
    anim: Option<(f32, Instant)>,
    scroll: f32,
    /// A letra chegou (aparece suave) e a música trocou (música anterior).
    lyr_at: Option<Instant>,
    change: Option<(Instant, MediaInfo)>,
    // janela
    visible: bool,
    surface: Option<Surface>,
    tr: Option<TextRenderer>,
    pacer: Option<Pacer>,
    geo: Geo,
    pos: (i32, i32),
    /// Escala do monitor e a usada (com o tamanho escolhido; na tela cheia, a do monitor).
    dpi: f32,
    scale: f32,
    mon: Option<Mon>,
    fullscreen: bool,
    /// Tela cheia: relógio do fundo animado (só anda tocando) e o último quadro dele.
    /// Relógio do fundo animado. `f64`: em `f32` passa a andar aos trancos depois
    /// de ~36 h em tela cheia (B15).
    bg_clock: f64,
    /// O fundo animado desta janela (solto com ela escondida e ao sair da tela cheia).
    bg: crate::lyrics_bg::BgCache,
    bg_frame: Instant,
    /// Capa em alta resolução (tela cheia), da música com este título.
    hires: Option<(String, Arc<Image>)>,
    hires_asked: Option<String>,
    /// Um app em tela cheia está na frente, no mesmo monitor (opção "esconder").
    covered: bool,
    hook: Option<HWINEVENTHOOK>,
    hotkey: Option<Hotkey>,
    ex_style: u32,
    guides: Guides,
    // volume e mixer (layouts com player)
    volume: Option<Volume>,
    vol_drag: bool,
    mixer_open: bool,
    mixer_anim: f32,
    mix_scroll: f32,
    mix_hold: Vec<MixHold>,
    mix_drag: Option<(usize, String)>,
    mix_order: Vec<String>,
    // entrada
    hover: Option<LHit>,
    pressed: Option<LHit>,
    drag: Option<Drag>,
    /// Arrastando uma borda, e a borda sob o mouse agora (`view::EDGE_*`).
    resize: Option<Resize>,
    edge_hover: u8,
    seek: Option<f32>,
    seek_sent: Option<(f64, Instant)>,
    play_override: Option<(bool, Instant)>,
    tools: f32,
    last_step: Instant,
    icons: ui::IconAnims,
    /// Assinatura do último quadro (pula quadros iguais do relógio).
    last_sig: Option<(i64, u64)>,
    /// Botão da barrinha sob o mouse e desde quando (a dica aparece depois).
    tip: Option<(LHit, Instant)>,
    /// Aviso rápido (travou/destravou, tamanho) e quando apareceu.
    toast: Option<(String, Instant)>,
}

impl St {
    fn lc(&self) -> &LyricsConfig {
        &self.cfg.lyrics
    }

    /// Volume na janela (compacto ou player, com a opção ligada).
    fn has_volume(&self) -> bool {
        !self.fullscreen && self.lc().volume && matches!(self.lc().layout, Layout::Compact | Layout::Player | Layout::PlayerLyrics)
    }

    fn has_player(&self) -> bool {
        !self.fullscreen && matches!(self.lc().layout, Layout::Player | Layout::PlayerLyrics)
    }

    /// Trata o que chegou; `false` = a thread deve sair.
    fn pump(&mut self) -> bool {
        let events = EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()));
        for ev in events {
            match ev {
                Ev::App(WM_APP_CONFIG) => {
                    if !self.reload_config() {
                        return false;
                    }
                }
                Ev::App(WM_APP_MEDIA) => self.reload_media(),
                Ev::App(WM_APP_LYRICS) => self.lyrics_arrived(),
                Ev::App(WM_APP_FRAME) => {
                    if let Some(p) = &self.pacer {
                        p.ack();
                    }
                }
                Ev::App(WM_APP_FG) => self.foreground_changed(),
                Ev::App(WM_APP_REFETCH) => {
                    self.track_key.clear();
                    self.reload_media_force();
                }
                Ev::App(WM_APP_FULL) => {
                    if FULL_REQ.swap(false, Ordering::Relaxed) {
                        self.set_fullscreen(true);
                    }
                }
                Ev::App(WM_APP_HIRES) => self.hires_arrived(),
                Ev::App(_) => {}
                Ev::Hotkey(id) => self.hotkey(id),
                Ev::Timer(T_LINE) => self.update_line(true),
                Ev::Timer(T_FETCH) => self.fetch_now(),
                Ev::Timer(T_RETRY) => {
                    self.kill(T_RETRY);
                    if self.lyrics == Lyrics::Failed {
                        self.fetch_due = true;
                        self.fetch_now();
                    }
                }
                Ev::Timer(T_SETTLE) => {
                    self.kill(T_SETTLE);
                    self.reload_media_force();
                    self.last_sig = None;
                }
                Ev::Timer(T_SAVE) => {
                    self.kill(T_SAVE);
                    self.shared.save_config();
                }
                Ev::Timer(id @ (T_TIP | T_TOAST)) => {
                    self.kill(id);
                    self.last_sig = None;
                }
                Ev::Timer(_) => {}
                Ev::Display => {
                    self.relayout();
                    self.last_sig = None;
                }
                ev => self.input(ev),
            }
        }
        self.render();
        true
    }

    // ------------------------------------------------------------ opções e música

    /// Relê as opções. `false`: não precisa mais da thread (ela sai).
    fn reload_config(&mut self) -> bool {
        let v = self.shared.config_version.load(Ordering::Relaxed);
        if v == self.cfg_version {
            return true;
        }
        self.cfg_version = v;
        let old = self.cfg.lyrics.clone();
        self.cfg = self.shared.config();
        if !wanted(self.lc()) {
            // Sai com o lock: quem quiser subir a thread de novo espera e vê que ela saiu.
            let mut running = RUNNING.lock().unwrap();
            if !wanted(&self.shared.config().lyrics) {
                WINDOW.store(0, Ordering::Relaxed);
                *running = false;
                return false;
            }
        }
        self.card_cfg = view::card_config(&self.cfg, self.lc());
        self.colors = crate::system::colors(self.cfg.palette);
        self.register_hotkeys();
        // Monitor, tamanho e trava podem ter mudado (soltou em outro monitor,
        // Ctrl+roda, as configurações): sem isto a janela já à vista
        // continuava calculando o lugar no monitor antigo.
        if self.visible {
            self.relayout();
        }
        if old.online != self.lc().online && matches!(self.lyrics, Lyrics::Offline | Lyrics::Failed) {
            self.track_key.clear();
        }
        if old.layout != self.lc().layout {
            self.scroll = 0.0;
        }
        if !self.lc().mixer || !matches!(self.lc().layout, Layout::Player | Layout::PlayerLyrics) {
            self.set_mixer(false);
        }
        // Travou ou destravou: um aviso curto do que mudou e de como voltar.
        if old.locked != self.lc().locked && old.show && self.lc().show {
            let msg = self.lock_toast();
            self.show_toast(msg);
        }
        self.last_sig = None;
        self.reload_media_force();
        true
    }

    fn reload_media(&mut self) {
        let v = self.shared.media_version.load(Ordering::Relaxed);
        let pv = self.shared.position_version.load(Ordering::Relaxed);
        if v == self.media_version {
            // Só a posição mudou de rumo (seek): a linha atual segue o novo tempo.
            if pv != self.position_version {
                self.position_version = pv;
                {
                    let m = self.shared.media.lock().unwrap();
                    (self.media.pos, self.media.pos_at, self.media.dur, self.media.can_seek) = (m.pos, m.pos_at, m.dur, m.can_seek);
                }
                self.track.dur = self.media.dur;
                // O timer da próxima linha foi marcado para o tempo antigo.
                self.update_line(true);
                self.schedule_tick();
            }
            // A extensão do navegador pode ter contado a capa grande agora.
            if self.fullscreen {
                self.ask_hires();
            }
            return;
        }
        self.reload_media_force();
    }

    fn reload_media_force(&mut self) {
        self.media_version = self.shared.media_version.load(Ordering::Relaxed);
        self.position_version = self.shared.position_version.load(Ordering::Relaxed);
        let mut new = self.shared.media.lock().unwrap().clone();
        // Aleatório e repetir que só a extensão do navegador alcança (como no widget).
        self.shared.web.lock().unwrap().merge_into(&mut new);
        let old = std::mem::replace(&mut self.media, new);
        let track = Track { artist: self.media.artist.clone(), title: self.media.title.clone(), album: self.media.album.clone(), dur: self.media.dur };
        let key = track.key();
        if key != self.track_key {
            // Troca de música animada (com a anterior à vista e a opção do widget ligada).
            let had = !self.track_key.is_empty() && old.present();
            self.change = (had && self.visible && self.cfg.track_anim).then(|| (Instant::now(), old));
            self.track_key = key;
            self.track = track;
            self.lyrics = Lyrics::Loading;
            self.lines.clear();
            self.cur = -1;
            self.anim = None;
            self.scroll = 0.0;
            self.lyr_at = None;
            self.hires = None;
            self.kill(T_RETRY);
            if self.media.title.trim().is_empty() {
                self.lyrics = Lyrics::NotFound;
                self.kill(T_FETCH);
            } else {
                self.fetch_due = true;
                self.set_timer(T_FETCH, FETCH_DELAY_MS);
            }
            self.last_sig = None;
        } else {
            // A duração costuma chegar depois do título.
            self.track.dur = self.media.dur;
        }
        if let Some((p, t)) = self.play_override
            && (p == self.media.playing || t.elapsed() > Duration::from_secs(2))
        {
            self.play_override = None;
        }
        if self.fullscreen {
            self.ask_hires();
        }
        self.update_visibility();
        self.update_line(true);
        self.schedule_tick();
    }

    /// Pede a letra da música atual (só com a janela à vista e um layout com letra).
    fn fetch_now(&mut self) {
        self.kill(T_FETCH);
        if !self.fetch_due {
            return;
        }
        if !self.visible || !self.lc().layout.has_lyrics() && !self.fullscreen {
            return;
        }
        if self.track.title.trim().is_empty() {
            return;
        }
        if self.fetcher.is_none() {
            let hwnd = self.hwnd.0 as isize;
            self.fetcher = Fetcher::spawn(lyrics::fetch::http_transport, move |key, l| {
                *FETCHED.lock().unwrap() = Some((key, l));
                // SAFETY: roda na thread da busca, e postar vale entre threads. A letra
                // vai por FETCHED, não na mensagem; a janela já fechada é um erro.
                unsafe {
                    let _ = PostMessageW(Some(HWND(hwnd as _)), WM_APP_LYRICS, WPARAM(0), LPARAM(0));
                }
            });
        }
        if let Some(f) = &self.fetcher {
            self.fetch_due = false;
            f.request(self.track.clone(), self.lc().online);
        }
    }

    fn lyrics_arrived(&mut self) {
        let Some((key, l)) = FETCHED.lock().unwrap().take() else { return };
        if key != self.track_key {
            return;
        }
        if l == Lyrics::Failed {
            self.set_timer(T_RETRY, RETRY_MS);
        }
        self.lines = match &l {
            Lyrics::Synced(lines) => lyrics::with_gaps(lines),
            _ => Vec::new(),
        };
        self.lyrics = l;
        self.lyr_at = Some(Instant::now());
        self.cur = -2;
        self.anim = None;
        self.last_sig = None;
        self.update_line(false);
    }

    /// Tela cheia: pede a capa da música em alta resolução (numa thread à parte).
    fn ask_hires(&mut self) {
        let title = self.media.title.clone();
        if title.is_empty() || self.hires.as_ref().is_some_and(|(t, _)| *t == title) || self.hires_asked.as_ref() == Some(&title) {
            return;
        }
        // YouTube Music no navegador: o Windows só tem a capa em 120 px; a
        // extensão manda o endereço dela em 1200 px.
        let web = crate::webext::lookup(&self.media.aumid, &title).map(|p| p.art).filter(|a| !a.is_empty());
        self.hires_asked = Some(title.clone());
        let hwnd = self.hwnd.0 as isize;
        let _ = std::thread::Builder::new().name("lyrics-cover".into()).spawn(move || {
            // SAFETY: primeira linha da thread; o WIC da capa é local do `cover::fetch`.
            let _com = unsafe { crate::win::guard::ComInit::new(COINIT_MULTITHREADED) };
            let from_web = web.as_deref().and_then(|u| crate::cover::fetch(u, 1600)).map(|img| (title, img));
            if let Some(c) = from_web.or_else(|| crate::media::current_cover(1600)) {
                *HIRES.lock().unwrap() = Some(c);
                // SAFETY: da thread da capa, a mensagem só avisa (a imagem ficou em
                // HIRES). O HWND pode ter morrido durante o download: erro da API.
                unsafe {
                    let _ = PostMessageW(Some(HWND(hwnd as _)), WM_APP_HIRES, WPARAM(0), LPARAM(0));
                }
            }
        });
    }

    fn hires_arrived(&mut self) {
        let Some((title, img)) = HIRES.lock().unwrap().take() else { return };
        self.hires_asked = None;
        // Só vale se for maior que a do card e da música que está tocando.
        let small = self.media.art.as_ref().map(|a| a.w).unwrap_or(0);
        if title == self.media.title && img.w > small {
            self.hires = Some((title, Arc::new(img)));
            self.last_sig = None;
        }
    }

    /// Posição da música agora, com o ajuste de tempo.
    fn position(&self) -> f64 {
        let mut pos = self.media.position_now();
        if let Some((p, t)) = self.seek_sent
            && t.elapsed() < Duration::from_millis(1500)
        {
            pos = p + if self.media.playing { t.elapsed().as_secs_f64() } else { 0.0 };
        }
        pos + self.lc().offset_ms as f64 / 1000.0
    }

    /// Acha a linha atual e marca o timer até a próxima troca.
    fn update_line(&mut self, animate: bool) {
        self.kill(T_LINE);
        if !matches!(self.lyrics, Lyrics::Synced(_)) || self.lines.is_empty() {
            self.cur = -1;
            return;
        }
        let t = self.position();
        let new = lyrics::line_at(&self.lines, t).map(|i| i as i32).unwrap_or(-1);
        if new != self.cur {
            let from = self.focus();
            // Anima só a troca de uma linha para a seguinte (pulo = busca na música).
            self.anim = (animate && self.visible && self.cur >= -1 && new == self.cur + 1).then(|| (from, Instant::now()));
            self.cur = new;
            self.last_sig = None;
        }
        if self.media.playing
            && self.visible
            && let Some(next) = lyrics::next_change(&self.lines, t)
        {
            // Acorda um pouquinho antes (o timer do Windows atrasa até ~16 ms).
            let ms = ((next - t) * 1000.0 - 8.0).ceil().clamp(5.0, 3_600_000.0) as u32;
            self.set_timer(T_LINE, ms);
        }
    }

    /// Foco agora (contínuo durante a troca de linha).
    fn focus(&self) -> f32 {
        match self.anim {
            Some((from, t0)) => {
                let u = (t0.elapsed().as_secs_f32() / LINE_ANIM).min(1.0);
                from + (self.cur as f32 - from) * ui::ease_out_cubic(u)
            }
            None => self.cur as f32,
        }
    }

    /// Relógio do progresso (compacto, player, tela cheia): um quadro por segundo tocando.
    fn schedule_tick(&mut self) {
        let shows_time = self.fullscreen || matches!(self.lc().layout, Layout::Compact | Layout::Player | Layout::PlayerLyrics);
        if self.visible && self.media.playing && shows_time {
            self.set_timer(T_TICK, 1000);
        } else if self.visible && (self.has_volume() || self.mixer_open) {
            // Pausada: o volume e o mixer mostrados ainda mudam por fora (o
            // quadro igual é pulado pela assinatura).
            self.set_timer(T_TICK, 2000);
        } else {
            self.kill(T_TICK);
        }
    }

    fn lock_toast(&self) -> String {
        use crate::i18n::tr;
        let lc = self.lc();
        let key = hotkey_label(lc.hotkey, true).filter(|_| !hotkey_refused(lc.hotkey));
        match (lc.locked, lc.click_through, key) {
            (true, true, Some(k)) => tr("Travada · o clique passa direto · {} destrava").replace("{}", k),
            (true, true, None) => tr("Travada · o clique passa direto · destrave pelo menu da bandeja").to_string(),
            (true, false, _) => tr("Posição travada").to_string(),
            (false, _, _) => tr("Destravada · arraste para mover").to_string(),
        }
    }

    fn show_toast(&mut self, msg: String) {
        self.toast = Some((msg, Instant::now()));
        // Acorda para o fim (some sozinho).
        self.set_timer(T_TOAST, ((TOAST_SECS - 0.4) * 1000.0) as u32);
        self.last_sig = None;
    }

    /// Texto da dica do botão da barrinha.
    fn tip_text(&self, h: LHit) -> String {
        use crate::i18n::tr;
        let lc = self.lc();
        match h {
            LHit::Lock => {
                let what = if lc.locked { tr("Destravar a posição") } else { tr("Travar a posição") };
                match hotkey_label(lc.hotkey, true).filter(|_| !hotkey_refused(lc.hotkey)) {
                    Some(k) => format!("{what} ({k})"),
                    None => what.to_string(),
                }
            }
            LHit::Compact if lc.layout == Layout::Compact => tr("Expandir").to_string(),
            LHit::Compact => tr("Compactar").to_string(),
            LHit::Full => tr("Tela cheia (Esc volta)").to_string(),
            LHit::Close => match working_hotkey(lc.hotkey) {
                Some(k) => format!("{} · {}", tr("Esconder"), tr("{} mostra de novo").replace("{}", k)),
                None => tr("Esconder").to_string(),
            },
            _ => String::new(),
        }
    }

    // ------------------------------------------------------------ volume e mixer

    fn set_mixer(&mut self, open: bool) {
        if open != self.mixer_open {
            self.mixer_open = open;
            self.mix_scroll = 0.0;
            self.mix_drag = None;
            self.shared.send_mixer(if open { MixCmd::Open } else { MixCmd::Close });
            if !open {
                self.mix_order.clear();
            }
            self.schedule_tick();
            self.last_sig = None;
        }
    }

    /// O mixer como aparece: o publicado pela thread, com o que o usuário
    /// acabou de mudar por cima, na ordem da abertura (os sons do sistema em cima).
    fn mixer_view(&mut self) -> MixerState {
        let mut st = self.shared.mixer.lock().unwrap().clone();
        self.mix_hold.retain(|h| h.at.elapsed() < MIX_HOLD);
        for a in &mut st.apps {
            if let Some(h) = self.mix_hold.iter().find(|h| h.key == a.key) {
                a.volume = h.volume.unwrap_or(a.volume);
                a.muted = h.muted.unwrap_or(a.muted);
            }
        }
        if self.mixer_open {
            self.mix_order.retain(|k| st.apps.iter().any(|a| a.key == *k));
            for a in &st.apps {
                if !self.mix_order.contains(&a.key) {
                    self.mix_order.push(a.key.clone());
                }
            }
        }
        let order = &self.mix_order;
        st.apps.sort_by_key(|a| (!a.system, order.iter().position(|k| *k == a.key).unwrap_or(usize::MAX)));
        st
    }

    fn set_mix(&mut self, key: &str, volume: Option<f32>, mute: Option<bool>) {
        let muted_now = self.shared.mixer.lock().unwrap().apps.iter().find(|a| a.key == key).map(|a| a.muted).unwrap_or(false);
        let i = match self.mix_hold.iter().position(|h| h.key == key) {
            Some(i) => i,
            None => {
                self.mix_hold.push(MixHold { key: key.to_string(), volume: None, muted: None, at: Instant::now() });
                self.mix_hold.len() - 1
            }
        };
        let h = &mut self.mix_hold[i];
        h.at = Instant::now();
        if let Some(v) = volume {
            let v = v.clamp(0.0, 1.0);
            h.volume = Some(v);
            self.shared.send_mixer(MixCmd::Volume(key.to_string(), v));
            // Mexer no volume tira o mudo, como no Mixer de Volume do Windows.
            if muted_now && v > 0.0 && mute.is_none() {
                h.muted = Some(false);
                self.shared.send_mixer(MixCmd::Mute(key.to_string(), false));
            }
        }
        if let Some(m) = mute {
            h.muted = Some(m);
            self.shared.send_mixer(MixCmd::Mute(key.to_string(), m));
        }
        self.last_sig = None;
    }

    /// Lista das saídas de áudio (embaixo do nome da saída no mixer); a escolhida vira a padrão.
    fn pick_output(&mut self) {
        let Some(l) = self.geo.cl.clone() else { return };
        let mv = self.mixer_view();
        if mv.devices.is_empty() {
            return;
        }
        let d = l.mixer_dev;
        let at =
            RECT { left: self.pos.0 + d.x as i32, top: self.pos.1 + d.y as i32, right: self.pos.0 + d.right() as i32, bottom: self.pos.1 + d.bottom() as i32 };
        let th = view::theme(&self.card_cfg, self.lc(), &self.colors, &self.media);
        let entries: Vec<crate::menu::Entry> =
            mv.devices.iter().enumerate().map(|(k, o)| crate::menu::Entry::radio(k as u32 + 1, &o.name, o.id == mv.device_id)).collect();
        let opts = crate::menu::Options { dark: th.dark, accent: th.accent, min_width: 380.0, style: th.style };
        let pick = crate::menu::popup(self.hwnd, entries, crate::menu::Anchor::Below(at), opts, &mut |_| None);
        self.pressed = None;
        if let Some(o) = pick.and_then(|k| mv.devices.get(k as usize - 1)).filter(|o| o.id != mv.device_id) {
            log::info(&format!("letra: trocando a saída de áudio para {}", o.name));
            self.shared.send_mixer(MixCmd::SetDevice(o.id.clone()));
        }
    }

    fn mix_key(&mut self, i: usize) -> Option<(String, bool)> {
        self.mixer_view().apps.get(i).map(|a| (a.key.clone(), a.muted))
    }

    fn playback(&self) -> Playback {
        let playing = self.play_override.map(|(p, _)| p).unwrap_or(self.media.playing);
        let (volume, muted) = self.volume.as_ref().map(|v| (v.level, v.muted)).unwrap_or((0.0, false));
        Playback {
            playing,
            shuffle: self.media.shuffle,
            repeat: self.media.repeat,
            pos: self.position() - self.lc().offset_ms as f64 / 1000.0,
            seek_preview: self.seek,
            volume,
            muted,
        }
    }
}
