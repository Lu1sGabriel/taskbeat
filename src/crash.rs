//! `crash.log`: o que o app registra quando um panic o fecha (a release usa
//! `panic = "abort"`; o gancho roda antes do `abort`). Fica no PC, para a
//! pessoa mandar se quiser.
//!
//! - **Só falhas:** a mensagem, a linha do código, a thread e a pilha. Nada de
//!   música, título ou caminho de arquivo: a mensagem de um panic pode citar o
//!   que o causou (o `Err` de um `unwrap`, os dois lados de um `assert_eq`; as
//!   versões antigas do Rust, até o texto de uma fatia inválida), então o que vem
//!   entre aspas ou crases sai antes de gravar ([`redact`]).
//! - **O gancho não pode falhar nem travar:** nenhuma trava nossa, nenhum
//!   `unwrap`, nada na saída padrão (no host da extensão ela é o protocolo do
//!   navegador). O que ele precisa do sistema é lido na instalação.
//! - **Só panics do Rust.** Uma violação de acesso, uma pilha estourada ou o
//!   `abort` de outra biblioteca não passam por aqui (no Windows ficam no
//!   registro de erros do sistema, que continua valendo).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Passou disso, o `crash.log` vira `crash.log.old`.
const MAX_LOG: u64 = 256 * 1024;
/// Maior registro de um panic (a pilha de uma recursão é enorme).
const MAX_ENTRY: usize = 32 * 1024;

struct Info {
    path: PathBuf,
    /// "Windows 26300", "macOS 15.1", "Ubuntu 24.04"…
    os: String,
    /// Qual processo: o app, o instalador, o host da extensão…
    role: &'static str,
}

static INFO: OnceLock<Info> = OnceLock::new();

/// Instala o gancho. Antes de qualquer thread.
pub fn install(role: &'static str) {
    if let Some(path) = default_path() {
        install_at(path, os_name(), role);
    }
}

fn install_at(path: PathBuf, os: String, role: &'static str) {
    if INFO.set(Info { path, os, role }).is_err() {
        return;
    }
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("sem nome");
        // `file()` é o caminho na máquina que compilou, não um arquivo da pessoa.
        let (file, line) = info.location().map_or(("?", 0), |l| (l.file(), l.line()));
        let msg = redact(info.payload_as_str().unwrap_or("(sem mensagem)"));
        // `{:#}`: com os endereços (a release não tem símbolos). O da `install`
        // dá a base do executável, que muda a cada vez que ele abre.
        let bt = std::backtrace::Backtrace::force_capture();
        note(&format!("panic na thread \"{name}\" em {file}:{line}: {msg}\n  base: crash::install em {:#x}\n{bt:#}", install as *const () as usize));
        default(info);
    }));
}

/// Anota uma falha que não é um panic.
pub fn note(text: &str) {
    if let Some(i) = INFO.get() {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        append(&i.path, &format!("{t} Taskbeat {} {} {} ({}): {text}", env!("CARGO_PKG_VERSION"), i.os, std::env::consts::ARCH, i.role));
    }
}

/// Uma gravação só, inteira: dois processos anotando juntos não se misturam.
fn append(path: &Path, text: &str) {
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_LOG) {
        let mut old = path.as_os_str().to_os_string();
        old.push(".old");
        let _ = std::fs::rename(path, old);
    }
    let mut end = text.len().min(MAX_ENTRY);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    // Sem o `.lock()` de ninguém: um `File` próprio, no modo de acrescentar.
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let mut bytes = Vec::with_capacity(end + 1);
        bytes.extend_from_slice(&text.as_bytes()[..end]);
        bytes.push(b'\n');
        let _ = f.write_all(&bytes);
    }
}

/// A mensagem sem o que ela cita: some tudo entre aspas ou crases, menos os
/// nomes do próprio Rust. Uma aspa sem par corta o resto.
fn redact(msg: &str) -> String {
    const KEEP: &[&str] =
        &["Result::unwrap()", "Option::unwrap()", "Result::unwrap_err()", "Err", "Ok", "None", "Some", "(left == right)", "left == right", "left != right"];
    let mut out = String::new();
    let mut rest = msg.lines().next().unwrap_or("");
    while let Some(i) = rest.find(['"', '`', '\'', '‘', '“']) {
        let (before, tail) = rest.split_at(i);
        out.push_str(before);
        let Some(open) = tail.chars().next() else { break };
        let body = &tail[open.len_utf8()..];
        let close = match open {
            '‘' => '’',
            '“' => '”',
            c => c,
        };
        // A última aspa da linha: o texto citado pode ter aspas dentro.
        let end = match open {
            '`' => body.find(close),
            _ => body.rfind(close),
        };
        let Some(end) = end else {
            out.push('…');
            return out;
        };
        let quoted = &body[..end];
        if KEEP.contains(&quoted) {
            out.push_str(quoted);
        } else {
            out.push('…');
        }
        rest = &body[end + close.len_utf8()..];
    }
    out.push_str(rest);
    out.chars().take(400).collect()
}

