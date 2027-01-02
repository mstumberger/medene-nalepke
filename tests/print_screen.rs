//! Sestavljanje pole po mestih (zaslon "Natisni") brez okna.
use medene_nalepke::app::AppState;
use medene_nalepke::config::Store;
use medene_nalepke::model::{Date, Fields};
use medene_nalepke::output;
use medene_nalepke::sheet::{Calibration, LabelShape, SheetDef, SlotContent};
use medene_nalepke::template::{blank, builtin, Element, Shape};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

const MAIN: &str = "klasicna-okrogla-60";
/// uporabnikov dizajn, ki ga naredi `Temp::state`
const OTHER: &str = "temna-okrogla";
const PX_PER_MM: f64 = 4.0;

/// Začasna mapa, ki se izbriše tudi, če test pade.
struct Temp(PathBuf);

impl Temp {
    fn new() -> Temp {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "medene-print-screen-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }
    fn store(&self) -> Store {
        Store::new(&self.0)
    }
    /// Stanje s popolnimi podatki.
    fn state(&self) -> AppState {
        let store = self.store();
        if store.find_template(OTHER).is_none() {
            let mut t = builtin(MAIN).unwrap();
            t.elements[0] = Element::Background { color: "#2A1A0C".into(), stops: Vec::new() }.into();
            assert_eq!(store.save_template("Temna okrogla", &t).unwrap(), OTHER);
        }
        let mut state = AppState::new(store);
        state.set_current_fields(Fields::reference());
        state
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn record_a() -> Fields {
    Fields::reference()
}

fn record_b() -> Fields {
    Fields { kind: "Lipov med".into(), subtitle: "LINDEN HONEY".into(), quantity: "450 g".into(), ..Fields::reference() }
}

fn content(design: &str, fields: Fields) -> SlotContent {
    SlotContent { design_id: design.into(), fields, ..Default::default() }
}

fn kinds(state: &AppState) -> Vec<Option<String>> {
    state.cfg.job.slots.iter().map(|s| s.as_ref().map(|c| c.fields.kind.clone())).collect()
}

/// Barve točk v kvadratu s stranico 2 * `half` mm okrog središča mesta.
fn patch(svg: &str, centre: (f64, f64), half: f64) -> Vec<[u8; 4]> {
    let pm = output::rasterize(svg, PX_PER_MM, true).unwrap();
    let px = |mm: f64| (mm * PX_PER_MM).round() as u32;
    let mut out = Vec::new();
    for y in px(centre.1 - half)..px(centre.1 + half) {
        for x in px(centre.0 - half)..px(centre.0 + half) {
            let p = pm.pixel(x, y).unwrap();
            out.push([p.red(), p.green(), p.blue(), p.alpha()]);
        }
    }
    out
}

fn custom_sheet(name: &str) -> SheetDef {
    SheetDef {
        id: String::new(),
        vendor: String::new(),
        code: String::new(),
        name: name.into(),
        page_w: 210.0,
        page_h: 297.0,
        cols: 2,
        rows: 4,
        label: LabelShape::Rect { width: 90.0, height: 50.0, corner_r: 2.0 },
        die_cut: true,
        preprinted: false,
        nominal: Calibration { left: 10.0, top: 20.0, pitch_x: 95.0, pitch_y: 55.0, ..Calibration::default() },
        calibrated: None,
    }
}

#[test]
fn fill_set_clear_and_copy() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    assert_eq!((state.capacity(), state.filled_count()), (12, 0));
    state.set(3, content(MAIN, record_b()));
    state.fill_empty(content(MAIN, record_a()));
    assert_eq!(state.filled_count(), 12);
    assert_eq!(state.slot(3).unwrap().fields.kind, "Lipov med");
    assert_eq!(state.slot(4).unwrap().fields.kind, "Gozdni med");
    state.fill_all(content(MAIN, record_a()));
    assert!(kinds(&state).iter().all(|k| k.as_deref() == Some("Gozdni med")));
    state.clear(&[0, 1, 2]);
    assert_eq!(state.filled_slots(), (3..12).collect::<Vec<_>>());
    state.set(0, content(OTHER, record_b()));
    state.copy(0, &[1, 2, 500]);
    assert_eq!(state.slot(2), state.slot(0));
    // prazno mesto se ne kopira
    state.clear(&[1]);
    state.copy(1, &[5]);
    assert_eq!(state.slot(5).unwrap().design_id, MAIN);
    state.clear_all();
    assert_eq!(state.filled_count(), 0);
    assert_eq!(state.cfg.job.slots.len(), 12);
}

#[test]
fn clicks_select_and_fill_empty_slots() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    state.click(2, false, false);
    assert_eq!(state.selected_slots(), [2]);
    assert_eq!(state.slot(2).unwrap().fields, state.cfg.fields);
    // Ctrl in Shift samo izbirata
    state.click(5, true, false);
    assert_eq!(state.selected_slots(), [2, 5]);
    assert_eq!(state.filled_count(), 1);
    state.click(5, true, false);
    assert_eq!(state.selected_slots(), [2]);
    state.click(4, false, false);
    state.click(7, false, true);
    assert_eq!(state.selected_slots(), [4, 5, 6, 7]);
    // obseg nazaj od istega začetka
    state.click(1, false, true);
    assert_eq!(state.selected_slots(), [1, 2, 3, 4]);
    state.click(9, true, true);
    assert_eq!(state.selected_slots(), [1, 2, 3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(state.copy_source(), Some(4));
    state.copy_to_selected();
    assert_eq!(state.filled_slots(), [1, 2, 3, 4, 5, 6, 7, 8, 9]);
    state.select_all();
    assert_eq!(state.selected.len(), 12);
    state.clear_selected();
    assert_eq!(state.filled_count(), 0);
}

#[test]
fn design_and_record_apply_to_slots() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    state.set_current_fields(record_b());
    state.save_record("Lipov 450").unwrap();
    state.set_current_fields(record_a());
    state.set(0, content(MAIN, Fields { lot: "L/9/2026".into(), ..record_a() }));
    state.apply_design_to(&[0, 1], OTHER);
    assert_eq!(state.slot(0).unwrap().design_id, OTHER);
    assert!(state.slot(1).is_none(), "prazno mesto ostane prazno");
    assert!(state.apply_record_to(&[0, 1], "Lipov 450"));
    let first = state.slot(0).unwrap();
    // z vsebino pride lot, ki je shranjen v njej
    assert_eq!((first.fields.kind.as_str(), first.fields.lot.as_str()), ("Lipov med", record_b().lot.as_str()));
    assert_eq!(first.design_id, OTHER);
    assert_eq!(state.slot(1).unwrap().design_id, MAIN);
    assert!(!state.apply_record_to(&[0], "ni je"));

    assert!(state.rename_record("Lipov 450", "Lipov").is_ok());
    state.save_record("Gozdni").unwrap();
    assert!(state.rename_record("Gozdni", "Lipov").is_err());
    state.delete_record("Lipov");
    assert_eq!(state.cfg.records.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Gozdni"]);
    assert!(state.save_record("  ").is_err());
}

#[test]
fn packer_of_the_shared_record_reaches_filled_slots() {
    let tmp = Temp::new();
    let mut state = AppState::new(tmp.store());
    state.fill_all(state.current_content());
    let own = Fields { packer_name: "Drug Čebelar".into(), ..Fields::reference() };
    state.set(0, content(MAIN, own));
    state.set_current_fields(Fields::reference());
    assert_eq!(state.slot(1).unwrap().fields.packer_name, "Janez Novak");
    assert_eq!(state.slot(0).unwrap().fields.packer_name, "Drug Čebelar");
    assert_eq!(state.blockers(), Vec::<String>::new());
}

#[test]
fn changing_the_sheet_keeps_slots_and_marks_incompatible_ones() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    state.set(0, content(MAIN, record_a()));
    state.set(11, content(OTHER, record_b()));
    // manjša okrogla pola istega premera ne obstaja, zato po meri
    let mut small = custom_sheet("Štiri okrogle");
    small.label = LabelShape::Round { diameter: 60.0 };
    small.rows = 2;
    small.nominal = Calibration { left: 10.0, top: 10.0, pitch_x: 70.0, pitch_y: 70.0, ..Calibration::default() };
    let id = state.save_custom_sheet(small).unwrap();
    assert_eq!(state.capacity(), 4);
    // mesto 12 se preseli na prvo prazno
    assert_eq!(state.filled_slots(), [0, 1]);
    assert_eq!(state.slot(1).unwrap().design_id, OTHER);
    assert_eq!(state.blockers(), Vec::<String>::new());

    // pola, za katero ni nobenega vgrajenega dizajna
    assert_eq!(state.set_sheet("L7651"), 0);
    assert_eq!(state.filled_slots(), [0, 1], "vsebina ostane");
    let problems = state.slot_problems(0);
    assert!(problems.iter().any(|p| p.contains("ne gre na to polo")), "{problems:?}");
    assert!(state.design_list().iter().all(|(_, reason)| reason.is_some()));
    assert_eq!(state.print_svg().matches("<use ").count(), 0);

    state.set_sheet(&id);
    state.fill_all(content(MAIN, record_a()));
    let mut one = custom_sheet("Ena");
    one.label = LabelShape::Round { diameter: 60.0 };
    (one.cols, one.rows) = (1, 1);
    state.save_custom_sheet(one).unwrap();
    assert_eq!(state.filled_count(), 1);
    assert_eq!(state.set_sheet("ni-je"), 0);
    assert_eq!(state.capacity(), 1);
}

#[test]
fn mixed_page_draws_each_label_in_its_own_slot() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    let a = content(MAIN, record_a());
    let b = content(OTHER, record_b());
    state.set(0, a.clone());
    state.set(1, b.clone());
    let cal = state.calibration();
    let centres = state.sheet().centres(&cal);
    let mixed = state.print_svg();
    assert_eq!(mixed.matches("<use ").count(), 2);

    // središče in še štiri točke v vsakem mestu
    let points = |i: usize| {
        let (x, y) = centres[i];
        [(0.0, 0.0), (-15.0, 0.0), (15.0, 0.0), (0.0, -18.0), (0.0, 18.0)].map(|(dx, dy)| (x + dx, y + dy))
    };
    let shot = |svg: &str, i: usize| -> Vec<Vec<[u8; 4]>> { points(i).iter().map(|p| patch(svg, *p, 3.0)).collect() };
    assert_ne!(shot(&mixed, 0), shot(&mixed, 1));
    assert!(shot(&mixed, 2).iter().flatten().all(|p| *p == [255, 255, 255, 255]), "prazno mesto je belo");

    for (slot, label) in [(0, a), (1, b)] {
        state.clear_all();
        state.set(slot, label);
        let alone = state.print_svg();
        assert_eq!(patch(&mixed, centres[slot], 29.0), patch(&alone, centres[slot], 29.0), "mesto {slot}");
    }
}

#[test]
fn editing_one_slot_renders_one_label() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    state.set(0, content(MAIN, record_a()));
    state.set(1, content(OTHER, record_b()));
    state.set(2, content(MAIN, record_a()));
    state.print_svg();
    assert_eq!(state.render_count(), 2, "enaki mesti si delita izris");
    state.print_svg();
    state.blockers();
    assert_eq!(state.render_count(), 2);
    state.edit_slots(&[1], |c| c.fields.quantity = "900 g".into());
    let svg = state.print_svg();
    assert_eq!(state.render_count(), 3);
    assert_eq!(svg.matches("<use ").count(), 3);
    assert_eq!(svg.matches("<g id=\"pola-nalepka-").count(), 2);
}

