//! Movimento de abrir e fechar dos cartões: uma mola por canal da pose
//! (deslocamento, escala e opacidade). Interromper só muda o alvo: o cartão
//! segue de onde está, com a velocidade que tem.
//!
//! **Uma fonte só:** a mola é exata, então a pose `t` segundos depois de sair do
//! repouso é um passo só (`CardMotion::at`). O card, a prévia das configurações,
//! o "A seguir" e os GIFs usam estas mesmas funções.

use crate::anim::{Ctx, Origin, Phase, Pose, Spring, Which, duration};
use crate::config::{AnimSpeed, CardAnim};
use crate::ui::ease_out_cubic;

/// Distância do alvo que já conta como parada, na unidade de cada canal.
const EPS_PX: f32 = 0.1;
const EPS_FRAC: f32 = 7.5e-4;
const EPS_SCALE: f32 = 5e-4;
const EPS_ALPHA: f32 = 0.004;
/// Opacidade com que o cartão já sumiu (1 de 255).
const GONE: f32 = 0.004;

/// Um canal num estilo: de onde parte ao abrir, para onde volta se fecharem antes de
/// assentar, para onde vai ao fechar, e quanto da duração de abrir e de fechar é a
/// resposta da mola (95% do caminho).
#[derive(Clone, Copy)]
struct Track {
    from: f32,
    back: f32,
    to: f32,
    open: f32,
    close: f32,
    /// Ao abrir, a mola do "Estourar" (passa do alvo e volta): ω·duração e
    /// amortecimento, no lugar da resposta.
    bounce: Option<(f32, f32)>,
}

impl Track {
    const fn new(from: f32, to: f32, response: f32) -> Self {
        Self { from, back: from, to, open: response, close: response, bounce: None }
    }

    /// Canal que o estilo não mexe.
    const fn still(x: f32) -> Self {
        Self::new(x, x, 0.6)
    }
}

/// Os três canais de um estilo. O `dy` é em px lógicos (positivo: para a barra no
/// "Suave", para baixo em "Subir" e "Descer"), menos no "Deslizar": aí é a fração do
/// caminho até sumir atrás da barra (1 = sumiu).
struct Spec {
    dy: Track,
    scale: Track,
    alpha: Track,
}

