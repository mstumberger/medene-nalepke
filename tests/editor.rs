//! Urejevalnik brez okna: izbiranje, premik, velikost, zasuk, dodajanje, vrstni red, poravnava,
//! lepljenje na črte, zgodovina, pretvorba lege besedila, barve, vezave in meje lastnosti.
use medene_nalepke::app::editor::history::{History, MAX_STEPS, MERGE_TIME};
use medene_nalepke::app::editor::ops::{self, Edge, Guide, Handle, Rect, ZMove};
use medene_nalepke::app::editor::{add_layer, decorations, Decor, NewLayer, FIELDS};
use medene_nalepke::model::Fields;
use medene_nalepke::render::{image_aspect, render, text_fit, Geom, Options, Rendered};
use medene_nalepke::template::{blank, builtin, Align, Element, HoneyMode, Layer, Place, RunDef, Shape, Template, TextEl};
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn round() -> Shape {
    Shape::Round { diameter: 60.0, bleed: 3.0, inner_r: 0.0, open_deg: 0.0, low_r: 0.0 }
}
fn rect() -> Shape {
    Shape::Rect { width: 80.0, height: 40.0, corner_r: 3.0, bleed: 2.0 }
}
fn ellipse() -> Shape {
    Shape::Ellipse { width: 70.0, height: 50.0, bleed: 2.0 }
}
fn amphora() -> Shape {
    Shape::Amphora { width: 78.0, margin: 1.0 }
}
fn shapes() -> [Shape; 4] {
    [round(), rect(), ellipse(), amphora()]
}

fn doc(shape: Shape, els: Vec<Element>) -> Template {
    Template { name: "Preizkus".into(), description: String::new(), shape, overprint: None, elements: els.into_iter().map(Layer::from).collect(), references: Vec::new() }
}

fn run(text: &str, size: f64) -> RunDef {
    RunDef { text: text.into(), font: "barlow".into(), weight: 700, italic: false, size, tracking: 0.0, color: "#112233".into() }
}
fn line(x: f64, y: f64) -> Element {
    Element::Text(TextEl { x, y, runs: vec![run("Napis", 4.0)], ..Default::default() })
}
fn circle(place: Place, r: f64, center_deg: f64) -> Element {
    Element::Text(TextEl { place, r, center_deg, max_deg: 200.0, runs: vec![run("Besedilo v krogu", 3.0)], ..Default::default() })
}
fn square(x: f64, y: f64, w: f64, h: f64, fill: bool) -> Element {
    Element::RectShape { x, y, w, h, corner_r: 0.0, rotation: 0.0, fill: fill.then(|| "#FF0000".into()), stroke: Some("#000000".into()), stroke_width: 0.4 }
}
fn oval(x: f64, y: f64, rx: f64, ry: f64) -> Element {
    Element::EllipseShape { x, y, rx, ry, rotation: 0.0, fill: Some("#00FF00".into()), stroke: None, stroke_width: 0.0 }
}
fn picture(x: f64, y: f64, w: f64, h: f64) -> Element {
    Element::Image { file: "a.png".into(), x, y, w, h, rotation: 0.0 }
}
fn stroke_line(x1: f64, y1: f64, x2: f64, y2: f64) -> Element {
    Element::LineShape { x1, y1, x2, y2, stroke: "#000000".into(), stroke_width: 0.4, dash: None }
}

fn show(t: &Template) -> Rendered {
    let o = Options { assets_dir: Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/slike")), ..Default::default() };
    render(t, &Fields::reference().values(), &o)
}
fn text(t: &Template, i: usize) -> &TextEl {
    match &t.elements[i].el {
        Element::Text(te) => te,
        other => panic!("ni besedilo: {other:?}"),
    }
}
#[track_caller]
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 2e-3, "{a} != {b}");
}
/// (x, y, w, h, zasuk) lika ali slike
fn frame(t: &Template, i: usize) -> [f64; 5] {
    match &t.elements[i].el {
        Element::Image { x, y, w, h, rotation, .. } | Element::RectShape { x, y, w, h, rotation, .. } => [*x, *y, *w, *h, *rotation],
        Element::EllipseShape { x, y, rx, ry, rotation, .. } => [*x, *y, *rx * 2.0, *ry * 2.0, *rotation],
        other => panic!("ni lik: {other:?}"),
    }
}
#[track_caller]
fn near_all(a: [f64; 5], b: [f64; 5]) {
    a.iter().zip(b).for_each(|(a, b)| near(*a, b));
}

// ---------- izbiranje ----------

#[test]
fn hit_test_takes_topmost_visible_unlocked_and_never_a_whole_decoration() {
    let bg = Element::Background { color: "#FFFFFF".into(), stops: vec![] };
    let honey = Element::Honeycomb { mode: HoneyMode::Radial, cell: 2.0, color: "#C98A20".into(), stroke_width: 0.2, fill: None, clip: None };
    let mut t = doc(round(), vec![bg, square(0.0, 0.0, 20.0, 20.0, true), square(5.0, 0.0, 20.0, 20.0, true), honey]);
    let hit = |t: &Template, x: f64, y: f64| ops::hit_test(&show(t).items, &t.elements, 33.0 + x, 33.0 + y);
    assert_eq!(hit(&t, 5.0, 0.0), Some(2));
    assert_eq!(hit(&t, -8.0, 0.0), Some(1));
    assert_eq!(hit(&t, 0.0, 20.0), None, "ozadje in satovje se s klikom ne izbereta");
    t.elements[2].locked = true;
    assert_eq!(hit(&t, 5.0, 0.0), Some(1));
    t.elements[2].locked = false;
    t.elements[2].visible = false;
    assert_eq!(hit(&t, 5.0, 0.0), Some(1));
    assert_eq!(hit(&t, f64::NAN, 0.0), None);
}

