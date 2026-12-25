//! Predtiskane pole: mere, samo besedilo na natisu, zamik, pravila po izdelkih in pomočniki.
mod common;

use common::Temp;
use medene_nalepke::app::{shape_text, AppState, Session};
use medene_nalepke::batch;
use medene_nalepke::config::Config;
use medene_nalepke::model::{Date, Fields, Group, Product, REGIONS};
use medene_nalepke::output;
use medene_nalepke::render::{render, Options, Rendered};
use medene_nalepke::rules::{self, Finding, Level, Topic};
use medene_nalepke::sheet::{builtin_sheets, compose_svg, tick_page_svg, Calibration, RenderedSlot, SheetDef};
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
    let c = Calibration { left: 1.0, top: 2.0, pitch_x: 3.0, pitch_y: 4.0, ..Calibration::default() };
    assert_eq!(c.offset(0.0, 0.0), c);
}

// ---------- zamik besedila ----------

fn moved(t: &Template, offset: (f64, f64)) -> Rendered {
    render(t, &Fields::reference().values_for(t), &Options { text_offset: offset, ..Options::default() })
}

#[test]
fn text_offset_moves_every_field_together() {
    let t = design("czs-srednja");
    let (still, r) = (moved(&t, (0.0, 0.0)), moved(&t, (1.5, -0.75)));
    // vse besedilo je v eni sami premaknjeni skupini
    assert_eq!(r.body, format!("<g transform=\"translate(1.500,-0.750)\">\n{}</g>\n", still.body));
    only_letters(&r.body);
    // na sliki se res premakne: 1,5 mm = 30 točk pri 20 točkah na mm
    let ink = |r: &Rendered| {
        let p = output::rasterize(&r.svg(false), 20.0, false).unwrap();
        let px = p.pixels();
        let dark = |i: &usize| px[*i].red() < 128 && px[*i].alpha() > 128;
        let w = p.width() as usize;
        let all: Vec<(usize, usize)> = (0..px.len()).filter(dark).map(|i| (i % w, i / w)).collect();
        (all.iter().map(|a| a.0).min().unwrap() as i64, all.iter().map(|a| a.1).min().unwrap() as i64)
    };
    let (a, b) = (ink(&still), ink(&r));
    assert!((b.0 - a.0 - 30).abs() <= 1 && (b.1 - a.1 + 15).abs() <= 1, "{a:?} {b:?}");
    // območje za okvir na preizkusni strani obdaja prav to besedilo
    let (x, y, ..) = still.text_area().unwrap();
    assert!((a.0 as f64 / 20.0 - x).abs() < 1.0 && (a.1 as f64 / 20.0 - y).abs() < 1.5, "{a:?} {x} {y}");
    // navadnih dizajnov zamik ne premakne, neveljavna števila ne naredijo škode
    let plain = builtin("klasicna-ovalna").unwrap();
    assert_eq!(moved(&plain, (5.0, 5.0)).body, moved(&plain, (0.0, 0.0)).body);
    assert_eq!(moved(&t, (f64::NAN, f64::INFINITY)).body, still.body);
}

#[test]
fn text_offset_belongs_to_the_design_and_is_printed() {
    let tmp = Temp::new();
    let mut state = AppState::new(tmp.store());
    state.choose_design("czs-velika");
    state.fill_simple();
    let cal = state.calibration();
    let (before, page) = (state.page_signature(&cal), state.print_svg());
    state.cfg.set_text_offset("czs-velika", 2.0, -1.0);
    assert_ne!(state.page_signature(&cal), before);
    let new = state.print_svg();
    assert!(new.contains("translate(2.000,-1.000)") && !page.contains("translate(2.000,-1.000)"));
    assert_eq!(state.export_pages(), [new]);
    // drug dizajn je nima; previsoke in pokvarjene vrednosti se omejijo
    assert_eq!(state.cfg.text_offset("czs-mala"), (0.0, 0.0));
    state.cfg.text_offsets.insert("czs-mala".into(), [900.0, f64::NAN]);
    assert_eq!(state.cfg.text_offset("czs-mala"), (20.0, 0.0));
    state.cfg.set_text_offset("czs-mala", 0.0, 0.0);
    assert!(!state.cfg.text_offsets.contains_key("czs-mala"));
    state.save().unwrap();
    assert_eq!(tmp.store().load().text_offset("czs-velika"), (2.0, -1.0));
}

