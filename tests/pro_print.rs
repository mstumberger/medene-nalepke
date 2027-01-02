//! Zaslon za tisk in podatki: razveljavitev, strani, serije, CSV, dnevnik, čarovnik za kalibracijo,
//! papir po meri, obrezne oznake, paketi dizajnov in varnostne kopije. Brez tiskalnika in okna.
use medene_nalepke::app::{gallery_order, AppState, Series, SeriesField, ShapeFilter, FESTIVE, NEWEST};
use medene_nalepke::config::{Config, Store, TemplateEntry};
use medene_nalepke::data::{csv, log, package, series};
use medene_nalepke::model::{Date, Fields};
use medene_nalepke::output::{self, Format};
use medene_nalepke::sheet::{self, builtin_sheets, Calibration, LabelShape, SheetDef, SlotContent};
use medene_nalepke::template::{blank, builtin, Element, Shape, Template, BUILTIN};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

const MAIN: &str = "klasicna-okrogla-60";

struct Temp(PathBuf);

impl Temp {
    fn new() -> Temp {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("medene-pro-print-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }
    fn store(&self) -> Store {
        Store::new(&self.0)
    }
    fn state(&self) -> AppState {
        let mut state = AppState::new(self.store());
        state.set_current_fields(Fields::reference());
        state.commit();
        state
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn content() -> SlotContent {
    SlotContent { design_id: MAIN.into(), fields: Fields::reference(), ..Default::default() }
}

fn lots(state: &AppState) -> Vec<String> {
    state.cfg.job.slots.iter().flatten().map(|c| c.fields.lot.clone()).collect()
}

fn l7104() -> SheetDef {
    builtin_sheets().into_iter().find(|s| s.id == "L7104REV").unwrap()
}

// ---------- razveljavi / ponovi ----------

#[test]
fn undo_and_redo_slots_sheet_and_calibration() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    assert!(!state.can_undo() && !state.can_redo());
    state.set(0, content());
    state.commit();
    state.fill_all(content());
    state.commit();
    state.add_offset(1.0, 0.0);
    let moved = state.calibration();
    state.undo();
    assert_eq!(state.calibration(), state.sheet().default_calibration());
    assert_eq!(state.filled_count(), 12);
    state.undo();
    assert_eq!(state.filled_count(), 1);
    state.undo();
    assert_eq!(state.filled_count(), 0);
    assert!(!state.can_undo() && state.can_redo());
    state.redo();
    state.redo();
    state.redo();
    assert_eq!((state.filled_count(), state.calibration()), (12, moved));
    assert!(!state.can_redo());

    // sprememba pole
    state.clear_all();
    state.set_sheet("L7160");
    state.commit();
    state.undo();
    assert_eq!(state.sheet().id, "L7104REV");
    assert_eq!(state.cfg.sheet_id, "L7104REV");
    assert_eq!(state.filled_count(), 12);
    // nova sprememba po razveljavitvi izbriše ponovitve
    state.clear(&[0]);
    assert!(!state.can_redo());
    state.undo();
    assert_eq!(state.filled_count(), 12);
}

// ---------- strani ----------

#[test]
fn pages_add_duplicate_delete_and_fill_spills_over() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    assert_eq!((state.pages(), state.page), (1, 0));
    assert_eq!(state.place(&[(content(), 30)]), (30, 30));
    assert_eq!((state.pages(), state.filled_count()), (3, 30));
    assert_eq!(state.filled_pages(), [0, 1, 2]);

    state.set_page(2);
    assert_eq!(state.page_range(), 24..36);
    state.select_all();
    assert_eq!(state.selected_slots(), (24..36).collect::<Vec<_>>());
    state.clear_selected();
    assert_eq!(state.filled_pages(), [0, 1]);
    state.fill_all(content());
    assert_eq!(state.filled_count(), 36);

    state.delete_page();
    assert_eq!((state.pages(), state.page, state.filled_count()), (2, 1, 24));
    assert!(state.duplicate_page());
    assert_eq!((state.pages(), state.page, state.filled_count()), (3, 2, 36));
    // vmesnik si stanje zapomni po vsaki spremembi
    state.commit();
    assert!(state.add_page());
    assert_eq!((state.pages(), state.page, state.filled_count()), (4, 3, 36));
    assert_eq!(state.filled_pages(), [0, 1, 2], "prazna stran se ne tiska");
    state.undo();
    assert_eq!(state.pages(), 3);

    while state.add_page() {}
    assert_eq!(state.pages(), sheet::MAX_PAGES);
    let (placed, wanted) = state.place(&[(content(), 100_000)]);
    assert!(placed < wanted && state.cfg.job.slots.len() == sheet::MAX_PAGES * 12);
}

#[test]
fn pages_survive_reload_and_sheet_change_and_old_files_load() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    state.place(&[(content(), 14)]);
    state.save().unwrap();
    let mut again = AppState::new(tmp.store());
    assert_eq!((again.pages(), again.filled_count()), (2, 14));
    assert_eq!(again.cfg.job, state.cfg.job);
    // manjša pola: strani ostanejo, mesta druge strani ostanejo na drugi strani
    again.set_sheet("L7160");
    assert_eq!((again.pages(), again.filled_count()), (2, 14));
    assert_eq!(again.filled_slots()[12..], [again.capacity(), again.capacity() + 1]);

    // datoteka brez `per_page` je ena stran
    let old = "[job]\nsheet_id = \"L7104REV\"\nslots = [0, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 0]\n\n\
               [[job.contents]]\ndesign_id = \"klasicna-okrogla-60\"\n";
    std::fs::write(tmp.0.join("nastavitve.toml"), old).unwrap();
    let state = AppState::new(tmp.store());
    assert!(state.startup_messages.is_empty());
    assert_eq!((state.pages(), state.filled_slots()), (1, vec![0, 11]));
    assert_eq!(state.cfg.style, sheet::PageStyle::default());

    // nezaupljivo število mest na strani
    std::fs::write(tmp.0.join("nastavitve.toml"), "[job]\nsheet_id = \"L7104REV\"\nper_page = 999999999\nslots = [0]\n").unwrap();
    assert_eq!(AppState::new(tmp.store()).pages(), 1);
}

#[test]
fn multi_page_job_makes_one_pdf_and_one_file_per_page() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    state.place(&[(content(), 25)]);
    let pages = state.export_pages();
    assert_eq!(pages.len(), 3);
    assert_eq!(pages[0].matches("<use ").count(), 12);
    assert_eq!(pages[2].matches("<use ").count(), 1);
    assert_eq!(state.print_pages().len(), 3);

