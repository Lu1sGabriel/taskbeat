//! Som para as barras e volume da saída, pelo PulseAudio (o PipeWire atende
//! a mesma interface com o `pipewire-pulse`, padrão nas distros atuais).
//!
//! - Barras: grava o "monitor" da saída padrão (o que está tocando), em mono.
//!   Com "só o player", grava só o fluxo do app que está tocando (o mesmo
//!   recurso que o pavucontrol usa para os medidores de cada app); se não
//!   achar o fluxo dele, volta para a saída inteira. Não pede permissão.
//! - Só grava com as barras visíveis (`Shared::wants_audio`): parado, nada roda.
//! - Volume e mudo da saída padrão (o mesmo do painel do sistema).
//!
//! Usa o laço "threaded" da libpulse: ela tem a própria thread; as outras
//! travam o laço para mexer no contexto.

use super::system::log;
use crate::shared::Shared;
use libpulse_sys::*;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_void};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const RATE: u32 = 48000;
/// Verifica se precisa gravar (barras visíveis, player mudou) a cada…
const CHECK_US: u64 = 400_000;
/// …e, sem nada para gravar (barras escondidas ou pausado), a cada 2 s: quem
/// muda isso (música, card, opções) chama [`poke`] (D14).
const IDLE_CHECK_US: u64 = 2_000_000;

/// Volume da saída padrão (0..1, 1 = 100%) e mudo, atualizados pelos avisos do servidor.
static VOL_LEVEL: AtomicU32 = AtomicU32::new(0);
static VOL_MUTED: AtomicBool = AtomicBool::new(false);
static VOL_KNOWN: AtomicBool = AtomicBool::new(false);

/// Processo e nomes do player atual (do MPRIS), para achar o fluxo de áudio dele.
static PLAYER: Mutex<Option<PlayerHint>> = Mutex::new(None);

#[derive(Clone, Debug, PartialEq, Default)]
pub struct PlayerHint {
    pub pid: u32,
    /// Nomes em minúsculas (identidade, arquivo .desktop, fim do nome no D-Bus).
    pub names: Vec<String>,
}

/// O player que está tocando agora (chamado pela thread de mídia).
pub fn set_player(h: Option<PlayerHint>) {
    *PLAYER.lock().unwrap() = h;
}

/// Volume atual: (nível 0..1, mudo), se já lido.
pub fn volume() -> Option<(f32, bool)> {
    VOL_KNOWN.load(Ordering::Relaxed).then(|| (f32::from_bits(VOL_LEVEL.load(Ordering::Relaxed)), VOL_MUTED.load(Ordering::Relaxed)))
}

/// Muda o volume da saída padrão (0..1).
pub fn set_volume(v: f32) {
    let v = v.clamp(0.0, 1.0);
    VOL_LEVEL.store(v.to_bits(), Ordering::Relaxed);
    // SAFETY: o `with_pulse` chama com o laço travado e o contexto pronto, então
    // `p` e `p.ctx` valem; o `cv` vive até o fim da chamada, que o copia. Um
    // `pa_cvolume` é só inteiros, e zero é um valor válido dele.
    with_pulse(|p| unsafe {
        let (ctx, channels) = ((*p).ctx, (*p).channels);
        let mut cv: pa_cvolume = std::mem::zeroed();
        pa_cvolume_set(&mut cv, channels.max(1) as u32, (v * PA_VOLUME_NORM as f32).round() as u32);
        unref(pa_context_set_sink_volume_by_name(ctx, c"@DEFAULT_SINK@".as_ptr(), &cv, None, null_mut()));
        // Mexer no volume tira o mudo (como os painéis do sistema).
        if VOL_MUTED.swap(false, Ordering::Relaxed) {
            unref(pa_context_set_sink_mute_by_name(ctx, c"@DEFAULT_SINK@".as_ptr(), 0, None, null_mut()));
        }
    });
}

