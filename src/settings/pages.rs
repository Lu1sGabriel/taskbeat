//! Desenho do menu, das abas e das linhas de opções.

use super::*;

impl Ui {
    /// Visual da janela: o do app (opção "Visual" e "Cantos") e a cor de destaque escolhida.
    pub(super) fn skin(&self) -> Skin {
        Skin { st: LookStyle::of(&self.cfg()), accent: self.accent, s: self.scale }
    }

    /// Resumo do visual (para as chaves dos caches).
    pub(super) fn skin_key(&self) -> u64 {
        let sk = self.skin();
        let art = self.preview_media().art.map(|a| a.id);
        ui::layer_key((sk.st, sk.accent.map(f32::to_bits), art, self.scale.to_bits()))
    }

    /// Cor de destaque da janela: a escolhida em "Cor de destaque" (com a
    /// cor da capa, muda com a música), legível no fundo escuro.
    pub(super) fn refresh_accent(&mut self) -> bool {
        let cfg = self.cfg();
        let colors = self.colors(cfg.palette);
        let media = self.preview_media();
        let c = render::readable(ui::chosen_accent(&cfg, &colors, &media, true), true);
        let changed = c != self.accent;
        self.accent = c;
        changed
    }

    /// Cor da barra de título (a do fundo, na ponta esquerda).
    pub(super) fn caption_color(&mut self) -> Rgb {
        self.refresh_accent();
        let row = self.skin().window_row(4, 1.0e6, None);
        let p = row[0];
        [((p >> 16) & 0xff) as f32 / 255.0, ((p >> 8) & 0xff) as f32 / 255.0, (p & 0xff) as f32 / 255.0]
    }

    /// Linha de pixels do fundo da janela (largura da janela).
    pub(super) fn bg_row(&mut self) -> Rc<[u32]> {
        let (w, _) = self.client();
        let w = w.max(1.0) as usize;
        let key = ui::layer_key((self.skin_key(), w));
        if let Some((k, row)) = &self.bg_row
            && *k == key
        {
            return row.clone();
        }
        let media = self.preview_media();
        let art = media.art.as_ref().map(|a| (render::readable(a.vibrant, true), a.avg));
        let row: Rc<[u32]> = self.skin().window_row(w, (NAV_W * self.scale).round(), art).into();
        self.bg_row = Some((key, row.clone()));
        row
    }

    pub(super) fn row_state(&self, ri: usize, cfg: &Config) -> RowState {
        let (key, kind) = self.row(ri).unwrap_or((Key::About, Kind::Info));
        let (v, enabled) = self.shown_value(cfg, ri, key, kind);
        let a = self.anims.get(ri).copied().unwrap_or_default();
        let q = |x: f32| (x.clamp(0.0, 1.0) * 96.0).round() as u8;
        let row_hot = matches!(self.hover, Some(Hit::Row(r) | Hit::Seg(r, _) | Hit::Off(r) | Hit::Pick(r, _) | Hit::App(r, _)) if r == ri);
        RowState {
            v,
            enabled,
            hot: row_hot,
            drag: self.drag == Some(ri),
            seg_hover: match self.hover {
                Some(Hit::Seg(r, k)) if r == ri && k != usize::MAX => k as i8,
                _ => -1,
            },
            hover: q(a.hover),
            toggle: q(a.toggle),
            seg: (a.seg * 96.0).round() as i16,
            extra: match kind {
                Kind::AppList => self.app_list_sig(ri, cfg),
                Kind::Color => self.picker_sig(ri, cfg, key),
                // Redesenha quando a extensão conecta ou desconecta.
                Kind::Button(_) if key == Key::BrowserExt => {
                    crate::webext::connected().join(",").bytes().fold(1u64, |h, b| h.wrapping_mul(31).wrapping_add(b as u64))
                }
                _ => 0,
            },
        }
    }

    pub(super) fn tip_alpha(&self) -> f32 {
        self.tip.as_ref().map(|t| ((t.since.elapsed().as_secs_f32() - TIP_DELAY) / 0.12).clamp(0.0, 1.0)).unwrap_or(0.0)
    }
}

// ---------------------------------------------------------------- desenho

/// Copia a linha de fundo `row` nas linhas de `area` (dentro do recorte).
pub(super) fn fill_rows(cv: &mut Canvas, area: RectF, row: &[u32]) {
    let a = area.intersect(cv.clip_rect());
    if a.is_empty() {
        return;
    }
    let (x0, x1) = (a.x.max(0.0) as usize, (a.right().max(0.0) as usize).min(row.len()).min(cv.w));
    if x1 <= x0 {
        return;
    }
    for y in a.y.max(0.0) as usize..(a.bottom().max(0.0) as usize).min(cv.h) {
        cv.row_mut(y)[x0..x1].copy_from_slice(&row[x0..x1]);
    }
}

/// Botões cuja ação é a principal da linha (desenhados cheios).
fn primary_button(key: Key) -> bool {
    use lyrics_page::LK;
    matches!(key, Key::OsdTest | Key::UpdateNow | Key::BrowserExt | Key::Lyrics(LK::Fullscreen))
}

impl Ui {
    fn fg(&self) -> Rgb {
        WHITE
    }

    fn on_accent(&self) -> Rgb {
        on_color(self.accent)
    }

    pub(super) fn label(&mut self, cv: &mut Canvas, t: &str, r: RectF, ink: Ink) {
        ui::text(&mut DrawCtx { cv, tr: &mut self.text, s: self.scale }, t, r, ink);
    }

