//! Mouse: cliques, arrasto, redimensionar e as guias.

use super::*;

pub(super) fn xy(lp: LPARAM) -> (f32, f32) {
    ((lp.0 & 0xffff) as i16 as f32, ((lp.0 >> 16) & 0xffff) as i16 as f32)
}

fn cursor_pos() -> POINT {
    let mut p = POINT::default();
    // SAFETY: `p` é um POINT local, escrito só na chamada; se falhar, fica (0, 0).
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    p
}

fn ctrl_down() -> bool {
    // SAFETY: só o código da tecla entra, e sai o estado dela na fila desta thread.
    unsafe { GetKeyState(VK_CONTROL.0 as i32) < 0 }
}

/// Número de um alvo do mouse (para a assinatura do quadro).
pub(super) fn hcode(h: Option<LHit>) -> u32 {
    match h {
        None => 0,
        Some(LHit::Body) => 1,
        Some(LHit::Lock) => 2,
        Some(LHit::Full) => 3,
        Some(LHit::Close) => 4,
        Some(LHit::Compact) => 5,
        Some(LHit::Card(h)) => {
            10 + match h {
                Hit::Shuffle => 1,
                Hit::Prev => 2,
                Hit::Play => 3,
                Hit::Next => 4,
                Hit::Repeat => 5,
                Hit::Seek => 6,
                Hit::VolBtn => 7,
                Hit::Vol => 8,
                Hit::MixToggle => 9,
                Hit::MixDevice => 10,
                Hit::MixVol(i) => 20 + i as u32,
                Hit::MixMute(i) => 60 + i as u32,
                _ => 0,
            }
        }
    }
}

/// Cursor de cada borda (códigos do `CURSOR`).
fn edge_cursor(e: u8) -> u8 {
    let (l, r, t, b) = (e & view::EDGE_L != 0, e & view::EDGE_R != 0, e & view::EDGE_T != 0, e & view::EDGE_B != 0);
    match (l || r, t || b) {
        (true, true) if (l && t) || (r && b) => 5,
        (true, true) => 6,
        (true, false) => 3,
        (false, true) => 4,
        _ => 0,
    }
}

impl St {
    /// Onde o painel fica (x, y na tela) num lugar pronto do monitor `m`.
    pub(super) fn grid_spot(&self, m: &Mon, p: Position, cw: f32, ch: f32) -> Option<(f32, f32)> {
        let (fx, fy) = p.frac()?;
        let a = self.grid_area(m);
        Some((a.x + (a.w - cw) * fx, a.y + (a.h - ch) * fy))
    }

    /// Os nove quadrados tracejados no monitor `m` (coordenadas da tela): cada
    /// lugar na sua terça parte, sem cruzar com os vizinhos (`view::guide_rect`).
    fn guide_slots(&self, m: &Mon) -> Vec<(Position, RectF)> {
        let card = self.geo.card;
        let area = self.grid_area(m);
        Position::GRID.iter().filter_map(|p| p.frac().map(|f| (*p, view::guide_rect(card.w, card.h, f, area, 16.0 * self.dpi)))).collect()
    }

    /// Onde os lugares prontos cabem: a área de trabalho de `m` menos a margem
    /// (em coordenadas da tela).
    fn grid_area(&self, m: &Mon) -> RectF {
        let work = m.work;
        let margin = 24.0 * self.dpi;
        RectF::new(
            work.left as f32 + margin,
            work.top as f32 + margin,
            (work.right - work.left) as f32 - 2.0 * margin,
            (work.bottom - work.top) as f32 - 2.0 * margin,
        )
    }

    fn hit_at(&self, x: f32, y: f32) -> Option<LHit> {
        view::hit(&self.geo, self.lc(), x, y, !self.fullscreen)
    }

    fn seek_frac(&self, x: f32) -> Option<f32> {
        let (x0, x1) = view::seek_track(&self.geo, self.scale)?;
        Some(((x - x0) / (x1 - x0).max(1.0)).clamp(0.0, 1.0))
    }

