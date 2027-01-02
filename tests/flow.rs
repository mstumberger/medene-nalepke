//! Cel program brez okna: kliki po zaslonih in kaj je na koncu na poli. Tiskalnikov ni (prazen PATH).
mod common;

use common::Temp;
use eframe::egui::{self, pos2, vec2, Event, Pos2, Rect, Shape};
use medene_nalepke::app::{theme, App, Session, NEWEST};
use medene_nalepke::config::{Appearance, Config};
use medene_nalepke::data::safety;
use medene_nalepke::model::Fields;
use medene_nalepke::template::{all_builtin, builtin, Element, Theme};
use medene_nalepke::profile::Profile;
use medene_nalepke::sheet::SlotContent;
use std::sync::Once;
use std::time::Duration;

const ROUND: &str = "klasicna-okrogla-60";
const YELLOW: &str = "klasicna-okrogla-rumena";
const RECT: &str = "klasicna-pravokotna";
const PREPRINTED: &str = "czs-velika";
const QUESTION: &str = "Na poli so še nalepke od prej";
const REPLACE: &str = "Natisni izbrano nalepko";
const KEEP: &str = "Obdrži prejšnjo polo";

struct Ui {
    ctx: egui::Context,
    app: App,
    size: egui::Vec2,
    time: f64,
    shapes: Vec<egui::epaint::ClippedShape>,
    _dir: Temp,
}

fn flat<'a>(shape: &'a Shape, out: &mut Vec<&'a Shape>) {
    match shape {
        Shape::Vec(list) => list.iter().for_each(|s| flat(s, out)),
        s => out.push(s),
    }
}

impl Ui {
    fn new(screen: &str, setup: impl FnOnce(&mut Config)) -> Ui {
        Ui::sized(screen, vec2(1360.0, 860.0), setup)
    }

