//! Izbiranje: zadetek s klikom in okvirjem.
use super::*;
// ---------- izbiranje ----------

/// Ali točka leži na narisani plasti. `solid`: notranjost lika brez polnila šteje.
pub(super) fn hit(g: &Geom, el: &Element, x: f64, y: f64, solid: bool) -> bool {
    match *g {
        Geom::Whole => false,
        Geom::Box { cx, cy, w, h, rot_deg } => {
            let (s, c) = rot_deg.to_radians().sin_cos();
            let (dx, dy) = (x - cx, y - cy);
            let (u, v) = ((dx * c + dy * s).abs(), (dy * c - dx * s).abs());
            let (hw, hh) = ((w / 2.0).max(MIN_HIT_HALF), (h / 2.0).max(MIN_HIT_HALF));
            match el {
                Element::EllipseShape { fill, stroke_width, .. } => {
                    let q = |pad: f64| (u / (hw + pad).max(0.01)).hypot(v / (hh + pad).max(0.01)) <= 1.0;
                    let edge = (stroke_width / 2.0).max(MIN_HIT_HALF);
                    q(edge.min(0.3)) && (solid || fill.is_some() || !q(-edge))
                }
                Element::RectShape { fill, stroke_width, .. } => {
                    let edge = (stroke_width / 2.0).max(MIN_HIT_HALF);
                    let inside = u <= hw && v <= hh;
                    inside && (solid || fill.is_some() || u >= hw - edge || v >= hh - edge)
                }
                _ => u <= hw && v <= hh,
            }
        }
        Geom::Arc { cx, cy, a0, a1, .. } => {
            let (dx, dy) = (x - cx, y - cy);
            let r = dx.hypot(dy);
            let Some((ri, ro)) = arc_band(g) else { return false };
            let from_start = (dx.atan2(-dy) - a0).rem_euclid(2.0 * PI);
            r >= ri && r <= ro && (a1 - a0 >= 2.0 * PI || from_start <= a1 - a0)
        }
    }
}

/// Najvišja vidna, nezaklenjena plast pod točko (mm na strani). Okrasi čez vso nalepko se s klikom
/// ne izberejo. Skozi lik brez polnila se izbere, kar je pod njim; če ni ničesar, lik sam.
pub fn hit_test(items: &[Option<Geom>], layers: &[Layer], x: f64, y: f64) -> Option<usize> {
    if !finite(&[x, y]) {
        return None;
    }
    let find = |solid: bool| {
        items.iter().zip(layers).enumerate().rev().find_map(|(i, (g, l))| {
            let g = g.as_ref().filter(|_| l.visible && !l.locked)?;
            hit(g, &l.el, x, y, solid).then_some(i)
        })
    };
    find(false).or_else(|| find(true))
}

/// Ali točka leži na kateri od danih plasti (za premik že izbranih).
pub fn hits_any(items: &[Option<Geom>], layers: &[Layer], idxs: &[usize], x: f64, y: f64) -> bool {
    idxs.iter().any(|&i| match (items.get(i), layers.get(i)) {
        (Some(Some(g)), Some(l)) => l.visible && !l.locked && hit(g, &l.el, x, y, true),
        _ => false,
    })
}

/// Vidne, nezaklenjene plasti, ki v celoti ležijo v okvirju.
pub fn inside_rect(items: &[Option<Geom>], layers: &[Layer], r: Rect) -> Vec<usize> {
    let r = Rect { x0: r.x0.min(r.x1), y0: r.y0.min(r.y1), x1: r.x0.max(r.x1), y1: r.y0.max(r.y1) };
    let inside = |g: &Geom| geom_rect(g).is_some_and(|b| b.x0 >= r.x0 && b.x1 <= r.x1 && b.y0 >= r.y0 && b.y1 <= r.y1);
    (0..layers.len())
        .filter(|&i| layers[i].visible && !layers[i].locked && items.get(i).is_some_and(|g| g.as_ref().is_some_and(inside)))
        .collect()
}
