//! Postavitev besedila kot obrisov: vsak glif se oblikuje z rustybuzz (kerning),
//! postavi na sredino svoje širine in zavrti.
use crate::fonts;
use rustybuzz::ttf_parser::{GlyphId, OutlineBuilder, Tag};
use std::fmt::Write;

#[derive(Clone, Debug)]
pub struct Run {
    pub text: String,
    pub family: String,
    pub weight: u16,
    pub italic: bool,
    /// velikost pisave v mm (em)
    pub size: f64,
    /// razmik črk v em
    pub tracking: f64,
    pub color: String,
    /// vodoravno zoženje črk (1 = brez); višina ostane enaka
    pub xscale: f64,
}

struct Glyph {
    id: u16,
    adv: f64,
    xo: f64,
    yo: f64,
}

fn shape(run: &Run) -> (Vec<Glyph>, f64, &'static fonts::Font) {
    let font = fonts::find(&run.family, run.weight, run.italic);
    let mut buf = rustybuzz::UnicodeBuffer::new();
    buf.push_str(&run.text);
    // brez ligatur: vsak znak ostane svoj glif, da razmik črk in lok delujeta predvidljivo
    let feats = [
        rustybuzz::Feature::new(Tag::from_bytes(b"liga"), 0, ..),
        rustybuzz::Feature::new(Tag::from_bytes(b"clig"), 0, ..),
        rustybuzz::Feature::new(Tag::from_bytes(b"kern"), 1, ..),
    ];
    let out = rustybuzz::shape(&font.face, &feats, buf);
    let upm = font.face.units_per_em() as f64;
    let glyphs = out
        .glyph_infos()
        .iter()
        .zip(out.glyph_positions())
        .map(|(i, p)| Glyph {
            id: i.glyph_id as u16,
            adv: p.x_advance as f64,
            xo: p.x_offset as f64,
            yo: p.y_offset as f64,
        })
        .collect();
    (glyphs, upm, font)
}

/// Navpične mere pisave v em: nad osnovnico, pod njo (pozitivno) in višina velikih črk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub ascender: f64,
    pub descender: f64,
    pub cap_height: f64,
    /// višina male črke x in najnižje števke
    pub x_height: f64,
    pub digit_height: f64,
}

pub fn metrics(family: &str, weight: u16, italic: bool) -> Metrics {
    let face = &fonts::find(family, weight, italic).face;
    let upm = face.units_per_em() as f64;
    // mere iz obrisov: kar se res natisne, ne kar piše v glavi pisave
    let top = |c: char| face.glyph_index(c).and_then(|g| face.glyph_bounding_box(g)).map(|b| b.y_max as f64 / upm);
    // velike črke niso nikoli nižje od male x; takšna glava (Special Elite) je napačna
    let lowest = top('x').unwrap_or(0.0);
    let cap = face
        .capital_height()
        .map(|h| h as f64 / upm)
        .filter(|h| *h > 0.0 && *h >= lowest)
        .or_else(|| top('H'))
        .unwrap_or(0.7);
    let x_height = top('x').unwrap_or(0.5 * cap / 0.7);
    let digit_height = ('0'..='9').filter_map(top).reduce(f64::min).unwrap_or(cap);
    Metrics { ascender: face.ascender() as f64 / upm, descender: -face.descender() as f64 / upm, cap_height: cap, x_height, digit_height }
}

/// Skupna širina v mm (vključno z razmikom črk za vsakim glifom).
pub fn width(runs: &[Run]) -> f64 {
    runs.iter()
        .map(|r| {
            let (g, upm, _) = shape(r);
            let k = r.size / upm;
            g.iter().map(|g| (g.adv * k + r.tracking * r.size) * r.xscale).sum::<f64>()
        })
        .sum()
}

/// Prazen prostor pred črnilom prve črke in za črnilom zadnje (mm), skupaj z razmikom za zadnjo črko.
/// Presledek na začetku ali koncu nima črnila in ostane: z njim uporabnik besedilo namerno odmakne.
pub fn bearings(runs: &[Run]) -> (f64, f64) {
    let of = |r: &Run, last: bool| {
        let (glyphs, upm, font) = shape(r);
        let k = r.size / upm * r.xscale;
        let glyph = if last { glyphs.last() } else { glyphs.first() }?;
        let ink = font.face.glyph_bounding_box(GlyphId(glyph.id))?;
        Some(if last { (glyph.adv - glyph.xo - f64::from(ink.x_max)) * k + r.tracking * r.size * r.xscale } else { (glyph.xo + f64::from(ink.x_min)) * k })
    };
    let first = runs.iter().find(|r| !r.text.is_empty()).and_then(|r| of(r, false));
    let last = runs.iter().rfind(|r| !r.text.is_empty()).and_then(|r| of(r, true));
    (first.unwrap_or(0.0), last.unwrap_or(0.0))
}

/// Okvir črnila (mm): od začetka besedila v desno in od osnovnice navzgor; `None`, če črnila ni.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

