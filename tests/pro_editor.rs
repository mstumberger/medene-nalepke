//! Urejanje na platnu (A2): nabor in skupine, poravnava, vodila, pero in točke, slike in pisave,
//! značke, slog, barve ter nekaj preizkusov okna brez zaslona (umetni dogodki egui).
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2};
use medene_nalepke::app::editor::ops::{self, AlignTo, Axis, Badge, Edge, Guide, Handle, PathEdit, Rect, SameSize, Side, Transform};
use medene_nalepke::app::editor::{add_layer, NewLayer, Preset, SHORTCUTS};
use medene_nalepke::app::{theme, EditorScreen, Session};
use medene_nalepke::config::Store;
use medene_nalepke::model::Fields;
use medene_nalepke::render::{render, Options, Rendered};
use medene_nalepke::template::{Element, Layer, Node, RunDef, Shape, Template, TextEl};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

fn round() -> Shape {
    Shape::Round { diameter: 60.0, bleed: 3.0, inner_r: 0.0, open_deg: 0.0, low_r: 0.0 }
}
fn rect() -> Shape {
    Shape::Rect { width: 80.0, height: 40.0, corner_r: 0.0, bleed: 2.0 }
}
fn amphora() -> Shape {
    Shape::Amphora { width: 78.0, margin: 1.0 }
}
fn doc(shape: Shape, els: Vec<Element>) -> Template {
    Template { name: "Preizkus".into(), description: String::new(), shape, overprint: None, elements: els.into_iter().map(Layer::from).collect(), references: Vec::new() }
}
fn square(x: f64, y: f64, w: f64, h: f64) -> Element {
    Element::RectShape { x, y, w, h, corner_r: 0.0, rotation: 0.0, fill: Some("#FF0000".into()), stroke: None, stroke_width: 0.0 }
}
fn text(x: f64, y: f64, content: &str, size: f64) -> Element {
    let run = RunDef { text: content.into(), font: "barlow".into(), weight: 700, italic: false, size, tracking: 0.0, color: "#112233".into() };
    Element::Text(TextEl { x, y, runs: vec![run], ..Default::default() })
}
fn image(file: &str) -> Element {
    Element::Image { file: file.into(), x: 0.0, y: 0.0, w: 10.0, h: 10.0, rotation: 0.0 }
}
fn draw(t: &Template) -> Rendered {
    render(t, &Fields::reference().values(), &Options::default())
}
/// (x, y, w, h, zasuk) pravokotnika
fn sq(t: &Template, i: usize) -> [f64; 5] {
    match &t.elements[i].el {
        Element::RectShape { x, y, w, h, rotation, .. } => [*x, *y, *w, *h, *rotation],
        other => panic!("ni pravokotnik: {other:?}"),
    }
}
#[track_caller]
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 5e-3, "{a} != {b}");
}
#[track_caller]
fn near_all(a: [f64; 5], b: [f64; 5]) {
    a.iter().zip(b).for_each(|(a, b)| near(*a, b));
}
fn three() -> Template {
    doc(round(), vec![square(-15.0, -5.0, 4.0, 4.0), square(0.0, 0.0, 6.0, 8.0), square(14.0, 6.0, 10.0, 2.0)])
}

// ---------- nabor in skupine ----------

#[test]
fn a_group_is_selected_as_one_and_copies_get_their_own() {
    let mut t = three();
    assert!(!ops::group(&mut t, &[1]), "ena plast ni skupina");
    assert!(ops::group(&mut t, &[0, 2]));
    assert_eq!(ops::expand_groups(&t, &[2]), [0, 2]);
    assert_eq!(ops::expand_groups(&t, &[1]), [1]);
    assert_eq!(ops::units(&t, &[0, 1, 2]), [vec![0, 2], vec![1]]);
    // skupina preživi zapis, datoteke brez nje se preberejo kot prej
    assert_eq!(Template::from_toml(&t.to_toml()).unwrap(), t);
    assert!(!three().to_toml().contains("layer_group"));
    // izris skupine ne pozna
    assert_eq!(draw(&t).body, draw(&three()).body);

    let copies = ops::duplicate_layers(&mut t, &[0, 3 - 1]);
    let g = t.elements[copies[0]].group;
    assert!(g != 0 && t.elements[copies[1]].group == g);
    assert_eq!(ops::expand_groups(&t, &[copies[0]]), copies);
    // kopija enega samega člana ni v skupini
    let one = ops::duplicate_layers(&mut t, &[0]);
    assert_eq!(t.elements[one[0]].group, 0);

    // nova kopija je premaknila mesta
    let copies: Vec<usize> = (0..t.elements.len()).filter(|&i| t.elements[i].group == g).collect();
    let clip = ops::layers_to_text(&t, &copies);
    let pasted = ops::paste_layers(&mut t, &clip);
    assert_eq!(pasted.len(), 2);
    assert!(t.elements[pasted[0]].group != g);
    assert_eq!(ops::expand_groups(&t, &[pasted[0]]), pasted);

    assert!(ops::ungroup(&mut t, &[pasted[0]]));
    assert!(pasted.iter().all(|&i| t.elements[i].group == 0));
}

