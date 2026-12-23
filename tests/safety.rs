//! Varovanje podatkov: vodnik, osnutek, kopije, pokvarjene datoteke in dnevnik napak.
mod common;
use common::Temp;
use medene_nalepke::app::Session;
use medene_nalepke::config::Config;
use medene_nalepke::data::safety::{self, *};
use medene_nalepke::profile::Profile;
use medene_nalepke::setup::{Setup, Step};
use medene_nalepke::sheet::SlotContent;
use medene_nalepke::template::builtin;
use std::fs;

fn janez() -> Profile {
    Profile { name: "Janez Novak".into(), address: "Glavna ulica 1, 1000 Ljubljana".into(), ..Default::default() }
}

// ---------- začetni vodnik ----------

#[test]
fn setup_walks_through_all_steps() {
    let mut c = Config::default();
    assert!(Setup::needed(&c));
    let mut s = Setup::new(&c);
    assert_eq!(s.step, Step::Welcome);
    assert!(!s.next(&mut c));
    assert_eq!(s.step, Step::Beekeeper);

    // brez obveznih podatkov ne gre naprej in pove, kaj manjka
    assert!(!s.next(&mut c));
    assert_eq!(s.step, Step::Beekeeper);
    assert!(s.error.as_deref().unwrap().contains("ime"));
    assert!(c.profiles.is_empty());

    s.profile = janez();
    s.next(&mut c);
    assert_eq!((s.step, s.error.as_deref(), c.profiles.len()), (Step::Printer, None, 1));
    assert_eq!(c.fields.packer_name, "Janez Novak");

    // nazaj in popravek: isti čebelar, ne drugi
    s.back();
    s.profile.phone = "01 234 56 78".into();
    s.next(&mut c);
    assert_eq!((c.profiles.len(), c.fields.packer_phone.as_str()), (1, "01 234 56 78"));

    (s.printer, s.sheet) = ("HP".into(), "L7160".into());
    s.next(&mut c);
    assert_eq!(s.step, Step::Done);
    assert_eq!((c.printer.as_str(), c.sheet_id.as_str(), c.job.sheet_id.as_str()), ("HP", "L7160", "L7160"));
    assert!(s.next(&mut c) && c.setup_done && !Setup::needed(&c));
}

#[test]
fn setup_can_be_skipped_and_reopened() {
    let mut c = Config::default();
    Setup::new(&c).skip(&mut c);
    assert!(!Setup::needed(&c));
    c.add_profile(janez()).unwrap();
    let mut again = Setup::new(&c);
    assert_eq!(again.profile.name, "Janez Novak");
    again.back();
    assert_eq!(again.step, Step::Welcome);
    // kdor ima čebelarja iz stare različice, vodnika ne vidi
    c.setup_done = false;
    assert!(!Setup::needed(&c));
}

#[test]
fn setup_keeps_a_filled_sheet() {
    let mut c = Config::default();
    c.job.sheet_id = "L7104REV".into();
    c.job.slots = vec![Some(SlotContent::default())];
    let mut s = Setup::new(&c);
    (s.step, s.sheet) = (Step::Printer, "L7160".into());
    s.next(&mut c);
    assert_eq!(c.job.sheet_id, "L7104REV");
}

// ---------- osnutek ----------

fn edited(tmp: &Temp) -> (Session, String) {
    let mut s = Session::new(tmp.store());
    let id = s.duplicate_design("klasicna-amfora", "Moja amfora").unwrap();
    s.open_design(&id).unwrap();
    let c = s.current.as_mut().unwrap();
    c.template.elements.pop();
    c.dirty = true;
    (s, id)
}

