//! Análise espectral: janela de Hann + FFT real, bandas em escala logarítmica,
//! ganho automático (AGC) e suavização com "gravidade" + picos.

use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};
use std::sync::Arc;

pub const FFT_SIZE: usize = 4096;
const F_MIN: f32 = 40.0;
const F_MAX: f32 = 16_000.0;
/// Faixa dinâmica (dB) mapeada para 0..1.
const RANGE_DB: f32 = 48.0;
/// Menor referência do AGC (dBFS): limita o quanto o ruído é amplificado.
const REF_MIN_DB: f32 = -38.0;
/// Folga do topo da escala acima da referência (dB).
const HEADROOM_DB: f32 = 2.0;

/// Inclinação para compensar o espectro "rosa" da música (dB por oitava).
const TILT_DB: f32 = 3.0;

/// O maior pico (0..1) que não desenha barra nenhuma com esta sensibilidade: com
/// a referência do AGC no mínimo e a inclinação do agudo mais alto, e contando
/// que um pico `p` dá no máximo `2p` numa banda (a janela). Com 0 dB, 8e-6 (−102
/// dBFS); com +24, 5e-7 (−126). O resíduo do silêncio de um dispositivo de
/// verdade foi medido em 1e-6: um limiar fixo pela sensibilidade máxima nunca
/// descansaria nele.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn quiet_peak(sensitivity_db: f32) -> f32 {
    // Só a captura do Windows usa; a config já chega limitada, e um valor que
    // não seja número vira o mais cauteloso.
    let sens = if sensitivity_db.is_finite() { sensitivity_db } else { 24.0 };
    let floor = REF_MIN_DB + HEADROOM_DB - sens - RANGE_DB;
    let tilt = TILT_DB * (F_MAX / 1000.0).log2();
    10f32.powf((floor - tilt - 6.1) / 20.0)
}

struct Band {
    lo: f32,
    hi: f32,
    center_hz: f32,
}

pub struct Analyzer {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    window_gain: f32,
    input: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    /// Potência (módulo ao quadrado) de cada frequência: o dB sai do `log10`
    /// da potência, sem a raiz de cada uma.
    pows: Vec<f32>,
    bands: Vec<Band>,
    targets: Vec<f32>,
    dbs: Vec<f32>,
    pub values: Vec<f32>,
    pub peaks: Vec<f32>,
    peak_hold: Vec<f32>,
    /// Nível de referência do AGC (dBFS do topo da escala).
    ref_db: f32,
    sample_rate: u32,
}

