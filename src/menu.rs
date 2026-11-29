//! Menu suspenso no visual do app (Fluent 2 / Windows 11): acrílico, cantos
//! arredondados, sombra, ícones, interruptores animados e cabeçalho com a
//! música. Usado no botão direito do ícone da bandeja e nas listas da tela de
//! configurações (no lugar do menu antigo do Win32).
//!
//! `popup` é modal, como o `TrackPopupMenu`: roda um loop de mensagens próprio
//! (as outras janelas da thread continuam sendo atendidas) e devolve o item
//! escolhido. Interruptores e botões de mídia não fecham o menu: chamam
//! `on_keep`, que devolve os itens atualizados.

use crate::i18n::tr;
use crate::overlay::{Surface, capture_backdrop};
use crate::render::{Canvas, Edges, Image, RectF, Rgb, lerp3, on_color};

use crate::text::{Align, Font, G_NEXT, G_PAUSE, G_PLAY, G_PREV, TextRenderer};
use crate::ui::{self, DrawCtx, Ink};
use crate::vsync::{Pacer, Target};
use std::cell::RefCell;
use std::sync::Arc;
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture, SetFocus, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_SPACE, VK_UP};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// Botões de mídia do cabeçalho (não fecham o menu).
pub const ID_PREV: u32 = 0xFF01;
pub const ID_PLAY: u32 = 0xFF02;
pub const ID_NEXT: u32 = 0xFF03;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// Executa e fecha.
    Action,
    /// Interruptor: alterna sem fechar o menu.
    Toggle(bool),
    /// Opção de uma lista (a escolhida fica marcada); fecha.
    Radio(bool),
}

pub struct Item {
    pub id: u32,
    /// Glifo da fonte de ícones ("" = sem ícone).
    pub icon: &'static str,
    pub text: String,
    pub kind: Kind,
    pub enabled: bool,
}

/// Cabeçalho "tocando agora": capa, título, artista e botões de mídia.
pub struct Header {
    pub art: Option<Arc<Image>>,
    pub title: String,
    pub subtitle: String,
    pub playing: bool,
    pub can_prev: bool,
    pub can_next: bool,
    pub can_toggle: bool,
}

pub enum Entry {
    Header(Header),
    Item(Item),
    Separator,
}

impl Entry {
    pub fn action(id: u32, icon: &'static str, text: &str) -> Entry {
        Entry::Item(Item { id, icon, text: text.to_string(), kind: Kind::Action, enabled: true })
    }
    pub fn toggle(id: u32, icon: &'static str, text: &str, on: bool, enabled: bool) -> Entry {
        Entry::Item(Item { id, icon, text: text.to_string(), kind: Kind::Toggle(on), enabled })
    }
    pub fn radio(id: u32, text: &str, selected: bool) -> Entry {
        Entry::Item(Item { id, icon: "", text: text.to_string(), kind: Kind::Radio(selected), enabled: true })
    }
}

/// Onde o menu aparece.
#[derive(Clone, Copy)]
pub enum Anchor {
    /// Junto ao ponteiro (bandeja): acima dele, alinhado à direita, se couber.
    Cursor(POINT),
    /// Logo abaixo de um controle (lista suspensa), com pelo menos a largura dele.
    Below(RECT),
}

pub struct Options {
    pub dark: bool,
    pub accent: Rgb,
    /// Largura mínima em px lógicos.
    pub min_width: f32,
    /// Visual e cantos do app (o menu segue o resto).
    pub style: crate::look::Style,
}

// ---------------------------------------------------------------- layout

const MARGIN: f32 = 18.0;
const ITEM_H: f32 = 36.0;
const SEP_H: f32 = 9.0;
const HEADER_H: f32 = 68.0;
const PAD: f32 = 4.0;

#[derive(Clone, Copy)]
struct Row {
    entry: usize,
    rect: RectF,
}

struct Layout {
    w: f32,
    h: f32,
    card: RectF,
    rows: Vec<Row>,
    /// Botões de mídia do cabeçalho: (id, retângulo).
    media: Vec<(u32, RectF)>,
    has_icons: bool,
}

