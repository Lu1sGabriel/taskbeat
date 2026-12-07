//! Taskbeat — widget de música para a barra de tarefas do Windows e o notch do Mac.
//!
//! Windows — threads:
//! - principal: ícone da bandeja + menu (tray.rs)
//! - audio-loopback: captura WASAPI de tudo que toca no PC (audio.rs)
//! - media-sessions: o que está tocando e em qual app (media.rs)
//! - overlay: análise FFT + desenho sobre a barra de tarefas (`overlay`)
//!
//! macOS: veja `mac/mod.rs` (widget no notch, AppKit na thread principal).
//! Linux: veja `linux/mod.rs` (ilha no topo da tela, Wayland ou X11).

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

// Só nos testes: conta as alocações de um quadro (PR-23).
#[cfg(test)]
mod alloc_count;
#[cfg(test)]
#[global_allocator]
static ALLOC: alloc_count::CountingAlloc = alloc_count::CountingAlloc;

// Comuns aos três sistemas: configurações, análise do áudio, traduções e
// desenho. O `allow(dead_code)` só fica onde o módulo inteiro é comum (com os
// testes rodando nos três) e cada sistema usa uma parte; o resto do código
// morto aparece no clippy de cada um.
//
// Animações do widget da barra e do card: no Mac e no Linux, só nos testes.
#[cfg_attr(not(windows), allow(dead_code))]
mod anim;
// Só o card e o "A seguir" do Windows animam assim (a ilha e o notch têm os seus).
#[cfg(any(windows, test))]
mod card_motion;
#[cfg(any(not(target_os = "linux"), test))]
mod clock;
mod config;
mod crash;
mod dsp;
mod files;
// O Linux ainda não usa a rede, e o `curl` do Mac usa só parte dos prazos.
#[cfg_attr(not(windows), allow(dead_code))]
mod http;
mod i18n;
// O Linux não tem a tela de configurações com o botão das licenças.
#[cfg(any(windows, target_os = "macos"))]
mod licenses;
// O Linux não tem o visual do app nas configurações, no menu e no widget.
#[cfg_attr(target_os = "linux", allow(dead_code))]
mod look;
// O Linux não tem a letra na tela, só as opções dela na config.
#[cfg_attr(target_os = "linux", allow(dead_code))]
mod lyrics;
mod notch;
#[cfg(test)]
mod png;
mod render;
// O mixer e a extensão do navegador são só do Windows: no Mac e no Linux os
// campos existem (o card comum os lê) e ninguém os preenche.
#[cfg_attr(not(windows), allow(dead_code))]
mod shared;
mod stats;
mod text_cache;
// O widget da barra e o card do Windows: nos outros, só nos testes.
#[cfg_attr(not(windows), allow(dead_code))]
mod ui;
// O Mac só avisa da versão nova, e o Linux ainda nem procura.
#[cfg_attr(not(windows), allow(dead_code))]
mod update;
// Mesma interface nos três sistemas; DirectWrite no Windows, CoreText no Mac,
// FreeType + HarfBuzz no Linux.
#[cfg_attr(target_os = "macos", path = "mac/text.rs")]
#[cfg_attr(target_os = "linux", path = "linux/text.rs")]
mod text;

#[cfg(test)]
mod demo_gif;

// Só Windows.
#[cfg(windows)]
mod appicon;
#[cfg(windows)]
mod audio;
#[cfg(windows)]
mod cover;
#[cfg(windows)]
mod launchers;
#[cfg(any(windows, target_os = "macos"))]
mod lyrics_bg;
#[cfg(windows)]
mod lyrics_overlay;
#[cfg(any(windows, target_os = "macos"))]
// No Mac o painel é uma janela do sistema, com as bordas dele: redimensionar e
// alinhar com guias fica só no Windows.
#[cfg_attr(target_os = "macos", allow(dead_code))]
mod lyrics_view;
#[cfg(windows)]
mod media;
#[cfg(windows)]
mod menu;
#[cfg(windows)]
mod mixer;
#[cfg(windows)]
mod overlay;
#[cfg(windows)]
mod settings;
#[cfg(all(windows, test))]
mod settings_mock;
#[cfg(windows)]
mod setup;
#[cfg(all(windows, test))]
mod shots;
#[cfg(windows)]
mod system;
#[cfg(windows)]
mod taskbar;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod volume;
#[cfg(windows)]
mod vsync;
#[cfg(windows)]
mod webext;
#[cfg(windows)]
mod webplayer;
#[cfg(windows)]
mod win;

