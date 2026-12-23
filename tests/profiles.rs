//! Čebelarji: podatki v nastavitvah, selitev starih datotek, en čebelar na nalepko.
mod common;
use common::Temp;
use medene_nalepke::app::{AppState, Session, Undo};
use medene_nalepke::config::{Config, Record, Store};
use medene_nalepke::data::{csv, package};
use medene_nalepke::model::Fields;
use medene_nalepke::profile::{full_address, Profile};
use medene_nalepke::render::{render, Options, PROFILE_LOGO};
use medene_nalepke::sheet::SlotContent;
use medene_nalepke::template::{builtin, Element, Layer};

fn person(name: &str, address: &str) -> Profile {
    Profile { name: name.into(), address: address.into(), ..Default::default() }
}

fn janez() -> Profile {
    Profile { phone: "01 234 56 78".into(), ..person("Janez Novak", "Glavna ulica 1, 1000 Ljubljana") }
}

fn ana() -> Profile {
    Profile { label: "Pridelal in polnil".into(), ..person("Ana Vzorec", "Lipova cesta 2, 2000 Maribor") }
}

/// Vsi podatki na nalepki so od istega čebelarja.
fn whole(f: &Fields, p: &Profile) -> bool {
    let mut copy = f.clone();
    p.apply(&mut copy);
    copy == *f
}

#[test]
fn add_update_and_delete() {
    let mut c = Config::default();
    let a = c.add_profile(janez()).unwrap();
    assert_eq!(c.fields.profile, a, "prvi čebelar je takoj izbran");
    assert_eq!(c.fields.packer_name, "Janez Novak");
    let b = c.add_profile(ana()).unwrap();
    assert_ne!(a, b);
    assert_eq!(c.fields.profile, a, "drugi ne zamenja izbranega");

    assert!(c.add_profile(janez()).unwrap_err().contains("že na seznamu"));
    assert!(c.add_profile(person(" ", "Glavna ulica 1, 1000 Ljubljana")).unwrap_err().contains("ime"));
    assert!(c.add_profile(person("Kdo", " ")).unwrap_err().contains("naslov"));
    assert!(person("Kdo", "Ljubljana").address_hint().is_some() && janez().address_hint().is_none());
    assert_eq!(c.profiles.len(), 2);

    let mut moved = c.profile(&a).unwrap().clone();
    moved.address = "Nova\nulica 5,  1000 Ljubljana ".into();
    c.update_profile(moved).unwrap();
    assert_eq!(c.fields.packer_address, "Nova ulica 5, 1000 Ljubljana");

    c.design_profiles.insert("x".into(), a.clone());
    c.delete_profile(&a).unwrap();
    assert_eq!(c.fields.profile, b);
    assert!(whole(&c.fields, c.profile(&b).unwrap()));
    assert!(c.design_profiles.is_empty());
    assert!(c.delete_profile(&b).unwrap_err().contains("edini"));
}

#[test]
fn full_addresses() {
    for ok in ["Glavna ulica 1, 1000 Ljubljana", "Zgornji Log 12a, 1234 Zgornji Log", "Lipova 3 SI-2000 Maribor"] {
        assert!(full_address(ok), "{ok}");
    }
    for bad in ["", "Ljubljana", "1000 Ljubljana", "Glavna ulica, 1000 Ljubljana", "Glavna ulica 1", "Glavna ulica 1, 1000"] {
        assert!(!full_address(bad), "{bad}");
    }
}

/// Datoteka iz različice 3: podatki polnilca so samo v vsebinah.
const V3: &str = r#"
template_id = "klasicna-okrogla-60"
records = [{ name = "Lipa", fields = { kind = "Lipov med", packer_name = "Ana Vzorec", packer_address = "Lipova cesta 2, 2000 Maribor" } }, { name = "Brez", fields = { kind = "Hojev med" } }]
[fields]
kind = "Gozdni med"
packer_label = "Pridelal in polnil"
packer_name = "Janez Novak"
packer_address = "Glavna ulica 1, 1000 Ljubljana"
packer_phone = "01 234 56 78"
[job]
sheet_id = "L7104REV"
slots = [0, -1, 0]
[[job.contents]]
design_id = "klasicna-okrogla-60"
[job.contents.fields]
packer_name = "Janez Novak"
packer_address = "Glavna ulica 1, 1000 Ljubljana"
packer_phone = "01 234 56 78"
"#;

