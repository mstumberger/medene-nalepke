//! Vgrajene pisave in izbirnik pisav.
mod common;

use common::Temp;
use medene_nalepke::app::editor::fontpicker::{self, list, PAIRS};
use medene_nalepke::config::{Config, MAX_RECENT_FONTS};
use medene_nalepke::fonts::{self, FamilyInfo};
use medene_nalepke::template::{self, Element, RunDef};
use medene_nalepke::text::{self, Run};
use std::fs;
use std::path::PathBuf;

/// Pisave, ki so bile v programu že prej; vse druge so dodane in štejejo v omejitev velikosti.
const ORIGINAL: [&str; 5] = ["barlow", "barlow-condensed", "nunito", "rokkitt", "jetbrains-mono"];

fn faces() -> Vec<(String, u16, bool)> {
    fonts::families().into_iter().flat_map(|f| f.faces.into_iter().map(move |(w, i)| (f.name.clone(), w, i))).collect()
}

fn run(family: &str, weight: u16, italic: bool, text: &str) -> Run {
    Run { text: text.into(), family: family.into(), weight, italic, size: 10.0, tracking: 0.0, color: "#000000".into(), xscale: 1.0 }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fonts")
}

#[test]
fn every_embedded_font_has_the_slovenian_letters() {
    for (family, weight, italic) in faces() {
        let font = fonts::find(&family, weight, italic);
        for c in "čšžČŠŽćđĆĐ°0123456789".chars() {
            assert!(font.face.glyph_index(c).is_some(), "{family} {weight}: manjka {c}");
        }
    }
}

#[test]
fn every_offered_weight_is_a_real_one() {
    for (family, weight, italic) in faces() {
        let font = fonts::find(&family, weight, italic);
        assert_eq!((font.family, font.weight, font.italic), (family.as_str(), weight, italic));
    }
    // dva reza iste družine sta res različna, tudi kadar sta iz ene spremenljive pisave
    for f in fonts::families() {
        let upright: Vec<u16> = f.faces.iter().filter(|x| !x.1).map(|x| x.0).collect();
        let drawn: Vec<String> = upright
            .iter()
            .map(|&w| {
                let r = run(&f.name, w, false, "Gozdni med");
                let total = text::width(std::slice::from_ref(&r));
                text::place(&[r], total, |d| (d, 0.0, 0.0), None)
            })
            .collect();
        for pair in drawn.windows(2) {
            assert_ne!(pair[0], pair[1], "{}: {upright:?}", f.name);
        }
    }
}

