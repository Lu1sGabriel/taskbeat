//! Card expandido e o cartão "A seguir": layout e desenho.

use super::*;

/// Cartão "A seguir" (sem a margem da sombra), em px lógicos.
const UPNEXT_W: f32 = 360.0;
const UPNEXT_H: f32 = 92.0;

/// Só as mini barras do card mudaram: refaz a área delas por cima do mesmo
/// quadro (o fundo guardado debaixo delas e as barras novas), sem redesenhar
/// o card inteiro. Devolve a área refeita (para mostrar só ela); `None`: não
/// há card desenhado com barras nesse tamanho (o quadro tem de ser o inteiro).
pub fn card_bars_update(cv: &mut Canvas, values: &[f32], th: &Theme, s: f32) -> Option<RectF> {
    CARD_BARS.with(|c| {
        let c = c.borrow();
        let b = c.as_ref().filter(|b| b.w == cv.w && b.h == cv.h)?;
        let r = RectF::new(b.rect.x.floor() - 1.0, b.rect.y.floor() - 1.0, b.rect.w.ceil() + 2.0, b.rect.h.ceil() + 2.0);
        let clip = cv.clip_rect();
        cv.set_clip(clip.intersect(r));
        cv.copy_from(0, 0, &b.bg, b.w, b.h, 0);
        card_bars(cv, b.rect, values, th, s);
        cv.set_clip(clip);
        Some(r)
    })
}

// ---------------------------------------------------------------- card expandido

#[derive(Default, Clone, Debug)]
pub struct CLayout {
    /// Tamanho total da superfície (card + margem da sombra).
    pub w: f32,
    pub h: f32,
    pub card: RectF,
    pub radius: f32,
    pub art: RectF,
    /// Selo do app de origem no canto da capa ("App de origem").
    pub source: Option<RectF>,
    pub title: RectF,
    pub artist: RectF,
    pub shuffle: RectF,
    pub prev: RectF,
    pub play: RectF,
    pub play_size: f32,
    pub next: RectF,
    pub repeat: RectF,
    pub seek: Option<RectF>,
    pub vol_btn: Option<RectF>,
    pub vol: Option<RectF>,
    pub vertical: bool,
    /// Atalhos dos apps de música (linha embaixo do card) e o texto ao lado.
    pub launch: Vec<RectF>,
    pub launch_label: RectF,
    /// Mixer de volume: a setinha (sempre, com a opção ligada), a área que
    /// abre (altura animada), o cabeçalho e as linhas (linha, slider, mudo).
    pub mixer_btn: Option<RectF>,
    pub mixer_area: RectF,
    pub mixer_head: RectF,
    pub mixer_rows: Vec<(RectF, RectF, RectF)>,
    /// Quanto o mixer está aberto (0..1, já com a curva da animação).
    pub mixer_open: f32,
    /// Altura (px inteiros) que o mixer aberto acrescenta ao card: o fundo
    /// guardado é o do card fechado, esticado no meio por esta altura.
    pub grown: f32,
    /// Faixa das linhas do mixer à vista (com mais apps, a lista rola).
    pub mixer_list: RectF,
    /// Seletor da saída de áudio no cabeçalho do mixer.
    pub mixer_dev: RectF,
    /// Quanto a lista do mixer rola no máximo (px lógicos) e quanto rolou (px).
    pub mixer_scroll_max: f32,
    pub mixer_scroll: f32,
    /// Tempos (decorrido e restante) embaixo do progresso.
    pub times: bool,
    /// Botão que mostra e esconde a letra na tela (ponta direita da linha do volume).
    pub lyrics: Option<RectF>,
    /// Título e artista centralizados sobre os botões, em vez de encostados
    /// à esquerda (o player da sobreposição da letra).
    pub center_text: bool,
}

/// Largura do card aberto na horizontal (px lógicos).
pub const CARD_W: f32 = 372.0;

impl CLayout {
    pub fn build(s: f32, cfg: &Config, has_seek: bool) -> Self {
        Self::build_w(s, cfg, has_seek, None)
    }

    /// Como `build`, com outra largura (px, no mínimo `CARD_W`) no card
    /// horizontal: o progresso e o volume esticam; os botões ficam com o
    /// tamanho de sempre, no meio da coluna do título (o player da letra).
    pub fn build_w(s: f32, cfg: &Config, has_seek: bool, width: Option<f32>) -> Self {
        let m = SHADOW_MARGIN * s;
        let pad = 16.0 * s;
        let mut l = CLayout { radius: Style::of(cfg).card_radius() * s, vertical: cfg.card_layout == CardLayout::Vertical, times: true, ..Default::default() };
        let seek = has_seek && cfg.card_seek;
        // Cinco botões com os ícones das pontas alinhados às bordas da coluna
        // (aleatório começa onde o título começa; repetir termina onde ele termina).
        let row = |x0: f32, x1: f32, y: f32, h: f32, inset: f32| {
            let (c0, c4) = (x0 + inset, x1 - inset);
            let step = (c4 - c0) / 4.0;
            let slot = |k: f32| RectF::new(c0 + k * step - step / 2.0, y, step, h);
            (slot(0.0), slot(1.0), slot(2.0), slot(3.0), slot(4.0))
        };
        let (cw, mut y);
        if !l.vertical {
            cw = width.map_or(CARD_W * s, |w| w.max(CARD_W * s));
            let art = 112.0 * s;
            l.art = RectF::new(m + pad, m + pad, art, art);
            let tx = l.art.right() + 18.0 * s;
            let tw = m + cw - pad - tx;
            let by = l.art.bottom() - 40.0 * s;
            // Mais largo que o normal: a fileira fica do tamanho de sempre, no meio da coluna.
            let rw = tw.min(m + CARD_W * s - pad - tx);
            let rx = tx + (tw - rw) / 2.0;
            (l.shuffle, l.prev, l.play, l.next, l.repeat) = row(rx, rx + rw, by, 40.0 * s, 9.0 * s);
            l.play_size = 38.0 * s;
            // Título e artista ficam centralizados entre o topo da capa e os
            // botões; `draw_card` sobe um pouco se houver álbum.
            let top = l.art.y;
            let ty = top + ((by - top) - 43.0 * s) / 2.0;
            l.title = RectF::new(tx, ty.round(), tw, 24.0 * s);
            l.artist = RectF::new(tx, (ty + 24.0 * s).round(), tw, 19.0 * s);
            y = l.art.bottom() + 16.0 * s;
        } else {
            cw = 304.0 * s;
            let art = cw - 2.0 * pad;
            l.art = RectF::new(m + pad, m + pad, art, art);
            l.title = RectF::new(m + pad, l.art.bottom() + 14.0 * s, art, 26.0 * s);
            l.artist = RectF::new(m + pad, l.art.bottom() + 40.0 * s, art, 19.0 * s);
            let by = l.art.bottom() + 66.0 * s;
            (l.shuffle, l.prev, l.play, l.next, l.repeat) = row(m + pad, m + cw - pad, by, 46.0 * s, 20.0 * s);
            l.play_size = 46.0 * s;
            y = by + 46.0 * s + 12.0 * s;
        }
        // Selo do app no canto de baixo da capa, como o da barra (um pouco
        // para fora dela, com um anel em volta).
        if cfg.show_source {
            let k = (if l.vertical { 32.0 } else { 24.0 } * s).round();
            let (cx, cy) = (l.art.right() - k * 0.22, l.art.bottom() - k * 0.22);
            l.source = Some(RectF::new(cx - k / 2.0, cy - k / 2.0, k, k));
        }
        // Progresso e volume com os trilhos nas mesmas bordas (as da capa e do texto).
        if seek {
            l.seek = Some(RectF::new(m + pad, y, cw - 2.0 * pad, 30.0 * s));
            y += 34.0 * s;
        }
        // Botão da letra na ponta direita da linha do volume, espelhando o do
        // volume na esquerda (o slider encolhe); sem o volume, a linha fica só com ele.
        let lyrics = cfg.lyrics.card_button;
        if cfg.show_volume || lyrics {
            if lyrics {
                l.lyrics = Some(RectF::new(m + cw - pad - 24.0 * s, y, 32.0 * s, 32.0 * s));
            }
            if cfg.show_volume {
                let b = RectF::new(m + pad - 8.0 * s, y, 32.0 * s, 32.0 * s);
                l.vol_btn = Some(b);
                let vx = m + pad + 26.0 * s;
                let right = m + cw - pad - if lyrics { 30.0 * s } else { 0.0 };
                l.vol = Some(RectF::new(vx, y, right - vx, 32.0 * s));
            }
            y += 36.0 * s;
        }
        let ch = y + 8.0 * s - m;
        l.card = RectF::new(m, m, cw, ch);
        l.w = cw + 2.0 * m;
        l.h = ch + 2.0 * m;
        l
    }

