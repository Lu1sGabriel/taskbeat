//! Animações de abrir e fechar dos cartões (card expandido e "A seguir"): a
//! mola, a duração de cada estilo e a "pose" do cartão. Só contas e desenho em
//! `Canvas`, sem janelas: o overlay aplica a pose (posição da janela, recorte na
//! barra, escala, opacidade). O movimento de cada estilo está em `card_motion`.
//!
//! Nada aqui roda parado: só enquanto um cartão abre ou fecha.

use crate::config::{AnimSpeed, CardAnim};
use crate::render::{Canvas, Image, RectF, Rgb};

/// Mola com integração exata: `step` usa a solução fechada, então um passo de
/// 5 s (o PC dormiu) é tão certo quanto 300 de 1/60 s, e 60, 120 ou 144 quadros por
/// segundo passam pela mesma curva. Mudar o alvo no meio mantém a velocidade.
///
/// Os campos são privados: toda entrada passa por uma função que recusa NaN e
/// infinito, então `x`, `v` e `target` são sempre finitos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    x: f32,
    v: f32,
    target: f32,
    /// Frequência (rad/s); infinita: vai direto ao alvo.
    omega: f32,
    /// Amortecimento: 1 = crítico (não passa do alvo); menos que 1 passa e volta.
    zeta: f32,
    /// Distância do alvo (na unidade do canal) que já conta como parada; no
    /// mínimo `EPS_MIN`.
    eps: f32,
}

impl Spring {
    /// ω·resposta em que a mola crítica, saindo do repouso, fez 95% do caminho:
    /// a raiz de (1 + u)·e^(−u) = 0,05.
    const U95: f32 = 4.744;
    /// Daqui em diante (ζ·ω·dt), o envelope e^(−ζ·ω·dt) que multiplica o que falta
    /// é menor que 5e-18, nos dois ramos: já chegou. (Sem o ζ, com ζ baixo o corte
    /// pularia: em ω·dt = 40 com ζ = 0,05, ainda faltam e^(−2) ≈ 14%.)
    const U_END: f32 = 40.0;
    /// A resposta mais lenta (s): mais que isso vira isso, para a mola sempre parar
    /// (o movimento mais lento do app fica abaixo de 2 s).
    const MAX_RESPONSE: f32 = 10.0;
    /// A menor frequência, a da `MAX_RESPONSE`.
    const OMEGA_MIN: f32 = Self::U95 / Self::MAX_RESPONSE;
    /// O menor `eps`: o quadrado dele ainda é um `f32` normal.
    const EPS_MIN: f32 = 1e-6;

    /// Parada em `x`, crítica, com 95% do caminho em `response` s. `x` não finito
    /// vira 0; `eps` zero, negativo ou não finito vira `EPS_MIN`.
    pub fn new(x: f32, response: f32, eps: f32) -> Self {
        let x = if x.is_finite() { x } else { 0.0 };
        let eps = if eps.is_finite() && eps > Self::EPS_MIN { eps } else { Self::EPS_MIN };
        let mut s = Self { x, v: 0.0, target: x, omega: f32::INFINITY, zeta: 1.0, eps };
        s.respond(response);
        s
    }

    /// Muda a resposta (s). Zero, negativa ou não finita: na hora; acima de
    /// `MAX_RESPONSE`, ela.
    pub fn respond(&mut self, response: f32) {
        self.omega = if response > 0.0 && response.is_finite() { Self::U95 / response.min(Self::MAX_RESPONSE) } else { f32::INFINITY };
    }

    /// Frequência (rad/s) e amortecimento à mão. ω zero, negativo ou NaN: na hora;
    /// abaixo de `OMEGA_MIN`, ele. ζ fica entre 0,05 e 1; NaN vira 1 (crítico).
    pub fn tune(&mut self, omega: f32, zeta: f32) {
        self.omega = if omega > 0.0 { omega.max(Self::OMEGA_MIN) } else { f32::INFINITY };
        self.zeta = if zeta.is_nan() { 1.0 } else { zeta.clamp(0.05, 1.0) };
    }