#[test]
fn hit_test_on_circular_text_is_the_band_of_letters() {
    for (place, side) in [(Place::ArcTop, -1.0), (Place::ArcBottom, 1.0)] {
        let t = doc(round(), vec![circle(place, 20.0, 0.0)]);
        let items = show(&t).items;
        let at = |x: f64, y: f64| ops::hit_test(&items, &t.elements, 33.0 + x, 33.0 + y);
        // sredina črk: zunaj osnovnice zgoraj, znotraj spodaj
        let r = if place == Place::ArcTop { 21.0 } else { 19.0 };
        assert_eq!(at(0.0, side * r), Some(0), "{place:?}");
        assert_eq!(at(0.0, 0.0), None, "luknja kolobarja");
        assert_eq!(at(0.0, side * 15.0), None);
        assert_eq!(at(0.0, side * 25.0), None);
        assert_eq!(at(0.0, -side * r), None, "nasprotna stran kroga je prazna");
        assert_eq!(at(r, 0.0), None);
    }
    // čez kot 180° (dno) se odsek ne prelomi
    let t = doc(round(), vec![circle(Place::ArcTop, 20.0, 180.0)]);
    assert_eq!(ops::hit_test(&show(&t).items, &t.elements, 33.0, 33.0 + 21.0), Some(0));
}

#[test]
fn unfilled_shape_lets_clicks_through_to_what_is_below() {
    let t = doc(round(), vec![line(0.0, 0.0), square(0.0, 0.0, 40.0, 30.0, false)]);
    let items = show(&t).items;
    let at = |x: f64, y: f64| ops::hit_test(&items, &t.elements, 33.0 + x, 33.0 + y);
    assert_eq!(at(0.0, -1.0), Some(0));
    assert_eq!(at(20.0, 5.0), Some(1), "rob");
    assert_eq!(at(10.0, 12.0), Some(1), "v notranjosti ni ničesar drugega");
}

#[test]
fn rotated_box_and_thin_line_are_hit_where_they_are_drawn() {
    let mut t = doc(round(), vec![square(0.0, 0.0, 20.0, 2.0, true), stroke_line(-10.0, 15.0, 10.0, 15.0)]);
    ops::rotate_layer(&mut t, 0, None, 90.0, false);
    let items = show(&t).items;
    let at = |x: f64, y: f64| ops::hit_test(&items, &t.elements, 33.0 + x, 33.0 + y);
    assert_eq!(at(0.0, 9.0), Some(0));
    assert_eq!(at(9.0, 0.0), None);
    assert_eq!(at(3.0, 15.4), Some(1), "tanko črto je mogoče prijeti");
    let r = Rect { x0: 45.0, y0: 50.0, x1: 20.0, y1: 46.0 };
    assert_eq!(ops::inside_rect(&items, &t.elements, r), vec![1]);
}

// ---------- premik, velikost, zasuk ----------

#[test]
fn move_changes_exactly_the_position_of_each_kind() {
    let bg = Element::Background { color: "#FFFFFF".into(), stops: vec![] };
    let bee = Element::BeeOutline { color: "#000000".into(), scale: 1.0, x: 1.0, y: 2.0, d: 0.0 };
    let mut t = doc(round(), vec![line(1.0, 2.0), picture(1.0, 2.0, 5.0, 6.0), square(1.0, 2.0, 5.0, 6.0, true), oval(1.0, 2.0, 5.0, 6.0), stroke_line(0.0, 0.0, 10.0, 5.0), bee, bg]);
    let bg_before = t.elements[6].clone();
    for i in 0..7 {
        ops::move_layer(&mut t, i, 3.0, -1.5);
    }
    assert_eq!((text(&t, 0).x, text(&t, 0).y), (4.0, 0.5));
    for (i, w, h) in [(1, 5.0, 6.0), (2, 5.0, 6.0), (3, 10.0, 12.0)] {
        assert_eq!(frame(&t, i), [4.0, 0.5, w, h, 0.0]);
    }
    assert!(matches!(t.elements[4].el, Element::LineShape { x1, y1, x2, y2, .. } if (x1, y1, x2, y2) == (3.0, -1.5, 13.0, 3.5)));
    assert!(matches!(t.elements[5].el, Element::BeeOutline { x, y, .. } if (x, y) == (4.0, 0.5)));
    assert_eq!(t.elements[6], bg_before, "ozadje se ne premakne");
}

#[test]
fn moving_a_line_moves_its_width_limit_too() {
    let mut t = builtin("klasicna-okrogla-60").unwrap();
    let i = t.elements.iter().position(|l| matches!(&l.el, Element::Text(te) if te.id == "naslov")).unwrap();
    let (y, fit_y) = (text(&t, i).y, text(&t, i).fit_y);
    assert!(text(&t, i).fit_r > 0.0);
    ops::move_layer(&mut t, i, 0.0, 1.0);
    near(text(&t, i).y, y + 1.0);
    near(text(&t, i).fit_y, fit_y + 1.0);
}

#[test]
fn circular_text_is_dragged_by_angle_and_radius() {
    // središče kroga na strani je (33, 33)
    let mut t = doc(round(), vec![circle(Place::ArcTop, 20.0, 0.0)]);
    ops::drag_layer(&mut t, 0, (33.0, 13.0), (53.0, 33.0));
    near(text(&t, 0).center_deg, 90.0);
    near(text(&t, 0).r, 20.0);
    ops::drag_layer(&mut t, 0, (53.0, 33.0), (58.0, 33.0));
    near(text(&t, 0).center_deg, 90.0);
    near(text(&t, 0).r, 25.0);
    // spodaj: v desno = nasprotno od urinega kazalca
    let mut t = doc(round(), vec![circle(Place::ArcBottom, 20.0, 0.0)]);
    ops::drag_layer(&mut t, 0, (33.0, 53.0), (53.0, 33.0));
    near(text(&t, 0).center_deg, -90.0);
    near(text(&t, 0).r, 20.0);
    // premik za vektor velja za sredino besedila
    let mut t = doc(round(), vec![circle(Place::ArcTop, 20.0, 0.0)]);
    ops::move_layer(&mut t, 0, 0.0, -2.0);
    assert_eq!((text(&t, 0).r, text(&t, 0).center_deg), (22.0, 0.0));
    // polmer nikoli ne pade pod najmanjšega
    ops::drag_layer(&mut t, 0, (33.0, 3.0), (33.0, 32.9));
    assert_eq!(text(&t, 0).r, ops::MIN_RADIUS_MM);
}

