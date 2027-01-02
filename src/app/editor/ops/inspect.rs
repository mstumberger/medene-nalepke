//! Pregled dizajna: opozorilne značke na platnu in kje so uporabljene slike in pisave.
use super::*;
use crate::render::{self, Options, MIN_TEXT_MM};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Badge {
    /// najmanjše črke v mm
    SmallText(f64),
    Outside,
}

/// Odstopanje, ki še ne šteje za "zunaj nalepke" (mm).
const OUTSIDE_TOLERANCE: f64 = 0.2;

fn inside(polygon: &[(f64, f64)], p: (f64, f64)) -> bool {
    let mut hit = false;
    for i in 0..polygon.len() {
        let (a, b) = (polygon[i], polygon[(i + 1) % polygon.len()]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0) {
            hit = !hit;
        }
    }
    hit
}

/// Ali narisana plast sega čez rez nalepke.
pub fn outside(shape: &Shape, g: &Geom) -> bool {
    crosses(shape, &geom_outline(g, 0.0))
}

fn crosses(shape: &Shape, points: &[(f64, f64)]) -> bool {
    let cut = outline(shape, -OUTSIDE_TOLERANCE);
    !cut.is_empty() && points.iter().any(|&p| !inside(&cut, p))
}

/// Obris narisane plasti: pri elipsi krivulja, ne pravokotnik okrog nje.
fn drawn_outline(el: &Element, g: &Geom) -> Vec<(f64, f64)> {
    match (el, g) {
        (Element::EllipseShape { .. }, &Geom::Box { cx, cy, w, h, rot_deg }) => {
            let (s, c) = rot_deg.to_radians().sin_cos();
            ring(0.0, 0.0, w / 2.0, h / 2.0).into_iter().map(|(x, y)| (cx + x * c - y * s, cy + x * s + y * c)).collect()
        }
        _ => geom_outline(g, 0.0),
    }
}

/// Zapolnjen lik ali slika, ki gre po širini ali višini čez vso nalepko ali pokrije njen večji del:
/// lik (barvno polje) vsaj desetino, slika, ki je lahko tudi logotip, vsaj polovico.
/// Tak element je ozadje: čez rez sega namenoma, da po izrezu ni belih robov.
fn is_backdrop(shape: &Shape, el: &Element, g: &Geom) -> bool {
    let share = match el {
        Element::Image { .. } => 0.5,
        Element::RectShape { fill: Some(_), .. } | Element::EllipseShape { fill: Some(_), .. } | Element::Path { fill: Some(_), closed: true, .. } => 0.1,
        _ => return false,
    };
    let cut = outline(shape, OUTSIDE_TOLERANCE);
    let (Some(l), Some(r)) = (bounds(cut.iter().copied()), geom_rect(g)) else { return false };
    if r.x0 >= l.x1 || r.x1 <= l.x0 || r.y0 >= l.y1 || r.y1 <= l.y0 {
        return false;
    }
    if r.x0 <= l.x0 && r.x1 >= l.x1 || r.y0 <= l.y0 && r.y1 >= l.y1 {
        return true;
    }
    const STEPS: usize = 24;
    let at = |a: f64, b: f64, i: usize| a + (b - a) * (i as f64 + 0.5) / STEPS as f64;
    let area = drawn_outline(el, g);
    let (mut all, mut covered) = (0u32, 0u32);
    for p in (0..STEPS * STEPS).map(|i| (at(l.x0, l.x1, i % STEPS), at(l.y0, l.y1, i / STEPS))) {
        if inside(&cut, p) {
            all += 1;
            covered += u32::from(inside(&area, p));
        }
    }
    all > 0 && f64::from(covered) >= share * f64::from(all)
}

