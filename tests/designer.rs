//! Jedro oblikovalnika: plasti, nove oblike in elementi, predpone, lege plasti, pole, tisk, pisave,
//! knjižnica vsebin in nezaupljive datoteke. Vsak test z datotekami dela v svoji začasni mapi.
use medene_nalepke::config::{Config, Record, Store, MAX_RECENT};
use medene_nalepke::model::{template_missing, Fields};
use medene_nalepke::render::{render, Geom, Options, Rendered, Values};
use medene_nalepke::sheet::{self, compose_svg, Calibration, Job, LabelShape, RenderedSlot, SheetDef, SlotContent};
use medene_nalepke::template::{builtin, Align, Element, Layer, Place, RunDef, Shape, Template, TextEl, BUILTIN};
use medene_nalepke::{fonts, output, text};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use tiny_skia::Pixmap;

const RECT: &str = include_str!("fixtures/pravokotna.toml");
const OVAL: &str = include_str!("fixtures/ovalna.toml");

struct Temp(PathBuf);

impl Temp {
    fn new() -> Temp {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("medene-designer-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&p).unwrap();
        Temp(p)
    }
    fn store(&self) -> Store {
        Store::new(self.0.join("nastavitve"))
    }
    fn write(&self, name: &str, data: &[u8]) -> PathBuf {
        let p = self.0.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, data).unwrap();
        p
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn root(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

fn values() -> Values {
    Fields::reference().values()
}

fn options() -> Options {
    Options { assets_dir: Some(root("tests/fixtures/slike")), ..Default::default() }
}

fn design(shape: Shape, elements: Vec<Element>) -> Template {
    Template { name: "Preizkus".into(), description: String::new(), shape, overprint: None, elements: elements.into_iter().map(Layer::from).collect(), references: Vec::new() }
}

fn round60() -> Shape {
    Shape::Round { diameter: 60.0, bleed: 3.0, inner_r: 0.0, open_deg: 0.0, low_r: 0.0 }
}

fn run(text: &str, size: f64) -> RunDef {
    RunDef { text: text.into(), font: "barlow".into(), weight: 700, italic: false, size, tracking: 0.0, color: "#000000".into() }
}

fn sheet_by_id(id: &str) -> SheetDef {
    sheet::builtin_sheets().into_iter().find(|s| s.id == id).unwrap()
}

// ---------- predloge in plasti ----------

/// Zapis iz prve različice: `opacity` notranje črte ostane elementu, v programu narisan logotip odpade.
#[test]
fn v1_templates_load_unchanged() {
    // predloge brez lastnosti plasti dobijo privzete
    for id in ["klasicna-okrogla-60", "klasicna-amfora"] {
        let t = builtin(id).unwrap();
        assert!(t.elements.iter().all(|l| l.visible && !l.locked && l.opacity == 1.0 && l.name.is_empty()), "{id}");
    }
    let v1 = r##"
name = "Moja"
[shape]
kind = "round"
diameter = 60.0
bleed = 3.0
inner_r = 21.6
[[element]]
type = "inner_line"
color = "#A50F0F"
width = 0.3
opacity = 0.5
[[element]]
type = "logo"
kind = "ee"
y = -15.4
size = 6
name = "MOJE PODJETJE"
colors = ["#FFD000"]
box_w = 30.0
box_h = 13.5
[[element]]
type = "dots"
color = "#FFC400"
dot_r = 0.3
r = 28.0
count = 72
"##;
    let t = Template::from_toml(v1).unwrap();
    assert!(matches!(&t.elements[0].el, Element::InnerLine { opacity, .. } if *opacity == 0.5));
    assert_eq!(t.elements.len(), 2);
    assert!(matches!(&t.elements[1].el, Element::Dots { count: 72, .. }));
    assert_eq!((t.elements[0].opacity, t.elements[1].name.as_str()), (1.0, ""));
    // druge neznane vrste elementov so še vedno napaka
    assert!(Template::from_toml(&v1.replace("\"dots\"", "\"neznano\"")).is_err());
}

#[test]
fn layers_round_trip_with_every_element() {
    for text in [RECT, OVAL] {
        let mut t = Template::from_toml(text).unwrap();
        for (i, l) in t.elements.iter_mut().enumerate() {
            l.name = format!("Plast \"{i}\"");
            l.locked = i % 2 == 0;
            l.visible = i % 3 != 0;
            l.opacity = 0.25;
        }
        assert_eq!(Template::from_toml(&t.to_toml()).unwrap(), t);
    }
    // prosojnost plasti in prosojnost notranje črte se ne pomešata
    let mut t = builtin("klasicna-okrogla-60").unwrap();
    let i = t.elements.iter().position(|l| matches!(l.el, Element::InnerLine { .. })).unwrap();
    t.elements[i].opacity = 0.7;
    if let Element::InnerLine { opacity, .. } = &mut t.elements[i].el {
        *opacity = 0.4;
    }
    let again = Template::from_toml(&t.to_toml()).unwrap();
    assert_eq!(again, t);
    assert!(matches!(&again.elements[i].el, Element::InnerLine { opacity, .. } if *opacity == 0.4));
}

#[test]
fn layer_names_have_slovenian_defaults() {
    let text = TextEl { runs: vec![run("GOZDNI ", 3.0), run("MED", 3.0)], ..Default::default() };
    let mut l = Layer::from(Element::Text(text));
    assert_eq!(l.display_name(), "Besedilo: GOZDNI MED");
    l.name = " Naslov ".into();
    assert_eq!(l.display_name(), "Naslov");
    let t = Template::from_toml(OVAL).unwrap();
    let names: Vec<String> = t.elements.iter().map(|l| l.display_name()).collect();
    assert_eq!(names[1], "Satovje");
    assert!(names.contains(&"Slika".to_string()) && names.contains(&"Elipsa".to_string()));
}

#[test]
fn hidden_and_transparent_layers() {
    let mut t = builtin("klasicna-pravokotna").unwrap();
    let full = render(&t, &values(), &options());
    assert_eq!(full.items.len(), t.elements.len());
    assert!(full.items.iter().all(|g| g.is_some()));
    let lot = t.elements.iter().position(|l| matches!(&l.el, Element::Text(e) if e.id == "poreklo")).unwrap();
    t.elements[lot].visible = false;
    let hidden = render(&t, &values(), &options());
    assert_eq!(hidden.items[lot], None);
    assert!(hidden.body.len() < full.body.len());
    // podatek na skriti plasti ni natisnjen, zato šteje kot manjkajoč
    assert_eq!(template_missing(&t), vec!["država porekla", "lot"]);
    // skrito predolgo besedilo ne daje opozoril
    if let Element::Text(e) = &mut t.elements[lot].el {
        e.runs[0].text = "zelo dolgo besedilo ".repeat(20);
    }
    assert!(render(&t, &values(), &options()).warnings.is_empty());

    // prosojnost 0,5 na črnem pravokotniku da srednje sivo
    let black = Element::RectShape { x: 0.0, y: 0.0, w: 10.0, h: 10.0, corner_r: 0.0, rotation: 0.0, fill: Some("#000000".into()), stroke: None, stroke_width: 0.0 };
    let mut t = design(round60(), vec![black]);
    t.elements[0].opacity = 0.5;
    let pm = output::rasterize(&render(&t, &values(), &options()).svg(false), 2.0, true).unwrap();
    let px = pm.pixel(66, 66).unwrap();
    assert!((126..=129).contains(&px.red()), "{px:?}");
}

// ---------- izris: predpone ----------

#[test]
fn id_prefix_does_not_change_the_picture() {
    for (id, _) in BUILTIN {
        let t = builtin(id).unwrap();
        let picture = |id_prefix: &str| {
            let o = Options { id_prefix: id_prefix.into(), ..Default::default() };
            output::rasterize(&render(&t, &values(), &o).svg(false), 6.0, true).unwrap()
        };
        assert!(picture("") == picture("a_"), "{id}");
    }
}

/// Vsi `id` in sklici nanje v telesu nalepke.
fn ids(body: &str) -> (Vec<&str>, Vec<&str>) {
    let after = |mark: &str, end: char| -> Vec<&str> { body.split(mark).skip(1).map(|s| s.split(end).next().unwrap()).collect() };
    let mut refs = after("url(#", ')');
    refs.extend(after("href=\"#", '"'));
    (after(" id=\"", '"'), refs)
}

#[test]
fn every_id_and_reference_is_prefixed() {
    let mut all: Vec<Template> = BUILTIN.iter().map(|(id, _)| builtin(id).unwrap()).collect();
    all.push(Template::from_toml(RECT).unwrap());
    all.push(Template::from_toml(OVAL).unwrap());
    for mut t in all {
        // podvojena plast s prelivom ne sme podvojiti oznake
        let copy = t.elements[0].clone();
        t.elements.insert(1, copy);
        let r = render(&t, &values(), &Options { id_prefix: "a_".into(), ..options() });
        let (defined, used) = ids(&r.body);
        assert!(!defined.is_empty() && !used.is_empty(), "{}", t.name);
        assert!(defined.iter().chain(&used).all(|i| i.starts_with("a_")), "{}: {defined:?} {used:?}", t.name);
        assert!(used.iter().all(|u| defined.contains(u)), "{}: {defined:?} {used:?}", t.name);
        let unique: std::collections::BTreeSet<_> = defined.iter().collect();
        assert_eq!(unique.len(), defined.len(), "{}: {defined:?}", t.name);
    }
    // predpona ne more vstaviti tujega SVG
    let r = render(&builtin("klasicna-okrogla-60").unwrap(), &values(), &Options { id_prefix: "x\"/><b".into(), ..options() });
    assert!(r.body.contains("id=\"xbinner\""));
}

/// Piksli pravokotnika (mm) na strani.
fn area(pm: &Pixmap, k: f64, x: f64, y: f64, w: f64, h: f64) -> Vec<tiny_skia::PremultipliedColorU8> {
    let p = |v: f64| (v * k).round() as u32;
    (p(y)..p(y + h)).flat_map(|j| (p(x)..p(x + w)).map(move |i| (i, j))).map(|(i, j)| pm.pixel(i, j).unwrap()).collect()
}

#[test]
fn different_labels_on_one_page_look_like_each_alone() {
    let k = 4.0;
    let sh = sheet_by_id("L7104REV");
    // nazivne mere so cela števila, zato piksli sovpadejo
    let cal = sh.nominal.clone();
    let make = |dark: bool, prefix: &str| {
        let mut t = builtin("klasicna-okrogla-60").unwrap();
        if dark {
            // drug preliv z istim imenom oznake
            t.elements[0].el = Element::Background { color: "#2A1A0C".into(), stops: vec![] };
            if let Element::Field { stops, .. } = &mut t.elements[1].el {
                stops[0].color = "#FFFFFF".into();
            }
        }
        render(&t, &values(), &Options { id_prefix: prefix.into(), ..options() })
    };
    let (a, b) = (make(true, "a_"), make(false, "b_"));
    let slot = |key, rendered| Some(RenderedSlot { key, rendered });
    let page = |slots: &[Option<RenderedSlot>]| output::rasterize(&compose_svg(slots, &sh, &cal, false), k, true).unwrap();
    // mesto 1 = A, mesto 2 = B, mesto 3 prazno, mesto 4 spet A
    let mixed_svg = compose_svg(&[slot(0, &a), slot(1, &b), None, slot(0, &a)], &sh, &cal, false);
    assert_eq!(mixed_svg.matches("<use ").count(), 3);
    assert_eq!(mixed_svg.matches("<g id=\"pola-nalepka-").count(), 2, "enaka vsebina je zapisana enkrat");
    let mixed = output::rasterize(&mixed_svg, k, true).unwrap();
    assert_eq!((mixed.width(), mixed.height()), (840, 1188));
    let (plain_a, plain_b) = (make(true, ""), make(false, ""));
    let only_a = page(&[slot(0, &plain_a), None, None, slot(0, &plain_a)]);
    let only_b = page(&[None, slot(0, &plain_b)]);
    let origins = sh.slot_origins(&cal);
    for (i, alone, r) in [(0, &only_a, &plain_a), (1, &only_b, &plain_b), (3, &only_a, &plain_a)] {
        let (x, y) = origins[i];
        let got = area(&mixed, k, x, y, 60.0, 60.0);
        assert!(got == area(alone, k, x, y, 60.0, 60.0), "mesto {i}");
        // enako kot sama nalepka brez predpone, vstavljena na prazno stran z izrezom iz prve različice
        let bare = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"210mm\" height=\"297mm\" viewBox=\"0 0 210 297\"><defs><clipPath id=\"slot\"><circle cx=\"33\" cy=\"33\" r=\"33\"/></clipPath></defs><g transform=\"translate({},{})\"><g clip-path=\"url(#slot)\">{}</g></g></svg>",
            x - 3.0, y - 3.0, r.body
        );
        let want = output::rasterize(&bare, k, true).unwrap();
        // tudi preliv okrog reza
        assert!(area(&mixed, k, x - 3.0, y - 3.0, 66.0, 66.0) == area(&want, k, x - 3.0, y - 3.0, 66.0, 66.0), "mesto {i}");
    }
    let (x, y) = origins[2];
    assert!(area(&mixed, k, x, y, 60.0, 60.0).iter().all(|p| (p.red(), p.green(), p.blue()) == (255, 255, 255)));
}

// ---------- lege plasti ----------

/// Središča pobarvanih pikslov v mm.
fn painted(r: &Rendered, k: f64) -> Vec<(f64, f64)> {
    let pm = output::rasterize(&r.svg(false), k, false).unwrap();
    let w = pm.width() as usize;
    pm.pixels()
        .iter()
        .enumerate()
        .filter(|(_, p)| p.alpha() >= 128)
        .map(|(i, _)| (((i % w) as f64 + 0.5) / k, ((i / w) as f64 + 0.5) / k))
        .collect()
}

fn range(v: impl Iterator<Item = f64>) -> (f64, f64) {
    v.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)))
}

