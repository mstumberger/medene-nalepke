//! Dodani vgrajeni dizajni: vsak se naloži, nariše in z vzorčnimi podatki ustreza pravilom, tudi z
//! dolgimi imeni medu.
use medene_nalepke::app::{DesignGroup, Groups, FESTIVE, NEWEST};
use medene_nalepke::config::TemplateEntry;
use medene_nalepke::fonts::CATEGORIES;
use medene_nalepke::model::{english_for, Fields, HONEY_TYPES};
use medene_nalepke::render::{render, Options};
use medene_nalepke::sheet;
use medene_nalepke::template::{builtin, preview_kind, theme, Element, Shape, Theme, BUILTIN};
use medene_nalepke::{clipart, output, rules};
use std::collections::{BTreeMap, BTreeSet};

/// Dizajni, ki so bili v programu že prej; ostanejo na začetku in v istem vrstnem redu (za njimi so
/// njihove različice brez prevoda).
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

/// Dizajni z novimi pisavami in slikami iz knjižnice, ki so bili najnovejši pred okroglimi.
const PRO: [&str; 24] = [
    "butik-slonokoscena-92x76", "butik-temna-80", "crni-salon-64x72", "lekarna-pri-cebeli-64x72", "zeliscarski-list-99x68",
    "stara-etiketa-95x53", "cmrlj-crno-bel-99x57", "sodobna-bela-80", "zrak-okrogla-60", "stolpec-192x62", "trznica-99x93",
    "veliki-plakat-99x139", "sejemski-krog-92", "kmecka-hisa-99x68", "tabla-okrogla-80", "sivkin-vrt-64x72", "zlati-podpis-76",
    "makov-ples-ovalna-90x135", "zeleni-trak-145x17", "soncni-krog-69", "deteljica-65", "strojepis-kraft-99x57", "postni-zig-60",
    "cebelnjak-95",
];

/// Okrogle nalepke z angleškim imenom medu; te nimajo različice brez prevoda, ker so vse druge
/// nalepke iste skupine že brez njega.
const ROUND_ENGLISH: [&str; 10] = [
    "lekarna-ajda-63", "stolpec-zajbelj-80", "gozdni-rob-63", "zlata-lipa-72", "cipka-rozete-88", "vejici-ajda-72",
    "kozarec-modri-88", "hrib-gore-85", "deko-crna-80", "ptici-modra-76",
];

/// Najnovejše nalepke z angleškim imenom medu; tudi te nimajo različice brez prevoda.
const NEW_ENGLISH: [&str; 6] = [
    "amfora-crna-78", "porcelan-95x53", "stevilcnica-80", "herbarij-arnika-99x68", "osmerokotnik-80", "polmesec-76",
];

/// Prvi in zadnji od 101 okroglih dizajnov, ki stojijo tik pred najnovejšimi.
const ROUND: (&str, &str) = ("koncnica-rumena-80", "pokrov-cvet-akacija-54");

const NAMES: [&str; 4] = ["Gozdni med", "Cvetlični med", "Med lipa kostanj", "Pozno cvetlični med"];

fn added() -> impl Iterator<Item = &'static str> {
    BUILTIN.iter().map(|b| b.0).filter(|id| !EARLIER.contains(id))
}

/// 101 okroglih dizajnov, ki so bili najnovejši pred zdajšnjimi.
fn earlier_round() -> impl Iterator<Item = &'static str> {
    let at = |id: &str| BUILTIN.iter().position(|b| b.0 == id).unwrap();
    BUILTIN[at(ROUND.0)..=at(ROUND.1)].iter().map(|b| b.0)
}

/// Dizajni z novimi pisavami in slikami, okrogli za njimi in najnovejši.
fn with_pictures() -> impl Iterator<Item = &'static str> {
    PRO.into_iter().chain(earlier_round()).chain(NEWEST.iter().copied())
}

#[test]
fn earlier_designs_keep_their_place_and_new_ones_follow() {
    let first: Vec<&str> = BUILTIN.iter().map(|b| b.0).filter(|id| !id.ends_with("-sl")).take(EARLIER.len()).collect();
    assert_eq!(first, EARLIER);
    assert_eq!((BUILTIN.len(), added().count()), (306, 297));
    let ids: BTreeSet<&str> = BUILTIN.iter().map(|b| b.0).collect();
    let names: BTreeSet<String> = ids.iter().map(|id| builtin(id).unwrap().name).collect();
    assert_eq!((ids.len(), names.len()), (BUILTIN.len(), BUILTIN.len()), "oznake in imena so različni");
    let rectangles = added().filter(|id| matches!(builtin(id).unwrap().shape, Shape::Rect { .. })).count();
    assert!(rectangles >= 14, "{rectangles}");
}

