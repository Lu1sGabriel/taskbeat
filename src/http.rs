//! GET por HTTPS sem bibliotecas de rede: WinHTTP no Windows, o `curl` do
//! sistema no Mac. Pequeno de propósito e comum a quem precisar de rede (o
//! atualizador; a letra das músicas também pode usar).
//!
//! - Só `https://`. `http://` é aceito apenas para o próprio PC (127.0.0.1,
//!   localhost), nos testes com um servidor local.
//! - Segue redirecionamentos (os downloads das releases do GitHub passam por
//!   outro domínio), nunca de HTTPS para HTTP.
//! - Corpo em bytes, com limite de tamanho: passou do limite, desiste.
//! - Usa o proxy do sistema e desiste depois de alguns segundos sem resposta.

/// Por que um pedido não deu certo. O texto de cada um é o detalhe técnico
/// (registro); quem mostra algo à pessoa olha a variante.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HttpError {
    /// Endereço ou cabeçalho recusado antes de sair qualquer pedido.
    Invalid(String),
    Net(NetKind, String),
    /// A conexão segura não se completou (certificado, versão do TLS…).
    Tls(String),
    /// O servidor respondeu algo que não dá para ler como HTTP.
    Protocol(String),
    /// O corpo passou do limite pedido.
    TooLarge,
    /// O próprio cliente falhou (sem `curl`, sem memória…).
    Internal(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetKind {
    /// O nome do servidor não foi encontrado.
    Resolve,
    /// Nome encontrado, conexão recusada ou sem caminho até lá.
    Connect,
    Timeout,
    /// A conexão caiu depois de aberta.
    Dropped,
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HttpError::Invalid(s) | HttpError::Net(_, s) | HttpError::Tls(s) | HttpError::Protocol(s) | HttpError::Internal(s) => f.write_str(s),
            HttpError::TooLarge => f.write_str("resposta grande demais"),
        }
    }
}

/// Resposta: código HTTP, corpo e o `Retry-After` (s), se o servidor mandou um
/// em segundos (só no Windows: o `curl` daqui não expõe o cabeçalho).
#[derive(Clone, Debug, Default)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
    pub retry_after: Option<u64>,
}

impl Response {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// Corpo como texto (UTF-8; bytes inválidos viram "�").
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// User-Agent padrão (o GitHub recusa pedidos sem um).
pub fn user_agent() -> String {
    format!("Taskbeat/{} (+https://github.com/Lu1sGabriel/taskbeat)", env!("CARGO_PKG_VERSION"))
}

/// Endereço já separado em partes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Url<'a> {
    pub secure: bool,
    pub host: &'a str,
    pub port: u16,
    /// Caminho com a consulta (`/a/b?c=d`); "/" se vier vazio.
    pub path: &'a str,
}

fn loopback(host: &str) -> bool {
    host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost")
}

/// Separa `https://host[:porta]/caminho`. Recusa usuário/senha no endereço,
/// IPv6 entre colchetes e `http://` fora do próprio PC.
pub(crate) fn parse_url(url: &str) -> Result<Url<'_>, HttpError> {
    let bad = |what: &str| HttpError::Invalid(format!("{what}: {url}"));
    let (secure, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        return Err(bad("endereço sem https"));
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(end);
    if authority.is_empty() || authority.contains(['@', '[', ']', ' ', '\\']) {
        return Err(bad("endereço inválido"));
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().map_err(|_| bad("porta inválida"))?),
        None => (authority, if secure { 443 } else { 80 }),
    };
    if host.is_empty() || port == 0 {
        return Err(bad("endereço inválido"));
    }
    if !secure && !loopback(host) {
        return Err(bad("só HTTPS"));
    }
    let path = path.split('#').next().unwrap_or("");
    let path = if path.is_empty() { "/" } else { path };
    if path.chars().any(|c| c.is_control() || c == ' ') {
        return Err(bad("endereço inválido"));
    }
    Ok(Url { secure, host, port, path })
}

/// Cabeçalhos aceitos: nome e valor sem quebras de linha (não dá para injetar
/// outro cabeçalho pelo valor).
fn header_ok(name: &str, value: &str) -> bool {
    !name.is_empty() && !name.contains([':', '\r', '\n']) && !value.contains(['\r', '\n'])
}

/// Prazos de um pedido: resolver o nome, conectar, enviar e cada leitura (ms,
/// no Windows), e o total do `curl` (s, no Mac e no Linux).
#[derive(Clone, Copy, Debug)]
pub struct Timeouts {
    pub resolve_ms: i32,
    pub connect_ms: i32,
    pub send_ms: i32,
    pub receive_ms: i32,
    // Só o `curl` usa.
    #[cfg_attr(windows, allow(dead_code))]
    pub total_s: u32,
}