#[test]
fn old_settings_migrate() {
    let tmp = Temp::new();
    tmp.write("nastavitve/nastavitve.toml", V3.as_bytes());
    let (c, message) = tmp.store().load_report();
    assert_eq!(message, None);
    assert_eq!(c.profiles.len(), 2, "{:?}", c.profiles);
    let first = &c.profiles[0];
    assert_eq!((first.name.as_str(), first.phone.as_str(), first.label.as_str()), ("Janez Novak", "01 234 56 78", "Pridelal in polnil"));
    assert_eq!(c.fields.profile, first.id);
    assert_eq!(c.job.slots[0].as_ref().unwrap().fields.profile, first.id);
    assert_eq!(c.records[0].fields.profile, c.profiles[1].id);
    assert!(whole(&c.records[1].fields, first), "vsebina brez polnilca dobi prvega čebelarja");

    // selitev se zgodi enkrat; shranjena datoteka je enaka
    tmp.store().save(&c).unwrap();
    assert_eq!(tmp.store().load(), c);
}

#[test]
fn settings_without_packer_give_no_profile() {
    let tmp = Temp::new();
    tmp.write("nastavitve/nastavitve.toml", b"records = []\n[fields]\nkind = \"Lipov med\"\n");
    let c = tmp.store().load();
    assert!(c.profiles.is_empty() && c.fields.profile.is_empty());
}

fn two(tmp: &Temp) -> (AppState, String, String) {
    let mut state = AppState::new(tmp.store());
    let a = state.cfg.add_profile(janez()).unwrap();
    let b = state.cfg.add_profile(ana()).unwrap();
    (state, a, b)
}

#[test]
fn every_slot_has_exactly_one_profile() {
    let tmp = Temp::new();
    let (mut state, a, b) = two(&tmp);
    state.set(0, state.current_content());
    state.choose_profile(&b);
    state.set(1, state.current_content());
    let owner = |s: &AppState, i: usize| s.slot(i).unwrap().fields.profile.clone();
    assert_eq!((owner(&state, 0), owner(&state, 1)), (a.clone(), b.clone()), "izbira ne spremeni že zapolnjenih mest");

    // sprememba podatkov popravi vse njegove nalepke, tujih ne
    state.cfg.update_profile(Profile { id: a.clone(), phone: "040 000 000".into(), ..janez() }).unwrap();
    assert_eq!(state.slot(0).unwrap().fields.packer_phone, "040 000 000");
    assert!(whole(&state.slot(1).unwrap().fields, state.cfg.profile(&b).unwrap()));

    // ročno zmešani podatki se ob uskladitvi popravijo v celoti
    state.edit_slots(&[1], |c| c.fields.packer_name = "Janez Novak".into());
    state.sync();
    assert!(whole(&state.slot(1).unwrap().fields, state.cfg.profile(&b).unwrap()));

    state.apply_profile_to(&[0, 1], &b);
    assert!([0, 1].iter().all(|i| whole(&state.slot(*i).unwrap().fields, state.cfg.profile(&b).unwrap())));
}

#[test]
fn undo_on_the_sheet_keeps_new_profile_data() {
    let tmp = Temp::new();
    let (mut state, a, _) = two(&tmp);
    state.set(0, state.current_content());
    state.commit();
    state.clear(&[0]);
    state.commit();
    state.cfg.update_profile(Profile { id: a, phone: "040 000 000".into(), ..janez() }).unwrap();
    state.undo();
    assert_eq!(state.slot(0).unwrap().fields.packer_phone, "040 000 000");
}

#[test]
fn design_remembers_its_profile() {
    let tmp = Temp::new();
    let mut s = Session::new(tmp.store());
    let a = s.cfg.add_profile(janez()).unwrap();
    let b = s.cfg.add_profile(ana()).unwrap();
    s.cfg.assign_profile("klasicna-amfora", &b);
    s.cfg.assign_profile("klasicna-ovalna", &a);
    s.open_design("klasicna-amfora").unwrap();
    assert_eq!(s.cfg.fields.profile, b);
    s.open_design("klasicna-ovalna").unwrap();
    assert_eq!(s.cfg.fields.profile, a);
    // dizajn brez svojega čebelarja obdrži zdajšnjega
    s.open_design("klasicna-pravokotna").unwrap();
    assert_eq!(s.cfg.fields.profile, a);

    // kopija in preimenovan dizajn obdržita čebelarja
    let copy = s.duplicate_design("klasicna-amfora", "Moja amfora").unwrap();
    let renamed = s.rename_design(&copy, "Druga amfora").unwrap();
    assert_eq!(s.cfg.design_profiles.get(&renamed), Some(&b));
    assert!(!s.cfg.design_profiles.contains_key(&copy));
}