    fn label_right(&mut self, cv: &mut Canvas, t: &str, right: f32, cy: f32, h: f32, ink: Ink) {
        ui::text_right(&mut DrawCtx { cv, tr: &mut self.text, s: self.scale }, t, right, cy - h / 2.0, h, ink);
    }

    pub(super) fn paint(&mut self, cv: &mut Canvas, w: f32, h: f32) {
        let s = self.scale;
        let dirty = cv.clip_rect();
        let l = self.layout();
        let bg = self.bg_row();
        let ox = (NAV_W * s).round();
        let lt = l.list_top;

        // ---- menu lateral (fixo)
        let nav_area = dirty.intersect(RectF::new(0.0, 0.0, ox, h));
        if !nav_area.is_empty() {
            cv.set_clip(nav_area);
            fill_rows(cv, nav_area, &bg);
            self.draw_nav(cv, &l, h);
        }

        // ---- fora da coluna (em volta do palco)
        let rest = dirty.intersect(RectF::new(l.col.right(), 0.0, (w - l.col.right()).max(0.0), h));
        if !rest.is_empty() {
            cv.set_clip(rest);
            fill_rows(cv, rest, &bg);
        }

        // ---- coluna de opções: camada pronta, copiada na posição da rolagem.
        let col = dirty.intersect(l.col);
        let (alpha, dy) = match self.page_anim_t() {
            Some(t) => {
                let e = ui::ease_enter(t);
                (e, ((1.0 - e) * 24.0 * s).round() as i32)
            }
            None => (1.0, 0),
        };
        if !col.is_empty() {
            self.ensure_content(w, h, &l);
            if self.page_anim_pending {
                // A página nova acabou de ficar pronta: a entrada começa agora.
                self.page_anim_pending = false;
                self.page_anim = Some(Instant::now());
            }
            let sc = self.scroll_px() as i32;
            if let Some(c) = &self.content {
                let top = col.intersect(RectF::new(ox, 0.0, l.col.w, lt));
                let list = col.intersect(RectF::new(ox, lt, l.col.w, h - lt));
                if alpha >= 0.999 {
                    cv.set_clip(top);
                    cv.copy_from(ox as i32, 0, &c.px, c.w, c.h, 0);
                    cv.set_clip(list);
                    cv.copy_from(ox as i32, 0, &c.px, c.w, c.h, sc);
                } else {
                    cv.set_clip(col);
                    fill_rows(cv, col, &bg);
                    cv.set_clip(top);
                    cv.composite(ox as i32, dy, &c.px, c.w, c.h, alpha);
                    cv.set_clip(list.intersect(RectF::new(ox, lt + dy as f32, l.col.w, h)));
                    cv.composite(ox as i32, dy - sc, &c.px, c.w, c.h, alpha);
                }
                // Abas por cima (mudam com o mouse; fora da camada).
                cv.set_clip(top);
                self.draw_tabs(cv, &l, alpha, dy as f32);
            }
            // Barra de rolagem fina (só quando há o que rolar), na beira da coluna.
            let max = (l.content_h - h).max(0.0);
            if max > 1.0 {
                cv.set_clip(col.intersect(RectF::new(ox, lt, l.col.w, h - lt)));
                let view = h - lt;
                let track_h = view - 16.0 * s;
                let bar_h = (track_h * view / (l.content_h - lt)).max(30.0 * s);
                let by = lt + 8.0 * s + (track_h - bar_h) * (self.scroll / max).clamp(0.0, 1.0);
                let sk = self.skin();
                cv.fill_round(RectF::new(l.col.right() - 7.0 * s, by, 3.0 * s, bar_h), sk.st.r(1.5, 3.0 * s, s), WHITE, 0.26 * alpha);
            }
        }

        // ---- prévia (palco fixo)
        if let Some(hr) = l.hero {
            let hd = dirty.intersect(hr);
            if !hd.is_empty() {
                let _ = self.ensure_hero(&l);
                if let Some(f) = &self.hero_frame {
                    cv.set_clip(hd);
                    cv.copy_from(hr.x as i32, hr.y as i32, &f.px, f.w, f.h, 0);
                }
                cv.set_clip(hd.intersect(l.inner.unwrap_or(hr)));
                self.draw_chips(cv, &l);
                self.draw_caption(cv, &l);
            }
        }

        cv.set_clip(dirty);
        self.draw_tip(cv, w, h);
    }

    /// Retângulos (janela) dos botões no canto da prévia: tocando / pausado /
    /// sem música onde o widget ou o card aparecem, e Windows escuro / claro.
    pub(super) fn chip_rects(&mut self, inner: RectF, preview: Preview) -> Vec<(Chip, RectF)> {
        let s = self.scale;
        let plays: &[u8] = match preview {
            Preview::Widget | Preview::Visualizer => &[0, 1, 2],
            Preview::Card | Preview::Overview => &[0, 1],
            _ => &[],
        };
        let (y, h) = ((inner.y + 10.0 * s).round(), (28.0 * s).round());
        let mut x = inner.right() - 12.0 * s;
        let mut out = Vec::new();
        let mut push = |chip: Chip, x: &mut f32, ui: &mut Ui| {
            let w = (ui.text.mask(tr(chip_label(chip)), Font::Caption, (300.0 * s) as i32, (20.0 * s) as i32, Align::Left).used_width() + 22.0 * s).round();
            *x -= w;
            out.push((chip, RectF::new(x.round(), y, w, h)));
        };
        for v in [true, false] {
            push(Chip::Light(v), &mut x, self);
        }
        x -= 10.0 * s;
        for &p in plays.iter().rev() {
            push(Chip::Play(p), &mut x, self);
        }
        out.reverse();
        out
    }

