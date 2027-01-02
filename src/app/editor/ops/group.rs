//! Nabor plasti kot celota: skupine, zaklep, vidnost, premik, povečava in zasuk skupaj.
use super::*;

/// Izbiri doda vse plasti skupin, ki jih vsebuje.
pub fn expand_groups(t: &Template, idxs: &[usize]) -> Vec<usize> {
    let mut sel = clean_selection(idxs, t.elements.len());
    let groups: Vec<u32> = sel.iter().map(|&i| t.elements[i].group).filter(|&g| g != 0).collect();
    sel.extend((0..t.elements.len()).filter(|&i| groups.contains(&t.elements[i].group)));
    clean_selection(&sel, t.elements.len())
}

fn free_group(t: &Template) -> u32 {
    t.elements.iter().map(|l| l.group).max().unwrap_or(0).saturating_add(1)
}

/// Izbrane plasti poveže v eno skupino. `false`, če sta manj kot dve.
pub fn group(t: &mut Template, idxs: &[usize]) -> bool {
    let sel = expand_groups(t, idxs);
    if sel.len() < 2 {
        return false;
    }
    let id = free_group(t);
    for i in sel {
        t.elements[i].group = id;
    }
    true
}

/// Razveže vse skupine, ki se jih izbira dotika.
pub fn ungroup(t: &mut Template, idxs: &[usize]) -> bool {
    let sel = expand_groups(t, idxs);
    let any = sel.iter().any(|&i| t.elements[i].group != 0);
    for i in sel {
        t.elements[i].group = 0;
    }
    any
}

/// Novim kopijam da lastne skupine; kopija enega samega člana ni v skupini.
pub(super) fn regroup(t: &mut Template, copies: &[usize]) {
    let old: Vec<u32> = copies.iter().filter_map(|&i| t.elements.get(i).map(|l| l.group)).collect();
    let mut next = free_group(t);
    let mut done: Vec<u32> = Vec::new();
    for (k, &g) in old.iter().enumerate() {
        if g == 0 || done.contains(&g) {
            continue;
        }
        done.push(g);
        let members: Vec<usize> = (k..old.len()).filter(|&j| old[j] == g).map(|j| copies[j]).collect();
        let id = if members.len() > 1 { next } else { 0 };
        next = next.saturating_add(1);
        for i in members {
            t.elements[i].group = id;
        }
    }
}

/// Izbira po enotah: skupina je ena enota, druga plast svoja.
pub fn units(t: &Template, idxs: &[usize]) -> Vec<Vec<usize>> {
    let mut out: Vec<(u32, Vec<usize>)> = Vec::new();
    for i in clean_selection(idxs, t.elements.len()) {
        let g = t.elements[i].group;
        match out.iter_mut().find(|u| g != 0 && u.0 == g) {
            Some(u) => u.1.push(i),
            None => out.push((g, vec![i])),
        }
    }
    out.into_iter().map(|u| u.1).collect()
}

/// Skupni okvir plasti (brez okrasov čez vso nalepko).
pub fn set_bounds(items: &[Option<Geom>], idxs: &[usize]) -> Option<Rect> {
    idxs.iter().filter_map(|&i| items.get(i).copied().flatten().and_then(|g| geom_rect(&g))).reduce(Rect::union)
}

pub fn set_locked(t: &mut Template, idxs: &[usize], locked: bool) {
    for i in clean_selection(idxs, t.elements.len()) {
        t.elements[i].locked = locked;
    }
}

pub fn set_visible(t: &mut Template, idxs: &[usize], visible: bool) {
    for i in clean_selection(idxs, t.elements.len()) {
        t.elements[i].visible = visible;
    }
}

/// Povečava okrog točke in nato zasuk okrog nje (točka na strani, mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub pivot: (f64, f64),
    pub scale: f64,
    pub rotate_deg: f64,
}

impl Transform {
    pub fn apply(&self, p: (f64, f64)) -> (f64, f64) {
        let (s, c) = self.rotate_deg.to_radians().sin_cos();
        let (x, y) = ((p.0 - self.pivot.0) * self.scale, (p.1 - self.pivot.1) * self.scale);
        (self.pivot.0 + x * c - y * s, self.pivot.1 + x * s + y * c)
    }
}

/// Faktor, ki ga dovolijo vse velikosti pisav v naboru, da razmerja ostanejo.
pub fn scale_limit(t: &Template, idxs: &[usize], f: f64) -> f64 {
    let (mut lo, mut hi) = (0.05_f64, 20.0_f64);
    for l in idxs.iter().filter_map(|&i| t.elements.get(i)) {
        if let Element::Text(te) = &l.el {
            for r in &te.runs {
                lo = lo.max((MIN_SIZE_MM / r.size).min(1.0));
                hi = hi.min((MAX_SIZE_MM / r.size).max(1.0));
            }
        }
    }
    if f.is_finite() { f.clamp(lo, hi.max(lo)) } else { 1.0 }
}

