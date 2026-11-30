//! A prévia (palco) ao lado das opções e as demonstrações dela.

use super::*;

/// Quanto tempo a prévia anima sozinha depois de uma mudança (as animações
/// em laço, como o "A seguir" e o aviso de teclas, param depois disso:
/// janela parada = 0% de CPU).
pub(super) const PREVIEW_AWAKE: std::time::Duration = std::time::Duration::from_secs(8);

impl Ui {
    pub(super) fn colors(&mut self, palette: Palette) -> Colors {
        if self.colors.as_ref().map(|c| c.0) != Some(palette) {
            self.colors = Some((palette, system::colors(palette)));
        }
        self.colors.as_ref().map(|c| c.1.clone()).unwrap_or_else(|| system::colors(palette))
    }

    pub(super) fn preview_media(&self) -> MediaInfo {
        // Capturas de tela/demonstração: sempre a música de exemplo.
        if std::env::var_os("TV_DEMO_MEDIA").is_some() {
            return ui::sample_media();
        }
        let m = self.shared.media.lock().unwrap().clone();
        if m.present() { m } else { ui::sample_media() }
    }

    /// Card da prévia, com os atalhos dos apps de música desta máquina.
    pub(super) fn preview_card(&self, s: f32, cfg: &Config) -> ui::CLayout {
        let n = if cfg.card_launchers && cfg.launcher_place.card() { self.shown_launchers(cfg).len() } else { 0 };
        ui::CLayout::build(s, cfg, true).with_launchers(n, s).with_mixer(cfg.card_mixer.then_some(0), 0.0, 0.0, crate::shared::MIXER_ROWS, s)
    }

    /// Atalhos à mostra, na ordem escolhida.
    fn shown_launchers(&self, cfg: &Config) -> Vec<crate::shared::Launcher> {
        let found = self.shared.launchers.lock().unwrap().clone();
        crate::launchers::shown(&found, cfg)
    }

    /// Quantos atalhos vão dentro do widget da barra.
    pub(super) fn bar_launchers(&self, cfg: &Config) -> usize {
        if cfg.card_launchers && cfg.launcher_place.taskbar() { self.shown_launchers(cfg).len() } else { 0 }
    }

    /// A música do player está pausada: na barra, o indicador, as barras e o
    /// tempo ficam parados, e a prévia também (sem redesenhar à toa).
    fn media_paused(&self) -> bool {
        if std::env::var_os("TV_DEMO_MEDIA").is_some() {
            return false;
        }
        let m = self.shared.media.lock().unwrap();
        m.present() && m.pos_at.is_some() && !m.playing
    }

    /// A prévia volta a animar (do ponto em que parou) por mais `PREVIEW_AWAKE`.
    pub(super) fn wake_preview(&mut self) {
        self.awake_until = Instant::now() + PREVIEW_AWAKE;
        if let Some(t) = self.frozen_t.take() {
            self.t0 = crate::clock::back(Instant::now(), crate::clock::secs_f32(t));
        }
    }

    /// A prévia está num quadro bom para ficar parada (o componente inteiro à
    /// vista, sem estar entrando, saindo ou trocando de linha)?
    fn preview_at_rest(&self, preview: Preview, cfg: &Config, t: f32) -> bool {
        match preview {
            Preview::UpNext => {
                let total = cfg.popup_secs as f32 + 0.5;
                let tt = t % (total + 1.2);
                tt > 0.9 && tt < total - 1.0
            }
            Preview::LockKeys => {
                let n = cfg.caps_lock_osd as usize + cfg.num_lock_osd as usize;
                osd_phase(cfg, t, n).is_none_or(|(_, _, _, e)| e >= 1.0)
            }
            Preview::Lyrics => t % 2.4 > 0.4,
            _ => true,
        }
    }

    /// Prévia que o palco mostra agora.
    fn current_preview(&mut self) -> Preview {
        self.view().preview
    }

    /// Passado o tempo acordada, a prévia para no próximo quadro de repouso.
    pub(super) fn settle_preview(&mut self) {
        if self.frozen_t.is_some() || Instant::now() < self.awake_until || self.demo_key().is_some() || self.icons.running() {
            return;
        }
        let cfg = self.cfg();
        let t = self.t0.elapsed().as_secs_f32();
        let preview = self.current_preview();
        if self.preview_at_rest(preview, &cfg, t) {
            self.frozen_t = Some(t);
        }
    }

    /// Demonstração em andamento na prévia (a opção que acabou de mudar).
    fn demo_key(&self) -> Option<Key> {
        let cfg = self.cfg();
        self.demo.filter(|(k, t)| t.elapsed().as_secs_f32() < demo_secs(*k, &cfg)).map(|(k, _)| k)
    }

    /// Começa a demonstração de uma opção cujo efeito só aparece num momento
    /// (troca de música, ícones animados, sem música, player sem aleatório,
    /// título longo, animação do card, barrinha da letra, tela cheia).
    pub(super) fn start_demo(&mut self, key: Key) {
        use lyrics_page::LK;
        let cfg = self.cfg();
        let on = match key {
            Key::AlwaysShow | Key::CardShuffle | Key::Marquee | Key::TitleWidth | Key::Lyrics(LK::Locked) => true,
            Key::TrackAnim => cfg.track_anim,
            Key::IconAnim => cfg.icon_anim,
            Key::CardAnim | Key::AnimSpeed => cfg.card_anim != CardAnim::None,
            Key::Lyrics(LK::AnimatedBg) => cfg.lyrics.animated_bg,
            _ => false,
        };
        if !on {
            return;
        }
        self.demo = Some((key, Instant::now()));
        self.wake_preview();
        if key == Key::IconAnim {
            for h in [ui::Hit::Shuffle, ui::Hit::Prev, ui::Hit::Play, ui::Hit::Next, ui::Hit::Repeat, ui::Hit::VolBtn] {
                self.icons.kick(h);
            }
        }
    }

    /// O que a prévia mostra: tocando (0), pausado (1) ou sem música (2). Segue
    /// o player até um clique nos botões da prévia; "Sempre visível" acabado de
    /// mudar mostra um instante sem música. Card e "A seguir" não têm "sem música".
    pub(super) fn play_state_for(&self, preview: Preview) -> u8 {
        let st = if self.demo_key() == Some(Key::AlwaysShow) {
            2
        } else {
            match self.pv_play {
                Some(p) => p,
                None if self.media_paused() => 1,
                None => 0,
            }
        };
        if st == 2 && !matches!(preview, Preview::Widget | Preview::Visualizer) { 0 } else { st }
    }

    /// Windows claro na prévia (botão "Claro/Escuro" dela ou o do sistema).
    pub(super) fn preview_light(&mut self, cfg: &Config) -> bool {
        match self.pv_light {
            Some(l) => l,
            None => self.colors(cfg.palette).light_taskbar,
        }
    }