/// Liga/desliga o mudo da saída padrão.
pub fn set_muted(m: bool) {
    VOL_MUTED.store(m, Ordering::Relaxed);
    // SAFETY: laço travado e contexto pronto (`with_pulse`); o nome é estático.
    with_pulse(|p| unsafe {
        unref(pa_context_set_sink_mute_by_name((*p).ctx, c"@DEFAULT_SINK@".as_ptr(), m as i32, None, null_mut()));
    });
}

/// Algo mudou (a música começou ou parou, o card abriu, as opções): confere já
/// o que gravar em vez de esperar a próxima verificação.
pub fn poke() {
    // SAFETY: laço travado pelo `with_pulse`, que é o que a `schedule_check` pede.
    with_pulse(|p| unsafe { schedule_check(p, 0) });
}

/// Lê o volume de novo (o card abriu).
pub fn refresh_volume() {
    // SAFETY: laço travado e contexto pronto (`with_pulse`).
    with_pulse(|p| unsafe { query_sink(p) });
}

// ---------------------------------------------------------------- estado da libpulse

/// O que gravar.
#[derive(Clone, Debug, PartialEq)]
enum Target {
    /// Tudo que toca na saída padrão.
    Monitor,
    /// Só o fluxo `idx` (do player), pelo monitor da saída `source`.
    Stream { idx: u32, source: String },
}

/// O estado, alocado uma vez e nunca solto. É alcançado **sempre** pelo ponteiro
/// cru do `Box::into_raw` (o `ud` dos callbacks é ele mesmo), com o laço travado
/// ou na thread do laço, que roda os callbacks com a trava.
///
/// Nada de `&`/`&mut Pulse` vivo através de uma chamada `pa_*` que pode chamar
/// um callback, nem passado a outra função: o `pa_context_connect` e o
/// `pa_stream_connect_record` chamam o de estado antes de voltar, e ele mexe
/// neste mesmo estado. Cada acesso é um `(*p).campo` que acaba ali.
struct Pulse {
    api: *const pa_mainloop_api,
    ctx: *mut pa_context,
    stream: *mut pa_stream,
    target: Option<Target>,
    shared: Arc<Shared>,
    channels: u8,
    /// Fluxos de áudio dos apps (índice, saída, pid, nomes), da última leitura.
    inputs: Vec<(u32, u32, u32, String)>,
    inputs_fresh: bool,
    /// Monitores das saídas (índice da saída → nome do monitor).
    monitors: Vec<(u32, String)>,
    /// A lista que está chegando: troca a de cima só no fim (a resposta de um
    /// pedido anterior não pode achar a lista vazia).
    monitors_new: Vec<(u32, String)>,
    last_player: Option<PlayerHint>,
    /// Verificação periódica (um evento só, reprogramado).
    check_ev: *mut pa_time_event,
    /// Cache de "este processo descende daquele?" (lê o /proc uma vez a cada
    /// 10 s, não a cada fluxo em cada volta: D14).
    ancestors: HashMap<(u32, u32), (bool, Instant)>,
    ready: bool,
    /// O contexto caiu ou não abriu: reconectar na próxima verificação.
    ctx_retry: bool,
}

/// O laço (para travar) e o estado dele, que vivem o app inteiro.
struct Handle {
    ml: *mut pa_threaded_mainloop,
    p: *mut Pulse,
}

// SAFETY: os dois ponteiros nunca são soltos. O `ml` só é usado para travar e
// destravar, que a libpulse permite de qualquer thread, e o `p` só é lido com a
// trava na mão.
unsafe impl Send for Handle {}
// SAFETY: pela mesma razão: `&Handle` só dá acesso ao `p` por dentro da trava.
unsafe impl Sync for Handle {}

static PULSE: OnceLock<Handle> = OnceLock::new();

/// O laço travado; destrava ao sair, por qualquer caminho.
struct Locked(*mut pa_threaded_mainloop);