#[test]
fn blockers_cover_empty_job_missing_data_and_wrong_design() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    assert_eq!(state.blockers(), ["Nobeno mesto ni zapolnjeno."]);
    state.set(0, content(MAIN, record_a()));
    assert_eq!(state.blockers(), Vec::<String>::new());

    state.set(1, content(MAIN, Fields { packer_address: String::new(), ..record_a() }));
    assert_eq!(state.blockers(), ["Mesto 2: Manjka naslov čebelarja. Vpiši ga pod »Čebelarji«."]);

    state.set(1, content("klasicna-amfora", record_a()));
    let blockers = state.blockers();
    assert!(blockers.len() == 1 && blockers[0].starts_with("Mesto 2: Dizajn (Amfora"), "{blockers:?}");

    state.set(1, content("izbrisan", record_a()));
    assert_eq!(state.blockers(), ["Mesto 2: Dizajna ni več. Izberi drugega."]);

    state.set(1, content(MAIN, Fields { best_before: Date { day: 31, month: 2, year: 2028 }, ..record_a() }));
    state.set(2, content(MAIN, Fields { best_before: Date { day: 31, month: 2, year: 2028 }, ..record_a() }));
    assert_eq!(state.blockers(), ["Mesti 2 in 3: Rok uporabe manjka ali ne obstaja. Izberi pravi dan, mesec in leto."]);

    state.set(1, content(MAIN, record_a()));
    state.clear(&[2]);
    assert_eq!(state.blockers(), Vec::<String>::new());
    // testna stran ni nikoli zaprta
    state.clear_all();
    assert!(state.test_page_svg().contains("</svg>"));
}

