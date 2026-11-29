//! Mixer de volume do card: o volume de cada app com sessão de áudio, como o
//! Mixer de Volume do Windows, e a escolha da saída padrão.
//!
//! Sessões do WASAPI (`IAudioSessionManager2`) de TODAS as saídas ativas (um
//! app pode tocar noutra saída, como o NVIDIA Broadcast): as do mesmo app
//! viram uma linha só. O app é o pacote dele quando tem um (apps da Store e o
//! WebView2 que eles usam: o som do WhatsApp sai de um `msedgewebview2.exe`
//! do pacote do WhatsApp) e o .exe nos outros; os sons do sistema ficam numa
//! linha própria. O volume de cada sessão é o `ISimpleAudioVolume` dela.
//!
//! Uma thread própria só lê sessões com o mixer aberto: ao abrir e quando o
//! Windows avisa (sessão nova; volume, mudo ou estado de uma sessão mudou),
//! com uma conferida a cada 10 s. A troca da saída padrão e as saídas que
//! aparecem e somem chegam pelos avisos do `IMMNotificationClient` (sempre
//! ligados: parados, não custam nada); a saída padrão é trocada pelo
//! `IPolicyConfig`, a mesma interface que o EarTrumpet e o SoundSwitch usam.

use crate::appicon;
use crate::audio::log;
use crate::render::Image;
use crate::shared::{MixApp, MixCmd, MixerState, OutDevice, Shared};
use crate::win::wait;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{
    AudioSessionDisconnectReason, AudioSessionState, AudioSessionStateActive, AudioSessionStateExpired, DEVICE_STATE, DEVICE_STATE_ACTIVE, EDataFlow, ERole,
    IAudioSessionControl, IAudioSessionControl2, IAudioSessionEvents, IAudioSessionEvents_Impl, IAudioSessionManager2, IAudioSessionNotification,
    IAudioSessionNotification_Impl, IMMDevice, IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, ISimpleAudioVolume, MMDeviceEnumerator,
    eCommunications, eConsole, eMultimedia, eRender,
};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoCreateInstance, CoTaskMemFree, STGM_READ};
use windows::core::{BOOL, GUID, HSTRING, Interface, PCWSTR, Ref, Result, implement};

pub fn spawn(shared: Arc<Shared>) {
    let (tx, rx) = channel::<MixCmd>();
    *shared.mixer_tx.lock().unwrap() = Some(tx.clone());
    let _ = std::thread::Builder::new().name("mixer".into()).spawn(move || {
        // SAFETY: primeira linha da thread; o `Mixer` e as sessões são declarados depois.
        let _com = unsafe { crate::win::guard::ComInit::new(COINIT_MULTITHREADED) };
        crate::system::background_thread();
        // Avisos das saídas (padrão trocada, saída nova ou removida).
        let watch = DeviceWatch::register(tx.clone());
        let mut m = Mixer { names: Names::new(tx.clone()), tx: tx.clone(), open: None };
        // Pouco depois de o app abrir, lê os apps uma vez (nomes e ícones prontos).
        let _ = std::thread::Builder::new().name("mixer-warm".into()).spawn(move || {
            std::thread::sleep(Duration::from_secs(8));
            let _ = tx.send(MixCmd::Warm);
        });
        while shared.is_running() {
            // Aberto: confere a cada 10 s (os avisos cobrem o resto); fechado,
            // só espera um pedido.
            crate::stats::wake("mixer");
            let wait = if m.open.is_some() { Duration::from_secs(10) } else { Duration::from_secs(1) };
            let cmd = match rx.recv_timeout(wait) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => m.open.is_some().then_some(MixCmd::Refresh),
                Err(RecvTimeoutError::Disconnected) => break,
            };
            let Some(cmd) = cmd else { continue };
            // Junta rajadas (arrastar o slider manda vários volumes; o Windows
            // avisa de cada mudança): vale o último de cada. Janela fixa de
            // 30 ms a partir do primeiro: esperar "até parar de chegar" fazia,
            // em telas de 120 Hz ou mais (um volume a cada ~8 ms), o volume só
            // ser aplicado a cada ~0,4 s durante o arrasto.
            let mut cmds = vec![cmd];
            let until = Instant::now() + Duration::from_millis(30);
            while let Some(left) = until.checked_duration_since(Instant::now()) {
                match rx.recv_timeout(left) {
                    Ok(c) => cmds.push(c),
                    Err(_) => break,
                }
            }
            let mut publish = false;
            let mut reopen = false;
            let mut last_vol: Vec<(String, f32)> = Vec::new();
            for c in cmds {
                match c {
                    MixCmd::Open => {
                        m.open();
                        publish = true;
                    }
                    MixCmd::Close => m.close(),
                    MixCmd::Refresh => publish = true,
                    // Só com o "Mixer de volume" ligado (desligado, nada a ler).
                    MixCmd::Warm if m.open.is_none() && shared.config.lock().unwrap().card_mixer => {
                        m.open();
                        let _ = m.read();
                        m.close();
                    }
                    MixCmd::Warm => {}
                    // Saída padrão trocada ou saídas mudaram: abre de novo nelas.
                    MixCmd::DefaultChanged | MixCmd::DevicesChanged => reopen |= m.open.is_some(),
                    MixCmd::SetDevice(id) => match set_default_output(&id) {
                        // O aviso de "padrão mudou" chega em seguida e reabre.
                        Ok(()) => log::info(&format!("mixer: saída padrão trocada para {id}")),
                        Err(e) => {
                            log::warn(&format!("mixer: não deu para trocar a saída padrão: {e}"));
                            shared.output_failed.fetch_add(1, Ordering::Relaxed);
                        }
                    },
                    MixCmd::Volume(k, v) => match last_vol.iter_mut().find(|(kk, _)| *kk == k) {
                        Some(e) => e.1 = v,
                        None => last_vol.push((k, v)),
                    },
                    MixCmd::Mute(k, on) => {
                        // SAFETY: `sv` é de uma sessão guardada em `m.open`, aberta nesta
                        // thread MTA; o contexto do evento pode ser nulo.
                        m.each_volume(&k, |sv| unsafe {
                            let _ = sv.SetMute(on, std::ptr::null());
                        });
                        publish = true;
                    }
                }
            }
            if reopen {
                m.open();
                publish = true;
            }
            for (k, v) in last_vol {
                // SAFETY: a interface é da sessão que o `m` segura, e o `m` não sai desta
                // thread; um volume fora da faixa ou uma sessão que acabou só dá erro.
                m.each_volume(&k, |sv| unsafe {
                    let _ = sv.SetMasterVolume(v.clamp(0.0, 1.0), std::ptr::null());
                });
                publish = true;
            }
            if publish && m.open.is_some() {
                let state = m.read();
                *shared.mixer.lock().unwrap() = state;
                shared.mixer_version.fetch_add(1, Ordering::Relaxed);
            }
        }
        drop(watch);
    });
}

