//! Onde fica cada coisa e o que está sob o mouse.

use super::*;

/// Largura (px lógicos, sem o menu) a partir da qual a prévia vai para o lado.
const WIDE: f32 = 1000.0;

impl RowL {
    pub(super) fn shifted(&self, dx: f32, dy: f32) -> RowL {
        RowL {
            card: self.card.offset(dx, dy),
            ctl: self.ctl.offset(dx, dy),
            segs: self.segs.iter().map(|r| r.offset(dx, dy)).collect(),
            group: self.group.offset(dx, dy),
            ..self.clone()
        }
    }

    /// Área que a linha redesenha sozinha: a dela, com a borda e a sombra do
    /// painel nas pontas (sem apagar o separador da linha de baixo).
    pub(super) fn clip(&self, s: f32) -> RectF {
        let top = if self.first { 3.0 * s } else { 0.0 };
        let bottom = if self.last { 3.0 * s } else { 0.0 };
        RectF::new(self.card.x - 3.0 * s, self.card.y - top, self.card.w + 6.0 * s, self.card.h + top + bottom)
    }
}

impl Ui {
    pub(super) fn client(&self) -> (f32, f32) {
        if let Some(sz) = self.fixed_size {
            return sz;
        }
        let mut rc = RECT::default();
        // SAFETY: escreve só em `rc`, local e já zerado; uma janela inválida (a nula dos
        // testes) é erro da chamada.
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        (rc.right as f32, rc.bottom as f32)
    }

    /// Altura natural (px) da prévia `preview` na escala `s`.
    pub(super) fn hero_height_at(&self, preview: Preview, cfg: &Config, s: f32) -> f32 {
        match preview {
            Preview::Widget | Preview::Visualizer => 150.0 * s,
            Preview::Card => self.preview_card(s, cfg).h + 18.0 * s,
            Preview::UpNext => ui::upnext_size(s).1 + 24.0 * s,
            // Aviso com a "telinha" de onde ele aparece ao lado.
            Preview::LockKeys => (ui::osd_size(s, cfg).1 + 40.0 * s).max(166.0 * s),
            // Card aberto em cima da barra com o widget, como na tela.
            Preview::Overview => self.preview_card(s, cfg).h - ui::SHADOW_MARGIN * s + 72.0 * s,
            Preview::Lyrics => lyrics_page::preview_height(cfg, s),
            Preview::None => 0.0,
        }
    }

    /// Largura natural (px) da prévia na escala `s`.
    fn hero_width_at(&self, preview: Preview, cfg: &Config, s: f32) -> f32 {
        let media = self.preview_media();
        let widget = || ui::WLayout::build_for(s, 40.0 * s, cfg, true, cfg.show_visualizer, self.bar_launchers(cfg), ui::bar_toggles(cfg, &media)).width;
        match preview {
            Preview::Widget | Preview::Visualizer => widget() + 220.0 * s,
            Preview::Card => self.preview_card(s, cfg).w + 24.0 * s,
            Preview::UpNext => ui::upnext_size(s).0 + 24.0 * s,
            Preview::LockKeys => ui::osd_size(s, cfg).0 + 300.0 * s,
            Preview::Overview => (self.preview_card(s, cfg).w + 40.0 * s).max(widget() + 200.0 * s),
            Preview::Lyrics => lyrics_page::preview_rect(RectF::new(0.0, 0.0, 4000.0 * s, 4000.0 * s), cfg, s).w + 260.0 * s,
            Preview::None => 0.0,
        }
    }

    /// Escala da prévia no palco: a que faz o componente caber (até 1,8× a
    /// da janela), em passos de 5% (o cache não muda a cada pixel).
    fn stage_scale(&self, preview: Preview, cfg: &Config, inner: RectF) -> f32 {
        let s = self.scale;
        let (nw, nh) = (self.hero_width_at(preview, cfg, s).max(1.0), self.hero_height_at(preview, cfg, s).max(1.0));
        let k = (inner.w * 0.92 / nw).min((inner.h - 56.0 * s) * 0.92 / nh).clamp(0.55, 1.8);
        s * (k * 20.0).floor() / 20.0
    }

    /// Rolagem em pixels inteiros (a camada de conteúdo é copiada sem reamostrar).
    pub(super) fn scroll_px(&self) -> f32 {
        self.scroll.round()
    }

    fn adv_key(&self) -> u64 {
        let mut v: Vec<(usize, usize)> = self.adv_open.iter().copied().collect();
        v.sort_unstable();
        ui::layer_key(v)
    }