#[track_caller]
fn near(what: &str, got: (f64, f64), want: (f64, f64), tol: f64) {
    assert!((got.0 - want.0).abs() <= tol && (got.1 - want.1).abs() <= tol, "{what}: narisano {got:?}, lega {want:?}");
}

/// Pobarvani piksli v osi okvira: razpon po širini in višini glede na središče.
fn in_box(px: &[(f64, f64)], cx: f64, cy: f64, rot_deg: f64) -> ((f64, f64), (f64, f64)) {
    let (s, c) = rot_deg.to_radians().sin_cos();
    let local = |&(x, y): &(f64, f64)| ((x - cx) * c + (y - cy) * s, (y - cy) * c - (x - cx) * s);
    (range(px.iter().map(|p| local(p).0)), range(px.iter().map(|p| local(p).1)))
}

#[test]
fn straight_text_geometry_matches_painted_pixels() {
    let shapes = [round60(), Shape::Rect { width: 70.0, height: 60.0, corner_r: 3.0, bleed: 2.0 }, Shape::Ellipse { width: 70.0, height: 60.0, bleed: 1.0 }];
    for shape in shapes {
        for (align, x, y, rotation) in [(Align::Center, 0.0, 0.0, 0.0), (Align::Left, -18.0, 7.0, 0.0), (Align::Right, 15.0, -6.0, 30.0), (Align::Center, 3.0, 4.0, -90.0)] {
            // z zgornjimi in spodnjimi deli črk in brez njih
            for sample in ["HÅg", "xnu"] {
                let t = design(shape.clone(), vec![Element::Text(TextEl { x, y, align, rotation, runs: vec![run(sample, 4.0)], ..Default::default() })]);
                let r = render(&t, &values(), &options());
                let Some(Geom::Box { cx, cy, w, h, rot_deg }) = r.items[0] else { panic!("{:?}", r.items) };
                assert_eq!(rot_deg, rotation);
                let (across, down) = in_box(&painted(&r, 20.0), cx, cy, rot_deg);
                // okvir se tesno prilega črkam: nikjer ni praznega prostora
                near("širina", across, (-w / 2.0, w / 2.0), 0.1);
                near("višina", down, (-h / 2.0, h / 2.0), 0.1);
            }
        }
    }
}

