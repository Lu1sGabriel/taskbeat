//! Por que uma atualização não saiu. O `Display` é o detalhe técnico, para o
//! `update.log`; [`UpdateError::message`] é o que a pessoa lê, na língua dela.

use crate::http::{HttpError, NetKind};
use std::io::ErrorKind;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateError {
    /// Rede: sem internet, servidor fora, prazo esgotado, conexão caída.
    Network { kind: NetKind, detail: String },
    /// A conexão segura não se completou (certificado, relógio errado…).
    Tls(String),
    /// O GitHub respondeu com este código.
    Http { status: u16, what: String },
    /// Maior que o limite aceito.
    TooLarge,
    /// A resposta veio, e não é o que se esperava.
    Protocol(String),
    /// Assinatura que não confere, ou `.sig` mal formado. Nada é instalado.
    Signature(&'static str),
    /// A release não tem o `.sig` do instalador. Nada é instalado.
    Unsigned(String),
    /// Vieram menos (ou mais) bytes que o anunciado.
    Incomplete { got: u64, want: u64 },
    /// Disco ou permissão.
    Io { op: &'static str, kind: ErrorKind, detail: String },
    /// A versão nova foi instalada e não abriu.
    Launch(String),
    /// Falha nossa ou do sistema que não tem a ver com a rede nem com o disco.
    Internal(String),
}

impl UpdateError {
    /// Para o `map_err` de uma operação de arquivo.
    pub fn io(op: &'static str) -> impl FnOnce(std::io::Error) -> UpdateError {
        // O texto do `io::Error` já traz o código do sistema ("os error 112").
        move |e| UpdateError::Io { op, kind: e.kind(), detail: e.to_string() }
    }

    /// O texto do aviso, traduzido.
    pub fn message(&self) -> String {
        let t = crate::i18n::tr(self.message_key());
        match self {
            UpdateError::Http { status, .. } => t.replace("{}", &status.to_string()),
            _ => t.to_string(),
        }
    }

    /// A chave (em português) do texto do aviso.
    pub(super) fn message_key(&self) -> &'static str {
        match self {
            UpdateError::Network { kind: NetKind::Resolve, .. } => "Sem internet, ou o endereço do GitHub não foi encontrado",
            UpdateError::Network { kind: NetKind::Connect, .. } => "Não foi possível conectar ao GitHub",
            UpdateError::Network { kind: NetKind::Timeout, .. } => "O GitHub demorou demais para responder",
            UpdateError::Network { kind: NetKind::Dropped, .. } => "A conexão caiu no meio da transferência",
            UpdateError::Tls(_) => "A conexão segura com o GitHub falhou; confira a data e a hora do computador",
            UpdateError::Http { status: 403 | 429, .. } => "O GitHub limitou os pedidos desta rede por um tempo (erro {})",
            UpdateError::Http { .. } => "O GitHub respondeu com o erro {}",
            UpdateError::TooLarge => "O arquivo é maior que o esperado",
            UpdateError::Protocol(_) => "A resposta do GitHub não é a esperada",
            UpdateError::Signature(_) => "A assinatura do instalador não confere; nada foi instalado",
            UpdateError::Unsigned(_) => "A versão nova não tem assinatura; nada foi instalado",
            UpdateError::Incomplete { .. } => "O download veio incompleto",
            // Cota da conta ou da empresa: para quem lê é o mesmo.
            UpdateError::Io { kind: ErrorKind::StorageFull | ErrorKind::QuotaExceeded, .. } => "Não há espaço no disco",
            UpdateError::Io { kind: ErrorKind::PermissionDenied, .. } => "Sem permissão para gravar na pasta do Taskbeat",
            UpdateError::Io { .. } => "Não foi possível ler ou gravar os arquivos da atualização",
            UpdateError::Launch(_) => "A versão nova foi instalada, mas não abriu; saia do Taskbeat pela bandeja e abra de novo",
            UpdateError::Internal(_) => "Algo falhou no computador; o detalhe está no update.log",
        }
    }
}

impl std::fmt::Display for UpdateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UpdateError::Network { detail, .. } | UpdateError::Tls(detail) | UpdateError::Protocol(detail) | UpdateError::Internal(detail) => {
                f.write_str(detail)
            }
            UpdateError::Launch(detail) => write!(f, "abrir a versão nova: {detail}"),
            UpdateError::Http { status, what } => write!(f, "{what} respondeu {status}"),
            UpdateError::TooLarge => f.write_str("resposta grande demais"),
            UpdateError::Signature(why) => write!(f, "assinatura {why}; não instala"),
            UpdateError::Unsigned(file) => write!(f, "sem {file}.sig: não instala"),
            UpdateError::Incomplete { got, want } => write!(f, "download incompleto ({got} de {want} bytes)"),
            UpdateError::Io { op, detail, .. } => write!(f, "{op}: {detail}"),
        }
    }
}