    /// A posição.
    pub fn x(&self) -> f32 {
        self.x
    }

    /// Muda o alvo; a posição e a velocidade continuam.
    pub fn set(&mut self, target: f32) {
        if target.is_finite() {
            self.target = target;
        }
    }

    /// Para em `x`; não finito: para no alvo.
    pub fn snap(&mut self, x: f32) {
        let x = if x.is_finite() { x } else { self.target };
        (self.x, self.v, self.target) = (x, 0.0, x);
    }

    /// A amplitude que ainda falta, menor que `eps`? Junta distância e velocidade
    /// (a energia da mola só diminui): uma vez parada, não volta a se mexer, e
    /// cada uma das duas sozinha também é menor que o limite.
    fn at_rest(&self) -> bool {
        let (y, w) = (self.x - self.target, self.v / self.omega);
        y * y + w * w < self.eps * self.eps
    }

    pub fn moving(&self) -> bool {
        self.x != self.target || self.v != 0.0
    }

    /// Avança `dt` s. `true`: ainda se mexendo; ao parar, fica exatamente no alvo.
    /// Com ω em [`OMEGA_MIN`, ∞] e `eps` ≥ `EPS_MIN`, o repouso sempre chega (ω
    /// infinito para no primeiro passo, nos dois ramos).
    pub fn step(&mut self, dt: f32) -> bool {
        if !dt.is_finite() || dt <= 0.0 {
            return self.moving();
        }
        let (w, y0, v0) = (self.omega, self.x - self.target, self.v);
        let u = w * dt;
        if u.is_nan() || self.zeta * u > Self::U_END {
            self.snap(self.target);
            return false;
        }
        if self.zeta > 0.999 {
            let (c, e) = (v0 + w * y0, (-u).exp());
            self.x = self.target + (y0 + c * dt) * e;
            self.v = (v0 - w * c * dt) * e;
        } else {
            let k = self.zeta * w;
            let wd = w * (1.0 - self.zeta * self.zeta).sqrt();
            let (sn, cs) = (wd * dt).sin_cos();
            let e = (-k * dt).exp();
            let b = (v0 + k * y0) / wd;
            self.x = self.target + e * (y0 * cs + b * sn);
            self.v = e * (v0 * cs - (k * b + wd * y0) * sn);
        }
        if self.at_rest() || !self.x.is_finite() || !self.v.is_finite() {
            self.snap(self.target);
            return false;
        }
        true
    }
}

/// Para que lado o cartão está indo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Open,
    Close,
}

/// Qual cartão anima: o card expandido ou o "A seguir" (que, no estilo de
/// sempre, tem o próprio ritmo, mais calmo).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Card,
    UpNext,
}

/// De onde a escala parte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Center,
    /// Borda do cartão do lado da barra, na altura do widget: o cartão sai
    /// dele.
    Anchor,
}

/// Como o cartão aparece num instante da animação.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Deslocamento vertical em px lógicos (positivo = para baixo na tela).
    pub dy: f32,
    pub scale: f32,
    pub origin: Origin,
    /// Opacidade do cartão inteiro.
    pub alpha: f32,
    /// Não aparece nada além da borda da barra: o cartão passa por trás dela.
    pub clip: bool,
    /// Brilho em volta do cartão (0..1) e quanto o anel já se afastou (0..1).
    pub glow: f32,
    pub ring: f32,
}

impl Pose {
    /// Parado, aberto.
    pub const REST: Pose = Pose { dy: 0.0, scale: 1.0, origin: Origin::Center, alpha: 1.0, clip: false, glow: 0.0, ring: 0.0 };

    /// Precisa desenhar o cartão escalado ou com brilho (não só mover a janela).
    pub fn transforms(&self) -> bool {
        (self.scale - 1.0).abs() > 1e-4 || self.glow > 0.003
    }
}

/// Onde o cartão está em relação à barra.
#[derive(Clone, Copy, Debug)]
pub struct Ctx {
    /// A barra fica embaixo do cartão (o normal); com a barra no topo, `false`.
    pub bar_below: bool,
    /// Quanto o cartão anda (px lógicos) para sumir inteiro atrás da barra.
    pub travel: f32,
}