fn layout(entries: &[Entry], s: f32, min_w: f32, text: &mut TextRenderer) -> Layout {
    let m = MARGIN * s;
    let has_icons = entries.iter().any(|e| matches!(e, Entry::Item(i) if !i.icon.is_empty()));
    let has_toggles = entries.iter().any(|e| matches!(e, Entry::Item(i) if matches!(i.kind, Kind::Toggle(_))));
    let mut w = min_w * s;
    for e in entries {
        let need = match e {
            Entry::Item(i) => {
                let tw = text.mask(&i.text, Font::Body, (600.0 * s) as i32, (20.0 * s) as i32, Align::Left).used_width();
                (if has_icons { 44.0 } else { 18.0 }) * s + tw + if has_toggles { 70.0 * s } else { 22.0 * s }
            }
            Entry::Header(_) => 300.0 * s,
            Entry::Separator => 0.0,
        };
        w = w.max(need);
    }
    let w = w.min(460.0 * s).round();
    let mut y = m + PAD * s;
    let mut rows = Vec::new();
    let mut media = Vec::new();
    for (k, e) in entries.iter().enumerate() {
        let h = match e {
            Entry::Header(_) => HEADER_H,
            Entry::Item(_) => ITEM_H,
            Entry::Separator => SEP_H,
        } * s;
        let r = RectF::new(m, y.round(), w, h.round());
        if let Entry::Header(_) = e {
            let b = 32.0 * s;
            let cy = r.cy();
            for (j, id) in [ID_PREV, ID_PLAY, ID_NEXT].iter().enumerate() {
                let x = r.right() - 12.0 * s - (3 - j) as f32 * b;
                media.push((*id, RectF::new(x.round(), (cy - b / 2.0).round(), b, b)));
            }
        }
        rows.push(Row { entry: k, rect: r });
        y += h;
    }
    let card_h = (y + PAD * s - m).round();
    Layout { w: w + 2.0 * m, h: card_h + 2.0 * m, card: RectF::new(m, m, w, card_h), rows, media, has_icons }
}

/// Onde o cartão fica na tela: (x, y, direção). `dir` mantém o lado em que o
/// menu já abriu (+1: acima da âncora, e o pé fica parado quando a altura muda).
fn place(anchor: &Anchor, work: RECT, s: f32, (cw, ch): (i32, i32), dir: Option<f32>) -> (i32, i32, f32) {
    let gap = (4.0 * s) as i32;
    let (x, y, dir) = match anchor {
        Anchor::Cursor(p) => {
            // Acima e à esquerda do ponteiro (barra embaixo); abaixo se não couber.
            let up = dir.map_or(p.y - ch - gap >= work.top, |d| d > 0.0);
            (p.x - cw, if up { p.y - ch - gap } else { p.y + gap }, if up { 1.0 } else { -1.0 })
        }
        Anchor::Below(r) => {
            let down = dir.map_or(r.bottom + gap + ch <= work.bottom, |d| d < 0.0);
            (r.left, if down { r.bottom + gap } else { r.top - gap - ch }, if down { -1.0 } else { 1.0 })
        }
    };
    let x = x.clamp(work.left + gap, (work.right - cw - gap).max(work.left + gap));
    let y = y.clamp(work.top + gap, (work.bottom - ch - gap).max(work.top + gap));
    (x, y, dir)
}

// ---------------------------------------------------------------- estado

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hot {
    Row(usize),
    Media(u32),
}

