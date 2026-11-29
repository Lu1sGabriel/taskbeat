//! Guardas RAII para o que o `windows::core::Owned<T>` não cobre.
//!
//! O `Owned<T: Free>` do windows-core já libera `HBITMAP`, `HGDIOBJ`, `HBRUSH`,
//! `HFONT`, `HPEN`, `HRGN`, `HICON`, `HANDLE` e `HLOCAL`. Aqui ficam só:
//! - [`Dc`]: um DC de memória (`DeleteDC`); o `HDC` não tem `Free`;
//! - [`WindowDc`]: o DC de `GetDC` (`ReleaseDC`), na mesma thread;
//! - [`Select`]: um `SelectObject` desfeito na saída;
//! - [`ComInit`]: o `CoInitializeEx` balanceado com `CoUninitialize`.
//!
//! **Ordem de declaração** (o Rust solta na ordem inversa): `WindowDc`, `Dc`,
//! `Owned<HBITMAP>`, `Select`. Assim o `Select` cai primeiro e devolve o objeto
//! antigo ao DC antes do `DeleteObject` do bitmap: um bitmap ainda selecionado
//! num DC faz o `DeleteObject` falhar e vazar sem aviso.
//!
//! Nunca pôr num `Owned<HICON>` um ícone compartilhado (`LoadIcon`, ou
//! `LoadImage` com `LR_SHARED`): esses não recebem `DestroyIcon`.

use std::marker::PhantomData;
use windows::Win32::Foundation::{HWND, RPC_E_CHANGED_MODE};
use windows::Win32::Graphics::Gdi::{CreateCompatibleDC, DeleteDC, GetDC, HDC, HGDIOBJ, ReleaseDC, SelectObject};
use windows::Win32::System::Com::{COINIT, CoInitializeEx, CoUninitialize};

/// Marca de `!Send` e `!Sync`: o recurso só pode ser solto na thread que o criou.
type NotSend = PhantomData<*const ()>;

/// DC de memória de `CreateCompatibleDC`; solto com `DeleteDC`.
pub struct Dc(HDC, NotSend);

impl Dc {
    /// `None` se o Windows não criar o DC.
    pub fn compatible(with: Option<HDC>) -> Option<Dc> {
        // SAFETY: `with` vai por valor: um DC inválido faz a API devolver nulo, e só um DC
        // criado aqui (não nulo) entra na guarda.
        let dc = unsafe { CreateCompatibleDC(with) };
        (!dc.is_invalid()).then_some(Dc(dc, PhantomData))
    }

    pub fn get(&self) -> HDC {
        self.0
    }
}

impl Drop for Dc {
    fn drop(&mut self) {
        // SAFETY: o DC veio do `CreateCompatibleDC` do `compatible` e esta guarda (sem `Clone`)
        // é a única dona: um `DeleteDC` só, na thread que o criou (`NotSend`).
        unsafe {
            let _ = DeleteDC(self.0);
        }
    }
}

/// DC de `GetDC`; solto com `ReleaseDC` (na mesma thread do `GetDC`).
pub struct WindowDc(Option<HWND>, HDC, NotSend);

impl WindowDc {
    /// O DC da janela, ou da tela inteira com `None`.
    pub fn get_dc(hwnd: Option<HWND>) -> Option<WindowDc> {
        // SAFETY: a janela vai por valor: se ela não existe, o DC vem nulo e não há guarda.
        let dc = unsafe { GetDC(hwnd) };
        (!dc.is_invalid()).then_some(WindowDc(hwnd, dc, PhantomData))
    }

    pub fn get(&self) -> HDC {
        self.1
    }
}

impl Drop for WindowDc {
    fn drop(&mut self) {
        // SAFETY: par do `GetDC` do `get_dc`: a mesma janela e o mesmo DC, uma vez só (sem
        // `Clone`) e na mesma thread (`NotSend`). Com a janela já destruída, só falha.
        unsafe {
            ReleaseDC(self.0, self.1);
        }
    }
}

/// Um `SelectObject` que devolve o objeto antigo ao DC na saída.
///
/// Declare depois do DC e do objeto selecionado, para cair antes deles.
pub struct Select(HDC, HGDIOBJ, NotSend);

impl Select {
    /// # Safety
    /// `dc` e `obj` precisam estar vivos até esta guarda cair.
    pub unsafe fn new(dc: HDC, obj: HGDIOBJ) -> Select {
        // SAFETY: `dc` e `obj` estão vivos pelo contrato desta função, e continuam até o `Drop`
        // pôr o objeto antigo de volta.
        let old = unsafe { SelectObject(dc, obj) };
        Select(dc, old, PhantomData)
    }
}