/// O padrão (o atualizador baixa arquivos grandes).
pub const TIMEOUTS: Timeouts = Timeouts { resolve_ms: 10_000, connect_ms: 10_000, send_ms: 10_000, receive_ms: 30_000, total_s: 180 };
/// A letra: respostas de poucos KB; um servidor lento desiste cedo.
pub const TIMEOUTS_LYRICS: Timeouts = Timeouts { resolve_ms: 5_000, connect_ms: 5_000, send_ms: 5_000, receive_ms: 8_000, total_s: 20 };

/// GET em `url` com os cabeçalhos dados (um `User-Agent` neles substitui o
/// padrão). Corpo maior que `max_bytes` é erro.
pub fn get(url: &str, headers: &[(&str, &str)], max_bytes: usize) -> Result<Response, HttpError> {
    get_with(url, headers, max_bytes, TIMEOUTS)
}

/// Como `get`, com os prazos dados.
pub fn get_with(url: &str, headers: &[(&str, &str)], max_bytes: usize, t: Timeouts) -> Result<Response, HttpError> {
    let u = parse_url(url)?;
    if let Some((n, _)) = headers.iter().find(|(n, v)| !header_ok(n, v)) {
        return Err(HttpError::Invalid(format!("cabeçalho inválido: {n}")));
    }
    let ua = headers.iter().find(|(n, _)| n.eq_ignore_ascii_case("user-agent")).map(|(_, v)| v.to_string()).unwrap_or_else(user_agent);
    let rest: Vec<(&str, &str)> = headers.iter().copied().filter(|(n, _)| !n.eq_ignore_ascii_case("user-agent")).collect();
    imp::get(&u, &ua, &rest, max_bytes, t)
}

// ---------------------------------------------------------------- Windows

#[cfg(windows)]
mod imp {
    use super::{HttpError, NetKind, Response, Timeouts, Url};
    use windows::Win32::Networking::WinHttp::*;
    use windows::core::{HSTRING, PCWSTR, w};

    struct Handle(*mut core::ffi::c_void);

    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: só o `open` cria um `Handle`, de um HINTERNET recém-aberto, e o tipo não tem `Clone`:
                // é fechado uma vez só. Os filhos (`req`, `conn`) são declarados depois e caem antes.
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    fn open(h: *mut core::ffi::c_void, what: &str) -> Result<Handle, HttpError> {
        if h.is_null() { Err(classify(what, windows::core::Error::from_thread())) } else { Ok(Handle(h)) }
    }

    /// O código do WinHTTP vem dentro do HRESULT (`HRESULT_FROM_WIN32`).
    pub(super) fn classify(what: &str, e: windows::core::Error) -> HttpError {
        let detail = format!("{what}: {e}");
        let code = e.code().0 as u32;
        if code >> 16 != 0x8007 {
            return HttpError::Internal(detail);
        }
        match code & 0xFFFF {
            ERROR_WINHTTP_NAME_NOT_RESOLVED => HttpError::Net(NetKind::Resolve, detail),
            ERROR_WINHTTP_CANNOT_CONNECT | ERROR_WINHTTP_AUTODETECTION_FAILED | ERROR_WINHTTP_UNABLE_TO_DOWNLOAD_SCRIPT => {
                HttpError::Net(NetKind::Connect, detail)
            }
            ERROR_WINHTTP_TIMEOUT => HttpError::Net(NetKind::Timeout, detail),
            ERROR_WINHTTP_CONNECTION_ERROR => HttpError::Net(NetKind::Dropped, detail),
            ERROR_WINHTTP_SECURE_FAILURE
            | ERROR_WINHTTP_SECURE_CHANNEL_ERROR
            | ERROR_WINHTTP_SECURE_CERT_DATE_INVALID
            | ERROR_WINHTTP_SECURE_CERT_CN_INVALID
            | ERROR_WINHTTP_SECURE_INVALID_CA
            | ERROR_WINHTTP_SECURE_CERT_REV_FAILED
            | ERROR_WINHTTP_SECURE_INVALID_CERT
            | ERROR_WINHTTP_SECURE_CERT_REVOKED
            | ERROR_WINHTTP_SECURE_CERT_WRONG_USAGE
            | ERROR_WINHTTP_CLIENT_AUTH_CERT_NEEDED => HttpError::Tls(detail),
            ERROR_WINHTTP_INVALID_SERVER_RESPONSE | ERROR_WINHTTP_REDIRECT_FAILED => HttpError::Protocol(detail),
            _ => HttpError::Internal(detail),
        }
    }

