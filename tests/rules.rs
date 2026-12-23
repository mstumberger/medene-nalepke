//! Pravila označevanja medu: vsako pravilo z ustreznim in neustreznim primerom.
use medene_nalepke::config::TemplateEntry;
use medene_nalepke::enlarge::{designs_with_room, enlarge_quantity, quantity_overlaps};
use medene_nalepke::model::{Date, Fields, Group, Product};
use medene_nalepke::render::{render, Options, Rendered};
use medene_nalepke::rules::*;
use medene_nalepke::template::{all_builtin, builtin, Element, RunDef, Shape, Template, TextEl, BUILTIN};

const TODAY: Date = Date { day: 23, month: 12, year: 2026 };

fn fields(change: impl FnOnce(&mut Fields)) -> Fields {
    let mut f = Fields::reference();
    change(&mut f);
    f
}

fn found(change: impl FnOnce(&mut Fields)) -> Vec<(Level, Topic, String)> {
    check_fields_at(&fields(change), TODAY).into_iter().map(|f| (f.level, f.topic, f.text)).collect()
}

fn one(level: Level, topic: Topic, words: &str, change: impl FnOnce(&mut Fields)) {
    let list = found(change);
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!((list[0].0, list[0].1), (level, topic), "{list:?}");
    assert!(list[0].2.contains(words), "{list:?}");
}

fn clean(change: impl FnOnce(&mut Fields)) {
    let list = found(change);
    assert!(list.is_empty(), "{list:?}");
}

fn draw(t: &Template, f: &Fields) -> Rendered {
    render(t, &f.values(), &Options::default())
}

fn label(t: &Template, f: &Fields) -> Vec<Finding> {
    check_label(t, f, &draw(t, f))
}

fn rect() -> Template {
    builtin("klasicna-pravokotna").unwrap()
}

/// Zamenja besedilo v predlogi.
fn swap(t: &mut Template, from: &str, to: &str) {
    let mut changed = false;
    for run in runs(t) {
        changed |= run.text.contains(from);
        run.text = run.text.replace(from, to);
    }
    assert!(changed, "{from}");
}

fn runs(t: &mut Template) -> impl Iterator<Item = &mut RunDef> {
    t.elements.iter_mut().filter_map(|l| if let Element::Text(te) = &mut l.el { Some(te) } else { None }).flat_map(|te: &mut TextEl| te.runs.iter_mut())
}

#[test]
fn builtin_designs_pass_every_rule() {
    for (id, _) in BUILTIN {
        let t = builtin(id).unwrap();
        for quantity in ["900 g", "450 g", "250 g"] {
            for change in [Date { day: 31, month: 12, year: 2028 }, Date { day: 0, month: 12, year: 2028 }, Date { day: 0, month: 0, year: 2028 }] {
                let f = fields(|f| (f.quantity, f.best_before) = (quantity.into(), change));
                let mut all = check_fields_at(&f, TODAY);
                all.extend(label(&t, &f));
                // prazen okvir za ročni vpis je edino dovoljeno opozorilo
                if t.quantity_by_hand() {
                    assert_eq!(all.iter().filter(|x| x.level == Level::Warn && x.text.contains("vpiši ročno")).count(), 1, "{id}: {all:?}");
                    all.retain(|x| !x.text.contains("vpiši ročno"));
                }
                assert!(all.is_empty(), "{id} {quantity} {change:?}: {all:?}");
            }
        }
    }
}

#[test]
fn name() {
    one(Level::Block, Topic::Name, "Manjka", |f| f.kind = " ".into());
    for (kind, words) in [
        ("Domači med", "ni dovoljeno"),
        ("Naravni med", "ni dovoljeno"),
        ("Slovenski med", "potrdilom"),
        ("Kočevski gozdni med", "zaščiteno"),
        ("Kraški med", "zaščiteno"),
        ("Istrski med", "zaščiteno"),
        ("Med s cvetnim prahom", "dodatki"),
        ("Sladko zlato", "ni besede"),
    ] {
        one(Level::Warn, Topic::Name, words, |f| f.kind = kind.into());
    }
    for kind in ["Cvetlični med", "Lipov med", "Samotok", "Med v satju", "GOZDNI MED"] {
        clean(|f| f.kind = kind.into());
    }
}

