//! Cache das máscaras de texto (as três plataformas). A chave não aloca: é o
//! hash do texto com a fonte, a caixa e o alinhamento, e o texto de verdade
//! fica no valor, para conferir colisões. Uma consulta que acha o texto não
//! aloca nada (era um `String` por consulta, no widget parado: D8).
//!
//! O `raw_entry` saiu da std no 1.87, e o `Borrow` não serve para uma chave
//! em tupla: por isso o hash do texto vai pronto na chave.

use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

/// Hash do texto (FxHash): rápido, sem alocar, e a colisão é conferida.
pub fn hash_text(s: &str) -> u64 {
    const K: u64 = 0x517c_c1b7_2722_0a95;
    let mut h: u64 = 0;
    let (chunks, r) = s.as_bytes().as_chunks::<8>();
    for c in chunks {
        h = (h.rotate_left(5) ^ u64::from_le_bytes(*c)).wrapping_mul(K);
    }
    let mut tail = [0u8; 8];
    tail[..r.len()].copy_from_slice(r);
    h = (h.rotate_left(5) ^ u64::from_le_bytes(tail)).wrapping_mul(K);
    (h.rotate_left(5) ^ s.len() as u64).wrapping_mul(K)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Key<F, A> {
    text: u64,
    font: F,
    w: i32,
    /// Altura da caixa; negativa: "quebrado em N linhas" (`mask_wrapped`).
    h: i32,
    align: A,
}

struct Slot<M> {
    text: Box<str>,
    value: Rc<M>,
    used: u64,
    bytes: usize,
}

/// Cache de máscaras: até `capacity` entradas e, com `budget`, até tantos
/// bytes de máscara. Cheia, descarta a metade usada há mais tempo.
pub struct TextCache<F, A, M> {
    map: HashMap<Key<F, A>, Slot<M>>,
    tick: u64,
    capacity: usize,
    budget: usize,
    bytes: usize,
    size: fn(&M) -> usize,
}

impl<F: Copy + Eq + Hash, A: Copy + Eq + Hash, M> TextCache<F, A, M> {
    /// `budget`: limite em bytes (0 = só a `capacity`); `size`: bytes de uma máscara.
    pub fn new(capacity: usize, budget: usize, size: fn(&M) -> usize) -> Self {
        Self { map: HashMap::new(), tick: 0, capacity, budget, bytes: 0, size }
    }

    #[cfg(not(target_os = "linux"))]
    pub fn set_capacity(&mut self, n: usize) {
        self.capacity = n.max(16);
    }

    pub fn clear(&mut self) {
        self.map.clear();
        self.bytes = 0;
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.map.len()
    }

    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// A máscara guardada, sem alocar. Uma colisão de hash (texto diferente)
    /// conta como ausente: o `insert` substitui.
    pub fn get(&mut self, text: &str, font: F, w: i32, h: i32, align: A) -> Option<Rc<M>> {
        self.tick += 1;
        let key = Key { text: hash_text(text), font, w, h, align };
        let slot = self.map.get_mut(&key)?;
        if &*slot.text != text {
            return None;
        }
        slot.used = self.tick;
        Some(slot.value.clone())
    }

    pub fn insert(&mut self, text: &str, font: F, w: i32, h: i32, align: A, value: Rc<M>) {
        // Um passo por inserção: sem isso, entradas do mesmo quadro empatam, e
        // `drop_half` levaria todas.
        self.tick += 1;
        let bytes = (self.size)(&value) + text.len();
        while !self.map.is_empty() && (self.map.len() >= self.capacity || (self.budget > 0 && self.bytes + bytes > self.budget)) {
            self.drop_half();
        }
        let key = Key { text: hash_text(text), font, w, h, align };
        if let Some(old) = self.map.insert(key, Slot { text: text.into(), value, used: self.tick, bytes }) {
            self.bytes -= old.bytes;
        }
        self.bytes += bytes;
    }

    /// Descarta a metade usada há mais tempo.
    fn drop_half(&mut self) {
        let mut ticks: Vec<u64> = self.map.values().map(|s| s.used).collect();
        ticks.sort_unstable();
        let cut = ticks[ticks.len() / 2];
        self.map.retain(|_, s| s.used > cut);
        self.bytes = self.map.values().map(|s| s.bytes).sum();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type C = TextCache<u8, u8, Vec<u8>>;

    fn cache(cap: usize, budget: usize) -> C {
        TextCache::new(cap, budget, |v| v.len())
    }

    #[test]
    fn acha_e_distingue_a_caixa_e_a_fonte() {
        let mut c = cache(16, 0);
        c.insert("a", 1, 10, 20, 0, Rc::new(vec![1]));
        assert!(c.get("a", 1, 10, 20, 0).is_some());
        assert!(c.get("a", 2, 10, 20, 0).is_none());
        assert!(c.get("a", 1, 11, 20, 0).is_none());
        assert!(c.get("b", 1, 10, 20, 0).is_none());
    }

    /// Colisão de hash: não devolve a máscara do outro texto.
    #[test]
    fn colisao_nao_devolve_o_outro_texto() {
        let mut c = cache(16, 0);
        // A mesma chave à força (mesmo hash): o valor guarda o texto.
        let k = Key { text: hash_text("um"), font: 1u8, w: 1, h: 1, align: 0u8 };
        c.map.insert(k, Slot { text: "outro".into(), value: Rc::new(vec![]), used: 1, bytes: 0 });
        assert!(c.get("um", 1, 1, 1, 0).is_none());
        c.insert("um", 1, 1, 1, 0, Rc::new(vec![9]));
        assert_eq!(c.get("um", 1, 1, 1, 0).unwrap()[0], 9);
        assert_eq!(c.len(), 1);
    }

    #[test]
    fn metade_mais_antiga_sai_quando_enche() {
        let mut c = cache(4, 0);
        for i in 0..4 {
            c.insert(&i.to_string(), 0, 0, 0, 0, Rc::new(vec![0; 8]));
        }
        assert!(c.get("3", 0, 0, 0, 0).is_some());
        c.insert("4", 0, 0, 0, 0, Rc::new(vec![0; 8]));
        assert!(c.len() <= 4);
        assert!(c.get("4", 0, 0, 0, 0).is_some());
        assert!(c.get("0", 0, 0, 0, 0).is_none());
    }

    /// O orçamento é em bytes: máscaras grandes saem antes de estourar.
    #[test]
    fn orcamento_em_bytes() {
        let mut c = cache(1000, 1000);
        for i in 0..100 {
            c.insert(&i.to_string(), 0, 0, 0, 0, Rc::new(vec![0; 100]));
            assert!(c.bytes() <= 1000, "{}", c.bytes());
        }
        assert!(c.len() >= 3, "{}", c.len());
        // Uma máscara maior que o orçamento inteiro ainda entra (sem laço sem fim).
        c.insert("enorme", 0, 0, 0, 0, Rc::new(vec![0; 5000]));
        assert!(c.get("enorme", 0, 0, 0, 0).is_some());
    }

    /// Consultar um texto guardado não aloca (era um `String` por consulta).
    #[test]
    fn consulta_nao_aloca() {
        let mut c = cache(16, 0);
        c.insert("um texto qualquer", 1, 10, 20, 0, Rc::new(vec![1]));
        let (_, n) = crate::alloc_count::count(|| c.get("um texto qualquer", 1, 10, 20, 0).is_some());
        assert_eq!(n, 0);
    }

    #[test]
    fn hash_estavel_e_diferente() {
        assert_eq!(hash_text("abc"), hash_text("abc"));
        assert_ne!(hash_text("abc"), hash_text("abd"));
        assert_ne!(hash_text("a"), hash_text("a\0"));
    }
}