#[test]
fn text_offset_follows_the_design() {
    let tmp = Temp::new();
    let mut s = Session::new(tmp.store());
    s.cfg.set_text_offset("czs-velika", 1.0, 2.0);
    let copy = s.duplicate_design("czs-velika", "Moja").unwrap();
    assert_eq!(s.cfg.text_offset(&copy), (1.0, 2.0));
    let renamed = s.rename_design(&copy, "Druga").unwrap();
    assert_eq!((s.cfg.text_offset(&renamed), s.cfg.text_offsets.contains_key(&copy)), ((1.0, 2.0), false));
    s.delete_design(&renamed).unwrap();
    assert!(!s.cfg.text_offsets.contains_key(&renamed));
    s.undo_delete().unwrap();
    assert_eq!(s.cfg.text_offset(&renamed), (1.0, 2.0));
    s.open_design("czs-velika").unwrap();
    let saved = s.save_current_as("Tretja").unwrap();
    assert_eq!(s.cfg.text_offset(&saved), (1.0, 2.0));
}

#[test]
fn tick_page_has_only_corners_and_one_frame_per_label() {
    let s = sheet("czs-velika");
    let svg = tick_page_svg(&s, &s.nominal, Some((10.0, 20.0, 60.0, 50.0)), (1.5, -2.0));
    assert_eq!((svg.matches("class=\"vogali\"").count(), svg.matches("class=\"okvir\"").count()), (8, 8));
    assert!(!svg.contains("<text") && !svg.contains("<image") && svg.matches("<path").count() == 16);
    // prvi okvir: rob nalepke + območje besedila + zamik
    let (left, top) = s.slot_origins(&s.nominal)[0];
    let first = svg.lines().find(|l| l.contains("okvir")).unwrap();
    assert!(first.contains(&format!("M{:.3},{:.3}", left + 10.0 + 1.5, top + 20.0 - 2.0)), "{first}");
    // vogali ostanejo na nalepki, ko se premakne samo besedilo
    let still = tick_page_svg(&s, &s.nominal, Some((10.0, 20.0, 60.0, 50.0)), (0.0, 0.0));
    let corners = |svg: &str| svg.lines().filter(|l| l.contains("vogali")).map(str::to_string).collect::<Vec<_>>();
    assert_eq!(corners(&svg), corners(&still));
    assert_ne!(corners(&tick_page_svg(&s, &s.nominal.offset(3.0, 0.0), None, (0.0, 0.0))), corners(&still));
    output::pdf(&svg).unwrap();
}

#[test]
fn tick_page_of_the_print_screen_uses_the_text_of_the_design() {
    let tmp = Temp::new();
    let mut state = AppState::new(tmp.store());
    assert!(state.overprint_design().is_none());
    state.choose_design("czs-likerji");
    state.fill_simple();
    assert_eq!(state.overprint_design().unwrap().id, "czs-likerji");
    let before = state.tick_page_svg();
    state.cfg.set_text_offset("czs-likerji", 0.0, 3.0);
    assert_ne!(state.tick_page_svg(), before);
    assert_eq!(state.tick_page_svg().matches("okvir").count(), 8);
}

// ---------- izdelki ----------

const TODAY: Date = Date { day: 23, month: 12, year: 2026 };

fn packed(f: Fields) -> Fields {
    let r = Fields::reference();
    Fields { packer_name: r.packer_name, packer_address: r.packer_address, packer_phone: r.packer_phone, lot: r.lot, ..f }
}

fn liqueur() -> Fields {
    Fields { kind: "sladki".into(), alcohol: "18".into(), ..packed(Fields::fresh(Group::Spirits)) }
}