    fn vol_frac(&self, x: f32) -> Option<f32> {
        let (x0, x1) = view::vol_track(&self.geo, self.scale)?;
        Some(((x - x0) / (x1 - x0).max(1.0)).clamp(0.0, 1.0))
    }

    fn mix_frac(&self, i: usize, x: f32) -> Option<f32> {
        let (x0, x1) = self.geo.cl.as_ref()?.mix_track(i, self.scale)?;
        Some(((x - x0) / (x1 - x0).max(1.0)).clamp(0.0, 1.0))
    }

    pub(super) fn input(&mut self, ev: Ev) {
        if !self.visible {
            return;
        }
        match ev {
            Ev::Move(x, y) => {
                if let Some(r) = self.resize {
                    self.resize_to(r);
                    return;
                }
                if let Some(d) = self.drag {
                    self.drag_to(d);
                    return;
                }
                if self.seek.is_some() {
                    self.seek = self.seek_frac(x);
                    self.last_sig = None;
                    return;
                }
                if self.vol_drag {
                    if let (Some(f), Some(v)) = (self.vol_frac(x), self.volume.as_mut()) {
                        v.set(f);
                    }
                    self.last_sig = None;
                    return;
                }
                if let Some((i, key)) = self.mix_drag.clone() {
                    if let Some(f) = self.mix_frac(i, x) {
                        self.set_mix(&key, Some(f), None);
                    }
                    return;
                }
                let h = self.hit_at(x, y);
                if h != self.hover {
                    self.hover = h;
                    // Dica: só nos botões da barrinha, depois de um instante.
                    self.tip = h.filter(|h| matches!(h, LHit::Lock | LHit::Compact | LHit::Full | LHit::Close)).map(|h| (h, Instant::now()));
                    if self.tip.is_some() {
                        self.set_timer(T_TIP, (TIP_DELAY * 1000.0) as u32 + 10);
                    }
                }
                // Bordas (destravada): fora dos botões da barrinha e da alça dela.
                self.edge_hover = if self.lc().locked
                    || self.fullscreen
                    || matches!(h, Some(LHit::Lock | LHit::Compact | LHit::Full | LHit::Close))
                    || (self.tools > 0.0 && self.geo.toolbar.contains(x, y))
                {
                    0
                } else {
                    view::resize_edge(&self.geo, self.lc(), x, y, self.scale)
                };
                let cursor = match h {
                    _ if self.edge_hover != 0 => edge_cursor(self.edge_hover),
                    Some(LHit::Body) if !self.lc().locked && !self.fullscreen => 1,
                    Some(LHit::Card(Hit::Seek)) if !self.media.can_seek => 0,
                    Some(LHit::Card(_)) | Some(LHit::Lock) | Some(LHit::Compact) | Some(LHit::Full) | Some(LHit::Close) => 2,
                    _ => 0,
                };
                CURSOR.with(|c| c.set(cursor));
            }
            Ev::Leave => {
                if self.drag.is_none() && self.resize.is_none() && self.seek.is_none() && !self.vol_drag && self.mix_drag.is_none() {
                    self.edge_hover = 0;
                    self.hover = None;
                    self.pressed = None;
                    self.tip = None;
                }
            }
            Ev::Down(x, y) => {
                if self.edge_hover != 0 && !self.lc().locked && !self.fullscreen {
                    let c = self.geo.card;
                    let card0 = RectF::new(self.pos.0 as f32 + c.x, self.pos.1 as f32 + c.y, c.w, c.h);
                    self.resize = Some(Resize { edge: self.edge_hover, cursor0: cursor_pos(), card0, moved: false });
                    self.pressed = None;
                    return;
                }
                let h = self.hit_at(x, y);
                self.pressed = h;
                match h {
                    Some(LHit::Body) if !self.lc().locked && !self.fullscreen => {
                        let (i, _) = self.monitor();
                        self.drag = Some(Drag { cursor0: cursor_pos(), pos0: self.pos, moved: false, snap: None, mon: i });
                    }
                    Some(LHit::Card(Hit::Seek)) if self.media.can_seek => self.seek = self.seek_frac(x),
                    Some(LHit::Card(Hit::Vol)) => {
                        self.vol_drag = true;
                        if let (Some(f), Some(v)) = (self.vol_frac(x), self.volume.as_mut()) {
                            v.set(f);
                        }
                    }
                    Some(LHit::Card(Hit::MixVol(i))) => {
                        if let Some((key, _)) = self.mix_key(i as usize) {
                            if let Some(f) = self.mix_frac(i as usize, x) {
                                self.set_mix(&key, Some(f), None);
                            }
                            self.mix_drag = Some((i as usize, key));
                        }
                    }
                    _ => {}
                }
                self.last_sig = None;
            }
            Ev::Up(x, y) => {
                if self.resize.is_some() {
                    self.finish_resize();
                    return;
                }
                if let Some(d) = self.drag.take() {
                    self.hide_guides();
                    if d.moved {
                        self.drop_at(d);
                    }
                    self.pressed = None;
                    return;
                }
                if let Some(f) = self.seek.take() {
                    let p = f as f64 * self.media.dur;
                    self.shared.send_media(MediaCmd::Seek(p));
                    self.seek_sent = Some((p, Instant::now()));
                    self.set_timer(T_SETTLE, SETTLE_MS);
                    self.pressed = None;
                    self.update_line(false);
                    self.last_sig = None;
                    return;
                }
                if self.vol_drag || self.mix_drag.is_some() {
                    self.vol_drag = false;
                    self.mix_drag = None;
                    self.pressed = None;
                    self.last_sig = None;
                    return;
                }
                let h = self.hit_at(x, y);
                if let Some(h) = h.filter(|h| Some(*h) == self.pressed) {
                    self.click(h);
                }
                self.pressed = None;
            }
            Ev::CaptureLost => {
                self.finish_resize();
                if let Some(d) = self.drag.take() {
                    self.hide_guides();
                    if d.moved {
                        self.drop_at(d);
                    }
                }
                self.seek = None;
                self.vol_drag = false;
                self.mix_drag = None;
                self.pressed = None;
            }
            Ev::Wheel(delta) => self.wheel(delta),
            Ev::Key(k) if self.fullscreen => {
                if k == VK_ESCAPE.0 as u32 {
                    self.set_fullscreen(false);
                } else if k == VK_SPACE.0 as u32 {
                    self.click(LHit::Card(Hit::Play));
                }
            }
            _ => {}
        }
    }

