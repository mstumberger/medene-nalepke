//! Izvoz za tiskarno: velikost strani, preliv, obrezne oznake in linija reza v posebni barvi.
use medene_nalepke::model::Fields;
use medene_nalepke::sheet::{builtin_sheets, RenderedSlot};
use medene_nalepke::{output, render, shop, template};

fn label(id: &str) -> render::Rendered {
    let t = template::builtin(id).unwrap();
    render::render(&t, &Fields::reference().values_for(&t), &render::Options::default())
}

fn has(data: &[u8], what: &str) -> bool {
    data.windows(what.len()).any(|w| w == what.as_bytes())
}

#[test]
fn one_label_makes_artwork_with_bleed_and_a_spot_colour_cut() {
    let r = label("klasicna-okrogla-60");
    let files = shop::single(&r).unwrap();
    // 60 mm rez + 2 x (3 mm preliva + 5,5 mm za oznake)
    for pdf in [&files.artwork, &files.cut] {
        let (w, h) = output::pdf_page_size_mm(pdf).unwrap();
        assert!((w - 77.0).abs() < 0.1 && (h - 77.0).abs() < 0.1, "{w} x {h}");
    }
    assert!(has(&files.cut, "/Separation /CutContour /DeviceCMYK"));
    assert!(has(&files.cut, "0.25 w"));
    assert!(!has(&files.artwork, "CutContour"));
}

#[test]
fn a_whole_sheet_page_is_a4_in_both_files() {
    let r = label("klasicna-okrogla-60");
    let sheet = builtin_sheets().into_iter().find(|s| s.id.contains("L7104")).unwrap();
    let slots: Vec<Option<RenderedSlot>> = (0..sheet.capacity()).map(|_| Some(RenderedSlot { key: 0, rendered: &r })).collect();
    let files = shop::page(&slots, &sheet).unwrap();
    for pdf in [&files.artwork, &files.cut] {
        let (w, h) = output::pdf_page_size_mm(pdf).unwrap();
        assert!((w - 210.0).abs() < 0.1 && (h - 297.0).abs() < 0.1, "{w} x {h}");
    }
    // ena pot na nalepko
    let strokes = files.cut.split(|b| *b == b'\n').filter(|line| *line == b"S").count();
    assert_eq!(strokes, sheet.capacity());
}

#[test]
fn an_existing_cut_file_is_not_overwritten() {
    let dir = std::env::temp_dir().join(format!("medene-tiskarna-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let files = shop::single(&label("klasicna-pravokotna")).unwrap();
    let path = dir.join("nalepke.pdf");
    shop::write(&files, &path).unwrap();
    assert!(dir.join("nalepke-rez.pdf").exists());
    assert!(shop::write(&files, &path).unwrap_err().contains("že obstaja"));
    std::fs::remove_dir_all(&dir).unwrap();
}
