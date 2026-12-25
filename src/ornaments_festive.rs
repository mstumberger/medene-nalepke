//! Okraski prazničnih dizajnov. Vse risbe so izvirne.
//!
//! Vsak okrasek je narisan v mm svojega dizajna (izhodišče na sredini nalepke) in se na drugi obliki
//! ali velikosti samo pomanjša ali poveča.
use crate::ornaments::{flower, jitter, path, Frame, Point};
use crate::ornaments_art::{bend, blade, dot, heart, line, placed, spruce, stem};
use crate::render::color_bee;
use crate::template::OrnamentKind;
use std::f64::consts::PI;
use std::fmt::Write;

/// Mere dizajna, za katerega je okrasek narisan.
fn design_size(kind: OrnamentKind) -> (f64, f64) {
    use OrnamentKind::*;
    match kind {
        HollyWreath => (76.0, 76.0),
        SnowVillage | PussyWillow => (99.1, 67.7),
        RedRibbon => (90.0, 135.0),
        HollySprigs => (145.0, 17.0),
        NicholasBoot => (99.1, 93.1),
        EasterEggs => (88.0, 88.0),
        Bouquet => (92.0, 76.0),
        Party => (95.0, 95.0),
        Rings => (63.5, 72.0),
        Gratitude => (99.1, 57.0),
        GiftBand => (192.0, 62.0),
        _ => (80.0, 80.0),
    }
}

fn polar((x, y): Point, r: f64, deg: f64) -> Point {
    let t = deg * PI / 180.0;
    (x + r * t.cos(), y + r * t.sin())
}

