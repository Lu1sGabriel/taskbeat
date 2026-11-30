//! Fundo da tela cheia da sobreposição de letra: a capa bem desfocada, em
//! três camadas que giram e andam em círculos devagar (as cores da própria
//! capa se misturando), com uma película escura para a letra ler bem.
//!
//! O quadro é montado numa grade 12× menor que a tela (a capa reduzida a
//! 96 px e desfocada, girada e ampliada com bilinear), suavizada, e então
//! ampliada para a tela com contas inteiras (dois canais por vez num u32) e
//! um pontilhado fino (Bayer 8×8) no arredondamento: sem os degraus da grade
//! nem as faixas do escuro, a uns poucos ms por quadro.

use crate::render::{Canvas, Image, RectF};

/// Lado da capa reduzida usada nas camadas (maior: as manchas ampliadas
/// não mostram as facetas do bilinear).
const SRC: usize = 96;
/// Desfoque da capa reduzida (px dela).
const SRC_BLUR: usize = 6;
/// Quanto a grade é menor que a tela (o conteúdo é todo desfocado; com 16
/// e sem suavizar, a ampliação mostrava degraus).
const DOWN: usize = 12;

/// Pontilhado ordenado 8×8 (0..255): o arredondamento de cada pixel varia,
/// e os degradês escuros deixam de virar faixas.
const BAYER: [u32; 64] = {
    const M: [u8; 64] = [
        0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60, 28, 52, 20, 62, 30, 54, 22, 3, 35, 11, 43, 1, 33, 9, 41,
        51, 19, 59, 27, 49, 17, 57, 25, 15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21,
    ];
    let mut out = [0u32; 64];
    let mut i = 0;
    while i < 64 {
        out[i] = M[i] as u32 * 4 + 2;
        i += 1;
    }
    out
};

/// O que o fundo guarda entre os quadros. Cada janela (ou prévia) tem o seu: dois
/// tamanhos ou duas músicas ao mesmo tempo não se atrapalham. Soltar é trocar por
/// `default()`.
#[derive(Default)]
pub struct BgCache {
    /// A capa de `src` (`Some(None)`: sem capa). `None`: ainda nada.
    art: Option<Option<u64>>,
    /// Capa reduzida e desfocada (opaca), ou um degradê neutro sem capa.
    src: Vec<[f32; 3]>,
    /// A da música anterior (a troca cruza as duas).
    prev: Option<Vec<[f32; 3]>>,
    /// Grade do último quadro: tamanho (0: nenhuma), tempo e pixels.
    field: (usize, usize, u32, Vec<u32>),
    /// Linhas da grade já ampliadas na horizontal (todas: grade × largura da área).
    rows: Vec<u32>,
    /// Pontilhado de cada linha da área (y % 8), um valor por byte do pixel.
    dither: Vec<u16>,
    /// x de origem e peso (0..256) de cada coluna da área.
    xs: Vec<(u32, u32)>,
    /// Rascunhos do quadro (a grade, a suavização e a da música anterior):
    /// um quadro do fundo animado não aloca (D15).
    scratch: Scratch,
}

#[derive(Default)]
struct Scratch {
    f: Vec<[f32; 3]>,
    tmp: Vec<[f32; 3]>,
    old: Vec<u32>,
}

fn unpack(p: u32) -> [f32; 3] {
    [((p >> 16) & 0xff) as f32 / 255.0, ((p >> 8) & 0xff) as f32 / 255.0, (p & 0xff) as f32 / 255.0]
}

/// Capa a `SRC` px, desfocada; sem capa, um degradê escuro azulado.
fn source(art: Option<&Image>) -> Vec<[f32; 3]> {
    match art {
        Some(a) => {
            let small = a.resampled(crate::render::RectF::new(0.0, 0.0, a.w as f32, a.h as f32), SRC, SRC);
            let blurred = small.blurred(SRC_BLUR);
            blurred.px.iter().map(|&p| unpack(p)).collect()
        }
        None => (0..SRC * SRC)
            .map(|i| {
                let (x, y) = ((i % SRC) as f32 / SRC as f32, (i / SRC) as f32 / SRC as f32);
                [0.10 + 0.10 * x, 0.08 + 0.06 * y, 0.22 + 0.12 * (1.0 - x)]
            })
            .collect(),
    }
}