#[test]
fn lot_numbering_starts_at_the_current_lot_and_leaves_it() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    let year = 2026;
    state.cfg.fields.lot = format!("L/4/{year}");
    state.fill_all(content(MAIN, Fields { lot: "stari".into(), ..record_a() }));
    for (i, slot) in [1, 2, 4, 6, 8].into_iter().enumerate() {
        state.click(slot, i > 0, false);
    }
    state.number_lots();
    let lot = |state: &AppState, i: usize| state.slot(i).unwrap().fields.lot.clone();
    for (k, slot) in [1, 2, 4, 6, 8].into_iter().enumerate() {
        assert_eq!(lot(&state, slot), format!("L/{}/{year}", 4 + k));
    }
    assert_eq!(lot(&state, 0), "stari");
    assert_eq!(state.cfg.fields.lot, format!("L/4/{year}"));

    state.after_output().unwrap();
    assert_eq!(state.cfg.fields.lot, format!("L/4/{year}"), "serija ne spremeni vpisanega lota");
    assert_eq!(lot(&state, 8), format!("L/8/{year}"), "mesta obdržijo svoj lot");
    assert_eq!(tmp.store().load().fields.lot, format!("L/4/{year}"));
    assert_eq!(state.cfg.recent_lots, [format!("L/4/{year}")]);

    state.select_none();
    state.number_lots();
    assert_eq!(lot(&state, 0), format!("L/4/{year}"));
    assert_eq!(lot(&state, 11), format!("L/15/{year}"));
}