    /// Roda: Ctrl muda o tamanho; sobre o mixer rola a lista; sobre o
    /// player muda o volume; na letra simples, rola a letra.
    fn wheel(&mut self, delta: i16) {
        let notches = delta as f32 / 120.0;
        self.last_sig = None;
        if ctrl_down() && !self.fullscreen {
            let z = (self.lc().zoom + (notches.signum() as i32) * 10).clamp(ZOOM_MIN, ZOOM_MAX);
            if z != self.lc().zoom {
                self.shared.preview_config(|c| c.lyrics.zoom = z);
                self.set_timer(T_SAVE, 700);
                self.show_toast(crate::i18n::tr("Tamanho {}%").replace("{}", &z.to_string()));
            }
            return;
        }
        let mouse = {
            let p = cursor_pos();
            ((p.x - self.pos.0) as f32, (p.y - self.pos.1) as f32)
        };
        if let Some(l) = self.geo.cl.as_ref().filter(|_| self.has_player()) {
            if self.mixer_open && l.mixer_list.contains(mouse.0, mouse.1) {
                self.mix_scroll = (self.mix_scroll - notches * 36.0).clamp(0.0, l.mixer_scroll_max);
                return;
            }
            if self.lc().volume && l.card.contains(mouse.0, mouse.1) && !self.geo.lyr.contains(mouse.0, mouse.1) {
                if let Some(v) = self.volume.as_mut() {
                    v.step(notches * 0.04);
                }
                return;
            }
        }
        // Compacto: a roda em cima do mini player (fora da letra) muda o volume.
        if self.has_volume() && self.lc().layout == Layout::Compact && self.geo.card.contains(mouse.0, mouse.1) && !self.geo.lyr.contains(mouse.0, mouse.1) {
            if let Some(v) = self.volume.as_mut() {
                v.step(notches * 0.04);
            }
            return;
        }
        if let (Lyrics::Plain(lines), Some(tr)) = (&self.lyrics, self.tr.as_mut()) {
            let s = self.scale;
            let total = view::plain_height(tr, lines, self.geo.dim, self.geo.lyr.w, s) / s;
            let max = (total - self.geo.lyr.h / s + 12.0).max(0.0);
            self.scroll = (self.scroll - notches * 48.0).clamp(0.0, max);
        }
    }