impl Analyzer {
    pub fn new(bands: usize, sample_rate: u32) -> Self {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(FFT_SIZE);
        let window: Vec<f32> = (0..FFT_SIZE).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (FFT_SIZE - 1) as f32).cos()).collect();
        let window_gain = window.iter().sum::<f32>();
        let mut a = Self {
            input: fft.make_input_vec(),
            spectrum: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            pows: vec![0.0; FFT_SIZE / 2 + 1],
            fft,
            window,
            window_gain,
            bands: Vec::new(),
            targets: Vec::new(),
            dbs: Vec::new(),
            values: Vec::new(),
            peaks: Vec::new(),
            peak_hold: Vec::new(),
            ref_db: -20.0,
            sample_rate: 0,
        };
        a.configure(bands, sample_rate);
        a
    }

    pub fn configure(&mut self, count: usize, sample_rate: u32) {
        if count == self.values.len() && sample_rate == self.sample_rate {
            return;
        }
        self.sample_rate = sample_rate;
        let sr = sample_rate.max(8000) as f32;
        let fmax = F_MAX.min(sr * 0.45);
        let hz_to_bin = FFT_SIZE as f32 / sr;
        let ratio = fmax / F_MIN;
        self.bands = (0..count)
            .map(|i| {
                let f0 = F_MIN * ratio.powf(i as f32 / count as f32);
                let f1 = F_MIN * ratio.powf((i + 1) as f32 / count as f32);
                Band { lo: f0 * hz_to_bin, hi: f1 * hz_to_bin, center_hz: (f0 * f1).sqrt() }
            })
            .collect();
        self.targets = vec![0.0; count];
        self.dbs = vec![0.0; count];
        self.values = vec![0.0; count];
        self.peaks = vec![0.0; count];
        self.peak_hold = vec![0.0; count];
    }

    /// `samples` precisa ter FFT_SIZE amostras mono. `dt` em segundos.
    pub fn update(&mut self, samples: &[f32], dt: f32, sensitivity_db: f32) {
        debug_assert_eq!(samples.len(), FFT_SIZE);
        for ((dst, &s), &w) in self.input.iter_mut().zip(samples).zip(&self.window) {
            *dst = s * w;
        }
        if self.fft.process_with_scratch(&mut self.input, &mut self.spectrum, &mut self.scratch).is_err() {
            return;
        }
        // `2/window_gain` vai ao quadrado junto com o módulo (o `norm_sqr`).
        let norm = 2.0 / self.window_gain;
        let norm2 = norm * norm;
        for (m, c) in self.pows.iter_mut().zip(&self.spectrum) {
            *m = c.norm_sqr() * norm2;
        }

        // 1) Valor em dB por banda (+3 dB/oitava para compensar o espectro "rosa" da música).
        let mut frame_max_db = -200.0f32;
        let n = self.bands.len();
        let mut dbs = std::mem::take(&mut self.dbs);
        dbs.resize(n, 0.0);
        for (i, b) in self.bands.iter().enumerate() {
            // Em potência: `10·log10` (e o piso vai ao quadrado: 1e-18).
            let db = if b.hi - b.lo < 1.0 {
                // Banda mais estreita que um bin: interpola o módulo no centro
                // (duas raízes só para as poucas bandas assim; interpolar a
                // potência não daria o mesmo dB).
                let c = (b.lo + b.hi) * 0.5;
                let i0 = c.floor() as usize;
                let t = c - i0 as f32;
                let a = self.pows.get(i0).copied().unwrap_or(0.0).sqrt();
                let bb = self.pows.get(i0 + 1).copied().unwrap_or(0.0).sqrt();
                20.0 * (a + (bb - a) * t).max(1e-9).log10()
            } else {
                let i0 = b.lo.floor() as usize;
                let i1 = (b.hi.ceil() as usize).min(self.pows.len() - 1);
                10.0 * self.pows[i0..=i1].iter().copied().fold(0.0, f32::max).max(1e-18).log10()
            };
            let tilt = TILT_DB * (b.center_hz / 1000.0).log2();
            let db = db + tilt;
            dbs[i] = db;
            frame_max_db = frame_max_db.max(db);
        }

        // 2) AGC: a referência sobe rápido e desce devagar; limitada para não
        //    amplificar ruído quando está tudo quieto.
        if frame_max_db > self.ref_db {
            self.ref_db += (frame_max_db - self.ref_db) * (dt * 12.0).min(1.0);
        } else {
            self.ref_db -= 4.0 * dt;
        }
        self.ref_db = self.ref_db.clamp(REF_MIN_DB, 6.0);
        let top = self.ref_db + HEADROOM_DB - sensitivity_db;
        let floor = top - RANGE_DB;

        for (t, &db) in self.targets.iter_mut().zip(&dbs) {
            *t = ((db - floor) / RANGE_DB).clamp(0.0, 1.0).powf(1.35);
        }
        self.dbs = dbs;

        // 3) Suavização espacial leve + temporal (ataque rápido, queda com gravidade).
        let attack = (dt * 35.0).min(1.0);
        let fall = 1.9 * dt;
        for i in 0..n {
            let l = self.targets[i.saturating_sub(1)];
            let r = self.targets[(i + 1).min(n - 1)];
            let target = self.targets[i] * 0.6 + (l + r) * 0.2;
            let v = &mut self.values[i];
            if target > *v {
                *v += (target - *v) * attack;
            } else {
                *v = (*v - fall).max(target);
            }

            if *v >= self.peaks[i] {
                self.peaks[i] = *v;
                self.peak_hold[i] = 0.45;
            } else if self.peak_hold[i] > 0.0 {
                self.peak_hold[i] -= dt;
            } else {
                self.peaks[i] = (self.peaks[i] - dt * 0.8).max(*v);
            }
        }
    }

    pub fn energy(&self) -> f32 {
        self.values.iter().copied().fold(0.0, f32::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Os dB das bandas saem iguais aos da conta antiga (módulo com raiz e
    /// `20·log10`) até 0,1 dB, nas bandas estreitas (interpoladas) e nas largas.
    #[test]
    fn bandas_iguais_a_antes_ate_um_decimo_de_db() {
        for (bands, sr) in [(8usize, 48_000u32), (24, 48_000), (64, 44_100), (128, 96_000)] {
            let mut a = Analyzer::new(bands, sr);
            let s: Vec<f32> = (0..FFT_SIZE)
                .map(|i| {
                    let t = i as f32 / sr as f32;
                    let sines: f32 = [55.0f32, 110.0, 440.0, 1000.0, 5000.0, 9000.0]
                        .iter()
                        .enumerate()
                        .map(|(k, f)| (std::f32::consts::TAU * f * t).sin() * 0.3 / (1.0 + k as f32))
                        .sum();
                    // Um pouco de ruído (todos os bins têm alguma coisa).
                    let noise = ((i as f32 * 12.9898).sin() * 43_758.547).fract() * 0.01;
                    sines + noise
                })
                .collect();
            a.update(&s, 0.016, 0.0);
            let norm = 2.0 / a.window_gain;
            let mags: Vec<f32> = a.spectrum.iter().map(|c| c.norm() * norm).collect();
            for (i, b) in a.bands.iter().enumerate() {
                let mag = if b.hi - b.lo < 1.0 {
                    let c = (b.lo + b.hi) * 0.5;
                    let i0 = c.floor() as usize;
                    let t = c - i0 as f32;
                    let (x, y) = (mags.get(i0).copied().unwrap_or(0.0), mags.get(i0 + 1).copied().unwrap_or(0.0));
                    x + (y - x) * t
                } else {
                    let i0 = b.lo.floor() as usize;
                    let i1 = (b.hi.ceil() as usize).min(mags.len() - 1);
                    mags[i0..=i1].iter().copied().fold(0.0, f32::max)
                };
                let db = 20.0 * mag.max(1e-9).log10() + 3.0 * (b.center_hz / 1000.0).log2();
                assert!((db - a.dbs[i]).abs() < 0.1, "{bands} bandas, {sr} Hz, banda {i}: {db} x {}", a.dbs[i]);
            }
        }
    }

    /// O limiar de silêncio da captura fica sob o piso das barras em toda a
    /// faixa de sensibilidade que a config deixa passar.
    #[test]
    fn limiar_de_silencio_fica_sob_o_piso() {
        let limite = |v: f32| {
            let mut c = crate::config::Config { sensitivity_db: v, ..Default::default() };
            c.sanitize();
            c.sensitivity_db
        };
        // Altura da barra mais alta com o AGC já no chão.
        let altura = |amp: f32, f: f32, sens: f32| {
            let sr = 48_000;
            let mut a = Analyzer::new(64, sr);
            let s: Vec<f32> = (0..FFT_SIZE)
                .map(|i| {
                    let onda = (std::f32::consts::TAU * f * i as f32 / sr as f32).sin();
                    amp * if f > 0.0 {
                        onda
                    } else if i % 2 == 0 {
                        1.0
                    } else {
                        -1.0
                    }
                })
                .collect();
            for _ in 0..500 {
                a.update(&s, 0.016, sens);
            }
            a.values.iter().copied().fold(0.0, f32::max)
        };
        for sens in [limite(-1000.0), 0.0, limite(1000.0)] {
            let p = quiet_peak(sens);
            for f in [0.0, 60.0, 1000.0, 8000.0, 14_000.0, 15_900.0] {
                assert_eq!(altura(p, f, sens), 0.0, "{sens} dB, {f} Hz, pico {p:e}");
            }
            // Não é um teste vazio: pouco acima, aparece.
            assert!(altura(4.0 * p, 14_000.0, sens) > 0.0, "{sens} dB, pico {p:e}");
        }
        // O limiar antigo (5e-5) ficava acima do piso já no padrão.
        assert!(quiet_peak(0.0) < 5e-5);
        assert!(altura(5e-5, 14_000.0, 0.0) > 0.0);
        // E o resíduo medido num dispositivo de verdade (~1e-6) descansa no padrão.
        assert!(quiet_peak(0.0) > 2e-6);
        assert_eq!(quiet_peak(f32::NAN), quiet_peak(24.0));
    }

    /// Silêncio não dá infinito nem NaN (o piso em potência é 1e-18).
    #[test]
    fn silencio_tem_piso() {
        let mut a = Analyzer::new(24, 48_000);
        a.update(&vec![0.0; FFT_SIZE], 0.016, 0.0);
        assert!(a.dbs.iter().all(|d| d.is_finite()));
        assert!(a.values.iter().all(|v| v.is_finite()));
    }
}