#[test]
fn baking_honey_needs_its_words() {
    let bare = fields(|f| f.kind = "Pekovski med".into());
    assert!(label(&rect(), &bare).iter().any(|f| f.level == Level::Block && f.text.contains("samo za kuhanje in peko")));
    let mut t = rect();
    swap(&mut t, "{navodilo}", "Samo za kuhanje in peko");
    assert_eq!(label(&t, &bare), []);
}

#[test]
fn quantity_format() {
    for ok in ["900 g", "1000 g", "1 kg", "1,5 kg"] {
        clean(|f| f.quantity = ok.into());
    }
    for (bad, right) in [("450g", "450 g"), ("450 G", "450 g"), ("450 gr", "450 g"), ("450 g.", "450 g"), ("1.5kg", "1,5 kg")] {
        assert_eq!(normal_quantity(bad).as_deref(), Some(right));
        one(Level::Block, Topic::Quantity, right, |f| f.quantity = bad.into());
    }
    for bad in ["270 ml", "Teža: 450 g", "najmanj 450 g", "g", "0 g", "450"] {
        assert_eq!(normal_quantity(bad), None, "{bad}");
        one(Level::Block, Topic::Quantity, "g ali kg", |f| f.quantity = bad.into());
    }
    one(Level::Block, Topic::Quantity, "Manjka", |f| f.quantity.clear());
    assert_eq!((grams("1,5 kg"), grams("450 g")), (Some(1500.0), Some(450.0)));

    let mut t = rect();
    swap(&mut t, "Neto količina", "Teža");
    assert!(label(&t, &Fields::reference()).iter().any(|f| f.level == Level::Block && f.text.contains("teža")));
}

#[test]
fn digit_height_by_quantity() {
    for (grams, mm) in [(50.0, 2.0), (51.0, 3.0), (200.0, 3.0), (201.0, 4.0), (1000.0, 4.0), (1001.0, 6.0)] {
        assert_eq!(min_digit_height(grams), mm, "{grams}");
    }
    let small = |quantity: &str, size: f64| {
        let mut t = rect();
        runs(&mut t).filter(|r| r.text.contains("{kolicina}")).for_each(|r| r.size = size);
        label(&t, &fields(|f| f.quantity = quantity.into())).iter().filter(|f| f.topic == Topic::Size && f.level == Level::Block).count()
    };
    // Barlow: števke so visoke 0,7 velikosti pisave
    assert_eq!((small("900 g", 5.8), small("900 g", 5.4)), (0, 1));
    assert_eq!((small("150 g", 4.4), small("150 g", 4.0)), (0, 1));
    assert_eq!((small("50 g", 3.0), small("50 g", 2.6)), (0, 1));
    assert_eq!((small("2 kg", 8.7), small("2 kg", 5.8)), (0, 1));
    assert_eq!(small("4 g", 1.5), 0, "pod 5 g količina ni obvezna");
}

#[test]
fn best_before_wording() {
    let long = |day, month| Date { day, month, year: 2028 }.long();
    assert_eq!(long(31, 12), "31. 12. 2028");
    assert_eq!(long(0, 12), "konca decembra 2028");
    assert_eq!(long(0, 0), "konca 2028");
    assert!(!Date { day: 5, month: 0, year: 2028 }.is_valid());

    let t = rect();
    let text = |d| draw(&t, &fields(|f| f.best_before = d)).prints.iter().map(|p| p.text.clone()).collect::<Vec<_>>().join("|");
    assert!(text(Date { day: 31, month: 12, year: 2028 }).contains("Uporabno najmanj do 31. 12. 2028"));
    assert!(text(Date { day: 0, month: 12, year: 2028 }).contains("Uporabno najmanj do konca decembra 2028"));

    let mut wrong = t.clone();
    swap(&mut wrong, "Uporabno najmanj do", "Uporabno do");
    assert!(label(&wrong, &Fields::reference()).iter().any(|f| f.level == Level::Block && f.topic == Topic::Date));
    // starejši dizajni z napačno besedo se popravijo ob branju
    swap(&mut wrong, "Uporabno do", "Uporabiti najmanj do");
    let read = Template::from_toml(&wrong.to_toml()).unwrap();
    assert_eq!(label(&read, &Fields::reference()), []);
}

