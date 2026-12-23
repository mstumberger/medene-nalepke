//! Lepljenje na črte.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Guide {
    /// navpična črta pri x (mm na strani)
    V(f64),
    /// vodoravna črta pri y
    H(f64),
}

/// Vrednost, prilepljena na najbližjega kandidata v dovoljeni razdalji, in ta kandidat.
pub fn snap(value: f64, candidates: &[f64], tolerance: f64) -> (f64, Option<f64>) {
    let best = candidates
        .iter()
        .copied()
        .filter(|c| (c - value).abs() <= tolerance)
        .min_by(|a, b| (a - value).abs().total_cmp(&(b - value).abs()));
    (best.unwrap_or(value), best)
}

/// Navpične in vodoravne črte, na katere se lepi: sredina, varni rob, robovi in sredine drugih plasti.
pub fn snap_lines(t: &Template, items: &[Option<Geom>], moving: &[usize], safe: bool) -> (Vec<f64>, Vec<f64>) {
    let (cx, cy) = Frame::new(&t.shape).centre();
    let (mut xs, mut ys) = (vec![cx], vec![cy]);
    let mut add = |r: Rect| {
        let (mx, my) = r.centre();
        xs.extend([r.x0, mx, r.x1]);
        ys.extend([r.y0, my, r.y1]);
    };
    if safe {
        add(label_rect(&t.shape, SAFE_MM));
    }
    for (i, g) in items.iter().enumerate() {
        if let (Some(g @ Geom::Box { .. }), false) = (g, moving.contains(&i)) {
            geom_rect(g).into_iter().for_each(&mut add);
        }
    }
    (xs, ys)
}

/// Vse črte pametnih vodil: `snap_lines` in še robovi nalepke ob rezu.
pub fn guide_lines(t: &Template, items: &[Option<Geom>], moving: &[usize], safe: bool) -> (Vec<f64>, Vec<f64>) {
    let (mut xs, mut ys) = snap_lines(t, items, moving, safe);
    let cut = label_rect(&t.shape, 0.0);
    xs.extend([cut.x0, cut.x1]);
    ys.extend([cut.y0, cut.y1]);
    (xs, ys)
}

/// Popravek premika, da se levi rob, sredina ali desni rob okvirja (enako navpično) ujame z najbližjo črto.
pub fn snap_rect(r: Rect, xs: &[f64], ys: &[f64], tolerance: f64) -> (f64, f64, Vec<Guide>) {
    let axis = |points: [f64; 3], lines: &[f64]| {
        points
            .into_iter()
            .filter_map(|p| snap(p, lines, tolerance).1.map(|c| (c - p, c)))
            .min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
    };
    let (mx, my) = r.centre();
    let (x, y) = (axis([mx, r.x0, r.x1], xs), axis([my, r.y0, r.y1], ys));
    let guides = x.map(|x| Guide::V(x.1)).into_iter().chain(y.map(|y| Guide::H(y.1))).collect();
    (x.map_or(0.0, |x| x.0), y.map_or(0.0, |y| y.0), guides)
}

/// Besedilo v krogu: sredino prilepi na vrh oziroma dno, polmer pa na polmer drugega besedila z istim središčem.
pub fn snap_arc(t: &mut Template, idx: usize, tolerance: f64) -> Vec<Guide> {
    let frame = Frame::new(&t.shape);
    let radii: Vec<f64> = t
        .elements
        .iter()
        .enumerate()
        .filter(|(i, l)| *i != idx && l.visible)
        .filter_map(|(_, l)| match &l.el {
            Element::Text(o) if !is_line(o) && (o.cx, o.cy) == (0.0, 0.0) => Some(o.r),
            _ => None,
        })
        .collect();
    let Some(Element::Text(te)) = t.elements.get_mut(idx).map(|l| &mut l.el) else { return Vec::new() };
    match frame {
        Frame::Amphora(g) if te.offset.abs() <= tolerance => {
            te.offset = 0.0;
            vec![Guide::V(g.cx)]
        }
        Frame::Centred { ox, .. } if !is_line(te) => {
            if (te.cx, te.cy) == (0.0, 0.0) {
                te.r = snap(te.r, &radii, tolerance).0;
            }
            if (te.center_deg.to_radians() * te.r).abs() <= tolerance {
                te.center_deg = 0.0;
                return vec![Guide::V(ox + te.cx)];
            }
            Vec::new()
        }
        _ => Vec::new(),
    }
}

/// Razdalja od premikanega okvirja do najbližjega soseda ali roba nalepke (mm na strani).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measure {
    pub from: (f64, f64),
    pub to: (f64, f64),
    pub mm: f64,
}

/// Razdalje levo, desno, zgoraj in spodaj. Šteje sosed, ki se z okvirjem prekriva po drugi osi.
pub fn measures(moving: Rect, others: &[Rect], label: Rect) -> Vec<Measure> {
    let (mx, my) = moving.centre();
    let beside = |r: &&Rect| r.y0 < moving.y1 && r.y1 > moving.y0;
    let above = |r: &&Rect| r.x0 < moving.x1 && r.x1 > moving.x0;
    let nearest = |v: Vec<f64>, edge: f64| v.into_iter().min_by(|a, b| (a - edge).abs().total_cmp(&(b - edge).abs()));
    let left = nearest(others.iter().filter(beside).map(|r| r.x1).chain([label.x0]).filter(|&x| x <= moving.x0).collect(), moving.x0);
    let right = nearest(others.iter().filter(beside).map(|r| r.x0).chain([label.x1]).filter(|&x| x >= moving.x1).collect(), moving.x1);
    let top = nearest(others.iter().filter(above).map(|r| r.y1).chain([label.y0]).filter(|&y| y <= moving.y0).collect(), moving.y0);
    let bottom = nearest(others.iter().filter(above).map(|r| r.y0).chain([label.y1]).filter(|&y| y >= moving.y1).collect(), moving.y1);
    let m = |from: (f64, f64), to: (f64, f64)| Measure { from, to, mm: (to.0 - from.0).hypot(to.1 - from.1) };
    [
        left.map(|x| m((x, my), (moving.x0, my))),
        right.map(|x| m((moving.x1, my), (x, my))),
        top.map(|y| m((mx, y), (mx, moving.y0))),
        bottom.map(|y| m((mx, moving.y1), (mx, y))),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Popravek premika ročaja, da se povlečeni rob nezasukanega okvirja ujame s črto.
pub fn snap_edges(r: Rect, handle: Handle, (dx, dy): (f64, f64), xs: &[f64], ys: &[f64], tolerance: f64) -> (f64, f64, Vec<Guide>) {
    let (sx, sy) = handle.sign();
    let mut guides = Vec::new();
    let mut axis = |sign: f64, lo: f64, hi: f64, d: f64, lines: &[f64], guide: fn(f64) -> Guide| {
        if sign == 0.0 {
            return d;
        }
        let edge = if sign < 0.0 { lo } else { hi } + d;
        let (to, hit) = snap(edge, lines, tolerance);
        guides.extend(hit.map(guide));
        d + to - edge
    };
    let x = axis(sx, r.x0, r.x1, dx, xs, Guide::V);
    let y = axis(sy, r.y0, r.y1, dy, ys, Guide::H);
    (x, y, guides)
}
