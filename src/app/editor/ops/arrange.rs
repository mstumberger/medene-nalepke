//! Poravnava, vrstni red, brisanje, podvajanje in odložišče.
use super::*;
// ---------- poravnava in lepljenje ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
}

/// Premik, s katerim se okvir `b` poravna z okvirjem `to`.
fn align_delta(b: Rect, to: Rect, edge: Edge) -> (f64, f64) {
    let ((mx, my), (bx, by)) = (to.centre(), b.centre());
    match edge {
        Edge::Left => (to.x0 - b.x0, 0.0),
        Edge::Center => (mx - bx, 0.0),
        Edge::Right => (to.x1 - b.x1, 0.0),
        Edge::Top => (0.0, to.y0 - b.y0),
        Edge::Middle => (0.0, my - by),
        Edge::Bottom => (0.0, to.y1 - b.y1),
    }
}

/// Poravna plast z okvirjem `to` (npr. varni rob nalepke). Besedilo v krogu pozna le sredini:
/// Center postavi besedilo na vrh oziroma dno kroga, Middle krog na sredino nalepke.
pub fn align_layer(t: &mut Template, idx: usize, g: &Geom, to: Rect, edge: Edge) {
    let frame = Frame::new(&t.shape);
    let Some(l) = t.elements.get_mut(idx) else { return };
    if let (Element::Text(te), Geom::Arc { .. }) = (&mut l.el, g) {
        match (edge, &frame) {
            (Edge::Center, Frame::Centred { .. }) => (te.cx, te.center_deg) = (0.0, 0.0),
            (Edge::Center, Frame::Amphora(_)) => te.offset = 0.0,
            (Edge::Middle, Frame::Centred { .. }) => te.cy = 0.0,
            _ => {}
        }
        return;
    }
    let Some(b) = geom_rect(g) else { return };
    let (dx, dy) = align_delta(b, to, edge);
    move_layer(t, idx, dx, dy);
}

// ---------- vrstni red ----------