#[test]
fn best_before_value() {
    one(Level::Block, Topic::Date, "ne obstaja", |f| f.best_before = Date { day: 31, month: 2, year: 2028 });
    one(Level::Warn, Topic::Date, "mimo", |f| f.best_before = Date { day: 1, month: 12, year: 2026 });
    one(Level::Warn, Topic::Date, "18 mesecev", |f| f.best_before = Date { day: 0, month: 0, year: 2027 });
    one(Level::Warn, Topic::Date, "3 mesece", |f| f.best_before = Date { day: 0, month: 1, year: 2027 });
    clean(|f| f.best_before = Date { day: 0, month: 0, year: 2028 });
    clean(|f| f.best_before = Date { day: 0, month: 6, year: 2027 });
}

#[test]
fn lot_is_mandatory_only_without_a_day() {
    clean(|f| f.lot.clear());
    one(Level::Block, Topic::Lot, "Manjka lot", |f| {
        f.lot.clear();
        f.best_before.day = 0;
    });
    one(Level::Warn, Topic::Lot, "datum", |f| f.lot = "L:31.12.2026".into());

    let mark = |lot: &str| label(&rect(), &fields(|f| f.lot = lot.into())).iter().filter(|f| f.topic == Topic::Lot && f.level == Level::Block).count();
    assert_eq!((mark("L 3152014"), mark("L/4/2026"), mark("315/2010")), (0, 0, 1));
    let mut t = rect();
    swap(&mut t, "{lot}", "Lot {lot}");
    assert_eq!(label(&t, &fields(|f| f.lot = "315/2010".into())), []);
}

#[test]
fn packer() {
    one(Level::Block, Topic::Packer, "ime", |f| f.packer_name.clear());
    one(Level::Block, Topic::Packer, "naslov", |f| f.packer_address.clear());
    one(Level::Warn, Topic::Packer, "poln", |f| f.packer_address = "Ljubljana".into());
    clean(|f| f.packer_phone.clear());
}

#[test]
fn origin_and_blends() {
    for ok in ["Slovenija", "Slovenija 70 %, Hrvaška 30 %", "Slovenija 70% in Hrvaška 30%", "Slovenija 66,5 %, Hrvaška 33,5 %", "Slovenija 50 %, Hrvaška 25 %, Srbija 25 %"] {
        clean(|f| f.country = ok.into());
    }
    let bad = |country: &str, words: &str| one(Level::Block, Topic::Origin, words, |f| f.country = country.into());
    bad("", "Manjka");
    bad("Slovenija, Hrvaška", "delež");
    bad("Slovenija 70 %, Hrvaška", "delež");
    bad("Hrvaška 30 %, Slovenija 70 %", "največjega");
    bad("Slovenija 70 %, Hrvaška 20 %", "100 %");
    bad("Mešanica medu iz EU", "ni več dovoljen");
    bad("mešanica medu iz EU in medu, ki ni iz EU", "ni več dovoljen");
    bad("EU", "ni več dovoljen");
}

#[test]
fn letter_height_depends_on_label_area() {
    let big = Shape::Rect { width: 100.0, height: 80.0, corner_r: 0.0, bleed: 0.0 };
    let small = Shape::Rect { width: 100.0, height: 79.0, corner_r: 0.0, bleed: 0.0 };
    assert_eq!((min_x_height(&big), min_x_height(&small)), (1.2, 0.9));
    let round = label_area_cm2(&Shape::Round { diameter: 60.0, bleed: 3.0, inner_r: 0.0, open_deg: 0.0, low_r: 0.0 });
    assert!((round - 28.27).abs() < 0.01, "{round}");

    let sized = |size: f64, key: &str, shape: &Shape| {
        let mut t = rect();
        t.shape = shape.clone();
        runs(&mut t).filter(|r| r.text.contains(key)).for_each(|r| r.size = size);
        label(&t, &Fields::reference()).into_iter().filter(|f| f.text.contains("Premajhne")).map(|f| f.level).collect::<Vec<_>>()
    };
    // Barlow Condensed: x je visok približno 0,5 velikosti pisave
    let rok = "Uporabno";
    assert_eq!(sized(2.0, rok, &small), []);
    assert_eq!(sized(1.6, rok, &small), [Level::Block]);
    let grown = |size| sized(size, rok, &big).len() < sized(1.6, rok, &big).len();
    assert!(grown(2.8) && !grown(2.0), "na veliki nalepki velja višja meja");
}