fn pollen() -> Fields {
    let best_before = Date { day: 1, month: 6, year: 2027 };
    Fields { kind: "svež".into(), cold: true, best_before, ..packed(Fields::fresh(Group::Pollen)) }
}

fn found(id: &str, f: &Fields) -> Vec<Finding> {
    let t = design(id);
    let mut all = rules::check_fields_at(f, TODAY);
    all.extend(rules::check_label(&t, f, &draw(&t, f)));
    all
}

fn blocked(id: &str, f: &Fields, topic: Topic) -> bool {
    found(id, f).iter().any(|x| x.level == Level::Block && x.topic == topic)
}

#[test]
fn liqueur_has_its_own_rules() {
    let ok = liqueur();
    assert_eq!(found("czs-likerji", &ok), []);
    // pravila za med zanj ne veljajo: brez roka, države z deleži in besede »med« v imenu
    let odd = Fields { best_before: Date { day: 0, month: 0, year: 0 }, country: String::new(), ..ok.clone() };
    assert_eq!(found("czs-likerji", &odd), []);
    for quantity in ["375 ml", "0,5 l", "50 cl"] {
        assert_eq!(found("czs-likerji", &Fields { quantity: quantity.into(), ..ok.clone() }), [], "{quantity}");
    }
    for quantity in ["375 g", "375ml", "", "375"] {
        assert!(blocked("czs-likerji", &Fields { quantity: quantity.into(), ..ok.clone() }, Topic::Quantity), "{quantity}");
    }
    assert_eq!(rules::normal_for(Product::Mead, "375ML").as_deref(), Some("375 ml"));
    assert_eq!(rules::normal_for(Product::Honey, "375 ml"), None);
    assert!(blocked("czs-likerji", &Fields { lot: String::new(), ..ok.clone() }, Topic::Lot));
    assert!(blocked("czs-likerji", &Fields { packer_address: String::new(), ..ok.clone() }, Topic::Packer));
    // česar viri ne zahtevajo, je samo opozorilo
    for f in [Fields { alcohol: String::new(), ..ok.clone() }, Fields { alcohol: "veliko".into(), ..ok.clone() }, Fields { kind: String::new(), ..ok.clone() }] {
        let list = found("czs-likerji", &f);
        assert!(list.len() == 1 && list[0].level == Level::Warn, "{list:?}");
    }
}

#[test]
fn pollen_has_its_own_rules() {
    let ok = pollen();
    assert_eq!(found("czs-cvetni-prah", &ok), []);
    let bad = Fields { best_before: Fields::fresh(Group::Pollen).best_before, ..ok.clone() };
    assert!(blocked("czs-cvetni-prah", &bad, Topic::Date), "roka ne sme izbrati program");
    assert!(blocked("czs-cvetni-prah", &Fields { quantity: "50 ml".into(), ..ok.clone() }, Topic::Quantity));
    assert!(blocked("czs-cvetni-prah", &Fields { packer_name: String::new(), ..ok.clone() }, Topic::Packer));
    let list = found("czs-cvetni-prah", &Fields { cold: false, ..ok.clone() });
    assert!(list.len() == 1 && list[0].level == Level::Warn && list[0].text.contains("hladilnik"), "{list:?}");
    assert_eq!(found("czs-cvetni-prah", &Fields { kind: "posušen".into(), cold: false, ..ok }), []);
}

#[test]
fn honey_rules_stay_on_overprint_labels() {
    let f = Fields { quantity: "900 g".into(), ..Fields::reference() };
    assert_eq!(found("czs-velika", &f), []);
    assert!(blocked("czs-velika", &Fields { quantity: "900 ml".into(), ..f.clone() }, Topic::Quantity));
    assert!(blocked("czs-velika", &Fields { kind: String::new(), ..f.clone() }, Topic::Name));
    assert!(blocked("czs-velika", &Fields { country: String::new(), ..f.clone() }, Topic::Origin));
    assert!(blocked("czs-velika", &Fields { best_before: Date { day: 31, month: 2, year: 2028 }, ..f }, Topic::Date));
}