// ---------------------------------------------------------------- saídas

/// Avisos das saídas de áudio: a padrão trocou (pelo app ou por fora dele),
/// uma saída apareceu, sumiu ou mudou de estado.
#[implement(IMMNotificationClient)]
struct DeviceEvents(Sender<MixCmd>);

impl IMMNotificationClient_Impl for DeviceEvents_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        let _ = self.0.send(MixCmd::DevicesChanged);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        let _ = self.0.send(MixCmd::DevicesChanged);
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        let _ = self.0.send(MixCmd::DevicesChanged);
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eConsole {
            // O volume do card passa a valer para a saída nova.
            crate::volume::output_changed();
            let _ = self.0.send(MixCmd::DefaultChanged);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

/// Os avisos das saídas registrados (desregistra ao sair).
struct DeviceWatch {
    en: Option<IMMDeviceEnumerator>,
    client: IMMNotificationClient,
}

impl DeviceWatch {
    fn register(tx: Sender<MixCmd>) -> DeviceWatch {
        let client: IMMNotificationClient = DeviceEvents(tx).into();
        // SAFETY: a thread do mixer já está em MTA (o `_com` dela é declarado antes do
        // `DeviceWatch` e cai depois); sem COM viria só um erro, e `en` fica `None`.
        let en = unsafe { CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok();
        // SAFETY: o `client` fica no `DeviceWatch`, que o desregistra no `Drop` antes de o
        // soltar. Os avisos vêm de outras threads: ele só tem um `Sender`, que é `Sync`.
        let ok = en.as_ref().is_some_and(|e| unsafe { e.RegisterEndpointNotificationCallback(&client) }.is_ok());
        if !ok {
            log::warn("mixer: sem os avisos de troca da saída de áudio");
        }
        DeviceWatch { en: en.filter(|_| ok), client }
    }
}

impl Drop for DeviceWatch {
    fn drop(&mut self) {
        if let Some(en) = &self.en {
            // SAFETY: o `en` só é `Some` se o `client` foi registrado nele, e os dois campos
            // só caem depois deste `drop`; a interface não é `Send`, então é a mesma thread.
            unsafe {
                let _ = en.UnregisterEndpointNotificationCallback(&self.client);
            }
        }
    }
}

/// `IPolicyConfig` (Windows 7+): não documentada, mas estável desde o Vista;
/// é o que o EarTrumpet e o SoundSwitch usam para trocar a saída padrão. Só o
/// `SetDefaultEndpoint` é usado; os outros métodos estão aqui pela ordem da
/// tabela da interface (os nomes seguem os do Windows).
#[allow(non_snake_case, clippy::too_many_arguments)]
mod policy {
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::Media::Audio::ERole;
    use windows::core::{HRESULT, IUnknown, IUnknown_Vtbl, PCWSTR, interface};

    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub unsafe trait IPolicyConfig: IUnknown {
        fn GetMixFormat(&self, id: PCWSTR, format: *mut *mut core::ffi::c_void) -> HRESULT;
        fn GetDeviceFormat(&self, id: PCWSTR, default: i32, format: *mut *mut core::ffi::c_void) -> HRESULT;
        fn ResetDeviceFormat(&self, id: PCWSTR) -> HRESULT;
        fn SetDeviceFormat(&self, id: PCWSTR, endpoint: *const core::ffi::c_void, mix: *const core::ffi::c_void) -> HRESULT;
        fn GetProcessingPeriod(&self, id: PCWSTR, default: i32, period: *mut i64, min: *mut i64) -> HRESULT;
        fn SetProcessingPeriod(&self, id: PCWSTR, period: *const i64) -> HRESULT;
        fn GetShareMode(&self, id: PCWSTR, mode: *mut core::ffi::c_void) -> HRESULT;
        fn SetShareMode(&self, id: PCWSTR, mode: *const core::ffi::c_void) -> HRESULT;
        fn GetPropertyValue(&self, id: PCWSTR, store: i32, key: *const PROPERTYKEY, value: *mut core::ffi::c_void) -> HRESULT;
        fn SetPropertyValue(&self, id: PCWSTR, store: i32, key: *const PROPERTYKEY, value: *const core::ffi::c_void) -> HRESULT;
        fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
        fn SetEndpointVisibility(&self, id: PCWSTR, visible: i32) -> HRESULT;
    }

    /// Torna a saída `id` a padrão no papel `role`.
    pub fn set_default(pc: &IPolicyConfig, id: &windows::core::HSTRING, role: ERole) -> HRESULT {
        // SAFETY: o `pc` só existe se a classe aceitou o IID (a tabela é a de cima), e o `id`
        // é um texto com NUL vivo durante a chamada.
        unsafe { pc.SetDefaultEndpoint(PCWSTR(id.as_ptr()), role) }
    }
}
use policy::IPolicyConfig;

/// CPolicyConfigClient.
const POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// Torna a saída `id` a padrão nos três papéis (o que o Windows faz ao
/// escolher a saída no menu do volume).
fn set_default_output(id: &str) -> Result<()> {
    // SAFETY: roda na thread do mixer (MTA). O `pc` só vem se a classe aceitar o IID da
    // `IPolicyConfig`, cuja tabela é a declarada acima, e cai no fim do bloco.
    unsafe {
        let pc: IPolicyConfig = CoCreateInstance(&POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)?;
        let id = HSTRING::from(id);
        for role in [eConsole, eMultimedia, eCommunications] {
            policy::set_default(&pc, &id, role).ok()?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- sessões

/// Avisa a thread quando uma sessão nova aparece.
#[implement(IAudioSessionNotification)]
struct NewSession(Sender<MixCmd>);

impl IAudioSessionNotification_Impl for NewSession_Impl {
    fn OnSessionCreated(&self, _new: Ref<IAudioSessionControl>) -> Result<()> {
        let _ = self.0.send(MixCmd::Refresh);
        Ok(())
    }
}

/// Avisa a thread quando o volume, o mudo ou o estado de uma sessão muda.
#[implement(IAudioSessionEvents)]
struct SessionEvents(Sender<MixCmd>);

impl IAudioSessionEvents_Impl for SessionEvents_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> {
        let _ = self.0.send(MixCmd::Refresh);
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnStateChanged(&self, _: AudioSessionState) -> Result<()> {
        let _ = self.0.send(MixCmd::Refresh);
        Ok(())
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        let _ = self.0.send(MixCmd::Refresh);
        Ok(())
    }
}

/// Uma sessão de áudio aberta e os avisos registrados nela.
struct Session {
    ctl: IAudioSessionControl2,
    vol: ISimpleAudioVolume,
    events: IAudioSessionEvents,
    key: String,
}

/// Uma saída ativa aberta: o gerenciador de sessões dela e o aviso de sessão nova.
struct Dev {
    id: String,
    name: String,
    mgr: IAudioSessionManager2,
    notify: IAudioSessionNotification,
}

/// Mixer aberto: as saídas ativas (qual é a padrão) e as sessões delas.
struct Open {
    default_id: String,
    devs: Vec<Dev>,
    sessions: Vec<Session>,
}

struct Mixer {
    tx: Sender<MixCmd>,
    open: Option<Open>,
    /// Nomes e ícones dos apps (lidos à parte).
    names: Names,
}

/// Nome e ícone de um app.
type Described = (String, Option<Arc<Image>>);

/// Nomes e ícones dos apps, lidos numa thread STA à parte: o shell (pasta
/// "Aplicativos", ícones) é lento numa thread MTA como a do mixer, que não
/// pode esperar. Até chegar, o app aparece com um nome provisório (o do
/// pacote ou do .exe) e sem ícone; quando chega, o mixer relê.
struct Names {
    /// `None` só enquanto cai (o `Drop` solta e acorda a thread para sair).
    tx: Option<Sender<(String, String)>>,
    /// Acorda a thread dos nomes depois de cada `send`.
    wake: Option<Arc<wait::Event>>,
    done: Arc<Mutex<HashMap<String, Described>>>,
    asked: HashSet<String>,
}

impl Names {
    fn new(refresh: Sender<MixCmd>) -> Names {
        let (tx, rx) = channel::<(String, String)>();
        let done: Arc<Mutex<HashMap<String, Described>>> = Arc::new(Mutex::new(HashMap::new()));
        let out = done.clone();
        let wake = wait::Event::new().map(Arc::new);
        let woken = wake.clone();
        let _ = std::thread::Builder::new().name("mixer-names".into()).spawn(move || {
            // SAFETY: primeira linha da thread; os nomes e ícones do shell são locais do laço.
            let _com = unsafe { crate::win::guard::ComInit::new(COINIT_APARTMENTTHREADED) };
            crate::system::background_thread();
            let one = |(key, shown): (String, String)| {
                let d = describe(&key, &shown);
                out.lock().unwrap_or_else(|e| e.into_inner()).insert(key, d);
                let _ = refresh.send(MixCmd::Refresh);
            };
            match woken {
                // STA: espera atendendo as mensagens da thread (o shell
                // entrega chamadas por elas); um `recv()` puro travaria.
                Some(ev) => loop {
                    loop {
                        match rx.try_recv() {
                            Ok(job) => one(job),
                            Err(std::sync::mpsc::TryRecvError::Empty) => break,
                            Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                        }
                    }
                    // O evento fica sinalizado até alguém esperar: nenhum
                    // `send` se perde. `None` aqui é erro: sem girar.
                    if wait::co_wait(&[ev.handle()], None).is_none() {
                        std::thread::sleep(Duration::from_secs(1));
                    }
                },
                None => rx.iter().for_each(one),
            }
        });
        Names { tx: Some(tx), wake, done, asked: HashSet::new() }
    }

    /// Esquece os apps que não têm mais sessão de áudio (V6): o nome e o
    /// ícone deles ficavam guardados para sempre.
    fn prune(&mut self, alive: &HashSet<&str>) {
        self.asked.retain(|k| alive.contains(k.as_str()));
        self.done.lock().unwrap_or_else(|e| e.into_inner()).retain(|k, _| alive.contains(k.as_str()));
    }

    /// Nome e ícone do app `key` (provisórios enquanto não foram lidos).
    fn get(&mut self, key: &str, shown: &str) -> Described {
        if let Some(d) = self.done.lock().unwrap_or_else(|e| e.into_inner()).get(key) {
            return d.clone();
        }
        if self.asked.insert(key.to_string())
            && let Some(tx) = &self.tx
        {
            let _ = tx.send((key.to_string(), shown.to_string()));
            if let Some(w) = &self.wake {
                w.set();
            }
        }
        (provisional_name(key, shown), None)
    }
}

impl Drop for Names {
    fn drop(&mut self) {
        // Solta o canal e acorda a thread para ela ver que acabou.
        self.tx = None;
        if let Some(w) = &self.wake {
            w.set();
        }
    }
}

/// Nome e ícone do app `key`: o do pacote (pasta "Aplicativos"), o nome que
/// a própria sessão dá ("RemoteApp Audio") ou a descrição do .exe.
fn describe(key: &str, shown: &str) -> Described {
    match key.strip_prefix("app:") {
        Some(aumid) => {
            let (n, i) = appicon::from_apps_folder(aumid);
            (n.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| provisional_name(key, shown)), i.map(Arc::new))
        }
        // Só o nome do processo (sem o caminho): sem ícone.
        None if key.starts_with("exe:") || key.starts_with("pid:") => (provisional_name(key, shown), None),
        None => {
            let name = if !shown.is_empty() && !shown.starts_with('@') { shown.to_string() } else { app_name(key) };
            (name, appicon::exe_icon(key).map(Arc::new))
        }
    }
}

/// Nome sem ler nada: o do pacote ("5319275A.WhatsAppDesktop_…!App" →
/// "WhatsAppDesktop"), o que a sessão dá ou o do arquivo do .exe.
fn provisional_name(key: &str, shown: &str) -> String {
    if let Some(aumid) = key.strip_prefix("app:") {
        let family = aumid.split('!').next().unwrap_or(aumid);
        let name = family.split('_').next().unwrap_or(family);
        return name.rsplit('.').next().unwrap_or(name).to_string();
    }
    if !shown.is_empty() && !shown.starts_with('@') {
        return shown.to_string();
    }
    let stem = match key.strip_prefix("exe:") {
        Some(name) => name.to_string(),
        None => std::path::Path::new(key).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
    };
    let mut c = stem.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

impl Mixer {
    fn open(&mut self) {
        self.close();
        match self.setup() {
            Ok(o) => self.open = Some(o),
            Err(e) => log::warn(&format!("mixer: não deu para abrir as sessões de áudio: {e}")),
        }
    }

    fn setup(&self) -> Result<Open> {
        // SAFETY: roda na thread do mixer (MTA), e cada interface é uma referência contada.
        // O `notify` registrado vai para o `Dev`, que o `close` desregistra: depois do
        // primeiro registro não há saída por erro.
        unsafe {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let default_id = en.GetDefaultAudioEndpoint(eRender, eConsole).map(|d| device_id(&d)).unwrap_or_default();
            let col = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let mut devs = Vec::new();
            for i in 0..col.GetCount()? {
                let Ok(dev) = col.Item(i) else { continue };
                let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                let notify: IAudioSessionNotification = NewSession(self.tx.clone()).into();
                let _ = mgr.RegisterSessionNotification(&notify);
                devs.push(Dev { id: device_id(&dev), name: device_name(&dev), mgr, notify });
            }
            Ok(Open { default_id, devs, sessions: Vec::new() })
        }
    }

    fn close(&mut self) {
        if let Some(o) = self.open.take() {
            // SAFETY: os mesmos avisos que o `setup` e o `read` registraram, nos mesmos
            // objetos, que o `o` segura até depois dos laços; um que não registrou dá erro.
            unsafe {
                for d in &o.devs {
                    let _ = d.mgr.UnregisterSessionNotification(&d.notify);
                }
                for s in &o.sessions {
                    let _ = s.ctl.UnregisterAudioSessionNotification(&s.events);
                }
            }
        }
    }

    /// Chama `f` com o volume de cada sessão do app `key` (em qualquer saída).
    fn each_volume(&self, key: &str, mut f: impl FnMut(&ISimpleAudioVolume)) {
        if let Some(o) = &self.open {
            for s in o.sessions.iter().filter(|s| s.key == key) {
                f(&s.vol);
            }
        }
    }

    /// Lê as sessões de todas as saídas (e registra os avisos nas novas) e
    /// monta a lista por app.
    fn read(&mut self) -> MixerState {
        let Some(o) = self.open.as_mut() else { return MixerState::default() };
        // (sessão, volume, tocando, sistema, chave, nome dado pela sessão)
        let mut list: Vec<(IAudioSessionControl2, ISimpleAudioVolume, bool, bool, String, String)> = Vec::new();
        // Processos (só se algum som vier do WebView2: ver `app_key`).
        let mut procs: Option<Vec<crate::audio::process::Proc>> = None;
        // SAFETY: referências contadas pegas nesta thread MTA, e o `cast` confere o IID. O
        // texto do `GetDisplayName` passa a ser nosso, e o `take_str` o solta uma vez.
        unsafe {
            for d in &o.devs {
                let Ok(en) = d.mgr.GetSessionEnumerator() else { continue };
                for i in 0..en.GetCount().unwrap_or(0) {
                    let Ok(ctl) = en.GetSession(i) else { continue };
                    let state = ctl.GetState().unwrap_or(AudioSessionStateExpired);
                    if state == AudioSessionStateExpired {
                        continue;
                    }
                    let (Ok(ctl2), Ok(vol)) = (ctl.cast::<IAudioSessionControl2>(), ctl.cast::<ISimpleAudioVolume>()) else { continue };
                    let system = ctl2.IsSystemSoundsSession().0 == 0;
                    let pid = ctl2.GetProcessId().unwrap_or(0);
                    let key = if system { "system".to_string() } else { app_key(pid, &mut procs) };
                    let shown = if system { String::new() } else { ctl.GetDisplayName().map(|p| take_str(p.0)).unwrap_or_default() };
                    list.push((ctl2, vol, state == AudioSessionStateActive, system, key, shown));
                }
            }
        }
        // Avisos: registra nas sessões novas; esquece as que sumiram.
        let mut kept: Vec<Session> = Vec::new();
        for (ctl, vol, _, _, key, _) in &list {
            match o.sessions.iter().position(|s| s.ctl.as_raw() == ctl.as_raw()) {
                Some(i) => kept.push(o.sessions.swap_remove(i)),
                None => {
                    let events: IAudioSessionEvents = SessionEvents(self.tx.clone()).into();
                    // SAFETY: o `events` vai para a `Session` com um clone do `ctl`, e só cai
                    // depois de desregistrado (no laço abaixo ou no `close`).
                    unsafe {
                        let _ = ctl.RegisterAudioSessionNotification(&events);
                    }
                    kept.push(Session { ctl: ctl.clone(), vol: vol.clone(), events, key: key.clone() });
                }
            }
        }
        for s in o.sessions.drain(..) {
            // SAFETY: o `s` ainda segura o `ctl` e o `events` que o registro usou, e só cai
            // no fim desta volta.
            unsafe {
                let _ = s.ctl.UnregisterAudioSessionNotification(&s.events);
            }
        }
        o.sessions = kept;
        let device = o.devs.iter().find(|d| d.id == o.default_id).map(|d| d.name.clone()).unwrap_or_default();
        let device_id = o.default_id.clone();
        let devices: Vec<OutDevice> = o.devs.iter().map(|d| OutDevice { id: d.id.clone(), name: d.name.clone() }).collect();

        // Junta por app: volume = o maior; mudo só se todas estiverem mudas.
        let mut apps: Vec<MixApp> = Vec::new();
        for (_, vol, active, system, key, shown) in &list {
            // SAFETY: o `vol` é uma referência contada da `list`, pega nesta chamada e nesta
            // thread; uma sessão que acabou no meio só dá erro.
            let (v, mute) = unsafe { (vol.GetMasterVolume().unwrap_or(1.0), vol.GetMute().map(|b| b.as_bool()).unwrap_or(false)) };
            match apps.iter_mut().find(|a| a.key == *key) {
                Some(a) => {
                    a.volume = a.volume.max(v);
                    a.muted &= mute;
                    a.active |= *active;
                }
                None => {
                    let (name, icon) = if *system { (String::new(), None) } else { self.names.get(key, shown) };
                    apps.push(MixApp { key: key.clone(), name, icon, volume: v, muted: mute, active: *active, system: *system });
                }
            }
        }
        // V6: o nome e o ícone de quem não tem mais sessão saem da memória.
        let alive: HashSet<&str> = list.iter().map(|(_, _, _, _, key, _)| key.as_str()).collect();
        self.names.prune(&alive);
        // Como no Windows: os sons do sistema primeiro; depois os que estão
        // tocando e os outros, por nome.
        apps.sort_by_key(|a| (!a.system, !a.active, a.name.to_lowercase()));
        MixerState { device, device_id, devices, apps, fill: Vec::new() }
    }
}

impl Drop for Mixer {
    fn drop(&mut self) {
        self.close();
    }
}

/// Chave do app de um processo: o pacote dele, se tiver (apps da Store e o
/// WebView2 que eles abrem), ou o caminho do .exe. O som de um WebView2 sem
/// pacote vai para o app dono dele (o primeiro processo acima que não é
/// WebView2), senão todos esses apps virariam uma linha só.
fn app_key(pid: u32, procs: &mut Option<Vec<crate::audio::process::Proc>>) -> String {
    use crate::audio::process;
    if let Some(aumid) = process::package_aumid(pid) {
        return format!("app:{aumid}");
    }
    let path = appicon::exe_path(pid);
    if path.as_deref().is_some_and(is_webview) {
        let owner = webview_owner(pid, procs.get_or_insert_with(process::processes));
        if owner != pid {
            if let Some(aumid) = process::package_aumid(owner) {
                return format!("app:{aumid}");
            }
            if let Some(p) = appicon::exe_path(owner) {
                return p;
            }
        }
    }
    // Sem o caminho (processo de serviço ou elevado, como o do Parsec): o
    // nome do processo, que a lista de processos dá sem pedir acesso.
    path.unwrap_or_else(|| match procs.get_or_insert_with(process::processes).iter().find(|p| p.pid == pid) {
        Some(p) => format!("exe:{}", p.stem),
        None => format!("pid:{pid}"),
    })
}

/// O .exe é o do WebView2.
fn is_webview(path: &str) -> bool {
    std::path::Path::new(path).file_stem().is_some_and(|s| s.eq_ignore_ascii_case("msedgewebview2"))
}

/// O primeiro processo acima de `pid` que não é WebView2 (o app que o abriu).
fn webview_owner(pid: u32, procs: &[crate::audio::process::Proc]) -> u32 {
    let mut cur = pid;
    for _ in 0..8 {
        let Some(p) = procs.iter().find(|p| p.pid == cur) else { break };
        if p.stem != "msedgewebview2" {
            return cur;
        }
        if p.parent == 0 || p.parent == cur {
            break;
        }
        cur = p.parent;
    }
    pid
}

/// Texto de um PWSTR do COM (e libera a memória dele).
///
/// # Safety
/// `p` é nulo ou um texto com NUL do `CoTaskMemAlloc`, entregue aqui uma vez só.
unsafe fn take_str(p: *mut u16) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: não é nulo, e pelo contrato o texto é nosso: copiado antes de ser solto.
    unsafe {
        let s = windows::core::PCWSTR(p).to_string().unwrap_or_default();
        CoTaskMemFree(Some(p as _));
        s
    }
}

fn device_id(dev: &IMMDevice) -> String {
    // SAFETY: com sucesso o `GetId` dá um texto com NUL, do `CoTaskMemAlloc`, que é de quem
    // chama: é copiado antes do `CoTaskMemFree`, e ninguém mais guarda o ponteiro.
    unsafe {
        dev.GetId()
            .map(|p| {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as _));
                s
            })
            .unwrap_or_default()
    }
}

/// Nome do dispositivo de saída ("Alto-falantes (Realtek…)").
fn device_name(dev: &IMMDevice) -> String {
    // SAFETY: o `dev` emprestado e o `ps` são referências contadas; a chave é uma constante,
    // e o `PROPVARIANT` lido é uma cópia nossa, que se libera ao cair.
    unsafe { dev.OpenPropertyStore(STGM_READ).and_then(|ps| ps.GetValue(&PKEY_Device_FriendlyName)).map(|v| v.to_string()).unwrap_or_default() }
}

/// Nome do app: a descrição do .exe ("Brave Browser", "Discord"); sem ela,
/// o nome do arquivo.
fn app_name(path: &str) -> String {
    let stem = std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let fallback = || {
        let mut c = stem.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    };
    file_description(path).filter(|d| !d.trim().is_empty()).unwrap_or_else(fallback)
}

/// Até `n` `u16` a partir de `p`, que aponta para dentro de `buf`. O bloco de
/// versão vem do executável de outro programa: sem supor o alinhamento, e sem
/// passar do fim do que foi lido.
fn wide_at(buf: &[u8], p: *const core::ffi::c_void, n: usize) -> Vec<u16> {
    let start = p.addr().wrapping_sub(buf.as_ptr().addr());
    let bytes = buf.get(start..).unwrap_or_default();
    bytes.as_chunks::<2>().0.iter().take(n).map(|b| u16::from_le_bytes(*b)).collect()
}

fn file_description(path: &str) -> Option<String> {
    let name = HSTRING::from(path);
    // SAFETY: `name` (com NUL) vive até o fim da função; a saída opcional vai nula.
    let size = unsafe { GetFileVersionInfoSizeW(&name, None) };
    if size == 0 {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    // SAFETY: `buf` tem os `size` bytes informados, e a API corta o bloco no que não couber.
    unsafe { GetFileVersionInfoW(&name, None, size, buf.as_mut_ptr() as _) }.ok()?;
    // Primeiro idioma/código de página da tabela de traduções.
    let mut p: *mut core::ffi::c_void = std::ptr::null_mut();
    let mut len = 0u32;
    // SAFETY: `buf` é o bloco que a chamada acima preencheu, e não muda mais. `p` sai
    // apontando para dentro dele, e só o `wide_at` o usa, conferindo os limites.
    if !unsafe { VerQueryValueW(buf.as_ptr() as _, &HSTRING::from("\\VarFileInfo\\Translation"), &mut p, &mut len) }.as_bool() {
        return None;
    }
    // `len`: em bytes na tabela de traduções, em letras num texto.
    let tr = wide_at(&buf, p, len as usize / 2);
    if tr.len() < 2 {
        return None;
    }
    let key = format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", tr[0], tr[1]);
    // SAFETY: o mesmo `buf`, ainda inteiro; a `key` vira um texto com NUL que vive até o fim
    // da chamada, e o `p` novo também só é lido pelo `wide_at`.
    if !unsafe { VerQueryValueW(buf.as_ptr() as _, &HSTRING::from(key), &mut p, &mut len) }.as_bool() || len == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&wide_at(&buf, p, len as usize)).trim_end_matches('\0').trim().to_string())
}

/// O mixer desta máquina agora (capturas).
#[cfg(test)]
pub fn snapshot() -> MixerState {
    let (tx, _rx) = channel();
    let mut m = Mixer { names: Names::new(tx.clone()), tx, open: None };
    m.open();
    let first = m.read();
    m.wait_names(&first, Duration::from_secs(3));
    m.read()
}

#[cfg(test)]
impl Mixer {
    /// Espera a thread dos nomes terminar os apps de `st` (testes e capturas).
    fn wait_names(&self, st: &MixerState, max: Duration) {
        let t = Instant::now();
        while t.elapsed() < max {
            let done = self.names.done.lock().unwrap();
            if st.apps.iter().filter(|a| !a.system).all(|a| done.contains_key(&a.key)) {
                return;
            }
            drop(done);
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::audio::process::Proc;

    /// O bloco de versão de um executável é lido sem supor alinhamento e sem
    /// passar do fim, diga o que disser o tamanho dele.
    #[test]
    fn texto_da_versao_dentro_do_bloco() {
        let buf: Vec<u8> = vec![0, b'A', 0, b'B', 0, b'C', 0];
        let at = |i: usize, n| super::wide_at(&buf, buf[i..].as_ptr().cast(), n);
        assert_eq!(at(1, 2), [b'A' as u16, b'B' as u16]);
        assert_eq!(at(1, 900), [b'A' as u16, b'B' as u16, b'C' as u16]);
        assert!(at(7, 4).is_empty());
        // Um ponteiro que não é do bloco: nada.
        assert!(super::wide_at(&buf, std::ptr::null(), 4).is_empty());
    }

    /// V6: um app sem sessão de áudio sai dos nomes guardados e dos pedidos.
    #[test]
    fn nomes_sem_sessao_saem() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut n = super::Names::new(tx);
        n.done.lock().unwrap().insert("a".into(), ("A".into(), None));
        n.asked.extend(["a".to_string(), "b".to_string()]);
        n.prune(&["b"].into_iter().collect());
        assert!(n.done.lock().unwrap().is_empty());
        assert_eq!(n.asked.iter().collect::<Vec<_>>(), ["b"]);
    }

    fn p(pid: u32, parent: u32, stem: &str) -> Proc {
        Proc { pid, parent, stem: stem.into() }
    }

    /// O som de um WebView2 sem pacote vai para o app dono dele (o primeiro
    /// processo acima que não é WebView2); os outros ficam no próprio .exe.
    #[test]
    fn webview2_agrupa_pelo_app_dono() {
        let procs = [
            p(10, 1, "meuapp"),
            p(20, 10, "msedgewebview2"),
            p(30, 20, "msedgewebview2"),
            p(40, 1, "outroapp"),
            p(50, 40, "msedgewebview2"),
            p(60, 60, "msedgewebview2"),
        ];
        assert_eq!(super::webview_owner(30, &procs), 10);
        assert_eq!(super::webview_owner(20, &procs), 10);
        assert_eq!(super::webview_owner(50, &procs), 40);
        // Dois apps com WebView2: linhas diferentes.
        assert_ne!(super::webview_owner(30, &procs), super::webview_owner(50, &procs));
        // Não é WebView2: ele mesmo. Sem dono conhecido (ou laço): ele mesmo.
        assert_eq!(super::webview_owner(10, &procs), 10);
        assert_eq!(super::webview_owner(60, &procs), 60);
        assert_eq!(super::webview_owner(99, &procs), 99);
        assert!(super::is_webview(r"C:\Program Files (x86)\Microsoft\EdgeWebView\Application\158.0\msedgewebview2.exe"));
        assert!(!super::is_webview(r"C:\Program Files\Brave\brave.exe"));
    }

    /// Nome provisório (antes de a thread dos nomes ler o de verdade).
    #[test]
    fn nome_provisorio() {
        assert_eq!(super::provisional_name("app:5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App", ""), "WhatsAppDesktop");
        assert_eq!(super::provisional_name("app:Claude_pzs8sxrjxfjjc!Claude", ""), "Claude");
        assert_eq!(super::provisional_name(r"C:\Program Files (x86)\Steam\steam.exe", ""), "Steam");
        assert_eq!(super::provisional_name(r"C:\x\mstsc.exe", "RemoteApp Audio"), "RemoteApp Audio");
        assert_eq!(super::provisional_name("exe:parsecd", ""), "Parsecd");
    }

    /// Lista os apps do mixer desta máquina (sem mexer em nada).
    /// `cargo test --release mixer_here -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn mixer_here() {
        // SAFETY: a thread é só deste teste, e nenhum objeto COM existe nela ainda; sem o
        // `CoUninitialize`, o COM fica de pé até ela acabar.
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut m = super::Mixer { names: super::Names::new(tx.clone()), tx, open: None };
        let t = std::time::Instant::now();
        m.open();
        let first = m.read();
        let t_first = t.elapsed();
        m.wait_names(&first, std::time::Duration::from_secs(5));
        let t_names = t.elapsed();
        let st = m.read();
        println!("dispositivo: {} (primeira leitura em {t_first:?}; nomes e ícones prontos em {t_names:?})", st.device);
        for a in &st.apps {
            println!("  {:<28} vol={:.2} mudo={} tocando={} sistema={} ícone={} [{}]", a.name, a.volume, a.muted, a.active, a.system, a.icon.is_some(), a.key);
        }
        let t = std::time::Instant::now();
        let _ = m.read();
        println!("releitura: {:?}", t.elapsed());
    }
}

#[cfg(test)]
mod probe {
    /// Sessões de áudio em TODAS as saídas ativas (para comparar com o Mixer
    /// de Volume do Windows). `cargo test --release mixer_all_devices -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn mixer_all_devices() {
        use windows::Win32::Media::Audio::*;
        use windows::Win32::System::Com::*;
        use windows::core::Interface;
        // SAFETY: o COM fica em MTA nesta thread de teste até ela acabar, e as interfaces são
        // contadas. Os textos da sessão são copiados na hora e vazam de propósito: ninguém
        // os solta.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let def = en.GetDefaultAudioEndpoint(eRender, eConsole).map(|d| super::device_id(&d)).unwrap_or_default();
            let comm = en.GetDefaultAudioEndpoint(eRender, eCommunications).map(|d| super::device_id(&d)).unwrap_or_default();
            let col = en.EnumAudioEndpoints(eRender, DEVICE_STATE(DEVICE_STATEMASK_ALL)).unwrap();
            for i in 0..col.GetCount().unwrap() {
                let dev = col.Item(i).unwrap();
                let id = super::device_id(&dev);
                let state = dev.GetState().map(|s| s.0).unwrap_or(0);
                println!(
                    "== {} estado_disp={state} {}{}",
                    super::device_name(&dev),
                    if id == def { "[padrão]" } else { "" },
                    if id == comm { "[comunicação]" } else { "" }
                );
                let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                    println!("   (sem sessões)");
                    continue;
                };
                let Ok(se) = mgr.GetSessionEnumerator() else {
                    println!("   (sem lista)");
                    continue;
                };
                for k in 0..se.GetCount().unwrap() {
                    let ctl = se.GetSession(k).unwrap();
                    let c2: IAudioSessionControl2 = ctl.cast().unwrap();
                    let pid = c2.GetProcessId().unwrap_or(0);
                    let st = ctl.GetState().map(|s| s.0).unwrap_or(-1);
                    let path = crate::appicon::exe_path(pid).unwrap_or_default();
                    let dn = ctl.GetDisplayName().map(|p| p.to_string().unwrap_or_default()).unwrap_or_default();
                    let ic = ctl.GetIconPath().map(|p| p.to_string().unwrap_or_default()).unwrap_or_default();
                    let sid = c2.GetSessionIdentifier().map(|p| p.to_string().unwrap_or_default()).unwrap_or_default();
                    let pkg = crate::audio::process::package_aumid(pid).unwrap_or_default();
                    println!("   pid={pid:<6} estado={st} sistema={} {} | nome='{dn}' ícone='{ic}' pacote='{pkg}'", c2.IsSystemSoundsSession().0 == 0, path);
                    println!("        id={sid}");
                }
            }
        }
    }
}
