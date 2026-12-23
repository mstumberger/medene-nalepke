//! "Preliv pri tisku": omejitev preliva na poli, brez spreminjanja dizajnov.
mod common;
use common::Temp;
use medene_nalepke::app::AppState;
use medene_nalepke::model::Fields;
use medene_nalepke::output;
use medene_nalepke::render::{render, Options, Rendered};
use medene_nalepke::sheet::{compose_styled, compose_svg, PageStyle, RenderedSlot, SheetDef};
use medene_nalepke::template::{blank, Element, Shape};

const PX: f64 = 10.0;

fn shapes() -> [Shape; 4] {
    [
        Shape::Round { diameter: 50.0, bleed: 3.0, inner_r: 0.0, open_deg: 0.0, low_r: 0.0 },
        Shape::Rect { width: 60.0, height: 40.0, corner_r: 4.0, bleed: 3.0 },
        Shape::Ellipse { width: 70.0, height: 40.0, bleed: 3.0 },
        Shape::Amphora { width: 78.0, margin: 3.0 },
    ]
}

fn black(shape: Shape) -> Rendered {
    let mut t = blank(shape.clone(), "t");
    t.elements = vec![Element::Background { color: "#000000".into(), stops: Vec::new() }.into()];
    render(&t, &Fields::reference().values(), &Options::default())
}

fn page(r: &Rendered, bleed: Option<f64>) -> (SheetDef, String) {
    // ena sama nalepka, da preliva ne omeji soseda
    let sheet = SheetDef { cols: 1, rows: 1, ..SheetDef::auto_for(&r.shape) };
    let mut slots = vec![None; 1];
    slots[0] = Some(RenderedSlot { key: 0, rendered: r });
    let style = PageStyle { cut_lines: false, bleed, ..Default::default() };
    let svg = compose_styled(&slots, &sheet, &sheet.nominal, false, &style);
    (sheet, svg)
}

/// Skrajni pobarvani piki prve nalepke na strani (mm).
fn painted(svg: &str) -> (f64, f64, f64, f64) {
    let pm = output::rasterize(svg, PX, true).unwrap();
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for y in 0..pm.height() {
        for x in 0..pm.width() {
            if pm.pixel(x, y).unwrap().red() < 128 {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    (x0 as f64 / PX, y0 as f64 / PX, x1 as f64 / PX, y1 as f64 / PX)
}

#[test]
fn limit_clips_each_shape_to_the_grown_cut_line() {
    for shape in &shapes()[..3] {
        let r = black(shape.clone());
        let (w, h) = (r.w - 6.0, r.h - 6.0);
        for limit in [0.0, 1.0, 2.5] {
            let (_, svg) = page(&r, Some(limit));
            assert!(svg.contains("pola-preliv-0"), "{shape:?}");
            let (x0, y0, x1, y1) = painted(&svg);
            assert!((x1 - x0 - (w + 2.0 * limit)).abs() <= 0.25, "{shape:?} {limit}: širina {}", x1 - x0);
            assert!((y1 - y0 - (h + 2.0 * limit)).abs() <= 0.25, "{shape:?} {limit}: višina {}", y1 - y0);
        }
    }
}

#[test]
fn amphora_free_elements_are_limited_too() {
    // ozadje amfore je že odrezano po liniji reza, preliv imajo le prosti elementi
    let mut t = blank(shapes()[3].clone(), "t");
    t.elements = vec![Element::RectShape { x: 0.0, y: 10.0, w: 300.0, h: 300.0, corner_r: 0.0, rotation: 0.0, fill: Some("#000000".into()), stroke: None, stroke_width: 0.0 }.into()];
    let r = render(&t, &Fields::reference().values(), &Options::default());
    let size = |b| {
        let (x0, y0, x1, y1) = painted(&page(&r, b).1);
        (x1 - x0, y1 - y0)
    };
    let (none, zero, one) = (size(None), size(Some(0.0)), size(Some(1.0)));
    assert!(zero.0 < one.0 && one.0 < none.0, "{zero:?} {one:?} {none:?}");
    // stranici amfore sta poševni, zato vogali v širino sežejo nekoliko dlje kot 1 mm na vsako stran
    assert!((one.0 - zero.0 - 2.0).abs() < 0.5 && (one.1 - zero.1 - 2.0).abs() < 0.5, "{zero:?} {one:?}");
}

#[test]
fn default_and_full_bleed_leave_the_page_byte_identical() {
    for shape in shapes() {
        let r = black(shape);
        let sheet = SheetDef::auto_for(&r.shape);
        let slots = vec![Some(RenderedSlot { key: 0, rendered: &r }); sheet.capacity()];
        let plain = compose_svg(&slots, &sheet, &sheet.nominal, false);
        for bleed in [None, Some(3.0), Some(20.0)] {
            let style = PageStyle { bleed, ..Default::default() };
            assert_eq!(compose_styled(&slots, &sheet, &sheet.nominal, false, &style), plain);
        }
        assert!(!plain.contains("pola-preliv"));
    }
}

#[test]
fn value_is_kept_per_printer_and_sheet_and_reaches_every_output() {
    let temp = Temp::new();
    let mut state = AppState::new(temp.store());
    state.set_current_fields(Fields::reference());
    state.cfg.printer = "A".into();
    state.fill_simple();
    let before = state.export_svg();
    assert_eq!(state.print_bleed(), None);
    state.set_print_bleed(Some(1.0));
    for svg in [state.print_svg(), state.export_svg(), state.page_svg(&state.calibration(), true)] {
        assert!(svg.contains("pola-preliv-"));
    }
    assert!(state.export_pages()[0].contains("pola-preliv-"));
    let sheet = state.cfg.job.sheet_id.clone();
    state.save().unwrap();

    let mut again = AppState::new(temp.store());
    assert_eq!(again.cfg.print_bleed("A", &sheet), Some(1.0));
    assert_eq!(again.cfg.print_bleed("B", &sheet), None);
    assert_eq!(again.cfg.print_bleed("A", "druga"), None);
    again.set_print_bleed(None);
    again.fill_simple();
    assert_eq!(again.export_svg(), before);
}

#[test]
fn old_settings_have_no_limit_and_bad_values_are_ignored() {
    let temp = Temp::new();
    temp.write("nastavitve/nastavitve.toml", b"printer = \"A\"\n[printers.A]\ntested = true\n");
    let old = temp.store().load();
    assert_eq!((old.printer.as_str(), old.print_bleed("A", "L7104REV")), ("A", None));
    temp.store().save(&old).unwrap();
    assert!(!std::fs::read_to_string(temp.store().dir().join("nastavitve.toml")).unwrap().contains("bleed"));
    for bad in ["-1.0", "nan", "inf"] {
        temp.write("nastavitve/nastavitve.toml", format!("[printers.A.bleed]\nx = {bad}\n").as_bytes());
        assert_eq!(temp.store().load().print_bleed("A", "x"), None);
    }
}
