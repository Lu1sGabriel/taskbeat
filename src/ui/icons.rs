//! Ícones: a animação de cada botão e os desenhados como forma (vetor).

use super::*;

// ---------------------------------------------------------------- ícones animados

/// Botões com ícone animado, na ordem de `IconAnims`/`IconFx`.
const FX_HITS: [Hit; 6] = [Hit::Shuffle, Hit::Prev, Hit::Play, Hit::Next, Hit::Repeat, Hit::VolBtn];

fn fx_slot(h: Hit) -> Option<usize> {
    FX_HITS.iter().position(|x| *x == h)
}

/// Duração da animação de cada ícone (s).
fn fx_dur(h: Hit) -> f32 {
    match h {
        Hit::Play => 0.42,
        Hit::Prev | Hit::Next => 0.44,
        Hit::Shuffle => 0.56,
        Hit::Repeat => 0.62,
        _ => 0.5,
    }
}

/// Quando cada ícone foi acionado (clique ou mudança vinda do player) e o
/// último estado visto. Fica na janela; o quadro recebe só um `IconFx`.
#[derive(Clone, Copy, Debug, Default)]
pub struct IconAnims {
    kicks: [Option<std::time::Instant>; 6],
    /// (tocando, aleatório, repetir, mudo) do quadro anterior.
    seen: Option<(bool, bool, u8, bool)>,
}

impl IconAnims {
    /// Começa a animação do ícone `h` agora.
    pub fn kick(&mut self, h: Hit) {
        if let Some(i) = fx_slot(h) {
            self.kicks[i] = Some(std::time::Instant::now());
        }
    }

    /// Anima o que mudou desde o quadro anterior: play↔pausa, aleatório,
    /// repetir e mudo (pelo clique ou pelo próprio player).
    pub fn observe(&mut self, pb: &Playback) {
        let now = (pb.playing, pb.shuffle, pb.repeat, pb.muted);
        if let Some(old) = self.seen.replace(now) {
            if old.0 != now.0 {
                self.kick(Hit::Play);
            }
            if old.1 != now.1 {
                self.kick(Hit::Shuffle);
            }
            if old.2 != now.2 {
                self.kick(Hit::Repeat);
            }
            if old.3 != now.3 {
                self.kick(Hit::VolBtn);
            }
        }
    }

    /// Esquece o estado visto (ex.: a música sumiu): a próxima não anima a chegada.
    pub fn reset_seen(&mut self) {
        self.seen = None;
    }

    /// Alguma animação em andamento (a janela precisa de quadros)?
    pub fn running(&self) -> bool {
        FX_HITS.iter().zip(&self.kicks).any(|(h, k)| k.is_some_and(|t| t.elapsed().as_secs_f32() < fx_dur(*h)))
    }

    /// O que o quadro de agora precisa saber. `on`: opção "Animar ícones".
    pub fn fx(&self, on: bool) -> IconFx {
        let mut age = [f32::INFINITY; 6];
        if on {
            for (a, k) in age.iter_mut().zip(&self.kicks) {
                if let Some(t) = k {
                    *a = t.elapsed().as_secs_f32();
                }
            }
        }
        IconFx { on, age }
    }
}

/// Animação dos ícones num quadro: tempo (s) desde o acionamento de cada um.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IconFx {
    pub on: bool,
    age: [f32; 6],
}

impl Default for IconFx {
    fn default() -> Self {
        Self { on: false, age: [f32::INFINITY; 6] }
    }
}

impl IconFx {
    /// Só o ícone `h`, `age` segundos depois de acionado (capturas).
    #[cfg(test)]
    pub fn single(h: Hit, age: f32) -> Self {
        let mut fx = Self { on: true, ..Self::default() };
        if let Some(i) = fx_slot(h) {
            fx.age[i] = age;
        }
        fx
    }

    /// Duração da animação de `h` (s).
    #[cfg(test)]
    pub fn duration(h: Hit) -> f32 {
        fx_dur(h)
    }

    /// Progresso (0..1) da animação de `h`, se ela estiver rodando.
    pub(super) fn progress(&self, h: Hit) -> Option<f32> {
        let a = self.age[fx_slot(h)?];
        let d = fx_dur(h);
        (self.on && a < d).then(|| (a / d).clamp(0.0, 1.0))
    }
}