    fn layout_key(&self) -> LayoutKey {
        let (w, h) = self.client();
        LayoutKey {
            pick: self.pick,
            page: self.page,
            tab: self.tabs[self.page],
            search: self.search.clone(),
            adv: self.adv_key(),
            w: w as i32,
            h: h as i32,
            scale: self.scale.to_bits(),
            lang: lang_code(),
            cfg: self.cfg_version(),
            skin: self.skin_key(),
        }
    }

    /// O que a coluna mostra (em cache como o layout).
    pub(super) fn view(&mut self) -> Rc<View> {
        let key = self.layout_key();
        if let Some((k, v)) = &self.view
            && *k == key
        {
            return v.clone();
        }
        let v = Rc::new(self.build_view());
        self.view = Some((key, v.clone()));
        v
    }

    #[allow(clippy::needless_range_loop)]
    fn build_view(&self) -> View {
        let mut v = View { page: self.page, ..Default::default() };
        let push_row = |v: &mut View, p: usize, i: usize| {
            v.entries.push(Entry::Row(p, i));
            v.rows.push((p, i));
        };
        if !self.search.trim().is_empty() {
            let hits = search_hits(&self.search);
            let mut last: Option<(usize, &str)> = None;
            for (p, sec, i) in hits {
                if last != Some((p, sec)) {
                    let head = if sec.is_empty() { tr(PAGES[p].name).to_string() } else { format!("{} › {}", tr(PAGES[p].name), tr(sec)) };
                    v.entries.push(Entry::Head(head));
                    if last.is_none() {
                        v.page = p;
                        v.preview = section_preview(p, sec);
                    }
                    last = Some((p, sec));
                }
                push_row(&mut v, p, i);
            }
            if last.is_none() {
                v.preview = Preview::None;
            } else if let Some(p) = self.pick {
                v.preview = p;
            }
            return v;
        }
        let p = self.page;
        let secs = sections(&PAGES[p]);
        if uses_tabs(p) {
            let t = self.tabs[p].min(secs.len() - 1);
            v.tabs = secs.iter().map(|s| s.0).collect();
            v.tab = t;
            let (name, a, b) = secs[t];
            v.preview = section_preview(p, name);
            for i in a..b {
                if matches!(PAGES[p].items[i], Row { .. }) {
                    push_row(&mut v, p, i);
                }
            }
        } else {
            v.preview = if p == HOME { self.pick.unwrap_or(PAGES[p].preview) } else { PAGES[p].preview };
            for (name, a, b) in secs {
                if !name.is_empty() && p == HOME {
                    v.entries.push(Entry::Head(tr(name).to_string()));
                }
                for i in a..b {
                    if matches!(PAGES[p].items[i], Row { .. }) {
                        push_row(&mut v, p, i);
                    }
                }
            }
        }
        v
    }

    /// Layout da página atual (em cache até mudar tamanho, página, aba, busca,
    /// idioma, visual ou opções).
    pub(super) fn layout(&mut self) -> Rc<Layout> {
        let key = self.layout_key();
        if let Some((k, l)) = &self.layout
            && *k == key
        {
            return l.clone();
        }
        let (w, h) = self.client();
        let mut built = self.build_layout(w, h);
        built.content_sig = ui::layer_key(LayoutKey { pick: None, ..key.clone() });
        let l = Rc::new(built);
        self.layout = Some((key, l.clone()));
        self.layout_gen += 1;
        l
    }