struct State {
    hwnd: HWND,
    entries: Vec<Entry>,
    opts: Options,
    s: f32,
    l: Layout,
    anchor: Anchor,
    /// Área útil do monitor e largura mínima (px lógicos): para refazer o layout.
    work: RECT,
    min_w: f32,
    /// Posição final do cartão na tela.
    x: i32,
    y: i32,
    /// +1: abre de baixo para cima (desliza para cima); -1: o contrário.
    dir: f32,
    hot: Option<Hot>,
    pressed: Option<Hot>,
    /// Interruptores: posição animada da bolinha (0..1), por entrada.
    knobs: Vec<f32>,
    opened: Instant,
    last: Instant,
    backdrop: Option<Arc<Image>>,
    surface: Option<Surface>,
    result: Option<Option<u32>>,
    keyboard: bool,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static TEXT: RefCell<Option<TextRenderer>> = const { RefCell::new(None) };
    /// Clique "para manter aberto" esperando o `on_keep` do loop modal.
    static KEEP: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

fn with_text<R>(s: f32, f: impl FnOnce(&mut TextRenderer) -> R) -> R {
    TEXT.with(|t| {
        let mut g = t.borrow_mut();
        let tr = g.get_or_insert_with(|| {
            let mut t = TextRenderer::new();
            t.set_capacity(300);
            t
        });
        tr.set_scale(s);
        f(tr)
    })
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|st| st.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

fn knob_targets(entries: &[Entry]) -> Vec<f32> {
    entries.iter().map(|e| if let Entry::Item(Item { kind: Kind::Toggle(true), .. }) = e { 1.0 } else { 0.0 }).collect()
}

fn item_id(e: &Entry) -> Option<u32> {
    match e {
        Entry::Item(i) => Some(i.id),
        _ => None,
    }
}

fn selectable(e: &Entry) -> bool {
    matches!(e, Entry::Item(i) if i.enabled)
}

impl State {
    /// Troca os itens com o menu aberto. As linhas apontam para os itens pelo
    /// índice: o layout, a posição e o que está marcado mudam junto.
    fn replace_entries(&mut self, new: Vec<Entry>) {
        let old = std::mem::replace(&mut self.entries, new);
        let hot = self.hot.and_then(|h| self.same_hot(h, &old));
        let pressed = self.pressed.and_then(|h| self.same_hot(h, &old));
        (self.hot, self.pressed) = (hot, pressed);
        // Mantém a posição atual das bolinhas para animar até o novo estado.
        let knobs = std::mem::replace(&mut self.knobs, knob_targets(&self.entries));
        for (k, e) in self.knobs.iter_mut().zip(&self.entries) {
            let was = item_id(e).and_then(|id| old.iter().position(|o| item_id(o) == Some(id)));
            if let Some(v) = was.and_then(|i| knobs.get(i)) {
                *k = *v;
            }
        }
        self.l = with_text(self.s, |tr| layout(&self.entries, self.s, self.min_w, tr));
        let card = (self.l.card.w as i32, self.l.card.h as i32);
        (self.x, self.y, self.dir) = place(&self.anchor, self.work, self.s, card, Some(self.dir));
    }

    /// A mesma linha (ou botão de mídia) nos itens novos, se ela continua lá.
    /// Uma linha por item, na ordem deles: o índice serve para os dois.
    fn same_hot(&self, hot: Hot, old: &[Entry]) -> Option<Hot> {
        match hot {
            Hot::Media(_) => self.entries.iter().any(|e| matches!(e, Entry::Header(_))).then_some(hot),
            Hot::Row(r) => {
                let id = old.get(r).and_then(item_id)?;
                self.entries.iter().position(|e| item_id(e) == Some(id) && selectable(e)).map(Hot::Row)
            }
        }
    }

    /// O que está embaixo do ponteiro (`p`, na tela), depois de o layout mudar.
    fn hover(&mut self, p: POINT) {
        let m = (MARGIN * self.s) as i32;
        self.hot = self.hit((p.x - self.x + m) as f32, (p.y - self.y + m) as f32);
    }

    fn hit(&self, x: f32, y: f32) -> Option<Hot> {
        if let Some((id, _)) = self.l.media.iter().find(|(_, r)| r.contains(x, y)) {
            return Some(Hot::Media(*id));
        }
        let r = self.l.rows.iter().position(|r| r.rect.contains(x, y) && x >= self.l.card.x && x < self.l.card.right())?;
        selectable(&self.entries[self.l.rows[r].entry]).then_some(Hot::Row(r))
    }

    fn animating(&self) -> bool {
        let targets = knob_targets(&self.entries);
        self.opened.elapsed().as_secs_f32() < 0.26 || self.knobs.iter().zip(&targets).any(|(a, b)| (a - b).abs() > 0.002)
    }

    fn step(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().clamp(0.0, 0.05);
        self.last = now;
        let targets = knob_targets(&self.entries);
        for (k, t) in self.knobs.iter_mut().zip(targets) {
            let d = t - *k;
            *k = if d.abs() < 0.002 { t } else { *k + d * (1.0 - (-dt * 22.0).exp()) };
        }
    }

    fn render(&mut self) {
        let s = self.s;
        let (w, h) = (self.l.w.round() as i32, self.l.h.round() as i32);
        Surface::ensure(&mut self.surface, w, h);
        let Some(mut surf) = self.surface.take() else { return };
        let t = self.opened.elapsed().as_secs_f32();
        let e = ui::ease_enter(t / 0.24);
        {
            let mut cv = surf.canvas();
            cv.clear();
            with_text(s, |tr| self.draw(&mut cv, tr));
        }
        let slide = (1.0 - e) * 10.0 * s * self.dir;
        surf.present_at(self.hwnd, self.x - (MARGIN * s) as i32, self.y as f32 - MARGIN * s + slide, ui::ease_enter((t / 0.16).min(1.0)));
        self.surface = Some(surf);
    }

    fn draw(&self, cv: &mut Canvas, tr: &mut TextRenderer) {
        let s = self.s;
        let dark = self.opts.dark;
        let fg: Rgb = if dark { [1.0; 3] } else { [0.0; 3] };
        let accent = self.opts.accent;
        let card = self.l.card;
        let st = self.opts.style;
        let radius = st.scale(8.0 * s);
        cv.drop_shadow(card, radius, 16.0 * s, 5.0 * s, if dark { 0.45 } else { 0.20 });
        let base: Rgb = if dark { [0.17, 0.17, 0.18] } else { [0.975, 0.975, 0.98] };
        match &self.backdrop {
            Some(b) => ui::acrylic(cv, card, radius, b, base, if dark { 0.82 } else { 0.78 }),
            None => cv.fill_round(card, radius, base, 0.98),
        }
        match st.look {
            crate::config::Look::Palco => {
                cv.stroke_round(card, radius, s, fg, if dark { 0.11 } else { 0.08 });
                // Brilho fino no topo (elevação).
                cv.fill_rrect_ca(card.x, card.y, card.right(), card.bottom(), radius, |_, y| ([1.0; 3], if y < card.y + 1.5 * s { 0.06 } else { 0.0 }));
            }
            _ => crate::look::finish(cv, card, radius, st, dark, 0.0, s),
        }
        let hl_r = st.scale(4.0 * s);

        let tx0 = if self.l.has_icons { 44.0 * s } else { 18.0 * s };
        for (ri, row) in self.l.rows.iter().enumerate() {
            let r = row.rect;
            match &self.entries[row.entry] {
                Entry::Separator => {
                    cv.fill_rrect(Edges { x0: r.x, y0: r.cy().round(), x1: r.right(), y1: r.cy().round() + s }, 0.0, if dark { 0.09 } else { 0.08 }, fg);
                }
                Entry::Header(hd) => self.draw_header(cv, tr, r, hd, fg, accent),
                Entry::Item(it) => {
                    let hl = RectF::new(r.x + PAD * s, r.y + 2.0 * s, r.w - 2.0 * PAD * s, r.h - 4.0 * s);
                    let hot = self.hot == Some(Hot::Row(ri));
                    let selected = matches!(it.kind, Kind::Radio(true));
                    if hot && it.enabled {
                        let a = if self.pressed == Some(Hot::Row(ri)) {
                            0.035
                        } else if dark {
                            0.075
                        } else {
                            0.055
                        };
                        cv.fill_round(hl, hl_r, fg, a);
                    } else if selected {
                        cv.fill_round(hl, hl_r, fg, if dark { 0.05 } else { 0.04 });
                    }
                    if selected {
                        cv.fill_round(RectF::new(hl.x, hl.cy() - 8.0 * s, 3.0 * s, 16.0 * s), 1.5 * s, accent, 1.0);
                    }
                    let a = if it.enabled { 1.0 } else { 0.38 };
                    if !it.icon.is_empty() {
                        ui::glyph(
                            &mut DrawCtx { cv, tr, s },
                            RectF::new(r.x + 12.0 * s, r.y, 22.0 * s, r.h),
                            it.icon,
                            Ink { font: Font::IconMd, c: fg, a: 0.88 * a },
                        );
                    }
                    let right_pad = if matches!(it.kind, Kind::Toggle(_)) { 64.0 * s } else { 14.0 * s };
                    ui::text(
                        &mut DrawCtx { cv, tr, s },
                        &it.text,
                        RectF::new(r.x + tx0, r.y, r.w - tx0 - right_pad, r.h),
                        Ink { font: if selected { Font::BodyStrong } else { Font::Body }, c: fg, a: 0.95 * a },
                    );
                    if let Kind::Toggle(_) = it.kind {
                        let k = self.knobs.get(row.entry).copied().unwrap_or(0.0);
                        let sw = RectF::new(r.right() - 16.0 * s - 36.0 * s, r.cy() - 9.0 * s, 36.0 * s, 18.0 * s);
                        crate::look::switch(
                            cv,
                            sw,
                            st,
                            &crate::look::Switch { e: ui::ease_move(k), on_c: accent, knob_on: on_color(accent), fg, en: a, hot: 0.0 },
                            s,
                        );
                    }
                }
            }
        }
    }

    fn draw_header(&self, cv: &mut Canvas, tr: &mut TextRenderer, r: RectF, hd: &Header, fg: Rgb, accent: Rgb) {
        let s = self.s;
        let art = RectF::new(r.x + 12.0 * s, r.cy() - 22.0 * s, 44.0 * s, 44.0 * s);
        match &hd.art {
            Some(a) => {
                cv.drop_shadow(art, 6.0 * s, 8.0 * s, 2.0 * s, 0.25);
                cv.draw_image_cover(art, a, 6.0 * s, 1.0);
                cv.stroke_round(art, 6.0 * s, s, [1.0; 3], 0.10);
            }
            None => {
                cv.fill_round(art, 6.0 * s, accent, 0.22);
                ui::glyph(&mut DrawCtx { cv, tr, s }, art, crate::text::G_MUSIC, Ink { font: Font::Icon, c: fg, a: 0.9 });
            }
        }
        let tx = art.right() + 12.0 * s;
        let tw = self.l.media.first().map(|m| m.1.x).unwrap_or(r.right()) - tx - 8.0 * s;
        ui::text(&mut DrawCtx { cv, tr, s }, &hd.title, RectF::new(tx, r.cy() - 20.0 * s, tw, 20.0 * s), Ink { font: Font::BodyStrong, c: fg, a: 1.0 });
        ui::text(&mut DrawCtx { cv, tr, s }, &hd.subtitle, RectF::new(tx, r.cy() + 1.0 * s, tw, 18.0 * s), Ink { font: Font::Caption, c: fg, a: 0.66 });
        for (id, b) in &self.l.media {
            let hot = self.hot == Some(Hot::Media(*id));
            let enabled = match *id {
                ID_PREV => hd.can_prev,
                ID_NEXT => hd.can_next,
                _ => hd.can_toggle,
            };
            let a = if enabled { 1.0 } else { 0.35 };
            if *id == ID_PLAY {
                let k = if self.pressed == Some(Hot::Media(*id)) {
                    0.92
                } else if hot {
                    1.06
                } else {
                    1.0
                };
                let d = 30.0 * s * k;
                let c = RectF::new(b.cx() - d / 2.0, b.cy() - d / 2.0, d, d);
                cv.fill_circle(c.cx(), c.cy(), d / 2.0, accent, a);
                ui::glyph(&mut DrawCtx { cv, tr, s }, c, if hd.playing { G_PAUSE } else { G_PLAY }, Ink { font: Font::IconSmall, c: on_color(accent), a });
            } else {
                if hot && enabled {
                    cv.fill_circle(b.cx(), b.cy(), 15.0 * s, fg, if self.opts.dark { 0.08 } else { 0.06 });
                }
                ui::glyph(&mut DrawCtx { cv, tr, s }, *b, if *id == ID_PREV { G_PREV } else { G_NEXT }, Ink { font: Font::IconSmall, c: fg, a: 0.9 * a });
            }
        }
        // Linha sutil separando o cabeçalho dos itens.
        let _ = lerp3;
    }

    fn activate(&mut self, hot: Hot) {
        match hot {
            Hot::Media(id) => KEEP.with(|k| k.borrow_mut().push(id)),
            Hot::Row(r) => {
                let Entry::Item(it) = &self.entries[self.l.rows[r].entry] else { return };
                if !it.enabled {
                    return;
                }
                match it.kind {
                    Kind::Toggle(_) => KEEP.with(|k| k.borrow_mut().push(it.id)),
                    _ => self.result = Some(Some(it.id)),
                }
            }
        }
    }

    fn move_key(&mut self, step: i32) {
        self.keyboard = true;
        let n = self.l.rows.len() as i32;
        let mut i = match self.hot {
            Some(Hot::Row(r)) => r as i32,
            _ => {
                if step > 0 {
                    -1
                } else {
                    n
                }
            }
        };
        for _ in 0..n {
            i = (i + step).rem_euclid(n);
            if selectable(&self.entries[self.l.rows[i as usize].entry]) {
                self.hot = Some(Hot::Row(i as usize));
                return;
            }
        }
    }
}

// ---------------------------------------------------------------- janela

/// # Safety
/// Só o Windows chama, com as mensagens da janela do menu.
unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let xy = || ((lp.0 & 0xffff) as i16 as f32, ((lp.0 >> 16) & 0xffff) as i16 as f32);
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_ACTIVATE as isize),
        WM_MOUSEMOVE => {
            let (x, y) = xy();
            with_state(|st| {
                let h = st.hit(x, y);
                if h != st.hot && (h.is_some() || !st.keyboard) {
                    st.hot = h;
                    st.keyboard = false;
                    st.render();
                }
            });
            return LRESULT(0);
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let (x, y) = xy();
            with_state(|st| {
                // Fora do cartão: fecha (o clique é "gasto" aqui, como nos menus do Windows).
                if !st.l.card.contains(x, y) {
                    st.result = Some(None);
                    return;
                }
                st.pressed = st.hit(x, y);
                st.render();
            });
            return LRESULT(0);
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let (x, y) = xy();
            with_state(|st| {
                let h = st.hit(x, y);
                if let Some(h) = h
                    && st.pressed == Some(h)
                {
                    st.activate(h);
                }
                st.pressed = None;
                st.render();
            });
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            let vk = wp.0 as u16;
            with_state(|st| {
                if vk == VK_ESCAPE.0 {
                    st.result = Some(None);
                } else if vk == VK_DOWN.0 {
                    st.move_key(1);
                } else if vk == VK_UP.0 {
                    st.move_key(-1);
                } else if vk == VK_RETURN.0 || vk == VK_SPACE.0 {
                    if let Some(h) = st.hot {
                        st.activate(h);
                    }
                }
                st.render();
            });
            return LRESULT(0);
        }
        WM_ACTIVATE if (wp.0 & 0xffff) as u32 == WA_INACTIVE => {
            with_state(|st| {
                if st.result.is_none() {
                    st.result = Some(None);
                }
            });
        }
        WM_CAPTURECHANGED => {
            if HWND(lp.0 as *mut _) != hwnd {
                with_state(|st| {
                    if st.result.is_none() {
                        st.result = Some(None);
                    }
                });
            }
            return LRESULT(0);
        }
        _ => {}
    }
    // SAFETY: os argumentos são os que o Windows entregou a este procedimento, sem mudança e na
    // thread da janela; o código acima só lê o `lParam` como número.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