/// Transformação de um ícone em volta do centro: deslocamento, escala,
/// rotação (radianos, horário) e opacidade.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pose {
    dx: f32,
    scale: f32,
    rot: f32,
    alpha: f32,
}

impl Pose {
    pub(super) const REST: Pose = Pose { dx: 0.0, scale: 1.0, rot: 0.0, alpha: 1.0 };
}

/// Pose do ícone `h` agora: aperto do clique + a animação de cada botão.
fn pose(it: &Interact, h: Hit, s: f32) -> Pose {
    let fx = &it.fx;
    if !fx.on {
        return Pose::REST;
    }
    let mut p = Pose::REST;
    if let Some(u) = fx.progress(h) {
        let bump = (std::f32::consts::PI * u).sin();
        match h {
            // Pula: o ícone dá um empurrão para o lado da troca e volta.
            Hit::Prev | Hit::Next => {
                let dir = if h == Hit::Next { 1.0 } else { -1.0 };
                let push = (std::f32::consts::PI * ease_out_cubic(u)).sin();
                p.dx = dir * 6.0 * s * push;
                p.alpha = 1.0 - 0.45 * push;
                p.scale = 1.0 - 0.06 * bump;
            }
            // Aleatório: cresce e balança (cruza as setas).
            Hit::Shuffle => {
                p.scale = 1.0 + 0.2 * bump;
                p.rot = 0.22 * (std::f32::consts::TAU * 1.5 * u).sin() * (1.0 - u);
            }
            // Repetir: uma volta completa, assentando devagar.
            Hit::Repeat => {
                p.rot = std::f32::consts::TAU * ease_enter(u);
                p.scale = 1.0 + 0.1 * bump;
            }
            // Volume (mudo): chacoalha um pouco.
            Hit::VolBtn => {
                p.scale = 1.0 + 0.16 * bump;
                p.rot = 0.28 * (std::f32::consts::TAU * 1.5 * u).sin() * (1.0 - u);
            }
            _ => {}
        }
    }
    // O play já encolhe o botão inteiro ao ser apertado.
    if it.pressed == Some(h) && it.hover == Some(h) && h != Hit::Play {
        p.scale *= 0.86;
    }
    p
}

/// Ícone com pose (parado = desenho normal, alinhado aos pixels). `vec_em`:
/// tamanho do ícone em vetor (px), quando ele deve ser desenhado como forma.
pub(crate) fn glyph_pose(cv: &mut Canvas, tr: &mut TextRenderer, r: RectF, g: &str, font: Font, c: Rgb, a: f32, p: Pose, vec_em: Option<f32>) {
    let (w, h) = (r.w.round().max(1.0), r.h.round().max(1.0));
    let m = match vec_em.zip(vicon_of(g)) {
        Some((em, v)) => vector_mask(v, em, w as i32, h as i32),
        None if p == Pose::REST => return glyph(cv, tr, r, g, font, c, a),
        None => tr.mask(g, font, w as i32, h as i32, Align::Center),
    };
    if p == Pose::REST {
        cv.blit_mask(r.x.round() as i32, r.y.round() as i32, &m, c, a);
        return;
    }
    // O símbolo está centrado na caixa: gira e escala em volta do centro dela.
    cv.blit_mask_xform(r.x.round() + p.dx, r.y.round(), &m, w / 2.0, h / 2.0, p.scale, p.rot, c, a * p.alpha);
}

/// Tamanho (px) do ícone em vetor equivalente a uma fonte de ícones, ou
/// `None` se o quadro usa os glifos da fonte.
pub(super) fn vec_em(it: &Interact, font: Font, s: f32) -> Option<f32> {
    let px = match font {
        Font::IconSmall => 13.0,
        Font::IconMd => 16.0,
        Font::IconLg => 18.0,
        _ => 15.0,
    };
    it.vector.then_some(px * s)
}

/// Ícone de um botão de controle (pular, play só ícone, volume), animado.
pub(crate) fn ctrl_glyph(cv: &mut Canvas, tr: &mut TextRenderer, r: RectF, g: &str, font: Font, c: Rgb, a: f32, it: &Interact, h: Hit, s: f32) {
    glyph_pose(cv, tr, r, g, font, c, a, pose(it, h, s), vec_em(it, font, s));
}

