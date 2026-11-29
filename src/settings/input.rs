//! Cliques, arrastos e o que muda sob o mouse.

use super::*;

impl Ui {
    /// Cor sob o mouse num seletor (quadro ou brilho), sem gravar.
    pub(super) fn pick_at(&mut self, ri: usize, part: usize, x: f32, y: f32) {
        let Some((key, _)) = self.row(ri) else { return };
        let y = y + self.scroll_px();
        let l = self.layout();
        let Some(r) = l.rows.get(ri) else { return };
        let Some(b) = r.segs.get(part).copied() else { return };
        let cfg = self.cfg();
        let (h, sat, v) = render::rgb_to_hsv(rgb_f(get(&cfg, key) as u32));
        let c = if part == PICK_BOX {
            let hh = ((x - b.x) / b.w).clamp(0.0, 0.999) * 360.0;
            let ss = 1.0 - ((y - b.y) / b.h).clamp(0.0, 1.0);
            // Vindo do preto, o quadro mostra a cor no brilho máximo.
            render::hsv(hh, ss, if v < 0.05 { 1.0 } else { v })
        } else {
            render::hsv(h, sat, ((x - b.x) / b.w).clamp(0.0, 1.0))
        };
        let v = c.iter().fold(0u32, |a, ch| (a << 8) | (ch.clamp(0.0, 1.0) * 255.0).round() as u32);
        if get(&cfg, key) != v as i32 {
            self.shared.preview_config(|cf| set(cf, key, v as i32));
        }
    }

    /// Termina a edição do código hex: grava se for válido (`apply`).
    pub(super) fn end_hex_edit(&mut self, apply: bool) {
        let Some((ri, t)) = self.hex_edit.take() else { return };
        if let (true, Some((key, _)), Some(_)) = (apply, self.row(ri), parse_hex(&t)) {
            let v = rgb_of(&t) as i32;
            self.shared.update_config(|c| set(c, key, v));
        }
        let r = self.row_window_rect(ri);
        invalidate_rect(self.hwnd, r);
    }
}

// ---------------------------------------------------------------- interação

pub(super) enum Action {
    None,
    Redraw,
    Menu {
        ri: usize,
        names: &'static [&'static str],
        current: i32,
        at: RECT,
    },
    /// Abre algo pelo shell (o navegador, o Bloco de Notas).
    Open(fn()),
}

impl Ui {
    /// Vai para a página `i` (sai da busca).
    fn go_page(&mut self, i: usize) {
        let was_search = !self.search.is_empty();
        if self.page != i || was_search {
            self.page = i;
            self.search.clear();
            self.reset_view();
        }
        self.search_focus = false;
    }

    /// A coluna mudou de conteúdo (página, aba, busca): começa do topo, com a entrada animada.
    pub(super) fn reset_view(&mut self) {
        self.pick = None;
        self.scroll = 0.0;
        self.scroll_target = 0.0;
        self.hero_bg = None;
        self.hero_frame = None;
        self.backdrop = None;
        self.layout = None;
        self.view = None;
        self.tip = None;
        self.anims.clear();
        self.page_anim = None;
        self.page_anim_pending = true;
        self.wake_preview();
    }
}