#[test]
fn text_renders_in_every_face() {
    const SAMPLE: &str = "Gozdni med 450 g ČŠŽ čšž";
    let mut wrong = Vec::new();
    for (family, weight, italic) in faces() {
        let r = run(&family, weight, italic, SAMPLE);
        let total = text::width(std::slice::from_ref(&r));
        let m = text::metrics(&family, weight, italic);
        let ok = total > 40.0
            && total < 250.0
            && text::place(&[r], total, |d| (d, 0.0, 0.0), None).contains("<path")
            && m.cap_height > 0.4
            && m.cap_height < 1.0
            && m.x_height > 0.2
            && m.ascender > 0.5
            && m.descender >= 0.0
            && m.ascender + m.descender < 2.0;
        if !ok {
            wrong.push(format!("{family} {weight}: širina {total:.0}, {m:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_built_in_family_has_one_category_licence_and_size_fits() {
    let families = fonts::families();
    let listed: Vec<&str> = fonts::CATEGORIES.iter().flat_map(|c| c.1.iter().copied()).collect();
    for f in &families {
        assert_eq!(listed.iter().filter(|n| **n == f.name).count(), 1, "{}", f.name);
    }
    assert_eq!(listed.len(), families.len());
    let provenance = fs::read_to_string(root().join("seznam-pisav/LICENSE")).unwrap();
    let mut added = 0;
    for name in &listed {
        let dir = root().join(name);
        assert!(fs::metadata(dir.join("LICENSE")).unwrap().len() > 1000, "{name}");
        if ORIGINAL.contains(name) {
            continue;
        }
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "ttf" || e == "gz") {
                added += fs::metadata(&path).unwrap().len();
                let file = format!("{name}/{}", path.file_name().unwrap().to_string_lossy());
                assert!(provenance.contains(&file), "{file} ni na seznamu");
            }
        }
    }
    // toliko večji je program za prenos
    assert!(added <= 48_000_000, "dodane pisave: {added} B");
}

/// Stisnjene pisave so nespremenjene: razširjena datoteka ima vsoto, zapisano na seznamu virov.
#[test]
fn packed_fonts_match_their_recorded_checksums() {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let provenance = fs::read_to_string(root().join("seznam-pisav/LICENSE")).unwrap();
    let files: Vec<(&str, &str)> = provenance
        .split("\n\n")
        .filter_map(|entry| {
            let field = |name: &str| entry.lines().find_map(|l| l.trim().strip_prefix(name));
            Some((field("datoteka: ")?, field("SHA-256 (razširjena datoteka .ttf): ")?))
        })
        .collect();
    assert!(files.len() > 300, "{}", files.len());
    for (file, sum) in files {
        let mut data = Vec::new();
        flate2::read::GzDecoder::new(fs::File::open(root().join(file)).unwrap()).read_to_end(&mut data).unwrap();
        let hex: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, sum, "{file}");
    }
}

/// Dizajn iz starejše različice z debelino, ki je takrat ni bilo, ostane videti enak.
#[test]
fn older_designs_keep_the_weight_they_were_drawn_with() {
    for (family, weight, drawn) in [("source-sans-3", 600, 700), ("source-sans-3", 500, 400), ("bitter", 800, 700), ("playfair-display", 800, 700)] {
        assert_eq!(fonts::find(family, weight, false).weight, drawn, "{family}");
    }
}

#[test]
fn groups_can_be_shown_alone() {
    let all = list(&fonts::families(), "", &["lora".into()], &[]);
    for (group, names) in fonts::CATEGORIES.iter() {
        let shown = fontpicker::only(all.clone(), Some(group));
        assert_eq!(shown.iter().map(|e| e.family.as_str()).collect::<Vec<_>>(), *names);
    }
    assert_eq!(fontpicker::only(all.clone(), Some("Nedavne")).len(), 1);
    assert_eq!(fontpicker::only(all.clone(), None), all);
}

#[test]
fn unknown_family_still_falls_back_to_barlow() {
    let font = fonts::find("Neznana Pisava", 700, false);
    assert_eq!((font.family, font.weight), ("barlow", 700));
}

fn names(families: &[FamilyInfo], query: &str) -> Vec<String> {
    list(families, query, &[], &[]).into_iter().map(|e| e.family).collect()
}

#[test]
fn search_ignores_case_and_diacritics_and_finds_categories() {
    let f = fonts::families();
    assert_eq!(names(&f, "PLAYFAIR"), ["playfair-display", "playfair-display-sc"]);
    assert_eq!(names(&f, "ibm plex mono"), ["ibm-plex-mono"]);
    assert_eq!(names(&f, "eb gar"), ["eb-garamond"]);
    let hand = fonts::CATEGORIES.iter().find(|c| c.0 == "Ročne").unwrap().1.clone();
    assert!(hand.len() > 10 && hand.contains(&"caveat"));
    for query in ["ročne", "rocne", "ROČNE"] {
        assert_eq!(names(&f, query), hand, "{query}");
    }
    assert!(names(&f, "xyz").is_empty());
    assert_eq!(names(&f, "").len(), f.len());
}

#[test]
fn recents_and_favourites_come_first_and_persist() {
    let mut cfg = Config::default();
    for name in ["lora", "lobster", "bitter", "kalam", "oswald", "poppins", "lora"] {
        cfg.touch_font(name);
    }
    assert_eq!(cfg.font_recent.len(), MAX_RECENT_FONTS);
    assert_eq!(cfg.font_recent[0], "lora");
    cfg.toggle_favourite_font("caveat");
    cfg.toggle_favourite_font("pacifico");
    cfg.toggle_favourite_font("caveat");
    let dir = Temp::new();
    let store = dir.store();
    store.save(&cfg).unwrap();
    let back = store.load();
    assert_eq!((back.font_recent.clone(), back.font_favorites.clone()), (cfg.font_recent.clone(), vec!["pacifico".to_string()]));

    // ročno popravljena datoteka s predolgim seznamom se ob branju skrajša
    dir.write("nastavitve/nastavitve.toml", b"font_recent = [\"a\", \"b\", \"c\", \"d\", \"e\", \"f\", \"g\"]\n");
    assert_eq!(store.load().font_recent.len(), MAX_RECENT_FONTS);

    // izbrisana uvožena pisava se ne pokaže med nedavnimi
    let entries = list(&fonts::families(), "", &["ni-je-vec".into(), "lora".into()], &back.font_favorites);
    assert_eq!((entries[0].group, entries[0].family.as_str()), ("Nedavne", "lora"));
    assert_eq!((entries[1].group, entries[1].family.as_str()), ("Priljubljene", "pacifico"));
    assert_eq!(entries[2].group, "Serifne");
}

#[test]
fn pairs_change_the_title_and_smaller_texts() {
    let families = fonts::families();
    let original = template::builtin("klasicna-okrogla-60").unwrap();
    let biggest = |el: &Element| match el {
        Element::Text(t) => t.runs.iter().map(|r| r.size).reduce(f64::max),
        _ => None,
    };
    let title = (0..original.elements.len()).max_by(|&a, &b| biggest(&original.elements[a].el).partial_cmp(&biggest(&original.elements[b].el)).unwrap()).unwrap();
    let limit = biggest(&original.elements[title].el).unwrap();
    for &(head, body) in PAIRS {
        let mut t = original.clone();
        fontpicker::apply_pair(&mut t, title, &families, (head, body));
        for (i, l) in t.elements.iter().enumerate() {
            let Element::Text(te) = &l.el else { continue };
            for (r, run) in te.runs.iter().enumerate() {
                assert!(families.iter().any(|f| f.name == run.font && f.faces.contains(&(run.weight, run.italic))), "{}", run.font);
                if i == title {
                    assert_eq!(run.font, head);
                } else if biggest(&original.elements[i].el).unwrap() < limit && !l.locked {
                    assert_eq!(run.font, body);
                    let Element::Text(before) = &original.elements[i].el else { unreachable!() };
                    let x = |r: &RunDef| r.size * text::metrics(&r.font, r.weight, r.italic).x_height;
                    assert!(x(run) >= x(&before.runs[r]) - 1e-9, "{body}: male črke so nižje");
                } else {
                    let Element::Text(before) = &original.elements[i].el else { unreachable!() };
                    assert_eq!(run.font, before.runs[r].font);
                }
            }
        }
    }
}