/// Play↔pausa animado: o ícone antigo encolhe e some, o novo cresce com um
/// pequeno salto. Sem animação, desenha só o atual.
pub(super) fn play_glyph(cv: &mut Canvas, tr: &mut TextRenderer, r: RectF, playing: bool, font: Font, c: Rgb, a: f32, it: &Interact, s: f32) {
    let (now_g, old_g) = if playing { (G_PAUSE, G_PLAY) } else { (G_PLAY, G_PAUSE) };
    let base = pose(it, Hit::Play, s);
    let em = vec_em(it, font, s);
    match it.fx.progress(Hit::Play) {
        Some(u) => {
            let out = (u / 0.4).min(1.0);
            if out < 1.0 {
                let po = Pose { scale: base.scale * (1.0 - 0.5 * ease_out_cubic(out)), alpha: 1.0 - out, ..base };
                glyph_pose(cv, tr, r, old_g, font, c, a, po, em);
            }
            let e = ease_out_back(((u - 0.12) / 0.88).clamp(0.0, 1.0));
            let pn = Pose { scale: base.scale * (0.45 + 0.55 * e), alpha: ((u - 0.12) / 0.3).clamp(0.0, 1.0), ..base };
            glyph_pose(cv, tr, r, now_g, font, c, a, pn, em);
        }
        None => glyph_pose(cv, tr, r, now_g, font, c, a, base, em),
    }
}

// ---------------------------------------------------------------- ícones em vetor

/// Ícones de controle desenhados como formas cheias e arredondadas (no lugar
/// dos glifos finos de contorno do Segoe Fluent), no espírito dos símbolos
/// preenchidos do macOS. Cada um vira uma máscara guardada por tamanho.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(not(windows), allow(dead_code))]
enum VIcon {
    Play,
    Pause,
    Prev,
    Next,
    Shuffle,
    RepeatAll,
    RepeatOne,
    Mute,
    Vol1,
    Vol2,
    Vol3,
    // Barrinha da sobreposição de letra (sempre em vetor: os glifos de
    // contorno ficam ralos demais nesse tamanho).
    Lock,
    Unlock,
    Expand,
    Collapse,
    Close,
    /// Compactar (duas setas que se encontram) e expandir (que se afastam).
    Fold,
    Unfold,
}

/// Glifos (só chaves: sempre em vetor) dos botões compactar e expandir da barrinha.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const G_FOLD: &str = "\u{E92C}";
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const G_UNFOLD: &str = "\u{E92D}";

/// Glifos da barrinha da letra que têm desenho em vetor próprio (fora de
/// `vicon_of`, para não mudar o cadeado do aviso de Caps Lock).
#[cfg_attr(not(windows), allow(dead_code))]
fn tool_vicon(g: &str) -> Option<VIcon> {
    match g {
        "\u{E72E}" => Some(VIcon::Lock),
        "\u{E785}" => Some(VIcon::Unlock),
        "\u{E740}" => Some(VIcon::Expand),
        "\u{E73F}" => Some(VIcon::Collapse),
        "\u{E711}" => Some(VIcon::Close),
        G_FOLD => Some(VIcon::Fold),
        G_UNFOLD => Some(VIcon::Unfold),
        _ => vicon_of(g),
    }
}

/// Ícone cheio e opaco (traço grosso, em vetor) quando há desenho para ele;
/// senão o glifo da fonte. Para os botões da barrinha da letra.
#[allow(clippy::too_many_arguments)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn solid_glyph(cv: &mut Canvas, tr: &mut TextRenderer, r: RectF, g: &str, font: Font, c: Rgb, a: f32, s: f32) {
    let Some(v) = tool_vicon(g) else { return glyph(cv, tr, r, g, font, c, a) };
    let em = match font {
        Font::IconSmall => 13.0,
        Font::IconMd => 16.0,
        Font::IconLg => 18.0,
        _ => 15.0,
    } * s;
    let m = vector_mask(v, em, r.w.round().max(1.0) as i32, r.h.round().max(1.0) as i32);
    cv.blit_mask(r.x.round() as i32, r.y.round() as i32, &m, c, a);
}