pub(super) fn activate(u: &mut Ui, hit: Hit) -> Action {
    match hit {
        Hit::Nav(i) => {
            u.go_page(i);
            u.hover = None;
            u.schedule();
            Action::Redraw
        }
        Hit::Search => {
            u.search_focus = true;
            Action::Redraw
        }
        Hit::SearchClear => {
            u.search.clear();
            u.search_focus = true;
            u.reset_view();
            u.schedule();
            Action::Redraw
        }
        Hit::Tab(k) => {
            if u.tabs[u.page] != k {
                u.tabs[u.page] = k;
                u.reset_view();
            }
            u.schedule();
            Action::Redraw
        }
        Hit::Seg(_, usize::MAX) => Action::None,
        Hit::Seg(ri, k) => {
            if let Some((key, _)) = u.row(ri) {
                u.shared.update_config(|c| set(c, key, k as i32));
                if key == Key::OsdPos {
                    u.shared.osd_test.store(true, Ordering::Relaxed);
                }
                u.start_demo(key);
                if matches!(key, Key::Look | Key::Corners) {
                    let c = u.caption_color();
                    apply_look(u.hwnd, c);
                }
            }
            u.schedule();
            Action::Redraw
        }
        Hit::Chip(k) => {
            let chip = u.layout().chips.get(k).map(|c| c.0);
            match chip {
                Some(Chip::Play(p)) => u.pv_play = Some(p),
                Some(Chip::Light(v)) => u.pv_light = Some(v),
                None => {}
            }
            u.wake_preview();
            u.schedule();
            Action::Redraw
        }
        Hit::Off(_) => Action::None,
        Hit::Pick(ri, k) => {
            let Some((key, _)) = u.row(ri) else { return Action::None };
            if k < PICK_BOX {
                u.shared.update_config(|c| set(c, key, SWATCHES[k] as i32));
            } else if k == PICK_HEX {
                let cur = hex_of(get(&u.cfg(), key) as u32);
                u.hex_edit = Some((ri, cur.trim_start_matches('#').to_string()));
            }
            u.schedule();
            Action::Redraw
        }
        Hit::App(_, k) => {
            let cfg = u.cfg();
            let mut all = u.app_list(&cfg);
            if let Some((_, on)) = all.get_mut(k) {
                *on = !*on;
                // Ordem e escondidos juntos: vale também para a primeira mudança
                // de quem estava com o atalho escolhido sozinho.
                let (order, hidden) = crate::launchers::lists_of(&all);
                u.shared.update_config(|c| {
                    c.launcher_order = order;
                    c.launcher_hidden = hidden;
                });
            }
            u.schedule();
            Action::Redraw
        }
        Hit::Row(ri) => {
            let Some((key, kind)) = u.row(ri) else { return Action::None };
            let cfg = u.cfg();
            match kind {
                Kind::Toggle => {
                    let v = get(&cfg, key);
                    if key == Key::Autostart {
                        system::set_autostart(v == 0);
                        AUTOSTART.with(|a| a.set(system::autostart_enabled()));
                    } else {
                        u.shared.update_config(|c| set(c, key, 1 - v));
                        u.start_demo(key);
                    }
                    u.schedule();
                    Action::Redraw
                }
                Kind::Expander => {
                    u.toggle_advanced(ri);
                    u.schedule();
                    Action::Redraw
                }
                Kind::Link(p) => {
                    u.go_page(p);
                    u.schedule();
                    Action::Redraw
                }
                Kind::Choice(names) => {
                    let sc = u.scroll_px();
                    let ctl = u.layout().rows[ri].ctl.offset(0.0, -sc);
                    let mut tl = POINT { x: ctl.x as i32, y: ctl.y as i32 };
                    let mut br = POINT { x: ctl.right() as i32, y: ctl.bottom() as i32 };
                    // SAFETY: cada chamada converte no lugar um ponto local já preenchido; uma
                    // janela inválida é só um erro.
                    unsafe {
                        let _ = ClientToScreen(u.hwnd, &mut tl);
                        let _ = ClientToScreen(u.hwnd, &mut br);
                    }
                    Action::Menu { ri, names, current: get(&cfg, key), at: RECT { left: tl.x, top: tl.y, right: br.x, bottom: br.y } }
                }
                Kind::Button(_) if key == Key::Reset => {
                    u.shared.update_config(|c| *c = Config { login_default_applied: true, ..Config::default() });
                    crate::i18n::apply(Language::Auto);
                    // O padrão também é iniciar com o Windows.
                    system::set_autostart(true);
                    AUTOSTART.with(|a| a.set(system::autostart_enabled()));
                    let c = u.caption_color();
                    apply_look(u.hwnd, c);
                    u.schedule();
                    Action::Redraw
                }
                Kind::Button(_) if key == Key::ResetPos => {
                    u.shared.update_config(|c| {
                        c.anchor = Anchor::BeforeTray;
                        c.offset = 0;
                    });
                    u.schedule();
                    Action::Redraw
                }
                Kind::Button(_) if key == Key::Licenses => Action::Open(crate::licenses::open),
                Kind::Button(_) if key == Key::BrowserExt => {
                    if ext_connected() {
                        Action::Redraw
                    } else {
                        Action::Open(crate::webext::open_install_page)
                    }
                }
                Kind::Button(_) if key == Key::OsdTest => {
                    u.shared.osd_test.store(true, Ordering::Relaxed);
                    Action::Redraw
                }
                Kind::Button(_) if key == Key::UpdateNow => {
                    crate::update::check_now();
                    Action::Redraw
                }
                Kind::Button(_) if matches!(key, Key::Lyrics(_)) => {
                    if let Key::Lyrics(k) = key {
                        lyrics_page::press(&u.shared, k);
                    }
                    Action::Redraw
                }
                _ => Action::None,
            }
        }
    }
}

/// Valor de slider em pré-visualização (sem gravar); move o aviso ao vivo nos ajustes de posição.
pub(super) fn preview_slider(u: &mut Ui, key: Key, v: i32) {
    u.shared.preview_config(|c| set(c, key, v));
    if matches!(key, Key::OsdOffX | Key::OsdOffY) {
        u.shared.osd_test.store(true, Ordering::Relaxed);
    }
}

