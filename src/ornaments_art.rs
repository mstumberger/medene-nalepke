//! Okraski dodanih dizajnov: rastline, vzorci in risbe po meri reza. Vse risbe so izvirne.
use crate::ornaments::{around, flower, hex, jitter, path, Frame, Point};
use crate::template::OrnamentKind;
use std::f64::consts::PI;
use std::fmt::Write;

/// Rez nalepke (levo, zgoraj, širina, višina) in merilo glede na 60 mm.
struct Cut {
    l: f64,
    t: f64,
    w: f64,
    h: f64,
    u: f64,
}

impl Cut {
    fn of(f: &Frame) -> Cut {
        let edge = (f.inset)(0.0);
        let (mut l, mut t, mut r, mut b) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for (x, y) in &edge {
            (l, t, r, b) = (l.min(*x), t.min(*y), r.max(*x), b.max(*y));
        }
        if edge.is_empty() {
            (l, t, r, b) = (f.cx - f.w / 2.0, f.cy - f.h / 2.0, f.cx + f.w / 2.0, f.cy + f.h / 2.0);
        }
        let (w, h) = ((r - l).max(1.0), (b - t).max(1.0));
        Cut { l, t, w, h, u: (w.min(h) / 60.0).clamp(0.2, 8.0) }
    }
}

