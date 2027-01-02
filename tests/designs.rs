//! Dodani vgrajeni dizajni: vsak se naloži, nariše in z vzorčnimi podatki ustreza pravilom, tudi z
//! dolgimi imeni medu.
use medene_nalepke::app::{DesignGroup, Groups, FESTIVE, NEWEST};
use medene_nalepke::config::TemplateEntry;
use medene_nalepke::fonts::CATEGORIES;
use medene_nalepke::model::{english_for, Fields, HONEY_TYPES};
use medene_nalepke::render::{render, Options};
use medene_nalepke::sheet;
use medene_nalepke::template::{builtin, preview_kind, theme, Element, Shape, Template, Theme, BUILTIN};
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

/// Dizajni vseh oblik med okroglimi in zdajšnjimi najnovejšimi.
const MIXED: [&str; 40] = [
    "jantarni-rob-99x57", "cetrtine-80", "amfora-crna-78", "cesnjeva-veja-69", "smrekova-ovalna-90x62",
    "velike-crke-99x68", "polno-satje-80", "porcelan-95x53", "diagonala-80", "stevilcnica-80", "herbarij-arnika-99x68",
    "amfora-lipa-78", "terakota-92x76", "pikcasta-66", "osmerokotnik-80", "obrazec-76", "lesorez-kos-99x93",
    "retro-napis-95x53", "medeni-valovi-72", "stampiljka-kraft-64x72", "amfora-bela-78", "plastnice-85",
    "razglednica-105x74", "ajdovo-polje-92x76", "crno-bela-63", "ovoj-satje-200x60", "zastavica-72",
    "soncnicno-polje-90x135", "secesija-64x72", "amfora-kraft-78", "okno-v-poletje-80", "tanka-crta-99x42",
    "velik-cvet-80", "matica-sepija-90x62", "velika-kolicina-69", "solski-zvezek-99x68", "crna-ovalna-95x53",
    "amfora-pas-78", "polmesec-76", "amfora-travnik-78",
];

/// Nalepke iz [`MIXED`] z angleškim imenom medu; tudi te nimajo različice brez prevoda.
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
    PRO.into_iter().chain(earlier_round()).chain(MIXED).chain(NEWEST.iter().copied())
}