    let pdf = output::pdf_pages(&pages).unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    assert_eq!(output::pdf_page_count(&pdf), 3);
    let (w, h) = output::pdf_page_size_mm(&pdf).unwrap();
    assert!((w - 210.0).abs() < 0.01 && (h - 297.0).abs() < 0.01, "{w} {h}");
    assert_eq!(output::pdf_page_count(&output::pdf_pages(&pages[..1]).unwrap()), 1);
    assert!(output::pdf_pages(&[]).is_err());

    let written = output::write_export(Format::Svg, &pages, 300.0, &tmp.0.join("pola.svg")).unwrap();
    let names: Vec<_> = written.iter().map(|p| p.file_name().unwrap().to_str().unwrap()).collect();
    assert_eq!(names, ["pola-1.svg", "pola-2.svg", "pola-3.svg"]);
    assert_eq!(std::fs::read_to_string(&written[2]).unwrap(), pages[2]);
    // oštevilčenih datotek ne prepiše brez vprašanja
    assert!(output::write_export(Format::Svg, &pages, 300.0, &tmp.0.join("pola.svg")).unwrap_err().contains("že obstaja"));
    let one = output::write_export(Format::Pdf, &pages, 300.0, &tmp.0.join("vse.pdf")).unwrap();
    assert_eq!(output::pdf_page_count(&std::fs::read(&one[0]).unwrap()), 3);
    let png = output::write_export(Format::Png, &pages[2..], 100.0, &tmp.0.join("ena.png")).unwrap();
    assert_eq!(png, [tmp.0.join("ena.png")]);
}

#[test]
fn blockers_name_the_page() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    state.place(&[(content(), 12)]);
    state.place(&[(SlotContent { fields: Fields { packer_name: String::new(), ..Fields::reference() }, ..content() }, 2)]);
    assert_eq!(state.blockers(), ["Stran 2, mesti 1 in 2: Manjka ime čebelarja. Vpiši ga pod »Čebelarji«."]);
    assert_eq!(state.slot_name(13), "Stran 2, mesto 2");
}

// ---------- serije ----------

#[test]
fn series_numbers_increase() {
    assert_eq!(series::increment("L/4/2026", 3).as_deref(), Some("L/7/2026"));
    assert_eq!(series::increment("2026-009", 1).as_deref(), Some("2026-010"));
    assert_eq!(series::increment("900 g", 50).as_deref(), Some("950 g"));
    assert_eq!(series::increment("Čebela 7", 1).as_deref(), Some("Čebela 8"));
    assert_eq!(series::increment("š12", 1).as_deref(), Some("š13"));
    assert_eq!(series::increment("brez", 1), None);
    assert_eq!(series::increment("99999999999999999999999", 1), None);

    let tmp = Temp::new();
    let mut state = tmp.state();
    let year = 2026;
    state.cfg.fields.lot = "MOJ-LOT".into();
    let mut c = content();
    c.fields.lot = format!("L/5/{year}");
    let sr = Series { field: SeriesField::Lot, start: 10, count: 4, step: 2, per_page: false };
    assert_eq!(state.fill_series(c.clone(), sr), Ok(4));
    assert_eq!((state.pages(), state.filled_slots()), (2, vec![10, 11, 12, 13]));
    assert_eq!(lots(&state), [5, 7, 9, 11].map(|n| format!("L/{n}/{year}")));
    // po tisku serije ostane lot, ki ga je uporabnik vpisal
    state.after_output().unwrap();
    assert_eq!(state.cfg.fields.lot, "MOJ-LOT");
    assert_eq!(state.cfg.recent_lots, ["MOJ-LOT"]);
    assert_eq!(tmp.store().load().fields.lot, "MOJ-LOT");

    state.clear_all();
    let sr = Series { field: SeriesField::Lot, start: 11, count: 14, step: 1, per_page: true };
    assert_eq!(state.fill_series(c.clone(), sr), Ok(14));
    let got = lots(&state);
    assert_eq!(got[0], format!("L/5/{year}"));
    assert!(got[1..13].iter().all(|l| *l == format!("L/6/{year}")));
    assert_eq!(got[13], format!("L/7/{year}"));

    c.fields.lot = "brez".into();
    assert!(state.fill_series(c, sr).unwrap_err().contains("ni številke"));
}

// ---------- CSV ----------