#[test]
fn the_set_is_locked_hidden_moved_and_deleted_together() {
    let mut t = three();
    ops::set_locked(&mut t, &[0, 1], true);
    ops::nudge(&mut t, &[0, 1, 2], 0.1, -1.0);
    near_all(sq(&t, 0), sq(&three(), 0));
    near(sq(&t, 2)[0], 14.1);
    near(sq(&t, 2)[1], 5.0);
    ops::set_visible(&mut t, &[0, 2], false);
    assert!(!t.elements[0].visible && t.elements[1].visible && !t.elements[2].visible);
    let kept = ops::delete_layers(&mut t, &[0, 1, 2]);
    assert_eq!((t.elements.len(), kept), (2, vec![0, 1]));
}

#[test]
fn a_set_scales_and_rotates_as_one() {
    let t = three();
    let items = draw(&t).items;
    let b = ops::set_bounds(&items, &[0, 1, 2]).unwrap();
    let mut big = t.clone();
    let pivot = (b.x0, b.y0);
    ops::transform_set(&mut big, &items, &[0, 1, 2], Transform { pivot, scale: 2.0, rotate_deg: 0.0 });
    let after = ops::set_bounds(&draw(&big).items, &[0, 1, 2]).unwrap();
    near(after.x0, b.x0);
    near(after.y0, b.y0);
    near(after.x1 - after.x0, 2.0 * (b.x1 - b.x0));
    near(after.y1 - after.y0, 2.0 * (b.y1 - b.y0));
    near(sq(&big, 0)[2], 8.0);

    let mut turned = t.clone();
    let c = b.centre();
    ops::transform_set(&mut turned, &items, &[0, 1, 2], Transform { pivot: c, scale: 1.0, rotate_deg: 90.0 });
    // središče (-15, -5) od sredine nalepke (33, 33) se zasuka okrog središča nabora
    let p = (18.0, 28.0);
    let q = (c.0 - (p.1 - c.1) - 33.0, c.1 + (p.0 - c.0) - 33.0);
    near_all(sq(&turned, 0), [q.0, q.1, 4.0, 4.0, 90.0]);
}

#[test]
fn scaling_a_set_keeps_text_sizes_in_proportion_and_within_limits() {
    let t = doc(round(), vec![text(0.0, -10.0, "A", 500.0), text(0.0, 10.0, "B", 3.0)]);
    let items = draw(&t).items;
    assert_eq!(ops::scale_limit(&t, &[0, 1], 10.0), 2.0);
    let mut big = t.clone();
    ops::transform_set(&mut big, &items, &[0, 1], Transform { pivot: (33.0, 33.0), scale: 10.0, rotate_deg: 0.0 });
    let size = |i: usize| match &big.elements[i].el {
        Element::Text(te) => (te.runs[0].size, te.y),
        _ => panic!(),
    };
    assert_eq!(size(0), (1000.0, -20.0));
    assert_eq!(size(1), (6.0, 20.0));
}

// ---------- poravnava, razporejanje, velikost ----------

#[test]
fn align_to_selection_or_to_label() {
    let t = three();
    let items = draw(&t).items;
    let mut a = t.clone();
    ops::align_set(&mut a, &items, &[0, 1, 2], Edge::Left, AlignTo::Selection);
    for (i, w) in [4.0, 6.0, 10.0].into_iter().enumerate() {
        near(sq(&a, i)[0] - w / 2.0, -17.0);
    }
    let mut b = t.clone();
    ops::align_set(&mut b, &items, &[0, 1], Edge::Top, AlignTo::Label);
    // varni rob okrogle nalepke 60 mm je 26,5 mm od sredine
    near(sq(&b, 0)[1] - 2.0, -26.5);
    near(sq(&b, 1)[1] - 4.0, -26.5);
    near(sq(&b, 2)[1], 6.0);
    // skupina se poravna kot ena: člana ohranita medsebojno lego
    let mut g = t.clone();
    ops::group(&mut g, &[0, 1]);
    ops::align_set(&mut g, &items, &[0, 1, 2], Edge::Bottom, AlignTo::Selection);
    near(sq(&g, 1)[1] - sq(&g, 0)[1], 5.0);
    near(sq(&g, 1)[1] + 4.0, 7.0);
}

