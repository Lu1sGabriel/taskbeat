//! Captura WASAPI em modo *loopback* do dispositivo de saída padrão.
//!
//! O loopback devolve exatamente o mix que está indo para os alto-falantes,
//! então funciona com qualquer player: Spotify, YouTube Music (navegador),
//! Apple Music, Deezer, Tidal, VLC, Windows Media Player etc.
//! Se o dispositivo padrão mudar (ex.: conectou um fone), a captura reinicia.

use crate::shared::Shared;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VT_BLOB;
use windows::core::{Interface, Result};

const WAVE_FORMAT_PCM: u16 = 1;
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;

#[derive(Clone, Copy, Debug)]
enum SampleKind {
    F32,
    I16,
    I24,
    I32,
}

impl SampleKind {
    /// Bytes de uma amostra de um canal.
    fn bytes(self) -> usize {
        match self {
            SampleKind::F32 | SampleKind::I32 => 4,
            SampleKind::I24 => 3,
            SampleKind::I16 => 2,
        }
    }
}

pub fn spawn(shared: Arc<Shared>) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("audio-loopback".into())
        .spawn(move || {
            // SAFETY: primeira linha da thread; os clientes do WASAPI nascem e caem dentro de
            // `capture_any`, que roda depois dela.
            let _com = unsafe { crate::win::guard::ComInit::new(COINIT_MULTITHREADED) };
            crate::system::background_thread();
            let _ = shared.audio_thread.set(std::thread::current());
            while shared.is_running() {
                // Visualizador desligado e card fechado (ou sem as barras):
                // nada de capturar áudio. Parada, acorda a cada 400 ms ou na
                // hora em que o card abre com as barras (o overlay a acorda).
                if !shared.wants_audio() {
                    std::thread::park_timeout(Duration::from_millis(400));
                    continue;
                }
                match capture_any(&shared) {
                    Ok(()) => {} // dispositivo padrão ou player mudou: reinicia imediatamente
                    Err(e) => {
                        log::warn(&format!("captura de áudio falhou: {e}; tentando de novo"));
                        std::thread::sleep(Duration::from_millis(1000));
                    }
                }
            }
        })
        .expect("thread de áudio")
}

fn device_id(device: &IMMDevice) -> Result<String> {
    // SAFETY: o texto do `GetId` tem NUL e é só desta função: é copiado e solto uma vez, sem
    // saída antecipada entre os dois.
    unsafe {
        let id = device.GetId()?;
        let s = id.to_string().unwrap_or_default();
        CoTaskMemFree(Some(id.0 as _));
        Ok(s)
    }
}

/// App de mídia atual (AUMID da sessão do Windows); vazio = nada tocando.
fn media_app(shared: &Shared) -> String {
    let m = shared.media.lock().unwrap();
    if m.present() { m.aumid.clone() } else { String::new() }
}

/// O Windows não tem captura por processo (anterior ao Windows 10 2004): só a do sistema.
static NO_PROCESS_LOOPBACK: AtomicBool = AtomicBool::new(false);

/// Escolhe o que ouvir. Com "Só o som do player" (padrão), só o processo do
/// app que está tocando e os filhos dele (o áudio dos navegadores sai de um
/// processo filho): chamadas, jogos e avisos do sistema não mexem nas barras.
/// Sem player tocando, não capta nada. Sem como achar o processo do player
/// (ou num Windows sem captura por processo), volta ao som do sistema inteiro.
fn capture_any(shared: &Shared) -> Result<()> {
    if !shared.config.lock().unwrap().viz_player_only {
        return capture(shared, None);
    }
    let app = media_app(shared);
    if app.is_empty() {
        std::thread::sleep(Duration::from_millis(400));
        return Ok(());
    }
    if !NO_PROCESS_LOOPBACK.load(Ordering::Relaxed) {
        match process::root_of(&app) {
            Some(pid) => match start_process_capture(pid) {
                Ok(started) => return process_capture(shared, &app, pid, started),
                // Não deu para começar (ex.: player rodando como administrador):
                // som do sistema até o player mudar.
                Err(e) => {
                    log::warn(&format!("captura só do player falhou ({app}, pid {pid}): {e}; usando o som do sistema"));
                    if e.code() == windows::Win32::Foundation::E_NOTIMPL || e.code() == windows::Win32::Foundation::E_NOINTERFACE {
                        NO_PROCESS_LOOPBACK.store(true, Ordering::Relaxed);
                    }
                }
            },
            None => process::log_unknown(&app),
        }
    }
    capture(shared, Some(&app))
}

#[windows_core::implement(IActivateAudioInterfaceCompletionHandler)]
struct Activated(Arc<(Mutex<bool>, Condvar)>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(&self, _op: windows_core::Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let (done, cv) = &*self.0;
        *done.lock().unwrap() = true;
        cv.notify_all();
        Ok(())
    }
}