#[test]
fn export_offsets_move_every_label_exactly() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    state.cfg.printer = "Testni".into();
    state.fill_all(content(MAIN, record_a()));
    let positions = |svg: &str| -> Vec<(f64, f64)> {
        svg.lines()
            .filter(|l| l.starts_with("<use "))
            .map(|l| {
                let value = |name: &str| l.split(name).nth(1).unwrap().split('"').next().unwrap().parse().unwrap();
                (value(" x=\""), value(" y=\""))
            })
            .collect()
    };
    let close = |a: &[(f64, f64)], b: &[(f64, f64)], dx: f64, dy: f64| {
        assert_eq!(a.len(), b.len());
        for (a, b) in a.iter().zip(b) {
            assert!((b.0 - a.0 - dx).abs() < 0.0015 && (b.1 - a.1 - dy).abs() < 0.0015, "{a:?} {b:?}");
        }
    };
    // oznaka <use> je levi zgornji kot strani nalepke: središče - (60 + 2 * 3) / 2
    let sheet = state.sheet();
    let nominal: Vec<(f64, f64)> = sheet.centres(&sheet.nominal).iter().map(|(x, y)| (x - 33.0, y - 33.0)).collect();
    let calibrated: Vec<(f64, f64)> =
        sheet.centres(&sheet.default_calibration()).iter().map(|(x, y)| (x - 33.0, y - 33.0)).collect();
    state.apply_offsets = false;
    close(&nominal, &positions(&state.export_svg()), 0.0, 0.0);
    close(&calibrated, &positions(&state.print_svg()), 0.0, 0.0);
    state.apply_offsets = true;
    close(&calibrated, &positions(&state.export_svg()), 0.0, 0.0);

    state.add_offset(1.5, 0.0);
    close(&calibrated, &positions(&state.export_svg()), 1.5, 0.0);
    close(&calibrated, &positions(&state.print_svg()), 1.5, 0.0);
    state.add_offset(0.0, -0.5);
    close(&calibrated, &positions(&state.print_svg()), 1.5, -0.5);
    state.add_offset(f64::NAN, f64::INFINITY);
    close(&calibrated, &positions(&state.print_svg()), 1.5, -0.5);

    state.nominal_calibration();
    close(&nominal, &positions(&state.print_svg()), 0.0, 0.0);
    state.reset_calibration();
    close(&calibrated, &positions(&state.print_svg()), 0.0, 0.0);
    // kalibracija drugega tiskalnika je ločena
    state.add_offset(2.0, 2.0);
    state.cfg.printer = "Drugi".into();
    close(&calibrated, &positions(&state.print_svg()), 0.0, 0.0);
}

