//! Ritmo das animações sincronizado com o monitor (vblank).
//!
//! Um timer comum (SetTimer, timer de espera) anda em passos de ~15,6 ms e não
//! acompanha a taxa do monitor: de tempos em tempos um quadro do app cai entre
//! dois do monitor e a animação "engasga". Aqui uma thread espera o vblank
//! (DXGI `WaitForVBlank` no monitor da janela; sem DXGI, `DwmFlush`) e avisa
//! quem está animando. Em monitores acima de ~90 Hz avisa a cada 2 (ou mais)
//! vblanks: continua alinhado (sem engasgos) e gasta menos CPU.
//!
//! Sem animação a thread fica bloqueada num evento: 0% de CPU.

use crate::win::wait::Event;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Intervalo mínimo entre avisos (~75 fps): acima disso pula vblanks inteiros.
const MIN_INTERVAL: f32 = 1.0 / 76.0;

pub enum Target {
    /// Sinaliza um evento (para quem espera com `MsgWaitForMultipleObjects`).
    Event,
    /// Posta uma mensagem para a janela (no máximo uma pendente; ver `ack`).
    Post(HWND, u32),
}

struct Inner {
    active: AtomicBool,
    stop: AtomicBool,
    pending: AtomicBool,
    monitor: AtomicIsize,
    /// Acorda a thread (ativação ou parada).
    wake: Event,
    /// Sinalizado a cada quadro (alvo `Event`).
    tick: Event,
    post: Option<(isize, u32)>,
}

