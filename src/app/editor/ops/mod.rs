//! Čista dejanja urejevalnika nad `Template` in `Geom` (brez okna).
//! Premiki in točke so v mm na strani nalepke (koordinate SVG, s prelivom), kakor `Geom`.
use crate::model::{english_for, Fields};
use crate::render::{Amph, Geom, Jar, Values};
use crate::template::{Align, Caps, Element, Layer, Node, Place, RunDef, Shape, Stretch, Template, TextEl, MAX_FONT_MM, MAX_STRETCH, MIN_STRETCH};
use crate::text;
use std::f64::consts::PI;

/// Meji velikosti pisave pri oblikovanju (mm); zgornja je samo tehnična, precej nad velikostjo nalepk.
pub const MIN_SIZE_MM: f64 = 0.5;
pub const MAX_SIZE_MM: f64 = MAX_FONT_MM;
/// Najmanjša stranica slike ali lika in najmanjši polmer kroga za besedilo (mm).
pub const MIN_SIDE_MM: f64 = 0.5;
pub const MIN_RADIUS_MM: f64 = 1.0;
/// Odmik varnega roba od reza (mm).
pub const SAFE_MM: f64 = 3.5;
/// Zamik podvojene plasti (mm).
pub const DUPLICATE_OFFSET: f64 = 2.0;
/// Tanki elementi se dajo prijeti vsaj toliko od svoje sredine (mm).
const MIN_HIT_HALF: f64 = 0.6;

fn finite(v: &[f64]) -> bool {
    v.iter().all(|v| v.is_finite())
}

/// Tisočinke zadoščajo; v datoteki ni dolgih repov.
fn r3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// Raztezanje: na pet decimalk, da se širina velikega besedila ne pozna.
fn r5(v: f64) -> f64 {
    (v * 1e5).round() / 1e5
}