#[test]
fn custom_sheet_is_saved_listed_used_and_deleted() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    let mut bad = custom_sheet("Prevelika");
    bad.cols = 3;
    assert!(state.save_custom_sheet(bad).unwrap_err().contains("čez rob"));
    let mut bad = custom_sheet("Prekrivanje");
    bad.nominal.pitch_y = 30.0;
    assert!(state.save_custom_sheet(bad).unwrap_err().contains("prekrivajo"));
    assert!(state.save_custom_sheet(custom_sheet("  ")).is_err());
    let mut bad = custom_sheet("NaN");
    bad.nominal.left = f64::NAN;
    assert!(state.save_custom_sheet(bad).is_err());

    let first = state.save_custom_sheet(custom_sheet("Moja 90 x 50")).unwrap();
    let second = state.save_custom_sheet(custom_sheet("Druga")).unwrap();
    assert_ne!(first, second);
    assert!(state.is_user_sheet(&first) && !state.is_user_sheet("L7160"));
    assert_eq!(state.sheet().id, second);
    assert_eq!(state.capacity(), 8);
    assert!(state.sheet_choices("moja 90").1.iter().any(|s| s.id == first));
    assert!(tmp.store().sheets().iter().any(|s| s.id == first && s.name == "Moja 90 x 50"));

    state.set_sheet(&first);
    state.fill_all(content(MAIN, record_a()));
    state.delete_custom_sheet(&first).unwrap();
    assert!(!tmp.store().sheets().iter().any(|s| s.id == first));
    assert_ne!(state.sheet().id, first);
    assert!(state.filled_count() > 0);
    assert!(state.delete_custom_sheet("L7160").is_err());
}

#[test]
fn rectangular_design_gets_a_rectangular_sheet() {
    let tmp = Temp::new();
    let shape = Shape::Rect { width: 63.5, height: 38.1, corner_r: 2.0, bleed: 2.0 };
    let id = tmp.store().save_template("Pravokotna", &blank(shape, "Pravokotna")).unwrap();
    let mut state = tmp.state();
    state.cfg.template_id = id.clone();
    state.sync();
    assert!(state.sheet().fits(&state.template().template.shape), "{}", state.sheet().id);
    let (fitting, all) = state.sheet_choices("l7160");
    assert!(fitting.iter().any(|s| s.id == "L7160") && all.len() >= fitting.len());
    assert!(state.design_list().contains(&(id, None)));
}

