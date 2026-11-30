//! Renderização por software em um buffer BGRA pré-multiplicado (formato que o
//! `UpdateLayeredWindow` espera). Tudo com anti-aliasing via SDF.

use crate::config::{Palette, Style};

pub type Rgb = [f32; 3];

/// Imagem BGRA pré-multiplicada (capa do álbum, ícone do app).
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
    /// Cor média (0..1).
    pub avg: Rgb,
    /// Cor mais "viva" da imagem (para tingir cards e botões com a cor da capa).
    pub vibrant: Rgb,
    /// Versões reduzidas pela metade, criadas na primeira vez que a imagem é
    /// desenhada bem menor: reduzir direto com bilinear serrilha (aliasing).
    pub mips: std::sync::OnceLock<Vec<Image>>,
    /// Reduções exatas já feitas (recorte + tamanho), as mais recentes primeiro.
    pub sized: std::sync::Mutex<Vec<(SizedKey, std::sync::Arc<Image>)>>,
    /// Identidade única (chave dos caches de desenho). O endereço não serve:
    /// uma capa nova pode reaproveitar o de uma já liberada e herdar o
    /// desfoque ou a camada da antiga.
    pub id: u64,
}

/// Próxima identidade de imagem (nunca se repete).
fn next_image_id() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Recorte da origem (bits dos `f32`) e tamanho de destino de uma redução.
pub type SizedKey = [u32; 6];

/// Reduções guardadas por imagem (widget, card, notch e prévias usam tamanhos diferentes).
const SIZED_KEEP: usize = 4;

/// Pesos da média de área numa dimensão, num array só (sem um `Vec` por pixel
/// de destino): de cada pixel de destino, o primeiro pixel de origem que ele
/// cobre e o peso de cada um a partir dele.
#[derive(Default)]
struct AreaWeights {
    /// (primeiro pixel de origem, início do trecho em `w`).
    at: Vec<(usize, usize)>,
    w: Vec<f32>,
}

impl AreaWeights {
    /// Refaz os pesos no lugar (os buffers servem à próxima redução).
    fn fill(&mut self, start: f32, len: f32, n: usize, max: usize) {
        self.at.clear();
        self.w.clear();
        let step = len / n as f32;
        for i in 0..n {
            let a = (start + i as f32 * step).clamp(0.0, max as f32);
            let b = (a + step).clamp(0.0, max as f32);
            let first = (a.floor() as usize).min(max - 1);
            let last = (b.ceil() as usize).clamp(first + 1, max);
            let s0 = self.w.len();
            self.w.extend((first..last).map(|j| (((j + 1) as f32).min(b) - (j as f32).max(a)).max(0.0)));
            let sum: f32 = self.w[s0..].iter().sum();
            if sum > 0.0 {
                self.w[s0..].iter_mut().for_each(|v| *v /= sum);
            } else {
                self.w.truncate(s0);
                self.w.push(1.0);
            }
            self.at.push((first, s0));
        }
    }

    /// (primeiro pixel de origem, pesos) do pixel de destino `i`.
    fn get(&self, i: usize) -> (usize, &[f32]) {
        let (first, s0) = self.at[i];
        let end = self.at.get(i + 1).map_or(self.w.len(), |n| n.1);
        (first, &self.w[s0..end])
    }
}

thread_local! {
    /// Rascunhos do `resampled`: os pesos das duas dimensões e a passada horizontal.
    static RESAMPLE: std::cell::RefCell<(AreaWeights, AreaWeights, Vec<[f32; 4]>)> = std::cell::RefCell::new(Default::default());
}

pub(crate) fn rgb_to_hsv(c: Rgb) -> (f32, f32, f32) {
    let max = c[0].max(c[1]).max(c[2]);
    let min = c[0].min(c[1]).min(c[2]);
    let d = max - min;
    let h = if d <= 1e-6 {
        0.0
    } else if max == c[0] {
        60.0 * (((c[1] - c[2]) / d).rem_euclid(6.0))
    } else if max == c[1] {
        60.0 * ((c[2] - c[0]) / d + 2.0)
    } else {
        60.0 * ((c[0] - c[1]) / d + 4.0)
    };
    let s = if max <= 1e-6 { 0.0 } else { d / max };
    (h, s, max)
}

impl Image {
    pub fn new(w: usize, h: usize, px: Vec<u32>) -> Self {
        let (mut r, mut g, mut b, mut a) = (0f64, 0f64, 0f64, 0f64);
        // 18 faixas de matiz, pesadas por saturação² × brilho.
        let mut bins = [[0f64; 4]; 18];
        for p in &px {
            let pa = ((p >> 24) & 0xff) as f64;
            let pr = ((p >> 16) & 0xff) as f64;
            let pg = ((p >> 8) & 0xff) as f64;
            let pb = (p & 0xff) as f64;
            r += pr;
            g += pg;
            b += pb;
            a += pa;
            if pa < 128.0 {
                continue;
            }
            let c = [(pr / pa) as f32, (pg / pa) as f32, (pb / pa) as f32];
            let (hh, s, v) = rgb_to_hsv(c);
            if s > 0.25 && v > 0.22 {
                let wgt = (s * s * v) as f64;
                let bin = &mut bins[((hh / 20.0) as usize).min(17)];
                bin[0] += c[0] as f64 * wgt;
                bin[1] += c[1] as f64 * wgt;
                bin[2] += c[2] as f64 * wgt;
                bin[3] += wgt;
            }
        }
        let avg = if a > 0.0 { [(r / a) as f32, (g / a) as f32, (b / a) as f32] } else { [0.5; 3] };
        let best = bins.iter().max_by(|x, y| x[3].total_cmp(&y[3])).unwrap();
        let vibrant = if best[3] > (w * h) as f64 * 0.004 { [(best[0] / best[3]) as f32, (best[1] / best[3]) as f32, (best[2] / best[3]) as f32] } else { avg };
        Self { w, h, px, avg, vibrant, mips: Default::default(), sized: Default::default(), id: next_image_id() }
    }

    /// Imagem já pré-multiplicada, sem análise de cor.
    pub fn plain(w: usize, h: usize, px: Vec<u32>) -> Self {
        Self { w, h, px, avg: [0.0; 3], vibrant: [0.0; 3], mips: Default::default(), sized: Default::default(), id: next_image_id() }
    }

    /// O recorte `src` reduzido para `tw`×`th` por média de área: cada pixel
    /// novo é a média exata dos pixels que ele cobre. É a redução mais nítida
    /// sem serrilhar (melhor que mipmap + bilinear, que borra um pouco).
    /// Guardada: os quadros seguintes do mesmo tamanho só copiam.
    pub fn resampled(&self, src: RectF, tw: usize, th: usize) -> std::sync::Arc<Image> {
        let key: SizedKey = [src.x.to_bits(), src.y.to_bits(), src.w.to_bits(), src.h.to_bits(), tw as u32, th as u32];
        let mut cache = self.sized.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(i) = cache.iter().position(|(k, _)| *k == key) {
            let hit = cache.remove(i);
            let img = hit.1.clone();
            cache.insert(0, hit);
            return img;
        }
        let mut px = vec![0u32; tw * th];
        RESAMPLE.with_borrow_mut(|(xs, ys, rows)| {
            xs.fill(src.x, src.w, tw, self.w);
            ys.fill(src.y, src.h, th, self.h);
            let y_lo = if th > 0 { ys.get(0).0 } else { 0 };
            let y_hi = if th > 0 {
                let (y, w) = ys.get(th - 1);
                (y + w.len()).min(self.h)
            } else {
                0
            };
            // Horizontal (só as linhas usadas), depois vertical.
            rows.clear();
            rows.resize(tw * y_hi.saturating_sub(y_lo), [0f32; 4]);
            for y in y_lo..y_hi {
                let row = &self.px[y * self.w..(y + 1) * self.w];
                let out = &mut rows[(y - y_lo) * tw..(y - y_lo + 1) * tw];
                for (i, o) in out.iter_mut().enumerate() {
                    let (x0, wts) = xs.get(i);
                    let mut acc = [0f32; 4];
                    for (k, wt) in wts.iter().enumerate() {
                        let p = unpack(row[x0 + k]);
                        for c in 0..4 {
                            acc[c] += p[c] * wt;
                        }
                    }
                    *o = acc;
                }
            }
            for j in 0..th {
                let (y0, wts) = ys.get(j);
                for i in 0..tw {
                    let mut acc = [0f32; 4];
                    for (k, wt) in wts.iter().enumerate() {
                        let p = rows[(y0 + k - y_lo) * tw + i];
                        for c in 0..4 {
                            acc[c] += p[c] * wt;
                        }
                    }
                    let q = |v: f32| (v + 0.5).clamp(0.0, 255.0) as u32;
                    px[j * tw + i] = (q(acc[3]) << 24) | (q(acc[0]) << 16) | (q(acc[1]) << 8) | q(acc[2]);
                }
            }
        });
        let img = std::sync::Arc::new(Image::plain(tw, th, px));
        cache.insert(0, (key, img.clone()));
        cache.truncate(SIZED_KEEP);
        img
    }

