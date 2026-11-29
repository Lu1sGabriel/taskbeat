//! O que anda a cada quadro: rolagem, animações e o pré-carregamento.

use super::*;

impl Ui {
    fn anim_target(&self, ri: usize, cfg: &Config) -> RowAnim {
        let Some((key, kind)) = self.row(ri) else { return RowAnim::default() };
        let (v, _) = self.shown_value(cfg, ri, key, kind);
        let hot = matches!(self.hover, Some(Hit::Row(r)) if r == ri) || self.drag == Some(ri);
        RowAnim {
            toggle: if matches!(kind, Kind::Toggle) && v != 0 { 1.0 } else { 0.0 },
            seg: if matches!(kind, Kind::Segmented(_)) { v as f32 } else { 0.0 },
            hover: if hot { 1.0 } else { 0.0 },
        }
    }

    /// Começa a página sem animação nas linhas (tudo já no lugar).
    pub(super) fn reset_anims(&mut self) {
        let cfg = self.cfg();
        self.anims = (0..self.row_count()).map(|ri| self.anim_target(ri, &cfg)).collect();
    }

    /// Avança as animações das linhas; devolve se alguma ainda está andando.
    fn step_anims(&mut self, dt: f32) -> bool {
        let cfg = self.cfg();
        if self.anims.len() != self.row_count() {
            self.reset_anims();
        }
        let mut moving = false;
        for ri in 0..self.anims.len() {
            let t = self.anim_target(ri, &cfg);
            let a = &mut self.anims[ri];
            let mut go = |v: &mut f32, target: f32, rate: f32, eps: f32| {
                let d = target - *v;
                if d.abs() <= eps {
                    *v = target;
                } else {
                    *v += d * (1.0 - (-dt * rate).exp());
                    moving = true;
                }
            };
            go(&mut a.toggle, t.toggle, 16.0, 0.004);
            go(&mut a.seg, t.seg, 15.0, 0.004);
            go(&mut a.hover, t.hover, 22.0, 0.01);
        }
        moving
    }

    pub(super) fn anims_moving(&self) -> bool {
        let cfg = self.cfg();
        self.anims.iter().enumerate().any(|(ri, a)| {
            let t = self.anim_target(ri, &cfg);
            (a.toggle - t.toggle).abs() > 0.004 || (a.seg - t.seg).abs() > 0.004 || (a.hover - t.hover).abs() > 0.01
        })
    }

    pub(super) fn page_anim_t(&self) -> Option<f32> {
        let t = self.page_anim?.elapsed().as_secs_f32() / 0.32;
        (t < 1.0).then_some(t)
    }

    pub(super) fn nav_moving(&self) -> bool {
        (self.nav_pos - self.page as f32).abs() > 0.002
    }

    /// Liga o ritmo do monitor só quando algo anima; prévias lentas usam um
    /// timer de 250 ms; parado, nada roda (janela parada = 0% de CPU).
    pub(super) fn schedule(&mut self) {
        // Configuração nova: a prévia volta a animar um pouco (mostra a mudança).
        let ver = self.cfg_version();
        if ver != self.seen_cfg {
            self.seen_cfg = ver;
            self.wake_preview();
        }
        // SAFETY: só consulta um `HWND`; a janela nula dos testes dá `false`.
        let minimized = unsafe { IsIconic(self.hwnd).as_bool() };
        let cfg = self.cfg();
        let fps = if minimized { 0.0 } else { self.hero_fps(&cfg) };
        let tip_pending = self.tip.is_some() && self.tip_alpha() < 1.0;
        let busy = !minimized
            && ((self.scroll_target - self.scroll).abs() > 0.5
                || self.anims_moving()
                || self.nav_moving()
                || self.page_anim.is_some()
                || self.page_anim_pending
                || tip_pending
                || fps >= 30.0);
        let use_pacer = busy && self.pacer.is_some();
        if let Some(p) = &self.pacer {
            p.set_active(use_pacer);
        }
        // Sem o vblank (falhou ao criar), um timer de 16 ms faz o papel dele.
        let slow = if busy && !use_pacer {
            Some(16)
        } else if fps > 0.0 || use_pacer {
            Some(250)
        } else {
            None
        };
        // SAFETY: sem função de callback, o timer só posta `WM_TIMER`, que o `wndproc` trata
        // pelo id; roda na thread da janela, que desliga o timer no `WM_DESTROY`.
        unsafe {
            match slow {
                Some(ms) => {
                    SetTimer(Some(self.hwnd), SLOW_TIMER, ms, None);
                    self.slow_timer = true;
                }
                None if self.slow_timer => {
                    let _ = KillTimer(Some(self.hwnd), SLOW_TIMER);
                    self.slow_timer = false;
                }
                None => {}
            }
        }
    }
}