    /// Botões no canto da prévia (por cima do quadro dela, fora do cache).
    fn draw_chips(&mut self, cv: &mut Canvas, l: &Layout) {
        if l.chips.is_empty() {
            return;
        }
        let sk = self.skin();
        let cfg = self.cfg();
        let (play, light) = (self.play_state_for(l.preview), self.preview_light(&cfg));
        for light_group in [false, true] {
            let g = l.chips.iter().filter(|(c, _)| matches!(c, Chip::Light(_)) == light_group).fold(RectF::default(), |g, (_, r)| union(g, *r));
            if !g.is_empty() {
                sk.chip_group(cv, g, 1.0);
            }
        }
        for (k, (chip, r)) in l.chips.iter().enumerate() {
            let sel = match chip {
                Chip::Play(p) => *p == play,
                Chip::Light(v) => *v == light,
            };
            sk.chip(&mut DrawCtx { cv, tr: &mut self.text, s: self.scale }, *r, tr(chip_label(*chip)), sel, self.hover == Some(Hit::Chip(k)), 1.0);
        }
    }

    /// O que a opção sob o mouse faz (legenda sobre a prévia).
    fn caption_text(&self) -> Option<(&'static str, String)> {
        let ri = match self.hover? {
            Hit::Row(r) | Hit::Seg(r, _) | Hit::Pick(r, _) | Hit::App(r, _) => r,
            _ => return None,
        };
        let (p, i) = self.row_at(ri)?;
        let Row { title, desc, key, kind, .. } = &PAGES[p].items[i] else { return None };
        let d = match kind {
            Kind::Expander => adv_summary(p, i),
            Kind::Info => return None,
            _ if *key == Key::BrowserExt => browser_ext_status(),
            _ => tr(desc).to_string(),
        };
        (!d.is_empty()).then(|| (tr(title), d))
    }

    fn draw_caption(&mut self, cv: &mut Canvas, l: &Layout) {
        let (Some(r), Some((t, d))) = (l.caption, self.caption_text()) else { return };
        let sk = self.skin();
        sk.caption(&mut DrawCtx { cv, tr: &mut self.text, s: self.scale }, r, t, &d, 1.0);
    }

    /// Abas da página (fixas, acima da lista).
    fn draw_tabs(&mut self, cv: &mut Canvas, l: &Layout, alpha: f32, dy: f32) {
        if l.tabs.is_empty() || alpha < 0.5 {
            return;
        }
        let sk = self.skin();
        let cells: Vec<RectF> = l.tabs.iter().map(|r| r.offset(0.0, dy)).collect();
        let labels: Vec<&str> = l.tab_labels.iter().map(|t| tr(t)).collect();
        let hover = match self.hover {
            Some(Hit::Tab(k)) => Some(k),
            _ => None,
        };
        sk.tabs(&mut DrawCtx { cv, tr: &mut self.text, s: self.scale }, &cells, &labels, l.tab, hover);
    }

    fn draw_nav(&mut self, cv: &mut Canvas, l: &Layout, h: f32) {
        let s = self.scale;
        let sk = self.skin();
        if sk.look() == Look::Ilha {
            sk.frost_flat(cv, RectF::new(10.0 * s, 8.0 * s, NAV_W * s - 16.0 * s, h - 18.0 * s), sk.st.scale(14.0 * s).max(8.0 * s));
        }
        draw_logo(cv, RectF::new(22.0 * s, 20.0 * s, 34.0 * s, 34.0 * s));
        self.label(cv, "Taskbeat", RectF::new(66.0 * s, 17.0 * s, 170.0 * s, 24.0 * s), Ink { font: Font::Display, c: WHITE, a: 1.0 });
        let (sub, font) =
            if sk.look() == Look::Estudio { (tr("Configurações").to_uppercase(), Font::Label) } else { (tr("Configurações").to_string(), Font::Caption) };
        self.label(cv, &sub, RectF::new(67.0 * s, 37.0 * s, 170.0 * s, 18.0 * s), Ink { font, c: WHITE, a: 0.5 });
        let hot = matches!(self.hover, Some(Hit::Search | Hit::SearchClear));
        let q = self.search.clone();
        sk.search(&mut DrawCtx { cv, tr: &mut self.text, s }, l.search, &q, self.search_focus, hot);
        // Seleção: desliza até a página escolhida (some durante a busca).
        if self.search.trim().is_empty() {
            let p = self.nav_pos.clamp(0.0, (PAGES.len() - 1) as f32);
            let (i0, i1) = (p.floor() as usize, (p.ceil() as usize).min(PAGES.len() - 1));
            let sel = l.nav[i0].lerp(l.nav[i1], p - i0 as f32);
            let travel = 1.0 - ((p - p.round()).abs() * 2.0 - 1.0).abs();
            sk.nav_selection(cv, sel, travel);
        }
        for (name, y) in &l.nav_heads {
            let (t, font) = if sk.look() == Look::Ilha { (tr(name).to_string(), Font::CaptionStrong) } else { (tr(name).to_uppercase(), Font::Label) };
            self.label(cv, &t, RectF::new(24.0 * s, *y, NAV_W * s - 40.0 * s, 20.0 * s), Ink { font, c: WHITE, a: 0.45 });
        }
        let searching = !self.search.trim().is_empty();
        for (i, page) in PAGES.iter().enumerate() {
            let r = l.nav[i];
            let selected = i == self.page && !searching;
            let hot = self.hover == Some(Hit::Nav(i));
            sk.nav_item(&mut DrawCtx { cv, tr: &mut self.text, s }, r, NavItem { icon: page.icon, name: tr(page.name), color: nav_color(i) }, selected, hot);
        }
        let version = format!("v{} · {}", env!("CARGO_PKG_VERSION"), tr("feito em Rust"));
        self.label(cv, &version, RectF::new(26.0 * s, h - 34.0 * s, 200.0 * s, 18.0 * s), Ink { font: Font::Caption, c: WHITE, a: 0.38 });
    }