#[test]
fn content_must_be_for_the_same_product_as_the_design() {
    assert!(blocked("czs-velika", &liqueur(), Topic::Other));
    assert!(blocked("czs-likerji", &Fields::reference(), Topic::Other));
    let t = builtin("klasicna-ovalna").unwrap();
    assert!(texts(&rules::check_label(&t, &pollen(), &draw(&t, &pollen())), Level::Block).iter().any(|x| x.contains("Med")));
}

#[test]
fn products_print_the_right_words() {
    let v = liqueur().values();
    assert_eq!((v["alkohol"].as_str(), v["vrsta_kratko"].as_str(), v["vrsta"].as_str()), ("18 % vol", "sladki", "Medeni liker, sladki"));
    let v = pollen().values();
    assert_eq!((v["hladilnik_1"].as_str(), v["hladilnik_2"].as_str()), ("Svež cvetni prah", "hranite v hladilniku."));
    let mut f = liqueur();
    for (product, kind) in [(Product::Mead, "sladka"), (Product::Spirit, "sladko"), (Product::Liqueur, "sladki")] {
        f.set_product(product);
        assert_eq!((f.kind.as_str(), f.product), (kind, product));
        assert!(product.kinds().contains(&kind));
    }
    f.set_product(Product::Mead);
    f.kind = "polsuha".into();
    f.set_product(Product::Liqueur);
    assert_eq!(f.kind, "", "polsuhega likerja ni na seznamu");
}

#[test]
fn choosing_a_design_brings_the_right_content() {
    let tmp = Temp::new();
    let mut s = Session::new(tmp.store());
    (s.cfg.fields.kind, s.cfg.fields.quantity) = ("Lipov med".into(), "450 g".into());
    s.cfg.fields.packer_name = "Janez Novak".into();
    let lot = s.cfg.fields.lot.clone();
    s.open_design("czs-likerji").unwrap();
    let f = &s.cfg.fields;
    assert_eq!((f.product, f.quantity.as_str(), f.kind.as_str()), (Product::Liqueur, "375 ml", ""));
    assert_eq!((f.packer_name.as_str(), &f.lot), ("Janez Novak", &lot));
    s.cfg.fields.set_product(Product::Mead);
    s.cfg.fields.quantity = "500 ml".into();
    s.open_design("czs-cvetni-prah").unwrap();
    assert!(s.cfg.fields.product == Product::Pollen && !s.cfg.fields.best_before.is_valid());
    // nazaj: vse, kar je bilo vpisano, je še tam
    s.open_design("klasicna-pravokotna").unwrap();
    assert_eq!((s.cfg.fields.kind.as_str(), s.cfg.fields.quantity.as_str()), ("Lipov med", "450 g"));
    s.open_design("czs-likerji").unwrap();
    assert_eq!((s.cfg.fields.product, s.cfg.fields.quantity.as_str()), (Product::Mead, "500 ml"));
    // količina je na predtiskanih nalepkah za vsako velikost svoja
    s.open_design("czs-velika").unwrap();
    assert_eq!(s.cfg.fields.quantity, "900 g");
    s.cfg.fields.quantity = "950 g".into();
    s.open_design("czs-mala").unwrap();
    assert_eq!(s.cfg.fields.quantity, "250 g");
    s.open_design("czs-velika").unwrap();
    assert_eq!((s.cfg.fields.quantity.as_str(), s.cfg.fields.kind.as_str()), ("950 g", "Lipov med"));
    // sličice kažejo vzorec, vpisani podatki se ne spremenijo
    let before = s.cfg.fields.clone();
    let d = s.design("czs-cvetni-prah").unwrap().clone();
    let card = s.card_fields(&d);
    assert!(card.product == Product::Pollen && !card.kind.is_empty() && card.best_before.is_valid());
    assert_eq!(s.cfg.fields, before);
    // nastavitve z vsebinami obeh izdelkov preživijo shranjevanje
    tmp.store().save(&s.cfg).unwrap();
    assert_eq!(tmp.store().load(), s.cfg);
}

