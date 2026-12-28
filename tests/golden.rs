//! Primerjava izrisa z zlatimi slikami v `tests/golden/` in preverjanje PDF.
//!
//! Slike so narejene iz vgrajenih dizajnov z vzorčnimi podatki (150 dpi, pola 100 dpi). Po namerni
//! spremembi videza jih na novo zapiše `ZLATE_SLIKE=1 cargo test --test golden`; nato jih poglej.
use medene_nalepke::{model::Fields, output, render, sheet, template};
use std::path::PathBuf;

/// (povprečna razlika kanalov 0..255, delež močno različnih pikslov) glede na zlato sliko
fn diff(svg: &str, name: &str, dpi: f64) -> (f64, f64) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(name);
    let got = output::rasterize(svg, output::dpi_to_px_per_mm(dpi), true).unwrap();
    if std::env::var_os("ZLATE_SLIKE").is_some() {
        got.save_png(&path).unwrap();
    }
    let want = tiny_skia::Pixmap::load_png(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!((got.width(), got.height()), (want.width(), want.height()), "velikost slike");
    let (mut sum, mut big) = (0u64, 0u64);
    for (x, y) in got.data().chunks(4).zip(want.data().chunks(4)) {
        let d: u32 = (0..3).map(|i| (x[i] as i32 - y[i] as i32).unsigned_abs()).sum();
        sum += d as u64;
        if d > 3 * 64 {
            big += 1;
        }
    }
    let n = (got.width() * got.height()) as f64;
    (sum as f64 / (n * 3.0), big as f64 / n)
}

fn same((mean, big): (f64, f64)) -> bool {
    mean < 0.05 && big < 0.0001
}

fn rendered(id: &str) -> render::Rendered {
    let t = template::builtin(id).unwrap();
    render::render(&t, &Fields::reference().values(), &render::Options::default())
}

#[test]
fn round_design_matches_golden() {
    let r = rendered("klasicna-okrogla-60");
    assert!(r.warnings.is_empty() && r.problems.is_empty(), "{:?} {:?}", r.warnings, r.problems);
    let d = diff(&r.svg(false), "klasicna-okrogla-60.png", 150.0);
    assert!(same(d), "{d:?}");
}

#[test]
fn a_changed_label_is_detected() {
    // stroga primerjava mora zaznati tudi majhno spremembo (ena števka v lotu)
    if std::env::var_os("ZLATE_SLIKE").is_some() {
        return;
    }
    let t = template::builtin("klasicna-okrogla-60").unwrap();
    let mut f = Fields::reference();
    f.lot = "L/5/2026".into();
    let r = render::render(&t, &f.values(), &render::Options::default());
    let d = diff(&r.svg(false), "klasicna-okrogla-60.png", 150.0);
    assert!(!same(d), "razlika ni bila zaznana {d:?}");
}

#[test]
fn other_shapes_match_golden() {
    for id in ["klasicna-amfora", "klasicna-pravokotna", "klasicna-ovalna"] {
        let r = rendered(id);
        assert!(r.warnings.is_empty() && r.problems.is_empty(), "{id}: {:?} {:?}", r.warnings, r.problems);
        let d = diff(&r.svg(false), &format!("{id}.png"), 150.0);
        assert!(same(d), "{id}: {d:?}");
    }
}

#[test]
fn every_shape_has_a_builtin_starting_point() {
    use template::Shape;
    let shapes: Vec<Shape> = template::BUILTIN.iter().map(|(id, _)| template::builtin(id).unwrap().shape).collect();
    assert!(shapes.iter().any(|s| matches!(s, Shape::Round { .. })));
    assert!(shapes.iter().any(|s| matches!(s, Shape::Amphora { .. })));
    assert!(shapes.iter().any(|s| matches!(s, Shape::Rect { .. })));
    assert!(shapes.iter().any(|s| matches!(s, Shape::Ellipse { .. })));
    // vsak (razen amfore in kozarca, ki se režeta po črti) gre na kakšno vgrajeno polo
    for s in shapes.iter().filter(|s| s.is_centred() && !matches!(s, Shape::Jar { .. })) {
        assert!(sheet::builtin_sheets().iter().any(|p| p.fits(s)), "{s:?}");
    }
}

