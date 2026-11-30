//! GIF animado do README: o app em uso (abre o card, pausa, pula a música,
//! "A seguir" e aviso de Caps Lock), desenhado pelo próprio código do app com
//! músicas de exemplo. Inclui um codificador GIF pequeno (paleta por median
//! cut, pontilhado ordenado e só a área que mudou em cada quadro).
//!
//! ```powershell
//! $env:TASKBEAT_LANG="pt"; cargo test --release demo_gif -- --ignored
//! ```

use crate::config::*;
use crate::render::*;
use crate::shared::MediaInfo;
use crate::text::*;
use crate::ui::{self, CLayout, CardFrame, DrawCtx, Hit, Ink, Interact, Playback, WLayout, WidgetFrame};
use std::collections::HashMap;
use std::sync::Arc;

// ---------------------------------------------------------------- codificador GIF

const TRANSPARENT: u8 = 255;

pub(crate) struct Gif {
    w: usize,
    h: usize,
    out: Vec<u8>,
    palette: Vec<[u8; 3]>,
    lut: Vec<u8>,
    lut_ok: Vec<bool>,
    prev: Option<Vec<u8>>,
}

/// Paleta de até `n` cores por median cut.
fn median_cut(mut colors: Vec<[u8; 3]>, n: usize) -> Vec<[u8; 3]> {
    let mut boxes: Vec<Vec<[u8; 3]>> = vec![std::mem::take(&mut colors)];
    while boxes.len() < n {
        // Caixa com a maior faixa de cor (ponderada pela quantidade) é dividida na mediana.
        let range = |b: &Vec<[u8; 3]>| -> (u32, usize) {
            let mut best = (0, 0);
            for ch in 0..3 {
                let (lo, hi) = b.iter().fold((255u8, 0u8), |(lo, hi), c| (lo.min(c[ch]), hi.max(c[ch])));
                let r = (hi - lo) as u32;
                if r > best.0 {
                    best = (r, ch);
                }
            }
            best
        };
        let Some((i, ch)) = boxes
            .iter()
            .enumerate()
            .filter(|(_, b)| b.len() > 1)
            .map(|(i, b)| {
                let (r, ch) = range(b);
                (i, ch, r as u64 * (b.len() as f64).sqrt() as u64)
            })
            .filter(|x| x.2 > 0)
            .max_by_key(|x| x.2)
            .map(|(i, ch, _)| (i, ch))
        else {
            break;
        };
        let mut b = boxes.swap_remove(i);
        b.sort_unstable_by_key(|c| c[ch]);
        let tail = b.split_off(b.len() / 2);
        boxes.push(b);
        boxes.push(tail);
    }
    boxes
        .iter()
        .filter(|b| !b.is_empty())
        .map(|b| {
            let n = b.len() as u32;
            let s = b.iter().fold([0u32; 3], |a, c| [a[0] + c[0] as u32, a[1] + c[1] as u32, a[2] + c[2] as u32]);
            [(s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8]
        })
        .collect()
}

const BAYER: [[i32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

fn rgb(p: u32) -> [u8; 3] {
    [((p >> 16) & 0xff) as u8, ((p >> 8) & 0xff) as u8, (p & 0xff) as u8]
}

impl Gif {
    pub(crate) fn new(w: usize, h: usize, samples: &[&[u32]]) -> Self {
        let mut colors = Vec::new();
        for f in samples {
            for (i, &p) in f.iter().enumerate() {
                if i % 3 == 0 {
                    colors.push(rgb(p));
                }
            }
        }
        let mut palette = median_cut(colors, 255);
        palette.resize(256, [0, 0, 0]);
        let mut out = Vec::new();
        out.extend_from_slice(b"GIF89a");
        out.extend_from_slice(&(w as u16).to_le_bytes());
        out.extend_from_slice(&(h as u16).to_le_bytes());
        out.extend_from_slice(&[0xF7, 0, 0]); // tabela global de 256 cores
        for c in &palette {
            out.extend_from_slice(c);
        }
        // Repetir para sempre (extensão NETSCAPE2.0).
        out.extend_from_slice(&[0x21, 0xFF, 0x0B]);
        out.extend_from_slice(b"NETSCAPE2.0");
        out.extend_from_slice(&[0x03, 0x01, 0x00, 0x00, 0x00]);
        Self { w, h, out, palette, lut: vec![0; 1 << 15], lut_ok: vec![false; 1 << 15], prev: None }
    }

    fn nearest(&mut self, r: i32, g: i32, b: i32) -> u8 {
        let key = (((r >> 3) << 10) | ((g >> 3) << 5) | (b >> 3)) as usize;
        if !self.lut_ok[key] {
            let c = [((r >> 3) << 3) + 4, ((g >> 3) << 3) + 4, ((b >> 3) << 3) + 4];
            let mut best = (i32::MAX, 0usize);
            for (i, p) in self.palette.iter().enumerate().take(255) {
                let d = [p[0] as i32 - c[0], p[1] as i32 - c[1], p[2] as i32 - c[2]];
                let e = 2 * d[0] * d[0] + 4 * d[1] * d[1] + 3 * d[2] * d[2];
                if e < best.0 {
                    best = (e, i);
                }
            }
            self.lut[key] = best.1 as u8;
            self.lut_ok[key] = true;
        }
        self.lut[key]
    }

    pub(crate) fn frame(&mut self, px: &[u32], delay_cs: u16) {
        let (w, h) = (self.w, self.h);
        let mut idx = vec![0u8; w * h];
        for y in 0..h {
            for x in 0..w {
                let c = rgb(px[y * w + x]);
                let d = (BAYER[y & 3][x & 3] - 8) * 3 / 4; // pontilhado estável entre quadros
                let r = (c[0] as i32 + d).clamp(0, 255);
                let g = (c[1] as i32 + d).clamp(0, 255);
                let b = (c[2] as i32 + d).clamp(0, 255);
                idx[y * w + x] = self.nearest(r, g, b);
            }
        }
        // Só a região que mudou; o resto fica transparente (mantém o quadro anterior).
        let (mut x0, mut y0, mut x1, mut y1) = (0, 0, w, h);
        let mut data = idx.clone();
        if let Some(prev) = &self.prev {
            let (mut a, mut b, mut c, mut d) = (w, h, 0, 0);
            for y in 0..h {
                for x in 0..w {
                    if idx[y * w + x] != prev[y * w + x] {
                        a = a.min(x);
                        b = b.min(y);
                        c = c.max(x + 1);
                        d = d.max(y + 1);
                    }
                }
            }
            if c == 0 {
                (a, b, c, d) = (0, 0, 1, 1);
            }
            (x0, y0, x1, y1) = (a, b, c, d);
            for (i, v) in data.iter_mut().enumerate() {
                if *v == prev[i] {
                    *v = TRANSPARENT;
                }
            }
        }
        let (fw, fh) = (x1 - x0, y1 - y0);
        let mut sub = Vec::with_capacity(fw * fh);
        for y in y0..y1 {
            sub.extend_from_slice(&data[y * w + x0..y * w + x1]);
        }
        let o = &mut self.out;
        // Graphic Control Extension: atraso, não descartar, índice transparente.
        o.extend_from_slice(&[0x21, 0xF9, 0x04, (1 << 2) | 1]);
        o.extend_from_slice(&delay_cs.to_le_bytes());
        o.extend_from_slice(&[TRANSPARENT, 0x00]);
        // Image Descriptor.
        o.push(0x2C);
        for v in [x0, y0, fw, fh] {
            o.extend_from_slice(&(v as u16).to_le_bytes());
        }
        o.push(0x00);
        o.push(8);
        let lzw = lzw_encode(&sub);
        for chunk in lzw.chunks(255) {
            o.push(chunk.len() as u8);
            o.extend_from_slice(chunk);
        }
        o.push(0);
        self.prev = Some(idx);
    }

    pub(crate) fn finish(mut self) -> Vec<u8> {
        self.out.push(0x3B);
        self.out
    }
}

/// LZW do GIF (códigos de 9 a 12 bits, tabela reiniciada ao encher).
fn lzw_encode(data: &[u8]) -> Vec<u8> {
    const CLEAR: u32 = 256;
    const EOI: u32 = 257;
    let mut out = Vec::new();
    let (mut acc, mut nacc) = (0u32, 0u32);
    let mut n_bits = 9u32;
    let mut maxcode = (1u32 << n_bits) - 1;
    let mut free = 258u32;
    let mut clear_flag = false;
    let mut dict: HashMap<u32, u32> = HashMap::new();

    let mut emit = |code: u32, n_bits: &mut u32, maxcode: &mut u32, free: u32, clear_flag: &mut bool, out: &mut Vec<u8>| {
        acc |= code << nacc;
        nacc += *n_bits;
        while nacc >= 8 {
            out.push((acc & 0xff) as u8);
            acc >>= 8;
            nacc -= 8;
        }
        if *clear_flag {
            *n_bits = 9;
            *maxcode = (1 << 9) - 1;
            *clear_flag = false;
        } else if free > *maxcode {
            *n_bits += 1;
            *maxcode = if *n_bits == 12 { 4096 } else { (1 << *n_bits) - 1 };
        }
    };

    emit(CLEAR, &mut n_bits, &mut maxcode, free, &mut clear_flag, &mut out);
    let mut it = data.iter();
    let Some(&first) = it.next() else {
        emit(EOI, &mut n_bits, &mut maxcode, free, &mut clear_flag, &mut out);
        return out;
    };
    let mut ent = first as u32;
    for &k in it {
        let key = (ent << 8) | k as u32;
        if let Some(&code) = dict.get(&key) {
            ent = code;
            continue;
        }
        emit(ent, &mut n_bits, &mut maxcode, free, &mut clear_flag, &mut out);
        ent = k as u32;
        if free < 4096 {
            dict.insert(key, free);
            free += 1;
        } else {
            dict.clear();
            free = 258;
            clear_flag = true;
            emit(CLEAR, &mut n_bits, &mut maxcode, free, &mut clear_flag, &mut out);
        }
    }
    emit(ent, &mut n_bits, &mut maxcode, free, &mut clear_flag, &mut out);
    emit(EOI, &mut n_bits, &mut maxcode, free, &mut clear_flag, &mut out);
    if nacc > 0 {
        out.push((acc & 0xff) as u8);
    }
    out
}

// ---------------------------------------------------------------- cena

/// Escala do GIF (2x: nítido em telas de alta densidade; o README mostra com metade da largura).
const K: f32 = 2.0;
const W: f32 = 720.0 * K;
const H: f32 = 370.0 * K;
const FPS: f32 = 20.0;
const TOTAL: f32 = 10.8;

fn ease_io(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Ponteiro do mouse (seta) com preenchimento por cobertura (supersampling 4x4).
fn fill_poly(cv: &mut Canvas, pts: &[(f32, f32)], c: Rgb, a: f32) {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &(x, y) in pts {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    let inside = |px: f32, py: f32| {
        let mut inn = false;
        let mut j = pts.len() - 1;
        for i in 0..pts.len() {
            let (xi, yi) = pts[i];
            let (xj, yj) = pts[j];
            if (yi > py) != (yj > py) && px < (xj - xi) * (py - yi) / (yj - yi) + xi {
                inn = !inn;
            }
            j = i;
        }
        inn
    };
    for py in y0.floor().max(0.0) as usize..(y1.ceil() as usize).min(cv.h) {
        for px in x0.floor().max(0.0) as usize..(x1.ceil() as usize).min(cv.w) {
            let mut n = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    if inside(px as f32 + (sx as f32 + 0.5) / 4.0, py as f32 + (sy as f32 + 0.5) / 4.0) {
                        n += 1;
                    }
                }
            }
            if n > 0 {
                cv.blend(px, py, c, a * n as f32 / 16.0);
            }
        }
    }
}

fn wallpaper(cv: &mut Canvas) {
    cv.fill_rrect_ca(0.0, 0.0, W, H, 0.0, |x, y| {
        let (u, v) = (x / W, y / H);
        let c = lerp3([0.05, 0.09, 0.26], [0.22, 0.12, 0.42], (u * 0.7 + v * 0.3).clamp(0.0, 1.0));
        let glow = (-(((u - 0.28) * 2.0).powi(2) + ((v - 0.32) * 2.4).powi(2))).exp();
        (lerp3(c, [0.30, 0.45, 0.95], glow * 0.5), 1.0)
    });
}

fn recolor(img: &Image, perm: [usize; 3]) -> Arc<Image> {
    let px = img
        .px
        .iter()
        .map(|&p| {
            let c = [(p >> 16) & 0xff, (p >> 8) & 0xff, p & 0xff];
            (p & 0xff00_0000) | (c[perm[0]] << 16) | (c[perm[1]] << 8) | c[perm[2]]
        })
        .collect();
    Arc::new(Image::new(img.w, img.h, px))
}

fn layer(w: f32, h: f32, f: impl FnOnce(&mut Canvas)) -> Image {
    let (w, h) = (w.ceil() as usize, h.ceil() as usize);
    let mut px = vec![0u32; w * h];
    f(&mut Canvas::new(w, h, &mut px));
    Image::plain(w, h, px)
}

#[test]
#[ignore]
fn demo_gif() {
    let s = K;
    let cfg = Config::default();
    let mut tr = TextRenderer::new();
    tr.set_scale(s);

    // Músicas de exemplo (nomes fictícios, capa gerada).
    let a = ui::sample_media();
    let art = a.art.clone().unwrap();
    let song = |title: &str, artist: &str, art: Arc<Image>, dur: f64| MediaInfo {
        title: title.into(),
        artist: artist.into(),
        art: Some(art),
        dur,
        pos: 0.0,
        ..ui::sample_media()
    };
    let songs = [
        song("Midnight Drive", "Aurora Lane", art.clone(), 231.0),
        song("Neon Skyline", "The Lumens", recolor(&art, [2, 0, 1]), 204.0),
        song("Golden Hour", "Paper Kites Club", recolor(&art, [1, 0, 2]), 247.0),
    ];

    // Fundo fixo: papel de parede + barra de tarefas (sem o widget).
    let bar = RectF::new(0.0, H - 48.0 * s, W, 48.0 * s);
    let clock_x = W - 64.0 * s;
    let bg = layer(W, H, |cv| {
        wallpaper(cv);
        cv.fill_round(bar, 0.0, [0.11, 0.11, 0.12], 0.96);
        cv.fill_rrect(Edges { x0: bar.x, y0: bar.y, x1: bar.right(), y1: bar.y + s }, 0.0, 0.10, [1.0; 3]);
        for k in 0..5 {
            let ix = W * 0.10 + k as f32 * 40.0 * s;
            cv.fill_round(RectF::new(ix, bar.cy() - 11.0 * s, 22.0 * s, 22.0 * s), 5.0 * s, [0.85; 3], if k == 0 { 0.9 } else { 0.30 });
        }
        ui::text(
            &mut DrawCtx { cv, tr: &mut tr, s },
            "12:34",
            RectF::new(clock_x, bar.y + 6.0 * s, 56.0 * s, 18.0 * s),
            Ink { font: Font::Caption, c: [0.92; 3], a: 1.0 },
        );
        ui::text(
            &mut DrawCtx { cv, tr: &mut tr, s },
            "23/11/2026",
            RectF::new(clock_x - 8.0 * s, bar.y + 24.0 * s, 70.0 * s, 18.0 * s),
            Ink { font: Font::Caption, c: [0.92; 3], a: 0.8 },
        );
        for (k, g) in ["\u{E995}", "\u{E701}", "\u{E70E}"].iter().enumerate() {
            ui::glyph(
                &mut DrawCtx { cv, tr: &mut tr, s },
                RectF::new(clock_x - (k as f32 + 1.0) * 26.0 * s - 12.0 * s, bar.y, 24.0 * s, bar.h),
                g,
                Ink { font: Font::IconSmall, c: [0.9; 3], a: 0.9 },
            );
        }
    });

    let wl = WLayout::build(s, 40.0 * s, &cfg, true, false);
    let wx = clock_x - 104.0 * s - wl.width;
    let wrect = RectF::new(wx, bar.y + 4.0 * s, wl.width, 40.0 * s);
    let cl = CLayout::build(s, &cfg, true);
    let m = ui::SHADOW_MARGIN * s;
    let card_x = (wx + 2.0 * s - m).min(W - cl.w + m - 16.0 * s).round();
    let card_y = (bar.y - (cl.h - m) - 10.0 * s).round();
    let abs = |r: RectF| (card_x + r.cx(), card_y + r.cy());

    // Caminho do mouse: (tempo, x, y).
    let (wcx, wcy) = (wrect.cx() - 30.0 * s, wrect.cy());
    let (px_, py_) = abs(cl.play);
    let (nx, ny) = abs(cl.next);
    let path = [
        (0.0, 250.0 * s, 150.0 * s),
        (0.5, 250.0 * s, 150.0 * s),
        (1.1, wcx, wcy),
        (1.6, wcx, wcy),
        (2.2, px_, py_),
        (3.5, px_, py_),
        (3.9, nx, ny),
        (4.4, nx, ny),
        (5.0, 170.0 * s, 130.0 * s),
        (TOTAL, 170.0 * s, 130.0 * s),
    ];
    let mouse = |t: f32| {
        let i = path.iter().rposition(|p| p.0 <= t).unwrap_or(0).min(path.len() - 2);
        let (t0, x0, y0) = path[i];
        let (t1, x1, y1) = path[i + 1];
        let k = ease_io((t - t0) / (t1 - t0).max(1e-3));
        (x0 + (x1 - x0) * k, y0 + (y1 - y0) * k)
    };
    let pressed = |t: f32, at: f32| (t - at).abs() < 0.07;

    let frames = (TOTAL * FPS) as usize;
    let mut out: Vec<Vec<u32>> = Vec::with_capacity(frames);
    for f in 0..frames {
        let t = f as f32 / FPS;
        let (mx, my) = mouse(t);
        // Estado do player.
        let (si, start, pos0) = if t < 4.0 {
            (0, 0.0, 96.0)
        } else if t < 5.9 {
            (1, 4.0, 0.0)
        } else {
            (2, 5.9, 0.0)
        };
        let paused = (2.5..3.2).contains(&t);
        let mut media = songs[si].clone();
        let played = if si == 0 { (t.min(2.5) - start) + (t - 3.2).max(0.0) } else { t - start };
        media.pos = pos0 + played.max(0.0) as f64;
        media.playing = !paused;
        let colors = Colors {
            palette: cfg.palette,
            accent: [0.93, 0.32, 0.62],
            accent_light: [0.98, 0.62, 0.80],
            light_taskbar: false,
            album: media.art.as_ref().map(|a| a.vibrant),
        };
        let pb = Playback { playing: !paused, shuffle: media.shuffle, repeat: media.repeat, pos: media.pos, seek_preview: None, volume: 0.62, muted: false };

        // Card: abre após o clique (1.3 s) e fecha quando o mouse sai (5.0 s).
        let open = ui::ease_out_cubic(((t - 1.3) / 0.25).clamp(0.0, 1.0)) * (1.0 - ui::ease_out_cubic(((t - 5.0) / 0.22).clamp(0.0, 1.0)));
        let on_widget = wrect.contains(mx, my);
        let mut px = bg.px.clone();
        {
            let mut cv = Canvas::new(W as usize, H as usize, &mut px);
            let widget = layer(wl.width, 40.0 * s, |c| {
                let it = Interact {
                    hover: on_widget.then_some(Hit::Info),
                    pressed: (on_widget && pressed(t, 1.25)).then_some(Hit::Info),
                    drag: None,
                    ..Default::default()
                };
                let fr = WidgetFrame {
                    cfg: &cfg,
                    media: &media,
                    theme: ui::widget_theme(&cfg, &colors, &media),
                    colors: &colors,
                    it,
                    pb,
                    time: t,
                    viz: None,
                    flyout_open: open > 0.5,
                    s,
                    change: None,
                    launchers: &[],
                };
                ui::draw_widget(c, &mut tr, &wl, &fr);
            });
            cv.draw_image(wrect, &widget, 0.0, 1.0);

            if open > 0.01 {
                let card = layer(cl.w, cl.h, |c| {
                    let hover = if cl.play.contains(mx - card_x, my - card_y) {
                        Some(Hit::Play)
                    } else if cl.next.contains(mx - card_x, my - card_y) {
                        Some(Hit::Next)
                    } else {
                        None
                    };
                    let down = pressed(t, 2.5) || pressed(t, 3.2) || pressed(t, 4.0);
                    let it = Interact { hover, pressed: if down { hover } else { None }, drag: None, ..Default::default() };
                    let fr = CardFrame {
                        cfg: &cfg,
                        colors: &colors,
                        media: &media,
                        theme: ui::card_theme(&cfg, &colors, &media),
                        it,
                        pb,
                        s,
                        backdrop: None,
                        hint: None,
                        launchers: &[],
                        viz: None,
                        mixer: None,
                    };
                    ui::draw_card(c, &mut tr, &cl, &fr);
                });
                let slide = ((1.0 - open) * 14.0 * s).round();
                cv.draw_image(RectF::new(card_x, card_y + slide, cl.w.ceil(), cl.h.ceil()), &card, 0.0, open);
            }

            // "A seguir": a música 2 terminou e o player passou sozinho para a 3.
            let tp = t - 5.9;
            let total = cfg.popup_secs as f32 * 0.6;
            if (0.0..total).contains(&tp) {
                let (uw, uh) = ui::upnext_size(s);
                let e = if tp < 0.45 {
                    ui::ease_out_cubic(tp / 0.45)
                } else if tp > total - 0.4 {
                    1.0 - ui::ease_out_cubic((tp - (total - 0.4)) / 0.4)
                } else {
                    1.0
                };
                let pop = layer(uw, uh, |c| {
                    let th = ui::card_theme(&cfg, &colors, &media);
                    ui::draw_upnext(
                        &mut DrawCtx { cv: c, tr: &mut tr, s },
                        &ui::UpNextFrame { cfg: &cfg, colors: &colors, media: &media, th: &th, t: tp, total, backdrop: None },
                    );
                });
                let ux = (wx + 2.0 * s - m).min(W - uw + m - 16.0 * s).round();
                let uy = (bar.y - (uh - m) - 10.0 * s + (1.0 - e) * 18.0 * s).round();
                cv.draw_image(RectF::new(ux, uy, uw.ceil(), uh.ceil()), &pop, 0.0, e);
            }

            // Aviso de Caps Lock (embaixo, no meio).
            let to = t - 9.0;
            let secs = cfg.osd_duration as f32 / 10.0;
            if (0.0..secs).contains(&to) {
                let (ow, oh) = ui::osd_size(s, &cfg);
                let e = if to < 0.25 {
                    ui::ease_out_cubic(to / 0.25)
                } else if to > secs - 0.3 {
                    1.0 - ui::ease_out_cubic((to - (secs - 0.3)) / 0.3)
                } else {
                    1.0
                };
                let osd = layer(ow, oh, |c| {
                    let th = ui::osd_theme(&cfg, &colors);
                    ui::draw_osd(
                        &mut DrawCtx { cv: c, tr: &mut tr, s },
                        &ui::OsdFrame { cfg: &cfg, colors: &colors, th: &th, key: crate::i18n::tr("Caps Lock"), num: false, on: true, t: to, backdrop: None },
                    );
                });
                let ox = (W / 2.0 - ow / 2.0).round();
                let oy = (bar.y - oh + m - 20.0 * s + (1.0 - e) * 14.0 * s).round();
                cv.draw_image(RectF::new(ox, oy, ow.ceil(), oh.ceil()), &osd, 0.0, e);
            }
            cursor_scaled(&mut cv, mx.round(), my.round(), s);
        }
        out.push(px);
    }

    let samples: Vec<&[u32]> = out.iter().step_by(12).map(|v| v.as_slice()).collect();
    let mut gif = Gif::new(W as usize, H as usize, &samples);
    for f in &out {
        gif.frame(f, (100.0 / FPS) as u16);
    }
    let bytes = gif.finish();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs").join("screenshots").join("demo.gif");
    std::fs::write(&path, &bytes).unwrap();
    println!("{} ({} quadros, {:.1} MB)", path.display(), frames, bytes.len() as f64 / 1e6);
}

// ---------------------------------------------------------------- GIFs do Mac

/// GIFs do README do Mac, em 2x (nítidos em telas Retina): a ilha num MacBook
/// com notch e num Mac sem notch. Abre com o mouse, pausa, pula a música,
/// fecha, "A seguir" e aviso de Caps Lock. Desenhados pelo próprio código
/// (no Mac do CI saem com SF Pro e SF Symbols).
///
/// ```bash
/// TASKBEAT_LANG=pt cargo test --release mac_gifs -- --ignored
/// ```
#[test]
#[ignore]
fn mac_gifs() {
    for (name, notch) in [("mac-notch.gif", true), ("mac-sem-notch.gif", false)] {
        mac_gif(name, notch);
    }
}

fn mac_gif(name: &str, has_notch: bool) {
    use crate::notch::{self as nd, Geom, NLayout, NotchFrame};
    const S: f32 = 2.0;
    const MW: f32 = 720.0 * S;
    const MH: f32 = 340.0 * S;
    const MFPS: f32 = 20.0;
    const MTOTAL: f32 = 12.0;

    let cfg = Config::default();
    let mut tr = TextRenderer::new();
    tr.set_scale(S);
    let a = ui::sample_media();
    let art = a.art.clone().unwrap();
    let song = |title: &str, artist: &str, album: &str, art: Arc<Image>, dur: f64| MediaInfo {
        title: title.into(),
        artist: artist.into(),
        album: album.into(),
        art: Some(art),
        dur,
        pos: 0.0,
        ..ui::sample_media()
    };
    let songs = [
        song("Midnight Drive", "Aurora Lane", "City Lights", art.clone(), 231.0),
        song("Neon Skyline", "The Lumens", "Afterglow", recolor(&art, [2, 0, 1]), 204.0),
        song("Golden Hour", "Paper Kites Club", "Summer Tapes", recolor(&art, [1, 0, 2]), 247.0),
    ];
    let colors0 = Colors { palette: cfg.palette, accent: [0.0, 0.48, 1.0], accent_light: [0.25, 0.6, 1.0], light_taskbar: false, album: None };

    // Tela: notch de 196×32 pt (MacBook) ou barra de menus de 24 pt sem notch.
    let g = if has_notch { Geom { notch_w: 196.0 * S, notch_h: 32.0 * S } } else { Geom { notch_w: 0.0, notch_h: 24.0 * S } };
    let l = NLayout::build(S, g, &cfg, true);
    let ox = ((MW - l.w) / 2.0).round();
    let band = l.band;

    // Fundo fixo: papel de parede, barra de menus, Dock genérico e o notch.
    let dock = RectF::new(MW / 2.0 - 150.0 * S, MH - 58.0 * S, 300.0 * S, 50.0 * S);
    let bg = layer(MW, MH, |cv| {
        cv.fill_rrect_ca(0.0, 0.0, MW, MH, 0.0, |x, y| {
            let (u, v) = (x / MW, y / MH);
            let base = lerp3([0.16, 0.36, 0.78], [0.62, 0.30, 0.62], (u * 0.6 + v * 0.4).clamp(0.0, 1.0));
            (lerp3(base, [0.95, 0.62, 0.38], ((v - 0.45) * 1.5).clamp(0.0, 1.0) * 0.6), 1.0)
        });
        cv.fill_rrect(Edges { x0: 0.0, y0: 0.0, x1: MW, y1: band }, 0.0, 0.30, [0.0; 3]);
        let left = if has_notch { "Música   Arquivo   Editar" } else { "Música   Arquivo   Editar   Ver" };
        ui::glyph(
            &mut DrawCtx { cv, tr: &mut tr, s: S },
            RectF::new(12.0 * S, 0.0, 22.0 * S, band),
            G_MUSIC,
            Ink { font: Font::IconSmall, c: [1.0; 3], a: 0.95 },
        );
        ui::text(&mut DrawCtx { cv, tr: &mut tr, s: S }, left, RectF::new(42.0 * S, 0.0, 260.0 * S, band), Ink { font: Font::Body, c: [1.0; 3], a: 0.95 });
        ui::text_right(&mut DrawCtx { cv, tr: &mut tr, s: S }, "Ter 24 nov  12:34", MW - 14.0 * S, 0.0, band, Ink { font: Font::Body, c: [1.0; 3], a: 0.95 });
        cv.fill_round(dock, 16.0 * S, [1.0; 3], 0.22);
        cv.stroke_round(dock, 16.0 * S, S, [1.0; 3], 0.25);
        let cols: [Rgb; 6] = [[0.25, 0.55, 0.98], [0.98, 0.35, 0.40], [0.35, 0.80, 0.45], [0.98, 0.75, 0.25], [0.65, 0.45, 0.95], [0.55, 0.58, 0.62]];
        for (k, c) in cols.iter().enumerate() {
            let r = RectF::new(dock.x + 12.0 * S + k as f32 * 47.0 * S, dock.y + 6.0 * S, 38.0 * S, 38.0 * S);
            cv.fill_round(r, 9.0 * S, *c, 0.95);
        }
        if has_notch {
            let n = l.notch.offset(ox, 0.0);
            cv.fill_rrect(Edges { x0: n.x, y0: -12.0 * S, x1: n.right(), y1: n.bottom() }, 10.0 * S, 1.0, [0.0; 3]);
        }
    });

    // Pontos de interesse na tela (coordenadas da cena).
    let at = |r: RectF| (ox + r.cx(), r.cy());
    let (ix, iy) = (ox + l.c_art.cx() + 40.0 * S, band / 2.0);
    let (px_, py_) = at(l.play);
    let (nx, ny) = at(l.next);
    let path = [
        (0.0, 470.0 * S, 230.0 * S),
        (0.4, 470.0 * S, 230.0 * S),
        (1.0, ix, iy),
        (1.9, ix, iy + 40.0 * S),
        (2.4, px_, py_),
        (3.6, px_, py_),
        (4.0, nx, ny),
        (4.7, nx, ny),
        (5.3, 520.0 * S, 290.0 * S),
        (MTOTAL, 520.0 * S, 290.0 * S),
    ];
    let mouse = |t: f32| {
        let i = path.iter().rposition(|p| p.0 <= t).unwrap_or(0).min(path.len() - 2);
        let (t0, x0, y0) = path[i];
        let (t1, x1, y1) = path[i + 1];
        let k = ease_io((t - t0) / (t1 - t0).max(1e-3));
        (x0 + (x1 - x0) * k, y0 + (y1 - y0) * k)
    };
    let pressed = |t: f32, at: f32| (t - at).abs() < 0.07;

    // Abre ao passar o mouse (1,15 s), fecha quando ele sai (5,7 s).
    let open_at = |t: f32| {
        if t < 1.15 {
            0.0
        } else if t < 5.7 {
            nd::grow((t - 1.15) / 0.48)
        } else {
            1.0 - nd::shrink((t - 5.7) / 0.30)
        }
    };
    // "A seguir": a música 2 acabou sozinha às 6,6 s.
    let (peek_on, peek_off) = (6.6f32, 9.3f32);
    let peek_at = |t: f32| {
        if t < peek_on {
            0.0
        } else if t < peek_off {
            nd::grow((t - peek_on) / 0.48)
        } else {
            1.0 - nd::shrink((t - peek_off) / 0.30)
        }
    };

    let frames = (MTOTAL * MFPS) as usize;
    let mut out: Vec<Vec<u32>> = Vec::with_capacity(frames);
    let (sw, sh) = (l.w.ceil() as usize, l.h.ceil() as usize);
    for f in 0..frames {
        let t = f as f32 / MFPS;
        let (mx, my) = mouse(t);
        let (si, start, pos0) = if t < 4.2 {
            (0, 0.0, 96.0)
        } else if t < peek_on {
            (1, 4.2, 196.0)
        } else {
            (2, peek_on, 0.0)
        };
        let paused = (2.6..3.3).contains(&t);
        let mut media = songs[si].clone();
        let played = if si == 0 { (t.min(2.6) - start) + (t - 3.3).max(0.0) } else { t - start };
        media.pos = pos0 + played.max(0.0) as f64;
        media.playing = !paused;
        let colors = Colors { album: media.art.as_ref().map(|a| a.vibrant), ..colors0 };
        let open = open_at(t);
        let peek = peek_at(t);
        // Barras: espectro de mentira, animado (parado na pausa).
        let values: Vec<f32> = (0..cfg.bars)
            .map(|i| if paused { 0.05 } else { (0.30 + 0.62 * ((t * (5.0 + i as f32 * 1.3) + i as f32 * 1.9).sin() * 0.5 + 0.5)) * (1.0 - i as f32 * 0.05) })
            .collect();
        let peaks: Vec<f32> = values.iter().map(|v| (v + 0.1).min(1.0)).collect();
        let lx = mx - ox;
        let hover = if open > 0.85 { l.hit(lx, my, true) } else { None };
        let down = pressed(t, 2.6) || pressed(t, 3.3) || pressed(t, 4.2);
        let change = if (4.2..4.75).contains(&t) { Some((&songs[0], (t - 4.2) / 0.55)) } else { None };
        let fr = NotchFrame {
            cfg: &cfg,
            colors: &colors,
            media: &media,
            theme: nd::theme(&cfg, &colors, &media),
            it: Interact { hover, pressed: if down { hover } else { None }, drag: None, ..Default::default() },
            pb: Playback { playing: !paused, shuffle: media.shuffle, repeat: media.repeat, pos: media.pos, seek_preview: None, volume: 0.62, muted: false },
            time: t,
            viz: Some((&values, &peaks)),
            open,
            peek,
            peek_t: (t - peek_on).max(0.0),
            peek_total: peek_off - peek_on + 0.3,
            hint: None,
            change,
            launchers: &[],
            wing_app: None,
        };
        let mut island = vec![0u32; sw * sh];
        nd::draw(&mut Canvas::new(sw, sh, &mut island), &mut tr, &l, &fr, &mut Vec::new());
        let mut px = bg.px.clone();
        {
            let mut cv = Canvas::new(MW as usize, MH as usize, &mut px);
            cv.composite(ox as i32, 0, &island, sw, sh, 1.0);

            // Aviso de Caps Lock (embaixo, acima do Dock), com zoom.
            let to = t - 9.8;
            let secs = cfg.osd_duration as f32 / 10.0;
            if (0.0..secs).contains(&to) {
                let (ow, oh) = ui::osd_size(S, &cfg);
                let e = if to < 0.3 {
                    ui::ease_enter(to / 0.3)
                } else if to > secs - 0.22 {
                    1.0 - ui::ease_exit((to - (secs - 0.22)) / 0.22)
                } else {
                    1.0
                };
                let osd = layer(ow, oh, |c| {
                    let th = ui::osd_theme(&cfg, &colors0);
                    ui::draw_osd(
                        &mut DrawCtx { cv: c, tr: &mut tr, s: S },
                        &ui::OsdFrame { cfg: &cfg, colors: &colors0, th: &th, key: crate::i18n::tr("Caps Lock"), num: false, on: true, t: to, backdrop: None },
                    );
                });
                let k = 0.88 + 0.12 * e;
                let (zw, zh) = (ow * k, oh * k);
                let m = ui::SHADOW_MARGIN * S;
                let cy = dock.y - 18.0 * S - (oh - 2.0 * m) / 2.0;
                cv.draw_image(RectF::new((MW / 2.0 - zw / 2.0).round(), (cy - zh / 2.0).round(), zw.round(), zh.round()), &osd, 0.0, e);
            }
            cursor_scaled(&mut cv, mx.round(), my.round(), S);
        }
        out.push(px);
    }

    let samples: Vec<&[u32]> = out.iter().step_by(10).map(|v| v.as_slice()).collect();
    let mut gif = Gif::new(MW as usize, MH as usize, &samples);
    for f in &out {
        gif.frame(f, (100.0 / MFPS) as u16);
    }
    let bytes = gif.finish();
    let dir = std::env::var_os("TASKBEAT_SHOTS_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs").join("screenshots"));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, &bytes).unwrap();
    println!("{} ({} quadros, {:.1} MB)", path.display(), frames, bytes.len() as f64 / 1e6);
}

/// Ponteiro do mouse na escala `k` (2 = Retina).
fn cursor_scaled(cv: &mut Canvas, x: f32, y: f32, k: f32) {
    let outer = [(0.0, 0.0), (0.0, 18.0), (4.4, 14.0), (7.6, 21.0), (10.4, 19.8), (7.3, 13.0), (13.0, 13.0)];
    let inner = [(1.3, 3.0), (1.3, 15.0), (4.8, 11.9), (8.2, 19.2), (9.0, 18.8), (5.6, 11.6), (10.2, 11.6)];
    let shadow: Vec<(f32, f32)> = outer.iter().map(|&(a, b)| (x + (a + 1.0) * k, y + (b + 1.5) * k)).collect();
    fill_poly(cv, &shadow, [0.0; 3], 0.25);
    fill_poly(cv, &outer.map(|(a, b)| (x + a * k, y + b * k)), [0.0; 3], 1.0);
    fill_poly(cv, &inner.map(|(a, b)| (x + a * k, y + b * k)), [1.0; 3], 1.0);
}

// ---------------------------------------------------------------- animações do card

/// Rótulos dos estilos de abrir e fechar do card nos GIFs.
const ANIM_NAMES: [(CardAnim, &str); 8] = [
    (CardAnim::Smooth, "Suave (a de hoje)"),
    (CardAnim::Slide, "Deslizar da barra"),
    (CardAnim::Rise, "Subir"),
    (CardAnim::Drop, "Descer"),
    (CardAnim::Pop, "Estourar"),
    (CardAnim::Zoom, "Zoom"),
    (CardAnim::Fade, "Esmaecer"),
    (CardAnim::None, "Nenhuma"),
];

/// Quadros de uma grade de cenas (barra + widget + card) em que o card abre,
/// fica aberto e fecha em cada estilo, todos ao mesmo tempo. `slow`: câmera
/// lenta (0,35 = quase 3x mais devagar). Devolve (largura, altura, quadros).
fn anim_grid(styles: &[CardAnim], cols: usize, s: f32, slow: f32, speed: AnimSpeed, fps: f32) -> (usize, usize, Vec<Vec<u32>>) {
    use crate::anim::{self, Ctx, Stage, Toggle, Which};
    let cfg = Config::default();
    let mut tr = TextRenderer::new();
    tr.set_scale(s);
    let media = ui::sample_media();
    let colors = Colors {
        palette: cfg.palette,
        accent: [0.93, 0.32, 0.62],
        accent_light: [0.98, 0.62, 0.80],
        light_taskbar: false,
        album: media.art.as_ref().map(|a| a.vibrant),
    };
    let pb = Playback { playing: true, shuffle: media.shuffle, repeat: media.repeat, pos: 96.0, seek_preview: None, volume: 0.62, muted: false };
    let theme = ui::card_theme(&cfg, &colors, &media);
    let cl = CLayout::build(s, &cfg, true).with_mixer(Some(0), 0.0, 0.0, crate::shared::MIXER_ROWS, s);
    let wl = WLayout::build(s, 40.0 * s, &cfg, true, false);
    let m = ui::SHADOW_MARGIN * s;

    // Card parado (o mesmo em todos os quadros) e o widget aberto/fechado.
    let empty = crate::shared::MixerState::default();
    let viz: &[f32] = &[0.55, 0.9, 0.62, 0.38, 0.74, 0.5];
    let card = layer(cl.w, cl.h, |c| {
        let f = CardFrame {
            cfg: &cfg,
            colors: &colors,
            media: &media,
            theme,
            it: Interact::default().styled(&cfg),
            pb,
            s,
            backdrop: None,
            hint: None,
            launchers: &[],
            viz: Some(viz),
            mixer: Some(&empty),
        };
        ui::draw_card(c, &mut tr, &cl, &f);
    });
    let widget = |open: bool, tr: &mut TextRenderer| {
        layer(wl.width, 40.0 * s, |c| {
            let fr = WidgetFrame {
                cfg: &cfg,
                media: &media,
                theme: ui::widget_theme(&cfg, &colors, &media),
                colors: &colors,
                it: Interact::default().styled(&cfg),
                pb,
                time: 1.0,
                viz: None,
                flyout_open: open,
                s,
                change: None,
                launchers: &[],
            };
            ui::draw_widget(c, tr, &wl, &fr);
        })
    };
    let (w_closed, w_open) = (widget(false, &mut tr), widget(true, &mut tr));

    // Cena: rótulo em cima, espaço para o card e a barra embaixo.
    let (cw, ch) = ((cl.w + 24.0 * s).ceil(), (30.0 * s + cl.h + 44.0 * s).ceil());
    let rows = styles.len().div_ceil(cols);
    let (gw, gh) = ((cw * cols as f32) as usize, (ch * rows as f32) as usize);
    let cell = |i: usize| ((i % cols) as f32 * cw, (i / cols) as f32 * ch);
    let bar_h = 48.0 * s;
    let bg = layer(gw as f32, gh as f32, |cv| {
        for (i, style) in styles.iter().enumerate() {
            let (x0, y0) = cell(i);
            let r = RectF::new(x0, y0, cw, ch);
            cv.fill_rrect_ca(r.x, r.y, r.right(), r.bottom(), 0.0, |x, y| {
                let (u, v) = ((x - r.x) / r.w, (y - r.y) / r.h);
                let c = lerp3([0.05, 0.09, 0.26], [0.22, 0.12, 0.42], (u * 0.7 + v * 0.3).clamp(0.0, 1.0));
                let glow = (-(((u - 0.3) * 2.0).powi(2) + ((v - 0.3) * 2.4).powi(2))).exp();
                (lerp3(c, [0.30, 0.45, 0.95], glow * 0.5), 1.0)
            });
            let bar = RectF::new(x0, y0 + ch - bar_h, cw, bar_h);
            cv.fill_round(bar, 0.0, [0.11, 0.11, 0.12], 0.97);
            cv.fill_rrect(Edges { x0: bar.x, y0: bar.y, x1: bar.right(), y1: bar.y + s }, 0.0, 0.10, [1.0; 3]);
            ui::text(
                &mut DrawCtx { cv, tr: &mut tr, s },
                "12:34",
                RectF::new(bar.right() - 48.0 * s, bar.y + 15.0 * s, 44.0 * s, 18.0 * s),
                Ink { font: Font::Caption, c: [0.92; 3], a: 1.0 },
            );
            let name = ANIM_NAMES.iter().find(|(a, _)| a == style).map(|(_, n)| *n).unwrap_or("");
            ui::text(
                &mut DrawCtx { cv, tr: &mut tr, s },
                crate::i18n::tr(name),
                RectF::new(x0 + 12.0 * s, y0 + 6.0 * s, cw - 24.0 * s, 22.0 * s),
                Ink { font: Font::BodyStrong, c: [1.0; 3], a: 0.95 },
            );
            // Divisória entre as cenas.
            cv.fill_rrect(Edges { x0: x0 + cw - s, y0, x1: x0 + cw, y1: y0 + ch }, 0.0, 0.5, [0.0; 3]);
            cv.fill_rrect(Edges { x0, y0: y0 + ch - s, x1: x0 + cw, y1: y0 + ch }, 0.0, 0.5, [0.0; 3]);
        }
    });

    // Linha do tempo (tempo do app): clica em 0,3 s, fecha em 1,6 s, recomeça em 2,5 s.
    let (t_open, t_close, t_end) = (0.3, 1.6, 2.5);
    let frames = (t_end / slow * fps).round() as usize;
    let dt = slow / fps;
    let mut toggles = vec![Toggle::default(); styles.len()];
    let mut out = Vec::with_capacity(frames);
    for f in 0..frames {
        let t = f as f32 * dt;
        let mut px = bg.px.clone();
        {
            let mut cv = Canvas::new(gw, gh, &mut px);
            for (i, style) in styles.iter().enumerate() {
                let (x0, y0) = cell(i);
                let open = (t_open..t_close).contains(&t);
                toggles[i].step(open, dt, *style, speed, Which::Card);
                let bar_y = y0 + ch - bar_h;
                let wx = x0 + cw - 56.0 * s - wl.width;
                cv.set_clip(RectF::new(x0, y0, cw - s, ch - s));
                let wimg = if toggles[i].v > 0.5 || open { &w_open } else { &w_closed };
                cv.draw_image(RectF::new(wx, bar_y + 4.0 * s, wl.width.ceil(), (40.0 * s).ceil()), wimg, 0.0, 1.0);
                // Card acima do widget, como no app (alinhado à capa, sem sair da cena).
                let art_x = wl.art.map(|a| a.x).unwrap_or(0.0);
                let card_x = (wx + art_x - m - 6.0 * s).min(x0 + cw - cl.w + m - 8.0 * s).round();
                let card_y = (bar_y - (cl.h - m) - 10.0 * s).round();
                let art_cx = wx + wl.art.map(|a| a.cx()).unwrap_or(0.0);
                let st = Stage { body: cl.card, radius: cl.radius, anchor_x: art_cx - card_x, bar_below: true, accent: theme.accent, s };
                let ctx = Ctx { bar_below: true, travel: (bar_y - (card_y + cl.card.y)) / s };
                let pose = toggles[i].pose(*style, Which::Card, ctx);
                if toggles[i].v > 0.0 {
                    anim::draw_posed(&mut cv, &card, card_x, card_y, &st, &pose, Some(bar_y));
                }
                cv.set_clip(RectF::new(0.0, 0.0, gw as f32, gh as f32));
            }
        }
        out.push(px);
    }
    (gw, gh, out)
}

fn save_gif(dir: &std::path::Path, name: &str, (w, h, frames): (usize, usize, Vec<Vec<u32>>), fps: f32) {
    let samples: Vec<&[u32]> = frames.iter().step_by(9).map(|v| v.as_slice()).collect();
    let mut gif = Gif::new(w, h, &samples);
    for f in &frames {
        gif.frame(f, (100.0 / fps).round() as u16);
    }
    let bytes = gif.finish();
    let path = dir.join(name);
    std::fs::write(&path, &bytes).unwrap();
    println!("{} ({}x{}, {} quadros, {:.1} MB)", path.display(), w, h, frames.len(), bytes.len() as f64 / 1e6);
}

/// GIFs das animações de abrir e fechar do card: todos os estilos lado a
/// lado (na velocidade normal e em câmera lenta) e, com `TASKBEAT_ANIM_EACH`,
/// um de cada estilo. Na pasta `TASKBEAT_SHOTS_DIR` (ou `docs/screenshots`).
///
/// ```powershell
/// $env:TASKBEAT_LANG="pt"; cargo test --release card_anims -- --ignored
/// ```
#[test]
#[ignore]
fn card_anims() {
    let dir = std::env::var_os("TASKBEAT_SHOTS_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs").join("screenshots"));
    std::fs::create_dir_all(&dir).unwrap();
    let all: Vec<CardAnim> = ANIM_NAMES.iter().map(|(a, _)| *a).collect();
    save_gif(&dir, "card-anims.gif", anim_grid(&all, 4, 1.0, 1.0, AnimSpeed::Normal, 50.0), 50.0);
    let slow = anim_grid(&all, 4, 1.0, 0.35, AnimSpeed::Normal, 25.0);
    // Quadros soltos da câmera lenta (para conferir de perto): tempo do app.
    if std::env::var_os("TASKBEAT_ANIM_FRAMES").is_some() {
        let dt = 0.35 / 25.0;
        for t in [0.33f32, 0.37, 0.42, 0.48, 0.56, 0.7, 1.63, 1.67, 1.72, 1.78] {
            let f = ((t / dt).round() as usize).min(slow.2.len() - 1);
            crate::png::save(&dir.join(format!("quadro-{:04}.png", (t * 1000.0) as u32)), slow.0, slow.1, &slow.2[f]);
        }
    }
    save_gif(&dir, "card-anims-lento.gif", slow, 25.0);
    if std::env::var_os("TASKBEAT_ANIM_EACH").is_some() {
        for (a, _) in ANIM_NAMES {
            let file = format!("card-anim-{}.gif", format!("{a:?}").to_lowercase());
            save_gif(&dir, &file, anim_grid(&[a], 1, 1.5, 1.0, AnimSpeed::Normal, 50.0), 50.0);
        }
    }
}

