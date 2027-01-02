//! Nalepka za kozarec: obris, mere, besedilo, pola in program.
mod common;

use common::Temp;
use medene_nalepke::app::editor::ops::{self, Frame, SAFE_MM};
use medene_nalepke::app::{filter_sheets, gallery_order, shape_text, ShapeFilter};
use medene_nalepke::clipart;
use medene_nalepke::config::TemplateEntry;
use medene_nalepke::fonts::CATEGORIES;
use medene_nalepke::import;
use medene_nalepke::model::Fields;
use medene_nalepke::output;
use medene_nalepke::pyrand::PyRandom;
use medene_nalepke::reference::{self, Reference};
use medene_nalepke::render::{render, text_fit, Geom, Jar, Options};
use medene_nalepke::sheet::{self, builtin_sheets, compose_svg, LabelShape, RenderedSlot, SheetDef};
use medene_nalepke::template::{all_builtin, builtin, preview_kind, blank, convert, Element, OrnamentKind, Place, RunDef, Shape, Stop, Template, TextEl, BUILTIN, JAR_SIZES};
use medene_nalepke::{rules, shop};
use std::collections::BTreeSet;

type Point = (f64, f64);

const NAMES: [&str; 3] = ["velika", "srednja", "mala"];

/// Izmerjena velikost z izbranim prelivom; brez izbokline, če `bump` ni.
fn size(i: usize, bump: bool, edge: f64) -> Shape {
    let mut shape = JAR_SIZES[i].1.clone();
    if let Shape::Jar { bump_r, bleed, .. } = &mut shape {
        *bleed = edge;
        if !bump {
            *bump_r = 0.0;
        }
    }
    shape
}

fn jar(shape: &Shape) -> Jar {
    Jar::of(shape).unwrap()
}

/// Točke obrisa od izhodišča elementov.
fn outline(g: &Jar, d: f64) -> Vec<Point> {
    g.points(d).into_iter().map(|(x, y)| (x - g.cx, y - g.cy)).collect()
}

fn edges(points: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    (0..points.len()).map(|i| (points[i], points[(i + 1) % points.len()]))
}

fn distance(points: &[Point], p: Point) -> f64 {
    edges(points)
        .map(|(a, b)| {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = dx * dx + dy * dy;
            let u = if len > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len).clamp(0.0, 1.0) } else { 0.0 };
            (p.0 - a.0 - u * dx).hypot(p.1 - a.1 - u * dy)
        })
        .fold(f64::INFINITY, f64::min)
}

fn inside(points: &[Point], p: Point) -> bool {
    edges(points).filter(|(a, b)| (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0)).count() % 2 == 1
}

fn text(content: &str, size: f64, y: f64) -> Element {
    let run = RunDef { text: content.into(), font: "nunito".into(), weight: 800, italic: false, size, tracking: 0.0, color: "#000000".into() };
    Element::Text(TextEl { place: Place::Line, y, runs: vec![run], ..Default::default() })
}

fn design(shape: Shape, elements: Vec<Element>) -> Template {
    let mut t = blank(shape, "Kozarec");
    t.elements = elements.into_iter().map(Into::into).collect();
    t
}

fn draw(t: &Template) -> medene_nalepke::render::Rendered {
    render(t, &Fields::reference().values(), &Options::default())
}

/// Vse vrste okraskov na eni nalepki.
fn decorated(shape: Shape) -> Template {
    let stop = |offset: f64, color: &str| Stop { offset, color: color.into() };
    let mut all = vec![
        Element::Background { color: "#FFE7A8".into(), stops: vec![stop(0.0, "#FFFFFF"), stop(1.0, "#F0B030")] },
        Element::Field { stops: vec![stop(0.0, "#FFC83A"), stop(1.0, "#F0A21E")], r_base: 0.0, r_tip: 0.0, teeth: 0, inset: 2.6, pitch: 1.7, tooth: 1.25 },
        Element::Dots { color: "#A04C16".into(), dot_r: 0.3, r: 0.0, count: 0, inset: 1.25, pitch: 1.7 },
        Element::InnerLine { color: "#A50F0F".into(), width: 0.3, opacity: 1.0, top: 4.0, bottom: 3.0, side: 5.0 },
        text("{vrsta}", 7.0, 2.0),
    ];
    all.extend(OrnamentKind::ALL.iter().map(|k| Element::Ornament { kind: k.0, color: k.2.into(), color2: k.3.into() }));
    design(shape, all)
}