#[test]
fn csv_semicolon_quotes_and_windows_1250() {
    // "vrsta;količina;rok;count" v Windows-1250
    let mut bytes = b"Vrsta;Koli\xe8ina;Rok;count\r\n".to_vec();
    bytes.extend_from_slice(b"\"Cvetli\xe8ni med\";450 g;1. 2. 2028;3\r\n\r\n");
    bytes.extend_from_slice(b"\"Med; \"\"posebni\"\"\";250 g;2029-12-31;\r\n");
    let table = csv::parse(&bytes).unwrap();
    assert_eq!(table.header, ["Vrsta", "Količina", "Rok", "count"]);
    let mapping = csv::guess_mapping(&table.header);
    assert_eq!(mapping.len(), 4);
    let (labels, errors) = csv::labels(&table, &mapping, &Fields::reference());
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!((labels[0].0.kind.as_str(), labels[0].0.subtitle.as_str(), labels[0].1), ("Cvetlični med", "FLOWER HONEY", 3));
    assert_eq!(labels[0].0.best_before, Date { day: 1, month: 2, year: 2028 });
    assert_eq!((labels[1].0.kind.as_str(), labels[1].1), ("Med; \"posebni\"", 1));
    // neznan podatek ostane iz trenutne vsebine
    assert_eq!(labels[1].0.lot, "L/4/2026");

    let utf8 = "\u{feff}vrsta,lot\nŽajbljev med,L/1/2026\n".as_bytes();
    let table = csv::parse(utf8).unwrap();
    assert_eq!(table.rows[0].1, ["Žajbljev med", "L/1/2026"]);
    assert_eq!(table.header[0], "vrsta");
}

#[test]
fn csv_bad_rows_limits_and_formulas() {
    let text = "vrsta;rok;count\nA;31.2.2028;1\nB;;0\nC;;100000\nD;;2;odveč\n=cmd|' /C calc'!A0;;1\nE\n";
    let table = csv::parse(text.as_bytes()).unwrap();
    let (labels, errors) = csv::labels(&table, &csv::guess_mapping(&table.header), &Fields::reference());
    assert_eq!(errors.len(), 5, "{errors:?}");
    assert!(errors[0].starts_with("Vrstica 2:") && errors[0].contains("datum"), "{errors:?}");
    // formula ostane navadno besedilo
    assert_eq!(labels.len(), 1);
    assert_eq!(labels[0].0.kind, "=cmd|' /C calc'!A0");

    let long = format!("vrsta\n{}\n", "a".repeat(csv::MAX_CELL_CHARS + 1));
    let table = csv::parse(long.as_bytes()).unwrap();
    assert_eq!(csv::labels(&table, &csv::guess_mapping(&table.header), &Fields::reference()).1.len(), 1);

    let many = format!("count\n{}", "500\n".repeat(11));
    let table = csv::parse(many.as_bytes()).unwrap();
    let (labels, errors) = csv::labels(&table, &csv::guess_mapping(&table.header), &Fields::reference());
    assert_eq!((labels.len(), errors.len()), (10, 1));

    assert!(csv::parse(&vec![b'a'; csv::MAX_BYTES as usize + 1]).is_err());
    assert!(csv::parse(format!("a\n{}", "x\n".repeat(csv::MAX_ROWS + 1)).as_bytes()).is_err());
    assert!(csv::parse(format!("{}\nx\n", "a;".repeat(100)).as_bytes()).is_err());
    assert!(csv::parse(b"a\n\"odprto").is_err());
    assert!(csv::parse(b"a\0b\nc\n").is_err());
    assert!(csv::parse(b"samo naslov\n").is_err());
}

// ---------- dnevnik ----------

#[test]
fn log_write_search_rotate_and_export() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    state.place(&[(content(), 13)]);
    let entry = state.log_entry("tisk", "Testni", 2);
    assert_eq!(entry.row.len(), 1);
    assert_eq!((entry.row[0].count, entry.row[0].lot.as_str()), (26, "L/4/2026"));
    assert_eq!(entry.row[0].best_before, "31. 12. 2028");
    log::append(&tmp.0, entry.clone()).unwrap();
    let mut second = entry.clone();
    second.target = "=HYPERLINK(\"x\")".into();
    second.output = "PDF".into();
    log::append(&tmp.0, second).unwrap();
    let all = log::load(&tmp.0);
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].output, "PDF", "najnovejši prvi");
    assert_eq!(log::search(&all, "testni l/4/2026").len(), 1);
    assert_eq!(log::search(&all, "gozdni").len(), 2);
    assert!(log::search(&all, "lipov").is_empty());

    let text = log::to_csv(&log::search(&all, ""));
    assert!(text.starts_with("\u{feff}Čas;"));
    assert_eq!(text.lines().count(), 3);
    assert!(text.contains("\"'=HYPERLINK(\"\"x\"\")\""), "{text}");

    // rotacija ob polni datoteki
    for _ in 2..log::MAX_ENTRIES + 1 {
        log::append(&tmp.0, log::Entry { time: "t".into(), ..Default::default() }).unwrap();
    }
    assert!(tmp.0.join(log::OLD_FILE).exists());
    assert_eq!(log::load(&tmp.0).len(), log::MAX_ENTRIES + 1);

    // pokvarjen dnevnik se ohrani
    std::fs::write(tmp.0.join(log::LOG_FILE), "[[[").unwrap();
    log::append(&tmp.0, entry).unwrap();
    assert_eq!(std::fs::read_to_string(tmp.0.join(format!("{}.pokvarjen-1", log::LOG_FILE))).unwrap(), "[[[");
}

