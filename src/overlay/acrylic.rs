//! A superfície das janelas, o fundo acrílico e os cartões simples que o usam
//! ("A seguir" e o aviso de teclas).

use super::*;

// ---------------------------------------------------------------- superfície

/// DIB 32 bpp top-down selecionado em um DC de memória.
pub(crate) struct Surface {
    pub dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    w: i32,
    h: i32,
}

impl Surface {
    /// `None` se o Windows não criar, ou com um tamanho que não é de imagem.
    pub fn new(w: i32, h: i32) -> Option<Self> {
        // Um lado negativo viraria uma DIB de baixo para cima, e a conta das
        // fatias daria um tamanho absurdo.
        if w < 1 || h < 1 || w.checked_mul(h).is_none() {
            return None;
        }
        // SAFETY: `None` pede um DC compatível com a tela; nenhum ponteiro. O DC é
        // desta thread (o `Surface` guarda ponteiros crus, então não é `Send`).
        let dc = unsafe { CreateCompatibleDC(None) };
        if dc.is_invalid() {
            return None;
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        // SAFETY: `bmi` e `bits` são locais e só usados na chamada; 32 bpp sem paleta,
        // então o cabeçalho basta. Sem seção de arquivo (`None`, 0), a memória é do GDI
        // e dura até o DeleteObject do `bmp` (no Drop).
        let Ok(bmp) = (unsafe { CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) }) else {
            // SAFETY: `dc` foi criado acima, não tem bitmap nosso selecionado e não
            // é mais usado: a função volta já.
            let _ = unsafe { DeleteDC(dc) };
            return None;
        };
        if bits.is_null() {
            // SAFETY: os dois nasceram acima, o bitmap não foi selecionado e ninguém
            // mais os tem.
            unsafe {
                let _ = DeleteObject(bmp.into());
                let _ = DeleteDC(dc);
            }
            return None;
        }
        // SAFETY: `dc` e `bmp` acabaram de nascer nesta thread e passam juntos para o
        // `Surface`, cujo Drop devolve `old` antes de apagar os dois.
        let old = unsafe { SelectObject(dc, bmp.into()) };
        Some(Self { dc, bmp, old, bits: bits as *mut u32, w, h })
    }

    pub fn ensure(slot: &mut Option<Surface>, w: i32, h: i32) {
        if slot.as_ref().map(|s| (s.w, s.h)) != Some((w, h)) {
            *slot = Surface::new(w.max(1), h.max(1));
        }
    }

    /// O DC com a DIB selecionada, para um `BitBlt`. Quem **desenha** nele chama
    /// `GdiFlush` antes do próximo `canvas` ou `pixels`.
    pub fn dc(&self) -> HDC {
        self.dc
    }