    /// Papel de parede escuro na prévia.
    pub(super) fn wall_dark(&self) -> bool {
        self.pv_light.map(|l| !l).unwrap_or(self.dark)
    }

    /// Quadros por segundo que a prévia precisa (0 = parada).
    pub(super) fn hero_fps(&mut self, cfg: &Config) -> f32 {
        let preview = self.current_preview();
        if self.demo_key().is_some() || self.icons.running() {
            return 30.0;
        }
        if self.frozen_t.is_some() {
            return 0.0;
        }
        let st = self.play_state_for(preview);
        let widget = if st != 0 {
            0.0
        } else if cfg.marquee || cfg.playing_indicator || cfg.show_visualizer {
            30.0
        } else if cfg.taskbar_progress || cfg.second_line == SecondLine::Time {
            2.0
        } else {
            0.0
        };
        match preview {
            Preview::UpNext if cfg.next_track_popup => 30.0,
            Preview::LockKeys if cfg.caps_lock_osd || cfg.num_lock_osd => 30.0,
            Preview::UpNext | Preview::LockKeys => 0.0,
            Preview::Widget | Preview::Visualizer => widget,
            Preview::Card if st == 0 => 2.0,
            Preview::Overview if st == 0 => widget.max(2.0),
            Preview::Lyrics if cfg.lyrics.show => 30.0,
            Preview::Card | Preview::Overview | Preview::Lyrics | Preview::None => 0.0,
        }
    }
}

// ---------------------------------------------------------------- prévia (palco)

/// O Windows que a prévia imita: barra clara e papel de parede escuro.
#[derive(Clone, Copy)]
pub(super) struct Wall {
    pub light_tb: bool,
    pub dark: bool,
}

/// Onde fica o card da prévia: o canto (x, y) (coordenadas da prévia, com a
/// margem da sombra) e a linha da barra, de onde ele sai.
#[derive(Clone, Copy)]
struct CardSpot {
    x: f32,
    y: f32,
    line: f32,
}

impl Ui {
    /// Fundo fixo da prévia: o fundo da janela em volta, a moldura do palco,
    /// o "papel de parede" e, nas prévias do widget, a barra de tarefas.
    pub(super) fn hero_static(&mut self, cv: &mut Canvas, stage: RectF, inner: RectF, preview: Preview, wall: Wall, sp: f32) {
        let Wall { light_tb, dark } = wall;
        let s = self.scale;
        let sk = self.skin();
        let (_, radius) = sk.stage_frame(cv, stage);
        // Papel de parede: degradê com manchas de luz bem suaves (soma de
        // gaussianas, com um pontilhado fino para não virar degraus).
        let muted = sk.look() == Look::Estudio;
        let (x0, y0) = (inner.x, inner.y);
        let blobs: [(f32, f32, f32, f32, Rgb, f32); 4] = [
            (0.82, 0.22, 0.34, 0.30, [0.55, 0.30, 0.95], 0.60),
            (0.22, 0.58, 0.30, 0.26, [0.95, 0.40, 0.62], 0.45),
            (0.86, 0.70, 0.22, 0.20, [0.25, 0.55, 1.0], 0.45),
            (0.42, 0.12, 0.20, 0.14, [1.0, 0.70, 0.40], 0.22),
        ];
        let k = if muted { 0.32 } else { 1.0 };
        let (a, b): (Rgb, Rgb) = match (dark, muted) {
            (true, true) => ([0.08, 0.085, 0.11], [0.13, 0.11, 0.16]),
            (true, false) => ([0.035, 0.05, 0.16], [0.14, 0.07, 0.27]),
            (false, _) => ([0.62, 0.74, 0.96], [0.86, 0.80, 0.98]),
        };
        // "Janelas" bem desfocadas nas prévias com acrílico (para o desfoque ter o que mostrar).
        let glassy = matches!(preview, Preview::Card | Preview::UpNext | Preview::LockKeys | Preview::Overview | Preview::Lyrics);
        let (w, h) = (inner.w.max(1.0), inner.h.max(1.0));
        cv.fill_rrect_ca(inner.x, inner.y, inner.right(), inner.bottom(), radius, |x, y| {
            let u = ((x - x0) / w).clamp(0.0, 1.0);
            let v = ((y - y0) / h).clamp(0.0, 1.0);
            let mut c = lerp3(a, b, (u * 0.55 + v * 0.45).clamp(0.0, 1.0));
            for (bu, bv, rx, ry, col, al) in blobs {
                let d = ((u - bu) / rx).powi(2) + ((v - bv) / ry).powi(2);
                c = lerp3(c, col, (-d).exp() * al * k * if dark { 1.0 } else { 0.55 });
            }
            if glassy {
                // Retângulos de cor de bordas macias (janelas atrás do vidro).
                for (cx, cy, rw, rh, col) in [
                    (0.30f32, 0.42f32, 0.14f32, 0.20f32, [0.98, 0.45, 0.55]),
                    (0.66, 0.30, 0.12, 0.16, [1.0, 0.78, 0.35]),
                    (0.58, 0.68, 0.16, 0.14, [0.30, 0.80, 0.95]),
                ] {
                    let dx = ((u - cx).abs() - rw).max(0.0) / 0.09;
                    let dy = ((v - cy).abs() - rh).max(0.0) / 0.09;
                    c = lerp3(c, col, (-(dx * dx + dy * dy)).exp() * 0.16 * k);
                }
            }
            let mut hh = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
            hh ^= hh >> 15;
            hh = hh.wrapping_mul(0x2C1B_3C6D);
            hh ^= hh >> 12;
            let n = ((hh & 0xffff) as f32 / 65535.0 - 0.5) * (3.0 / 255.0);
            ([c[0] + n, c[1] + n, c[2] + n], 1.0)
        });
        let label: Rgb = if dark { [1.0; 3] } else { [0.05, 0.06, 0.12] };
        self.label(cv, tr("PRÉVIA"), RectF::new(inner.x + 16.0 * s, inner.y + 15.0 * s, 200.0 * s, 16.0 * s), Ink { font: Font::Label, c: label, a: 0.7 });

        if matches!(preview, Preview::Widget | Preview::Visualizer | Preview::Overview) {
            let bh = 48.0 * sp;
            let bar = RectF::new(inner.x, inner.bottom() - bh, inner.w, bh);
            let bar_c: Rgb = if light_tb { [0.93, 0.93, 0.94] } else { [0.11, 0.11, 0.12] };
            cv.fill_rrect_ca(bar.x, bar.y, bar.right(), bar.bottom(), radius, |_, y| (bar_c, if y < bar.y + radius { 0.0 } else { 0.95 }));
            cv.fill_rrect(Edges { x0: bar.x, y0: bar.y, x1: bar.right(), y1: bar.y + radius.min(bh) }, 0.0, 0.95, bar_c);
            cv.fill_rrect(Edges { x0: bar.x, y0: bar.y, x1: bar.right(), y1: bar.y + s }, 0.0, 0.12, if light_tb { [0.0; 3] } else { [1.0; 3] });
            // Ícones no meio, como na barra do Windows 11 (o widget fica ao lado
            // do relógio ou no canto esquerdo).
            let icon_c: Rgb = if light_tb { [0.2; 3] } else { [0.85; 3] };
            let ix0 = bar.cx() - (4.0 * 40.0 + 22.0) * sp / 2.0;
            for k in 0..5 {
                let ix = ix0 + k as f32 * 40.0 * sp;
                cv.fill_round(RectF::new(ix, bar.cy() - 11.0 * sp, 22.0 * sp, 22.0 * sp), 5.0 * sp, icon_c, if k == 0 { 0.9 } else { 0.35 });
            }
            self.preview_text.set_scale(sp);
            ui::text(
                &mut DrawCtx { cv, tr: &mut self.preview_text, s: sp },
                "12:34",
                RectF::new(bar.right() - 58.0 * sp, bar.y + 6.0 * sp, 52.0 * sp, 18.0 * sp),
                Ink { font: Font::Caption, c: icon_c, a: 0.9 },
            );
            ui::text(
                &mut DrawCtx { cv, tr: &mut self.preview_text, s: sp },
                "26/11",
                RectF::new(bar.right() - 58.0 * sp, bar.y + 24.0 * sp, 52.0 * sp, 18.0 * sp),
                Ink { font: Font::Caption, c: icon_c, a: 0.7 },
            );
        }
    }