#[test]
fn arc_text_geometry_matches_painted_pixels() {
    for (place, cx, cy, r, center_deg) in [
        (Place::ArcTop, 0.0, 0.0, 22.0, 0.0),
        (Place::ArcTop, -8.0, 5.0, 12.0, 40.0),
        (Place::ArcBottom, 0.0, 0.0, 24.0, 0.0),
        (Place::ArcBottom, 6.0, -4.0, 14.0, -35.0),
    ] {
        // črke brez zaobljenih presežkov, brez šumnikov
        let el = TextEl { place, cx, cy, r, center_deg, runs: vec![run("HEXENTEH", 3.5)], ..Default::default() };
        let out = render(&design(round60(), vec![Element::Text(el)]), &values(), &options());
        let Some(Geom::Arc { cx: gx, cy: gy, r: gr, a0, a1, height, under, bottom }) = out.items[0] else { panic!("{:?}", out.items) };
        assert_eq!((gx, gy, gr), (33.0 + cx, 33.0 + cy, r));
        let base = if place == Place::ArcBottom { 180.0 } else { 0.0 };
        assert!(((a0 + a1) / 2.0 - f64::to_radians(base + center_deg)).abs() < 1e-9);
        let px = painted(&out, 20.0);
        let radii = range(px.iter().map(|(x, y)| (x - gx).hypot(y - gy)));
        assert_eq!(bottom, place == Place::ArcBottom);
        near("polmer", radii, if bottom { (r - height, r + under) } else { (r - under, r + height) }, 0.1);
        // kot glede na sredino besedila, preračunan v mm na osnovnici
        let mid = (a0 + a1) / 2.0;
        let along = range(px.iter().map(|(x, y)| {
            let a = (x - gx).atan2(gy - y) - mid;
            a.sin().atan2(a.cos()) * r
        }));
        let half = (a1 - a0) / 2.0 * r;
        near("razpon", along, (-half, half), 0.3);
    }
}

#[test]
fn shape_geometry_matches_painted_pixels() {
    let red = || Some("#C00000".to_string());
    let elements = [
        Element::RectShape { x: 5.0, y: -8.0, w: 18.0, h: 7.0, corner_r: 0.0, rotation: 25.0, fill: red(), stroke: None, stroke_width: 0.0 },
        Element::EllipseShape { x: -6.0, y: 4.0, rx: 9.0, ry: 4.0, rotation: -50.0, fill: red(), stroke: None, stroke_width: 0.0 },
        Element::LineShape { x1: -12.0, y1: 3.0, x2: 10.0, y2: 12.0, stroke: "#000000".into(), stroke_width: 1.0, dash: None },
        Element::Image { file: "slika.png".into(), x: 7.0, y: 9.0, w: 20.0, h: 20.0, rotation: 90.0 },
    ];
    let amphora = Shape::Amphora { width: 78.0, margin: 1.0 };
    for el in elements {
        for shape in [round60(), amphora.clone()] {
            // pri amfori je y globina od zgornjega roba
            let mut el = el.clone();
            if shape == amphora {
                match &mut el {
                    Element::RectShape { y, .. } | Element::EllipseShape { y, .. } | Element::Image { y, .. } => *y += 22.0,
                    Element::LineShape { y1, y2, .. } => {
                        *y1 += 22.0;
                        *y2 += 22.0;
                    }
                    _ => {}
                }
            }
            let r = render(&design(shape, vec![el.clone()]), &values(), &options());
            assert!(r.problems.is_empty(), "{:?}", r.problems);
            let Some(Geom::Box { cx, cy, w, h, rot_deg }) = r.items[0] else { panic!("{:?}", r.items) };
            let (across, down) = in_box(&painted(&r, 10.0), cx, cy, rot_deg);
            near(&format!("širina {el:?}"), across, (-w / 2.0, w / 2.0), 0.3);
            near(&format!("višina {el:?}"), down, (-h / 2.0, h / 2.0), 0.3);
        }
    }
}