#[test]
fn deleted_profile_and_design_come_back() {
    let tmp = Temp::new();
    let mut s = Session::new(tmp.store());
    let a = s.cfg.add_profile(janez()).unwrap();
    let b = s.cfg.add_profile(ana()).unwrap();
    s.cfg.job.slots = vec![Some(SlotContent { design_id: "klasicna-amfora".into(), fields: s.cfg.fields.clone(), brightness: 0.0 })];
    let before = s.cfg.clone();
    s.delete_profile(&a).unwrap();
    assert_eq!(s.cfg.job.slots[0].as_ref().unwrap().fields.profile, b);
    assert!(matches!(s.undo, Some(Undo::Profile { .. })));
    s.undo_delete().unwrap();
    assert_eq!(s.cfg, before);

    let id = s.duplicate_design("klasicna-amfora", "Moja").unwrap();
    let template = s.design(&id).unwrap().template.clone();
    s.delete_design(&id).unwrap();
    assert!(s.design(&id).is_none());
    s.undo_delete().unwrap();
    assert_eq!(s.design(&id).unwrap().template, template);
}

#[test]
fn csv_packer_is_never_mixed_with_the_profile() {
    let mut c = Config::default();
    let a = c.add_profile(janez()).unwrap();
    let rows = |text: &str| {
        let t = csv::parse(text.as_bytes()).unwrap();
        csv::labels(&t, &csv::guess_mapping(&t.header), &c.fields).0
    };
    let mapping_has_packer = csv::guess_mapping(&["Ime".into(), "Naslov".into()]).len();
    assert_eq!(mapping_has_packer, 2, "stolpca Ime in Naslov morata biti prepoznana");
    let f = &rows("Ime;Naslov\nMeta Zgled;Polje 3, 3000 Celje\n")[0].0;
    assert_eq!((f.packer_name.as_str(), f.packer_phone.as_str(), f.profile.as_str()), ("Meta Zgled", "", ""));
    // samo ime znanega čebelarja: vsi njegovi podatki
    let known = rows("Ime\njanez novak\n")[0].0.clone();
    c.records = vec![Record { name: "csv".into(), fields: known }];
    c.sync_profiles();
    assert_eq!(c.records[0].fields.profile, a);
    assert!(whole(&c.records[0].fields, c.profile(&a).unwrap()));
}

const LOGO: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10" fill="#123456"/></svg>"##;

fn add_logo(tmp: &Temp, store: &Store) -> String {
    let path = store.import_logo(&tmp.write("uvoz/znak.svg", LOGO)).unwrap();
    path.file_name().unwrap().to_string_lossy().into_owned()
}

#[test]
fn profile_logo_shows_only_when_set() {
    let tmp = Temp::new();
    let store = tmp.store();
    let name = add_logo(&tmp, &store);
    let mut t = builtin("klasicna-pravokotna").unwrap();
    t.elements.push(Layer::from(Element::Image { file: PROFILE_LOGO.into(), x: 0.0, y: 0.0, w: 10.0, h: 5.0, rotation: 0.0 }));
    let o = Options { assets_dir: Some(store.assets_dir()), ..Default::default() };
    let mut f = Fields::reference();
    let without = render(&t, &f.values(), &o);
    assert!(without.problems.is_empty() && !without.body.contains("<image"));
    f.packer_logo = name;
    let with = render(&t, &f.values(), &o);
    assert!(with.problems.is_empty() && with.body.contains("<image"));
    // ime iz nastavitev je nezaupljivo: pot izven mape se ne prebere
    f.packer_logo = "../nastavitve.toml".into();
    let bad = render(&t, &f.values(), &o);
    assert!(!bad.body.contains("<image") && bad.problems.len() == 1);
}

#[test]
fn logo_travels_with_the_backup_but_not_with_the_design() {
    let tmp = Temp::new();
    let store = tmp.store();
    let logo = add_logo(&tmp, &store);
    let mut c = Config::default();
    c.add_profile(Profile { logo, ..janez() }).unwrap();
    let mut t = builtin("klasicna-pravokotna").unwrap();
    t.elements.push(Layer::from(Element::Image { file: PROFILE_LOGO.into(), x: 0.0, y: 0.0, w: 10.0, h: 5.0, rotation: 0.0 }));
    store.save_template("Z logotipom", &t).unwrap();
    let design = package::export_design(&store, &t).unwrap();
    assert!(!design.contains("znak.svg"));
    let backup = package::export_backup(&store, &c).unwrap();

    let other = Store::new(tmp.0.join("drugje"));
    let restored = package::import_backup(&other, backup.as_bytes()).unwrap();
    let logo = &restored.profiles[0].logo;
    assert!(!logo.is_empty() && other.assets_dir().join(logo).is_file());
    assert_eq!(&restored.fields.packer_logo, logo);
    let id = package::import_design(&other, design.as_bytes()).unwrap();
    let t = other.find_template(&id).unwrap().template;
    assert!(t.elements.iter().any(|l| matches!(&l.el, Element::Image { file, .. } if file == PROFILE_LOGO)));
}