#[test]
fn distribute_makes_equal_gaps_and_needs_three() {
    let t = doc(round(), vec![square(-20.0, 0.0, 4.0, 4.0), square(-14.0, 3.0, 6.0, 4.0), square(20.0, -3.0, 8.0, 4.0)]);
    let items = draw(&t).items;
    let mut d = t.clone();
    ops::distribute(&mut d, &items, &[0, 1, 2], Axis::Horizontal);
    let (a, b, c) = (sq(&d, 0), sq(&d, 1), sq(&d, 2));
    near((b[0] - 3.0) - (a[0] + 2.0), (c[0] - 4.0) - (b[0] + 3.0));
    near_all(a, sq(&t, 0));
    near_all(c, sq(&t, 2));
    near(b[1], 3.0);
    let mut two = t.clone();
    ops::distribute(&mut two, &items, &[0, 1], Axis::Vertical);
    assert_eq!(two, t);
}

#[test]
fn same_size_takes_the_largest() {
    let mut t = three();
    ops::same_size(&mut t, &[0, 1, 2], SameSize::Width);
    assert_eq!([sq(&t, 0)[2], sq(&t, 1)[2], sq(&t, 2)[2]], [10.0; 3]);
    assert_eq!(sq(&t, 0)[3], 4.0);
    ops::same_size(&mut t, &[0, 1], SameSize::Both);
    assert_eq!((sq(&t, 0)[3], sq(&t, 1)[3], sq(&t, 2)[3]), (8.0, 8.0, 2.0));
}

// ---------- vodila ----------

#[test]
fn guides_snap_to_other_elements_and_to_the_label_edge() {
    let t = doc(rect(), vec![square(-10.0, 0.0, 10.0, 10.0), square(20.0, 0.0, 6.0, 6.0)]);
    let items = draw(&t).items;
    let (xs, ys) = ops::guide_lines(&t, &items, &[1], false);
    // stran 84 x 44 mm: rez od 2 do 82, levi lik od 27 do 37
    for x in [2.0, 82.0, 42.0, 27.0, 32.0, 37.0] {
        assert!(xs.iter().any(|v| (v - x).abs() < 1e-6), "{x}: {xs:?}");
    }
    let moving = Rect { x0: 37.3, y0: 2.4, x1: 43.3, y1: 8.4 };
    let (dx, dy, guides) = ops::snap_rect(moving, &xs, &ys, 0.5);
    near(dx, -0.3);
    near(dy, -0.4);
    assert_eq!(guides, [Guide::V(37.0), Guide::H(2.0)]);
}

#[test]
fn measures_give_the_distance_to_the_nearest_neighbour_or_edge() {
    let label = Rect { x0: 0.0, y0: 0.0, x1: 100.0, y1: 50.0 };
    let others = [Rect { x0: 10.0, y0: 20.0, x1: 20.0, y1: 30.0 }, Rect { x0: 5.0, y0: 40.0, x1: 8.0, y1: 45.0 }];
    let moving = Rect { x0: 32.0, y0: 22.0, x1: 42.0, y1: 28.0 };
    let mm: Vec<f64> = ops::measures(moving, &others, label).iter().map(|m| m.mm).collect();
    // levo sosed, desno, zgoraj in spodaj rob nalepke
    assert_eq!(mm, [12.0, 58.0, 22.0, 22.0]);
}

#[test]
fn resizing_snaps_only_the_dragged_edges() {
    let r = Rect { x0: 10.0, y0: 10.0, x1: 20.0, y1: 20.0 };
    let (dx, dy, guides) = ops::snap_edges(r, Handle::E, (4.8, 3.0), &[25.0, 10.2], &[23.1], 0.4);
    assert_eq!((dx, dy), (5.0, 3.0));
    assert_eq!(guides, [Guide::V(25.0)]);
    let (dx, _, _) = ops::snap_edges(r, Handle::W, (0.1, 0.0), &[25.0, 10.2], &[], 0.4);
    near(dx, 0.2);
}

// ---------- vrstni red ----------

#[test]
fn layers_are_reordered_as_a_block() {
    let widths = |t: &Template| (0..t.elements.len()).map(|i| sq(t, i)[2] as u32).collect::<Vec<_>>();
    let start = doc(round(), (1..=5).map(|w| square(0.0, 0.0, w as f64, 1.0)).collect());
    let mut t = start.clone();
    assert_eq!(ops::reorder_set(&mut t, &[0, 2], 5), [3, 4]);
    assert_eq!(widths(&t), [2, 4, 5, 1, 3]);
    let mut t = start.clone();
    assert_eq!(ops::reorder_set(&mut t, &[3], 0), [0]);
    assert_eq!(widths(&t), [4, 1, 2, 3, 5]);
    // na lastno mesto se nič ne spremeni
    let mut t = start.clone();
    ops::reorder_set(&mut t, &[1, 2], 2);
    assert_eq!(t, start);
}

// ---------- pero in točke ----------