    pub fn canvas(&mut self) -> Canvas<'_> {
        // SAFETY: `bits` é a DIB de `new` (que confere os lados e o ponteiro), w x h de
        // 32 bpp sem sobra por linha, alinhada, viva até o Drop; `w` e `h` são privados
        // e não mudam. O `&mut self` deixa um acesso só, e o contrato do `dc()` é de quem
        // desenha por GDI.
        let px = unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) };
        Canvas::new(self.w as usize, self.h as usize, px)
    }

    pub fn pixels(&self) -> &[u32] {
        // SAFETY: a mesma DIB de w x h u32 do `canvas`, presa ao `&self`. Só um BitBlt
        // no `dc` a escreveria por fora, e quem o faz (`capture_backdrop`, capturas de
        // teste) chama GdiFlush antes de vir aqui.
        unsafe { std::slice::from_raw_parts(self.bits, (self.w * self.h) as usize) }
    }

    /// Desloca o conteúdo `frac` (0..1) de pixel para baixo, misturando linhas
    /// vizinhas: o cartão desliza em subpixel em vez de andar aos saltos de 1 px.
    fn shift_down(&mut self, frac: f32) {
        let k = (frac.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
        if k == 0 {
            return;
        }
        let (w, h) = (self.w as usize, self.h as usize);
        // SAFETY: w * h u32 é o tamanho da DIB criada em `new` com estes lados; com
        // `&mut self` nenhum `Canvas` nem `pixels()` está vivo, e aqui só o Rust desenha.
        let px = unsafe { std::slice::from_raw_parts_mut(self.bits, w * h) };
        for y in (1..h).rev() {
            let (top, bot) = px.split_at_mut(y * w);
            let above = &top[(y - 1) * w..];
            for (d, &a) in bot[..w].iter_mut().zip(above) {
                if *d != 0 || a != 0 {
                    *d = render::lerp_px(*d, a, k);
                }
            }
        }
        for d in &mut px[..w] {
            *d = render::scale_px(*d, 255 - k);
        }
    }

    /// Mostra na posição (x, y) com y fracionário (desliza em subpixel).
    pub(crate) fn present_at(&mut self, hwnd: HWND, x: i32, y: f32, alpha: f32) {
        let yi = y.floor();
        self.shift_down(y - yi);
        self.present(hwnd, x, yi as i32, alpha);
    }

    /// Mostra só a área `dirty` (coordenadas da janela) do que mudou: o
    /// Windows copia só ela, não a janela inteira (as barras do card, ~30x
    /// por segundo, eram ~3 a 5 MB por quadro a 2x).
    pub(crate) fn present_part(&self, hwnd: HWND, x: i32, y: i32, alpha: f32, dirty: RECT) {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (alpha.clamp(0.0, 1.0) * 255.0) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let (pos, size, src) = (POINT { x, y }, SIZE { cx: self.w, cy: self.h }, POINT { x: 0, y: 0 });
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: std::mem::size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            pptDst: &pos,
            psize: &size,
            hdcSrc: self.dc,
            pptSrc: &src,
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: &dirty,
            ..Default::default()
        };
        // SAFETY: `info` aponta para locais desta função (pos, size, src, blend, dirty),
        // vivos na chamada, que copia o quadro antes de voltar; `size` é o da DIB do
        // `dc`, que o `&self` mantém. Um `hwnd` morto devolve falso.
        let shown = unsafe { UpdateLayeredWindowIndirect(hwnd, &info).as_bool() };
        if !shown {
            // Sem a área parcial (algum caso do Windows): a janela inteira.
            self.present(hwnd, x, y, alpha);
        }
    }

    /// Como `present_at`, mas só com a parte do lado de cá da linha `edge` da
    /// tela (acima dela com `above`; abaixo, sem): o cartão passa por trás da
    /// barra. Devolve quantas linhas do topo ficaram de fora (a janela começa
    /// nelas: o mouse soma isso para achar o ponto no cartão).
    pub(crate) fn present_clipped(&mut self, hwnd: HWND, x: i32, y: f32, alpha: f32, clip: Option<(i32, bool)>) -> i32 {
        let Some((edge, above)) = clip else {
            self.present_at(hwnd, x, y, alpha);
            return 0;
        };
        let yf = y.floor();
        self.shift_down(y - yf);
        let yi = yf as i32;
        let cut = (edge - yi).clamp(0, self.h);
        let (r0, r1) = if above { (0, cut) } else { (cut, self.h) };
        if r1 <= r0 {
            // Inteiro atrás da barra: a janela fica, sem nada à mostra.
            self.present(hwnd, x, yi, 0.0);
            return 0;
        }
        self.present_rows(hwnd, x, yi + r0, alpha, r0, r1 - r0);
        r0
    }

    /// `false`: o Windows recusou (o quadro não apareceu).
    pub(super) fn present(&self, hwnd: HWND, x: i32, y: i32, alpha: f32) -> bool {
        self.present_rows(hwnd, x, y, alpha, 0, self.h)
    }

    /// Mostra as linhas `row0..row0 + rows` da superfície com o topo em (x, y).
    fn present_rows(&self, hwnd: HWND, x: i32, y: i32, alpha: f32, row0: i32, rows: i32) -> bool {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (alpha.clamp(0.0, 1.0) * 255.0) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let pos = POINT { x, y };
        let size = SIZE { cx: self.w, cy: rows.clamp(1, self.h) };
        let src = POINT { x: 0, y: row0.clamp(0, self.h - 1) };
        // SAFETY: os ponteiros são de locais, lidos só na chamada; o `dc` vive com o
        // `&self` e a origem fora dele é erro, não leitura além. Janela que já não
        // existe também é só erro (o teste `present_diz_se_apareceu` confere).
        unsafe { UpdateLayeredWindow(hwnd, None, Some(&pos), Some(&size), Some(self.dc), Some(&src), COLORREF(0), Some(&blend), ULW_ALPHA).is_ok() }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: o `Surface` é o único dono de `dc` e `bmp` e cai uma vez, na thread
        // que os criou (não é `Send`). `old` volta ao DC antes, para o bitmap poder ser
        // apagado; as fatias de `bits` são presas a `self` e já acabaram.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// Fundo acrílico de uma janela: o que está atrás do cartão, já desfocado.
pub(super) struct Backdrop {
    /// Retângulo do cartão na tela (x, y, w, h) e desfoque usados na captura.
    key: (i32, i32, i32, i32, i32),
    img: Option<Arc<Image>>,
}

/// Captura a tela em volta de `rect` (com folga para o desfoque) e monta o
/// fundo acrílico. Feita com a nossa janela escondida, então só pega o que está
/// atrás dela.
pub(crate) fn capture_backdrop((x, y, w, h): (i32, i32, i32, i32), blur: f32) -> Option<Image> {
    let margin = (blur * 1.2).ceil() as i32 + 2;
    // SAFETY: índices constantes de GetSystemMetrics; só devolve números.
    let (vx, vy, vw, vh) = unsafe {
        (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN))
    };
    let (x0, y0) = ((x - margin).max(vx), (y - margin).max(vy));
    let (x1, y1) = ((x + w + margin).min(vx + vw), (y + h + margin).min(vy + vh));
    if x1 - x0 < 2 || y1 - y0 < 2 {
        return None;
    }
    let surf = Surface::new(x1 - x0, y1 - y0)?;
    // SAFETY: o DC da tela é pego e solto aqui, na mesma thread, em todo caminho depois
    // de conferido. `surf` tem o tamanho copiado e é desta função; o GdiFlush termina a
    // cópia antes de `pixels()` ler os bits.
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return None;
        }
        let ok = BitBlt(surf.dc, 0, 0, x1 - x0, y1 - y0, Some(screen), x0, y0, SRCCOPY).is_ok();
        ReleaseDC(None, screen);
        let _ = GdiFlush();
        if !ok {
            return None;
        }
    }
    let rect = RectF::new((x - x0) as f32, (y - y0) as f32, w as f32, h as f32);
    Some(render::acrylic_backdrop(surf.pixels(), surf.w as usize, surf.h as usize, rect, blur))
}