fn class() -> windows::core::PCWSTR {
    static ONCE: std::sync::Once = std::sync::Once::new();
    let name = w!("TaskbeatMenu");
    // SAFETY: o nome da classe é literal e o `wndproc` é uma função, os dois `'static`; o
    // `WNDCLASSEXW` só é lido na chamada, com o `cbSize` dele. O cursor é do sistema (compartilhado).
    ONCE.call_once(|| unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None).map(Into::into).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            lpszClassName: name,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });
    name
}

fn monitor_info(pt: POINT) -> (RECT, f32) {
    // SAFETY: o `MONITORINFO` (com o `cbSize` que a API confere) e os dois DPIs são desta pilha e
    // só escritos durante as chamadas. Monitor que saiu nesse meio-tempo é erro: ficam os valores iniciais.
    unsafe {
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut mi);
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        (mi.rcWork, dx.max(96) as f32 / 96.0)
    }
}

/// Mostra o menu e espera a escolha. `on_keep(id)`: interruptor ou botão de
/// mídia clicado (o menu continua aberto); devolve os itens atualizados.
pub fn popup(owner: HWND, entries: Vec<Entry>, anchor: Anchor, opts: Options, on_keep: &mut dyn FnMut(u32) -> Option<Vec<Entry>>) -> Option<u32> {
    if STATE.with(|s| s.borrow().is_some()) {
        return None;
    }
    let pt = match &anchor {
        Anchor::Cursor(p) => *p,
        Anchor::Below(r) => POINT { x: r.left, y: r.bottom },
    };
    let (work, s) = monitor_info(pt);
    let min_w = match &anchor {
        Anchor::Below(r) => opts.min_width.max((r.right - r.left) as f32 / s),
        Anchor::Cursor(_) => opts.min_width,
    };
    let l = with_text(s, |tr| layout(&entries, s, min_w, tr));
    let (cw, ch) = (l.card.w as i32, l.card.h as i32);
    let (x, y, dir) = place(&anchor, work, s, (cw, ch), None);

    let backdrop = capture_backdrop((x, y, cw, ch), 30.0 * s).map(Arc::new);
    // SAFETY: a classe já está registrada (`class`), os textos são literais e não há `lpParam` para o
    // `wndproc` ler. Um `owner` que já não exista faz a criação falhar.
    let hwnd = unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None).map(Into::into).unwrap_or_default();
        match CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class(),
            w!("Taskbeat"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            Some(owner),
            None,
            Some(hinst),
            None,
        ) {
            Ok(h) => h,
            Err(_) => return None,
        }
    };
    let knobs = knob_targets(&entries);
    let now = Instant::now();
    STATE.with(|st| {
        *st.borrow_mut() = Some(State {
            hwnd,
            entries,
            opts,
            s,
            l,
            anchor,
            work,
            min_w,
            x,
            y,
            dir,
            hot: None,
            pressed: None,
            knobs,
            opened: now,
            last: now,
            backdrop,
            surface: None,
            result: None,
            keyboard: false,
        });
    });
    with_state(|st| st.render());
    let pacer = Pacer::new(Target::Event);
    // SAFETY: a janela é desta thread, criada acima e destruída só no fim desta função. As mensagens que
    // estas chamadas mandam voltam ao `wndproc`, e nenhum empréstimo do `STATE` está aberto aqui.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        SetCapture(hwnd);
    }
    if let Some(p) = &pacer {
        // SAFETY: só um ponto por valor; fora de todas as telas, vem o monitor mais perto.
        p.set_monitor(unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) });
    }

    let mut quit = None;
    let mut msg = MSG::default();
    loop {
        if with_state(|st| st.result.is_some()).unwrap_or(true) {
            break;
        }
        let animating = with_state(|st| st.animating()).unwrap_or(false);
        if let Some(p) = &pacer {
            p.set_active(animating);
        }
        let handles: Vec<HANDLE> = pacer.as_ref().map(|p| vec![p.event()]).unwrap_or_default();
        let timeout = if animating && pacer.is_none() { 16 } else { INFINITE };
        // SAFETY: o evento em `handles` é do `pacer`, que só é solto depois do laço, e a fatia vai com o
        // tamanho dela, viva até a espera voltar.
        let r = unsafe { MsgWaitForMultipleObjects(if handles.is_empty() { None } else { Some(&handles) }, false, timeout, QS_ALLINPUT) };
        // SAFETY: `msg` é desta pilha, e cada mensagem vai ao `DispatchMessageW` como o `PeekMessageW` a
        // deixou, na thread dona da fila.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    quit = Some(msg.wParam.0 as i32);
                    break;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if quit.is_some() {
            break;
        }
        // Interruptor / mídia: atualiza os itens sem fechar.
        let keep: Vec<u32> = KEEP.with(|k| std::mem::take(&mut *k.borrow_mut()));
        for id in keep {
            if let Some(new) = on_keep(id) {
                let mut p = POINT::default();
                // SAFETY: `p` é desta pilha e a API só escreve nele durante a chamada.
                let cursor = unsafe { GetCursorPos(&mut p).is_ok() };
                with_state(|st| {
                    st.replace_entries(new);
                    if cursor && !st.keyboard {
                        st.hover(p);
                    }
                });
            }
        }
        let _ = r;
        with_state(|st| {
            st.step();
            st.render();
        });
    }
    let result = STATE.with(|st| st.borrow_mut().take()).and_then(|st| st.result).flatten();
    // SAFETY: a janela foi criada nesta thread, que é a única que pode destruí-la. O `STATE` já saiu do
    // lugar: as mensagens do fim (`WM_CAPTURECHANGED`, `WM_DESTROY`) não acham estado nenhum.
    unsafe {
        if GetCapture() == hwnd {
            let _ = ReleaseCapture();
        }
        let _ = DestroyWindow(hwnd);
        if let Some(code) = quit {
            PostQuitMessage(code);
        }
    }
    drop(pacer);
    let _ = tr;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const LYRICS: u32 = 10;
    const LOCK: u32 = 11;
    const AUTOSTART: u32 = 12;
    const EXIT: u32 = 13;

    /// Um menu como o da bandeja: cabeçalho só com música, "Travar" só com a letra.
    fn entries(music: bool, lyrics: bool) -> Vec<Entry> {
        let mut v = Vec::new();
        if music {
            v.push(Entry::Header(Header {
                art: None,
                title: "Título".into(),
                subtitle: "Artista".into(),
                playing: true,
                can_prev: true,
                can_next: true,
                can_toggle: true,
            }));
            v.push(Entry::Separator);
        }
        v.push(Entry::toggle(LYRICS, "{E7F0}", "Letra na tela", lyrics, true));
        if lyrics {
            v.push(Entry::action(LOCK, "{E72E}", "Travar a letra"));
        }
        v.push(Entry::Separator);
        v.push(Entry::toggle(AUTOSTART, "{E7E8}", "Iniciar com o Windows", true, true));
        v.push(Entry::action(EXIT, "{E8BB}", "Sair do Taskbeat"));
        v
    }

    /// O estado do menu sem janela nenhuma.
    fn state(entries: Vec<Entry>) -> State {
        let cfg = crate::config::Config::default();
        let opts = Options { dark: true, accent: [0.2, 0.5, 1.0], min_width: 260.0, style: crate::look::Style::of(&cfg) };
        let l = with_text(1.0, |tr| layout(&entries, 1.0, opts.min_width, tr));
        let knobs = knob_targets(&entries);
        let now = Instant::now();
        State {
            hwnd: HWND::default(),
            entries,
            opts,
            s: 1.0,
            l,
            anchor: Anchor::Cursor(POINT { x: 1900, y: 1030 }),
            work: RECT { left: 0, top: 0, right: 1920, bottom: 1040 },
            min_w: 260.0,
            x: 0,
            y: 0,
            dir: 1.0,
            hot: None,
            pressed: None,
            knobs,
            opened: now,
            last: now,
            backdrop: None,
            surface: None,
            result: None,
            keyboard: false,
        }
    }

    /// Cada linha desenhada e clicada é a do próprio item.
    fn check(st: &mut State) {
        let (w, h) = (st.l.w.round() as usize, st.l.h.round() as usize);
        let mut px = vec![0u32; w * h];
        with_text(st.s, |tr| st.draw(&mut Canvas::new(w, h, &mut px), tr));
        for k in 0..st.l.rows.len() {
            let r = st.l.rows[k].rect;
            // Longe dos botões de mídia do cabeçalho.
            let hot = st.hit(r.x + 20.0, r.cy());
            match &st.entries[k] {
                Entry::Item(it) => {
                    assert_eq!(hot, Some(Hot::Row(k)));
                    let Some(Hot::Row(r)) = hot else { unreachable!() };
                    let Entry::Item(got) = &st.entries[st.l.rows[r].entry] else { panic!("a linha {r} não é um item") };
                    assert_eq!(got.id, it.id);
                }
                _ => assert_eq!(hot, None),
            }
        }
        assert_eq!(st.l.rows.len(), st.entries.len());
        assert_eq!(st.l.media.len(), if matches!(st.entries.first(), Some(Entry::Header(_))) { 3 } else { 0 });
    }

    #[test]
    fn encolher_os_itens_refaz_o_layout() {
        // A letra é desligada (sai "Travar") e a música some (sai o cabeçalho).
        let mut st = state(entries(true, true));
        check(&mut st);
        st.replace_entries(entries(true, false));
        check(&mut st);
        st.replace_entries(entries(false, false));
        check(&mut st);
    }

    #[test]
    fn crescer_os_itens_refaz_o_layout() {
        let mut st = state(entries(false, false));
        st.replace_entries(entries(false, true));
        check(&mut st);
        st.replace_entries(entries(true, true));
        check(&mut st);
    }

    /// Preso embaixo: o pé do cartão fica no lugar, e o lado em que ele abriu
    /// não muda. Um menu mais alto que a tela não dá panic no `clamp`.
    #[test]
    fn a_altura_muda_com_o_pe_parado() {
        let mut st = state(entries(true, true));
        st.replace_entries(entries(true, true));
        let foot = st.y + st.l.card.h as i32;
        let tall = st.l.card.h;
        st.replace_entries(entries(false, false));
        assert!(st.l.card.h < tall);
        assert_eq!((st.y + st.l.card.h as i32, st.dir), (foot, 1.0));
        st.replace_entries(entries(true, true));
        assert_eq!((st.y + st.l.card.h as i32, st.dir), (foot, 1.0));
        st.work = RECT { left: 0, top: 0, right: 100, bottom: 60 };
        st.replace_entries(entries(true, true));
        assert_eq!((st.x, st.y), (4, 4));
    }

    /// O que está marcado segue o item pelo id, e some com ele.
    #[test]
    fn a_marca_segue_o_item() {
        let mut st = state(entries(true, true));
        let row = |st: &State, id| st.entries.iter().position(|e| item_id(e) == Some(id)).map(Hot::Row);
        st.hot = row(&st, LOCK);
        st.pressed = row(&st, EXIT);
        st.replace_entries(entries(true, false));
        assert_eq!((st.hot, st.pressed), (None, row(&st, EXIT)));
        st.hot = Some(Hot::Media(ID_PLAY));
        st.replace_entries(entries(true, true));
        assert_eq!((st.hot, st.pressed), (Some(Hot::Media(ID_PLAY)), row(&st, EXIT)));
        st.replace_entries(entries(false, true));
        assert_eq!(st.hot, None);
        // Debaixo do ponteiro, o item novo.
        let r = st.l.rows[1].rect;
        st.hover(POINT { x: st.x + (r.cx() - MARGIN) as i32, y: st.y + (r.cy() - MARGIN) as i32 });
        assert_eq!(st.hot, row(&st, LOCK));
    }

    /// As bolinhas continuam de onde estavam, casadas pelo id: um item novo no
    /// meio não herda a do vizinho.
    #[test]
    fn as_bolinhas_seguem_o_item() {
        let mut st = state(entries(false, true));
        let at = |st: &State, id| st.entries.iter().position(|e| item_id(e) == Some(id)).unwrap();
        assert_eq!((st.knobs[at(&st, LYRICS)], st.knobs[at(&st, AUTOSTART)]), (1.0, 1.0));
        st.replace_entries(entries(false, false));
        // "Letra" anima de 1 até 0; "Iniciar" fica ligado, sem piscar.
        assert_eq!((st.knobs[at(&st, LYRICS)], st.knobs[at(&st, AUTOSTART)]), (1.0, 1.0));
        assert!(st.animating());
        st.replace_entries(entries(true, true));
        assert_eq!((st.knobs[at(&st, LYRICS)], st.knobs[at(&st, AUTOSTART)]), (1.0, 1.0));
        assert_eq!(st.knobs.len(), st.entries.len());
    }
}