impl AnimSpeed {
    /// Multiplica as durações.
    pub fn factor(self) -> f32 {
        match self {
            AnimSpeed::Fast => 0.6,
            AnimSpeed::Normal => 1.0,
            AnimSpeed::Slow => 1.6,
        }
    }
}

/// Duração (s) de abrir ou fechar das curvas de antes das molas: a resposta de cada
/// canal sai dela (`card_motion`), e do clique ao repouso leva no máximo 1,25 vez.
pub fn duration(style: CardAnim, phase: Phase, speed: AnimSpeed, which: Which) -> f32 {
    let (open, close) = match (style, which) {
        // O "Suave" do card tem os valores de antes desta opção existir.
        (CardAnim::Smooth, Which::Card) => (0.28, 0.16),
        (CardAnim::Smooth, Which::UpNext) => (0.5, 0.3),
        (CardAnim::Slide, _) => (0.34, 0.22),
        (CardAnim::Rise | CardAnim::Drop, _) => (0.32, 0.2),
        (CardAnim::Pop, _) => (0.46, 0.18),
        (CardAnim::Zoom, _) => (0.26, 0.16),
        (CardAnim::Fade, _) => (0.22, 0.14),
        (CardAnim::None, _) => (0.0, 0.0),
    };
    speed.factor() * if phase == Phase::Open { open } else { close }
}

/// O cartão dentro da imagem dele (a imagem tem a margem da sombra em volta).
#[derive(Clone, Copy, Debug)]
pub struct Stage {
    /// Corpo do cartão (sem a sombra), em px da imagem, e o raio dos cantos.
    pub body: RectF,
    pub radius: f32,
    /// x (px da imagem) do ponto de onde o cartão cresce no estilo "Estourar".
    pub anchor_x: f32,
    pub bar_below: bool,
    /// Cor do brilho.
    pub accent: Rgb,
    pub s: f32,
}

impl Stage {
    /// Ponto fixo da escala, em px da imagem.
    fn origin(&self, o: Origin) -> (f32, f32) {
        match o {
            Origin::Center => (self.body.cx(), self.body.cy()),
            Origin::Anchor => (self.anchor_x.clamp(self.body.x, self.body.right()), if self.bar_below { self.body.bottom() } else { self.body.y }),
        }
    }

    /// Onde a imagem inteira vai parar com a escala da pose (px da imagem).
    pub fn scaled(&self, w: f32, h: f32, p: &Pose) -> RectF {
        let (ox, oy) = self.origin(p.origin);
        RectF::new(ox * (1.0 - p.scale), oy * (1.0 - p.scale), w * p.scale, h * p.scale)
    }
}

/// Desenha `img` (o cartão parado, já pronto) com a pose: em (`x`, `y`) mais
/// o deslocamento, escalado a partir da origem, com a opacidade e o brilho;
/// com `clip`, só do lado de cá de `bar_edge` (y da borda da barra).
pub fn draw_posed(cv: &mut Canvas, img: &Image, x: f32, y: f32, st: &Stage, p: &Pose, bar_edge: Option<f32>) {
    if p.alpha <= 0.002 {
        return;
    }
    let old = cv.clip_rect();
    if let (true, Some(edge)) = (p.clip, bar_edge) {
        let r = if st.bar_below { RectF::new(old.x, old.y, old.w, edge - old.y) } else { RectF::new(old.x, edge, old.w, old.bottom() - edge) };
        cv.set_clip(r.intersect(old));
    }
    let dy = p.dy * st.s;
    let r = st.scaled(img.w as f32, img.h as f32, p).offset(x, y + dy);
    if p.glow > 0.003 {
        let k = r.w / img.w as f32;
        let body = RectF::new(r.x + st.body.x * k, r.y + st.body.y * k, st.body.w * k, st.body.h * k);
        draw_burst(cv, body, st.radius * k, p.glow * p.alpha, p.ring, st.accent, st.s);
    }
    cv.draw_image(r, img, 0.0, p.alpha);
    cv.set_clip(old);
}