#[test]
fn slots_get_the_content_of_the_new_product() {
    let tmp = Temp::new();
    let mut state = AppState::new(tmp.store());
    state.choose_design("czs-velika");
    state.fill_simple();
    state.apply_design_to(&[0], "czs-likerji");
    let f = &state.slot(0).unwrap().fields;
    assert_eq!((f.product, f.quantity.as_str()), (Product::Liqueur, "375 ml"));
    assert_eq!(state.slot(1).unwrap().fields.product, Product::Honey);
    // svež cvetni prah dobi navodilo za hrambo
    state.choose_design("czs-cvetni-prah");
    state.set_honey_kind("svež");
    assert!(state.cfg.fields.cold);
    state.set_honey_kind("posušen");
    assert!(!state.cfg.fields.cold);
}

// ---------- pomočniki za eno polnjenje ----------

fn date(day: u32, month: u32, year: i32) -> Date {
    Date { day, month, year }
}

#[test]
fn best_before_comes_from_the_filling_date() {
    let mut c = Config::default();
    c.set_filled(date(1, 8, 2026));
    let untouched = c.fields.best_before;
    assert_eq!(c.shelf_life(), 0, "brez izbranega časa ostane ročni rok");
    c.set_shelf_life(24);
    assert_eq!((c.fields.best_before, c.shelf_life()), (date(1, 8, 2028), 24));
    // sprememba datuma polnjenja premakne tudi rok
    c.set_filled(date(15, 9, 2026));
    assert_eq!(c.fields.best_before, date(15, 9, 2028));
    // ročni popravek roka prekine povezavo
    c.fields.best_before = untouched;
    assert_eq!(c.shelf_life(), 0);
    assert!(c.batch.months > 0);
    // meseci različnih dolžin in prestopno leto
    assert_eq!(date(31, 1, 2027).add_months(1), date(28, 2, 2027));
    assert_eq!(date(31, 1, 2028).add_months(1), date(29, 2, 2028));
    assert_eq!(date(29, 2, 2028).add_months(12), date(28, 2, 2029));
    assert_eq!(date(1, 8, 2026).add_months(6), date(1, 2, 2027));
    assert_eq!(date(31, 12, 2026).add_months(15), date(31, 3, 2028));
    // neobstoječ datum ne spremeni roka
    c.set_shelf_life(12);
    let good = c.fields.best_before;
    c.set_filled(date(31, 2, 2027));
    assert_eq!(c.fields.best_before, good);
}

#[test]
fn shelf_life_choices_match_the_facts() {
    let months = |g| batch::shelf_lives(g).iter().map(|(m, _)| *m).collect::<Vec<_>>();
    assert_eq!(months(Group::Honey), [12, 15, 18, 21, 24, 27, 30, 36]);
    assert_eq!(months(Group::Pollen), [1, 6, 12, 18]);
    assert!(months(Group::Spirits).is_empty());
}

#[test]
fn lot_from_the_filling_date() {
    assert_eq!(batch::date_lot(date(1, 8, 2026)), "L 0182026");
    assert_eq!(batch::date_lot(date(25, 12, 2026)), "L 25122026");
    for good in ["L 0182026", "L 25122026"] {
        assert!(batch::is_date_lot(good), "{good}");
    }
    for bad in ["L/1/2026", "L 3202026", "L 0132026x", "0182026", "L 01.8.2026", "L 012026", "L ž182026", ""] {
        assert!(!batch::is_date_lot(bad), "{bad}");
    }
    // pravila ga sprejmejo; na kupljeni nalepki je L že natisnjen
    let f = Fields { lot: "L 0182026".into(), quantity: "900 g".into(), ..Fields::reference() };
    assert_eq!(found("czs-velika", &f), []);
    assert_eq!(f.values()["lot_stevilka"], "0182026");
    let t = builtin("klasicna-pravokotna").unwrap();
    assert_eq!(rules::check_label(&t, &f, &draw(&t, &f)), []);
    // sledi datumu polnjenja samo, če je iz njega
    let mut c = Config::default();
    let series = c.fields.lot.clone();
    c.set_filled(date(1, 8, 2026));
    assert_eq!(c.fields.lot, series);
    c.lot_from_filling();
    c.set_filled(date(2, 11, 2026));
    assert_eq!(c.fields.lot, "L 02112026");
}