#[test]
fn builtin_decorations_have_geometry() {
    let bee = Element::BeeOutline { color: "#000000".into(), scale: 2.0, x: 4.0, y: -3.0, d: 0.0 };
    let bees = Element::Bees { anchor: "ni".into(), gap: 4.0, y: 2.0, scale: 0.9, trail: true };
    for el in [bee, bees] {
        let r = render(&design(round60(), vec![el]), &values(), &options());
        let Some(Geom::Box { cx, cy, w, h, .. }) = r.items[0] else { panic!("{:?}", r.items) };
        let (across, down) = in_box(&painted(&r, 20.0), cx, cy, 0.0);
        near("širina", across, (-w / 2.0, w / 2.0), 0.35);
        near("višina", down, (-h / 2.0, h / 2.0), 0.35);
    }
    let r = render(&builtin("klasicna-amfora").unwrap(), &values(), &options());
    assert_eq!(r.items[0], Some(Geom::Whole));
    assert!(matches!(r.items[5], Some(Geom::Arc { bottom: false, .. })));
}

// ---------- nove oblike ----------

#[test]
fn rect_and_ellipse_cut_and_bleed() {
    let bg = || Element::Background { color: "#336699".into(), stops: vec![] };
    let rect = Shape::Rect { width: 50.0, height: 30.0, corner_r: 5.0, bleed: 2.0 };
    let oval = Shape::Ellipse { width: 50.0, height: 30.0, bleed: 2.0 };
    for shape in [rect, oval] {
        let r = render(&design(shape.clone(), vec![bg()]), &values(), &options());
        assert_eq!((r.w, r.h), (54.0, 34.0));
        let full = painted(&r, 10.0);
        near("preliv x", range(full.iter().map(|p| p.0)), (0.0, 54.0), 0.11);
        near("preliv y", range(full.iter().map(|p| p.1)), (0.0, 34.0), 0.11);
        let pm = output::rasterize(&r.svg(true), 10.0, false).unwrap();
        let inside = |x: f64, y: f64| pm.pixel((x * 10.0) as u32, (y * 10.0) as u32).unwrap().alpha() == 255;
        // rez je 2 mm od roba strani, vogali so odrezani
        assert!(inside(2.2, 17.0) && !inside(1.8, 17.0) && inside(27.0, 2.2) && !inside(27.0, 1.8), "{shape:?}");
        assert!(!inside(2.5, 2.5));
        let is_rect = matches!(shape, Shape::Rect { .. });
        assert_eq!(inside(4.0, 4.0), is_rect, "{shape:?}");
    }
}

#[test]
fn round_only_decorations_are_ignored_on_other_shapes() {
    let mut t = builtin("klasicna-okrogla-60").unwrap();
    t.shape = Shape::Rect { width: 60.0, height: 60.0, corner_r: 2.0, bleed: 3.0 };
    let r = render(&t, &values(), &options());
    for (l, g) in t.elements.iter().zip(&r.items) {
        let round_only = matches!(l.el, Element::Field { .. } | Element::Dots { .. } | Element::InnerLine { .. });
        assert_eq!(g.is_none(), round_only, "{}", l.display_name());
    }
}

#[test]
fn honeycomb_stays_inside_the_cut() {
    for text in [RECT, OVAL] {
        let mut t = Template::from_toml(text).unwrap();
        t.elements.retain(|l| matches!(l.el, Element::Honeycomb { .. }));
        t.elements[0].opacity = 1.0;
        let r = render(&t, &values(), &options());
        let all = output::rasterize(&r.svg(false), 8.0, false).unwrap();
        let cut = output::rasterize(&r.svg(true), 8.0, false).unwrap();
        let count = |pm: &Pixmap| pm.pixels().iter().filter(|p| p.alpha() > 40).count();
        assert!(count(&cut) > 1000);
        assert!(count(&all) - count(&cut) < count(&cut) / 100, "{} {}", count(&all), count(&cut));
    }
}

#[test]
fn fixtures_render_without_problems() {
    for text in [RECT, OVAL] {
        let t = Template::from_toml(text).unwrap();
        let r = render(&t, &values(), &options());
        assert!(r.problems.is_empty(), "{:?}", r.problems);
        for (l, g) in t.elements.iter().zip(&r.items) {
            assert_eq!(g.is_some(), l.visible, "{}", l.display_name());
        }
        assert!(output::pdf(&r.svg(false)).unwrap().starts_with(b"%PDF"));
    }
}

/// Središča radialnih prelivov v PDF, v mm od levega zgornjega kota strani.
fn pdf_gradient_centres(svg: &str) -> Vec<(f64, f64)> {
    let pdf = output::pdf(svg).unwrap();
    let height = output::pdf_page_size_mm(&pdf).unwrap().1;
    let s = String::from_utf8_lossy(&pdf);
    let numbers = |t: &str, key: &str| -> Vec<f64> {
        let t = &t[t.find(key).unwrap()..];
        t[t.find('[').unwrap() + 1..t.find(']').unwrap()].split_whitespace().map(|n| n.parse().unwrap()).collect()
    };
    s.split("endobj")
        .filter(|o| o.contains("/PatternType 2"))
        .map(|o| {
            let m = numbers(o, "/Matrix");
            // sklic na senčenje: "/Shading 12 0 R"
            let id = o.split("/Shading ").nth(1).unwrap().split(' ').next().unwrap();
            let shading = s.split("endobj").find(|x| x.trim_start().starts_with(&format!("{id} 0 obj"))).unwrap();
            let c = numbers(shading, "/Coords");
            let (x, y) = (m[0] * c[3] + m[2] * c[4] + m[4], m[1] * c[3] + m[3] * c[4] + m[5]);
            (x * 25.4 / 72.0, height - y * 25.4 / 72.0)
        })
        .collect()
}

#[test]
fn gradients_in_pdf_are_centred_on_each_label() {
    let rect = Shape::Rect { width: 90.0, height: 55.0, corner_r: 4.0, bleed: 2.0 };
    let oval = Shape::Ellipse { width: 60.0, height: 42.0, bleed: 2.0 };
    let stop = |offset, color: &str| medene_nalepke::template::Stop { offset, color: color.into() };
    for shape in [round60(), rect, oval] {
        let bg = Element::Background { color: String::new(), stops: vec![stop(0.0, "#FFFFFF"), stop(1.0, "#000000")] };
        let r = render(&design(shape.clone(), vec![bg]), &values(), &options());
        let one = pdf_gradient_centres(&r.svg(false));
        assert_eq!(one.len(), 1);
        near(&format!("{shape:?}"), one[0], (r.w / 2.0, r.h / 2.0), 0.02);
        let s = SheetDef::auto_for(&shape);
        let slot = Some(RenderedSlot { key: 0, rendered: &r });
        let mut found = pdf_gradient_centres(&compose_svg(&[slot, None, None, slot], &s, &s.nominal, false));
        found.sort_by(|a, b| (a.1, a.0).partial_cmp(&(b.1, b.0)).unwrap());
        let want = s.centres(&s.nominal);
        assert_eq!(found.len(), 2);
        near("mesto 1", found[0], want[0], 0.02);
        near("mesto 4", found[1], want[3], 0.02);
    }
}

// ---------- pole ----------