fn vicon_of(g: &str) -> Option<VIcon> {
    let all = [
        (G_PLAY, VIcon::Play),
        (G_PAUSE, VIcon::Pause),
        (G_PREV, VIcon::Prev),
        (G_NEXT, VIcon::Next),
        (G_SHUFFLE, VIcon::Shuffle),
        (G_REPEAT_ALL, VIcon::RepeatAll),
        (G_REPEAT_ONE, VIcon::RepeatOne),
        (G_MUTE, VIcon::Mute),
        (G_VOL1, VIcon::Vol1),
        (G_VOL2, VIcon::Vol2),
        (G_VOL3, VIcon::Vol3),
    ];
    all.iter().find(|(s, _)| *s == g).map(|(_, v)| *v)
}

type Pt = (f32, f32);

/// Distância de `p` ao segmento `a`–`b`.
fn sd_seg(p: Pt, a: Pt, b: Pt) -> f32 {
    let (pa, ba) = ((p.0 - a.0, p.1 - a.1), (b.0 - a.0, b.1 - a.1));
    let h = ((pa.0 * ba.0 + pa.1 * ba.1) / (ba.0 * ba.0 + ba.1 * ba.1).max(1e-9)).clamp(0.0, 1.0);
    (pa.0 - ba.0 * h).hypot(pa.1 - ba.1 * h)
}

/// Distância com sinal a um triângulo (negativa dentro).
fn sd_tri(p: Pt, a: Pt, b: Pt, c: Pt) -> f32 {
    let e = [(b.0 - a.0, b.1 - a.1), (c.0 - b.0, c.1 - b.1), (a.0 - c.0, a.1 - c.1)];
    let v = [(p.0 - a.0, p.1 - a.1), (p.0 - b.0, p.1 - b.1), (p.0 - c.0, p.1 - c.1)];
    let s = (e[0].0 * e[2].1 - e[0].1 * e[2].0).signum();
    let mut d = (f32::MAX, f32::MAX);
    for k in 0..3 {
        let (ek, vk) = (e[k], v[k]);
        let t = ((vk.0 * ek.0 + vk.1 * ek.1) / (ek.0 * ek.0 + ek.1 * ek.1)).clamp(0.0, 1.0);
        let q = (vk.0 - ek.0 * t, vk.1 - ek.1 * t);
        d.0 = d.0.min(q.0 * q.0 + q.1 * q.1);
        d.1 = d.1.min(s * (vk.0 * ek.1 - vk.1 * ek.0));
    }
    -d.0.sqrt() * d.1.signum()
}

/// Distância com sinal a um retângulo arredondado (centro, meia largura/altura, raio).
fn sd_box(p: Pt, c: Pt, half: Pt, r: f32) -> f32 {
    rrect_sd((p.0 - c.0).abs() - (half.0 - r), (p.1 - c.1).abs() - (half.1 - r), r)
}

/// Distância a uma linha (polilinha) com meia espessura `hw`.
pub(super) fn sd_path(p: Pt, pts: &[Pt], hw: f32) -> f32 {
    pts.windows(2).map(|w| sd_seg(p, w[0], w[1])).fold(f32::MAX, f32::min) - hw
}

/// Pontos de um arco (centro, raio, ângulos em graus; 0° = direita, sentido horário na tela).
fn arc_pts(c: Pt, r: f32, a0: f32, a1: f32, n: usize) -> Vec<Pt> {
    (0..=n).map(|i| (a0 + (a1 - a0) * i as f32 / n as f32).to_radians()).map(|t| (c.0 + r * t.cos(), c.1 + r * t.sin())).collect()
}

/// Pontos de uma curva de Bézier cúbica.
fn bezier_pts(p0: Pt, p1: Pt, p2: Pt, p3: Pt, n: usize) -> Vec<Pt> {
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            (a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0, a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1)
        })
        .collect()
}

/// Forma do ícone: distância com sinal (em "em", com o centro em 0,0 e y para baixo).
struct Shape2 {
    parts: Vec<Box<dyn Fn(Pt) -> f32>>,
}

impl Shape2 {
    fn sd(&self, p: Pt) -> f32 {
        self.parts.iter().map(|f| f(p)).fold(f32::MAX, f32::min)
    }
}