impl Locked {
    /// # Safety
    /// `ml` é um laço que não foi solto, e a thread atual não é a dele (a
    /// libpulse não deixa o próprio laço se travar).
    unsafe fn new(ml: *mut pa_threaded_mainloop) -> Locked {
        // SAFETY: quem chama garante o laço vivo e a thread.
        unsafe { pa_threaded_mainloop_lock(ml) };
        Locked(ml)
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        // SAFETY: a trava é desta thread (`!Send` pelo ponteiro cru) e foi pega
        // no `new`; o laço nunca é solto.
        unsafe { pa_threaded_mainloop_unlock(self.0) };
    }
}

/// Roda `f` com o laço da libpulse travado e o contexto pronto. De qualquer
/// thread menos a do laço, de onde nada chama isto.
fn with_pulse(f: impl FnOnce(*mut Pulse)) {
    let Some(h) = PULSE.get() else { return };
    // SAFETY: o `Handle` só existe com um laço criado, que nunca é solto; os
    // callbacks (a thread do laço) não chamam `with_pulse`.
    let _locked = unsafe { Locked::new(h.ml) };
    // SAFETY: `p` nunca é solto, e com a trava ninguém mais mexe nele.
    if unsafe { (*h.p).ready } {
        f(h.p);
    }
}

/// # Safety
/// `op` é nulo ou uma operação que é nossa (devolvida por uma `pa_context_*`).
unsafe fn unref(op: *mut pa_operation) {
    if !op.is_null() {
        // SAFETY: a referência é a que a libpulse nos deu, solta uma vez só.
        unsafe { pa_operation_unref(op) };
    }
}

pub fn spawn(shared: Arc<Shared>) {
    shared.sample_rate.store(RATE, Ordering::Relaxed);
    // SAFETY: não recebe nada; o retorno é conferido.
    let ml = unsafe { pa_threaded_mainloop_new() };
    if ml.is_null() {
        log::warn("áudio: libpulse indisponível");
        return;
    }
    // SAFETY: `ml` acabou de ser criado.
    let api = unsafe { pa_threaded_mainloop_get_api(ml) };
    let p = Box::into_raw(Box::new(Pulse {
        api,
        ctx: null_mut(),
        stream: null_mut(),
        target: None,
        shared,
        channels: 2,
        inputs: Vec::new(),
        inputs_fresh: false,
        monitors: Vec::new(),
        monitors_new: Vec::new(),
        last_player: None,
        check_ev: null_mut(),
        ancestors: HashMap::new(),
        ready: false,
        ctx_retry: false,
    }));
    let _ = PULSE.set(Handle { ml, p });
    // SAFETY: `ml` vale e ainda não tem thread: esta o trava antes de ele andar.
    // `p` é o estado recém-criado, só alcançável por aqui e, travado, pelos
    // outros. O nome é estático.
    unsafe {
        pa_threaded_mainloop_set_name(ml, c"audio-pulse".as_ptr());
        let _locked = Locked::new(ml);
        connect(p);
        // Verificação periódica (barras ligadas? player mudou?).
        schedule_check(p, CHECK_US);
        pa_threaded_mainloop_start(ml);
    }
}