#[test]
fn v1_sheet_file_with_diameter_loads() {
    let s = &sheet::parse_sheets(V1_SHEET).unwrap()[0];
    assert_eq!(s.label, LabelShape::Round { diameter: 60.0 });
    assert_eq!((s.page_w, s.page_h, s.die_cut), (210.0, 297.0, true));
    assert_eq!(s, &SheetDef { vendor: String::new(), code: String::new(), ..sheet_by_id("L7104REV") });
    // nov zapis se prebere enako
    let again: SheetDef = toml::from_str(&toml::to_string(s).unwrap()).unwrap();
    assert_eq!(&again, s);
    assert!(sheet::parse_sheets("[[sheet]]\nid='a'\nname='a'\ncols=1\nrows=1\nnominal={left=0.0,top=0.0,pitch_x=1.0,pitch_y=1.0}\n").is_err());
}

const V1_SHEET: &str = r#"
[[sheet]]
id = "L7104REV"
name = "Avery Zweckform L7104REV / L3416 (Ø60, 12 na list)"
cols = 3
rows = 4
diameter = 60.0
nominal = { left = 8.0, top = 18.0, pitch_x = 67.0, pitch_y = 67.0 }
calibrated = { left = 8.38, top = 18.24, pitch_x = 66.90, pitch_y = 66.69 }
"#;

#[test]
fn fits_needs_same_kind_and_size() {
    let s = sheet_by_id("L7104REV");
    let round = |d| Shape::Round { diameter: d, bleed: 3.0, inner_r: 0.0, open_deg: 0.0, low_r: 0.0 };
    assert!(s.fits(&round(60.0)) && s.fits(&round(60.6)) && s.fits(&round(59.4)));
    assert!(!s.fits(&round(60.7)) && !s.fits(&round(50.0)));
    assert!(!s.fits(&Shape::Ellipse { width: 60.0, height: 60.0, bleed: 0.0 }));
    let r = sheet_by_id("L7160");
    assert_eq!(r.label, LabelShape::Rect { width: 63.5, height: 38.1, corner_r: 0.0 });
    let rect = |width, height| Shape::Rect { width, height, corner_r: 3.0, bleed: 1.0 };
    assert!(r.fits(&rect(63.5, 38.1)) && r.fits(&rect(64.0, 38.5)));
    assert!(!r.fits(&rect(38.1, 63.5)) && !r.fits(&rect(63.5, 40.0)));
}

#[test]
fn rect_sheet_slot_origins() {
    let s = sheet_by_id("L7160");
    let o = s.slot_origins(&s.nominal);
    assert_eq!(o.len(), 21);
    assert_eq!(o[0], (7.25, 15.15));
    assert!((o[4].0 - 73.25).abs() < 1e-9 && (o[4].1 - 53.25).abs() < 1e-9);
    let c = s.centres(&s.nominal);
    assert!((c[4].0 - 105.0).abs() < 1e-9 && (c[4].1 - 72.3).abs() < 1e-9);
    let moved = s.slot_origins(&s.nominal.offset(1.0, -0.5));
    assert_eq!(moved[0], (8.25, 14.65));
    assert!((moved[20].0 - o[20].0 - 1.0).abs() < 1e-9 && (moved[20].1 - o[20].1 + 0.5).abs() < 1e-9);
}

#[test]
fn auto_sheet_holds_labels_without_overlap() {
    let rect = Shape::Rect { width: 90.0, height: 55.0, corner_r: 4.0, bleed: 2.0 };
    for (shape, count) in [(rect, 10), (Shape::Ellipse { width: 60.0, height: 42.0, bleed: 2.0 }, 18), (round60(), 12), (Shape::Amphora { width: 78.0, margin: 1.0 }, 12)] {
        let s = SheetDef::auto_for(&shape);
        assert!(s.fits(&shape) && !s.die_cut);
        let (w, h) = s.label.size();
        let o = s.slot_origins(&s.default_calibration());
        assert_eq!(o.len(), count, "{shape:?}");
        for (x, y) in o {
            assert!(x >= 3.0 && y >= 3.0 && x + w <= 207.0 && y + h <= 294.0, "{shape:?} {x} {y}");
        }
        // črte za rezanje samo ob zasedenih mestih
        let r = render(&design(shape.clone(), vec![]), &values(), &options());
        let svg = compose_svg(&[None, Some(RenderedSlot { key: 3, rendered: &r })], &s, &s.nominal, false);
        assert_eq!(svg.matches("stroke=\"#777777\"").count(), 1);
    }
    let amph = Shape::Amphora { width: 78.0, margin: 1.0 };
    let s = SheetDef::auto_for(&amph);
    let slots = sheet::amphora_slots(&medene_nalepke::render::Amph::new(78.0, 1.0));
    for ((x, y), (sx, sy)) in s.slot_origins(&s.nominal).into_iter().zip(slots) {
        assert!((x - sx - 1.0).abs() < 1e-9 && (y - sy - 1.0).abs() < 1e-9);
    }
}

#[test]
fn bleed_is_clipped_to_half_the_pitch() {
    // L7160: med vrsticami ni razmika, zato preliv ne sme čez rez; med stolpci je 2,5 mm
    let s = sheet_by_id("L7160");
    let shape = Shape::Rect { width: 63.5, height: 38.1, corner_r: 0.0, bleed: 3.0 };
    let r = render(&design(shape, vec![Element::Background { color: "#000000".into(), stops: vec![] }]), &values(), &options());
    let mut slots = vec![None; 21];
    slots[4] = Some(RenderedSlot { key: 0, rendered: &r });
    let pm = output::rasterize(&compose_svg(&slots, &s, &s.nominal, false), 10.0, false).unwrap();
    let px: Vec<(f64, f64)> = pm.pixels().iter().enumerate().filter(|(_, p)| p.alpha() >= 128).map(|(i, _)| ((i % 2100) as f64 / 10.0 + 0.05, (i / 2100) as f64 / 10.0 + 0.05)).collect();
    near("x", range(px.iter().map(|p| p.0)), (72.0, 138.0), 0.11);
    near("y", range(px.iter().map(|p| p.1)), (53.25, 91.35), 0.11);

    // ena sama vrstica in stolpec: korak 0 ne sme izbrisati nalepke
    let one = SheetDef { cols: 1, rows: 1, nominal: Calibration { left: 10.0, top: 10.0, pitch_x: 0.0, pitch_y: 0.0, ..Calibration::default() }, ..s };
    let pm = output::rasterize(&compose_svg(&[Some(RenderedSlot { key: 0, rendered: &r })], &one, &one.nominal, false), 4.0, false).unwrap();
    assert!(pm.pixel(80, 80).unwrap().alpha() == 255);
}

#[test]
fn test_page_works_for_every_sheet() {
    for s in sheet::builtin_sheets() {
        let svg = sheet::test_page_svg(&s, &s.default_calibration());
        assert_eq!(svg.matches("fill=\"none\" stroke=\"#000\"").count(), s.capacity(), "{}", s.id);
        assert!(svg.contains("#c00") && svg.contains("#00c") && svg.contains("M55,8 H155"), "{}", s.id);
        output::rasterize(&svg, 1.0, true).unwrap();
    }
}