/// Preoblikuje nezaklenjene plasti nabora kot eno. `items` so lege pred spremembo.
/// Debeline črt ostanejo.
pub fn transform_set(t: &mut Template, items: &[Option<Geom>], idxs: &[usize], tr: Transform) {
    if !finite(&[tr.pivot.0, tr.pivot.1, tr.scale, tr.rotate_deg]) {
        return;
    }
    let sel: Vec<usize> = clean_selection(idxs, t.elements.len()).into_iter().filter(|&i| !t.elements[i].locked).collect();
    let tr = Transform { scale: scale_limit(t, &sel, tr.scale), ..tr };
    for i in sel {
        let Some(g) = items.get(i).copied().flatten() else { continue };
        transform_layer(t, i, &g, tr);
    }
}

fn transform_layer(t: &mut Template, idx: usize, g: &Geom, tr: Transform) {
    let frame = Frame::new(&t.shape);
    let shape = t.shape.clone();
    let (k, turn) = (tr.scale, tr.rotate_deg);
    let map = |x: f64, y: f64| {
        let q = tr.apply(frame.to_page(x, y));
        let v = frame.from_page(q.0, q.1);
        (r3(v.0), r3(v.1))
    };
    // okras, ki mu lego določa sredina okvirja
    let shift = |t: &mut Template, from: (f64, f64)| {
        let q = tr.apply(from);
        move_layer(t, idx, q.0 - from.0, q.1 - from.1);
    };
    let l = &mut t.elements[idx];
    let centre = match *g {
        Geom::Box { cx, cy, .. } => (cx, cy),
        Geom::Arc { cx, cy, .. } => (cx, cy),
        Geom::Whole => return,
    };
    match &mut l.el {
        Element::Image { x, y, w, h, rotation, .. }
        | Element::RectShape { x, y, w, h, rotation, .. }
        | Element::Path { x, y, w, h, rotation, .. }
        | Element::Barcode { x, y, w, h, rotation, .. } => {
            (*x, *y) = map(*x, *y);
            (*w, *h) = (r3(*w * k), r3(*h * k));
            *rotation = r3(normal_deg(*rotation + turn));
        }
        Element::EllipseShape { x, y, rx, ry, rotation, .. } => {
            (*x, *y) = map(*x, *y);
            (*rx, *ry) = (r3(*rx * k), r3(*ry * k));
            *rotation = r3(normal_deg(*rotation + turn));
        }
        Element::LineShape { x1, y1, x2, y2, .. } => {
            (*x1, *y1) = map(*x1, *y1);
            (*x2, *y2) = map(*x2, *y2);
        }
        Element::Text(te) if !is_line(te) => {
            let (cx, cy) = map(te.cx, te.cy);
            (te.cx, te.cy) = (cx, cy);
            te.r = r3((te.r * k).max(MIN_RADIUS_MM));
            te.fit_width = r3(te.fit_width * k);
            te.center_deg = r3(normal_deg(te.center_deg + turn));
            scale_text(te, k);
        }
        Element::Text(te) => {
            scale_text(te, k);
            te.wrap_width = r3(te.wrap_width * k);
            te.max_width = r3(te.max_width * k);
            te.fit_r = r3(te.fit_r * k);
            te.fit_y = r3(te.fit_y * k);
            te.fit_width = r3(te.fit_width * k);
            if shape.is_centred() {
                (te.x, te.y) = map(te.x, te.y);
                te.rotation = r3(normal_deg(te.rotation + turn));
            } else {
                // prostor med stranicama amfore se ne poveča, zato velja narisana širina
                if let (true, Geom::Arc { r, a0, a1, .. }) = (k != 1.0, *g) {
                    // okvir se prilega črnilu; besedilo je zaradi praznega prostora ob črkah malo širše
                    let side = te.runs.iter().map(|r| r.size).fold(0.0, f64::max) * 0.5;
                    te.fit_width = te.fit_width.max(room_for((a1 - a0) * r * k + side));
                }
                // vzdolž loka amfore: premakne se le lega
                let from = anchor(t, idx);
                if let Some(p) = from {
                    shift(t, p);
                }
            }
        }
        Element::Bees { scale, .. } => {
            *scale = r3((*scale * k).clamp(0.1, 20.0));
            shift(t, centre);
        }
        Element::BeeOutline { scale, .. } => {
            *scale = r3((*scale * k).clamp(0.1, 20.0));
            shift(t, centre);
        }
        _ => return,
    }
    finish(&mut t.elements[idx]);
}