/// # Safety
/// `p` é o estado (`Pulse`), com o laço travado ou na thread dele.
unsafe fn connect(p: *mut Pulse) {
    // SAFETY: `p` vale (contrato). O contexto antigo é nosso: sem os callbacks,
    // ele é desligado e solto uma vez só, porque `p.ctx` é trocado logo abaixo.
    unsafe {
        let old = (*p).ctx;
        if !old.is_null() {
            pa_context_set_state_callback(old, None, null_mut());
            pa_context_set_subscribe_callback(old, None, null_mut());
            pa_context_disconnect(old);
            pa_context_unref(old);
        }
        (*p).ctx = null_mut();
        (*p).ready = false;
        (*p).stream = null_mut();
        (*p).target = None;
        (*p).monitors_new.clear();
    }
    // SAFETY: o `api` é o do laço, que não é solto. A lista de propriedades é
    // criada e solta aqui, e o contexto copia o que precisa; os textos são
    // estáticos.
    let ctx = unsafe {
        let props = pa_proplist_new();
        pa_proplist_sets(props, c"application.name".as_ptr(), c"Taskbeat".as_ptr());
        pa_proplist_sets(props, c"application.id".as_ptr(), c"io.github.lu1sgabriel.taskbeat".as_ptr());
        pa_proplist_sets(props, c"application.icon_name".as_ptr(), c"taskbeat".as_ptr());
        let ctx = pa_context_new_with_proplist((*p).api, c"Taskbeat".as_ptr(), props);
        pa_proplist_free(props);
        (*p).ctx = ctx;
        ctx
    };
    if ctx.is_null() {
        // SAFETY: `p` vale (contrato).
        unsafe { (*p).ctx_retry = true };
        return;
    }
    // SAFETY: `ctx` não é nulo. O `ud` é o próprio `p`, que nunca é solto; o
    // callback pode rodar já dentro do `pa_context_connect`, e aqui não há
    // nenhuma referência viva ao estado.
    unsafe {
        pa_context_set_state_callback(ctx, Some(on_context_state), p.cast());
        if pa_context_connect(ctx, std::ptr::null(), PA_CONTEXT_NOFAIL, std::ptr::null()) < 0 {
            log::warn("áudio: não conectou ao servidor de som");
            // O erro pode vir sem o estado FAILED: sem isto nunca tentaria de novo.
            (*p).ctx_retry = true;
        }
    }
}

extern "C" fn on_context_state(c: *mut pa_context, ud: *mut c_void) {
    let p = ud.cast::<Pulse>();
    // SAFETY: a libpulse chama com o contexto vivo.
    match unsafe { pa_context_get_state(c) } {
        // SAFETY: `ud` é o estado que o `connect` registrou, e o callback roda
        // com a trava do laço; `c` está pronto, então aceita pedidos.
        PA_CONTEXT_READY => unsafe {
            (*p).ready = true;
            log::info("áudio: conectado ao servidor de som");
            pa_context_set_subscribe_callback(c, Some(on_event), ud);
            unref(pa_context_subscribe(c, PA_SUBSCRIPTION_MASK_SINK | PA_SUBSCRIPTION_MASK_SINK_INPUT | PA_SUBSCRIPTION_MASK_SERVER, None, null_mut()));
            query_sink(p);
            query_inputs(p);
        },
        // SAFETY: `ud` é o estado, com a trava. O fluxo fica conosco até aqui (o
        // contexto ainda não foi desfeito: o callback roda antes do unlink), e a
        // referência solta é a nossa, uma vez: `p.stream` é zerado. Sem soltar,
        // vaza.
        PA_CONTEXT_FAILED | PA_CONTEXT_TERMINATED => unsafe {
            (*p).ready = false;
            let s = (*p).stream;
            (*p).stream = null_mut();
            (*p).target = None;
            if !s.is_null() {
                pa_stream_set_read_callback(s, None, null_mut());
                pa_stream_set_state_callback(s, None, null_mut());
                pa_stream_unref(s);
            }
            // Tenta de novo depois (o servidor reiniciou ou ainda não subiu).
            (*p).ctx_retry = true;
        },
        _ => {}
    }
}

extern "C" fn on_event(_c: *mut pa_context, t: pa_subscription_event_type_t, _idx: u32, ud: *mut c_void) {
    let p = ud.cast::<Pulse>();
    match t & PA_SUBSCRIPTION_EVENT_FACILITY_MASK {
        // SAFETY: `ud` é o estado registrado no READY, e o callback roda com a
        // trava do laço e o contexto pronto.
        PA_SUBSCRIPTION_EVENT_SINK | PA_SUBSCRIPTION_EVENT_SERVER => unsafe { query_sink(p) },
        // SAFETY: idem.
        PA_SUBSCRIPTION_EVENT_SINK_INPUT => unsafe {
            (*p).inputs_fresh = false;
            if (*p).target.is_some() {
                query_inputs(p);
            }
        },
        _ => {}
    }
}