#[test]
fn amphora_text_moves_in_depth_and_along_the_arc() {
    let te = TextEl { place: Place::Arc, d: 10.0, runs: vec![run("Med", 3.0)], ..Default::default() };
    let mut below = te.clone();
    below.from_bottom = true;
    let mut t = doc(amphora(), vec![Element::Text(te), Element::Text(below), square(0.0, 10.0, 5.0, 5.0, true)]);
    for i in 0..3 {
        ops::move_layer(&mut t, i, 0.0, 2.0);
    }
    assert_eq!((text(&t, 0).d, text(&t, 0).offset), (12.0, 0.0));
    assert_eq!((text(&t, 1).d, text(&t, 1).offset), (8.0, 0.0));
    assert_eq!(frame(&t, 2)[..2], [0.0, 12.0]);
    let ops::Frame::Amphora(g) = ops::Frame::new(&t.shape) else { panic!() };
    let r = g.r_out - 12.0;
    let a = 5.0 / r;
    ops::drag_layer(&mut t, 0, g.pt(r, 0.0), g.pt(r, a));
    near(text(&t, 0).offset, 5.0);
    near(text(&t, 0).d, 12.0);
}

fn resize(t: &mut Template, i: usize, h: Handle, dx: f64, dy: f64, keep: bool) {
    let g = show(t).items[i].unwrap();
    ops::resize_layer(t, i, &g, h, dx, dy, keep);
}

#[test]
fn resize_keeps_the_opposite_handle_in_place() {
    for el in [square(0.0, 0.0, 10.0, 20.0, true), oval(0.0, 0.0, 5.0, 10.0)] {
        let mut t = doc(round(), vec![el]);
        resize(&mut t, 0, Handle::SE, 4.0, 2.0, false);
        near_all(frame(&t, 0), [2.0, 1.0, 14.0, 22.0, 0.0]);
        resize(&mut t, 0, Handle::W, 4.0, 9.0, false);
        near_all(frame(&t, 0), [4.0, 1.0, 10.0, 22.0, 0.0]);
        resize(&mut t, 0, Handle::N, 0.0, 2.0, false);
        near_all(frame(&t, 0), [4.0, 2.0, 10.0, 20.0, 0.0]);
        // razmerje: diagonala (10, 20) se podaljša za polovico
        resize(&mut t, 0, Handle::SE, 5.0, 10.0, true);
        near_all(frame(&t, 0), [6.5, 7.0, 15.0, 30.0, 0.0]);
    }
    // zasukan lik raste v svojih oseh: pri 90° je E spodaj
    let mut t = doc(round(), vec![square(0.0, 0.0, 10.0, 20.0, true)]);
    ops::rotate_layer(&mut t, 0, None, 90.0, false);
    resize(&mut t, 0, Handle::E, 0.0, 6.0, false);
    near_all(frame(&t, 0), [0.0, 3.0, 16.0, 20.0, 90.0]);
}

#[test]
fn resizing_text_scales_every_run_and_keeps_the_far_corner() {
    let two = TextEl { runs: vec![run("Neto ", 2.0), run("900 g", 4.0)], ..Default::default() };
    let mut t = doc(round(), vec![Element::Text(two)]);
    let Some(Geom::Box { cx, cy, w, h, .. }) = show(&t).items[0] else { panic!() };
    ops::resize_layer(&mut t, 0, &Geom::Box { cx, cy, w, h, rot_deg: 0.0 }, Handle::SE, w, h, true);
    assert_eq!((text(&t, 0).runs[0].size, text(&t, 0).runs[1].size), (4.0, 8.0));
    let Some(Geom::Box { cx: x2, cy: y2, w: w2, h: h2, .. }) = show(&t).items[0] else { panic!() };
    near(w2, 2.0 * w);
    near(x2 - w2 / 2.0, cx - w / 2.0);
    near(y2 - h2 / 2.0, cy - h / 2.0);
}

#[test]
fn circular_text_handles_change_radius_angle_and_centre() {
    let mut t = doc(round(), vec![circle(Place::ArcTop, 20.0, 0.0)]);
    resize(&mut t, 0, Handle::Radius, 1.0, -3.0, false);
    assert_eq!((text(&t, 0).r, text(&t, 0).center_deg), (23.0, 0.0));
    let Some(g @ Geom::Arc { cx, cy, r, a1, .. }) = show(&t).items[0] else { panic!() };
    let (p, q) = ((cx + r * a1.sin(), cy - r * a1.cos()), a1 + 30f64.to_radians());
    ops::resize_layer(&mut t, 0, &g, Handle::AngleEnd, cx + r * q.sin() - p.0, cy - r * q.cos() - p.1, false);
    near(text(&t, 0).center_deg, 30.0);
    resize(&mut t, 0, Handle::Centre, 2.0, 3.0, false);
    assert_eq!((text(&t, 0).cx, text(&t, 0).cy), (2.0, 3.0));
}

#[test]
fn line_ends_move_separately_and_snap_to_angles() {
    let mut t = doc(round(), vec![stroke_line(0.0, 0.0, 10.0, 0.0)]);
    resize(&mut t, 0, Handle::E, 2.0, 5.0, false);
    assert!(matches!(t.elements[0].el, Element::LineShape { x1, y1, x2, y2, .. } if (x1, y1, x2, y2) == (0.0, 0.0, 12.0, 5.0)));
    resize(&mut t, 0, Handle::W, 1.0, 0.0, false);
    assert!(matches!(t.elements[0].el, Element::LineShape { x1, x2, .. } if (x1, x2) == (1.0, 12.0)));
    let mut t = doc(round(), vec![stroke_line(0.0, 0.0, 10.0, 0.0)]);
    resize(&mut t, 0, Handle::E, 0.0, 1.0, true);
    assert!(matches!(t.elements[0].el, Element::LineShape { y2, .. } if y2 == 0.0), "Shift: vodoravno");
}