    /// Acrescenta a linha de atalhos para `n` apps de música embaixo do card.
    pub fn with_launchers(mut self, n: usize, s: f32) -> Self {
        if n == 0 {
            return self;
        }
        let pad = 16.0 * s;
        let size = 32.0 * s;
        let y = self.card.bottom() - 2.0 * s;
        let x0 = self.card.x + pad - 6.0 * s;
        self.launch = (0..n).map(|i| RectF::new(x0 + i as f32 * (size + 2.0 * s), y, size, size)).collect();
        let lx = x0 + n as f32 * (size + 2.0 * s) + 6.0 * s;
        self.launch_label = RectF::new(lx, y, (self.card.right() - pad - lx).max(0.0), size);
        let extra = size + 6.0 * s;
        self.card.h += extra;
        self.h += extra;
        self
    }
}

/// Sombra + fundo do card no estilo escolhido. `backdrop`: o que está atrás,
/// já desfocado (estilo acrílico); sem ele o acrílico vira um vidro sólido.
pub fn card_background(cv: &mut Canvas, b: &BgSpec) {
    card_bg(cv, b, None);
}

/// Opções de design que mudam o fundo do card e do "A seguir" (entram na
/// chave das camadas guardadas; o desfoque já vem no `id` do fundo acrílico).
fn card_look(cfg: &Config) -> (u8, bool, i32, i32, Style) {
    (cfg.card_shadow as u8, cfg.card_grain, cfg.glass_tint, cfg.artwork_dim, Style::of(cfg))
}

/// O que `card_background` desenha (para passar adiante sem uma lista enorme).
pub struct BgSpec<'a> {
    pub card: RectF,
    pub radius: f32,
    pub cfg: &'a Config,
    pub colors: &'a Colors,
    pub media: &'a MediaInfo,
    pub th: &'a Theme,
    pub s: f32,
    pub backdrop: Option<&'a Image>,
}

/// Intensidade do granulado do card (o acrílico tem o dele).
fn card_grain(cfg: &Config, th: &Theme, backdrop: bool) -> f32 {
    if !cfg.card_grain {
        return 0.0;
    }
    match cfg.card_style {
        CardStyle::Glass if backdrop => 0.026,
        CardStyle::Glass => 0.0,
        _ if th.dark => 0.022,
        _ => 0.014,
    }
}