    fn content_key(&self, l: &Layout) -> ContentKey {
        ContentKey { layout: l.content_sig, skin: self.skin_key() }
    }

    /// Camada da coluna de opções (sem rolagem). Redesenha tudo só quando o
    /// layout ou o visual mudam; fora isso, só as linhas que mudaram.
    fn ensure_content(&mut self, _w: f32, h: f32, l: &Layout) {
        let key = self.content_key(l);
        let cfg = self.cfg();
        if self.anims.len() != l.rows.len() {
            self.reset_anims();
        }
        let states: Vec<RowState> = (0..l.rows.len()).map(|ri| self.row_state(ri, &cfg)).collect();
        let ox = l.col.x;
        let bg = self.bg_row();
        let t0 = Instant::now();
        if self.content.as_ref().is_some_and(|c| c.key == key) {
            let Some(mut c) = self.content.take() else { return };
            let mut n = 0;
            {
                let mut cv = Canvas::new(c.w, c.h, &mut c.px);
                let row_bg: Vec<u32> = bg[(ox as usize).min(bg.len())..((ox as usize) + c.w).min(bg.len())].to_vec();
                for (ri, st) in states.iter().enumerate() {
                    if self.rows_drawn.get(ri) == Some(st) || l.rows[ri].hidden {
                        continue;
                    }
                    n += 1;
                    let row = l.rows[ri].shifted(-ox, 0.0);
                    let clip = row.clip(self.scale);
                    cv.set_clip(clip);
                    fill_rows(&mut cv, clip, &row_bg);
                    self.draw_row(&mut cv, ri, &row, st);
                }
            }
            self.content = Some(c);
            self.rows_drawn = states;
            if n > 0 && perf_log() {
                crate::audio::log::info(&format!("PERF   rows {n} {:.2}ms", t0.elapsed().as_secs_f64() * 1e3));
            }
            return;
        }
        let cw = l.col.w.max(1.0) as usize;
        let ch = l.content_h.max(h).ceil().max(1.0) as usize;
        let mut px = self.content.take().map(|c| c.px).unwrap_or_default();
        px.clear();
        px.resize(cw * ch, 0);
        {
            let mut cv = Canvas::new(cw, ch, &mut px);
            let row_bg: Vec<u32> = bg[(ox as usize).min(bg.len())..((ox as usize) + cw).min(bg.len())].to_vec();
            fill_rows(&mut cv, RectF::new(0.0, 0.0, cw as f32, ch as f32), &row_bg);
            self.draw_content(&mut cv, l, ox, &states);
        }
        self.content = Some(Cached { key, w: cw, h: ch, px });
        self.rows_drawn = states;
        if perf_log() {
            crate::audio::log::info(&format!("PERF   content {:.2}ms", t0.elapsed().as_secs_f64() * 1e3));
        }
    }

    fn draw_content(&mut self, cv: &mut Canvas, l: &Layout, ox: f32, states: &[RowState]) {
        let s = self.scale;
        let sk = self.skin();
        let x0 = l.x0 - ox;
        let tw = l.x1 - l.x0;
        let (title, subtitle) = if self.search.trim().is_empty() {
            (tr(PAGES[self.page].name).to_string(), tr(PAGES[self.page].subtitle).to_string())
        } else {
            let n = l.rows.len();
            (
                format!("{} “{}”", tr("Resultados para"), self.search.trim()),
                if n == 0 { tr("Nada encontrado. Tente outra palavra").to_string() } else { format!("{n} · {}", tr("Esc volta")) },
            )
        };
        let tfont = if sk.look() == Look::Ilha { Font::Hero } else { Font::Heading };
        self.label(cv, &title, RectF::new(x0, l.title_y, tw, 40.0 * s), Ink { font: tfont, c: WHITE, a: 1.0 });
        self.label(cv, &subtitle, RectF::new(x0 + 1.0 * s, l.title_y + 38.0 * s, tw, 22.0 * s), Ink { font: Font::Body, c: WHITE, a: 0.55 });
        for (t, y) in &l.heads {
            let (txt, font, a) = if sk.look() == Look::Ilha { (t.clone(), Font::BodyStrong, 0.8) } else { (t.to_uppercase(), Font::Label, 0.5) };
            self.label(cv, &txt, RectF::new(x0 + 2.0 * s, *y, tw, 20.0 * s), Ink { font, c: WHITE, a });
        }
        for (ri, row) in l.rows.iter().enumerate() {
            if row.hidden {
                continue;
            }
            let row = row.shifted(-ox, 0.0);
            self.draw_row(cv, ri, &row, &states[ri]);
        }
    }

