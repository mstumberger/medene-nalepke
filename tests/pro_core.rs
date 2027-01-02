//! Jedro "pro" različice: prelivi, liki, črtne kode, odstavki, loki in okrasi na vseh oblikah,
//! slike, čiščenje SVG in pretvorba formata nalepke.
use medene_nalepke::app::editor::{add_layer, ops, outline_decorations, Decor, NewLayer};
use medene_nalepke::barcode;
use medene_nalepke::model::Fields;
use medene_nalepke::output;
use medene_nalepke::render::{clean_svg, render, text_fit, Amph, Geom, Options, Rendered};
use medene_nalepke::template::*;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use tiny_skia::{Color, Pixmap};

struct Temp(PathBuf);

impl Temp {
    fn new() -> Temp {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("medene-pro-core-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&p).unwrap();
        Temp(p)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const PPM: f64 = 10.0;

fn rect_shape() -> Shape {
    Shape::Rect { width: 60.0, height: 40.0, corner_r: 3.0, bleed: 0.0 }
}

fn round() -> Shape {
    Shape::Round { diameter: 60.0, bleed: 3.0, inner_r: 0.0, open_deg: 0.0, low_r: 0.0 }
}

fn amphora() -> Shape {
    Shape::Amphora { width: 78.0, margin: 1.0 }
}

fn design(shape: Shape, elements: Vec<Element>) -> Template {
    Template { name: "Preizkus".into(), description: String::new(), shape, overprint: None, elements: elements.into_iter().map(Layer::from).collect(), references: Vec::new() }
}

fn draw(t: &Template) -> Rendered {
    render(t, &Fields::reference().values(), &Options::default())
}

fn pixels(r: &Rendered) -> Pixmap {
    output::rasterize(&r.svg(false), PPM, true).unwrap()
}

/// Barva točke (mm na strani).
fn at(p: &Pixmap, x: f64, y: f64) -> (u8, u8, u8) {
    let c = p.pixel((x * PPM) as u32, (y * PPM) as u32).unwrap();
    (c.red(), c.green(), c.blue())
}

fn dark(c: (u8, u8, u8)) -> bool {
    (c.0 as u32 + c.1 as u32 + c.2 as u32) < 300
}

fn run(text: &str, size: f64) -> RunDef {
    RunDef { text: text.into(), font: "barlow".into(), weight: 700, italic: false, size, tracking: 0.0, color: "#000000".into() }
}

fn text(te: TextEl) -> Element {
    Element::Text(te)
}

fn rect(w: f64, h: f64, fill: &str) -> Element {
    Element::RectShape { x: 0.0, y: 0.0, w, h, corner_r: 0.0, rotation: 0.0, fill: Some(fill.into()), stroke: None, stroke_width: 0.0 }
}

fn stops(a: &str, b: &str) -> Vec<Stop> {
    vec![Stop { offset: 0.0, color: a.into() }, Stop { offset: 1.0, color: b.into() }]
}

fn gradient(kind: GradientKind, angle: f64) -> Option<Gradient> {
    Some(Gradient { kind, angle, stops: stops("#FF0000", "#0000FF") })
}

/// Število narisanih poti (brez tistih v `defs`).
fn path_count(r: &Rendered) -> usize {
    r.body.split("</defs>").nth(1).unwrap().matches("<path").count()
}

fn geom_box(r: &Rendered, i: usize) -> (f64, f64, f64, f64) {
    match r.items[i] {
        Some(Geom::Box { cx, cy, w, h, .. }) => (cx, cy, w, h),
        ref g => panic!("ni okvir: {g:?}"),
    }
}

// ---------- prelivi in obrobe ----------

#[test]
fn linear_gradient_fills_a_shape_along_its_angle() {
    let mut t = design(rect_shape(), vec![rect(40.0, 20.0, "#00FF00")]);
    t.elements[0].style.gradient = gradient(GradientKind::Linear, 0.0);
    let r = draw(&t);
    assert!(r.body.contains("<linearGradient") && r.body.contains("url(#grd)"), "{}", r.body);
    let p = pixels(&r);
    let (left, right) = (at(&p, 11.0, 20.0), at(&p, 49.0, 20.0));
    assert!(left.0 > 200 && left.2 < 60 && right.2 > 200 && right.0 < 60, "{left:?} {right:?}");

    t.elements[0].style.gradient = gradient(GradientKind::Linear, 90.0);
    let p = pixels(&draw(&t));
    let (top, bottom) = (at(&p, 30.0, 11.0), at(&p, 30.0, 29.0));
    assert!(top.0 > 200 && bottom.2 > 200, "{top:?} {bottom:?}");
}

#[test]
fn radial_gradient_on_background_and_stop_limits() {
    let mut t = design(rect_shape(), vec![Element::Background { color: "#FFFFFF".into(), stops: Vec::new() }]);
    t.elements[0].style.gradient = gradient(GradientKind::Radial, 0.0);
    let p = pixels(&draw(&t));
    let (centre, edge) = (at(&p, 30.0, 20.0), at(&p, 1.0, 20.0));
    assert!(centre.0 > 220 && edge.2 > 200, "{centre:?} {edge:?}");

    // ena sama barva ni preliv, pet se jih skrajša na štiri, tuja barva postane črna
    let mut st = Style { gradient: Some(Gradient { stops: vec![stops("#111111", "#222222")[0].clone()], ..Default::default() }), ..Default::default() };
    assert_eq!(st.sanitized().gradient, None);
    st.gradient = Some(Gradient { stops: (0..5).map(|_| Stop { offset: 9.0, color: "url(#x)".into() }).collect(), ..Default::default() });
    let g = st.sanitized().gradient.unwrap();
    assert_eq!(g.stops.len(), MAX_GRADIENT_STOPS);
    assert!(g.stops.iter().all(|s| s.offset == 1.0 && s.color == "#000000"));
}

#[test]
fn shape_strokes_can_be_dashed() {
    let mut t = design(rect_shape(), vec![Element::EllipseShape { x: 0.0, y: 0.0, rx: 20.0, ry: 10.0, rotation: 0.0, fill: None, stroke: Some("#000000".into()), stroke_width: 0.5 }]);
    assert!(!draw(&t).body.contains("stroke-dasharray"));
    t.elements[0].style.dash = Some([2.0, 1.0]);
    assert!(draw(&t).body.contains(r#"stroke-dasharray="2 1""#));
}

// ---------- liki ----------

#[test]
fn every_preset_fills_its_box() {
    use medene_nalepke::app::editor::NewLayer as New;
    for (name, preset) in medene_nalepke::app::editor::SHAPES {
        let mut t = design(rect_shape(), Vec::new());
        add_layer(&mut t, &New::Path(*preset));
        let Element::Path { points, w, h, closed, .. } = &t.elements[0].el else { panic!("{name}") };
        assert!(*closed && points.len() >= 3 && *w > 1.0 && *h > 1.0, "{name}");
        assert!(points.iter().all(|p| p.x.abs() <= 0.5 + 1e-4 && p.y.abs() <= 0.5 + 1e-4), "{name}: {points:?}");
        let r = draw(&t);
        let (cx, cy, bw, bh) = geom_box(&r, 0);
        assert!(dark(at(&pixels(&r), cx, cy)) || at(&pixels(&r), cx, cy) != (255, 255, 255), "{name}: sredina ni pobarvana");
        assert_eq!((cx, cy), (30.0, 20.0));
        assert!(bw > 1.0 && bh > 1.0);
    }
    let mut t = design(rect_shape(), Vec::new());
    add_layer(&mut t, &NewLayer::Path(medene_nalepke::app::editor::Preset::Star { points: 7, inner: 0.5 }));
    assert!(matches!(&t.elements[0].el, Element::Path { points, .. } if points.len() == 14));
    add_layer(&mut t, &NewLayer::Path(medene_nalepke::app::editor::Preset::Heart));
    assert!(draw(&t).body.contains(" C"), "srce ima Bezierjeve loke");
}

#[test]
fn an_open_path_is_not_closed_and_points_are_normalised() {
    let nodes = [Node::new(2.0, 4.0), Node::new(12.0, 4.0), Node::new(12.0, 8.0)];
    let ((cx, cy), w, h, points) = normalize_nodes(&nodes, false).unwrap();
    assert_eq!((cx, cy, w, h), (7.0, 6.0, 10.0, 4.0));
    assert_eq!((points[0].x, points[0].y), (-0.5, -0.5));
    let t = design(rect_shape(), vec![Element::Path { x: 0.0, y: 0.0, w, h, rotation: 0.0, closed: false, fill: None, stroke: Some("#000000".into()), stroke_width: 0.5, points }]);
    let r = draw(&t);
    assert!(r.body.contains("M25.000,18.000 L35.000,18.000 L35.000,22.000\""), "{}", r.body);
    assert!(normalize_nodes(&nodes[..1], false).is_none());
}

// ---------- črtne kode ----------

fn bits(m: &[bool]) -> String {
    m.iter().map(|&b| if b { '1' } else { '0' }).collect()
}

#[test]
fn ean_check_digit_and_bar_pattern() {
    assert_eq!(barcode::check_digit(&[4, 0, 0, 6, 3, 8, 1, 3, 3, 3, 9, 3]), 1);
    let code = barcode::ean("590123412345", 13).unwrap();
    assert_eq!(code.digits, [5, 9, 0, 1, 2, 3, 4, 1, 2, 3, 4, 5, 7]);
    let expected = concat!(
        "101", "0001011", "0100111", "0110011", "0010011", "0111101", "0011101", "01010",
        "1100110", "1101100", "1000010", "1011100", "1001110", "1000100", "101"
    );
    assert_eq!(bits(&code.modules), expected);
    assert_eq!(barcode::ean("5901234123457", 13).unwrap(), code);
    assert!(barcode::ean("5901234123450", 13).unwrap_err().contains("kontrolna"));
    assert!(barcode::ean("59012", 13).is_err());
    assert!(barcode::ean("59012341234A", 13).is_err());

    let short = barcode::ean("9638507", 8).unwrap();
    assert_eq!(short.digits, [9, 6, 3, 8, 5, 0, 7, 4]);
    let expected = concat!("101", "0001011", "0101111", "0111101", "0110111", "01010", "1001110", "1110010", "1000100", "1011100", "101");
    assert_eq!(bits(&short.modules), expected);
}

#[test]
fn qr_matrix_has_the_expected_size() {
    let (n, dark) = barcode::qr("HELLO WORLD").unwrap();
    assert_eq!((n, dark.len()), (21, 441));
    assert_eq!(barcode::qr(&"a".repeat(100)).unwrap().0, 41);
    // iskalni vzorec v levem zgornjem kotu
    assert!(dark[..7].iter().all(|&d| d) && !dark[7]);
    assert!(barcode::qr("").is_err());
    assert!(barcode::qr(&"a".repeat(5000)).is_err());
}

fn code_element(symbology: Symbology, data: &str) -> Element {
    Element::Barcode {
        x: 0.0,
        y: 0.0,
        w: 33.9,
        h: 22.0,
        rotation: 0.0,
        symbology,
        data: data.into(),
        color: "#000000".into(),
        background: Some("#FFFFFF".into()),
        hide_digits: false,
    }
}

#[test]
fn barcode_draws_quiet_zone_bars_and_digits() {
    let t = design(rect_shape(), vec![code_element(Symbology::Ean13, "590123412345")]);
    let r = draw(&t);
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    let p = pixels(&r);
    // 33,9 mm / 113 modulov = 0,3 mm; 11 modulov mirnega roba, nato črta
    let left = 30.0 - 33.9 / 2.0;
    assert!(!dark(at(&p, left + 1.0, 12.0)));
    assert!(dark(at(&p, left + 11.5 * 0.3, 12.0)));
    assert!(!dark(at(&p, left + 12.5 * 0.3, 12.0)));
    // 13 števk kot obrisi in ena pot s črtami
    assert_eq!(path_count(&r), 14);
}

#[test]
fn barcode_content_uses_bindings_and_reports_bad_data() {
    let t = design(rect_shape(), vec![code_element(Symbology::Qr, "{lot}")]);
    let mut f = Fields::reference();
    let a = render(&t, &f.values(), &Options::default()).body;
    f.lot = "L/99/2030".into();
    assert_ne!(a, render(&t, &f.values(), &Options::default()).body);

    let bad = design(rect_shape(), vec![code_element(Symbology::Ean8, "{lot}")]);
    let r = draw(&bad);
    assert_eq!(r.problems.len(), 1);
    assert_eq!(path_count(&r), 0);
    assert!(r.items[0].is_some(), "plast ostane izbirljiva");
}

// ---------- odstavki ----------

fn paragraph(content: &str) -> TextEl {
    TextEl { runs: vec![run(content, 4.0)], ..Default::default() }
}

#[test]
fn line_breaks_make_several_lines_with_alignment() {
    let one = draw(&design(rect_shape(), vec![text(paragraph("Med"))]));
    let two = draw(&design(rect_shape(), vec![text(paragraph("Med\nGozdni med"))]));
    assert_eq!((path_count(&one), path_count(&two)), (1, 2));
    let (_, cy1, w1, h1) = geom_box(&one, 0);
    let (_, cy2, w2, h2) = geom_box(&two, 0);
    assert!((h2 - h1 - 4.8).abs() < 1e-9, "razmik 1,2: {h1} {h2}");
    assert!((cy2 - cy1 - 2.4).abs() < 1e-9 && w2 > w1);

    let spaced = draw(&design(rect_shape(), vec![text(TextEl { line_spacing: 2.0, ..paragraph("Med\nMed") })]));
    assert!((geom_box(&spaced, 0).3 - h1 - 8.0).abs() < 1e-9);

    for (align, edge) in [(Align::Left, 0.0), (Align::Right, -1.0), (Align::Center, -0.5)] {
        let t = design(rect_shape(), vec![text(TextEl { align, ..paragraph("Med\nGozdni med") })]);
        // na robu je črnilo in okvir se mu tesno prilega
        let ink = text_fit(&t, 0, &Fields::reference().values()).unwrap().ink;
        let (cx, _, w, _) = geom_box(&draw(&t), 0);
        assert!((ink - w).abs() < 1e-9, "{ink} {w}");
        assert!((cx - ink / 2.0 - (30.0 + edge * ink)).abs() < 1e-9, "{align:?}");
    }
}

#[test]
fn box_width_wraps_words() {
    let long = "Med kristalizira, utekočinimo ga pri nizki temperaturi.";
    let free = draw(&design(rect_shape(), vec![text(paragraph(long))]));
    let wrapped = draw(&design(rect_shape(), vec![text(TextEl { wrap_width: 30.0, ..paragraph(long) })]));
    assert!(path_count(&wrapped) >= 3);
    assert!(geom_box(&wrapped, 0).2 <= 30.0 + 1e-9 && geom_box(&free, 0).2 > 30.0);
    assert!(wrapped.warnings.is_empty(), "prelom ne pomanjša: {:?}", wrapped.warnings);
    // predolga beseda se pomanjša
    let word = draw(&design(rect_shape(), vec![text(TextEl { wrap_width: 10.0, ..paragraph("Nepredstavljivodolgabeseda") })]));
    assert!(geom_box(&word, 0).2 <= 10.0 + 1e-9);
    assert_eq!(word.warnings.len(), 1);
    // dovolj široka meja ne spremeni izrisa
    let wide = draw(&design(rect_shape(), vec![text(TextEl { wrap_width: 500.0, ..paragraph("Gozdni med") })]));
    assert_eq!(wide.body, draw(&design(rect_shape(), vec![text(paragraph("Gozdni med"))])).body);
}

#[test]
fn uppercase_and_small_caps() {
    let plain = draw(&design(rect_shape(), vec![text(paragraph("MED"))])).body;
    let upper = draw(&design(rect_shape(), vec![text(TextEl { caps: vec![Caps::Upper], ..paragraph("med") })])).body;
    assert_eq!(plain, upper);
    let small = draw(&design(rect_shape(), vec![text(TextEl { caps: vec![Caps::Small], ..paragraph("Med") })]));
    let full = draw(&design(rect_shape(), vec![text(paragraph("MED"))]));
    assert!(geom_box(&small, 0).2 < geom_box(&full, 0).2);
    assert_eq!(path_count(&small), 2);
}

// ---------- loki in čebelici na vseh oblikah ----------

#[test]
fn circle_text_works_on_amphora_around_a_free_centre() {
    let g = Amph::new(78.0, 1.0);
    let te = |place| TextEl { place, r: 8.0, cx: 10.0, cy: g.depth() / 2.0, max_deg: 200.0, runs: vec![run("Cvetlični med", 3.0)], ..Default::default() };
    let t = design(amphora(), vec![text(te(Place::ArcTop)), text(te(Place::ArcBottom))]);
    let r = draw(&t);
    let radius = g.r_out - g.depth() / 2.0;
    let centre = g.pt(radius, 10.0 / radius);
    for (i, below) in [(0, false), (1, true)] {
        let Some(Geom::Arc { cx, cy, r: arc_r, bottom, .. }) = r.items[i] else { panic!("{:?}", r.items[i]) };
        assert!((cx - centre.0).abs() < 1e-6 && (cy - centre.1).abs() < 1e-6, "{cx} {cy} {centre:?}");
        assert_eq!((arc_r, bottom), (8.0, below));
    }
    // dve vrstici sta na dveh krogih
    let two = draw(&design(amphora(), vec![text(TextEl { runs: vec![run("Med\nMed", 3.0)], ..te(Place::ArcTop) })]));
    assert_eq!(path_count(&two), 2);
    assert!(matches!(two.items[0], Some(Geom::Arc { r, .. }) if (r - 4.4).abs() < 1e-9));
}

#[test]
fn menu_entries_for_the_lifted_limits() {
    let has = |s: &Shape, d: Decor| outline_decorations(s).iter().any(|x| x.0 == d);
    for d in [Decor::Dots, Decor::Field, Decor::InnerLine] {
        assert!(has(&rect_shape(), d) && !has(&round(), d));
    }
    assert!(has(&amphora(), Decor::Bees));
    let mut t = design(amphora(), Vec::new());
    let i = add_layer(&mut t, &NewLayer::TextBottom);
    let Element::Text(te) = &t.elements[i].el else { panic!() };
    assert_eq!(te.place, Place::ArcBottom);
    assert!(matches!(draw(&t).items[i], Some(Geom::Arc { bottom: true, .. })));
    ops::set_place(&mut t, i, Place::Arc);
    assert!(matches!(&t.elements[i].el, Element::Text(te) if te.place == Place::Arc && te.d > 0.0));
    ops::set_place(&mut t, i, Place::ArcTop);
    assert!(matches!(&t.elements[i].el, Element::Text(te) if te.place == Place::ArcTop && te.r > 0.0 && te.cy > 0.0));
}

#[test]
fn a_circle_text_on_amphora_can_be_moved() {
    let mut t = design(amphora(), Vec::new());
    let i = add_layer(&mut t, &NewLayer::TextTop);
    let before = draw(&t);
    ops::move_layer(&mut t, i, 3.0, 2.0);
    let after = draw(&t);
    let (Some(Geom::Arc { a0, r: r0, cx, cy, .. }), Some(Geom::Arc { a0: a1, r: r1, .. })) = (&before.items[i], &after.items[i]) else { panic!() };
    assert!(a0 != a1 || r0 != r1, "{a0} {r0} {cx} {cy}");
}

#[test]
fn bee_pair_works_on_amphora() {
    let title = TextEl { id: "naslov".into(), place: Place::Arc, d: 12.0, runs: vec![run("Med", 4.0)], ..Default::default() };
    let mut t = design(amphora(), vec![text(title)]);
    let i = add_layer(&mut t, &NewLayer::Decor(Decor::Bees));
    let r = draw(&t);
    let (cx, cy, w, _) = geom_box(&r, i);
    assert!((cx - Amph::new(78.0, 1.0).cx).abs() < 1e-6 && cy > 0.0 && w > 10.0);
    assert!(r.body.contains("#FFC400"));
}

// ---------- okrasi na pravokotni in ovalni nalepki ----------

#[test]
fn dots_line_and_field_follow_the_outline_of_rect_and_ellipse() {
    for shape in [rect_shape(), Shape::Ellipse { width: 60.0, height: 40.0, bleed: 0.0 }] {
        for decor in [Decor::Dots, Decor::InnerLine, Decor::Field] {
            let mut t = design(shape.clone(), Vec::new());
            add_layer(&mut t, &NewLayer::Decor(decor));
            let r = draw(&t);
            assert_eq!(r.items[0], Some(Geom::Whole), "{decor:?}");
            assert!(r.body.contains("<circle") || r.body.contains("<path"), "{decor:?}");
        }
        let line = Element::InnerLine { color: "#000000".into(), width: 1.0, opacity: 1.0, top: 4.0, bottom: 4.0, side: 6.0 };
        let p = pixels(&draw(&design(shape.clone(), vec![line])));
        assert!(dark(at(&p, 30.0, 4.0)) && dark(at(&p, 30.0, 36.0)) && dark(at(&p, 6.0, 20.0)) && dark(at(&p, 54.0, 20.0)), "{shape:?}");
        assert!(!dark(at(&p, 30.0, 20.0)));
        let dots = Element::Dots { color: "#000000".into(), dot_r: 0.6, r: 0.0, count: 0, inset: 2.0, pitch: 2.0 };
        let r = draw(&design(shape.clone(), vec![dots]));
        assert!(r.body.matches("<circle").count() > 50);
        let field = Element::Field { stops: stops("#000000", "#000000"), r_base: 0.0, r_tip: 0.0, teeth: 0, inset: 4.0, pitch: 2.0, tooth: 1.5 };
        let p = pixels(&draw(&design(shape, vec![field])));
        assert!(dark(at(&p, 30.0, 20.0)) && !dark(at(&p, 30.0, 1.0)));
    }
}

// ---------- slike ----------

/// PNG 40 x 20: leva polovica rdeča, desna modra.
fn two_colour_png(dir: &std::path::Path) -> String {
    let mut p = Pixmap::new(40, 20).unwrap();
    p.fill(Color::from_rgba8(0, 0, 255, 255));
    let red = tiny_skia::PremultipliedColorU8::from_rgba(255, 0, 0, 255).unwrap();
    for (i, px) in p.pixels_mut().iter_mut().enumerate() {
        if i % 40 < 20 {
            *px = red;
        }
    }
    let path = dir.join("dve.png");
    p.save_png(&path).unwrap();
    path.to_string_lossy().into_owned()
}

#[test]
fn image_crop_flip_stretch_and_opacity() {
    let tmp = Temp::new();
    let file = two_colour_png(&tmp.0);
    let mut t = design(rect_shape(), vec![Element::Image { file, x: 0.0, y: 0.0, w: 20.0, h: 10.0, rotation: 0.0 }]);
    let colours = |t: &Template| {
        let p = pixels(&draw(t));
        (at(&p, 22.0, 20.0), at(&p, 38.0, 20.0))
    };
    let (red, blue) = ((255, 0, 0), (0, 0, 255));
    assert_eq!(colours(&t), (red, blue));
    t.elements[0].style.flip_h = true;
    assert_eq!(colours(&t), (blue, red));
    t.elements[0].style.flip_h = false;
    // ostane desna (modra) polovica, ki je kvadratna in zato na sredini okvirja
    t.elements[0].style.crop = Some([0.5, 0.0, 0.0, 0.0]);
    let p = pixels(&draw(&t));
    assert_eq!((at(&p, 30.0, 20.0), at(&p, 22.0, 20.0)), (blue, (255, 255, 255)));
    t.elements[0].style.stretch = true;
    assert_eq!(colours(&t), (blue, blue));
    t.elements[0].opacity = 0.5;
    assert!(colours(&t).0 .0 > 100, "polprosojna slika je svetlejša");
}

#[test]
fn svg_images_are_sanitised() {
    let tmp = Temp::new();
    let secret = two_colour_png(&tmp.0);
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="20" height="10" onload="alert(1)">
<script>alert(2)</script>
<image xlink:href="{secret}" width="5" height="5"/>
<image xlink:href="https://example.invalid/sledenje.png" width="5" height="5"/>
<rect width="20" height="10" fill="#00FF00" onclick="alert(3)"/></svg>"##
    );
    let (clean, w, h) = clean_svg(svg.as_bytes()).unwrap();
    let clean = String::from_utf8(clean).unwrap();
    assert_eq!((w, h), (20.0, 10.0));
    assert!(clean.contains("viewBox") && clean.contains("#00ff00"), "{clean}");
    for bad in ["script", "onload", "onclick", "alert", "http://example", "https:", "dve.png", "<image"] {
        assert!(!clean.contains(bad), "{bad}: {clean}");
    }
    assert!(clean_svg(&[0x1F, 0x8B, 8, 0]).is_none(), "stisnjen SVG zavrnemo");
    let big = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1\" height=\"1\"><!--{}--></svg>", "a".repeat(6 * 1024 * 1024));
    assert!(clean_svg(big.as_bytes()).is_none());
    assert!(clean_svg(b"<html></html>").is_none());

    let path = tmp.0.join("znak.svg");
    fs::write(&path, svg).unwrap();
    let t = design(rect_shape(), vec![Element::Image { file: path.to_string_lossy().into_owned(), x: 0.0, y: 0.0, w: 20.0, h: 10.0, rotation: 0.0 }]);
    let r = draw(&t);
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert_eq!(at(&pixels(&r), 30.0, 20.0), (0, 255, 0));
}

// ---------- TOML ----------

#[test]
fn new_elements_survive_toml_and_old_files_load() {
    let mut t = design(rect_shape(), vec![rect(10.0, 5.0, "#112233"), code_element(Symbology::Qr, "{lot}")]);
    t.elements[0].style = Style { gradient: gradient(GradientKind::Radial, 0.0), dash: Some([1.0, 2.0]), ..Default::default() };
    add_layer(&mut t, &NewLayer::Path(medene_nalepke::app::editor::Preset::Drop));
    add_layer(&mut t, &NewLayer::Text);
    let Element::Text(te) = &mut t.elements[3].el else { panic!() };
    te.wrap_width = 20.0;
    te.line_spacing = 1.5;
    te.caps = vec![Caps::Small];
    te.runs[0].text = "prva\ndruga".into();
    assert_eq!(Template::from_toml(&t.to_toml()).unwrap(), t);

    let old = r##"
name = "Stara"
[shape]
kind = "rect"
width = 50.0
height = 30.0
[[element]]
type = "rect_shape"
w = 10.0
h = 5.0
"##;
    let t = Template::from_toml(old).unwrap();
    assert!(t.elements[0].style.is_default());
    assert!(!t.to_toml().contains("style"));
}

// ---------- format nalepke ----------

#[test]
fn convert_to_another_shape_and_back() {
    for (id, _) in BUILTIN {
        let t = builtin(id).unwrap();
        for to in [round(), rect_shape(), Shape::Ellipse { width: 80.0, height: 55.0, bleed: 2.0 }, amphora()] {
            let (new, dropped) = convert(&t, &to);
            assert_eq!(new.elements.len() + dropped.len(), t.elements.len(), "{id}");
            assert!(new.elements.iter().all(|l| supported(&l.el, &new.shape)));
            let r = draw(&new);
            assert!(r.problems.is_empty(), "{id} -> {to:?}: {:?}", r.problems);
            assert!(!r.body.contains("NaN") && !r.body.contains("inf"), "{id} -> {to:?}");
            let texts = |t: &Template| t.elements.iter().filter(|l| matches!(l.el, Element::Text(_))).count();
            assert_eq!(texts(&new), texts(&t));
            for (i, l) in new.elements.iter().enumerate() {
                if matches!(l.el, Element::Text(_)) {
                    assert!(r.items[i].is_some(), "{id} -> {to:?}: besedilo {i} ni narisano");
                }
            }
        }
    }
}

#[test]
fn convert_scales_and_recentres() {
    let t = design(
        Shape::Rect { width: 60.0, height: 40.0, corner_r: 0.0, bleed: 0.0 },
        vec![Element::RectShape { x: 10.0, y: -5.0, w: 8.0, h: 4.0, corner_r: 1.0, rotation: 0.0, fill: None, stroke: None, stroke_width: 0.4 }, text(paragraph("Med"))],
    );
    let (big, dropped) = convert(&t, &Shape::Rect { width: 120.0, height: 60.0, corner_r: 0.0, bleed: 0.0 });
    assert!(dropped.is_empty());
    // lega po oseh (2 in 1,5), velikost po manjšem faktorju
    assert!(matches!(big.elements[0].el, Element::RectShape { x, y, w, h, .. } if (x, y, w, h) == (20.0, -7.5, 12.0, 6.0)));
    let Element::Text(te) = &big.elements[1].el else { panic!() };
    assert_eq!(te.runs[0].size, 6.0);

    // na amfori je y globina od zgornjega roba
    let (amf, _) = convert(&t, &amphora());
    let depth = Amph::new(78.0, 1.0).depth();
    let Element::RectShape { y, .. } = amf.elements[0].el else { panic!() };
    assert!((y - (depth / 2.0 - 5.0 * depth / 40.0)).abs() < 0.001, "{y}");
    assert!(matches!(&amf.elements[1].el, Element::Text(te) if te.place == Place::Arc));
}

#[test]
fn longer_honey_names_keep_their_height_by_narrowing_letters() {
    use medene_nalepke::{model::Fields, render, template};
    let t = template::builtin("klasicna-okrogla-60").unwrap();
    let heights = |kind: &str| {
        let mut f = Fields::reference();
        f.kind = kind.into();
        let r = render::render(&t, &f.values(), &render::Options::default());
        let i = t.elements.iter().position(|l| matches!(&l.el, template::Element::Text(te) if te.runs.iter().any(|r| r.text.contains("{VRSTA}")))).unwrap();
        match r.items[i] {
            // višina črk, ne okvirja: ta je pri »č« višji
            Some(render::Geom::Box { w, .. }) => (w, r.prints.iter().find(|p| p.source.contains("{VRSTA}")).unwrap().x_height),
            ref g => panic!("ni okvirja: {g:?}"),
        }
    };
    let (w0, h0) = heights("Gozdni med");
    for kind in ["Cvetlični med", "Kostanjev med", "Med lipa kostanj"] {
        let (_, h) = heights(kind);
        assert!((h - h0).abs() < 0.01, "{kind}: višina {h} namesto {h0}");
    }
    // zelo dolgo ime se sme malo pomanjšati, a ostane blizu polne višine
    let (w, h) = heights("Pozno cvetlični med");
    assert!(h > h0 * 0.8 && h <= h0 + 1e-9, "višina {h} od {h0}");
    assert!(w > w0, "dolgo ime je širše od kratkega: {w} / {w0}");
}