// ---------- 1. izmerjene nalepke ----------

#[test]
fn outline_follows_the_measured_labels() {
    for (i, name) in NAMES.iter().enumerate() {
        let path = format!("{}/tests/fixtures/kozarec-obris-{name}.csv", env!("CARGO_MANIFEST_DIR"));
        let csv = std::fs::read_to_string(path).unwrap();
        let measured: Vec<Point> = csv.lines().skip(1).map(|l| l.split_once(',').unwrap()).map(|(x, y)| (x.parse().unwrap(), y.parse().unwrap())).collect();
        assert_eq!(measured.len(), 115);
        let ours = outline(&jar(&size(i, true, 0.0)), 0.0);
        let there = measured.iter().map(|p| distance(&ours, *p)).fold(0.0, f64::max);
        let back = ours.iter().map(|p| distance(&measured, *p)).fold(0.0, f64::max);
        println!("{name}: {there:.3} mm od izmerjenih točk, {back:.3} mm v drugo smer");
        assert!(there <= 0.5 && back <= 0.5, "{name}: {there} {back}");
    }
    let g = jar(&size(0, true, 0.0));
    let points = outline(&g, 0.0);
    assert!((g.bump_above() - 8.56).abs() <= 0.15, "{}", g.bump_above());
    // širina izbokline tam, kjer se dotakne zgornjega roba: konec tretjega odseka
    let junction = points[48 + 64].0;
    assert!((2.0 * junction - 25.09).abs() <= 0.4, "{junction}");
    assert!((points[48].0 + junction).abs() < 1e-9);
    // oster vogal pred zaokrožitvijo
    let mut sharp = size(0, false, 0.0);
    if let Shape::Jar { corner_r, .. } = &mut sharp {
        *corner_r = 0.0;
    }
    let corner = outline(&jar(&sharp), 0.0)[0];
    assert!((corner.0 + 43.0).abs() <= 0.25 && (corner.1 + 28.79).abs() < 1e-6, "{corner:?}");
}

// ---------- 2. nezaupljive mere ----------

#[test]
fn any_numbers_give_a_closed_symmetric_outline() {
    let mut rnd = PyRandom::new(11);
    let mut number = || {
        let u = rnd.random();
        match (rnd.random() * 9.0) as u32 {
            0 => f64::NAN,
            1 => f64::INFINITY,
            2 => f64::NEG_INFINITY,
            3 => -u * 100.0,
            4 => 0.0,
            5 => u * 1e300,
            6 => u * 1e-6,
            _ => u * 120.0,
        }
    };
    for case in 0..200 {
        let raw = Shape::Jar { width: number(), height: number(), top_sag: number(), bottom_sag: number(), corner_r: number(), bump_r: number(), bleed: number() };
        let shape = raw.sanitized();
        assert_eq!(shape, shape.sanitized(), "{case}: {raw:?}");
        for g in [jar(&raw), jar(&shape)] {
            assert!([g.cx, g.cy, g.page_w, g.page_h, g.size().0, g.size().1].iter().all(|v| v.is_finite() && *v > 0.0), "{raw:?}");
            for d in [0.0, 2.0, -2.0, 50.0, -1000.0, f64::NAN, f64::INFINITY, number()] {
                let path = g.grown(d);
                assert!(path.starts_with('M') && path.ends_with(" Z") && path.matches('M').count() == 1, "{raw:?} {d}: {path}");
                assert!(!path.contains("NaN") && !path.contains("inf"), "{raw:?} {d}: {path}");
                let points = outline(&g, d);
                assert!(points.len() > 100 && points.iter().all(|p| p.0.is_finite() && p.1.is_finite()), "{raw:?} {d}");
                let mirrored: Vec<Point> = points.iter().map(|p| (-p.0, p.1)).collect();
                let off = mirrored.iter().map(|p| distance(&points, *p)).fold(0.0, f64::max);
                assert!(off < 1e-3 * g.width.max(g.height).max(1.0), "{raw:?} {d}: {off}");
                // obris se ne križa: zaprta zanka z enim obhodom
                let turn: f64 = edges(&points).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum();
                assert!(turn > 0.0, "{raw:?} {d}: {turn}");
            }
            for y in [number(), 0.0, g.height / 2.0, -g.height / 2.0] {
                assert!((0.0..=g.width + 1e-9).contains(&g.width_at(y)), "{g:?} {y}: {}", g.width_at(y));
            }
        }
        let label = LabelShape::of(&raw);
        assert!(label.size().0 > 0.0 && !label.outline().contains("NaN"));
        assert!(!ops::outline(&raw, SAFE_MM).iter().any(|p| p.0.is_nan() || p.1.is_nan()));
    }
}