    pub(super) fn build_layout(&mut self, w: f32, h: f32) -> Layout {
        let s = self.scale;
        let cfg = self.cfg();
        let sk = self.skin();
        let view = self.view();
        // Menu: logo, busca e as páginas (os grupos ganham um título acima).
        let mut nav = Vec::new();
        let mut nav_heads = Vec::new();
        let search = RectF::new(16.0 * s, 74.0 * s, NAV_W * s - 32.0 * s, 34.0 * s);
        let mut ny = search.bottom() + 16.0 * s;
        for p in PAGES {
            if let Some(hd) = p.header {
                ny += 10.0 * s;
                nav_heads.push((hd, ny));
                ny += 24.0 * s;
            }
            nav.push(RectF::new(10.0 * s, ny, NAV_W * s - 20.0 * s, 40.0 * s));
            ny += 44.0 * s;
        }
        let ox = (NAV_W * s).round();
        let x0 = (ox + 28.0 * s).round();
        let wide = w - ox >= WIDE * s;
        let has_preview = view.preview != Preview::None;
        // Opções numa coluna; a prévia num palco ao lado (janela larga) ou em cima.
        let (x1, stage) = if wide {
            let cw = ((w - x0 - 24.0 * s) * 0.47).clamp(460.0 * s, 880.0 * s).round();
            let st = RectF::new(x0 + cw + 28.0 * s, 16.0 * s, w - (x0 + cw + 28.0 * s) - 20.0 * s, h - 34.0 * s);
            (x0 + cw, has_preview.then_some(st))
        } else {
            let x1 = (w - 28.0 * s).round();
            let natural = self.hero_height_at(view.preview, &cfg, s) + 60.0 * s;
            let sh = natural.clamp(190.0 * s, (h * 0.42).max(190.0 * s));
            (x1, has_preview.then_some(RectF::new(x0, 16.0 * s, x1 - x0, sh.round())))
        };
        let stage = stage.map(|r| RectF::new(r.x.round(), r.y.round(), r.w.round(), r.h.round()));
        let inner = stage.map(|r| match sk.look() {
            Look::Ilha => r.inset(8.0 * s),
            _ => r,
        });
        // Área guardada da prévia: o palco com a sombra da moldura, sem
        // cobrir a coluna (ao lado) nem o título (embaixo, na janela estreita).
        let title_top = if wide { h } else { stage.map_or(h, |r| r.bottom() + 22.0 * s) };
        let col_end = if wide { (x1 + 18.0 * s).round() } else { ox };
        let hero = stage.map(|r| {
            let m = 34.0 * s;
            let x = (r.x - m).max(col_end).round();
            let y = (r.y - m).max(0.0).round();
            let bottom = (r.bottom() + m).min(h).min(title_top - 2.0 * s).round();
            RectF::new(x, y, (r.right() + m).min(w).round() - x, bottom - y)
        });
        let pscale = inner.map(|i| self.stage_scale(view.preview, &cfg, i)).unwrap_or(s);
        let chips = inner.map(|i| self.chip_rects(i, view.preview)).unwrap_or_default();
        let caption = inner.map(|i| RectF::new(i.x + 14.0 * s, i.y + 44.0 * s, (i.w - 28.0 * s).min(640.0 * s), 58.0 * s));
        let col_r = (x1 + 18.0 * s).round();
        let col = RectF::new(ox, 0.0, col_r - ox, h);

        // Título, subtítulo e abas ficam fixos; só a lista rola.
        let title_y = if wide || stage.is_none() { 26.0 * s } else { title_top };
        let mut y = title_y + 72.0 * s;
        let mut tabs = Vec::new();
        if !view.tabs.is_empty() {
            let th = if sk.look() == Look::Estudio { 28.0 * s } else { 34.0 * s };
            let mut tx = x0;
            let ty = (y + if sk.look() == Look::Ilha { 3.0 * s } else { 0.0 }).round();
            for t in &view.tabs {
                let font = Font::BodyStrong;
                let tw = self.text.mask(tr(t), font, (400.0 * s) as i32, (24.0 * s) as i32, Align::Left).used_width();
                let cw = (tw + if sk.look() == Look::Estudio { 24.0 } else { 32.0 } * s).round();
                tabs.push(RectF::new(tx, ty, cw, th));
                tx += cw
                    + if sk.look() == Look::Palco {
                        8.0 * s
                    } else if sk.look() == Look::Estudio {
                        6.0 * s
                    } else {
                        0.0
                    };
            }
            // Abas que não cabem: diminui o respiro entre elas.
            let over = tx - x1;
            if over > 0.0 && tabs.len() > 1 {
                let k = (x1 - x0) / (tx - x0);
                for t in tabs.iter_mut() {
                    *t = RectF::new((x0 + (t.x - x0) * k).round(), t.y, (t.w * k).round(), t.h);
                }
            }
            y += th + if sk.look() == Look::Estudio { 22.0 * s } else { 18.0 * s };
        }
        let list_top = y.round();

        // Linhas: em painéis (grupo, "Ajuste fino"), com títulos de grupo no Início e na busca.
        let pad = sk.pad();
        let rh = sk.row_h();
        let mut rows: Vec<RowL> = Vec::new();
        let mut heads = Vec::new();
        let mut group: Vec<usize> = Vec::new();
        fn close(rows: &mut [RowL], group: &mut Vec<usize>) {
            let vis: Vec<usize> = group.iter().copied().filter(|&k| !rows[k].hidden).collect();
            let (Some(&a), Some(&b)) = (vis.first(), vis.last()) else {
                group.clear();
                return;
            };
            let g = RectF::new(rows[a].card.x, rows[a].card.y, rows[a].card.w, rows[b].card.bottom() - rows[a].card.y);
            for &k in group.iter() {
                rows[k].group = g;
                rows[k].first = k == a;
                rows[k].last = k == b;
            }
            group.clear();
        }
        let mut in_adv: Option<(usize, usize)> = None;
        let mut last_page_sec: Option<(usize, usize)> = None;
        let gap = 14.0 * s;
        y += 2.0 * s;
        for e in &view.entries {
            match e {
                Entry::Head(t) => {
                    close(&mut rows, &mut group);
                    in_adv = None;
                    if !heads.is_empty() || !rows.is_empty() {
                        y += 14.0 * s;
                    }
                    heads.push((t.clone(), y));
                    y += 26.0 * s;
                }
                Entry::Row(p, i) => {
                    let Row { kind, key, .. } = &PAGES[*p].items[*i] else { continue };
                    // Seção da linha (o "Ajuste fino" vale até o fim do grupo).
                    let sec = sections(&PAGES[*p]).iter().position(|(_, a, b)| *i >= *a && *i < *b).unwrap_or(0);
                    if last_page_sec != Some((*p, sec)) {
                        in_adv = None;
                        last_page_sec = Some((*p, sec));
                    }
                    let searching = !self.search.trim().is_empty();
                    if matches!(kind, Kind::Expander) {
                        // "Ajuste fino": um painel próprio, com as linhas raras embaixo.
                        close(&mut rows, &mut group);
                        in_adv = Some((*p, *i));
                        y += gap;
                    }
                    let hidden = !searching && !matches!(kind, Kind::Expander) && in_adv.is_some_and(|k| !self.adv_open.contains(&k));
                    if hidden {
                        let card = RectF::new(x0, y.round(), x1 - x0, 0.0);
                        group.push(rows.len());
                        rows.push(RowL {
                            item: *i,
                            page: *p,
                            card,
                            ctl: RectF::default(),
                            segs: Vec::new(),
                            group: card,
                            first: false,
                            last: false,
                            hidden: true,
                        });
                        continue;
                    }
                    let apps = if matches!(kind, Kind::AppList) { self.shared.launchers.lock().unwrap().len().max(1) } else { 0 };
                    // O seletor de cor só abre quando a opção vale ("Personalizada").
                    let picker = matches!(kind, Kind::Color) && requirement(&cfg, *key).is_none();
                    let two_lines = matches!(kind, Kind::Info | Kind::Link(_)) || *key == Key::BrowserExt;
                    let card_h = if apps > 0 {
                        rh + apps as f32 * 44.0 * s + 10.0 * s
                    } else if picker {
                        PICKER_H * s
                    } else if two_lines {
                        rh + 14.0 * s
                    } else {
                        rh
                    };
                    let card = RectF::new(x0, y.round(), x1 - x0, card_h.round());
                    let right = card.right() - pad;
                    // Controles centrados na faixa de cima (a de uma linha comum).
                    let cy = card.y + if two_lines { card.h / 2.0 } else { rh / 2.0 };
                    let ch = sk.ctl_h();
                    let mut segs = Vec::new();
                    let ctl = match kind {
                        Kind::Toggle => {
                            let (tw, th) = sk.toggle_size();
                            RectF::new(right - tw, cy - th / 2.0, tw, th)
                        }
                        Kind::Choice(opts) => {
                            let widest = opts
                                .iter()
                                .map(|o| self.text.mask(tr(o), Font::Body, (400.0 * s) as i32, (20.0 * s) as i32, Align::Left).used_width())
                                .fold(0.0f32, f32::max);
                            let cw = (widest + 60.0 * s).clamp(200.0 * s, 320.0 * s).round();
                            RectF::new(right - cw, (cy - ch / 2.0).round(), cw, ch)
                        }
                        Kind::Slider { .. } => RectF::new(right - 220.0 * s, cy - 12.0 * s, 220.0 * s, 24.0 * s),
                        Kind::Button(t) => {
                            let tw = self.text.mask(tr(t), Font::BodyStrong, (400.0 * s) as i32, (20.0 * s) as i32, Align::Left).used_width();
                            let bw = (tw + 40.0 * s).round();
                            RectF::new(right - bw, (cy - ch / 2.0).round(), bw, ch)
                        }
                        Kind::Expander | Kind::Link(_) => RectF::new(right - 28.0 * s, cy - 14.0 * s, 28.0 * s, 28.0 * s),
                        Kind::Segmented(opts) => {
                            let inset = if sk.look() == Look::Estudio { 0.0 } else { 3.0 * s };
                            let widths: Vec<f32> = opts
                                .iter()
                                .map(|o| {
                                    (self.text.mask(tr(o), Font::BodyStrong, (300.0 * s) as i32, (20.0 * s) as i32, Align::Left).used_width() + 30.0 * s)
                                        .max(64.0 * s)
                                        .round()
                                })
                                .collect();
                            let total: f32 = widths.iter().sum::<f32>() + 2.0 * inset;
                            let r = RectF::new((right - total).round(), (cy - ch / 2.0).round(), total.round(), ch.round());
                            let mut x = r.x + inset;
                            for wd in widths {
                                segs.push(RectF::new(x, r.y + inset, wd, r.h - 2.0 * inset));
                                x += wd;
                            }
                            r
                        }
                        Kind::Info => RectF::default(),
                        Kind::AppList => {
                            for k in 0..apps {
                                segs.push(RectF::new(card.x + pad, card.y + rh + k as f32 * 44.0 * s, card.w - 2.0 * pad, 40.0 * s));
                            }
                            RectF::default()
                        }
                        Kind::Color => {
                            if picker {
                                segs = picker_parts(card, s, pad);
                            }
                            // Amostra da cor atual (à direita do nome).
                            RectF::new(right - 30.0 * s, cy - 15.0 * s, 30.0 * s, 30.0 * s)
                        }
                    };
                    group.push(rows.len());
                    rows.push(RowL { item: *i, page: *p, card, ctl, segs, group: card, first: true, last: true, hidden: false });
                    y += card.h;
                }
            }
        }
        close(&mut rows, &mut group);
        let content_h = y + 40.0 * s;
        Layout {
            nav,
            nav_heads,
            search,
            chips,
            col,
            x0,
            x1,
            title_y,
            tabs,
            tab_labels: view.tabs.clone(),
            tab: view.tab,
            stage,
            inner,
            hero,
            caption,
            list_top,
            heads,
            rows,
            content_h,
            preview: view.preview,
            pscale,
            content_sig: 0,
        }
    }