impl Layer {
    pub(super) fn new(hwnd: HWND) -> Self {
        Self { hwnd, surface: None, shown: false, backdrop: None, moved_at: None }
    }

    pub(super) fn hide(&mut self) {
        if self.shown {
            // SAFETY: janela criada em `run`, nesta thread. As mensagens que saem daqui
            // reentram num procedimento que só toca os `thread_local`, nunca neste `Layer`.
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.shown = false;
            self.surface = None;
            self.backdrop = None;
        }
    }

    /// Fundo acrílico para o cartão em `rect` (tela). Capturado antes de a
    /// janela aparecer. Se o cartão mudar de lugar com a janela visível (ajuste
    /// ao vivo nas configurações), espera parar de mexer e, se `may_hide`,
    /// esconde a janela por um quadro para capturar de novo.
    pub(super) fn backdrop(&mut self, rect: (i32, i32, i32, i32), blur: f32, now: Instant, may_hide: bool) -> Option<Arc<Image>> {
        let key = (rect.0, rect.1, rect.2, rect.3, blur.round() as i32);
        let old = self.backdrop.as_ref().and_then(|b| b.img.clone());
        if self.backdrop.as_ref().is_some_and(|b| b.key == key) {
            self.moved_at = None;
            return old;
        }
        if self.shown {
            let since = *self.moved_at.get_or_insert(now);
            if !may_hide || now - since < Duration::from_millis(250) {
                return old;
            }
            self.hide();
            // SAFETY: sem argumentos; só espera o próximo quadro do DWM (ou devolve
            // erro sem composição).
            unsafe {
                let _ = DwmFlush();
            }
        }
        self.moved_at = None;
        let img = capture_backdrop(rect, blur).map(Arc::new);
        self.backdrop = Some(Backdrop { key, img: img.clone() });
        img
    }

