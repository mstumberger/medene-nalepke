//! Predloge za poravnavo so na zaslonu, nikjer drugje.
mod common;
use common::Temp;
use medene_nalepke::app::AppState;
use medene_nalepke::data::package;
use medene_nalepke::model::Fields;
use medene_nalepke::output;
use medene_nalepke::reference::{self, Reference};
use medene_nalepke::render::{render, Options};
use medene_nalepke::template::{builtin, Template};
use tiny_skia::Pixmap;

const MAIN: &str = "klasicna-okrogla-60";

/// Slika v čisti vijolični barvi, ki je ni v nobenem dizajnu.
fn magenta(temp: &Temp) -> String {
    let mut pm = Pixmap::new(20, 20).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(255, 0, 255, 255));
    let path = temp.write("nastavitve/logotipi/sken.png", &pm.encode_png().unwrap());
    assert_eq!(path, temp.store().assets_dir().join("sken.png"));
    "sken.png".into()
}

fn with_reference(temp: &Temp, mut t: Template) -> Template {
    t.references = vec![Reference { file: magenta(temp), opacity: 1.0, w: 40.0, ..Default::default() }];
    t
}

fn shows(svg: &str) -> bool {
    let pm = output::rasterize(svg, 3.0, true).unwrap();
    pm.pixels().iter().any(|p| p.red() > 240 && p.green() < 20 && p.blue() > 240)
}

fn state(temp: &Temp, t: &Template) -> AppState {
    let id = temp.store().save_template("S predlogo", t).unwrap();
    let mut state = AppState::new(temp.store());
    state.cfg.template_id = id;
    state.set_current_fields(Fields::reference());
    state.fill_simple();
    state
}

#[test]
fn absent_from_every_output_and_present_on_screen() {
    for design in [MAIN, "czs-velika"] {
        let temp = Temp::new();
        let base = builtin(design).unwrap_or_else(|| builtin(MAIN).unwrap());
        let t = with_reference(&temp, base.clone());
        let state = state(&temp, &t);
        assert!(state.filled_count() > 0);

        let mut outputs = vec![state.print_svg(), state.export_svg(), state.test_page_svg(), state.tick_page_svg()];
        outputs.extend(state.print_pages());
        outputs.extend(state.export_pages());
        let options = Options { assets_dir: Some(temp.store().assets_dir()), ..Default::default() };
        let r = render(&t, &Fields::reference().values_for(&t), &options);
        // sličice in ukazna vrstica
        outputs.extend([r.svg(true), r.svg(false), r.preview_svg(true), r.preview_svg(false)]);
        for svg in &outputs {
            assert!(!svg.contains("predloga") && !shows(svg), "{design}: predloga je na izhodu");
        }
        // isti izris kot brez predloge
        assert_eq!(r.body, render(&base, &Fields::reference().values_for(&base), &options).body);
        // PDF in PNG nastaneta iz istih strani; PNG še preverimo na pikah
        let png = output::png(&state.export_svg(), 100.0, true).unwrap();
        assert!(!Pixmap::decode_png(&png).unwrap().pixels().iter().any(|p| p.red() > 240 && p.green() < 20 && p.blue() > 240));
        assert!(!output::pdf_pages(&state.export_pages()).unwrap().windows(14).any(|w| w == b"/Subtype /Imag"));

        let page = state.screen_page_svg(&state.calibration());
        assert!(page.contains("predloga") && shows(&page), "{design}: predloge ni na predogledu");
        let refs = reference::svg(&t.references, (r.w, r.h), Some(&temp.store().assets_dir()));
        assert!(shows(&reference::label_preview(&r, &refs, false)));
    }
}

#[test]
fn hidden_missing_and_outside_files_are_skipped() {
    let temp = Temp::new();
    let file = magenta(&temp);
    let dir = temp.store().assets_dir();
    let one = |r: Reference| reference::svg(&[r], (60.0, 60.0), Some(&dir));
    assert!(!one(Reference { file: file.clone(), ..Default::default() }).is_empty());
    assert!(one(Reference { file: file.clone(), visible: false, ..Default::default() }).is_empty());
    for bad in ["ni.png", "../sken.png", "\\\\streznik\\slika.png", "sken.exe"] {
        assert!(one(Reference { file: bad.into(), ..Default::default() }).is_empty(), "{bad}");
    }
    let wild = Reference { x: f64::NAN, y: 1e300, w: -5.0, opacity: 9.0, ..Default::default() }.sanitized();
    assert_eq!((wild.x, wild.opacity), (0.0, 1.0));
    assert!(wild.y.is_finite() && wild.w >= 1.0);
}

#[test]
fn survives_the_design_file_and_the_shared_package() {
    let temp = Temp::new();
    let t = with_reference(&temp, builtin(MAIN).unwrap());
    assert_eq!(Template::from_toml(&t.to_toml()).unwrap().references, t.references);
    let text = package::export_design(&temp.store(), &t).unwrap();
    let other = Temp::new();
    let id = package::import_design(&other.store(), text.as_bytes()).unwrap();
    let state = AppState::new(other.store());
    let got = &state.templates.iter().find(|d| d.id == id).unwrap().template;
    assert_eq!(got.references.len(), 1);
    assert!(other.store().assets_dir().join(&got.references[0].file).is_file());
    // datoteka brez predlog ostane taka kot prej
    assert!(!builtin(MAIN).unwrap().to_toml().contains("reference"));
}