    pub(super) fn max_scroll(&mut self) -> f32 {
        let (_, h) = self.client();
        (self.layout().content_h - h).max(0.0)
    }

    pub(super) fn hit(&mut self, x: f32, y: f32) -> Option<Hit> {
        let l = self.layout();
        let s = self.scale;
        if l.search.contains(x, y) {
            if !self.search.is_empty() && x > l.search.right() - 32.0 * s {
                return Some(Hit::SearchClear);
            }
            return Some(Hit::Search);
        }
        if let Some(i) = l.nav.iter().position(|r| r.contains(x, y)) {
            return Some(Hit::Nav(i));
        }
        if let Some(k) = l.chips.iter().position(|(_, r)| r.contains(x, y)) {
            return Some(Hit::Chip(k));
        }
        if let Some(k) = l.tabs.iter().position(|r| r.contains(x, y)) {
            return Some(Hit::Tab(k));
        }
        // A lista rola por baixo do título fixo: o que está escondido não recebe clique.
        if !l.col.contains(x, y) || y < l.list_top {
            return None;
        }
        let y = y + self.scroll_px();
        let cfg = self.cfg();
        for (ri, r) in l.rows.iter().enumerate() {
            let Some((key, kind)) = self.row(ri) else { continue };
            if r.hidden {
                continue;
            }
            if requirement(&cfg, key).is_some() {
                if r.card.contains(x, y) {
                    return Some(Hit::Off(ri));
                }
                continue;
            }
            match kind {
                Kind::Segmented(_) => {
                    if let Some(k) = r.segs.iter().position(|sr| sr.contains(x, y)) {
                        return Some(Hit::Seg(ri, k));
                    }
                    if r.card.contains(x, y) {
                        return Some(Hit::Row(ri));
                    }
                }
                Kind::Toggle | Kind::Expander | Kind::Link(_) => {
                    if r.card.contains(x, y) {
                        return Some(Hit::Row(ri));
                    }
                }
                Kind::Choice(_) | Kind::Slider { .. } | Kind::Button(_) => {
                    if r.ctl.contains(x, y) && !(key == Key::BrowserExt && ext_connected()) {
                        return Some(Hit::Row(ri));
                    }
                    if r.card.contains(x, y) && !matches!(kind, Kind::Slider { .. }) {
                        // Fora do controle: só a legenda (o clique não faz nada).
                        return Some(Hit::Seg(ri, usize::MAX));
                    }
                }
                Kind::Color => {
                    if let Some(k) = r.segs.iter().position(|sr| sr.contains(x, y)) {
                        return Some(Hit::Pick(ri, k));
                    }
                    if r.card.contains(x, y) {
                        return Some(Hit::Seg(ri, usize::MAX));
                    }
                }
                Kind::AppList => {
                    if let Some(k) = r.segs.iter().position(|sr| sr.contains(x, y))
                        && k < self.shared.launchers.lock().unwrap().len()
                    {
                        return Some(Hit::App(ri, k));
                    }
                }
                Kind::Info => {}
            }
        }
        None
    }

