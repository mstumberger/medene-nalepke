//! Medeni okraski, narisani iz obrisa nalepke, zato delujejo na vsaki obliki. Vse risbe so izvirne.
use crate::render::{color_bee, evenly, length};
use crate::template::OrnamentKind;
use std::f64::consts::PI;
use std::fmt::Write;

pub(crate) type Point = (f64, f64);

/// Nalepka, na katero se riše (mm v koordinatah izrisa).
pub(crate) struct Frame<'a> {
    /// obris, pomaknjen navznoter za `d` mm (zaprt mnogokotnik; prva točka ni ponovljena)
    pub inset: &'a dyn Fn(f64) -> Vec<Point>,
    /// sredina in mere celega papirja s prelivom
    pub cx: f64,
    pub cy: f64,
    pub w: f64,
    pub h: f64,
    /// okrogla nalepka nima vogalov
    pub round: bool,
}

/// Ponovljivo "naključje" med 0 in 1.
pub(crate) fn jitter(i: usize, k: u64) -> f64 {
    let mut x = (i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ k.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 32;
    (x % 1000) as f64 / 1000.0
}

/// Najvišja in najnižja točka obrisa na navpičnici `x`.
fn edges(outline: &[Point], x: f64) -> Option<(f64, f64)> {
    let mut found: Option<(f64, f64)> = None;
    for i in 0..outline.len() {
        let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
        if (a.0 - x) * (b.0 - x) > 0.0 || a.0 == b.0 {
            continue;
        }
        let y = a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0);
        found = Some(found.map_or((y, y), |(lo, hi)| (lo.min(y), hi.max(y))));
    }
    found
}

/// `n` mest po obrisu, vsako s smerjo v stopinjah.
pub(crate) fn around(outline: &[Point], spacing: f64, most: usize) -> Vec<(Point, f64)> {
    let mut closed = outline.to_vec();
    let Some(&first) = outline.first() else { return Vec::new() };
    closed.push(first);
    let n = ((length(&closed) / spacing).round() as usize).clamp(4, most);
    let fine = evenly(&closed, n * 4);
    (0..n)
        .filter_map(|i| {
            let at = *fine.get(i * 4)?;
            let next = fine.get((i * 4 + 1) % fine.len())?;
            Some((at, (next.1 - at.1).atan2(next.0 - at.0).to_degrees()))
        })
        .collect()
}

pub(crate) fn path(points: &[Point]) -> String {
    let parts: Vec<String> = points.iter().map(|(x, y)| format!("{x:.2},{y:.2}")).collect();
    format!("M{} Z", parts.join(" L"))
}