#[test]
fn rotate_sets_the_angle_snaps_and_keeps_the_pivot() {
    for el in [line(3.0, 4.0), picture(3.0, 4.0, 5.0, 5.0), square(3.0, 4.0, 5.0, 5.0, true), oval(3.0, 4.0, 5.0, 5.0)] {
        let mut t = doc(round(), vec![el]);
        ops::rotate_layer(&mut t, 0, None, 37.0, false);
        assert_eq!(ops::rotation(&t.elements[0].el, &t.shape), Some(37.0));
        ops::rotate_layer(&mut t, 0, None, 38.0, true);
        assert_eq!(ops::rotation(&t.elements[0].el, &t.shape), Some(45.0));
        ops::rotate_layer(&mut t, 0, None, 350.0, false);
        assert_eq!(ops::rotation(&t.elements[0].el, &t.shape), Some(-10.0));
    }
    // levo poravnano besedilo se zavrti okrog sredine okvirja
    let mut te = TextEl { runs: vec![run("Napis", 4.0)], ..Default::default() };
    te.align = Align::Left;
    let mut t = doc(round(), vec![Element::Text(te)]);
    let Some(Geom::Box { cx, cy, .. }) = show(&t).items[0] else { panic!() };
    ops::rotate_layer(&mut t, 0, Some((cx, cy)), 60.0, false);
    let Some(Geom::Box { cx: x, cy: y, rot_deg, .. }) = show(&t).items[0] else { panic!() };
    near(x, cx);
    near(y, cy);
    near(rot_deg, 60.0);
    // besedilo v krogu in črta nimata zasuka
    let mut t = doc(round(), vec![circle(Place::ArcTop, 20.0, 0.0), stroke_line(0.0, 0.0, 5.0, 5.0)]);
    let before = t.clone();
    ops::rotate_layer(&mut t, 0, None, 20.0, false);
    ops::rotate_layer(&mut t, 1, None, 20.0, false);
    assert_eq!(t, before);
}

#[test]
fn sizes_are_clamped_and_bad_numbers_ignored() {
    let mut t = doc(round(), vec![square(0.0, 0.0, 10.0, 10.0, true), line(0.0, 0.0), circle(Place::ArcTop, 20.0, 0.0), stroke_line(0.0, 0.0, 5.0, 5.0), picture(0.0, 0.0, 4.0, 4.0)]);
    let before = t.clone();
    let items: Vec<Geom> = vec![
        Geom::Box { cx: 33.0, cy: 33.0, w: 10.0, h: 10.0, rot_deg: 0.0 },
        show(&t).items[1].unwrap(),
        show(&t).items[2].unwrap(),
        show(&t).items[3].unwrap(),
        Geom::Box { cx: 33.0, cy: 33.0, w: 4.0, h: 4.0, rot_deg: 0.0 },
    ];
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for i in 0..6 {
            ops::move_layer(&mut t, i, bad, 1.0);
            ops::move_layer(&mut t, i, 1.0, bad);
            ops::drag_layer(&mut t, i, (bad, 0.0), (1.0, 1.0));
            ops::rotate_layer(&mut t, i, None, bad, true);
            ops::resize_layer(&mut t, i, items.get(i).unwrap_or(&items[0]), Handle::SE, bad, 0.0, true);
        }
    }
    assert_eq!(t, before);
    // čez nasprotni rob: najmanjša velikost, ne negativna
    ops::resize_layer(&mut t, 0, &items[0], Handle::SE, -500.0, -500.0, false);
    assert_eq!(frame(&t, 0)[2..4], [ops::MIN_SIDE_MM; 2]);
    ops::resize_layer(&mut t, 4, &items[4], Handle::SE, -500.0, -500.0, true);
    assert_eq!(frame(&t, 4)[2..4], [ops::MIN_SIDE_MM; 2]);
    ops::resize_layer(&mut t, 1, &items[1], Handle::SE, -1e6, -1e6, true);
    assert_eq!(text(&t, 1).runs[0].size, 0.5);
    ops::resize_layer(&mut t, 1, &items[1], Handle::SE, 1e6, 1e6, true);
    assert_eq!(text(&t, 1).runs[0].size, 1000.0);
    // velik premik ostane končen in izris ne odpove
    for i in 0..5 {
        ops::move_layer(&mut t, i, 1e300, -1e300);
    }
    assert_eq!(t, t.sanitized());
    show(&t);
}

// ---------- dodajanje ----------

#[test]
fn every_new_layer_renders_on_every_shape() {
    for shape in shapes() {
        let mut kinds = vec![
            NewLayer::Text,
            NewLayer::TextTop,
            NewLayer::TextBottom,
            NewLayer::Rect,
            NewLayer::Ellipse,
            NewLayer::Line,
            NewLayer::Image { file: "slika.png".into(), aspect: 1.0 },
        ];
        kinds.extend((0..FIELDS.len()).map(NewLayer::Field));
        kinds.extend(decorations(&shape).into_iter().map(|d| NewLayer::Decor(d.0)));
        // vsaka posebej na praznem dizajnu in vse skupaj
        let mut all = blank(shape.clone(), "Vse");
        for k in &kinds {
            let mut one = blank(shape.clone(), "Ena");
            for t in [&mut one, &mut all] {
                let n = t.elements.len();
                let at = add_layer(t, k);
                assert_eq!(t.elements.len(), n + 1);
                let r = show(t);
                assert!(r.problems.is_empty(), "{shape:?} {k:?}: {:?}", r.problems);
                assert!(r.items[at].is_some(), "{shape:?} {k:?} se ne nariše");
                assert_eq!(*t, t.sanitized(), "{shape:?} {k:?}");
                assert!(ops::supported(&t.elements[at].el, &shape));
            }
            // novo besedilo in liki so na sredini nalepke
            if matches!(k, NewLayer::Text | NewLayer::Rect | NewLayer::Ellipse | NewLayer::Image { .. }) {
                let at = one.elements.len() - 1;
                let g = show(&one).items[at].unwrap();
                let c = ops::geom_rect(&g).unwrap().centre();
                let want = ops::Frame::new(&shape).centre();
                assert!((c.0 - want.0).abs() < 0.1 && (c.1 - want.1).abs() < 2.0, "{shape:?} {k:?}: {c:?} {want:?}");
            }
        }
        assert_eq!(Template::from_toml(&all.to_toml()).unwrap(), all);
    }
}

