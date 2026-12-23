//! Predtiskane pole: mere, samo besedilo na natisu, zamik, pravila po izdelkih in pomočniki.
mod common;

use common::Temp;
use medene_nalepke::app::{shape_text, AppState};
use medene_nalepke::model::{Fields, Product};
use medene_nalepke::output;
use medene_nalepke::render::{render, Options, Rendered};
use medene_nalepke::rules::{self, Finding, Level, Topic};
use medene_nalepke::sheet::{builtin_sheets, compose_svg, Calibration, RenderedSlot, SheetDef};
use medene_nalepke::template::{blank, blank_overprint, builtin, convert, Align, Element, Fixed, Shape, Template, TextEl, PREPRINTED};

fn sheet(id: &str) -> SheetDef {
    builtin_sheets().into_iter().find(|s| s.id == id).unwrap()
}

fn design(id: &str) -> Template {
    builtin(id).unwrap()
}

fn draw(t: &Template, f: &Fields) -> Rendered {
    render(t, &f.values_for(t), &Options::default())
}

fn texts(found: &[Finding], level: Level) -> Vec<&str> {
    found.iter().filter(|f| f.level == level).map(|f| f.text.as_str()).collect()
}

/// Ena pola iz datoteke z dejstvi: prva celica, korak, vrstic x stolpcev.
type Grid = (&'static str, (f64, f64), (f64, f64), (u32, u32));
/// Polje: vezava, x in y v celici (mm), velikost (pt), na sredini 35 mm širokega okvirja.
type Spot = (&'static str, f64, f64, f64, bool);

const FACTS: &[(Grid, &[Spot])] = &[
    (
        ("czs-velika", (9.2, 7.2), (95.90, 69.93), (4, 2)),
        &[
            ("{rok}", 31.0, 23.2, 9.0, false),
            ("{lot_stevilka}", 63.5, 22.2, 9.0, false),
            ("{kolicina}", 30.0, 26.2, 18.0, false),
            ("{poreklo}", 49.0, 34.7, 9.0, true),
            ("{ime}", 30.0, 52.5, 10.0, false),
            ("{ulica}", 30.0, 55.5, 10.0, false),
            ("{posta}", 30.0, 58.5, 10.0, false),
            ("{telefon}", 30.0, 61.5, 10.0, false),
        ],
    ),
    (
        ("czs-srednja", (9.1, 13.8), (96.00, 70.05), (4, 2)),
        &[
            ("{rok}", 35.5, 13.8, 9.0, false),
            ("{lot_stevilka}", 60.8, 11.5, 9.0, false),
            ("{kolicina}", 34.0, 17.0, 18.0, false),
            ("{vrsta_kratko}", 25.0, 27.0, 18.0, false),
            ("{poreklo}", 44.0, 23.8, 9.0, true),
            ("{ime}", 22.5, 38.0, 9.0, false),
            ("{ulica}", 22.5, 40.5, 9.0, false),
            ("{posta}", 22.5, 43.0, 9.0, false),
            ("{telefon}", 22.5, 45.5, 9.0, false),
        ],
    ),
    (
        ("czs-mala", (13.9, 7.2), (90.00, 57.02), (5, 2)),
        &[
            ("{rok}", 32.5, 16.4, 9.0, false),
            ("{lot_stevilka}", 55.7, 13.1, 9.0, false),
            ("{kolicina}", 29.5, 20.8, 18.0, false),
            ("{vrsta_kratko}", 15.0, 27.0, 18.0, true),
            ("{poreklo}", 42.5, 23.4, 9.0, true),
            ("{ime}", 19.0, 36.8, 8.0, false),
            ("{ulica}", 19.0, 38.9, 8.0, false),
            ("{posta}", 19.0, 41.0, 8.0, false),
            ("{telefon}", 19.0, 43.5, 8.0, false),
        ],
    ),
    (
        ("czs-likerji", (4.1, 0.7), (96.20, 73.01), (4, 2)),
        &[
            ("{alkohol}", 77.0, 22.0, 9.0, false),
            ("{vrsta_kratko}", 36.0, 27.2, 18.0, true),
            ("{lot_stevilka}", 70.5, 29.5, 9.0, false),
            ("{ime}", 36.0, 53.2, 9.0, true),
            ("{ulica}", 36.2, 56.2, 9.0, true),
            ("{posta}", 36.2, 59.2, 9.0, true),
            ("{telefon}", 36.2, 62.2, 9.0, true),
            ("{kolicina}", 76.0, 60.8, 18.0, false),
        ],
    ),
    (
        ("czs-cvetni-prah", (9.3, 14.9), (96.00, 70.05), (4, 2)),
        &[
            ("{rok}", 35.5, 13.8, 9.0, false),
            ("{lot_stevilka}", 60.8, 11.5, 9.0, false),
            ("{kolicina}", 34.0, 16.0, 18.0, false),
            ("{vrsta_kratko}", 23.2, 21.2, 12.0, false),
            ("{poreklo}", 44.5, 22.8, 9.0, true),
            ("{ime}", 22.5, 38.0, 9.0, false),
            ("{ulica}", 22.5, 40.5, 9.0, false),
            ("{posta}", 22.5, 43.0, 9.0, false),
            ("{telefon}", 22.5, 45.5, 9.0, false),
            ("{hladilnik_1}", 57.0, 39.7, 9.0, false),
            ("{hladilnik_2}", 57.0, 43.0, 9.0, false),
        ],
    ),
];

fn text_layers(t: &Template) -> Vec<&TextEl> {
    t.elements.iter().map(|l| match &l.el { Element::Text(te) => te, other => panic!("ni besedilo: {other:?}") }).collect()
}

#[test]
fn grids_and_field_positions_match_the_facts() {
    assert_eq!(FACTS.len(), PREPRINTED.len());
    let near = |a: f64, b: f64, what: &str| assert!((a - b).abs() < 0.01, "{what}: {a} namesto {b}");
    for ((id, first, pitch, (rows, cols)), spots) in FACTS {
        let (s, t) = (sheet(id), design(id));
        assert!(s.preprinted && s.die_cut && s.accepts(&t) && s.made_for(&t), "{id}");
        assert_eq!((s.rows, s.cols), (*rows, *cols), "{id}");
        near(s.nominal.pitch_x, pitch.0, id);
        near(s.nominal.pitch_y, pitch.1, id);
        let layers = text_layers(&t);
        assert_eq!(layers.len(), spots.len(), "{id}");
        let centres = s.centres(&s.nominal);
        for (binding, x, y, pt, centred) in *spots {
            let te = layers.iter().find(|te| te.runs[0].text == *binding).unwrap_or_else(|| panic!("{id}: manjka {binding}"));
            // velikost v orodju; vrstice naslova so pri nas malo manjše, da se ne dotikajo
            let size = pt * 0.3528;
            let close = ["{ime}", "{ulica}", "{posta}", "{telefon}"].contains(binding);
            near(te.runs[0].size, size * if close { 0.885 } else { 1.0 }, binding);
            assert_eq!(te.runs[0].color, "#000000");
            assert_eq!(te.align, if *centred { Align::Center } else { Align::Left }, "{id} {binding}");
            if *centred {
                near(te.max_width, 35.0, binding);
            }
            // prva in zadnja nalepka na strani
            for (k, col, row) in [(0, 0, 0), (centres.len() - 1, cols - 1, rows - 1)] {
                let cell = (first.0 + f64::from(col) * pitch.0, first.1 + f64::from(row) * pitch.1);
                let left = if *centred { x + 17.5 } else { *x };
                near(centres[k].0 + te.x, cell.0 + left, binding);
                // y v orodju je zgornji rob vrstice, pri nas osnovnica
                near(centres[k].1 + te.y - 0.91 * size, cell.1 + y, binding);
            }
        }
    }
}

/// Na natisu so samo črke: poti s polnilom, brez ozadja, slik, izrezov in črt.
fn only_letters(svg: &str) {
    for tag in ["<image", "<rect", "<circle", "<line", "<polygon", "<ellipse", "stroke=", "Gradient"] {
        assert!(!svg.contains(tag), "{tag}: {svg:.300}");
    }
    assert!(svg.contains("<path"));
}

#[test]
fn overprint_prints_only_text() {
    for (id, _) in PREPRINTED {
        let (t, s) = (design(id), sheet(id));
        let r = draw(&t, &Fields::reference());
        assert!(r.overprint && r.problems.is_empty());
        only_letters(&r.body);
        assert!(!r.body.contains("<defs"));
        let slots = [Some(RenderedSlot { key: 0, rendered: &r })];
        // <rect> je samo v izrezu, ki preprečuje poseg v sosednjo nalepko
        let page = compose_svg(&slots, &s, &s.nominal, false);
        assert_eq!((page.matches("<rect").count(), page.matches("<clipPath").count()), (1, 1));
        assert!(!page.contains("stroke=") && !page.contains("predtiskano"));
        // predogled ima podlago, natis ne
        let preview = compose_svg(&slots, &s, &s.nominal, true);
        assert!(preview.contains("#D2D2D2") && !page.contains("#D2D2D2"));
        assert!(r.preview_svg(true).contains("#D2D2D2") && !r.svg(true).contains("#D2D2D2"));
        output::pdf(&page).unwrap();
    }
}

/// Okrasi, ki ostanejo v dizajnu po preklopu na dotisk, se ne natisnejo.
#[test]
fn artwork_in_an_overprint_design_is_ignored() {
    let mut t = builtin("klasicna-pravokotna").unwrap();
    assert!(!draw(&t, &Fields::reference()).overprint);
    t.overprint = Some(Default::default());
    let r = draw(&t, &Fields::reference());
    // obrobljene črke dizajna ostanejo, okrasi in ozadje ne
    for tag in ["<circle", "<polygon", "<defs", "Gradient", "<g opacity"] {
        assert!(!r.body.contains(tag), "{tag}");
    }
    assert!(r.items.iter().zip(&t.elements).all(|(item, l)| item.is_none() || matches!(l.el, Element::Text(_))));
    assert!(r.problems.is_empty());
    // brez črte za rezanje tudi na poli, ki ni izrezana
    let plain = SheetDef { die_cut: false, preprinted: true, ..sheet("czs-velika") };
    let page = compose_svg(&[Some(RenderedSlot { key: 0, rendered: &r })], &plain, &plain.nominal, false);
    assert!(!page.contains("#777777") && !page.contains("obrez"));
}

#[test]
fn color_of_a_field_can_be_changed() {
    let mut t = design("czs-velika");
    let Element::Text(te) = &mut t.elements[0].el else { panic!() };
    te.runs[0].color = "#1133AA".into();
    assert!(draw(&t, &Fields::reference()).body.contains("#1133AA"));
}

#[test]
fn only_overprint_designs_go_on_preprinted_sheets() {
    let s = sheet("czs-velika");
    let shape = design("czs-velika").shape;
    assert!(!s.accepts(&blank(shape.clone(), "navaden")));
    let own = blank_overprint(shape.clone(), "moj", "czs-velika");
    assert!(s.accepts(&own) && s.made_for(&own));
    // samo besedilo ne sodi na navaden list, na katerem ni ničesar
    assert!(!SheetDef::auto_for(&shape).accepts(&own));
    assert!(own.elements.iter().all(|l| matches!(l.el, Element::Text(_))));
}

#[test]
fn choosing_a_preprinted_design_brings_its_own_sheet() {
    let tmp = Temp::new();
    let mut state = AppState::new(tmp.store());
    // srednja in cvetni prah imata enako velike nalepke, a različna robova
    for id in ["czs-srednja", "czs-cvetni-prah", "czs-srednja", "czs-velika", "czs-likerji", "czs-mala"] {
        state.choose_design(id);
        state.fill_simple();
        assert_eq!(state.sheet().id, id);
        assert_eq!(state.misfit(id), None);
    }
    state.choose_design("klasicna-pravokotna");
    state.fill_simple();
    assert!(!state.sheet().preprinted);
    // navaden dizajn na potiskani poli ustavi tisk
    state.set_sheet("czs-velika");
    assert!(state.misfit("klasicna-pravokotna").unwrap().contains("že potiskane"));
}

#[test]
fn preprinted_data_is_not_demanded_again() {
    for id in ["czs-velika", "czs-srednja", "czs-mala"] {
        let t = design(id);
        let mut f = Fields::reference();
        f.quantity = t.overprint.as_ref().unwrap().quantity.clone();
        let found = rules::check_label(&t, &f, &draw(&t, &f));
        assert!(found.is_empty(), "{id}: {found:?}");
        // država na nalepki in v podatkih se morata ujemati
        f.country = "Hrvaška".into();
        let found = rules::check_label(&t, &f, &draw(&t, &f));
        assert!(found.iter().any(|x| x.level == Level::Block && x.topic == Topic::Origin), "{id}");
    }
    // kar ni označeno kot natisnjeno, mora biti na dizajnu
    let mut t = design("czs-velika");
    t.overprint.as_mut().unwrap().printed.retain(|p| *p != Fixed::Ime);
    let f = Fields::reference();
    let found = rules::check_label(&t, &f, &draw(&t, &f));
    assert!(texts(&found, Level::Block).iter().any(|x| x.contains("vrsta medu")), "{found:?}");
    // naslov brez pošte ni popoln
    let mut t = design("czs-velika");
    t.elements.retain(|l| !matches!(&l.el, Element::Text(te) if te.runs[0].text == "{posta}"));
    let found = rules::check_label(&t, &f, &draw(&t, &f));
    assert!(texts(&found, Level::Block).iter().any(|x| x.contains("pošta in kraj")), "{found:?}");
}

#[test]
fn short_bindings_for_preprinted_captions() {
    let mut f = Fields::reference();
    f.kind = "Cvetlični med".into();
    f.region = "gorenjski".into();
    let v = f.values();
    let get = |k: &str| v[k].as_str();
    assert_eq!((get("vrsta_kratko"), get("lot_stevilka"), get("poreklo")), ("cvetlični", "4/2026", "gorenjski"));
    assert_eq!((get("ulica"), get("posta")), ("Glavna ulica 1", "1000 Ljubljana"));
    // brez posebnega prostora gre pokrajina k državi, država ostane
    let t = builtin("klasicna-pravokotna").unwrap();
    assert_eq!(f.values_for(&t)["drzava"], "Slovenija (gorenjski med)");
    assert_eq!(f.values_for(&design("czs-velika"))["drzava"], "Slovenija");
    f.country = "Hrvaška".into();
    assert_eq!((f.values()["poreklo"].as_str(), f.values_for(&t)["drzava"].as_str()), ("", "Hrvaška"));
}

#[test]
fn overprint_survives_saving_and_resizing() {
    let tmp = Temp::new();
    let store = tmp.store();
    let t = design("czs-mala");
    let id = store.save_template("Moja mala", &t).unwrap();
    let back = store.find_template(&id).unwrap().template;
    assert_eq!(back.overprint, t.overprint);
    let (big, dropped) = convert(&t, &Shape::Rect { width: 80.0, height: 60.0, corner_r: 0.0, bleed: 0.0 });
    assert!(dropped.is_empty() && big.overprint == t.overprint);
    assert_eq!(shape_text(&big.shape), "Pravokotna 80 x 60 mm");
    // nezaupljiva datoteka
    let mut odd = t.clone();
    odd.overprint.as_mut().unwrap().country = "x\n".repeat(500);
    assert!(odd.sanitized().overprint.unwrap().country.len() <= 80);
    // dizajni brez novega ključa se berejo kot prej
    assert!(builtin("klasicna-ovalna").unwrap().overprint.is_none());
    assert!(!builtin("klasicna-ovalna").unwrap().to_toml().contains("overprint"));
}

/// Nastavitve in pole, zapisane pred predtiskanimi nalepkami.
#[test]
fn old_files_still_load() {
    let tmp = Temp::new();
    tmp.write(
        "nastavitve/nastavitve.toml",
        b"template_id = \"klasicna-ovalna\"\nstart_slot = 3\n[fields]\nkind = \"Lipov med\"\nquantity = \"450 g\"\nlot = \"L/7/2026\"\ncountry = \"Slovenija\"\n",
    );
    tmp.write(
        "nastavitve/pole.toml",
        b"[[sheet]]\nid = \"moja\"\nname = \"Moja\"\ncols = 2\nrows = 2\ndiameter = 60.0\nnominal = { left = 10.0, top = 10.0, pitch_x = 70.0, pitch_y = 70.0 }\n",
    );
    let (cfg, error) = tmp.store().load_report();
    assert_eq!(error, None);
    assert_eq!((cfg.template_id.as_str(), cfg.start_slot, cfg.fields.kind.as_str()), ("klasicna-ovalna", 3, "Lipov med"));
    assert_eq!((cfg.fields.product, cfg.fields.region.as_str(), cfg.fields.cold), (Product::Honey, "", false));
    assert!(tmp.store().sheets().iter().any(|s| s.id == "moja" && !s.preprinted));
}

#[test]
fn old_sheets_are_not_preprinted() {
    assert_eq!(builtin_sheets().iter().filter(|s| s.preprinted).count(), 5);
    let old = sheet("L7104REV");
    assert!(!old.preprinted);
    let c = Calibration { left: 1.0, top: 2.0, pitch_x: 3.0, pitch_y: 4.0 };
    assert_eq!(c.offset(0.0, 0.0), c);
}