pub(crate) fn flower(out: &mut String, (x, y): Point, r: f64, petal: &str, heart: &str) {
    for k in 0..5 {
        let a = 2.0 * PI * f64::from(k) / 5.0 - PI / 2.0;
        let _ = write!(out, r#"<circle cx="{:.2}" cy="{:.2}" r="{:.2}" fill="{petal}"/>"#, x + r * a.cos(), y + r * a.sin(), r * 0.72);
    }
    let _ = write!(out, r#"<circle cx="{x:.2}" cy="{y:.2}" r="{:.2}" fill="{heart}"/>"#, r * 0.55);
}

/// Srčast lipov list z žilami; `len` je dolžina, `deg` smer konice.
fn leaf(out: &mut String, (x, y): Point, len: f64, deg: f64, fill: &str, vein: &str) {
    let _ = write!(
        out,
        r#"<g transform="translate({x:.2} {y:.2}) rotate({deg:.1}) scale({:.3})"><path d="M0 0 C-1 -4 3 -6 6 -3.5 C8 -1.8 9 -0.6 10 0 C9 0.6 8 1.8 6 3.5 C3 6 -1 4 0 0 Z" fill="{fill}"/><path d="M0 0 L8.6 0 M2.5 0 L4.8 -2.4 M2.5 0 L4.8 2.4 M5 0 L6.8 -1.6 M5 0 L6.8 1.6" fill="none" stroke="{vein}" stroke-width="0.35" stroke-linecap="round"/></g>"#,
        len / 10.0
    );
}

pub(crate) fn hex(x: f64, y: f64, a: f64) -> String {
    let points: Vec<String> = (0..6)
        .map(|k| {
            let t = PI / 3.0 * f64::from(k) + PI / 6.0;
            format!("{:.2},{:.2}", x + a * t.cos(), y + a * t.sin())
        })
        .collect();
    points.join(" ")
}

/// Okrasek kot SVG. `a` je glavna, `b` druga barva.
pub(crate) fn draw(kind: OrnamentKind, f: &Frame, a: &str, b: &str) -> String {
    // merilo glede na nalepko 60 mm
    let u = (f.w.min(f.h) / 66.0).clamp(0.2, 8.0);
    let (x0, y0) = (f.cx - f.w / 2.0, f.cy - f.h / 2.0);
    let mut out = String::new();
    match kind {
        OrnamentKind::Honeycomb => {
            let cell = 2.6 * u;
            let (dx, dy) = (3f64.sqrt() * cell, 1.5 * cell);
            let columns = ((f.w / dx) as usize + 2).min(200);
            for row in 0..((f.h / dy) as usize + 2).min(200) {
                for column in 0..columns {
                    let x = x0 + column as f64 * dx + if row % 2 == 1 { dx / 2.0 } else { 0.0 };
                    let y = y0 + row as f64 * dy;
                    let low = ((y - y0) / f.h).clamp(0.0, 1.0);
                    let strength = ((low - 0.25) / 0.6).clamp(0.0, 1.0);
                    if strength <= 0.0 {
                        continue;
                    }
                    let i = row * columns + column;
                    let filled = jitter(i, 3) < 0.18 * strength;
                    let fill = if filled { b } else { "none" };
                    let _ = write!(
                        out,
                        r#"<polygon points="{}" fill="{fill}" stroke="{a}" stroke-width="{:.2}" opacity="{strength:.2}"/>"#,
                        hex(x, y, cell * 0.94),
                        0.28 * u
                    );
                }
            }
        }
        OrnamentKind::Sunburst => {
            let far = f.w.hypot(f.h);
            for i in 0..24 {
                let t = 2.0 * PI * f64::from(i) / 24.0;
                let half = PI / 48.0;
                let tip = |t: f64| (f.cx + far * t.cos(), f.cy + far * t.sin());
                let _ = write!(out, r#"<path d="{}" fill="{a}" opacity="0.7"/>"#, path(&[(f.cx, f.cy), tip(t - half), tip(t + half)]));
            }
            for (r, opacity) in [(0.34, 0.35), (0.26, 0.55), (0.18, 0.85)] {
                let _ = write!(out, r#"<circle cx="{:.2}" cy="{:.2}" r="{:.2}" fill="{b}" opacity="{opacity}"/>"#, f.cx, f.cy, f.w.min(f.h) * r);
            }
        }
        OrnamentKind::Meadow => {
            let ground = (f.inset)(0.0);
            let step = 1.5 * u;
            let deepest = ground.iter().fold(f64::MIN, |m, p| m.max(p.1));
            for i in 0..((f.w / step) as usize).min(400) {
                let x = x0 + (i as f64 + 0.5) * step;
                let Some((_, bottom)) = edges(&ground, x) else { continue };
                // ob straneh okrogle nalepke in amfore trava ne leze navzgor
                if bottom < deepest - 13.0 * u {
                    continue;
                }
                let tall = (3.0 + 6.0 * jitter(i, 1)) * u;
                let lean = (jitter(i, 2) - 0.5) * 4.0 * u;
                let tip = (x + lean, bottom - tall);
                let _ = write!(
                    out,
                    r#"<path d="M{x:.2},{:.2} Q{x:.2},{:.2} {:.2},{:.2}" fill="none" stroke="{a}" stroke-width="{:.2}" stroke-linecap="round"/>"#,
                    bottom + 3.0,
                    bottom - tall * 0.6,
                    tip.0,
                    tip.1,
                    0.32 * u
                );
                if i % 4 == 2 {
                    flower(&mut out, tip, (0.7 + 0.5 * jitter(i, 4)) * u, b, a);
                } else if i % 7 == 0 {
                    leaf(&mut out, (x, bottom - tall * 0.35), 2.8 * u, -35.0, a, a);
                }
            }
        }
        OrnamentKind::Garland => {
            let outline = (f.inset)(3.2 * u);
            for (i, (at, deg)) in around(&outline, 3.7 * u, 200).into_iter().enumerate() {
                if i % 8 == 4 {
                    out.push_str(&color_bee(at.0, at.1, 0.62 * u, at.0 > f.cx));
                } else if i % 2 == 0 {
                    flower(&mut out, at, 1.05 * u, b, a);
                } else {
                    leaf(&mut out, at, 2.7 * u, deg + 35.0, a, b);
                    leaf(&mut out, at, 2.7 * u, deg + 145.0, a, b);
                }
            }
        }
        OrnamentKind::Linden => {
            let outline = (f.inset)(3.4 * u);
            for (i, (at, deg)) in around(&outline, 4.8 * u, 160).into_iter().enumerate() {
                let turn = if i % 2 == 0 { -32.0 } else { 32.0 };
                leaf(&mut out, at, 5.0 * u, deg + turn, a, b);
                if i % 3 == 0 {
                    for (dx, dy) in [(0.0, 0.0), (1.1, 0.5), (0.3, 1.2)] {
                        let _ = write!(out, r#"<circle cx="{:.2}" cy="{:.2}" r="{:.2}" fill="{b}"/>"#, at.0 + dx * u, at.1 + dy * u, 0.55 * u);
                    }
                }
            }
        }
        OrnamentKind::Frame => {
            let outer = (f.inset)(1.6 * u);
            let inner = (f.inset)(3.0 * u);
            let _ = write!(out, r#"<path d="{}" fill="none" stroke="{a}" stroke-width="{:.2}"/>"#, path(&outer), 0.6 * u);
            let _ = write!(out, r#"<path d="{}" fill="none" stroke="{a}" stroke-width="{:.2}"/>"#, path(&inner), 0.22 * u);
            // vogali: točke obrisa, ki so najdlje v štirih poševnih smereh
            // na okrogli nalepki sta okrasa levo in desno, da ne sežeta v besedilo v krogu
            let corners: &[(f64, f64)] =
                if f.round { &[(-1.0, 0.0), (1.0, 0.0)] } else { &[(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] };
            for &(sx, sy) in corners {
                let reach = |p: &Point| (p.0 - f.cx) * sx / f.w + (p.1 - f.cy) * sy / f.h;
                let Some(&corner) = inner.iter().max_by(|p, q| reach(p).total_cmp(&reach(q))) else { continue };
                let deg = (-sy).atan2(-sx).to_degrees();
                for turn in [-50.0, 0.0, 50.0] {
                    leaf(&mut out, corner, if turn == 0.0 { 4.4 * u } else { 3.2 * u }, deg + turn, a, b);
                }
                let _ = write!(out, r#"<circle cx="{:.2}" cy="{:.2}" r="{:.2}" fill="{b}" stroke="{a}" stroke-width="{:.2}"/>"#, corner.0, corner.1, 1.0 * u, 0.35 * u);
            }
        }
        OrnamentKind::Drips => {
            let edge = (f.inset)(0.0);
            let step = 0.5 * u;
            let drips = [(0.13, 5.0, 1.5), (0.27, 9.0, 1.8), (0.44, 4.0, 1.3), (0.61, 7.0, 1.6), (0.76, 11.0, 1.9), (0.89, 5.0, 1.4)];
            let mut low = Vec::new();
            let (left, right) = edge.iter().fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p.0), m.1.max(p.0)));
            let top_at = |x: f64| edges(&edge, x.clamp(left + 0.01, right - 0.01)).map_or(f.cy, |e| e.0);
            for i in 0..=((f.w / step) as usize).min(1000) {
                let x = x0 + i as f64 * step;
                let top = top_at(x);
                // kjer rob pade ob straneh, se med stanjša
                let thin = (1.0 - (top - top_at(f.cx)) / (0.3 * f.h)).clamp(0.0, 1.0);
                let mut down = 3.6 * u + (x / (2.3 * u)).sin() * 0.7 * u;
                for (at, long, wide) in drips {
                    let off = (x - (x0 + at * f.w)).abs() / (wide * u);
                    if off < 1.0 {
                        down += long * u * (1.0 - off.powi(4)).sqrt();
                    }
                }
                low.push((x, top + down * thin));
            }
            let mut all = vec![(x0, y0), (x0 + f.w, y0)];
            all.extend(low.iter().rev());
            let _ = write!(out, r#"<path d="{}" fill="{a}"/>"#, path(&all));
            for (at, long, wide) in drips {
                let x = x0 + at * f.w;
                let top = top_at(x);
                let _ = write!(
                    out,
                    r#"<ellipse cx="{:.2}" cy="{:.2}" rx="{:.2}" ry="{:.2}" fill="{b}"/>"#,
                    x - wide * u * 0.3,
                    top + (3.0 + long * 0.75) * u,
                    wide * u * 0.2,
                    wide * u * 0.7
                );
            }
        }
        OrnamentKind::Sprigs
        | OrnamentKind::LindenBranch
        | OrnamentKind::Chestnut
        | OrnamentKind::Acacia
        | OrnamentKind::Fir
        | OrnamentKind::Buckwheat
        | OrnamentKind::RetroSun
        | OrnamentKind::HexBand
        | OrnamentKind::Folk
        | OrnamentKind::Deco
        | OrnamentKind::LineBlooms
        | OrnamentKind::Winter
        | OrnamentKind::Wreath
        | OrnamentKind::Bee
        | OrnamentKind::Spruces => out = crate::ornaments_art::draw(kind, f, a, b),
        OrnamentKind::ChristmasStar
        | OrnamentKind::HollyWreath
        | OrnamentKind::SnowVillage
        | OrnamentKind::RedRibbon
        | OrnamentKind::HollySprigs
        | OrnamentKind::Fireworks
        | OrnamentKind::NicholasBoot
        | OrnamentKind::PussyWillow
        | OrnamentKind::EasterEggs
        | OrnamentKind::BeeHearts
        | OrnamentKind::Bouquet
        | OrnamentKind::Party
        | OrnamentKind::Nursery
        | OrnamentKind::Rings
        | OrnamentKind::Laurel
        | OrnamentKind::Gratitude
        | OrnamentKind::GiftBand => out = crate::ornaments_festive::draw(kind, f, a, b),
    }
    out
}