    fn click(&mut self, h: LHit) {
        match h {
            LHit::Lock => self.shared.update_config(|c| c.lyrics.locked = !c.lyrics.locked),
            LHit::Compact => self.shared.update_config(|c| c.lyrics.toggle_compact()),
            LHit::Full => self.set_fullscreen(!self.fullscreen),
            LHit::Close => {
                if self.fullscreen {
                    self.set_fullscreen(false);
                }
                self.shared.update_config(|c| c.lyrics.show = false);
            }
            LHit::Card(Hit::Play) if self.media.can_toggle => {
                let p = !self.playback().playing;
                self.play_override = Some((p, Instant::now()));
                self.set_timer(T_SETTLE, SETTLE_MS);
                self.icons.kick(Hit::Play);
                self.shared.send_media(MediaCmd::PlayPause);
            }
            LHit::Card(Hit::Prev) => {
                self.icons.kick(Hit::Prev);
                self.shared.send_media(MediaCmd::Previous);
            }
            LHit::Card(Hit::Next) => {
                self.icons.kick(Hit::Next);
                self.shared.send_media(MediaCmd::Next);
            }
            LHit::Card(Hit::Shuffle) if self.media.can_shuffle => {
                self.icons.kick(Hit::Shuffle);
                if self.media.web_shuffle {
                    self.shared.send_web(crate::shared::WebCmd::Shuffle { aumid: self.media.aumid.clone(), title: self.media.title.clone() });
                } else {
                    self.shared.send_media(MediaCmd::Shuffle(!self.media.shuffle));
                }
            }
            LHit::Card(Hit::Repeat) if self.media.can_repeat => {
                self.icons.kick(Hit::Repeat);
                if self.media.web_repeat {
                    self.shared.send_web(crate::shared::WebCmd::Repeat { aumid: self.media.aumid.clone(), title: self.media.title.clone() });
                } else {
                    self.shared.send_media(MediaCmd::Repeat((self.media.repeat + 1) % 3));
                }
            }
            LHit::Card(Hit::VolBtn) => {
                self.icons.kick(Hit::VolBtn);
                if let Some(v) = self.volume.as_mut() {
                    v.toggle_mute();
                }
            }
            LHit::Card(Hit::MixToggle) => self.set_mixer(!self.mixer_open),
            LHit::Card(Hit::MixMute(i)) => {
                if let Some((key, muted)) = self.mix_key(i as usize) {
                    self.set_mix(&key, None, Some(!muted));
                }
            }
            LHit::Card(Hit::MixDevice) => self.pick_output(),
            _ => {}
        }
        self.last_sig = None;
    }

    // ------------------------------------------------------------ tamanho pelas bordas

    /// Arrastando uma borda: o tamanho novo vale na hora (só aqui, sem gravar);
    /// as bordas opostas ficam paradas na tela.
    fn resize_to(&mut self, mut r: Resize) {
        let c = cursor_pos();
        let (dx, dy) = ((c.x - r.cursor0.x) as f32, (c.y - r.cursor0.y) as f32);
        if !r.moved && dx.abs() < 2.0 && dy.abs() < 2.0 {
            return;
        }
        r.moved = true;
        let mut w = r.card0.w;
        let mut h = r.card0.h;
        if r.edge & view::EDGE_R != 0 {
            w += dx;
        }
        if r.edge & view::EDGE_L != 0 {
            w -= dx;
        }
        if r.edge & view::EDGE_B != 0 {
            h += dy;
        }
        if r.edge & view::EDGE_T != 0 {
            h -= dy;
        }
        // Nunca maior que a área de trabalho do monitor.
        if let Some(m) = self.mon {
            w = w.min((m.work.right - m.work.left) as f32);
            h = h.min((m.work.bottom - m.work.top) as f32);
        }
        let (width, height) = view::size_for(&self.geo, &self.cfg.lyrics, w, h, self.scale);
        self.cfg.lyrics.width = width;
        self.cfg.lyrics.height = height;
        self.resize = Some(r);
        self.last_sig = None;
    }