// Só macOS.
#[cfg(target_os = "macos")]
mod mac;

#[cfg(target_os = "macos")]
fn main() {
    mac::main();
}

// Só Linux.
#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "linux")]
fn main() {
    linux::main();
}

#[cfg(windows)]
use shared::Shared;
#[cfg(windows)]
use std::sync::Arc;
#[cfg(windows)]
use std::sync::atomic::Ordering;
#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
#[cfg(windows)]
use windows::Win32::Foundation::{LPARAM, WPARAM};
#[cfg(windows)]
use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;
#[cfg(windows)]
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
#[cfg(windows)]
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, PostMessageW, WM_LBUTTONUP};
#[cfg(windows)]
use windows::core::w;

/// Quanto a versão recém-instalada espera a anterior fechar.
#[cfg(windows)]
const AFTER_UPDATE_WAIT_MS: u32 = 60_000;

#[cfg(windows)]
fn main() {
    // Aberto pelo navegador (extensão do Taskbeat): só repassa mensagens ao
    // Taskbeat em execução e sai quando o navegador fecha a conexão.
    if webext::host_mode() {
        crash::install("host da extensão");
        webext::run_host();
        return;
    }
    // Instalador (Taskbeat-Setup.exe / --install) ou desinstalador (--uninstall).
    if let Some(mode) = setup::mode_from_args() {
        crash::install("instalador");
        // SAFETY: o contexto é uma constante (um pseudo-handle), e o instalador ainda
        // não criou nenhuma janela; se o Windows recusar, é só um erro.
        let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        setup::run(mode);
        return;
    }
    // Só a tela de configurações, numa instância à parte (capturas e testes
    // com o Taskbeat aberto): sem widget, bandeja, teclas nem captura de som.
    // Para não mexer na configuração de verdade, use com outro `APPDATA`.
    if std::env::var_os("TASKBEAT_SETTINGS_ONLY").is_some() {
        crash::install("configurações");
        // SAFETY: constante do sistema, nenhum ponteiro nosso; roda antes da janela
        // das configurações e das threads deste modo.
        let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        // SAFETY: antes da tela de configurações e do que ela cria nesta thread.
        let _com = unsafe { win::guard::ComInit::new(COINIT_APARTMENTTHREADED) };
        let cfg = config::Config::load();
        i18n::apply(cfg.language);
        let shared = Arc::new(Shared::new(cfg));
        launchers::spawn(shared.clone());
        settings::run_alone(shared);
        return;
    }
    crash::install("app");
    // Uma instância só.
    // SAFETY: sem atributos (`None`); o `HSTRING` do nome vive até o fim da chamada, que
    // o copia. O handle é um `HANDLE` simples (nada o fecha ao sair de escopo): fica
    // aberto até o processo acabar, ou até o fechamento do reinício, no fim de `main`.
    let mutex = unsafe { CreateMutexW(None, true, &windows::core::HSTRING::from(instance_mutex())) };
    // SAFETY: lê por valor o último erro desta thread, o do CreateMutexW.
    let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let after_update = std::env::args().any(|a| a.starts_with("--after-update="));
    if existed && after_update {
        // Versão nova recém-instalada: a antiga está fechando; espera ela
        // soltar a instância em vez de chamar por ela. 60 s (eram 15, e
        // uma antiga lenta deixava o app fechado; B13). A antiga segura o
        // mutex até morrer, e um mutex abandonado (até num abort) também
        // libera a espera.
        let Ok(m) = &mutex else { return };
        // SAFETY: `m` é o mutex aberto acima (o caso de falha já saiu) e ainda não
        // fechado: o único CloseHandle dele é no fim de `main`.
        let r = unsafe { WaitForSingleObject(*m, AFTER_UPDATE_WAIT_MS) };
        if r != windows::Win32::Foundation::WAIT_OBJECT_0 && r != windows::Win32::Foundation::WAIT_ABANDONED {
            update::log(&format!("a versão anterior não fechou em {} s; esta sai sem abrir", AFTER_UPDATE_WAIT_MS / 1000));
            return;
        }
    } else if existed {
        // Já está aberto (ex.: clicou no atalho do Menu Iniciar de novo):
        // abre as configurações da instância que está rodando. (A cópia de
        // teste do atualizador não chama ninguém: poderia achar a de verdade.)
        if instance_mutex().ends_with("SingleInstance")
            // SAFETY: classe `w!` estática e título nulo (qualquer); sem a janela, é erro.
            && let Ok(tray) = unsafe { FindWindowW(w!("TaskbeatTray"), windows::core::PCWSTR::null()) }
        {
            let mut pid = 0u32;
            // SAFETY: `pid` é local, escrito só na primeira chamada. A janela é da outra
            // instância e pode fechar no meio: vira erro (e `pid` 0). A mensagem só leva
            // números, que a bandeja dela lê como número.
            unsafe {
                GetWindowThreadProcessId(tray, Some(&mut pid));
                let _ = AllowSetForegroundWindow(pid);
                let _ = PostMessageW(Some(tray), tray::WM_APP_TRAY, WPARAM(0), LPARAM(WM_LBUTTONUP as isize));
            }
        }
        return;
    }
    // SAFETY: só a constante do contexto entra; nenhuma janela nem thread do app existe
    // ainda, e uma recusa do Windows é um erro ignorado.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    // Antes de tudo que usa COM nesta thread, para cair depois.
    // SAFETY: a bandeja e as janelas desta thread são declaradas depois e já caíram; o que a
    // thread guarda em `thread_local` é Direct2D e DirectWrite, fora do apartamento.
    let _com = unsafe { win::guard::ComInit::new(COINIT_APARTMENTTHREADED) };

    let first_run = !config::Config::exists();
    let mut cfg = config::Config::load();
    // Iniciar com o Windows vem ligado (o instalador já marca; isto cobre
    // quem abre o .exe direto). Não vale para builds de desenvolvimento.
    if !cfg!(debug_assertions) && cfg.apply_login_default(first_run, false, system::autostart_enabled, || system::set_autostart(true)) {
        cfg.save();
    }
    i18n::apply(cfg.language);
    let shared = Arc::new(Shared::new(cfg));
    let audio = audio::spawn(shared.clone());
    media::spawn(shared.clone());
    launchers::spawn(shared.clone());
    webext::spawn(shared.clone());
    webplayer::spawn(shared.clone());
    mixer::spawn(shared.clone());
    update::spawn(shared.clone());
    let overlay = overlay::spawn(shared.clone());
    lyrics_overlay::init(shared.clone());

    if let Err(e) = tray::run(shared.clone()) {
        audio::log::warn(&format!("bandeja falhou: {e}"));
    }

    shared.running.store(false, Ordering::Relaxed);
    let _ = overlay.join();
    let _ = audio.join();

    // "Reiniciar o Taskbeat" (bandeja): solta a instância única antes de
    // abrir a cópia nova (senão ela acharia esta e sairia).
    if tray::RESTART.load(Ordering::Relaxed) {
        if let Ok(m) = mutex {
            // SAFETY: aberto nesta thread no começo de `main` e fechado só aqui, com o
            // `mutex` consumido pelo `if let`. Se esta thread não for a dona, o
            // ReleaseMutex só devolve erro.
            unsafe {
                let _ = ReleaseMutex(m);
                let _ = CloseHandle(m);
            }
        }
        match std::env::current_exe() {
            Ok(exe) => {
                if let Err(e) = std::process::Command::new(exe).args(std::env::args_os().skip(1)).spawn() {
                    audio::log::warn(&format!("reiniciar: não abriu a cópia nova: {e}"));
                }
            }
            Err(e) => audio::log::warn(&format!("reiniciar: caminho do exe: {e}")),
        }
    }
}

/// Nome da instância única. No teste de ponta a ponta do atualizador
/// (`TASKBEAT_INSTANCE`) a cópia de teste roda ao lado do Taskbeat de verdade.
#[cfg(windows)]
fn instance_mutex() -> String {
    #[cfg(any(debug_assertions, feature = "e2e"))]
    if let Some(i) = update::test_env("TASKBEAT_INSTANCE") {
        return format!("Local\\Taskbeat.SingleInstance.{i}");
    }
    "Local\\Taskbeat.SingleInstance".to_string()
}