    fn hero_sig(&mut self, l: &Layout, cfg: &Config) -> HeroSig {
        let hr = l.hero.unwrap_or_default();
        let light_tb = self.preview_light(cfg);
        let skin = ui::layer_key((self.skin_key(), l.stage.map(|r| [r.x.to_bits(), r.y.to_bits(), r.w.to_bits(), r.h.to_bits()])));
        let key = HeroKey { preview: l.preview, w: hr.w as i32, h: hr.h as i32, scale: l.pscale.to_bits(), light_tb, wall_dark: self.wall_dark(), skin };
        let fps = self.hero_fps(cfg);
        let t = self.t0.elapsed().as_secs_f64();
        let frame = match l.preview {
            // Aviso de teclas: anima ao entrar e ao sair; parado no meio e no
            // intervalo, o quadro é igual e não é refeito.
            Preview::LockKeys if fps > 0.0 && self.demo_key().is_none() => {
                let secs = cfg.osd_duration as f64 / 10.0;
                let period = secs + OSD_GAP as f64;
                let (k, tt) = ((t / period) as u64, t % period);
                if tt >= secs {
                    2_000_000 + k
                } else if tt > 0.65 && tt < secs - 0.25 {
                    1_000_000 + k
                } else {
                    (t * fps as f64) as u64
                }
            }
            _ if fps > 0.0 => (t * fps as f64) as u64,
            _ => 0,
        };
        // A prévia mostra a posição: um seek com a música pausada também conta.
        let media = (self.shared.media_version.load(Ordering::Relaxed), self.shared.position_version.load(Ordering::Relaxed));
        let state = (self.play_state_for(l.preview), self.demo_key());
        HeroSig { key, cfg: self.cfg_version(), media, frame, state }
    }

    /// Música, reprodução e cores que a prévia mostra (com os botões dela e a
    /// demonstração em andamento).
    fn scene(&mut self, cfg: &Config, preview: Preview) -> Scene {
        let t = self.frozen_t.unwrap_or_else(|| self.t0.elapsed().as_secs_f32());
        let mut colors = self.colors(cfg.palette);
        colors.light_taskbar = self.preview_light(cfg);
        let state = self.play_state_for(preview);
        let mut media = if state == 2 { MediaInfo::default() } else { self.preview_media() };
        let live = media.pos_at.is_some();
        let pos = if live && self.pv_play.is_none() {
            media.position_now()
        } else if state == 0 {
            (110.0 + t as f64) % media.dur.max(1.0)
        } else if live {
            media.position_now()
        } else {
            110.0f64.min(media.dur.max(1.0))
        };
        media.pos = pos;
        media.playing = state == 0;
        if self.demo_key() == Some(Key::CardShuffle) {
            // Um player que não deixa mudar o aleatório e o repetir (um vídeo no navegador).
            (media.can_shuffle, media.can_repeat) = (false, false);
        }
        if matches!(self.demo_key(), Some(Key::Marquee | Key::TitleWidth)) && media.present() {
            // Um título que não cabe (o letreiro e a largura do título aparecem).
            media.title = "Midnight City (Extended Mix) · Live at the Hollywood Bowl".into();
        }
        colors.album = media.art.as_ref().map(|a| a.vibrant);
        let pb = Playback { playing: state == 0, shuffle: media.shuffle, repeat: media.repeat, pos, seek_preview: None, volume: 0.62, muted: false };
        Scene { media, pb, colors, t }
    }

    /// Onde o widget fica na barra simulada: ao lado do relógio ou no canto
    /// esquerdo, com o ajuste de posição (que também guarda o arrasto).
    fn widget_geo(&self, r: RectF, cfg: &Config, media: &MediaInfo, s: f32) -> (ui::WLayout, RectF) {
        let bar = RectF::new(r.x, r.bottom() - 48.0 * s, r.w, 48.0 * s);
        let wh = 40.0 * s;
        let panel = cfg.show_media && (media.present() || cfg.idle_visible());
        let l = ui::WLayout::build_for(s, wh, cfg, panel, cfg.show_visualizer, self.bar_launchers(cfg), ui::bar_toggles(cfg, media));
        let lo = bar.x + 8.0 * s;
        let hi = (bar.right() - 76.0 * s - l.width).max(lo);
        let base = match cfg.anchor {
            Anchor::BeforeTray => hi,
            Anchor::Left => lo,
        };
        let wx = (base + cfg.offset as f32 * s).clamp(lo, hi);
        let rect = RectF::new(wx.round(), (bar.y + 4.0 * s).round(), l.width.ceil(), wh);
        (l, rect)
    }

    /// Onde o card fica na prévia de "Aparência"/"Apps": em cima do widget,
    /// alinhado à capa dele, como abre na tela.
    fn overview_card_pos(&self, r: RectF, l: &ui::CLayout, wl: &ui::WLayout, wr: RectF, s: f32) -> (f32, f32) {
        let m = ui::SHADOW_MARGIN * s;
        let anchor = wr.x + wl.art.map(|a| a.x).unwrap_or(0.0) - m - 6.0 * s;
        let lo = r.x + 8.0 * s - m;
        let x = anchor.clamp(lo, (r.right() - l.w + m - 8.0 * s).max(lo));
        let y = r.bottom() - 48.0 * s - 8.0 * s - (l.h - m);
        (x.round(), y.round())
    }