#[test]
fn sheet_matches_golden() {
    let t = template::builtin("klasicna-okrogla-60").unwrap();
    let sh = sheet::builtin_sheets().remove(0);
    let page = sheet::sheet_svg(&t, &rendered("klasicna-okrogla-60"), &sh, &sh.default_calibration(), 0, 12, false);
    let d = diff(&page, "pola-L7104REV.png", 100.0);
    assert!(same(d), "pola: {d:?}");
}

#[test]
fn partial_sheet_prints_only_requested_slots() {
    let t = template::builtin("klasicna-okrogla-60").unwrap();
    let r = rendered("klasicna-okrogla-60");
    let sh = sheet::builtin_sheets().remove(0);
    let cal = sh.default_calibration();
    // 5 nalepk od 8. mesta (indeks 7)
    let pos = sheet::positions(&t, &r, &sh, &cal, 7, 5);
    assert_eq!(pos.len(), 5);
    let c = sh.centres(&cal);
    assert!((pos[0].0 + 33.0 - c[7].0).abs() < 1e-9 && (pos[0].1 + 33.0 - c[7].1).abs() < 1e-9);
    let svg = sheet::sheet_svg(&t, &r, &sh, &cal, 7, 5, false);
    assert_eq!(svg.matches("<use ").count(), 5);
    // mesto 1 (levo zgoraj) mora ostati prazno
    let pm = output::rasterize(&svg, 2.0, true).unwrap();
    let px = pm.pixel((c[0].0 * 2.0) as u32, (c[0].1 * 2.0) as u32).unwrap();
    assert_eq!((px.red(), px.green(), px.blue()), (255, 255, 255));
    let px = pm.pixel((c[7].0 * 2.0) as u32, (c[7].1 * 2.0) as u32).unwrap();
    assert_ne!((px.red(), px.green(), px.blue()), (255, 255, 255));
}

#[test]
fn dense_sheet_bleed_stays_out_of_neighbours() {
    // EU30065: korak 62 mm < 66 mm (nalepka s prelivom). Preliv ene ne sme prekriti druge.
    let t = template::builtin("klasicna-okrogla-60").unwrap();
    let r = rendered("klasicna-okrogla-60");
    let sh = sheet::builtin_sheets().into_iter().find(|s| s.id == "EU30065").unwrap();
    let cal = sh.default_calibration();
    let only_first = output::rasterize(&sheet::sheet_svg(&t, &r, &sh, &cal, 0, 1, false), 4.0, true).unwrap();
    let c = sh.centres(&cal);
    // točka 0,5 mm znotraj roba druge nalepke, na strani proti prvi
    let (x, y) = (c[1].0 - 29.5, c[1].1);
    let px = only_first.pixel((x * 4.0) as u32, (y * 4.0) as u32).unwrap();
    assert_eq!((px.red(), px.green(), px.blue()), (255, 255, 255));
}

#[test]
fn pdf_page_is_exactly_a4() {
    let t = template::builtin("klasicna-okrogla-60").unwrap();
    let r = rendered("klasicna-okrogla-60");
    let sh = sheet::builtin_sheets().remove(0);
    let svg = sheet::sheet_svg(&t, &r, &sh, &sh.default_calibration(), 0, 12, false);
    let pdf = output::pdf(&svg).unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    let (w, h) = output::pdf_page_size_mm(&pdf).expect("MediaBox");
    assert!((w - 210.0).abs() < 0.01 && (h - 297.0).abs() < 0.01, "stran {w} × {h} mm");
    // besedilo je v krivuljah: v PDF ni pisav
    assert!(!pdf.windows(5).any(|w| w == b"/Font"), "PDF ne sme vsebovati pisav");
    let test = output::pdf(&sheet::test_page_svg(&sh, &sh.default_calibration())).unwrap();
    let (w, h) = output::pdf_page_size_mm(&test).unwrap();
    assert!((w - 210.0).abs() < 0.01 && (h - 297.0).abs() < 0.01);
}