/// Lê volume/mudo da saída padrão.
///
/// # Safety
/// `p` é o estado, com o laço travado ou na thread dele, e o contexto pronto.
unsafe fn query_sink(p: *mut Pulse) {
    // SAFETY: contexto pronto (contrato); o `ud` é o estado, que nunca é solto, e
    // a operação é nossa.
    unsafe { unref(pa_context_get_sink_info_by_name((*p).ctx, c"@DEFAULT_SINK@".as_ptr(), Some(on_sink), p.cast())) };
}

extern "C" fn on_sink(_c: *mut pa_context, i: *const pa_sink_info, eol: i32, ud: *mut c_void) {
    if eol != 0 || i.is_null() {
        return;
    }
    // SAFETY: sem `eol`, a libpulse passa um `pa_sink_info` válido até o fim do
    // callback.
    let i = unsafe { &*i };
    // SAFETY: o volume está dentro dele.
    let avg = unsafe { pa_cvolume_avg(&i.volume) };
    // SAFETY: `ud` é o estado, e o callback roda com a trava do laço.
    unsafe { (*ud.cast::<Pulse>()).channels = i.volume.channels.max(1) };
    VOL_LEVEL.store((avg as f32 / PA_VOLUME_NORM as f32).min(1.0).to_bits(), Ordering::Relaxed);
    VOL_MUTED.store(i.mute != 0, Ordering::Relaxed);
    VOL_KNOWN.store(true, Ordering::Relaxed);
}

/// Lê os fluxos dos apps e os monitores das saídas (para "só o player").
///
/// # Safety
/// `p` é o estado, com o laço travado ou na thread dele, e o contexto pronto.
unsafe fn query_inputs(p: *mut Pulse) {
    // SAFETY: contexto pronto (contrato); o `ud` é o estado, que nunca é solto, e
    // as operações são nossas.
    unsafe {
        // Monitores antes: as respostas chegam na ordem dos pedidos e o fim da
        // lista de fluxos já decide o que gravar.
        unref(pa_context_get_sink_info_list((*p).ctx, Some(on_monitor), p.cast()));
        (*p).inputs.clear();
        unref(pa_context_get_sink_input_info_list((*p).ctx, Some(on_input), p.cast()));
    }
}

/// # Safety
/// `pl` é nulo ou uma lista de propriedades viva.
unsafe fn prop(pl: *mut pa_proplist, key: &CStr) -> String {
    if pl.is_null() {
        return String::new();
    }
    // SAFETY: `pl` vive (contrato), e a chave é um texto C.
    let v = unsafe { pa_proplist_gets(pl, key.as_ptr()) };
    if v.is_null() {
        return String::new();
    }
    // SAFETY: o texto é da lista, que vive até o fim desta função, e aqui é
    // copiado.
    unsafe { CStr::from_ptr(v) }.to_string_lossy().into_owned()
}

extern "C" fn on_input(_c: *mut pa_context, i: *const pa_sink_input_info, eol: i32, ud: *mut c_void) {
    let p = ud.cast::<Pulse>();
    if eol != 0 || i.is_null() {
        // SAFETY: `ud` é o estado, e o callback roda com a trava do laço.
        unsafe {
            (*p).inputs_fresh = true;
            update(p);
        }
        return;
    }
    // SAFETY: sem `eol`, o `pa_sink_input_info` (e a lista de propriedades dele)
    // vale até o fim do callback.
    let (i, get) = unsafe { (&*i, |k: &CStr| prop((*i).proplist, k)) };
    // Os nossos próprios fluxos e os de eventos do sistema não contam.
    if get(c"media.role") == "event" || get(c"application.id") == "io.github.lu1sgabriel.taskbeat" {
        return;
    }
    let pid = get(c"application.process.id").parse().unwrap_or(0);
    let names = [get(c"application.name"), get(c"application.process.binary"), get(c"application.icon_name"), get(c"pipewire.access.portal.app_id")]
        .join("\n")
        .to_lowercase();
    // Quem está tocando primeiro.
    let entry = (i.index, i.sink, pid, names);
    // SAFETY: `ud` é o estado, com a trava; a referência à lista acaba aqui, sem
    // nenhuma chamada à libpulse no meio.
    let inputs = unsafe { &mut (*p).inputs };
    if i.corked == 0 { inputs.insert(0, entry) } else { inputs.push(entry) }
}