#[test]
fn design_without_a_sheet_goes_to_plain_paper() {
    let tmp = Temp::new();
    let shape = Shape::Ellipse { width: 123.0, height: 77.0, bleed: 2.0 };
    let id = tmp.store().save_template("Ovalna", &blank(shape, "Ovalna")).unwrap();
    let mut state = tmp.state();
    state.cfg.template_id = id.clone();
    state.sync();
    assert_eq!(state.sheet().id, "auto");
    state.fill_all(state.current_content());
    assert_eq!(state.filled_count(), state.capacity());
    assert_eq!(state.calibration(), state.sheet().nominal);
    state.add_offset(5.0, 5.0);
    assert_eq!(state.calibration(), state.sheet().nominal);
}

#[test]
fn file_names_follow_the_content() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    state.fill_all(content(MAIN, record_a()));
    assert_eq!(state.file_name("png"), "Gozdni med 900 g - Klasična okrogla.png");
    state.set(1, content(OTHER, record_b()));
    assert_eq!(state.file_name("svg"), format!("Nalepke - {}.svg", Date::today().long()));
    state.clear_all();
    state.set(4, content(OTHER, Fields { kind: "a/b:*?".into(), ..record_b() }));
    let name = state.file_name("pdf");
    assert!(!name.contains(['/', ':', '*', '?']) && name.ends_with(".pdf"), "{name}");
}

#[test]
fn job_survives_save_and_reload() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    state.set(0, content(MAIN, record_a()));
    state.set(7, content(OTHER, record_b()));
    state.cfg.copies = 3;
    state.save().unwrap();
    let again = AppState::new(tmp.store());
    assert_eq!(again.cfg.job, state.cfg.job);
    assert_eq!(again.copies(), 3);
    assert!(!again.has_unsaved());
}

#[test]
fn unknown_stored_sheet_falls_back_without_losing_slots() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    state.set(0, content(MAIN, record_a()));
    state.set(11, content(OTHER, record_b()));
    state.cfg.job.sheet_id = "izbrisana".into();
    state.save().unwrap();
    let again = AppState::new(tmp.store());
    assert_eq!(again.sheet().id, "L7104REV");
    assert_eq!(again.filled_slots(), [0, 11]);
}

#[test]
fn hostile_stored_values_are_clamped() {
    let tmp = Temp::new();
    let slots = vec!["0"; 10_000].join(",");
    let text = format!(
        "copies = 4000000000\nstart_slot = 999999\nbrightness = 9.0\n\n[job]\nsheet_id = \"L7104REV\"\nslots = [{slots}]\n\n\
         [[job.contents]]\ndesign_id = \"{MAIN}\"\nbrightness = 1e300\n"
    );
    std::fs::write(tmp.0.join("nastavitve.toml"), text).unwrap();
    let mut state = AppState::new(tmp.store());
    assert!(state.startup_messages.is_empty(), "{:?}", state.startup_messages);
    assert_eq!(state.cfg.job.slots.len(), 12);
    assert_eq!(state.copies(), 99);
    assert_eq!(state.total_labels(), 12 * 99);
    assert!(state.print_svg().contains("</svg>"));
    let huge = format!("L/{}/2026", u64::MAX);
    state.cfg.fields.lot.clone_from(&huge);
    state.number_lots();
    state.after_output().unwrap();
    assert_eq!(state.cfg.fields.lot, huge);

    std::fs::write(tmp.0.join("nastavitve.toml"), "copies = -1\n").unwrap();
    let state = AppState::new(tmp.store());
    assert_eq!(state.copies(), 1);
}

#[test]
fn incompatible_slots_are_not_rendered_again_on_every_frame() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    let mut many = custom_sheet("Trideset");
    many.label = LabelShape::Rect { width: 30.0, height: 20.0, corner_r: 0.0 };
    (many.cols, many.rows) = (5, 6);
    many.nominal = Calibration { left: 10.0, top: 10.0, pitch_x: 35.0, pitch_y: 25.0, ..Calibration::default() };
    state.save_custom_sheet(many).unwrap();
    // 30 različnih okroglih nalepk na pravokotni poli: nobena ne gre nanjo
    for i in 0..30 {
        state.set(i, content(MAIN, Fields { lot: format!("L/{i}/2026"), ..record_a() }));
    }
    state.slot_blockers();
    state.print_svg();
    let after_first = state.render_count();
    state.slot_blockers();
    state.print_svg();
    state.slot_blockers();
    assert_eq!(state.render_count(), after_first);
}

