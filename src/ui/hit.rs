//! O que está sob o mouse no widget e no card.

use super::*;

impl WLayout {
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        if let Some(i) = self.launch.iter().position(|r| r.contains(x, y)) {
            return Some(Hit::Launch(i as u8));
        }
        [
            (self.shuffle, Hit::Shuffle),
            (self.prev, Hit::Prev),
            (self.play, Hit::Play),
            (self.next, Hit::Next),
            (self.repeat, Hit::Repeat),
            (self.info, Hit::Info),
        ]
        .iter()
        .find(|(r, _)| r.is_some_and(|r| r.contains(x, y)))
        .map(|(_, h)| *h)
    }

    pub(super) fn rect(&self, h: Hit) -> Option<RectF> {
        match h {
            Hit::Info => self.info,
            Hit::Shuffle => self.shuffle,
            Hit::Prev => self.prev,
            Hit::Play => self.play,
            Hit::Next => self.next,
            Hit::Repeat => self.repeat,
            _ => None,
        }
    }
}

impl CLayout {
    /// Trilho do slider do app `i` no mixer.
    pub fn mix_track(&self, i: usize, s: f32) -> Option<(f32, f32)> {
        self.mixer_rows.get(i).map(|(_, r, _)| (r.x + 6.0 * s, r.right() - 6.0 * s))
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        if let Some(i) = self.launch.iter().position(|r| r.contains(x, y)) {
            return Some(Hit::Launch(i as u8));
        }
        if self.mixer_btn.is_some_and(|r| r.contains(x, y)) {
            return Some(Hit::MixToggle);
        }
        // Linhas do mixer: só a parte que já está à vista (abrindo, rolando).
        if self.mixer_open > 0.5 && self.mixer_area.contains(x, y) {
            if self.mixer_dev.contains(x, y) {
                return Some(Hit::MixDevice);
            }
            let list = self.mixer_list.contains(x, y);
            for (i, (_, slider, mute)) in self.mixer_rows.iter().enumerate().filter(|_| list) {
                if mute.contains(x, y) {
                    return Some(Hit::MixMute(i as u8));
                }
                if slider.contains(x, y) {
                    return Some(Hit::MixVol(i as u8));
                }
            }
        }
        let all = [
            (Some(self.shuffle), Hit::Shuffle),
            (Some(self.prev), Hit::Prev),
            (Some(self.play), Hit::Play),
            (Some(self.next), Hit::Next),
            (Some(self.repeat), Hit::Repeat),
            (self.seek, Hit::Seek),
            (self.vol_btn, Hit::VolBtn),
            (self.vol, Hit::Vol),
            (self.lyrics, Hit::Lyrics),
            (self.source, Hit::Source),
        ];
        if let Some(h) = all.iter().find(|(r, _)| r.is_some_and(|r| r.contains(x, y))).map(|(_, h)| *h) {
            return Some(h);
        }
        self.card.contains(x, y).then_some(Hit::Info)
    }

    pub fn vol_track(&self, s: f32) -> Option<(f32, f32)> {
        self.vol.map(|r| (r.x + 4.0 * s, r.right() - 1.0 * s))
    }

    pub fn seek_track(&self, s: f32) -> Option<(f32, f32)> {
        self.seek.map(|r| (r.x + 1.0 * s, r.right() - 1.0 * s))
    }
}

/// Em qual posição da linha de atalhos cai um atalho solto no x `x`.
pub fn launch_drop_slot(slots: &[RectF], x: f32) -> usize {
    slots.iter().enumerate().min_by(|a, b| (a.1.cx() - x).abs().total_cmp(&(b.1.cx() - x).abs())).map(|(i, _)| i).unwrap_or(0)
}