fn spec(style: CardAnim, which: Which) -> Spec {
    let (still_dy, one) = (Track::still(0.0), Track::still(1.0));
    let fade = Track::new(0.0, 0.0, 0.6);
    match style {
        CardAnim::Smooth => {
            let (from, to) = if which == Which::Card { (24.0, 12.0) } else { (26.0, 26.0) };
            Spec { dy: Track::new(from, to, 0.6), scale: one, alpha: fade }
        }
        // Opaco: quem esconde é a barra. O alvo de fechar fica além da borda, para
        // cruzá-la com velocidade; 2,07 × a duração faz cruzar na duração de hoje.
        CardAnim::Slide => Spec { dy: Track { from: 1.0, back: 1.5, to: 1.5, open: 0.58, close: 2.07, bounce: None }, scale: one, alpha: one },
        CardAnim::Rise | CardAnim::Drop => {
            let up = if style == CardAnim::Rise { -1.0 } else { 1.0 };
            Spec { dy: Track::new(-up * 40.0, up * 32.0, 0.6), scale: one, alpha: Track { open: 0.45, ..fade } }
        }
        // ω e amortecimento da curva de antes (5,5 e π/0,3 por duração).
        CardAnim::Pop => Spec { dy: still_dy, scale: Track { bounce: Some((11.82, 0.465)), ..Track::new(0.8, 0.86, 0.6) }, alpha: Track { open: 0.2, ..fade } },
        CardAnim::Zoom => Spec { dy: still_dy, scale: Track::new(0.9, 0.94, 0.6), alpha: fade },
        CardAnim::Fade | CardAnim::None => Spec { dy: still_dy, scale: one, alpha: fade },
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum At {
    Hidden,
    Moving,
    Open,
}

/// Um cartão abrindo, fechando ou parado.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardMotion {
    at: At,
    /// Para onde vai: aberto ou fechado.
    opening: bool,
    /// Ainda não assentou aberto desde que apareceu: fechar volta para o lado de onde
    /// ele veio.
    fresh: bool,
    /// Estilo em uso (só muda parado) e qual cartão é.
    style: CardAnim,
    which: Which,
    dy: Spring,
    scale: Spring,
    alpha: Spring,
    /// Relógio do brilho do "Estourar", em fração da duração de abrir (negativo: apagado).
    glow: f32,
}

impl Default for CardMotion {
    fn default() -> Self {
        Self {
            at: At::Hidden,
            opening: false,
            fresh: true,
            style: CardAnim::None,
            which: Which::Card,
            dy: Spring::new(0.0, 0.0, EPS_PX),
            scale: Spring::new(1.0, 0.0, EPS_SCALE),
            alpha: Spring::new(0.0, 0.0, EPS_ALPHA),
            glow: -1.0,
        }
    }
}

impl CardMotion {
    /// Como está `t` segundos depois de começar a abrir (fechado antes) ou a fechar
    /// (aberto antes), saindo do repouso.
    pub fn at(open: bool, t: f32, style: CardAnim, speed: AnimSpeed, which: Which) -> Self {
        let mut m = if open { Self::default() } else { Self { at: At::Open, opening: true, ..Self::default() } };
        m.run(open, t, style, speed, which);
        m
    }

    /// Fechado e parado, no estilo `style` (o "Deslizar" fica atrás da barra).
    pub fn closed(style: CardAnim) -> Self {
        Self { style, ..Self::default() }
    }

    /// Quanto leva (s) para assentar aberto, ou para sumir.
    pub fn time(open: bool, style: CardAnim, speed: AnimSpeed, which: Which) -> f32 {
        let done = |t| Self::at(open, t, style, speed, which).at != At::Moving;
        let (mut lo, mut hi) = (0.0f32, 8.0f32);
        if done(1e-6) {
            return 0.0;
        }
        for _ in 0..24 {
            let mid = (lo + hi) * 0.5;
            if done(mid) { hi = mid } else { lo = mid }
        }
        hi
    }

    /// Avança `dt` segundos rumo a aberto ou fechado. `dt` não finito ou ≤ 0 vale 0: o
    /// pedido de abrir ou fechar conta (o card sai do repouso, ou inverte, na pose de
    /// partida), mas nada anda. Isso não depende do limite de `dt` do `frame_loop`.
    pub fn step(&mut self, open: bool, dt: f32, style: CardAnim, speed: AnimSpeed, which: Which) {
        let dt = if !(dt.is_finite() && dt > 0.0) {
            0.0
        } else if self.at == At::Moving {
            dt
        } else {
            // Saindo do repouso, o primeiro passo vale no máximo um quadro: o anterior
            // pode ter sido há muito (parado, o app desenha a 4 fps) e a animação
            // começaria pela metade.
            dt.min(1.0 / 60.0)
        };
        self.run(open, dt, style, speed, which);
    }

    fn run(&mut self, open: bool, dt: f32, style: CardAnim, speed: AnimSpeed, which: Which) {
        match self.at {
            At::Hidden if !open => return,
            At::Open if open => return,
            At::Moving => {
                if open != self.opening {
                    self.aim(open, speed);
                }
            }
            _ => {
                (self.style, self.which, self.fresh) = (style, which, open);
                if style == CardAnim::None {
                    (self.at, self.opening) = (if open { At::Open } else { At::Hidden }, open);
                    return;
                }
                let sp = spec(style, which);
                let start = |t: Track, rest: f32, eps: f32| Spring::new(if open { t.from } else { rest }, 0.0, eps);
                let eps_dy = if style == CardAnim::Slide { EPS_FRAC } else { EPS_PX };
                self.dy = start(sp.dy, 0.0, eps_dy);
                self.scale = start(sp.scale, 1.0, EPS_SCALE);
                self.alpha = start(sp.alpha, 1.0, EPS_ALPHA);
                self.glow = if open && style == CardAnim::Pop { 0.0 } else { -1.0 };
                self.at = At::Moving;
                self.aim(open, speed);
            }
        }
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        if self.glow >= 0.0 {
            self.glow += dt / duration(self.style, Phase::Open, speed, self.which).max(1e-3);
            if self.glow >= GLOW_END {
                self.glow = -1.0;
            }
        }
        let mut moving = self.dy.step(dt);
        moving |= self.scale.step(dt);
        moving |= self.alpha.step(dt);
        moving |= self.glow >= 0.0;
        if self.opening {
            if !moving {
                (self.at, self.fresh) = (At::Open, false);
            }
        } else if !moving || self.gone() {
            self.at = At::Hidden;
        }
    }

    /// Aponta os canais para aberto ou fechado, com a resposta do sentido.
    fn aim(&mut self, open: bool, speed: AnimSpeed) {
        self.opening = open;
        let sp = spec(self.style, self.which);
        let d = duration(self.style, if open { Phase::Open } else { Phase::Close }, speed, self.which);
        for (s, t, rest) in [(&mut self.dy, sp.dy, 0.0), (&mut self.scale, sp.scale, 1.0), (&mut self.alpha, sp.alpha, 1.0)] {
            s.set(if open {
                rest
            } else if self.fresh {
                t.back
            } else {
                t.to
            });
            match t.bounce.filter(|_| open) {
                Some((w, z)) => s.tune(w / d, z),
                None => {
                    s.tune(1.0, 1.0);
                    s.respond(d * if open { t.open } else { t.close });
                }
            }
        }
    }

    /// Fechando: já sumiu (atrás da barra, ou apagado)?
    fn gone(&self) -> bool {
        match self.style {
            CardAnim::Slide => self.dy.x() >= 1.0,
            _ => self.alpha.x() <= GONE,
        }
    }

    /// Aparece (mesmo que ainda invisível no começo)?
    pub fn visible(&self) -> bool {
        self.at != At::Hidden
    }

    /// Abrindo ou fechando (pede quadros seguidos).
    pub fn moving(&self) -> bool {
        self.at == At::Moving
    }

    pub fn pose(&self, ctx: Ctx) -> Pose {
        // Sentido "para a barra" na tela (+1: a barra está embaixo).
        let tb = if ctx.bar_below { 1.0 } else { -1.0 };
        match self.at {
            At::Open => return Pose::REST,
            At::Hidden => {
                let mut p = Pose { alpha: 0.0, ..Pose::REST };
                if self.style == CardAnim::Slide {
                    (p.alpha, p.clip, p.dy) = (1.0, true, tb * ctx.travel);
                }
                return p;
            }
            At::Moving => {}
        }
        let mut p = Pose { scale: self.scale.x(), alpha: self.alpha.x().clamp(0.0, 1.0), ..Pose::REST };
        match self.style {
            CardAnim::Smooth => p.dy = tb * self.dy.x(),
            // Passou da borda: escondido do mesmo jeito.
            CardAnim::Slide => (p.clip, p.dy) = (true, tb * self.dy.x().min(1.0) * ctx.travel),
            CardAnim::Rise | CardAnim::Drop => p.dy = self.dy.x(),
            CardAnim::Pop => {
                p.origin = Origin::Anchor;
                (p.glow, p.ring) = glow(self.glow);
            }
            CardAnim::Zoom | CardAnim::Fade | CardAnim::None => {}
        }
        p
    }
}

/// Fim do brilho do "Estourar", em fração da duração de abrir.
const GLOW_END: f32 = 0.82;

/// Brilho (0..1) e quanto o anel já se afastou: acende rápido até o exagero da mola e
/// apaga devagar.
fn glow(t: f32) -> (f32, f32) {
    if t < 0.0 {
        return (0.0, 0.0);
    }
    let smooth = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let g = if t < 0.26 { smooth((t - 0.04) / 0.22) } else { 1.0 - smooth((t - 0.26) / 0.56) };
    (g, ease_out_cubic((t - 0.04) / 0.76))
}

/// Pose de um cartão que entra, fica e sai sozinho ("A seguir"), `t` segundos depois
/// de aparecer: some em `total`.
pub fn timed_pose(style: CardAnim, speed: AnimSpeed, which: Which, t: f32, total: f32, ctx: Ctx) -> Pose {
    let close = CardMotion::time(false, style, speed, which).min(total * 0.4);
    let leave = total - close;
    if t >= total {
        return CardMotion::closed(style).pose(ctx);
    }
    let mut m = CardMotion::at(true, t.min(leave), style, speed, which);
    if t > leave {
        m.run(false, t - leave, style, speed, which);
    }
    m.pose(ctx)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTX: Ctx = Ctx { bar_below: true, travel: 220.0 };
    const ALL: [CardAnim; 8] =
        [CardAnim::Smooth, CardAnim::Slide, CardAnim::Rise, CardAnim::Drop, CardAnim::Pop, CardAnim::Zoom, CardAnim::Fade, CardAnim::None];
    const SPEEDS: [AnimSpeed; 3] = [AnimSpeed::Fast, AnimSpeed::Normal, AnimSpeed::Slow];

    /// Do clique até assentar (ou sumir): no máximo 1,25 × a duração de antes.
    /// `cargo test repouso_no_limite -- --nocapture` mostra a tabela.
    #[test]
    fn repouso_no_limite() {
        for style in ALL.into_iter().filter(|s| *s != CardAnim::None) {
            for which in [Which::Card, Which::UpNext] {
                for speed in SPEEDS {
                    let mut line = format!("{style:?} {which:?} {speed:?}:");
                    for open in [true, false] {
                        let d = duration(style, if open { Phase::Open } else { Phase::Close }, speed, which);
                        let t = CardMotion::time(open, style, speed, which);
                        line += &format!("  {} {:.0} ms (antes {:.0}, {:.2}x)", if open { "abrir" } else { "fechar" }, t * 1000.0, d * 1000.0, t / d);
                        assert!(t > 0.5 * d && t <= 1.25 * d, "{line}");
                    }
                    println!("{line}");
                }
            }
        }
        assert_eq!(CardMotion::time(true, CardAnim::None, AnimSpeed::Slow, Which::Card), 0.0);
    }

    /// Todo estilo começa invisível (ou escondido atrás da barra), termina
    /// parado no lugar e some ao fechar.
    #[test]
    fn comeca_e_termina_no_lugar() {
        for style in ALL {
            for which in [Which::Card, Which::UpNext] {
                let sp = AnimSpeed::Normal;
                let start = CardMotion::at(true, 0.0, style, sp, which).pose(CTX);
                let hidden = start.alpha <= 0.0 || (start.clip && start.dy >= CTX.travel - 1e-3);
                assert!(hidden || style == CardAnim::None, "{style:?} começa visível: {start:?}");
                assert_eq!(CardMotion::at(true, 3.0, style, sp, which).pose(CTX), Pose::REST, "{style:?}");
                let end = CardMotion::at(false, 3.0, style, sp, which);
                let p = end.pose(CTX);
                assert!(!end.visible() && (p.alpha <= 0.0 || (p.clip && p.dy >= CTX.travel - 1e-3)), "{style:?} termina visível: {p:?}");
                // Fechar parte de onde abrir terminou.
                let c0 = CardMotion::at(false, 0.0, style, sp, which).pose(CTX);
                assert!(c0.dy == 0.0 && c0.scale == 1.0 && c0.alpha == 1.0 || style == CardAnim::None, "{style:?}: {c0:?}");
            }
        }
    }

    /// 60, 120 e 144 quadros por segundo estão na mesma pose no mesmo instante, e
    /// iguais à de um passo só.
    #[test]
    fn mesma_pose_em_qualquer_taxa() {
        for style in ALL.into_iter().filter(|s| *s != CardAnim::None) {
            for open in [true, false] {
                for k in 1..=12 {
                    let t = k as f32 / 24.0; // múltiplo de 1/60? não: os passos somam até t.
                    let one = CardMotion::at(open, t, style, AnimSpeed::Slow, Which::Card).pose(CTX);
                    for fps in [60.0f32, 120.0, 144.0] {
                        let mut m = if open { CardMotion::default() } else { CardMotion::at(true, 9.0, style, AnimSpeed::Slow, Which::Card) };
                        let mut left = t;
                        while left > 1e-6 {
                            let dt = left.min(1.0 / fps);
                            m.step(open, dt, style, AnimSpeed::Slow, Which::Card);
                            left -= dt;
                        }
                        let p = m.pose(CTX);
                        let near = |a: f32, b: f32, e: f32| (a - b).abs() <= e;
                        assert!(
                            near(p.dy, one.dy, 0.25) && near(p.scale, one.scale, 1e-3) && near(p.alpha, one.alpha, 5e-3) && near(p.glow, one.glow, 0.02),
                            "{style:?} abrindo={open} {fps} em {t}: {p:?} {one:?}"
                        );
                    }
                }
            }
        }
    }

    /// Inverter em 20 pontos, abrindo e fechando: no instante da inversão nada pula
    /// de posição, escala ou opacidade, nem de velocidade.
    #[test]
    fn inverter_nao_pula_nem_da_tranco() {
        for style in ALL.into_iter().filter(|s| *s != CardAnim::None) {
            for speed in SPEEDS {
                // Quanto o `dy` deste estilo anda na tela (px), abrindo e fechando: a
                // folga da velocidade sai dele, e não do `travel` do "Deslizar".
                let span = (0..=300)
                    .flat_map(|i| [true, false].map(|o| CardMotion::at(o, i as f32 * 0.01, style, speed, Which::Card).pose(CTX).dy.abs()))
                    .fold(0.0f32, f32::max);
                for open in [true, false] {
                    let total = CardMotion::time(open, style, speed, Which::Card);
                    for i in 1..=20 {
                        let t = total * i as f32 / 21.0;
                        let h = 2e-4;
                        let mut m = CardMotion::at(open, t - h, style, speed, Which::Card);
                        let a = m.pose(CTX);
                        m.run(open, h, style, speed, Which::Card);
                        let b = m.pose(CTX);
                        m.run(!open, 1e-7, style, speed, Which::Card);
                        let c = m.pose(CTX);
                        assert!(
                            (c.dy - b.dy).abs() < 0.05 && (c.scale - b.scale).abs() < 1e-4 && (c.alpha - b.alpha).abs() < 1e-3,
                            "{style:?} {i}: {b:?} {c:?}"
                        );
                        m.run(!open, h, style, speed, Which::Card);
                        let d = m.pose(CTX);
                        // Velocidade antes e depois (por segundo), com folga para a
                        // aceleração (limitada) nesse instante.
                        let v = |p: f32, q: f32| (q - p) / h;
                        let top = |x: f32| x / duration(style, Phase::Close, speed, Which::Card);
                        assert!(
                            (v(a.dy, b.dy) - v(c.dy, d.dy)).abs() <= top(span) * 0.6 + 1e-3,
                            "{style:?} {speed:?} {open} {i}: dy {} -> {}",
                            v(a.dy, b.dy),
                            v(c.dy, d.dy)
                        );
                        assert!((v(a.scale, b.scale) - v(c.scale, d.scale)).abs() < top(0.2) * 0.6, "{style:?} {i} escala");
                        assert!(
                            (v(a.alpha, b.alpha) - v(c.alpha, d.alpha)).abs() < top(1.0) * 0.6,
                            "{style:?} {speed:?} {open} {i} opacidade {} -> {}",
                            v(a.alpha, b.alpha),
                            v(c.alpha, d.alpha)
                        );
                    }
                }
            }
        }
    }

    /// Avança `t` s a `fps` quadros por segundo, rumo a aberto ou fechado.
    fn run_for(m: &mut CardMotion, open: bool, t: f32, fps: f32, style: CardAnim) {
        let mut left = t;
        while left > 1e-6 {
            let dt = left.min(1.0 / fps);
            m.step(open, dt, style, AnimSpeed::Normal, Which::Card);
            left -= dt;
        }
    }

    /// Sem saltos: de um quadro (60 fps) para o outro nada anda demais.
    #[test]
    fn curvas_continuas() {
        for style in ALL.into_iter().filter(|s| *s != CardAnim::None) {
            for open in [true, false] {
                let mut m = if open { CardMotion::default() } else { CardMotion::at(true, 9.0, style, AnimSpeed::Fast, Which::Card) };
                let mut last: Option<Pose> = None;
                for i in 0..200 {
                    m.step(open, 1.0 / 60.0, style, AnimSpeed::Fast, Which::Card);
                    if !m.visible() {
                        break;
                    }
                    let p = m.pose(CTX);
                    // Saindo de invisível, o primeiro quadro pode estar em qualquer lugar.
                    if let Some(last) = last.filter(|l| l.alpha >= 0.01) {
                        // O deslizar da barra anda mais por quadro: até 35% do caminho.
                        let max_dy = if style == CardAnim::Slide { CTX.travel * 0.35 } else { 20.0 };
                        assert!((p.dy - last.dy).abs() <= max_dy, "{style:?} abrindo={open} pulou em {i}: {last:?} -> {p:?}");
                        assert!((p.scale - last.scale).abs() <= 0.08, "{style:?} abrindo={open} escala pulou em {i}");
                        assert!((p.alpha - last.alpha).abs() <= 0.65, "{style:?} abrindo={open} opacidade pulou em {i}");
                    }
                    last = Some(p);
                }
                assert!(!m.moving(), "{style:?} abrindo={open} não parou");
            }
        }
    }

    /// Deslizar: entra pela barra e sai por ela; com a barra no topo, o contrário.
    /// Subir e descer têm sentidos próprios, com a barra onde for, e voltam para o
    /// lado de onde vieram se fecharem antes de assentar.
    #[test]
    fn sentidos() {
        let top = Ctx { bar_below: false, ..CTX };
        let mid = |style, open, ctx| {
            let d = duration(style, if open { Phase::Open } else { Phase::Close }, AnimSpeed::Normal, Which::Card);
            CardMotion::at(open, d * 0.5, style, AnimSpeed::Normal, Which::Card).pose(ctx).dy
        };
        assert!(mid(CardAnim::Slide, true, CTX) > 0.0 && mid(CardAnim::Slide, false, CTX) > 0.0);
        assert!(mid(CardAnim::Slide, true, top) < 0.0 && mid(CardAnim::Slide, false, top) < 0.0);
        assert_eq!(CardMotion::at(true, 0.0, CardAnim::Slide, AnimSpeed::Normal, Which::Card).pose(CTX).dy, CTX.travel);
        for ctx in [CTX, top] {
            // Sobe: vem de baixo (dy > 0) e sai por cima (dy < 0).
            assert!(mid(CardAnim::Rise, true, ctx) > 0.0 && mid(CardAnim::Rise, false, ctx) < 0.0);
            assert!(mid(CardAnim::Drop, true, ctx) < 0.0 && mid(CardAnim::Drop, false, ctx) > 0.0);
        }
        // Fechar no meio da abertura: volta por onde veio, e some.
        for (style, sign) in [(CardAnim::Rise, 1.0), (CardAnim::Drop, -1.0)] {
            let mut m = CardMotion::at(true, 0.08, style, AnimSpeed::Normal, Which::Card);
            run_for(&mut m, false, 0.1, 60.0, style);
            assert!(m.pose(CTX).dy * sign > 0.0, "{style:?}: {:?}", m.pose(CTX));
            run_for(&mut m, false, 1.0, 60.0, style);
            assert!(!m.visible(), "{style:?}");
        }
    }

    /// Estourar: passa um pouco do tamanho (até ~4%), volta e assenta; o brilho
    /// acende e apaga dentro da abertura.
    #[test]
    fn estourar_passa_e_volta() {
        let d = duration(CardAnim::Pop, Phase::Open, AnimSpeed::Normal, Which::Card);
        let at = |i: usize| CardMotion::at(true, d * i as f32 / 100.0, CardAnim::Pop, AnimSpeed::Normal, Which::Card).pose(CTX);
        let scales: Vec<f32> = (0..=125).map(|i| at(i).scale).collect();
        let max = scales.iter().cloned().fold(0.0, f32::max);
        assert!(max > 1.02 && max < 1.045, "exagero {max}");
        assert!(scales[0] < 0.85 && scales[125] == 1.0);
        let peak = scales.iter().position(|v| *v == max).unwrap_or(0);
        assert!((20..45).contains(&peak), "pico em {peak}%");
        assert!(scales[85..].iter().all(|v| (v - 1.0).abs() < 0.004), "não assentou");
        let glow: Vec<f32> = (0..=125).map(|i| at(i).glow).collect();
        assert!(glow[0] == 0.0 && glow[125] == 0.0 && glow.iter().cloned().fold(0.0, f32::max) > 0.95);
        // Fechar não acende o brilho.
        assert!((0..=20).all(|i| CardMotion::at(false, 0.01 * i as f32, CardAnim::Pop, AnimSpeed::Normal, Which::Card).pose(CTX).glow == 0.0));
    }

    /// "Nenhuma" é seca; nos outros, o primeiro passo saindo do repouso vale um
    /// quadro, mesmo depois de muito tempo parado.
    #[test]
    fn nenhuma_e_primeiro_passo() {
        let mut m = CardMotion::default();
        m.step(true, 0.001, CardAnim::None, AnimSpeed::Slow, Which::Card);
        assert!(m.visible() && !m.moving() && m.pose(CTX) == Pose::REST);
        m.step(false, 0.001, CardAnim::None, AnimSpeed::Slow, Which::Card);
        assert!(!m.visible() && !m.moving());
        for style in ALL.into_iter().filter(|s| *s != CardAnim::None) {
            for open in [true, false] {
                let rest = if open { CardMotion::default() } else { CardMotion::at(true, 9.0, style, AnimSpeed::Normal, Which::Card) };
                let mut m = rest;
                m.step(open, 0.5, style, AnimSpeed::Normal, Which::Card);
                let want = CardMotion::at(open, 1.0 / 60.0, style, AnimSpeed::Normal, Which::Card);
                assert_eq!(m, want, "{style:?} abrindo={open}");
                // No meio, o passo é o que veio.
                m.step(open, 0.05, style, AnimSpeed::Normal, Which::Card);
                let (p, q) = (m.pose(CTX), CardMotion::at(open, 1.0 / 60.0 + 0.05, style, AnimSpeed::Normal, Which::Card).pose(CTX));
                assert!(
                    (p.dy - q.dy).abs() < 1e-3 && (p.scale - q.scale).abs() < 1e-5 && (p.alpha - q.alpha).abs() < 1e-5,
                    "{style:?} abrindo={open}: {p:?} {q:?}"
                );
            }
        }
    }

    /// Parado, aberto: desenha direto (sem escala nem brilho); `dt` esquisito não anda.
    #[test]
    fn parado_desenha_direto() {
        for style in ALL {
            let mut m = CardMotion::at(true, 9.0, style, AnimSpeed::Normal, Which::Card);
            assert!(m.visible() && !m.moving() && !m.pose(CTX).transforms(), "{style:?}");
            m.step(true, 1.0, style, AnimSpeed::Normal, Which::Card);
            assert_eq!(m.pose(CTX), Pose::REST);
            let mut m = CardMotion::at(true, 0.05, style, AnimSpeed::Normal, Which::Card);
            let before = m;
            for dt in [0.0f32, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                m.step(true, dt, style, AnimSpeed::Normal, Which::Card);
                assert_eq!(m, before, "{style:?} andou com {dt}");
                // Parado, fechado ou aberto: o pedido conta e o card fica na pose de
                // partida (posição e velocidade de quem ainda não andou).
                for (open, rest) in [(true, CardMotion::closed(style)), (false, CardMotion::at(true, 9.0, style, AnimSpeed::Normal, Which::Card))] {
                    let mut r = rest;
                    r.step(open, dt, style, AnimSpeed::Normal, Which::Card);
                    let start = CardMotion::at(open, 0.0, style, AnimSpeed::Normal, Which::Card);
                    assert_eq!(r, start, "{style:?} {open} com {dt}");
                    assert_ne!(r.at, rest.at, "{style:?} {open}: o pedido se perdeu com {dt}");
                    if style == CardAnim::None {
                        assert_eq!(r.visible(), open);
                    } else {
                        // Em movimento, mas sem ter andado: mais um `dt` inválido não muda nada.
                        assert!(r.moving(), "{style:?} {open}");
                        let again = r;
                        r.step(open, dt, style, AnimSpeed::Normal, Which::Card);
                        assert_eq!(r, again, "{style:?} {open}: andou com {dt}");
                    }
                }
            }
            // Os que só mexem posição e opacidade não pedem a camada escalada nunca.
            if matches!(style, CardAnim::Smooth | CardAnim::Slide | CardAnim::Rise | CardAnim::Drop | CardAnim::Fade) {
                for i in 0..40 {
                    let t = i as f32 * 0.01;
                    for open in [true, false] {
                        assert!(!CardMotion::at(open, t, style, AnimSpeed::Normal, Which::Card).pose(CTX).transforms(), "{style:?} {t}");
                    }
                }
            }
        }
    }

    /// "A seguir": entra, fica parado e sai dentro do tempo dele.
    #[test]
    fn a_seguir_no_tempo() {
        for style in ALL {
            for speed in SPEEDS {
                let total = 5.5;
                assert_eq!(timed_pose(style, speed, Which::UpNext, 2.0, total, CTX), Pose::REST, "{style:?}");
                for t in [total, total + 1.0] {
                    let end = timed_pose(style, speed, Which::UpNext, t, total, CTX);
                    assert!(end.alpha <= 0.0 || (end.clip && end.dy >= CTX.travel), "{style:?} {speed:?} {t}: {end:?}");
                }
                // Um quadro antes do fim já quase sumiu ("Nenhuma" some de uma vez).
                if style == CardAnim::None {
                    continue;
                }
                let end = timed_pose(style, speed, Which::UpNext, total - 1.0 / 60.0, total, CTX);
                assert!(end.alpha < 0.05 || (end.clip && end.dy >= CTX.travel * 0.85), "{style:?} {speed:?}: {end:?}");
                // Começa invisível e é o mesmo movimento do card.
                let p0 = timed_pose(style, speed, Which::UpNext, 0.0, total, CTX);
                assert!(p0.alpha <= 0.0 || p0.clip || style == CardAnim::None, "{style:?}: {p0:?}");
                for t in [0.05f32, 0.1, 0.2] {
                    assert_eq!(timed_pose(style, speed, Which::UpNext, t, total, CTX), CardMotion::at(true, t, style, speed, Which::UpNext).pose(CTX));
                }
            }
        }
    }

    /// Andar e pedir a pose não aloca nada.
    #[test]
    fn nao_aloca() {
        for style in ALL {
            let (_, n) = crate::alloc_count::count(|| {
                let mut m = CardMotion::default();
                let mut acc = 0.0;
                for i in 0..120 {
                    m.step(i < 50, 1.0 / 60.0, style, AnimSpeed::Normal, Which::Card);
                    acc += std::hint::black_box(m.pose(CTX)).alpha;
                }
                acc += timed_pose(style, AnimSpeed::Normal, Which::UpNext, 5.3, 5.5, CTX).alpha;
                std::hint::black_box(acc)
            });
            assert_eq!(n, 0, "{style:?}");
        }
    }
}