    /// Aviso de teclas na prévia e a "telinha" de onde ele aparece (só com espaço).
    fn osd_geo(&self, r: RectF, cfg: &Config, s: f32) -> (RectF, Option<RectF>) {
        let (ow, oh) = ui::osd_size(s, cfg);
        // A telinha só com espaço para ela ao lado do aviso.
        let map = (r.w > ow + 176.0 * s + 110.0 * s).then(|| {
            let (mw, mh) = (176.0 * s, 99.0 * s);
            RectF::new((r.right() - 28.0 * s - mw).round(), (r.y + 42.0 * s).round(), mw.round(), mh.round())
        });
        let cx = match map {
            Some(m) => (r.x + m.x) / 2.0,
            None => r.cx(),
        };
        (RectF::new((cx - ow / 2.0).round(), (r.y + 22.0 * s).round(), ow.ceil(), oh.ceil()), map)
    }

    /// Faixa do palco onde fica um componente que não depende da barra (card,
    /// "A seguir", aviso, letra): a altura natural dele, no meio.
    fn center_box(&self, r: RectF, preview: Preview, cfg: &Config, s: f32) -> RectF {
        let nh = self.hero_height_at(preview, cfg, s).min(r.h);
        let y = (r.cy() - nh / 2.0).max(r.y + 30.0 * self.scale).min(r.bottom() - nh).max(r.y);
        RectF::new(r.x, y.round(), r.w, nh)
    }

    /// Onde fica a telinha com a posição da letra (à direita da janela dela).
    fn lyrics_map(&self, r: RectF, cfg: &Config, s: f32) -> Option<RectF> {
        let win = lyrics_page::preview_rect(r, cfg, s);
        let (mw, mh) = (176.0 * s, 99.0 * s);
        let free = r.right() - win.right();
        (free >= mw + 40.0 * s).then(|| RectF::new((r.right() - 24.0 * s - mw).round(), (r.cy() - mh / 2.0).round(), mw.round(), mh.round()))
    }

    /// Área que o componente da prévia ocupa (o que é refeito a cada quadro).
    fn preview_rect(&mut self, r: RectF, preview: Preview, cfg: &Config, s: f32) -> RectF {
        let bar = RectF::new(r.x, r.bottom() - 48.0 * s, r.w, 48.0 * s);
        let caption = RectF::new(r.x + 12.0 * s, r.y + 28.0 * s, (r.w * 0.6).max(200.0 * s), 28.0 * s);
        let anim = matches!(self.demo_key(), Some(Key::CardAnim | Key::AnimSpeed));
        let rect = match preview {
            Preview::Widget | Preview::Visualizer => bar,
            Preview::Card => {
                let rc = self.center_box(r, preview, cfg, s);
                let l = self.preview_card(s, cfg);
                let c = RectF::new(rc.cx() - l.w / 2.0, rc.y + 14.0 * s, l.w, l.h);
                // Animação de abrir e fechar: pode descer e crescer.
                if anim { RectF::new(c.x - 40.0 * s, c.y - 40.0 * s, c.w + 80.0 * s, (r.bottom() - c.y + 40.0 * s).max(c.h + 80.0 * s)) } else { c }
            }
            Preview::Overview => {
                let media = self.preview_media();
                let (wl, wr) = self.widget_geo(r, cfg, &media, s);
                let l = self.preview_card(s, cfg);
                let (x, y) = self.overview_card_pos(r, &l, &wl, wr, s);
                let c = RectF::new(x, y, l.w, l.h);
                let c = if anim { RectF::new(c.x - 40.0 * s, c.y - 40.0 * s, c.w + 80.0 * s, c.h + 80.0 * s) } else { c };
                union(union(bar, c), caption)
            }
            Preview::UpNext => {
                let rc = self.center_box(r, preview, cfg, s);
                let (uw, uh) = ui::upnext_size(s);
                RectF::new(rc.cx() - uw / 2.0, rc.y + 12.0 * s, uw, uh)
            }
            Preview::LockKeys => {
                let rc = self.center_box(r, preview, cfg, s);
                let (osd, map) = self.osd_geo(rc, cfg, s);
                // O "Deslizar" desce até 18 px.
                let osd = RectF { h: osd.h + 20.0 * s, ..osd };
                match map {
                    Some(m) => union(osd, RectF::new(m.x - 4.0 * s, m.y - 4.0 * s, m.w + 8.0 * s, m.h + 30.0 * s)),
                    None => osd,
                }
            }
            Preview::Lyrics => {
                if self.demo_key() == Some(Key::Lyrics(lyrics_page::LK::AnimatedBg)) {
                    r
                } else {
                    let rc = self.center_box(r, preview, cfg, s);
                    let win = lyrics_page::preview_rect(rc, cfg, s).inset(-30.0 * s);
                    match self.lyrics_map(rc, cfg, s) {
                        Some(m) => union(win, RectF::new(m.x - 4.0 * s, m.y - 4.0 * s, m.w + 8.0 * s, m.h + 30.0 * s)),
                        None => win,
                    }
                }
            }
            Preview::None => RectF::default(),
        };
        let rect = rect.intersect(r);
        RectF::new(rect.x.floor(), rect.y.floor(), rect.w.ceil() + 1.0, rect.h.ceil() + 1.0).intersect(r)
    }