    /// Soltou a borda: grava o tamanho. O lugar pronto continua se o painel
    /// ainda está nele; senão a janela fica onde está ("Livre").
    fn finish_resize(&mut self) {
        let Some(r) = self.resize.take() else { return };
        self.pressed = None;
        if !r.moved {
            return;
        }
        let (width, height) = (self.cfg.lyrics.width, self.cfg.lyrics.height);
        let c = self.geo.card;
        let card = RectF::new(self.pos.0 as f32 + c.x, self.pos.1 as f32 + c.y, c.w, c.h);
        let (_, mon) = self.monitor();
        let work = mon.work;
        let (ww, wh) = ((work.right - work.left) as f32, (work.bottom - work.top) as f32);
        let keep = self.grid_spot(&mon, self.lc().position, card.w, card.h).is_some_and(|(x, y)| (x - card.x).abs() < 3.0 && (y - card.y).abs() < 3.0);
        let free = (!keep).then(|| (((card.cx() - work.left as f32) / ww).clamp(0.0, 1.0), ((card.cy() - work.top as f32) / wh).clamp(0.0, 1.0)));
        log::info(&format!("letra: tamanho {width}x{height} (lugar {})", if keep { "pronto" } else { "livre" }));
        self.shared.update_config(|c| {
            c.lyrics.width = width;
            c.lyrics.height = height;
            if let Some((fx, fy)) = free {
                c.lyrics.position = Position::Free;
                c.lyrics.free_x = fx;
                c.lyrics.free_y = fy;
            }
        });
        self.last_sig = None;
    }

    // ------------------------------------------------------------ arrasto e guias