impl Drop for Select {
    fn drop(&mut self) {
        if !self.1.is_invalid() {
            // SAFETY: o contrato do `new` mantém o DC vivo até aqui, e `self.1` é o objeto que o
            // `SelectObject` de lá tirou dele.
            unsafe {
                SelectObject(self.0, self.1);
            }
        }
    }
}

/// `CoInitializeEx` da thread, balanceado com `CoUninitialize` na saída.
///
/// O `S_FALSE` (a thread já estava no mesmo apartamento) conta como sucesso e
/// também precisa de `CoUninitialize`. O `RPC_E_CHANGED_MODE` (já estava no
/// outro) é falha e **não** pode receber `CoUninitialize`: a thread segue no
/// apartamento que já tinha.
///
/// Declare antes dos objetos COM da thread, para cair depois deles (o
/// Direct2D e o DirectWrite dos `thread_local` ficam de fora: são criados sem o
/// COM e não dependem do apartamento).
#[must_use = "a guarda desfaz o CoInitializeEx quando cai"]
pub struct ComInit(bool, NotSend);

impl ComInit {
    /// # Safety
    /// Os objetos do apartamento criados ou recebidos nesta thread (WASAPI, WIC,
    /// UI Automation, shell, WinRT) caem antes da guarda.
    pub unsafe fn new(mode: COINIT) -> ComInit {
        // SAFETY: o argumento reservado vai nulo, como a API pede, e um `mode` inválido volta como
        // erro. Cada sucesso é desfeito uma vez, no `Drop`, nesta mesma thread (`NotSend`).
        let hr = unsafe { CoInitializeEx(None, mode) };
        if hr == RPC_E_CHANGED_MODE {
            crate::audio::log::warn("COM: a thread já estava em outro apartamento");
        }
        ComInit(hr.is_ok(), PhantomData)
    }

    /// Se o `CoInitializeEx` deu certo (e o `CoUninitialize` vai rodar).
    #[cfg(test)]
    pub fn ok(&self) -> bool {
        self.0
    }
}

impl Drop for ComInit {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: só o `CoInitializeEx` que deu certo chega aqui (`self.0`), uma vez e na thread
            // dele (`NotSend`). Pelo contrato do `new`, os objetos do apartamento já caíram.
            unsafe { CoUninitialize() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, GetCurrentObject, OBJ_BITMAP};
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED};
    use windows::core::Owned;

    /// S_OK, depois S_FALSE (mesmo apartamento) contam; RPC_E_CHANGED_MODE não.
    #[test]
    fn com_init_balanceia_s_false_e_nao_o_changed_mode() {
        std::thread::spawn(|| {
            // SAFETY: a thread do teste não cria objeto COM nenhum.
            let a = unsafe { ComInit::new(COINIT_MULTITHREADED) };
            assert!(a.ok());
            // SAFETY: idem, e cai antes da primeira.
            let b = unsafe { ComInit::new(COINIT_MULTITHREADED) };
            assert!(b.ok(), "S_FALSE precisa de CoUninitialize");
            // SAFETY: idem; o apartamento é outro, e a guarda não desfaz nada.
            let c = unsafe { ComInit::new(COINIT_APARTMENTTHREADED) };
            assert!(!c.ok(), "RPC_E_CHANGED_MODE não pode receber CoUninitialize");
        })
        .join()
        .unwrap();
    }

    /// O `Select` cai antes do bitmap e devolve o objeto antigo ao DC.
    #[test]
    fn select_devolve_o_objeto_antigo() {
        let dc = Dc::compatible(None).unwrap();
        // SAFETY: `dc` vive até o fim do teste; a chamada só devolve o bitmap que está nele.
        let before = unsafe { GetCurrentObject(dc.get(), OBJ_BITMAP) };
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: 4,
                biHeight: -4,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        // SAFETY: `bmi` (32 bpp, sem paleta) e `bits` são desta pilha, e os bits não são lidos. O
        // bitmap novo não tem outro dono, e só o `Owned` o apaga.
        let bmp = unsafe { Owned::new(CreateDIBSection(Some(dc.get()), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap()) };
        {
            // SAFETY: `dc` e `bmp` são de fora deste bloco: o `_sel` cai antes dos dois.
            let _sel = unsafe { Select::new(dc.get(), (*bmp).into()) };
            // SAFETY: com o `_sel` ainda de pé, o DC está vivo; só consulta o bitmap selecionado.
            assert_eq!(unsafe { GetCurrentObject(dc.get(), OBJ_BITMAP) }.0, bmp.0);
        }
        // SAFETY: o `dc` só cai no fim do teste; o bitmap devolvido é comparado, não usado.
        assert_eq!(unsafe { GetCurrentObject(dc.get(), OBJ_BITMAP) }.0, before.0);
    }
}