    /// Nível `level` da pirâmide (1 = metade, 2 = um quarto...), limitado ao menor disponível.
    pub fn mip(&self, level: usize) -> &Image {
        if level == 0 {
            return self;
        }
        let mips = self.mips.get_or_init(|| {
            let mut out: Vec<Image> = Vec::new();
            let (mut w, mut h) = (self.w, self.h);
            while w >= 8 && h >= 8 {
                let src = out.last().map(|m| &m.px).unwrap_or(&self.px);
                let (nw, nh) = (w / 2, h / 2);
                let mut px = vec![0u32; nw * nh];
                for y in 0..nh {
                    for x in 0..nw {
                        let mut acc = [0u32; 4];
                        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                            let p = src[(2 * y + dy) * w + 2 * x + dx];
                            for (k, a) in acc.iter_mut().enumerate() {
                                *a += (p >> (8 * k)) & 0xff;
                            }
                        }
                        px[y * nw + x] = acc.iter().enumerate().fold(0u32, |o, (k, a)| o | (((a + 2) / 4) << (8 * k)));
                    }
                }
                out.push(Image::plain(nw, nh, px));
                (w, h) = (nw, nh);
            }
            out
        });
        mips.get(level - 1).or(mips.last()).unwrap_or(self)
    }

    /// Desfoque gaussiano aproximado (3 passadas de box blur separável), com
    /// soma deslizante: o custo não depende do raio. Em inteiro, com 8 bits
    /// fracionários entre as passadas (o resultado fica a ±1 por canal do
    /// cálculo em `f32`; ver o teste).
    pub fn blurred(&self, radius: usize) -> Image {
        let (w, h) = (self.w, self.h);
        let r = radius.max(1);
        let done =
            |px: Vec<u32>| Image { w, h, px, avg: self.avg, vibrant: self.vibrant, mips: Default::default(), sized: Default::default(), id: next_image_id() };
        if w == 0 || h == 0 {
            return done(Vec::new());
        }
        // Canal em 8.8 (0..65280): BGRA na ordem dos bytes do `u32`.
        let mut a: Vec<[u16; 4]> = self.px.iter().map(|&p| p.to_le_bytes().map(|b| (b as u16) << 8)).collect();
        let mut b = vec![[0u16; 4]; w * h];
        let n = (2 * r + 1) as u64;
        // Divisão por `n` como multiplicação (o erro é menor que 1/256 de nível).
        let mul = (1u64 << 40) / n + 1;
        let half = n / 2;
        let div = |s: u32| (((s as u64 + half) * mul) >> 40) as u16;
        let mut acc = vec![[0u32; 4]; w];
        for _ in 0..3 {
            for y in 0..h {
                let row = &a[y * w..(y + 1) * w];
                let out = &mut b[y * w..(y + 1) * w];
                // Janela do primeiro pixel (a borda se repete).
                let mut sum = [0u32; 4];
                for c in 0..4 {
                    sum[c] = (r as u32 + 1) * row[0][c] as u32;
                }
                for k in 1..=r {
                    let p = row[k.min(w - 1)];
                    for c in 0..4 {
                        sum[c] += p[c] as u32;
                    }
                }
                for x in 0..w {
                    out[x] = sum.map(div);
                    let (add, sub) = (row[(x + r + 1).min(w - 1)], row[x.saturating_sub(r)]);
                    for c in 0..4 {
                        sum[c] = sum[c] + add[c] as u32 - sub[c] as u32;
                    }
                }
            }
            // Vertical, linha por linha (a soma de cada coluna anda junto).
            for (x, s) in acc.iter_mut().enumerate() {
                let p0 = b[x];
                *s = p0.map(|v| (r as u32 + 1) * v as u32);
            }
            for k in 1..=r {
                let row = &b[k.min(h - 1) * w..(k.min(h - 1) + 1) * w];
                for (s, p) in acc.iter_mut().zip(row) {
                    for c in 0..4 {
                        s[c] += p[c] as u32;
                    }
                }
            }
            for y in 0..h {
                let (add, sub) = ((y + r + 1).min(h - 1), y.saturating_sub(r));
                let out = &mut a[y * w..(y + 1) * w];
                for x in 0..w {
                    out[x] = acc[x].map(div);
                }
                let (add, sub) = (&b[add * w..(add + 1) * w], &b[sub * w..(sub + 1) * w]);
                for ((s, p), q) in acc.iter_mut().zip(add).zip(sub) {
                    for c in 0..4 {
                        s[c] = s[c] + p[c] as u32 - q[c] as u32;
                    }
                }
            }
        }
        done(a.iter().map(|c| u32::from_le_bytes(c.map(|v| (v >> 8) as u8))).collect())
    }
}

/// Fundo do acrílico: pega a área `rect` de `px` (pode passar das bordas: a
/// borda se repete) com folga para o desfoque, reduz, desfoca com raio ~`blur`
/// pixels e realça um pouco a saturação, como o acrílico do Fluent. Devolve só
/// a área de `rect`, em resolução menor (o desfoque esconde a ampliação).
#[cfg(any(windows, target_os = "macos"))]
pub fn acrylic_backdrop(px: &[u32], w: usize, h: usize, rect: RectF, blur: f32) -> Image {
    if w == 0 || h == 0 || px.len() < w * h {
        return Image::plain(1, 1, vec![0xff00_0000]);
    }
    let level = if blur >= 24.0 {
        2
    } else if blur >= 10.0 {
        1
    } else {
        0
    };
    let k = 1usize << level;
    let margin = (blur * 1.2).ceil().max(2.0);
    let (rx, ry) = ((rect.x - margin).floor() as isize, (rect.y - margin).floor() as isize);
    let rw = ((rect.w + 2.0 * margin) / k as f32).ceil().max(1.0) as usize;
    let rh = ((rect.h + 2.0 * margin) / k as f32).ceil().max(1.0) as usize;
    // Média de k×k pixels (borda repetida fora da imagem).
    let n = (k * k) as u32;
    let mut small = vec![0u32; rw * rh];
    for y in 0..rh {
        for x in 0..rw {
            let mut acc = [0u32; 3];
            for dy in 0..k {
                let sy = (ry + (y * k + dy) as isize).clamp(0, h as isize - 1) as usize;
                for dx in 0..k {
                    let sx = (rx + (x * k + dx) as isize).clamp(0, w as isize - 1) as usize;
                    let p = px[sy * w + sx];
                    acc[0] += (p >> 16) & 0xff;
                    acc[1] += (p >> 8) & 0xff;
                    acc[2] += p & 0xff;
                }
            }
            small[y * rw + x] = 0xff00_0000 | ((acc[0] / n) << 16) | ((acc[1] / n) << 8) | (acc[2] / n);
        }
    }
    let radius = (blur / k as f32 * 0.5).round().max(1.0) as usize;
    let blurred = Image::plain(rw, rh, small).blurred(radius);
    let m = ((margin / k as f32).round() as usize).min(rw.saturating_sub(1)).min(rh.saturating_sub(1));
    let cw = ((rect.w / k as f32).round().max(1.0) as usize).min(rw - m);
    let ch = ((rect.h / k as f32).round().max(1.0) as usize).min(rh - m);
    let mut out = Vec::with_capacity(cw * ch);
    for y in 0..ch {
        for x in 0..cw {
            let c = unpack(blurred.px[(y + m) * rw + x + m]);
            let l = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
            let sat = |v: f32| (l + (v - l) * 1.25).clamp(0.0, 255.0) as u32;
            out.push(0xff00_0000 | (sat(c[0]) << 16) | (sat(c[1]) << 8) | sat(c[2]));
        }
    }
    Image::new(cw, ch, out)
}

/// Máscara de cobertura 8 bits (texto e ícones de fonte já rasterizados).
pub struct Mask {
    pub w: usize,
    pub h: usize,
    pub cov: Vec<u8>,
}

impl Mask {
    /// Largura realmente ocupada (para alinhar à direita / centralizar / rolar).
    pub fn used_width(&self) -> f32 {
        (0..self.w).rev().find(|&x| (0..self.h).any(|y| self.cov[y * self.w + x] > 8)).map(|x| x + 1).unwrap_or(0) as f32
    }

    /// Corta as colunas vazias da direita (a caixa costuma ser bem maior que o
    /// texto): menos memória no cache e menos pixels a percorrer ao desenhar.
    pub fn crop_right(&mut self) {
        let used = (0..self.w).rev().find(|&x| (0..self.h).any(|y| self.cov[y * self.w + x] != 0)).map(|x| x + 1).unwrap_or(0);
        if used + 4 >= self.w {
            return;
        }
        let nw = used.max(1);
        let mut cov = Vec::with_capacity(nw * self.h);
        for y in 0..self.h {
            cov.extend_from_slice(&self.cov[y * self.w..y * self.w + nw]);
        }
        self.w = nw;
        self.cov = cov;
    }
}