/// Cliente de áudio que capta só o processo `pid` e os filhos dele.
fn process_client(pid: u32) -> Result<IAudioClient> {
    // O que a ativação lê, junto no heap: num prazo esgotado ela continua por
    // conta do Windows, e nada disso pode estar na pilha desta função.
    struct Ask {
        params: AUDIOCLIENT_ACTIVATION_PARAMS,
        /// O PROPVARIANT do crate libera o conteúdo ao sair de escopo: aqui ele só
        /// aponta para `params`, que não veio do `CoTaskMemAlloc`.
        pv: std::mem::ManuallyDrop<PROPVARIANT>,
    }
    let ask = Box::into_raw(Box::new(Ask {
        params: AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: pid,
                    ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                },
            },
        },
        pv: std::mem::ManuallyDrop::new(PROPVARIANT::default()),
    }));
    // SAFETY: `ask` acabou de sair do `Box` e só esta função o conhece. O `pv` nasce zerado
    // (VT_EMPTY) e o `vt` combina com o campo escrito; o blob aponta para os `params` ao lado,
    // com o tamanho deles, pela raiz (`&raw mut`), e o `ManuallyDrop` impede que seja solto.
    unsafe {
        let params = (&raw mut (*ask).params).cast();
        let pv = &mut (*ask).pv;
        let inner = &mut *pv.Anonymous.Anonymous;
        inner.vt = VT_BLOB;
        inner.Anonymous.blob = BLOB { cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32, pBlobData: params };
    }
    let signal = Arc::new((Mutex::new(false), Condvar::new()));
    let handler: IActivateAudioInterfaceCompletionHandler = Activated(signal.clone()).into();
    // SAFETY: o nome é estático, e o `pv` (com o que ele aponta) está no heap até a ativação
    // terminar; o `handler` é contado, e o Windows guarda a referência dele.
    let started =
        unsafe { ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some((&raw const (*ask).pv).cast()), &handler) };
    let op = match started {
        Ok(op) => op,
        Err(e) => {
            // SAFETY: vem do `Box::into_raw` acima e este ramo sai em seguida. Não começou:
            // ninguém mais lê os parâmetros.
            drop(unsafe { Box::from_raw(ask) });
            return Err(e);
        }
    };
    {
        let (done, cv) = &*signal;
        let (guard, _) = cv.wait_timeout_while(done.lock().unwrap(), Duration::from_secs(5), |d| !*d).unwrap();
        if !*guard {
            // Vazam de propósito (poucas dezenas de bytes): a ativação ainda pode lê-los.
            return Err(windows::core::Error::new(windows::Win32::Foundation::E_FAIL, "captura por processo não respondeu"));
        }
    }
    // SAFETY: vem do `Box::into_raw`, e os dois ramos de erro já saíram da função. Terminou
    // (o `ActivateCompleted` rodou): ninguém mais lê os parâmetros.
    drop(unsafe { Box::from_raw(ask) });
    let mut hr = windows::core::HRESULT(0);
    let mut unk: Option<windows::core::IUnknown> = None;
    // SAFETY: o `ActivateCompleted` já chegou, como a API exige; `hr` e `unk` são locais, e
    // a referência devolvida passa a ser do `unk`, que a solta.
    unsafe { op.GetActivateResult(&mut hr, &mut unk)? };
    hr.ok()?;
    unk.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_POINTER))?.cast()
}

const PROCESS_RATE: u32 = 48_000;

/// O loopback do sistema só sinaliza o evento a partir do Windows 10 1703
/// (build 15063); antes disso, a leitura a cada 10 ms de sempre.
const LOOPBACK_EVENT_BUILD: u32 = 15063;

/// Espera por pacote no modo com evento. No silêncio não chegam pacotes, e o
/// tempo limite só mantém as checagens (dispositivo, player, opção).
const EVENT_WAIT_MS: u32 = 500;

/// Silêncio por este tempo: a leitura passa a ser a cada `QUIET_POLL`.
///
/// A doc diz que no silêncio não chegam pacotes, mas medido na build 26300 o
/// evento bate a cada 10 ms mesmo assim, no loopback do sistema e no por
/// processo (que manda silêncio o tempo todo com o player pausado): 100
/// despertares por segundo parado (D5).
const QUIET_AFTER: Duration = Duration::from_secs(2);
/// O atraso máximo das barras quando o som volta depois de um silêncio.
const QUIET_POLL: Duration = Duration::from_millis(100);

/// De quanto em quanto tempo ler no silêncio sem perder nada: metade do buffer,
/// no máximo `QUIET_POLL`. Um buffer que estoura no loopback do sistema fica com
/// o áudio **mais velho** (perde e atrasa a volta do som).
fn rest_poll(buffer: Duration) -> Duration {
    QUIET_POLL.min(buffer / 2)
}

/// Até este pico é silêncio, com a sensibilidade escolhida nas opções.
fn quiet_peak(shared: &Shared) -> f32 {
    crate::dsp::quiet_peak(shared.config.lock().unwrap().sensitivity_db)
}

/// O que uma leitura trouxe.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Heard {
    /// Nenhum pacote.
    Nothing,
    /// Pacotes, todos abaixo do piso das barras.
    Silence,
    Sound,
}

/// Sem nenhum pacote por este tempo, não é silêncio: é um Windows em que eles
/// não vêm sem som (o que a doc descreve).
const NO_PACKETS: Duration = Duration::from_millis(250);

/// Há quanto tempo só vêm pacotes de silêncio.
#[derive(Default)]
struct Quiet {
    since: Option<Instant>,
    /// Último pacote (de som ou de silêncio).
    packet: Option<Instant>,
}

impl Quiet {
    /// Uma leitura vazia sozinha é só a borda do período (medido: até 1 em 16
    /// com o evento batendo). Muitas seguidas, sem pacote por `NO_PACKETS`, tiram
    /// do descanso: ali a espera por evento já dorme 500 ms e volta na hora, e
    /// ler a cada 100 ms seria pior.
    fn heard(&mut self, h: Heard) {
        match h {
            Heard::Sound => self.since = None,
            Heard::Silence => {
                self.since.get_or_insert_with(Instant::now);
            }
            Heard::Nothing => {
                if self.packet.is_none_or(|t| t.elapsed() > NO_PACKETS) {
                    self.since = None;
                }
                return;
            }
        }
        self.packet = Some(Instant::now());
    }

    /// Só pacotes de silêncio faz tempo: dá para ler devagar.
    fn resting(&self) -> bool {
        self.since.is_some_and(|t| t.elapsed() > QUIET_AFTER)
    }
}

/// Captura por processo: a duração pedida é ignorada (sempre 10 ms; medido com
/// 0, 100 e 200 ms), então vai o 0 que a doc pede, com a de antes (100 ms) para
/// quem o recusar. Lendo a cada `QUIET_POLL` ficam os ~30 ms **mais novos**: a
/// volta do som aparece na primeira leitura.
const EVENT_BUFFER: i64 = 0;
const FALLBACK_BUFFER: i64 = 1_000_000;