/// V galeriji stoji različica brez prevoda takoj za svojim izvirnikom, ne vse na kupu.
#[test]
fn a_twin_without_english_stands_right_after_its_original() {
    let mut twins = 0;
    for (i, (id, _)) in BUILTIN.iter().enumerate() {
        let Some(original) = id.strip_suffix("-sl") else { continue };
        assert_eq!(BUILTIN[i - 1].0, original);
        twins += 1;
    }
    assert_eq!(twins, 67);
}

/// »Nove« so natanko zadnji dizajni v seznamu: vse oblike, prevod ima le nekaj njih. Pred njimi stojijo
/// okrogle nalepke.
#[test]
fn the_newest_designs_come_in_every_shape_and_few_carry_english() {
    let last: Vec<&str> = BUILTIN[BUILTIN.len() - NEWEST.len()..].iter().map(|b| b.0).collect();
    assert_eq!(last, NEWEST);
    assert_eq!(NEWEST.len(), 40);
    let count = |is: fn(&Shape) -> bool| NEWEST.iter().filter(|id| is(&builtin(id).unwrap().shape)).count();
    let shapes = [
        count(|s| matches!(s, Shape::Round { .. })),
        count(|s| matches!(s, Shape::Rect { .. })),
        count(|s| matches!(s, Shape::Ellipse { .. })),
        count(|s| matches!(s, Shape::Amphora { .. })),
    ];
    assert_eq!(shapes, [14, 12, 8, 6]);
    assert_eq!(BUILTIN[BUILTIN.len() - NEWEST.len() - 1].0, ROUND.1);
    assert_eq!(earlier_round().count(), 101);
    assert!(earlier_round().all(|id| matches!(builtin(id).unwrap().shape, Shape::Round { .. })));
    let english: Vec<&str> = NEWEST.iter().copied().filter(|id| builtin(id).unwrap().has_english()).collect();
    assert_eq!(english, NEW_ENGLISH);
    let english: Vec<&str> = earlier_round().filter(|id| builtin(id).unwrap().has_english()).collect();
    assert_eq!(english, ROUND_ENGLISH);
}

/// Galerija kaže različne vrste medu: vsak vgrajeni dizajn ima svojo, z ustreznim prevodom, sosednja
/// izvirnika pa nikoli iste.
#[test]
fn the_catalogue_shows_many_honey_types() {
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    let mut before = None;
    for (id, _) in BUILTIN {
        let kind = preview_kind(id).unwrap_or_else(|| panic!("{id}: ni vrste medu za sliko v galeriji"));
        assert!(HONEY_TYPES.iter().any(|h| h.0 == kind), "{id}: {kind}");
        assert!(english_for(kind).is_some(), "{id}: {kind}");
        // različica brez prevoda sme kazati isto kot njen izvirnik, ker je na sliki ista rastlina
        assert!(before != Some(kind) || id.ends_with("-sl"), "{id}: {kind} kot sosednja kartica");
        before = Some(kind);
        *count.entry(kind).or_default() += 1;
    }
    assert!(count.len() >= 10, "{count:?}");
    assert!(count.values().all(|n| n * 4 <= BUILTIN.len()), "{count:?}");
    assert_eq!(preview_kind("ni-takega-dizajna"), None);
}

