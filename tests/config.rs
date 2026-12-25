//! Testi nastavitev. Vsak test dela v svoji začasni mapi, ki se na koncu pobriše.
use medene_nalepke::config::{Config, Store};
use medene_nalepke::model::{Date, Fields};
use medene_nalepke::sheet::{builtin_sheets, Calibration, SheetDef};
use medene_nalepke::template::{builtin, BUILTIN, PREPRINTED};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

struct Temp(PathBuf);

impl Temp {
    fn new() -> Temp {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!(
            "medene-config-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Temp(p)
    }
    fn store(&self) -> Store {
        Store::new(self.0.join("nastavitve"))
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sheet(id: &str) -> SheetDef {
    builtin_sheets().into_iter().find(|s| s.id == id).unwrap()
}

fn cal(left: f64, top: f64, pitch_x: f64, pitch_y: f64) -> Calibration {
    Calibration { left, top, pitch_x, pitch_y, ..Calibration::default() }
}

fn write(path: &Path, content: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

#[test]
fn default_config() {
    let t = Temp::new();
    let (c, msg) = t.store().load_report();
    assert_eq!(msg, None);
    assert_eq!(c, Config::default());
    let year = Date::today().year;
    assert_eq!(c.template_id, "klasicna-okrogla-60");
    assert_eq!(c.sheet_id, "L7104REV");
    assert_eq!(c.brightness, 0.0);
    assert_eq!((c.lot_number, c.lot_year), (1, year));
    assert_eq!(c.fields.lot, format!("L/1/{year}"));
    assert_eq!(c.fields.lot, c.lot_string());
    assert_eq!((c.start_slot, c.count, c.copies), (0, 0, 1));
    assert!(c.printer.is_empty() && c.printers.is_empty() && c.presets.is_empty());
}

#[test]
fn save_load_round_trip() {
    let t = Temp::new();
    let store = t.store();
    let mut c = Config { fields: Fields::reference(), ..Config::default() };
    c.fields.kind = "Lipov med".into();
    c.template_id = "klasicna-amfora".into();
    c.sheet_id = "LP12-60R".into();
    c.brightness = -0.15;
    c.lot_number = 7;
    c.lot_year = 2025;
    c.printer = "Canon MG3600 (kopija 1)".into();
    c.set_calibration("Canon MG3600 (kopija 1)", "L7104REV", cal(8.5, 18.0, 66.8, 66.7));
    c.set_calibration("HP.LaserJet", "LP12-60R", cal(11.2, 22.4, 64.1, 64.0));
    c.set_devmode("HP.LaserJet", &[0, 1, 2, 250, 255]);
    c.save_preset("Gozdni 900 g - Jože");
    c.save_preset("Druga izbira");
    c.start_slot = 7;
    c.count = 5;
    c.copies = 3;
    store.save(&c).unwrap();
    let (back, msg) = store.load_report();
    assert_eq!(msg, None);
    assert_eq!(back, c);
    assert_eq!(back.devmode("HP.LaserJet"), Some(vec![0, 1, 2, 250, 255]));
    // drugo shranjevanje prepiše datoteko in ne pusti začasnih datotek
    store.save(&Config::default()).unwrap();
    assert_eq!(store.load(), Config::default());
    let names: Vec<_> = fs::read_dir(store.dir()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names, vec!["nastavitve.toml"]);
}

#[test]
fn unknown_and_missing_keys_and_clamping() {
    let t = Temp::new();
    let store = t.store();
    write(
        &store.dir().join("nastavitve.toml"),
        b"template_id = \"ne-obstaja\"\nbrightness = 5.0\nnova_moznost = 1\nlot_year = 2001\n\n[fields]\nkind = \"Ajdov med\"\nnovo = true\n\n[[presets]]\nname = \"a\"\nbrightness = -9.0\n\n[printers.X]\nprihodnost = 2\n",
    );
    let (c, msg) = store.load_report();
    assert_eq!(msg, None);
    assert_eq!(c.template_id, "ne-obstaja");
    assert_eq!(c.brightness, 0.30);
    assert_eq!(c.presets[0].brightness, -0.30);
    assert_eq!(c.fields.kind, "Ajdov med");
    assert_eq!(c.fields.quantity, "900 g");
    assert_eq!(c.lot_year, 2001);
    assert_eq!(c.copies, 1);
    assert_eq!(c.devmode("X"), None);
}

#[test]
fn broken_file_gives_default_backup_and_message() {
    let t = Temp::new();
    let store = t.store();
    let file = store.dir().join("nastavitve.toml");
    let copy = store.dir().join("nastavitve.toml.pokvarjeno");
    write(&file, b"packer_name = \"Jo\xc5\xbee\nto ni TOML [");
    let original = fs::read(&file).unwrap();
    let (c, msg) = store.load_report();
    assert_eq!(c, Config::default());
    assert!(msg.unwrap().contains("pokvarjene"));
    assert_eq!(fs::read(&copy).unwrap(), original);
    // druga pokvarjena datoteka ne prepiše prve kopije, tudi če jo prepiše šele shranjevanje
    write(&file, b"\xff\xfe drugo");
    store.save(&c).unwrap();
    assert_eq!(fs::read(&copy).unwrap(), original);
    assert_eq!(fs::read(store.dir().join("nastavitve.toml.pokvarjeno-2")).unwrap(), b"\xff\xfe drugo");
    assert_eq!(store.load_report(), (c, None));
}

#[test]
fn calibration_defaults_set_and_reset() {
    let mut c = Config::default();
    let avery = sheet("L7104REV");
    let lp = sheet("LP12-60R");
    let avery_default = cal(8.38, 18.24, 66.90, 66.69);
    let lp_default = cal(11.0, 22.5, 64.0, 64.0);
    assert_eq!(c.calibration("A", &avery), avery_default);
    assert_eq!(c.calibration("A", &lp), lp_default);
    let mine = cal(9.0, 19.0, 67.0, 67.0);
    c.set_calibration("A", "L7104REV", mine.clone());
    assert_eq!(c.calibration("A", &avery), mine);
    assert_eq!(c.calibration("A", &lp), lp_default);
    assert_eq!(c.calibration("B", &avery), avery_default);
    c.set_calibration("A", "LP12-60R", mine.clone());
    c.set_calibration("B", "L7104REV", mine.clone());
    c.reset_calibration("A", "L7104REV");
    assert_eq!(c.calibration("A", &avery), avery_default);
    assert_eq!(c.calibration("A", &lp), mine);
    assert_eq!(c.calibration("B", &avery), mine);
    c.reset_calibration("ne obstaja", "L7104REV");
}

#[test]
fn devmode_invalid_or_empty_is_none() {
    let mut c = Config::default();
    assert_eq!(c.devmode("A"), None);
    c.set_devmode("A", &[]);
    assert_eq!(c.devmode("A"), None);
    c.printers.get_mut("A").unwrap().devmode = "to ni base64 !!".into();
    assert_eq!(c.devmode("A"), None);
}

#[test]
fn advance_lot_follows_or_keeps_edited_lot() {
    let mut c = Config { lot_number: 4, lot_year: 2026, ..Config::default() };
    c.fields.lot = c.lot_string();
    assert_eq!(c.lot_string(), "L/4/2026");
    c.advance_lot();
    assert_eq!((c.lot_number, c.fields.lot.as_str()), (5, "L/5/2026"));
    c.fields.lot = "POSEBNA-1".into();
    c.advance_lot();
    assert_eq!((c.lot_number, c.fields.lot.as_str()), (6, "POSEBNA-1"));
    assert_eq!(c.lot_year, 2026);
}

#[test]
fn presets_save_replace_apply_delete() {
    let mut c = Config { fields: Fields::reference(), brightness: 0.1, ..Config::default() };
    c.save_preset("Jože");
    c.fields.quantity = "450 g".into();
    c.save_preset("Jože");
    c.save_preset("   ");
    assert_eq!(c.presets.len(), 1);
    let stored = c.presets[0].clone();
    c.fields = Fields::default();
    (c.lot_number, c.lot_year) = (9, 2027);
    c.fields.lot = c.lot_string();
    let lot = c.fields.lot.clone();
    c.template_id = "klasicna-amfora".into();
    c.brightness = 0.0;
    assert!(!c.apply_preset("ni"));
    assert_eq!(c.template_id, "klasicna-amfora");
    assert!(c.apply_preset("Jože"));
    // odločitev lastnika: stara številka lota se iz prednastavitve nikoli ne vrne
    assert_ne!(stored.fields.lot, lot);
    assert_eq!(c.fields, Fields { lot: lot.clone(), ..stored.fields });
    assert_eq!((c.lot_number, c.lot_year), (9, 2027));
    assert_eq!(c.fields.quantity, "450 g");
    assert_eq!(c.fields.packer_name, "Janez Novak");
    assert_eq!((c.template_id.as_str(), c.brightness), ("klasicna-okrogla-60", 0.1));
    c.rename_template_id("klasicna-okrogla-60", "novo");
    assert_eq!((c.template_id.as_str(), c.presets[0].template_id.as_str()), ("novo", "novo"));
    c.delete_preset("Jože");
    assert!(c.presets.is_empty());
}

#[test]
fn template_duplicate_rename_delete() {
    let t = Temp::new();
    let store = t.store();
    let base = builtin("klasicna-okrogla-60").unwrap();
    assert_eq!(store.templates().len(), BUILTIN.len() + PREPRINTED.len());
    let id = store.save_template("Klasična – lipov", &base).unwrap();
    assert_eq!(id, "klasicna-lipov");
    let second = store.save_template("Klasična – lipov", &base).unwrap();
    assert_eq!(second, "klasicna-lipov-2");
    // ime, ki bi dalo oznako vgrajene predloge
    assert_eq!(store.save_template("Klasična okrogla 60", &base).unwrap(), "klasicna-okrogla-60-2");
    assert!(store.dir().join("predloge/klasicna-lipov.toml").is_file());

    let all = store.templates();
    let ids: Vec<&str> = all.iter().map(|e| e.id.as_str()).collect();
    let builtin_ids: Vec<&str> = BUILTIN.iter().map(|b| b.0).collect();
    assert_eq!(&ids[..BUILTIN.len()], &builtin_ids[..]);
    assert!(all[..BUILTIN.len()].iter().all(|e| e.builtin));
    let copy = store.find_template(&id).unwrap();
    assert!(!copy.builtin);
    assert_eq!(copy.name, "Klasična – lipov");
    assert_eq!(copy.template.elements, base.elements);
    let original = store.find_template("klasicna-okrogla-60").unwrap();
    assert!(original.builtin);
    assert_eq!(original.template, base);

    let renamed = store.rename_template(&id, "Žametni").unwrap();
    assert_eq!(renamed, "zametni");
    assert!(store.find_template(&id).is_none());
    assert_eq!(store.find_template("zametni").unwrap().name, "Žametni");
    // samo sprememba velikih črk ohrani oznako
    assert_eq!(store.rename_template("zametni", "ŽAMETNI").unwrap(), "zametni");
    assert_eq!(store.find_template("zametni").unwrap().name, "ŽAMETNI");
    assert_eq!(store.rename_template("zametni", "Klasična – lipov").unwrap(), "klasicna-lipov");

    store.delete_template(&second).unwrap();
    assert!(store.find_template(&second).is_none());
    assert!(store.delete_template(&second).is_err());

    assert!(store.save_template("  ", &base).is_err());
    let err = store.delete_template("klasicna-okrogla-60").unwrap_err();
    assert_eq!(err, "Vgrajene predloge ni mogoče izbrisati. Najprej jo podvoji.");
    assert!(store.rename_template("klasicna-amfora", "Moja").is_err());
    assert!(store.find_template("klasicna-amfora").is_some());
}

#[test]
fn user_templates_sorted_by_slovenian_name() {
    let t = Temp::new();
    let store = t.store();
    let base = builtin("klasicna-okrogla-60").unwrap();
    for name in ["Zelena", "Čebela", "Cvet", "Divja"] {
        store.save_template(name, &base).unwrap();
    }
    let names: Vec<String> = store.templates().into_iter().filter(|e| !e.builtin).map(|e| e.name).collect();
    assert_eq!(names, ["Cvet", "Čebela", "Divja", "Zelena"]);
}

#[test]
fn slugs_are_safe() {
    let t = Temp::new();
    let store = t.store();
    let base = builtin("klasicna-okrogla-60").unwrap();
    let id = store.save_template("Žametni čaj/../x", &base).unwrap();
    assert!(!id.contains('/') && !id.contains(".."), "{id}");
    assert_eq!(id, "zametni-caj-x");
    assert_eq!(store.save_template("  -- Đ ć š --  ", &base).unwrap(), "d-c-s");
    assert_eq!(store.save_template("!!!", &base).unwrap(), "predloga");
    assert_eq!(store.save_template("CON", &base).unwrap(), "con-predloga");
}

#[test]
fn template_ids_cannot_leave_the_folder() {
    let t = Temp::new();
    let store = t.store();
    store.save(&Config::default()).unwrap();
    let base = builtin("klasicna-okrogla-60").unwrap();
    store.save_template("Moja", &base).unwrap();
    let outside = store.dir().join("zunaj.toml");
    write(&outside, base.to_toml().as_bytes());
    let absolute = store.dir().join("zunaj").display().to_string();
    for id in ["../nastavitve", "..\\nastavitve", "../zunaj", absolute.as_str(), "C:zunaj", ".."] {
        assert!(store.delete_template(id).is_err(), "{id}");
        assert!(store.rename_template(id, "Ukradena").is_err(), "{id}");
        assert!(store.find_template(id).is_none(), "{id}");
    }
    assert!(store.dir().join("nastavitve.toml").is_file());
    assert_eq!(fs::read(&outside).unwrap(), base.to_toml().as_bytes());
}

#[test]
fn unreadable_user_template_is_skipped_and_reported() {
    let t = Temp::new();
    let store = t.store();
    assert!(store.template_errors().is_empty());
    let base = builtin("klasicna-okrogla-60").unwrap();
    store.save_template("Dobra", &base).unwrap();
    write(&store.dir().join("predloge/slaba.toml"), b"to ni predloga [");
    write(&store.dir().join("predloge/binarna.toml"), b"\xff\x00\xfe");
    write(&store.dir().join("predloge/opombe.txt"), b"ni predloga");
    let user: Vec<String> = store.templates().into_iter().filter(|e| !e.builtin).map(|e| e.id).collect();
    assert_eq!(user, ["dobra"]);
    let errors = store.template_errors();
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(errors.iter().any(|e| e.contains("slaba.toml")));
    assert!(store.find_template("slaba").is_none());
    // neberljive datoteke ne prepišemo, lahko pa jo uporabnik izbriše
    assert_eq!(store.save_template("Slaba", &base).unwrap(), "slaba-2");
    store.delete_template("slaba").unwrap();
    assert_eq!(store.template_errors().len(), 1);
}

#[test]
fn import_logo_copies_and_refuses() {
    let t = Temp::new();
    let store = t.store();
    let png = b"\x89PNG\r\n\x1a\nvsebina";
    let source = t.0.join("vir/Moj Logotip Čebela.PNG");
    write(&source, png);
    let stored = store.import_logo(&source).unwrap();
    assert_eq!(stored, store.dir().join("logotipi/moj-logotip-cebela.png"));
    assert_eq!(fs::read(&stored).unwrap(), png);
    // ista slika se ne podvoji, druga z istim imenom dobi številko
    assert_eq!(store.import_logo(&source).unwrap(), stored);
    write(&source, b"druga slika");
    let other = store.import_logo(&source).unwrap();
    assert_eq!(other, store.dir().join("logotipi/moj-logotip-cebela-2.png"));
    assert_eq!(fs::read(&stored).unwrap(), png);

    let exe = t.0.join("vir/virus.exe");
    write(&exe, b"MZ");
    assert!(store.import_logo(&exe).is_err());
    let traversal = t.0.join("vir/../vir/Moj Logotip Čebela.PNG");
    assert!(store.import_logo(&traversal).is_err());
    let backslash = t.0.join("vir/..\\..\\zlo.png");
    write(&backslash, png);
    assert!(store.import_logo(&backslash).is_err());
    assert!(store.import_logo(&t.0.join("vir/ni.png")).is_err());
    let big = t.0.join("vir/velika.jpg");
    fs::File::create(&big).unwrap().set_len(20 * 1024 * 1024 + 1).unwrap();
    assert!(store.import_logo(&big).unwrap_err().contains("20 MB"));
    assert_eq!(fs::read_dir(store.dir().join("logotipi")).unwrap().count(), 2);
}

#[test]
fn old_logo_choice_in_settings_is_ignored() {
    // starejše različice so logotip hranile v nastavitvah in na mestih; zdaj je slika v dizajnu
    let t = Temp::new();
    let store = t.store();
    let old = "template_id = \"klasicna-amfora\"\nlogo = \"None\"\n[job]\nsheet_id = \"L7104REV\"\nslots = [0, -1]\n[[job.contents]]\ndesign_id = \"klasicna-okrogla-60\"\n[job.contents.logo]\nFile = \"logo.png\"\n[[presets]]\nname = \"Stara\"\n[presets.logo]\nFile = \"logo.png\"\n";
    write(&store.dir().join("nastavitve.toml"), old.as_bytes());
    let (c, msg) = store.load_report();
    assert_eq!(msg, None);
    assert_eq!((c.template_id.as_str(), c.presets[0].name.as_str()), ("klasicna-amfora", "Stara"));
    assert_eq!(c.job.slots[0].as_ref().unwrap().design_id, "klasicna-okrogla-60");
    store.save(&c).unwrap();
    assert!(!fs::read_to_string(store.dir().join("nastavitve.toml")).unwrap().contains("logo"));
}

#[test]
fn user_sheets_add_and_replace() {
    let t = Temp::new();
    let store = t.store();
    assert_eq!(store.sheets(), builtin_sheets());
    let one = |id: &str, cols: u32| {
        format!("[[sheet]]\nid = \"{id}\"\nname = \"Moja\"\ncols = {cols}\nrows = 4\ndiameter = 60.0\nnominal = {{ left = 9.0, top = 19.0, pitch_x = 65.0, pitch_y = 65.0 }}\n")
    };
    let text = one("MOJA", 3) + &one("LP12-60R", 2) + &one("NIC", 0);
    write(&store.dir().join("pole.toml"), text.as_bytes());
    let all = store.sheets();
    assert_eq!(all.len(), builtin_sheets().len() + 1);
    assert_eq!(all.last().unwrap().id, "MOJA");
    assert_eq!(all.iter().find(|s| s.id == "LP12-60R").unwrap().cols, 2);
    assert_eq!(store.sheet_errors().len(), 1);
    write(&store.dir().join("pole.toml"), b"pokvarjeno [");
    assert_eq!(store.sheets(), builtin_sheets());
    assert_eq!(store.sheet_errors().len(), 1);
}

#[test]
fn default_dir_is_named_after_the_program() {
    // samo ime poti, mape ne odpiramo
    assert!(Store::default_dir().to_string_lossy().to_lowercase().contains("medene-nalepke"));
}

fn own_sheet(id: &str) -> SheetDef {
    let mut s = sheet("L7104REV");
    s.id = id.into();
    s.name = "Moja pola".into();
    s
}

#[test]
fn saved_sheet_is_read_back_replaced_and_deleted() {
    let t = Temp::new();
    let store = t.store();
    let mut mine = own_sheet("moja");
    store.save_sheet(&mine).unwrap();
    store.save_sheet(&own_sheet("druga")).unwrap();
    mine.cols = 2;
    store.save_sheet(&mine).unwrap();
    let all = store.sheets();
    assert_eq!(all.len(), builtin_sheets().len() + 2);
    assert_eq!(all.iter().find(|s| s.id == "moja"), Some(&mine));
    assert!(store.sheet_errors().is_empty());
    store.delete_sheet("moja").unwrap();
    assert!(store.sheets().iter().all(|s| s.id != "moja"));
    assert!(store.delete_sheet("moja").is_err());
    store.delete_sheet("druga").unwrap();
    assert_eq!(store.sheets(), builtin_sheets());
    assert!(store.sheet_errors().is_empty());
}

#[test]
fn sheets_that_must_not_be_written_are_refused() {
    let t = Temp::new();
    let store = t.store();
    for id in ["", "L7104REV", "l7104rev", "../zunaj", "a/b", ".skrita", " s presledkom "] {
        assert!(store.save_sheet(&own_sheet(id)).is_err(), "{id:?}");
    }
    let mut broken = own_sheet("nic");
    broken.cols = 0;
    assert!(store.save_sheet(&broken).is_err());
    assert!(store.delete_sheet("L7104REV").is_err());
    assert!(!store.dir().join("pole.toml").exists());
    // pokvarjene datoteke ne prepišemo
    write(&store.dir().join("pole.toml"), b"pokvarjeno [");
    assert!(store.save_sheet(&own_sheet("moja")).is_err());
    assert_eq!(fs::read(store.dir().join("pole.toml")).unwrap(), b"pokvarjeno [");
}

#[test]
fn record_loads_fields_but_keeps_lot() {
    let mut c = Config::default();
    let mut fields = Fields::reference();
    fields.kind = "Lipov med".into();
    fields.lot = "L/1/2000".into();
    c.records.push(medene_nalepke::config::Record { name: "Lipov".into(), fields: fields.clone() });
    c.lot_number = 7;
    c.fields.lot = c.lot_string();
    let (lot, year) = (c.fields.lot.clone(), c.lot_year);
    assert!(c.apply_record("Lipov"));
    assert_eq!(c.fields, Fields { lot: lot.clone(), ..fields });
    assert_eq!((c.lot_number, c.lot_year), (7, year));
    assert!(!c.apply_record("ni je"));
    assert_eq!(c.fields.lot, lot);
}