/// Loopback do sistema: 200 ms, com e sem evento, para a leitura a cada
/// `QUIET_POLL` não perder nada (o `Initialize` aceita a duração com o evento,
/// embora a doc peça 0: com 0 vêm 22 ms, e lendo a cada 100 ms sai só 22% do
/// áudio). O evento segue batendo a cada período.
const SYSTEM_BUFFER: i64 = 2_000_000;

/// Captura do processo pronta para começar. A ordem dos campos é a da soltura:
/// o evento só fecha depois do cliente, que o sinaliza.
struct Started {
    capture: IAudioCaptureClient,
    client: IAudioClient,
    event: windows::core::Owned<windows::Win32::Foundation::HANDLE>,
}

/// Prepara a captura só do processo `pid` (e filhos).
fn start_process_capture(pid: u32) -> Result<Started> {
    use windows::Win32::System::Threading::CreateEventW;
    // Antes do cliente, para cair depois dele (o cliente sinaliza o evento).
    // SAFETY: evento sem nome, recém-criado: o `Owned` é o único dono do handle.
    let event = unsafe { windows::core::Owned::new(CreateEventW(None, false, false, None)?) };
    let mut client = process_client(pid)?;
    // A captura por processo não informa o formato do mix: pedimos float
    // estéreo e o Windows converte.
    let fmt = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
        nChannels: 2,
        nSamplesPerSec: PROCESS_RATE,
        nAvgBytesPerSec: PROCESS_RATE * 8,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let flags = AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    // SAFETY: `fmt` é local e completo (`cbSize` 0, sem extensão depois dele), e o Windows só
    // o lê durante a chamada.
    if let Err(e) = unsafe { client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, EVENT_BUFFER, 0, &fmt, None) } {
        // Um segundo Initialize no mesmo cliente dá E_ALREADY_INITIALIZED:
        // um cliente novo, com a duração de antes.
        log::info(&format!("captura do player: buffer 0 recusado ({e}); usando 100 ms"));
        client = process_client(pid)?;
        // SAFETY: o mesmo `fmt`, ainda vivo, num cliente que ninguém inicializou.
        unsafe { client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, FALLBACK_BUFFER, 0, &fmt, None)? };
    }
    // SAFETY: o `event` é declarado antes do cliente e, na `Started`, vem depois dele: numa
    // falha ou no fim, o handle só fecha com o cliente já solto.
    unsafe { client.SetEventHandle(*event)? };
    // SAFETY: cliente já inicializado, e o IID pedido é o do tipo devolvido.
    let capture = unsafe { client.GetService::<IAudioCaptureClient>()? };
    Ok(Started { capture, client, event })
}

/// Capta só o app que está tocando. Roda até o player mudar, o processo
/// fechar ou a opção mudar (Ok), ou até um erro (Err).
fn process_capture(shared: &Shared, app: &str, pid: u32, st: Started) -> Result<()> {
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    // SAFETY: um pid que já não existe só dá erro; o handle é nosso e fecha no fim desta função.
    let proc = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }.ok();
    let result = (|| {
        shared.sample_rate.store(PROCESS_RATE, Ordering::Relaxed);
        // SAFETY: a `Started` só nasce com o cliente inicializado e com o evento, e a interface
        // não é `Send`: é a thread que a criou.
        unsafe { st.client.Start()? };
        // SAFETY: só lê o tamanho do buffer desse mesmo cliente.
        let frames = unsafe { st.client.GetBufferSize() }.unwrap_or(0);
        log::info(&format!("captura só do player: {app} (pid {pid}), {PROCESS_RATE} Hz, buffer de {frames} quadros"));
        let mut last_check = Instant::now();
        let mut quiet = Quiet::default();
        let mut peak = quiet_peak(shared);
        loop {
            if !shared.is_running() {
                return Ok(());
            }
            // O tempo limite mantém as checagens, se não vier pacote.
            if quiet.resting() {
                std::thread::park_timeout(QUIET_POLL);
            } else {
                // SAFETY: o evento é da `st`, que só cai no fim da função.
                let _ = unsafe { WaitForSingleObject(*st.event, EVENT_WAIT_MS) };
            }
            crate::stats::wake("audio-player");
            if last_check.elapsed() > Duration::from_millis(1000) {
                last_check = Instant::now();
                peak = quiet_peak(shared);
                let cfg_on = shared.wants_audio() && shared.player_only();
                if !cfg_on || media_app(shared) != app {
                    return Ok(());
                }
                // SAFETY: o `proc` só fecha depois que este laço acaba.
                if proc.is_some_and(|h| unsafe { WaitForSingleObject(h, 0) } == WAIT_OBJECT_0) {
                    log::info(&format!("o processo do player fechou ({app})"));
                    return Ok(());
                }
            }
            // SAFETY: o `start_process_capture` pediu float estéreo: 8 bytes por quadro.
            quiet.heard(unsafe { drain(&st.capture, shared, 2, 8, SampleKind::F32, peak) }?);
        }
    })();
    // SAFETY: o cliente vive na `st` até o fim da função; parar um que nem começou não faz nada.
    let _ = unsafe { st.client.Stop() };
    if let Some(h) = proc {
        // SAFETY: o handle do `OpenProcess` acima, fechado só aqui, com o laço já acabado.
        let _ = unsafe { CloseHandle(h) };
    }
    result
}