    fn sized(screen: &str, size: egui::Vec2, setup: impl FnOnce(&mut Config)) -> Ui {
        static PATH: Once = Once::new();
        PATH.call_once(|| std::env::set_var("PATH", ""));
        let dir = Temp::new();
        let store = dir.store();
        let mut cfg = Config { fields: Fields::reference(), ..Config::default() };
        setup(&mut cfg);
        dir.write("nastavitve/nastavitve.toml", toml::to_string(&cfg).unwrap().as_bytes());
        let ctx = egui::Context::default();
        let app = App::new(&ctx, Session::new(store.clone()), Some(screen));
        // dnevna kopija nastane v ozadju; mapa se sme izbrisati šele po njej
        for _ in 0..200 {
            if !safety::backups(&store).is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let mut ui = Ui { ctx, app, size, time: 0.0, shapes: Vec::new(), _dir: dir };
        ui.settle();
        ui
    }

    fn step(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        self.shapes = self.ctx.run(input, |ctx| app.frame(ctx)).shapes;
    }

    fn settle(&mut self) {
        (0..6).for_each(|_| self.step(Vec::new()));
    }

    /// Vidna besedila in njihovi pravokotniki.
    fn texts(&self) -> Vec<(String, Rect)> {
        let mut out = Vec::new();
        for clipped in &self.shapes {
            let mut list = Vec::new();
            flat(&clipped.shape, &mut list);
            for s in list {
                if let Shape::Text(t) = s {
                    let rect = t.galley.mesh_bounds.translate(t.pos.to_vec2());
                    if clipped.clip_rect.intersects(rect) {
                        out.push((t.galley.text().to_string(), rect));
                    }
                }
            }
        }
        out
    }

    fn sees(&self, text: &str) -> bool {
        self.texts().iter().any(|(t, _)| t == text)
    }

    /// Vrhnje besedilo z natanko to vsebino.
    fn at(&self, text: &str) -> Rect {
        let texts = self.texts();
        texts.iter().rev().find(|(t, _)| t == text).unwrap_or_else(|| panic!("ni besedila »{text}«: {:?}", texts.iter().map(|(t, _)| t).collect::<Vec<_>>())).1
    }

    fn click_at(&mut self, pos: Pos2) {
        let button = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.step(vec![Event::PointerMoved(pos)]);
        self.step(vec![button(true)]);
        self.step(vec![button(false)]);
        self.settle();
    }

    fn click(&mut self, text: &str) {
        self.click_at(self.at(text).center());
    }

    fn cfg(&self) -> &Config {
        &self.app.session().cfg
    }

    /// Različni dizajni na poli.
    fn on_sheet(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.cfg().job.slots.iter().flatten().map(|c| c.design_id.clone()).collect();
        ids.sort();
        ids.dedup();
        ids
    }

    /// V vrhu okna piše ime izbrane nalepke in na poli je samo ta, s trenutnimi podatki.
    fn assert_only(&self, id: &str) {
        let name = &self.app.session().design(id).unwrap().name;
        assert!(!self.cfg().advanced && !self.sees(QUESTION));
        assert_eq!(self.on_sheet(), [id]);
        assert!(self.cfg().job.slots.iter().flatten().all(|c| c.fields == self.cfg().fields));
        assert_eq!(self.app.session().current.as_ref().map(|c| c.id.as_str()), Some(id));
        let (_, title) = self.texts().into_iter().find(|(t, r)| t == name && r.top() < 60.0).unwrap_or_else(|| panic!("v vrhu ni »{name}«"));
        assert!(title.is_positive());
    }
}

/// Pola, sestavljena v naprednem načinu: dva dizajna in dve vrsti medu.
fn mixed(cfg: &mut Config) {
    let one = |id: &str, kind: &str| Some(SlotContent { design_id: id.into(), fields: Fields { kind: kind.into(), ..Fields::reference() }, ..Default::default() });
    cfg.job.sheet_id = "L7104REV".into();
    cfg.sheet_id = "L7104REV".into();
    cfg.job.slots = vec![one(ROUND, "Lipov med"), one(ROUND, "Gozdni med"), one(YELLOW, "Lipov med")];
}

#[test]
fn mixed_sheet_is_never_shown_as_the_chosen_label() {
    for id in [ROUND, RECT, PREPRINTED] {
        let mut ui = Ui::new(&format!("podatki:{id}"), mixed);
        let before = ui.cfg().job.clone();
        ui.click("3 Natisni");
        assert!(ui.sees(QUESTION) && ui.sees(REPLACE) && ui.sees(KEEP), "{id}");
        assert!(ui.sees("Različne nalepke na poli"), "{id}");
        // dokler se uporabnik ne odloči, ni nič izgubljeno in gumb »Natisni« za oknom ne dela
        ui.click_at(pos2(1270.0, 820.0));
        assert_eq!(ui.cfg().job.slots.iter().flatten().count(), before.slots.iter().flatten().count(), "{id}");
        if !ui.sees(QUESTION) {
            // klik ob oknu ne izbere ničesar: nazaj na podatke
            assert!(ui.sees("Kaj naj piše na nalepki?"), "{id}");
            ui.click("3 Natisni");
        }
        ui.click(REPLACE);
        ui.assert_only(id);
        // vprašanje je samo eno
        ui.click("Nazaj na podatke");
        ui.click("3 Natisni");
        ui.assert_only(id);
    }
}

#[test]
fn replaced_sheet_can_be_returned() {
    let mut ui = Ui::new(&format!("podatki:{RECT}"), mixed);
    ui.click("3 Natisni");
    let before = ui.cfg().job.clone();
    ui.click(REPLACE);
    ui.assert_only(RECT);
    ui.click("Razveljavi");
    assert_eq!(ui.cfg().job, before);
    assert!(ui.sees(QUESTION));
}

#[test]
fn keeping_the_old_sheet_opens_the_advanced_screen_with_it() {
    let mut ui = Ui::new(&format!("podatki:{RECT}"), mixed);
    ui.click("3 Natisni");
    let before = ui.cfg().job.clone();
    ui.click(KEEP);
    assert!(ui.cfg().advanced && !ui.sees(QUESTION));
    assert_eq!(ui.cfg().job, before);
    assert!(ui.sees("Različne nalepke na poli") && ui.sees("Zapolni vse"));
}

#[test]
fn saved_mixed_job_asks_after_restart_and_after_switching_advanced_off() {
    // po ponovnem zagonu, brez odprte nalepke
    let mut ui = Ui::new("tisk", mixed);
    assert!(ui.sees(QUESTION));
    ui.click(REPLACE);
    ui.assert_only(ROUND);

    // izklop »Napredno« kar na zaslonu za tisk
    let mut ui = Ui::new("tisk", |c| {
        mixed(c);
        c.advanced = true;
    });
    assert!(!ui.sees(QUESTION));
    ui.click("Napredno");
    assert!(ui.sees(QUESTION));
    ui.click(REPLACE);
    ui.assert_only(ROUND);
}

#[test]
fn full_sheet_from_advanced_gives_way_to_the_chosen_label() {
    let mut ui = Ui::new(&format!("uredi:{ROUND}"), |c| c.advanced = true);
    ui.click("3 Natisni");
    ui.click("Zapolni vse");
    assert_eq!(ui.on_sheet(), [ROUND]);
    let before = ui.cfg().job.clone();
    // v knjižnici izbere drug dizajn, kot ga ima odprtega
    let name = ui.app.session().design(YELLOW).unwrap().name.clone();
    ui.click(&name);
    assert_eq!(ui.cfg().template_id, YELLOW);
    ui.click("Napredno");
    ui.assert_only(YELLOW);
    ui.click("Razveljavi");
    ui.assert_only(YELLOW);
    assert_ne!(ui.cfg().job, before, "v preprostem načinu je na poli vedno izbrana nalepka");
    ui.click("Nazaj na podatke");
    assert_eq!(ui.app.session().current.as_ref().unwrap().id, YELLOW);
}

#[test]
fn changed_details_always_reach_the_sheet() {
    let mut ui = Ui::new(&format!("podatki:{ROUND}"), |_| {});
    ui.click("3 Natisni");
    ui.assert_only(ROUND);
    ui.click("Nazaj na podatke");
    let other = if ui.cfg().fields.quantity == "250 g" { "450 g" } else { "250 g" };
    ui.click(other);
    assert_eq!(ui.cfg().fields.quantity, other);
    ui.click("Naprej na tisk");
    ui.assert_only(ROUND);
}

#[test]
fn other_beekeeper_reaches_every_label_after_the_question() {
    let mut ui = Ui::new(&format!("podatki:{ROUND}"), |c| {
        mixed(c);
        for (id, name) in [("a", "Janez Novak"), ("b", "Ana Kranjc")] {
            c.profiles.push(Profile { id: id.into(), name: name.into(), address: "Glavna ulica 1, 1000 Ljubljana".into(), ..Profile::default() });
        }
        c.fields.profile = "a".into();
    });
    ui.click("3 Natisni");
    ui.click(REPLACE);
    ui.click("Nazaj na podatke");
    ui.click("Janez Novak");
    ui.click("Ana Kranjc, Glavna ulica 1, 1000 Ljubljana");
    ui.click("Naprej na tisk");
    ui.assert_only(ROUND);
    assert!(ui.cfg().job.slots.iter().flatten().all(|c| c.fields.packer_name == "Ana Kranjc"));
}

#[test]
fn restored_backup_with_a_mixed_sheet_asks_again() {
    // dnevna kopija ob zagonu vsebuje mešano polo
    let mut ui = Ui::new(&format!("podatki:{RECT}"), mixed);
    ui.click("3 Natisni");
    ui.click(REPLACE);
    ui.assert_only(RECT);
    ui.click("Več");
    ui.click("Varnostne kopije...");
    ui.click("Obnovi...");
    ui.click("Obnovi");
    assert!(ui.sees(QUESTION));
    ui.click(REPLACE);
    ui.assert_only(ROUND);
}

/// Najmanjše in privzeto okno.
const WINDOWS: [egui::Vec2; 2] = [vec2(1100.0, 720.0), vec2(1360.0, 860.0)];

#[test]
fn advanced_print_bar_is_never_cut_off() {
    // rob izbirnika in puščica ob besedilu
    const COMBO: f32 = 36.0;
    // dolžini imen pole in tiskalnika premikata vse za njima proti desnemu robu
    let sheets = ["L7104REV", "LP12-60R", "EU30065"];
    let printers = ["HP", "HP_LaserJet_Pro_M404", "HP_LaserJet_Professional_M404dn"];
    let mut cases: Vec<(&str, &str, &str)> = sheets.iter().flat_map(|s| printers.map(|p| (ROUND, *s, p))).collect();
    cases.push((PREPRINTED, sheets[1], printers[2]));
    for size in WINDOWS {
        for (design, sheet, printer) in cases.iter().copied() {
            let mut ui = Ui::sized("tisk", size, |c| {
                c.advanced = true;
                c.printer = printer.into();
                mixed(c);
                (c.sheet_id, c.job.sheet_id) = (sheet.into(), sheet.into());
                c.template_id = design.into();
            });
            ui.settle();
            let bar = ui.at("Pola").top() - 10.0;
            assert!(ui.sees("Preliv pri tisku") && ui.sees("kot v dizajnu (3 mm)"));
            for (text, r) in ui.texts().into_iter().filter(|(_, r)| r.top() > bar) {
                let arrow = if text.starts_with("kot v dizajnu") || text.starts_with("HP") || text.ends_with(" dpi") { COMBO } else { 0.0 };
                assert!(r.right() + arrow <= size.x && r.bottom() <= size.y, "{size:?} {design} {sheet} {printer}: »{text}« {r:?}");
            }
        }
    }
}

#[test]
fn selection_rings_are_only_in_advanced_mode() {
    let rings = |ui: &Ui| {
        let mut list = Vec::new();
        ui.shapes.iter().for_each(|s| flat(&s.shape, &mut list));
        let ring = |s: &&&Shape| matches!(s, Shape::Path(p) if p.closed && p.points.len() == 90 && p.stroke.width >= 2.5 && p.stroke.color == egui::epaint::ColorMode::Solid(theme::SELECT.get()));
        list.iter().filter(ring).count()
    };
    let mut ui = Ui::new("tisk", |c| {
        c.advanced = true;
        mixed(c);
    });
    ui.click("Izberi vse");
    assert_eq!(rings(&ui), 12);
    // že med vprašanjem in po obeh odgovorih
    ui.click("Napredno");
    assert!(ui.sees(QUESTION));
    assert_eq!(rings(&ui), 0);
    ui.click(KEEP);
    assert_eq!(rings(&ui), 0);
    ui.click("Izberi vse");
    ui.click("Napredno");
    ui.click(REPLACE);
    assert_eq!(rings(&ui), 0);
}

/// Ploščice s filtri in preklop razvrščanja se ne prekrivajo in ne segajo čez rob okna.
#[test]
fn gallery_filters_and_sorting_fit_side_by_side() {
    for size in WINDOWS {
        let mut ui = Ui::sized(&format!("podatki:{ROUND}"), size, |_| {});
        ui.click("1 Izberi");
        let chips = ["Vse oblike", "Okrogle", "Pravokotne", "Ovalne", "Amfore", "Praznične", "Nove", "Z angleščino"];
        // polovica roba ploščice in ikona ob besedilu
        let boxes: Vec<Rect> = chips.iter().chain(&["po imenu", "po zadnji uporabi"]).map(|t| ui.at(t).expand2(vec2(11.0, 6.0))).collect();
        for (i, a) in boxes.iter().enumerate() {
            assert!(a.left() >= 0.0 && a.right() <= size.x, "{size:?}: {a:?}");
            assert!(boxes[i + 1..].iter().all(|b| !a.intersects(*b)), "{size:?}: {i} se prekriva");
        }
        ui.click("Z angleščino");
        // klasična amfora je na začetku seznama in nima angleškega imena
        assert!(ui.sees("Klasična okrogla 60 mm") && !ui.sees("Klasična amfora"));
        assert!(!ui.texts().iter().any(|(t, _)| t.ends_with("brez prevoda")));
    }
}

/// Različica brez prevoda je takoj za izvirnikom, »Okrogle« in »Nove« pa seznam res zožita.
#[test]
fn gallery_shows_twins_together_and_narrows_to_round_and_new() {
    // dovolj visoko okno, da so na zaslonu vse skupine pregleda
    let mut ui = Ui::sized(&format!("podatki:{ROUND}"), vec2(1360.0, 5000.0), |_| {});
    ui.click("1 Izberi");
    let (first, twin) = (ui.at("Klasična okrogla 60 mm"), ui.at("Klasična okrogla 60 mm, brez prevoda"));
    // ista vrsta kartic; daljše ime gre lahko v dve vrstici, zato se primerja zgornji rob
    assert!((first.top() - twin.top()).abs() < 2.0 && first.left() < twin.left(), "{first:?} {twin:?}");
    assert!(twin.left() < ui.at("Klasična amfora").left());
    ui.click("Okrogle");
    assert!(ui.sees("Klasična okrogla 60 mm, brez prevoda") && !ui.sees("Klasična amfora") && !ui.sees("Klasična pravokotna"));
    ui.click("Nove");
    assert!(ui.sees(&builtin(NEWEST[0]).unwrap().name) && !ui.sees("Klasična okrogla 60 mm, brez prevoda"));
}

/// Galerija kaže različne vrste medu, izbrani dizajn in lastni dizajni pa vedno uporabnikovo.
#[test]
fn the_catalogue_varies_but_the_chosen_design_keeps_the_users_honey() {
    for (kind, subtitle) in [("Gozdni med", "FOREST HONEY"), ("Pozno cvetlični med", "LATE BLOSSOM HONEY")] {
        let mut ui = Ui::sized(&format!("podatki:{ROUND}"), vec2(1360.0, 5000.0), |c| {
            (c.fields.kind, c.fields.subtitle) = (kind.into(), subtitle.into());
        });
        let s = ui.app.session();
        let mut shown = std::collections::BTreeSet::new();
        // predtiskane nalepke imajo lastne izdelke (liker, cvetni prah) in ostanejo, kot so
        for d in s.designs.iter().filter(|d| d.builtin && d.template.overprint.is_none()) {
            let (card, own) = (s.catalogue_fields(d), s.card_fields(d));
            assert_eq!((own.kind.as_str(), own.subtitle.as_str()), (kind, subtitle), "{}", d.id);
            shown.insert(card.kind.clone());
            // razen vrste medu in prevoda je na sliki vse uporabnikovo
            assert_eq!(Fields { kind: own.kind.clone(), subtitle: own.subtitle.clone(), ..card }, own, "{}", d.id);
        }
        assert!(shown.len() >= 10, "{shown:?}");
        // lasten dizajn kaže uporabnikove podatke, tudi če ima oznako vgrajenega
        let mut own = s.designs.iter().find(|d| d.id == NEWEST[0]).unwrap().clone();
        assert_ne!(s.catalogue_fields(&own).kind, kind);
        own.builtin = false;
        assert_eq!(s.catalogue_fields(&own).kind, kind);

        ui.click("1 Izberi");
        ui.click("Nove");
        let name = builtin(NEWEST[0]).unwrap().name;
        ui.click(&name);
        let s = ui.app.session();
        assert_eq!(s.current.as_ref().unwrap().id, NEWEST[0]);
        assert_eq!((s.cfg.fields.kind.as_str(), s.cfg.fields.subtitle.as_str()), (kind, subtitle));
    }
}

#[test]
fn names_on_design_cards_are_readable() {
    for width in [1100.0, 1360.0] {
        // kartice pod robom okna se ne rišejo, zato je okno višje od najdaljše skupine
        let designs = all_builtin().count();
        let mut ui = Ui::sized(&format!("podatki:{ROUND}"), vec2(width, 200.0 * designs as f32), |_| {});
        ui.click("1 Izberi");
        // vsaka skupina v levem stolpcu pokaže vse svoje dizajne
        let groups = Theme::ALL.iter().map(|t| t.label()).chain(["Predtiskane ČZS"]);
        let mut whole: Vec<String> = Vec::new();
        for group in groups {
            // isto ime ima lahko tudi ploščica s filtrom ali naslov razdelka; vrstica stolpca je najbolj levo
            let row = ui.texts().into_iter().filter(|(t, _)| t == group).map(|(_, r)| r).min_by(|a, b| a.left().total_cmp(&b.left())).unwrap();
            assert!(row.left() < 200.0, "{width}: {group} {row:?}");
            ui.click_at(row.center());
            assert!(!ui.texts().iter().any(|(t, _)| t.starts_with("Pokaži vse")), "{width}: {group}");
            let mut list = Vec::new();
            ui.shapes.iter().for_each(|s| flat(&s.shape, &mut list));
            whole.extend(list.iter().filter_map(|s| if let Shape::Text(t) = s { (!t.galley.elided).then(|| t.galley.text().to_string()) } else { None }));
        }
        for d in ui.app.session().designs.iter() {
            assert!(whole.contains(&d.name), "{width}: {}", d.name);
        }
        let sizes = whole.iter().filter(|t| t.starts_with("Predtiskana: ")).count();
        assert_eq!(sizes, ui.app.session().designs.iter().filter(|d| d.template.overprint.is_some()).count());
    }
}

/// Pregled pokaže po eno vrsto iz vsake skupine; »Pokaži vse« in levi stolpec odpreta celo skupino,
/// iskanje pa v pregledu pokaže vse zadetke.
#[test]
fn the_start_screen_opens_on_an_overview_and_a_group_shows_all_its_designs() {
    let mut ui = Ui::sized(&format!("podatki:{ROUND}"), vec2(1360.0, 6000.0), |_| {});
    ui.click("1 Izberi");
    let cards = |ui: &Ui| ui.texts().iter().filter(|(t, _)| t == "Izberi").count();
    let in_group = |theme: Theme| all_builtin().filter(|(id, _)| medene_nalepke::template::theme(id) == Some(theme)).count();
    // 1360 pik: levi stolpec in štiri kartice v vrsti; nazadnje uporabljena, 11 skupin in predtiskane
    assert_eq!(cards(&ui), 1 + 4 * 12);
    for theme in Theme::ALL {
        assert!(ui.sees(theme.label()), "{theme:?}");
        assert!(ui.sees(&format!("Pokaži vse ({})", in_group(theme))), "{theme:?}");
    }
    assert!(ui.sees("Klasična amfora") && !ui.sees("Kovanec s sivko 88 mm"));
    ui.click(&format!("Pokaži vse ({})", in_group(Theme::Bees)));
    assert_eq!(cards(&ui), in_group(Theme::Bees));
    assert!(ui.sees("Kovanec s sivko 88 mm") && !ui.sees("Klasična amfora"));
    assert!(!ui.texts().iter().any(|(t, _)| t.starts_with("Pokaži vse")));
    // oblika zoži tudi izbrano skupino
    ui.click("Pravokotne");
    let rects = cards(&ui);
    assert!(rects > 0 && rects < in_group(Theme::Bees), "{rects}");
    ui.click("Vse oblike");
    ui.click("Vse");
    assert_eq!(cards(&ui), 1 + 4 * 12);
    // iskanje v pregledu ne skrije zadetkov za »Pokaži vse«
    ui.click("Išči, npr. čebela");
    ui.step(vec![Event::Text("sivk".into())]);
    ui.settle();
    let found = cards(&ui);
    assert!(found >= 4 && !ui.texts().iter().any(|(t, _)| t.starts_with("Pokaži vse")), "{found}");
    assert!(ui.sees("Kovanec s sivko 88 mm"));
}

#[test]
fn editor_shows_where_the_user_is_and_has_one_add_button() {
    for size in WINDOWS {
        let mut ui = Ui::sized(&format!("podatki:{ROUND}"), size, |_| {});
        assert!(!ui.sees("1 Izberi") || !ui.at("Uredi oblikovanje").intersects(Rect::from_min_size(Pos2::ZERO, vec2(size.x, 60.0))));
        ui.click("Uredi oblikovanje");
        // temen napis na medeni podlagi ima samo zdajšnji korak (številka pred imenom je lahko drugačna)
        let current = |ui: &Ui, text: &str| {
            let mut list = Vec::new();
            ui.shapes.iter().for_each(|s| flat(&s.shape, &mut list));
            list.iter().any(|s| matches!(s, Shape::Text(t) if t.galley.text() == text && t.pos.y < 60.0 && t.galley.job.sections.last().is_some_and(|x| x.format.color == theme::ON_PRIMARY.get())))
        };
        assert!(current(&ui, "Uredi oblikovanje") && !current(&ui, "2 Vpiši podatke") && !current(&ui, "3 Natisni"));
        // med napisoma sta še rob gumba in kvadratek
        assert!(ui.at("3 Natisni").right() + 40.0 < ui.at("Napredno").left(), "{size:?}");
        assert_eq!(ui.texts().iter().filter(|(t, _)| t.trim_start_matches("+ ") == "Dodaj").count(), 1);
        ui.click("2 Vpiši podatke");
        assert!(ui.sees("Kaj naj piše na nalepki?") && current(&ui, "2 Vpiši podatke"));
    }
}

#[test]
fn label_without_room_for_larger_digits_offers_another() {
    let heavy = |c: &mut Config| c.fields.quantity = "1500 g".into();
    // dovolj prostora: številke so večje, okna ni
    let mut ui = Ui::new(&format!("podatki:{ROUND}"), heavy);
    ui.click("Povečaj številke");
    assert!(!ui.sees("Povečaj številke") && !ui.sees("Na tej nalepki ni dovolj prostora"));
    assert!(ui.app.session().current.as_ref().unwrap().dirty);

    // med natisnjenimi besedami ga ni
    let mut ui = Ui::new(&format!("podatki:{PREPRINTED}"), |c| {
        c.template_id = PREPRINTED.into();
        heavy(c);
    });
    ui.click("Povečaj številke");
    assert!(ui.sees("Na tej nalepki ni dovolj prostora"));
    assert!(!ui.app.session().current.as_ref().unwrap().dirty);
    let name = ui.app.session().design(RECT).unwrap().name.clone();
    ui.click(&name);
    let now = ui.app.session().current.as_ref().unwrap();
    assert_eq!((now.id.as_str(), now.dirty), (RECT, false));
    assert_eq!(ui.cfg().fields.quantity, "1500 g");
    assert!(!ui.sees("Na tej nalepki ni dovolj prostora") && ui.sees("Kaj naj piše na nalepki?"));
}

/// »Videz« je v meniju, izbira velja takoj, »Manj animacij« ustavi prehode, nalepka na poli pa je enaka.
#[test]
fn appearance_window_changes_only_the_look() {
    let mut ui = Ui::new("tisk", |c| {
        c.setup_done = true;
        c.template_id = ROUND.into();
    });
    let sheet = ui.on_sheet();
    ui.click("Več");
    ui.click("Videz...");
    assert!(ui.sees("Svetel") && ui.sees("Kot sistem"));
    let light = ui.ctx.style().visuals.panel_fill;
    ui.click("Temen");
    ui.click("Manj animacij");
    assert_eq!(ui.cfg().appearance, Appearance::Dark);
    assert!(ui.cfg().less_motion);
    assert_ne!(ui.ctx.style().visuals.panel_fill, light);
    assert_eq!(ui.ctx.style().animation_time, 0.0);
    ui.click("Končano");
    assert!(!ui.sees("Kot sistem"));
    assert_eq!(ui.on_sheet(), sheet);
}

#[test]
fn a_font_is_chosen_in_the_picker_and_undone() {
    let mut ui = Ui::new(&format!("uredi:{ROUND}"), |_| {});
    let fonts = |ui: &Ui| -> Vec<String> {
        let t = &ui.app.session().current.as_ref().unwrap().template;
        t.elements.iter().flat_map(|l| if let Element::Text(te) = &l.el { te.runs.iter().map(|r| r.font.clone()).collect() } else { Vec::new() }).collect()
    };
    let key = |ui: &mut Ui, key: egui::Key, modifiers: egui::Modifiers| {
        ui.step(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]);
        ui.settle();
    };
    let before = fonts(&ui);
    ui.click("GOZDNI MED");
    ui.click("Rokkitt");
    assert!(ui.sees("Dobri pari") && ui.sees("Vse skupine"));
    // seznam se odpre pri trenutni pisavi, sosednje so vidne
    ui.click("Roboto Slab");
    assert_eq!(fonts(&ui).iter().filter(|f| *f == "roboto-slab").count(), 1, "predogled na nalepki");
    ui.click("Končano");
    assert!(!ui.sees("Dobri pari"));
    assert_eq!(ui.cfg().font_recent, ["roboto-slab"]);
    key(&mut ui, egui::Key::Z, egui::Modifiers::COMMAND);
    assert_eq!(fonts(&ui), before);