/// Prestavi plast z mesta `from` na končno mesto `to`. Vrne novo mesto.
pub fn reorder(t: &mut Template, from: usize, to: usize) -> usize {
    if from >= t.elements.len() {
        return from;
    }
    let l = t.elements.remove(from);
    let to = to.min(t.elements.len());
    t.elements.insert(to, l);
    to
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZMove {
    Front,
    Back,
    Forward,
    Backward,
}

/// Prestavi izbrane plasti naprej ali nazaj; med seboj ohranijo vrstni red. Vrne novo izbiro.
pub fn z_order(t: &mut Template, idxs: &[usize], to: ZMove) -> Vec<usize> {
    let n = t.elements.len();
    let mut sel = clean_selection(idxs, n);
    let up = matches!(to, ZMove::Front | ZMove::Forward);
    if up {
        sel.reverse();
    }
    let mut out: Vec<usize> = Vec::with_capacity(sel.len());
    for (k, &i) in sel.iter().enumerate() {
        // skrajno mesto, ki ga še ni zasedla prejšnja izbrana plast
        let limit = if up { n - 1 - k } else { k };
        let target = match to {
            ZMove::Front | ZMove::Back => limit,
            ZMove::Forward => (i + 1).min(limit),
            ZMove::Backward => i.saturating_sub(1).max(limit),
        };
        out.push(reorder(t, i, target));
    }
    out.sort_unstable();
    out
}

/// Urejena izbira brez ponovitev in neveljavnih mest.
pub fn clean_selection(idxs: &[usize], len: usize) -> Vec<usize> {
    let mut v: Vec<usize> = idxs.iter().copied().filter(|&i| i < len).collect();
    v.sort_unstable();
    v.dedup();
    v
}

pub fn delete_layer(t: &mut Template, idx: usize) {
    if idx < t.elements.len() {
        t.elements.remove(idx);
    }
}

/// Izbriše izbrane plasti; zaklenjene ostanejo. Vrne novo izbiro (zaklenjene).
pub fn delete_layers(t: &mut Template, idxs: &[usize]) -> Vec<usize> {
    let (kept, gone): (Vec<usize>, Vec<usize>) = clean_selection(idxs, t.elements.len()).into_iter().partition(|&i| t.elements[i].locked);
    for &i in gone.iter().rev() {
        t.elements.remove(i);
    }
    kept.into_iter().map(|k| k - gone.iter().filter(|&&g| g < k).count()).collect()
}

/// Kopija plasti tik nad izvirnikom, zamaknjena za 2 mm. Vrne njeno mesto.
pub fn duplicate_layer(t: &mut Template, idx: usize) -> Option<usize> {
    let mut copy = t.elements.get(idx)?.clone();
    copy.locked = false;
    // oznaka besedila mora ostati ena sama: nanjo se sklicujejo čebelice in znak
    if let Element::Text(te) = &mut copy.el {
        te.id.clear();
    }
    t.elements.insert(idx + 1, copy);
    move_layer(t, idx + 1, DUPLICATE_OFFSET, DUPLICATE_OFFSET);
    Some(idx + 1)
}

pub fn duplicate_layers(t: &mut Template, idxs: &[usize]) -> Vec<usize> {
    let sel = clean_selection(idxs, t.elements.len());
    let copies: Vec<usize> = sel.iter().enumerate().filter_map(|(k, &i)| duplicate_layer(t, i + k)).collect();
    regroup(t, &copies);
    copies
}

// ---------- odložišče ----------

const CLIP_NAME: &str = "medene-nalepke: plasti";

/// Izbrane plasti kot besedilo za odložišče.
pub fn layers_to_text(t: &Template, idxs: &[usize]) -> String {
    let elements = clean_selection(idxs, t.elements.len()).into_iter().map(|i| t.elements[i].clone()).collect();
    Template { name: CLIP_NAME.into(), description: String::new(), shape: t.shape.clone(), overprint: None, elements, references: Vec::new() }.to_toml()
}

/// Vstavi plasti iz odložišča na vrh. Vsebina odložišča je nezaupljiva: sprejmejo se le veljavne plasti,
/// ki jih oblika nalepke podpira. Vrne njihova mesta (prazno, če v odložišču ni plasti).
pub fn paste_layers(t: &mut Template, clip: &str) -> Vec<usize> {
    const MAX_LAYERS: usize = 200;
    if clip.len() > 1024 * 1024 || !clip.contains(CLIP_NAME) {
        return Vec::new();
    }
    let Ok(from) = Template::from_toml(clip) else { return Vec::new() };
    let base = t.elements.iter().map(|l| l.group).max().unwrap_or(0);
    let mut out = Vec::new();
    for mut l in from.sanitized().elements.into_iter().take(MAX_LAYERS) {
        if !supported(&l.el, &t.shape) {
            continue;
        }
        l.locked = false;
        if let Element::Text(te) = &mut l.el {
            let used = t.elements.iter().any(|o| matches!(&o.el, Element::Text(o) if o.id == te.id));
            if used {
                te.id.clear();
            }
            fit_place(te, &t.shape);
        }
        // skupine iz odložišča ne smejo sovpasti z obstoječimi
        l.group = if l.group == 0 { 0 } else { base.saturating_add(l.group.min(10_000)) };
        t.elements.push(l);
        let i = t.elements.len() - 1;
        move_layer(t, i, DUPLICATE_OFFSET, DUPLICATE_OFFSET);
        out.push(i);
    }
    out
}

/// Besedilo z druge vrste nalepke dobi lego, ki jo ta nalepka pozna.
pub(super) fn fit_place(te: &mut TextEl, shape: &Shape) {
    match (Frame::new(shape), te.place) {
        (Frame::Amphora(_), Place::Arc) | (Frame::Centred { .. }, Place::Line | Place::ArcTop | Place::ArcBottom) => {}
        // besedilo v krogu s središčem znotraj amfore ostane, kot je
        (Frame::Amphora(g), Place::ArcTop | Place::ArcBottom) if te.cy > 0.0 && te.cy < g.depth() => {}
        (Frame::Amphora(g), _) => {
            te.place = Place::Arc;
            te.d = r3(g.depth() / 2.0);
            te.offset = 0.0;
            te.from_bottom = false;
        }
        (Frame::Centred { .. }, _) => {
            te.place = Place::Line;
            (te.x, te.y) = (0.0, 0.0);
        }
    }
}

/// Ali se element na tej obliki sploh nariše.
pub use crate::template::supported;

// ---------- poravnava nabora ----------

/// Na kaj se poravna nabor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AlignTo {
    /// na skupni okvir izbranih
    #[default]
    Selection,
    /// na varni rob nalepke
    Label,
}

fn movable(t: &Template, unit: &[usize]) -> bool {
    unit.iter().all(|&i| !t.elements[i].locked)
}