fn vicon_shape(v: VIcon) -> Shape2 {
    let mut parts: Vec<Box<dyn Fn(Pt) -> f32>> = Vec::new();
    let tri = |a: Pt, b: Pt, c: Pt, r: f32| -> Box<dyn Fn(Pt) -> f32> { Box::new(move |p| sd_tri(p, a, b, c) - r) };
    let path = |pts: Vec<Pt>, hw: f32| -> Box<dyn Fn(Pt) -> f32> { Box::new(move |p| sd_path(p, &pts, hw)) };
    // Alto-falante (volume) deslocado para a esquerda; as ondas saem dele.
    let speaker = |parts: &mut Vec<Box<dyn Fn(Pt) -> f32>>, dx: f32| {
        parts.push(Box::new(move |p| sd_box(p, (-0.36 + dx, 0.0), (0.10, 0.15), 0.04)));
        parts.push(tri((-0.31 + dx, -0.13), (-0.08 + dx, -0.37), (-0.08 + dx, 0.37), 0.035));
        parts.push(tri((-0.31 + dx, -0.13), (-0.08 + dx, 0.37), (-0.31 + dx, 0.13), 0.035));
    };
    // Cadeado: corpo cheio e a alça (aberta: levantada, com a perna da direita solta).
    let padlock = |parts: &mut Vec<Box<dyn Fn(Pt) -> f32>>, open: bool| {
        parts.push(Box::new(move |p| sd_box(p, (0.0, 0.17), (0.33, 0.24), 0.08)));
        let top = if open { -0.25 } else { -0.13 };
        let mut pts = vec![(-0.19, -0.02)];
        pts.extend(arc_pts((0.0, top), 0.19, 180.0, 360.0, 12));
        pts.push((0.19, if open { -0.18 } else { -0.02 }));
        parts.push(path(pts, 0.075));
    };
    match v {
        VIcon::Lock => padlock(&mut parts, false),
        VIcon::Unlock => padlock(&mut parts, true),
        // Tela cheia: quatro cantos para fora; sair dela: os cantos para dentro.
        VIcon::Expand | VIcon::Collapse => {
            let (a, b) = if v == VIcon::Expand { (0.38, 0.13) } else { (0.13, 0.38) };
            for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                parts.push(path(vec![(sx * a, sy * b), (sx * a, sy * a), (sx * b, sy * a)], 0.07));
            }
        }
        VIcon::Close => {
            parts.push(path(vec![(-0.30, -0.30), (0.30, 0.30)], 0.075));
            parts.push(path(vec![(-0.30, 0.30), (0.30, -0.30)], 0.075));
        }
        // Uma linha no meio; compactar: as setas apontam para ela; expandir: para fora.
        VIcon::Fold | VIcon::Unfold => {
            parts.push(path(vec![(-0.38, 0.0), (0.38, 0.0)], 0.07));
            let (tip, base) = if v == VIcon::Fold { (0.18, 0.42) } else { (0.44, 0.20) };
            for sy in [-1.0f32, 1.0] {
                parts.push(path(vec![(-0.22, sy * base), (0.0, sy * tip), (0.22, sy * base)], 0.07));
            }
        }
        VIcon::Play => parts.push(tri((-0.29, -0.38), (-0.29, 0.38), (0.39, 0.0), 0.07)),
        VIcon::Pause => {
            for cx in [-0.19, 0.19] {
                parts.push(Box::new(move |p| sd_box(p, (cx, 0.0), (0.12, 0.40), 0.07)));
            }
        }
        VIcon::Next | VIcon::Prev => {
            let k = if v == VIcon::Next { 1.0 } else { -1.0 };
            for x0 in [-0.44, 0.0] {
                parts.push(tri((k * x0, -0.31), (k * x0, 0.31), (k * (x0 + 0.42), 0.0), 0.05));
            }
        }
        VIcon::Shuffle => {
            let hw = 0.065;
            for sy in [1.0f32, -1.0] {
                let pts = bezier_pts((-0.46, 0.27 * sy), (-0.06, 0.27 * sy), (0.02, -0.27 * sy), (0.30, -0.27 * sy), 14);
                parts.push(path(pts, hw));
                parts.push(tri((0.27, -0.27 * sy - 0.15), (0.27, -0.27 * sy + 0.15), (0.49, -0.27 * sy), 0.03));
            }
        }
        VIcon::RepeatAll | VIcon::RepeatOne => {
            let hw = 0.07;
            for k in [1.0f32, -1.0] {
                // Topo (k = 1): sobe pela esquerda, faz a curva e segue para a direita com a seta.
                let mut pts = vec![(-0.46 * k, 0.15 * k)];
                pts.extend(arc_pts((-0.26 * k, -0.09 * k), 0.20, if k > 0.0 { 180.0 } else { 0.0 }, if k > 0.0 { 270.0 } else { 90.0 }, 8));
                pts.push((0.30 * k, -0.29 * k));
                parts.push(path(pts, hw));
                parts.push(tri((0.28 * k, -0.29 * k - 0.17), (0.28 * k, -0.29 * k + 0.17), (0.52 * k, -0.29 * k), 0.03));
            }
            if v == VIcon::RepeatOne {
                parts.push(path(vec![(-0.07, -0.06), (0.02, -0.13), (0.02, 0.13)], 0.055));
            }
        }
        VIcon::Mute => {
            speaker(&mut parts, 0.0);
            parts.push(path(vec![(0.10, -0.13), (0.36, 0.13)], 0.055));
            parts.push(path(vec![(0.10, 0.13), (0.36, -0.13)], 0.055));
        }
        VIcon::Vol1 | VIcon::Vol2 | VIcon::Vol3 => {
            let n = match v {
                VIcon::Vol1 => 1,
                VIcon::Vol2 => 2,
                _ => 3,
            };
            let dx = -0.04 * (n - 1) as f32;
            speaker(&mut parts, dx);
            for i in 0..n {
                let r = 0.17 + 0.15 * i as f32;
                parts.push(path(arc_pts((-0.06 + dx, 0.0), r, -48.0, 48.0, 10), 0.05));
            }
        }
    }
    Shape2 { parts }
}