    /// Linha `ri` da coluna: (chave, tipo).
    pub(super) fn row(&self, ri: usize) -> Option<(Key, Kind)> {
        let (p, i) = self.row_at(ri)?;
        match &PAGES[p].items[i] {
            Row { key, kind, .. } => Some((*key, *kind)),
            _ => None,
        }
    }

    /// (página, item) da linha `ri`.
    pub(super) fn row_at(&self, ri: usize) -> Option<(usize, usize)> {
        self.view.as_ref().and_then(|(_, v)| v.rows.get(ri).copied())
    }

    pub(super) fn row_count(&self) -> usize {
        self.view.as_ref().map_or(0, |(_, v)| v.rows.len())
    }

    pub(super) fn slider_value(&mut self, ri: usize, x: f32) -> Option<i32> {
        let (_, Kind::Slider { min, max, step, .. }) = self.row(ri)? else { return None };
        let ctl = self.layout().rows.get(ri)?.ctl;
        let (x0, x1) = (ctl.x + 10.0 * self.scale, ctl.right() - 10.0 * self.scale);
        let t = ((x - x0) / (x1 - x0)).clamp(0.0, 1.0);
        let raw = min as f32 + t * (max - min) as f32;
        Some(((raw / step as f32).round() as i32 * step).clamp(min, max))
    }