/// Poravna enote (skupina ostane skupaj).
pub fn align_set(t: &mut Template, items: &[Option<Geom>], idxs: &[usize], edge: Edge, to: AlignTo) {
    let units = units(t, idxs);
    let target = match to {
        AlignTo::Selection => match set_bounds(items, &units.concat()) {
            Some(r) => r,
            None => return,
        },
        AlignTo::Label => label_rect(&t.shape, SAFE_MM),
    };
    for u in units {
        if !movable(t, &u) {
            continue;
        }
        // sama plast: tudi besedilo v krogu se zna postaviti na sredino
        if let ([i], AlignTo::Label) = (u.as_slice(), to) {
            if let Some(Some(g)) = items.get(*i) {
                align_layer(t, *i, g, target, edge);
            }
            continue;
        }
        let Some(b) = set_bounds(items, &u) else { continue };
        let (dx, dy) = align_delta(b, target, edge);
        for i in u {
            move_layer(t, i, dx, dy);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

/// Enaki razmiki med enotami; skrajni dve ostaneta. Potrebne so vsaj tri.
pub fn distribute(t: &mut Template, items: &[Option<Geom>], idxs: &[usize], axis: Axis) {
    let span = |r: Rect| if axis == Axis::Horizontal { (r.x0, r.x1) } else { (r.y0, r.y1) };
    let mut list: Vec<(Vec<usize>, (f64, f64))> = units(t, idxs)
        .into_iter()
        .filter(|u| movable(t, u))
        .filter_map(|u| set_bounds(items, &u).map(|b| (u, span(b))))
        .collect();
    if list.len() < 3 {
        return;
    }
    list.sort_by(|a, b| (a.1 .0 + a.1 .1).total_cmp(&(b.1 .0 + b.1 .1)));
    let (start, end) = (list[0].1 .0, list[list.len() - 1].1 .1);
    let filled: f64 = list.iter().map(|u| u.1 .1 - u.1 .0).sum();
    let gap = (end - start - filled) / (list.len() - 1) as f64;
    let mut at = start;
    for (u, (a, b)) in list {
        let d = at - a;
        for i in u {
            let (dx, dy) = if axis == Axis::Horizontal { (d, 0.0) } else { (0.0, d) };
            move_layer(t, i, dx, dy);
        }
        at += b - a + gap;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SameSize {
    Width,
    Height,
    Both,
}

/// Širina in višina lika, slike ali kode.
fn box_size(el: &Element) -> Option<(f64, f64)> {
    match el {
        Element::EllipseShape { rx, ry, .. } => Some((2.0 * rx, 2.0 * ry)),
        other => sides(other),
    }
}

/// Izbrani liki, slike in kode dobijo širino oziroma višino največjega med njimi.
pub fn same_size(t: &mut Template, idxs: &[usize], what: SameSize) {
    let sel = clean_selection(idxs, t.elements.len());
    let sizes = sel.iter().filter_map(|&i| box_size(&t.elements[i].el));
    let Some((w, h)) = sizes.reduce(|a, b| (a.0.max(b.0), a.1.max(b.1))) else { return };
    for i in sel {
        let l = &mut t.elements[i];
        if l.locked {
            continue;
        }
        let (set_w, set_h) = (what != SameSize::Height, what != SameSize::Width);
        match &mut l.el {
            Element::EllipseShape { rx, ry, .. } => {
                if set_w {
                    *rx = r3(w / 2.0);
                }
                if set_h {
                    *ry = r3(h / 2.0);
                }
            }
            Element::Image { w: ew, h: eh, .. } | Element::RectShape { w: ew, h: eh, .. } | Element::Path { w: ew, h: eh, .. } | Element::Barcode { w: ew, h: eh, .. } => {
                if set_w {
                    *ew = w;
                }
                if set_h {
                    *eh = h;
                }
            }
            _ => continue,
        }
        finish(l);
    }
}

/// Prestavi izbrane plasti skupaj na mesto `gap` (0 ... število plasti, šteto pred premikom).
/// Med seboj ohranijo vrstni red. Vrne novo izbiro.
pub fn reorder_set(t: &mut Template, idxs: &[usize], gap: usize) -> Vec<usize> {
    let sel = clean_selection(idxs, t.elements.len());
    let gap = gap.min(t.elements.len());
    let at = gap - sel.iter().filter(|&&i| i < gap).count();
    let mut moved: Vec<Layer> = sel.iter().rev().map(|&i| t.elements.remove(i)).collect();
    moved.reverse();
    let n = moved.len();
    t.elements.splice(at..at, moved);
    (at..at + n).collect()
}