extern "C" fn on_monitor(_c: *mut pa_context, i: *const pa_sink_info, eol: i32, ud: *mut c_void) {
    let p = ud.cast::<Pulse>();
    if eol != 0 || i.is_null() {
        // SAFETY: `ud` é o estado, e o callback roda com a trava do laço.
        unsafe {
            let new = std::mem::take(&mut (*p).monitors_new);
            if eol > 0 {
                // A lista inteira: as saídas que sumiram saem daqui (V12).
                (*p).monitors = new;
            }
        }
        return;
    }
    // SAFETY: sem `eol`, o `pa_sink_info` vale até o fim do callback.
    let i = unsafe { &*i };
    if i.monitor_source_name.is_null() {
        return;
    }
    // SAFETY: não é nulo, e o texto é do `pa_sink_info`; aqui é copiado.
    let name = unsafe { CStr::from_ptr(i.monitor_source_name) }.to_string_lossy().into_owned();
    // SAFETY: `ud` é o estado, com a trava.
    unsafe { (*p).monitors_new.push((i.index, name)) };
}

/// Programa a próxima verificação em `us` µs (reprograma a que já existe: duas
/// não se acumulam).
///
/// # Safety
/// `p` é o estado, com o laço travado ou na thread dele.
unsafe fn schedule_check(p: *mut Pulse, us: u64) {
    // SAFETY: `p` vale (contrato) e o `api` é o do laço, que não é solto. O
    // `timeval` (só inteiros: zero é válido) vive até as chamadas voltarem, e
    // elas o copiam. O evento é nosso e nunca é solto, só reprogramado.
    unsafe {
        let mut tv: libc::timeval = std::mem::zeroed();
        pa_gettimeofday(&mut tv);
        pa_timeval_add(&mut tv, us);
        let api = (*p).api;
        let ev = (*p).check_ev;
        if !ev.is_null() {
            if let Some(restart) = (*api).time_restart {
                restart(ev, &tv);
            }
        } else if let Some(new) = (*api).time_new {
            (*p).check_ev = new(api, &tv, Some(on_check), p.cast());
        }
    }
}

extern "C" fn on_check(_a: *const pa_mainloop_api, _e: *mut pa_time_event, _tv: *const libc::timeval, ud: *mut c_void) {
    let p = ud.cast::<Pulse>();
    // SAFETY: `ud` é o estado que a `schedule_check` registrou, e o evento roda
    // na thread do laço, com a trava. Cada acesso acaba antes da chamada seguinte.
    unsafe {
        if (*p).ctx_retry {
            (*p).ctx_retry = false;
            connect(p);
        } else if (*p).ready {
            let player = PLAYER.lock().unwrap().clone();
            if player != (*p).last_player {
                (*p).last_player = player;
                (*p).inputs_fresh = false;
            }
            let fresh = (*p).inputs_fresh;
            if (*p).shared.wants_audio() && (*p).shared.player_only() && !fresh {
                query_inputs(p);
            } else {
                update(p);
            }
        }
        if (*p).shared.is_running() {
            // Sem nada para gravar, espaça (e o `poke` adianta).
            let us = if (*p).ctx_retry || desired(p).is_some() { CHECK_US } else { IDLE_CHECK_US };
            schedule_check(p, us);
        }
    }
}