    pub(super) fn show(&mut self, activate: bool) {
        if !self.shown {
            // SAFETY: a janela é desta thread e só é destruída no fim de `run`. Ativar
            // chama o `flyout_proc` na hora, que só empilha em EVENTS (livre no quadro:
            // `process_input` tira a lista antes de tratar).
            unsafe {
                if activate {
                    let _ = ShowWindow(self.hwnd, SW_SHOW);
                    let _ = SetForegroundWindow(self.hwnd);
                } else {
                    let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                }
            }
            self.shown = true;
        }
    }
}

impl Overlay {
    pub(super) fn update_osd(&mut self, now: Instant, placement: Option<Placement>) -> bool {
        let Some(start) = self.osd_start else { return false };
        let t = (now - start).as_secs_f32();
        let secs = self.cfg.osd_duration as f32 / 10.0;
        let Some(p) = placement.filter(|_| t < secs) else {
            self.osd_start = None;
            self.osd.hide();
            return false;
        };
        let s = p.scale;
        let (w, h) = ui::osd_size(s, &self.cfg);
        let e = if t < 0.3 {
            ui::ease_enter(t / 0.3)
        } else if t > secs - 0.22 {
            1.0 - ui::ease_exit((t - (secs - 0.22)) / 0.22)
        } else {
            1.0
        };
        let m = ui::SHADOW_MARGIN * s;
        let gap = (12.0 * s) as i32;
        let (wi, hi, mi) = (w as i32, h as i32, m as i32);
        let center_x = (p.mon_left + p.mon_right) / 2 - wi / 2;
        // Posição final e de que lado o aviso entra (+1: de baixo, -1: de cima).
        let (x, y, dir) = match self.cfg.osd_position {
            OsdPosition::Bottom if p.taskbar_bottom_edge => (center_x, p.taskbar_top - hi + mi - (20.0 * s) as i32, 1),
            OsdPosition::Bottom => (center_x, p.mon_bottom - hi + mi - (60.0 * s) as i32, 1),
            OsdPosition::Center => (center_x, (p.mon_top + p.mon_bottom) / 2 - hi / 2, 1),
            OsdPosition::Top => (center_x, p.mon_top + (40.0 * s) as i32 - mi, -1),
            OsdPosition::AbovePlayer => {
                let x = p.x + p.w / 2 - wi / 2;
                if p.taskbar_bottom_edge { (x, p.taskbar_top - hi + mi - gap, 1) } else { (x, p.y + p.h + gap - mi, -1) }
            }
        };
        // Ajuste fino do usuário; nunca sai do monitor.
        let x = (x + (self.cfg.osd_offset_x as f32 * s) as i32).clamp(p.mon_left - mi, p.mon_right - wi + mi);
        let y = (y + (self.cfg.osd_offset_y as f32 * s) as i32).clamp(p.mon_top - mi, p.mon_bottom - hi + mi);
        let (slide, zoom) = match self.cfg.osd_anim {
            OsdAnim::Slide => ((1.0 - e) * 18.0 * s, 1.0),
            OsdAnim::Zoom => (0.0, 0.88 + 0.12 * e),
            OsdAnim::Fade => (0.0, 1.0),
        };

        // Acrílico: o que está atrás do cartão na posição final.
        let backdrop = if ui::osd_wants_backdrop(&self.cfg) {
            let (cw, ch) = ui::osd_card(s, &self.cfg);
            self.osd.backdrop((x + mi, y + mi, cw.round() as i32, ch.round() as i32), ui::osd_blur_px(&self.cfg, s), now, true)
        } else {
            None
        };

        self.text.set_scale(s);
        Surface::ensure(&mut self.osd.surface, w as i32, h as i32);
        let Some(mut surf) = self.osd.surface.take() else { return true };
        {
            let th = ui::osd_theme(&self.cfg, &self.colors);
            let (name, num, on) = self.osd_key;
            if zoom < 0.999 {
                // Zoom: desenha em tamanho normal e reduz a partir do centro.
                let (sw, sh) = (surf.w as usize, surf.h as usize);
                let mut px = std::mem::take(&mut self.osd_tmp);
                px.clear();
                px.resize(sw * sh, 0);
                ui::draw_osd(
                    &mut DrawCtx { cv: &mut Canvas::new(sw, sh, &mut px), tr: &mut self.text, s },
                    &ui::OsdFrame { cfg: &self.cfg, colors: &self.colors, th: &th, key: name, num, on, t, backdrop: backdrop.as_deref() },
                );
                let img = Image::plain(sw, sh, px);
                let (zw, zh) = (sw as f32 * zoom, sh as f32 * zoom);
                let mut cv = surf.canvas();
                cv.clear();
                cv.draw_image(RectF::new((sw as f32 - zw) / 2.0, (sh as f32 - zh) / 2.0, zw, zh), &img, 0.0, 1.0);
                self.osd_tmp = img.px;
            } else {
                let mut cv = surf.canvas();
                cv.clear();
                ui::draw_osd(
                    &mut DrawCtx { cv: &mut cv, tr: &mut self.text, s },
                    &ui::OsdFrame { cfg: &self.cfg, colors: &self.colors, th: &th, key: name, num, on, t, backdrop: backdrop.as_deref() },
                );
            }
        }
        surf.present_at(self.osd.hwnd, x, y as f32 + dir as f32 * slide, e);
        self.osd.surface = Some(surf);
        self.osd.show(false);
        true
    }

