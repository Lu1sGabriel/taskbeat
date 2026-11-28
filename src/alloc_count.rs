//! Alocador dos testes: conta as alocações **da thread atual**, para o teste
//! de um quadro não contar o que as outras threads dos testes fazem ao mesmo
//! tempo. Só existe em `cfg(test)`; o binário de release não muda.
//!
//! O `GlobalAlloc` não pode dar panic (seria comportamento indefinido): o
//! contador é um `Cell` com início `const`, e o `try_with` ignora a thread
//! que já está acabando (o `thread_local` foi destruído).

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    static COUNT: Cell<u64> = const { Cell::new(0) };
}

pub struct CountingAlloc;

fn bump() {
    let _ = COUNT.try_with(|c| c.set(c.get().wrapping_add(1)));
}

// SAFETY: só repassa ao `System`; a contagem não aloca nem dá panic.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        bump();
        unsafe { System.alloc(l) }
    }

    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        bump();
        unsafe { System.alloc_zeroed(l) }
    }

    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        bump();
        unsafe { System.realloc(p, l, n) }
    }

    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}

/// Quantas alocações (novas ou `realloc`) `f` fez nesta thread.
pub fn count<R>(f: impl FnOnce() -> R) -> (R, u64) {
    let before = COUNT.with(|c| c.get());
    let r = f();
    (r, COUNT.with(|c| c.get()).wrapping_sub(before))
}

#[cfg(test)]
mod tests {
    #[test]
    fn conta_so_esta_thread() {
        let (v, n) = super::count(|| vec![1u8; 64]);
        assert_eq!(v.len(), 64);
        assert_eq!(n, 1);
        let (_, n) = super::count(|| std::hint::black_box(1 + 1));
        assert_eq!(n, 0);
        let (_, n) = super::count(|| std::thread::spawn(|| vec![0u8; 100]).join().unwrap());
        assert!(n < 50, "as alocações da outra thread não contam aqui: {n}");
    }
}