#[test]
fn job_survives_saving_with_empty_slots() {
    let tmp = Temp::new();
    let store = tmp.store();
    let sh = sheet_by_id("L7104REV");
    let mut c = Config { job: Job::new(&sh), ..Config::default() };
    assert_eq!(c.job.slots.len(), 12);
    let a = SlotContent { design_id: "klasicna-okrogla-60".into(), fields: Fields::reference(), brightness: 0.1 };
    let b = SlotContent { design_id: "moj".into(), ..a.clone() };
    c.job.slots[0] = Some(a.clone());
    c.job.slots[1] = Some(b);
    c.job.slots[11] = Some(a);
    store.save(&c).unwrap();
    assert_eq!(store.load(), c);
    c.rename_template_id("moj", "nov");
    assert_eq!(c.job.slots[1].as_ref().unwrap().design_id, "nov");
    // napačne številke vsebin so prazna mesta, predolg seznam se odreže
    let bad: Job = toml::from_str(&format!("sheet_id = \"x\"\nslots = [5, -7, 0{}]\ncontents = [{{ design_id = \"d\" }}]\n", ", 0".repeat(900))).unwrap();
    assert_eq!(bad.slots.len(), sheet::MAX_SLOTS);
    assert!(bad.slots[0].is_none() && bad.slots[1].is_none());
    assert_eq!(bad.slots[2].as_ref().unwrap().design_id, "d");
}

// ---------- pisave ----------

/// Pisava z drugim imenom družine: v tabeli `name` prepiše vse pojavitve (enako dolgo ime).
fn renamed_font(from: &str, to: &str) -> Vec<u8> {
    assert_eq!(from.len(), to.len());
    let mut b = fs::read(root("fonts/rokkitt/rokkitt-900-normal.ttf")).unwrap();
    let utf16 = |s: &str| s.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
    for (f, t) in [(from.as_bytes().to_vec(), to.as_bytes().to_vec()), (utf16(from), utf16(to))] {
        for i in 0..b.len() - f.len() {
            if b[i..].starts_with(&f) {
                b[i..i + t.len()].copy_from_slice(&t);
            }
        }
    }
    b
}

#[test]
fn imported_font_is_used_and_reloaded() {
    let tmp = Temp::new();
    let store = tmp.store();
    let source = tmp.write("vir/Moja Pisava.TTF", &renamed_font("Rokkitt", "Medenka"));
    let info = store.import_font(&source).unwrap();
    assert!(info.family.starts_with("Medenka"), "{info:?}");
    assert_eq!((info.weight, info.italic), (900, false));
    assert!(store.fonts_dir().join("moja-pisava.ttf").is_file());
    let fam = fonts::families().into_iter().find(|f| f.name == info.family).unwrap();
    assert_eq!(fam.faces, vec![(900, false)]);
    let width = |family: &str| text::width(&[text::Run { text: "GOZDNI MED".into(), family: family.into(), weight: 900, italic: false, size: 5.0, tracking: 0.0, color: "#000000".into(), xscale: 1.0 }]);
    assert_eq!(width(&info.family), width("rokkitt"));
    assert_ne!(width(&info.family), width("barlow"));
    // ponovno nalaganje ne podvoji pisave
    assert_eq!(store.load_fonts(), Vec::<String>::new());
    assert_eq!(fonts::families().iter().filter(|f| f.name == info.family).count(), 1);
    assert!(fonts::is_built_in(&fonts::families()[0].name) && !fonts::is_built_in(&info.family));
    // vgrajena družina se ne da zamenjati
    let fake = fonts::register(renamed_font("Rokkitt", "rokkitt")).unwrap();
    assert_ne!(fake.family, "rokkitt");
    assert_eq!(fonts::families().iter().find(|f| f.name == "rokkitt").unwrap().faces, vec![(800, false), (900, false)]);
}

#[test]
fn hostile_fonts_are_refused() {
    let tmp = Temp::new();
    let store = tmp.store();
    let good = fs::read(root("fonts/rokkitt/rokkitt-900-normal.ttf")).unwrap();
    assert!(fonts::register(Vec::new()).is_err());
    assert!(fonts::register(b"to ni pisava".to_vec()).is_err());
    assert!(fonts::register(good[..200].to_vec()).is_err());
    // pokvarjena vsebina: lahko jo zavrne ali sprejme, ne sme pa se program ustaviti
    for step in [7usize, 31, 97] {
        let mut b = good.clone();
        b.iter_mut().skip(400).step_by(step).for_each(|x| *x ^= 0x5A);
        if let Ok(info) = fonts::register(b) {
            let t = design(round60(), vec![Element::Text(TextEl { runs: vec![RunDef { font: info.family, ..run("Abc čšž", 5.0) }], ..Default::default() })]);
            render(&t, &values(), &options());
        }
    }
    assert!(store.import_font(&tmp.write("a.ttf", b"MZ")).is_err());
    assert!(store.import_font(&tmp.write("a.exe", &good)).is_err());
    assert!(store.import_font(&tmp.0.join("x/../a.ttf")).is_err());
    let big = tmp.write("velika.otf", b"");
    fs::File::options().write(true).open(&big).unwrap().set_len(20 * 1024 * 1024 + 1).unwrap();
    assert!(store.import_font(&big).unwrap_err().contains("20 MB"));
    assert!(!store.fonts_dir().exists(), "zavrnjena pisava se ne kopira");
    tmp.write("nastavitve/pisave/slaba.ttf", b"nic");
    let errors = store.load_fonts();
    assert!(errors.len() == 1 && errors[0].contains("slaba.ttf"), "{errors:?}");
}

// ---------- nastavitve ----------

/// `nastavitve.toml`, kot ga je zapisala prva različica.
const V1_CONFIG: &str = r#"
template_id = "klasicna-okrogla-60"
sheet_id = "L7104REV"
brightness = 0.0
logo = "Template"
lot_number = 7
lot_year = 2026
printer = ""
start_slot = 0
count = 0
copies = 1

[fields]
kind = "Gozdni med"
lot = "L/7/2026"

[printers.Canon.calibration.L7104REV]
left = 8.5
top = 18.0
pitch_x = 66.8
pitch_y = 66.7

[[presets]]
name = "Lipov 450 g"
template_id = "klasicna-amfora"
brightness = 0.1

[presets.logo]
File = "logo.png"

[presets.fields]
kind = "Lipov med"
quantity = "450 g"
lot = "L/2/2026"
"#;