/// Preliv prekrije tudi loka: večji obris vedno vsebuje manjšega.
#[test]
fn a_larger_bleed_always_contains_the_cut() {
    for shape in [
        size(0, true, 0.0),
        size(2, false, 0.0),
        Shape::Jar { width: 10.0, height: 12.0, top_sag: 3.0, bottom_sag: 3.0, corner_r: 0.0, bump_r: 0.0, bleed: 0.0 },
        Shape::Jar { width: 20.0, height: 15.0, top_sag: 2.0, bottom_sag: 1.0, corner_r: 1.0, bump_r: 6.0, bleed: 0.0 },
    ] {
        let g = jar(&shape);
        for d in [0.5, 2.0, 8.0, 20.0, 50.0] {
            let (small, big) = (outline(&g, 0.0), outline(&g, d));
            for p in &small {
                assert!(inside(&big, *p) && distance(&big, *p) >= d - 0.1, "{shape:?} {d}: {p:?} {}", distance(&big, *p));
            }
            for p in &big {
                assert!((distance(&small, *p) - d).abs() <= 0.1, "{shape:?} {d}: {p:?} {}", distance(&small, *p));
            }
        }
    }
}

// ---------- 3. mere ----------

#[test]
fn size_includes_the_bump() {
    for i in 0..3 {
        let (plain, bump) = (size(i, false, 0.0), size(i, true, 0.0));
        let Shape::Jar { width, height, .. } = plain else { panic!() };
        assert_eq!(jar(&plain).size(), (width, height));
        assert_eq!(jar(&plain).bump_above(), 0.0);
        let g = jar(&bump);
        assert_eq!(g.size(), (width, height + g.bump_above()));
        assert_eq!(LabelShape::of(&bump).size(), g.size());
        // višina strani s prelivom in izhodišče elementov
        let r = draw(&blank(size(i, true, 2.0), "x"));
        assert!((r.w - width - 4.0).abs() < 1e-9 && (r.h - g.size().1 - 4.0).abs() < 1e-9);
        let page = ops::page_size(&size(i, true, 2.0));
        assert!((page.0 - r.w).abs() < 1e-9 && (page.1 - r.h).abs() < 1e-9);
        let origin = (width / 2.0 + 2.0, 2.0 + g.bump_above() + height / 2.0);
        let centre = Frame::new(&size(i, true, 2.0)).centre();
        assert!((centre.0 - origin.0).abs() < 1e-9 && (centre.1 - origin.1).abs() < 1e-9);
        // vrh izbokline je na vrhu okvirja
        let top = jar(&bump).points(0.0).iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        assert!(top.abs() < 1e-9, "{top}");
    }
    assert!((jar(&size(0, true, 0.0)).size().1 - 66.14).abs() <= 0.2);
}

// ---------- 4. vzporednici ----------