    fn header_u32(req: &Handle, info: u32) -> Option<u32> {
        let mut v = 0u32;
        let mut len = std::mem::size_of::<u32>() as u32;
        let mut idx = 0u32;
        // SAFETY: o `req` emprestado está aberto. Com `WINHTTP_QUERY_FLAG_NUMBER` a API escreve um u32, e o
        // `len` diz que é só isso que cabe em `v`; os três são desta pilha.
        unsafe {
            WinHttpQueryHeaders(req.0, info | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut v as *mut u32 as *mut _), &mut len, &mut idx).ok().map(|_| v)
        }
    }

    pub fn get(u: &Url, ua: &str, headers: &[(&str, &str)], max: usize, t: Timeouts) -> Result<Response, HttpError> {
        // SAFETY: sessão síncrona (sem `WINHTTP_FLAG_ASYNC`): nenhum buffer é lido ou escrito depois que a
        // chamada volta, e os textos temporários duram a instrução. Os três handles vivem até o fim. O
        // `WinHttpReadData` escreve até `avail` bytes, o espaço que o `resize` acabou de abrir no `body`.
        unsafe {
            let session = open(WinHttpOpen(&HSTRING::from(ua), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0), "WinHttpOpen")?;
            let _ = WinHttpSetTimeouts(session.0, t.resolve_ms, t.connect_ms, t.send_ms, t.receive_ms);
            let flags = (WINHTTP_DECOMPRESSION_FLAG_GZIP | WINHTTP_DECOMPRESSION_FLAG_DEFLATE).to_le_bytes();
            let _ = WinHttpSetOption(Some(session.0), WINHTTP_OPTION_DECOMPRESSION, Some(&flags));
            let conn = open(WinHttpConnect(session.0, &HSTRING::from(u.host), u.port, 0), "WinHttpConnect")?;
            let secure = if u.secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
            let req = open(
                WinHttpOpenRequest(conn.0, w!("GET"), &HSTRING::from(u.path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), secure),
                "WinHttpOpenRequest",
            )?;
            let extra: String = headers.iter().map(|(n, v)| format!("{n}: {v}\r\n")).collect();
            let extra: Vec<u16> = extra.encode_utf16().collect();
            WinHttpSendRequest(req.0, (!extra.is_empty()).then_some(&extra[..]), None, 0, 0, 0).map_err(|e| classify("envio", e))?;
            WinHttpReceiveResponse(req.0, std::ptr::null_mut()).map_err(|e| classify("resposta", e))?;
            let status = header_u32(&req, WINHTTP_QUERY_STATUS_CODE).unwrap_or(0) as u16;
            let retry_after = header_u32(&req, WINHTTP_QUERY_RETRY_AFTER).map(|v| v as u64);
            if header_u32(&req, WINHTTP_QUERY_CONTENT_LENGTH).is_some_and(|n| n as usize > max) {
                return Err(HttpError::TooLarge);
            }
            let mut body = Vec::new();
            loop {
                let mut avail = 0u32;
                WinHttpQueryDataAvailable(req.0, &mut avail).map_err(|e| classify("leitura", e))?;
                if avail == 0 {
                    break;
                }
                if body.len() + avail as usize > max {
                    return Err(HttpError::TooLarge);
                }
                let start = body.len();
                body.resize(start + avail as usize, 0u8);
                let mut read = 0u32;
                WinHttpReadData(req.0, body[start..].as_mut_ptr() as *mut _, avail, &mut read).map_err(|e| classify("leitura", e))?;
                body.truncate(start + read as usize);
            }
            Ok(Response { status, body, retry_after })
        }
    }
}

// ---------------------------------------------------------------- Mac e Linux

#[cfg(not(windows))]
mod imp {
    use super::{HttpError, NetKind, Response, Timeouts, Url};
    use std::io::Read;
    use std::process::{Command, Stdio};