#[test]
fn printing_with_a_date_lot_keeps_the_series() {
    let tmp = Temp::new();
    let mut state = AppState::new(tmp.store());
    let number = state.cfg.lot_number;
    state.cfg.lot_from_filling();
    let lot = state.cfg.fields.lot.clone();
    state.fill_simple();
    state.after_print().unwrap();
    assert_eq!((state.cfg.lot_number, &state.cfg.fields.lot), (number, &lot));
    // zaporedni lot gre naprej kot doslej
    state.cfg.fields.lot = state.cfg.lot_string();
    state.fill_simple();
    state.after_print().unwrap();
    assert_eq!(state.cfg.lot_number, number + 1);
}

#[test]
fn labels_and_kilograms_both_ways() {
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1.0e-6, "{a} namesto {b}");
    let (kg, unit) = batch::total(4, "900 g").unwrap();
    near(kg, 3.6);
    assert_eq!(unit, "kg");
    near(batch::total(8, "0,5 kg").unwrap().0, 4.0);
    let (l, unit) = batch::total(8, "375 ml").unwrap();
    near(l, 3.0);
    assert_eq!(unit, "l");
    // 36 kg po 900 g je natanko 40, ostanek ni nov kozarec
    let (n, rest) = batch::labels_for(36.0, "900 g").unwrap();
    assert_eq!(n, 40);
    near(rest, 0.0);
    let (n, rest) = batch::labels_for(10.0, "450 g").unwrap();
    assert_eq!(n, 22);
    near(rest, 0.1);
    assert_eq!(batch::labels_for(0.4, "450 g").unwrap().0, 0);
    // tja in nazaj, tudi pri številih, ki jih računalnik ne zapiše natanko
    for quantity in ["900 g", "450 g", "250 g", "333 g", "0,7 kg", "375 ml", "70 cl"] {
        for n in 0..500 {
            assert_eq!(batch::labels_for(batch::total(n, quantity).unwrap().0, quantity).unwrap().0, n, "{n} x {quantity}");
        }
    }
    assert_eq!(batch::total(3, "veliko"), None);
    assert_eq!(batch::labels_for(f64::NAN, "900 g"), None);
    assert_eq!(batch::labels_for(-1.0, "900 g"), None);
}

#[test]
fn first_places_can_be_skipped() {
    let tmp = Temp::new();
    let mut state = AppState::new(tmp.store());
    state.choose_design("czs-velika");
    state.cfg.start_slot = 3;
    state.fill_simple();
    assert_eq!(state.filled_slots(), [3, 4, 5, 6, 7]);
    state.cfg.count = 7;
    state.fill_simple();
    assert_eq!(state.filled_slots(), (3..10).collect::<Vec<_>>());
    // napredni način: preskok velja za prikazano stran, obstoječe nalepke ostanejo
    state.clear_all();
    let content = state.current_content();
    assert_eq!(state.place_after(2, &[(content.clone(), 3)]), (3, 3));
    assert_eq!(state.filled_slots(), [2, 3, 4]);
    assert_eq!(state.place_after(3, &[(content, 1)]), (1, 1));
    assert_eq!(state.filled_slots(), [2, 3, 4, 5]);
}

#[test]
fn region_never_replaces_the_country() {
    let mut f = Fields { region: "gorenjski".into(), country: String::new(), ..Fields::reference() };
    assert!(rules::check_fields_at(&f, TODAY).iter().any(|x| x.level == Level::Block && x.topic == Topic::Origin));
    assert_eq!(f.values()["poreklo"], "");
    f.country = "Slovenija".into();
    assert_eq!(rules::check_fields_at(&f, TODAY), []);
    assert_eq!(REGIONS.len(), 13);
}