    pub(super) fn draw_row(&mut self, cv: &mut Canvas, ri: usize, r: &RowL, st: &RowState) {
        let s = self.scale;
        let sk = self.skin();
        let Row { title, desc, key, kind, .. } = &PAGES[r.page].items[r.item] else { return };
        let a = self.anims.get(ri).copied().unwrap_or_default();
        let en = if st.enabled { 1.0 } else { 0.42 };
        let hover = if st.hot && st.enabled { 1.0 } else { 0.0 };
        self.draw_group_part(cv, r, hover);

        let pad = sk.pad();
        let rh = sk.row_h();
        let tx = r.card.x + pad;
        let tw = match kind {
            Kind::Info | Kind::AppList => r.card.right() - tx - pad,
            Kind::Expander => 160.0 * s,
            _ => (r.ctl.x - tx - 16.0 * s).max(60.0 * s),
        };
        let two_lines = matches!(kind, Kind::Info | Kind::Link(_)) || *key == Key::BrowserExt;
        let tx = if let (Kind::Link(p), Row { icon, .. }) = (kind, &PAGES[r.page].items[r.item]) {
            // Atalho para outra página: o ícone dela num quadradinho.
            let chip = RectF::new(tx, r.card.cy() - 14.0 * s, 28.0 * s, 28.0 * s);
            if sk.look() == Look::Ilha {
                cv.fill_round(chip, sk.st.r(5.0, chip.h, s), nav_color(*p), 1.0);
            } else {
                cv.fill_round(chip, sk.st.r(5.0, chip.h, s), WHITE, 0.06);
            }
            ui::glyph(&mut DrawCtx { cv, tr: &mut self.text, s }, chip, icon, Ink { font: Font::IconSmall, c: WHITE, a: 0.9 });
            tx + 40.0 * s
        } else {
            tx
        };
        if two_lines {
            let sub = if *key == Key::BrowserExt { browser_ext_status() } else { tr(desc).to_string() };
            let font = if matches!(kind, Kind::Link(_)) { Font::BodyStrong } else { Font::Body };
            self.label(cv, tr(title), RectF::new(tx, r.card.y + 9.0 * s, tw, 22.0 * s), Ink { font, c: WHITE, a: 0.94 * en });
            self.label(cv, &sub, RectF::new(tx, r.card.y + 31.0 * s, tw, 20.0 * s), Ink { font: Font::Caption, c: WHITE, a: 0.55 * en });
        } else {
            let font = if matches!(kind, Kind::Expander) { Font::BodyStrong } else { Font::Body };
            self.label(
                cv,
                tr(title),
                RectF::new(tx, r.card.y, tw, rh),
                Ink { font, c: WHITE, a: (if matches!(kind, Kind::Expander) { 0.85 } else { 0.94 }) * en },
            );
        }
        if !st.enabled {
            let w = self.text.mask(tr(title), Font::Body, tw.max(1.0) as i32, rh as i32, Align::Left).used_width();
            ui::glyph(
                &mut DrawCtx { cv, tr: &mut self.text, s },
                RectF::new(tx + w + 6.0 * s, r.card.y, 20.0 * s, rh),
                "\u{E946}",
                Ink { font: Font::IconSmall, c: WHITE, a: 0.45 },
            );
        }

        let v = st.v;
        match kind {
            Kind::Toggle => sk.switch(cv, r.ctl, a.toggle, a.hover, en),
            Kind::Segmented(opts) => {
                let names: Vec<&str> = opts.iter().map(|o| tr(o)).collect();
                sk.segmented(
                    &mut DrawCtx { cv, tr: &mut self.text, s },
                    &Segments { track: r.ctl, cells: &r.segs, opts: &names },
                    v.max(0) as usize,
                    a.seg,
                    st.seg_hover,
                    en,
                );
            }
            Kind::Choice(names) => {
                let name = tr(names.get(v.max(0) as usize).copied().unwrap_or(""));
                sk.choice(&mut DrawCtx { cv, tr: &mut self.text, s }, r.ctl, name, a.hover, en);
            }
            Kind::Slider { min, max, .. } => {
                let label = value_label(*kind, *key, v);
                sk.slider(&mut DrawCtx { cv, tr: &mut self.text, s }, r.ctl, (v - min) as f32 / (max - min) as f32, &label, a.hover, en);
            }
            // Com a extensão conectada, não há o que instalar: só o texto.
            Kind::Button(_) if *key == Key::BrowserExt && ext_connected() => {}
            Kind::Button(t) => sk.button(&mut DrawCtx { cv, tr: &mut self.text, s }, r.ctl, tr(t), primary_button(*key), a.hover, en),
            Kind::Info => {}
            Kind::AppList => self.draw_app_list(cv, ri, r, en),
            Kind::Color => self.draw_picker(cv, ri, r, *key, en),
            Kind::Expander => {
                let lw = self.text.mask(tr(title), Font::BodyStrong, (300.0 * s) as i32, rh as i32, Align::Left).used_width();
                let sum = adv_summary(r.page, r.item);
                let sx = tx + lw + 12.0 * s;
                self.label(cv, &sum, RectF::new(sx, r.card.y, (r.ctl.x - sx - 8.0 * s).max(10.0), rh), Ink { font: Font::Caption, c: WHITE, a: 0.45 * en });
                sk.chevron(&mut DrawCtx { cv, tr: &mut self.text, s }, r.ctl, v != 0, en);
            }
            Kind::Link(_) => {
                ui::glyph(&mut DrawCtx { cv, tr: &mut self.text, s }, r.ctl, "\u{E76C}", Ink { font: Font::IconSmall, c: WHITE, a: (0.55 + 0.4 * hover) * en })
            }
        }
    }