#[test]
fn earlier_designs_keep_their_place_and_new_ones_follow() {
    let first: Vec<&str> = BUILTIN.iter().map(|b| b.0).filter(|id| !id.ends_with("-sl")).take(EARLIER.len()).collect();
    assert_eq!(first, EARLIER);
    assert_eq!((BUILTIN.len(), added().count()), (321, 312));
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

/// Vrstni red: okrogle, mešane, na koncu natanko »Nove«. Med mešanimi so vse oblike, prevod ima le nekaj njih.
#[test]
fn groups_follow_each_other_and_few_carry_english() {
    let ids: Vec<&str> = BUILTIN.iter().map(|b| b.0).collect();
    let (rest, last) = ids.split_at(ids.len() - NEWEST.len());
    assert_eq!(last, NEWEST);
    let (rest, mixed) = rest.split_at(rest.len() - MIXED.len());
    assert_eq!(mixed, MIXED);
    assert_eq!(*rest.last().unwrap(), ROUND.1);
    let count = |list: &[&str], is: fn(&Shape) -> bool| list.iter().filter(|id| is(&builtin(id).unwrap().shape)).count();
    let shapes = |list: &[&str]| {
        [
            count(list, |s| matches!(s, Shape::Round { .. })),
            count(list, |s| matches!(s, Shape::Rect { .. })),
            count(list, |s| matches!(s, Shape::Ellipse { .. })),
            count(list, |s| matches!(s, Shape::Amphora { .. })),
            count(list, |s| matches!(s, Shape::Jar { .. })),
        ]
    };
    assert_eq!(shapes(&MIXED), [14, 12, 8, 6, 0]);
    assert_eq!(shapes(NEWEST), [1, 13, 1, 0, 24]);
    assert_eq!(earlier_round().count(), 101);
    assert!(earlier_round().all(|id| matches!(builtin(id).unwrap().shape, Shape::Round { .. })));
    let english = |list: Vec<&'static str>| -> Vec<&str> { list.into_iter().filter(|id| builtin(id).unwrap().has_english()).collect() };
    assert_eq!(english(MIXED.to_vec()), NEW_ENGLISH);
    assert_eq!(english(earlier_round().collect()), ROUND_ENGLISH);
    assert!(english(NEWEST.to_vec()).is_empty());
}

/// Pogoste pole, ki prej niso imele nobenega dizajna, ga zdaj imajo.
#[test]
fn common_office_sheets_have_a_ready_design() {
    let sheets = sheet::builtin_sheets();
    for code in ["L7160", "L7159", "L7161", "L7162", "L7163", "3474", "3652", "3484", "3653", "LP12/60SQ", "LP15/51SQ", "LP12/57R", "LP14/95OV"] {
        let s = sheets.iter().find(|s| s.code == code).unwrap_or_else(|| panic!("ni pole {code}"));
        assert!(BUILTIN.iter().any(|b| s.accepts(&builtin(b.0).unwrap())), "{code}: ni dizajna");
    }
}

fn luminance(c: [u8; 3]) -> f64 {
    let part = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * part(c[0]) + 0.7152 * part(c[1]) + 0.0722 * part(c[2])
}

fn hex(c: &str) -> [u8; 3] {
    [1, 3, 5].map(|i| u8::from_str_radix(&c[i..i + 2], 16).unwrap())
}

/// Najslabši kontrast besedila dizajna: na mestih, kjer je polna barva besedila, se primerja s sliko istega
/// dizajna brez besedila. Petina najslabših točk ne šteje (črta ali okras pod črko).
fn weakest_text(id: &str) -> Option<(f64, String)> {
    let t = builtin(id).unwrap();
    let mut bare = t.clone();
    bare.elements.retain(|l| !matches!(l.el, Element::Text(_)));
    let picture = |t: &Template| {
        let r = render(t, &Fields::reference().values_for(t), &Options::default());
        output::rasterize(&r.svg(false), 8.0, true).unwrap()
    };
    let (with, without) = (picture(&t), picture(&bare));
    let colours: BTreeSet<&str> = t
        .elements
        .iter()
        .filter_map(|l| match &l.el {
            // obrobljeno besedilo se od podlage loči z obrobo
            Element::Text(te) if te.stroke.is_none() => Some(te.runs.iter().map(|r| r.color.as_str())),
            _ => None,
        })
        .flatten()
        .collect();
    let mut found: Vec<(f64, String)> = Vec::new();
    for colour in colours {
        let ink = hex(colour);
        let mut ratios: Vec<f64> = with
            .pixels()
            .iter()
            .zip(without.pixels())
            .filter(|(a, b)| a != b && [a.red(), a.green(), a.blue()].iter().zip(ink).all(|(x, y)| x.abs_diff(y) <= 2))
            .map(|(_, b)| {
                let (x, y) = (luminance(ink), luminance([b.red(), b.green(), b.blue()]));
                (x.max(y) + 0.05) / (x.min(y) + 0.05)
            })
            .collect();
        if ratios.len() >= 20 {
            ratios.sort_by(f64::total_cmp);
            found.push((ratios[ratios.len() / 5], colour.to_string()));
        }
    }
    found.into_iter().min_by(|a, b| a.0.total_cmp(&b.0))
}

/// Besedilo se loči od podlage vsaj 4,5 : 1, enako kot besedilo v programu (`tests/theme.rs`).
#[test]
fn text_is_readable_on_its_background() {
    let ids: Vec<&str> = BUILTIN.iter().map(|b| b.0).collect();
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let work: Vec<_> = ids
            .chunks(ids.len().div_ceil(4))
            .map(|part| {
                scope.spawn(move || {
                    let weak = part.iter().filter_map(|id| weakest_text(id).filter(|w| w.0 < 4.5).map(|w| format!("{id}: {:.2} {}", w.0, w.1)));
                    weak.collect::<Vec<_>>()
                })
            })
            .collect();
        work.into_iter().flat_map(|w| w.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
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