#[test]
fn log_time_is_slovenian() {
    assert_eq!(log::local_time(0), "1970-01-01 01:00");
    // 29. 3. 2026 ob 01:00 UTC se premakne na poletni čas, 25. 10. 2026 nazaj
    assert_eq!(log::local_time(1_774_745_999), "2026-03-29 01:59");
    assert_eq!(log::local_time(1_774_746_000), "2026-03-29 03:00");
    assert_eq!(log::local_time(1_792_889_999), "2026-10-25 02:59");
    assert_eq!(log::local_time(1_792_890_000), "2026-10-25 02:00");
}

// ---------- čarovnik za kalibracijo ----------

/// Tiskalnik z merilom in odmikom: kje pristane to, kar program postavi na `p`.
fn printer(p: (f64, f64)) -> (f64, f64) {
    (p.0 * 1.004 + 0.8, p.1 * 0.997 - 1.2)
}

fn ends(s: &SheetDef, c: &Calibration) -> [(f64, f64); 2] {
    let all = s.centres(c);
    [all[0], all[all.len() - 1]]
}

#[test]
fn wizard_puts_labels_back_on_the_die_cuts() {
    let s = l7104();
    let used = s.default_calibration();
    let [a, b] = ends(&s, &used).map(printer);
    let new = sheet::wizard_from_centres(&s, &used, a, b).unwrap();
    for (got, want) in s.centres(&new).into_iter().map(printer).zip(s.centres(&s.nominal)) {
        assert!((got.0 - want.0).abs() < 0.03 && (got.1 - want.1).abs() < 0.03, "{got:?} {want:?}");
    }

    let die = s.centres(&s.nominal);
    let printed = s.centres(&used);
    let corners = [0, 2, 9, 11].map(|i| {
        let p = printer(printed[i]);
        (p.0 - die[i].0, p.1 - die[i].1)
    });
    let by_corners = sheet::wizard_from_errors(&s, &used, corners).unwrap();
    for (x, y) in [(new.left, by_corners.left), (new.top, by_corners.top), (new.pitch_x, by_corners.pitch_x), (new.pitch_y, by_corners.pitch_y)] {
        assert!((x - y).abs() < 0.02, "{new:?} {by_corners:?}");
    }

    // brez napake: mere proizvajalca
    let exact = sheet::wizard_from_errors(&s, &s.nominal, [(0.0, 0.0); 4]).unwrap();
    assert_eq!(exact, s.nominal);
    // nesmiselne meritve
    assert!(sheet::wizard_from_centres(&s, &used, (0.0, 0.0), (1.0, 1.0)).is_err());
    assert!(sheet::wizard_from_centres(&s, &used, (f64::NAN, 0.0), b).is_err());
    // ena sama nalepka: samo odmik
    let mut one = s.clone();
    (one.cols, one.rows) = (1, 1);
    let c = sheet::wizard_from_errors(&one, &one.nominal, [(1.0, -2.0); 4]).unwrap();
    assert!((c.left - one.nominal.left + 1.0).abs() < 0.011 && (c.top - one.nominal.top - 2.0).abs() < 0.011, "{c:?}");
}

// ---------- papir po meri ----------

#[cfg(not(windows))]
#[test]
fn lp_gets_custom_media_and_printer_limits_are_read() {
    use medene_nalepke::print::cups::{job_args, lp_args_media, paper_supported};
    use medene_nalepke::print::{media_name, paper_matches, PrintJob};
    assert_eq!(media_name((210.0, 297.0)), "A4");
    assert_eq!(media_name((100.0, 150.5)), "Custom.100x150.5mm");
    let a = lp_args_media("HP", "t", 2, "Custom.100x150mm", "/tmp/x.pdf");
    assert!(a.contains(&"media=Custom.100x150mm".to_string()) && !a.contains(&"media=A4".to_string()));
    assert_eq!(a[a.len() - 2..], ["--", "/tmp/x.pdf"]);

    let pages = vec![String::new(), String::new()];
    let none = Default::default();
    let job = PrintJob { printer: "HP", title: "t", pages: &pages, paper: (100.0, 150.0), copies: 2, devmode: None, options: &none };
    let args = job_args(&job, "f");
    assert!(args.windows(2).any(|w| w == ["-o", "collate=true"]));
    assert_eq!(args[args.len() - 2..], ["--", "f"]);
    let single = PrintJob { pages: &pages[..1], paper: (210.0, 297.0), ..job };
    assert!(!job_args(&single, "f").contains(&"collate=true".to_string()));

    let custom = "PageSize/Media Size: *A4 A5 Letter Custom.WIDTHxHEIGHT\nColorModel/Color: *RGB\n";
    let fixed = "PageSize/Media Size: *A4 A5 Letter\n";
    assert_eq!(paper_supported(custom, (100.0, 150.0)), Some(true));
    assert_eq!(paper_supported(fixed, (100.0, 150.0)), Some(false));
    assert_eq!(paper_supported(fixed, (148.0, 210.0)), Some(true));
    assert_eq!(paper_supported("", (100.0, 150.0)), None);

    assert!(paper_matches((100.0, 150.0), (2362, 3543), (600, 600)));
    assert!(!paper_matches((100.0, 150.0), (4961, 7016), (600, 600)), "gonilnik je ostal pri A4");
}