    /// Parte do painel atrás da linha `r`: o painel inteiro recortado à
    /// linha, o realce de mouse em cima e o separador da linha de cima.
    fn draw_group_part(&mut self, cv: &mut Canvas, r: &RowL, hover: f32) {
        let s = self.scale;
        let sk = self.skin();
        let saved = cv.clip_rect();
        cv.set_clip(saved.intersect(r.clip(s)));
        sk.panel(cv, r.group);
        sk.row_hover(cv, r.group, r.card, hover);
        if !r.first {
            sk.divider(cv, r.card.x, r.card.right(), r.card.y.round());
        }
        cv.set_clip(saved);
    }

    /// Resumo do que o seletor de cor mostra (para só redesenhar quando muda).
    fn picker_sig(&self, ri: usize, cfg: &Config, key: Key) -> u64 {
        let hover = match self.hover {
            Some(Hit::Pick(r, k)) if r == ri => k as i32,
            _ => -1,
        };
        let edit = self.hex_edit.as_ref().filter(|(r, _)| *r == ri).map(|(_, t)| t.clone());
        ui::layer_key((get(cfg, key), hover, self.color_drag.filter(|(r, _)| *r == ri), edit))
    }

    /// Seletor de cor: amostra e código no cabeçalho; aberto, as cores prontas,
    /// o quadro de matiz (horizontal) e saturação (vertical), o brilho e o hex.
    fn draw_picker(&mut self, cv: &mut Canvas, ri: usize, r: &RowL, key: Key, en: f32) {
        let s = self.scale;
        let fg = self.fg();
        let cfg = self.cfg();
        let rgb = get(&cfg, key) as u32;
        let cur = rgb_f(rgb);
        // Cabeçalho: amostra arredondada e o código.
        let sw = r.ctl;
        cv.fill_round(sw, 8.0 * s, cur, en.max(0.5));
        cv.stroke_round(sw, 8.0 * s, s, fg, 0.25);
        self.label_right(cv, &hex_of(rgb), sw.x - 12.0 * s, sw.cy(), 22.0 * s, Ink { font: Font::Body, c: fg, a: 0.8 * en });
        if r.segs.len() <= PICK_HEX {
            return;
        }
        let hover = match self.hover {
            Some(Hit::Pick(h, k)) if h == ri => Some(k),
            _ => None,
        };
        // Cores prontas (anel na escolhida e sob o mouse).
        for (k, &c) in SWATCHES.iter().enumerate() {
            let b = r.segs[k];
            let chosen = c == rgb;
            if chosen || hover == Some(k) {
                cv.stroke_round(
                    b.inset(-3.0 * s),
                    b.w / 2.0 + 3.0 * s,
                    (if chosen { 2.0 } else { 1.0 }) * s,
                    if chosen { self.accent } else { fg },
                    if chosen { 1.0 } else { 0.4 },
                );
            }
            cv.fill_circle(b.cx(), b.cy(), b.w / 2.0, rgb_f(c), 1.0);
            cv.stroke_round(b, b.w / 2.0, s, fg, 0.18);
        }
        let (h, sat, v) = render::rgb_to_hsv(cur);
        // Matiz × saturação (no brilho máximo).
        let bx = r.segs[PICK_BOX];
        let (x0, y0) = (bx.x, bx.y);
        cv.fill_rrect_ca(bx.x, bx.y, bx.right(), bx.bottom(), 8.0 * s, |x, y| {
            let hh = ((x - x0) / bx.w).clamp(0.0, 1.0) * 360.0;
            let ss = 1.0 - ((y - y0) / bx.h).clamp(0.0, 1.0);
            (render::hsv(hh, ss, 1.0), 1.0)
        });
        cv.stroke_round(bx, 8.0 * s, s, fg, 0.18);
        let (mx, my) = (bx.x + h / 360.0 * bx.w, bx.y + (1.0 - sat) * bx.h);
        cv.fill_circle(mx, my, 8.0 * s, [0.0; 3], 0.35);
        cv.fill_circle(mx, my, 7.0 * s, [1.0; 3], 1.0);
        cv.fill_circle(mx, my, 5.0 * s, render::hsv(h, sat, 1.0), 1.0);
        // Brilho: do preto à cor no máximo.
        let br = r.segs[PICK_BRIGHT];
        let full = render::hsv(h, sat, 1.0);
        let track = RectF::new(br.x, br.cy() - 6.0 * s, br.w, 12.0 * s);
        let tx0 = track.x;
        cv.fill_rrect_ca(track.x, track.y, track.right(), track.bottom(), 6.0 * s, |x, _| (lerp3([0.0; 3], full, ((x - tx0) / track.w).clamp(0.0, 1.0)), 1.0));
        cv.stroke_round(track, 6.0 * s, s, fg, 0.18);
        let kx = track.x + v * track.w;
        cv.fill_circle(kx, track.cy(), 9.0 * s, [0.0; 3], 0.3);
        cv.fill_circle(kx, track.cy(), 8.0 * s, [1.0; 3], 1.0);
        cv.fill_circle(kx, track.cy(), 5.5 * s, cur, 1.0);
        // Código hex (clique para digitar).
        let hx = r.segs[PICK_HEX];
        let editing = self.hex_edit.as_ref().filter(|(r, _)| *r == ri).map(|(_, t)| t.clone());
        self.draw_box(cv, hx, if hover == Some(PICK_HEX) { 1.0 } else { 0.0 }, en);
        if editing.is_some() {
            cv.stroke_round(hx, 5.0 * s, 2.0 * s, self.accent, 1.0);
        }
        let shown = match &editing {
            Some(t) => format!("#{t}"),
            None => hex_of(rgb),
        };
        self.label(cv, &shown, RectF::new(hx.x + 12.0 * s, hx.y, hx.w - 20.0 * s, hx.h), Ink { font: Font::Body, c: fg, a: en });
        if editing.is_some() {
            let tw = self.text.mask(&shown, Font::Body, (hx.w - 20.0 * s) as i32, hx.h as i32, Align::Left).used_width();
            let cx = hx.x + 13.0 * s + tw;
            cv.fill_rrect(Edges { x0: cx, y0: hx.y + 8.0 * s, x1: cx + 1.5 * s, y1: hx.bottom() - 8.0 * s }, 0.5 * s, 1.0, fg);
        }
        self.label(
            cv,
            tr("Clique e digite o código (ex.: FF6B9A)"),
            RectF::new(hx.x, hx.bottom() + 4.0 * s, 300.0 * s, 18.0 * s),
            Ink { font: Font::Caption, c: fg, a: 0.5 * en },
        );
    }