    // ------------------------------------------------------------ "A seguir"

    pub(super) fn start_popup(&mut self, now: Instant) {
        self.popup_start = Some(now);
        self.popup_pos = None;
        self.popup.hide();
    }

    /// Onde o "A seguir" fica: acima da música na barra ou, com o card aberto,
    /// empilhado acima (ou abaixo, com a barra no topo) dele. Devolve (x, y,
    /// sentido, borda): ao deslizar, ele sai de trás da barra ou do card.
    fn popup_home(&self, p: &Placement, w: f32, h: f32) -> (i32, i32, i32, i32) {
        let s = p.scale;
        let m = ui::SHADOW_MARGIN * s;
        let gap = 10.0 * s;
        let wl = WLayout::build_for(s, p.h as f32, &self.cfg, self.panel, self.viz, self.bar_launchers(), self.bar_toggles());
        let anchor = p.x + wl.art.map(|a| a.x as i32).unwrap_or(0) - m as i32 - (6.0 * s) as i32;
        let x = anchor.clamp(p.mon_left - m as i32 + (8.0 * s) as i32, p.mon_right - w as i32 + m as i32 - (8.0 * s) as i32);
        let (y, dir, edge) = match (self.flyout_box, p.taskbar_bottom_edge) {
            (Some((_, fy, _, _)), true) => ((fy as f32 + m - gap - (h - m)) as i32, 1, fy + m as i32),
            (Some((_, fy, _, fh)), false) => ((fy as f32 + fh as f32 - m + gap - m) as i32, -1, fy + fh - m as i32),
            (None, true) => (p.taskbar_top - (h - m) as i32 - gap as i32, 1, bar_edge(p)),
            (None, false) => (p.y + p.h + gap as i32 - m as i32, -1, bar_edge(p)),
        };
        let y = y.clamp(p.mon_top - m as i32, p.mon_bottom - h as i32 + m as i32);
        (x, y, dir, edge)
    }