#[test]
fn new_circular_text_uses_three_quarters_of_the_half_side() {
    for (shape, r) in [(round(), 22.5), (rect(), 15.0), (ellipse(), 18.75)] {
        let mut t = blank(shape, "Krog");
        let i = add_layer(&mut t, &NewLayer::TextTop);
        assert_eq!((text(&t, i).place, text(&t, i).r), (Place::ArcTop, r));
        let i = add_layer(&mut t, &NewLayer::TextBottom);
        assert_eq!((text(&t, i).place, text(&t, i).r), (Place::ArcBottom, r));
    }
    // na amfori dobi krog prosto postavljeno središče na sredini globine
    let mut t = blank(amphora(), "Amfora");
    let i = add_layer(&mut t, &NewLayer::TextTop);
    assert_eq!(text(&t, i).place, Place::ArcTop);
    assert!(text(&t, i).r > 0.0 && text(&t, i).cy > 0.0);
}

#[test]
fn menu_offers_only_decorations_the_shape_can_draw() {
    let has = |s: &Shape, d: Decor| decorations(s).iter().any(|x| x.0 == d);
    assert!(has(&round(), Decor::Dots) && has(&round(), Decor::InnerLine) && !has(&round(), Decor::Traces));
    // okrasi ob obrisu in čebelici so na voljo na vseh oblikah
    for s in shapes() {
        for d in [Decor::Field, Decor::Dots, Decor::InnerLine, Decor::Bees, Decor::Honeycomb] {
            assert!(has(&s, d), "{s:?} {d:?}");
        }
        assert_eq!(has(&s, Decor::Traces), !s.is_centred());
    }
    assert!(has(&amphora(), Decor::CutOutline) && !has(&rect(), Decor::CutOutline));
}

#[test]
fn whole_label_decorations_go_below_the_texts() {
    let mut t = blank(round(), "Okras");
    assert_eq!(add_layer(&mut t, &NewLayer::Decor(Decor::Honeycomb)), 1);
    assert_eq!(add_layer(&mut t, &NewLayer::Decor(Decor::Dots)), 2);
    assert_eq!(add_layer(&mut t, &NewLayer::Decor(Decor::Background)), 1);
    assert_eq!(add_layer(&mut t, &NewLayer::Rect), 5);
}

