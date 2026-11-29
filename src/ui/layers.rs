//! Camadas e desfoques já desenhados, guardados entre os quadros.

use super::*;

/// Capa desfocada (em cache por imagem).
pub(crate) fn blurred(img: &Arc<Image>) -> Arc<Image> {
    blurred_cached(img, false)
}

/// Capa bem mais desfocada, quase só as cores dela espalhadas: no widget a
/// faixa é fina e larga, e detalhes da capa (um sol, um rosto) virariam manchas.
pub(super) fn color_wash(img: &Arc<Image>) -> Arc<Image> {
    blurred_cached(img, true)
}

fn blurred_cached(img: &Arc<Image>, wash: bool) -> Arc<Image> {
    let key = (img.id, wash);
    BLUR_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some(i) = c.iter().position(|(k, _)| *k == key) {
            let hit = c.remove(i);
            let b = hit.1.clone();
            c.push(hit);
            return b;
        }
        // Desfoca uma versão pequena (rápido); o desfoque esconde a ampliação.
        let b = if wash {
            let level = (0..8).find(|&k| img.w >> k <= 24).unwrap_or(8);
            Arc::new(img.mip(level).blurred(4))
        } else {
            let small = img.mip(if img.w >= 128 { 2 } else { 1 });
            Arc::new(small.blurred((small.w / 14).max(2)))
        };
        if c.len() >= 3 {
            c.remove(0);
        }
        c.push((key, b.clone()));
        b
    })
}

/// Chave de uma camada a partir de tudo que muda o desenho dela.
pub(crate) fn layer_key(parts: impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut h);
    h.finish()
}

/// Bits de um retângulo (para entrar em chaves de cache).
pub(super) fn rect_bits(r: RectF) -> [u32; 4] {
    [r.x.to_bits(), r.y.to_bits(), r.w.to_bits(), r.h.to_bits()]
}

/// Compõe a camada `key` (do tamanho do canvas) com opacidade `alpha`,
/// desenhando-a antes com `draw` se ainda não estiver guardada (quantas
/// ficam guardadas por tipo: ver `layer`).
pub(super) fn cached_layer(cv: &mut Canvas, tag: LayerTag, key: u64, alpha: f32, draw: impl FnOnce(&mut Canvas)) {
    let (w, h) = (cv.w, cv.h);
    with_layer(tag, key, w, h, draw, |px, w, h| cv.composite(0, 0, px, w, h, alpha));
}

/// A camada `key` de `w`×`h` (desenhada antes com `draw` se ainda não
/// estiver guardada), entregue a `use_it`.
fn with_layer(tag: LayerTag, key: u64, w: usize, h: usize, draw: impl FnOnce(&mut Canvas), use_it: impl FnOnce(&[u32], usize, usize)) {
    let px = layer(tag, key, w, h, draw);
    use_it(&px, w, h);
}

/// A camada `key` de `w`×`h`, desenhada com `draw` se ainda não estiver guardada.
pub(super) fn layer(tag: LayerTag, key: u64, w: usize, h: usize, draw: impl FnOnce(&mut Canvas)) -> Rc<Vec<u32>> {
    if let Some(px) = LAYERS.with(|cell| cell.borrow().iter().find(|l| l.tag == tag && l.key == key && l.w == w && l.h == h).map(|l| l.px.clone())) {
        return px;
    }
    // Quantas guardar por tipo: o widget, 2 (a troca de capa cruza a antiga
    // com a nova); o card e o "A seguir", uma só (são desenhados uma vez por
    // quadro, inteiros). A que sai tem a memória reaproveitada se ninguém
    // mais a usa (abrindo o mixer, a camada final é refeita a cada quadro).
    let keep = if tag == LayerTag::Widget { 2 } else { 1 };
    let recycled = LAYERS.with(|cell| {
        let mut layers = cell.borrow_mut();
        let same: Vec<usize> = layers.iter().enumerate().filter(|(_, l)| l.tag == tag).map(|(i, _)| i).collect();
        (same.len() >= keep).then(|| layers.remove(same[0])).and_then(|old| Rc::try_unwrap(old.px).ok())
    });
    let mut px = match recycled {
        Some(mut v) => {
            v.clear();
            v.resize(w * h, 0);
            v
        }
        None => vec![0u32; w * h],
    };
    draw(&mut Canvas::new(w, h, &mut px));
    let px = Rc::new(px);
    LAYERS.with(|cell| cell.borrow_mut().push(Layer { tag, key, w, h, px: px.clone() }));
    px
}

/// Linha da camada (altura `h0`) que vai na linha `y` de um canvas `grow`
/// linhas mais alto: em cima e embaixo iguais, a faixa `a..b` esticada.
pub(super) fn stretch_row(y: usize, a: usize, b: usize, grow: usize) -> usize {
    if y < a {
        y
    } else if y >= b + grow {
        y - grow
    } else {
        a + (y - a) * (b - a) / (b - a + grow)
    }
}

/// Libera as camadas guardadas de um tipo (ex.: o card fechou; vale também
/// para a camada final dele).
pub fn forget_layers(tag: LayerTag) {
    LAYERS.with(|cell| cell.borrow_mut().retain(|l| l.tag != tag && !(tag == LayerTag::Card && l.tag == LayerTag::CardFinal)));
    if tag == LayerTag::Card {
        CARD_BARS.with(|c| *c.borrow_mut() = None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Capa nova no mesmo endereço de uma já liberada não herda o desfoque
    /// dela (o cache era pelo endereço).
    #[test]
    fn desfoque_nao_herda_a_capa_liberada() {
        for _ in 0..20 {
            let red = Arc::new(Image::new(64, 64, vec![0xffff_0000; 64 * 64]));
            let _ = blurred(&red);
            drop(red);
            let blue = Arc::new(Image::new(64, 64, vec![0xff00_00ff; 64 * 64]));
            let b = blurred(&blue);
            let p = b.px[b.px.len() / 2];
            assert!(p & 0xff > (p >> 16) & 0xff, "desfoque da capa antiga: {p:08x}");
        }
    }
}
