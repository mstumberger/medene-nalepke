//! Ogrodje vmesnika brez okna: seja, sličice, iskanje pol, pole in vsebine v nastavitvah.
use medene_nalepke::app::{
    asks_unsaved, discard_changes, filter_sheets, shape_text, unsaved_outcome, Answer, Leave, Outcome, Session, Thumbs,
};
use medene_nalepke::config::{Store, MAX_RECENT};
use medene_nalepke::sheet::{builtin_sheets, SheetDef};
use medene_nalepke::template::{blank, Shape, Template};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

struct Temp(PathBuf);

impl Temp {
    fn new() -> Temp {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("medene-shell-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }
    fn session(&self) -> Session {
        Session::new(Store::new(&self.0))
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn round(diameter: f64) -> Shape {
    Shape::Round { diameter, bleed: 2.0, inner_r: 0.0, open_deg: 0.0, low_r: 0.0 }
}

fn shapes() -> [Shape; 4] {
    [
        round(60.0),
        Shape::Rect { width: 63.5, height: 38.1, corner_r: 3.0, bleed: 2.0 },
        Shape::Ellipse { width: 60.0, height: 40.0, bleed: 2.0 },
        Shape::Amphora { width: 78.0, margin: 1.0 },
    ]
}

#[test]
fn empty_folder_gives_builtins_and_default_sheet() {
    let tmp = Temp::new();
    let s = tmp.session();
    assert!(s.designs.iter().any(|d| d.id == "klasicna-okrogla-60" && d.builtin));
    assert!(s.designs.iter().all(|d| d.builtin));
    assert_eq!(s.sheets[0].id, "L7104REV");
    assert_eq!(s.cfg.sheet_id, "L7104REV");
    assert!(s.current.is_none() && s.error.is_none() && !s.has_unsaved());
}

#[test]
fn broken_user_files_are_reported_not_fatal() {
    let tmp = Temp::new();
    std::fs::create_dir_all(tmp.0.join("predloge")).unwrap();
    std::fs::write(tmp.0.join("predloge/pokvarjena.toml"), "[[[").unwrap();
    std::fs::write(tmp.0.join("pole.toml"), "[[[").unwrap();
    std::fs::write(tmp.0.join("nastavitve.toml"), "[[[").unwrap();
    let s = tmp.session();
    let error = s.error.unwrap();
    assert!(error.contains("pokvarjena.toml") && error.contains("pole.toml") && error.contains("nastavitve"), "{error}");
}

#[test]
fn builtin_is_saved_only_as_a_copy() {
    let tmp = Temp::new();
    let mut s = tmp.session();
    s.open_design("klasicna-okrogla-60").unwrap();
    assert!(s.save_current().is_err());
    let id = s.save_current_as("Moja okrogla").unwrap();
    let current = s.current.as_ref().unwrap();
    assert!(current.id == id && !current.builtin && !current.dirty);
    assert_eq!(s.cfg.recent[0], id);
    assert_eq!(s.cfg.template_id, id);

    let c = s.current.as_mut().unwrap();
    c.template.description = "spremenjen".into();
    c.dirty = true;
    s.save_current().unwrap();
    assert!(!s.current.as_ref().unwrap().dirty);

    let again = tmp.session();
    let d = again.design(&id).unwrap();
    assert_eq!((d.name.as_str(), d.builtin, d.template.description.as_str()), ("Moja okrogla", false, "spremenjen"));
}

#[test]
fn rename_and_delete_follow_the_open_design() {
    let tmp = Temp::new();
    let mut s = tmp.session();
    let id = s.duplicate_design("klasicna-amfora", "Ena").unwrap();
    s.open_design(&id).unwrap();
    s.current.as_mut().unwrap().dirty = true;
    let new = s.rename_design(&id, "Dva").unwrap();
    let c = s.current.as_ref().unwrap();
    assert!(c.id == new && c.template.name == "Dva" && c.dirty);
    assert_eq!(s.cfg.recent, vec![new.clone()]);
    s.delete_design(&new).unwrap();
    assert!(s.current.is_none() && s.cfg.recent.is_empty() && s.design(&new).is_none());
    assert!(s.open_design(&new).is_err());
    assert!(s.delete_design("klasicna-amfora").is_err());
}

#[test]
fn blank_templates_render_and_round_trip() {
    let tmp = Temp::new();
    let s = tmp.session();
    for shape in shapes() {
        let t = blank(shape.clone(), "Prazen");
        let r = s.render_design(&t, &s.sample_fields(), "p_");
        assert!(r.problems.is_empty() && r.warnings.is_empty(), "{}: {:?} {:?}", shape_text(&shape), r.problems, r.warnings);
        assert_eq!(r.items.len(), 2);
        assert!(r.items.iter().all(Option::is_some), "{}", shape_text(&shape));
        assert_eq!(Template::from_toml(&t.to_toml()).unwrap(), t);
    }
}

#[test]
fn shape_texts_are_slovenian() {
    let texts: Vec<String> = shapes().iter().map(shape_text).collect();
    assert_eq!(texts, ["Okrogla Ø60 mm", "Pravokotna 63,5 x 38,1 mm", "Ovalna 60 x 40 mm", "Amfora 78 mm"]);
}

#[test]
fn sheets_for_shape_lists_fitting_or_one_plain_page() {
    let tmp = Temp::new();
    let s = tmp.session();
    let fitting = s.sheets_for(&round(60.0));
    assert_eq!(fitting[0].id, "L7104REV");
    assert!(fitting.len() > 1 && fitting.iter().all(|x| x.fits(&round(60.0))));
    let odd = Shape::Rect { width: 37.0, height: 12.0, corner_r: 0.0, bleed: 0.0 };
    let auto = s.sheets_for(&odd);
    assert_eq!(auto, vec![SheetDef::auto_for(&odd)]);
}

#[test]
fn sheet_search_finds_code_size_and_shape() {
    let sheets = builtin_sheets();
    let ids = |q: &str| -> Vec<&str> { filter_sheets(&sheets, q).into_iter().map(|i| sheets[i].id.as_str()).collect() };
    assert_eq!(filter_sheets(&sheets, "").len(), sheets.len());
    assert!(ids("L7160").contains(&"L7160"), "{:?}", ids("L7160"));
    assert_eq!(ids("l7160"), ids("L7160"));
    assert_eq!(ids("63,5"), ids("63.5"));
    assert!(ids("63,5").contains(&"L7160"));
    assert!(ids("round 60").contains(&"L7104REV"));
    assert!(!ids("round 60").contains(&"L7160"));
    assert!(ids("OKROGLA 60").contains(&"L7104REV"));
    assert!(ids("60").contains(&"L7104REV"));
    assert!(ids("zzz").is_empty());
}

#[test]
fn recent_list_is_newest_first_and_capped() {
    let tmp = Temp::new();
    let mut s = tmp.session();
    let ids: Vec<String> = (0..14).map(|i| s.duplicate_design("klasicna-okrogla-60", &format!("D{i}")).unwrap()).collect();
    for id in &ids {
        s.open_design(id).unwrap();
    }
    assert_eq!(s.cfg.recent.len(), MAX_RECENT);
    let newest: Vec<String> = ids.iter().rev().take(MAX_RECENT).cloned().collect();
    assert_eq!(s.cfg.recent, newest);
    s.open_design(&ids[5]).unwrap();
    assert_eq!(s.cfg.recent[0], ids[5]);
    assert_eq!(s.cfg.recent.len(), MAX_RECENT);
    s.save_config().unwrap();
    assert_eq!(tmp.session().cfg.recent, s.cfg.recent);
}

#[test]
fn thumbnail_key_follows_template_and_record() {
    let tmp = Temp::new();
    let s = tmp.session();
    let t = s.design("klasicna-okrogla-60").unwrap().template.clone();
    let fields = s.sample_fields();
    let key = Thumbs::key(&t, &fields);
    assert_eq!(Thumbs::key(&t.clone(), &fields.clone()), key);
    let mut other = fields.clone();
    other.quantity = "450 g".into();
    assert_ne!(Thumbs::key(&t, &other), key);
    let mut moved = t.clone();
    moved.elements[0].visible = false;
    assert_ne!(Thumbs::key(&moved, &fields), key);
}

#[test]
fn unsaved_changes_are_asked_about_before_leaving() {
    let dirty = Some(("moj", true));
    assert!(asks_unsaved(dirty, Leave::Print));
    assert!(asks_unsaved(dirty, Leave::Close));
    assert!(asks_unsaved(dirty, Leave::Open("drug")));
    // vrnitev k istemu dizajnu nič ne izgubi
    assert!(!asks_unsaved(dirty, Leave::Open("moj")));
    for leave in [Leave::Print, Leave::Close, Leave::Open("drug")] {
        assert!(!asks_unsaved(Some(("moj", false)), leave), "{leave:?}");
        assert!(!asks_unsaved(None, leave), "{leave:?}");
    }
}

#[test]
fn save_of_a_builtin_asks_for_a_name() {
    assert_eq!(unsaved_outcome(Answer::Save, true), Outcome::SaveAs);
    assert_eq!(unsaved_outcome(Answer::Save, false), Outcome::Save);
    for builtin in [false, true] {
        assert_eq!(unsaved_outcome(Answer::Discard, builtin), Outcome::Discard);
        assert_eq!(unsaved_outcome(Answer::Cancel, builtin), Outcome::Stay);
    }
}

#[test]
fn discarding_brings_back_the_saved_design() {
    let tmp = Temp::new();
    let mut s = tmp.session();
    let own = s.duplicate_design("klasicna-okrogla-60", "Moja").unwrap();
    for id in ["klasicna-okrogla-60", own.as_str()] {
        s.open_design(id).unwrap();
        let saved = s.design(id).unwrap().template.clone();
        let c = s.current.as_mut().unwrap();
        c.template.description = "neshranjeno".into();
        c.dirty = true;
        discard_changes(&mut s);
        let c = s.current.as_ref().unwrap();
        assert!(c.id == id && !c.dirty && c.template == saved, "{id}");
    }
}

#[test]
fn icons_are_embedded_and_complete() {
    let icon = medene_nalepke::app::window_icon();
    assert_eq!((icon.width, icon.height), (256, 256));
    assert!(icon.rgba.chunks(4).any(|p| p[3] == 255) && icon.rgba[3] == 0, "vogal je prosojen");
    // vsaka slika v .ico je veljaven PNG napisane velikosti
    let ico = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icon.ico")).unwrap();
    assert_eq!(ico[..4], [0, 0, 1, 0]);
    let number = |i: usize| u32::from_le_bytes(ico[i..i + 4].try_into().unwrap()) as usize;
    let sizes: Vec<u32> = (0..ico[4] as usize)
        .map(|i| {
            let at = 6 + 16 * i;
            let (len, offset) = (number(at + 8), number(at + 12));
            let image = tiny_skia::Pixmap::decode_png(&ico[offset..offset + len]).unwrap();
            assert_eq!((image.width() % 256) as u8, ico[at]);
            image.width()
        })
        .collect();
    assert_eq!(sizes, [16, 24, 32, 48, 64, 128, 256]);
}