    /// Quadro da prévia (fundo em cache + componente animado), refeito só
    /// quando a assinatura muda. Com o fundo igual, só a área do componente
    /// (onde ele estava e onde está agora) é refeita. Devolve essa área
    /// (coordenadas da prévia) ou `None` se nada mudou.
    pub(super) fn ensure_hero(&mut self, l: &Layout) -> Option<RectF> {
        let (Some(hr), Some(stage), Some(inner)) = (l.hero, l.stage, l.inner) else { return None };
        let cfg = self.cfg();
        let sig = self.hero_sig(l, &cfg);
        if self.hero_frame.as_ref().is_some_and(|f| f.key == sig) {
            return None;
        }
        let t0 = Instant::now();
        let preview = sig.key.preview;
        let sp = l.pscale;
        let (hw, hh) = (hr.w.max(1.0) as usize, hr.h.max(1.0) as usize);
        let local = RectF::new(0.0, 0.0, hr.w, hr.h);
        let inner_l = inner.offset(-hr.x, -hr.y);
        let stage_l = stage.offset(-hr.x, -hr.y);
        let comp = self.preview_rect(inner_l, preview, &cfg, sp);
        // Só o componente mudou: restaura o fundo na área dele e redesenha.
        let same_bg = self.hero_bg.as_ref().is_some_and(|c| c.key == sig.key);
        if same_bg && self.hero_frame.as_ref().is_some_and(|f| f.key.key == sig.key && f.w == hw && f.h == hh) {
            let prev = self.hero_comp.unwrap_or(comp);
            let x0 = prev.x.min(comp.x).max(0.0);
            let y0 = prev.y.min(comp.y).max(0.0);
            let x1 = prev.right().max(comp.right()).min(hw as f32);
            let y1 = prev.bottom().max(comp.bottom()).min(hh as f32);
            let dirty = RectF::new(x0.floor(), y0.floor(), (x1.ceil() - x0.floor()).max(0.0), (y1.ceil() - y0.floor()).max(0.0));
            let (Some(mut f), Some(bg)) = (self.hero_frame.take(), self.hero_bg.as_ref()) else { return Some(local) };
            let (dx0, dx1) = (dirty.x as usize, (dirty.right() as usize).min(hw));
            for y in dirty.y as usize..(dirty.bottom() as usize).min(hh) {
                f.px[y * hw + dx0..y * hw + dx1].copy_from_slice(&bg.px[y * hw + dx0..y * hw + dx1]);
            }
            {
                let mut cv = Canvas::new(hw, hh, &mut f.px);
                cv.set_clip(dirty.intersect(inner_l));
                self.draw_preview(&mut cv, inner_l, preview, &cfg, sp);
            }
            f.key = sig;
            self.hero_frame = Some(f);
            self.hero_comp = Some(comp);
            if perf_log() {
                crate::audio::log::info(&format!("PERF   hero part {:.0}x{:.0} {:.2}ms", dirty.w, dirty.h, t0.elapsed().as_secs_f64() * 1e3));
            }
            return Some(dirty);
        }
        if !self.hero_bg.as_ref().is_some_and(|c| c.key == sig.key) {
            let bg = self.bg_row();
            let x = hr.x as usize;
            let row: Vec<u32> = (0..hw).map(|k| bg.get(x + k).copied().unwrap_or(0)).collect();
            let mut px = vec![0u32; hw * hh];
            {
                let mut hc = Canvas::new(hw, hh, &mut px);
                fill_rows(&mut hc, local, &row);
                self.hero_static(&mut hc, stage_l, inner_l, preview, Wall { light_tb: sig.key.light_tb, dark: sig.key.wall_dark }, sp);
            }
            self.hero_bg = Some(Cached { key: sig.key, w: hw, h: hh, px });
            self.backdrop = None;
        }
        let mut px = self.hero_frame.take().map(|f| f.px).unwrap_or_default();
        px.clear();
        if let Some(bg) = &self.hero_bg {
            px.extend_from_slice(&bg.px);
        }
        px.resize(hw * hh, 0);
        {
            let mut cv = Canvas::new(hw, hh, &mut px);
            cv.set_clip(inner_l);
            self.draw_preview(&mut cv, inner_l, preview, &cfg, sp);
        }
        self.hero_frame = Some(Cached { key: sig, w: hw, h: hh, px });
        self.hero_comp = Some(comp);
        if perf_log() {
            crate::audio::log::info(&format!("PERF   hero {:.2}ms", t0.elapsed().as_secs_f64() * 1e3));
        }
        Some(local)
    }

    /// Componente ao vivo da prévia, desenhado sobre o fundo dela (`r`: o palco, local).
    pub(super) fn draw_preview(&mut self, cv: &mut Canvas, r: RectF, preview: Preview, cfg: &Config, s: f32) {
        // Texto próprio (escala da prévia), para não descartar o cache da tela.
        self.preview_text.set_scale(s);
        let sc = self.scene(cfg, preview);
        match preview {
            Preview::Widget | Preview::Visualizer => self.draw_bar_widget(cv, r, cfg, &sc, s),
            Preview::Card => {
                let rc = self.center_box(r, preview, cfg, s);
                let l = self.preview_card(s, cfg);
                let at = (rc.cx() - l.w / 2.0, rc.y + 14.0 * s);
                self.draw_card_at(cv, &l, CardSpot { x: at.0, y: at.1, line: rc.bottom() + 30.0 * s }, cfg, &sc, s);
            }
            Preview::Overview => {
                let (wl, wr) = self.widget_geo(r, cfg, &sc.media, s);
                self.draw_bar_widget(cv, r, cfg, &sc, s);
                let l = self.preview_card(s, cfg);
                let (x, y) = self.overview_card_pos(r, &l, &wl, wr, s);
                self.draw_card_at(cv, &l, CardSpot { x, y, line: r.bottom() - 48.0 * s }, cfg, &sc, s);
                if self.demo_key() == Some(Key::CardShuffle) {
                    self.preview_caption(cv, r.x + 16.0 * s, r.y + 44.0 * s, 0.0, tr("Exemplo: um player que não deixa mudar o aleatório e o repetir"), s);
                }
            }
            Preview::UpNext => {
                let rc = self.center_box(r, preview, cfg, s);
                let (uw, uh) = ui::upnext_size(s);
                let total = cfg.popup_secs as f32 + 0.5;
                let on = cfg.next_track_popup;
                let tt = if on { (sc.t % (total + 1.2)).min(total - 0.6) } else { total * 0.4 };
                let th = ui::card_theme(cfg, &sc.colors, &sc.media);
                let mut sub = SubCanvas::new(rc.cx() - uw / 2.0, rc.y + 12.0 * s, uw, uh);
                let backdrop =
                    ui::card_wants_backdrop(cfg).then(|| self.preview_backdrop(ui::upnext_card(s).offset(sub.x, sub.y), ui::glass_blur_px(cfg, s))).flatten();
                ui::draw_upnext(
                    &mut DrawCtx { cv: &mut sub.canvas(), tr: &mut self.preview_text, s },
                    &ui::UpNextFrame { cfg, colors: &sc.colors, media: &sc.media, th: &th, t: tt, total, backdrop: backdrop.as_deref() },
                );
                if on {
                    sub.commit(cv);
                } else {
                    // Desligado: o cartão apagado e o aviso no meio.
                    sub.commit_alpha(cv, 0.32);
                    self.preview_caption(cv, rc.cx(), rc.y + 12.0 * s + uh / 2.0, 0.5, tr("Desligado"), s);
                }
            }
            Preview::LockKeys => {
                let rc = self.center_box(r, preview, cfg, s);
                self.draw_osd_preview(cv, rc, cfg, &sc, s);
            }
            Preview::Lyrics => self.draw_lyrics_preview(cv, r, cfg, &sc, s),
            Preview::None => {}
        }
    }