/// Značke vidnih plasti: premajhne črke in elementi čez rob nalepke (ozadja ne štejejo).
pub fn badges(t: &Template, items: &[Option<Geom>], values: &Values) -> Vec<(usize, Badge)> {
    let mut out = Vec::new();
    for (i, l) in t.elements.iter().enumerate().filter(|(_, l)| l.visible) {
        let Some(Some(g)) = items.get(i) else { continue };
        if matches!(g, Geom::Whole) {
            continue;
        }
        if matches!(l.el, Element::Text(_)) {
            // opozorila izrisa ne povedo plasti, zato se besedilo izriše samo
            let one = Template { name: String::new(), description: String::new(), shape: t.shape.clone(), overprint: None, elements: vec![l.clone()], references: Vec::new() };
            let small = render::render(&one, values, &Options::default()).warnings.into_iter().map(|w| w.min_size).reduce(f64::min);
            if let Some(mm) = small.filter(|&mm| mm < MIN_TEXT_MM - 1e-9) {
                out.push((i, Badge::SmallText(mm)));
                continue;
            }
        }
        if crosses(&t.shape, &drawn_outline(&l.el, g)) && !is_backdrop(&t.shape, &l.el, g) {
            out.push((i, Badge::Outside));
        }
    }
    out
}

/// Ali sklic na sliko kaže na uvoženo sliko s tem imenom.
fn same_file(file: &str, name: &str) -> bool {
    file == name || !crate::clipart::is_named(file) && std::path::Path::new(file).file_name().is_some_and(|f| f == name)
}

pub fn uses_image(t: &Template, name: &str) -> bool {
    t.elements.iter().any(|l| matches!(&l.el, Element::Image { file, .. } if same_file(file, name)))
        || t.references.iter().any(|r| same_file(&r.file, name))
}

pub fn uses_font(t: &Template, family: &str) -> bool {
    t.elements.iter().any(|l| matches!(&l.el, Element::Text(te) if te.runs.iter().any(|r| r.font == family)))
}

/// Imena dizajnov, ki sliko oziroma pisavo uporabljajo (brez ponovitev).
pub fn used_by<'a>(designs: impl IntoIterator<Item = &'a Template>, uses: impl Fn(&Template) -> bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in designs {
        if uses(t) && !out.contains(&t.name) {
            out.push(t.name.clone());
        }
    }
    out
}

/// Sklice na sliko `old` preusmeri na `new`. Vrne, ali se je kaj spremenilo.
pub fn repoint_image(t: &mut Template, old: &str, new: &str) -> bool {
    let mut changed = false;
    for r in &mut t.references {
        if same_file(&r.file, old) && r.file != new {
            r.file = new.to_string();
            changed = true;
        }
    }
    for l in &mut t.elements {
        if let Element::Image { file, .. } = &mut l.el {
            if same_file(file, old) && file != new {
                *file = new.to_string();
                changed = true;
            }
        }
    }
    changed
}

/// Opozorilo pred izbrisom slike ali pisave, ki je v uporabi; `None`, če ni.
pub fn delete_warning(users: &[String]) -> Option<String> {
    (!users.is_empty()).then(|| format!("Uporabljajo jo: {}. Po izbrisu je ti dizajni ne bodo več prikazali.", users.join(", ")))
}

/// Barva nalepke v točki (mm na strani); `None` zunaj slike ali na prosojnem.
pub fn color_at(r: &render::Rendered, p: (f64, f64)) -> Option<String> {
    const PX_PER_MM: f64 = 10.0;
    let side = r.w.max(r.h).max(1.0);
    let density = PX_PER_MM.min(4096.0 / side);
    if !(p.0 >= 0.0 && p.1 >= 0.0 && p.0 < r.w && p.1 < r.h) {
        return None;
    }
    let pm = crate::output::rasterize(&r.svg(false), density, false).ok()?;
    let c = pm.pixel((p.0 * density) as u32, (p.1 * density) as u32)?.demultiply();
    (c.alpha() > 0).then(|| hex([c.red(), c.green(), c.blue()]))
}
