//! Esperas de uma thread STA: o `CoWaitForMultipleHandles` deixa a thread
//! dormir no Windows e ainda atende as mensagens das janelas dela (o COM
//! entrega chamadas de outros apartamentos por uma janela escondida da STA).
//! Um `WaitForMultipleObjects` puro ali travaria quem chama um objeto dela.
//!
//! Com zero handles o `CoWaitForMultipleHandles` não serve: quem pode não ter
//! nada para esperar leva um [`Event`] próprio.

use std::time::Duration;
use windows::Win32::Foundation::{CO_E_NOT_SUPPORTED, HANDLE};
use windows::Win32::System::Com::{COWAIT_DEFAULT, COWAIT_DISPATCH_CALLS, COWAIT_DISPATCH_WINDOW_MESSAGES, CoWaitForMultipleHandles};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent};
use windows::core::{Owned, PCWSTR};

/// Evento de acordar (auto-reset): `set` libera uma espera.
pub struct Event(Owned<HANDLE>);

// SAFETY: o evento é do kernel: o handle vale no processo inteiro, e o `CloseHandle` do
// `Owned` pode rodar em outra thread.
unsafe impl Send for Event {}
// SAFETY: com `&self` só se chama o `SetEvent` (o kernel o serializa) ou se copia o handle.
unsafe impl Sync for Event {}

impl Event {
    pub fn new() -> Option<Event> {
        // SAFETY: sem atributos e sem nome, não há ponteiro para a API ler; o handle novo só tem
        // um dono, o `Owned`, que o fecha.
        unsafe { CreateEventW(None, false, false, PCWSTR::null()).ok().map(|h| Event(Owned::new(h))) }
    }

    pub fn set(&self) {
        // SAFETY: o handle é do `Owned` de `self`, que só o fecha depois deste empréstimo.
        unsafe {
            let _ = SetEvent(*self.0);
        }
    }

    pub fn handle(&self) -> HANDLE {
        *self.0
    }
}

/// Espera (numa STA) um dos `handles` ser sinalizado por até `max` (`None` =
/// sem limite), atendendo as mensagens da thread. O índice do que sinalizou;
/// `None` no tempo esgotado (`RPC_S_CALLPENDING`) ou sem handles.
pub fn co_wait(handles: &[HANDLE], max: Option<Duration>) -> Option<usize> {
    if handles.is_empty() {
        return None;
    }
    let ms = match max {
        Some(d) => u32::try_from(d.as_millis()).unwrap_or(u32::MAX - 1),
        None => INFINITE,
    };
    // SAFETY: a fatia não está vazia (conferido acima) e vai com o tamanho dela, emprestada até a
    // espera voltar. Handle fechado, thread sem COM ou `flags` recusadas voltam como erro.
    let wait = |flags: u32| unsafe { CoWaitForMultipleHandles(flags, ms, handles) };
    // `DISPATCH_WINDOW_MESSAGES` sozinho dá `CO_E_NOT_SUPPORTED` numa STA comum
    // (medido na build 26300, ao contrário da doc); com `DISPATCH_CALLS` junto
    // ele vale. Se um Windows recusar os dois, o padrão (que atende só o que o
    // COM precisa) ainda espera.
    let r = match wait((COWAIT_DISPATCH_WINDOW_MESSAGES.0 | COWAIT_DISPATCH_CALLS.0) as u32) {
        Err(e) if e.code() == CO_E_NOT_SUPPORTED => wait(COWAIT_DEFAULT.0 as u32),
        r => r,
    };
    let i = r.ok()?;
    let i = i as usize;
    (i < handles.len()).then_some(i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::guard::ComInit;
    use std::time::Instant;
    use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;

    /// O `co_wait` atende as mensagens de uma janela da STA enquanto espera (é
    /// para isso que ele existe: sem isso, quem chama um objeto da thread trava).
    #[test]
    fn atende_mensagens_de_janela_enquanto_espera() {
        use std::sync::atomic::{AtomicU32, Ordering};
        use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_MESSAGE, PostMessageW, RegisterClassExW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WNDCLASSEXW,
        };
        use windows::core::w;
        static GOT: AtomicU32 = AtomicU32::new(0);
        /// # Safety
        /// Só o Windows chama, com as mensagens da janela deste teste.
        unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if m == WM_APP {
                GOT.fetch_add(1, Ordering::SeqCst);
            }
            // SAFETY: os argumentos são os que o Windows acabou de entregar, sem mudança.
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        std::thread::spawn(|| {
            // SAFETY: a thread do teste só espera eventos; não há objeto COM.
            let _com = unsafe { ComInit::new(COINIT_APARTMENTTHREADED) };
            let class = w!("TaskbeatCoWaitTest");
            // SAFETY: o nome da classe é literal e o `wndproc` é uma função, os dois `'static`;
            // o `WNDCLASSEXW` só é lido na chamada, com o `cbSize` dele.
            let hwnd = unsafe {
                let hinst = GetModuleHandleW(None).unwrap().into();
                RegisterClassExW(&WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(wndproc),
                    hInstance: hinst,
                    lpszClassName: class,
                    ..Default::default()
                });
                CreateWindowExW(WINDOW_EX_STYLE(0), class, w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(hinst), None).unwrap()
            };
            let h = hwnd.0 as isize;
            let poster = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(60));
                // SAFETY: postar vale de qualquer thread; o `WM_APP` vai sem ponteiros, e uma
                // janela que já não exista seria só erro.
                let _ = unsafe { PostMessageW(Some(HWND(h as *mut _)), WM_APP, WPARAM(0), LPARAM(0)) };
            });
            let ev = Event::new().unwrap();
            let t = Instant::now();
            assert_eq!(co_wait(&[ev.handle()], Some(Duration::from_millis(400))), None);
            assert!(t.elapsed() >= Duration::from_millis(300), "espera o tempo todo mesmo com mensagens: {:?}", t.elapsed());
            poster.join().unwrap();
            assert_eq!(GOT.load(Ordering::SeqCst), 1, "a mensagem foi atendida durante a espera");
            // SAFETY: a janela foi criada nesta thread, e é aqui que ela acaba.
            let _ = unsafe { DestroyWindow(hwnd) };
        })
        .join()
        .unwrap();
    }

    #[test]
    fn espera_e_acorda_com_o_evento() {
        std::thread::spawn(|| {
            // SAFETY: a thread do teste só espera eventos; não há objeto COM.
            let _com = unsafe { ComInit::new(COINIT_APARTMENTTHREADED) };
            let a = Event::new().unwrap();
            let b = Event::new().unwrap();
            let hs = [a.handle(), b.handle()];
            let t = Instant::now();
            assert_eq!(co_wait(&hs, Some(Duration::from_millis(50))), None);
            assert!(t.elapsed() >= Duration::from_millis(30));
            b.set();
            assert_eq!(co_wait(&hs, Some(Duration::from_secs(5))), Some(1));
            // Auto-reset: uma espera consome o sinal.
            assert_eq!(co_wait(&hs, Some(Duration::from_millis(20))), None);
            assert_eq!(co_wait(&[], None), None);
        })
        .join()
        .unwrap();
    }
}
