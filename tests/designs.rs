//! Dodani vgrajeni dizajni: vsak se naloži, nariše in z vzorčnimi podatki ustreza pravilom, tudi z
//! dolgimi imeni medu.
use medene_nalepke::model::Fields;
use medene_nalepke::render::{render, Options};
use medene_nalepke::sheet;
use medene_nalepke::template::{builtin, Shape, BUILTIN};
use medene_nalepke::{output, rules};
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

const NAMES: [&str; 4] = ["Gozdni med", "Cvetlični med", "Med lipa kostanj", "Pozno cvetlični med"];

fn added() -> impl Iterator<Item = &'static str> {
    BUILTIN.iter().skip(EARLIER.len()).map(|b| b.0)
}

#[test]
fn earlier_designs_keep_their_place_and_new_ones_follow() {
    let first: Vec<&str> = BUILTIN.iter().take(EARLIER.len()).map(|b| b.0).collect();
    assert_eq!(first, EARLIER);
    assert_eq!(added().count(), 41);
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