fn triangle() -> PathEdit {
    let mut p = PathEdit::default();
    for q in [(20.0, 20.0), (40.0, 20.0), (30.0, 35.0)] {
        p.add(q);
    }
    p
}

#[test]
fn pen_points_and_handles() {
    let mut p = triangle();
    p.drag_out(1, (45.0, 22.0));
    assert_eq!((p.nodes[1].hout, p.nodes[1].hin), (Some([45.0, 22.0]), Some([35.0, 18.0])));
    p.move_node(1, (41.0, 21.0));
    assert_eq!((p.nodes[1].hout, p.nodes[1].hin), (Some([46.0, 23.0]), Some([36.0, 19.0])));
    // gladko: nasprotna ročica ostane v isti smeri in enako dolga
    let len = 5f64.hypot(2.0);
    p.move_handle(1, Side::Out, (41.0, 31.0), true);
    let hin = p.nodes[1].hin.unwrap();
    near(hin[0], 41.0);
    near(hin[1], 21.0 - len);
    p.move_handle(1, Side::Out, (50.0, 21.0), false);
    near(p.nodes[1].hin.unwrap()[1], 21.0 - len);
    p.toggle_smooth(1);
    assert_eq!((p.nodes[1].hin, p.nodes[1].hout), (None, None));
    p.toggle_smooth(1);
    assert!(p.nodes[1].hin.is_some() && p.nodes[1].hout.is_some());
    assert!(p.remove(1));
    assert!(!p.remove(0), "dve točki morata ostati");
    assert_eq!(p.nodes.len(), 2);
    p.add((f64::NAN, 0.0));
    assert_eq!(p.nodes.len(), 2);
}

#[test]
fn a_point_added_on_a_segment_does_not_change_the_shape() {
    let mut p = triangle();
    assert_eq!(p.insert_at((30.0, 20.2), 0.5), Some(1));
    near(p.nodes[1].x, 30.0);
    near(p.nodes[1].y, 20.0);
    assert_eq!(p.insert_at((0.0, 0.0), 0.5), None);
    let mut c = triangle();
    c.drag_out(0, (26.0, 10.0));
    let before = c.flatten();
    let mid = before[12];
    assert_eq!(c.insert_at(mid, 0.5), Some(1));
    for q in before {
        let d = c.flatten().iter().map(|a| (a.0 - q.0).hypot(a.1 - q.1)).fold(f64::INFINITY, f64::min);
        assert!(d < 0.6, "{q:?}: {d}");
    }
}

#[test]
fn a_drawn_path_stays_where_it_was_drawn() {
    for shape in [rect(), round(), amphora()] {
        let mut t = doc(shape.clone(), Vec::new());
        let (cx, cy) = ops::Frame::new(&shape).centre();
        let mut drawn = PathEdit::default();
        for (dx, dy) in [(-18.0, -6.0), (6.0, -8.0), (15.0, 7.0), (-4.0, 9.0)] {
            drawn.add((cx + dx, cy + dy));
        }
        drawn.drag_out(1, (cx + 12.0, cy - 8.0));
        drawn.closed = true;
        let i = ops::new_path(&mut t, &drawn, "#000000").unwrap();
        let g = draw(&t).items[i].unwrap();
        let back = ops::path_of(&t, i, &g).unwrap();
        assert!(back.closed);
        for (a, b) in drawn.nodes.iter().zip(&back.nodes) {
            assert!((a.x - b.x).hypot(a.y - b.y) < 0.02, "{shape:?}: {a:?} {b:?}");
        }
        assert!(matches!(&t.elements[i].el, Element::Path { fill: Some(_), stroke: None, .. }));

        // premik ene točke pusti druge na miru, tudi pri zasukanem liku
        ops::rotate_layer(&mut t, i, None, 30.0, false);
        let g = draw(&t).items[i].unwrap();
        let mut edit = ops::path_of(&t, i, &g).unwrap();
        let fixed: Vec<Node> = edit.nodes.clone();
        edit.move_node(2, (cx + 17.0, cy + 10.0));
        assert!(ops::write_path(&mut t, i, &g, &edit));
        let g = draw(&t).items[i].unwrap();
        let after = ops::path_of(&t, i, &g).unwrap();
        near(after.nodes[2].x, cx + 17.0);
        near(after.nodes[2].y, cy + 10.0);
        for k in [0, 1, 3] {
            assert!((after.nodes[k].x - fixed[k].x).hypot(after.nodes[k].y - fixed[k].y) < 0.03, "{shape:?} {k}");
        }
    }
    let mut t = doc(rect(), Vec::new());
    let mut one = PathEdit::default();
    one.add((1.0, 1.0));
    assert_eq!(ops::new_path(&mut t, &one, "#000000"), None);
}

