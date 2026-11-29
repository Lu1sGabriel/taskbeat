//! Busca nas opções.

use super::*;

/// Texto sem acentos e em minúsculas (busca).
fn fold(t: &str) -> String {
    t.chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            'ñ' | 'Ñ' => 'n',
            'ß' => 's',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

/// Resultados da busca: (página, grupo, item) das opções que batem com `q`.
pub(super) fn search_hits(q: &str) -> Vec<(usize, &'static str, usize)> {
    let q = fold(q.trim());
    if q.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (pi, page) in PAGES.iter().enumerate().skip(1) {
        for (name, a, b) in sections(page) {
            for i in a..b {
                let Row { title, desc, kind, .. } = &page.items[i] else { continue };
                if matches!(kind, Kind::Expander | Kind::Link(_)) {
                    continue;
                }
                // No idioma da tela e também em português (o texto original).
                let hay = format!("{} {} {} {} {} {}", fold(tr(title)), fold(tr(desc)), fold(tr(name)), fold(tr(page.name)), fold(title), fold(desc));
                if q.split_whitespace().all(|w| hay.contains(w)) {
                    out.push((pi, name, i));
                }
            }
        }
    }
    out
}

impl Ui {
    /// Tecla digitada na busca (`ch`: o caractere de `WM_CHAR`).
    pub(super) fn search_char(&mut self, ch: u32) {
        match ch {
            8 => {
                self.search.pop();
            }
            13 => return,
            27 => {
                self.search.clear();
                self.search_focus = false;
            }
            _ => match char::from_u32(ch).filter(|c| !c.is_control()) {
                Some(c) if self.search.chars().count() < 40 => self.search.push(c),
                _ => return,
            },
        }
        self.reset_view();
        self.page_anim_pending = false;
        self.schedule();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A busca acha opções em qualquer página, sem ligar para acentos.
    #[test]
    fn busca_acha_sem_acento() {
        let hits = search_hits("opacidade");
        assert!(hits.iter().any(|(p, _, _)| PAGES[*p].name == "Barra de tarefas"));
        assert!(hits.iter().any(|(p, _, _)| PAGES[*p].name == "Caps Lock"));
        let hits = search_hits("aleatorio");
        assert!(!hits.is_empty());
        assert!(search_hits("zzzz nada").is_empty());
    }
}