#[test]
fn shrunk_mandatory_text_blocks_and_optional_text_warns() {
    let t = rect();
    let f = fields(|f| f.packer_address = "Zelo dolga ulica z dolgim imenom ".repeat(6) + "1, 1000 Ljubljana");
    assert!(label(&t, &f).iter().any(|f| f.level == Level::Block && f.topic == Topic::Packer));
    let f = fields(|f| f.note = "Zelo dolgo navodilo za uporabo medu ".repeat(6));
    let list = label(&t, &f);
    assert!(!list.is_empty() && list.iter().all(|f| f.level == Level::Warn), "{list:?}");
}

#[test]
fn design_without_a_field_is_blocked() {
    for (key, topic) in [("{VRSTA}", Topic::Name), ("{kolicina}", Topic::Quantity), ("{rok}", Topic::Date), ("{drzava}", Topic::Origin), ("{polnilec}", Topic::Packer)] {
        let mut t = rect();
        swap(&mut t, key, "nekaj");
        assert!(label(&t, &Fields::reference()).iter().any(|f| f.level == Level::Block && f.topic == topic), "{key}");
    }
    let mut t = rect();
    swap(&mut t, "{lot}", "");
    assert_eq!(label(&t, &Fields::reference()), [], "z dnem v roku lot ni obvezen");
    assert!(label(&t, &fields(|f| f.best_before.day = 0)).iter().any(|f| f.topic == Topic::Lot && f.level == Level::Block));
}

#[test]
fn healing_claims_and_missing_origin_words_warn() {
    let mut t = rect();
    swap(&mut t, "{navodilo}", "Krepi žile in srce");
    swap(&mut t, "Država porekla: ", "");
    let list = label(&t, &Fields::reference());
    assert_eq!(list.len(), 2, "{list:?}");
    assert!(list.iter().all(|f| f.level == Level::Warn));
}

#[test]
fn every_message_says_what_to_do() {
    let bad = fields(|f| {
        f.kind.clear();
        f.quantity.clear();
        f.lot.clear();
        f.country.clear();
        f.packer_name.clear();
        f.packer_address.clear();
        f.best_before = Date { day: 0, month: 13, year: 2028 };
    });
    let verbs = ["Izberi", "izberi", "Vpiši", "vpiši", "Popravi", "Dodaj", "Skrajšaj", "Naštej"];
    let mut all = check_fields_at(&bad, TODAY);
    all.extend(label(&Template { elements: Vec::new(), ..rect() }, &bad));
    assert!(all.len() >= 12, "{all:?}");
    for f in all {
        assert!(verbs.iter().any(|v| f.text.contains(v)), "{}", f.text);
        assert!(!f.text.contains('\u{2014}'));
    }
}

#[test]
fn small_quantity_digits_can_be_enlarged() {
    let f = Fields::reference();
    for (id, _) in BUILTIN {
        let mut t = builtin(id).unwrap();
        // na dizajnu za ročni vpis količine ni kaj povečati
        if t.quantity_by_hand() {
            continue;
        }
        runs(&mut t).filter(|r| r.text.contains("{kolicina}")).for_each(|r| r.size = 4.0);
        assert!(!label(&t, &f).is_empty());
        assert!(enlarge_quantity(&mut t, &f, None), "{id}");
        assert_eq!(label(&t, &f), [], "{id}");
    }
    // premalo prostora: dizajn ostane, kakršen je
    let mut t = rect();
    runs(&mut t).filter(|r| r.text.contains("{kolicina}")).for_each(|r| r.size = 4.0);
    for l in &mut t.elements {
        if let Element::Text(te) = &mut l.el {
            te.max_width = 3.0;
        }
    }
    let before = t.clone();
    assert!(!enlarge_quantity(&mut t, &f, None));
    assert_eq!(t, before);
}