#[test]
fn an_open_drawn_path_has_only_a_stroke() {
    let mut t = doc(rect(), Vec::new());
    let mut p = triangle();
    p.closed = false;
    let i = ops::new_path(&mut t, &p, "#123456").unwrap();
    assert!(matches!(&t.elements[i].el, Element::Path { closed: false, fill: None, stroke: Some(c), stroke_width, .. } if c == "#123456" && *stroke_width > 0.0));
}

#[test]
fn heart_is_symmetric_with_a_notch_and_a_tip() {
    let mut t = doc(rect(), Vec::new());
    add_layer(&mut t, &NewLayer::Path(Preset::Heart));
    let Element::Path { points, .. } = &t.elements[0].el else { panic!() };
    let (notch, left, tip, right) = (points[0], points[1], points[2], points[3]);
    near(notch.x, 0.0);
    near(tip.x, 0.0);
    near(left.x, -right.x);
    near(left.y, right.y);
    near(tip.y, 0.5);
    assert!(notch.y > -0.45, "zareza je nižje od vrha kril");
}

// ---------- slike, pisave, značke ----------

#[test]
fn asset_usage_is_listed_and_guards_deletion() {
    let mut a = doc(round(), vec![image("cebela.png"), text(0.0, 0.0, "x", 3.0)]);
    a.name = "Prvi".into();
    let mut b = doc(round(), vec![image("/pot/do/cebela.png")]);
    b.name = "Drugi".into();
    let c = doc(round(), vec![image("drugo.png")]);
    let users = ops::used_by([&a, &b, &c, &a], |t| ops::uses_image(t, "cebela.png"));
    assert_eq!(users, ["Prvi", "Drugi"]);
    assert_eq!(ops::used_by([&a, &b], |t| ops::uses_font(t, "barlow")), ["Prvi"]);
    let warning = ops::delete_warning(&users).unwrap();
    assert!(warning.contains("Prvi, Drugi"), "{warning}");
    assert_eq!(ops::delete_warning(&[]), None);
    assert!(ops::repoint_image(&mut b, "cebela.png", "nova.svg"));
    assert!(ops::uses_image(&b, "nova.svg") && !ops::uses_image(&b, "cebela.png"));
    assert!(!ops::repoint_image(&mut b, "cebela.png", "nova.svg"));
}

#[test]
fn badges_mark_small_text_and_elements_over_the_edge() {
    let mut t = doc(rect(), vec![text(0.0, 0.0, "drobno", 1.2), square(39.0, 0.0, 6.0, 4.0), square(0.0, 8.0, 10.0, 4.0), text(0.0, -8.0, "veliko", 5.0)]);
    let badges = |t: &Template| ops::badges(t, &draw(t).items, &Fields::reference().values());
    let found = badges(&t);
    assert_eq!(found.iter().map(|b| b.0).collect::<Vec<_>>(), [0, 1]);
    assert!(matches!(found[0].1, Badge::SmallText(mm) if (mm - 1.2).abs() < 1e-6));
    assert_eq!(found[1].1, Badge::Outside);
    t.elements[0].visible = false;
    assert_eq!(badges(&t).len(), 1);
    // na okrogli nalepki šteje krog, ne okvir strani
    let r = doc(round(), vec![square(20.0, 20.0, 6.0, 6.0), square(0.0, 0.0, 40.0, 40.0)]);
    assert_eq!(badges(&r), [(0, Badge::Outside)]);
}

#[test]
fn a_background_over_the_edge_has_no_badge() {
    let marked = |shape: Shape, el: Element| {
        let t = doc(shape, vec![el]);
        !ops::badges(&t, &draw(&t).items, &Fields::reference().values()).is_empty()
    };
    let circle = |x: f64, rx: f64| Element::EllipseShape { x, y: 0.0, rx, ry: rx, rotation: 0.0, fill: Some("#ffcc00".into()), stroke: None, stroke_width: 0.0 };
    let empty = |mut el: Element| {
        if let Element::RectShape { fill, stroke, stroke_width, .. } = &mut el {
            (*fill, *stroke, *stroke_width) = (None, Some("#000000".into()), 0.5);
        }
        el
    };
    // čez vso nalepko, tudi zamaknjeno, in pas od roba do roba
    for shape in [rect(), round()] {
        assert!(!marked(shape.clone(), square(0.0, 0.0, 200.0, 200.0)));
        assert!(!marked(shape.clone(), square(90.0, 0.0, 200.0, 200.0)));
        assert!(!marked(shape.clone(), square(0.0, 10.0, 200.0, 8.0)));
        assert!(!marked(shape.clone(), circle(0.0, 100.0)));
        // okvir brez polnila ni ozadje: črta bi bila odrezana
        assert!(marked(shape.clone(), empty(square(0.0, 0.0, 200.0, 200.0))));
        // ob nalepki in majhen lik čez rob
        assert!(marked(shape.clone(), square(300.0, 0.0, 200.0, 200.0)));
        assert!(marked(shape, circle(39.0, 6.0)));
    }
    // kvadrat, ki na okrogli nalepki gleda čez samo z vogali
    let Shape::Round { diameter, .. } = round() else { panic!() };
    assert!(!marked(round(), square(0.0, 0.0, diameter * 0.8, diameter * 0.8)));
    // več barvnih polj skupaj je ozadje, enako velika slika pa je lahko logotip
    assert!(!marked(round(), square(-20.0, -20.0, 30.0, 30.0)));
    let mut logo = image("slika:medved-z-medom");
    if let Element::Image { x, y, w, h, .. } = &mut logo {
        (*x, *y, *w, *h) = (-20.0, -20.0, 30.0, 30.0);
    }
    assert!(marked(round(), logo));
    // krog v okrogli nalepki: čez rob gledajo samo vogali pravokotnika okrog njega
    let line = |rx: f64| Element::EllipseShape { x: 0.0, y: 0.0, rx, ry: rx, rotation: 0.0, fill: None, stroke: Some("#000000".into()), stroke_width: 0.3 };
    assert!(!marked(round(), line(28.0)) && marked(round(), line(32.0)));
    // besedilo čez rob je vedno napaka
    assert!(marked(rect(), text(39.0, 0.0, "predolgo besedilo", 5.0)));
}