pub fn ink(runs: &[Run], tall: f64) -> Option<Ink> {
    let mut out: Option<Ink> = None;
    let mut pen = 0.0;
    for r in runs {
        let (glyphs, upm, font) = shape(r);
        let k = r.size / upm;
        let (kx, ky) = (k * r.xscale, k * tall);
        for g in &glyphs {
            if let Some(b) = font.face.glyph_bounding_box(GlyphId(g.id)) {
                let (left, right) = (pen + (g.xo + f64::from(b.x_min)) * kx, pen + (g.xo + f64::from(b.x_max)) * kx);
                let (top, bottom) = ((g.yo + f64::from(b.y_max)) * ky, (g.yo + f64::from(b.y_min)) * ky);
                out = Some(out.map_or(Ink { left, right, top, bottom }, |o| Ink { left: o.left.min(left), right: o.right.max(right), top: o.top.max(top), bottom: o.bottom.min(bottom) }));
            }
            pen += g.adv * kx + r.tracking * r.size * r.xscale;
        }
    }
    out
}

/// Vse velikosti pomnoži s `sc`.
pub fn scaled(runs: &[Run], sc: f64) -> Vec<Run> {
    runs.iter()
        .map(|r| Run { size: r.size * sc, ..r.clone() })
        .collect()
}

/// Črke zoži vodoravno na `sc` prvotne širine; višina ostane.
pub fn condensed(runs: &[Run], sc: f64) -> Vec<Run> {
    runs.iter()
        .map(|r| Run { xscale: r.xscale * sc, ..r.clone() })
        .collect()
}

struct PathOut<'a> {
    d: &'a mut String,
    // x' = a*x + c*y + e ; y' = b*x + d*y + f
    m: [f64; 6],
}

impl PathOut<'_> {
    fn p(&self, x: f32, y: f32) -> (f64, f64) {
        let (x, y) = (x as f64, y as f64);
        (
            self.m[0] * x + self.m[2] * y + self.m[4],
            self.m[1] * x + self.m[3] * y + self.m[5],
        )
    }
}

impl OutlineBuilder for PathOut<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.p(x, y);
        let _ = write!(self.d, "M{x:.3},{y:.3}");
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.p(x, y);
        let _ = write!(self.d, "L{x:.3},{y:.3}");
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (x1, y1) = self.p(x1, y1);
        let (x, y) = self.p(x, y);
        let _ = write!(self.d, "Q{x1:.3},{y1:.3} {x:.3},{y:.3}");
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (x1, y1) = self.p(x1, y1);
        let (x2, y2) = self.p(x2, y2);
        let (x, y) = self.p(x, y);
        let _ = write!(self.d, "C{x1:.3},{y1:.3} {x2:.3},{y2:.3} {x:.3},{y:.3}");
    }
    fn close(&mut self) {
        self.d.push('Z');
    }
}

pub struct Outline<'a> {
    pub color: &'a str,
    pub width: f64,
}

/// `pos(s)` vrne (x, y, zasuk v radianih) za razdaljo `s` vzdolž osnovnice, merjeno od sredine.
/// Vrne SVG `<path>` elemente (en na niz).
pub fn place(
    runs: &[Run],
    total: f64,
    pos: impl Fn(f64) -> (f64, f64, f64),
    outline: Option<&Outline>,
) -> String {
    place_tall(runs, total, 1.0, pos, outline)
}

/// Kot `place`; črke so po višini raztegnjene za `tall`, širina ostane.
pub fn place_tall(
    runs: &[Run],
    total: f64,
    tall: f64,
    pos: impl Fn(f64) -> (f64, f64, f64),
    outline: Option<&Outline>,
) -> String {
    let mut out = String::new();
    let mut s = -total / 2.0;
    for r in runs {
        let (glyphs, upm, font) = shape(r);
        let k = r.size / upm;
        let (kx, ky) = (k * r.xscale, k * tall);
        let mut d = String::new();
        for g in &glyphs {
            let a = g.adv * kx;
            let (px, py, rot) = pos(s + a / 2.0);
            let (sn, c) = rot.sin_cos();
            let ox = px - c * a / 2.0;
            let oy = py - sn * a / 2.0;
            // premik glifa iz oblikovanja (v enotah pisave)
            let (gx, gy) = (g.xo, g.yo);
            let mut b = PathOut {
                d: &mut d,
                m: [
                    c * kx,
                    sn * kx,
                    sn * ky,
                    -c * ky,
                    ox + c * kx * gx + sn * ky * gy,
                    oy + sn * kx * gx - c * ky * gy,
                ],
            };
            font.face.outline_glyph(GlyphId(g.id), &mut b);
            s += a + r.tracking * r.size * r.xscale;
        }
        if d.is_empty() {
            continue;
        }
        match outline {
            Some(o) => {
                let _ = writeln!(
                    out,
                    r#"<path fill="{}" stroke="{}" stroke-width="{}" stroke-linejoin="round" paint-order="stroke" d="{}"/>"#,
                    r.color, o.color, o.width, d
                );
            }
            None => {
                let _ = writeln!(out, r#"<path fill="{}" d="{}"/>"#, r.color, d);
            }
        }
    }
    out
}