impl Ui {
    /// Começo de um quadro: o tempo desde o anterior (as animações não
    /// dependem da taxa de quadros).
    pub(super) fn begin_frame(&mut self) {
        let now = Instant::now();
        self.dt = (now - self.last_tick).as_secs_f32().clamp(0.0, 0.05);
        self.last_tick = now;
    }

    /// Avança a rolagem suave. A lista que já está na tela é deslocada pelo
    /// próprio Windows (`ScrollWindowEx`, chamado por `frame` fora do
    /// `borrow`): só a faixa que aparece é desenhada e copiada, em vez da
    /// coluna inteira a cada quadro. Devolve a área a deslocar e quantos px.
    pub(super) fn step_scroll(&mut self) -> Option<(RECT, i32)> {
        let d = self.scroll_target - self.scroll;
        if d == 0.0 {
            return None;
        }
        let old = self.scroll_px();
        self.scroll = if d.abs() < 0.5 { self.scroll_target } else { self.scroll + d * (1.0 - (-self.dt * 14.0).exp()) };
        let new = self.scroll_px();
        if new == old {
            return None;
        }
        let (_, h) = self.client();
        let s = self.scale;
        let list = self.list_rect();
        let lt = self.layout().list_top;
        // A barra de rolagem fica parada: é refeita.
        let bar_x = (list.right() - 12.0 * s).round();
        invalidate_rect(self.hwnd, RectF::new(bar_x, lt, list.right() - bar_x, h - lt));
        let area = RectF::new(list.x, lt, bar_x - list.x, h - lt);
        let dy = (old - new) as i32;
        // Entrando na página (a lista esmaece) ou num salto maior que a tela: tudo de novo.
        if self.page_anim.is_some() || self.page_anim_pending || dy.unsigned_abs() as f32 >= area.h * 0.8 || area.w < 1.0 || area.h < 1.0 {
            invalidate_rect(self.hwnd, list);
            return None;
        }
        let rc = RECT { left: area.x as i32, top: area.y as i32, right: area.right() as i32, bottom: area.bottom() as i32 };
        Some((rc, dy))
    }

    /// Um quadro de animação: linhas, menu lateral, troca de página, prévia e
    /// dica (a rolagem é `step_scroll`). Invalida só o que mudou (quem chama
    /// pinta na hora, com `UpdateWindow`, fora do `borrow` do estado).
    pub(super) fn tick(&mut self) {
        let dt = self.dt;
        let (w, h) = self.client();
        let s = self.scale;
        let ox = (NAV_W * s).round();
        let hwnd = self.hwnd;
        // A cor de destaque segue a música (com "Cor da capa"): muda tudo.
        if self.refresh_accent() {
            self.content = None;
            invalidate(hwnd);
            let c = self.caption_color();
            apply_look(hwnd, c);
        }
        let l = self.layout();

        // Linhas: só as que mudaram de estado visível.
        let cfg = self.cfg();
        let before: Vec<RowState> = (0..self.anims.len()).map(|ri| self.row_state(ri, &cfg)).collect();
        if self.step_anims(dt) || before.len() != self.anims.len() {
            for ri in 0..self.anims.len() {
                if before.get(ri) != Some(&self.row_state(ri, &cfg)) {
                    let r = self.row_window_rect(ri);
                    invalidate_rect(hwnd, r);
                }
            }
        }

        // Indicador do menu lateral.
        let target = self.page as f32;
        if self.nav_pos != target {
            self.nav_pos += (target - self.nav_pos) * (1.0 - (-dt * 13.0).exp());
            if (self.nav_pos - target).abs() <= 0.002 {
                self.nav_pos = target;
            }
            invalidate_rect(hwnd, RectF::new(0.0, 0.0, ox, h));
        }

        // Troca de página: a coluna entra deslizando.
        if self.page_anim.is_some() || self.page_anim_pending {
            invalidate_rect(hwnd, l.col);
            if self.page_anim.is_some() && self.page_anim_t().is_none() {
                self.page_anim = None;
            }
        }

        // Prévia: acorda quando a configuração muda; parada há um tempo, para.
        let ver = self.cfg_version();
        if ver != self.seen_cfg {
            self.seen_cfg = ver;
            self.wake_preview();
        }
        self.settle_preview();
        // Prévia: só quando o quadro dela muda.
        if let Some(hr) = l.hero {
            // Desenha o quadro novo já aqui para saber a área exata que mudou.
            if let Some(d) = self.ensure_hero(&l) {
                invalidate_rect(hwnd, d.offset(hr.x, hr.y).intersect(hr));
                // A legenda e os botões ficam por cima: refeitos junto.
                if let Some(c) = l.caption {
                    invalidate_rect(hwnd, c);
                }
            }
        }

        // Dica: aparece (esmaecendo) depois de um instante parado sobre a opção.
        if self.tip.is_some() {
            let a = self.tip_alpha();
            if a > 0.0 && a <= 1.0 && self.tip.as_ref().is_some_and(|t| t.since.elapsed().as_secs_f32() < TIP_DELAY + 0.3) {
                self.invalidate_tip();
            }
        }
        let _ = w;
        self.schedule();
    }