/// As quatro bordas de um retângulo. Não é o `RectF` (x, y, largura, altura):
/// refazer `x + w` em ponto flutuante mudaria pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edges {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

/// Onde e como uma máscara é desenhada: o canto superior esquerdo em (x, y)
/// (pode ser fracionário), escalada por `scale` e girada `rot` radianos (sentido
/// horário) em volta do ponto (`px`, `py`) da própria máscara.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Xform {
    pub x: f32,
    pub y: f32,
    pub px: f32,
    pub py: f32,
    pub scale: f32,
    pub rot: f32,
}

/// Recorte com as bordas laterais esmaecidas, em px de cada lado.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FadeClip {
    pub clip: RectF,
    pub fade_l: f32,
    pub fade_r: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w * 0.5
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h * 0.5
    }
    pub fn inset(&self, d: f32) -> RectF {
        RectF::new(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }
    pub fn offset(&self, dx: f32, dy: f32) -> RectF {
        RectF::new(self.x + dx, self.y + dy, self.w, self.h)
    }
    /// Interseção (vazia = largura/altura 0).
    pub fn intersect(&self, o: RectF) -> RectF {
        let x0 = self.x.max(o.x);
        let y0 = self.y.max(o.y);
        let x1 = self.right().min(o.right());
        let y1 = self.bottom().min(o.bottom());
        RectF::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
    }
    #[cfg(any(windows, target_os = "macos"))]
    pub fn is_empty(&self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }
    /// Interpolação entre dois retângulos.
    #[cfg(windows)]
    pub fn lerp(&self, o: RectF, t: f32) -> RectF {
        let l = |a: f32, b: f32| a + (b - a) * t;
        RectF::new(l(self.x, o.x), l(self.y, o.y), l(self.w, o.w), l(self.h, o.h))
    }
}

#[derive(Clone, PartialEq)]
pub struct Colors {
    pub palette: Palette,
    pub accent: Rgb,
    pub accent_light: Rgb,
    pub light_taskbar: bool,
    /// Cor viva da capa atual (para a paleta "Cor do álbum").
    pub album: Option<Rgb>,
}

impl Colors {
    /// `tx`: posição horizontal 0..1, `ty`: altura 0 (base) .. 1 (topo).
    #[inline]
    pub fn at(&self, tx: f32, ty: f32) -> Rgb {
        match self.palette {
            Palette::Accent => lerp3(self.accent, self.accent_light, ty.clamp(0.0, 1.0)),
            Palette::Album => {
                let base = self.album.map(|c| readable(c, !self.light_taskbar)).unwrap_or(self.accent);
                lerp3(base, if self.light_taskbar { [0.0; 3] } else { [1.0; 3] }, ty.clamp(0.0, 1.0) * 0.35)
            }
            Palette::Rainbow => {
                let base = hsv(tx * 300.0, 0.72, 1.0);
                lerp3(base, [1.0, 1.0, 1.0], ty * 0.25)
            }
            Palette::Neon => {
                let c = lerp3([0.0, 0.90, 1.0], [1.0, 0.0, 0.67], tx);
                lerp3(c, [1.0, 1.0, 1.0], ty * 0.2)
            }
            Palette::Mono => self.foreground(),
        }
    }

    /// Cor do texto/ícones: branco em barra escura, quase preto em barra clara.
    pub fn foreground(&self) -> Rgb {
        if self.light_taskbar { [0.10, 0.10, 0.10] } else { [1.0, 1.0, 1.0] }
    }
}

pub fn luma(c: Rgb) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// Preto ou branco, o que contrastar mais com `c`.
pub fn on_color(c: Rgb) -> Rgb {
    if luma(c) > 0.55 { [0.0, 0.0, 0.0] } else { [1.0, 1.0, 1.0] }
}

/// Ajusta o brilho de uma cor para ficar legível sobre fundo escuro (`on_dark`) ou claro.
pub fn readable(c: Rgb, on_dark: bool) -> Rgb {
    let (h, s, v) = rgb_to_hsv(c);
    if on_dark {
        let s2 = s.min(0.85);
        let v2 = v.max(0.85);
        let out = hsv(h, s2, v2);
        if luma(out) < 0.45 { lerp3(out, [1.0; 3], 0.35) } else { out }
    } else {
        let out = hsv(h, s.max(0.5), v.min(0.62));
        if luma(out) > 0.45 { lerp3(out, [0.0; 3], 0.3) } else { out }
    }
}