    /// Widget na barra simulada: posição, barras com a sensibilidade e os
    /// picos, troca de música e ícones animados quando a opção acabou de mudar;
    /// sem nada à mostra, um aviso no lugar dele.
    fn draw_bar_widget(&mut self, cv: &mut Canvas, r: RectF, cfg: &Config, sc: &Scene, s: f32) {
        let (l, wr) = self.widget_geo(r, cfg, &sc.media, s);
        if l.width < 1.0 {
            let why = if !cfg.show_media { "O widget está desligado" } else { "Sem música, o widget some da barra" };
            let bar = RectF::new(r.x, r.bottom() - 48.0 * s, r.w, 48.0 * s);
            // No lugar do widget: à esquerda do relógio (ou no canto, com "À esquerda").
            match cfg.anchor {
                Anchor::BeforeTray => self.preview_caption(cv, bar.right() - 80.0 * s, bar.cy(), 1.0, tr(why), s),
                Anchor::Left => self.preview_caption(cv, bar.x + 12.0 * s, bar.cy(), 0.0, tr(why), s),
            }
            return;
        }
        let t = sc.t;
        let playing = sc.pb.playing;
        let gain = 10f32.powf(cfg.sensitivity_db / 20.0);
        let values: Vec<f32> = (0..cfg.bars)
            .map(|i| {
                let i = i as f32;
                if playing { ((0.42 + 0.36 * ((t * 5.0 + i * 0.9).sin() * (t * 2.3 + i * 0.4).cos())) * gain).clamp(0.04, 1.0) } else { 0.0 }
            })
            .collect();
        let peaks: Vec<f32> =
            values.iter().enumerate().map(|(i, v)| if playing { (v + 0.10 + 0.06 * (t * 1.7 + i as f32).sin()).min(1.0) } else { 0.0 }).collect();
        let theme = ui::widget_theme(cfg, &sc.colors, &sc.media);
        let bar_apps = self.shown_launchers(cfg);
        // "Animar troca de música" acabado de ligar: a música anterior dá lugar à atual.
        let old = (self.demo_key() == Some(Key::TrackAnim) && cfg.track_anim).then(|| MediaInfo {
            title: "Neon Skyline".into(),
            artist: "Taskbeat".into(),
            art: None,
            ..sc.media.clone()
        });
        let p = self.demo.map(|(_, t0)| ((t0.elapsed().as_secs_f32() - 0.2) / 0.42).clamp(0.0, 1.0)).unwrap_or(1.0);
        let mut sub = SubCanvas::new(wr.x, wr.y, wr.w, wr.h);
        let f = ui::WidgetFrame {
            cfg,
            media: &sc.media,
            theme,
            colors: &sc.colors,
            it: Interact { fx: self.icons.fx(cfg.icon_anim), ..Default::default() },
            pb: sc.pb,
            time: t,
            viz: Some((&values, &peaks)),
            flyout_open: false,
            s,
            change: old.as_ref().map(|o| (o, p, p)),
            launchers: &bar_apps,
        };
        ui::draw_widget(&mut sub.canvas(), &mut self.preview_text, &l, &f);
        sub.commit(cv);
    }

    /// Card da prévia. Com "Abrir e fechar" acabado de mudar, o card fecha e abre
    /// no estilo escolhido.
    fn draw_card_at(&mut self, cv: &mut Canvas, l: &ui::CLayout, at: CardSpot, cfg: &Config, sc: &Scene, s: f32) {
        let CardSpot { x, y, line } = at;
        let launchers = self.shown_launchers(cfg);
        let th = ui::card_theme(cfg, &sc.colors, &sc.media);
        let mut m2 = sc.media.clone();
        m2.dur = m2.dur.max(1.0);
        let mut sub = SubCanvas::new(x, y, l.w, l.h);
        let backdrop = ui::card_wants_backdrop(cfg).then(|| self.preview_backdrop(l.card.offset(sub.x, sub.y), ui::glass_blur_px(cfg, s))).flatten();
        // Mini barras paradas num desenho de exemplo (a prévia do card não anima a 60 fps).
        const BARS: &[f32] = &[0.55, 0.9, 0.62, 0.38, 0.74, 0.5];
        let viz = cfg.card_viz.then_some(if sc.pb.playing { BARS } else { &[0.0; 6][..] });
        let empty_mixer = crate::shared::MixerState::default();
        let it = Interact { fx: self.icons.fx(cfg.icon_anim), ..Default::default() };
        let f = ui::CardFrame {
            cfg,
            colors: &sc.colors,
            media: &m2,
            theme: th,
            it,
            pb: sc.pb,
            s,
            backdrop: backdrop.as_deref(),
            hint: None,
            launchers: &launchers,
            viz,
            mixer: Some(&empty_mixer),
        };
        ui::draw_card(&mut sub.canvas(), &mut self.preview_text, l, &f);
        let demo = match self.demo {
            Some((Key::CardAnim | Key::AnimSpeed, t0)) if self.demo_key().is_some() => Some(t0.elapsed().as_secs_f32()),
            _ => None,
        };
        let Some(t) = demo else {
            sub.commit(cv);
            return;
        };
        // Animação de abrir e fechar, com as distâncias de verdade.
        let body = l.card.offset(sub.x, sub.y);
        let ctx = anim::Ctx { bar_below: true, travel: ((line - body.y) / s).max(40.0) };
        let pose = demo_pose(cfg, t, ctx);
        if pose.alpha <= 0.003 {
            return;
        }
        let old = cv.clip_rect();
        if pose.clip {
            cv.set_clip(old.intersect(RectF::new(0.0, 0.0, cv.w as f32, line)));
        }
        let (ox, oy) = match pose.origin {
            anim::Origin::Center => (body.cx(), body.cy()),
            anim::Origin::Anchor => (body.cx(), body.bottom()),
        };
        let k = pose.scale;
        let full = RectF::new(sub.x, sub.y, sub.w as f32, sub.h as f32);
        let dst = RectF::new(ox + (full.x - ox) * k, oy + (full.y - oy) * k + pose.dy * s, full.w * k, full.h * k);
        let b = RectF::new(ox + (body.x - ox) * k, oy + (body.y - oy) * k + pose.dy * s, body.w * k, body.h * k);
        anim::draw_burst(cv, b, l.radius * k, pose.glow * pose.alpha, pose.ring, th.accent, s);
        if (k - 1.0).abs() < 0.002 {
            cv.composite(dst.x.round() as i32, dst.y.round() as i32, &sub.px, sub.w, sub.h, pose.alpha);
        } else {
            let img = Image::plain(sub.w, sub.h, sub.px);
            cv.draw_image(dst, &img, 0.0, pose.alpha);
        }
        cv.set_clip(old);
    }