    // puščica pokaže naslednjo pisavo, Esc vrne prejšnjo
    ui.click("Rokkitt");
    key(&mut ui, egui::Key::ArrowDown, egui::Modifiers::NONE);
    assert_ne!(fonts(&ui), before);
    key(&mut ui, egui::Key::Escape, egui::Modifiers::NONE);
    assert_eq!(fonts(&ui), before);
    assert!(!ui.sees("Dobri pari") && ui.sees("Vsebina in slog"), "izbirnik zaprt, plast še izbrana");

    // ena sama skupina
    ui.click("Rokkitt");
    ui.click("Vse skupine");
    ui.click("Ozke");
    assert!(ui.sees("Anton") && !ui.sees("Roboto Slab"));
}

/// Ploščica »Kozarci« je v vrsti s filtri in ne zmanjka je niti v ozkem oknu.
#[test]
fn gallery_has_a_filter_for_jars() {
    for size in WINDOWS {
        let mut ui = Ui::sized(&format!("podatki:{ROUND}"), size, |_| {});
        ui.click("1 Izberi");
        let (chip, before, last) = (ui.at("Kozarci"), ui.at("Amfore"), ui.at("Z angleščino"));
        assert!(before.right() < chip.left() && last.right() + 11.0 <= size.x, "{size:?}: {last:?}");
        for sort in ["po imenu", "po zadnji uporabi"] {
            assert!(!ui.at(sort).expand2(vec2(11.0, 6.0)).intersects(last.expand2(vec2(11.0, 6.0))), "{size:?}: {sort}");
        }
        // ime izbranega dizajna je lahko tudi zunaj kartic, zato šteje, da kartica izgine
        let shown = |ui: &Ui| ui.texts().iter().filter(|(t, _)| t == "Klasična okrogla 60 mm").count();
        let all = shown(&ui);
        ui.click("Kozarci");
        assert!(shown(&ui) < all, "{size:?}: {all}");
    }
}

