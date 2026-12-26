//! Dodani vgrajeni dizajni: vsak se naloži, nariše in z vzorčnimi podatki ustreza pravilom, tudi z
//! dolgimi imeni medu.
use medene_nalepke::fonts::CATEGORIES;
use medene_nalepke::model::Fields;
use medene_nalepke::render::{render, Options};
use medene_nalepke::sheet;
use medene_nalepke::template::{builtin, Element, Shape, BUILTIN};
use medene_nalepke::{clipart, output, rules};
use std::collections::BTreeSet;

/// Dizajni, ki so bili v programu že prej; ostanejo na začetku in v istem vrstnem redu.
const EARLIER: [&str; 9] = [
    "klasicna-okrogla-60",
    "klasicna-amfora",
    "klasicna-pravokotna",
    "klasicna-ovalna",
    "klasicna-okrogla-rumena",
    "klasicna-okrogla-oranzna",
    "darilo-okrogla",
    "dvojezicna-okrogla",
    "rocna-kolicina",
];

/// Dizajni z novimi pisavami in slikami iz knjižnice (zadnji v seznamu).
const PRO: usize = 24;

const NAMES: [&str; 4] = ["Gozdni med", "Cvetlični med", "Med lipa kostanj", "Pozno cvetlični med"];

fn added() -> impl Iterator<Item = &'static str> {
    BUILTIN.iter().skip(EARLIER.len()).map(|b| b.0)
}

#[test]
fn earlier_designs_keep_their_place_and_new_ones_follow() {
    let first: Vec<&str> = BUILTIN.iter().take(EARLIER.len()).map(|b| b.0).collect();
    assert_eq!(first, EARLIER);
    assert_eq!(added().count(), 65);
    let ids: BTreeSet<&str> = BUILTIN.iter().map(|b| b.0).collect();
    let names: BTreeSet<String> = ids.iter().map(|id| builtin(id).unwrap().name).collect();
    assert_eq!((ids.len(), names.len()), (BUILTIN.len(), BUILTIN.len()), "oznake in imena so različni");
    let rectangles = added().filter(|id| matches!(builtin(id).unwrap().shape, Shape::Rect { .. })).count();
    assert!(rectangles >= 14, "{rectangles}");
}

#[test]
fn every_added_design_has_a_description_and_fits_a_built_in_sheet() {
    let sheets = sheet::builtin_sheets();
    for id in added() {
        let t = builtin(id).unwrap();
        assert!(!t.description.is_empty(), "{id}");
        assert!(sheets.iter().any(|s| s.accepts(&t)), "{id}: ni pole za {:?}", t.shape);
    }
}

#[test]
fn every_added_design_passes_the_rules_with_long_honey_names() {
    let mut wrong = Vec::new();
    for id in added() {
        let t = builtin(id).unwrap();
        for kind in NAMES {
            let mut f = Fields::reference();
            f.kind = kind.into();
            let r = render(&t, &f.values_for(&t), &Options::default());
            let found = rules::check(&t, &f, &r);
            // ime se sme le zožiti, ne pa pomanjšati
            if !(found.is_empty() && r.problems.is_empty() && r.warnings.is_empty()) {
                wrong.push(format!("{id} {kind}: {found:?} {:?} {:?}", r.problems, r.warnings));
            }
            let pm = output::rasterize(&r.svg(true), 2.0, false).unwrap();
            assert!(pm.width() > 30 && pm.height() > 30, "{id}");
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Novi dizajni prenesejo tudi dolgo vrstico polnilca: brez opozoril in brez pomanjšanega besedila.
#[test]
fn newest_designs_pass_the_rules_with_a_long_packer_line() {
    let mut wrong = Vec::new();
    for (id, _) in &BUILTIN[BUILTIN.len() - PRO..] {
        let t = builtin(id).unwrap();
        for kind in NAMES {
            let mut f = Fields::reference();
            f.kind = kind.into();
            f.subtitle = "LATE BLOSSOM HONEY".into();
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

/// Vsak od njih uporablja sliko iz knjižnice, obvezni podatki pa so v berljivih pisavah.
#[test]
fn newest_designs_use_gallery_pictures_and_plain_fonts_for_the_law_text() {
    let plain: Vec<&str> = CATEGORIES.iter().take(3).flat_map(|c| c.1.iter().copied()).collect();
    for (id, _) in &BUILTIN[BUILTIN.len() - PRO..] {
        let t = builtin(id).unwrap();
        assert!(t.elements.iter().any(|l| matches!(&l.el, Element::Image { file, .. } if clipart::named(file).is_some())), "{id}");
        let keys = ["{kolicina}", "{rok}", "{lot}", "{drzava}", "{ime}", "{polnilec}", "{naslov}", "{navodilo"];
        for l in &t.elements {
            let Element::Text(te) = &l.el else { continue };
            if te.runs.iter().any(|r| keys.iter().any(|k| r.text.contains(k))) {
                assert!(te.runs.iter().all(|r| plain.contains(&r.font.as_str())), "{id}: {}", te.id);
            }
        }
    }
}