impl Ui {
    /// Abre ou fecha um "Ajuste fino"; aberto, rola até as linhas dele
    /// aparecerem (sem esconder o cabeçalho).
    fn toggle_advanced(&mut self, ri: usize) {
        let Some(k) = self.row_at(ri) else { return };
        if !self.adv_open.remove(&k) {
            self.adv_open.insert(k);
        }
        self.layout = None;
        self.view = None;
        self.content = None;
        if !self.adv_open.contains(&k) {
            let max = self.max_scroll();
            self.scroll_target = self.scroll_target.min(max);
            return;
        }
        let (_, h) = self.client();
        let l = self.layout();
        let Some(head) = l.rows.get(ri).map(|r| r.card) else { return };
        let bottom = l.rows.get(ri).map(|r| r.group.bottom()).unwrap_or(head.bottom());
        let view = h - l.list_top;
        let want = (bottom + 16.0 * self.scale - l.list_top - view).min(head.y - l.list_top - 12.0 * self.scale);
        let max = (l.content_h - h).max(0.0);
        if want > self.scroll_target {
            self.scroll_target = want.clamp(0.0, max);
        }
    }

    /// Invalida a área onde a dica aparece.
    pub(super) fn invalidate_tip(&mut self) {
        if let Some(t) = &self.tip {
            let s = self.scale;
            let r = RectF::new(t.x - 760.0 * s, t.y - 70.0 * s, 1540.0 * s, 150.0 * s);
            invalidate_rect(self.hwnd, r);
        }
    }

    /// Arrastando um app da lista: põe ele na posição sob o mouse (sem gravar).
    pub(super) fn drag_app_to(&mut self, y: f32) {
        let Some(d) = &self.app_drag else { return };
        let (ri, id) = (d.ri, d.id.clone());
        let cy = y + self.scroll_px();
        let l = self.layout();
        let Some(row) = l.rows.get(ri) else { return };
        let cfg = self.cfg();
        let apps = self.app_list(&cfg);
        let n = apps.len().min(row.segs.len());
        let Some(to) = (0..n).min_by(|a, b| (row.segs[*a].cy() - cy).abs().total_cmp(&(row.segs[*b].cy() - cy).abs())) else { return };
        if apps.iter().position(|(a, _)| a.id == id) != Some(to) {
            let order = crate::launchers::moved(&apps, &id, to);
            let (_, hidden) = crate::launchers::lists_of(&apps);
            self.shared.preview_config(|c| {
                c.launcher_order = order;
                c.launcher_hidden = hidden;
            });
        }
    }

    pub(super) fn set_hover(&mut self, h: Option<Hit>, x: f32, y: f32) -> bool {
        if h == self.hover {
            return false;
        }
        let old = self.hover;
        self.hover = h;
        // Dica: começa a contar ao entrar numa linha desativada.
        match h {
            Some(Hit::Off(ri)) => {
                if !matches!(self.tip, Some(Tip { ri: r, .. }) if r == ri) {
                    self.invalidate_tip();
                    self.tip = Some(Tip { ri, x, y, since: Instant::now() });
                }
            }
            _ => {
                if self.tip.is_some() {
                    self.invalidate_tip();
                    self.tip = None;
                }
            }
        }
        // Início e busca: o palco passa a mostrar a prévia da opção sob o mouse.
        if self.page == HOME || !self.search.trim().is_empty() {
            let row = match h {
                Some(Hit::Row(r) | Hit::Seg(r, _) | Hit::Off(r) | Hit::Pick(r, _) | Hit::App(r, _)) => self.row_at(r),
                _ => None,
            };
            if let Some((p, i)) = row {
                let pv = row_preview(p, i);
                let cur = self.layout().preview;
                if pv != cur && pv != Preview::None {
                    self.pick = Some(pv);
                    self.hero_frame = None;
                    self.backdrop = None;
                    self.wake_preview();
                    if let Some(hr) = self.layout().hero {
                        invalidate_rect(self.hwnd, hr);
                    }
                    let (w, h2) = self.client();
                    invalidate_rect(self.hwnd, RectF::new(0.0, 0.0, w, h2));
                }
            }
        }
        // Só o que mudou: a linha (e a legenda da prévia), o menu, as abas ou o botão.
        let l = self.layout();
        for hit in [old, h].into_iter().flatten() {
            match hit {
                Hit::Nav(_) | Hit::Search | Hit::SearchClear => {
                    let s = self.scale;
                    invalidate_rect(self.hwnd, RectF::new(0.0, 0.0, NAV_W * s, self.client().1));
                }
                Hit::Tab(_) => {
                    let u = l.tabs.iter().fold(RectF::default(), |a, r| union(a, *r));
                    invalidate_rect(self.hwnd, u.inset(-8.0 * self.scale));
                }
                Hit::Row(ri) | Hit::Seg(ri, _) | Hit::Off(ri) | Hit::App(ri, _) | Hit::Pick(ri, _) => {
                    let r = self.row_window_rect(ri);
                    invalidate_rect(self.hwnd, r);
                    if let Some(c) = l.caption {
                        invalidate_rect(self.hwnd, c);
                    }
                }
                Hit::Chip(k) => {
                    if let Some((_, r)) = l.chips.get(k) {
                        invalidate_rect(self.hwnd, *r);
                    }
                }
            }
        }
        self.schedule();
        true
    }
}