// ---------- slog in barve ----------

#[test]
fn text_style_is_copied_without_content_or_position() {
    let mut t = doc(round(), vec![text(1.0, 2.0, "izvor", 5.0), text(3.0, 4.0, "cilj", 3.0), square(0.0, 0.0, 4.0, 4.0)]);
    if let Element::Text(te) = &mut t.elements[0].el {
        te.stroke = Some("#FFFFFF".into());
        te.stroke_width = 0.3;
        te.runs[0].color = "#AB0000".into();
    }
    let style = ops::TextStyle::of(&t.elements[0]).unwrap();
    assert_eq!(ops::TextStyle::of(&t.elements[2]), None);
    assert_eq!(ops::apply_style(&mut t, &[1, 2], &style), 1);
    let Element::Text(te) = &t.elements[1].el else { panic!() };
    assert_eq!((te.runs[0].text.as_str(), te.runs[0].size, te.runs[0].color.as_str(), te.x, te.y), ("cilj", 5.0, "#AB0000", 3.0, 4.0));
    assert_eq!((te.stroke.as_deref(), te.stroke_width), (Some("#FFFFFF"), 0.3));
}

#[test]
fn document_and_recent_colours() {
    let t = doc(round(), vec![square(0.0, 0.0, 4.0, 4.0), text(0.0, 0.0, "a", 3.0)]);
    assert_eq!(ops::used_colors(&t), ["#FF0000", "#112233", "#000000", "#FFFFFF"]);
    let mut list = Vec::new();
    for c in ["#111111", "abc", "#111111", "ni barva"] {
        ops::push_recent(&mut list, c);
    }
    assert_eq!(list, ["#111111", "#AABBCC"]);
    for i in 0..20 {
        ops::push_recent(&mut list, &format!("#0000{i:02}"));
    }
    assert_eq!((list.len(), list[0].as_str()), (ops::MAX_RECENT_COLORS, "#000019"));
}

#[test]
fn eyedropper_reads_the_colour_under_the_pointer() {
    let r = draw(&doc(rect(), vec![square(0.0, 0.0, 10.0, 10.0)]));
    assert_eq!(ops::color_at(&r, (42.0, 22.0)).as_deref(), Some("#FF0000"));
    assert_eq!(ops::color_at(&r, (5.0, 5.0)), None, "prosojno");
    assert_eq!(ops::color_at(&r, (-1.0, 5.0)), None);
    assert_eq!(ops::color_at(&r, (500.0, 5.0)), None);
}

#[test]
fn shortcut_sheet_lists_the_new_keys() {
    let keys: Vec<&str> = SHORTCUTS.iter().map(|s| s.0).collect();
    for k in ["Ctrl+G", "Ctrl+D", "Ctrl+]", "Ctrl+A", "Ctrl+0", "F1", "Delete", "Ctrl+Alt+C"] {
        assert!(keys.iter().any(|s| s.contains(k)), "{k}");
    }
}

// ---------- okno brez zaslona ----------

struct Temp(PathBuf);