/// Brilho do "Estourar": luz suave em volta do cartão, um anel que se afasta
/// e apaga, e faíscas que saem dos lados. Tudo dentro da margem da sombra.
pub fn draw_burst(cv: &mut Canvas, body: RectF, radius: f32, glow: f32, ring: f32, c: Rgb, s: f32) {
    if glow <= 0.003 {
        return;
    }
    cv.glow(body, radius, 18.0 * s, 0.0, c, 0.45 * glow);
    let d = ring * 14.0 * s;
    cv.stroke_round(body.inset(-d), radius + d, (2.4 - 1.4 * ring) * s, c, 0.75 * glow * (1.0 - ring * 0.6));
    // Faíscas: pontos que saem da borda (sempre nos mesmos lugares).
    let (cx, cy, hx, hy) = (body.cx(), body.cy(), body.w / 2.0, body.h / 2.0);
    for i in 0..14 {
        let a = i as f32 * std::f32::consts::TAU / 14.0 + 0.35 + (i % 3) as f32 * 0.09;
        let (dx, dy) = (a.cos(), a.sin());
        // Ponto da borda do retângulo nesse sentido.
        let k = (hx / dx.abs().max(1e-3)).min(hy / dy.abs().max(1e-3));
        let out = (6.0 + 16.0 * ring + (i % 2) as f32 * 4.0 * ring) * s;
        let (px, py) = (cx + dx * (k + out), cy + dy * (k + out));
        let rr = (2.2 - 1.2 * ring) * s;
        cv.fill_circle(px, py, rr, c, glow * (1.0 - ring * 0.7));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from_rest(zeta: f32) -> Spring {
        let mut s = Spring::new(0.0, 0.2, 1e-4);
        s.tune(Spring::U95 / 0.2, zeta);
        s.set(1.0);
        s
    }

    /// Um passo de `a + b` é igual a um de `a` e um de `b` (a conta é exata).
    #[test]
    fn mola_passo_unico_igual_a_dois() {
        for zeta in [1.0, 0.7, 0.465] {
            for (a, b) in [(0.01f32, 0.02f32), (0.1, 0.003), (1.0 / 60.0, 1.0 / 144.0), (0.0004, 0.11)] {
                let (mut one, mut two) = (from_rest(zeta), from_rest(zeta));
                two.v = -3.0;
                one.v = -3.0;
                one.step(a + b);
                two.step(a);
                two.step(b);
                assert!((one.x - two.x).abs() < 1e-4 && (one.v - two.v).abs() < 5e-3, "{zeta} {a}+{b}: {one:?} {two:?}");
            }
        }
    }

    /// 95% do caminho na resposta, e sem passar do alvo saindo do repouso.
    #[test]
    fn mola_critica_95_na_resposta_e_nao_passa() {
        let mut s = from_rest(1.0);
        s.step(0.2);
        assert!((s.x - 0.95).abs() < 1e-3, "{}", s.x);
        let mut s = from_rest(1.0);
        let (mut last, mut n) = (0.0, 0);
        while s.step(1.0 / 240.0) {
            assert!(s.x >= last && s.x <= 1.0 && s.v >= 0.0, "{s:?}");
            last = s.x;
            n += 1;
        }
        assert_eq!((s.x, s.v), (1.0, 0.0));
        assert!((80..160).contains(&n), "{n} passos até parar");
        // Parada, continua parada.
        assert!(!s.step(1.0) && !s.moving());
    }

    /// Com menos amortecimento passa do alvo, volta e para; e, uma vez parada numa
    /// taxa de quadros, está parada em qualquer outra no mesmo instante.
    #[test]
    fn mola_subamortecida_passa_volta_e_para() {
        let zeta = 0.465f32;
        let want = (-std::f32::consts::PI * zeta / (1.0 - zeta * zeta).sqrt()).exp();
        let mut s = from_rest(zeta);
        let mut max = 0.0f32;
        let mut t_end = 0.0;
        while s.step(1.0 / 1000.0) {
            max = max.max(s.x);
            t_end += 1.0 / 1000.0;
            assert!(t_end < 5.0);
        }
        assert!((max - 1.0 - want).abs() < 2e-3, "passou {max}, esperado {}", 1.0 + want);
        for t in [t_end + 0.002, t_end + 0.03, t_end + 0.5] {
            let mut s = from_rest(zeta);
            assert!(!s.step(t), "voltou a se mexer em {t}");
        }
    }

    /// Mudar o alvo no meio não dá salto nem tranco: a posição e a velocidade de um
    /// instante depois são vizinhas das de antes, qualquer que seja o alvo.
    #[test]
    fn mola_retarget_mantem_a_velocidade() {
        for zeta in [1.0, 0.465] {
            for i in 1..20 {
                let mut s = from_rest(zeta);
                s.step(i as f32 * 0.02);
                let (x, v) = (s.x, s.v);
                s.set(-2.0);
                assert_eq!((s.x, s.v), (x, v));
                s.respond(0.12);
                s.step(1e-5);
                assert!((s.x - x).abs() < 5e-4 && (s.v - v).abs() < 0.1, "{zeta} {i}: {x},{v} -> {s:?}");
            }
        }
    }

    /// Nenhum `dt` nem resposta esquisitos geram NaN: ou não anda, ou chega.
    #[test]
    fn mola_aguenta_qualquer_dt() {
        for zeta in [1.0, 0.465, 0.0, f32::NAN] {
            for dt in [0.0f32, -1.0, 5.0, 1e9, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MIN_POSITIVE, f32::MAX] {
                let mut s = from_rest(zeta);
                s.step(0.03);
                let before = s;
                s.step(dt);
                assert!(s.x.is_finite() && s.v.is_finite(), "{zeta} {dt}: {s:?}");
                if !dt.is_finite() || dt <= 0.0 {
                    assert_eq!(s, before, "andou com {dt}");
                }
                if dt.is_finite() && dt >= 5.0 {
                    assert!((s.x - 1.0).abs() < 1e-2, "{zeta} {dt}: {s:?}");
                }
            }
        }
        for response in [0.0f32, -1.0, f32::NAN, f32::INFINITY] {
            let mut s = Spring::new(3.0, response, 1e-3);
            s.set(7.0);
            s.set(f32::NAN);
            assert_eq!(s.target, 7.0);
            for _ in 0..10 {
                s.step(0.016);
                assert!(s.x.is_finite() && s.v.is_finite(), "{response}: {s:?}");
            }
            if response <= 0.0 || !response.is_finite() {
                assert_eq!((s.x, s.v, s.moving()), (7.0, 0.0, false));
            }
        }
    }

    /// Anda até parar, em passos de 0,1 s; `None` se não parou em 2.000 s.
    fn settle(mut s: Spring) -> Option<Spring> {
        for _ in 0..20_000 {
            if !s.step(0.1) {
                return Some(s);
            }
            assert!(s.x.is_finite() && s.v.is_finite(), "{s:?}");
        }
        None
    }

    /// Resposta infinita ou enorme, ω zero, negativo, minúsculo ou infinito, e ε
    /// zero, negativo ou não finito: a mola chega ao alvo e para, nos dois ramos.
    #[test]
    fn mola_sempre_para() {
        let moving = |zeta: f32| {
            let mut s = from_rest(zeta);
            s.step(0.05);
            assert!(s.v > 0.0);
            s
        };
        for zeta in [1.0f32, 0.465, 0.05] {
            for response in [f32::INFINITY, f32::MAX, 1e30] {
                let mut s = moving(zeta);
                s.respond(response);
                let end = settle(s).unwrap_or_else(|| panic!("respond({response}), ζ {zeta}: não parou"));
                assert_eq!((end.x, end.v), (1.0, 0.0));
            }
            for omega in [0.0f32, -1.0, 1e-30, f32::MIN_POSITIVE, f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
                let mut s = moving(zeta);
                s.tune(omega, zeta);
                let end = settle(s).unwrap_or_else(|| panic!("tune({omega}, {zeta}): não parou"));
                assert_eq!((end.x, end.v), (1.0, 0.0));
            }
            for eps in [0.0f32, -1.0, f32::MIN_POSITIVE, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let mut s = Spring::new(0.0, 0.2, eps);
                s.tune(Spring::U95 / 0.2, zeta);
                s.set(1.0);
                let end = settle(s).unwrap_or_else(|| panic!("eps {eps}, ζ {zeta}: não parou"));
                assert_eq!((end.x, end.v), (1.0, 0.0));
            }
        }
        // Sem frequência (resposta infinita) os dois ramos fazem o mesmo: param no alvo
        // no primeiro passo.
        for zeta in [1.0f32, 0.465] {
            let mut s = moving(zeta);
            s.respond(f32::INFINITY);
            assert!(!s.step(1.0 / 60.0));
            assert_eq!((s.x, s.v, s.moving()), (1.0, 0.0, false), "ζ {zeta}");
        }
    }

    /// NaN e ±infinito em cada entrada pública não deixam o estado fora dos
    /// finitos, e a mola continua parando.
    #[test]
    fn mola_recusa_nan_por_fora() {
        let finite = |s: &Spring, what: &str| {
            assert!(s.x.is_finite() && s.v.is_finite() && s.target.is_finite(), "{what}: {s:?}");
        };
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for zeta in [1.0f32, 0.465] {
                let moving = || {
                    let mut s = from_rest(zeta);
                    s.step(0.05);
                    s
                };
                let s = Spring::new(bad, 0.2, 1e-3);
                finite(&s, "new(x)");
                assert!(!s.moving());
                for s in [Spring::new(0.0, bad, 1e-3), Spring::new(0.0, 0.2, bad)] {
                    finite(&s, "new(resposta, eps)");
                }
                let mut s = moving();
                s.snap(bad);
                finite(&s, "snap");
                assert_eq!((s.x, s.moving()), (1.0, false), "snap({bad}) para no alvo");
                let mut s = moving();
                s.set(bad);
                finite(&s, "set");
                assert_eq!(s.target, 1.0);
                let mut s = moving();
                s.respond(bad);
                finite(&s, "respond");
                let mut s = moving();
                s.tune(bad, bad);
                finite(&s, "tune");
                let mut s = moving();
                s.tune(Spring::U95 / 0.2, bad);
                finite(&s, "tune(ζ)");
                let mut s = moving();
                s.step(bad);
                finite(&s, "step");
                for s in [moving(), Spring::new(bad, bad, bad)] {
                    let mut s = s;
                    s.snap(bad);
                    s.set(bad);
                    s.respond(bad);
                    s.tune(bad, bad);
                    s.step(bad);
                    finite(&s, "tudo");
                    let end = settle(s).unwrap_or_else(|| panic!("{bad}, ζ {zeta}: não parou"));
                    finite(&end, "fim");
                    assert!(!end.moving());
                }
            }
        }
        // ζ NaN vira crítico.
        let mut s = from_rest(1.0);
        s.tune(Spring::U95 / 0.2, f32::NAN);
        assert_eq!(s.zeta, 1.0);
    }

    /// Um passo longo é igual a vários curtos também com ζ baixo: o corte em
    /// `U_END` não pula o fim da curva.
    #[test]
    fn mola_passo_longo_sem_salto() {
        for zeta in [1.0f32, 0.465, 0.05] {
            let dt = 45.0 / (Spring::U95 / 0.2);
            let (mut one, mut many) = (from_rest(zeta), from_rest(zeta));
            one.step(dt);
            for _ in 0..9 {
                many.step(dt / 9.0);
            }
            assert!((one.x - many.x).abs() < 1e-3, "ζ {zeta}: {one:?} {many:?}");
        }
    }

    /// As velocidades mudam as durações na ordem certa.
    #[test]
    fn velocidades() {
        let d = |sp| duration(CardAnim::Zoom, Phase::Open, sp, Which::Card);
        assert!(d(AnimSpeed::Fast) < d(AnimSpeed::Normal) && d(AnimSpeed::Normal) < d(AnimSpeed::Slow));
        assert_eq!(duration(CardAnim::None, Phase::Open, AnimSpeed::Slow, Which::Card), 0.0);
    }
}