/// Máscaras dos ícones em vetor já feitas: (ícone, tamanho, caixa).
type VMaskCache = std::collections::HashMap<(VIcon, u32, i32, i32), std::rc::Rc<Mask>>;

thread_local! {
    static VMASKS: RefCell<VMaskCache> = RefCell::new(std::collections::HashMap::new());
}

/// Máscara do ícone em vetor do glifo `g` (`G_*`), se houver desenho para ele.
/// No Linux não há fonte de ícones no sistema: o `TextRenderer` desenha assim.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn vector_icon(g: &str, em: f32, w: i32, h: i32) -> Option<std::rc::Rc<Mask>> {
    vicon_of(g).map(|v| vector_mask(v, em, w, h))
}

/// Máscara do ícone `v` com `em` px, centrado numa caixa `w`×`h` (guardada).
fn vector_mask(v: VIcon, em: f32, w: i32, h: i32) -> std::rc::Rc<Mask> {
    let key = (v, em.to_bits(), w, h);
    if let Some(m) = VMASKS.with(|c| c.borrow().get(&key).cloned()) {
        return m;
    }
    let shape = vicon_shape(v);
    let (w, h) = (w.max(1) as usize, h.max(1) as usize);
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let mut cov = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            // Cobertura pela distância à borda (em pixels), com 4 amostras por
            // pixel: bordas e pontas finas ficam lisas mesmo nos ícones pequenos.
            let mut acc = 0.0;
            for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let p = ((x as f32 + ox - cx) / em, (y as f32 + oy - cy) / em);
                acc += (0.5 - shape.sd(p) * em * 2.0).clamp(0.0, 1.0);
            }
            cov[y * w + x] = (acc / 4.0 * 255.0 + 0.5) as u8;
        }
    }
    let m = std::rc::Rc::new(Mask { w, h, cov });
    VMASKS.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 64 {
            c.clear();
        }
        c.insert(key, m.clone());
    });
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_anims_follow_state_changes() {
        let mut a = IconAnims::default();
        let pb = Playback { playing: true, ..Default::default() };
        // Primeiro estado visto: nada anima (a música só apareceu).
        a.observe(&pb);
        assert!(!a.running());
        a.observe(&Playback { playing: false, ..pb });
        assert!(a.running());
        let fx = a.fx(true);
        assert!(fx.progress(Hit::Play).is_some());
        assert!(fx.progress(Hit::Shuffle).is_none());
        // Opção desligada: nenhum ícone se mexe.
        assert!(a.fx(false).progress(Hit::Play).is_none());
        let it = Interact { fx: a.fx(false), pressed: Some(Hit::Prev), hover: Some(Hit::Prev), ..Default::default() };
        assert_eq!(pose(&it, Hit::Prev, 1.0), Pose::REST);
    }
}