#[test]
fn v1_presets_become_records_once() {
    let tmp = Temp::new();
    let store = tmp.store();
    tmp.write("nastavitve/nastavitve.toml", V1_CONFIG.as_bytes());
    let (mut c, msg) = store.load_report();
    assert_eq!(msg, None);
    assert_eq!((c.presets.len(), c.records.len()), (1, 1));
    assert_eq!(c.records[0], Record { name: "Lipov 450 g".into(), fields: c.presets[0].fields.clone() });
    assert_eq!(c.records[0].fields.quantity, "450 g");
    assert_eq!(c.job, Job::default());
    assert_eq!(c.calibration("Canon", &sheet_by_id("L7104REV")).left, 8.5);
    // prednastavitev je še vedno uporabna, z njo pride njen lot
    assert!(c.apply_preset("Lipov 450 g"));
    assert_eq!((c.fields.kind.as_str(), c.fields.lot.as_str()), ("Lipov med", "L/2/2026"));
    // izbrisana vsebina se po ponovnem zagonu ne vrne
    c.records.clear();
    store.save(&c).unwrap();
    let again = store.load();
    assert_eq!((again.presets.len(), again.records.len()), (1, 0));
}

#[test]
fn recent_designs_are_unique_and_limited() {
    let mut c = Config::default();
    for i in 0..20 {
        c.touch_recent(&format!("d{i}"));
    }
    c.touch_recent("d15");
    assert_eq!(c.recent.len(), MAX_RECENT);
    assert_eq!(&c.recent[..3], ["d15", "d19", "d18"]);
    c.rename_template_id("d19", "nov");
    assert_eq!(c.recent[1], "nov");
}

#[test]
fn update_template_keeps_the_id() {
    let tmp = Temp::new();
    let store = tmp.store();
    let mut t = builtin("klasicna-okrogla-60").unwrap();
    let id = store.save_template("Moja", &t).unwrap();
    t.name = "Moja 2".into();
    t.elements.truncate(2);
    store.update_template(&id, &t).unwrap();
    let e = store.find_template(&id).unwrap();
    assert_eq!((e.name.as_str(), &e.template), ("Moja 2", &t));
    assert!(store.update_template("klasicna-okrogla-60", &t).is_err());
    assert!(store.update_template("ni-je", &t).is_err());
    assert!(store.update_template("../nastavitve", &t).is_err());
    t.name = "  ".into();
    assert!(store.update_template(&id, &t).is_err());
}

#[test]
fn assets_are_listed_and_deleted_by_name_only() {
    let tmp = Temp::new();
    let store = tmp.store();
    assert!(store.assets().is_empty());
    for name in ["Žiga.png", "Čebela.svg", "cvet.jpg"] {
        store.import_logo(&tmp.write(name, name.as_bytes())).unwrap();
    }
    tmp.write("nastavitve/logotipi/opombe.txt", b"x");
    let names: Vec<String> = store.assets().into_iter().map(|a| a.name).collect();
    assert_eq!(names, ["cebela.svg", "cvet.jpg", "ziga.png"]);
    let secret = tmp.write("nastavitve/skrivno.png", b"x");
    for bad in ["../skrivno.png", "opombe.txt", "ni.png", "", secret.to_str().unwrap()] {
        assert!(store.delete_asset(bad).is_err(), "{bad}");
    }
    assert!(secret.is_file());
    store.delete_asset("cvet.jpg").unwrap();
    assert_eq!(store.assets().len(), 2);
}

// ---------- nezaupljive datoteke ----------

fn image(file: &str) -> Element {
    Element::Image { file: file.into(), x: 0.0, y: 0.0, w: 10.0, h: 10.0, rotation: 0.0 }
}

#[test]
fn images_stay_inside_the_assets_folder() {
    let tmp = Temp::new();
    let png = fs::read(root("tests/fixtures/slike/slika.png")).unwrap();
    let assets = tmp.0.join("slike");
    let good = tmp.write("slike/dobra.png", &png);
    let outside = tmp.write("zunaj.png", &png);
    tmp.write("slike/lazna.png", b"to ni slika");
    tmp.write("slike/skrivno.txt", &png);
    let mut huge = png.clone();
    huge[16..24].copy_from_slice(&[0x7F, 0, 0, 0, 0x7F, 0, 0, 0]);
    tmp.write("slike/ogromna.png", &huge);
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, assets.join("povezava.png")).unwrap();
    let draw = |file: &str, assets_dir: Option<PathBuf>| render(&design(round60(), vec![image(file)]), &values(), &Options { assets_dir, ..Default::default() });
    for ok in ["dobra.png", good.to_str().unwrap(), outside.to_str().unwrap()] {
        let r = draw(ok, Some(assets.clone()));
        assert!(r.problems.is_empty() && r.items[0].is_some() && r.body.contains("<image "), "{ok}");
    }
    let traversal = format!("{}/../zunaj.png", assets.display());
    for bad in ["../zunaj.png", "a/../../zunaj.png", traversal.as_str(), "..\\zunaj.png", "C:zunaj.png", "\\\\streznik\\x.png", "//streznik/x.png",
        "ni.png", "lazna.png", "ogromna.png", "skrivno.txt", "/etc/passwd", "povezava.png", "", ".", "/"]
    {
        let r = draw(bad, Some(assets.clone()));
        assert_eq!((r.items[0], r.problems.len()), (None, 1), "{bad}");
        assert!(r.problems[0].starts_with("Slike »") && !r.body.contains("<image "), "{bad}");
    }
    assert_eq!(draw("dobra.png", None).items[0], None, "brez mape relativno ime ne velja");
}

#[test]
fn svg_cannot_read_files_or_be_injected() {
    // barva iz predloge ne more dodati svojega SVG
    let evil = "#000\"/><image xlink:href=\"/etc/x.png\"/><path d=\"";
    let el = |c: &str| Element::RectShape { x: 0.0, y: 0.0, w: 9.0, h: 9.0, corner_r: 0.0, rotation: 0.0, fill: Some(c.into()), stroke: Some(c.into()), stroke_width: 1.0 };
    for c in [evil, "url(#x)", "", "č\u{0}"] {
        let r = render(&design(round60(), vec![el(c), Element::Background { color: c.into(), stops: vec![] }]), &values(), &options());
        assert!(!r.body.contains("<image") && !r.body.contains("url(#x)"), "{c}");
        assert!(r.body.contains("fill=\"#000000\""), "{c}");
        output::rasterize(&r.svg(false), 1.0, false).unwrap();
    }
    // pot do datoteke v SVG se ne prebere
    let file = root("tests/fixtures/slike/slika.png");
    let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"10mm\" height=\"10mm\" viewBox=\"0 0 10 10\"><image width=\"10\" height=\"10\" xlink:href=\"{}\"/></svg>", file.display());
    assert!(output::rasterize(&svg, 4.0, false).unwrap().pixels().iter().all(|p| p.alpha() == 0));
}

