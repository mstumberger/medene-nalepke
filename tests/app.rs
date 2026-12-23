//! Logika vmesnika brez okna.
use medene_nalepke::app::{labels_phrase, safe_file_name, AppState};
use medene_nalepke::config::Store;
use medene_nalepke::model::Fields;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

/// Začasna mapa, ki se izbriše tudi, če test pade.
struct Temp(PathBuf);

impl Temp {
    fn new() -> Temp {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "medene-app-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }
    fn state(&self) -> AppState {
        AppState::new(Store::new(&self.0))
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn filled(tmp: &Temp) -> AppState {
    let mut state = tmp.state();
    state.cfg.fields = Fields::reference();
    state
}

#[test]
fn fresh_state_uses_defaults() {
    let tmp = Temp::new();
    let state = tmp.state();
    assert_eq!(state.template().id, "klasicna-okrogla-60");
    assert_eq!(state.sheet().id, "L7104REV");
    assert!(state.startup_messages.is_empty());
    assert!(!state.has_unsaved());
}

#[test]
fn missing_template_and_sheet_fall_back_to_first() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    state.cfg.template_id = "ni-je".into();
    state.cfg.sheet_id = "ni-je".into();
    state.cfg.job.sheet_id = "ni-je".into();
    state.save().unwrap();
    let again = tmp.state();
    assert_eq!(again.cfg.template_id, "klasicna-okrogla-60");
    assert_eq!(again.cfg.sheet_id, "L7104REV");
}

#[test]
fn blockers_name_missing_packer_data() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    state.fill_all(state.current_content());
    let blockers = state.blockers();
    assert!(blockers.iter().any(|b| b.contains(": Manjka ime čebelarja. Vpiši")), "{blockers:?}");
    assert!(blockers.iter().any(|b| b.contains(": Manjka naslov čebelarja. Vpiši")), "{blockers:?}");
    state.set_current_fields(Fields::reference());
    assert_eq!(state.blockers(), Vec::<String>::new());
}

#[test]
fn too_small_text_blocks_printing() {
    let tmp = Temp::new();
    let mut state = filled(&tmp);
    state.cfg.fields.packer_address = "Zelo dolga ulica z neskončnim imenom ".repeat(12);
    state.fill_all(state.current_content());
    let blockers = state.blockers();
    assert!(blockers.iter().any(|b| b.contains("Premajhne črke (naslov čebelarja)")), "{blockers:?}");
}

#[test]
fn honey_kind_fills_subtitle_but_keeps_hand_edit() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    state.set_honey_kind("Lipov med");
    assert_eq!(state.cfg.fields.subtitle, "LINDEN HONEY");
    state.set_subtitle("LIME BLOSSOM HONEY");
    state.set_honey_kind("Lipov med");
    assert_eq!(state.cfg.fields.subtitle, "LIME BLOSSOM HONEY");
    // ročni popravek velja za vrsto, pri kateri je bil narejen
    state.set_honey_kind("Ajdov med");
    assert_eq!(state.cfg.fields.subtitle, "BUCKWHEAT HONEY");
    // neznana vrsta ne obdrži tujega samodejnega podnaslova
    state.set_honey_kind("Kraški med");
    assert_eq!(state.cfg.fields.subtitle, "");
}

#[test]
fn hand_edited_subtitle_survives_restart() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    state.set_subtitle("WOODLAND HONEY");
    state.save().unwrap();
    let mut again = tmp.state();
    again.set_honey_kind("Gozdni med");
    assert_eq!(again.cfg.fields.subtitle, "WOODLAND HONEY");
}

#[test]
fn filled_slots_place_labels_and_outside_slots_are_ignored() {
    let tmp = Temp::new();
    let mut state = filled(&tmp);
    // osmo mesto od 12, pet nalepk
    for slot in 7..12 {
        state.set(slot, state.current_content());
    }
    assert_eq!(state.print_svg().matches("<use ").count(), 5);
    state.set(999, state.current_content());
    state.click(999, false, false);
    state.clear(&[7, 999]);
    assert_eq!(state.print_svg().matches("<use ").count(), 4);
    assert_eq!(state.cfg.job.slots.len(), state.capacity());
    state.fill_all(state.current_content());
    assert_eq!(state.filled_count(), 12);
}

#[test]
fn click_on_sheet_finds_the_slot() {
    let tmp = Temp::new();
    let state = filled(&tmp);
    let centres = state.sheet().centres(&state.calibration());
    for (i, (x, y)) in centres.iter().enumerate() {
        assert_eq!(state.slot_at(*x, *y), Some(i));
    }
    assert_eq!(state.slot_at(0.5, 0.5), None);
}

#[test]
fn pdf_file_name_is_safe() {
    let tmp = Temp::new();
    let mut state = filled(&tmp);
    assert_eq!(state.pdf_file_name(), "Gozdni med 900 g - Klasična okrogla.pdf");
    state.cfg.fields.kind = "../Med: a/b".into();
    let name = state.pdf_file_name();
    assert!(!name.contains('/') && !name.contains(':') && name.ends_with(".pdf"), "{name}");
    assert_eq!(safe_file_name("  .. ", "nalepke"), "nalepke.pdf");
}

#[test]
fn after_print_advances_lot_on_disk() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    let before = state.cfg.lot_number;
    state.after_print().unwrap();
    let on_disk = Store::new(&tmp.0).load();
    assert_eq!(on_disk.lot_number, before + 1);
    assert_eq!(on_disk.fields.lot, on_disk.lot_string());
}

#[test]
fn new_year_updates_automatic_lot_only() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    let next = state.cfg.lot_year + 1;
    state.roll_lot_year(next);
    assert_eq!(state.cfg.fields.lot, format!("L/1/{next}"));
    state.cfg.fields.lot = "A-17".into();
    state.roll_lot_year(next + 1);
    assert_eq!(state.cfg.fields.lot, "A-17");
}

#[test]
fn record_keeps_current_lot_and_packer() {
    let tmp = Temp::new();
    let mut state = filled(&tmp);
    state.set_honey_kind("Lipov med");
    state.cfg.fields.packer_name.clear();
    state.save_record("Lipov").unwrap();
    state.set_honey_kind("Gozdni med");
    state.set_lot_number(7);
    state.cfg.fields.packer_name = "Jože".into();
    let lot = state.cfg.fields.lot.clone();
    assert!(state.apply_record("Lipov"));
    assert_eq!(state.cfg.fields.kind, "Lipov med");
    assert_eq!(state.cfg.fields.lot, lot);
    assert_eq!(state.cfg.lot_number, 7);
    assert_eq!(state.cfg.fields.packer_name, "Jože");
    assert!(!state.apply_record("ni je"));
}

#[test]
fn state_survives_save_and_reload() {
    let tmp = Temp::new();
    let mut state = filled(&tmp);
    state.cfg.template_id = "klasicna-okrogla-60".into();
    state.cfg.brightness = 0.1;
    state.cfg.copies = 2;
    assert!(state.has_unsaved());
    state.save().unwrap();
    assert!(!state.has_unsaved());
    assert_eq!(tmp.state().cfg, state.cfg);
}

#[test]
fn slovenian_plural_of_labels() {
    let words: Vec<String> = [1, 2, 4, 5, 12, 101].into_iter().map(labels_phrase).collect();
    assert_eq!(words, ["1 nalepko", "2 nalepki", "4 nalepke", "5 nalepk", "12 nalepk", "101 nalepko"]);
}