    /// Todos os apps de música achados, na ordem escolhida, com "à mostra?".
    pub(super) fn app_list(&self, cfg: &Config) -> Vec<(crate::shared::Launcher, bool)> {
        let found = self.shared.launchers.lock().unwrap().clone();
        crate::launchers::arranged(&found, cfg)
    }

    /// Resumo do que a lista de apps mostra (para só redesenhar quando muda).
    fn app_list_sig(&self, ri: usize, cfg: &Config) -> u64 {
        let apps: Vec<(String, bool)> = self.app_list(cfg).into_iter().map(|(l, on)| (l.id, on)).collect();
        let hover = match self.hover {
            Some(Hit::App(r, k)) if r == ri => k as i32,
            _ => -1,
        };
        let drag = self.app_drag.as_ref().filter(|d| d.ri == ri && d.active).map(|d| (d.id.clone(), (d.y + self.scroll_px()).round() as i32));
        ui::layer_key((apps, hover, drag))
    }

    /// Lista dos apps nos atalhos: alça para arrastar, ícone, nome e interruptor.
    fn draw_app_list(&mut self, cv: &mut Canvas, ri: usize, r: &RowL, en: f32) {
        let s = self.scale;
        let fg = self.fg();
        let cfg = self.cfg();
        let apps = self.app_list(&cfg);
        if apps.is_empty() {
            if let Some(row) = r.segs.first() {
                self.label(
                    cv,
                    tr("Nenhum app de música encontrado"),
                    RectF::new(row.x + 12.0 * s, row.y, row.w, row.h),
                    Ink { font: Font::Caption, c: fg, a: 0.6 * en },
                );
            }
            return;
        }
        // Coordenadas da camada (sem rolagem) = janela + rolagem.
        let drag = self.app_drag.as_ref().filter(|d| d.ri == ri && d.active).map(|d| (d.id.clone(), d.y + self.scroll_px()));
        let hover = match self.hover {
            Some(Hit::App(h, k)) if h == ri => Some(k),
            _ => None,
        };
        for (k, (app, on)) in apps.iter().enumerate() {
            let Some(row) = r.segs.get(k).copied() else { break };
            if drag.as_ref().is_some_and(|(id, _)| *id == app.id) {
                // Lugar onde o app vai cair.
                cv.stroke_round(row, 7.0 * s, s, fg, 0.18);
                continue;
            }
            self.draw_app_row(cv, row, app, AppRow { on: *on, hot: hover == Some(k), lifted: false }, en);
        }
        if let Some((id, y)) = drag
            && let (Some((app, on)), Some(first), Some(last)) = (apps.iter().find(|(a, _)| a.id == id), r.segs.first(), r.segs.get(apps.len() - 1))
        {
            let ty = (y - first.h / 2.0).clamp(first.y, last.y);
            let row = RectF::new(first.x, ty, first.w, first.h);
            self.draw_app_row(cv, row, app, AppRow { on: *on, hot: true, lifted: true }, en);
        }
    }

    fn draw_app_row(&mut self, cv: &mut Canvas, row: RectF, app: &crate::shared::Launcher, st: AppRow, en: f32) {
        let AppRow { on, hot, lifted } = st;
        let s = self.scale;
        let sk = self.skin();
        let rad = sk.st.r(5.0, row.h, s);
        if lifted {
            cv.drop_shadow(row, rad, 12.0 * s, 4.0 * s, 0.5);
            cv.fill_round(row, rad, [0.20, 0.20, 0.22], 1.0);
            cv.stroke_round(row, rad, s, self.accent, 0.6);
        } else {
            cv.fill_round(row, rad, WHITE, (if hot { 0.065 } else { 0.03 }) * en);
        }
        // Alça (seis pontinhos) para arrastar.
        for (dx, dy) in [(0.0, -5.0), (0.0, 0.0), (0.0, 5.0), (5.0, -5.0), (5.0, 0.0), (5.0, 5.0)] {
            cv.fill_circle(row.x + 13.0 * s + dx * s, row.cy() + dy * s, 1.4 * s, WHITE, (if hot || lifted { 0.7 } else { 0.4 }) * en);
        }
        let k = 22.0 * s;
        let ir = RectF::new((row.x + 34.0 * s).round(), (row.cy() - k / 2.0).round(), k.round(), k.round());
        match &app.icon {
            Some(img) => cv.draw_image(ir, img, sk.st.r(4.0, k, s), if on { en } else { 0.5 * en }),
            None => {
                cv.fill_round(ir, sk.st.round_btn(k), self.accent, 0.9 * en);
                let first: String = app.name.chars().take(1).collect();
                let oa = self.on_accent();
                ui::text_center(&mut DrawCtx { cv, tr: &mut self.text, s }, &first, ir, Ink { font: Font::Caption, c: oa, a: en });
            }
        }
        let (tw, th) = sk.toggle_size();
        let sw = RectF::new(row.right() - 12.0 * s - tw, row.cy() - th / 2.0, tw, th);
        self.label(
            cv,
            &app.name,
            RectF::new(ir.right() + 12.0 * s, row.y, sw.x - ir.right() - 40.0 * s, row.h),
            Ink { font: Font::Body, c: WHITE, a: if on { en } else { 0.55 * en } },
        );
        sk.switch(cv, sw, if on { 1.0 } else { 0.0 }, if hot { 1.0 } else { 0.0 }, en);
    }