    pub(super) fn update_popup(&mut self, now: Instant, placement: Option<Placement>) -> bool {
        let Some(start) = self.popup_start else {
            // Dispensado (ex.: o card foi aberto): some na hora, sem ficar congelado.
            self.popup.hide();
            return false;
        };
        let total = self.cfg.popup_secs.max(2) as f32 + 0.5;
        let t = (now - start).as_secs_f32();
        let Some(p) = placement.filter(|_| t < total) else {
            self.popup_start = None;
            self.popup_pos = None;
            self.popup_tmp = Vec::new();
            ui::forget_layers(ui::LayerTag::UpNext);
            self.popup.hide();
            return false;
        };
        let s = p.scale;
        let (w, h) = ui::upnext_size(s);
        // A posição é fixada quando o cartão aparece (não pula se o card fechar).
        let (x, y, dir, edge) = match self.popup_pos {
            Some(v) => v,
            None => {
                let v = self.popup_home(&p, w, h);
                self.popup_pos = Some(v);
                v
            }
        };
        // Entra e sai no estilo do card (o "Suave" com o ritmo de sempre dele).
        let body = ui::upnext_card(s);
        let below = dir > 0;
        let travel = travel_to(edge, below, y as f32 + body.y, y as f32 + body.bottom(), s);
        let pose = card_motion::timed_pose(self.cfg.card_anim, self.cfg.anim_speed, Which::UpNext, t, total, Ctx { bar_below: below, travel });
        let backdrop = if ui::card_wants_backdrop(&self.cfg) {
            let c = ui::upnext_card(s);
            let rect = (x + c.x.round() as i32, y + c.y.round() as i32, c.w.round() as i32, c.h.round() as i32);
            self.popup.backdrop(rect, ui::glass_blur_px(&self.cfg, s), now, false)
        } else {
            None
        };

        self.text.set_scale(s);
        Surface::ensure(&mut self.popup.surface, w as i32, h as i32);
        let Some(mut surf) = self.popup.surface.take() else { return true };
        {
            let th = ui::card_theme(&self.cfg, &self.colors, &self.media);
            let (cfg, colors, media) = (&self.cfg, &self.colors, &self.media);
            let draw = |cv: &mut Canvas, tr: &mut TextRenderer| {
                ui::draw_upnext(&mut DrawCtx { cv, tr, s }, &ui::UpNextFrame { cfg, colors, media, th: &th, t, total, backdrop: backdrop.as_deref() })
            };
            if pose.transforms() {
                let wl = WLayout::build_for(s, p.h as f32, cfg, self.panel, self.viz, self.bar_launchers(), self.bar_toggles());
                let art_cx = p.x as f32 + wl.art.map(|a| a.cx()).unwrap_or(p.w as f32 / 2.0);
                let st = Stage { body, radius: cfg.corners.radius() * s, anchor_x: art_cx - x as f32, bar_below: below, accent: th.accent, s };
                let mut tmp = std::mem::take(&mut self.popup_tmp);
                posed(&mut surf, &mut tmp, &st, &pose, |cv| draw(cv, &mut self.text));
                self.popup_tmp = tmp;
            } else {
                self.popup_tmp = Vec::new();
                let mut cv = surf.canvas();
                cv.clear();
                draw(&mut cv, &mut self.text);
            }
        }
        // Atrás da barra ou do card só passa quem desliza; o mouse não pega
        // neste cartão, então o recorte do topo não importa aqui.
        let clip = pose.clip.then_some((edge, below));
        surf.present_clipped(self.popup.hwnd, x, y as f32 + pose.dy * s, pose.alpha, clip);
        self.popup.surface = Some(surf);
        self.popup.show(false);
        true
    }
}

/// Borda da barra de tarefas do lado dos cartões (y da tela): o topo dela,
/// com a barra embaixo; a base, com ela no topo.
pub(super) fn bar_edge(p: &Placement) -> i32 {
    if p.taskbar_bottom_edge {
        p.taskbar_top
    } else {
        // O widget fica 4 px (lógicos) para dentro da borda de baixo da barra.
        p.y + p.h + (4.0 * p.scale).round() as i32
    }
}

/// Quanto (px lógicos) um cartão parado com o corpo em `top..bottom` (y da
/// tela) anda até sumir inteiro atrás de `edge`.
pub(super) fn travel_to(edge: i32, below: bool, top: f32, bottom: f32, s: f32) -> f32 {
    (if below { edge as f32 - top } else { bottom - edge as f32 }).max(0.0) / s
}

/// Desenha um cartão com a escala e o brilho da pose na superfície: `draw`
/// desenha o cartão parado em `tmp` (reaproveitado durante a animação), que
/// é composto com a pose. Posição, recorte e opacidade ficam com a janela.
pub(super) fn posed(surf: &mut Surface, tmp: &mut Vec<u32>, st: &Stage, pose: &Pose, draw: impl FnOnce(&mut Canvas)) {
    let (w, h) = (surf.w as usize, surf.h as usize);
    let mut px = std::mem::take(tmp);
    px.clear();
    px.resize(w * h, 0);
    draw(&mut Canvas::new(w, h, &mut px));
    let img = Image::plain(w, h, px);
    let mut cv = surf.canvas();
    cv.clear();
    anim::draw_posed(&mut cv, &img, 0.0, 0.0, st, &Pose { dy: 0.0, alpha: 1.0, clip: false, ..*pose }, None);
    *tmp = img.px;
}