/// Roda até o dispositivo padrão mudar ou, com `player` (som do sistema por não
/// achar o processo do player), até o player mudar (Ok), ou ocorrer um erro (Err).
fn capture(shared: &Shared, player: Option<&str>) -> Result<()> {
    // Antes do cliente, para cair depois dele (o cliente sinaliza o evento).
    let mut event: Option<windows::core::Owned<windows::Win32::Foundation::HANDLE>> = None;
    // SAFETY: a thread "audio-loopback" está em MTA desde o `spawn`, e o `_com` dela só cai
    // depois de tudo o que esta função cria.
    let enumerator: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    // SAFETY: o `enumerator` vive até o fim da função, e a saída devolvida é uma referência nossa.
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole)? };
    let id = device_id(&device)?;
    // SAFETY: sem parâmetros de ativação, e o IID pedido é o do tipo `IAudioClient`.
    let mut client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None)? };

    // SAFETY: com sucesso, é um bloco do `CoTaskMemAlloc` que passa a ser nosso: toda saída
    // daqui até o `CoTaskMemFree` depois do `Initialize` o solta uma vez.
    let fmt_ptr = unsafe { client.GetMixFormat()? };
    // SAFETY: o bloco acabou de chegar e ainda não foi solto; o `WAVEFORMATEX` é `packed(1)`,
    // sem alinhamento a respeitar.
    let fmt = unsafe { *fmt_ptr };
    let channels = fmt.nChannels.max(1) as usize;
    let rate = fmt.nSamplesPerSec;
    let bits = fmt.wBitsPerSample;
    let mut tag = fmt.wFormatTag;
    if tag == WAVE_FORMAT_EXTENSIBLE && fmt.cbSize >= 22 {
        // WAVEFORMATEXTENSIBLE: SubFormat começa no byte 24; seu Data1 é o "format tag".
        // SAFETY: com `cbSize` de 22 ou mais, o bloco tem ao menos 40 bytes (18 + 22), e os 4
        // a partir do 24 estão dentro; ele só é solto mais abaixo.
        let data1 = unsafe { std::ptr::read_unaligned((fmt_ptr as *const u8).add(24) as *const u32) };
        tag = data1 as u16;
    }
    let kind = match (tag, bits) {
        (WAVE_FORMAT_IEEE_FLOAT, 32) => SampleKind::F32,
        (WAVE_FORMAT_PCM, 16) => SampleKind::I16,
        (WAVE_FORMAT_PCM, 24) => SampleKind::I24,
        (WAVE_FORMAT_PCM, 32) => SampleKind::I32,
        _ => {
            // SAFETY: a única soltura neste caminho, que sai em seguida; `tag` e `bits` são cópias.
            unsafe { CoTaskMemFree(Some(fmt_ptr as _)) };
            return Err(windows::core::Error::new(windows::Win32::Foundation::E_NOTIMPL, format!("formato de mix não suportado: tag={tag} bits={bits}")));
        }
    };
    let block_align = fmt.nBlockAlign as usize;
    // Vem do driver: um quadro menor que os canais dele daria índice fora na leitura.
    if block_align < channels * kind.bytes() {
        // SAFETY: a única soltura neste caminho, que sai em seguida.
        unsafe { CoTaskMemFree(Some(fmt_ptr as _)) };
        return Err(windows::core::Error::new(
            windows::Win32::Foundation::E_NOTIMPL,
            format!("formato de mix estranho: {channels} canais de {} bytes num quadro de {block_align}", kind.bytes()),
        ));
    }

    // Com evento (Windows 10 1703+): acorda só quando chega pacote. Sem ele,
    // ou se o Windows recusar: leitura a cada 10 ms.
    if crate::system::windows_build() >= LOOPBACK_EVENT_BUILD {
        // SAFETY: evento sem nome nem atributos; o handle vai direto para o `Owned` abaixo.
        match unsafe { windows::Win32::System::Threading::CreateEventW(None, false, false, None) } {
            Ok(h) => {
                // SAFETY: recém-criado, e ninguém mais tem esse handle para fechar.
                let h = unsafe { windows::core::Owned::new(h) };
                // SAFETY: o `fmt_ptr` só é solto depois. Aceito, o `h` vai para `event`, que cai
                // depois do cliente; recusado, o cliente nunca começa e não o sinaliza.
                let init = unsafe {
                    client
                        .Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK, SYSTEM_BUFFER, 0, fmt_ptr, None)
                        .and_then(|()| client.SetEventHandle(*h))
                };
                match init {
                    Ok(()) => event = Some(h),
                    Err(e) => {
                        log::info(&format!("loopback com evento recusado ({e}); lendo a cada 10 ms"));
                        // Um segundo Initialize dá E_ALREADY_INITIALIZED.
                        // SAFETY: o `device` vive até o fim da função; o cliente novo entra no
                        // lugar do recusado, que é solto na troca.
                        client = match unsafe { device.Activate(CLSCTX_ALL, None) } {
                            Ok(c) => c,
                            Err(e) => {
                                // SAFETY: a soltura deste caminho, que sai em seguida sem mais
                                // ler o formato.
                                unsafe { CoTaskMemFree(Some(fmt_ptr as _)) };
                                return Err(e);
                            }
                        };
                    }
                }
            }
            Err(e) => log::info(&format!("loopback: evento indisponível ({e})")),
        }
    }
    let init = if event.is_some() {
        Ok(())
    } else {
        // SAFETY: sem `event`, este `client` ainda não foi inicializado (o recusado foi trocado),
        // e o `fmt_ptr` vale até a linha seguinte.
        unsafe { client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, SYSTEM_BUFFER, 0, fmt_ptr, None) }
    };
    // SAFETY: as saídas por erro acima que já soltaram o bloco não chegam aqui, e daqui em
    // diante só se usa a cópia (`fmt`).
    unsafe { CoTaskMemFree(Some(fmt_ptr as _)) };
    init?;

    // SAFETY: o `init?` garantiu o cliente inicializado; o IID vem do tipo pedido.
    let capture: IAudioCaptureClient = unsafe { client.GetService()? };
    shared.sample_rate.store(rate, Ordering::Relaxed);
    // Sem o tamanho, vale o que foi pedido.
    // SAFETY: só consulta o cliente inicializado acima.
    let frames = unsafe { client.GetBufferSize() }.unwrap_or(rate / 5);
    let buffer = Duration::from_millis(frames as u64 * 1000 / rate.max(1) as u64);
    let rest = rest_poll(buffer);
    // SAFETY: inicializado e, se veio com evento, já com o `SetEventHandle` feito; o `event`
    // cai depois do `client`.
    unsafe { client.Start()? };
    log::info(&format!(
        "loopback iniciado: {rate} Hz, {channels} canais, {kind:?}, {}, buffer de {frames} quadros ({} ms), em silêncio lê a cada {} ms",
        if event.is_some() { "com evento" } else { "a cada 10 ms" },
        buffer.as_millis(),
        rest.as_millis()
    ));

    let mut last_device_check = Instant::now();
    let mut quiet = Quiet::default();
    let mut peak = quiet_peak(shared);
    let result = loop {
        if !shared.is_running() {
            break Ok(());
        }
        match &event {
            _ if quiet.resting() => std::thread::park_timeout(rest),
            Some(h) => {
                // SAFETY: o `h` é emprestado de `event`, que não muda durante o laço.
                let _ = unsafe { windows::Win32::System::Threading::WaitForSingleObject(**h, EVENT_WAIT_MS) };
            }
            None => std::thread::sleep(Duration::from_millis(10)),
        }
        crate::stats::wake("audio-loopback");

        if last_device_check.elapsed() > Duration::from_millis(1500) {
            last_device_check = Instant::now();
            peak = quiet_peak(shared);
            let (viz, only) = (shared.wants_audio(), shared.player_only());
            if !viz {
                break Ok(()); // desligaram o visualizador (ou fecharam o card): solta o dispositivo
            }
            // Ligaram "Só o som do player", ou o player mudou: escolhe de novo.
            if only && player.is_none_or(|p| media_app(shared) != p) {
                break Ok(());
            }
            // SAFETY: o mesmo `enumerator` desta thread; a saída devolvida é contada e cai na closure.
            match unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }.and_then(|d| device_id(&d)) {
                Ok(now) if now != id => {
                    log::info("dispositivo de saída padrão mudou");
                    break Ok(());
                }
                Err(e) => break Err(e),
                _ => {}
            }
        }

        // SAFETY: `block_align` é o `nBlockAlign` do formato com que o `Initialize` aceitou este
        // cliente (os dois `Initialize` usam o mesmo `fmt_ptr`).
        match unsafe { drain(&capture, shared, channels, block_align, kind, peak) } {
            Ok(h) => quiet.heard(h),
            Err(e) => break Err(e),
        }
    };
    // SAFETY: o `client` começou acima e só cai no fim da função, antes do `event`.
    let _ = unsafe { client.Stop() };
    result
}