#[cfg(windows)]
fn default_path() -> Option<PathBuf> {
    // Na pasta da config (`%APPDATA%\Taskbeat`).
    Some(crate::config::Config::path()?.parent()?.join("crash.log"))
}

#[cfg(target_os = "macos")]
fn default_path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join("Library/Logs/Taskbeat/crash.log"))
}

#[cfg(target_os = "linux")]
fn default_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))?;
    Some(base.join("taskbeat").join("crash.log"))
}

#[cfg(windows)]
fn os_name() -> String {
    format!("Windows {}", crate::system::windows_build())
}

#[cfg(target_os = "macos")]
fn os_name() -> String {
    let v = objc2_foundation::NSProcessInfo::processInfo().operatingSystemVersion();
    format!("macOS {}.{}.{}", v.majorVersion, v.minorVersion, v.patchVersion)
}

#[cfg(target_os = "linux")]
fn os_name() -> String {
    let text = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let name = text.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map(|n| n.trim_matches('"').to_string());
    name.unwrap_or_else(|| "Linux".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mensagem_nao_leva_o_texto_citado() {
        // Mensagens de verdade, do Rust em uso.
        let title = "Canção Secreta";
        let text = |r: std::thread::Result<usize>| {
            let e = r.unwrap_err();
            e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap()
        };
        let slice = text(std::panic::catch_unwind(|| title[..4].len()));
        assert!(slice.contains("char boundary") && !redact(&slice).contains("Secreta"), "{slice}");
        let unwrap = text(std::panic::catch_unwind(|| std::hint::black_box(Err::<usize, String>(title.into())).unwrap()));
        assert!(unwrap.contains("Secreta") && !redact(&unwrap).contains("Secreta"), "{unwrap}");
        let cases = [
            (
                "byte index 4 is not a char boundary; it is inside 'ç' (bytes 3..5) of `Canção Secreta`",
                "byte index 4 is not a char boundary; it is inside … (bytes 3..5) of …",
            ),
            (
                "called `Result::unwrap()` on an `Err` value: Error { path: \"C:\\\\Músicas\\\\a.mp3\" }",
                "called Result::unwrap() on an Err value: Error { path: … }",
            ),
            ("called `Option::unwrap()` on a `None` value", "called Option::unwrap() on a None value"),
            ("index out of bounds: the len is 6 but the index is 6", "index out of bounds: the len is 6 but the index is 6"),
            ("abriu \"uma aspa sem par", "abriu …"),
            ("título \"a\" e \"b\" juntos", "título … juntos"),
            ("primeira\nsegunda com título", "primeira"),
            ("", ""),
        ];
        for (msg, want) in cases {
            assert_eq!(redact(msg), want);
        }
        assert_eq!(redact(&"x".repeat(5000)).len(), 400);
    }

    #[test]
    fn o_arquivo_tem_teto_e_uma_copia() {
        let d = std::env::temp_dir().join(format!("taskbeat-crash-teto-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("sub").join("crash.log");
        append(&p, "um");
        append(&p, &"é".repeat(MAX_ENTRY));
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.starts_with("um\né") && text.ends_with("é\n"));
        assert!(text.len() <= MAX_ENTRY + 4);
        std::fs::write(&p, vec![b'x'; MAX_LOG as usize + 1]).unwrap();
        append(&p, "novo");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "novo\n");
        assert_eq!(std::fs::metadata(d.join("sub").join("crash.log.old")).unwrap().len(), MAX_LOG + 1);
        // Uma pasta no lugar do arquivo: não grava, e não dá panic.
        append(&d, "x");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Só roda como filho do teste abaixo: instala o gancho e provoca um panic.
    #[test]
    #[ignore]
    fn filho_que_cai() {
        let Some(p) = std::env::var_os("TASKBEAT_CRASH_TEST") else { return };
        install_at(p.into(), "teste".into(), "filho");
        let _ = std::thread::Builder::new().name("caiu".into()).spawn(|| panic!("o título \"Música Secreta\" quebrou")).unwrap().join();
    }

    /// Num processo à parte, um panic de propósito grava o registro, e nada sai
    /// na saída padrão além do que o próprio teste imprime.
    #[test]
    fn um_panic_grava_o_registro() {
        let d = std::env::temp_dir().join(format!("taskbeat-crash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("crash.log");
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["crash::tests::filho_que_cai", "--exact", "--ignored", "--nocapture", "--test-threads=1"])
            .env("TASKBEAT_CRASH_TEST", &p)
            .output()
            .unwrap();
        let text = std::fs::read_to_string(&p).unwrap_or_default();
        assert!(text.contains("teste") && text.contains("(filho): panic na thread \"caiu\" em "), "{text}");
        assert!(text.contains("crash.rs:") && text.contains(": o título … quebrou"), "{text}");
        assert!(text.contains("base: crash::install em 0x") && text.contains("\n   0: "), "{text}");
        assert!(!text.contains("Secreta"), "{text}");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(!stdout.contains("panic") && !stdout.contains("quebrou"), "{stdout}");
        // O gancho padrão continua rodando (a saída de erro).
        assert!(String::from_utf8_lossy(&out.stderr).contains("quebrou"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