/// Čarovnik naredi nalepko za kozarec, urejevalnik jo odpre in pretvori v drugo obliko.
#[test]
fn a_label_for_a_jar_is_made_in_the_wizard_and_opens_in_the_editor() {
    let mut ui = Ui::new("nov", |c| c.advanced = true);
    ui.click("Po meri");
    ui.click("Kozarec");
    assert!(ui.sees("Velikost kozarca") && ui.sees("Velik (720 ml, 900 g)"));
    ui.click("Velik (720 ml, 900 g)");
    ui.click("Srednji (370 ml, 450 g)");
    ui.click("Z izboklino zgoraj");
    ui.click("Naprej");
    assert!(ui.sees("Kozarec 79 x 49 mm"));
    ui.click("Nazaj");
    ui.click("Z izboklino zgoraj");
    ui.click("Naprej");
    assert!(ui.sees("Kozarec 79 x 57 mm"));
    ui.click("Naprej");
    ui.step(vec![Event::Text("Moj kozarec".into())]);
    ui.click("Ustvari");
    let made = ui.app.session().designs.iter().find(|d| d.name == "Moj kozarec").expect("dizajn je shranjen").template.clone();
    let medene_nalepke::template::Shape::Jar { width, bump_r, bleed, .. } = made.shape else { panic!("{:?}", made.shape) };
    assert_eq!((width, bump_r, bleed), (78.86, 11.13, 2.0));
    // urejevalnik: mere na plošči in okno z oblikami
    assert!(ui.sees("Kozarec 79 x 57 mm"), "{:?}", ui.texts());
    ui.click("Format nalepke...");
    ui.click("Pravokotna");
    ui.click("Pretvori");
    assert!(ui.sees("Pravokotna 90 x 55 mm"));
    ui.click("Format nalepke...");
    ui.click("Kozarec");
    ui.click("Pretvori");
    assert!(ui.sees("Kozarec 92 x 58 mm"));
}