    fn drag_to(&mut self, mut d: Drag) {
        let c = cursor_pos();
        let (dx, dy) = (c.x - d.cursor0.x, c.y - d.cursor0.y);
        if !d.moved && dx.abs() < 4 && dy.abs() < 4 {
            return;
        }
        d.moved = true;
        let card = self.geo.card;
        let (mut px, mut py) = ((d.pos0.0 + dx) as f32 + card.x, (d.pos0.1 + dy) as f32 + card.y);
        let mons = monitors();
        let mi = mons.iter().position(|m| c.x >= m.rc.left && c.x < m.rc.right && c.y >= m.rc.top && c.y < m.rc.bottom).unwrap_or(d.mon);
        d.mon = mi;
        d.snap = None;
        if let Some(m) = mons.get(mi) {
            // Ímã: com o mouse em cima de um quadrado tracejado, a janela gruda
            // no lugar dele (vale do mesmo jeito para a janela alta, cujo canto
            // fica longe de onde se mira); fora deles, perto de um lugar pronto.
            let (cx, cy) = (c.x as f32, c.y as f32);
            let grip = 8.0 * self.dpi;
            let under = self.guide_slots(m).into_iter().find(|(_, r)| r.inset(-grip).contains(cx, cy)).map(|(p, _)| p);
            let reach = 40.0 * self.dpi;
            let near = || {
                Position::GRID
                    .iter()
                    .filter_map(|p| self.grid_spot(m, *p, card.w, card.h).map(|(x, y)| (*p, ((x - px).powi(2) + (y - py).powi(2)).sqrt())))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .filter(|(_, dist)| *dist < reach)
                    .map(|(p, _)| p)
            };
            if let Some(p) = under.or_else(near)
                && let Some((x, y)) = self.grid_spot(m, p, card.w, card.h)
            {
                (px, py) = (x, y);
                d.snap = Some((mi, p));
            }
            self.show_guides(mi, m, d.snap.map(|(_, p)| p));
        }
        let (x, y) = ((px - card.x).round() as i32, (py - card.y).round() as i32);
        self.pos = (x, y);
        // SAFETY: move a janela desta thread, só com números; as mensagens da mudança
        // caem no `wndproc`, que não alcança este `&mut self`.
        unsafe {
            let _ = SetWindowPos(self.hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
        self.drag = Some(d);
    }

    /// Mostra (ou atualiza) os nove lugares tracejados no monitor `m`, logo
    /// abaixo da janela; redesenha só quando muda o monitor ou o destaque.
    fn show_guides(&mut self, mi: usize, m: &Mon, snap: Option<Position>) {
        let card = self.geo.card;
        let key = (mi, snap, card.w as i32, card.h as i32);
        if self.guides.key == Some(key) && self.guides.shown {
            return;
        }
        self.guides.key = Some(key);
        let (w, h) = (m.rc.right - m.rc.left, m.rc.bottom - m.rc.top);
        Surface::ensure(&mut self.guides.surface, w, h);
        let accent = view::theme(&self.card_cfg, self.lc(), &self.colors, &self.media).accent;
        let slots: Vec<(RectF, &'static str, bool)> = self
            .guide_slots(m)
            .into_iter()
            .map(|(p, r)| {
                (
                    RectF::new((r.x - m.rc.left as f32).round(), (r.y - m.rc.top as f32).round(), r.w.round(), r.h.round()),
                    crate::i18n::tr(position_name(p)),
                    snap == Some(p),
                )
            })
            .collect();
        let radius = self.geo.radius.max(10.0 * self.dpi);
        let dpi = self.dpi;
        let mut tr = self.tr.take().unwrap_or_else(TextRenderer::new);
        tr.set_scale(dpi);
        if let Some(surf) = self.guides.surface.as_mut() {
            let mut cv = surf.canvas();
            cv.clear();
            view::draw_guides(&mut cv, &mut tr, &slots, accent, radius, dpi);
            surf.present_at(self.guides.hwnd, m.rc.left, m.rc.top as f32, 1.0);
        }
        // O texto da janela volta à escala dela no próximo quadro.
        self.tr = Some(tr);
        self.last_sig = None;
        if !self.guides.shown {
            self.guides.shown = true;
            // SAFETY: as duas janelas são desta thread e vivem até o `close`; se a das
            // guias não foi criada, o HWND nulo só dá erro. Nenhum ponteiro.
            unsafe {
                let _ = SetWindowPos(self.guides.hwnd, Some(self.hwnd), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                let _ = ShowWindow(self.guides.hwnd, SW_SHOWNOACTIVATE);
                // A janela da letra continua por cima das guias.
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    pub(super) fn hide_guides(&mut self) {
        if self.guides.shown {
            // SAFETY: janela das guias (ou nulo, que é erro), desta thread; o `guides_proc`
            // chamado na hora não tem estado.
            unsafe {
                let _ = ShowWindow(self.guides.hwnd, SW_HIDE);
            }
            self.guides.shown = false;
        }
        self.guides.surface = None;
        self.guides.key = None;
    }

    /// Soltou: grava o lugar pronto (se grudou) ou o lugar livre, e o monitor.
    fn drop_at(&mut self, d: Drag) {
        let mons = monitors();
        let Some(m) = mons.get(d.mon) else { return };
        let g = &self.geo;
        let (cx, cy) = (self.pos.0 as f32 + g.card.cx(), self.pos.1 as f32 + g.card.cy());
        let work = m.work;
        let fx = ((cx - work.left as f32) / (work.right - work.left).max(1) as f32).clamp(0.0, 1.0);
        let fy = ((cy - work.top as f32) / (work.bottom - work.top).max(1) as f32).clamp(0.0, 1.0);
        let mon = d.mon as i32;
        let snap = d.snap.map(|(_, p)| p);
        self.shared.update_config(|c| {
            c.lyrics.monitor = mon;
            match snap {
                Some(p) => c.lyrics.position = p,
                None => {
                    c.lyrics.position = Position::Free;
                    c.lyrics.free_x = fx;
                    c.lyrics.free_y = fy;
                }
            }
        });
    }
}
