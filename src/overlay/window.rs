//! As janelas do overlay: classes, procedimentos, criação e a ordem na pilha.

use super::*;

/// De quanto em quanto tempo conferir a ordem mesmo sem aviso (segurança).
const Z_CHECK: Duration = Duration::from_secs(2);

fn push(win: Win, ev: Ev) {
    EVENTS.with(|e| e.borrow_mut().push((win, ev)));
}

/// x do mouse na tela quando a mensagem atual foi gerada.
fn screen_x() -> i32 {
    // SAFETY: sem argumentos; devolve por valor a posição guardada na fila
    // desta thread (0 se nunca chegou mensagem).
    (unsafe { GetMessagePos() } & 0xffff) as u16 as i16 as i32
}

fn xy(lp: LPARAM) -> (f32, f32) {
    ((lp.0 & 0xffff) as i16 as f32, ((lp.0 >> 16) & 0xffff) as i16 as f32)
}

/// # Safety
/// `hwnd`, `msg`, `wp` e `lp` são os que o Windows passou ao procedimento da
/// janela `win`, na thread do overlay (chamada só por `widget_proc` e `flyout_proc`).
unsafe fn mouse(win: Win, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let idx = win as usize;
    match msg {
        WM_MOUSEMOVE => {
            let mut t = TRACKING.with(|t| t.get());
            if !t[idx] {
                let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                // SAFETY: `tme` é local, com o `cbSize` do próprio tipo, e o Windows
                // só mexe nele durante a chamada. `hwnd` vem da mensagem em curso.
                let _ = unsafe { TrackMouseEvent(&mut tme) };
                t[idx] = true;
                TRACKING.with(|c| c.set(t));
            }
            let (x, y) = xy(lp);
            push(win, Ev::Move(x, y, screen_x()));
        }
        WM_MOUSELEAVE => {
            let mut t = TRACKING.with(|t| t.get());
            t[idx] = false;
            TRACKING.with(|c| c.set(t));
            push(win, Ev::Leave);
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            // SAFETY: `hwnd` é a janela da mensagem, desta thread. O WM_CAPTURECHANGED
            // que sai daqui só empilha em EVENTS, que não está emprestado agora.
            unsafe { SetCapture(hwnd) };
            let (x, y) = xy(lp);
            push(win, Ev::Down(x, y, screen_x()));
        }
        WM_LBUTTONUP => {
            // O "soltar" vai antes: soltar a captura manda WM_CAPTURECHANGED
            // na hora, e ele não pode cancelar um arrasto que terminou bem.
            let (x, y) = xy(lp);
            push(win, Ev::Up(x, y, screen_x()));
            // SAFETY: sem argumentos; solta a captura desta thread. O
            // WM_CAPTURECHANGED reentra no procedimento com EVENTS já devolvido.
            let _ = unsafe { ReleaseCapture() };
        }
        WM_CAPTURECHANGED => push(win, Ev::CaptureLost),
        WM_MOUSEWHEEL => push(win, Ev::Wheel(((wp.0 >> 16) & 0xffff) as i16)),
        _ => return None,
    }
    Some(LRESULT(0))
}

/// # Safety
/// Só o Windows a chama, como procedimento da classe `TaskbeatWidget`, na thread do overlay.
unsafe extern "system" fn widget_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    if matches!(msg, WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED | WM_SYSCOLORCHANGE) {
        COLORS_DIRTY.with(|c| c.set(true));
    }
    // O `present` (UpdateLayeredWindow) não muda a ordem, mas mudar de
    // posição pode subir a janela junto com a barra.
    // SAFETY: no WM_WINDOWPOSCHANGED o `lp` aponta para o WINDOWPOS do sistema,
    // vivo até o procedimento voltar; só `flags` é lido, por cópia.
    if msg == WM_WINDOWPOSCHANGED && lp.0 != 0 && !unsafe { (*(lp.0 as *const WINDOWPOS)).flags }.contains(SWP_NOZORDER) {
        Z_DIRTY.with(|z| z.set(true));
    }
    // SAFETY: os quatro argumentos são os que o Windows passou para esta mesma
    // chamada, como `mouse` e o DefWindowProcW pedem.
    unsafe { mouse(Win::Widget, hwnd, msg, wp, lp).unwrap_or_else(|| DefWindowProcW(hwnd, msg, wp, lp)) }
}

/// # Safety
/// Só o Windows a chama, como procedimento da classe `TaskbeatFlyout`, na thread do overlay.
unsafe extern "system" fn flyout_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ACTIVATE if (wp.0 & 0xffff) as u32 == WA_INACTIVE => push(Win::Flyout, Ev::Deactivate(lp.0)),
        WM_KEYDOWN if wp.0 == VK_ESCAPE.0 as usize => push(Win::Flyout, Ev::Escape),
        _ => {
            // SAFETY: `mouse` pede os argumentos que o Windows deu ao procedimento
            // do card, e são estes, sem mudança.
            if let Some(r) = unsafe { mouse(Win::Flyout, hwnd, msg, wp, lp) } {
                return r;
            }
        }
    }
    // SAFETY: repassa a mensagem recebida do Windows; o `lp` do WM_ACTIVATE foi
    // guardado só como número.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// # Safety