/// Vsa števila v predlogi zamenja z `value`.
fn with_numbers(toml: &str, value: &str) -> String {
    let mut out = String::new();
    let mut in_text = false;
    let mut chars = toml.chars().peekable();
    let mut prev = ' ';
    while let Some(c) = chars.next() {
        if c == '"' {
            in_text = !in_text;
        }
        let starts = c.is_ascii_digit() || (c == '-' && chars.peek().is_some_and(|n| n.is_ascii_digit()));
        if !in_text && starts && !prev.is_ascii_alphanumeric() && prev != '_' {
            let mut number = c.to_string();
            while let Some(d) = chars.next_if(|d| d.is_ascii_digit() || *d == '.') {
                number.push(d);
            }
            // cela števila (debelina pisave, število zob) ostanejo cela
            out.push_str(if number.contains('.') { value } else { "0" });
            prev = '0';
            continue;
        }
        out.push(c);
        prev = c;
    }
    out
}

#[test]
fn absurd_numbers_in_templates_do_not_panic() {
    let mut sources: Vec<String> = BUILTIN.iter().map(|(_, s)| s.lines().filter(|l| !l.starts_with('#')).collect::<Vec<_>>().join("\n")).collect();
    let fixture = |s: &str| s.lines().filter(|l| !l.starts_with('#')).collect::<Vec<_>>().join("\n");
    sources.push(fixture(RECT));
    sources.push(fixture(OVAL));
    for source in &sources {
        for value in ["nan", "inf", "-inf", "0.0", "-1.0", "1e300", "-1e300", "1e-300", "0.001", "50.0"] {
            let t = Template::from_toml(&with_numbers(source, value)).unwrap_or_else(|e| panic!("{value}: {e}"));
            let r = render(&t, &values(), &Options { brightness: f64::NAN, id_prefix: "p".into(), ..options() });
            assert_eq!(r.items.len(), t.elements.len());
            assert!(r.w.is_finite() && r.h.is_finite() && r.w > 0.0 && r.h > 0.0 && r.w <= 2000.0);
            // vdelane slike (base64) so poljubne črke
            let body: String = r.body.split("base64,").enumerate().map(|(i, s)| if i == 0 { s } else { s.split_once('"').unwrap().1 }).collect();
            for text in [&body, &r.cut] {
                assert!(!text.contains("NaN") && !text.contains("inf,") && !text.contains("\"inf") && !text.contains("-inf"), "{value} {}", t.name);
            }
            for g in r.items.iter().flatten() {
                let v = match *g {
                    Geom::Box { cx, cy, w, h, rot_deg } => [cx, cy, w, h, rot_deg, 0.0],
                    Geom::Arc { cx, cy, r, a0, a1, height, .. } => [cx, cy, r, a0, a1, height],
                    Geom::Whole => [0.0; 6],
                };
                assert!(v.iter().all(|x| x.is_finite()), "{value} {}: {g:?}", t.name);
            }
            output::rasterize(&r.svg(true), 0.5, true).unwrap();
            let auto = SheetDef::auto_for(&t.shape);
            assert!((1..=sheet::MAX_SLOTS).contains(&auto.capacity()));
            sheet::sheet_svg(&t, &r, &auto, &auto.nominal, 0, 2, true);
        }
    }
}

#[test]
fn text_size_is_clamped() {
    let t = |size| design(Shape::Rect { width: 900.0, height: 300.0, corner_r: 0.0, bleed: 0.0 }, vec![Element::Text(TextEl { runs: vec![run("H", size)], ..Default::default() })]);
    let height = |size| match render(&t(size), &values(), &options()).items[0] {
        Some(Geom::Box { h, .. }) => h,
        other => panic!("{other:?}"),
    };
    assert_eq!(height(5000.0), height(1000.0));
    assert_eq!(height(-3.0), height(0.3));
    assert!(height(0.3) > 0.0 && height(0.3) < height(0.4));
    // tudi pomanjšano besedilo ne gre pod najmanjšo velikost
    let mut small = t(3.0);
    if let Element::Text(e) = &mut small.elements[0].el {
        e.max_width = 0.001;
    }
    let r = render(&small, &values(), &options());
    assert!((r.warnings[0].min_size - 0.3).abs() < 1e-9 && r.warnings[0].too_small());
}

#[test]
fn absurd_sheets_do_not_panic() {
    let r = render(&builtin("klasicna-okrogla-60").unwrap(), &values(), &options());
    let nan = f64::NAN;
    let base = sheet_by_id("L7104REV");
    for (cols, rows, d, page, cal) in [
        (u32::MAX, u32::MAX, 60.0, 210.0, base.nominal.clone()),
        (0, 5, 60.0, 210.0, base.nominal.clone()),
        (3, 4, nan, nan, Calibration { left: nan, top: f64::INFINITY, pitch_x: nan, pitch_y: -1e300, ..Calibration::default() }),
        (3, 4, -60.0, 1e300, Calibration { left: -5.0, top: 0.0, pitch_x: 0.0, pitch_y: -7.0, ..Calibration::default() }),
    ] {
        for label in [LabelShape::Round { diameter: d }, LabelShape::Rect { width: d, height: d, corner_r: nan }, LabelShape::Ellipse { width: d, height: d }, LabelShape::Amphora { width: d }] {
            let s = SheetDef { cols, rows, page_w: page, page_h: page, label, nominal: cal.clone(), ..base.clone() };
            assert!(s.capacity() <= sheet::MAX_SLOTS);
            assert_eq!(s.slot_origins(&cal).len(), s.capacity());
            let (w, h) = s.page();
            assert!(w <= 2000.0 && h <= 2000.0);
            let slots = vec![Some(RenderedSlot { key: 0, rendered: &r }); 600];
            for svg in [compose_svg(&slots, &s, &cal, true), sheet::test_page_svg(&s, &cal)] {
                assert!(!svg.contains("NaN") && !svg.contains("inf"), "{label:?}");
            }
            assert!(!Job::new(&s).slots.iter().any(|x| x.is_some()));
        }
    }
    // v seznamu pol uporabnika se take pole zavrnejo in sporočijo
    let tmp = Temp::new();
    let one = |id: &str, cols: &str, d: &str, extra: &str| {
        format!("[[sheet]]\nid = \"{id}\"\nname = \"x\"\ncols = {cols}\nrows = 30\ndiameter = {d}\n{extra}nominal = {{ left = 1.0, top = 1.0, pitch_x = 5.0, pitch_y = 5.0 }}\n")
    };
    let text = one("A", "4000000000", "5.0", "") + &one("B", "2", "nan", "") + &one("C", "2", "-1.0", "") + &one("D", "2", "5.0", "page_w = 9999.0\n") + &one("OK", "2", "5.0", "");
    tmp.write("nastavitve/pole.toml", text.as_bytes());
    let store = tmp.store();
    assert_eq!(store.sheets().last().unwrap().id, "OK");
    assert_eq!(store.sheets().len(), sheet::builtin_sheets().len() + 1);
    assert_eq!(store.sheet_errors().len(), 1);
}

#[test]
fn oversized_bitmap_is_refused() {
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"2000mm\" height=\"2000mm\" viewBox=\"0 0 2000 2000\"/>";
    assert!(output::rasterize(svg, 600.0 / 25.4, false).is_err());
}