#[test]
fn long_text_shrinks_and_warns() {
    let t = template::builtin("klasicna-okrogla-60").unwrap();
    let mut f = Fields::reference();
    // dolgo, a še običajno ime: pomanjša se in ostane berljivo
    f.kind = "Med s cvetnim prahom".into();
    let r = render::render(&t, &f.values(), &render::Options::default());
    let w = r.warnings.iter().find(|w| w.text.starts_with("MED S CVETNIM")).expect("opozorilo");
    assert!(w.scale < 1.0);
    assert!(!w.too_small(), "{w:?}");
    // predolgo ime: naslov bi moral biti manjši od 2 mm in to mora biti označeno
    f.kind = "Med s cvetnim prahom in matičnim mlečkom iz domačega čebelnjaka".into();
    let r = render::render(&t, &f.values(), &render::Options::default());
    let w = r.warnings.iter().find(|w| w.text.starts_with("MED S CVETNIM")).expect("opozorilo");
    assert!(w.too_small(), "{w:?}");
    f.kind = "Gozdni med".into();
    f.packer_address = "Zelo dolga ulica s številnimi besedami, z dvoriščem, hodnikom, stopniščem in še drugimi dodatki 123a, 2000 Mesto, Slovenija, Evropa, Zemlja".into();
    let r = render::render(&t, &f.values(), &render::Options::default());
    assert!(r.warnings.iter().any(|w| w.too_small()), "premajhno besedilo mora biti označeno");
}

#[test]
fn every_builtin_template_renders_and_round_trips() {
    for (id, _) in template::BUILTIN {
        let t = template::builtin(id).unwrap();
        let again = template::Template::from_toml(&t.to_toml()).unwrap();
        assert_eq!(t, again, "{id}: zapis in branje predloge");
        let r = render::render(&t, &Fields::reference().values(), &render::Options::default());
        let pm = output::rasterize(&r.svg(true), 4.0, false).unwrap();
        assert!(pm.width() > 100, "{id}");
        assert!(r.warnings.iter().all(|w| !w.too_small()), "{id}: {:?}", r.warnings);
    }
}

#[test]
fn brightness_changes_field_but_not_text() {
    assert_eq!(render::adjust("#808080", 0.0), "#808080");
    assert_eq!(render::adjust("#000000", 0.3), "#4D4D4D");
    assert_eq!(render::adjust("#FFFFFF", -0.3), "#B3B3B3");
    let t = template::builtin("klasicna-okrogla-60").unwrap();
    let v = Fields::reference().values();
    let dark = render::render(&t, &v, &render::Options { brightness: -0.3, ..Default::default() });
    assert!(!dark.body.contains("#9D7649"), "rob mora biti potemnjen");
    assert!(dark.body.contains(r##"fill="#1D1D1B""##), "besedilo ostane črno");
}

#[test]
fn builtin_titles_are_not_shrunk() {
    for (id, _) in template::BUILTIN {
        let r = rendered(id);
        assert!(r.warnings.is_empty(), "{id}: {:?}", r.warnings);
    }
}

#[test]
fn round_text_stays_3_5_mm_inside_the_cut() {
    for id in ["klasicna-okrogla-60"] {
        let t = template::builtin(id).unwrap();
        let mut plain = t.clone();
        plain.elements.retain(|e| !matches!(e.el, template::Element::Text(_)));
        let v = Fields::reference().values();
        let pm = |t: &template::Template| {
            let r = render::render(t, &v, &render::Options::default());
            output::rasterize(&r.svg(false), 8.0, true).unwrap()
        };
        let (with, without) = (pm(&t), pm(&plain));
        let mid = with.width() as f64 / 2.0;
        let mut max = 0.0f64;
        for (i, (a, b)) in with.pixels().iter().zip(without.pixels()).enumerate() {
            if a != b {
                let (x, y) = ((i as u32 % with.width()) as f64 + 0.5, (i as u32 / with.width()) as f64 + 0.5);
                max = max.max((x - mid).hypot(y - mid) / 8.0);
            }
        }
        println!("{id}: najbolj oddaljeno besedilo r = {max:.2} mm");
        assert!(max > 10.0 && max <= 30.0 - 3.5, "{id}: besedilo sega do r = {max:.2} mm");
    }
}

#[test]
fn gift_and_colour_designs_match_golden() {
    for id in ["klasicna-okrogla-rumena", "klasicna-okrogla-oranzna", "darilo-okrogla", "dvojezicna-okrogla", "rocna-kolicina"] {
        let t = template::builtin(id).unwrap();
        let f = Fields::reference();
        let r = render::render(&t, &f.values_for(&t), &render::Options::default());
        assert!(r.warnings.is_empty() && r.problems.is_empty(), "{id}: {:?} {:?}", r.warnings, r.problems);
        let d = diff(&r.svg(false), &format!("{id}.png"), 150.0);
        assert!(same(d), "{id}: {d:?}");
    }
}