/// Só o Windows a chama, como procedimento das janelas que não recebem mouse
/// ("A seguir" e o aviso de teclas), na thread que as criou.
unsafe extern "system" fn passive_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        // SAFETY: mensagem não tratada, devolvida ao Windows com os mesmos
        // argumentos; nada daqui lê o que o `lp` aponta.
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// As janelas do overlay. Um tipo fechado: o nome e o procedimento de cada uma
/// valem o processo inteiro, sem depender de quem cria.
#[derive(Clone, Copy)]
pub(super) enum Class {
    Widget,
    UpNext,
    LockKeys,
    Flyout,
    #[cfg(test)]
    Test,
}

impl Class {
    fn parts(self) -> (PCWSTR, WNDPROC, WINDOW_EX_STYLE) {
        match self {
            Class::Widget => (w!("TaskbeatWidget"), Some(widget_proc), WS_EX_NOACTIVATE),
            Class::UpNext => (w!("TaskbeatUpNext"), Some(passive_proc), WS_EX_NOACTIVATE | WS_EX_TRANSPARENT),
            Class::LockKeys => (w!("TaskbeatLockKeys"), Some(passive_proc), WS_EX_NOACTIVATE | WS_EX_TRANSPARENT),
            Class::Flyout => (w!("TaskbeatFlyout"), Some(flyout_proc), WINDOW_EX_STYLE(0)),
            #[cfg(test)]
            Class::Test => (w!("TaskbeatPresentTest"), Some(passive_proc), WS_EX_NOACTIVATE),
        }
    }
}

pub(super) fn create_window(kind: Class) -> windows::core::Result<HWND> {
    let (class, proc_, ex_extra) = kind.parts();
    // SAFETY: sem nome, devolve o módulo do próprio .exe, carregado até o fim do
    // processo, e não conta referência (nada a soltar).
    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None) }?.into();
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: proc_,
        hInstance: hinst,
        lpszClassName: class,
        // SAFETY: IDC_ARROW é um número, não um ponteiro lido; o cursor do sistema é
        // compartilhado e não precisa ser destruído.
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }?,
        ..Default::default()
    };
    // SAFETY: `wc` é local, com o `cbSize` do tipo, e o Windows copia tudo. `class` é
    // sempre um `w!` (estático) e `proc_` uma fn deste .exe: valem até o fim do
    // processo, como a classe. Já registrada, só devolve erro.
    unsafe { RegisterClassExW(&wc) };
    let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | ex_extra;
    // SAFETY: os textos são `w!` estáticos e não há dado de criação (`None`): as
    // mensagens que chegam antes de voltar só tocam nos `thread_local`.
    unsafe { CreateWindowExW(ex, class, w!("Taskbeat"), WS_POPUP, 0, 0, 1, 1, None, None, Some(hinst), None) }
}

impl Overlay {
    /// Faz a barra de tarefas ser a "dona" do widget. O Windows mantém janelas
    /// possuídas sempre acima da dona: quando a barra é ativada (abrir/fechar os
    /// ícones ocultos, clicar no relógio) ela sobe junto com o widget, em vez de
    /// cobri-lo até o próximo quadro (o widget "piscava"). Se o Explorer
    /// reiniciar, a barra nova vira a dona; se a janela tiver sido destruída
    /// junto com a barra antiga, é recriada.
    pub(super) fn attach_to_taskbar(&mut self) {
        // SAFETY: feita para handles que podem ter morrido (a janela cai junto com a
        // barra dona): qualquer valor serve e vira só falso.
        let alive = unsafe { IsWindow(Some(self.hwnd)).as_bool() };
        if !alive {
            match create_window(Class::Widget) {
                Ok(h) => {
                    self.hwnd = h;
                    self.shown = false;
                    self.surface = None;
                    self.last_sig = None;
                    self.owner = None;
                }
                Err(e) => {
                    log::warn(&format!("widget: não deu para recriar a janela: {e}"));
                    return;
                }
            }
        }
        let tb = taskbar::taskbar_hwnd();
        if tb == self.owner {
            return;
        }
        if let Some(tb) = tb {
            // SAFETY: GWLP_HWNDPARENT guarda um HWND, não um ponteiro lido; `self.hwnd` é
            // desta thread e acabou de ser conferida. Uma barra que morreu no meio é erro.
            unsafe {
                SetWindowLongPtrW(self.hwnd, GWLP_HWNDPARENT, tb.0 as isize);
            }
        }
        self.owner = tb;
    }

    /// Se o usuário clicou na barra, ela subiu na ordem Z: voltamos para cima
    /// dela. Olhar a ordem custa até 256 `GetWindow`: só quando algo mudou
    /// (`Z_DIRTY`) ou a cada 2 s.
    pub(super) fn keep_on_top(&mut self) {
        let dirty = std::mem::take(&mut self.z_dirty);
        if !dirty && self.last_z.is_some_and(|t| t.elapsed() < Z_CHECK) {
            return;
        }
        self.last_z = Some(Instant::now());
        if let Some(tray) = taskbar::taskbar_hwnd() {
            if taskbar::taskbar_is_above(self.hwnd, tray) {
                let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
                // SAFETY: só muda a ordem da janela desta thread (HWND_TOPMOST é um valor
                // reservado). O WM_WINDOWPOSCHANGED chega na hora e só liga Z_DIRTY.
                let _ = unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags) };
            }
        }
    }
}
