//! Utilidades do sistema no Linux: cor de destaque e tema (portal do
//! freedesktop), abrir ao iniciar a sessão (`~/.config/autostart`), abrir
//! arquivos, "acordar" a thread principal e registro de diagnóstico.

use crate::render::{Colors, Rgb};
use std::os::fd::RawFd;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

pub const APP_ID: &str = "io.github.lu1sgabriel.taskbeat";

// ---------------------------------------------------------------- acordar a thread principal

/// Pipe que tira a thread principal do `poll` (mídia mudou, menu da bandeja…).
struct Wake {
    read: RawFd,
    write: RawFd,
}

fn wake_pipe() -> &'static Wake {
    static W: OnceLock<Wake> = OnceLock::new();
    W.get_or_init(|| {
        // Sem descritores livres o `pipe2` falha e não escreve nada: -1 (que o
        // `poll`, o `read` e o `write` ignoram) em vez de 0, a entrada padrão.
        let mut fds = [-1; 2];
        // SAFETY: o `fds` tem os dois `int` que o `pipe2` escreve.
        if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
            log::warn("pipe de acordar não criado");
        }
        Wake { read: fds[0], write: fds[1] }
    })
}

/// Byte de "acordar" e byte de "um sinal pediu para sair" (`SIGINT`/`SIGTERM`).
const WAKE_BYTE: u8 = 1;
const STOP_BYTE: u8 = 2;

/// O lado de escrita do pipe para o tratador de sinal (que não pode usar o
/// `OnceLock`): -1 até o pipe existir.
static SIGNAL_FD: AtomicI32 = AtomicI32::new(-1);

/// Acorda a thread principal (de qualquer thread).
pub fn wake() {
    let b = WAKE_BYTE;
    // SAFETY: um byte, de uma variável local; o pipe nunca é fechado, e com ele
    // cheio o `write` volta na hora (`O_NONBLOCK`).
    unsafe { libc::write(wake_pipe().write, (&b as *const u8).cast(), 1) };
}

/// Lado de leitura (para o `poll` da thread principal).
pub fn wake_fd() -> RawFd {
    wake_pipe().read
}

/// Esvazia o pipe depois de acordar. `true`: um sinal pediu para o app sair.
pub fn drain_wake() -> bool {
    let mut buf = [0u8; 64];
    let mut stop = false;
    loop {
        // SAFETY: o kernel escreve no máximo os 64 bytes do `buf`, que é desta
        // função; o pipe nunca é fechado.
        let n = unsafe { libc::read(wake_pipe().read, buf.as_mut_ptr().cast(), buf.len()) };
        if n <= 0 {
            break;
        }
        stop |= buf[..n as usize].contains(&STOP_BYTE);
    }
    stop
}

/// `SIGINT` e `SIGTERM` viram um byte no pipe de acordar: o tratador só pode
/// chamar funções seguras em sinal, e `write` é uma delas. O pipe é criado
/// antes de o tratador existir.
pub fn stop_on_signals() {
    let fd = wake_pipe().write;
    if fd < 0 {
        // Sem onde avisar, o tratador engoliria o sinal: fica o padrão (encerrar).
        return;
    }
    SIGNAL_FD.store(fd, Ordering::Relaxed);
    extern "C" fn on_signal(_: libc::c_int) {
        let fd = SIGNAL_FD.load(Ordering::Relaxed);
        if fd >= 0 {
            let b = STOP_BYTE;
            // SAFETY: `write` é seguro num tratador; o `errno` do código
            // interrompido é devolvido como estava.
            unsafe {
                let errno = *libc::__errno_location();
                libc::write(fd, (&b as *const u8).cast(), 1);
                *libc::__errno_location() = errno;
            }
        }
    }
    // SAFETY: zero é um valor válido de todos os campos do `sigaction` (o
    // `sa_restorer` é um `Option`). Sem `SA_SIGINFO`, o tratador tem a assinatura
    // certa (um `c_int`), e ele só usa um atômico, o `errno` e o `write`. O `sa` é
    // copiado na chamada.
    unsafe {
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = on_signal as *const () as libc::sighandler_t;
        libc::sigemptyset(&mut sa.sa_mask);
        sa.sa_flags = libc::SA_RESTART;
        libc::sigaction(libc::SIGINT, &sa, std::ptr::null_mut());
        libc::sigaction(libc::SIGTERM, &sa, std::ptr::null_mut());
    }
}