    /// Desenha, fora da tela e em pedaços pequenos (alguns ms por vez), as
    /// linhas e a prévia das outras páginas e abas, só para deixar textos e
    /// imagens no cache: a primeira visita a cada uma não engasga. `false` = acabou.
    #[allow(clippy::needless_range_loop)]
    pub(super) fn warm_step(&mut self) -> bool {
        // Todas as (página, aba), na ordem.
        let all: Vec<(usize, usize)> =
            (0..PAGES.len()).flat_map(|p| (0..if uses_tabs(p) { sections(&PAGES[p]).len() } else { 1 }).map(move |t| (p, t))).collect();
        let (k, r0) = match self.warm_pos {
            Some((p, t, r)) => (all.iter().position(|x| *x == (p, t)).unwrap_or(0), r),
            None => match (0..all.len()).find(|k| self.warmed & (1u64 << (*k).min(63)) == 0) {
                Some(k) => (k, 0),
                None => return false,
            },
        };
        let (p, t) = all[k];
        let t0 = Instant::now();
        // Guarda o que está na tela e monta a página/aba a pré-carregar.
        let saved =
            (self.page, self.tabs, std::mem::take(&mut self.search), std::mem::take(&mut self.anims), self.view.take(), self.layout.take(), self.layout_gen);
        self.page = p;
        self.tabs[p] = t;
        let (w, h) = self.client();
        let l = self.build_layout(w, h);
        let cfg = self.cfg();
        const BATCH: usize = 6;
        let done = r0 >= l.rows.len();
        if !done {
            for ri in r0..(r0 + BATCH).min(l.rows.len()) {
                let row = &l.rows[ri];
                if row.hidden {
                    continue;
                }
                let st = self.row_state(ri, &cfg);
                let (cw, ch) = (row.card.w.ceil().max(1.0) as usize, row.card.h.ceil().max(1.0) as usize);
                let mut px = vec![0u32; cw * ch];
                let local = row.shifted(-row.card.x, -row.card.y);
                self.draw_row(&mut Canvas::new(cw, ch, &mut px), ri, &local, &st);
            }
        } else if let Some(inner) = l.inner {
            // Por último a prévia (capa desfocada, acrílico...).
            let (hw, hh) = (inner.w.max(1.0) as usize, inner.h.max(1.0) as usize);
            let mut hp = vec![0u32; hw * hh];
            self.draw_preview(&mut Canvas::new(hw, hh, &mut hp), RectF::new(0.0, 0.0, inner.w, inner.h), l.preview, &cfg, l.pscale);
        }
        self.warm_pos = if done { None } else { Some((p, t, r0 + BATCH)) };
        if done {
            self.warmed |= 1u64 << k.min(63);
        }
        (self.page, self.tabs, self.search, self.anims, self.view, self.layout, self.layout_gen) = saved;
        self.backdrop = None;
        if perf_log() {
            crate::audio::log::info(&format!("PERF   warm page {p} tab {t} row {r0} {:.2}ms", t0.elapsed().as_secs_f64() * 1e3));
        }
        true
    }
}