// ------------------------------------------------ protótipo do PR-41b (espera a aprovação do dono, por estilo)

const SPEED_NAMES: [(AnimSpeed, &str); 3] = [(AnimSpeed::Fast, "rapida"), (AnimSpeed::Normal, "normal"), (AnimSpeed::Slow, "lenta")];

/// Os cliques da demonstração: (instante, abre?, o que mostra). O último é o fim.
fn proto_script(style: CardAnim, speed: AnimSpeed) -> Vec<(f32, bool, &'static str)> {
    use crate::anim::{Phase, Which, duration};
    let d = |p| duration(style, p, speed, Which::Card).max(0.1);
    let (o, c) = (d(Phase::Open), d(Phase::Close));
    let mut t = 0.0;
    let mut out = Vec::new();
    for (wait, open, what) in [
        (0.3, true, "Abrir"),
        (o * 1.25 + 0.45, false, "Fechar"),
        (c * 1.25 + 0.45, true, "Abrir e fechar no meio"),
        (o * 0.4, false, "Abrir e fechar no meio"),
        (c * 1.25 + 0.55, true, "Abrir"),
        (o * 1.25 + 0.45, false, "Fechar e reabrir no meio"),
        (c * 0.5, true, "Fechar e reabrir no meio"),
        (o * 1.25 + 0.45, false, "Fechar"),
        (c * 1.25 + 0.5, false, "fim"),
    ] {
        t += wait;
        out.push((t, open, what));
    }
    out
}