    /// Valor mostrado (opção desativada aparece desligada) e se está ativa.
    pub(super) fn shown_value(&self, cfg: &Config, ri: usize, key: Key, kind: Kind) -> (i32, bool) {
        let enabled = requirement(cfg, key).is_none();
        let v = if matches!(kind, Kind::Expander) { self.row_at(ri).is_some_and(|k| self.adv_open.contains(&k)) as i32 } else { get(cfg, key) };
        (if !enabled && matches!(kind, Kind::Toggle) { 0 } else { v }, enabled)
    }
}

/// Altura (px lógicos) da linha do seletor de cor aberto.
const PICKER_H: f32 = 268.0;

/// Retângulos das partes do seletor de cor aberto numa linha `card`.
fn picker_parts(card: RectF, s: f32, pad: f32) -> Vec<RectF> {
    let x0 = card.x + pad;
    let y0 = card.y + 60.0 * s;
    let mut parts: Vec<RectF> = (0..SWATCHES.len()).map(|k| RectF::new(x0 + k as f32 * 36.0 * s, y0, 26.0 * s, 26.0 * s)).collect();
    let bw = (card.w - 2.0 * pad - 190.0 * s).clamp(160.0 * s, 440.0 * s);
    let bx = RectF::new(x0, y0 + 42.0 * s, bw, 110.0 * s);
    parts.push(bx);
    parts.push(RectF::new(x0, bx.bottom() + 12.0 * s, bw, 26.0 * s));
    parts.push(RectF::new(bx.right() + 24.0 * s, bx.y, 150.0 * s, 34.0 * s));
    parts
}

impl Ui {
    /// Retângulo (janela) de uma linha visível, recortado à área da lista.
    pub(super) fn row_window_rect(&mut self, ri: usize) -> RectF {
        let (_, h) = self.client();
        let l = self.layout();
        let Some(r) = l.rows.get(ri) else { return RectF::default() };
        r.card.offset(0.0, -self.scroll_px()).inset(-3.0 * self.scale).intersect(RectF::new(l.col.x, l.list_top, l.col.w, h - l.list_top))
    }

    /// A parte da coluna que rola (com um respiro em cima).
    pub(super) fn list_rect(&mut self) -> RectF {
        let (_, h) = self.client();
        let s = self.scale;
        let l = self.layout();
        RectF::new(l.col.x, l.list_top - 1.0 * s, l.col.w, h - l.list_top + 1.0 * s)
    }
}