#[test]
fn unsaved_design_survives_a_crash() {
    let tmp = Temp::new();
    let (mut s, id) = edited(&tmp);
    s.save_draft().unwrap();
    let template = s.current.as_ref().unwrap().template.clone();
    drop(s);

    let mut s = Session::new(tmp.store());
    assert!(s.recover_draft());
    let c = s.current.as_ref().unwrap();
    assert!(c.dirty && !c.builtin && c.id == id && c.template == template);
    // na disku je še prejšnji dizajn, dokler ga uporabnik ne shrani
    assert_ne!(s.design(&id).unwrap().template, template);
    s.save_current().unwrap();
    s.save_draft().unwrap();
    assert!(load_draft(&s.store).is_none());
    assert!(!Session::new(tmp.store()).recover_draft());
}

#[test]
fn discarded_or_broken_drafts_do_not_come_back() {
    let tmp = Temp::new();
    let (mut s, id) = edited(&tmp);
    s.save_draft().unwrap();
    s.open_design(&id).unwrap();
    s.save_draft().unwrap();
    assert!(!Session::new(tmp.store()).recover_draft());

    tmp.write("nastavitve/osnutek.toml", b"id = 5 [[[");
    let mut s = Session::new(tmp.store());
    assert!(!s.recover_draft() && s.current.is_none());
    assert!(!tmp.0.join("nastavitve/osnutek.toml").exists());
}

#[test]
fn draft_of_a_builtin_or_missing_design_is_saved_as_new() {
    let tmp = Temp::new();
    let mut t = builtin("klasicna-ovalna").unwrap();
    t.elements.pop();
    for id in ["klasicna-ovalna", "../zunaj"] {
        // `builtin` v datoteki je nezaupljiv podatek
        save_draft(&tmp.store(), &Draft { id: id.into(), builtin: false, template: t.clone() }).unwrap();
        let mut s = Session::new(tmp.store());
        assert!(s.recover_draft());
        assert!(s.current.as_ref().unwrap().builtin, "{id}");
        assert!(s.save_current().is_err());
        assert_ne!(s.cfg.template_id, "../zunaj");
    }
}

// ---------- kopije ----------

#[test]
fn backups_rotate_and_are_daily() {
    let tmp = Temp::new();
    let store = tmp.store();
    let c = Config::default();
    assert!(backups(&store).is_empty());
    for day in 1..=13 {
        let now = format!("2026-12-{day:02} 08:05");
        assert!(daily_backup_at(&store, &c, &now).unwrap().is_some());
        assert!(daily_backup_at(&store, &c, &format!("2026-12-{day:02} 19:30")).unwrap().is_none());
    }
    let all = backups(&store);
    assert_eq!(all.len(), KEEP_BACKUPS);
    assert_eq!((all[0].label.as_str(), all[9].label.as_str()), ("13. 12. 2026 ob 08:05", "4. 12. 2026 ob 08:05"));
    // dve v isti minuti se ne prepišeta
    let (a, b) = (backup_at(&store, &c, "2026-12-20 10:00").unwrap(), backup_at(&store, &c, "2026-12-20 10:00").unwrap());
    assert_ne!(a, b);
    assert_eq!(backups(&store)[0].path, b);
}

#[test]
fn restore_brings_back_everything_and_can_be_undone() {
    let tmp = Temp::new();
    let mut s = Session::new(tmp.store());
    let a = s.cfg.add_profile(janez()).unwrap();
    let id = s.duplicate_design("klasicna-amfora", "Moja").unwrap();
    s.save_config().unwrap();
    let copy = backup_at(&s.store, &s.cfg, "2026-01-01 08:00").unwrap();

    s.delete_design(&id).unwrap();
    s.cfg.update_profile(Profile { id: a, name: "Drugo Ime".into(), ..janez() }).unwrap();
    s.restore_backup(&copy).unwrap();
    assert_eq!(s.cfg.profiles[0].name, "Janez Novak");
    assert!(s.design(&id).is_some());

    // stanje pred obnovo je najnovejša kopija
    let before = backups(&s.store)[0].path.clone();
    assert_ne!(before, copy);
    s.restore_backup(&before).unwrap();
    assert_eq!(s.cfg.profiles[0].name, "Drugo Ime");
}