pub struct Pacer {
    inner: Arc<Inner>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Pacer {
    pub fn new(target: Target) -> Option<Pacer> {
        let post = match target {
            Target::Event => None,
            Target::Post(h, m) => Some((h.0 as isize, m)),
        };
        let inner = Arc::new(Inner {
            active: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            pending: AtomicBool::new(false),
            monitor: AtomicIsize::new(0),
            wake: Event::new()?,
            tick: Event::new()?,
            post,
        });
        let i2 = inner.clone();
        let thread = std::thread::Builder::new().name("vsync".into()).spawn(move || run(&i2)).ok()?;
        Some(Pacer { inner, thread: Some(thread) })
    }

    /// Evento sinalizado a cada quadro (alvo `Event`).
    pub fn event(&self) -> HANDLE {
        self.inner.tick.handle()
    }

    pub fn active(&self) -> bool {
        self.inner.active.load(Ordering::Relaxed)
    }

    pub fn set_active(&self, on: bool) {
        if self.inner.active.swap(on, Ordering::Relaxed) != on && on {
            self.inner.wake.set();
        }
    }

    /// A mensagem postada foi tratada: libera a próxima.
    pub fn ack(&self) {
        self.inner.pending.store(false, Ordering::Relaxed);
    }

    /// Monitor cujo vblank deve ser seguido (o da janela que anima).
    pub fn set_monitor(&self, m: HMONITOR) {
        self.inner.monitor.store(m.0 as isize, Ordering::Relaxed);
    }
}

impl Drop for Pacer {
    fn drop(&mut self) {
        self.inner.stop.store(true, Ordering::Relaxed);
        self.inner.wake.set();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Tentar de novo a saída de um monitor sem saída DXGI (a cada 30 s) e conferir
/// se a lista de placas mudou (a cada 2 s).
const RETRY_NONE: Duration = Duration::from_secs(30);
const RETRY_ERR: Duration = Duration::from_secs(2);
const CHECK_CURRENT: Duration = Duration::from_secs(2);

/// A saída guardada do monitor seguido. Uma busca por quadro custaria caro, e
/// guardar um `None` para sempre deixava o app no `DwmFlush` (V7): por isso a
/// factory fica guardada, e a busca volta quando ela deixa de ser a atual (uma
/// placa ou um monitor entrou ou saiu) ou a cada 30 s enquanto não há saída.
struct Found {
    mon: isize,
    factory: Option<IDXGIFactory1>,
    output: Option<IDXGIOutput>,
    /// Sem saída: quando procurar de novo.
    retry_at: Instant,
    checked: Instant,
}

impl Found {
    fn find(mon: isize) -> Found {
        // SAFETY: o DXGI não exige COM iniciado na thread; a factory é uma referência contada, que
        // o `Found` guarda.
        let factory = unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }.ok();
        let output = factory.as_ref().and_then(|f| find_output(f, mon));
        let now = Instant::now();
        Found { mon, factory, output, retry_at: now + RETRY_NONE, checked: now }
    }

    /// Ainda serve para `mon`? (senão, procura de novo)
    fn stale(&mut self, mon: isize) -> bool {
        if self.mon != mon {
            return true;
        }
        if self.output.is_none() && Instant::now() >= self.retry_at {
            return true;
        }
        if self.checked.elapsed() > CHECK_CURRENT {
            self.checked = Instant::now();
            // SAFETY: a factory é deste `Found`; a chamada só consulta o estado dela.
            return self.factory.as_ref().is_some_and(|f| !unsafe { f.IsCurrent() }.as_bool());
        }
        false
    }
}

/// Saída de vídeo (DXGI) do monitor `mon`; sem correspondência, a primeira.
fn find_output(factory: &IDXGIFactory1, mon: isize) -> Option<IDXGIOutput> {
    // SAFETY: a `factory` é emprestada, e cada adaptador e saída é uma referência contada
    // própria; o `GetDesc` devolve por valor, e o `Monitor` só é comparado como número.
    unsafe {
        let mut first = None;
        for i in 0.. {
            let Ok(adapter) = factory.EnumAdapters1(i) else { break };
            for j in 0.. {
                let Ok(out) = adapter.EnumOutputs(j) else { break };
                if let Ok(d) = out.GetDesc() {
                    if d.Monitor.0 as isize == mon {
                        return Some(out);
                    }
                }
                first.get_or_insert(out);
            }
        }
        first
    }
}

fn run(inner: &Inner) {
    let mut output: Option<Found> = None;
    let mut last = Instant::now();
    let mut interval = 1.0 / 60.0f32;
    let mut count = 0u32;
    loop {
        if inner.stop.load(Ordering::Relaxed) {
            break;
        }
        if !inner.active.load(Ordering::Relaxed) {
            // SAFETY: o evento é do `Inner`, e esta thread segura um `Arc` dele até sair.
            unsafe {
                WaitForSingleObject(inner.wake.handle(), INFINITE);
            }
            last = Instant::now();
            continue;
        }
        let mon = inner.monitor.load(Ordering::Relaxed);
        if output.as_mut().is_none_or(|o| o.stale(mon)) {
            output = Some(Found::find(mon));
        }
        let t0 = Instant::now();
        let waited = match output.as_ref().and_then(|o| o.output.as_ref()) {
            // SAFETY: a saída fica no `output` local, que só muda depois da espera; um monitor que
            // sumiu dá erro.
            Some(o) => unsafe { o.WaitForVBlank().is_ok() },
            None => false,
        };
        // A saída falhou (monitor desligado, placa trocada): some do cache, e a
        // busca volta em 2 s (o `retry_at` segura o ritmo).
        if !waited
            && let Some(o) = &mut output
            && o.output.take().is_some()
        {
            o.retry_at = Instant::now() + RETRY_ERR;
        }
        if !waited {
            // SAFETY: não recebe nada; sem composição dá erro, e a pausa abaixo segura o ritmo.
            unsafe {
                let _ = DwmFlush();
            }
        }
        // Não esperou de verdade (sem composição, monitor desligado): segura o
        // ritmo em ~60 fps em vez de girar em falso.
        if t0.elapsed() < Duration::from_millis(2) {
            // SAFETY: o mesmo evento do `Inner`: o `Pacer` espera esta thread sair (`join`) antes
            // de soltar o `Arc` dele.
            unsafe {
                WaitForSingleObject(inner.wake.handle(), 15);
            }
        }
        crate::stats::wake("vsync");
        let now = Instant::now();
        let dt = (now - last).as_secs_f32().clamp(0.002, 0.05);
        last = now;
        interval += (dt - interval) * 0.1;
        let every = ((MIN_INTERVAL / interval).round() as u32).max(1);
        count = count.wrapping_add(1);
        if !count.is_multiple_of(every) || !inner.active.load(Ordering::Relaxed) {
            continue;
        }
        match inner.post {
            None => inner.tick.set(),
            Some((h, msg)) => {
                if !inner.pending.swap(true, Ordering::Relaxed) {
                    // SAFETY: o `h` viaja como número, e uma janela que já fechou dá erro; a mensagem
                    // não leva ponteiro (os dois parâmetros são 0).
                    let ok = unsafe { PostMessageW(Some(HWND(h as *mut _)), msg, WPARAM(0), LPARAM(0)).is_ok() };
                    if !ok {
                        inner.pending.store(false, Ordering::Relaxed);
                    }
                }
            }
        }
    }
}