impl Temp {
    fn new() -> Temp {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("medene-pro-editor-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Urejevalnik v egui brez okna: dogodki miške in tipk, slika se ne nariše na zaslon.
struct Window {
    ctx: egui::Context,
    screen: EditorScreen,
    s: Session,
    time: f64,
    _tmp: Temp,
}

impl Window {
    fn new(t: Template) -> Window {
        let tmp = Temp::new();
        let store = Store::new(&tmp.0);
        let id = store.save_template("Preizkus", &t).unwrap();
        let mut s = Session::new(store);
        s.open_design(&id).unwrap();
        let ctx = egui::Context::default();
        theme::setup(&ctx);
        let mut w = Window { ctx, screen: EditorScreen::new(), s, time: 0.0, _tmp: tmp };
        for _ in 0..3 {
            w.frame(vec![], Modifiers::NONE);
        }
        w
    }
    fn frame(&mut self, events: Vec<Event>, modifiers: Modifiers) {
        self.time += 0.1;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1360.0, 860.0))),
            time: Some(self.time),
            focused: true,
            modifiers,
            events,
            ..Default::default()
        };
        let (screen, s) = (&mut self.screen, &mut self.s);
        let _ = self.ctx.run(input, |ctx| {
            screen.ui(ctx, s);
        });
    }
    /// Točka zaslona za (x, y) mm od sredine pravokotne nalepke 80 x 40.
    fn at(&self, x: f64, y: f64) -> Pos2 {
        self.screen.screen_of((42.0 + x, 22.0 + y))
    }
    fn button(pos: Pos2, pressed: bool, modifiers: Modifiers) -> Event {
        Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers }
    }
    fn drag(&mut self, from: Pos2, to: Pos2, m: Modifiers) {
        self.frame(vec![Event::PointerMoved(from)], m);
        self.frame(vec![Self::button(from, true, m)], m);
        self.frame(vec![Event::PointerMoved(from + (to - from) * 0.5)], m);
        self.frame(vec![Event::PointerMoved(to)], m);
        self.frame(vec![Self::button(to, false, m)], m);
        self.frame(vec![], m);
    }
    fn click(&mut self, at: Pos2, m: Modifiers) {
        self.time += 1.0;
        self.frame(vec![Event::PointerMoved(at)], m);
        self.frame(vec![Self::button(at, true, m)], m);
        self.frame(vec![Self::button(at, false, m)], m);
        self.frame(vec![], m);
    }
    fn key(&mut self, key: Key, m: Modifiers) {
        let e = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: m };
        self.frame(vec![e(true)], m);
        self.frame(vec![e(false)], m);
    }
    fn t(&self) -> &Template {
        &self.s.current.as_ref().unwrap().template
    }
}

fn two_squares() -> Template {
    doc(rect(), vec![square(-20.0, 0.0, 10.0, 10.0), square(15.0, 5.0, 8.0, 6.0)])
}
/// brez lepljenja na vodila, da so premiki natančni
const FREE: Modifiers = Modifiers::ALT;

#[test]
fn window_click_shift_click_and_rubber_band_select() {
    let mut w = Window::new(two_squares());
    w.click(w.at(-20.0, 0.0), Modifiers::NONE);
    assert_eq!(w.screen.selected(), [0]);
    w.click(w.at(15.0, 5.0), Modifiers::SHIFT);
    assert_eq!(w.screen.selected(), [0, 1]);
    w.click(w.at(0.0, -15.0), Modifiers::NONE);
    assert!(w.screen.selected().is_empty());
    w.drag(w.at(-32.0, -12.0), w.at(25.0, 14.0), Modifiers::NONE);
    assert_eq!(w.screen.selected(), [0, 1]);
}

#[test]
fn window_dragging_a_resize_handle_changes_the_size() {
    let mut w = Window::new(two_squares());
    w.click(w.at(-20.0, 0.0), Modifiers::NONE);
    // desni spodnji vogal
    w.drag(w.at(-15.0, 5.0), w.at(-10.0, 9.0), FREE);
    let [x, y, wi, h, _] = sq(w.t(), 0);
    assert!((wi - 15.0).abs() < 0.3 && (h - 14.0).abs() < 0.3, "{wi} x {h}");
    assert!((x - wi / 2.0 + 25.0).abs() < 0.3 && (y - h / 2.0 + 5.0).abs() < 0.3, "nasprotni vogal ostane: {x} {y}");
    w.key(Key::Z, Modifiers::COMMAND);
    near_all(sq(w.t(), 0), sq(&two_squares(), 0));
}