/// Threads de segundo plano: prioridade baixa (não disputa com o que o usuário faz).
pub fn background_thread() {
    // SAFETY: só números; no Linux o `who` 0 é a thread que chama.
    unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 5) };
}

// ---------------------------------------------------------------- cores

/// Cor de destaque e tema do sistema pelo portal (GNOME 47+, KDE e outros);
/// sem portal, o azul do GNOME e tema escuro.
pub fn colors(palette: crate::config::Palette) -> Colors {
    let (accent, dark) = portal_appearance();
    let accent = accent.unwrap_or([0.21, 0.52, 0.89]);
    let light = crate::render::lerp3(accent, [1.0; 3], 0.25);
    Colors { palette, accent, accent_light: light, light_taskbar: !dark.unwrap_or(true), album: None }
}

/// O que o portal disse (cor de destaque, tema escuro). Lido numa thread de
/// fundo (a chamada espera o portal responder, até 600 ms) e atualizado pelo
/// sinal `SettingChanged`: até chegar, valem os padrões.
static APPEARANCE: Mutex<(Option<Rgb>, Option<bool>)> = Mutex::new((None, None));
/// Sobe quando o portal muda algo: quem usa as cores relê.
static APPEARANCE_VERSION: AtomicU64 = AtomicU64::new(0);

const SETTINGS_IFACE: &str = "org.freedesktop.portal.Settings";
const APPEARANCE_NS: &str = "org.freedesktop.appearance";

/// Muda a cada mudança de aparência vinda do portal.
pub fn appearance_version() -> u64 {
    APPEARANCE_VERSION.load(Ordering::Relaxed)
}

fn portal_appearance() -> (Option<Rgb>, Option<bool>) {
    *APPEARANCE.lock().unwrap_or_else(|e| e.into_inner())
}

/// O valor pode vir dentro de outro variant (versões antigas do portal).
fn inner_variant(v: &dyn dbus::arg::RefArg) -> &dyn dbus::arg::RefArg {
    match v.as_iter() {
        Some(mut it) if v.signature().starts_with('v') => it.next().map(inner_variant).unwrap_or(v),
        _ => v,
    }
}

/// Guarda o valor de uma chave. `true` se mudou algo.
fn apply_setting(key: &str, v: &dyn dbus::arg::RefArg) -> bool {
    let v = inner_variant(v);
    let mut cur = APPEARANCE.lock().unwrap_or_else(|e| e.into_inner());
    let before = *cur;
    match key {
        "accent-color" => {
            let c: Vec<f64> = v.as_iter().map(|it| it.filter_map(|x| x.as_f64()).collect()).unwrap_or_default();
            if c.len() == 3 && c.iter().all(|x| (0.0..=1.0).contains(x)) {
                cur.0 = Some([c[0] as f32, c[1] as f32, c[2] as f32]);
            }
        }
        "color-scheme" => {
            if let Some(s) = v.as_u64() {
                cur.1 = Some(s != 2);
            }
        }
        _ => {}
    }
    *cur != before
}

fn publish_appearance() {
    APPEARANCE_VERSION.fetch_add(1, Ordering::Relaxed);
    wake();
}

/// Lê a aparência do portal numa thread de fundo e acompanha as mudanças.
pub fn watch_portal() {
    let _ = std::thread::Builder::new().name("portal".into()).spawn(|| {
        background_thread();
        loop {
            portal_session();
            // Sem D-Bus (ou o portal caiu): tenta de novo, sem pressa.
            std::thread::sleep(Duration::from_secs(30));
        }
    });
}