/// Amostra bilinear da capa reduzida (u, v em 0..1, presos à borda).
fn sample(src: &[[f32; 3]], u: f32, v: f32) -> [f32; 3] {
    let x = (u * SRC as f32 - 0.5).clamp(0.0, (SRC - 1) as f32);
    let y = (v * SRC as f32 - 0.5).clamp(0.0, (SRC - 1) as f32);
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(SRC - 1), (y0 + 1).min(SRC - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let p = |xx: usize, yy: usize| src[yy * SRC + xx];
    let (a, b, c, d) = (p(x0, y0), p(x1, y0), p(x0, y1), p(x1, y1));
    let mut o = [0.0; 3];
    for k in 0..3 {
        let top = a[k] + (b[k] - a[k]) * fx;
        let bot = c[k] + (d[k] - c[k]) * fx;
        o[k] = top + (bot - top) * fy;
    }
    o
}

/// Uma camada: a capa girada `rot`, com lado `size` (px da grade), centrada
/// em (cx, cy), misturada com opacidade `alpha` que some em círculo nas bordas.
struct Spin {
    cx: f32,
    cy: f32,
    size: f32,
    rot: f32,
    alpha: f32,
    /// Espelhada na horizontal.
    flip: bool,
}

/// Mistura a camada `at` no campo.
fn layer(field: &mut [[f32; 3]], lw: usize, lh: usize, src: &[[f32; 3]], at: &Spin) {
    let Spin { cx, cy, size, rot, alpha, flip } = *at;
    let (sn, cs) = rot.sin_cos();
    let half = size / 2.0;
    // Raios ao quadrado: até `r0` a camada é inteira (d ≤ 0,7); de `r1` (d ≥
    // 1,25) em diante, nada.
    let (r0, r1) = ((0.7 * half) * (0.7 * half), (1.25 * half) * (1.25 * half));
    let (x0, x1) = ((cx - half * 1.42).floor().max(0.0) as usize, ((cx + half * 1.42).ceil().max(0.0) as usize).min(lw));
    let (y0, y1) = ((cy - half * 1.42).floor().max(0.0) as usize, ((cy + half * 1.42).ceil().max(0.0) as usize).min(lh));
    for y in y0..y1 {
        for x in x0..x1 {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            // Distância ao centro (0..1 na borda do círculo inscrito): some
            // suave. Compara ao quadrado, e a raiz só no anel da suavização.
            let d2 = dx * dx + dy * dy;
            if d2 >= r1 {
                continue;
            }
            let m = if d2 <= r0 {
                alpha
            } else {
                let d = d2.sqrt() / half;
                let m = ((1.25 - d) / 0.55).clamp(0.0, 1.0);
                if m <= 0.0 {
                    continue;
                }
                m * m * (3.0 - 2.0 * m) * alpha
            };
            let u = (dx * cs + dy * sn) / size + 0.5;
            let v = (-dx * sn + dy * cs) / size + 0.5;
            let c = sample(src, if flip { 1.0 - u } else { u }, v);
            let o = &mut field[y * lw + x];
            for k in 0..3 {
                o[k] += (c[k] - o[k]) * m;
            }
        }
    }
}

/// Ângulo `t·k` reduzido a uma volta em `f64` antes de virar `f32`: o tempo
/// em tela cheia passa de dias, e um `f32` de 2^17 s (≈ 36 h) já anda em passos
/// de 15,6 ms (B15).
fn turn(t: f64, k: f64) -> f32 {
    (t * k).rem_euclid(std::f64::consts::TAU) as f32
}

/// Monta a grade do quadro no tempo `t` (s) em `out`, com os rascunhos de `s`.
fn field_into(src: &[[f32; 3]], lw: usize, lh: usize, t: f64, s: &mut Scratch, out: &mut Vec<u32>) {
    use std::f64::consts::TAU;
    let (w, h) = (lw as f32, lh as f32);
    let big = w.max(h);
    let f = &mut s.f;
    f.clear();
    f.resize(lw * lh, [0.0f32; 3]);
    // Fundo: a capa inteira cobrindo tudo, girando bem devagar.
    let a0 = turn(t, 0.035);
    let diag = (w * w + h * h).sqrt();
    let (sn, cs) = a0.sin_cos();
    let wob = turn(t, TAU / 47.0);
    let (cx, cy) = (w / 2.0 + w * 0.05 * wob.cos(), h / 2.0 + h * 0.06 * wob.sin());
    for y in 0..lh {
        for x in 0..lw {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let u = (dx * cs + dy * sn) / (diag * 1.05) + 0.5;
            let v = (-dx * sn + dy * cs) / (diag * 1.05) + 0.5;
            f[y * lw + x] = sample(src, u, v);
        }
    }
    // Três manchas da capa andando em círculos (períodos diferentes, um sentido cada).
    let orbit = |period: f64, phase: f32, rx: f32, ry: f32| {
        let a = turn(t, TAU / period) + phase;
        (w / 2.0 + rx * a.cos(), h / 2.0 + ry * a.sin())
    };
    let (x1, y1) = orbit(26.0, 0.0, w * 0.30, h * 0.30);
    layer(f, lw, lh, src, &Spin { cx: x1, cy: y1, size: big * 0.95, rot: -turn(t, 0.08), alpha: 0.85, flip: false });
    let (x2, y2) = orbit(-34.0, 2.1, w * 0.34, h * 0.26);
    layer(f, lw, lh, src, &Spin { cx: x2, cy: y2, size: big * 0.80, rot: turn(t, 0.06) + 1.3, alpha: 0.75, flip: true });
    let (x3, y3) = orbit(41.0, 4.2, w * 0.22, h * 0.34);
    layer(f, lw, lh, src, &Spin { cx: x3, cy: y3, size: big * 0.70, rot: turn(t, 0.11) + 2.6, alpha: 0.65, flip: false });
    smooth(f, &mut s.tmp, lw, lh);
    // Película: escurece (mais embaixo e nas bordas) e satura um pouco.
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    out.clear();
    out.resize(lw * lh, 0);
    for y in 0..lh {
        let vy = y as f32 / h;
        for x in 0..lw {
            let vx = x as f32 / w - 0.5;
            let c = f[y * lw + x];
            let l = 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
            let k = 0.62 - 0.20 * vy - 0.18 * vx.abs();
            let sat = |v: f32| (l + (v - l) * 1.25) * k;
            out[y * lw + x] = 0xff00_0000 | (q(sat(c[0])) << 16) | (q(sat(c[1])) << 8) | q(sat(c[2]));
        }
    }
}

/// A grade num `Vec` novo (testes e medição).
#[cfg(test)]
fn field(src: &[[f32; 3]], lw: usize, lh: usize, t: f64) -> Vec<u32> {
    let mut out = Vec::new();
    field_into(src, lw, lh, t, &mut Scratch::default(), &mut out);
    out
}

/// `out = a + (b - a) × f/256`, byte a byte, arredondado pelo pontilhado `d`
/// (um valor 0..255 por byte; o compilador faz isso em blocos de 16 bytes: é
/// a parte mais pesada, uma vez por pixel da tela).
fn blend_rows(out: &mut [u32], a: &[u32], b: &[u32], f: u32, d: &[u16]) {
    // SAFETY: u32 tem alinhamento maior que u8 e os tamanhos são exatos.
    let (o8, a8, b8) = unsafe {
        (
            std::slice::from_raw_parts_mut(out.as_mut_ptr() as *mut u8, out.len() * 4),
            std::slice::from_raw_parts(a.as_ptr() as *const u8, a.len() * 4),
            std::slice::from_raw_parts(b.as_ptr() as *const u8, b.len() * 4),
        )
    };
    let (f, g) = (f as u16, 256 - f as u16);
    // 255 × 256 + 255 cabe em u16: a soma com o pontilhado nunca estoura.
    for (((o, &x), &y), &d) in o8.iter_mut().zip(a8).zip(b8).zip(d) {
        *o = ((x as u16 * g + y as u16 * f + d) >> 8) as u8;
    }
}

/// Suaviza a grade com [1 2 1]/4 nas duas direções (tira as quinas que o
/// bilinear mostra ao ampliar muito).
fn smooth(f: &mut [[f32; 3]], tmp: &mut Vec<[f32; 3]>, lw: usize, lh: usize) {
    tmp.clear();
    tmp.resize(lw * lh, [0.0; 3]);
    for y in 0..lh {
        for x in 0..lw {
            let (l, r) = (x.saturating_sub(1), (x + 1).min(lw - 1));
            let row = y * lw;
            tmp[row + x] = std::array::from_fn(|k| (f[row + l][k] + 2.0 * f[row + x][k] + f[row + r][k]) * 0.25);
        }
    }
    for y in 0..lh {
        let (u, d) = (y.saturating_sub(1), (y + 1).min(lh - 1));
        for x in 0..lw {
            f[y * lw + x] = std::array::from_fn(|k| (tmp[u * lw + x][k] + 2.0 * tmp[y * lw + x][k] + tmp[d * lw + x][k]) * 0.25);
        }
    }
}

/// Como `lerp`, arredondando pelo pontilhado `d` (0..255) em vez de truncar.
#[inline]
fn lerp_d(a: u32, b: u32, f: u32, d: u32) -> u32 {
    let g = 256 - f;
    let d2 = d * 0x0001_0001;
    let rb = ((((a & 0x00ff_00ff) * g + (b & 0x00ff_00ff) * f) + d2) >> 8) & 0x00ff_00ff;
    let ag = ((((a >> 8) & 0x00ff_00ff) * g + ((b >> 8) & 0x00ff_00ff) * f) + d2) & 0xff00_ff00;
    rb | ag
}

/// Mistura dois pixels opacos com peso `f` (0..256) para `b`.
#[inline]
fn lerp(a: u32, b: u32, f: u32) -> u32 {
    let g = 256 - f;
    let rb = (((a & 0x00ff_00ff) * g + (b & 0x00ff_00ff) * f) >> 8) & 0x00ff_00ff;
    let ag = (((a >> 8) & 0x00ff_00ff) * g + ((b >> 8) & 0x00ff_00ff) * f) & 0xff00_ff00;
    rb | ag
}

impl BgCache {
    /// Deixa prontas as linhas ampliadas de uma área de `w`×`h` px no tempo `t`.
    fn prepare(&mut self, w: usize, h: usize, art: Option<&Image>, t: f64, mix: f32) {
        let (lw, lh) = grid(w, h);
        // Tempo em passos de 1/120 s (quadros iguais não refazem a grade).
        let tk = ((t * 120.0) as u32) ^ (((mix.clamp(0.0, 1.0) * 255.0) as u32) << 24);
        let id = art.map(|a| a.id);
        if self.art != Some(id) {
            let old = std::mem::replace(&mut self.src, source(art));
            self.prev = self.art.is_some().then_some(old);
            self.art = Some(id);
            // A grade é de outra música (os buffers ficam).
            self.field.0 = 0;
        }
        if mix >= 1.0 {
            self.prev = None;
        }
        if self.field.0 != lw || self.field.1 != lh || self.field.2 != tk {
            let mut f = std::mem::take(&mut self.field.3);
            field_into(&self.src, lw, lh, t, &mut self.scratch, &mut f);
            if let Some(p) = self.prev.as_ref().filter(|_| mix < 1.0) {
                let mut old = std::mem::take(&mut self.scratch.old);
                field_into(p, lw, lh, t, &mut self.scratch, &mut old);
                let k = (mix.clamp(0.0, 1.0) * 256.0) as u32;
                for (n, &o) in f.iter_mut().zip(&old) {
                    *n = lerp(o, *n, k);
                }
                self.scratch.old = old;
            }
            self.field = (lw, lh, tk, f);
            self.rows.clear();
        }
        if self.xs.len() != w {
            self.xs.clear();
            self.xs.extend((0..w).map(|x| {
                let u = ((x as f32 + 0.5) * lw as f32 / w as f32 - 0.5).clamp(0.0, (lw - 1) as f32);
                (u as u32, ((u - u.floor()) * 256.0) as u32)
            }));
            // Pontilhado por linha (y % 8) e por byte: os três canais juntos.
            self.dither.clear();
            self.dither.extend((0..8 * w * 4).map(|i| BAYER[(i / (w * 4)) * 8 + (i / 4) % 8] as u16));
            self.rows.clear();
        }
        // Grade ampliada na horizontal (uma vez por quadro do fundo).
        if self.rows.len() != lh * w {
            self.rows.resize(lh * w, 0);
            let grid = &self.field.3;
            for r in 0..lh {
                let src = &grid[r * lw..(r + 1) * lw];
                let bayer = &BAYER[(r & 7) * 8..(r & 7) * 8 + 8];
                for (x, (o, &(x0, fx))) in self.rows[r * w..(r + 1) * w].iter_mut().zip(self.xs.iter()).enumerate() {
                    let x0 = x0 as usize;
                    *o = lerp_d(src[x0], src[(x0 + 1).min(lw - 1)], fx, bayer[x & 7]);
                }
            }
        }
    }

    /// Pixels `x..x + out.len()` da linha `y` da área preparada (`h` linhas).
    fn row(&self, y: usize, x: usize, h: usize, out: &mut [u32]) {
        let (w, lh, n) = (self.xs.len(), self.field.1, out.len());
        let v = ((y as f32 + 0.5) * lh as f32 / h as f32 - 0.5).clamp(0.0, (lh - 1) as f32);
        let (r0, fy) = (v as usize, ((v - v.floor()) * 256.0) as u32);
        let r1 = (r0 + 1).min(lh - 1);
        let (a, b) = (&self.rows[r0 * w + x..][..n], &self.rows[r1 * w + x..][..n]);
        let d = &self.dither[((y & 7) * w + x) * 4..][..n * 4];
        blend_rows(out, a, b, if r0 == r1 { 0 } else { fy }, d);
    }
}

/// Tamanho da grade de uma área de `w`×`h` px.
fn grid(w: usize, h: usize) -> (usize, usize) {
    (w.div_ceil(DOWN).max(8), h.div_ceil(DOWN).max(8))
}

/// Pinta o fundo na tela toda (opaco). `t`: tempo da animação (`None`:
/// parado no começo). `mix` (0..1): troca de música em andamento, da capa
/// anterior para a atual.
pub fn fill(cv: &mut Canvas, art: Option<&Image>, t: Option<f64>, mix: f32, c: &mut BgCache) {
    fill_rect(cv, RectF::new(0.0, 0.0, cv.w as f32, cv.h as f32), 0.0, art, t.unwrap_or(0.0), mix, c);
}

/// Pinta o fundo no retângulo `r` (opaco por dentro, com os cantos de raio
/// `radius`), sem sair do recorte. A animação é a da área inteira de `r`,
/// mesmo com só um pedaço dela à mostra.
pub fn fill_rect(cv: &mut Canvas, r: RectF, radius: f32, art: Option<&Image>, t: f64, mix: f32, c: &mut BgCache) {
    let (x0, y0) = (r.x.floor(), r.y.floor());
    let (w, h) = ((r.right().ceil() - x0) as usize, (r.bottom().ceil() - y0) as usize);
    // Vazio, sem tamanho (NaN, infinito) ou tudo fora do recorte: nada a preparar.
    let sized = r.w > 0.0 && r.h > 0.0 && r.right().is_finite() && r.bottom().is_finite();
    if w == 0 || h == 0 || !sized || cv.clip_rect().intersect(r).is_empty() {
        return;
    }
    c.prepare(w, h, art, t, mix);
    let whole = (x0, y0) == (0.0, 0.0) && (w, h) == (cv.w, cv.h) && (r.w, r.h) == (w as f32, h as f32);
    if whole && radius <= 0.0 && cv.clip_rect() == r {
        // A tela toda: linha por linha, sem conta de borda.
        for y in 0..h {
            c.row(y, 0, h, cv.row_mut(y));
        }
        return;
    }
    cv.fill_rrect_rows(r, radius, |y, x, out| c.row((y as f32 - y0) as usize, (x as f32 - x0) as usize, h, out));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ampliação com fração e pontilhado: um degradê escuro de 1 nível
    /// vira uma mistura dos dois níveis vizinhos (sem faixa dura), e os
    /// extremos ficam exatos.
    #[test]
    fn ampliacao_sem_faixas() {
        let d: Vec<u16> = (0..32).map(|i| BAYER[(i / 4) % 8] as u16).collect();
        let (a, b) = (vec![0xff0a_0a0au32; 8], vec![0xff0b_0b0bu32; 8]);
        let mut out = vec![0u32; 8];
        blend_rows(&mut out, &a, &b, 128, &d);
        let lv: Vec<u32> = out.iter().map(|p| p & 0xff).collect();
        assert!(lv.contains(&10) && lv.contains(&11), "{lv:?}");
        assert!(out.iter().all(|p| p >> 24 == 0xff));
        let white = vec![0xffff_ffffu32; 8];
        blend_rows(&mut out, &white, &white, 0, &d);
        assert!(out.iter().all(|&p| p == 0xffff_ffff));
        let black = vec![0xff00_0000u32; 8];
        blend_rows(&mut out, &black, &black, 0, &d);
        assert!(out.iter().all(|&p| p == 0xff00_0000));
    }

    #[test]
    fn mistura_com_pontilhado() {
        // Sem estourar nos extremos; no meio de 10 e 11, dá 10 ou 11 conforme o pontilhado.
        assert_eq!(lerp_d(0xffff_ffff, 0xffff_ffff, 128, 254), 0xffff_ffff);
        assert_eq!(lerp_d(0xff00_0000, 0xff00_0000, 128, 254), 0xff00_0000);
        let lv: Vec<u32> = (0..8).map(|i| lerp_d(0xff0a_0a0a, 0xff0b_0b0b, 128, BAYER[i]) & 0xff).collect();
        assert!(lv.contains(&10) && lv.contains(&11), "{lv:?}");
    }

    #[test]
    fn mistura_inteira() {
        assert_eq!(lerp(0xff00_0000, 0xffff_ffff, 0), 0xff00_0000);
        assert_eq!(lerp(0xff00_0000, 0xffff_ffff, 256) & 0x00ff_ffff, 0x00ff_ffff);
        let m = lerp(0xff00_0000, 0xffff_ffff, 128);
        assert_eq!(m >> 24, 0xff);
        assert!(((m >> 16) & 0xff).abs_diff(0x80) <= 1);
    }

    /// Mede o custo de um quadro do fundo em 2560×1440 (rode em release):
    /// `cargo test --release fundo_custo -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn fundo_custo() {
        let art = crate::ui::sample_media().art.unwrap();
        let (w, h) = (2560, 1440);
        let mut px = vec![0u32; w * h];
        let mut cv = Canvas::new(w, h, &mut px);
        let c = &mut BgCache::default();
        fill(&mut cv, Some(&art), Some(0.0), 1.0, c);
        let n = 30;
        let t0 = std::time::Instant::now();
        for i in 0..n {
            fill(&mut cv, Some(&art), Some(i as f64 / 24.0), 1.0, c);
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0 / n as f64;
        println!("fundo animado 2560x1440: {ms:.2} ms por quadro");
        let src = source(Some(&art));
        let t1 = std::time::Instant::now();
        for i in 0..n {
            std::hint::black_box(field(&src, w.div_ceil(DOWN), h.div_ceil(DOWN), i as f64 / 24.0));
        }
        println!("  só a grade: {:.2} ms", t1.elapsed().as_secs_f64() * 1000.0 / n as f64);
        let t2 = std::time::Instant::now();
        for _ in 0..n {
            fill(&mut cv, Some(&art), Some(5.0), 1.0, c);
        }
        println!("  só a ampliação: {:.2} ms", t2.elapsed().as_secs_f64() * 1000.0 / n as f64);
    }

    fn hash(px: &[u32]) -> u64 {
        px.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, p| (h ^ *p as u64).wrapping_mul(0x100_0000_01b3))
    }

    /// Uma segunda capa, para a troca de música.
    fn other_art() -> Image {
        let n = 300;
        let px = (0..n * n)
            .map(|i| {
                let (x, y) = ((i % n) as u32, (i / n) as u32);
                0xff00_0000 | ((x * 255 / 299) << 16) | ((y * 255 / 299) << 8) | ((x * 7 + y * 3) & 0xff)
            })
            .collect();
        Image::new(n, n, px)
    }

    /// O `fill` de tela inteira, pixel a pixel como antes do `fill_rect`: os hashes
    /// foram gravados com o código anterior (`4926885`). Só no Windows, porque o
    /// seno da biblioteca do sistema muda o último bit de um sistema para o outro.
    #[cfg(windows)]
    #[test]
    fn fundo_igual_ao_de_antes() {
        const GOLD: &[u64] = &[
            0x1e33_e06f_ecb5_0fad,
            0xceb9_fd3a_9645_d83c,
            0xe875_dc6e_1adf_f8bf,
            0xf91c_a1b0_5185_c2b5,
            0x0e27_a67d_26f1_1c39,
            0x3e9c_547b_efe6_ffd0,
            0x0c55_9de6_b5d7_6ab9,
            0x1ec9_d3ee_1143_a393,
            0x6512_4b14_90bb_a945,
            0x2500_bf90_93f2_b464,
            0x14f3_e88a_8f0c_51c2,
            0x566f_99a1_d61d_802c,
            0x751d_8002_0570_078f,
            0x560a_7dce_b937_ead1,
            0x24ef_9c04_6f88_7fcd,
            0x3e68_ca59_1629_1d41,
            0xce1b_3b9a_e336_5d02,
            0x4b4b_1bb6_fc1e_3abd,
        ];
        let (a, b) = (crate::ui::sample_media().art.unwrap(), other_art());
        let mut got = Vec::new();
        for (w, h) in [(640usize, 360usize), (1280, 721), (333, 777)] {
            let mut px = vec![0u32; w * h];
            for mix in [0.0f32, 0.37, 1.0] {
                for art in [Some(&*a), None] {
                    let c = &mut BgCache::default();
                    let mut cv = Canvas::new(w, h, &mut px);
                    // A música, parada e andando; a troca para a outra e a volta.
                    fill(&mut cv, art, None, 1.0, c);
                    let mut acc = hash(cv.row_mut(h - 1));
                    fill(&mut cv, art, Some(12.34), mix, c);
                    acc = acc.rotate_left(7) ^ hash(&px);
                    let mut cv = Canvas::new(w, h, &mut px);
                    fill(&mut cv, Some(&b), Some(12.4), mix, c);
                    acc = acc.rotate_left(7) ^ hash(&px);
                    let mut cv = Canvas::new(w, h, &mut px);
                    fill(&mut cv, art, Some(90_000.5), mix, c);
                    acc = acc.rotate_left(7) ^ hash(&px);
                    got.push(acc);
                }
            }
        }
        assert_eq!(got, GOLD, "{got:#x?}");
    }

    /// Duas janelas, cada uma com o seu cache, desenhando intercaladas: cada uma
    /// sai igual a quando desenha sozinha (tamanho, música, tempo e troca próprios).
    #[test]
    fn caches_intercalados_nao_se_misturam() {
        let (a, b) = (crate::ui::sample_media().art.unwrap(), other_art());
        let frame = |c: &mut BgCache, (w, h): (usize, usize), art: &Image, t: f64, mix: f32| {
            let mut px = vec![0u32; w * h];
            fill(&mut Canvas::new(w, h, &mut px), Some(art), Some(t), mix, c);
            hash(&px)
        };
        // (tamanho, a segunda música?, tempo, mistura) de cada janela.
        let one = [(false, 0.0, 1.0), (false, 1.0, 1.0), (true, 1.1, 0.2), (true, 1.2, 0.8), (true, 2.0, 1.0)];
        let two = [(true, 50.0, 1.0), (true, 50.5, 1.0), (true, 51.0, 1.0), (false, 51.1, 0.5), (false, 52.0, 1.0)];
        let art = |second: bool| if second { &b } else { &*a };
        let (s1, s2) = ((320, 200), (320, 181));
        let alone = |size, steps: &[(bool, f64, f32)]| {
            let mut c = BgCache::default();
            steps.iter().map(|&(k, t, m)| frame(&mut c, size, art(k), t, m)).collect::<Vec<_>>()
        };
        let (want1, want2) = (alone(s1, &one), alone(s2, &two));
        let (mut c1, mut c2) = Default::default();
        for i in 0..one.len() {
            assert_eq!(frame(&mut c1, s1, art(one[i].0), one[i].1, one[i].2), want1[i], "janela 1, quadro {i}");
            assert_eq!(frame(&mut c2, s2, art(two[i].0), two[i].1, two[i].2), want2[i], "janela 2, quadro {i}");
        }
        // A troca de música reaproveita os buffers e não deixa rastro da anterior.
        let fresh = frame(&mut BgCache::default(), s1, art(false), 9.0, 1.0);
        assert_eq!(frame(&mut c1, s1, art(false), 9.0, 1.0), fresh);
        assert_eq!(frame(&mut c1, s2, art(false), 9.0, 1.0), frame(&mut BgCache::default(), s2, art(false), 9.0, 1.0));
    }

    /// O segundo quadro do fundo não aloca nada, nem na tela toda nem num
    /// retângulo com cantos, e nem no meio da troca de música (depois do primeiro).
    #[test]
    fn fundo_nao_aloca_no_segundo_quadro() {
        let (a, b) = (crate::ui::sample_media().art.unwrap(), other_art());
        let mut px = vec![0u32; 400 * 240];
        let mut cv = Canvas::new(400, 240, &mut px);
        let r = RectF::new(10.5, 8.0, 300.0, 150.25);
        for rounded in [false, true] {
            let mut c = BgCache::default();
            let mut draw = |art: &Image, t: f64, mix: f32| {
                crate::alloc_count::count(|| match rounded {
                    true => fill_rect(&mut cv, r, 14.0, Some(art), t, mix, &mut c),
                    false => fill(&mut cv, Some(art), Some(t), mix, &mut c),
                })
                .1
            };
            draw(&a, 0.0, 1.0);
            assert_eq!(draw(&a, 1.0, 1.0), 0);
            draw(&b, 1.1, 0.3);
            assert_eq!(draw(&b, 1.2, 0.4), 0);
        }
    }

    /// O retângulo com cantos: dentro, os mesmos pixels do fundo daquele tamanho;
    /// fora dele e do recorte, nada muda.
    #[test]
    fn retangulo_respeita_cantos_e_recorte() {
        let art = crate::ui::sample_media().art.unwrap();
        const BACK: u32 = 0xff12_3456;
        let (w, h) = (200usize, 120usize);
        let (rw, rh) = (90usize, 60usize);
        let mut alone = vec![0u32; rw * rh];
        fill(&mut Canvas::new(rw, rh, &mut alone), Some(&art), Some(3.0), 1.0, &mut BgCache::default());
        let full = RectF::new(0.0, 0.0, w as f32, h as f32);
        for (rx, ry, radius, clip) in [
            (40i32, 30i32, 0.0f32, full),
            (40, 30, 16.0, full),
            (40, 30, 16.0, RectF::new(50.0, 35.0, 60.0, 20.0)),
            (-30, -20, 8.0, full),
            (150, 90, 8.0, full),
            (500, 500, 8.0, full),
            (40, 30, 8.0, RectF::new(0.0, 0.0, 10.0, 10.0)),
        ] {
            let mut px = vec![BACK; w * h];
            let mut cv = Canvas::new(w, h, &mut px);
            cv.set_clip(clip);
            let clip = cv.clip_rect();
            fill_rect(&mut cv, RectF::new(rx as f32, ry as f32, rw as f32, rh as f32), radius, Some(&art), 3.0, 1.0, &mut BgCache::default());
            for y in 0..h {
                for x in 0..w {
                    let (lx, ly) = (x as i32 - rx, y as i32 - ry);
                    let inside = lx >= 0 && ly >= 0 && (lx as usize) < rw && (ly as usize) < rh;
                    let got = px[y * w + x];
                    if !inside || !clip.contains(x as f32 + 0.5, y as f32 + 0.5) {
                        assert_eq!(got, BACK, "escreveu fora em ({x},{y}) de {rx},{ry}");
                        continue;
                    }
                    // Longe dos cantos: o pixel do fundo, sem mistura.
                    let corner = |v: i32, n: usize| (v as f32) < radius || v as f32 >= n as f32 - radius;
                    if !(corner(lx, rw) && corner(ly, rh)) {
                        assert_eq!(got, alone[ly as usize * rw + lx as usize], "({x},{y}) de {rx},{ry}");
                    } else if (lx, ly) == (0, 0) && radius > 4.0 {
                        assert_eq!(got, BACK, "o canto não foi cortado");
                    }
                }
            }
        }
        // Bordas em fração de pixel: cobertura parcial, e ainda dentro do retângulo.
        let mut px = vec![BACK; w * h];
        fill_rect(&mut Canvas::new(w, h, &mut px), RectF::new(10.5, 10.5, 20.0, 20.0), 0.0, Some(&art), 3.0, 1.0, &mut BgCache::default());
        assert!(px[15 * w + 10] != BACK && px[15 * w + 9] == BACK && px[15 * w + 30] != BACK && px[15 * w + 31] == BACK);
        // Retângulos impossíveis não desenham nem alocam à toa.
        for bad in [
            RectF::new(0.0, 0.0, 0.0, 10.0),
            RectF::new(0.0, 0.0, -5.0, 10.0),
            RectF::new(f32::NAN, 0.0, 10.0, 10.0),
            RectF::new(0.0, 0.0, f32::INFINITY, 10.0),
        ] {
            let mut px = vec![BACK; 16 * 16];
            let mut c = BgCache::default();
            fill_rect(&mut Canvas::new(16, 16, &mut px), bad, 4.0, Some(&art), 3.0, 1.0, &mut c);
            assert!(px.iter().all(|&p| p == BACK) && c.rows.is_empty(), "{bad:?}");
        }
    }

    /// O ângulo de um tempo de dias continua andando em passos finos (B15).
    #[test]
    fn angulo_de_tempo_longo_nao_engasga() {
        let dias = 5.0 * 86_400.0;
        let a = turn(dias, 0.11);
        let b = turn(dias + 1.0 / 60.0, 0.11);
        let passo = (b - a).rem_euclid(std::f32::consts::TAU);
        assert!((passo - 0.11 / 60.0).abs() < 1e-5, "{passo}");
        assert!((0.0..std::f32::consts::TAU).contains(&turn(-3.0, 0.5)));
    }
}