fn shape(out: &mut String, d: &str, fill: &str) {
    let _ = write!(out, r#"<path d="{d}" fill="{fill}"/>"#);
}

fn stroked(out: &mut String, d: &str, width: f64, color: &str) {
    let _ = write!(out, r#"<path d="{d}" fill="none" stroke="{color}" stroke-width="{width:.2}" stroke-linecap="round" stroke-linejoin="round"/>"#);
}

fn polygon(out: &mut String, points: &[Point], fill: &str) {
    shape(out, &path(points), fill);
}

fn star(out: &mut String, at: Point, r: f64, fill: &str) {
    let points: Vec<Point> = (0..10).map(|i| polar(at, if i % 2 == 0 { r } else { r * 0.42 }, -90.0 + 36.0 * f64::from(i))).collect();
    polygon(out, &points, fill);
}

/// Štirikraka iskrica.
fn glint(out: &mut String, at: Point, r: f64, fill: &str) {
    placed(out, at, 0.0, r / 3.0, &format!(r#"<path d="M0 -3 Q0.35 -0.35 3 0 Q0.35 0.35 0 3 Q-0.35 0.35 -3 0 Q-0.35 -0.35 0 -3 Z" fill="{fill}"/>"#));
}

/// Bodičast list bodike.
fn holly(out: &mut String, at: Point, len: f64, deg: f64, fill: &str, vein: &str) {
    placed(
        out,
        at,
        deg,
        len / 10.0,
        &format!(
            r#"<path d="M0 0 Q1.6 -0.8 1.6 -3 Q3 -1.8 4.4 -3.9 Q5.6 -2 7.4 -3 Q7.6 -1 10 0 Q7.6 1 7.4 3 Q5.6 2 4.4 3.9 Q3 1.8 1.6 3 Q1.6 0.8 0 0 Z" fill="{fill}"/><path d="M0.4 0 L8.4 0" fill="none" stroke="{vein}" stroke-width="0.3" stroke-linecap="round" opacity="0.7"/>"#
        ),
    );
}

fn berry(out: &mut String, (x, y): Point, r: f64, fill: &str) {
    dot(out, (x, y), r, fill);
    dot(out, (x - r * 0.35, y - r * 0.35), r * 0.25, "#FFFFFF");
}

/// Smrekova vejica z gostimi iglicami od `a` do `b` prek `c`.
fn twig(out: &mut String, a0: Point, c: Point, b0: Point, long: f64, width: f64, color: &str) {
    stem(out, a0, c, b0, width * 1.6, color);
    for i in 0..26 {
        let t = f64::from(i) / 26.0;
        let (at, deg) = bend(a0, c, b0, t);
        for side in [-1.0, 1.0] {
            let d = deg + side * (40.0 + 10.0 * jitter(i as usize, 81));
            line(out, at, polar(at, long * (1.0 - 0.45 * t), d), width, color);
        }
    }
    let (end, deg) = bend(a0, c, b0, 1.0);
    line(out, end, polar(end, long * 0.6, deg), width, color);
}

/// Okrogla bunkica z zanko.
fn bauble(out: &mut String, (x, y): Point, r: f64, hang: f64, fill: &str) {
    line(out, (x, y - r - hang), (x, y - r), 0.22, fill);
    dot(out, (x, y), r, fill);
    let _ = write!(out, r#"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="{fill}"/>"#, x - r * 0.3, y - r * 1.3, r * 0.6, r * 0.45);
    stroked(out, &format!("M{:.2},{:.2} Q{:.2},{:.2} {:.2},{:.2}", x - r * 0.62, y - r * 0.1, x - r * 0.5, y - r * 0.6, x - r * 0.05, y - r * 0.66), r * 0.16, "#FFFFFF");
}

/// Pentlja s trakovoma; `s` je polovica širine.
fn bow(out: &mut String, at: Point, s: f64, fill: &str, shade: &str) {
    let art = format!(
        r#"<path d="M-1 1 C-3 6 -5 9 -7.4 13 L-4.4 11.8 L-3.4 15 C-1.8 10.4 0 6 1.4 1.4 Z M1 1 C3 6 5 9 7.4 13 L4.4 11.8 L3.4 15 C1.8 10.4 0 6 -1.4 1.4 Z" fill="{fill}"/><path d="M0 0 C-3 -5.6 -10 -7.4 -10 -2.4 C-10 3.4 -4 3.6 0 0 Z M0 0 C3 -5.6 10 -7.4 10 -2.4 C10 3.4 4 3.6 0 0 Z" fill="{fill}"/><path d="M-1.6 -0.4 C-4 -3 -7.6 -3.8 -7.8 -1.8 C-6 -0.4 -4 0 -1.6 -0.4 Z M1.6 -0.4 C4 -3 7.6 -3.8 7.8 -1.8 C6 -0.4 4 0 1.6 -0.4 Z" fill="{shade}"/><rect x="-2" y="-2.2" width="4" height="4.4" rx="1.3" fill="{fill}" stroke="{shade}" stroke-width="0.4"/>"#
    );
    placed(out, at, 0.0, s / 10.0, &art);
}

fn christmas_star(out: &mut String, a: &str, b: &str) {
    // okvir
    let _ = write!(out, r#"<rect x="-37.4" y="-37.4" width="74.8" height="74.8" rx="2.2" fill="none" stroke="{a}" stroke-width="0.45"/>"#);
    for sx in [-1.0, 1.0] {
        let c = (sx * 41.0, -41.0);
        twig(out, c, (sx * 26.0, -38.0), (sx * 12.0, -30.0), 5.2, 0.42, b);
        twig(out, c, (sx * 39.0, -24.0), (sx * 31.0, -9.0), 5.0, 0.42, b);
        twig(out, c, (sx * 29.0, -31.0), (sx * 24.0, -21.0), 3.6, 0.38, b);
        bauble(out, (sx * 25.0, -23.5), 2.5, 6.0, a);
        bauble(out, (sx * 33.0, -15.0), 1.8, 6.0, "#B5262E");
        berry(out, (sx * 33.0, -33.0), 1.3, "#B5262E");
        berry(out, (sx * 30.8, -34.2), 1.1, "#B5262E");
    }
    star(out, (0.0, -28.6), 6.4, a);
    for (x, y, r) in [(-10.0, -31.0, 1.5), (10.5, -27.0, 1.2), (-13.5, -23.0, 0.9), (13.0, -33.5, 1.6), (-32.0, 10.0, 1.3), (33.0, 4.0, 1.6), (-34.0, 25.0, 1.0), (32.0, 22.0, 1.1)] {
        glint(out, (x, y), r, a);
    }
    for i in 0..26 {
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let at = (side * (31.5 + 4.5 * jitter(i, 82)), -6.0 + 40.0 * jitter(i, 83));
        dot(out, at, 0.25 + 0.3 * jitter(i, 84), a);
    }
}

fn holly_wreath(out: &mut String, a: &str, b: &str) {
    let ring = 33.2;
    let _ = write!(out, r#"<circle cx="0" cy="0" r="{ring}" fill="none" stroke="{a}" stroke-width="0.8"/>"#);
    for i in 0..48 {
        let d = 7.5 * f64::from(i);
        let at = polar((0.0, 0.0), ring, d);
        let out_side = if i % 2 == 0 { 1.0 } else { -1.0 };
        // iglice pod listi
        for k in [-1.0, 0.0, 1.0] {
            line(out, at, polar(at, 5.2, d + 90.0 + k * 34.0 + out_side * 22.0), 0.34, "#5F8A62");
        }
    }
    for i in 0..30 {
        let d = 12.0 * f64::from(i);
        let at = polar((0.0, 0.0), ring, d);
        let fill = if i % 2 == 0 { a } else { "#3F7A4E" };
        holly(out, at, 7.6, d + 90.0 + if i % 2 == 0 { 32.0 } else { -32.0 }, fill, "#DCE8C8");
    }
    for i in 0..10 {
        let d = 36.0 * f64::from(i) + 18.0;
        let at = polar((0.0, 0.0), ring, d);
        berry(out, at, 1.35, b);
        berry(out, polar(at, 2.1, d + 35.0), 1.15, b);
        berry(out, polar(at, 2.0, d + 150.0), 1.05, b);
    }
    bow(out, (0.0, 29.6), 6.8, b, "#7E1420");
}

fn snow_village(out: &mut String, a: &str, b: &str) {
    // vas stoji pod besedilom
    let mut village = String::new();
    // luna in zvezde
    dot(out, (37.0, -22.0), 5.2, b);
    let _ = write!(out, r##"<circle cx="34.6" cy="-23.4" r="4.6" fill="#1C2F55"/>"##);
    for i in 0..44 {
        let at = (-48.0 + 96.0 * jitter(i, 85), -32.0 + 42.0 * jitter(i, 86));
        // sredina ostane mirna za besedilo
        if at.0.abs() < 31.0 {
            continue;
        }
        if i % 4 == 0 {
            glint(out, at, 1.4, b);
        } else {
            dot(out, at, 0.22 + 0.32 * jitter(i, 87), a);
        }
    }
    let sky = out;
    let out = &mut village;
    // hrib v ozadju
    shape(out, "M-55 22 C-40 13 -22 20 -8 21 C10 22 26 11 55 17 L55 40 L-55 40 Z", "#AFC4E2");
    for (x, y, t) in [(-46.0, 23.0, 14.0), (-41.0, 23.5, 10.0), (-13.0, 26.0, 8.0), (10.0, 25.0, 9.0), (15.0, 24.0, 12.0), (46.0, 22.0, 15.0), (40.5, 23.0, 10.0)] {
        spruce(out, (x, y), t, "#2F4A72");
    }
    shape(out, "M-55 28 C-36 21 -18 27 2 27.5 C22 28 36 21 55 25 L55 40 L-55 40 Z", a);
    // hiše: stena, streha, okna
    let house = |out: &mut String, x: f64, y: f64, w: f64, h: f64| {
        let _ = write!(out, r##"<rect x="{:.2}" y="{:.2}" width="{w:.2}" height="{h:.2}" fill="#23385F" stroke="{a}" stroke-width="0.35"/>"##, x - w / 2.0, y - h);
        let _ = write!(out, r##"<rect x="{:.2}" y="{:.2}" width="1.1" height="2.6" fill="#23385F" stroke="{a}" stroke-width="0.3"/>"##, x + w * 0.18, y - h - w * 0.42);
        polygon(out, &[(x - w / 2.0 - 1.2, y - h + 0.4), (x, y - h - w * 0.42), (x + w / 2.0 + 1.2, y - h + 0.4)], a);
        for dx in [-0.22, 0.22] {
            let _ = write!(out, r#"<rect x="{:.2}" y="{:.2}" width="1.8" height="2" fill="{b}"/>"#, x + w * dx - 0.9, y - h * 0.68);
        }
    };
    house(out, -32.0, 28.5, 9.0, 6.0);
    house(out, -21.0, 29.0, 7.5, 5.0);
    house(out, 34.0, 28.0, 9.5, 6.5);
    house(out, 23.0, 29.0, 7.0, 4.8);
    // cerkev
    house(out, -1.0, 30.0, 11.0, 5.6);
    let _ = write!(out, r##"<rect x="4.2" y="17.6" width="5" height="12.4" fill="#23385F" stroke="{a}" stroke-width="0.35"/><rect x="5.9" y="20" width="1.6" height="2.6" rx="0.8" fill="{b}"/>"##);
    polygon(out, &[(3.6, 18.0), (6.7, 10.6), (9.8, 18.0)], a);
    line(out, (6.7, 10.8), (6.7, 8.4), 0.3, b);
    line(out, (5.8, 9.2), (7.6, 9.2), 0.3, b);
    for (x, t) in [(-43.0, 9.0), (-39.0, 6.0), (13.5, 7.0), (43.5, 10.0)] {
        spruce(out, (x, 31.0), t, "#1D3357");
    }
    stroked(out, "M-50 32.6 C-30 30 -10 33 8 32 S38 30 50 32", 0.3, "#AFC4E2");
    placed(sky, (0.0, 2.8), 0.0, 1.0, &village);
}

fn red_ribbon(out: &mut String, a: &str, b: &str) {
    for (rx, ry, w) in [(41.4, 63.8, 1.1), (39.4, 61.8, 0.3)] {
        let _ = write!(out, r#"<ellipse cx="0" cy="0" rx="{rx}" ry="{ry}" fill="none" stroke="{a}" stroke-width="{w}"/>"#);
    }
    // vejici pod pentljo
    for side in [-1.0, 1.0] {
        twig(out, (0.0, -47.0), (side * 12.0, -53.0), (side * 27.0, -43.0), 4.6, 0.4, "#3F6B4A");
        twig(out, (0.0, -47.0), (side * 8.0, -42.0), (side * 19.0, -38.0), 3.6, 0.36, "#3F6B4A");
        star(out, (side * 25.0, 17.6), 1.7, b);
        star(out, (side * 30.0, 18.4), 1.0, b);
    }
    bow(out, (0.0, -48.0), 15.0, a, "#7E1420");
    for (x, y) in [(-6.6, -41.4), (6.6, -41.4)] {
        berry(out, (x, y), 1.5, a);
    }
    star(out, (0.0, 57.2), 2.6, b);
    for side in [-1.0, 1.0] {
        star(out, (side * 6.2, 56.2), 1.4, b);
    }
}

fn holly_sprigs(out: &mut String, a: &str, b: &str) {
    let _ = write!(out, r#"<rect x="-76" y="-12" width="63" height="24" fill="{a}"/>"#);
    for (x, sx) in [(-69.5, 1.0), (-19.5, -1.0)] {
        for (deg, len) in [(-52.0, 7.0), (4.0, 8.0), (58.0, 6.4)] {
            holly(out, (x, -1.0), len, if sx > 0.0 { deg } else { 180.0 - deg }, "#4E8A5A", "#DCE8C8");
        }
        berry(out, (x + sx * 0.4, -1.2), 1.25, b);
        berry(out, (x - sx * 0.6, 0.8), 1.05, b);
        berry(out, (x + sx * 1.6, 0.6), 0.95, b);
    }
    for i in 0..22 {
        let at = (-72.0 + 56.0 * jitter(i, 88), -7.6 + 15.2 * jitter(i, 89));
        // ob imenu in voščilu ni pik
        if at.0 > -62.0 && at.0 < -26.0 {
            continue;
        }
        dot(out, at, 0.22 + 0.2 * jitter(i, 90), "#FFFFFF");
    }
    for y in [-7.3, 7.3] {
        line(out, (-13.0, y), (73.0, y), 0.3, b);
    }
}

fn firework(out: &mut String, at: Point, r: f64, rays: u32, color: &str) {
    for i in 0..rays {
        let d = 360.0 * f64::from(i) / f64::from(rays) - 90.0;
        line(out, polar(at, r * 0.28, d), polar(at, r * 0.74, d), r * 0.055, color);
        dot(out, polar(at, r, d), r * 0.075, color);
        dot(out, polar(at, r * 0.5, d + 180.0 / f64::from(rays)), r * 0.04, color);
    }
    glint(out, at, r * 0.2, color);
}

fn fireworks(out: &mut String, a: &str, b: &str) {
    firework(out, (-19.0, -29.5), 7.8, 14, a);
    firework(out, (17.5, -29.5), 6.6, 12, b);
    firework(out, (0.0, -33.0), 4.2, 10, "#E8788A");
    firework(out, (31.0, -18.0), 4.4, 10, a);
    firework(out, (-31.5, -18.0), 3.6, 9, b);
    for i in 0..70 {
        let d = 360.0 * jitter(i, 91);
        let at = polar((0.0, 0.0), 29.0 + 9.0 * jitter(i, 92), d);
        if i % 7 == 0 {
            glint(out, at, 1.3, a);
        } else {
            dot(out, at, 0.18 + 0.28 * jitter(i, 93), if i % 3 == 0 { b } else { a });
        }
    }
}

/// Bonbon v papirčku.
fn candy(out: &mut String, at: Point, deg: f64, s: f64, fill: &str, stripe: &str) {
    let art = format!(
        r#"<path d="M-3 0 L-6.4 -2.6 L-5.6 0 L-6.4 2.6 Z M3 0 L6.4 -2.6 L5.6 0 L6.4 2.6 Z" fill="{fill}"/><ellipse cx="0" cy="0" rx="3.8" ry="2.9" fill="{fill}"/><path d="M-1.4 -2.6 Q-0.2 0 -1.4 2.6 M1.2 -2.7 Q2.4 0 1.2 2.7" fill="none" stroke="{stripe}" stroke-width="0.8"/>"#
    );
    placed(out, at, deg, s, &art);
}

fn mandarin(out: &mut String, (x, y): Point, r: f64) {
    dot(out, (x, y), r, "#F08A1D");
    dot(out, (x - r * 0.34, y - r * 0.34), r * 0.24, "#FFC56B");
    for i in 0..7 {
        dot(out, (x - r * 0.5 + r * jitter(i, 94), y - r * 0.2 + r * 0.8 * jitter(i, 95)), r * 0.045, "#C9650C");
    }
    blade(out, (x, y - r * 0.92), r * 1.1, -28.0, "#3F7A3E");
    dot(out, (x, y - r * 0.9), r * 0.13, "#6B4A1E");
}

fn walnut(out: &mut String, at: Point, deg: f64, s: f64) {
    let art = r##"<ellipse cx="0" cy="0" rx="4.4" ry="3.6" fill="#B07A45"/><path d="M-4.2 0 C-2 -0.8 0 0.8 4.2 0 M-2.6 -2.2 Q-1.4 -1.4 -1.8 -0.6 M1.4 -2.8 Q0.8 -1.6 2.4 -1.2 M-1.6 1 Q-2.4 2 -1.2 2.6 M1.6 0.8 Q2.8 1.4 2 2.6" fill="none" stroke="#7A4C24" stroke-width="0.45" stroke-linecap="round"/>"##;
    placed(out, at, deg, s, art);
}

fn nicholas_boot(out: &mut String, a: &str, b: &str) {
    // nočno nebo za voščilom
    shape(out, "M-55 -52 L55 -52 L55 -28 C30 -21 14 -30 -4 -28 C-22 -26 -36 -21 -55 -27 Z", a);
    for i in 0..34 {
        let at = (-47.0 + 94.0 * jitter(i, 96), -45.0 + 15.0 * jitter(i, 97));
        if at.0.abs() < 29.0 && at.1 > -41.0 {
            continue;
        }
        if i % 3 == 0 {
            star(out, at, 1.0 + jitter(i, 98), b);
        } else {
            dot(out, at, 0.25 + 0.25 * jitter(i, 99), "#FFFFFF");
        }
    }
    // škorenj z darili
    let boot = r##"<path d="M-7 -17 L7 -17 L7 1 C7 4 9 5 13 6 C18 7.4 19 10 18 13 L-5 13 C-8 13 -8.4 11 -8 8 Z" fill="#B5262E"/><path d="M-8 9.4 L18.6 9.8 C18.8 11 18.4 12.2 18 13 L-5 13 C-7 13 -8 11.6 -8 9.4 Z" fill="#6E1B14"/><rect x="-8.6" y="-19.4" width="17.2" height="5.6" rx="2.4" fill="#FFFFFF" stroke="#C9B79A" stroke-width="0.4"/><path d="M-6.6 -13 C-5 -6 -5.4 2 -6.4 7" fill="none" stroke="#FFFFFF" stroke-width="0.8" stroke-linecap="round" opacity="0.35"/>"##;
    // palčka in vejica štrlita iz škornja
    let cane = "M-39 26 L-39 17 C-39 12.6 -32.8 12.6 -32.8 17.2";
    stroked(out, cane, 3.0, "#B5262E");
    stroked(out, cane, 2.1, "#FFFFFF");
    for k in 0..4 {
        let y = 22.4 - 2.3 * f64::from(k);
        line(out, (-39.8, y), (-38.2, y - 1.3), 0.8, "#B5262E");
    }
    twig(out, (-40.0, 24.0), (-45.0, 18.0), (-47.5, 13.0), 3.0, 0.38, "#3F7A4E");
    candy(out, (-32.6, 19.8), -55.0, 0.6, b, "#FFFFFF");
    placed(out, (-37.0, 36.2), -4.0, 0.78, boot);
    star(out, (-38.8, 32.4), 2.4, b);
    mandarin(out, (-15.0, 41.0), 4.8);
    walnut(out, (-5.6, 42.6), -14.0, 0.95);
    candy(out, (4.6, 42.0), 16.0, 0.95, "#B5262E", "#FFFFFF");
    mandarin(out, (38.0, 38.6), 6.0);
    mandarin(out, (27.0, 41.4), 4.4);
    walnut(out, (16.0, 42.4), 24.0, 1.0);
    candy(out, (44.0, 27.0), -38.0, 0.8, "#3C6FB0", "#FFFFFF");
    walnut(out, (33.0, 31.6), -30.0, 0.8);
    candy(out, (23.0, 33.0), 28.0, 0.7, b, "#B5262E");
    stroked(out, "M-50 46 C-25 44.8 25 47.2 50 45.4", 0.5, a);
}

/// Šiba z mačicami.
fn willow(out: &mut String, a0: Point, c: Point, b0: Point, a: &str, b: &str, seed: usize) {
    stem(out, a0, c, b0, 0.75, a);
    for i in 0..11 {
        let t = 0.18 + 0.8 * f64::from(i) / 10.0;
        let (at, deg) = bend(a0, c, b0, t);
        let side = if (i as usize + seed) % 2 == 0 { 1.0 } else { -1.0 };
        let d = deg + side * 40.0;
        let size = 1.0 - 0.35 * t;
        let catkin = format!(
            r##"<path d="M0 -1 L1.4 0 L0 1 Z" fill="{a}"/><ellipse cx="3.4" cy="0" rx="2.6" ry="1.75" fill="{b}" stroke="#A8A296" stroke-width="0.3"/><ellipse cx="4" cy="-0.4" rx="1.2" ry="0.7" fill="#FFFFFF" opacity="0.8"/>"##
        );
        placed(out, at, d, size, &catkin);
    }
}

fn pussy_willow(out: &mut String, a: &str, b: &str) {
    for side in [-1.0, 1.0] {
        willow(out, (side * 42.0, 37.0), (side * 47.0, 6.0), (side * 36.0, -28.0), a, b, 0);
        willow(out, (side * 43.0, 37.0), (side * 36.0, 16.0), (side * 34.0, -2.0), a, b, 1);
        willow(out, (side * 45.0, 37.0), (side * 52.0, 20.0), (side * 48.0, -4.0), a, b, 1);
    }
    // travnik z drobnimi cvetovi
    shape(out, "M-55 31 C-36 26.5 -20 31.6 0 31 C22 30.4 36 26.5 55 30 L55 40 L-55 40 Z", "#BBD38A");
    for i in 0..15 {
        let x = -44.0 + 6.3 * i as f64;
        let y = 30.4 + 2.0 * jitter(i, 100) - if x.abs() > 32.0 { 1.6 } else { 0.0 };
        let (petal, heart_fill) = match i % 3 {
            0 => ("#FFFFFF", "#F2B518"),
            1 => ("#F7D44A", "#C9861A"),
            _ => ("#A98BD0", "#F7D44A"),
        };
        flower(out, (x, y), 1.25, petal, heart_fill);
    }
}

/// Pirh z ljudskim vzorcem: `kind` 0 = cikcak, 1 = pike in trakova, 2 = rožica.
fn egg(out: &mut String, at: Point, deg: f64, s: f64, fill: &str, mark: &str, kind: usize) {
    let mut art = format!(r#"<path d="M0 -10 C4.6 -10 7.6 -2.4 7.6 2 C7.6 7 4.2 9.6 0 9.6 C-4.2 9.6 -7.6 7 -7.6 2 C-7.6 -2.4 -4.6 -10 0 -10 Z" fill="{fill}"/>"#);
    let zigzag = |y: f64, half: f64| -> String {
        let n = 8;
        let points: Vec<String> = (0..=n).map(|i| format!("{:.2},{:.2}", -half + 2.0 * half * f64::from(i) / f64::from(n), y + if i % 2 == 0 { 0.9 } else { -0.9 })).collect();
        format!("M{}", points.join(" L"))
    };
    match kind {
        0 => {
            stroked(&mut art, &zigzag(-2.2, 6.0), 0.65, mark);
            stroked(&mut art, &zigzag(4.2, 6.6), 0.65, mark);
            stroked(&mut art, "M-6.6 -0.2 L6.6 -0.2 M-6.9 2 L6.9 2", 0.45, mark);
            for i in -2..=2 {
                dot(&mut art, (2.3 * f64::from(i), 1.0), 0.55, mark);
            }
            for i in -1..=1 {
                dot(&mut art, (2.2 * f64::from(i), -5.6), 0.55, mark);
            }
        }
        1 => {
            stroked(&mut art, "M-6 -3.6 Q0 -1.8 6 -3.6 M-7.4 3.6 Q0 6 7.4 3.6", 0.8, mark);
            for i in 0..5 {
                let x = -4.8 + 2.4 * f64::from(i);
                let y = 0.6 + if i % 2 == 0 { 0.0 } else { 0.5 };
                polygon(&mut art, &[(x, y - 1.6), (x + 1.0, y), (x, y + 1.6), (x - 1.0, y)], mark);
            }
            for x in [-2.6, 0.0, 2.6] {
                dot(&mut art, (x, -6.0), 0.55, mark);
                dot(&mut art, (x, 7.2), 0.55, mark);
            }
        }
        _ => {
            for k in 0..8 {
                blade(&mut art, (0.0, 0.8), 4.6, 45.0 * f64::from(k), mark);
            }
            dot(&mut art, (0.0, 0.8), 1.1, fill);
            stroked(&mut art, &zigzag(-5.8, 3.8), 0.55, mark);
            stroked(&mut art, &zigzag(7.0, 4.4), 0.55, mark);
        }
    }
    placed(out, at, deg, s, &art);
}

fn easter_eggs(out: &mut String, a: &str, b: &str) {
    let _ = write!(out, r#"<circle cx="0" cy="0" r="41" fill="none" stroke="{a}" stroke-width="0.6"/><circle cx="0" cy="0" r="39.6" fill="none" stroke="{a}" stroke-width="0.25" stroke-dasharray="0.2 1.4" stroke-linecap="round"/>"#);
    // trava pod pirhi
    for i in 0..56 {
        let x = -30.0 + 60.0 * f64::from(i) / 55.0;
        let floor = (40.0f64 * 40.0 - x * x).sqrt() - 0.4;
        let tip = (x + (jitter(i as usize, 101) - 0.5) * 4.0, floor - 4.0 - 4.5 * jitter(i as usize, 102));
        stem(out, (x, floor), (x, floor - 3.0), tip, 0.5, if i % 2 == 0 { "#6E9440" } else { "#8FB257" });
    }
    egg(out, (-17.0, 29.0), -20.0, 0.78, a, b, 0);
    egg(out, (17.0, 29.0), 20.0, 0.78, "#2F6B4F", b, 1);
    egg(out, (0.0, 30.4), 0.0, 0.9, "#D98E1F", "#5A1E10", 2);
    for (x, y) in [(-8.6, 36.0), (8.6, 36.0), (-26.0, 27.0), (26.0, 27.0)] {
        flower(out, (x, y), 1.5, "#FFFFFF", "#F2B518");
    }
    // vejici ob straneh
    for side in [-1.0, 1.0] {
        let (a0, c, b0) = ((side * 33.0, 20.0), (side * 42.0, -2.0), (side * 27.0, -26.0));
        stem(out, a0, c, b0, 0.5, "#7A5A34");
        for i in 1..9 {
            let (at, deg) = bend(a0, c, b0, f64::from(i) / 9.0);
            let turn = if i % 2 == 0 { 46.0 } else { -46.0 };
            blade(out, at, 4.8, deg + turn, if i % 3 == 0 { "#8FB257" } else { "#6E9440" });
        }
        let (end, deg) = bend(a0, c, b0, 1.0);
        blade(out, end, 4.0, deg, "#6E9440");
    }
}

fn bee_hearts(out: &mut String, a: &str, b: &str) {
    heart(out, (0.0, -27.0), 1.65, a);
    heart(out, (0.0, -27.5), 1.05, b);
    // čebelici in srčasta pot med njima
    for side in [-1.0, 1.0] {
        let _ = write!(
            out,
            r#"<path d="M{:.2},-27 C{:.2},-40 {:.2},-41 {:.2},-30" fill="none" stroke="{a}" stroke-width="0.45" stroke-dasharray="1.1 1.3" stroke-linecap="round"/>"#,
            side * 9.6,
            side * 13.0,
            side * 24.0,
            side * 24.0
        );
        out.push_str(&color_bee(side * 23.5, -25.0, 2.5, side > 0.0));
    }
    for (x, y, s, fill) in [
        (-33.0, -33.0, 0.62, a), (33.0, -33.0, 0.62, a), (-34.5, -17.0, 0.42, b), (34.5, -17.0, 0.42, b), (-13.0, -34.5, 0.4, b), (13.0, -34.5, 0.4, b),
        (-34.0, 8.0, 0.55, b), (34.0, 8.0, 0.55, b), (-35.0, -3.0, 0.36, a), (35.0, -3.0, 0.36, a), (-34.5, 22.0, 0.45, a), (34.5, 22.0, 0.45, a),
        (-31.0, 33.0, 0.75, b), (31.0, 33.0, 0.75, b), (-23.0, 36.0, 0.4, a), (23.0, 36.0, 0.4, a),
    ] {
        heart(out, (x, y), s, fill);
    }
}

fn tulip_head(out: &mut String, at: Point, deg: f64, s: f64, fill: &str) {
    let art = format!(
        r##"<path d="M0 2 C-4.4 1 -5 -4 -4.2 -7 L-1.8 -4.4 L0 -8 L1.8 -4.4 L4.2 -7 C5 -4 4.4 1 0 2 Z" fill="{fill}"/><path d="M0 -8 C2 -4.8 2 -0.6 0 2 C-2 -0.6 -2 -4.8 0 -8 Z" fill="#FFFFFF" opacity="0.28"/>"##
    );
    placed(out, at, deg, s, &art);
}

fn daisy(out: &mut String, at: Point, r: f64, petal: &str, heart_fill: &str) {
    for k in 0..11 {
        blade(out, at, r, 360.0 * f64::from(k) / 11.0, petal);
    }
    dot(out, at, r * 0.3, heart_fill);
}

fn bouquet(out: &mut String, a: &str, b: &str) {
    let green = "#6F8F5A";
    for side in [-1.0, 1.0] {
        let root = (side * 25.0, 34.0);
        for (ctrl, end) in [((side * 40.0, 20.0), (side * 38.0, -3.0)), ((side * 37.0, 30.0), (side * 34.0, 10.0)), ((side * 35.0, 33.0), (side * 39.0, 16.0)), ((side * 22.0, 30.0), (side * 25.0, 24.0))] {
            stem(out, root, ctrl, end, 0.5, green);
            for t in [0.35, 0.62] {
                let (at, deg) = bend(root, ctrl, end, t);
                blade(out, at, 5.4, deg - side * 38.0, green);
            }
        }
        tulip_head(out, (side * 38.0, -4.0), side * 6.0, 0.95, a);
        daisy(out, (side * 33.0, 9.0), 4.8, "#FFFFFF", "#F2B518");
        daisy(out, (side * 39.4, 15.4), 3.6, b, "#FFFFFF");
        tulip_head(out, (side * 25.4, 23.0), side * -8.0, 0.8, b);
        for (x, y) in [(36.0, 2.0), (30.0, 16.0), (40.0, 7.0), (31.0, 27.0)] {
            dot(out, (side * x, y), 0.8, a);
        }
    }
    heart(out, (0.0, -31.0), 0.75, a);
    for side in [-1.0, 1.0] {
        let (a0, c, b0) = ((side * 4.4, -30.6), (side * 11.0, -35.0), (side * 19.0, -30.0));
        stem(out, a0, c, b0, 0.35, green);
        for i in 1..5 {
            let (at, deg) = bend(a0, c, b0, f64::from(i) / 5.0);
            blade(out, at, 3.6, deg - side * 44.0, green);
            blade(out, at, 3.0, deg + side * 44.0, green);
        }
        dot(out, b0, 1.0, a);
    }
    // nizka vrsta cvetov spodaj
    for (i, x) in [-15.0, -7.5, 0.0, 7.5, 15.0].into_iter().enumerate() {
        let y = 30.6 - x * x / 90.0;
        for side in [-1.0, 1.0] {
            blade(out, (x, y), 4.6, if side > 0.0 { -18.0 } else { 198.0 }, green);
        }
        if i % 2 == 0 {
            daisy(out, (x, y - 0.6), 3.0, "#FFFFFF", "#F2B518");
        } else {
            tulip_head(out, (x, y), 0.0, 0.55, a);
        }
    }
}

fn balloon(out: &mut String, at: Point, r: f64, fill: &str, to: Point) {
    stem(out, (at.0, at.1 + r * 1.2), ((at.0 + to.0) / 2.0 + 3.0, (at.1 + to.1) / 2.0), to, 0.28, "#8A7A6A");
    let _ = write!(out, r#"<ellipse cx="{:.2}" cy="{:.2}" rx="{:.2}" ry="{:.2}" fill="{fill}"/>"#, at.0, at.1, r, r * 1.2);
    polygon(out, &[(at.0, at.1 + r * 1.12), (at.0 - r * 0.2, at.1 + r * 1.42), (at.0 + r * 0.2, at.1 + r * 1.42)], fill);
    stroked(out, &format!("M{:.2},{:.2} Q{:.2},{:.2} {:.2},{:.2}", at.0 - r * 0.62, at.1 - r * 0.1, at.0 - r * 0.58, at.1 - r * 0.72, at.0 - r * 0.1, at.1 - r * 0.86), r * 0.14, "#FFFFFF");
}

fn party(out: &mut String, a: &str, b: &str) {
    let colors = [a, b, "#2BA3A0", "#7B5BC4"];
    // vrvica z zastavicami
    let (a0, c, b0) = ((-50.0, -45.0), (0.0, -31.0), (50.0, -45.0));
    stem(out, a0, c, b0, 0.5, "#5A4A3A");
    for i in 0..11 {
        let t = 0.06 + 0.088 * f64::from(i);
        let ((x, y), _) = bend(a0, c, b0, t);
        let ((x1, y1), _) = bend(a0, c, b0, t + 0.064);
        polygon(out, &[(x, y), (x1, y1), ((x + x1) / 2.0, (y + y1) / 2.0 + 6.8)], colors[i as usize % 4]);
    }
    balloon(out, (-37.0, -18.0), 5.6, a, (-36.0, 14.0));
    balloon(out, (-40.0, -4.0), 4.4, "#2BA3A0", (-36.0, 14.0));
    balloon(out, (37.0, -18.0), 5.6, "#7B5BC4", (36.0, 14.0));
    balloon(out, (40.0, -4.0), 4.4, b, (36.0, 14.0));
    for i in 0..70 {
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let at = (side * (30.0 + 15.0 * jitter(i, 103)), -30.0 + 76.0 * jitter(i, 104));
        // ob balonih in ob podatkih ni konfetov
        if (at.1 > -26.0 && at.1 < 16.0) || (at.1 < 36.0 && at.1 >= 16.0 && at.0.abs() < 34.0) {
            continue;
        }
        let fill = colors[i % 4];
        if i % 3 == 0 {
            dot(out, at, 0.9, fill);
        } else {
            placed(out, at, 180.0 * jitter(i, 105), 1.0, &format!(r#"<rect x="-1.3" y="-0.45" width="2.6" height="0.9" rx="0.3" fill="{fill}"/>"#));
        }
    }
}

fn cloud(out: &mut String, at: Point, s: f64, fill: &str) {
    placed(out, at, 0.0, s, &format!(r#"<path d="M-12 4 C-17 4 -17 -3 -11 -3 C-11 -8 -4 -10 -1 -6 C2 -11 11 -9 10 -3 C16 -4 17 4 11 4 Z" fill="{fill}"/>"#));
}

fn nursery(out: &mut String, a: &str, b: &str) {
    // lunin srp z zvezdami na vrvicah
    shape(out, "M-3 -37.4 C-12 -34 -13 -22 -5 -18.6 C1 -16 8 -18 10.4 -23 C3 -21 -4 -23.4 -5 -29 C-5.6 -32.4 -5 -35 -3 -37.4 Z", b);
    for (x, len, r) in [(-24.0, 12.0, 2.6), (-15.0, 6.0, 1.8), (17.0, 9.0, 2.2), (26.0, 16.0, 2.6)] {
        line(out, (x, -42.0), (x, -42.0 + len), 0.25, a);
        star(out, (x, -42.0 + len + r), r, b);
    }
    for (x, y, r) in [(9.0, -34.0, 1.4), (-32.0, -18.0, 1.5), (33.0, -12.0, 1.2), (3.0, -28.0, 1.0), (-34.0, 6.0, 1.0), (34.0, 10.0, 1.4)] {
        glint(out, (x, y), r, a);
    }
    let _ = write!(out, r#"<path d="M11 -27 C15 -22 19 -25 17.5 -28 C16 -30.6 13 -27 17 -24.6 C19 -23.4 21 -24 22.4 -25" fill="none" stroke="{a}" stroke-width="0.35" stroke-dasharray="0.9 1.1" stroke-linecap="round"/>"#);
    out.push_str(&color_bee(26.0, -26.0, 1.5, false));
    cloud(out, (-30.0, 36.0), 1.05, "#FFFFFF");
    cloud(out, (31.0, 37.0), 0.95, "#FFFFFF");
    cloud(out, (-33.0, -28.0), 0.55, "#FFFFFF");
    cloud(out, (34.0, -23.0), 0.45, "#FFFFFF");
    for (x, y) in [(-33.0, 30.0), (33.0, 31.0)] {
        heart(out, (x, y), 0.55, a);
    }
}

/// Vejica evkaliptusa z okroglimi listi.
fn eucalyptus(out: &mut String, a0: Point, c: Point, b0: Point, s: f64, fill: &str) {
    stem(out, a0, c, b0, 0.35, fill);
    for i in 1..9 {
        let t = f64::from(i) / 9.0;
        let (at, deg) = bend(a0, c, b0, t);
        for side in [-1.0, 1.0] {
            let r = s * (1.0 - 0.45 * t) * if side > 0.0 { 1.0 } else { 0.86 };
            let mid = polar(at, r * 1.05, deg + side * 72.0);
            dot(out, mid, r, fill);
            line(out, at, mid, 0.18, "#F4EDE4");
        }
    }
    let (end, _) = bend(a0, c, b0, 1.0);
    dot(out, end, s * 0.5, fill);
}

fn rings(out: &mut String, a: &str, b: &str) {
    // svetel lok, na katerem stojijo podatki
    shape(out, "M-27.6 37 L-27.6 -8 C-27.6 -44 27.6 -44 27.6 -8 L27.6 37 Z", "#FBF6F0");
    stroked(out, "M-26.2 37 L-26.2 -8 C-26.2 -42 26.2 -42 26.2 -8 L26.2 37", 0.3, a);
    for (x, fill) in [(-2.7, a), (2.7, "#B98A5E")] {
        let _ = write!(out, r#"<circle cx="{x}" cy="-28.4" r="4.3" fill="none" stroke="{fill}" stroke-width="0.85"/>"#);
    }
    glint(out, (-2.7, -33.4), 1.8, a);
    for side in [-1.0, 1.0] {
        eucalyptus(out, (side * 30.0, 24.0), (side * 34.0, -12.0), (side * 19.0, -30.0), 2.5, b);
        eucalyptus(out, (side * 30.0, 30.0), (side * 27.0, 25.0), (side * 24.0, 12.0), 1.9, b);
        for (x, y) in [(28.6, -14.0), (27.0, 4.0), (24.6, -25.0)] {
            flower(out, (side * x, y), 1.3, "#FFFFFF", a);
        }
    }
}

fn laurel(out: &mut String, a: &str, b: &str) {
    for (r, w) in [(38.0, 0.9), (36.4, 0.25)] {
        let _ = write!(out, r#"<circle cx="0" cy="0" r="{r}" fill="none" stroke="{a}" stroke-width="{w}"/>"#);
    }
    for side in [-1.0, 1.0] {
        // kot od spodaj proti vrhu
        let at = |d: f64| (side * 32.4 * (d * PI / 180.0).sin(), 32.4 * (d * PI / 180.0).cos());
        for i in 0..17 {
            let d = 14.0 + 7.4 * f64::from(i);
            let (p, q) = (at(d), at(d + 7.4));
            let dir = (q.1 - p.1).atan2(q.0 - p.0) * 180.0 / PI;
            line(out, p, q, 0.45, a);
            for turn in [-32.0, 32.0] {
                blade(out, p, 5.6 - 0.12 * f64::from(i), dir + turn, if turn * side > 0.0 { a } else { b });
            }
        }
        let tip = at(14.0 + 7.4 * 17.0);
        dot(out, tip, 0.9, a);
        // trakova na dnu
        stroked(out, &format!("M0 32.4 C{:.1} 33 {:.1} 37 {:.1} 35.4", side * 4.0, side * 5.0, side * 10.0), 1.5, a);
    }
    dot(out, (0.0, 32.4), 2.0, a);
    star(out, (0.0, -31.0), 4.0, a);
    for side in [-1.0, 1.0] {
        star(out, (side * 8.0, -29.4), 2.2, a);
        star(out, (side * 14.0, -26.8), 1.4, a);
    }
}

fn gratitude(out: &mut String, a: &str, b: &str) {
    let _ = write!(out, r#"<rect x="-55" y="-34" width="39" height="68" fill="{a}"/>"#);
    line(out, (-14.4, -34.0), (-14.4, 34.0), 0.6, b);
    // šopek pod napisom
    let root = (-31.0, 27.0);
    for (ctrl, end, head) in [((-44.0, 20.0), (-43.0, 7.0), 2.3), ((-31.0, 16.0), (-32.0, 4.0), 2.8), ((-19.0, 20.0), (-21.0, 8.0), 2.3), ((-41.0, 27.0), (-44.0, 18.0), 1.6), ((-22.0, 27.0), (-20.0, 19.0), 1.6)] {
        stem(out, root, ctrl, end, 0.4, "#F4F1E6");
        let (mid, deg) = bend(root, ctrl, end, 0.55);
        blade(out, mid, 4.4, deg - 42.0, "#C9D6BC");
        blade(out, mid, 4.4, deg + 42.0, "#C9D6BC");
        daisy(out, end, head * 1.35, b, "#FFFFFF");
    }
    bow(out, (-31.0, 24.0), 4.4, b, "#B9791A");
}

fn gift_band(out: &mut String, a: &str, b: &str) {
    let _ = write!(out, r##"<rect x="-100" y="-35" width="64" height="70" fill="#F1E7D1"/>"##);
    for (x, y, fill) in [(-70.6, 19.6, "none"), (-64.0, 19.6, a), (-57.4, 19.6, "none"), (-67.3, 13.9, b), (-60.7, 13.9, "none")] {
        let points: Vec<Point> = (0..6).map(|k| polar((x, y), 3.45, 30.0 + 60.0 * f64::from(k))).collect();
        let _ = write!(out, r#"<path d="{}" fill="{fill}" stroke="{a}" stroke-width="0.45"/>"#, path(&points));
    }
    for (y, w) in [(-27.0, 0.7), (-25.4, 0.25), (25.4, 0.25), (27.0, 0.7)] {
        line(out, (-100.0, y), (100.0, y), w, a);
    }
    for x in [36.0] {
        line(out, (x, -19.0), (x, -5.0), 0.3, a);
        line(out, (x, 5.0), (x, 19.0), 0.3, a);
        for (dx, dy) in [(0.0, -1.7), (0.0, 1.7), (-2.9, 0.0), (2.9, 0.0)] {
            let points: Vec<Point> = (0..6).map(|k| polar((x + dx * 0.75, dy), 1.45, 60.0 * f64::from(k))).collect();
            polygon(out, &points, if dx == 0.0 { a } else { b });
        }
    }
}

/// Okrasek kot SVG. `a` je glavna, `b` druga barva.
pub(crate) fn draw(kind: OrnamentKind, f: &Frame, a: &str, b: &str) -> String {
    let edge = (f.inset)(0.0);
    let (mut l, mut t, mut r, mut bottom) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for (x, y) in &edge {
        (l, t, r, bottom) = (l.min(*x), t.min(*y), r.max(*x), bottom.max(*y));
    }
    if edge.is_empty() {
        (l, t, r, bottom) = (f.cx - f.w / 2.0, f.cy - f.h / 2.0, f.cx + f.w / 2.0, f.cy + f.h / 2.0);
    }
    let (w, h) = design_size(kind);
    let k = ((r - l) / w).min((bottom - t) / h).clamp(0.05, 20.0);
    let mut art = String::new();
    let out = &mut art;
    use OrnamentKind::*;
    match kind {
        ChristmasStar => christmas_star(out, a, b),
        HollyWreath => holly_wreath(out, a, b),
        SnowVillage => snow_village(out, a, b),
        RedRibbon => red_ribbon(out, a, b),
        HollySprigs => holly_sprigs(out, a, b),
        Fireworks => fireworks(out, a, b),
        NicholasBoot => nicholas_boot(out, a, b),
        PussyWillow => pussy_willow(out, a, b),
        EasterEggs => easter_eggs(out, a, b),
        BeeHearts => bee_hearts(out, a, b),
        Bouquet => bouquet(out, a, b),
        Party => party(out, a, b),
        Nursery => nursery(out, a, b),
        Rings => rings(out, a, b),
        Laurel => laurel(out, a, b),
        Gratitude => gratitude(out, a, b),
        GiftBand => gift_band(out, a, b),
        _ => return art,
    }
    format!(r#"<g transform="translate({:.2} {:.2}) scale({k:.4})">{art}</g>"#, (l + r) / 2.0, (t + bottom) / 2.0)
}