// ---------- preprosti način ----------

#[test]
fn simple_mode_fills_the_sheet_from_the_first_free_slot() {
    let tmp = Temp::new();
    let mut s = tmp.state();
    s.cfg.job.slots.clear();
    s.fill_simple();
    let capacity = s.capacity();
    assert_eq!(s.filled_count(), capacity, "0 pomeni celo polo");
    assert!(!s.is_mixed() && s.blockers().is_empty());

    s.cfg.start_slot = 3;
    s.fill_simple();
    assert_eq!(s.filled_count(), capacity - 3);
    assert!((0..3).all(|i| s.slot(i).is_none()) && s.slot(3).is_some());

    // več nalepk, kot jih gre na polo: dodatna stran
    s.cfg.count = capacity as _;
    s.fill_simple();
    assert_eq!((s.filled_count(), s.pages()), (capacity, 2));
    assert_eq!(s.cfg.job.slots.len(), 2 * capacity);

    // sprememba podatkov velja za vse nalepke
    s.set_current_fields(record_b());
    s.fill_simple();
    assert!(!s.is_mixed() && s.slot(3).unwrap().fields.kind == "Lipov med");
}

#[test]
fn simple_mode_picks_a_sheet_that_fits_the_design() {
    let tmp = Temp::new();
    let mut s = tmp.state();
    s.cfg.job.slots.clear();
    s.fill_simple();
    for id in ["klasicna-pravokotna", "klasicna-ovalna", "klasicna-amfora", MAIN] {
        s.choose_design(id);
        s.fill_simple();
        assert!(s.sheet().fits(&s.template().template.shape), "{id}: {}", s.sheet().name);
        assert!(s.blockers().is_empty(), "{id}: {:?}", s.blockers());
        let slots = s.cfg.job.slots.clone();
        s.fill_simple();
        assert_eq!(s.cfg.job.slots, slots, "{id}: ponovna zapolnitev nič ne spremeni");
    }
}

#[test]
fn mixed_job_is_recognised_and_replacing_it_can_be_undone() {
    let tmp = Temp::new();
    let mut s = tmp.state();
    s.cfg.job.slots.clear();
    s.fill_simple();
    s.cfg.job.slots[1] = Some(SlotContent { design_id: OTHER.into(), fields: record_b(), ..Default::default() });
    assert!(s.is_mixed());
    let before = s.cfg.job.clone();
    s.commit();
    s.fill_simple();
    assert!(!s.is_mixed());
    s.undo();
    assert_eq!(s.cfg.job, before);
}

#[test]
fn simple_step_keeps_a_mixed_job_until_the_user_decides() {
    let tmp = Temp::new();
    let mut s = tmp.state();
    s.in_advanced();
    s.fill_all(content(OTHER, record_b()));
    s.cfg.job.slots[1] = Some(content(MAIN, record_a()));
    let before = s.cfg.job.clone();
    assert!(s.simple_step() && s.simple_step());
    assert_eq!(s.cfg.job, before);
    s.replace_leftover();
    assert!(!s.simple_step());
    assert!(s.cfg.job.slots.iter().flatten().all(|c| *c == s.current_content()));
    // druga pola: spet samo izbrana nalepka, brez vprašanja
    let other = s.sheets.iter().find(|x| x.id != s.cfg.job.sheet_id && x.accepts(&s.template().template)).unwrap().id.clone();
    s.set_sheet(&other);
    assert!(!s.simple_step());
    assert_eq!((s.cfg.job.sheet_id.as_str(), s.filled_count()), (other.as_str(), s.capacity()));
    // zamenjavo vrne tudi »Razveljavi« v naprednem načinu
    while s.can_undo() && s.cfg.job != before {
        s.undo();
    }
    assert_eq!(s.cfg.job, before);
}

