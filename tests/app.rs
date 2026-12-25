//! Logika vmesnika brez okna.
use medene_nalepke::app::{labels_phrase, safe_file_name, AppState, Session};
use medene_nalepke::batch;
use medene_nalepke::config::{Config, Store};
use medene_nalepke::model::{Fields, Group};
use medene_nalepke::template::builtin;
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
fn after_output_keeps_lot_on_disk() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    state.cfg.fields.lot = "L-2026-LIPA".into();
    state.fill_simple();
    state.after_output().unwrap();
    state.after_output().unwrap();
    let on_disk = Store::new(&tmp.0).load();
    assert_eq!(on_disk.fields.lot, "L-2026-LIPA");
    assert_eq!(on_disk.recent_lots, ["L-2026-LIPA"]);
    assert_eq!(AppState::new(Store::new(&tmp.0)).cfg.fields.lot, "L-2026-LIPA");
}

#[test]
fn lot_of_an_earlier_year_stays() {
    let tmp = Temp::new();
    std::fs::write(tmp.0.join("nastavitve.toml"), "lot_number = 3\nlot_year = 2020\n\n[fields]\nlot = \"L/3/2020\"\n").unwrap();
    let state = AppState::new(Store::new(&tmp.0));
    assert!(state.startup_messages.is_empty(), "{:?}", state.startup_messages);
    assert_eq!(state.cfg.fields.lot, "L/3/2020");
    assert_eq!(Session::new(Store::new(&tmp.0)).cfg.fields.lot, "L/3/2020");
}

#[test]
fn new_label_takes_the_last_lot_and_each_group_keeps_its_own() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    let honey = state.cfg.template_id.clone();
    let other = "czs-likerji";
    assert_eq!(builtin(other).unwrap().group(), Group::Spirits);
    state.cfg.fields.lot = "12/26".into();
    state.choose_design(other);
    assert_eq!(state.cfg.fields.lot, "12/26", "nova nalepka dobi nazadnje uporabljenega");
    state.cfg.fields.lot = "Z-1".into();
    state.choose_design(&honey);
    assert_eq!(state.cfg.fields.lot, "12/26", "z vsebino se vrne njen lot");
    state.choose_design(other);
    assert_eq!(state.cfg.fields.lot, "Z-1");
}

#[test]
fn recent_lots_are_the_last_five_distinct_newest_first() {
    let mut c = Config::default();
    c.fields.lot = "a".into();
    for lot in ["b", "c", " b ", "", "d", "e", "f"] {
        c.start_lot(lot);
    }
    assert_eq!(c.fields.lot, "f");
    assert_eq!(c.recent_lots, ["f", "e", "d", "b", "c"]);
}

#[test]
fn suggestion_is_the_next_number_only_for_the_slash_shape() {
    assert_eq!(batch::suggest_lot("L/4/2026"), "L/5/2026");
    assert_eq!(batch::suggest_lot(" L/9/2024 "), "L/10/2024");
    for other in ["", "L-2026-LIPA", "12/26", "L 0182026", "L/a/2026", "L/4/26", "L/4294967295/2026"] {
        assert_eq!(batch::suggest_lot(other), "", "{other}");
    }
}

#[test]
fn record_brings_its_lot_and_keeps_packer() {
    let tmp = Temp::new();
    let mut state = filled(&tmp);
    state.set_honey_kind("Lipov med");
    state.cfg.fields.packer_name.clear();
    state.cfg.fields.lot = "LIPA-1".into();
    state.save_record("Lipov").unwrap();
    state.cfg.fields.lot.clear();
    state.save_record("Brez lota").unwrap();
    state.set_honey_kind("Gozdni med");
    state.cfg.fields.lot = "GOZD-2".into();
    state.cfg.fields.packer_name = "Jože".into();
    assert!(state.apply_record("Brez lota"));
    assert_eq!(state.cfg.fields.lot, "GOZD-2", "vsebina brez lota pusti sedanjega");
    assert!(state.apply_record("Lipov"));
    assert_eq!(state.cfg.fields.kind, "Lipov med");
    assert_eq!(state.cfg.fields.lot, "LIPA-1");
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