impl From<HttpError> for UpdateError {
    fn from(e: HttpError) -> Self {
        let detail = e.to_string();
        match e {
            HttpError::Net(kind, _) => UpdateError::Network { kind, detail },
            HttpError::Tls(_) => UpdateError::Tls(detail),
            HttpError::TooLarge => UpdateError::TooLarge,
            HttpError::Protocol(_) | HttpError::Invalid(_) => UpdateError::Protocol(detail),
            HttpError::Internal(_) => UpdateError::Internal(detail),
        }
    }
}

/// Um erro de cada texto mostrado (testes).
#[cfg(test)]
pub fn samples() -> Vec<UpdateError> {
    let io = |kind| UpdateError::Io { op: "gravar", kind, detail: "x".into() };
    let net = |kind| UpdateError::Network { kind, detail: "x".into() };
    vec![
        net(NetKind::Resolve),
        net(NetKind::Connect),
        net(NetKind::Timeout),
        net(NetKind::Dropped),
        UpdateError::Tls("x".into()),
        UpdateError::Http { status: 403, what: "GitHub".into() },
        UpdateError::Http { status: 500, what: "GitHub".into() },
        UpdateError::TooLarge,
        UpdateError::Protocol("x".into()),
        UpdateError::Signature("inválida"),
        UpdateError::Unsigned("a.exe".into()),
        UpdateError::Incomplete { got: 1, want: 2 },
        io(ErrorKind::StorageFull),
        io(ErrorKind::QuotaExceeded),
        io(ErrorKind::PermissionDenied),
        io(ErrorKind::NotFound),
        UpdateError::Launch("x".into()),
        UpdateError::Internal("x".into()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O `update.log` guarda o detalhe, e o que o teste de ponta a ponta procura
    /// nele continua lá.
    #[test]
    fn o_registro_tem_o_detalhe() {
        assert_eq!(UpdateError::Signature("inválida").to_string(), "assinatura inválida; não instala");
        assert_eq!(UpdateError::Unsigned("Taskbeat-Setup-1.5.0.exe".into()).to_string(), "sem Taskbeat-Setup-1.5.0.exe.sig: não instala");
        assert_eq!(UpdateError::Incomplete { got: 10, want: 20 }.to_string(), "download incompleto (10 de 20 bytes)");
        let e: UpdateError = HttpError::Net(NetKind::Timeout, "envio: 0x80072EE2".into()).into();
        assert_eq!((e.to_string().as_str(), e.message_key()), ("envio: 0x80072EE2", "O GitHub demorou demais para responder"));
        let e = UpdateError::io("gravar Taskbeat.new")(std::io::Error::from(ErrorKind::StorageFull));
        assert!(e.to_string().starts_with("gravar Taskbeat.new: "));
        assert_eq!(e.message_key(), "Não há espaço no disco");
    }

    #[test]
    fn limite_do_github_nao_e_falta_de_rede() {
        for s in [403, 429] {
            let e = UpdateError::Http { status: s, what: "GitHub".into() };
            assert!(e.message_key().contains("limitou"));
            assert!(e.message().contains(&s.to_string()));
        }
        assert!(!UpdateError::Http { status: 500, what: "GitHub".into() }.message_key().contains("limitou"));
    }

    /// Todo texto mostrado está nas quatro línguas.
    #[cfg(not(target_os = "linux"))]
    #[test]
    fn mensagens_traduzidas() {
        for e in samples() {
            let k = e.message_key();
            assert!(crate::i18n::has(k), "sem tradução: {k}");
            assert_eq!(k.contains("{}"), matches!(e, UpdateError::Http { .. }), "{k}");
        }
    }
}