pub(crate) fn dot(out: &mut String, (x, y): Point, r: f64, fill: &str) {
    let _ = write!(out, r#"<circle cx="{x:.2}" cy="{y:.2}" r="{r:.2}" fill="{fill}"/>"#);
}

pub(crate) fn line(out: &mut String, a: Point, b: Point, width: f64, color: &str) {
    let _ = write!(
        out,
        r#"<path d="M{:.2},{:.2} L{:.2},{:.2}" fill="none" stroke="{color}" stroke-width="{width:.2}" stroke-linecap="round"/>"#,
        a.0, a.1, b.0, b.1
    );
}

/// Risba v lastnih enotah, postavljena v `at`, zasukana za `deg` in povečana za `s`.
pub(crate) fn placed(out: &mut String, at: Point, deg: f64, s: f64, art: &str) {
    let _ = write!(out, r#"<g transform="translate({:.2} {:.2}) rotate({deg:.1}) scale({s:.4})">{art}</g>"#, at.0, at.1);
}

/// Točka in smer (stopinje) na krivulji s krmilno točko `c`.
pub(crate) fn bend(a: Point, c: Point, b: Point, t: f64) -> (Point, f64) {
    let u = 1.0 - t;
    let at = |a: f64, c: f64, b: f64| u * u * a + 2.0 * u * t * c + t * t * b;
    let slope = |a: f64, c: f64, b: f64| u * (c - a) + t * (b - c);
    ((at(a.0, c.0, b.0), at(a.1, c.1, b.1)), slope(a.1, c.1, b.1).atan2(slope(a.0, c.0, b.0)).to_degrees())
}

pub(crate) fn stem(out: &mut String, a: Point, c: Point, b: Point, width: f64, color: &str) {
    let _ = write!(
        out,
        r#"<path d="M{:.2},{:.2} Q{:.2},{:.2} {:.2},{:.2}" fill="none" stroke="{color}" stroke-width="{width:.2}" stroke-linecap="round"/>"#,
        a.0, a.1, c.0, c.1, b.0, b.1
    );
}

/// Koničast list dolžine `len`; `outline` = samo obris.
pub(crate) fn blade(out: &mut String, at: Point, len: f64, deg: f64, fill: &str) {
    placed(out, at, deg, len / 10.0, &format!(r#"<path d="M0 0 C2.5 -3.2 7 -3 10 0 C7 3 2.5 3.2 0 0 Z" fill="{fill}"/>"#));
}

fn blade_line(out: &mut String, at: Point, len: f64, deg: f64, color: &str, width: f64) {
    placed(
        out,
        at,
        deg,
        len / 10.0,
        &format!(
            r#"<path d="M0 0 C2.5 -3.2 7 -3 10 0 C7 3 2.5 3.2 0 0 Z M0 0 L7 0" fill="none" stroke="{color}" stroke-width="{:.3}"/>"#,
            width * 10.0 / len
        ),
    );
}

/// Vejica z listi in cvetovi v vogalu; `sx`, `sy` zrcalita.
fn sprig(out: &mut String, corner: Point, (sx, sy): (f64, f64), u: f64, a: &str, b: &str) {
    let p = |x: f64, y: f64| (corner.0 + sx * x * u, corner.1 + sy * y * u);
    for (start, ctrl, end) in [(p(1.5, 1.5), p(13.0, 1.0), p(21.0, 6.0)), (p(1.5, 1.5), p(1.0, 11.0), p(5.5, 18.0))] {
        stem(out, start, ctrl, end, 0.35 * u, a);
        for i in 1..6 {
            let (at, deg) = bend(start, ctrl, end, f64::from(i) / 6.0);
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            blade(out, at, (5.0 - 0.4 * f64::from(i)) * u, deg + 48.0 * side, a);
        }
        flower(out, end, 1.25 * u, b, a);
    }
    flower(out, p(6.5, 6.5), 1.7 * u, b, a);
    for (x, y) in [(10.5, 8.0), (8.0, 11.0), (12.5, 4.8)] {
        dot(out, p(x, y), 0.55 * u, b);
    }
}

/// Zvončast lipov socvet s krovnim listom.
fn linden_bloom(out: &mut String, at: Point, deg: f64, u: f64, a: &str, b: &str) {
    let mut art = format!(r#"<path d="M0 0 C2 -1.6 8 -1.8 11 -0.4 C8 1.4 3 1.4 0 0 Z" fill="{b}" opacity="0.55"/><path d="M0 0 L9 -0.3" fill="none" stroke="{a}" stroke-width="0.25"/>"#);
    for (x, y) in [(3.0, 3.8), (5.6, 4.6), (7.4, 2.8), (5.0, 2.2)] {
        let _ = write!(art, r#"<path d="M4 0 Q4 {:.1} {x} {y}" fill="none" stroke="{a}" stroke-width="0.25"/>"#, y * 0.7);
        flower(&mut art, (x, y), 0.8, b, a);
    }
    placed(out, at, deg, u, &art);
}

/// Srčast lipov list.
fn heart_leaf(out: &mut String, at: Point, len: f64, deg: f64, a: &str, vein: &str) {
    placed(
        out,
        at,
        deg,
        len / 10.0,
        &format!(
            r#"<path d="M1 0 C0 -4 3.5 -6 6.3 -3.6 C8 -2 9 -0.7 10.6 0 C9 0.7 8 2 6.3 3.6 C3.5 6 0 4 1 0 Z" fill="{a}"/><path d="M0 0 L8.8 0 M3 0 L5.2 -2.6 M3 0 L5.2 2.6 M5.6 0 L7.4 -1.6 M5.6 0 L7.4 1.6" fill="none" stroke="{vein}" stroke-width="0.3" stroke-linecap="round" opacity="0.8"/>"#
        ),
    );
}

fn linden_branch(out: &mut String, a0: Point, c: Point, b0: Point, u: f64, a: &str, b: &str) {
    stem(out, a0, c, b0, 0.6 * u, a);
    for i in 1..8 {
        let (at, deg) = bend(a0, c, b0, f64::from(i) / 8.0);
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        heart_leaf(out, at, (9.0 - 0.45 * f64::from(i)) * u, deg + 55.0 * side, a, b);
    }
    for t in [0.3, 0.68] {
        let (at, deg) = bend(a0, c, b0, t);
        linden_bloom(out, at, deg + 30.0, u * 0.85, a, b);
    }
    let (end, deg) = bend(a0, c, b0, 1.0);
    heart_leaf(out, end, 5.0 * u, deg, a, b);
}

/// Nazobčan kostanjev list.
fn chestnut_leaf(out: &mut String, at: Point, len: f64, deg: f64, a: &str) {
    let teeth = 11;
    let side = |s: f64| -> Vec<Point> {
        (0..=teeth * 2)
            .map(|i| {
                let t = f64::from(i) / f64::from(teeth * 2);
                let wide = 1.6 * (PI * t.powf(0.85)).sin().max(0.0).powf(0.8);
                let tooth = if i % 2 == 1 { 0.32 } else { 0.0 };
                (10.0 * t + tooth, s * (wide + tooth))
            })
            .collect()
    };
    let mut points = side(-1.0);
    points.extend(side(1.0).into_iter().rev());
    let mut art = format!(r##"<path d="{}" fill="{a}" stroke="#FFFFFF" stroke-width="0.22"/><path d="M-1 0 L9 0" fill="none" stroke="{a}" stroke-width="0.3"/>"##, path(&points));
    for i in 1..6 {
        let x = 1.4 * f64::from(i);
        let _ = write!(art, r##"<path d="M{x:.1} 0 L{:.1} -1.3 M{x:.1} 0 L{:.1} 1.3" fill="none" stroke="#FFFFFF" stroke-width="0.14" opacity="0.55"/>"##, x + 1.3, x + 1.3);
    }
    placed(out, at, deg, len / 10.0, &art);
}

/// Bodičasta ježica s kostanjem.
fn burr(out: &mut String, (x, y): Point, r: f64, a: &str, b: &str) {
    for i in 0..40 {
        let t = 2.0 * PI * f64::from(i) / 40.0;
        let long = r * (1.35 + 0.35 * jitter(i as usize, 11));
        line(out, (x + 0.6 * r * t.cos(), y + 0.6 * r * t.sin()), (x + long * t.cos(), y + long * t.sin()), r * 0.09, a);
    }
    dot(out, (x, y), r * 0.95, a);
    let nut = format!(
        r##"<path d="M0 -6 C5 -5 7 -1 6 2 C5 5 2 6 0 6 C-2 6 -5 5 -6 2 C-7 -1 -5 -5 0 -6 Z" fill="{b}"/><path d="M-4.6 3.6 C-2 2.2 2 2.2 4.6 3.6 C3 5.6 -3 5.6 -4.6 3.6 Z" fill="#E8D3AE"/><path d="M-3.4 -2.6 C-2.4 -4 -1 -4.6 0.4 -4.6" fill="none" stroke="#FFFFFF" stroke-width="0.7" stroke-linecap="round" opacity="0.6"/>"##
    );
    placed(out, (x, y), 12.0, r / 8.5, &nut);
}

/// Kostanjeva veja: listi ob vejici in dve ježici.
fn chestnut_branch(out: &mut String, a0: Point, c: Point, b0: Point, u: f64, a: &str, b: &str) {
    stem(out, a0, c, b0, 0.8 * u, b);
    for i in 1..6 {
        let (at, deg) = bend(a0, c, b0, f64::from(i) / 6.0);
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        chestnut_leaf(out, at, (19.0 - 1.2 * f64::from(i)) * u, deg + 52.0 * side, a);
    }
    let (end, deg) = bend(a0, c, b0, 1.0);
    chestnut_leaf(out, end, 12.0 * u, deg, a);
    for (t, drop, size) in [(0.28, 4.5, 3.4), (0.62, 4.0, 2.8)] {
        let (at, _) = bend(a0, c, b0, t);
        let hang = (at.0 + u, at.1 + drop * u);
        line(out, at, hang, 0.5 * u, b);
        burr(out, hang, size * u, a, b);
    }
}

/// Akacijev grozd, ki visi od `top` navzdol.
fn raceme(out: &mut String, top: Point, len: f64, sway: f64, u: f64, a: &str, b: &str) {
    let end = (top.0 + sway, top.1 + len);
    let ctrl = (top.0 - sway * 0.4, top.1 + len * 0.55);
    stem(out, top, ctrl, end, 0.3 * u, a);
    let n = ((len / (1.3 * u)) as usize).clamp(4, 30);
    for i in 0..n {
        let t = 0.14 + 0.86 * i as f64 / n as f64;
        let (at, _) = bend(top, ctrl, end, t);
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let size = (1.0 - 0.5 * t) * u;
        let petal = format!(
            r#"<path d="M0 0 C1 -2.4 4.4 -2.2 4.2 0.2 C4 2.4 1.2 2.6 0 0 Z" fill="{b}" stroke="{a}" stroke-width="0.3"/><path d="M0 0 C1.4 0.2 2.6 1 2.8 2.6 C1.2 2.8 0.2 1.8 0 0 Z" fill="{b}" stroke="{a}" stroke-width="0.3"/><circle cx="0.3" cy="0" r="0.65" fill="{a}"/>"#
        );
        placed(out, (at.0 + side * 0.9 * u, at.1 + 0.5 * u * jitter(i, 5)), 90.0 - side * 55.0, size * 0.72, &petal);
    }
    dot(out, end, 0.5 * u, b);
}

/// Pernat akacijev list.
fn pinnate(out: &mut String, a0: Point, c: Point, b0: Point, u: f64, a: &str) {
    stem(out, a0, c, b0, 0.3 * u, a);
    for i in 1..8 {
        let (at, deg) = bend(a0, c, b0, f64::from(i) / 8.0);
        for side in [-1.0, 1.0] {
            blade(out, at, (4.2 - 0.2 * f64::from(i)) * u, deg + side * 62.0, a);
        }
    }
    let (end, deg) = bend(a0, c, b0, 1.0);
    blade(out, end, 3.0 * u, deg, a);
}

/// Smrekova veja z iglicami.
fn fir(out: &mut String, a0: Point, c: Point, b0: Point, u: f64, a: &str, twigs: bool) {
    stem(out, a0, c, b0, 0.55 * u, a);
    for i in 0..30 {
        let t = f64::from(i) / 30.0;
        let (at, deg) = bend(a0, c, b0, t);
        for side in [-1.0, 1.0] {
            let d = (deg + side * (42.0 + 8.0 * jitter(i as usize, 21))) * PI / 180.0;
            let long = (4.6 - 2.4 * t) * u;
            line(out, at, (at.0 + long * d.cos(), at.1 + long * d.sin()), 0.32 * u, a);
        }
    }
    if twigs {
        for (t, side) in [(0.22, -1.0), (0.42, 1.0), (0.64, -1.0)] {
            let (at, deg) = bend(a0, c, b0, t);
            let d = (deg + side * 45.0) * PI / 180.0;
            let long = 11.0 * u * (1.0 - t * 0.5);
            let end = (at.0 + long * d.cos(), at.1 + long * d.sin());
            fir(out, at, ((at.0 + end.0) / 2.0, (at.1 + end.1) / 2.0), end, u * 0.6, a, false);
        }
    }
}

fn cone(out: &mut String, at: Point, deg: f64, s: f64, b: &str) {
    let mut art = format!(r#"<ellipse cx="6" cy="0" rx="6" ry="2.8" fill="{b}"/>"#);
    for row in 0..4 {
        for col in -1..=1 {
            let (x, y) = (2.2 + 2.4 * f64::from(row), 1.6 * f64::from(col) + if row % 2 == 0 { 0.0 } else { 0.7 });
            let _ = write!(art, r##"<path d="M{x:.1} {:.1} Q{:.1} {y:.1} {x:.1} {:.1}" fill="none" stroke="#FFF1D6" stroke-width="0.35" opacity="0.75"/>"##, y - 0.9, x + 1.4, y + 0.9);
        }
    }
    placed(out, at, deg, s, &art);
}

fn buckwheat(out: &mut String, base: Point, tall: f64, lean: f64, seed: usize, u: f64, a: &str, b: &str) {
    let top = (base.0 + lean, base.1 - tall);
    let ctrl = (base.0 - lean * 0.3, base.1 - tall * 0.6);
    stem(out, base, ctrl, top, 0.45 * u, a);
    for (i, t) in [0.32, 0.58].into_iter().enumerate() {
        let (at, _) = bend(base, ctrl, top, t);
        let side = if (i + seed) % 2 == 0 { 1.0 } else { -1.0 };
        let art = format!(
            r#"<path d="M0 0 C1 -0.5 2 -3 3 -3 C5 -3 8 -1 9.5 0 C8 1 5 3 3 3 C2 3 1 0.5 0 0 Z" fill="{a}"/><path d="M0 0 L7 0" fill="none" stroke="{b}" stroke-width="0.3"/>"#
        );
        placed(out, at, if side > 0.0 { -28.0 } else { -152.0 }, u * 0.72, &art);
    }
    for (dx, dy, n) in [(0.0, 0.0, 9), (-3.4, 2.6, 6), (3.2, 3.6, 6)] {
        let heart = (top.0 + dx * u, top.1 + dy * u);
        stem(out, bend(base, ctrl, top, 0.82).0, (heart.0, heart.1 + 2.0 * u), heart, 0.25 * u, a);
        for i in 0..n {
            let t = 2.4 * i as f64 + seed as f64;
            let r = 0.75 * u * (i as f64).sqrt();
            let at = (heart.0 + r * t.cos(), heart.1 + r * t.sin() * 0.7);
            dot(out, at, 0.72 * u, b);
            dot(out, at, 0.22 * u, a);
        }
    }
}

fn bee(out: &mut String, at: Point, s: f64, a: &str, b: &str) {
    let art = format!(
        r##"<g stroke="{a}" stroke-width="0.55" stroke-linejoin="round" stroke-linecap="round"><ellipse cx="-2.6" cy="-6" rx="3" ry="4.6" transform="rotate(-28 -2.6 -6)" fill="#EAF6FB"/><ellipse cx="2.4" cy="-6.4" rx="2.6" ry="4.2" transform="rotate(16 2.4 -6.4)" fill="#EAF6FB"/><path d="M-8.4 0.4 L-10.8 0.8" fill="none"/><ellipse cx="-1" cy="0.4" rx="7.6" ry="5.6" fill="{b}"/><path d="M-4.6 -4.4 Q-6 0.4 -4.6 5.2 M-1 -5.2 Q-2.4 0.4 -1 6" fill="none" stroke-width="1.7" stroke-linecap="butt"/><circle cx="6.6" cy="-1" r="4.6" fill="{b}"/><path d="M6.4 -5.4 Q6 -8.4 3.8 -9 M8.4 -5 Q9.6 -7.8 12 -7.8" fill="none"/></g><circle cx="3.8" cy="-9" r="0.8" fill="{a}"/><circle cx="12" cy="-7.8" r="0.8" fill="{a}"/><circle cx="5.6" cy="-1.8" r="0.85" fill="{a}"/><circle cx="8.8" cy="-1.8" r="0.85" fill="{a}"/><circle cx="5.9" cy="-2.1" r="0.28" fill="#FFFFFF"/><circle cx="9.1" cy="-2.1" r="0.28" fill="#FFFFFF"/><path d="M6.2 0.4 Q7.4 1.8 8.8 0.5" fill="none" stroke="{a}" stroke-width="0.5" stroke-linecap="round"/><circle cx="4.4" cy="0.3" r="0.9" fill="#F08A7E" opacity="0.8"/><circle cx="10.2" cy="0.2" r="0.7" fill="#F08A7E" opacity="0.8"/>"##
    );
    placed(out, at, -6.0, s, &art);
}

fn snowflake(out: &mut String, (x, y): Point, r: f64, color: &str) {
    let w = r * 0.13;
    for k in 0..6 {
        let t = PI / 3.0 * f64::from(k);
        let end = (x + r * t.cos(), y + r * t.sin());
        line(out, (x, y), end, w, color);
        let mid = (x + 0.58 * r * t.cos(), y + 0.58 * r * t.sin());
        for side in [-0.75, 0.75] {
            line(out, mid, (mid.0 + 0.36 * r * (t + side).cos(), mid.1 + 0.36 * r * (t + side).sin()), w, color);
        }
    }
}

/// Stilizirana smreka: trikotne etaže.
pub(crate) fn spruce(out: &mut String, (x, y): Point, tall: f64, fill: &str) {
    let half = tall * 0.26;
    let mut points = vec![(x, y - tall)];
    for k in 1..=4 {
        let f = f64::from(k) / 4.0;
        points.push((x + half * (0.35 + 0.65 * f), y - tall * (1.0 - 0.88 * f)));
        if k < 4 {
            points.push((x + half * 0.3 * f, y - tall * (1.0 - 0.88 * f) - tall * 0.03));
        }
    }
    points.push((x + tall * 0.03, y - tall * 0.12));
    points.push((x + tall * 0.03, y));
    points.push((x - tall * 0.03, y));
    points.push((x - tall * 0.03, y - tall * 0.12));
    let right: Vec<Point> = points[1..=7].iter().rev().map(|p| (2.0 * x - p.0, p.1)).collect();
    points.extend(right);
    let _ = write!(out, r#"<path d="{}" fill="{fill}"/>"#, path(&points));
}

pub(crate) fn heart(out: &mut String, at: Point, s: f64, fill: &str) {
    placed(out, at, 0.0, s, &format!(r#"<path d="M0 4 C-2 2.4 -5 0.4 -5 -2.2 C-5 -4.8 -1.4 -5.4 0 -2.6 C1.4 -5.4 5 -4.8 5 -2.2 C5 0.4 2 2.4 0 4 Z" fill="{fill}"/>"#));
}

/// Osemlistna rozeta.
fn rosette(out: &mut String, at: Point, r: f64, a: &str, b: &str) {
    for k in 0..8 {
        blade(out, at, r, 45.0 * f64::from(k), if k % 2 == 0 { a } else { b });
    }
    dot(out, at, r * 0.24, b);
    dot(out, at, r * 0.11, a);
}

/// Stiliziran tulipan z dvema listoma; raste v smer `deg` (0 = navzgor).
fn tulip(out: &mut String, at: Point, deg: f64, s: f64, a: &str, b: &str) {
    let art = format!(
        r#"<path d="M0 0 L0 -5" fill="none" stroke="{a}" stroke-width="0.8"/><path d="M0 -4 C-4 -5 -4.4 -10 -3.6 -12 L-1.4 -9.4 L0 -12.6 L1.4 -9.4 L3.6 -12 C4.4 -10 4 -5 0 -4 Z" fill="{b}"/><path d="M0 -0.4 C-4 0 -7 -2 -8 -5.6 C-4 -5.6 -1 -3.6 0 -0.4 Z M0 -0.4 C4 0 7 -2 8 -5.6 C4 -5.6 1 -3.6 0 -0.4 Z" fill="{a}"/>"#
    );
    placed(out, at, deg, s, &art);
}

/// Okrasek kot SVG. `a` je glavna, `b` druga barva.
pub(crate) fn draw(kind: OrnamentKind, f: &Frame, a: &str, b: &str) -> String {
    let Cut { l, t, w, h, u } = Cut::of(f);
    let (r, bottom, cx, cy) = (l + w, t + h, l + w / 2.0, t + h / 2.0);
    let mut out = String::new();
    match kind {
        OrnamentKind::Sprigs => {
            let (inx, iny) = if f.round { (w * 0.15, h * 0.15) } else { (0.0, 0.0) };
            sprig(&mut out, (l + inx, t + iny), (1.0, 1.0), u, a, b);
            sprig(&mut out, (r - inx, t + iny), (-1.0, 1.0), u, a, b);
        }
        OrnamentKind::LindenBranch => {
            linden_branch(&mut out, (l - 3.0 * u, t + 7.0 * u), (l + w * 0.3, t - 1.0 * u), (l + w * 0.66, t + 8.0 * u), u, a, b);
            linden_branch(&mut out, (r + 3.0 * u, bottom - 9.0 * u), (r - w * 0.1, bottom - 1.0 * u), (r - w * 0.28, bottom - 3.0 * u), u * 0.8, a, b);
        }
        OrnamentKind::Chestnut => {
            chestnut_branch(&mut out, (l - 3.0 * u, t + 2.0 * u), (l + w * 0.24, t + 12.0 * u), (l + w * 0.56, t + 5.0 * u), u, a, b);
            chestnut_branch(&mut out, (r + 3.0 * u, bottom - 7.0 * u), (r - w * 0.1, bottom - 8.0 * u), (r - w * 0.24, bottom - 4.0 * u), u * 0.45, a, b);
        }
        OrnamentKind::Acacia => {
            pinnate(&mut out, (l - 2.0 * u, t + 2.0 * u), (l + w * 0.18, t - 2.0 * u), (l + w * 0.34, t + 8.0 * u), u, a);
            pinnate(&mut out, (r + 2.0 * u, t + 2.0 * u), (r - w * 0.18, t - 2.0 * u), (r - w * 0.34, t + 8.0 * u), u, a);
            for (x, len, sway) in [(0.07, 30.0, -1.5), (0.17, 20.0, 1.0), (0.93, 30.0, 1.5), (0.83, 20.0, -1.0), (0.27, 11.0, 0.5), (0.73, 11.0, -0.5)] {
                raceme(&mut out, (l + w * x, t - 0.5 * u), (len * u).min(h * 0.7), sway * u, u, a, b);
            }
        }
        OrnamentKind::Fir if f.round => {
            // veji ležita po robu kroga
            let at = |deg: f64, k: f64| (cx + w / 2.0 * k * (deg * PI / 180.0).cos(), cy + h / 2.0 * k * (deg * PI / 180.0).sin());
            for (from, to) in [(158.0, 252.0), (-72.0, 22.0)] {
                fir(&mut out, at(from, 0.98), at((from + to) / 2.0, 1.06), at(to, 0.9), u * 0.72, a, false);
            }
            for (deg, turn) in [(158.0, 292.0), (22.0, 248.0)] {
                cone(&mut out, at(deg, 0.99), turn, u * 0.7, b);
            }
        }
        OrnamentKind::Fir => {
            fir(&mut out, (l - 2.0 * u, t + 3.0 * u), (l + 15.0 * u, t + 2.0 * u), (l + 27.0 * u, t + 11.0 * u), u, a, true);
            fir(&mut out, (r + 2.0 * u, bottom - 3.0 * u), (r - 15.0 * u, bottom - 2.0 * u), (r - 27.0 * u, bottom - 11.0 * u), u, a, true);
            cone(&mut out, (l + 5.0 * u, t + 4.0 * u), 68.0, u, b);
            cone(&mut out, (r - 5.0 * u, bottom - 4.0 * u), -112.0, u, b);
        }
        OrnamentKind::Buckwheat => {
            let n = ((w / (8.5 * u)) as usize).clamp(3, 40);
            for i in 0..n {
                let x = l + w * (i as f64 + 0.5) / n as f64;
                // ob straneh višje, da sredina ostane prosta za besedilo
                let side = ((x - cx) / (w / 2.0)).abs();
                let tall = (5.0 + 17.0 * side.powi(3) + 3.0 * jitter(i, 31)) * u;
                // na okrogli nalepki stebla rastejo z loka
                let floor = if f.round { cy + h / 2.0 * (1.0 - (side * 0.92).powi(2)).max(0.0).sqrt() } else { bottom };
                buckwheat(&mut out, (x, floor + if f.round { -0.5 } else { 2.0 } * u), if f.round { tall * 0.75 } else { tall }, (jitter(i, 32) - 0.5) * 5.0 * u, i, u, a, b);
            }
        }
        OrnamentKind::RetroSun => {
            let base = t + h * 0.27;
            let big = (h * 0.2).min(w * 0.3);
            for (k, color) in [(1.0, a), (0.76, b), (0.52, a)] {
                let rr = big * k;
                let _ = write!(out, r#"<path d="M{:.2},{base:.2} A{rr:.2},{rr:.2} 0 0 1 {:.2},{base:.2} Z" fill="{color}"/>"#, cx - rr, cx + rr);
            }
            for i in 0..9 {
                let d = PI * (1.0 + (f64::from(i) + 0.5) / 9.0);
                line(&mut out, (cx + big * 1.12 * d.cos(), base + big * 1.12 * d.sin()), (cx + big * 1.42 * d.cos(), base + big * 1.42 * d.sin()), 1.3 * u, a);
            }
            line(&mut out, (l - 3.0 * u, base), (r + 3.0 * u, base), 0.9 * u, a);
            // valovite proge na dnu
            for (k, color) in [(0, a), (1, b), (2, a)] {
                let y = bottom - (9.6 - 3.6 * f64::from(k)) * u;
                let mut points: Vec<Point> = (0..=80)
                    .map(|i| {
                        let x = l - 3.0 * u + (w + 6.0 * u) * f64::from(i) / 80.0;
                        (x, y + 1.3 * u * ((x - l) / w * 2.0 * PI * 1.5).sin())
                    })
                    .collect();
                points.push((r + 3.0 * u, bottom + 4.0 * u));
                points.push((l - 3.0 * u, bottom + 4.0 * u));
                let _ = write!(out, r#"<path d="{}" fill="{color}"/>"#, path(&points));
            }
        }
        OrnamentKind::HexBand => {
            let cell = 3.4 * u;
            let (dx, dy) = (3f64.sqrt() * cell, 1.5 * cell);
            let columns = ((w / dx) as usize + 3).min(120);
            for (from_top, rows) in [(true, 3usize), (false, 3usize)] {
                for row in 0..rows {
                    for col in 0..columns {
                        let x = l + col as f64 * dx + if row % 2 == 1 { dx / 2.0 } else { 0.0 } - dx / 2.0;
                        let y = if from_top { t + row as f64 * dy } else { bottom - row as f64 * dy };
                        let i = row * columns + col + if from_top { 0 } else { 977 };
                        // zunanja vrsta polna, notranje redkejše
                        if jitter(i, 41) < 0.34 * row as f64 - 0.1 {
                            continue;
                        }
                        let pick = jitter(i, 42);
                        let fill = if pick < 0.3 {
                            a
                        } else if pick < 0.55 {
                            b
                        } else {
                            "none"
                        };
                        let _ = write!(out, r#"<polygon points="{}" fill="{fill}" stroke="{a}" stroke-width="{:.2}"/>"#, hex(x, y, cell * 0.86), 0.45 * u);
                    }
                }
            }
        }
        OrnamentKind::Folk => {
            let outer = (f.inset)(1.4 * u);
            let inner = (f.inset)(6.2 * u);
            for (ring, width) in [(&outer, 0.55), (&inner, 0.55)] {
                let _ = write!(out, r#"<path d="{}" fill="none" stroke="{a}" stroke-width="{:.2}"/>"#, path(ring), width * u);
            }
            for (i, (at, deg)) in around(&(f.inset)(3.8 * u), 3.4 * u, 400).into_iter().enumerate() {
                if i % 2 == 0 {
                    placed(&mut out, at, deg, u, &format!(r#"<path d="M-1.6 0 L0 -1.6 L1.6 0 L0 1.6 Z" fill="{b}"/>"#));
                } else {
                    placed(&mut out, at, deg, u, &format!(r#"<circle cx="0" cy="0" r="0.6" fill="{a}"/>"#));
                }
            }
            if !f.round {
                for (x, y) in [(l, t), (r, t), (r, bottom), (l, bottom)] {
                    let at = (x + 3.8 * u * if x < cx { 1.0 } else { -1.0 }, y + 3.8 * u * if y < cy { 1.0 } else { -1.0 });
                    let _ = write!(out, r##"<circle cx="{:.2}" cy="{:.2}" r="{:.2}" fill="#FFFFFF" stroke="{a}" stroke-width="{:.2}"/>"##, at.0, at.1, 4.9 * u, 0.55 * u);
                    rosette(&mut out, at, 4.0 * u, a, b);
                }
            }
            tulip(&mut out, (cx, t + 17.0 * u), 0.0, 0.75 * u, a, b);
            for side in [-1.0, 1.0] {
                tulip(&mut out, (cx + side * 9.0 * u, t + 15.5 * u), side * 28.0, 0.5 * u, a, b);
            }
        }
        OrnamentKind::Deco => {
            let _ = write!(out, r#"<path d="{}" fill="none" stroke="{a}" stroke-width="{:.2}"/>"#, path(&(f.inset)(2.0 * u)), 0.7 * u);
            let _ = write!(out, r#"<path d="{}" fill="none" stroke="{a}" stroke-width="{:.2}"/>"#, path(&(f.inset)(3.6 * u)), 0.22 * u);
            if !f.round {
                for (sx, sy) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
                    let corner = (cx - sx * w / 2.0 + sx * 3.6 * u, cy - sy * h / 2.0 + sy * 3.6 * u);
                    for radius in [4.0, 6.0, 8.0] {
                        let rr = radius * u;
                        let _ = write!(
                            out,
                            r#"<path d="M{:.2},{:.2} A{rr:.2},{rr:.2} 0 0 {} {:.2},{:.2}" fill="none" stroke="{a}" stroke-width="{:.2}"/>"#,
                            corner.0 + sx * rr,
                            corner.1,
                            if sx * sy > 0.0 { 1 } else { 0 },
                            corner.0,
                            corner.1 + sy * rr,
                            0.3 * u
                        );
                    }
                    dot(&mut out, (corner.0 + sx * 1.8 * u, corner.1 + sy * 1.8 * u), 1.1 * u, a);
                }
            }
            for y in [t + 2.8 * u, bottom - 2.8 * u] {
                let diamond = format!(r#"<path d="M-3.4 0 L0 -2.4 L3.4 0 L0 2.4 Z" fill="{b}" stroke="{a}" stroke-width="0.5"/>"#);
                placed(&mut out, (cx, y), 0.0, u, &diamond);
                for side in [-1.0, 1.0] {
                    dot(&mut out, (cx + side * 5.6 * u, y), 0.8 * u, a);
                }
            }
        }
        OrnamentKind::LineBlooms => {
            let thin = 0.28 * u;
            let n = ((w / (6.5 * u)) as usize).clamp(3, 40);
            for i in 0..n {
                let x = l + w * (i as f64 + 0.5) / n as f64;
                let side = ((x - cx) / (w / 2.0)).abs();
                let tall = (3.0 + 13.0 * side.powi(3) + 4.0 * jitter(i, 51)) * u;
                let base = (x, bottom + 1.0 * u);
                let top = (x + (jitter(i, 52) - 0.5) * 4.0 * u, bottom - tall);
                let ctrl = (x, bottom - tall * 0.5);
                stem(&mut out, base, ctrl, top, thin, a);
                let (mid, _) = bend(base, ctrl, top, 0.45);
                blade_line(&mut out, mid, 4.0 * u, if i % 2 == 0 { -40.0 } else { -140.0 }, a, thin);
                if i % 3 == 2 {
                    for k in [-1.0, 0.0, 1.0] {
                        blade_line(&mut out, top, 2.8 * u, -90.0 + 34.0 * k, a, thin);
                    }
                } else {
                    for k in 0..6 {
                        blade_line(&mut out, top, 2.6 * u, 60.0 * f64::from(k), a, thin);
                    }
                    dot(&mut out, top, 0.7 * u, b);
                }
            }
        }
        OrnamentKind::Winter => {
            let spots = around(&(f.inset)(5.0 * u), 7.5 * u, 80);
            for (i, (at, _)) in spots.into_iter().enumerate() {
                let shift = ((jitter(i, 61) - 0.5) * 3.0 * u, (jitter(i, 62) - 0.5) * 3.0 * u);
                let at = (at.0 + shift.0, at.1 + shift.1);
                if i % 3 == 0 {
                    snowflake(&mut out, at, (2.0 + 1.6 * jitter(i, 63)) * u, a);
                } else if i % 3 == 1 {
                    dot(&mut out, at, (0.35 + 0.45 * jitter(i, 64)) * u, b);
                } else {
                    let star = format!(r#"<path d="M0 -3 Q0.4 -0.4 3 0 Q0.4 0.4 0 3 Q-0.4 0.4 -3 0 Q-0.4 -0.4 0 -3 Z" fill="{b}"/>"#);
                    placed(&mut out, at, 0.0, (0.4 + 0.35 * jitter(i, 65)) * u, &star);
                }
            }
        }
        OrnamentKind::Wreath => {
            let (rx, ry) = (w / 2.0 - 4.6 * u, h / 2.0 - 4.6 * u);
            for side in [-1.0, 1.0] {
                // kot od spodaj (0) proti vrhu
                let at = |d: f64| (cx + side * rx * (d * PI / 180.0).sin(), cy + ry * (d * PI / 180.0).cos());
                for i in 0..24 {
                    let d = 12.0 + 114.0 * f64::from(i) / 23.0;
                    let (p, q) = (at(d), at(d + 3.0));
                    let dir = (q.1 - p.1).atan2(q.0 - p.0) * 180.0 / PI;
                    line(&mut out, p, q, 0.4 * u, a);
                    let lean = if i % 2 == 0 { 38.0 } else { -38.0 };
                    blade(&mut out, p, (5.2 - 0.07 * f64::from(i)) * u, dir + lean, a);
                    if i % 6 == 3 {
                        flower(&mut out, p, 1.5 * u, b, a);
                    }
                }
            }
            heart(&mut out, (cx, cy + ry), 0.6 * u, b);
        }
        OrnamentKind::Bee => {
            let s = (h.min(w) / 80.0).clamp(0.2, 8.0);
            let at = (cx + 4.0 * s, t + h * 0.17);
            let _ = write!(
                out,
                r#"<path d="M{:.2},{:.2} C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2} S{:.2},{:.2} {:.2},{:.2}" fill="none" stroke="{a}" stroke-width="{:.2}" stroke-linecap="round" stroke-dasharray="{:.2} {:.2}"/>"#,
                l - 2.0 * s,
                at.1 + 9.0 * s,
                l + 14.0 * s,
                at.1 + 14.0 * s,
                l + 24.0 * s,
                at.1 - 14.0 * s,
                l + 16.0 * s,
                at.1 - 8.0 * s,
                cx - 22.0 * s,
                at.1 + 8.0 * s,
                at.0 - 13.0 * s,
                at.1 + 1.0 * s,
                0.6 * s,
                1.4 * s,
                1.6 * s
            );
            bee(&mut out, at, s * 1.15, a, b);
            for (x, y, k) in [(0.86, 0.09, 1.9), (0.93, 0.25, 1.3), (0.12, 0.07, 1.5)] {
                flower(&mut out, (l + w * x, t + h * y), k * s, b, a);
            }
        }
        OrnamentKind::Spruces => {
            let n = ((w / (4.6 * u)) as usize).clamp(4, 60);
            for (layer, fill, lift) in [(0u64, b, 3.0), (1, a, 0.0)] {
                for i in 0..=n {
                    let x = l + w * (i as f64 + if layer == 0 { 0.0 } else { 0.5 }) / n as f64;
                    let side = ((x - cx) / (w / 2.0)).abs();
                    let tall = (5.0 + 8.0 * side.powi(2) + 5.0 * jitter(i, 71 + layer)) * u;
                    spruce(&mut out, (x, bottom - lift * u), tall, fill);
                }
                let _ = write!(out, r#"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="{fill}"/>"#, l - 4.0 * u, bottom - lift * u - 0.4 * u, w + 8.0 * u, (lift + 5.0) * u);
            }
        }
        OrnamentKind::Honeycomb
        | OrnamentKind::Meadow
        | OrnamentKind::Garland
        | OrnamentKind::Sunburst
        | OrnamentKind::Linden
        | OrnamentKind::Frame
        | OrnamentKind::Drips
        | OrnamentKind::ChristmasStar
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
        | OrnamentKind::GiftBand => {}
    }
    out
}