#[test]
fn every_added_design_has_a_description_and_fits_a_built_in_sheet() {
    let sheets = sheet::builtin_sheets();
    for id in added() {
        let t = builtin(id).unwrap();
        assert!(!t.description.is_empty(), "{id}");
        // amfora in kozarec se izrežeta po črti in nimata svoje pole (za kozarec glej tests/kozarec.rs)
        let by_line = matches!(t.shape, Shape::Amphora { .. } | Shape::Jar { .. });
        assert!(by_line || sheets.iter().any(|s| s.accepts(&t)), "{id}: ni pole za {:?}", t.shape);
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
            // prazen okvir za ročni vpis dobi natanko eno opozorilo, tako kot njegov izvirnik
            let by_hand = id == "rocna-kolicina-sl" && found.len() == 1 && found[0].text.starts_with("Na nalepki je prazen okvir");
            if !((found.is_empty() || by_hand) && r.problems.is_empty() && r.warnings.is_empty()) {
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
    for id in with_pictures() {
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
    for id in with_pictures() {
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

/// Dizajn s prevodom (razen okroglih in najnovejših) ima dvojnika brez njega (`-sl`): ista oblika in isti obvezni podatki, brez
/// ene same angleške besede in brez praznega mesta, kjer je bil prevod.
#[test]
fn every_design_with_english_has_a_twin_without_it() {
    let english: Vec<&str> =
        BUILTIN.iter().map(|b| b.0).filter(|id| !ROUND_ENGLISH.contains(id) && !NEW_ENGLISH.contains(id) && builtin(id).unwrap().has_english()).collect();
    let twins: Vec<&str> = BUILTIN.iter().filter_map(|b| b.0.strip_suffix("-sl")).collect();
    assert_eq!(english.len(), 67);
    assert_eq!(english, twins, "v istem vrstnem redu kot izvirniki");
    for id in english {
        let (a, b) = (builtin(id).unwrap(), builtin(&format!("{id}-sl")).unwrap());
        assert_eq!(a.shape, b.shape, "{id}");
        assert!(!b.has_english(), "{id}");
        let text = b.all_text();
        for word in ["Net weight", "Best before", "Origin", "origin", "Honey", "HONEY"] {
            assert!(!text.contains(word), "{id}: {word}");
        }
        for key in ["{kolicina}", "{rok}", "{lot}", "{drzava}", "{ime}", "{navodilo"] {
            assert!(!a.all_text().contains(key) || text.contains(key), "{id}: {key}");
        }
        assert_ne!(a.elements, b.elements, "{id}");
        assert!(!b.name.to_lowercase().contains("dvojezi"), "{id}: {}", b.name);
    }
}

/// Vsak vgrajeni dizajn je v natanko eni skupini po slogu; predtiskane nalepke imajo svojo skupino.
#[test]
fn every_built_in_design_has_a_theme_and_twins_share_it() {
    let mut sizes: BTreeMap<&str, usize> = BTreeMap::new();
    for (id, _) in BUILTIN {
        let t = builtin(id).unwrap();
        match theme(id) {
            None => assert!(t.overprint.is_some(), "{id} nima skupine"),
            Some(group) => {
                assert!(t.overprint.is_none(), "{id}");
                *sizes.entry(group.key()).or_default() += 1;
                // različica brez prevoda je v isti skupini kot izvirnik
                if let Some(original) = id.strip_suffix("-sl") {
                    assert_eq!(theme(original), Some(group), "{id}");
                }
                // ploščica »Praznične« in skupina »Praznične« kažeta iste dizajne
                assert_eq!(group == Theme::Festive, FESTIVE.contains(&id.strip_suffix("-sl").unwrap_or(id)), "{id}");
            }
        }
    }
    // nobena skupina ni prazna in nobena ne drži polovice kataloga
    assert_eq!(sizes.len(), Theme::ALL.len(), "{sizes:?}");
    assert!(sizes.values().all(|n| (10..=60).contains(n)), "{sizes:?}");
    let keys: BTreeSet<&str> = Theme::ALL.iter().map(|t| t.key()).collect();
    assert_eq!(keys.len(), Theme::ALL.len());
}

/// Skupine začetnega zaslona: vsak dizajn je v eni, vrstni red kataloga ostane, lastni so posebej.
#[test]
fn the_start_screen_groups_hold_every_design_once() {
    let mut all: Vec<TemplateEntry> =
        BUILTIN.iter().map(|(id, _)| TemplateEntry { id: id.to_string(), name: id.to_string(), builtin: true, template: builtin(id).unwrap() }).collect();
    all.push(TemplateEntry { id: "moj".into(), name: "Moj".into(), builtin: false, template: builtin(BUILTIN[0].0).unwrap() });
    let ordered: Vec<&TemplateEntry> = all.iter().rev().collect();
    let recent = vec!["moj".to_string(), BUILTIN[3].0.to_string(), "izbrisan".to_string()];
    let groups = Groups::new(&all, &ordered, &recent, false);
    assert_eq!(groups.recent.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), ["moj", BUILTIN[3].0]);
    assert_eq!(groups.own.len(), 1);
    assert_eq!(groups.count(DesignGroup::All), all.len());
    assert_eq!(groups.count(DesignGroup::Preprinted), all.iter().filter(|d| d.template.overprint.is_some()).count());
    let mut seen = BTreeSet::new();
    for group in Theme::ALL {
        let list = groups.list(DesignGroup::Theme(group));
        assert!(list.iter().all(|d| theme(&d.id) == Some(group) && seen.insert(d.id.as_str())), "{group:?}");
        // po imenu ostane vrstni red kataloga, ne glede na vrstni red zadetkov
        let places: Vec<usize> = list.iter().map(|d| BUILTIN.iter().position(|(id, _)| *id == d.id).unwrap()).collect();
        assert!(places.windows(2).all(|w| w[0] < w[1]), "{group:?}");
    }
    // po zadnji uporabi velja vrstni red zadetkov
    let by_recent = Groups::new(&all, &ordered, &recent, true);
    let classic = by_recent.list(DesignGroup::Theme(Theme::Classic));
    assert_eq!(classic.last().unwrap().id, BUILTIN[0].0);
    // zoženi zadetki zožijo tudi skupine
    let few = Groups::new(&all, &ordered[..1], &recent, false);
    assert_eq!((few.count(DesignGroup::All), few.recent.len()), (1, 1));
}