/// Kot v (-180, 180].
pub fn normal_deg(d: f64) -> f64 {
    if !d.is_finite() {
        return 0.0;
    }
    let d = d.rem_euclid(360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

fn normal_rad(a: f64) -> f64 {
    normal_deg(a.to_degrees()).to_radians()
}

/// Po spremembi: element z veljavnimi števili.
fn finish(l: &mut Layer) {
    l.el = l.el.sanitized();
}

// ---------- koordinate ----------

/// Pretvorba med merami elementov in točko na strani.
pub enum Frame {
    /// izhodišče = središče nalepke (za kozarec: središče brez izbokline)
    Centred { ox: f64, oy: f64 },
    /// x = mm vzdolž loka od sredine, y = globina od zgornjega roba
    Amphora(Amph),
}

impl Frame {
    pub fn new(shape: &Shape) -> Frame {
        match shape.sanitized() {
            Shape::Round { diameter: d, bleed, .. } => Frame::Centred { ox: d / 2.0 + bleed, oy: d / 2.0 + bleed },
            Shape::Rect { width, height, bleed, .. } | Shape::Ellipse { width, height, bleed } => {
                Frame::Centred { ox: width / 2.0 + bleed, oy: height / 2.0 + bleed }
            }
            Shape::Amphora { width, margin } => Frame::Amphora(Amph::new(width, margin)),
            Shape::Jar { width, height, top_sag, bottom_sag, corner_r, bump_r, bleed } => {
                let g = Jar::new(width, height, top_sag, bottom_sag, corner_r, bump_r, bleed);
                Frame::Centred { ox: g.cx, oy: g.cy }
            }
        }
    }
    pub fn to_page(&self, x: f64, y: f64) -> (f64, f64) {
        match self {
            Frame::Centred { ox, oy } => (ox + x, oy + y),
            Frame::Amphora(g) => {
                let r = (g.r_out - y).max(1.0);
                g.pt(r, x / r)
            }
        }
    }
    pub fn from_page(&self, px: f64, py: f64) -> (f64, f64) {
        match self {
            Frame::Centred { ox, oy } => (px - ox, py - oy),
            Frame::Amphora(g) => {
                let r = (px - g.cx).hypot(g.cy - py);
                ((px - g.cx).atan2(g.cy - py) * r, g.r_out - r)
            }
        }
    }
    /// Točka na strani, ki velja za sredino nalepke (izhodišče ravnil).
    pub fn centre(&self) -> (f64, f64) {
        match self {
            Frame::Centred { ox, oy } => (*ox, *oy),
            Frame::Amphora(g) => g.pt(g.r_out - g.depth() / 2.0, 0.0),
        }
    }
}

/// Velikost strani nalepke s prelivom (mm).
pub fn page_size(shape: &Shape) -> (f64, f64) {
    if let Some(g) = Jar::of(shape) {
        return (g.page_w, g.page_h);
    }
    match Frame::new(shape) {
        Frame::Centred { ox, oy } => (2.0 * ox, 2.0 * oy),
        Frame::Amphora(g) => (g.page_w, g.page_h),
    }
}

fn ring(cx: f64, cy: f64, rx: f64, ry: f64) -> Vec<(f64, f64)> {
    const N: usize = 120;
    (0..N)
        .map(|i| {
            let a = 2.0 * PI * i as f64 / N as f64;
            (cx + rx * a.sin(), cy - ry * a.cos())
        })
        .collect()
}

/// Obris nalepke, pomaknjen navznoter za `inset` mm (negativno = navzven, npr. preliv).
/// Prazen, če od nalepke nič ne ostane.
pub fn outline(shape: &Shape, inset: f64) -> Vec<(f64, f64)> {
    let shape = shape.sanitized();
    if let Some(g) = Jar::of(&shape) {
        return if g.fits(inset) { g.points(-inset) } else { Vec::new() };
    }
    match (Frame::new(&shape), &shape) {
        (Frame::Centred { ox, oy }, Shape::Rect { width, height, corner_r, .. }) => {
            let (hw, hh) = (width / 2.0 - inset, height / 2.0 - inset);
            if hw <= 0.0 || hh <= 0.0 {
                return Vec::new();
            }
            let r = if *corner_r > 0.0 { (corner_r - inset).clamp(0.0, hw.min(hh)) } else { 0.0 };
            let mut out = Vec::new();
            for (sx, sy, start) in [(1.0, -1.0, 0.0), (1.0, 1.0, 90.0), (-1.0, 1.0, 180.0), (-1.0, -1.0, 270.0f64)] {
                let steps = if r > 0.0 { 12 } else { 0 };
                for i in 0..=steps {
                    let a = (start + 90.0 * i as f64 / steps.max(1) as f64).to_radians();
                    out.push((ox + sx * (hw - r) + r * a.sin(), oy + sy * (hh - r) - r * a.cos()));
                }
            }
            out
        }
        (Frame::Centred { ox, oy }, Shape::Round { diameter: w, .. }) => {
            let r = w / 2.0 - inset;
            if r > 0.0 { ring(ox, oy, r, r) } else { Vec::new() }
        }
        (Frame::Centred { ox, oy }, Shape::Ellipse { width, height, .. }) => {
            let (rx, ry) = (width / 2.0 - inset, height / 2.0 - inset);
            if rx > 0.0 && ry > 0.0 { ring(ox, oy, rx, ry) } else { Vec::new() }
        }
        (Frame::Amphora(g), _) => {
            let (ro, ri) = (g.r_out - inset, g.r_in + inset);
            if ro <= ri || ri <= 0.0 {
                return Vec::new();
            }
            let side = |r: f64| g.half - (inset / r).clamp(-1.0, 1.0).asin();
            const N: usize = 48;
            let arc = |r: f64, a: f64, b: f64| (0..=N).map(move |i| (r, a + (b - a) * i as f64 / N as f64));
            let (a, b) = (side(ro), side(ri));
            if a <= 0.0 || b <= 0.0 {
                return Vec::new();
            }
            arc(ro, -a, a).chain(arc(ri, b, -b)).map(|(r, a)| g.pt(r, a)).collect()
        }
        _ => Vec::new(),
    }
}

/// Okvir (x0, y0, x1, y1) mnogokotnika.
fn bounds(points: impl IntoIterator<Item = (f64, f64)>) -> Option<Rect> {
    points.into_iter().fold(None, |b: Option<Rect>, (x, y)| {
        Some(b.map_or(Rect { x0: x, y0: y, x1: x, y1: y }, |b| Rect { x0: b.x0.min(x), y0: b.y0.min(y), x1: b.x1.max(x), y1: b.y1.max(y) }))
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Rect {
    pub fn union(self, o: Rect) -> Rect {
        Rect { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }
    pub fn centre(&self) -> (f64, f64) {
        ((self.x0 + self.x1) / 2.0, (self.y0 + self.y1) / 2.0)
    }
}

/// Okvir nalepke, pomaknjen navznoter za `inset`. Pri nalepki za kozarec je brez izbokline, da je
/// njegova sredina izhodišče elementov.
pub fn label_rect(shape: &Shape, inset: f64) -> Rect {
    if let Some(g) = Jar::of(shape) {
        let (hw, hh) = ((g.width / 2.0 - inset).max(0.0), (g.height / 2.0 - inset).max(0.0));
        return Rect { x0: g.cx - hw, y0: g.cy - hh, x1: g.cx + hw, y1: g.cy + hh };
    }
    let (w, h) = page_size(shape);
    bounds(outline(shape, inset)).unwrap_or(Rect { x0: w / 2.0, y0: h / 2.0, x1: w / 2.0, y1: h / 2.0 })
}

/// Obris izbrane plasti: zasukan pravokotnik ali odsek kolobarja; `pad` ga razširi (mm).
pub fn geom_outline(g: &Geom, pad: f64) -> Vec<(f64, f64)> {
    match *g {
        Geom::Box { cx, cy, w, h, rot_deg } => {
            let (s, c) = rot_deg.to_radians().sin_cos();
            let (hw, hh) = (w / 2.0 + pad, h / 2.0 + pad);
            [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)].map(|(x, y)| (cx + x * c - y * s, cy + x * s + y * c)).to_vec()
        }
        Geom::Arc { cx, cy, r, a0, a1, .. } => {
            let (ri, ro) = arc_band(g).unwrap_or((r, r));
            let (ri, ro) = ((ri - pad).max(0.0), ro + pad);
            let da = pad / r.max(MIN_SIDE_MM);
            let (a0, a1) = (a0 - da, a1 + da);
            let n = (((a1 - a0).abs() / 0.05).ceil() as usize).clamp(2, 200);
            let arc = |r: f64, a: f64, b: f64| {
                (0..=n).map(move |i| {
                    let t = a + (b - a) * i as f64 / n as f64;
                    (cx + r * t.sin(), cy - r * t.cos())
                })
            };
            arc(ro, a0, a1).chain(arc(ri, a1, a0)).collect()
        }
        Geom::Whole => Vec::new(),
    }
}

/// Notranji in zunanji polmer črk besedila v krogu (s spodnjimi deli črk).
fn arc_band(g: &Geom) -> Option<(f64, f64)> {
    match *g {
        Geom::Arc { r, height, bottom, .. } => {
            let under = height * 0.3;
            Some(if bottom { ((r - height).max(0.0), r + under) } else { ((r - under).max(0.0), r + height) })
        }
        _ => None,
    }
}

pub fn geom_rect(g: &Geom) -> Option<Rect> {
    bounds(geom_outline(g, 0.0))
}

mod group;
mod inspect;
mod pen;
mod select;
mod style;
mod drag;
mod arrange;
mod guides;
mod params;

pub use group::*;
pub use inspect::*;
pub use pen::*;
pub use select::*;
pub use style::*;
pub use drag::*;
pub use arrange::*;
pub use guides::*;
pub use params::*;