/// Fundo do card; `skip`: faixa de linhas (y0, y1) sem granulado (é a que
/// estica com o mixer: o granulado dela é feito depois, na altura certa).
fn card_bg(cv: &mut Canvas, b: &BgSpec, skip: Option<(usize, usize)>) {
    let BgSpec { card, radius, cfg, colors, media, th, s, backdrop } = *b;
    match cfg.card_shadow {
        CardShadow::Strong => {
            cv.drop_shadow(card, radius, 28.0 * s, 10.0 * s, if th.dark { 0.58 } else { 0.24 });
            cv.drop_shadow(card, radius, 6.0 * s, 1.5 * s, if th.dark { 0.30 } else { 0.10 });
        }
        CardShadow::Soft => {
            cv.drop_shadow(card, radius, 16.0 * s, 5.0 * s, if th.dark { 0.30 } else { 0.12 });
            cv.drop_shadow(card, radius, 4.0 * s, 1.0 * s, if th.dark { 0.18 } else { 0.06 });
        }
        CardShadow::None => {}
    }
    let (x0, y0, w, h) = (card.x, card.y, card.w, card.h);
    // Posição relativa (0..1) e distância ao centro, para as luzes e a vinheta.
    let rel = move |x: f32, y: f32| (((x - x0) / w).clamp(0.0, 1.0), ((y - y0) / h).clamp(0.0, 1.0));
    match (cfg.card_style, &media.art) {
        (CardStyle::Artwork, Some(art)) => {
            // A Ilha deixa a capa aparecer mais (o vidro é claro).
            let dim = cfg.artwork_dim as f32 / 100.0 * if th.style.look == crate::config::Look::Ilha { 0.62 } else { 1.0 };
            let b = blurred(art);
            cv.draw_image_cover(card, &b, radius, 1.0);
            // Película escura (mais forte embaixo, onde ficam os controles), um
            // pouco da cor viva da capa no alto à esquerda e vinheta nas bordas.
            let glow = readable(art.vibrant, true);
            cv.fill_rrect_ca(x0, y0, card.right(), card.bottom(), radius, |x, y| {
                let (u, v) = rel(x, y);
                let light = (-(((u - 0.18) * 2.0).powi(2) + ((v - 0.15) * 2.2).powi(2))).exp();
                let edge = ((u - 0.5).powi(2) * 1.6 + (v - 0.5).powi(2) * 2.2).min(1.0);
                let c = lerp3([0.02, 0.02, 0.03], glow, 0.22 * light);
                (c, ((0.34 + 0.30 * v + 0.30 * edge - 0.10 * light) * dim).clamp(0.0, 0.92))
            });
        }
        (CardStyle::AlbumColor, _) | (CardStyle::Artwork, None) => {
            let bg = album_bg(cfg, colors, media);
            let dark = th.dark;
            let vib = media.art.as_ref().map(|a| a.vibrant).unwrap_or(th.accent);
            let glow = if dark { readable(vib, true) } else { lerp3(vib, [1.0; 3], 0.35) };
            let far: Rgb = if dark { [0.0; 3] } else { [1.0; 3] };
            cv.fill_rrect_ca(x0, y0, card.right(), card.bottom(), radius, |x, y| {
                let (u, v) = rel(x, y);
                // Luz da cor da capa no alto à esquerda (onde está a capa), fundo
                // mais profundo na diagonal oposta.
                let light = (-(((u - 0.16) * 1.8).powi(2) + ((v - 0.2) * 2.0).powi(2))).exp();
                let c = lerp3(bg, far, 0.32 * ((u * 0.45 + v * 0.55) - 0.2).clamp(0.0, 1.0));
                (lerp3(c, glow, (if dark { 0.30 } else { 0.22 }) * light), 1.0)
            });
        }
        (CardStyle::Glass, _) => {
            let base: Rgb = if th.dark { [0.12, 0.12, 0.13] } else { [0.96, 0.96, 0.965] };
            let tint = media.art.as_ref().map(|a| a.avg).unwrap_or(th.accent);
            let c = lerp3(base, tint, if th.dark { 0.14 } else { 0.06 });
            match backdrop {
                // Acrílico sem o granulado dele: vem logo abaixo, com o dos outros.
                Some(b) => {
                    cv.draw_image_cover(card, b, radius, 1.0);
                    let tint = cfg.glass_tint as f32 / 100.0;
                    cv.fill_round(card, radius, c, if th.dark { tint } else { (tint - 0.04).max(0.16) });
                }
                None => cv.fill_round(card, radius, c, 0.96),
            }
        }
    }
    // Película do visual: grafite no Estúdio, clara (fosco) na Ilha.
    let dark_bg = th.dark || cfg.card_style == CardStyle::Artwork;
    match th.style.look {
        crate::config::Look::Estudio => {
            let k = match cfg.card_style {
                CardStyle::Artwork => 0.70,
                CardStyle::AlbumColor => 0.55,
                CardStyle::Glass => 0.35,
            };
            look::graphite(cv, card, radius, dark_bg, k);
        }
        crate::config::Look::Ilha => look::frost(cv, card, radius, dark_bg),
        crate::config::Look::Palco => {}
    }
    // Granulado fino (tira o aspecto de "plástico" dos degradês), reflexo no
    // alto e contorno, no jeito do visual (o Estúdio é liso).
    let amount = if th.style.look == crate::config::Look::Estudio { 0.0 } else { card_grain(cfg, th, backdrop.is_some()) };
    match skip {
        None => look::finish(cv, card, radius, th.style, dark_bg, amount, s),
        Some((y0, y1)) => {
            // A faixa do meio fica sem granulado (é feito depois, na altura certa).
            let clip = cv.clip_rect();
            let w = cv.w as f32;
            cv.set_clip(clip.intersect(RectF::new(0.0, 0.0, w, y0 as f32)));
            cv.grain(card, radius, amount);
            cv.set_clip(clip.intersect(RectF::new(0.0, y1 as f32, w, cv.h as f32 - y1 as f32)));
            cv.grain(card, radius, amount);
            cv.set_clip(clip);
            look::finish(cv, card, radius, th.style, dark_bg, 0.0, s);
        }
    }
}

pub struct CardFrame<'a> {
    pub cfg: &'a Config,
    pub colors: &'a Colors,
    pub media: &'a MediaInfo,
    pub theme: Theme,
    pub it: Interact,
    pub pb: Playback,
    pub s: f32,
    /// O que está atrás do card, já desfocado (estilo acrílico).
    pub backdrop: Option<&'a Image>,
    /// Aviso rápido sobre o card: (texto, opacidade).
    pub hint: Option<(&'a str, f32)>,
    /// Apps de música instalados (atalhos embaixo do card, em `l.launch`).
    pub launchers: &'a [crate::shared::Launcher],
    /// Barras de áudio (mini visualizador ao lado do título), se ligadas.
    pub viz: Option<&'a [f32]>,
    /// Mixer de volume (com a opção ligada): dispositivo e apps.
    pub mixer: Option<&'a crate::shared::MixerState>,
}

/// Mini barras de áudio do card (até 7, na cor de destaque, mais claras em cima).
fn card_bars(cv: &mut Canvas, r: RectF, values: &[f32], th: &Theme, s: f32) {
    if values.is_empty() {
        return;
    }
    // Até 7 barras; cada uma pega a maior de uma faixa dos valores. As faixas
    // dividem o total por igual (com 10 valores: 1,1,2,1,2,1,2), sem passar
    // do fim (com "div_ceil" por faixa, 8 a 11 valores estouravam).
    let n = values.len().min(7);
    let slot = r.w / n as f32;
    let bw = (slot * 0.58).max(2.0 * s);
    let top = lerp3(th.accent, [1.0; 3], if th.dark { 0.35 } else { 0.0 });
    let (y1, h) = (r.bottom(), r.h);
    for i in 0..n {
        let (a, b) = (i * values.len() / n, (i + 1) * values.len() / n);
        let v = values[a..b.max(a + 1)].iter().copied().fold(0.0f32, f32::max);
        let bh = (3.0 * s + v.clamp(0.0, 1.0) * (h - 3.0 * s)).round();
        let x = r.x + i as f32 * slot + (slot - bw) / 2.0;
        cv.fill_rrect_ca(x, y1 - bh, x + bw, y1, bw / 2.0, |_, y| (lerp3(th.accent, top, ((y1 - y) / h).clamp(0.0, 1.0)), 1.0));
    }
}