/// Passa o que chegou para o anel e diz o que foi.
///
/// # Safety
/// `capture` tem de ser de um cliente inicializado com um formato de `block_align` bytes por
/// quadro: é com ele que o tamanho de cada pacote é calculado.
unsafe fn drain(capture: &IAudioCaptureClient, shared: &Shared, channels: usize, block_align: usize, kind: SampleKind, quiet_peak: f32) -> Result<Heard> {
    let mut heard = Heard::Nothing;
    loop {
        // SAFETY: a interface é emprestada e não é `Send`: é a thread que a criou.
        let packet = unsafe { capture.GetNextPacketSize()? };
        if packet == 0 {
            return Ok(heard);
        }
        let mut data: *mut u8 = std::ptr::null_mut();
        let mut frames: u32 = 0;
        let mut flags: u32 = 0;
        // SAFETY: as três saídas são locais, e as duas opcionais vão nulas. Cada `GetBuffer` tem o
        // `ReleaseBuffer` dele no fim da volta, na mesma thread.
        unsafe { capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)? };
        let frames_n = frames as usize;
        let silent = flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0 || data.is_null();
        if heard == Heard::Nothing {
            heard = Heard::Silence;
        }
        {
            let mut ring = shared.audio.lock().unwrap();
            if silent {
                for _ in 0..frames_n {
                    ring.push(0.0);
                }
            } else {
                // SAFETY: `data` não é nulo (seria `silent`), e o pacote tem `frames` quadros de
                // `block_align` bytes (o contrato), que o Windows deixa parados até o
                // `ReleaseBuffer`, depois do fim de `bytes`.
                let bytes = unsafe { std::slice::from_raw_parts(data, frames_n * block_align) };
                for f in 0..frames_n {
                    let frame = &bytes[f * block_align..(f + 1) * block_align];
                    let mut acc = 0.0f32;
                    for c in 0..channels {
                        acc += read_sample(frame, c, kind);
                    }
                    let v = acc / channels as f32;
                    if v.abs() > quiet_peak {
                        heard = Heard::Sound;
                    }
                    ring.push(v);
                }
            }
        }
        // SAFETY: devolve inteiro o pacote do `GetBuffer` acima, e `bytes` já não existe.
        unsafe { capture.ReleaseBuffer(frames)? };
    }
}

#[inline]
fn read_sample(frame: &[u8], ch: usize, kind: SampleKind) -> f32 {
    match kind {
        SampleKind::F32 => {
            let o = ch * 4;
            f32::from_le_bytes([frame[o], frame[o + 1], frame[o + 2], frame[o + 3]])
        }
        SampleKind::I16 => {
            let o = ch * 2;
            i16::from_le_bytes([frame[o], frame[o + 1]]) as f32 / 32768.0
        }
        SampleKind::I24 => {
            let o = ch * 3;
            let v = i32::from_le_bytes([0, frame[o], frame[o + 1], frame[o + 2]]) >> 8;
            v as f32 / 8_388_608.0
        }
        SampleKind::I32 => {
            let o = ch * 4;
            i32::from_le_bytes([frame[o], frame[o + 1], frame[o + 2], frame[o + 3]]) as f32 / 2_147_483_648.0
        }
    }
}