#[inline]
pub fn lerp3(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

pub fn hsv(h: f32, s: f32, v: f32) -> Rgb {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [r + m, g + m, b + m]
}

#[inline]
fn unpack(p: u32) -> [f32; 4] {
    [((p >> 16) & 0xff) as f32, ((p >> 8) & 0xff) as f32, (p & 0xff) as f32, ((p >> 24) & 0xff) as f32]
}

#[inline]
fn rrect_cov(qx: f32, qy: f32, r: f32) -> f32 {
    (0.5 - rrect_sd(qx, qy, r)).clamp(0.0, 1.0)
}

/// Meia largura (a partir do centro) da faixa da linha em que a distância com
/// sinal do retângulo arredondado é <= `-k`. `qy`: |cy - centro| - (meia altura - r).
/// `None`: a linha não tem essa faixa. Serve para achar o "miolo" (cobertura 1,
/// k = 0,5) e pular o cálculo de borda pixel a pixel.
#[inline]
fn inner_half(hx: f32, r: f32, qy: f32, k: f32) -> Option<f32> {
    let rk = r - k;
    let q = if qy <= 0.0 {
        if qy > rk {
            return None;
        }
        rk
    } else {
        if rk < qy {
            return None;
        }
        (rk * rk - qy * qy).sqrt()
    };
    Some(hx - r + q)
}

/// Faixa de pixels [a, b) cujo centro fica a no máximo `half` de `mx`.
#[inline]
fn span(mx: f32, half: f32, lo: usize, hi: usize) -> (usize, usize) {
    let a = ((mx - half - 0.5).ceil().max(lo as f32) as usize).min(hi);
    let b = (((mx + half - 0.5).floor() + 1.0).max(0.0) as usize).min(hi);
    (a, b.max(a))
}

/// Cor sólida com alfa como pixel BGRA pré-multiplicado.
#[inline]
/// Ladrilho 128×128 do granulado (pré-multiplicado), um por intensidade.
fn grain_tile_for(amount: f32) -> std::rc::Rc<[u32]> {
    thread_local! {
        static TILES: std::cell::RefCell<Vec<(u32, std::rc::Rc<[u32]>)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    TILES.with(|t| {
        let mut t = t.borrow_mut();
        if let Some((_, tile)) = t.iter().find(|(k, _)| *k == amount.to_bits()) {
            return tile.clone();
        }
        let tile: std::rc::Rc<[u32]> = (0..128 * 128)
            .map(|i| {
                let (x, y) = ((i % 128) as u32, (i / 128) as u32);
                let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
                h ^= h >> 15;
                h = h.wrapping_mul(0x2C1B_3C6D);
                h ^= h >> 12;
                let n = (h & 0xffff) as f32 / 65535.0 * 2.0 - 1.0;
                premul(if n > 0.0 { [1.0; 3] } else { [0.0; 3] }, n.abs() * amount)
            })
            .collect();
        if t.len() > 4 {
            t.clear();
        }
        t.push((amount.to_bits(), tile.clone()));
        tile
    })
}

pub fn premul(c: Rgb, a: f32) -> u32 {
    let k = 255.0 * a.clamp(0.0, 1.0);
    let ch = |v: f32| (v.clamp(0.0, 1.0) * k + 0.5) as u32;
    (((k + 0.5) as u32) << 24) | (ch(c[0]) << 16) | (ch(c[1]) << 8) | ch(c[2])
}

/// Os quatro canais de `d` multiplicados por `k`/255 (arredondado), em inteiros.
#[inline]
pub fn scale_px(d: u32, k: u32) -> u32 {
    let mut rb = (d & 0x00ff_00ff) * k + 0x0080_0080;
    rb = ((rb + ((rb >> 8) & 0x00ff_00ff)) >> 8) & 0x00ff_00ff;
    let mut ag = ((d >> 8) & 0x00ff_00ff) * k + 0x0080_0080;
    ag = (ag + ((ag >> 8) & 0x00ff_00ff)) & 0xff00_ff00;
    rb | ag
}

/// Mistura `a` e `b` (k/255 de `b`), canal a canal, em inteiros.
#[inline]
#[cfg(windows)]
pub fn lerp_px(a: u32, b: u32, k: u32) -> u32 {
    let ik = 255 - k;
    let mut rb = (a & 0x00ff_00ff) * ik + (b & 0x00ff_00ff) * k + 0x0080_0080;
    rb = ((rb + ((rb >> 8) & 0x00ff_00ff)) >> 8) & 0x00ff_00ff;
    let mut ag = ((a >> 8) & 0x00ff_00ff) * ik + ((b >> 8) & 0x00ff_00ff) * k + 0x0080_0080;
    ag = (ag + ((ag >> 8) & 0x00ff_00ff)) & 0xff00_ff00;
    rb | ag
}

/// "Source over" pré-multiplicado em inteiros.
#[inline]
pub fn over(d: u32, s: u32) -> u32 {
    let sa = s >> 24;
    if sa >= 255 {
        s
    } else if sa == 0 {
        d
    } else {
        s + scale_px(d, 255 - sa)
    }
}

#[inline]
pub(crate) fn rrect_sd(qx: f32, qy: f32, r: f32) -> f32 {
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

/// Pontilhado ordenado 8×8 (Bayer), em frações de 0 a 1: somado antes de
/// truncar, o arredondamento muda de pixel para pixel e um degradê grande e
/// escuro vira uma mistura fina dos dois níveis vizinhos, sem faixas. É o
/// mesmo pontilhado do fundo da tela cheia da letra (`lyrics_bg`).
const DITHER: [f32; 64] = {
    const M: [u8; 64] = [
        0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60, 28, 52, 20, 62, 30, 54, 22, 3, 35, 11, 43, 1, 33, 9, 41,
        51, 19, 59, 27, 49, 17, 57, 25, 15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21,
    ];
    let mut out = [0f32; 64];
    let mut i = 0;
    while i < 64 {
        out[i] = (M[i] as f32 + 0.5) / 64.0;
        i += 1;
    }
    out
};

pub struct Canvas<'a> {
    pub w: usize,
    pub h: usize,
    px: &'a mut [u32],
    /// Recorte ativo: x0, y0, x1, y1 (exclusivo).
    clip: (usize, usize, usize, usize),
    /// Arredonda as misturas com o pontilhado (`set_dither`).
    dither: bool,
}

impl<'a> Canvas<'a> {
    pub fn new(w: usize, h: usize, px: &'a mut [u32]) -> Self {
        Self { w, h, px, clip: (0, 0, w, h), dither: false }
    }

    /// Liga o pontilhado no arredondamento das misturas em ponto flutuante
    /// (`blend`, `fill_rrect_ca`, imagens ampliadas): para degradês e fundos
    /// desfocados grandes, onde 8 bits por canal mostram faixas. Desligado
    /// (o padrão), o resultado é o mesmo de sempre. Devolve o estado anterior.
    #[cfg_attr(windows, allow(dead_code))]
    pub fn set_dither(&mut self, on: bool) -> bool {
        std::mem::replace(&mut self.dither, on)
    }

    pub fn set_clip(&mut self, r: RectF) {
        let x0 = r.x.max(0.0) as usize;
        let y0 = r.y.max(0.0) as usize;
        let x1 = (r.right().max(0.0) as usize).min(self.w);
        let y1 = (r.bottom().max(0.0) as usize).min(self.h);
        self.clip = (x0.min(x1), y0.min(y1), x1, y1);
    }

    /// Linha `y` inteira (para quem pinta a tela toda de uma vez, como o
    /// fundo animado da tela cheia da letra).
    #[cfg(any(windows, target_os = "macos"))]
    pub fn row_mut(&mut self, y: usize) -> &mut [u32] {
        &mut self.px[y * self.w..(y + 1) * self.w]
    }

    pub fn clip_rect(&self) -> RectF {
        let (x0, y0, x1, y1) = self.clip;
        RectF::new(x0 as f32, y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32)
    }

    /// Preenche só a área de recorte com um valor cru.
    #[cfg_attr(windows, allow(dead_code))]
    pub fn fill_clip(&mut self, v: u32) {
        let (x0, y0, x1, y1) = self.clip;
        for y in y0..y1 {
            self.px[y * self.w + x0..y * self.w + x1].fill(v);
        }
    }

    #[cfg(any(not(target_os = "linux"), test))]
    pub fn clear(&mut self) {
        self.px.fill(0);
    }

    /// Preenche tudo com um valor cru (ex.: alfa 1/255 para a janela receber cliques).
    #[cfg(windows)]
    pub fn fill_raw(&mut self, v: u32) {
        self.px.fill(v);
    }

    #[inline]
    fn inside(&self, x: usize, y: usize) -> bool {
        x >= self.clip.0 && y >= self.clip.1 && x < self.clip.2 && y < self.clip.3
    }

    /// Composição "source over" em pré-multiplicado, cor sólida.
    #[inline]
    pub fn blend(&mut self, x: usize, y: usize, c: Rgb, a: f32) {
        if a <= 0.0 {
            return;
        }
        let a = a.min(1.0);
        self.blend_premul(x, y, [255.0 * c[0] * a, 255.0 * c[1] * a, 255.0 * c[2] * a, 255.0 * a]);
    }

    /// `s` = [r, g, b, a] pré-multiplicado em 0..255.
    #[inline]
    fn blend_premul(&mut self, x: usize, y: usize, s: [f32; 4]) {
        if !self.inside(x, y) {
            return;
        }
        let i = y * self.w + x;
        let d = unpack(self.px[i]);
        let k = 1.0 - s[3] / 255.0;
        // Com o pontilhado, o limiar do truncamento varia por pixel (a média
        // fica exata); sem ele, `t` é 0 e nada muda.
        let t = if self.dither { DITHER[(y & 7) * 8 + (x & 7)] } else { 0.0 };
        let o = [s[0] + d[0] * k + t, s[1] + d[1] * k + t, s[2] + d[2] * k + t, s[3] + d[3] * k + t];
        self.px[i] = ((o[3].min(255.0) as u32) << 24) | ((o[0].min(255.0) as u32) << 16) | ((o[1].min(255.0) as u32) << 8) | (o[2].min(255.0) as u32);
    }

    fn bounds(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> (usize, usize, usize, usize) {
        let px0 = (x0.floor().max(0.0) as usize).max(self.clip.0);
        let py0 = (y0.floor().max(0.0) as usize).max(self.clip.1);
        let px1 = (x1.ceil().max(0.0) as usize).min(self.clip.2);
        let py1 = (y1.ceil().max(0.0) as usize).min(self.clip.3);
        (px0, py0, px1, py1)
    }

    /// Retângulo arredondado com anti-aliasing; cor e alfa por pixel.
    pub fn fill_rrect_ca(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, radius: f32, f: impl Fn(f32, f32) -> (Rgb, f32)) {
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let hx = (x1 - x0) * 0.5;
        let hy = (y1 - y0) * 0.5;
        let mx = x0 + hx;
        let my = y0 + hy;
        let r = radius.min(hx).min(hy).max(0.0);
        let (px0, py0, px1, py1) = self.bounds(x0, y0, x1, y1);
        for py in py0..py1 {
            let cy = py as f32 + 0.5;
            let qy = (cy - my).abs() - (hy - r);
            // Miolo (cobertura 1): sem cálculo de borda.
            let (ia, ib) = inner_half(hx, r, qy, 0.5).map(|h| span(mx, h, px0, px1)).unwrap_or((px1, px1));
            for px in px0..px1 {
                let cx = px as f32 + 0.5;
                if px >= ia && px < ib {
                    let (c, a) = f(cx, cy);
                    self.blend(px, py, c, a);
                    continue;
                }
                let qx = (cx - mx).abs() - (hx - r);
                let cov = rrect_cov(qx, qy, r);
                if cov > 0.0 {
                    let (c, a) = f(cx, cy);
                    self.blend(px, py, c, cov * a);
                }
            }
        }
    }

    /// Retângulo arredondado pintado com linhas **opacas** prontas: `row(y, x, out)`
    /// devolve em `out` os pixels a partir de (x, y). O miolo é escrito direto; nas
    /// bordas, um pixel por vez com a cobertura. Nunca sai do recorte.
    #[cfg(any(windows, target_os = "macos"))]
    pub fn fill_rrect_rows(&mut self, rect: RectF, radius: f32, mut row: impl FnMut(usize, usize, &mut [u32])) {
        let (hx, hy) = (rect.w * 0.5, rect.h * 0.5);
        let (mx, my) = (rect.cx(), rect.cy());
        let r = radius.min(hx).min(hy).max(0.0);
        let (px0, py0, px1, py1) = self.bounds(rect.x, rect.y, rect.right(), rect.bottom());
        for py in py0..py1 {
            let cy = py as f32 + 0.5;
            let qy = (cy - my).abs() - (hy - r);
            let (ia, ib) = inner_half(hx, r, qy, 0.5).map(|h| span(mx, h, px0, px1)).unwrap_or((px1, px1));
            let line = py * self.w;
            if ib > ia {
                row(py, ia, &mut self.px[line + ia..line + ib]);
            }
            for px in (px0..ia).chain(ib.max(ia)..px1) {
                let cov = rrect_cov((px as f32 + 0.5 - mx).abs() - (hx - r), qy, r);
                if cov > 0.0 {
                    let mut one = [0u32];
                    row(py, px, &mut one);
                    let d = &mut self.px[line + px];
                    *d = over(*d, scale_px(one[0], (cov * 255.0 + 0.5) as u32));
                }
            }
        }
    }

    /// Retângulo arredondado de cor sólida com anti-aliasing. Caminho rápido em
    /// inteiros: o miolo é uma composição constante; só as bordas calculam cobertura.
    pub fn fill_rrect(&mut self, edges: Edges, radius: f32, alpha: f32, color: Rgb) {
        let Edges { x0, y0, x1, y1 } = edges;
        if alpha <= 0.0 || x1 <= x0 || y1 <= y0 {
            return;
        }
        let src = premul(color, alpha);
        let hx = (x1 - x0) * 0.5;
        let hy = (y1 - y0) * 0.5;
        let mx = x0 + hx;
        let my = y0 + hy;
        let r = radius.min(hx).min(hy).max(0.0);
        let (px0, py0, px1, py1) = self.bounds(x0, y0, x1, y1);
        for py in py0..py1 {
            let cy = py as f32 + 0.5;
            let qy = (cy - my).abs() - (hy - r);
            let (ia, ib) = inner_half(hx, r, qy, 0.5).map(|h| span(mx, h, px0, px1)).unwrap_or((px1, px1));
            let row = py * self.w;
            if ib > ia {
                for d in &mut self.px[row + ia..row + ib] {
                    *d = over(*d, src);
                }
            }
            for px in (px0..ia).chain(ib.max(ia)..px1) {
                let qx = (px as f32 + 0.5 - mx).abs() - (hx - r);
                let cov = rrect_cov(qx, qy, r);
                if cov > 0.0 {
                    let i = row + px;
                    self.px[i] = over(self.px[i], scale_px(src, (cov * 255.0 + 0.5) as u32));
                }
            }
        }
    }

    pub fn fill_round(&mut self, r: RectF, radius: f32, c: Rgb, alpha: f32) {
        self.fill_rrect(Edges { x0: r.x, y0: r.y, x1: r.right(), y1: r.bottom() }, radius, alpha, c);
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, c: Rgb, alpha: f32) {
        self.fill_rrect(Edges { x0: cx - radius, y0: cy - radius, x1: cx + radius, y1: cy + radius }, radius, alpha, c);
    }

    /// Apaga (deixa transparente) um retângulo arredondado, com anti-aliasing:
    /// "recorte" que mostra o que está atrás (ex.: o vão em volta do selo da capa).
    pub fn erase_round(&mut self, rect: RectF, radius: f32) {
        let hx = rect.w * 0.5;
        let hy = rect.h * 0.5;
        let (mx, my) = (rect.cx(), rect.cy());
        let r = radius.min(hx).min(hy).max(0.0);
        let (px0, py0, px1, py1) = self.bounds(rect.x, rect.y, rect.right(), rect.bottom());
        for py in py0..py1 {
            let qy = (py as f32 + 0.5 - my).abs() - (hy - r);
            for px in px0..px1 {
                let qx = (px as f32 + 0.5 - mx).abs() - (hx - r);
                let cov = rrect_cov(qx, qy, r);
                if cov > 0.0 {
                    let i = py * self.w + px;
                    self.px[i] = scale_px(self.px[i], ((1.0 - cov) * 255.0 + 0.5) as u32);
                }
            }
        }
    }

    /// Contorno de retângulo arredondado (espessura `width`), com anti-aliasing.
    pub fn stroke_round(&mut self, r: RectF, radius: f32, width: f32, c: Rgb, alpha: f32) {
        let hx = r.w * 0.5;
        let hy = r.h * 0.5;
        let rad = radius.min(hx).min(hy).max(0.0);
        let (px0, py0, px1, py1) = self.bounds(r.x, r.y, r.right(), r.bottom());
        // Nas linhas do meio só as laterais têm contorno: pula o interior.
        let edge = rad.max(width) + 2.0;
        let (ix0, ix1) = ((r.x + edge).floor().max(0.0) as usize, (r.right() - edge).ceil().max(0.0) as usize);
        for py in py0..py1 {
            let cy = py as f32 + 0.5;
            let qy = (cy - r.cy()).abs() - (hy - rad);
            let middle = cy > r.y + edge && cy < r.bottom() - edge;
            for px in px0..px1 {
                if middle && px > ix0 && px < ix1 {
                    continue;
                }
                let cx = px as f32 + 0.5;
                let qx = (cx - r.cx()).abs() - (hx - rad);
                let d = rrect_sd(qx, qy, rad);
                let cov = (0.5 - d).clamp(0.0, 1.0) * (0.5 + d + width).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(px, py, c, cov * alpha);
                }
            }
        }
    }

    /// Sombra suave de elevação (Fluent "shadow 16/28") ao redor de um retângulo arredondado.
    pub fn drop_shadow(&mut self, r: RectF, radius: f32, blur: f32, dy: f32, alpha: f32) {
        self.glow(r, radius, blur, dy, [0.0; 3], alpha);
    }

    /// Sombra colorida (ex.: brilho na cor da capa por baixo dela).
    pub fn glow(&mut self, r: RectF, radius: f32, blur: f32, dy: f32, color: Rgb, alpha: f32) {
        let r = r.offset(0.0, dy);
        let hx = r.w * 0.5;
        let hy = r.h * 0.5;
        let rad = radius.min(hx).min(hy);
        let (px0, py0, px1, py1) = self.bounds(r.x - blur, r.y - blur, r.right() + blur, r.bottom() + blur);
        let full = premul(color, alpha);
        let (mx, my) = (r.cx(), r.cy());
        for py in py0..py1 {
            let cy = py as f32 + 0.5;
            let qy = (cy - my).abs() - (hy - rad);
            // Miolo da sombra (alfa constante): composição direta.
            let (ia, ib) = inner_half(hx, rad, qy, blur * 0.35).map(|h| span(mx, h, px0, px1)).unwrap_or((px1, px1));
            let row = py * self.w;
            if ib > ia {
                for d in &mut self.px[row + ia..row + ib] {
                    *d = over(*d, full);
                }
            }
            for px in (px0..ia).chain(ib.max(ia)..px1) {
                let cx = px as f32 + 0.5;
                let qx = (cx - mx).abs() - (hx - rad);
                let d = rrect_sd(qx, qy, rad) + blur * 0.35;
                let t = (d / blur).clamp(0.0, 1.0);
                let a = alpha * (1.0 - t) * (1.0 - t);
                if a > 0.002 {
                    self.blend(px, py, color, a);
                }
            }
        }
    }

    /// Granulado fino (textura do acrílico do Fluent): clareia/escurece cada
    /// pixel um pouco, sempre igual para a mesma posição (não "ferve").
    pub fn grain(&mut self, r: RectF, radius: f32, amount: f32) {
        self.fill_rrect_ca(r.x, r.y, r.right(), r.bottom(), radius, |x, y| {
            let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
            h ^= h >> 15;
            h = h.wrapping_mul(0x2C1B_3C6D);
            h ^= h >> 12;
            let n = (h & 0xffff) as f32 / 65535.0 * 2.0 - 1.0;
            (if n > 0.0 { [1.0; 3] } else { [0.0; 3] }, n.abs() * amount)
        });
    }

    /// Granulado como `grain`, mas tirado de um ladrilho pronto (128×128): é
    /// barato o bastante para refazer a cada quadro. Respeita o recorte.
    pub fn grain_tile(&mut self, r: RectF, radius: f32, amount: f32) {
        if amount <= 0.0 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let tile = grain_tile_for(amount);
        let (hx, hy) = (r.w * 0.5, r.h * 0.5);
        let (mx, my) = (r.x + hx, r.y + hy);
        let rad = radius.min(hx).min(hy).max(0.0);
        let (px0, py0, px1, py1) = self.bounds(r.x, r.y, r.right(), r.bottom());
        for py in py0..py1 {
            let qy = (py as f32 + 0.5 - my).abs() - (hy - rad);
            let (ia, ib) = inner_half(hx, rad, qy, 0.5).map(|h| span(mx, h, px0, px1)).unwrap_or((px1, px1));
            let trow = &tile[(py & 127) * 128..(py & 127) * 128 + 128];
            let row = py * self.w;
            for px in px0..px1 {
                let t = trow[px & 127];
                if t == 0 {
                    continue;
                }
                let i = row + px;
                if px >= ia && px < ib {
                    self.px[i] = over(self.px[i], t);
                    continue;
                }
                let qx = (px as f32 + 0.5 - mx).abs() - (hx - rad);
                let cov = rrect_cov(qx, qy, rad);
                if cov > 0.0 {
                    self.px[i] = over(self.px[i], scale_px(t, (cov * 255.0 + 0.5) as u32));
                }
            }
        }
    }

    /// Desenha uma máscara (texto/ícone) com a cor dada, canto superior esquerdo em (x, y).
    pub fn blit_mask(&mut self, x: i32, y: i32, m: &Mask, c: Rgb, alpha: f32) {
        if alpha <= 0.0 {
            return;
        }
        let src = premul(c, alpha);
        let (cx0, cy0, cx1, cy1) = (self.clip.0 as i32, self.clip.1 as i32, self.clip.2 as i32, self.clip.3 as i32);
        let (mx0, mx1) = ((cx0 - x).max(0), (cx1 - x).min(m.w as i32));
        let (my0, my1) = ((cy0 - y).max(0), (cy1 - y).min(m.h as i32));
        if mx1 <= mx0 || my1 <= my0 {
            return;
        }
        for my in my0 as usize..my1 as usize {
            let row = (y + my as i32) as usize * self.w;
            let mrow = &m.cov[my * m.w..my * m.w + m.w];
            for (mx, &cov) in (mx0 as usize..).zip(&mrow[mx0 as usize..mx1 as usize]) {
                let cov = cov as u32;
                if cov != 0 {
                    let i = row + (x + mx as i32) as usize;
                    self.px[i] = over(self.px[i], if cov == 255 { src } else { scale_px(src, cov) });
                }
            }
        }
    }

    /// Máscara transformada por `xf`. Amostragem bilinear da cobertura: usada
    /// só nos quadros de animação dos ícones.
    pub fn blit_mask_xform(&mut self, m: &Mask, xf: &Xform, c: Rgb, alpha: f32) {
        let Xform { x, y, px, py, scale, rot } = *xf;
        if alpha <= 0.0 || scale <= 0.01 || m.w == 0 || m.h == 0 {
            return;
        }
        let (cx, cy) = (x + px, y + py);
        let far =
            [(0.0, 0.0), (m.w as f32, 0.0), (0.0, m.h as f32), (m.w as f32, m.h as f32)].iter().map(|(qx, qy)| (qx - px).hypot(qy - py)).fold(0.0f32, f32::max);
        let ext = far * scale + 1.0;
        let (x0, y0, x1, y1) = self.bounds(cx - ext, cy - ext, cx + ext, cy + ext);
        let (sn, cs) = rot.sin_cos();
        let inv = 1.0 / scale;
        let at = |ix: i32, iy: i32| -> f32 {
            if ix < 0 || iy < 0 || ix >= m.w as i32 || iy >= m.h as i32 { 0.0 } else { m.cov[iy as usize * m.w + ix as usize] as f32 }
        };
        for oy in y0..y1 {
            for ox in x0..x1 {
                let (dx, dy) = (ox as f32 + 0.5 - cx, oy as f32 + 0.5 - cy);
                // Volta para a máscara: desfaz a rotação e a escala.
                let u = (dx * cs + dy * sn) * inv + px - 0.5;
                let v = (-dx * sn + dy * cs) * inv + py - 0.5;
                if u <= -1.0 || v <= -1.0 || u >= m.w as f32 || v >= m.h as f32 {
                    continue;
                }
                let (iu, iv) = (u.floor() as i32, v.floor() as i32);
                let (fu, fv) = (u - iu as f32, v - iv as f32);
                let top = at(iu, iv) * (1.0 - fu) + at(iu + 1, iv) * fu;
                let bot = at(iu, iv + 1) * (1.0 - fu) + at(iu + 1, iv + 1) * fu;
                let cov = (top * (1.0 - fv) + bot * fv) / 255.0;
                if cov > 0.002 {
                    self.blend(ox, oy, c, cov * alpha);
                }
            }
        }
    }

    /// Compõe (source over) um buffer pré-multiplicado do mesmo formato em
    /// (dx, dy), sem reamostrar. `alpha`: opacidade extra (0..1).
    pub fn composite(&mut self, dx: i32, dy: i32, src: &[u32], sw: usize, sh: usize, alpha: f32) {
        let k = (alpha.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
        if k == 0 {
            return;
        }
        let (cx0, cy0, cx1, cy1) = (self.clip.0 as i32, self.clip.1 as i32, self.clip.2 as i32, self.clip.3 as i32);
        let (x0, x1) = (dx.max(cx0), (dx + sw as i32).min(cx1));
        let (y0, y1) = (dy.max(cy0), (dy + sh as i32).min(cy1));
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        for y in y0..y1 {
            let srow = &src[(y - dy) as usize * sw..];
            let drow = y as usize * self.w;
            for x in x0..x1 {
                let mut s = srow[(x - dx) as usize];
                if s == 0 {
                    continue;
                }
                if k < 255 {
                    s = scale_px(s, k);
                }
                let i = drow + x as usize;
                self.px[i] = over(self.px[i], s);
            }
        }
    }

    /// Compõe (source over) um buffer da mesma largura em (0, 0) tirando a
    /// linha `y` do destino da linha `row(y)` da origem (esticar uma faixa).
    pub fn composite_rows(&mut self, src: &[u32], sw: usize, sh: usize, row: impl Fn(usize) -> usize) {
        let (x0, x1) = (self.clip.0, self.clip.2.min(sw));
        if x1 <= x0 {
            return;
        }
        for y in self.clip.1..self.clip.3 {
            let sy = row(y);
            if sy >= sh {
                continue;
            }
            let srow = &src[sy * sw + x0..sy * sw + x1];
            let drow = &mut self.px[y * self.w + x0..y * self.w + x1];
            for (d, &s) in drow.iter_mut().zip(srow) {
                if s != 0 {
                    *d = over(*d, s);
                }
            }
        }
    }

    /// Máscara recortada, com as bordas laterais esmaecidas (letreiro).
    pub fn blit_mask_faded(&mut self, x: f32, y: i32, m: &Mask, c: Rgb, alpha: f32, fade: FadeClip) {
        let FadeClip { clip, fade_l, fade_r } = fade;
        let xi = x.floor() as i32;
        for my in 0..m.h {
            let py = y + my as i32;
            if py < 0 || py >= self.h as i32 || (py as f32) < clip.y || (py as f32) >= clip.bottom() {
                continue;
            }
            for mx in 0..m.w {
                let px = xi + mx as i32;
                let fx = px as f32 + 0.5;
                if px < 0 || px >= self.w as i32 || fx < clip.x || fx >= clip.right() {
                    continue;
                }
                let cov = m.cov[my * m.w + mx];
                if cov == 0 {
                    continue;
                }
                let mut k = 1.0;
                if fade_l > 0.0 {
                    k *= ((fx - clip.x) / fade_l).clamp(0.0, 1.0);
                }
                if fade_r > 0.0 {
                    k *= ((clip.right() - fx) / fade_r).clamp(0.0, 1.0);
                }
                self.blend(px as usize, py as usize, c, cov as f32 / 255.0 * alpha * k);
            }
        }
    }

    /// Copia linhas de outro buffer do mesmo formato (sem mistura), recortando.
    pub fn copy_from(&mut self, dx: i32, dy: i32, src: &[u32], sw: usize, sh: usize, sy0: i32) {
        for row in 0..self.h as i32 {
            let y = row;
            let syy = y - dy + sy0;
            if y < self.clip.1 as i32 || y >= self.clip.3 as i32 || syy < 0 || syy >= sh as i32 {
                continue;
            }
            let x0 = dx.max(self.clip.0 as i32);
            let x1 = (dx + sw as i32).min(self.clip.2 as i32);
            if x1 <= x0 {
                continue;
            }
            let (a, b) = ((x0 - dx) as usize, (x1 - dx) as usize);
            let srow = &src[syy as usize * sw..syy as usize * sw + sw];
            let drow = y as usize * self.w;
            self.px[drow + x0 as usize..drow + x1 as usize].copy_from_slice(&srow[a..b]);
        }
    }

    /// Desenha uma imagem escalada (bilinear) com cantos arredondados.
    pub fn draw_image(&mut self, dst: RectF, img: &Image, radius: f32, alpha: f32) {
        self.draw_image_src(dst, img, RectF::new(0.0, 0.0, img.w as f32, img.h as f32), radius, alpha);
    }

    /// Como `draw_image`, mas preenchendo `dst` com recorte central ("cover").
    pub fn draw_image_cover(&mut self, dst: RectF, img: &Image, radius: f32, alpha: f32) {
        let (iw, ih) = (img.w as f32, img.h as f32);
        let k = (dst.w / iw).max(dst.h / ih);
        let (sw, sh) = (dst.w / k, dst.h / k);
        self.draw_image_src(dst, img, RectF::new((iw - sw) / 2.0, (ih - sh) / 2.0, sw, sh), radius, alpha);
    }

    pub fn draw_image_src(&mut self, dst: RectF, img: &Image, src: RectF, radius: f32, alpha: f32) {
        if img.w == 0 || img.h == 0 || dst.w <= 0.0 || dst.h <= 0.0 {
            return;
        }
        let k = (src.w / dst.w).max(src.h / dst.h);
        // Redução: média de área direto no tamanho final, encaixada nos pixels
        // (pixel da imagem = pixel da tela, sem o meio-pixel que borra).
        let (tw, th) = (dst.w.round() as usize, dst.h.round() as usize);
        if k > 1.001 && tw >= 1 && th >= 1 && tw * th <= 1 << 20 {
            // Parte do nível da pirâmide que ainda é maior que o destino (menos conta, mesma nitidez).
            let level = if k >= 2.0 { k.log2().floor() as usize } else { 0 };
            let base = img.mip(level);
            let f = base.w as f32 / img.w as f32;
            let r = base.resampled(RectF::new(src.x * f, src.y * f, src.w * f, src.h * f), tw, th);
            let d = RectF::new(dst.x.round(), dst.y.round(), tw as f32, th as f32);
            return self.draw_image_level(d, &r, RectF::new(0.0, 0.0, tw as f32, th as f32), radius, alpha);
        }
        // Redução maior que 2x: usa o nível da pirâmide mais próximo (sem serrilhado).
        if k >= 2.0 {
            let m = img.mip(k.log2().floor() as usize);
            let f = m.w as f32 / img.w as f32;
            let s2 = RectF::new(src.x * f, src.y * f, src.w * f, src.h * f);
            return self.draw_image_level(dst, m, s2, radius, alpha);
        }
        self.draw_image_level(dst, img, src, radius, alpha)
    }

    fn draw_image_level(&mut self, dst: RectF, img: &Image, src: RectF, radius: f32, alpha: f32) {
        let hx = dst.w * 0.5;
        let hy = dst.h * 0.5;
        let r = radius.min(hx).min(hy);
        let (px0, py0, px1, py1) = self.bounds(dst.x, dst.y, dst.right(), dst.bottom());
        let sx = src.w / dst.w;
        let sy = src.h / dst.h;
        for py in py0..py1 {
            let cy = py as f32 + 0.5;
            let qy = (cy - dst.cy()).abs() - (hy - r);
            let v = (src.y + (cy - dst.y) * sy - 0.5).clamp(0.0, (img.h - 1) as f32);
            let y0 = v.floor() as usize;
            let y1 = (y0 + 1).min(img.h - 1);
            let fy = v - y0 as f32;
            for px in px0..px1 {
                let cx = px as f32 + 0.5;
                let qx = (cx - dst.cx()).abs() - (hx - r);
                let cov = rrect_cov(qx, qy, r) * alpha;
                if cov <= 0.0 {
                    continue;
                }
                let u = (src.x + (cx - dst.x) * sx - 0.5).clamp(0.0, (img.w - 1) as f32);
                let x0 = u.floor() as usize;
                let x1 = (x0 + 1).min(img.w - 1);
                let fx = u - x0 as f32;
                let a = unpack(img.px[y0 * img.w + x0]);
                let b = unpack(img.px[y0 * img.w + x1]);
                let c = unpack(img.px[y1 * img.w + x0]);
                let d = unpack(img.px[y1 * img.w + x1]);
                let mut s = [0.0f32; 4];
                for k in 0..4 {
                    let top = a[k] + (b[k] - a[k]) * fx;
                    let bot = c[k] + (d[k] - c[k]) * fx;
                    s[k] = (top + (bot - top) * fy) * cov;
                }
                self.blend_premul(px, py, s);
            }
        }
    }
}

pub struct Frame<'a> {
    pub style: Style,
    pub values: &'a [f32],
    pub peaks: &'a [f32],
    pub show_peaks: bool,
    pub colors: &'a Colors,
    pub scale: f32,
    /// Barras de pontas retas (senão, arredondadas).
    pub square: bool,
}

/// Desenha o visualizador dentro de `area` (sem limpar o resto do canvas).
pub fn draw(cv: &mut Canvas, area: RectF, f: &Frame) {
    match f.style {
        Style::Bars => bars(cv, area, f, false),
        Style::Mirror => bars(cv, area, f, true),
        Style::Wave => wave(cv, area, f),
    }
}

fn bars(cv: &mut Canvas, a: RectF, f: &Frame, mirror: bool) {
    let n = f.values.len().max(1);
    let (w, h) = (a.w, a.h);
    let slot = w / n as f32;
    let bw = (slot * 0.62).max(1.0);
    let radius = if f.square { (bw * 0.12).min(1.2 * f.scale) } else { bw * 0.5 };
    let min_h = bw.min(3.0 * f.scale).max(1.0);
    let span = (h - min_h).max(1.0);
    let colors = f.colors;
    let bottom = a.y + h;

    for (i, &v) in f.values.iter().enumerate() {
        let tx = (i as f32 + 0.5) / n as f32;
        let x0 = a.x + i as f32 * slot + (slot - bw) * 0.5;
        let bh = min_h + v * span;
        if mirror {
            let c = a.cy();
            cv.fill_rrect_ca(x0, c - bh * 0.5, x0 + bw, c + bh * 0.5, radius, |_, y| (colors.at(tx, (y - c).abs() / (h * 0.5)), 1.0));
        } else {
            cv.fill_rrect_ca(x0, bottom - bh, x0 + bw, bottom, radius, |_, y| (colors.at(tx, (bottom - y) / h), 1.0));
            if f.show_peaks {
                let p = f.peaks.get(i).copied().unwrap_or(0.0);
                if p > v + 0.03 {
                    let ph = (1.6 * f.scale).max(1.0);
                    let top = (bottom - (min_h + p * span) - ph).max(a.y);
                    cv.fill_rrect(Edges { x0, y0: top, x1: x0 + bw, y1: top + ph }, ph * 0.5, 0.85, colors.at(tx, 1.0));
                }
            }
        }
    }
}

fn wave(cv: &mut Canvas, a: RectF, f: &Frame) {
    let n = f.values.len();
    if n < 2 {
        return;
    }
    let c = a.cy();
    let max_amp = a.h * 0.5 - 0.5;
    let slot = a.w / n as f32;
    let min_amp = 0.6 * f.scale;
    let get = |i: isize| f.values[i.clamp(0, n as isize - 1) as usize];

    let px0 = a.x.floor().max(0.0) as usize;
    let px1 = (a.right().ceil() as usize).min(cv.w);
    for px in px0..px1 {
        let x = px as f32 + 0.5 - a.x;
        // Catmull-Rom entre os centros das bandas.
        let fi = (x / slot - 0.5).max(0.0);
        let i = fi.floor() as isize;
        let t = fi - i as f32;
        let (p0, p1, p2, p3) = (get(i - 1), get(i), get(i + 1), get(i + 2));
        let t2 = t * t;
        let t3 = t2 * t;
        let v = 0.5 * ((2.0 * p1) + (-p0 + p2) * t + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2 + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3);
        let amp = (min_amp + v.clamp(0.0, 1.0) * (max_amp - min_amp)).min(max_amp);
        let tx = x / a.w;
        let y0 = (c - amp - 1.0).floor().max(0.0) as usize;
        let y1 = ((c + amp + 1.0).ceil() as usize).min(cv.h);
        for py in y0..y1 {
            let dist = (py as f32 + 0.5 - c).abs();
            let cov = (amp - dist + 0.5).clamp(0.0, 1.0);
            if cov > 0.0 {
                let rel = dist / amp.max(1.0);
                let alpha = cov * (0.35 + 0.65 * rel * rel);
                cv.blend(px, py, f.colors.at(tx, rel), alpha);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resample_keeps_flat_color() {
        let img = Image::plain(384, 384, vec![0xff20_4060; 384 * 384]);
        let r = img.resampled(RectF::new(0.0, 0.0, 384.0, 384.0), 145, 145);
        assert_eq!((r.w, r.h), (145, 145));
        assert!(r.px.iter().all(|&p| p == 0xff20_4060));
    }

    #[test]
    fn resample_half_is_box_average() {
        // Xadrez 2x2 preto/branco reduzido pela metade = cinza médio.
        let px = (0..16).map(|i| if (i % 4 + i / 4) % 2 == 0 { 0xffff_ffff } else { 0xff00_0000 }).collect();
        let img = Image::plain(4, 4, px);
        let r = img.resampled(RectF::new(0.0, 0.0, 4.0, 4.0), 2, 2);
        for p in &r.px {
            let g = (p >> 8) & 0xff;
            assert!((127..=128).contains(&g), "{p:08x}");
        }
        // Segunda chamada: a mesma redução guardada.
        let again = img.resampled(RectF::new(0.0, 0.0, 4.0, 4.0), 2, 2);
        assert!(std::sync::Arc::ptr_eq(&r, &again));
    }

    /// Como o `blurred` era: soma em `f32` sem arredondar entre as passadas.
    fn blurred_f32(img: &Image, radius: usize) -> Vec<u32> {
        let (w, h) = (img.w, img.h);
        let mut ch: Vec<[f32; 4]> = img.px.iter().map(|&p| unpack(p)).collect();
        let mut tmp = ch.clone();
        let r = radius.max(1) as isize;
        let norm = 1.0 / (2 * r + 1) as f32;
        for _ in 0..3 {
            for y in 0..h {
                for x in 0..w {
                    let mut acc = [0f32; 4];
                    for k in -r..=r {
                        let p = ch[y * w + (x as isize + k).clamp(0, w as isize - 1) as usize];
                        for i in 0..4 {
                            acc[i] += p[i];
                        }
                    }
                    tmp[y * w + x] = acc.map(|v| v * norm);
                }
            }
            for y in 0..h {
                for x in 0..w {
                    let mut acc = [0f32; 4];
                    for k in -r..=r {
                        let p = tmp[(y as isize + k).clamp(0, h as isize - 1) as usize * w + x];
                        for i in 0..4 {
                            acc[i] += p[i];
                        }
                    }
                    ch[y * w + x] = acc.map(|v| v * norm);
                }
            }
        }
        ch.iter()
            .map(|c| ((c[3].min(255.0) as u32) << 24) | ((c[0].min(255.0) as u32) << 16) | ((c[1].min(255.0) as u32) << 8) | (c[2].min(255.0) as u32))
            .collect()
    }

    fn noise_image(w: usize, h: usize) -> Image {
        // Ruído com faixas duras (o pior caso do arredondamento).
        let mut s = 0x1234_5678u32;
        let px = (0..w * h)
            .map(|i| {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                let a = 255;
                let v = |sh: u32| if (i / w + i % w).is_multiple_of(17) { 255 } else { (s >> sh) & 0xff };
                (a << 24) | (v(0) << 16) | (v(8) << 8) | v(16)
            })
            .collect();
        Image::plain(w, h, px)
    }

    /// O desfoque em inteiro fica a ±1 por canal do antigo.
    #[test]
    fn blur_igual_ao_antigo() {
        for (w, h, r) in [(64, 48, 4), (40, 40, 9), (13, 7, 30), (96, 2, 5), (1, 1, 3)] {
            let img = noise_image(w, h);
            let new = img.blurred(r);
            let old = blurred_f32(&img, r);
            for (i, (a, b)) in new.px.iter().zip(&old).enumerate() {
                for k in 0..4 {
                    let (x, y) = ((a >> (8 * k)) & 0xff, (b >> (8 * k)) & 0xff);
                    assert!(x.abs_diff(y) <= 1, "{w}x{h} r{r} pixel {i} canal {k}: {x} x {y}");
                }
            }
        }
    }

    /// Como o `resampled` era: um `Vec` de pesos por pixel de destino.
    fn resampled_old(img: &Image, src: RectF, tw: usize, th: usize) -> Vec<u32> {
        fn weights(start: f32, len: f32, n: usize, max: usize) -> Vec<(usize, Vec<f32>)> {
            let step = len / n as f32;
            (0..n)
                .map(|i| {
                    let a = (start + i as f32 * step).clamp(0.0, max as f32);
                    let b = (a + step).clamp(0.0, max as f32);
                    let first = (a.floor() as usize).min(max - 1);
                    let last = (b.ceil() as usize).clamp(first + 1, max);
                    let mut w: Vec<f32> = (first..last).map(|j| ((j + 1) as f32).min(b) - (j as f32).max(a)).map(|v| v.max(0.0)).collect();
                    let sum: f32 = w.iter().sum();
                    if sum > 0.0 {
                        w.iter_mut().for_each(|v| *v /= sum);
                    } else {
                        w = vec![1.0];
                    }
                    (first, w)
                })
                .collect()
        }
        let (xs, ys) = (weights(src.x, src.w, tw, img.w), weights(src.y, src.h, th, img.h));
        let mut out = vec![0u32; tw * th];
        for (j, (y0, wy)) in ys.iter().enumerate() {
            for (i, (x0, wx)) in xs.iter().enumerate() {
                let mut acc = [0f32; 4];
                for (ky, wt_y) in wy.iter().enumerate() {
                    let mut row = [0f32; 4];
                    for (kx, wt_x) in wx.iter().enumerate() {
                        let p = unpack(img.px[(y0 + ky) * img.w + x0 + kx]);
                        for c in 0..4 {
                            row[c] += p[c] * wt_x;
                        }
                    }
                    for c in 0..4 {
                        acc[c] += row[c] * wt_y;
                    }
                }
                let q = |v: f32| (v + 0.5).clamp(0.0, 255.0) as u32;
                out[j * tw + i] = (q(acc[3]) << 24) | (q(acc[0]) << 16) | (q(acc[1]) << 8) | q(acc[2]);
            }
        }
        out
    }

    /// A redução com pesos num array só fica igual (±1 pela ordem das somas).
    #[test]
    fn resample_igual_ao_antigo() {
        for (w, h, tw, th, x, y) in [(96, 80, 37, 29, 1.5, 3.25), (64, 64, 64, 64, 0.0, 0.0), (33, 40, 5, 7, 0.4, 0.0)] {
            let img = noise_image(w, h);
            let src = RectF::new(x, y, w as f32 - 2.0 * x, h as f32 - 2.0 * y);
            let new = img.resampled(src, tw, th);
            let old = resampled_old(&img, src, tw, th);
            for (a, b) in new.px.iter().zip(&old) {
                for k in 0..4 {
                    let (p, q) = ((a >> (8 * k)) & 0xff, (b >> (8 * k)) & 0xff);
                    assert!(p.abs_diff(q) <= 1, "{w}x{h}->{tw}x{th}");
                }
            }
        }
    }

    /// Custo do desfoque e da redução (rode em release; o mínimo de várias
    /// repetições, que é o que menos varia com o que mais roda na máquina):
    /// `cargo test --release blur_custo -- --ignored --nocapture`
    /// `cargo test --release resample_custo -- --ignored --nocapture`
    fn min_us(reps: usize, mut f: impl FnMut()) -> f64 {
        (0..reps)
            .map(|_| {
                let t = std::time::Instant::now();
                f();
                t.elapsed().as_secs_f64() * 1e6
            })
            .fold(f64::INFINITY, f64::min)
    }

    fn bench_image(w: usize, h: usize) -> Image {
        let px = (0..w * h)
            .map(|i| 0xff00_0000 | ((((i * 7919) & 0xff) as u32) << 16) | ((((i * 104_729) & 0xff) as u32) << 8) | ((i * 31) & 0xff) as u32)
            .collect();
        Image::plain(w, h, px)
    }

    #[test]
    #[ignore]
    fn blur_custo() {
        let img = bench_image(384, 384);
        for r in [4usize, 8, 14, 27] {
            println!("blur 384x384 raio {r}: {:.0} us", min_us(40, || drop(std::hint::black_box(img.blurred(r)))));
        }
    }

    #[test]
    #[ignore]
    fn resample_custo() {
        let img = bench_image(384, 384);
        let src = RectF::new(0.0, 0.0, 384.0, 384.0);
        // Um tamanho novo por vez (como numa animação): nada sai do cache.
        for base in [40usize, 72, 145] {
            let mut k = 0;
            let us = min_us(400, || {
                k = (k + 1) % 16;
                drop(std::hint::black_box(img.resampled(src, base + k, base + k)));
            });
            println!("reduzir 384x384 para ~{base}: {us:.0} us");
        }
    }

    #[test]
    fn xform_identity_matches_blit() {
        let m = Mask { w: 6, h: 6, cov: (0..36).map(|i| if i % 7 == 0 { 255 } else { 0 }).collect() };
        let (mut a, mut b) = (vec![0u32; 100], vec![0u32; 100]);
        Canvas::new(10, 10, &mut a).blit_mask(2, 2, &m, [1.0; 3], 1.0);
        Canvas::new(10, 10, &mut b).blit_mask_xform(&m, &Xform { x: 2.0, y: 2.0, px: 3.0, py: 3.0, scale: 1.0, rot: 0.0 }, [1.0; 3], 1.0);
        let diff = a.iter().zip(&b).map(|(x, y)| ((x >> 24) as i32 - (y >> 24) as i32).abs()).max().unwrap();
        assert!(diff <= 2, "{diff}");
    }
}