pub fn draw_card(cv: &mut Canvas, tr: &mut TextRenderer, l: &CLayout, f: &CardFrame) {
    let (s, th, m, cfg) = (f.s, &f.theme, f.media, f.cfg);
    let it = f.it.styled(cfg);

    // Fundo, sombra e capa não mudam de um quadro para o outro: ficam numa
    // camada guardada e os quadros seguintes só a compõem.
    let art_r = (l.radius * 0.6).max(6.0 * s);
    let art_shape = if cfg.cover_shape == Shape::Circle && !l.vertical { Shape::Circle } else { Shape::Rounded };
    // Com o mixer aberto (ou abrindo) o fundo não é redesenhado na altura
    // nova a cada quadro (capa desfocada, película e granulado custam ~20 ms):
    // usa o do card fechado e estica uma faixa do meio, entre a capa e a
    // borda de baixo (tudo ali são degradês suaves).
    let grow = l.grown.round().max(0.0) as usize;
    let base = RectF { h: l.card.h - grow as f32, ..l.card };
    let band = (((l.art.bottom() + 32.0 * s).ceil().max(0.0) as usize), ((base.bottom() - l.radius.max(8.0 * s) - 4.0 * s).floor().max(0.0) as usize));
    let grow = if band.1 > band.0 + 4 && grow < cv.h { grow } else { 0 };
    let base = RectF { h: l.card.h - grow as f32, ..l.card };
    let key = layer_key((
        (cfg.card_style as u8, art_shape as u8, cfg.show_source, l.vertical, card_look(cfg)),
        (rect_bits(base), rect_bits(l.art), l.radius.to_bits()),
        (m.art.as_ref().map(|a| a.id), m.icon.as_ref().map(|a| a.id)),
        (th.dark, th.accent.map(f32::to_bits), th.fg.map(f32::to_bits), f.colors.accent.map(f32::to_bits)),
        f.backdrop.map(|b| b.id),
    ));
    let draw_bg = |cv: &mut Canvas| {
        card_bg(cv, &BgSpec { card: base, radius: l.radius, cfg, colors: f.colors, media: m, th, s, backdrop: f.backdrop }, Some(band));
        if let Some(a) = &m.art {
            art_shadow(cv, l.art, art_r, a, th, s);
        }
        match art_shape {
            Shape::Circle => draw_art(&mut DrawCtx { cv, tr, s }, l.art, m, th, Shape::Circle, cfg.show_source.then_some(0.0)),
            _ => match &m.art {
                Some(a) => {
                    cv.draw_image_cover(l.art, a, art_r, 1.0);
                    cv.stroke_round(l.art, art_r, s, [1.0; 3], 0.10);
                }
                None => draw_art(&mut DrawCtx { cv, tr, s }, l.art, m, th, Shape::Rounded, cfg.show_source.then_some(0.0)),
            },
        }
        // Sem capa o próprio ícone do app já está no lugar dela.
        if let (Some(b), Some(_)) = (l.source, &m.art) {
            card_badge(cv, b, m, th, s);
        }
    };
    // Fundo na altura atual: o guardado (esticado com o mixer) e o granulado
    // da faixa do meio feito por cima, na altura certa. Fechado ou aberto
    // parado, essa camada é reaproveitada; abrindo, é refeita (é barata).
    let (w, h) = (cv.w, cv.h);
    let h0 = h - grow;
    // A camada final antiga é solta antes (para a memória dela ser reaproveitada).
    CARD_BARS.with(|c| *c.borrow_mut() = None);
    let bg = layer(LayerTag::Card, key, w, h0, draw_bg);
    let amount = card_grain(cfg, th, f.backdrop.is_some());
    let fin = layer(LayerTag::CardFinal, layer_key((key, grow, band)), w, h, |fcv| {
        fcv.composite_rows(&bg, w, h0, |y| stretch_row(y, band.0, band.1, grow));
        fcv.set_clip(RectF::new(0.0, band.0 as f32, w as f32, (band.1 - band.0 + grow) as f32));
        fcv.grain_tile(l.card, l.radius, amount);
    });
    cv.composite(0, 0, &fin, w, h, 1.0);

    // Título, artista.
    let title = if !m.present() {
        crate::i18n::tr("Nada tocando").to_string()
    } else if m.title.is_empty() {
        m.app.clone()
    } else {
        m.title.clone()
    };
    // Mini barras de áudio na ponta direita da linha do título (como no Mac).
    let bars_w = 30.0 * s;
    let bars = f.viz.filter(|_| cfg.card_viz && m.present());
    let title_w = |r: RectF| if bars.is_some() { RectF { w: r.w - bars_w - 10.0 * s, ..r } } else { r };
    let draw_bars = |cv: &mut Canvas, t: RectF| {
        if let Some(v) = bars {
            let rect = RectF::new(t.right() - bars_w, t.y + 3.0 * s, bars_w, t.h - 5.0 * s);
            card_bars(cv, rect, v, th, s);
            CARD_BARS.with(|c| *c.borrow_mut() = Some(BarsSpot { rect, bg: fin.clone(), w: cv.w, h: cv.h }));
        }
    };
    if l.vertical {
        // Coluna larga: "Artista · Álbum" numa linha só.
        let t = title_w(l.title);
        text(&mut DrawCtx { cv, tr, s }, &title, t, Ink { font: Font::CardTitle, c: th.fg, a: 1.0 });
        draw_bars(cv, l.title);
        artist_line(&mut DrawCtx { cv, tr, s }, &artist_album(m), source_name(cfg, m), l.artist, Ink { font: Font::Subtitle, c: th.fg, a: 0.72 });
    } else {
        // Álbum numa terceira linha; o bloco sobe metade dela para seguir centralizado.
        let sub = artist_album(m);
        let album = (sub != m.artist && !m.artist.is_empty()).then(|| m.album.trim());
        let dy = if album.is_some() { -8.0 * s } else { 0.0 };
        let (t, a) = (title_w(l.title.offset(0.0, dy)), l.artist.offset(0.0, dy));
        let artist = if m.artist.is_empty() { &sub } else { &m.artist };
        let album_r = RectF::new(a.x, a.bottom() - 1.0 * s, a.w, 17.0 * s);
        if l.center_text {
            // No meio da coluna, que é o meio do play (sem as mini barras nem o nome do app).
            text_center(&mut DrawCtx { cv, tr, s }, &title, l.title.offset(0.0, dy), Ink { font: Font::CardTitle, c: th.fg, a: 1.0 });
            let main = match source_name(cfg, m) {
                Some(app) if artist.is_empty() => app.to_string(),
                Some(app) => format!("{artist} · {app}"),
                None => artist.to_string(),
            };
            text_center(&mut DrawCtx { cv, tr, s }, &main, a, Ink { font: Font::Subtitle, c: th.fg, a: 0.72 });
            if let Some(album) = album {
                text_center(&mut DrawCtx { cv, tr, s }, album, album_r, Ink { font: Font::Small, c: th.fg, a: 0.52 });
            }
        } else {
            text(&mut DrawCtx { cv, tr, s }, &title, t, Ink { font: Font::CardTitle, c: th.fg, a: 1.0 });
            draw_bars(cv, l.title.offset(0.0, dy));
            artist_line(&mut DrawCtx { cv, tr, s }, artist, source_name(cfg, m), a, Ink { font: Font::Subtitle, c: th.fg, a: 0.72 });
            if let Some(album) = album {
                text(&mut DrawCtx { cv, tr, s }, album, album_r, Ink { font: Font::Small, c: th.fg, a: 0.52 });
            }
        }
    }

    // Controles. Aleatório/repetir: sempre (apagados quando o player não deixa
    // mudar pelo Windows, como os navegadores) ou só quando dá, conforme a opção.
    let always = cfg.card_shuffle_repeat == ShuffleRepeat::Always;
    for h in [Hit::Shuffle, Hit::Prev, Hit::Next, Hit::Repeat, Hit::VolBtn, Hit::Lyrics] {
        let shown = match h {
            Hit::Shuffle => m.can_shuffle || always,
            Hit::Repeat => m.can_repeat || always,
            _ => true,
        };
        if f.it.hover == Some(h) && shown {
            let r = match h {
                Hit::Shuffle => l.shuffle,
                Hit::Prev => l.prev,
                Hit::Next => l.next,
                Hit::Repeat => l.repeat,
                Hit::Lyrics => l.lyrics.unwrap_or_default(),
                _ => l.vol_btn.unwrap_or_default(),
            };
            let k = r.h.min(r.w) - 4.0 * s;
            hover_bg(cv, RectF::new(r.cx() - k / 2.0, r.cy() - k / 2.0, k, k), k / 2.0, th, f.it.pressed == Some(h));
        }
    }
    let ct = controls_theme(cfg.card_controls, &cfg.card_controls_rgb, th, m);
    let mid = if cfg.card_controls == crate::config::ControlColor::WhiteAccent { ct.fg } else { ct.accent };
    let side = Sides::of(cfg.card_sides, cfg.card_sides_alpha, mid, th, m, it, s);
    if m.can_shuffle || always {
        side.toggle(cv, tr, l.shuffle, G_SHUFFLE, f.pb.shuffle && m.can_shuffle, Hit::Shuffle);
    }
    side.draw(cv, tr, l.prev, G_PREV, Font::Icon, Hit::Prev);
    play_button(
        &mut DrawCtx { cv, tr, s },
        l.play,
        PlayBtn { size: l.play_size, shape: cfg.play_shape, playing: f.pb.playing, enabled: m.can_toggle },
        &ct,
        &it,
    );
    side.draw(cv, tr, l.next, G_NEXT, Font::Icon, Hit::Next);
    let g = if f.pb.repeat == 1 { G_REPEAT_ONE } else { G_REPEAT_ALL };
    if m.can_repeat || always {
        side.toggle(cv, tr, l.repeat, g, f.pb.repeat != 0 && m.can_repeat, Hit::Repeat);
    }

    // Progresso com tempos embaixo.
    if let (Some(r), Some((x0, x1))) = (l.seek, l.seek_track(s)) {
        // Estúdio: uma régua fina separa os controles do tempo (como num painel).
        if th.style.look == crate::config::Look::Estudio {
            let y = (r.y - 9.0 * s).round();
            cv.fill_rrect(Edges { x0, y0: y, x1, y1: y + s.round().max(1.0) }, 0.0, if th.dark { 0.10 } else { 0.12 }, th.fg);
        }
        let mut pos = f.pb.pos;
        let mut t = if m.dur > 0.0 { (pos / m.dur) as f32 } else { 0.0 };
        if let Some(p) = f.pb.seek_preview {
            t = p;
            pos = p as f64 * m.dur;
        }
        let hot = (f.it.hover == Some(Hit::Seek) || f.it.drag == Some(Hit::Seek)) && m.can_seek;
        slider(cv, SliderPos { x0, x1, cy: r.y + 7.0 * s, t }, th, hot, hot, s);
        if l.times {
            text(&mut DrawCtx { cv, tr, s }, &fmt_time(pos), RectF::new(x0, r.y + 13.0 * s, 60.0 * s, 16.0 * s), Ink { font: Font::Small, c: th.fg, a: 0.62 });
            text_right(
                &mut DrawCtx { cv, tr, s },
                &format!("-{}", fmt_time((m.dur - pos).max(0.0))),
                x1,
                r.y + 13.0 * s,
                16.0 * s,
                Ink { font: Font::Small, c: th.fg, a: 0.62 },
            );
        }
    }

    // Volume.
    if let (Some(b), Some(r), Some((x0, x1))) = (l.vol_btn, l.vol, l.vol_track(s)) {
        let v = f.pb.volume;
        let g = if f.pb.muted || v <= 0.0 {
            G_MUTE
        } else if v < 0.34 {
            G_VOL1
        } else if v < 0.67 {
            G_VOL2
        } else {
            G_VOL3
        };
        ctrl_glyph(&mut DrawCtx { cv, tr, s }, b, g, Ink { font: Font::IconSmall, c: th.fg, a: 0.9 }, &it, Hit::VolBtn);
        let hot = f.it.hover == Some(Hit::Vol) || f.it.drag == Some(Hit::Vol);
        let fill = f.it.vol_fill.unwrap_or(if f.pb.muted { 0.0 } else { v });
        slider(cv, SliderPos { x0, x1, cy: r.cy(), t: fill }, th, hot, true, s);
    }

    // Letra na tela: ícone com o pontinho embaixo quando ela está à vista
    // (como o aleatório e o repetir ligados).
    if let Some(b) = l.lyrics {
        let on = cfg.lyrics.show;
        ctrl_glyph(&mut DrawCtx { cv, tr, s }, b, G_LYRICS, Ink { font: Font::IconSmall, c: th.fg, a: if on { 1.0 } else { 0.9 } }, &it, Hit::Lyrics);
        if on {
            let y = (b.bottom() - 5.0 * s).max(b.cy() + 8.0 * s).min(b.bottom() - 2.0 * s);
            cv.fill_circle(b.cx(), y, 1.7 * s, th.fg, 0.95);
        }
    }

    // Mixer de volume (setinha embaixo; aberto, uma linha por app).
    if let Some(mx) = f.mixer.filter(|_| l.mixer_btn.is_some()) {
        mixer_section(cv, tr, l, f, mx);
    }

    // Atalhos para abrir os apps de música.
    if !l.launch.is_empty() {
        launcher_row(cv, tr, l, f);
    }

    // Aviso rápido (ex.: clicou em aleatório num player que não deixa).
    if let Some((msg, a)) = f.hint {
        let h = 26.0 * s;
        let tw = tr.mask(msg, Font::Caption, (l.card.w - 40.0 * s) as i32, h as i32, Align::Left).used_width();
        let w = (tw + 28.0 * s).min(l.card.w - 24.0 * s);
        let y = l.shuffle.bottom() + 4.0 * s;
        let r = RectF::new((l.card.cx() - w / 2.0).round(), y.round(), w, h);
        cv.drop_shadow(r, h / 2.0, 10.0 * s, 2.0 * s, 0.35 * a);
        cv.fill_round(r, h / 2.0, [0.10, 0.10, 0.11], 0.92 * a);
        cv.stroke_round(r, h / 2.0, s, [1.0; 3], 0.10 * a);
        text_center(&mut DrawCtx { cv, tr, s }, msg, r, Ink { font: Font::Caption, c: [1.0; 3], a });
    }

    // Dica da setinha do mixer: por último, por cima de tudo (dos atalhos também).
    if let Some(b) = l.mixer_btn.filter(|_| f.it.hover == Some(Hit::MixToggle) && f.it.tip > 0.0) {
        let msg = crate::i18n::tr(if l.mixer_open > 0.5 { "Fechar mixer de volume" } else { "Abrir mixer de volume" });
        tooltip(cv, tr, msg, b, th, f.it.tip, s);
    }
    if let Some(b) = l.lyrics.filter(|_| f.it.hover == Some(Hit::Lyrics) && f.it.tip > 0.0) {
        tooltip(cv, tr, &lyrics_tip(cfg), b, th, f.it.tip, s);
    }
    if let Some(b) = l.source.filter(|_| f.it.hover == Some(Hit::Source) && f.it.tip > 0.0 && !m.app.is_empty()) {
        tooltip(cv, tr, &crate::i18n::tr("Tocando no {}").replace("{}", &m.app), b, th, f.it.tip, s);
    }
}