/// Processo do player a partir do AUMID da sessão de mídia do Windows.
pub(crate) mod process {
    use std::collections::HashSet;
    use std::sync::Mutex;
    use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS};
    use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows::core::PWSTR;

    pub(crate) struct Proc {
        pub pid: u32,
        pub parent: u32,
        /// Nome do executável sem ".exe", em minúsculas.
        pub stem: String,
    }

    pub(crate) fn processes() -> Vec<Proc> {
        let mut out = Vec::new();
        // SAFETY: `e` é local e tem o `dwSize` que o `Process32FirstW` e o `Process32NextW` exigem;
        // o `snap` fecha uma vez, no fim, sem saída antecipada depois de criado.
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
            let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut ok = Process32FirstW(snap, &mut e).is_ok();
            while ok {
                let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                let name = String::from_utf16_lossy(&e.szExeFile[..len]).to_lowercase();
                let stem = name.strip_suffix(".exe").unwrap_or(&name).to_string();
                out.push(Proc { pid: e.th32ProcessID, parent: e.th32ParentProcessID, stem });
                ok = Process32NextW(snap, &mut e).is_ok();
            }
            let _ = CloseHandle(snap);
        }
        out
    }

    /// AUMID de um processo de app da Store (vazio nos programas comuns).
    pub(crate) fn package_aumid(pid: u32) -> Option<String> {
        // SAFETY: `len` é o tamanho do `buf` em letras, e a API não escreve além dele; com
        // sucesso devolve quantas escreveu. O `h` fecha uma vez, logo depois da consulta.
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 256];
            let mut len = buf.len() as u32;
            let r = GetApplicationUserModelId(h, &mut len, Some(PWSTR(buf.as_mut_ptr())));
            let _ = CloseHandle(h);
            (r == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buf[..(len as usize).saturating_sub(1)]))
        }
    }

    /// Nomes de executável que o AUMID sugere: "Spotify.exe" → spotify;
    /// "Brave._crx_…" (app instalado do navegador) → brave; "MSEdge" → msedge;
    /// "com.squirrel.Discord.Discord" → discord.
    pub(crate) fn stems(aumid: &str) -> Vec<String> {
        let last = aumid.rsplit(['\\', '/']).next().unwrap_or(aumid).to_lowercase();
        let base = last.strip_suffix(".exe").unwrap_or(&last).to_string();
        let mut out = vec![base.clone()];
        for part in [base.split('.').next(), base.rsplit('.').next()].into_iter().flatten() {
            if !part.is_empty() && !out.iter().any(|s| s == part) {
                out.push(part.to_string());
            }
        }
        out
    }

    /// O processo "raiz" do player (o de cima entre os do mesmo app): a
    /// captura inclui os filhos, onde fica o áudio dos navegadores.
    pub fn root_of(aumid: &str) -> Option<u32> {
        let procs = processes();
        let hits: Vec<&Proc> = if let Some((family, _)) = aumid.split_once('!') {
            // App da Store: o processo tem o mesmo AUMID (mesmo pacote).
            let family = family.to_lowercase();
            procs.iter().filter(|p| package_aumid(p.pid).is_some_and(|a| a.to_lowercase().starts_with(&family))).collect()
        } else {
            let want = stems(aumid);
            procs.iter().filter(|p| want.contains(&p.stem)).collect()
        };
        let ids: HashSet<u32> = hits.iter().map(|p| p.pid).collect();
        hits.iter().find(|p| !ids.contains(&p.parent)).or(hits.first()).map(|p| p.pid)
    }

    /// Avisa uma vez por app que não deu para achar o processo dele.
    pub fn log_unknown(aumid: &str) {
        static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        if !seen.iter().any(|s| s == aumid) {
            seen.push(aumid.to_string());
            super::log::info(&format!("processo do player não encontrado ({aumid}): barras com o som do sistema"));
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn stems_from_aumids() {
            assert_eq!(super::stems("Spotify.exe"), ["spotify"]);
            assert!(super::stems("Brave._crx_cinhimbnkkghhklpknlkffjgod").contains(&"brave".to_string()));
            assert!(super::stems("MSEdge").contains(&"msedge".to_string()));
            assert!(super::stems("com.squirrel.Discord.Discord").contains(&"discord".to_string()));
            assert!(super::stems(r"C:\Program Files\foobar2000\foobar2000.exe").contains(&"foobar2000".to_string()));
        }
    }
}

/// Registro de diagnóstico: no console em builds de depuração e, em qualquer
/// build, no arquivo indicado por `TASKBEAT_LOG` (para investigar um problema
/// no app instalado: `$env:TASKBEAT_LOG="$env:TEMP\taskbeat.log"` antes de abrir).
pub mod log {
    use std::io::Write;
    use std::sync::OnceLock;