/// Instante, abre?, o que mostra, e a pose e se está à vista, antes e depois.
type ProtoStep = (f32, bool, &'static str, crate::anim::Pose, bool, crate::anim::Pose, bool);

/// Antes (o `Toggle`) e depois (as molas) lado a lado, com os mesmos cliques.
fn proto_pair(style: CardAnim, speed: AnimSpeed, slow: f32, fps: f32, dump: Option<&std::path::Path>) -> (usize, usize, Vec<Vec<u32>>) {
    use crate::anim::{self, Ctx, Pose, Stage, Toggle, Which};
    use crate::card_motion::CardMotion;
    let s = 1.0;
    let cfg = Config::default();
    let mut tr = TextRenderer::new();
    tr.set_scale(s);
    let media = ui::sample_media();
    let colors = Colors {
        palette: cfg.palette,
        accent: [0.93, 0.32, 0.62],
        accent_light: [0.98, 0.62, 0.80],
        light_taskbar: false,
        album: media.art.as_ref().map(|a| a.vibrant),
    };
    let pb = Playback { playing: true, shuffle: media.shuffle, repeat: media.repeat, pos: 96.0, seek_preview: None, volume: 0.62, muted: false };
    let theme = ui::card_theme(&cfg, &colors, &media);
    let cl = CLayout::build(s, &cfg, true).with_mixer(Some(0), 0.0, 0.0, crate::shared::MIXER_ROWS, s);
    let wl = WLayout::build(s, 40.0 * s, &cfg, true, false);
    let m = ui::SHADOW_MARGIN * s;
    let empty = crate::shared::MixerState::default();
    let viz: &[f32] = &[0.55, 0.9, 0.62, 0.38, 0.74, 0.5];
    let card = layer(cl.w, cl.h, |c| {
        let f = CardFrame {
            cfg: &cfg,
            colors: &colors,
            media: &media,
            theme,
            it: Interact::default().styled(&cfg),
            pb,
            s,
            backdrop: None,
            hint: None,
            launchers: &[],
            viz: Some(viz),
            mixer: Some(&empty),
        };
        ui::draw_card(c, &mut tr, &cl, &f);
    });
    let widget = |open: bool, tr: &mut TextRenderer| {
        layer(wl.width, 40.0 * s, |c| {
            let fr = WidgetFrame {
                cfg: &cfg,
                media: &media,
                theme: ui::widget_theme(&cfg, &colors, &media),
                colors: &colors,
                it: Interact::default().styled(&cfg),
                pb,
                time: 1.0,
                viz: None,
                flyout_open: open,
                s,
                change: None,
                launchers: &[],
            };
            ui::draw_widget(c, tr, &wl, &fr);
        })
    };
    let (w_closed, w_open) = (widget(false, &mut tr), widget(true, &mut tr));
    let (cw, ch) = ((cl.w + 24.0 * s).ceil(), (64.0 * s + cl.h + 44.0 * s).ceil());
    let (gw, gh) = ((cw * 2.0) as usize, ch as usize);
    let bar_h = 48.0 * s;
    let name = ANIM_NAMES.iter().find(|(a, _)| *a == style).map(|(_, n)| *n).unwrap_or("").trim_end_matches(" (a de hoje)");
    let vel = SPEED_NAMES.iter().find(|(a, _)| *a == speed).map(|(_, n)| *n).unwrap_or("").replace("rapida", "rápida");
    let cam = if slow < 1.0 { " (câmera lenta)" } else { "" };
    let script = proto_script(style, speed);
    let mut bgs = std::collections::HashMap::new();
    let mut bg_for = |what: &'static str, tr: &mut TextRenderer| -> Vec<u32> {
        bgs.entry(what)
            .or_insert_with(|| {
                layer(gw as f32, gh as f32, |cv| {
                    for i in 0..2 {
                        let x0 = i as f32 * cw;
                        let r = RectF::new(x0, 0.0, cw, ch);
                        cv.fill_rrect_ca(r.x, r.y, r.right(), r.bottom(), 0.0, |x, y| {
                            let (u, v) = ((x - r.x) / r.w, (y - r.y) / r.h);
                            (lerp3([0.05, 0.09, 0.26], [0.22, 0.12, 0.42], (u * 0.7 + v * 0.3).clamp(0.0, 1.0)), 1.0)
                        });
                        let bar = RectF::new(x0, ch - bar_h, cw, bar_h);
                        cv.fill_round(bar, 0.0, [0.11, 0.11, 0.12], 0.97);
                        let title = format!("{}: {name}, {vel}{cam}", if i == 0 { "ANTES" } else { "DEPOIS" });
                        ui::text(
                            &mut DrawCtx { cv, tr, s },
                            &title,
                            RectF::new(x0 + 12.0, 6.0, cw - 24.0, 22.0),
                            Ink { font: Font::BodyStrong, c: [1.0; 3], a: 0.95 },
                        );
                        ui::text(
                            &mut DrawCtx { cv, tr, s },
                            what,
                            RectF::new(x0 + 12.0, 28.0, cw - 24.0, 20.0),
                            Ink { font: Font::Caption, c: [1.0; 3], a: 0.8 },
                        );
                        cv.fill_rrect(Edges { x0: x0 + cw - 1.0, y0: 0.0, x1: x0 + cw, y1: ch }, 0.0, 0.5, [0.0; 3]);
                    }
                })
                .px
                .clone()
            })
            .clone()
    };
    let place = |i: usize| {
        let x0 = i as f32 * cw;
        let bar_y = ch - bar_h;
        let wx = x0 + cw - 56.0 * s - wl.width;
        let art_x = wl.art.map(|a| a.x).unwrap_or(0.0);
        let card_x = (wx + art_x - m - 6.0 * s).min(x0 + cw - cl.w + m - 8.0 * s).round();
        let card_y = (bar_y - (cl.h - m) - 10.0 * s).round();
        (bar_y, wx, card_x, card_y)
    };
    let (bar_y, _, _, card_y) = place(0);
    let ctx = Ctx { bar_below: true, travel: (bar_y - (card_y + cl.card.y)) / s };
    let t_end = script.last().unwrap().0;
    let state = |t: f32| script.iter().rev().find(|e| e.0 <= t).copied().unwrap_or((0.0, false, "Abrir"));
    // Simula a `rate` quadros por segundo, com os cliques no quadro certo.
    let simulate = |rate: f32| -> Vec<(f32, bool, &'static str, Pose, bool, Pose, bool)> {
        let n = (t_end * rate).round() as usize;
        let (mut tg, mut mo) = (Toggle::default(), CardMotion::default());
        let dt = 1.0 / rate;
        (0..n)
            .map(|f| {
                let t = f as f32 * dt;
                let (_, open, what) = state(t);
                tg.step(open, dt, style, speed, Which::Card);
                mo.step(open, dt, style, speed, Which::Card);
                (t, open, what, tg.pose(style, Which::Card, ctx), tg.v > 0.0, mo.pose(ctx), mo.visible())
            })
            .collect()
    };
    if let Some(p) = dump {
        let row = |v: &[f32]| v.iter().map(|x| format!("{x:.4}")).collect::<Vec<_>>().join(",");
        let sim = simulate(240.0);
        let col = |f: &dyn Fn(&ProtoStep) -> f32| row(&sim.iter().step_by(2).map(f).collect::<Vec<_>>());
        // Invisível conta como opacidade 0.
        let a = |p: &Pose, vis: bool| if vis { p.alpha } else { 0.0 };
        let d = |ph| anim::duration(style, ph, speed, Which::Card);
        let json = format!(
            "{{\"estilo\":\"{name}\",\"vel\":\"{vel}\",\"travel\":{:.1},\"antes\":[{:.4},{:.4}],\"depois\":[{:.4},{:.4}],\"cliques\":[{}],\"t\":[{}],\"dy\":[[{}],[{}]],\"esc\":[[{}],[{}]],\"op\":[[{}],[{}]]}}",
            ctx.travel,
            d(anim::Phase::Open),
            d(anim::Phase::Close),
            CardMotion::time(true, style, speed, Which::Card),
            CardMotion::time(false, style, speed, Which::Card),
            script.iter().map(|e| format!("[{:.3},{},\"{}\"]", e.0, e.1, e.2)).collect::<Vec<_>>().join(","),
            col(&|r| r.0),
            col(&|r| r.3.dy),
            col(&|r| r.5.dy),
            col(&|r| r.3.scale),
            col(&|r| r.5.scale),
            col(&|r| a(&r.3, r.4)),
            col(&|r| a(&r.5, r.6)),
        );
        std::fs::write(p, json).unwrap();
    }
    let mut out = Vec::new();
    for (_, open, what, pa, va, pb_, vb) in simulate(fps / slow) {
        let mut px = bg_for(what, &mut tr);
        {
            let mut cv = Canvas::new(gw, gh, &mut px);
            for (i, (pose, vis)) in [(pa, va), (pb_, vb)].into_iter().enumerate() {
                let x0 = i as f32 * cw;
                let (bar_y, wx, card_x, card_y) = place(i);
                cv.set_clip(RectF::new(x0, 0.0, cw - s, ch));
                let wimg = if open { &w_open } else { &w_closed };
                cv.draw_image(RectF::new(wx, bar_y + 4.0 * s, wl.width.ceil(), (40.0 * s).ceil()), wimg, 0.0, 1.0);
                let art_cx = wx + wl.art.map(|a| a.cx()).unwrap_or(0.0);
                let st = Stage { body: cl.card, radius: cl.radius, anchor_x: art_cx - card_x, bar_below: true, accent: theme.accent, s };
                if vis {
                    anim::draw_posed(&mut cv, &card, card_x, card_y, &st, &pose, Some(bar_y));
                }
                cv.set_clip(RectF::new(0.0, 0.0, gw as f32, gh as f32));
            }
        }
        out.push(px);
    }
    (gw, gh, out)
}