/// Nome do app para o fim da linha do artista ("App de origem": "Selo e nome").
fn source_name<'a>(cfg: &Config, m: &'a MediaInfo) -> Option<&'a str> {
    (cfg.show_source && cfg.source_name && !m.app.is_empty()).then_some(m.app.as_str())
}

/// Linha do artista com o nome do app no fim, mais apagado ("Artista · Brave").
/// O nome tem lugar garantido (até metade da linha); o artista corta antes.
fn artist_line(ctx: &mut DrawCtx, main: &str, app: Option<&str>, r: RectF, ink: Ink) {
    let Ink { font, c, a } = ink;
    let Some(app) = app else {
        text(ctx, main, r, ink);
        return;
    };
    let suffix = if main.is_empty() { app.to_string() } else { format!(" · {app}") };
    let sw = ctx.tr.mask(&suffix, font, r.w.max(1.0) as i32, r.h.max(1.0) as i32, Align::Left).used_width().min(r.w * 0.5);
    let mw = if main.is_empty() { 0.0 } else { ctx.tr.mask(main, font, (r.w - sw).max(1.0) as i32, r.h.max(1.0) as i32, Align::Left).used_width() };
    text(ctx, main, RectF::new(r.x, r.y, r.w - sw, r.h), Ink { font, c, a });
    text(ctx, &suffix, RectF::new(r.x + mw, r.y, r.w - mw, r.h), Ink { font, c, a: a * 0.62 });
}