    /// Aviso de teclas na prévia: as teclas ligadas se revezam, com a animação
    /// e a duração escolhidas; ao lado, a telinha com o lugar dele na tela.
    fn draw_osd_preview(&mut self, cv: &mut Canvas, r: RectF, cfg: &Config, sc: &Scene, s: f32) {
        let (osd, map) = self.osd_geo(r, cfg, s);
        let mut names: Vec<(&'static str, bool)> = Vec::new();
        if cfg.caps_lock_osd {
            names.push((tr("Caps Lock"), false));
        }
        if cfg.num_lock_osd {
            names.push((tr("Num Lock"), true));
        }
        let th = ui::osd_theme(cfg, &sc.colors);
        let m = ui::SHADOW_MARGIN * s;
        let (cw, ch) = ui::osd_card(s, cfg);
        let card = RectF::new(osd.x + m, osd.y + m, cw, ch);
        let backdrop = ui::osd_wants_backdrop(cfg).then(|| self.preview_backdrop(card, ui::osd_blur_px(cfg, s))).flatten();
        let (w, h) = (osd.w as usize, osd.h as usize);
        let mut px = vec![0u32; w * h];
        match osd_phase(cfg, sc.t, names.len()) {
            None => {
                ui::draw_osd(
                    &mut DrawCtx { cv: &mut Canvas::new(w, h, &mut px), tr: &mut self.preview_text, s },
                    &ui::OsdFrame { cfg, colors: &sc.colors, th: &th, key: tr("Caps Lock"), num: false, on: true, t: 1.0, backdrop: backdrop.as_deref() },
                );
                cv.composite(osd.x as i32, osd.y as i32, &px, w, h, 0.32);
                self.preview_caption(cv, osd.cx(), card.cy(), 0.5, tr("Desligado"), s);
            }
            Some((k, on, tt, e)) => {
                let (name, num) = names[k];
                if e > 0.0 {
                    ui::draw_osd(
                        &mut DrawCtx { cv: &mut Canvas::new(w, h, &mut px), tr: &mut self.preview_text, s },
                        &ui::OsdFrame { cfg, colors: &sc.colors, th: &th, key: name, num, on, t: tt, backdrop: backdrop.as_deref() },
                    );
                    match cfg.osd_anim {
                        OsdAnim::Slide => cv.composite(osd.x as i32, (osd.y + (1.0 - e) * 18.0 * s).round() as i32, &px, w, h, e),
                        OsdAnim::Fade => cv.composite(osd.x as i32, osd.y as i32, &px, w, h, e),
                        OsdAnim::Zoom => {
                            let img = Image::plain(w, h, px);
                            let k = 0.88 + 0.12 * e;
                            let (zw, zh) = (w as f32 * k, h as f32 * k);
                            cv.draw_image(RectF::new(osd.x + (w as f32 - zw) / 2.0, osd.y + (h as f32 - zh) / 2.0, zw, zh), &img, 0.0, e);
                        }
                    }
                }
            }
        }
        if let Some(map) = map {
            self.draw_osd_map(cv, map, cfg, s);
        }
    }

    /// Telinha com o lugar do aviso (posição e ajustes finos, numa tela de 1920×1080).
    fn draw_osd_map(&mut self, cv: &mut Canvas, map: RectF, cfg: &Config, s: f32) {
        let dark = self.wall_dark();
        let line: Rgb = if dark { [1.0; 3] } else { [0.05, 0.06, 0.12] };
        cv.fill_round(map, 7.0 * s, [0.0; 3], if dark { 0.30 } else { 0.10 });
        cv.stroke_round(map, 7.0 * s, 1.5 * s, line, 0.45);
        let k = map.w / 1920.0;
        let tb_h = (48.0 * k).max(5.0 * s);
        cv.fill_rrect(
            Edges { x0: map.x + 2.0 * s, y0: map.bottom() - tb_h - 1.0 * s, x1: map.right() - 2.0 * s, y1: map.bottom() - 2.0 * s },
            4.0 * s,
            0.35,
            line,
        );
        let (cw, ch) = ui::osd_card(1.0, cfg);
        let (sw, sh) = (1920.0f32, 1080.0f32);
        let (x, y) = match cfg.osd_position {
            OsdPosition::Bottom => ((sw - cw) / 2.0, sh - 48.0 - ch - 20.0),
            OsdPosition::Center => ((sw - cw) / 2.0, (sh - ch) / 2.0),
            OsdPosition::Top => ((sw - cw) / 2.0, 40.0),
            OsdPosition::AbovePlayer => (sw - 76.0 - 150.0 - cw / 2.0, sh - 48.0 - ch - 12.0),
        };
        let x = (x + cfg.osd_offset_x as f32).clamp(0.0, sw - cw);
        let y = (y + cfg.osd_offset_y as f32).clamp(0.0, sh - ch);
        let mk = RectF::new(map.x + x * k, map.y + y * k, (cw * k).max(10.0 * s), (ch * k).max(4.0 * s));
        cv.fill_round(mk, (mk.h / 2.0).min(3.0 * s), self.accent, 1.0);
        let label = tr("Onde aparece");
        ui::text_center(
            &mut DrawCtx { cv, tr: &mut self.preview_text, s },
            label,
            RectF::new(map.x - 20.0 * s, map.bottom() + 4.0 * s, map.w + 40.0 * s, 18.0 * s),
            Ink { font: Font::Caption, c: line, a: 0.8 },
        );
    }

    /// Letra na prévia: a janela (apagada se desligada), a telinha com o lugar
    /// dela na tela e as demonstrações (barrinha ao travar; tela cheia com o
    /// fundo animado).
    fn draw_lyrics_preview(&mut self, cv: &mut Canvas, r: RectF, cfg: &Config, sc: &Scene, s: f32) {
        use lyrics_page::LK;
        if self.demo_key() == Some(Key::Lyrics(LK::AnimatedBg)) {
            // Tela cheia em miniatura (16:9), com o fundo animado.
            let fw = (r.w - 48.0 * s).min((r.h - 80.0 * s) * 16.0 / 9.0).max(160.0 * s);
            let fh = fw * 9.0 / 16.0;
            let fr = RectF::new((r.cx() - fw / 2.0).round(), (r.cy() - fh / 2.0 + 14.0 * s).round(), fw.round(), fh.round());
            lyrics_page::draw_fullscreen_preview(
                &mut DrawCtx { cv, tr: &mut self.lyrics_text, s },
                fr,
                &lyrics_page::LyricsPreview { cfg, colors: &sc.colors, media: &sc.media, pb: sc.pb, t: sc.t },
                &mut self.lyrics_bg,
            );
            self.preview_caption(cv, fr.cx(), fr.y - 18.0 * s, 0.5, tr("Tela cheia"), s);
            return;
        }
        let rc = self.center_box(r, Preview::Lyrics, cfg, s);
        let tools = if self.demo_key() == Some(Key::Lyrics(LK::Locked)) { 1.0 } else { 0.0 };
        let mut sub = SubCanvas::new(r.x, r.y, r.w, r.h);
        let local = rc.offset(-sub.x, -sub.y);
        lyrics_page::draw_preview(
            &mut DrawCtx { cv: &mut sub.canvas(), tr: &mut self.lyrics_text, s },
            local,
            &lyrics_page::LyricsPreview { cfg, colors: &sc.colors, media: &sc.media, pb: sc.pb, t: sc.t },
            tools,
        );
        if cfg.lyrics.show {
            sub.commit(cv);
        } else {
            // Desligada: a janela apagada e o aviso no meio.
            sub.commit_alpha(cv, 0.32);
            let win = lyrics_page::preview_rect(rc, cfg, s);
            self.preview_caption(cv, win.cx(), win.cy(), 0.5, tr("Desligada"), s);
        }
        if let Some(map) = self.lyrics_map(rc, cfg, s) {
            self.draw_lyrics_map(cv, map, cfg, s);
        }
    }

    /// Telinha com o lugar da letra na tela e em qual monitor.
    fn draw_lyrics_map(&mut self, cv: &mut Canvas, map: RectF, cfg: &Config, s: f32) {
        use crate::lyrics::config::Position as P;
        let dark = self.wall_dark();
        let line: Rgb = if dark { [1.0; 3] } else { [0.05, 0.06, 0.12] };
        let rad = self.skin().st.scale(7.0 * s);
        cv.fill_round(map, rad, [0.0; 3], if dark { 0.30 } else { 0.10 });
        cv.stroke_round(map, rad, 1.5 * s, line, 0.45);
        let tb = (map.h * 0.06).max(4.0 * s);
        cv.fill_rrect(
            Edges { x0: map.x + 2.0 * s, y0: map.bottom() - tb - 1.0 * s, x1: map.right() - 2.0 * s, y1: map.bottom() - 2.0 * s },
            2.0 * s,
            0.35,
            line,
        );
        let (mw, mh) = (map.w * 0.30, map.h * 0.22);
        let m = 8.0 * s;
        let (x0, x1) = (map.x + m, map.right() - m - mw);
        let (y0, y1) = (map.y + m, map.bottom() - tb - m - mh);
        let (xm, ym) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (x, y) = match cfg.lyrics.position {
            P::TopLeft => (x0, y0),
            P::Top => (xm, y0),
            P::TopRight => (x1, y0),
            P::Left => (x0, ym),
            P::Center => (xm, ym),
            P::Right => (x1, ym),
            P::BottomLeft => (x0, y1),
            P::Bottom => (xm, y1),
            P::BottomRight => (x1, y1),
            P::Free => (xm + (x1 - xm) * 0.4, ym - (ym - y0) * 0.5),
        };
        let mk = RectF::new(x.round(), y.round(), mw.round(), mh.round());
        cv.fill_round(mk, (mk.h * 0.25).min(4.0 * s), self.accent, 1.0);
        let names = ["Principal", "Segundo monitor", "Terceiro monitor", "Quarto monitor"];
        let label = format!("{} · {}", tr("Onde fica"), tr(names[(cfg.lyrics.monitor.max(0) as usize).min(3)]));
        ui::text_center(
            &mut DrawCtx { cv, tr: &mut self.preview_text, s },
            &label,
            RectF::new(map.x - 40.0 * s, map.bottom() + 4.0 * s, map.w + 80.0 * s, 18.0 * s),
            Ink { font: Font::Caption, c: line, a: 0.8 },
        );
    }

    /// Recado curto sobre a prévia (pílula com texto), centrado na vertical em
    /// `cy` e preso em `x` pela esquerda (`anchor` 0), pelo meio (0,5) ou pela direita (1).
    fn preview_caption(&mut self, cv: &mut Canvas, x: f32, cy: f32, anchor: f32, text: &str, s: f32) {
        let dark = self.wall_dark();
        let tw = self.preview_text.mask(text, Font::Caption, (900.0 * s) as i32, (20.0 * s) as i32, Align::Left).used_width();
        let (w, h) = ((tw + 24.0 * s).round(), (24.0 * s).round());
        let r = RectF::new((x - w * anchor).round(), (cy - h / 2.0).round(), w, h);
        cv.fill_round(r, h / 2.0, if dark { [0.0; 3] } else { [1.0; 3] }, if dark { 0.55 } else { 0.75 });
        cv.stroke_round(r, h / 2.0, s, if dark { [1.0; 3] } else { [0.0; 3] }, 0.12);
        ui::text_center(
            &mut DrawCtx { cv, tr: &mut self.preview_text, s },
            text,
            r,
            Ink { font: Font::Caption, c: if dark { [1.0; 3] } else { [0.05, 0.06, 0.12] }, a: 0.92 },
        );
    }

    /// Acrílico da prévia: o "papel de parede" (em cache) atrás de `card`
    /// (coordenadas da prévia), desfocado.
    fn preview_backdrop(&mut self, card: RectF, blur: f32) -> Option<Arc<Image>> {
        let bg = self.hero_bg.as_ref()?;
        let key: BackdropKey = (card.x.round() as i32, card.y.round() as i32, card.w.round() as i32, card.h.round() as i32, blur.round() as i32, bg.key);
        if let Some((k, img)) = &self.backdrop {
            if *k == key {
                return Some(img.clone());
            }
        }
        let img = Arc::new(render::acrylic_backdrop(&bg.px, bg.w, bg.h, card, blur));
        self.backdrop = Some((key, img.clone()));
        Some(img)
    }
}

/// Pausa entre um aviso e o próximo na prévia do Caps Lock (s).
const OSD_GAP: f32 = 0.9;

/// Momento do aviso na prévia (as teclas ligadas se revezam, cada uma ligando
/// e, com "Avisar também ao desligar", desligando): (qual tecla, ligada,
/// tempo desde que apareceu, opacidade/entrada 0..1). `None`: nenhuma ligada.
fn osd_phase(cfg: &Config, t: f32, n: usize) -> Option<(usize, bool, f32, f32)> {
    if n == 0 {
        return None;
    }
    let secs = cfg.osd_duration as f32 / 10.0;
    let period = secs + OSD_GAP;
    let k = (t / period) as usize;
    let tt = t % period;
    let on = !cfg.osd_show_off || k.is_multiple_of(2);
    let per = if cfg.osd_show_off { 2 } else { 1 };
    let e = if tt >= secs {
        0.0
    } else if tt < 0.3 {
        ui::ease_enter(tt / 0.3)
    } else if tt > secs - 0.22 {
        1.0 - ui::ease_exit((tt - (secs - 0.22)) / 0.22)
    } else {
        1.0
    };
    Some(((k / per) % n, on, tt, e))
}

/// O que a prévia mostra num quadro.
struct Scene {
    media: MediaInfo,
    pb: Playback,
    colors: Colors,
    t: f32,
}

impl SubCanvas {
    pub(super) fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        let (w, h) = (w.ceil().max(1.0) as usize, h.ceil().max(1.0) as usize);
        Self { x: x.round(), y: y.round(), w, h, px: vec![0; w * h] }
    }

    pub(super) fn canvas(&mut self) -> Canvas<'_> {
        Canvas::new(self.w, self.h, &mut self.px)
    }

    pub(super) fn commit(self, cv: &mut Canvas) {
        self.commit_alpha(cv, 1.0);
    }

    pub(super) fn commit_alpha(self, cv: &mut Canvas, alpha: f32) {
        cv.composite(self.x as i32, self.y as i32, &self.px, self.w, self.h, alpha);
    }
}
