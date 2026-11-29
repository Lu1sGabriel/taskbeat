//! Volume da saída padrão (o mesmo do Controle Central): volume "virtual
//! principal", que vale mesmo em dispositivos sem controle de volume geral.

use super::audio::{Plain, default_output, get};
use objc2_core_audio::{AudioObjectID, AudioObjectPropertyAddress, AudioObjectSetPropertyData, kAudioDevicePropertyMute, kAudioObjectPropertyElementMain};
use std::ptr::NonNull;
use std::time::{Duration, Instant};

/// Intervalo mínimo entre gravações do volume: arrastando, o mouse manda até
/// 120 por segundo, e cada gravação vai ao dispositivo (D20).
const WRITE_GAP: Duration = Duration::from_millis(30);

/// kAudioHardwareServiceDeviceProperty_VirtualMainVolume ('vmvc').
const VIRTUAL_MAIN_VOLUME: u32 = 0x766d_7663;
/// kAudioDevicePropertyScopeOutput ('outp').
const SCOPE_OUTPUT: u32 = 0x6f75_7470;

fn addr(sel: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress { mSelector: sel, mScope: SCOPE_OUTPUT, mElement: kAudioObjectPropertyElementMain }
}

fn set<T: Plain>(dev: AudioObjectID, sel: u32, v: T) -> bool {
    let a = addr(sel);
    // SAFETY: `a` e `v` são locais e só lidos na chamada, que é síncrona; o tamanho
    // é o de `T`, e um dispositivo que sumiu (ou sem a propriedade) é só um erro.
    unsafe { AudioObjectSetPropertyData(dev, NonNull::from(&a), 0, std::ptr::null(), std::mem::size_of::<T>() as u32, NonNull::from(&v).cast()) == 0 }
}

#[derive(Default)]
pub struct Volume {
    pub level: f32,
    pub muted: bool,
    last_write: Option<Instant>,
    /// A última gravação que ainda não foi (dentro do intervalo).
    pending: Option<f32>,
}

impl Volume {
    /// Lê o volume e o mudo atuais (chamado com o card aberto).
    pub fn poll(&mut self) {
        self.flush();
        let Some(dev) = default_output() else { return };
        if let Some(v) = get(dev, addr(VIRTUAL_MAIN_VOLUME), 0f32) {
            self.level = v.clamp(0.0, 1.0);
        }
        if let Some(m) = get(dev, addr(kAudioDevicePropertyMute), 0u32) {
            self.muted = m != 0;
        }
    }

    /// Muda o volume: no máximo uma gravação a cada 30 ms. A que passa do
    /// limite fica guardada e vai no `flush` (soltar o botão, o próximo tique):
    /// a última sempre vai.
    ///
    /// `later` agenda o `flush` para o fim do intervalo, se algo ficou guardado.
    pub fn set_level(&mut self, v: f32, later: fn()) {
        if !v.is_finite() {
            return;
        }
        let v = v.clamp(0.0, 1.0);
        if self.last_write.is_some_and(|t| t.elapsed() < WRITE_GAP) {
            // O card mostra o valor já.
            self.level = v;
            if self.pending.replace(v).is_none()
                && let Ok(when) = dispatch2::DispatchTime::try_from(WRITE_GAP)
            {
                let _ = dispatch2::DispatchQueue::main().after(when, later);
            }
            return;
        }
        self.pending = None;
        self.write(v);
    }

    /// Grava o que ficou guardado.
    pub fn flush(&mut self) {
        if let Some(v) = self.pending.take() {
            self.write(v);
        }
    }

    fn write(&mut self, v: f32) {
        self.last_write = Some(Instant::now());
        if let Some(dev) = default_output() {
            if set(dev, VIRTUAL_MAIN_VOLUME, v) {
                self.level = v;
            }
            // Mexer no volume tira o mudo, como no Controle Central.
            if self.muted && v > 0.0 && set(dev, kAudioDevicePropertyMute, 0u32) {
                self.muted = false;
            }
        }
    }

    pub fn toggle_mute(&mut self) {
        self.flush();
        if let Some(dev) = default_output() {
            if set(dev, kAudioDevicePropertyMute, (!self.muted) as u32) {
                self.muted = !self.muted;
            }
        }
    }
}