#[test]
fn window_shortcuts_nudge_duplicate_group_order_and_delete() {
    let mut w = Window::new(two_squares());
    w.key(Key::A, Modifiers::COMMAND);
    assert_eq!(w.screen.selected(), [0, 1]);
    w.key(Key::ArrowRight, Modifiers::NONE);
    w.key(Key::ArrowDown, Modifiers::SHIFT);
    near(sq(w.t(), 0)[0], -19.9);
    near(sq(w.t(), 1)[1], 6.0);
    w.key(Key::G, Modifiers::COMMAND);
    assert!(w.t().elements[0].group != 0 && w.t().elements[0].group == w.t().elements[1].group);
    w.key(Key::D, Modifiers::COMMAND);
    assert_eq!((w.t().elements.len(), w.screen.selected().len()), (4, 2));
    w.key(Key::OpenBracket, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(w.screen.selected(), [0, 1]);
    w.key(Key::CloseBracket, Modifiers::COMMAND);
    assert_eq!(w.screen.selected(), [1, 2]);
    w.key(Key::G, Modifiers::COMMAND | Modifiers::SHIFT);
    assert!(w.screen.selected().iter().all(|&i| w.t().elements[i].group == 0));
    w.key(Key::Delete, Modifiers::NONE);
    assert_eq!(w.t().elements.len(), 2);
}

#[test]
fn window_a_group_drags_and_rotates_as_one() {
    let mut start = two_squares();
    ops::group(&mut start, &[0, 1]);
    let mut w = Window::new(start);
    w.click(w.at(-20.0, 0.0), Modifiers::NONE);
    assert_eq!(w.screen.selected(), [0, 1]);
    w.drag(w.at(-20.0, 0.0), w.at(-17.0, 2.0), FREE);
    assert!((sq(w.t(), 1)[0] - 18.0).abs() < 0.3 && (sq(w.t(), 1)[1] - 7.0).abs() < 0.3, "{:?}", sq(w.t(), 1));
}

#[test]
fn window_pen_draws_a_path_and_escape_cancels() {
    let mut w = Window::new(doc(rect(), Vec::new()));
    w.key(Key::P, Modifiers::NONE);
    for p in [(-10.0, -5.0), (10.0, -5.0), (0.0, 8.0), (-10.0, -5.0)] {
        w.click(w.at(p.0, p.1), Modifiers::NONE);
    }
    assert!(matches!(&w.t().elements[0].el, Element::Path { closed: true, points, .. } if points.len() == 3), "{:?}", w.t().elements);
    w.key(Key::P, Modifiers::NONE);
    w.click(w.at(-10.0, -5.0), Modifiers::NONE);
    w.click(w.at(10.0, -5.0), Modifiers::NONE);
    w.key(Key::Escape, Modifiers::NONE);
    assert_eq!(w.t().elements.len(), 1);
    w.key(Key::P, Modifiers::NONE);
    w.click(w.at(-10.0, 10.0), Modifiers::NONE);
    w.drag(w.at(10.0, 10.0), w.at(14.0, 6.0), Modifiers::NONE);
    w.key(Key::Enter, Modifiers::NONE);
    assert!(matches!(&w.t().elements[1].el, Element::Path { closed: false, points, .. } if points.len() == 2 && points[1].hout.is_some()));
}

#[test]
fn window_style_shortcuts_move_the_style_between_texts() {
    let mut w = Window::new(doc(rect(), vec![text(-15.0, 0.0, "AAAA", 6.0), text(15.0, 0.0, "BBBB", 3.0)]));
    let alt = Modifiers::COMMAND | Modifiers::ALT;
    w.click(w.at(-15.0, -2.0), Modifiers::NONE);
    w.frame(vec![Event::Copy], alt);
    w.click(w.at(15.0, -1.0), Modifiers::NONE);
    assert_eq!(w.screen.selected(), [1]);
    w.frame(vec![Event::Paste("medene-nalepke: slog besedila".into())], alt);
    assert_eq!(w.t().elements.len(), 2);
    let Element::Text(te) = &w.t().elements[1].el else { panic!() };
    assert_eq!((te.runs[0].size, te.runs[0].text.as_str()), (6.0, "BBBB"));
}

#[test]
fn window_preview_ignores_clicks_and_f1_blocks_shortcuts() {
    let mut w = Window::new(two_squares());
    w.key(Key::O, Modifiers::NONE);
    w.click(w.at(-20.0, 0.0), Modifiers::NONE);
    assert!(w.screen.selected().is_empty());
    w.key(Key::O, Modifiers::NONE);
    w.key(Key::F1, Modifiers::NONE);
    w.frame(vec![], Modifiers::NONE);
    w.key(Key::A, Modifiers::COMMAND);
    assert!(w.screen.selected().is_empty(), "med odprtim oknom bližnjice mirujejo");
    w.key(Key::Escape, Modifiers::NONE);
    w.frame(vec![], Modifiers::NONE);
    w.key(Key::A, Modifiers::COMMAND);
    assert_eq!(w.screen.selected(), [0, 1]);
}

#[test]
fn window_every_shape_and_new_layer_draws_without_panic() {
    for shape in [round(), rect(), amphora()] {
        let mut t = doc(shape, Vec::new());
        add_layer(&mut t, &NewLayer::Path(Preset::Heart));
        add_layer(&mut t, &NewLayer::Text);
        let mut w = Window::new(t);
        w.key(Key::A, Modifiers::COMMAND);
        w.frame(vec![], Modifiers::NONE);
        w.key(Key::Escape, Modifiers::NONE);
    }
}