/// O processo `pid` é o `ancestor` ou descende dele (o áudio de navegadores
/// sai de um processo filho do que publica o MPRIS)?
fn descends_from(mut pid: u32, ancestor: u32) -> bool {
    for _ in 0..8 {
        if pid == ancestor {
            return true;
        }
        if pid <= 1 {
            return false;
        }
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { return false };
        // "pid (nome) estado ppid …": o nome pode ter espaços e parênteses.
        let Some(rest) = stat.rsplit_once(')').map(|r| r.1) else { return false };
        match rest.split_whitespace().nth(1).and_then(|v| v.parse().ok()) {
            Some(pp) => pid = pp,
            None => return false,
        }
    }
    false
}

/// `descends_from` com cache de 10 s.
fn descends_cached(cache: &mut HashMap<(u32, u32), (bool, Instant)>, pid: u32, ancestor: u32) -> bool {
    if let Some((r, at)) = cache.get(&(pid, ancestor))
        && at.elapsed() < Duration::from_secs(10)
    {
        return *r;
    }
    if cache.len() > 64 {
        cache.clear();
    }
    let r = descends_from(pid, ancestor);
    cache.insert((pid, ancestor), (r, Instant::now()));
    r
}

/// O que gravar agora.
///
/// # Safety
/// `p` é o estado, com o laço travado ou na thread dele.
unsafe fn desired(p: *mut Pulse) -> Option<Target> {
    // SAFETY: com a trava (contrato) ninguém mais toca no estado, e daqui até o
    // fim da função nenhuma chamada à libpulse é feita.
    let p = unsafe { &mut *p };
    // Só com as barras visíveis e música tocando (pausado não há o que mostrar).
    if !p.shared.wants_audio() || !p.shared.media.lock().unwrap().playing {
        return None;
    }
    if p.shared.player_only() {
        if let Some(pl) = &p.last_player {
            let cache = &mut p.ancestors;
            let hit = p.inputs.iter().find(|(_, _, pid, names)| {
                (pl.pid != 0 && *pid != 0 && descends_cached(cache, *pid, pl.pid))
                    || pl.names.iter().any(|n| n.len() >= 3 && names.lines().any(|l| l == n || l.starts_with(n.as_str())))
            });
            if let Some((idx, sink, _, _)) = hit {
                if let Some((_, source)) = p.monitors.iter().find(|(s, _)| s == sink) {
                    return Some(Target::Stream { idx: *idx, source: source.clone() });
                }
            }
        }
    }
    Some(Target::Monitor)
}