/// Brez obveznih podatkov ostane »Naprej na tisk« živ, a najprej vpraša: »Popravi« pusti zaporo,
/// »Vseeno natisni« odpre tisk in skrije opozorila o podatkih.
#[test]
fn missing_mandatory_data_reaches_print_only_after_confirmation() {
    const TITLE: &str = "Natisnem brez obveznih podatkov?";
    let mut ui = Ui::new(&format!("podatki:{ROUND}"), |c| c.fields.quantity.clear());
    assert!(ui.sees("To je treba popraviti") && ui.sees("Najprej popravi rdeče označeno."));
    ui.click("Naprej na tisk");
    assert!(ui.sees(TITLE) && ui.sees("Kaj naj piše na nalepki?"));
    ui.click("Popravi");
    assert!(!ui.sees(TITLE) && ui.sees("Kaj naj piše na nalepki?") && ui.cfg().unchecked.is_empty());

    ui.click("Naprej na tisk");
    ui.click("Vseeno natisni");
    assert!(ui.cfg().unchecked.contains(ROUND));
    // zaslon za tisk: nič ni več zaprto in vprašanja ni še enkrat
    assert!(ui.sees("Nazaj na podatke") && !ui.sees("Kaj naj piše na nalepki?"));
    assert!(!ui.sees(TITLE) && !ui.sees("Najprej popravi rdeče označeno."));

    // nazaj na podatkih je potrditev vidna, opozoril ni več in pot na tisk je odprta
    ui.click("Nazaj na podatke");
    assert!(ui.sees("Tisk brez obveznih podatkov je potrjen.") && !ui.sees("To je treba popraviti") && !ui.sees("Preveri še"));
    ui.click("Naprej na tisk");
    assert!(!ui.sees(TITLE) && ui.sees("Nazaj na podatke"));
}