#[test]
fn broken_backup_changes_nothing() {
    let tmp = Temp::new();
    let mut s = Session::new(tmp.store());
    s.cfg.add_profile(janez()).unwrap();
    let before = s.cfg.clone();
    let bad = tmp.write("kopija.nalepke-kopija", b"to ni kopija");
    assert!(s.restore_backup(&bad).is_err());
    assert!(s.restore_backup(&tmp.0.join("ni-je")).is_err());
    assert_eq!(s.cfg, before);
}

// ---------- pokvarjene datoteke ----------

#[test]
fn broken_files_are_set_aside_and_reported_once() {
    let tmp = Temp::new();
    tmp.write("nastavitve/predloge/slab.toml", b"name = [");
    tmp.write("nastavitve/predloge/dober.toml", builtin("klasicna-ovalna").unwrap().to_toml().as_bytes());
    tmp.write("nastavitve/pisave/slaba.ttf", b"to ni pisava");
    tmp.write("nastavitve/logotipi/slaba.png", b"to ni slika");
    tmp.write("nastavitve/pole.toml", b"[[sheet");
    // starejša pokvarjena datoteka z istim imenom ostane
    tmp.write("nastavitve/pokvarjeno/slab.toml", b"prej");

    let s = Session::new(tmp.store());
    let error = s.error.clone().unwrap();
    for name in ["slab.toml", "slaba.ttf", "slaba.png", "pole.toml"] {
        assert_eq!(error.matches(&format!("»{name}«")).count(), 1, "{name}: {error}");
    }
    assert!(s.design("dober").is_some());
    let aside = tmp.0.join("nastavitve/pokvarjeno");
    assert_eq!(fs::read(aside.join("slab.toml")).unwrap(), b"prej");
    assert_eq!(fs::read(aside.join("2-slab.toml")).unwrap(), b"name = [");
    assert!(aside.join("pole.toml").exists() && aside.join("slaba.ttf").exists() && aside.join("slaba.png").exists());

    assert_eq!(Session::new(tmp.store()).error, None, "drugič ni sporočila");
}

#[test]
fn broken_settings_start_with_defaults_and_keep_the_old_file() {
    let tmp = Temp::new();
    tmp.write("nastavitve/nastavitve.toml", b"fields = nic");
    let s = Session::new(tmp.store());
    assert!(s.config_lost && s.error.is_some() && s.cfg.profiles.is_empty());
    assert_eq!(fs::read(tmp.0.join("nastavitve/nastavitve.toml.pokvarjeno")).unwrap(), b"fields = nic");
}

// ---------- dnevnik napak ----------

#[test]
fn panic_is_logged_and_becomes_a_plain_message() {
    let tmp = Temp::new();
    let dir = tmp.0.join("nastavitve");
    safety::install_panic_log(dir.clone());
    let result: Result<(), String> = guarded(|| panic!("podrobnost za razvijalca"));
    let message = result.unwrap_err();
    assert!(message.contains("shranjeno") && !message.contains("podrobnost"));
    let log = fs::read_to_string(dir.join(ERROR_FILE)).unwrap();
    assert!(log.contains("podrobnost za razvijalca") && log.contains("safety.rs"), "{log}");
    assert_eq!(guarded(|| Ok::<_, String>(5)), Ok(5));
}

#[test]
fn error_log_does_not_grow_forever() {
    let tmp = Temp::new();
    tmp.write("nastavitve/dnevnik-napak.txt", &vec![b'a'; 1024 * 1024 + 1]);
    let dir = tmp.0.join("nastavitve");
    log_error(&dir, "novo");
    assert!(fs::metadata(dir.join(ERROR_FILE)).unwrap().len() < 200);
    assert!(dir.join("dnevnik-napak.txt.star").exists());
}