/// Dica do botão da letra, com o atalho quando ele funciona.
fn lyrics_tip(cfg: &Config) -> String {
    let what = crate::i18n::tr(if cfg.lyrics.show { "Esconder a letra" } else { "Mostrar a letra na tela" });
    #[cfg(windows)]
    if let Some(k) = crate::lyrics_overlay::working_hotkey(cfg.lyrics.hotkey) {
        return format!("{what} ({k})");
    }
    what.to_string()
}

/// Linha de atalhos: ícone de cada app de música; o nome do que está sob o
/// mouse ao lado.
fn launcher_row(cv: &mut Canvas, tr: &mut TextRenderer, l: &CLayout, f: &CardFrame) {
    let (s, th) = (f.s, &f.theme);
    // Linha fina separando dos controles.
    let y = l.launch[0].y - 1.0 * s;
    cv.fill_rrect(Edges { x0: l.card.x + 16.0 * s, y0: y, x1: l.card.right() - 16.0 * s, y1: y + 1.0 * s }, 0.5 * s, if th.dark { 0.10 } else { 0.08 }, th.fg);
    let n = l.launch.len().min(f.launchers.len());
    // Arrastando um atalho: os outros abrem espaço onde ele vai cair.
    let dragging = match f.it.drag {
        Some(Hit::Launch(i)) if (i as usize) < n => Some((i as usize, launch_drop_slot(&l.launch[..n], f.it.drag_x))),
        _ => None,
    };
    let mut label: Option<&str> = None;
    for i in 0..n {
        let app = &f.launchers[i];
        let h = Hit::Launch(i as u8);
        let slot = match dragging {
            Some((from, _)) if i == from => continue,
            Some((from, to)) if from < to && i > from && i <= to => i - 1,
            Some((from, to)) if to < from && i >= to && i < from => i + 1,
            _ => i,
        };
        let r = l.launch[slot];
        let hot = f.it.hover == Some(h) && dragging.is_none();
        if hot {
            label = Some(&app.name);
            hover_bg(cv, r.inset(2.0 * s), 8.0 * s, th, f.it.pressed == Some(h));
        }
        let k = if f.it.pressed == Some(h) && hot { 18.0 * s } else { 20.0 * s };
        launcher_icon(&mut DrawCtx { cv, tr, s }, RectF::new(r.cx() - k / 2.0, r.cy() - k / 2.0, k, k), app, th, 1.0);
    }
    // O arrastado vai por cima, um pouco maior e com sombra, seguindo o mouse.
    if let Some((from, _)) = dragging {
        let app = &f.launchers[from];
        label = Some(&app.name);
        let r = l.launch[from];
        let cx = f.it.drag_x.clamp(l.launch[0].cx(), l.launch[n - 1].cx());
        let k = 23.0 * s;
        let ir = RectF::new(cx - k / 2.0, r.cy() - k / 2.0 - 2.0 * s, k, k);
        cv.drop_shadow(ir, 6.0 * s, 8.0 * s, 3.0 * s, 0.45);
        launcher_icon(&mut DrawCtx { cv, tr, s }, ir, app, th, 1.0);
    }
    // Parado, só os ícones; o nome aparece com o mouse em cima (ou arrastando).
    if let Some(msg) = label {
        text(&mut DrawCtx { cv, tr, s }, msg, l.launch_label, Ink { font: Font::Small, c: th.fg, a: 0.85 });
    }
}

// ---------------------------------------------------------------- "A seguir"

pub fn upnext_size(s: f32) -> (f32, f32) {
    let m = SHADOW_MARGIN * s;
    (UPNEXT_W * s + 2.0 * m, UPNEXT_H * s + 2.0 * m)
}

/// Retângulo do cartão "A seguir" dentro da sua superfície (sem a sombra).
pub fn upnext_card(s: f32) -> RectF {
    let m = SHADOW_MARGIN * s;
    RectF::new(m, m, UPNEXT_W * s, UPNEXT_H * s)
}

/// Um quadro do cartão "A seguir".
pub struct UpNextFrame<'a> {
    pub cfg: &'a Config,
    pub colors: &'a Colors,
    pub media: &'a MediaInfo,
    pub th: &'a Theme,
    /// Segundos desde que apareceu e quanto ele dura.
    pub t: f32,
    pub total: f32,
    /// O que está atrás do cartão, já desfocado (estilo acrílico).
    pub backdrop: Option<&'a Image>,
}