/// `TASKBEAT_SHOTS_DIR=…; cargo test --release proto_movimento -- --ignored --nocapture`
#[test]
#[ignore]
fn proto_movimento() {
    let dir = std::path::PathBuf::from(std::env::var_os("TASKBEAT_SHOTS_DIR").expect("TASKBEAT_SHOTS_DIR"));
    std::fs::create_dir_all(&dir).unwrap();
    let jobs: Vec<(CardAnim, AnimSpeed, &str)> = ANIM_NAMES.iter().flat_map(|(a, _)| SPEED_NAMES.iter().map(move |(v, n)| (*a, *v, *n))).collect();
    let jobs = std::sync::Mutex::new(jobs);
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| {
                while let Some((a, v, n)) = { jobs.lock().unwrap().pop() } {
                    let base = format!("{}-{n}", format!("{a:?}").to_lowercase());
                    let g = proto_pair(a, v, 1.0, 50.0, Some(&dir.join(format!("{base}.json"))));
                    save_gif(&dir, &format!("{base}.gif"), g, 50.0);
                    if v == AnimSpeed::Normal && a != CardAnim::None {
                        save_gif(&dir, &format!("{base}-camera-lenta.gif"), proto_pair(a, v, 0.3, 25.0, None), 25.0);
                    }
                }
            });
        }
    });
}