#[cfg(test)]
mod present_cost {
    /// Mostrar a janela do card inteira contra só a área das barras (2x, card
    /// com o mixer aberto), numa janela fora da tela.
    /// `cargo test --release present_cost -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn present_cost() {
        use windows::Win32::Foundation::RECT;
        use windows::Win32::UI::WindowsAndMessaging::*;
        use windows::core::w;
        let (w, h) = (848, 1164);
        // SAFETY: classe do sistema ("STATIC") e textos `w!` estáticos, sem dado de
        // criação; a janela é desta thread e destruída no fim do teste.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("teste"),
                WS_POPUP,
                -6000,
                -6000,
                w,
                h,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        // SAFETY: `hwnd` foi criada na linha de cima, nesta thread.
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        let mut surf = super::Surface::new(w, h).unwrap();
        {
            let mut cv = surf.canvas();
            cv.fill_rrect(crate::render::Edges { x0: 0.0, y0: 0.0, x1: w as f32, y1: h as f32 }, 24.0, 0.95, [0.2, 0.1, 0.3]);
        }
        let dirty = RECT { left: 700, top: 60, right: 768, bottom: 110 };
        let n = 300;
        let cpu = || {
            let mut c = windows::Win32::Foundation::FILETIME::default();
            let (mut a, mut b, mut k, mut u) = (c, c, c, c);
            // SAFETY: GetCurrentThread é um pseudo-handle que sempre vale na própria
            // thread; os quatro FILETIME são locais e distintos.
            let _ = unsafe {
                windows::Win32::System::Threading::GetThreadTimes(windows::Win32::System::Threading::GetCurrentThread(), &mut a, &mut b, &mut k, &mut u)
            };
            c = k;
            ((c.dwHighDateTime as u64) << 32 | c.dwLowDateTime as u64) + ((u.dwHighDateTime as u64) << 32 | u.dwLowDateTime as u64)
        };
        surf.present(hwnd, -6000, -6000, 1.0);
        let (t, c0) = (std::time::Instant::now(), cpu());
        for _ in 0..n {
            surf.present(hwnd, -6000, -6000, 1.0);
        }
        let (full, full_cpu) = (t.elapsed().as_secs_f64() * 1000.0 / n as f64, (cpu() - c0) as f64 / 10_000.0 / n as f64);
        let (t, c0) = (std::time::Instant::now(), cpu());
        for _ in 0..n {
            surf.present_part(hwnd, -6000, -6000, 1.0, dirty);
        }
        let (part, part_cpu) = (t.elapsed().as_secs_f64() * 1000.0 / n as f64, (cpu() - c0) as f64 / 10_000.0 / n as f64);
        // SAFETY: a mesma janela do começo do teste, desta thread, destruída uma vez;
        // os `present` já voltaram e não guardam nada dela.
        let _ = unsafe { DestroyWindow(hwnd) };
        println!("janela {w}x{h}: inteira {full:.3} ms (CPU {full_cpu:.3} ms); só as barras {part:.3} ms (CPU {part_cpu:.3} ms)");
        println!("a 30 quadros/s: inteira {:.1}% de um núcleo; só as barras {:.2}%", full_cpu * 30.0 / 10.0, part_cpu * 30.0 / 10.0);
    }
}

#[cfg(test)]
mod tests {
    /// O `present` diz quando o quadro não apareceu (é o que segura a
    /// assinatura do widget): uma janela que não existe, e uma em camadas.
    #[test]
    fn superficie_so_com_tamanho_de_imagem() {
        use super::*;
        for (w, h) in [(0, 8), (8, 0), (-8, 8), (8, -8), (i32::MAX, 2), (65536, 65536)] {
            assert!(Surface::new(w, h).is_none(), "{w}x{h}");
        }
        assert_eq!(Surface::new(3, 5).unwrap().pixels().len(), 15);
    }

    #[test]
    fn present_diz_se_apareceu() {
        use super::*;
        let s = Surface::new(8, 8).unwrap();
        assert!(!s.present(HWND(std::ptr::null_mut()), 0, 0, 1.0), "sem janela");
        let h = create_window(Class::Test).unwrap();
        assert!(s.present(h, -6000, -6000, 1.0));
        // SAFETY: `h` foi criada por este teste, nesta thread, e só é destruída aqui; o
        // `present` seguinte usa o handle morto de propósito, o que é só erro da API.
        unsafe {
            let _ = DestroyWindow(h);
        }
        assert!(!s.present(h, -6000, -6000, 1.0), "janela destruída");
    }
}