/// Liga, troca ou desliga a gravação conforme o necessário.
///
/// # Safety
/// `p` é o estado, com o laço travado ou na thread dele, e o contexto pronto.
unsafe fn update(p: *mut Pulse) {
    // SAFETY: `p` vale (contrato). O fluxo antigo é nosso: sem os callbacks, ele é
    // desligado e solto uma vez só, porque `p.stream` já foi zerado.
    let want = unsafe {
        let want = desired(p);
        if want == (*p).target && (want.is_none() || !(*p).stream.is_null()) {
            return;
        }
        let old = (*p).stream;
        (*p).stream = null_mut();
        if !old.is_null() {
            pa_stream_set_read_callback(old, None, null_mut());
            pa_stream_set_state_callback(old, None, null_mut());
            pa_stream_disconnect(old);
            pa_stream_unref(old);
        }
        (*p).target = want.clone();
        want
    };
    let Some(t) = want else {
        log::info("áudio: gravação parada");
        return;
    };
    let spec = pa_sample_spec { format: PA_SAMPLE_FLOAT32LE, rate: RATE, channels: 1 };
    // SAFETY: contexto pronto (contrato); a lista de propriedades é criada e
    // solta aqui, e o fluxo copia dela e do `spec`.
    let s = unsafe {
        let props = pa_proplist_new();
        pa_proplist_sets(props, c"application.id".as_ptr(), c"io.github.lu1sgabriel.taskbeat".as_ptr());
        pa_proplist_sets(props, c"media.role".as_ptr(), c"music".as_ptr());
        let s = pa_stream_new_with_proplist((*p).ctx, c"Barras de áudio".as_ptr(), &spec, std::ptr::null(), props);
        pa_proplist_free(props);
        s
    };
    if s.is_null() {
        return;
    }
    let dev = match &t {
        Target::Monitor => CString::from(c"@DEFAULT_MONITOR@"),
        Target::Stream { idx, source } => {
            // SAFETY: `s` não é nulo e ainda não foi ligado.
            unsafe { pa_stream_set_monitor_stream(s, *idx) };
            CString::new(source.as_str()).unwrap_or_default()
        }
    };
    // ~21 ms por bloco: mais que um quadro (30/s) de som a cada vez, sem acordar à toa.
    let attr = pa_buffer_attr { maxlength: u32::MAX, tlength: u32::MAX, prebuf: u32::MAX, minreq: u32::MAX, fragsize: 1024 * 4 };
    // SAFETY: `s` é nosso e vale. O `ud` é o estado, que nunca é solto; o callback
    // de estado pode rodar já dentro do `connect_record`, e aqui não há referência
    // viva ao estado. O nome e o `attr` são copiados pela chamada.
    unsafe {
        pa_stream_set_read_callback(s, Some(on_read), p.cast());
        pa_stream_set_state_callback(s, Some(on_stream_state), p.cast());
        if pa_stream_connect_record(s, dev.as_ptr(), &attr, PA_STREAM_ADJUST_LATENCY | PA_STREAM_DONT_INHIBIT_AUTO_SUSPEND) < 0 {
            pa_stream_unref(s);
            log::warn("áudio: não deu para gravar");
            return;
        }
        (*p).stream = s;
    }
    log::info(&format!("áudio: gravando {t:?}"));
}

extern "C" fn on_stream_state(s: *mut pa_stream, ud: *mut c_void) {
    let p = ud.cast::<Pulse>();
    // SAFETY: a libpulse chama com o fluxo vivo e a trava do laço; `ud` é o estado.
    // O fluxo do player acabou (ou a saída sumiu) e é o nosso: solto uma vez, com
    // `p.stream` zerado, e na próxima verificação se escolhe de novo.
    unsafe {
        if matches!(pa_stream_get_state(s), PA_STREAM_FAILED | PA_STREAM_TERMINATED) && s == (*p).stream {
            (*p).stream = null_mut();
            (*p).target = None;
            (*p).inputs_fresh = false;
            pa_stream_set_read_callback(s, None, null_mut());
            pa_stream_set_state_callback(s, None, null_mut());
            pa_stream_unref(s);
        }
    }
}

extern "C" fn on_read(s: *mut pa_stream, _n: usize, ud: *mut c_void) {
    let p = ud.cast::<Pulse>();
    loop {
        let mut data: *const c_void = std::ptr::null();
        let mut n: usize = 0;
        // SAFETY: a libpulse chama com o fluxo vivo; as saídas são nossas.
        if unsafe { pa_stream_peek(s, &mut data, &mut n) } < 0 || n == 0 {
            return;
        }
        if !data.is_null() {
            // SAFETY: o `peek` garante `n` bytes em `data` até o `pa_stream_drop`;
            // como bytes, sem supor o alinhamento de um `f32`.
            let bytes = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), n) };
            // SAFETY: `ud` é o estado, com a trava; a referência acaba antes da
            // próxima chamada à libpulse.
            let shared = unsafe { &(*p).shared };
            let mut ring = shared.audio.lock().unwrap();
            for b in bytes.as_chunks::<4>().0 {
                let v = f32::from_le_bytes(*b);
                ring.push(if v.is_finite() { v } else { 0.0 });
            }
        }
        // SAFETY: devolve o bloco que o `peek` acima entregou (ou um buraco).
        unsafe { pa_stream_drop(s) };
    }
}
