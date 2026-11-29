//! Compatibilidade com macOS mais antigos (o app roda a partir do macOS 12).
//!
//! - Ritmo das animações: `CADisplayLink` da vista (macOS 14+) ou, antes disso,
//!   um `NSTimer` no mesmo ritmo.
//! - Funções do Core Audio que só existem no macOS 14.2+ (process taps) são
//!   procuradas na hora (`dlsym`): o app abre em versões antigas e só as barras
//!   de áudio ficam sem o som do sistema.
//! - `TASKBEAT_FORCE_LEGACY=1` força os caminhos antigos (para testar no CI).

use objc2::rc::Retained;
use super::Msg;
use objc2::runtime::{AnyObject, NSObjectProtocol};
use objc2::{ClassType, MainThreadMarker, Message};
use objc2_app_kit::{NSApplication, NSColor, NSView};
use objc2_foundation::{NSRunLoop, NSRunLoopCommonModes, NSTimer};
use objc2_quartz_core::{CADisplayLink, CAFrameRateRange};
use std::ffi::{CStr, c_void};

/// Temporizador repetido que chama `msg` no `Target`, no run loop principal em
/// **common modes**: continua com o menu da barra aberto, durante um arrasto ou
/// com outra janela em laço modal (o `scheduledTimer…` só roda no modo
/// padrão). Os `with` da ilha, da letra e do aviso usam `try_borrow_mut`, então
/// um tick que chegue no meio de outro é pulado, não reentra.
/// Só na thread principal (fora dela o `target()` dá panic).
pub fn common_timer(interval: f64, msg: Msg, tolerance: f64) -> Retained<NSTimer> {
    let target = super::target();
    // SAFETY: um `Msg` só dá seletores que o `Target` implementa com um objeto de
    // argumento e sem retorno, que é como o temporizador chama; ele retém o alvo
    // até o `invalidate`. Sem `userInfo`.
    let t = unsafe { NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(interval, &target, msg.selector(), None, true) };
    if tolerance > 0.0 {
        t.setTolerance(tolerance);
    }
    // SAFETY: a thread é a principal, dona deste run loop (fora dela o `target()`
    // acima já teria dado panic); o modo é uma constante do Foundation.
    unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&t, NSRunLoopCommonModes) };
    t
}

pub fn force_legacy() -> bool {
    std::env::var_os("TASKBEAT_FORCE_LEGACY").is_some()
}

/// Quadros de animação (`msg` no `Target`), no ritmo pedido (0 = parado).
pub struct Ticker {
    view: Retained<NSView>,
    msg: Msg,
    link: Option<Retained<CADisplayLink>>,
    timer: Option<Retained<NSTimer>>,
    rate: u32,
}

impl Ticker {
    pub fn new(view: &NSView, msg: Msg) -> Self {
        Self { view: view.retain(), msg, link: None, timer: None, rate: 0 }
    }

    fn modern(&self) -> bool {
        !force_legacy() && self.view.respondsToSelector(objc2::sel!(displayLinkWithTarget:selector:))
    }