    /// Caixa de texto (código hex do seletor de cor).
    fn draw_box(&mut self, cv: &mut Canvas, r: RectF, hot: f32, en: f32) {
        let s = self.scale;
        let sk = self.skin();
        let rad = sk.st.r(6.0, r.h, s);
        cv.fill_round(r, rad, WHITE, (0.07 + 0.04 * hot) * en.max(0.6));
        cv.stroke_round(r, rad, s, WHITE, 0.09);
    }

    /// Dica (tooltip) sobre uma opção desativada: explica o que ligar antes.
    fn draw_tip(&mut self, cv: &mut Canvas, w: f32, h: f32) {
        let a = self.tip_alpha();
        let (ri, x, y) = match &self.tip {
            Some(t) if a > 0.0 => (t.ri, t.x, t.y),
            _ => return,
        };
        let cfg = self.cfg();
        let Some((key, _)) = self.row(ri) else { return };
        let Some(why) = requirement(&cfg, key) else { return };
        let s = self.scale;
        let msg = tr(why);
        let th = 32.0 * s;
        let tw = self.text.mask(msg, Font::Caption, (720.0 * s) as i32, th as i32, Align::Left).used_width();
        let bw = (tw + 44.0 * s).round();
        let mut r = RectF::new((x + 2.0 * s).round(), (y + 24.0 * s).round(), bw, th);
        if r.right() > w - 8.0 * s {
            r.x = (w - 8.0 * s - bw).round();
        }
        if r.bottom() > h - 8.0 * s {
            r.y = (y - 14.0 * s - th).round();
        }
        let r = r.offset(0.0, ((1.0 - ui::ease_enter(a)) * 4.0 * s).round());
        let sk = self.skin();
        sk.tip(&mut DrawCtx { cv, tr: &mut self.text, s }, r, msg, a);
    }
}

/// Menor retângulo com `a` e `b` (um vazio não conta).
pub(super) fn union(a: RectF, b: RectF) -> RectF {
    if a.is_empty() {
        return b;
    }
    if b.is_empty() {
        return a;
    }
    let (x0, y0) = (a.x.min(b.x), a.y.min(b.y));
    RectF::new(x0, y0, a.right().max(b.right()) - x0, a.bottom().max(b.bottom()) - y0)
}

/// Partes do seletor de cor: 0..12 = cores prontas; depois o quadro, o brilho e o hex.
pub(super) const PICK_BOX: usize = SWATCHES.len();
pub(super) const PICK_BRIGHT: usize = PICK_BOX + 1;
pub(super) const PICK_HEX: usize = PICK_BOX + 2;

/// 0xRRGGBB em 0..1.
pub(super) fn rgb_f(v: u32) -> Rgb {
    [((v >> 16) & 0xff) as f32 / 255.0, ((v >> 8) & 0xff) as f32 / 255.0, (v & 0xff) as f32 / 255.0]
}

/// Logo do app: "squircle" em gradiente (roxo → rosa → laranja) com barras brancas.
pub fn draw_logo(cv: &mut Canvas, r: RectF) {
    let (x0, y0, w) = (r.x, r.y, r.w);
    cv.fill_rrect_ca(r.x, r.y, r.right(), r.bottom(), w * 0.26, |x, y| {
        let t = (((x - x0) + (y - y0)) / (2.0 * w)).clamp(0.0, 1.0);
        let c = if t < 0.5 { lerp3([0.42, 0.25, 0.95], [0.93, 0.27, 0.62], t * 2.0) } else { lerp3([0.93, 0.27, 0.62], [1.0, 0.62, 0.28], (t - 0.5) * 2.0) };
        (c, 1.0)
    });
    let bw = w * 0.11;
    let gap = w * 0.06;
    let heights = [0.34f32, 0.58, 0.42, 0.24];
    let total = 4.0 * bw + 3.0 * gap;
    let bx = r.cx() - total / 2.0;
    let base = r.y + w * 0.70;
    for (i, hgt) in heights.iter().enumerate() {
        let x = bx + i as f32 * (bw + gap);
        cv.fill_rrect(Edges { x0: x, y0: base - w * hgt, x1: x + bw, y1: base }, bw / 2.0, 1.0, [1.0; 3]);
    }
    // "barra de tarefas" sob as barras
    cv.fill_rrect(Edges { x0: r.x + w * 0.2, y0: r.y + w * 0.77, x1: r.right() - w * 0.2, y1: r.y + w * 0.83 }, w * 0.03, 0.9, [1.0; 3]);
}
