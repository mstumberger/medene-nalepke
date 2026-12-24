//! Kalibracija po stolpcih in vrsticah: lege nalepk, predznak, prištevanje, shranjevanje in poenostavitev.
use medene_nalepke::app::AppState;
use medene_nalepke::config::{Config, Store};
use medene_nalepke::model::Fields;
use medene_nalepke::sheet::{self, builtin_sheets, Calibration, SheetDef, SlotContent, MAX_CORRECTION_MM};
use medene_nalepke::template::builtin;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

const MAIN: &str = "klasicna-okrogla-60";

struct Temp(PathBuf);

impl Temp {
    fn new() -> Temp {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("medene-calibration-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }
    fn state(&self) -> AppState {
        let mut state = AppState::new(Store::new(&self.0));
        state.set_current_fields(Fields::reference());
        state.cfg.printer = "Testni".into();
        state
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn sheet_by_id(id: &str) -> SheetDef {
    builtin_sheets().into_iter().find(|s| s.id == id).unwrap()
}

/// Okrogla pola s 3 stolpci in 4 vrsticami.
fn round12() -> SheetDef {
    sheet_by_id("L7104REV")
}

fn content() -> SlotContent {
    SlotContent { design_id: MAIN.into(), fields: Fields::reference(), ..Default::default() }
}

/// Premik vsakega mesta med dvema kalibracijama.
fn moves(s: &SheetDef, from: &Calibration, to: &Calibration) -> Vec<(f64, f64)> {
    s.slot_origins(from).iter().zip(s.slot_origins(to)).map(|(a, b)| (b.0 - a.0, b.1 - a.1)).collect()
}

fn assert_moves(s: &SheetDef, moved: &[(f64, f64)], cols: &[f64], rows: &[f64]) {
    assert_eq!(moved.len(), s.capacity());
    for (i, (x, y)) in moved.iter().enumerate() {
        let (c, r) = (i % s.cols as usize, i / s.cols as usize);
        assert!((x - cols[c]).abs() < 1e-9 && (y - rows[r]).abs() < 1e-9, "mesto {i}: {x} {y}");
    }
}

/// Levi zgornji koti nalepk v SVG strani.
fn placed(svg: &str) -> Vec<(f64, f64)> {
    svg.lines()
        .filter(|l| l.starts_with("<use "))
        .map(|l| {
            let value = |name: &str| l.split(name).nth(1).unwrap().split('"').next().unwrap().parse().unwrap();
            (value(" x=\""), value(" y=\""))
        })
        .collect()
}

#[test]
fn a_reading_moves_the_print_the_other_way() {
    let s = round12();
    let old = s.default_calibration();
    // tisk je v 1. stolpcu 1 mm preveč desno, v 3. stolpcu 0,5 mm preveč levo, v 2. vrstici 2 mm prenizko
    let new = old.with_readings(&s, &[1.0, 0.0, -0.5], &[0.0, 2.0, 0.0, 0.0]);
    assert_eq!(new.col_dx, [-1.0, 0.0, 0.5]);
    assert_eq!(new.row_dy, [0.0, -2.0, 0.0, 0.0]);
    assert_eq!((new.left, new.top, new.pitch_x, new.pitch_y), (old.left, old.top, old.pitch_x, old.pitch_y));
    assert_moves(&s, &moves(&s, &old, &new), &[-1.0, 0.0, 0.5], &[0.0, -2.0, 0.0, 0.0]);
}

#[test]
fn readings_add_to_the_existing_corrections() {
    let s = round12();
    let once = s.nominal.with_readings(&s, &[1.0, 0.2, 0.0], &[0.3; 4]);
    let twice = once.with_readings(&s, &[-0.3, 0.1, 0.0], &[0.0, 0.0, 0.0, 0.1]);
    assert_eq!(twice.col_dx, [-0.7, -0.3, 0.0]);
    assert_eq!(twice.row_dy, [-0.3, -0.3, -0.3, -0.4]);
    // nasprotno branje popravek izniči in seznam je spet prazen
    assert_eq!(s.nominal.with_readings(&s, &[0.1; 3], &[]).with_readings(&s, &[-0.1; 3], &[]), s.nominal);
    // nesmiselne številke ne naredijo škode
    let odd = s.nominal.with_readings(&s, &[f64::NAN, f64::INFINITY, -1e300], &[]);
    assert_eq!(odd.col_dx, [0.0, 0.0, MAX_CORRECTION_MM]);
}

#[test]
fn lengths_follow_the_sheet() {
    let s = round12();
    let long = Calibration { col_dx: vec![1.0, 2.0, 3.0, 4.0, 5.0], row_dy: vec![0.5], ..s.nominal.clone() };
    let fitted = long.fitted(&s);
    assert_eq!((fitted.col_dx.as_slice(), fitted.row_dy.as_slice()), (&[1.0, 2.0, 3.0][..], &[0.5, 0.0, 0.0, 0.0][..]));
    assert_eq!(s.slot_origins(&long), s.slot_origins(&fitted));
    assert!(Calibration { col_dx: vec![0.0; 9], ..s.nominal.clone() }.fitted(&s).col_dx.is_empty());

    // ista pola po meri dobi drugo število stolpcev in vrstic
    let mut c = Config::default();
    c.set_calibration("A", &s.id, long);
    let smaller = SheetDef { cols: 2, rows: 1, ..s.clone() };
    let got = c.calibration("A", &smaller);
    assert_eq!((got.col_dx, got.row_dy), (vec![1.0, 2.0], vec![0.5]));
}

#[test]
fn old_settings_load_and_new_ones_come_back() {
    let old = "[printers.Canon.calibration.L7104REV]\nleft = 8.5\ntop = 18.0\npitch_x = 66.8\npitch_y = 66.7\n";
    let s = round12();
    let cfg: Config = toml::from_str(old).unwrap();
    let c = cfg.calibration("Canon", &s);
    assert_eq!(c, Calibration { left: 8.5, top: 18.0, pitch_x: 66.8, pitch_y: 66.7, ..Calibration::default() });
    // brez popravkov se v datoteko ne zapiše nič novega
    let text = toml::to_string(&cfg).unwrap();
    assert!(!text.contains("col_dx") && !text.contains("row_dy"));

    let tmp = Temp::new();
    let mut state = tmp.state();
    let new = state.calibration().with_readings(&state.sheet(), &[1.0, 0.0, 0.0], &[0.0, 0.0, 0.0, -0.4]);
    state.set_calibration(new.clone());
    state.save().unwrap();
    let mut back = AppState::new(Store::new(&tmp.0));
    assert_eq!(back.calibration(), new);
    back.cfg.printer = "Drugi".into();
    assert_eq!(back.calibration(), back.sheet().default_calibration(), "velja samo za en tiskalnik");
}

#[test]
fn page_without_corrections_is_byte_identical() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    state.fill_all(content());
    let before = state.print_svg();
    let zeros = Calibration { col_dx: vec![0.0; 3], row_dy: vec![0.0; 4], ..state.calibration() };
    assert_eq!(state.page_svg(&zeros, false), before);
    state.set_calibration(zeros);
    assert_eq!(state.print_svg(), before);
}

#[test]
fn every_printed_page_uses_the_corrections() {
    let tmp = Temp::new();
    let mut state = tmp.state();
    state.fill_all(content());
    state.duplicate_page();
    let before: Vec<_> = state.print_pages().iter().map(|p| placed(p)).collect();
    let s = state.sheet();
    state.set_calibration(state.calibration().with_readings(&s, &[1.0, -2.0, 0.0], &[0.0, 0.0, 0.7, 0.0]));
    let after: Vec<_> = state.print_pages().iter().map(|p| placed(p)).collect();
    assert_eq!(after.len(), 2);
    for (a, b) in before.iter().zip(&after) {
        for (i, (a, b)) in a.iter().zip(b).enumerate() {
            let want = ([-1.0, 2.0, 0.0][i % 3], [0.0, 0.0, -0.7, 0.0][i / 3]);
            assert!((b.0 - a.0 - want.0).abs() < 0.0015 && (b.1 - a.1 - want.1).abs() < 0.0015, "mesto {i}");
        }
    }
    // stran z okvirji za predtiskane pole gre skozi iste lege
    let (x, y) = s.slot_origins(&state.calibration())[7];
    assert!(state.tick_page_svg().contains(&format!("M{:.3},{y:.3} H{x:.3}", x + 3.0)));
}

#[test]
fn nested_amphora_rows_take_corrections() {
    let s = SheetDef::auto_for(&builtin("klasicna-amfora").unwrap().shape);
    assert!(s.cols > 1 && s.rows > 1);
    let rows: Vec<f64> = (0..s.rows).map(f64::from).collect();
    let new = s.nominal.with_readings(&s, &[], &rows);
    let up: Vec<f64> = rows.iter().map(|v| -v).collect();
    assert_moves(&s, &moves(&s, &s.nominal, &new), &vec![0.0; s.cols as usize], &up);
}

#[test]
fn linear_corrections_fold_back_into_four_numbers() {
    let s = round12();
    let base = s.default_calibration();
    // enakomerno do 0,1 mm natančno
    let c = Calibration { col_dx: vec![0.5, 0.75, 0.9], row_dy: vec![-0.4; 4], ..base.clone() };
    let four = c.simplified(&s).unwrap();
    assert!(four.col_dx.is_empty() && four.row_dy.is_empty());
    for (x, y) in moves(&s, &c, &four) {
        assert!(x.abs() <= 0.1 + 1e-6 && y.abs() < 1e-3, "{x} {y}");
    }
    assert!((four.pitch_x - base.pitch_x - 0.2).abs() < 1e-3 && (four.top - base.top + 0.4).abs() < 1e-3);
    // neenakomerna smer ostane, druga se poenostavi
    let bent = Calibration { col_dx: vec![0.0, 1.0, 0.0], ..c };
    let half = bent.simplified(&s).unwrap();
    assert_eq!(half.col_dx, [0.0, 1.0, 0.0]);
    assert!(half.row_dy.is_empty());
    assert_eq!(half.simplified(&s), None);
    assert_eq!(base.simplified(&s), None);
}

#[test]
fn wizard_keeps_the_corrections_and_still_hits_the_corners() {
    let s = round12();
    let printed = Calibration { col_dx: vec![0.5, -1.0, 0.3], row_dy: vec![0.0, 0.0, 0.8, -0.2], ..s.default_calibration() };
    let printer = |p: (f64, f64)| (p.0 * 1.004 + 0.8, p.1 * 0.997 - 1.2);
    let at = s.centres(&printed);
    let new = sheet::wizard_from_centres(&s, &printed, printer(at[0]), printer(at[11])).unwrap();
    assert_eq!((&new.col_dx, &new.row_dy), (&printed.col_dx, &printed.row_dy));
    let (got, want) = (s.centres(&new), s.centres(&s.nominal));
    for i in [0, 11] {
        let p = printer(got[i]);
        assert!((p.0 - want[i].0).abs() < 0.03 && (p.1 - want[i].1).abs() < 0.03, "{p:?} {:?}", want[i]);
    }
}

// ---------- preizkusna stran ----------

/// Imena na strani po vrsti: `class` je "stolpec" ali "vrstica".
fn names(svg: &str, class: &str) -> Vec<String> {
    let start = format!("<g class=\"{class}\" aria-label=\"");
    svg.split(&start).skip(1).map(|p| p.split('"').next().unwrap().to_string()).collect()
}

#[test]
fn test_page_names_every_column_and_row_at_its_scale() {
    let amphora = SheetDef::auto_for(&builtin("klasicna-amfora").unwrap().shape);
    let all: Vec<SheetDef> = builtin_sheets().into_iter().chain([amphora]).collect();
    for s in &all {
        let svg = sheet::test_page_svg(s, &s.default_calibration());
        let (cols, rows) = (names(&svg, "stolpec"), names(&svg, "vrstica"));
        for c in 1..=s.cols {
            assert!(cols.contains(&c.to_string()), "{}: stolpec {c}", s.id);
        }
        for r in 0..s.rows as usize {
            assert!(rows.contains(&sheet::row_name(r)), "{}: vrstica {r}", s.id);
        }
        assert!(!cols.contains(&(s.cols + 1).to_string()) && !rows.contains(&sheet::row_name(s.rows as usize)), "{}", s.id);
    }
    assert_eq!([0, 13, 25, 26, 49].map(sheet::row_name), ["A", "N", "Z", "AA", "AX"]);
}

#[test]
fn small_labels_have_a_scale_for_every_column_and_row() {
    let s = builtin_sheets().into_iter().find(|s| s.cols >= 3 && s.rows >= 5 && s.label.size().1 < 30.0).unwrap();
    let cal = s.default_calibration();
    let pm = medene_nalepke::output::rasterize(&sheet::test_page_svg(&s, &cal), 8.0, true).unwrap();
    let (w, h) = s.label.size();
    let at = s.slot_origins(&cal);
    // ali je v kvadratu okrog točke (mm) izbrana barva
    let has_ink = |(x, y): (f64, f64), half: f64, want: &dyn Fn(u8, u8, u8) -> bool| {
        let px = |mm: f64| (mm * 8.0).round() as u32;
        (px(y - half)..px(y + half))
            .any(|j| (px(x - half)..px(x + half)).any(|i| pm.pixel(i, j).is_some_and(|p| want(p.red(), p.green(), p.blue()))))
    };
    for c in 0..s.cols as usize {
        assert!(has_ink((at[c].0, at[c].1 + h / 2.0), 0.6, &|r, g, b| b > 150 && r < 160 && g < 160), "stolpec {c}");
    }
    for r in 0..s.rows as usize {
        let (x, y) = at[r * s.cols as usize];
        assert!(has_ink((x + w / 2.0 + 1.5, y), 0.4, &|r, g, b| r > 150 && g < 160 && b < 160), "vrstica {r}");
    }
}