#[test]
fn parallel_outlines_keep_their_distance() {
    for bump in [false, true] {
        let g = jar(&size(0, bump, 0.0));
        let base = outline(&g, 0.0);
        let (big, small) = (outline(&g, 2.0), outline(&g, -2.0));
        assert!(base.iter().all(|p| inside(&big, *p)));
        assert!(small.iter().all(|p| inside(&base, *p)));
        assert_eq!((big.len(), small.len()), (base.len(), base.len()));
        // stik izbokline z robom je oster, zato tam notranja vzporednica ni natanko 2 mm stran
        let near_junction = |p: &Point| bump && p.1 < -20.0 && (p.0.abs() - 12.5).abs() < 4.0;
        for (ring, name) in [(&big, "zunaj"), (&small, "znotraj")] {
            for p in ring.iter().filter(|p| !near_junction(p)) {
                let d = distance(&base, *p);
                assert!((d - 2.0).abs() <= 0.1, "{name} {bump}: {p:?} {d}");
            }
        }
        // pot in točke sta isti obris
        let r = output::rasterize(&format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{0}mm" height="{1}mm" viewBox="0 0 {0} {1}"><path d="{2}"/></svg>"##, g.page_w, g.page_h, g.cut()), 10.0, false).unwrap();
        let mut wrong = 0;
        for y in (5..r.height()).step_by(10) {
            for x in (5..r.width()).step_by(10) {
                let p = ((f64::from(x) + 0.5) / 10.0 - g.cx, (f64::from(y) + 0.5) / 10.0 - g.cy);
                if distance(&base, p) > 0.15 && inside(&base, p) != (r.pixel(x, y).unwrap().alpha() > 128) {
                    wrong += 1;
                }
            }
        }
        assert_eq!(wrong, 0);
    }
}

// ---------- 5. datoteka ----------

#[test]
fn design_file_round_trips_and_short_file_loads() {
    let t = blank(size(0, true, 2.0), "Kozarec");
    let text = t.to_toml();
    assert!(text.contains("kind = \"jar\""));
    assert_eq!(Template::from_toml(&text).unwrap(), t);
    let short = "name = \"K\"\ndescription = \"\"\nelement = []\n[shape]\nkind = \"jar\"\nwidth = 80.0\nheight = 50.0\n";
    let shape = Template::from_toml(short).unwrap().shape;
    assert_eq!(shape, Shape::Jar { width: 80.0, height: 50.0, top_sag: 0.0, bottom_sag: 0.0, corner_r: 0.0, bump_r: 0.0, bleed: 0.0 });
    let label: LabelShape = toml::from_str("kind = \"jar\"\nwidth = 80.0\nheight = 50.0\n").unwrap();
    assert_eq!(label, LabelShape::of(&shape));
    assert_eq!(label.size(), (80.0, 50.0));
}

// ---------- 6. izris in pola ----------

#[test]
fn design_renders_to_svg_pdf_and_a_sheet_of_eight() {
    for (i, bump, per_page) in [(0, true, 8), (0, false, 8), (1, true, 8), (2, true, 10)] {
        let t = decorated(size(i, bump, 2.0));
        let r = draw(&t);
        assert!(r.problems.is_empty() && !r.body.contains("NaN"), "{:?}", r.problems);
        assert!(r.items.iter().all(Option::is_some));
        output::rasterize(&r.svg(true), 4.0, false).unwrap();
        assert!(output::pdf(&r.svg(false)).unwrap().starts_with(b"%PDF"));
        let auto = SheetDef::auto_for(&t.shape);
        assert_eq!(auto.capacity(), per_page, "{}", shape_text(&t.shape));
        let (w, h) = auto.label.size();
        for (x, y) in auto.slot_origins(&auto.nominal) {
            assert!(x >= 5.0 - 1e-9 && y >= 5.0 - 1e-9 && x + w <= 205.0 + 1e-9 && y + h <= 292.0 + 1e-9);
        }
        assert!(auto.accepts(&t));
        // kot `izrisi --pola`: na okrogli poli gre dizajn na navaden list
        let round = &builtin_sheets()[0];
        assert_eq!(sheet::capacity(&t, round), per_page);
        let svg = sheet::sheet_svg(&t, &r, round, &round.default_calibration(), 0, usize::MAX, false);
        assert_eq!(svg.matches("<use ").count(), per_page);
        // ob vsaki nalepki je črta za rezanje po obrisu
        assert_eq!(svg.matches(&format!("d=\"{}\" fill=\"none\" stroke=\"#777777\"", r.cut)).count(), per_page);
        let pdf = output::pdf(&svg).unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        let (pw, ph) = output::pdf_page_size_mm(&pdf).unwrap();
        assert!((pw - 210.0).abs() < 0.2 && (ph - 297.0).abs() < 0.2);
        assert!(shop::single(&r).unwrap().cut.starts_with(b"%PDF"));
        assert!(output::pdf(&sheet::test_page_svg(&auto, &auto.nominal)).is_ok());
    }
}

/// Nobena plast čez vso nalepko ne sega čez rez s prelivom.
#[test]
fn nothing_is_painted_outside_the_bleed() {
    for bump in [false, true] {
        let shape = size(0, bump, 2.0);
        let g = jar(&shape);
        let ring = g.points(2.0);
        let r = draw(&decorated(shape));
        let pm = output::rasterize(&r.svg(false), 6.0, false).unwrap();
        let (mut stray, mut bare) = (0, 0);
        for y in 0..pm.height() {
            for x in 0..pm.width() {
                let p = ((f64::from(x) + 0.5) / 6.0, (f64::from(y) + 0.5) / 6.0);
                let alpha = pm.pixel(x, y).unwrap().alpha();
                if distance(&ring, p) < 0.3 {
                    continue;
                }
                match inside(&ring, p) {
                    true if alpha < 250 => bare += 1,
                    false if alpha > 5 => stray += 1,
                    _ => {}
                }
            }
        }
        assert_eq!((stray, bare), (0, 0), "izboklina {bump}");
    }
}

/// Na poli je izrisana nalepka natanko na svojem mestu, tudi ko jo izboklina podaljša samo navzgor.
#[test]
fn page_places_the_label_on_its_cut() {
    let t = design(size(0, true, 2.0), vec![Element::Background { color: "#000000".into(), stops: Vec::new() }]);
    let r = draw(&t);
    let one = SheetDef { cols: 1, rows: 1, ..SheetDef::auto_for(&t.shape) };
    let svg = compose_svg(&[Some(RenderedSlot { key: 0, rendered: &r })], &one, &one.nominal, false);
    let pm = output::rasterize(&svg, 6.0, true).unwrap();
    let (x0, y0) = one.slot_origins(&one.nominal)[0];
    let ring: Vec<Point> = one.label.jar().unwrap().points(2.0).into_iter().map(|(x, y)| (x + x0, y + y0)).collect();
    for y in (0..pm.height()).step_by(3) {
        for x in (0..pm.width()).step_by(3) {
            let p = ((f64::from(x) + 0.5) / 6.0, (f64::from(y) + 0.5) / 6.0);
            if distance(&ring, p) > 0.3 {
                assert_eq!(inside(&ring, p), pm.pixel(x, y).unwrap().red() < 128, "{p:?}");
            }
        }
    }
}

#[test]
fn bump_and_plain_labels_of_equal_height_do_not_fit_each_other() {
    let bump = size(0, true, 0.0);
    let (w, h) = LabelShape::of(&bump).size();
    let plain = Shape::Jar { width: w, height: h, top_sag: 1.22, bottom_sag: 1.93, corner_r: 2.0, bump_r: 0.0, bleed: 0.0 };
    assert!(SheetDef::auto_for(&bump).fits(&bump) && SheetDef::auto_for(&plain).fits(&plain));
    assert!(!SheetDef::auto_for(&bump).fits(&plain) && !SheetDef::auto_for(&plain).fits(&bump));
}

// ---------- 7. besedilo ----------

#[test]
fn long_name_stays_between_the_slanted_sides() {
    let long = "Kostanjev med z zelo dolgim imenom s hribov";
    let shape = size(0, true, 2.0);
    let g = jar(&shape);
    for y in [-24.0, 0.0, 20.0] {
        let t = design(shape.clone(), vec![text(long, 9.0, y)]);
        let r = draw(&t);
        let Some(Geom::Box { cx, w, .. }) = r.items[0] else { panic!() };
        let room = g.width_at(y) - 4.0;
        assert!(w <= room + 1e-6 && w > room - 1.0, "{y}: {w} {room}");
        assert!((cx - g.cx).abs() < 1.0);
        let fit = text_fit(&t, 0, &Fields::reference().values()).unwrap();
        assert!(fit.condense < 1.0 && (fit.width - room).abs() < 1e-6 && (fit.ink - w).abs() < 0.05, "{fit:?} {w}");
    }
    // širino, ki jo določi dizajn, program upošteva
    let mut own = text(long, 9.0, 0.0);
    let Element::Text(te) = &mut own else { panic!() };
    te.max_width = 40.0;
    let Some(Geom::Box { w, .. }) = draw(&design(shape.clone(), vec![own])).items[0] else { panic!() };
    assert!(w <= 40.0 + 1e-6);
    // v izboklini je prostor širok le toliko kot ona
    let r = draw(&design(shape, vec![text(long, 3.0, -31.0)]));
    let Some(Geom::Box { w, .. }) = r.items[0] else { panic!() };
    assert!(w < 24.0, "{w}");
    // kratko ime ostane, kot je
    let r = draw(&design(size(0, false, 2.0), vec![text("Med", 9.0, 0.0)]));
    assert!(r.warnings.is_empty());
}

#[test]
fn width_follows_the_sides() {
    let g = jar(&size(0, false, 0.0));
    let ring = outline(&g, 0.0);
    for y in [-26.0, -20.0, 0.0, 15.0, 24.0, 26.0, 27.0, 28.0] {
        let half = g.width_at(y) / 2.0;
        assert!(distance(&ring, (half, y)) < 0.02, "{y}: {half}");
    }
    assert!(g.width_at(-20.0) < g.width_at(20.0));
    assert_eq!((g.width_at(29.0), g.width_at(-29.0), g.width_at(f64::NAN)), (0.0, 0.0, 0.0));
}

// ---------- urejevalnik in druga mesta z izhodiščem ----------

#[test]
fn editor_measures_from_the_box_without_the_bump() {
    let shape = size(0, true, 2.0);
    let g = jar(&shape);
    let frame = Frame::new(&shape);
    assert_eq!(frame.to_page(0.0, 0.0), (g.cx, g.cy));
    let back = frame.from_page(g.cx + 3.0, g.cy - 4.0);
    assert!((back.0 - 3.0).abs() < 1e-9 && (back.1 + 4.0).abs() < 1e-9);
    // vodila in poravnava: sredina varnega okvirja je izhodišče
    for inset in [0.0, SAFE_MM] {
        let c = ops::label_rect(&shape, inset).centre();
        assert!((c.0 - g.cx).abs() < 1e-9 && (c.1 - g.cy).abs() < 1e-9);
    }
    // izris in urejevalnik postavita element na isto točko
    let r = draw(&design(shape.clone(), vec![Element::RectShape { x: 5.0, y: 6.0, w: 4.0, h: 4.0, corner_r: 0.0, rotation: 0.0, fill: Some("#000000".into()), stroke: None, stroke_width: 0.0 }]));
    let Some(Geom::Box { cx, cy, .. }) = r.items[0] else { panic!() };
    let at = frame.to_page(5.0, 6.0);
    assert!((cx - at.0).abs() < 1e-9 && (cy - at.1).abs() < 1e-9);
    // obrisi za barvni pas imajo enako točk
    let count = |d: f64| ops::outline(&shape, d).len();
    assert!(count(0.0) > 0 && count(0.0) == count(-2.0) && count(0.0) == count(SAFE_MM));
    assert!(ops::outline(&shape, 40.0).is_empty());
    // element v izboklini je na nalepki, ob njej nad robom pa zunaj nje
    let spot = |x: f64| Geom::Box { cx: g.cx + x, cy: g.cy - 32.0, w: 2.0, h: 2.0, rot_deg: 0.0 };
    assert!(!ops::outside(&shape, &spot(0.0)) && ops::outside(&shape, &spot(25.0)));
}

#[test]
fn changing_the_width_keeps_the_proportions() {
    let mut shape = size(0, true, 2.0);
    assert_eq!(ops::shape_params(&mut shape).len(), 3);
    ops::resize_jar(&mut shape, 91.93 / 2.0);
    let Shape::Jar { width, height, top_sag, bottom_sag, corner_r, bump_r, bleed } = shape else { panic!() };
    assert_eq!((width, height, bleed), (45.965, 57.58, 2.0));
    for (v, was) in [(top_sag, 1.22), (bottom_sag, 1.93), (corner_r, 2.0), (bump_r, 13.01)] {
        assert!((v - was / 2.0).abs() < 1e-4, "{v} {was}");
    }
    let mut round = Shape::Ellipse { width: 60.0, height: 40.0, bleed: 0.0 };
    ops::resize_jar(&mut round, 10.0);
    assert_eq!(round, Shape::Ellipse { width: 60.0, height: 40.0, bleed: 0.0 });
}

#[test]
fn alignment_picture_sits_on_the_origin() {
    let temp = Temp::new();
    let png = std::fs::read_dir(format!("{}/assets/ikone", env!("CARGO_MANIFEST_DIR"))).unwrap().flatten().map(|e| e.path()).find(|p| p.ends_with("icon-16.png")).unwrap();
    temp.write("slike/znak.png", &std::fs::read(png).unwrap());
    let shape = size(0, true, 2.0);
    let g = jar(&shape);
    let r = draw(&blank(shape, "x"));
    let svg = reference::svg(&[Reference { file: "znak.png".into(), w: 20.0, ..Default::default() }], r.centred_size(), Some(&temp.0.join("slike")));
    assert!(svg.contains(&format!("x=\"{:.3}\" y=\"{:.3}\"", g.cx - 10.0, g.cy - 10.0)), "{}", &svg[..svg.len().min(200)]);
}

#[test]
fn conversion_import_and_rules_use_the_box_without_the_bump() {
    let rect = Shape::Rect { width: 91.93, height: 57.58, corner_r: 0.0, bleed: 2.0 };
    let t = design(rect.clone(), vec![text("Med", 5.0, 7.0)]);
    let (new, dropped) = convert(&t, &size(0, true, 2.0));
    assert!(dropped.is_empty());
    let Element::Text(te) = &new.elements[0].el else { panic!() };
    assert_eq!((te.y, te.runs[0].size), (7.0, 5.0));
    assert_eq!(rules::label_area_cm2(&size(0, true, 2.0)), rules::label_area_cm2(&rect));

    let temp = Temp::new();
    let art = import::parse(br##"<svg xmlns="http://www.w3.org/2000/svg" width="30mm" height="30mm" viewBox="0 0 30 30"><rect width="30" height="30" fill="#C00"/></svg>"##).unwrap();
    let made = import::design(&temp.store(), &art, "Risba", size(0, true, 2.0), false).unwrap().template;
    let Element::Image { x, y, h, .. } = &made.elements[0].el else { panic!() };
    assert_eq!((*x, *y), (0.0, 0.0));
    assert!((h - 57.58).abs() < 1e-3, "{h}");
}

// ---------- seznami ----------

#[test]
fn gallery_and_sheet_list_know_the_jar() {
    assert_eq!(shape_text(&size(0, true, 2.0)), "Kozarec 92 x 66 mm");
    assert_eq!(shape_text(&size(1, false, 2.0)), "Kozarec 79 x 49 mm");
    let entry = |id: &str, shape: Shape| TemplateEntry { id: id.into(), name: format!("Dizajn {id}"), builtin: false, template: blank(shape, id) };
    let all = [entry("a", size(0, true, 2.0)), entry("b", Shape::Ellipse { width: 60.0, height: 40.0, bleed: 0.0 })];
    let found = |query: &str, filter: ShapeFilter| -> Vec<&str> { gallery_order(&all, &[], query, filter, false).into_iter().map(|d| d.id.as_str()).collect() };
    assert_eq!(found("", ShapeFilter::Jar), ["a"]);
    assert_eq!(found("", ShapeFilter::Ellipse), ["b"]);
    for query in ["kozarec", "slovenski med", "ČZS", "jar", "dizajn a kozarec"] {
        assert_eq!(found(query, ShapeFilter::All), ["a"], "{query}");
    }
    assert!(ShapeFilter::ALL.contains(&ShapeFilter::Jar) && ShapeFilter::Jar.label() == "Kozarci");
    let sheets = [SheetDef::auto_for(&all[0].template.shape), SheetDef::auto_for(&all[1].template.shape)];
    assert_eq!(filter_sheets(&sheets, "kozarec slovenski med"), [0]);
    assert_eq!(filter_sheets(&sheets, "jar 91,9"), [0]);
}

#[test]
fn own_sheet_with_jar_labels_is_saved_and_read() {
    let temp = Temp::new();
    let store = temp.store();
    let sheet = SheetDef { id: "moja".into(), name: "Moja".into(), die_cut: true, ..SheetDef::auto_for(&size(0, true, 0.0)) };
    store.save_sheet(&sheet).unwrap();
    let read = store.sheets().into_iter().find(|s| s.id == "moja").unwrap();
    assert_eq!(read, sheet);
    assert!(read.accepts(&blank(size(0, true, 2.0), "x")));
}

// ---------- vgrajeni dizajni ----------

/// Vgrajeni dizajni za kozarec.
fn built_in_jars() -> Vec<(&'static str, Template)> {
    BUILTIN.iter().map(|b| (b.0, builtin(b.0).unwrap())).filter(|(_, t)| matches!(t.shape, Shape::Jar { .. })).collect()
}

#[test]
fn twenty_four_designs_in_three_sizes_with_and_without_the_bump() {
    let jars = built_in_jars();
    assert_eq!(jars.len(), 24);
    let (mut sizes, mut bumps, mut kinds) = ([0; 3], 0, BTreeSet::new());
    for (id, t) in &jars {
        let Shape::Jar { width, bump_r, bleed, .. } = t.shape else { unreachable!() };
        let i = (0..3).find(|&i| matches!(JAR_SIZES[i].1, Shape::Jar { width: w, .. } if w == width)).unwrap_or_else(|| panic!("{id}: {width}"));
        assert_eq!(t.shape, size(i, bump_r > 0.0, bleed), "{id}: natanko izmerjene mere");
        assert_eq!(bleed, 2.0, "{id}");
        assert!(id.ends_with(&format!("-kozarec-{}", width.round())), "{id}");
        sizes[i] += 1;
        bumps += usize::from(bump_r > 0.0);
        kinds.insert(preview_kind(id).unwrap());
        assert!(!t.has_english(), "{id}");
        assert!(SheetDef::auto_for(&t.shape).accepts(t), "{id}: ni ga mogoče natisniti na navaden list");
    }
    assert_eq!((sizes, bumps), ([16, 4, 4], 12));
    let wanted = ["Akacijev med", "Cvetlični med", "Lipov med", "Kostanjev med", "Smrekov med", "Gozdni med", "Hojev med", "Ajdov med"];
    assert_eq!(kinds, BTreeSet::from(wanted));
}

/// Kot drugi novejši dizajni: z dolgim imenom in dolgo vrstico polnilca brez opozoril, vsi obvezni
/// podatki v berljivih pisavah, slika iz knjižnice.
#[test]
fn built_in_jar_designs_keep_the_rules_and_carry_all_the_data() {
    let plain: Vec<&str> = CATEGORIES.iter().take(3).flat_map(|c| c.1.iter().copied()).collect();
    let mut wrong = Vec::new();
    for (id, t) in built_in_jars() {
        let all = t.all_text();
        for key in ["{kolicina}", "{rok}", "{lot}", "{drzava}", "{naslov}", "{navodilo"] {
            assert!(all.contains(key), "{id}: {key}");
        }
        assert!(all.to_lowercase().contains("{vrsta}") && all.contains("{ime}"), "{id}");
        assert!(t.elements.iter().any(|l| matches!(&l.el, Element::Image { file, .. } if clipart::named(file).is_some())), "{id}");
        for l in &t.elements {
            let Element::Text(te) = &l.el else { continue };
            if te.id != "naslov" {
                assert!(te.runs.iter().all(|r| plain.contains(&r.font.as_str())), "{id}: {}", te.id);
            }
        }
        for kind in ["Gozdni med", "Cvetlični med", "Med lipa kostanj", "Pozno cvetlični med"] {
            let mut f = Fields::reference();
            f.kind = kind.into();
            f.packer_label = "Pridelal in polnil".into();
            f.packer_name = "Čebelarstvo Janez Novak".into();
            f.packer_address = "Spodnje Brezovo na Dolenjskem 125a, 1000 Ljubljana".into();
            f.lot = "L/12/2026".into();
            let r = render(&t, &f.values_for(&t), &Options::default());
            let found = rules::check(&t, &f, &r);
            if !(found.is_empty() && r.problems.is_empty() && r.warnings.is_empty()) {
                wrong.push(format!("{id} {kind}: {found:?} {:?} {:?}", r.problems, r.warnings));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Liki in slike ne gledajo čez preliv: vsak dizajn, narisan brez ozadja, zunaj njega ne pusti sledi.
#[test]
fn built_in_jar_designs_paint_nothing_outside_the_bleed() {
    for (id, t) in built_in_jars() {
        let g = jar(&t.shape);
        let ring = g.points(2.0);
        let pm = output::rasterize(&draw(&t).svg(false), 4.0, false).unwrap();
        let mut stray = 0;
        for y in 0..pm.height() {
            for x in 0..pm.width() {
                let p = ((f64::from(x) + 0.5) / 4.0, (f64::from(y) + 0.5) / 4.0);
                if pm.pixel(x, y).unwrap().alpha() > 5 && distance(&ring, p) >= 0.3 && !inside(&ring, p) {
                    stray += 1;
                }
            }
        }
        assert_eq!(stray, 0, "{id}");
    }
}

/// Filter »Kozarci« v galeriji pokaže natanko te vgrajene dizajne.
#[test]
fn the_gallery_filter_shows_exactly_the_built_in_jar_designs() {
    let shown: Vec<&str> = all_builtin()
        .map(|b| (b.0, builtin(b.0).unwrap()))
        .filter(|(id, t)| ShapeFilter::Jar.matches_design(&TemplateEntry { id: (*id).into(), name: t.name.clone(), template: t.clone(), builtin: true }))
        .map(|b| b.0)
        .collect();
    assert_eq!(shown, built_in_jars().iter().map(|j| j.0).collect::<Vec<_>>());
    assert_eq!(shown.len(), 24);
}