/// Po »Povečaj številke« je količina dovolj velika in se ničesar ne dotika, ali pa dizajn ostane, kakršen je.
fn check_enlarged(id: &str) {
    let original = builtin(id).unwrap();
    let (product, more): (Product, &[&str]) = match original.group() {
        Group::Honey => (Product::Honey, &["1500 g", "2 kg", "12,5 kg"]),
        Group::Spirits => (Product::Liqueur, &["1,5 l"]),
        Group::Pollen => (Product::Pollen, &["1500 g"]),
    };
    for quantity in product.quantities().iter().chain(more).copied() {
        let f = fields(|f| (f.product, f.kind, f.quantity) = (product, product.kinds()[0].into(), quantity.into()));
        let mut t = original.clone();
        let offered = !more.contains(&quantity);
        if offered {
            // ponujene količine so na vgrajenih dizajnih že dovolj velike, zato jih najprej pomanjšamo
            runs(&mut t).filter(|r| r.text.contains("{kolicina}")).for_each(|r| r.size = 2.0);
        }
        let before = t.clone();
        let done = enlarge_quantity(&mut t, &f, None);
        // za prostornino in za več kot 1 kg med že natisnjenimi besedami povečanja ni
        if offered || original.overprint.is_some() {
            assert_eq!(done, offered && original.group() != Group::Spirits, "{id} {quantity}");
        }
        if done {
            assert!(!quantity_overlaps(&t, &f, None), "{id} {quantity}");
            assert!(label(&t, &f).iter().all(|x| x.level != Level::Block), "{id} {quantity}: {:?}", label(&t, &f));
        } else {
            assert_eq!(t, before, "{id} {quantity}");
        }
    }
}

#[test]
fn enlarged_quantity_never_touches_its_neighbours() {
    std::thread::scope(|s| {
        for (id, _) in all_builtin().filter(|(id, _)| !builtin(id).unwrap().quantity_by_hand()) {
            s.spawn(|| check_enlarged(id));
        }
    });
}

#[test]
fn heavy_jar_has_room_on_the_classic_round_label() {
    let f = fields(|f| f.quantity = "1500 g".into());
    let mut t = builtin("klasicna-okrogla-60").unwrap();
    // samo večje številke bi segle v angleško ime
    runs(&mut t).filter(|r| r.text.contains("{kolicina}")).for_each(|r| r.size = 8.6);
    assert!(quantity_overlaps(&t, &f, None));
    let mut t = builtin("klasicna-okrogla-60").unwrap();
    assert!(enlarge_quantity(&mut t, &f, None) && !quantity_overlaps(&t, &f, None));
}

#[test]
fn design_without_room_stays_and_others_are_offered() {
    // vrstice nad količino in pod njo, ki se nimajo kam odmakniti
    let heavy = fields(|f| f.quantity = "1500 g".into());
    let mut full = rect();
    let row = |t: &Template, key: &str| t.elements.iter().position(|l| matches!(&l.el, Element::Text(te) if te.runs.iter().any(|r| r.text.contains(key)))).unwrap();
    let extra = full.elements[row(&full, "{podnaslov}")].clone();
    let Element::Text(quantity) = &full.elements[row(&full, "{kolicina}")].el else { panic!() };
    let base = quantity.y;
    for dy in [-9.0, -7.0, -5.0, 2.8, 4.8, 6.8] {
        let mut extra = extra.clone();
        if let Element::Text(te) = &mut extra.el {
            (te.id, te.y) = (String::new(), base + dy);
        }
        full.elements.push(extra);
    }
    let before = full.clone();
    assert!(!enlarge_quantity(&mut full, &heavy, None));
    assert_eq!(full, before);

    let mut designs: Vec<TemplateEntry> = all_builtin().map(|(id, _)| TemplateEntry { id: id.to_string(), name: id.to_string(), builtin: true, template: builtin(id).unwrap() }).collect();
    designs.push(TemplateEntry { id: "polna".into(), name: "Polna".into(), builtin: false, template: full });
    let offered = designs_with_room(&designs, "polna", &heavy, None);
    assert!(!offered.is_empty() && offered.len() <= 3);
    assert_eq!(offered[0], "klasicna-pravokotna", "najprej enaka oblika");
    for id in &offered {
        let mut t = builtin(id).unwrap();
        assert!(t.overprint.is_none() && enlarge_quantity(&mut t, &heavy, None), "{id}");
    }
}