/// Cartão "A seguir" (t = segundos desde que apareceu; `total` = duração).
///
/// Grade: capa de 64 px à esquerda; à direita, quatro linhas cujo topo e base
/// coincidem com os da capa: selo "A SEGUIR", título, "artista · álbum" e a
/// barrinha do tempo restante do cartão.
pub fn draw_upnext(ctx: &mut DrawCtx, f: &UpNextFrame) {
    let s = ctx.s;
    let UpNextFrame { cfg, colors, media, th, t, total, backdrop } = *f;
    let card = upnext_card(s);
    let radius = Style::of(cfg).card_radius() * s;
    let key = layer_key((
        (cfg.card_style as u8, rect_bits(card), radius.to_bits(), card_look(cfg)),
        media.art.as_ref().map(|a| a.id),
        (th.dark, th.accent.map(f32::to_bits), colors.accent.map(f32::to_bits)),
        backdrop.map(|b| b.id),
    ));
    cached_layer(ctx.cv, LayerTag::UpNext, key, 1.0, |cv| card_background(cv, &BgSpec { card, radius, cfg, colors, media, th, s, backdrop }));

    let pad = 14.0 * s;
    let full = card.h - 2.0 * pad;
    let slot = RectF::new(card.x + pad, card.y + pad, full, full);
    let art_r = (radius * 0.55).max(6.0 * s);
    let k = 0.86 + 0.14 * ease_out_back(t / 0.6);
    let a = full * k;
    let art = RectF::new(slot.cx() - a / 2.0, slot.cy() - a / 2.0, a, a);
    match &media.art {
        Some(img) => {
            art_shadow(ctx.cv, art, art_r, img, th, s);
            ctx.cv.draw_image_cover(art, img, art_r, 1.0);
            ctx.cv.stroke_round(art, art_r, s, [1.0; 3], 0.10);
            // Selo do app no canto da capa, como no card.
            if cfg.show_source {
                let b = (18.0 * s * k).round();
                let (cx, cy) = (art.right() - b * 0.22, art.bottom() - b * 0.22);
                card_badge(ctx.cv, RectF::new(cx - b / 2.0, cy - b / 2.0, b, b), media, th, s);
            }
        }
        None => draw_art(ctx, art, media, th, Shape::Rounded, cfg.show_source.then_some(0.0)),
    }

    let tx0 = slot.right() + 14.0 * s;
    let right = card.right() - 16.0 * s;
    let slide = (1.0 - ease_out_cubic((t - 0.1) / 0.5)) * 12.0 * s;
    let ta = ((t - 0.1) / 0.35).clamp(0.0, 1.0);
    let tx = tx0 + slide;
    let tw = right - tx0;
    let _ = tx;
    let top = slot.y;

    // Selo "A SEGUIR": pílula preenchida na cor de destaque, com brilho suave
    // e o mini equalizador; entra crescendo da esquerda.
    let label = crate::i18n::tr("A SEGUIR");
    let lh = 19.0 * s;
    let lw = ctx.tr.mask(label, Font::Label, (160.0 * s) as i32, lh as i32, Align::Left).used_width();
    let grow = ease_enter(((t - 0.05) / 0.45).clamp(0.0, 1.0));
    let full_w = 27.0 * s + lw + 10.0 * s;
    let badge = RectF::new(tx0, top - 1.5 * s, (lh + (full_w - lh) * grow).round(), lh);
    let ba = ((t - 0.05) / 0.2).clamp(0.0, 1.0);
    let on = th.on_accent;
    ctx.cv.glow(badge, lh / 2.0, 10.0 * s, 2.0 * s, th.accent, 0.38 * ba);
    let (by0, bh) = (badge.y, badge.h);
    let (c0, c1) = (lerp3(th.accent, [1.0; 3], 0.12), lerp3(th.accent, [0.0; 3], 0.10));
    ctx.cv.fill_rrect_ca(badge.x, badge.y, badge.right(), badge.bottom(), lh / 2.0, |_, y| (lerp3(c0, c1, ((y - by0) / bh).clamp(0.0, 1.0)), ba));
    ctx.cv.stroke_round(badge, lh / 2.0, s, [1.0; 3], 0.14 * ba);
    eq_indicator(ctx.cv, RectF::new(badge.x + 7.5 * s, badge.y - 0.5 * s, 13.0 * s, lh), on, true, t, s, ba);
    let clip = ctx.cv.clip_rect();
    ctx.cv.set_clip(clip.intersect(badge));
    text(ctx, label, RectF::new(badge.x + 25.5 * s, badge.y, lw + 4.0 * s, lh), Ink { font: Font::Label, c: on, a: ba * grow });
    ctx.cv.set_clip(clip);

    let title = if media.title.is_empty() { media.app.clone() } else { media.title.clone() };
    text(ctx, &title, RectF::new(tx, top + 20.0 * s, tw, 22.0 * s), Ink { font: Font::CardTitle, c: th.fg, a: ta });
    artist_line(
        ctx,
        &artist_album(media),
        source_name(cfg, media),
        RectF::new(tx, top + 42.0 * s, tw, 17.0 * s),
        Ink { font: Font::Subtitle, c: th.fg, a: ta * 0.72 },
    );

    // Tempo restante do cartão: a base da barrinha encosta na base da capa.
    let hold = ((t - 0.45) / (total - 0.85).max(0.5)).clamp(0.0, 1.0);
    let (bx0, bx1) = (tx0, right);
    let by = slot.bottom() - 3.0 * s;
    ctx.cv.fill_rrect(Edges { x0: bx0, y0: by, x1: bx1, y1: by + 3.0 * s }, 1.5 * s, if th.dark { 0.18 } else { 0.12 }, th.fg);
    let xe = bx0 + (bx1 - bx0) * (1.0 - hold);
    if xe > bx0 + 1.0 {
        ctx.cv.fill_rrect(Edges { x0: bx0, y0: by, x1: xe, y1: by + 3.0 * s }, 1.5 * s, 0.95, th.accent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Só as barras mudando: refazer só a área delas dá exatamente o mesmo
    /// quadro que redesenhar o card inteiro com os valores novos.
    #[test]
    fn barras_sozinhas_igual_ao_card_inteiro() {
        let cfg = Config { card_viz: true, ..Config::default() };
        let media = sample_media();
        let colors = Colors { palette: cfg.palette, accent: [0.3, 0.5, 0.9], accent_light: [0.6, 0.8, 1.0], light_taskbar: false, album: None };
        let mut tr = TextRenderer::new();
        let l = CLayout::build(1.0, &cfg, true);
        let (w, h) = (l.w.ceil() as usize, l.h.ceil() as usize);
        let th = card_theme(&cfg, &colors, &media);
        let draw = |tr: &mut TextRenderer, px: &mut Vec<u32>, viz: &[f32]| {
            let f = CardFrame {
                cfg: &cfg,
                colors: &colors,
                media: &media,
                theme: th,
                it: Interact::default(),
                pb: Playback::default(),
                s: 1.0,
                backdrop: None,
                hint: None,
                launchers: &[],
                viz: Some(viz),
                mixer: None,
            };
            let mut cv = Canvas::new(w, h, px);
            cv.clear();
            draw_card(&mut cv, tr, &l, &f);
        };
        let (a, b): (Vec<f32>, Vec<f32>) = ((0..32).map(|i| (i % 7) as f32 / 7.0).collect(), (0..32).map(|i| 1.0 - (i % 5) as f32 / 5.0).collect());
        let mut whole = vec![0u32; w * h];
        draw(&mut tr, &mut whole, &b);
        let mut quick = vec![0u32; w * h];
        draw(&mut tr, &mut quick, &a);
        assert!(card_bars_update(&mut Canvas::new(w, h, &mut quick), &b, &th, 1.0).is_some());
        assert!(quick == whole, "as barras sozinhas deram um quadro diferente do inteiro");
    }

    /// Mini barras do card com qualquer quantidade de barras do visualizador
    /// (8 a 11, 15, 16... davam pânico ao cortar a faixa).
    #[test]
    fn barras_do_card_com_qualquer_quantidade() {
        let th = Theme { fg: [1.0; 3], accent: [1.0, 0.4, 0.6], on_accent: [0.0; 3], dark: true, style: Style::default() };
        let mut px = vec![0u32; 60 * 30];
        for n in 1..=128 {
            let values: Vec<f32> = (0..n).map(|i| i as f32 / n as f32).collect();
            card_bars(&mut Canvas::new(60, 30, &mut px), RectF::new(5.0, 5.0, 40.0, 20.0), &values, &th, 1.0);
        }
        // E pelo card inteiro, com cada opção de barras das configurações.
        let cfg = Config { card_viz: true, ..Config::default() };
        let media = sample_media();
        let colors = Colors { palette: cfg.palette, accent: [0.3, 0.5, 0.9], accent_light: [0.6, 0.8, 1.0], light_taskbar: false, album: None };
        let mut tr = TextRenderer::new();
        let l = CLayout::build(1.0, &cfg, true);
        let (w, h) = (l.w.ceil() as usize, l.h.ceil() as usize);
        let mut px = vec![0u32; w * h];
        for n in [6usize, 8, 10, 12, 16, 24, 32] {
            let viz = vec![0.7; n];
            let f = CardFrame {
                cfg: &cfg,
                colors: &colors,
                media: &media,
                theme: card_theme(&cfg, &colors, &media),
                it: Interact::default(),
                pb: Playback::default(),
                s: 1.0,
                backdrop: None,
                hint: None,
                launchers: &[],
                viz: Some(&viz),
                mixer: None,
            };
            draw_card(&mut Canvas::new(w, h, &mut px), &mut tr, &l, &f);
        }
    }

    fn stray(px: &[u32], w: usize, h: usize) -> Vec<(usize, usize, u32)> {
        let mut out = Vec::new();
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let p = px[y * w + x];
                let a = p >> 24;
                let r = (p >> 16) & 0xff;
                if a > 200 && r > 230 {
                    let n = [px[y * w + x - 1], px[y * w + x + 1], px[(y - 1) * w + x], px[(y + 1) * w + x]];
                    if n.iter().all(|q| ((q >> 16) & 0xff) < 120) {
                        out.push((x, y, p));
                    }
                }
            }
        }
        out
    }

    #[test]
    fn card_has_no_stray_pixels() {
        let cfg = Config::default();
        let colors = crate::render::Colors { palette: cfg.palette, accent: [0.3, 0.5, 0.9], accent_light: [0.6, 0.8, 1.0], light_taskbar: false, album: None };
        let media = sample_media();
        let mut tr = TextRenderer::new();
        tr.set_scale(1.0);
        let l = CLayout::build(1.0, &cfg, true);
        let (w, h) = (l.w as usize, l.h as usize);
        let mut px = vec![0u32; w * h];
        {
            let mut cv = Canvas::new(w, h, &mut px);
            let f = CardFrame {
                cfg: &cfg,
                colors: &colors,
                media: &media,
                theme: card_theme(&cfg, &colors, &media),
                it: Interact::default(),
                pb: Playback { volume: 0.5, ..Default::default() },
                s: 1.0,
                backdrop: None,
                hint: None,
                launchers: &[],
                viz: None,
                mixer: None,
            };
            draw_card(&mut cv, &mut tr, &l, &f);
        }
        let mut s = stray(&px, w, h);
        println!("card {}x{} stray: {:?}", w, h, s);
        // Estados variados: estilos alternativos, música no fim, pausada.
        let ucfg = Config { card_style: crate::config::CardStyle::AlbumColor, card_layout: crate::config::CardLayout::Vertical, ..Config::default() };
        let mut m2 = media.clone();
        // Capa de alto contraste (ruído) para estressar desfoque e amostragem.
        let mut seed = 12345u32;
        let noise: Vec<u32> = (0..96 * 96)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                0xff00_0000 | (seed >> 8)
            })
            .collect();
        m2.art = Some(Arc::new(Image::new(96, 96, noise)));
        m2.pos = m2.dur;
        m2.playing = false;
        for pos in [0.0, m2.dur * 0.5, m2.dur] {
            let l = CLayout::build(1.0, &ucfg, true);
            let (w, h) = (l.w as usize, l.h as usize);
            let mut px = vec![0u32; w * h];
            {
                let mut cv = Canvas::new(w, h, &mut px);
                let f = CardFrame {
                    cfg: &ucfg,
                    colors: &colors,
                    media: &m2,
                    theme: card_theme(&ucfg, &colors, &m2),
                    it: Interact::default(),
                    pb: Playback { volume: 0.6, pos, ..Default::default() },
                    s: 1.0,
                    backdrop: None,
                    hint: None,
                    launchers: &[],
                    viz: None,
                    mixer: None,
                };
                draw_card(&mut cv, &mut tr, &l, &f);
            }
            let st = stray(&px, w, h);
            println!("alt cfg pos={pos}: seek={:?} vol={:?} stray={:?}", l.seek, l.vol, st);
            s.extend(st);
        }
        // máscaras de glifos isolados
        for g in [G_MUTE, G_VOL1, G_VOL2, G_VOL3, G_PREV, G_NEXT, G_SHUFFLE, G_REPEAT_ALL, G_PLAY, G_PAUSE] {
            for font in [Font::IconSmall, Font::Icon] {
                let m = tr.mask(g, font, 34, 32, Align::Center);
                if m.cov[0] > 0 || m.cov[m.w - 1] > 0 {
                    println!("glyph {:?} {:?} corner cov {} {}", g, font, m.cov[0], m.cov[m.w - 1]);
                }
            }
        }
        for t in ["2:53", "-0:00", "Midnight City", "M83"] {
            for font in [Font::Small, Font::Subtitle, Font::CardTitle] {
                let m = tr.mask(t, font, 60, 16, Align::Left);
                if m.cov[0] > 0 {
                    println!("text {t:?} {font:?} corner {}", m.cov[0]);
                }
            }
        }
        assert!(s.is_empty(), "pixels soltos: {:?}", s);
    }
}