    /// O ritmo pedido (0 = parado).
    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn set_rate(&mut self, rate: u32) {
        if rate == self.rate {
            return;
        }
        self.rate = rate;
        let target = super::target();
        if self.modern() {
            if self.link.is_none() && rate > 0 {
                // SAFETY: o `modern` conferiu que a vista tem este método (macOS
                // 14). O link retém o alvo e chama, com ele mesmo de argumento, um
                // método que o `Msg` garante no `Target`.
                let link = unsafe { self.view.displayLinkWithTarget_selector(&target, self.msg.selector()) };
                // SAFETY: o run loop é o da thread principal, onde estamos (o
                // `target()` só existe nela), e o modo é uma constante do
                // Foundation.
                unsafe { link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes) };
                self.link = Some(link);
            }
            if let Some(link) = &self.link {
                if rate == 0 {
                    link.setPaused(true);
                } else {
                    let r = rate as f32;
                    link.setPreferredFrameRateRange(CAFrameRateRange { minimum: (r / 2.0).min(30.0), maximum: r, preferred: r });
                    link.setPaused(false);
                }
            }
            return;
        }
        // macOS 12/13: temporizador no ritmo pedido (60 Hz no máximo).
        if let Some(t) = self.timer.take() {
            t.invalidate();
        }
        if rate > 0 {
            let hz = rate.min(60) as f64;
            // SAFETY: como no `common_timer`: o `Target` implementa o seletor do
            // `Msg` com um objeto, e o temporizador o retém até o `invalidate`
            // (aqui em cima ou no `drop`).
            let t = unsafe { NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(1.0 / hz, &target, self.msg.selector(), None, true) };
            t.setTolerance(0.2 / hz);
            // SAFETY: o `Ticker` guarda uma vista, que não sai da thread principal:
            // é ela a dona deste run loop. O modo é constante.
            unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&t, NSRunLoopCommonModes) };
            self.timer = Some(t);
        }
    }
}

impl Drop for Ticker {
    /// Tira o vblank/temporizador do run loop (senão ficam lá, parados, para sempre).
    fn drop(&mut self) {
        if let Some(link) = self.link.take() {
            link.invalidate();
        }
        if let Some(t) = self.timer.take() {
            t.invalidate();
        }
    }
}

/// Traz o app para a frente (o `activate` sem argumento é do macOS 14+).
pub fn activate(mtm: MainThreadMarker) {
    let app = NSApplication::sharedApplication(mtm);
    if !force_legacy() && app.respondsToSelector(objc2::sel!(activate)) {
        app.activate();
    } else {
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
    }
}

/// Fundo dos grupos das configurações (as cores "system fill" são do macOS 14+).
pub fn group_fill() -> Retained<NSColor> {
    if !force_legacy() && NSColor::class().responds_to(objc2::sel!(quaternarySystemFillColor)) {
        NSColor::quaternarySystemFillColor()
    } else {
        NSColor::quaternaryLabelColor()
    }
}

unsafe extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const std::ffi::c_char) -> *mut c_void;
}

/// RTLD_DEFAULT no macOS.
const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;

fn symbol(name: &CStr) -> *mut c_void {
    if force_legacy() {
        return std::ptr::null_mut();
    }
    // SAFETY: o nome é um `CStr`, vivo na chamada, e o `RTLD_DEFAULT` procura no
    // que já está carregado; o ponteiro que volta é de uma biblioteca do sistema,
    // que não é descarregada.
    unsafe { dlsym(RTLD_DEFAULT, name.as_ptr()) }
}

type CreateTap = unsafe extern "C" fn(*const AnyObject, *mut u32) -> i32;
type DestroyTap = unsafe extern "C" fn(u32) -> i32;

/// `AudioHardwareCreateProcessTap` (macOS 14.2+), se existir neste macOS.
pub fn create_process_tap() -> Option<CreateTap> {
    let p = symbol(c"AudioHardwareCreateProcessTap");
    // SAFETY: não nulo e com o nome da função do Core Audio, cuja assinatura no
    // cabeçalho é esta (`CATapDescription *`, `AudioObjectID *`, volta `OSStatus`).
    (!p.is_null()).then(|| unsafe { std::mem::transmute::<*mut c_void, CreateTap>(p) })
}

/// `AudioHardwareDestroyProcessTap` (macOS 14.2+).
pub fn destroy_process_tap(tap: u32) {
    let p = symbol(c"AudioHardwareDestroyProcessTap");
    if !p.is_null() {
        // SAFETY: não nulo; no cabeçalho a função recebe um `AudioObjectID` (`u32`)
        // e devolve um `OSStatus` (`i32`).
        let f = unsafe { std::mem::transmute::<*mut c_void, DestroyTap>(p) };
        // SAFETY: a função existe neste macOS e recebe só um número; um tap que já
        // não exista é um erro, não UB.
        unsafe { f(tap) };
    }
}