#[test]
fn sheet_left_from_another_design_is_replaced_by_a_fitting_one() {
    let tmp = Temp::new();
    let mut s = tmp.state();
    assert!(!s.simple_step());
    // v naprednem načinu je bila pola pripravljena za drugo obliko
    s.in_advanced();
    s.choose_design("klasicna-pravokotna");
    s.clear_all();
    s.set_sheet("L7160");
    s.fill_all(s.current_content());
    s.choose_design(MAIN);
    assert!(!s.simple_step());
    assert!(s.blockers().is_empty(), "{:?}", s.blockers());
}

#[test]
fn every_printer_asks_for_a_test_page_once() {
    let tmp = Temp::new();
    let mut s = tmp.state();
    s.cfg.printer = "Pisarna".into();
    assert!(s.first_print());
    s.mark_printed("Pisarna");
    assert!(!s.first_print());
    s.store.save(&s.cfg).unwrap();
    s.cfg.printer = "Drugi".into();
    assert!(s.first_print());
    let mut again = AppState::new(tmp.store());
    again.cfg.printer = "Pisarna".into();
    assert!(!again.first_print());
}

/// Nalepka brez obveznih podatkov (darilo, okras) se natisne šele po potrditvi. Potrditev velja za
/// ta dizajn, drugih zapor ne odpravi in se ne shrani.
#[test]
fn label_without_mandatory_data_prints_only_after_confirmation() {
    const GIFT: &str = "za-prijatelje";
    let tmp = Temp::new();
    let gift = r##"
name = "Za prijatelje"
[shape]
kind = "round"
diameter = 60.0
bleed = 3.0
[[element]]
type = "background"
color = "#F9E5BE"
[[element]]
type = "text"
id = "napis"
place = "line"
y = 10.0
runs = [{ text = "Za prijatelje", font = "barlow", weight = 600, size = 6.0, color = "#2F4A1A" }]
"##;
    let gift = medene_nalepke::template::Template::from_toml(gift).unwrap();
    assert_eq!(tmp.store().save_template("Za prijatelje", &gift).unwrap(), GIFT);
    let mut state = tmp.state();
    state.set(0, content(GIFT, record_a()));
    let blockers = state.blockers();
    assert!(blockers.iter().any(|b| b.contains("Na dizajnu ni prostora za podatek: vrsta medu")), "{blockers:?}");
    assert!(blockers.iter().any(|b| b.contains("Na dizajnu ni prostora za podatek: neto količina")), "{blockers:?}");

    let (designs, reasons) = state.unconfirmed();
    assert_eq!(designs.iter().collect::<Vec<_>>(), [GIFT]);
    assert_eq!(reasons.len(), blockers.len(), "{reasons:?}");
    assert!(state.confirmable());
    // opozorila o podatkih, ki jih na darilni nalepki ni, po potrditvi odpadejo
    let mut gift_fields = record_a();
    gift_fields.best_before = Date { day: 1, month: 1, year: 2020 };
    state.set(0, content(GIFT, gift_fields));
    let before = state.advice();
    assert!(!before.is_empty());
    state.allow_unchecked(designs);
    assert_eq!(state.blockers(), Vec::<String>::new());
    assert_eq!(state.advice(), Vec::<String>::new(), "prej: {before:?}");
    assert!(state.unconfirmed().0.is_empty() && !state.confirmable());

    // drug dizajn s pomanjkljivimi podatki ostane zaprt
    state.set(1, content(MAIN, Fields { packer_address: String::new(), ..record_a() }));
    assert_eq!(state.blockers(), ["Mesto 2: Manjka naslov čebelarja. Vpiši ga pod »Čebelarji«."]);
    // izbrisanega dizajna potrditev ne reši
    state.set(1, content("izbrisan", record_a()));
    assert!(!state.confirmable());
    state.allow_unchecked(["izbrisan".to_string()]);
    assert_eq!(state.blockers(), ["Mesto 2: Dizajna ni več. Izberi drugega."]);

    // potrditev se ne shrani: po ponovnem zagonu je treba potrditi znova
    let saved = toml::to_string(&state.cfg).unwrap();
    assert!(!saved.contains("unchecked"), "{saved}");
    let again: medene_nalepke::config::Config = toml::from_str(&saved).unwrap();
    assert!(again.unchecked.is_empty());
}