    /// O código de saída do `curl` (`None`: morto por um sinal).
    pub(super) fn classify(code: Option<i32>, detail: String) -> HttpError {
        match code {
            // Resolver o servidor (6) ou o proxy (5).
            Some(5 | 6) => HttpError::Net(NetKind::Resolve, detail),
            Some(7) => HttpError::Net(NetKind::Connect, detail),
            Some(28) => HttpError::Net(NetKind::Timeout, detail),
            // Corpo pela metade, resposta vazia, falha de envio ou de recepção.
            Some(18 | 52 | 55 | 56) => HttpError::Net(NetKind::Dropped, detail),
            Some(35 | 51 | 53 | 54 | 58 | 59 | 60 | 66 | 77 | 80 | 82 | 83 | 90 | 91 | 98) => HttpError::Tls(detail),
            // `--max-filesize`, quando o servidor diz o tamanho antes.
            Some(63) => HttpError::TooLarge,
            // Protocolo proibido, resposta estranha, redirecionamentos demais,
            // HTTP/2 e HTTP/3, corpo que não descomprime.
            Some(1 | 8 | 16 | 47 | 61 | 92 | 95) => HttpError::Protocol(detail),
            _ => HttpError::Internal(detail),
        }
    }

    /// O `curl` do sistema (7.79 no macOS 12; 7.81 no Ubuntu 22.04): `%{stderr}`
    /// no `-w` manda o código HTTP para a saída de erro e o corpo fica intacto.
    pub fn get(u: &Url, ua: &str, headers: &[(&str, &str)], max: usize, t: Timeouts) -> Result<Response, HttpError> {
        let url = format!("{}://{}:{}{}", if u.secure { "https" } else { "http" }, u.host, u.port, u.path);
        let proto = if u.secure { "=https" } else { "=http,https" };
        let mut cmd = Command::new("/usr/bin/curl");
        cmd.args(["-sS", "-L", "--max-redirs", "8", "--proto", proto, "--proto-redir", "=https", "--compressed"])
            .args(["--connect-timeout", &(t.connect_ms / 1000).max(1).to_string(), "--max-time", &t.total_s.to_string(), "--max-filesize", &max.to_string()])
            .args(["-A", ua, "-w", "%{stderr}\n%{http_code}"]);
        for (n, v) in headers {
            cmd.arg("-H").arg(format!("{n}: {v}"));
        }
        // Lê com limite, sem guardar o corpo inteiro antes de conferir o tamanho
        // (o `--max-filesize` vale para o que chega, não para o descomprimido).
        let mut child = cmd
            .arg("--")
            .arg(&url)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| HttpError::Internal(format!("curl: {e}")))?;
        let mut body = Vec::new();
        let read = child.stdout.take().map_or(Ok(0), |s| s.take(max as u64 + 1).read_to_end(&mut body));
        if body.len() > max || read.is_err() {
            let _ = child.kill();
            let _ = child.wait();
            // O corte é nosso (`kill`): o código de saída não diz nada.
            return Err(if body.len() > max { HttpError::TooLarge } else { HttpError::Internal("curl: leitura".into()) });
        }
        let mut errs = Vec::new();
        if let Some(mut s) = child.stderr.take() {
            let _ = s.read_to_end(&mut errs);
        }
        let exit = child.wait().map_err(|e| HttpError::Internal(format!("curl: {e}")))?;
        let err = String::from_utf8_lossy(&errs);
        let status = err.lines().last().and_then(|l| l.trim().parse::<u16>().ok()).unwrap_or(0);
        if !exit.success() || status == 0 {
            let msg = err.lines().find(|l| !l.trim().is_empty() && l.trim().parse::<u16>().is_err()).unwrap_or("falhou");
            return Err(classify(exit.code(), format!("curl: {}", msg.trim())));
        }
        Ok(Response { status, body, retry_after: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separa_enderecos() {
        let u = parse_url("https://api.github.com/repos/a/b/releases/latest").unwrap();
        assert_eq!(u, Url { secure: true, host: "api.github.com", port: 443, path: "/repos/a/b/releases/latest" });
        let u = parse_url("https://example.com").unwrap();
        assert_eq!((u.host, u.path), ("example.com", "/"));
        let u = parse_url("https://example.com?x=1#frag").unwrap();
        assert_eq!(u.path, "?x=1");
        let u = parse_url("http://127.0.0.1:8123/r?per_page=5").unwrap();
        assert_eq!(u, Url { secure: false, host: "127.0.0.1", port: 8123, path: "/r?per_page=5" });
        assert!(parse_url("http://localhost:9/").is_ok());
    }

    #[test]
    fn recusa_enderecos_perigosos() {
        for bad in [
            "http://github.com/x",
            "ftp://github.com/x",
            "github.com/x",
            "https://user:pw@github.com/x",
            "https://[::1]/x",
            "https://github.com:0/x",
            "https://github.com:99999/x",
            "https:///x",
            "https://github.com/a b",
            "https://github.com/a\r\nX: y",
        ] {
            assert!(parse_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn cabecalhos_sem_quebra_de_linha() {
        assert!(header_ok("Accept", "application/json"));
        assert!(!header_ok("Accept", "a\r\nX-Evil: 1"));
        assert!(!header_ok("A:B", "c"));
        assert!(get("https://example.com", &[("X", "a\nb")], 10).is_err());
    }

    #[cfg(not(windows))]
    #[test]
    fn codigos_do_curl() {
        let c = |n| imp::classify(Some(n), "curl: x".into());
        assert_eq!(c(6), HttpError::Net(NetKind::Resolve, "curl: x".into()));
        assert_eq!(c(7), HttpError::Net(NetKind::Connect, "curl: x".into()));
        assert_eq!(c(28), HttpError::Net(NetKind::Timeout, "curl: x".into()));
        assert_eq!(c(18), HttpError::Net(NetKind::Dropped, "curl: x".into()));
        assert_eq!(c(60), HttpError::Tls("curl: x".into()));
        assert_eq!(c(63), HttpError::TooLarge);
        assert_eq!(c(47), HttpError::Protocol("curl: x".into()));
        assert_eq!(imp::classify(None, "morto".into()), HttpError::Internal("morto".into()));
    }

    #[cfg(windows)]
    #[test]
    fn codigos_do_winhttp() {
        use windows::Win32::Networking::WinHttp::*;
        let c = |code: u32| imp::classify("envio", windows::core::Error::from(windows::core::HRESULT::from_win32(code)));
        assert!(matches!(c(ERROR_WINHTTP_NAME_NOT_RESOLVED), HttpError::Net(NetKind::Resolve, _)));
        assert!(matches!(c(ERROR_WINHTTP_CANNOT_CONNECT), HttpError::Net(NetKind::Connect, _)));
        assert!(matches!(c(ERROR_WINHTTP_TIMEOUT), HttpError::Net(NetKind::Timeout, _)));
        assert!(matches!(c(ERROR_WINHTTP_CONNECTION_ERROR), HttpError::Net(NetKind::Dropped, _)));
        assert!(matches!(c(ERROR_WINHTTP_SECURE_FAILURE), HttpError::Tls(_)));
        assert!(matches!(c(ERROR_WINHTTP_INVALID_SERVER_RESPONSE), HttpError::Protocol(_)));
        assert!(matches!(imp::classify("envio", windows::core::Error::from(windows::Win32::Foundation::E_FAIL)), HttpError::Internal(_)));
        assert!(c(ERROR_WINHTTP_TIMEOUT).to_string().starts_with("envio: "));
    }

    /// Uma porta fechada no próprio PC, pelo cliente de verdade.
    #[test]
    fn porta_fechada_nao_conecta() {
        // Uma porta livre: aberta e fechada logo em seguida.
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let t = Timeouts { resolve_ms: 3_000, connect_ms: 3_000, send_ms: 3_000, receive_ms: 3_000, total_s: 10 };
        let e = get_with(&format!("http://127.0.0.1:{port}/"), &[], 100, t).unwrap_err();
        // Sem o curl na máquina (contêiner mínimo) não há o que conferir.
        if cfg!(not(windows)) && !std::path::Path::new("/usr/bin/curl").exists() {
            return;
        }
        assert!(matches!(e, HttpError::Net(NetKind::Connect | NetKind::Timeout, _)), "{e:?}");
    }

    /// Pede a última release ao GitHub de verdade (precisa de internet):
    /// `cargo test http_ao_vivo -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn http_ao_vivo() {
        let r = get("https://api.github.com/repos/Lu1sGabriel/taskbeat/releases/latest", &[("Accept", "application/vnd.github+json")], 1 << 20).unwrap();
        println!("status {} ({} bytes)", r.status, r.body.len());
        assert_eq!(r.status, 200);
        assert!(r.text().contains("tag_name"));
        // Download de uma release: o GitHub redireciona para outro domínio.
        let url = "https://github.com/Lu1sGabriel/taskbeat/releases/download/v1.3.0/Taskbeat-Setup-1.3.0.exe";
        let r = get(url, &[("Accept", "application/octet-stream")], 64 << 20).unwrap();
        println!("download: status {} ({} bytes)", r.status, r.body.len());
        assert_eq!((r.status, r.body.len()), (200, 2_544_640));
        assert_eq!(&r.body[..2], b"MZ");
        // Limite de tamanho respeitado.
        assert!(get(url, &[], 1 << 20).is_err());
    }
}