/// Uma conexão com o portal, até ela cair.
fn portal_session() {
    use dbus::arg::{RefArg, Variant};
    use dbus::blocking::Connection;
    use dbus::message::MatchRule;
    let Ok(conn) = Connection::new_session() else { return };
    // Assina antes de ler (não perde uma mudança no meio).
    let rule = MatchRule::new_signal(SETTINGS_IFACE, "SettingChanged").with_path("/org/freedesktop/portal/desktop");
    let _ = conn.add_match(rule, |(ns, key, v): (String, String, Variant<Box<dyn RefArg>>), _, _| {
        if ns == APPEARANCE_NS && apply_setting(&key, &*v.0) {
            publish_appearance();
        }
        true
    });
    let proxy = conn.with_proxy("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", Duration::from_millis(600));
    // O `ReadOne` só existe a partir da versão 2 do portal; antes, o `Read`.
    let read = |key: &str| -> Option<Variant<Box<dyn RefArg>>> {
        let one: Result<(Variant<Box<dyn RefArg>>,), _> = proxy.method_call(SETTINGS_IFACE, "ReadOne", (APPEARANCE_NS, key));
        match one {
            Ok((v,)) => Some(v),
            Err(_) => {
                let (v,): (Variant<Box<dyn RefArg>>,) = proxy.method_call(SETTINGS_IFACE, "Read", (APPEARANCE_NS, key)).ok()?;
                Some(v)
            }
        }
    };
    let mut changed = false;
    for key in ["accent-color", "color-scheme"] {
        if let Some(v) = read(key) {
            changed |= apply_setting(key, &*v.0);
        }
    }
    if changed {
        publish_appearance();
    }
    while conn.process(Duration::from_secs(60)).is_ok() && conn.channel().is_connected() {}
}

// ---------------------------------------------------------------- abrir ao iniciar a sessão

fn config_home() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
}

fn autostart_path() -> Option<PathBuf> {
    Some(config_home()?.join("autostart").join(format!("{APP_ID}.desktop")))
}

/// Como abrir o app: o AppImage (se for um) ou o próprio executável.
fn launch_command() -> Option<String> {
    let exe = std::env::var_os("APPIMAGE").map(PathBuf::from).or_else(|| std::env::current_exe().ok())?;
    let s = exe.display().to_string();
    Some(if s.contains([' ', '"', '\\', '$', '`']) {
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('$', "\\$").replace('`', "\\`"))
    } else {
        s
    })
}

/// Instalado (pacote, AppImage ou ~/.local)? Builds de desenvolvimento não
/// mexem no início com a sessão.
pub fn installed() -> bool {
    if std::env::var_os("APPIMAGE").is_some() {
        return true;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let s = exe.display().to_string();
    !s.contains("/target/") && (s.starts_with("/usr/") || s.starts_with("/opt/") || s.contains("/.local/"))
}

pub fn autostart_enabled() -> bool {
    let Some(p) = autostart_path() else { return false };
    std::fs::read_to_string(p).is_ok_and(|s| !s.lines().any(|l| l.trim() == "Hidden=true" || l.trim() == "X-GNOME-Autostart-enabled=false"))
}

pub fn set_autostart(on: bool) {
    let Some(path) = autostart_path() else { return };
    if !on {
        let _ = std::fs::remove_file(&path);
        return;
    }
    let Some(cmd) = launch_command() else { return };
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=Taskbeat\nComment={}\nExec={cmd}\nIcon=taskbeat\nTerminal=false\nX-GNOME-Autostart-enabled=true\nX-KDE-autostart-after=panel\n",
        crate::i18n::tr("Widget de música")
    );
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&path, text);
}

/// Abre um arquivo no app padrão (editor de texto para o config.toml).
pub fn open_path(p: &std::path::Path) {
    use std::process::Stdio;
    let spawned = std::process::Command::new("xdg-open").arg(p).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    // Espera numa thread (sem isso, o processo terminado fica como zumbi).
    if let Ok(mut child) = spawned {
        let _ = std::thread::Builder::new().name("xdg-open".into()).spawn(move || {
            let _ = child.wait();
        });
    }
}

// ---------------------------------------------------------------- registro

/// Diagnóstico: com `TASKBEAT_LOG=/caminho/arquivo.log` grava cada evento.
pub mod log {
    use std::io::Write;
    use std::sync::OnceLock;

    fn file() -> Option<&'static std::path::PathBuf> {
        static PATH: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
        PATH.get_or_init(|| std::env::var_os("TASKBEAT_LOG").map(Into::into)).as_ref()
    }

    fn write(level: &str, msg: &str) {
        #[cfg(debug_assertions)]
        eprintln!("[{level}] {msg}");
        if let Some(p) = file() {
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
                // Uma escrita só por linha (várias threads gravam no mesmo arquivo).
                let _ = f.write_all(format!("{t:.3} [{level}] {msg}\n").as_bytes());
            }
        }
    }

    pub fn info(msg: &str) {
        write("info", msg);
    }

    pub fn warn(msg: &str) {
        write("warn", msg);
    }
}