#[test]
fn a_non_a4_sheet_keeps_its_page_size() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    let custom = SheetDef {
        id: String::new(),
        name: "Rola".into(),
        page_w: 100.0,
        page_h: 150.0,
        cols: 1,
        rows: 2,
        nominal: Calibration { left: 20.0, top: 10.0, pitch_x: 70.0, pitch_y: 70.0, ..Calibration::default() },
        label: LabelShape::Round { diameter: 60.0 },
        ..l7104()
    };
    let mut custom = custom;
    custom.calibrated = None;
    state.save_custom_sheet(custom).unwrap();
    assert_eq!(state.paper(), (100.0, 150.0));
    assert!(state.paper_note().unwrap().contains("100 x 150 mm"));
    state.fill_all(content());
    let pages = state.print_pages();
    let (w, h) = output::pdf_page_size_mm(&output::pdf_pages(&pages).unwrap()).unwrap();
    assert!((w - 100.0).abs() < 0.01 && (h - 150.0).abs() < 0.01, "{w} {h}");
}

// ---------- obrezne oznake in zrcaljenje ----------

#[test]
fn crop_marks_cut_lines_and_mirror_on_plain_paper() {
    let tmp = Temp::new();
    let shape = Shape::Rect { width: 63.5, height: 38.1, corner_r: 0.0, bleed: 2.0 };
    let id = tmp.store().save_template("Pravokotna", &blank(shape, "Pravokotna")).unwrap();
    let mut state = tmp.state();
    state.set_sheet("auto");
    state.fill_all(SlotContent { design_id: id, ..content() });
    state.set_sheet("auto");
    let cuts = |svg: &str| svg.matches(r##"stroke="#777777""##).count();
    let n = state.filled_count();
    assert_eq!(cuts(&state.print_svg()), n);
    assert!(!state.print_svg().contains("class=\"obrez\""));
    state.cfg.style.crop_marks = true;
    state.cfg.style.cut_lines = false;
    let svg = state.print_svg();
    assert_eq!((cuts(&svg), svg.matches("class=\"obrez\"").count()), (0, n));
    assert!(output::rasterize(&svg, 4.0, true).is_ok());

    // oznake ne segajo v sosednje nalepke
    let s = state.sheet();
    let (w, h) = s.label.size();
    let boxes = s.slot_origins(&s.nominal);
    for d in svg.lines().filter(|l| l.contains("class=\"obrez\"")).map(|l| l.split(" d=\"").nth(1).unwrap().split('"').next().unwrap()) {
        for seg in d.split('M').filter(|s| !s.is_empty()) {
            let mut it = seg.split([',', ' ']).filter(|s| !s.is_empty());
            let x: f64 = it.next().unwrap().parse().unwrap();
            let y: f64 = it.next().unwrap().parse().unwrap();
            let step = it.next().unwrap();
            let len: f64 = step[1..].parse().unwrap();
            let end = if step.starts_with('h') { (x + len, y) } else { (x, y + len) };
            for (px, py) in [(x, y), end] {
                assert!(!boxes.iter().any(|(l, t)| px > l + 0.01 && px < l + w - 0.01 && py > t + 0.01 && py < t + h - 0.01));
            }
        }
    }

    state.cfg.style.mirror = true;
    assert!(state.print_svg().contains("matrix(-1 0 0 1 210 0)"));
    assert!(!state.page_svg(&state.calibration(), true).contains("matrix(-1"), "predogled za klikanje ni zrcaljen");
    // izrezane pole črt nimajo
    state.cfg.style = sheet::PageStyle { cut_lines: true, crop_marks: true, mirror: false, bleed: None };
    state.clear_all();
    state.set_sheet("L7104REV");
    state.fill_all(content());
    let svg = state.print_svg();
    assert!(!svg.contains("class=\"obrez\"") && cuts(&svg) == 0);
}

// ---------- paket dizajna in varnostna kopija ----------

/// Majhna veljavna slika PNG.
fn png() -> Vec<u8> {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="4mm" height="4mm" viewBox="0 0 4 4"><rect width="4" height="4" fill="#f00"/></svg>"##;
    output::png(svg, 100.0, true).unwrap()
}

fn with_image(store: &Store, file: &str) -> Template {
    let mut t = builtin("klasicna-okrogla-60").unwrap();
    t.name = "S sliko".into();
    let toml = format!("{}\n[[element]]\ntype = \"image\"\nfile = \"{file}\"\nw = 10.0\nh = 10.0\n", t.to_toml());
    let t = Template::from_toml(&toml).unwrap();
    store.save_template("S sliko", &t).unwrap();
    t
}

fn images(t: &Template) -> Vec<String> {
    t.elements
        .iter()
        .filter_map(|l| match &l.el {
            Element::Image { file, .. } => Some(file.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn design_package_round_trip() {
    let (from, to) = (Temp::new(), Temp::new());
    std::fs::create_dir_all(from.store().assets_dir()).unwrap();
    std::fs::write(from.store().assets_dir().join("slika.png"), png()).unwrap();
    let t = with_image(&from.store(), "slika.png");
    let text = package::export_design(&from.store(), &t).unwrap();
    let id = package::import_design(&to.store(), text.as_bytes()).unwrap();
    let got = to.store().find_template(&id).unwrap();
    assert_eq!(got.template.name, "S sliko");
    assert_eq!(got.template.elements.len(), t.elements.len());
    assert_eq!(images(&got.template), ["slika.png"]);
    assert_eq!(std::fs::read(to.store().assets_dir().join("slika.png")).unwrap(), png());
}

#[test]
fn hostile_packages_are_refused_or_defused() {
    let tmp = Temp::new();
    let store = tmp.store();
    assert!(package::import_design(&store, b"[[[").is_err());
    assert!(package::import_design(&store, &[0xff, 0xfe]).is_err());
    assert!(package::import_design(&store, b"format = \"drugo\"\nversion = 1\n").is_err());
    assert!(package::import_design(&store, &vec![b'a'; package::MAX_PACKAGE_BYTES as usize + 1]).is_err());

    let source = Temp::new();
    std::fs::create_dir_all(source.store().assets_dir()).unwrap();
    std::fs::write(source.store().assets_dir().join("slika.png"), png()).unwrap();
    let good = package::export_design(&source.store(), &with_image(&source.store(), "slika.png")).unwrap();
    // pot iz datoteke se ne uporabi
    let evil = good.replace("name = \"slika.png\"", "name = \"../../zlo.png\"").replace("slika.png", "../../zlo.png");
    let id = package::import_design(&store, evil.as_bytes()).unwrap();
    assert_eq!(images(&store.find_template(&id).unwrap().template), ["zlo.png"]);
    assert!(store.assets_dir().join("zlo.png").exists());
    assert!(!tmp.0.join("zlo.png").exists() && !tmp.0.parent().unwrap().join("zlo.png").exists());
    // slika, ki je v paketu ni (npr. absolutna pot), odpade
    let outside = good.replace("file = \"slika.png\"", "file = \"/etc/hostname.png\"");
    assert_ne!(outside, good);
    let id = package::import_design(&store, outside.as_bytes()).unwrap();
    assert!(images(&store.find_template(&id).unwrap().template).is_empty());
    // vsebina, ki ni slika
    let fake = good.split("data = \"").next().unwrap().to_string() + "data = \"bmkgc2xpa2E=\"\n";
    let empty = Temp::new();
    assert!(package::import_design(&empty.store(), fake.as_bytes()).is_err());
    assert!(!empty.store().assets_dir().join("slika.png").exists());
}

#[test]
fn backup_round_trip() {
    let (from, to) = (Temp::new(), Temp::new());
    let store = from.store();
    std::fs::create_dir_all(store.assets_dir()).unwrap();
    std::fs::write(store.assets_dir().join("slika.png"), png()).unwrap();
    with_image(&store, "slika.png");
    let mut state = from.state();
    state.save_record("Gozdni").unwrap();
    state.place(&[(content(), 15)]);
    log::append(&from.0, state.log_entry("tisk", "Testni", 1)).unwrap();
    let mut sheet = l7104();
    sheet.id = "po-meri-1".into();
    store.save_sheet(&sheet).unwrap();
    let text = package::export_backup(&store, &state.cfg).unwrap();

    to.store().save(&Config::default()).unwrap();
    let cfg = package::import_backup(&to.store(), text.as_bytes()).unwrap();
    assert_eq!(cfg.records, state.cfg.records);
    assert_eq!(cfg.job, state.cfg.job);
    assert_eq!(to.store().load(), cfg);
    assert!(to.0.join("nastavitve.toml.pred-obnovo").exists());
    assert_eq!(images(&to.store().find_template("s-sliko").unwrap().template), ["slika.png"]);
    assert!(to.store().sheets().iter().any(|s| s.id == "po-meri-1"));
    assert_eq!(log::load(&to.0).len(), 1);
}

#[test]
fn hostile_backup_changes_nothing() {
    let tmp = Temp::new();
    let store = tmp.store();
    let mut cfg = Config::default();
    cfg.printer = "Moj".into();
    store.save(&cfg).unwrap();
    let source = Temp::new();
    with_image(&source.store(), "ni.png");
    let good = package::export_backup(&source.store(), &Config::default()).unwrap();
    let evil = good.replace("id = \"s-sliko\"", "id = \"../zlo\"");
    assert_ne!(evil, good);
    assert!(package::import_backup(&store, evil.as_bytes()).is_err());
    assert!(package::import_backup(&store, b"format = \"medene-nalepka\"\nversion = 1\n").is_err());
    assert_eq!(store.load(), cfg);
    assert!(store.templates().iter().all(|t| t.builtin));
}

// ---------- začetni zaslon ----------

#[test]
fn gallery_sorts_and_filters() {
    let tmp = Temp::new();
    let store = tmp.store();
    let rect = Shape::Rect { width: 63.5, height: 38.1, corner_r: 2.0, bleed: 2.0 };
    for name in ["Žaba", "Ana", "Zmaj"] {
        store.save_template(name, &blank(rect.clone(), name)).unwrap();
    }
    let all = store.templates();
    let names = |f, q: &str, recent: &[&str], by_recent| -> Vec<String> {
        let recent: Vec<String> = recent.iter().map(|s| s.to_string()).collect();
        gallery_order(&all, &recent, q, f, by_recent).iter().map(|d| d.name.clone()).collect()
    };
    // vgrajene predtiskane nalepke so pravokotne
    let czs = ["ČZS cvetni prah", "ČZS likerji (liker, medica, žganje)", "ČZS mala (250 g)", "ČZS srednja (450 g)", "ČZS velika (900 g)"];
    // vgrajeni pravokotni dizajni po imenu; "Klasična pravokotna" je edini starejši
    let before_czs = ["Akacijeva 99 x 93 mm", "Ana", "Babičin karo 70 x 37 mm", "Božična zvezda 80 mm", "Čebelnjak 95 x 95 mm", "Čmrlj črno-bel 99 x 57 mm", "Črna z zlatom 80 mm", "Črni salon 64 x 72 mm", "Črno-bela vrstica 99 x 34 mm", "Črno-rumeni plakat 99 x 139 mm", "Črtna za laserski tisk 99 x 57 mm"];
    let after_czs = [
        "Deteljica 65 x 65 mm", "Diagonala 80 mm", "Dobrodošla 80 mm", "Drobna črta 64 x 38 mm", "Gozdni greben 99 x 38 mm", "Gozdni pas okoli kozarca 192 x 62 mm", "Herbarij 99 x 68 mm", "Hvala 99 x 57 mm", "Jantarni rob 99 x 57 mm", "Klasična pravokotna", "Kmečka hiša 99 x 68 mm", "Kostanjeva 95 mm", "Kraft papir 99 x 68 mm", "Lekarna pri čebeli 64 x 72 mm", "Lekarniška pokončna 64 x 72 mm", "Lesorez s košem 99 x 93 mm", "Lipova 63,5 x 72 mm", "Ljudska z obrobo 95 mm", "Ljudski ptici 60 x 60 mm", "Miklavževa 99 x 93 mm", "Modri rob 64 x 34 mm", "Modri stolpec 192 x 62 mm", "Nočni salon 105 x 42 mm", "Nordijska kvadratna 80 mm", "Okence 51 x 51 mm", "Ovoj s satjem 200 x 60 mm", "Pastelni bloki 80 mm", "Plakat 99 x 139 mm", "Planinski med 105 x 37 mm", "Poletno sonce 70 x 42 mm", "Poročni lok 63,5 x 72 mm", "Poslovno darilo 192 x 62 mm", "Praznična zimska 80 mm", "Praznični trak čez pokrov 145 x 17 mm", "Prijazna čebelica 80 mm", "Razglednica 105 x 74 mm", "Retro sonce 80 mm", "Satje 65 mm", "Secesija 64 x 72 mm", "Sivkin vrt 64 x 72 mm", "Sivkina vejica 99 x 38 mm", "Sladka kot ti 80 mm", "Sodobna bela 80 x 80 mm", "Strojepis na kraftu 99 x 57 mm", "Šolski zvezek 99 x 68 mm", "Štampiljka na kraftu 64 x 72 mm", "Tanka črta 99 x 42 mm", "Trak čez pokrov 145 x 17 mm", "Travniška 99 x 68 mm", "Tržnica 99 x 93 mm", "Velike črke 99 x 68 mm", "Velikonočne mačice 99 x 68 mm", "Vrvica na kraftu 64 x 47 mm", "Vse najboljše 95 mm", "Zeleni trak čez pokrov 145 x 17 mm", "Zeliščarski list 99 x 68 mm", "Zimska vas 99 x 68 mm", "Zlat kot 64 x 38 mm", "Zlati osmerokotnik 80 mm",
    ];
    // za vsakim dizajnom s prevodom stoji isti dizajn brez njega; ti prevoda nimajo
    let single = ["Ana", "Dobrodošla 80 mm", "Praznični trak čez pokrov 145 x 17 mm", "Zeleni trak čez pokrov 145 x 17 mm", "Stara etiketa 95 x 53 mm"];
    // od okroglih naprej so dizajni vsak sam zase, s prevodom ali brez njega
    let newest_names: Vec<String> = BUILTIN.iter().skip_while(|b| b.0 != "koncnica-rumena-80").map(|b| builtin(b.0).unwrap().name).collect();
    let alone = |n: &str| single.contains(&n) || newest_names.iter().any(|m| m == n);
    let pairs = |list: &[&str]| -> Vec<String> {
        let other = |n: &str| if n.starts_with("Dvojezična") { n.replace("Dvo", "Eno") } else { format!("{n}, brez prevoda") };
        list.iter().flat_map(|n| if alone(n) { vec![n.to_string()] } else { vec![n.to_string(), other(n)] }).collect()
    };
    let plain = |list: &[&str]| -> Vec<String> { list.iter().map(|n| n.to_string()).collect() };
    let (before_czs, after_czs, own) = (pairs(&before_czs), pairs(&after_czs), plain(&["Zmaj", "Žaba"]));
    let czs = plain(&czs);
    assert_eq!(names(ShapeFilter::Rect, "", &[], false), [&before_czs[..], &czs[..], &after_czs[..], &own[..]].concat());
    assert_eq!(names(ShapeFilter::Rect, "", &["zmaj", "zaba"], true), [&own[..], &before_czs[..], &czs[..], &after_czs[..]].concat());
    assert_eq!(names(ShapeFilter::All, "predtiskane", &[], false), czs);
    assert_eq!(names(ShapeFilter::Rect, "zab", &[], false), ["Žaba"]);
    let ovals = ["Ajdovo polje 92 x 76 mm", "Butična slonokoščena 92 x 76 mm", "Cvetlična ovalna 92 x 76 mm", "Črna z zlatom ovalna 95 x 53 mm", "Dvojezična ovalna 95 x 53 mm", "Klasična ovalna", "Makov ples ovalna 90 x 135 mm", "Matica v sepiji 90 x 62 mm", "Modri porcelan 95 x 53 mm", "Praznična pentlja 90 x 135 mm", "Retro napis 95 x 53 mm", "Smrekova ovalna 90 x 62 mm", "Sončnično polje 90 x 135 mm", "Stara etiketa 95 x 53 mm", "Svečana ovalna 90 x 135 mm", "Široka medena ovalna 95 x 34 mm", "Terakota 92 x 76 mm", "Za mamo 92 x 76 mm"];
    assert_eq!(names(ShapeFilter::Ellipse, "", &[], false), pairs(&ovals));
    assert!(names(ShapeFilter::Ellipse, "zab", &[], false).is_empty());
    assert_eq!(names(ShapeFilter::All, "", &[], false).len(), all.len());
    // »Praznične«: vsi prazniki, v vseh oblikah, brez lastnih dizajnov
    let festive = gallery_order(&all, &[], "", ShapeFilter::Festive, false);
    let original = |d: &TemplateEntry| d.id.strip_suffix("-sl").unwrap_or(&d.id).to_string();
    assert_eq!(festive.iter().filter(|d| !d.id.ends_with("-sl")).count(), FESTIVE.len());
    assert_eq!(festive.iter().filter(|d| d.id.ends_with("-sl")).count(), 17);
    assert!(festive.iter().all(|d| d.builtin && FESTIVE.contains(&original(d).as_str())));
    for shape in [ShapeFilter::Round, ShapeFilter::Rect, ShapeFilter::Ellipse] {
        assert!(festive.iter().any(|d| shape.matches(&d.template.shape)), "{shape:?}");
    }
    assert_eq!(names(ShapeFilter::Festive, "bozic", &[], false), pairs(&["Božična zvezda 80 mm", "Božični venec 76 mm"]));
    assert!(names(ShapeFilter::Festive, "zab", &[], false).is_empty());
    assert!(ShapeFilter::ALL.contains(&ShapeFilter::Festive));
    // »Nove«: najnovejši vgrajeni dizajni vseh oblik, brez lastnih
    let newest = gallery_order(&all, &[], "", ShapeFilter::Newest, false);
    assert_eq!((newest.len(), NEWEST.len()), (39, 39));
    assert!(newest.iter().all(|d| d.builtin && NEWEST.contains(&d.id.as_str())));
    for shape in [ShapeFilter::Round, ShapeFilter::Rect, ShapeFilter::Ellipse, ShapeFilter::Jar] {
        assert!(newest.iter().any(|d| shape.matches(&d.template.shape)), "{shape:?}");
    }
    // »Okrogle«: vse nove okrogle so med njimi, drugih oblik ni
    let round = gallery_order(&all, &[], "", ShapeFilter::Round, false);
    assert!(round.iter().all(|d| matches!(d.template.shape, Shape::Round { .. })));
    assert!(newest.iter().filter(|d| ShapeFilter::Round.matches(&d.template.shape)).all(|d| round.iter().any(|r| r.id == d.id)));
    assert!(ShapeFilter::ALL.contains(&ShapeFilter::Newest));
    // »Z angleščino«: dizajni, ki imajo svojo različico brez prevoda, in šestnajst novejših, ki so le z njim; oblika ne odloča
    let english = gallery_order(&all, &[], "", ShapeFilter::English, false);
    assert_eq!(english.len(), 83);
    let alone: Vec<_> = english.iter().filter(|d| !all.iter().any(|o| o.id == format!("{}-sl", d.id))).collect();
    assert_eq!(alone.len(), 16);
    assert!(alone.iter().all(|d| !NEWEST.contains(&d.id.as_str())));
    assert!(names(ShapeFilter::English, "zab", &[], false).is_empty());
    assert!(ShapeFilter::ALL.contains(&ShapeFilter::English));
}

/// Logotip podjetja je slika SVG v dizajnu; po prenosu v drugo mapo je nalepka videti enako.
#[test]
fn design_with_svg_logo_looks_the_same_after_import() {
    let (from, to) = (Temp::new(), Temp::new());
    let store = from.store();
    std::fs::create_dir_all(store.assets_dir()).unwrap();
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20mm" height="10mm" viewBox="5 5 20 10"><rect x="6" y="6" width="18" height="8" rx="2" fill="#204060" stroke="#FFFFFF" stroke-width="0.5"/></svg>"##;
    std::fs::write(store.assets_dir().join("logo.svg"), svg).unwrap();
    let mut t = builtin(MAIN).unwrap();
    t.elements.push(Element::Image { file: "logo.svg".into(), x: 0.0, y: -14.0, w: 20.0, h: 10.0, rotation: 0.0 }.into());
    let picture = |store: &Store, t: &Template| {
        let o = medene_nalepke::render::Options { assets_dir: Some(store.assets_dir()), ..Default::default() };
        let r = medene_nalepke::render::render(t, &Fields::reference().values(), &o);
        assert!(r.problems.is_empty(), "{:?}", r.problems);
        output::rasterize(&r.svg(false), 6.0, true).unwrap()
    };
    let text = package::export_design(&store, &t).unwrap();
    let id = package::import_design(&to.store(), text.as_bytes()).unwrap();
    let again = to.store().find_template(&id).unwrap().template;
    assert!(picture(&store, &t) == picture(&to.store(), &again));
}

/// Iskanje najde dizajn tudi po tem, kaj je na njem; zadetki v imenu so prvi.
#[test]
fn gallery_search_looks_at_the_description_and_shape() {
    let tmp = Temp::new();
    let all = tmp.store().templates();
    let find = |q: &str| -> Vec<&str> { gallery_order(&all, &[], q, ShapeFilter::All, false).iter().map(|d| d.id.as_str()).collect() };
    // v imenu ni besede »čebela«, v opisu je »s čebelo«
    for q in ["čebela", "cebela", "ČEBELE"] {
        assert!(find(q).contains(&"drobna-crta-64x38") && find(q).contains(&"diagonala-80"), "{q}: {:?}", find(q));
    }
    assert!(find("ovalna široka").contains(&"siroka-medena-95x34"));
    let kraft = find("kraft");
    let named = kraft.iter().position(|id| *id == "zig-kraft-storz-66").unwrap();
    let described = kraft.iter().position(|id| !id.contains("kraft"));
    assert!(described.is_none_or(|i| i > named), "{kraft:?}");
    // vse besede morajo ustrezati, iščejo pa se začetki besed
    assert!(find("čebela neobstoječa").is_empty() && find("raft 99").iter().all(|id| id.contains("kraft-99")));
}