#[test]
fn image_aspect_reads_png_jpg_svg_and_refuses_others() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/slike");
    let png = dir.join("slika.png");
    let bytes = std::fs::read(&png).unwrap();
    let n = |i: usize| u32::from_be_bytes(bytes[i..i + 4].try_into().unwrap()) as f64;
    near(image_aspect(&png).unwrap(), n(16) / n(20));
    assert!(image_aspect(&dir.join("foto.jpg")).is_some_and(|a| a > 0.1 && a < 10.0));
    let tmp = std::env::temp_dir().join(format!("medene-editor-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    std::fs::write(tmp.join("a.svg"), r#"<svg xmlns="http://www.w3.org/2000/svg" width="30" height="10"/>"#).unwrap();
    std::fs::write(tmp.join("b.png"), "ni slika").unwrap();
    near(image_aspect(&tmp.join("a.svg")).unwrap(), 3.0);
    assert_eq!(image_aspect(&tmp.join("b.png")), None);
    assert_eq!(image_aspect(&tmp.join("manjka.png")), None);
    std::fs::remove_dir_all(&tmp).unwrap();
}

// ---------- vrstni red ----------

fn named(n: usize) -> Template {
    let mut t = doc(round(), (0..n).map(|_| square(0.0, 0.0, 5.0, 5.0, true)).collect());
    t.elements.iter_mut().enumerate().for_each(|(i, l)| l.name = i.to_string());
    t
}
fn order(t: &Template) -> String {
    t.elements.iter().map(|l| l.name.as_str()).collect()
}

#[test]
fn reorder_and_z_order_keep_the_selection() {
    let mut t = named(5);
    assert_eq!(ops::reorder(&mut t, 1, 3), 3);
    assert_eq!(order(&t), "02314");
    assert_eq!(ops::reorder(&mut t, 4, 0), 0);
    assert_eq!(order(&t), "40231");
    assert_eq!(ops::reorder(&mut t, 0, 99), 4);
    assert_eq!(ops::reorder(&mut t, 99, 0), 99);
    for (to, sel, want, new) in [
        (ZMove::Front, vec![0, 2], "13402", vec![3, 4]),
        (ZMove::Back, vec![4, 2], "24013", vec![0, 1]),
        (ZMove::Forward, vec![1, 2], "03124", vec![2, 3]),
        (ZMove::Forward, vec![3, 4], "01234", vec![3, 4]),
        (ZMove::Backward, vec![2, 3], "02314", vec![1, 2]),
        (ZMove::Backward, vec![0, 1], "01234", vec![0, 1]),
    ] {
        let mut t = named(5);
        assert_eq!(ops::z_order(&mut t, &sel, to), new, "{to:?} {sel:?}");
        assert_eq!(order(&t), want, "{to:?} {sel:?}");
    }
}

#[test]
fn duplicate_and_delete_keep_indices_right() {
    let mut t = named(3);
    assert_eq!(ops::duplicate_layer(&mut t, 1), Some(2));
    assert_eq!(order(&t), "0112");
    assert_eq!(frame(&t, 2)[..2], [2.0, 2.0]);
    assert_eq!(frame(&t, 1)[..2], [0.0, 0.0]);
    let mut t = named(3);
    assert_eq!(ops::duplicate_layers(&mut t, &[2, 0]), vec![1, 4]);
    assert_eq!(order(&t), "00122");
    let mut t = named(5);
    t.elements[2].locked = true;
    t.elements[4].locked = true;
    assert_eq!(ops::delete_layers(&mut t, &[4, 0, 2, 1, 77]), vec![0, 2]);
    assert_eq!(order(&t), "234");
    ops::delete_layer(&mut t, 9);
    let mut t = named(1);
    ops::delete_layer(&mut t, 0);
    assert!(t.elements.is_empty() && ops::duplicate_layer(&mut t, 0).is_none());
    assert!(show(&t).problems.is_empty(), "dizajn brez plasti se nariše");
}

#[test]
fn duplicated_text_does_not_steal_the_anchor_name() {
    let mut t = builtin("klasicna-okrogla-60").unwrap();
    let i = t.elements.iter().position(|l| matches!(&l.el, Element::Text(te) if te.id == "podnaslov")).unwrap();
    let j = ops::duplicate_layer(&mut t, i).unwrap();
    assert!(text(&t, j).id.is_empty());
    assert_eq!(ops::ensure_text_id(&mut t, j).as_deref(), Some("besedilo-1"));
    assert_eq!(ops::ensure_text_id(&mut t, i).as_deref(), Some("podnaslov"));
}

#[test]
fn copied_layers_paste_into_another_design() {
    let from = builtin("klasicna-amfora").unwrap();
    let all: Vec<usize> = (0..from.elements.len()).collect();
    let clip = ops::layers_to_text(&from, &all);
    let mut t = blank(rect(), "Cilj");
    let added = ops::paste_layers(&mut t, &clip);
    assert!(!added.is_empty());
    for &i in &added {
        assert!(ops::supported(&t.elements[i].el, &t.shape));
        if let Element::Text(te) = &t.elements[i].el {
            assert_eq!(te.place, Place::Line);
        }
    }
    assert!(show(&t).problems.is_empty());
    let before = t.clone();
    for bad in ["", "Navaden tekst", "medene-nalepke: plasti", "name = \"medene-nalepke: plasti\"\n[[[", "name = \"x\""] {
        assert!(ops::paste_layers(&mut t, bad).is_empty());
    }
    assert_eq!(t, before);
}

// ---------- poravnava in lepljenje ----------

#[test]
fn align_moves_the_box_to_the_edge() {
    let to = Rect { x0: 10.0, y0: 10.0, x1: 50.0, y1: 40.0 };
    for (edge, x, y) in [
        (Edge::Left, 15.0, 33.0),
        (Edge::Center, 30.0, 33.0),
        (Edge::Right, 45.0, 33.0),
        (Edge::Top, 33.0, 13.0),
        (Edge::Middle, 33.0, 25.0),
        (Edge::Bottom, 33.0, 37.0),
    ] {
        let mut t = doc(round(), vec![square(0.0, 0.0, 10.0, 6.0, true)]);
        let g = show(&t).items[0].unwrap();
        ops::align_layer(&mut t, 0, &g, to, edge);
        near(frame(&t, 0)[0] + 33.0, x);
        near(frame(&t, 0)[1] + 33.0, y);
    }
    let mut t = doc(round(), vec![circle(Place::ArcTop, 20.0, 35.0)]);
    let g = show(&t).items[0].unwrap();
    ops::align_layer(&mut t, 0, &g, to, Edge::Left);
    assert_eq!(text(&t, 0).center_deg, 35.0);
    ops::align_layer(&mut t, 0, &g, to, Edge::Center);
    assert_eq!(text(&t, 0).center_deg, 0.0);
}

#[test]
fn snap_takes_the_nearest_candidate_inside_the_tolerance() {
    assert_eq!(ops::snap(10.3, &[9.0, 10.0, 10.5], 0.5), (10.5, Some(10.5)));
    assert_eq!(ops::snap(10.2, &[9.0, 10.0, 10.5], 0.5), (10.0, Some(10.0)));
    assert_eq!(ops::snap(12.0, &[9.0, 10.0, 10.5], 0.5), (12.0, None));
    assert_eq!(ops::snap(12.0, &[], 0.5), (12.0, None));
    // levi rob je bliže črti kot sredina
    let r = Rect { x0: 9.8, y0: 0.0, x1: 20.0, y1: 5.0 };
    let (dx, dy, guides) = ops::snap_rect(r, &[10.0, 15.5], &[30.0], 1.0);
    near(dx, 0.2);
    assert_eq!((dy, guides), (0.0, vec![Guide::V(10.0)]));
    // plast, ki se premika, ni svoja lastna črta; sredina nalepke je vedno
    let t = doc(round(), vec![square(10.0, 0.0, 4.0, 4.0, true), square(-10.0, 5.0, 4.0, 4.0, true)]);
    let (xs, _) = ops::snap_lines(&t, &show(&t).items, &[0], false);
    assert_eq!(xs, vec![33.0, 21.0, 23.0, 25.0]);
}

#[test]
fn circular_text_snaps_to_the_top_and_to_equal_radius() {
    let mut t = doc(round(), vec![circle(Place::ArcTop, 20.0, 0.0), circle(Place::ArcBottom, 20.3, 1.0)]);
    assert_eq!(ops::snap_arc(&mut t, 1, 0.5), vec![Guide::V(33.0)]);
    assert_eq!((text(&t, 1).r, text(&t, 1).center_deg), (20.0, 0.0));
    let mut t = doc(round(), vec![circle(Place::ArcTop, 20.0, 20.0)]);
    assert!(ops::snap_arc(&mut t, 0, 0.5).is_empty());
    assert_eq!(text(&t, 0).center_deg, 20.0);
}

// ---------- zgodovina ----------

fn titled(n: usize) -> Template {
    let mut t = named(0);
    t.name = n.to_string();
    t
}

#[test]
fn undo_and_redo_walk_through_the_steps() {
    let mut h = History::new();
    assert!(!h.can_undo() && h.undo(&titled(0)).is_none() && h.redo(&titled(0)).is_none());
    h.record(&titled(0), "prva", None);
    h.record(&titled(1), "druga", None);
    assert_eq!(h.undo_label(), Some("druga"));
    assert_eq!(h.undo(&titled(2)), Some(titled(1)));
    assert_eq!(h.undo(&titled(1)), Some(titled(0)));
    assert!(h.undo(&titled(0)).is_none() && h.can_redo());
    assert_eq!(h.redo(&titled(0)), Some(titled(1)));
    assert_eq!(h.redo_label(), Some("druga"));
    // nova sprememba pobriše ponovitve
    h.record(&titled(1), "nova", None);
    assert!(!h.can_redo() && h.redo(&titled(9)).is_none());
    assert_eq!(h.undo(&titled(9)), Some(titled(1)));
    assert_eq!(h.undo(&titled(1)), Some(titled(0)));
}

#[test]
fn a_drag_and_quick_typing_are_one_step() {
    let t0 = Instant::now();
    let ms = |n: u64| t0 + Duration::from_millis(n);
    // vlečenje: en korak ne glede na trajanje
    let mut h = History::new();
    h.set_held(true);
    for i in 0..50 {
        h.record_at(&titled(i), "vlečenje", Some(7), ms(i as u64 * 1000));
    }
    h.set_held(false);
    // novo vlečenje istega polja je nov korak
    h.record_at(&titled(50), "vlečenje", Some(7), ms(49_100));
    assert_eq!(h.undo(&titled(51)), Some(titled(50)));
    assert_eq!(h.undo(&titled(50)), Some(titled(0)));
    assert!(!h.can_undo());
    // tipkanje: 800 ms od zadnje spremembe
    let mut h = History::new();
    h.record_at(&titled(0), "a", Some(1), ms(0));
    h.record_at(&titled(1), "a", Some(1), ms(700));
    h.record_at(&titled(2), "a", Some(1), ms(1400));
    h.record_at(&titled(3), "a", Some(1), ms(1400) + MERGE_TIME);
    h.record_at(&titled(4), "b", Some(2), ms(2300));
    for want in [4, 3, 0] {
        assert_eq!(h.undo(&titled(9)), Some(titled(want)));
    }
    assert!(!h.can_undo());
}

#[test]
fn history_is_capped() {
    let mut h = History::new();
    for i in 0..MAX_STEPS + 30 {
        h.record(&titled(i), "x", None);
    }
    let mut last = titled(999);
    let mut n = 0;
    while let Some(t) = h.undo(&last) {
        last = t;
        n += 1;
    }
    assert_eq!((n, last), (MAX_STEPS, titled(30)));
}

// ---------- lega besedila ----------

#[test]
fn text_goes_to_a_circle_and_back_with_its_content() {
    for shape in [round(), rect(), ellipse()] {
        let mut t = doc(shape.clone(), vec![Element::Text(TextEl { y: 2.0, runs: vec![run("Neto ", 2.5), run("{kolicina}", 4.0)], ..Default::default() })]);
        let runs = text(&t, 0).runs.clone();
        ops::set_place(&mut t, 0, Place::ArcTop);
        assert_eq!((text(&t, 0).place, text(&t, 0).r, text(&t, 0).center_deg), (Place::ArcTop, ops::default_radius(&shape), 0.0));
        assert_eq!(text(&t, 0).runs, runs);
        assert!(matches!(show(&t).items[0], Some(Geom::Arc { bottom: false, .. })));
        ops::set_place(&mut t, 0, Place::ArcBottom);
        assert!(matches!(show(&t).items[0], Some(Geom::Arc { bottom: true, .. })));
        ops::set_place(&mut t, 0, Place::Line);
        assert_eq!((text(&t, 0).x, text(&t, 0).y), (0.0, ops::default_radius(&shape)));
        assert_eq!(text(&t, 0).runs, runs);
        let r = show(&t);
        assert!(r.problems.is_empty() && matches!(r.items[0], Some(Geom::Box { .. })));
    }
    // vrstica blizu vrha ostane na svoji višini
    let mut t = doc(round(), vec![line(0.0, -20.0)]);
    ops::set_place(&mut t, 0, Place::ArcTop);
    assert_eq!(text(&t, 0).r, 20.0);
    let mut t = doc(amphora(), vec![Element::Text(TextEl { place: Place::Arc, d: 10.0, runs: vec![run("Med", 3.0)], ..Default::default() })]);
    let runs = text(&t, 0).runs.clone();
    ops::set_place(&mut t, 0, Place::ArcTop);
    assert_eq!(text(&t, 0).place, Place::ArcTop);
    assert!(matches!(show(&t).items[0], Some(Geom::Arc { bottom: false, .. })));
    ops::set_place(&mut t, 0, Place::Line);
    assert_eq!((text(&t, 0).place, &text(&t, 0).runs), (Place::Arc, &runs));
}

#[test]
fn changing_alignment_leaves_the_text_in_place() {
    let mut t = doc(round(), vec![line(2.0, 0.0)]);
    // razmik za zadnjo črko se pri poravnavi ne šteje
    if let Element::Text(te) = &mut t.elements[0].el {
        te.runs[0].tracking = 0.3;
    }
    let first = show(&t).items[0].unwrap();
    for a in [Align::Left, Align::Right, Align::Center] {
        let g = show(&t).items[0].unwrap();
        let ink = text_fit(&t, 0, &Fields::reference().values()).unwrap().ink;
        let Element::Text(te) = &mut t.elements[0].el else { panic!() };
        ops::set_align(te, &g, ink, a);
        assert_eq!(te.align, a);
        // po vsakem koraku, ne šele na koncu
        let (Geom::Box { cx: was, .. }, Some(Geom::Box { cx: now, .. })) = (first, show(&t).items[0]) else { panic!() };
        near(was, now);
    }
}

#[test]
fn shown_scale_reports_automatic_shrinking() {
    let long = TextEl { max_width: 10.0, runs: vec![run("Zelo dolgo besedilo", 5.0)], ..Default::default() };
    let t = doc(round(), vec![Element::Text(long), line(0.0, 0.0)]);
    let r = show(&t);
    let values = Fields::reference().values();
    let k = ops::shown_scale(text(&t, 0), &r.items[0].unwrap(), &values);
    assert!((k - r.warnings[0].scale).abs() < 1e-3 && k < 0.5);
    near(ops::shown_scale(text(&t, 1), &r.items[1].unwrap(), &values), 1.0);
}

// ---------- barve, vezave, meje ----------

#[test]
fn hex_colours_are_validated() {
    for (s, want) in [("#ff8000", "#FF8000"), (" FF8000 ", "#FF8000"), ("#0af", "#00AAFF"), ("000000", "#000000")] {
        assert_eq!(ops::parse_hex(s).map(ops::hex).as_deref(), Some(want), "{s}");
    }
    for s in ["", "#", "#12345", "#1234567", "#GG0000", "red", "#čšž", "url(#a)", "+12345"] {
        assert_eq!(ops::parse_hex(s), None, "{s}");
    }
    let t = doc(round(), vec![line(0.0, 0.0), line(0.0, 5.0), square(0.0, 0.0, 5.0, 5.0, true)]);
    assert_eq!(ops::used_colors(&t), ["#112233", "#FF0000", "#000000", "#FFFFFF"]);
}

#[test]
fn bindings_are_inserted_at_the_cursor() {
    let mut s = "Država: ž".to_string();
    assert_eq!(ops::insert_binding(&mut s, "drzava", Some(8)), 16);
    assert_eq!(s, "Država: {drzava}ž");
    assert_eq!(ops::insert_binding(&mut s, "lot", None), 22);
    assert_eq!(s, "Država: {drzava}ž{lot}");
    let mut s = String::new();
    assert_eq!(ops::insert_binding(&mut s, "rok", Some(99)), 5);
    // vse ponujene vezave program pozna
    let values = Fields::reference().values();
    assert!(ops::BINDINGS.iter().all(|(k, _)| values.contains_key(*k)));
    for (_, content) in FIELDS {
        assert!(!ops::fill(content, &values).contains('{'), "{content}");
    }
}

#[test]
fn sample_fields_fill_only_what_is_missing() {
    let mut f = Fields::reference();
    assert_eq!(ops::sample_fields(&f, None, None), f);
    f.packer_name.clear();
    let s = ops::sample_fields(&f, Some("Lipov med"), Some("450 g"));
    assert_eq!((s.kind.as_str(), s.subtitle.as_str(), s.quantity.as_str()), ("Lipov med", "LINDEN HONEY", "450 g"));
    assert!(!s.packer_name.is_empty() && s.packer_address == f.packer_address);
    assert!(ops::sample_fields(&Fields { lot: String::new(), ..f }, None, None).missing().is_empty());
}

/// Vsak element v obliki, na kateri ima lastnosti.
fn all_elements(shape: &Shape) -> Vec<Element> {
    let mut t = blank(shape.clone(), "Vse");
    for d in decorations(shape) {
        add_layer(&mut t, &NewLayer::Decor(d.0));
    }
    for k in [NewLayer::Rect, NewLayer::Ellipse, NewLayer::Line, NewLayer::Image { file: "slika.png".into(), aspect: 1.5 }] {
        add_layer(&mut t, &k);
    }
    for l in &mut t.elements {
        match &mut l.el {
            Element::LineShape { dash, .. } => *dash = Some([1.0, 1.0]),
            Element::Honeycomb { clip, .. } => *clip = Some([1.0, 1.0, 1.0]),
            _ => {}
        }
    }
    t.elements.into_iter().map(|l| l.el).collect()
}

#[test]
fn every_property_is_clamped_to_its_range() {
    for shape in shapes() {
        for el in all_elements(&shape) {
            let n = ops::params(&mut el.clone(), &shape).len();
            for i in 0..n {
                for v in [-1e12, 1e12, 0.0, 1.0, f64::NAN, f64::INFINITY] {
                    let mut e = el.clone();
                    let mut list = ops::params(&mut e, &shape);
                    let (old, p) = (list[i].get(), &mut list[i]);
                    p.set(v);
                    let what = format!("{shape:?} {} = {v}", p.label);
                    if v.is_finite() {
                        assert_eq!(p.get(), v.clamp(p.lo, p.hi), "{what}");
                    } else {
                        assert_eq!(p.get(), old, "{what}");
                    }
                    assert!(p.lo < p.hi && p.step > 0.0 && !p.label.is_empty(), "{what}");
                    // mejna vrednost se nariše brez panike; čiščenje je ne spremeni (razen zaobljenosti)
                    let zaobljenost = p.label.starts_with("Zaobljenost");
                    if !zaobljenost {
                        assert_eq!(e, e.sanitized(), "{what}");
                    }
                    if v.abs() <= 1.0 {
                        show(&doc(shape.clone(), vec![e]));
                    }
                }
            }
        }
        let mut s = shape.clone();
        for p in &mut ops::shape_params(&mut s) {
            p.set(1e9);
            assert_eq!(p.get(), p.hi);
        }
        assert_eq!(s.sanitized(), s);
        for mut te in [TextEl { runs: vec![run("a", 3.0)], ..Default::default() }, TextEl { place: Place::ArcTop, r: 20.0, runs: vec![run("a", 3.0)], ..Default::default() }] {
            for v in [-1e9, 1e9] {
                let check = |mut p: ops::Param| {
                    p.set(v);
                    assert_eq!(p.get(), v.clamp(p.lo, p.hi), "{}", p.label);
                };
                ops::text_params(&mut te, &shape).into_iter().for_each(check);
                ops::limit_params(&mut te, &shape).into_iter().for_each(check);
                for mut p in ops::run_params(&mut te.runs[0]) {
                    p.set(v);
                    assert_eq!(p.get(), v.clamp(p.lo, p.hi), "{}", p.label);
                }
                let e = Element::Text(te.clone());
                assert_eq!(e, e.sanitized());
            }
        }
    }
}

#[test]
fn aspect_lock_follows_the_changed_side() {
    let mut e = square(0.0, 0.0, 10.0, 5.0, true);
    let before = ops::sides(&e).unwrap();
    if let Element::RectShape { w, .. } = &mut e {
        *w = 20.0;
    }
    ops::keep_sides(&mut e, before);
    assert_eq!(ops::sides(&e), Some((20.0, 10.0)));
    if let Element::RectShape { h, .. } = &mut e {
        *h = 5.0;
    }
    ops::keep_sides(&mut e, (20.0, 10.0));
    assert_eq!(ops::sides(&e), Some((10.0, 5.0)));
}

#[test]
fn outlines_match_the_label_size() {
    for (shape, w, h) in [(round(), 60.0, 60.0), (rect(), 80.0, 40.0), (ellipse(), 70.0, 50.0)] {
        let r = ops::label_rect(&shape, 0.0);
        near(r.x1 - r.x0, w);
        near(r.y1 - r.y0, h);
        let safe = ops::label_rect(&shape, ops::SAFE_MM);
        near(safe.x1 - safe.x0, w - 7.0);
        assert!(ops::outline(&shape, 100.0).is_empty());
    }
    let r = show(&blank(amphora(), "A"));
    let b = ops::label_rect(&amphora(), 0.0);
    near(b.x1 - b.x0, 78.0);
    assert_eq!(ops::page_size(&amphora()), (r.w, r.h));
}

#[test]
fn faces_and_family_names() {
    let faces = [(500, false), (800, false), (800, true)];
    assert_eq!(ops::nearest_face(&faces, 700, true), Some((800, true)));
    assert_eq!(ops::nearest_face(&faces, 100, false), Some((500, false)));
    assert_eq!(ops::nearest_face(&[], 100, false), None);
    assert_eq!(ops::family_label("barlow-condensed"), "Barlow Condensed");
    assert_eq!(ops::family_label("My Font-A"), "My Font-A");
}