    fn file() -> Option<&'static std::path::PathBuf> {
        static PATH: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
        PATH.get_or_init(|| std::env::var_os("TASKBEAT_LOG").map(Into::into)).as_ref()
    }

    /// Registro detalhado (cada leitura do player) ligado?
    pub fn verbose() -> bool {
        cfg!(debug_assertions) || file().is_some()
    }

    fn write(level: &str, msg: &str) {
        #[cfg(debug_assertions)]
        eprintln!("[{level}] {msg}");
        if let Some(p) = file() {
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
                let _ = writeln!(f, "{t:.3} [{level}] {msg}");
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

#[cfg(test)]
mod tests {
    /// O que o loopback do sistema traz agora (rode sem nada tocando): leituras
    /// vazias por evento e a distribuição dos picos por leitura.
    /// `cargo test --release piso_do_sistema -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn piso_do_sistema() {
        use super::*;
        // SAFETY: primeira linha do teste; o que vem depois cai antes.
        let _com = unsafe { crate::win::guard::ComInit::new(COINIT_MULTITHREADED) };
        // SAFETY: MTA pelo `_com`, que cai por último. O `f` só é solto depois do `Initialize`, e
        // cada pacote lido existe (`GetNextPacketSize` > 0) e tem `fr` quadros de `ba` bytes
        // (o `nBlockAlign` de `f`) até o `ReleaseBuffer`.
        unsafe {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let c: IAudioClient = en.GetDefaultAudioEndpoint(eRender, eConsole).unwrap().Activate(CLSCTX_ALL, None).unwrap();
            let f = c.GetMixFormat().unwrap();
            let (rate, ch, ba) = ((*f).nSamplesPerSec, (*f).nChannels as usize, (*f).nBlockAlign as usize);
            c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK, SYSTEM_BUFFER, 0, f, None).unwrap();
            CoTaskMemFree(Some(f as _));
            let ev = windows::core::Owned::new(windows::Win32::System::Threading::CreateEventW(None, false, false, None).unwrap());
            c.SetEventHandle(*ev).unwrap();
            let cap: IAudioCaptureClient = c.GetService().unwrap();
            c.Start().unwrap();
            let (mut empty, mut reads, mut flag_silent) = (0, 0, 0);
            let mut peaks: Vec<f32> = Vec::new();
            let t0 = Instant::now();
            while t0.elapsed() < Duration::from_secs(8) {
                windows::Win32::System::Threading::WaitForSingleObject(*ev, 500);
                reads += 1;
                let mut n = 0;
                let mut peak = 0.0f32;
                while cap.GetNextPacketSize().unwrap() > 0 {
                    let (mut d, mut fr, mut fl) = (std::ptr::null_mut(), 0u32, 0u32);
                    cap.GetBuffer(&mut d, &mut fr, &mut fl, None, None).unwrap();
                    if fl & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                        flag_silent += 1;
                    } else {
                        let b = std::slice::from_raw_parts(d, fr as usize * ba);
                        for k in 0..fr as usize {
                            let fm = &b[k * ba..(k + 1) * ba];
                            let m: f32 = (0..ch).map(|c| read_sample(fm, c, SampleKind::F32)).sum::<f32>() / ch as f32;
                            peak = peak.max(m.abs());
                        }
                    }
                    n += 1;
                    cap.ReleaseBuffer(fr).unwrap();
                }
                if n == 0 { empty += 1 } else { peaks.push(peak) }
            }
            let _ = c.Stop();
            peaks.sort_by(f32::total_cmp);
            let at = |q: f32| peaks.get(((peaks.len() as f32 - 1.0) * q) as usize).copied().unwrap_or(-1.0);
            let over = |v: f32| peaks.iter().filter(|p| **p > v).count();
            println!("{rate} Hz {ch} canais: {reads} leituras, {empty} vazias, {flag_silent} pacotes marcados silêncio");
            println!("pico por leitura: mín {:e} p50 {:e} p90 {:e} p99 {:e} máx {:e}", at(0.0), at(0.5), at(0.9), at(0.99), at(1.0));
            println!("acima de 4e-7: {}, de 1e-6: {}, de 1e-5: {}, de 5e-5: {} (de {})", over(4e-7), over(1e-6), over(1e-5), over(5e-5), peaks.len());
        }
    }

    /// Quanto cabe no buffer e quanto se perde lendo a cada 100 ms, com cada
    /// duração pedida (precisa de um dispositivo; com som tocando é melhor):
    /// `cargo test --release tamanho_do_buffer -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn tamanho_do_buffer() {
        use super::*;
        windows_core::link!("kernel32.dll" "system" fn QueryPerformanceCounter(v: *mut i64) -> i32);
        windows_core::link!("kernel32.dll" "system" fn QueryPerformanceFrequency(v: *mut i64) -> i32);
        // SAFETY: antes do enumerador e do cliente do teste, que caem primeiro.
        let _com = unsafe { crate::win::guard::ComInit::new(COINIT_MULTITHREADED) };
        // SAFETY: nas duas chamadas abaixo o `fmt` vale até a closure voltar. O conteúdo dos
        // pacotes nem é lido, e todas as saídas (inclusive as dos relógios) são locais.
        let run = |name: &str, client: &IAudioClient, flags: u32, dur: i64, fmt: *const WAVEFORMATEX, rate: u32| unsafe {
            if let Err(e) = client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, dur, 0, fmt, None) {
                println!("{name} pedido {} ms: Initialize {e}", dur / 10_000);
                return;
            }
            let ev = windows::core::Owned::new(windows::Win32::System::Threading::CreateEventW(None, false, false, None).unwrap());
            let set = if flags & AUDCLNT_STREAMFLAGS_EVENTCALLBACK != 0 { client.SetEventHandle(*ev) } else { Ok(()) };
            let size = client.GetBufferSize();
            let cap: IAudioCaptureClient = client.GetService().unwrap();
            client.Start().unwrap();
            let t0 = Instant::now();
            let (mut frames_total, mut gaps, mut empty, mut silent) = (0u64, 0, 0, 0);
            let mut first = true;
            let mut old: Vec<(f64, f64, usize)> = Vec::new();
            for _ in 0..30 {
                std::thread::sleep(Duration::from_millis(100));
                let mut n = 0;
                let mut ages: Vec<u64> = Vec::new();
                while cap.GetNextPacketSize().unwrap_or(0) > 0 {
                    let (mut d, mut f, mut fl) = (std::ptr::null_mut(), 0u32, 0u32);
                    let mut qpc = 0u64;
                    cap.GetBuffer(&mut d, &mut f, &mut fl, None, Some(&mut qpc)).unwrap();
                    ages.push(qpc);
                    if fl & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0 && !first {
                        gaps += 1;
                    }
                    if fl & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                        silent += 1;
                    }
                    first = false;
                    frames_total += f as u64;
                    n += 1;
                    cap.ReleaseBuffer(f).unwrap();
                }
                empty += (n == 0) as u32;
                // Idade (ms) do primeiro e do último pacote lidos, pelo relógio
                // do sistema (o `qpc` vem em 100 ns).
                let (mut c, mut f) = (0i64, 0i64);
                let _ = QueryPerformanceCounter(&mut c);
                let _ = QueryPerformanceFrequency(&mut f);
                let now = (c as f64 / f as f64 * 1e3).max(0.0);
                if let (Some(a), Some(b)) = (ages.first(), ages.last()) {
                    old.push((now - *a as f64 / 1e4, now - *b as f64 / 1e4, ages.len()));
                }
            }
            let got = frames_total as f64 / rate as f64 / t0.elapsed().as_secs_f64() * 100.0;
            println!(
                "{name} pedido {} ms: SetEventHandle {set:?}, GetBufferSize {:?} ({:.1} ms), leu {got:.1}% do áudio, {gaps} buracos, {silent} pacotes marcados silêncio, {empty}/30 leituras vazias",
                dur / 10_000,
                size.as_ref().ok(),
                size.as_ref().map_or(-1.0, |s| *s as f64 / rate as f64 * 1000.0)
            );
            println!(
                "    idade do 1º e do último pacote em cada leitura (ms), pacotes: {:?}",
                old.iter().skip(5).take(4).map(|(a, b, n)| (a.round(), b.round(), n)).collect::<Vec<_>>()
            );
            let _ = client.Stop();
        };
        // SAFETY: MTA pelo `_com`. O `f` (um `WAVEFORMATEX`, `packed(1)`) é lido e entregue ao
        // `run` antes do `CoTaskMemFree`, e o `fmt` do processo é local.
        unsafe {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let dev = en.GetDefaultAudioEndpoint(eRender, eConsole).unwrap();
            let lb = AUDCLNT_STREAMFLAGS_LOOPBACK;
            for (ev, dur) in [(AUDCLNT_STREAMFLAGS_EVENTCALLBACK, 0i64), (AUDCLNT_STREAMFLAGS_EVENTCALLBACK, 2_000_000), (0, 1_000_000), (0, 2_000_000)] {
                let c: IAudioClient = dev.Activate(CLSCTX_ALL, None).unwrap();
                let f = c.GetMixFormat().unwrap();
                let rate = (*f).nSamplesPerSec;
                run(if ev != 0 { "sistema, evento" } else { "sistema, sem evento" }, &c, lb | ev, dur, f, rate);
                CoTaskMemFree(Some(f as _));
            }
            let fmt = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
                nChannels: 2,
                nSamplesPerSec: PROCESS_RATE,
                nAvgBytesPerSec: PROCESS_RATE * 8,
                nBlockAlign: 8,
                wBitsPerSample: 32,
                cbSize: 0,
            };
            let fl = lb | AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            for dur in [0i64, 1_000_000, 2_000_000] {
                run("processo, evento", &process_client(std::process::id()).unwrap(), fl, dur, &fmt, PROCESS_RATE);
            }
        }
    }

    /// Só depois de um tempo de pacotes em silêncio a leitura fica lenta; um som,
    /// ou os pacotes pararem de vir, volta ao normal na hora.
    #[test]
    fn silencio_longo_le_devagar() {
        use super::*;
        let atras = |d: Duration| Some(crate::clock::back(Instant::now(), d));
        let velho = QUIET_AFTER + Duration::from_millis(50);
        let mut q = Quiet::default();
        assert!(!q.resting());
        q.heard(Heard::Silence);
        assert!(!q.resting(), "acabou de silenciar");
        q.since = atras(velho);
        q.heard(Heard::Silence);
        assert!(q.resting(), "o começo do silêncio não é empurrado");
        // Uma leitura vazia entre pacotes é só a borda do período.
        q.heard(Heard::Nothing);
        assert!(q.resting());
        q.heard(Heard::Sound);
        assert!(!q.resting());
        // Sem pacote faz tempo: não é silêncio, e volta a esperar o evento.
        q.since = atras(velho);
        q.packet = atras(NO_PACKETS + Duration::from_millis(50));
        q.heard(Heard::Nothing);
        assert!(!q.resting(), "os pacotes pararam de vir");
        // Um Windows que nunca manda pacote sem som nunca descansa.
        let mut q = Quiet::default();
        for _ in 0..5 {
            q.heard(Heard::Nothing);
        }
        assert_eq!(q.since, None);
    }

    /// O intervalo em silêncio nunca passa da metade do buffer.
    #[test]
    fn intervalo_em_silencio_cabe_no_buffer() {
        use super::*;
        let ms = Duration::from_millis;
        assert_eq!(rest_poll(ms(200)), ms(100));
        assert_eq!(rest_poll(ms(1000)), QUIET_POLL);
        assert_eq!(rest_poll(ms(100)), ms(50));
        assert_eq!(rest_poll(ms(22)), ms(11));
    }

    use super::*;

    /// Capta 2 s só do player que o Windows diz que está tocando agora e
    /// mostra o pico do som recebido.
    /// `cargo test --release player_capture -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn player_capture() {
        use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;
        // SAFETY: primeira chamada COM desta thread de teste; sem `CoUninitialize`, vale até ela
        // acabar, depois de todos os objetos abaixo.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let m = Manager::RequestAsync().and_then(|op| op.join()).unwrap();
        let app = m.GetCurrentSession().unwrap().SourceAppUserModelId().unwrap().to_string();
        let t = Instant::now();
        let pid = process::root_of(&app);
        println!("player: {app} → pid {pid:?} ({:?})", t.elapsed());
        let st = start_process_capture(pid.unwrap()).unwrap();
        // SAFETY: o `start_process_capture` já inicializou o cliente, nesta mesma thread.
        unsafe { st.client.Start().unwrap() };
        let (mut frames, mut peak) = (0usize, 0f32);
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(20));
            // SAFETY: o cliente de captura vive na `st` até o fim do teste.
            while unsafe { st.capture.GetNextPacketSize() }.unwrap() > 0 {
                let (mut data, mut n, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                // SAFETY: as saídas são locais, e o pacote volta no `ReleaseBuffer` desta volta.
                unsafe { st.capture.GetBuffer(&mut data, &mut n, &mut flags, None, None).unwrap() };
                if flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) == 0 && !data.is_null() {
                    // SAFETY: `n` quadros estéreo de 4 bytes (o formato pedido no `Initialize`),
                    // válidos até o `ReleaseBuffer`; como bytes, sem supor alinhamento.
                    let s = unsafe { std::slice::from_raw_parts(data, n as usize * 8) };
                    peak = s.as_chunks::<4>().0.iter().fold(peak, |p, b| p.max(f32::from_le_bytes(*b).abs()));
                }
                frames += n as usize;
                // SAFETY: devolve o pacote acima, que já não é lido.
                unsafe { st.capture.ReleaseBuffer(n).unwrap() };
            }
        }
        // SAFETY: o mesmo cliente que começou acima, ainda na `st`.
        let _ = unsafe { st.client.Stop() };
        println!("quadros: {frames} (~{:.1} s), pico: {peak:.3}", frames as f32 / PROCESS_RATE as f32);
    }
}