/// Na zaslonu za tisk je enako: gumb je živ, vpraša, in »Popravi« v preprostem načinu vrne k podatkom.
#[test]
fn print_screen_asks_before_printing_without_mandatory_data() {
    const TITLE: &str = "Natisnem brez obveznih podatkov?";
    let mut ui = Ui::new("tisk", |c| c.fields.quantity.clear());
    assert!(ui.sees("Nazaj na podatke") && !ui.sees(TITLE));
    ui.click("Shrani PDF");
    assert!(ui.sees(TITLE) && ui.sees("Vseeno shrani PDF"));
    ui.click("Popravi");
    assert!(!ui.sees(TITLE) && ui.sees("Kaj naj piše na nalepki?") && ui.cfg().unchecked.is_empty());
}

/// V ozkem oknu od imena dizajna na vrhu ne ostanejo samo tri pike: takrat ga ni.
#[test]
fn design_name_in_the_header_is_readable_or_absent() {
    let name = builtin(ROUND).unwrap().name;
    let shown = |width: f32| {
        let ui = Ui::sized(&format!("uredi:{ROUND}"), vec2(width, 800.0), |_| {});
        ui.texts().iter().filter(|(t, r)| *t == name && r.bottom() < 64.0).map(|(_, r)| r.width()).collect::<Vec<_>>()
    };
    assert!(shown(1100.0).is_empty() && shown(1280.0).is_empty(), "{:?} {:?}", shown(1100.0), shown(1280.0));
    assert!(shown(1700.0).iter().any(|w| *w > 90.0));
}
