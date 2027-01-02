//! Popravki po preizkusu uporabnosti, čez cel program brez okna, z lažnim tiskalnikom
//! (`tests/fixtures/fake-cups`: `lpstat`, `lp`, `lpoptions` in `zenity`).
#![cfg(target_os = "linux")]
mod common;

use common::Temp;
use eframe::egui::{self, vec2, Event, Pos2, Rect, Shape};
use medene_nalepke::app::{App, Session};
use medene_nalepke::config::{Config, PrinterSettings};
use medene_nalepke::data::safety;
use medene_nalepke::model::Fields;
use std::sync::Once;
use std::time::Duration;

const ROUND: &str = "klasicna-okrogla-60";
const PRINTER: &str = "Lazni";

struct Ui {
    ctx: egui::Context,
    app: App,
    time: f64,
    shapes: Vec<egui::epaint::ClippedShape>,
    dir: Temp,
    height: f32,
}

fn flat<'a>(shape: &'a Shape, out: &mut Vec<&'a Shape>) {
    match shape {
        Shape::Vec(list) => list.iter().for_each(|s| flat(s, out)),
        s => out.push(s),
    }
}

/// Samo lažni programi; brez namizja se pravo okno "Shrani" ne more odpreti.
fn fake_system() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        std::env::set_var("PATH", concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fake-cups"));
        std::env::set_var("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent");
        std::env::remove_var("DISPLAY");
        std::env::remove_var("WAYLAND_DISPLAY");
    });
}

impl Ui {
    fn new(screen: &str, setup: impl FnOnce(&mut Config)) -> Ui {
        fake_system();
        let dir = Temp::new();
        let mut cfg = Config { fields: Fields::reference(), setup_done: true, printer: PRINTER.into(), ..Config::default() };
        cfg.printers.insert(PRINTER.into(), PrinterSettings { tested: true, ..Default::default() });
        setup(&mut cfg);
        dir.write("nastavitve/nastavitve.toml", toml::to_string(&cfg).unwrap().as_bytes());
        Ui::open(screen, dir)
    }

    fn open(screen: &str, dir: Temp) -> Ui {
        let store = dir.store();
        let ctx = egui::Context::default();
        let app = App::new(&ctx, Session::new(store.clone()), Some(screen));
        // dnevna kopija nastane v ozadju; mapa se sme izbrisati šele po njej
        for _ in 0..200 {
            if !safety::backups(&store).is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let mut ui = Ui { ctx, app, time: 0.0, shapes: Vec::new(), dir, height: 860.0 };
        ui.settle();
        // seznam tiskalnikov pride iz druge niti
        std::thread::sleep(Duration::from_millis(200));
        ui.settle();
        ui
    }

    /// Zapre program in ga odpre znova nad isto mapo.
    fn restart(self, screen: &str) -> Ui {
        let Ui { mut app, dir, height, .. } = self;
        eframe::App::on_exit(&mut app, None);
        drop(app);
        let mut ui = Ui::open(screen, dir);
        ui.height = height;
        ui.settle();
        ui
    }

    fn step(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360.0, self.height))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        self.shapes = self.ctx.run(input, |ctx| app.frame(ctx)).shapes;
    }

    /// Visoko okno, da je na zaslonu za vpis viden tudi lot (sicer je treba drseti).
    fn tall(mut self) -> Ui {
        self.height = 1500.0;
        self.settle();
        self
    }

    fn settle(&mut self) {
        (0..6).for_each(|_| self.step(Vec::new()));
    }

    fn texts(&self) -> Vec<(String, Rect)> {
        let mut out = Vec::new();
        for clipped in &self.shapes {
            let mut list = Vec::new();
            flat(&clipped.shape, &mut list);
            for s in list {
                if let Shape::Text(t) = s {
                    let rect = t.galley.mesh_bounds.translate(t.pos.to_vec2());
                    if clipped.clip_rect.intersects(rect) {
                        out.push((t.galley.text().to_string(), rect));
                    }
                }
            }
        }
        out
    }

    fn sees(&self, part: &str) -> bool {
        self.texts().iter().any(|(t, _)| t.contains(part))
    }

    /// Klik na vrhnje besedilo z natanko to vsebino.
    fn click(&mut self, text: &str) {
        let texts = self.texts();
        let pos = texts.iter().rev().find(|(t, _)| t == text).unwrap_or_else(|| panic!("ni besedila »{text}«: {:?}", texts.iter().map(|(t, _)| t).collect::<Vec<_>>())).1.center();
        let button = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.step(vec![Event::PointerMoved(pos)]);
        self.step(vec![button(true)]);
        self.step(vec![button(false)]);
        self.settle();
    }

    /// Klikne v prazno polje z namigom in vpiše.
    fn fill(&mut self, hint: &str, text: &str) {
        self.click(hint);
        self.step(vec![Event::Text(text.into())]);
        self.settle();
    }

    /// Počaka, da delo v ozadju pokaže besedilo.
    fn wait_for(&mut self, part: &str) {
        for _ in 0..400 {
            if self.sees(part) {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
            self.step(Vec::new());
        }
        panic!("ni besedila »{part}«: {:?}", self.texts().iter().map(|(t, _)| t).collect::<Vec<_>>());
    }

    fn cfg(&self) -> &Config {
        &self.app.session().cfg
    }

    fn print(&mut self) {
        self.click("Natisni");
        self.click("Natisni");
        self.wait_for("Poslano na tiskalnik.");
        self.settle();
    }
}

fn used_sheet(skip: usize, count: usize) -> impl FnOnce(&mut Config) {
    move |c| {
        c.template_id = ROUND.into();
        (c.start_slot, c.count) = (skip, count);
    }
}

#[test]
fn skip_returns_to_zero_when_the_print_used_up_the_sheet() {
    let mut ui = Ui::new(&format!("podatki:{ROUND}"), used_sheet(5, 7));
    ui.click("Naprej na tisk");
    ui.print();
    assert_eq!(ui.cfg().start_slot, 0);
    assert!(ui.sees("Pola je porabljena."));
    let ui = ui.restart(&format!("podatki:{ROUND}"));
    assert_eq!(ui.cfg().start_slot, 0);
}

#[test]
fn skip_moves_to_the_first_free_place_when_the_sheet_is_not_full() {
    let mut ui = Ui::new(&format!("podatki:{ROUND}"), used_sheet(5, 3));
    ui.click("Naprej na tisk");
    ui.print();
    assert_eq!(ui.cfg().start_slot, 8);
    assert!(ui.sees("Na tej poli so še 4 prazna mesta."));
    let ui = ui.restart(&format!("podatki:{ROUND}"));
    assert_eq!(ui.cfg().start_slot, 8);
}

#[test]
fn saved_pdf_uses_up_the_sheet_too() {
    let out = Temp::new();
    let file = out.0.join("nalepke.pdf");
    fake_system();
    std::env::set_var("MEDENE_SHRANI", &file);
    let mut ui = Ui::new(&format!("podatki:{ROUND}"), used_sheet(5, 7));
    ui.click("Naprej na tisk");
    ui.click("Shrani PDF");
    ui.wait_for("PDF je shranjen");
    assert!(file.exists());
    ui.settle();
    assert_eq!(ui.cfg().start_slot, 0);
    // o lotu program ne vpraša in ga ne spremeni
    assert!(ui.sees("V redu") && !ui.sees("nov lot") && !ui.sees("Naslednji lot"));
    assert_eq!(ui.cfg().fields.lot, "L/4/2026");
    assert_eq!(ui.cfg().recent_lots, ["L/4/2026"]);
}

#[test]
fn wizard_choice_of_no_printer_is_kept() {
    let mut ui = Ui::new("vodnik", |c| {
        c.setup_done = false;
        c.printer = String::new();
        c.printers.clear();
        c.template_id = ROUND.into();
    });
    ui.click("Začni");
    ui.fill("npr. Janez Novak", "Janez Novak");
    ui.fill("npr. Glavna ulica 1, 1000 Ljubljana", "Glavna ulica 1, 1000 Ljubljana");
    ui.click("Naprej");
    ui.click("Brez tiskalnika, nalepke shranim kot PDF");
    ui.click("Naprej");
    ui.click("Izberi nalepko");
    let mut ui = ui.restart(&format!("podatki:{ROUND}"));
    ui.click("Naprej na tisk");
    assert_eq!(ui.cfg().printer, "");
    assert!(ui.sees("Tiskalnik ni izbran."));
    // ob ponovnem odprtju vodnika izbira ostane
    let mut ui = ui.restart("vodnik");
    ui.click("Začni");
    ui.click("Naprej");
    ui.click("Naprej");
    ui.click("Izberi nalepko");
    assert_eq!(ui.cfg().printer, "");
    // pozneje si tiskalnik vseeno izbere, in to se zapomni
    let mut ui = ui.restart(&format!("podatki:{ROUND}"));
    ui.click("Naprej na tisk");
    ui.click("ni izbran");
    ui.click(PRINTER);
    assert_eq!(ui.cfg().printer, PRINTER);
    let mut ui = ui.restart(&format!("podatki:{ROUND}"));
    ui.click("Naprej na tisk");
    assert_eq!(ui.cfg().printer, PRINTER);
    assert!(!ui.sees("Tiskalnik ni izbran."));
}

#[test]
fn print_twice_and_the_lot_is_identical() {
    let mut ui = Ui::new(&format!("podatki:{ROUND}"), |c| {
        used_sheet(0, 3)(c);
        c.fields.lot = "L/1/2026".into();
    });
    ui.click("Naprej na tisk");
    for _ in 0..2 {
        ui.print();
        assert_eq!(ui.cfg().fields.lot, "L/1/2026");
        ui.click("V redu");
    }
    let ui = ui.restart(&format!("podatki:{ROUND}"));
    assert_eq!(ui.cfg().fields.lot, "L/1/2026");
    assert_eq!(ui.cfg().recent_lots, ["L/1/2026"]);
}

fn with_lot(lot: &'static str) -> impl FnOnce(&mut Config) {
    move |c| {
        c.template_id = ROUND.into();
        c.fields.lot = lot.into();
    }
}

#[test]
fn new_lot_dialog_suggests_and_changes_only_on_use() {
    let mut ui = Ui::new(&format!("podatki:{ROUND}"), with_lot("L/4/2026")).tall();
    ui.click("Nov lot...");
    assert!(ui.sees("Lot označuje eno točenje") && ui.sees("L/5/2026"));
    ui.click("Prekliči");
    assert!(!ui.sees("Lot označuje eno točenje"));
    assert_eq!(ui.cfg().fields.lot, "L/4/2026");
    assert!(ui.cfg().recent_lots.is_empty());

    ui.click("Nov lot...");
    ui.click("Uporabi");
    assert_eq!(ui.cfg().fields.lot, "L/5/2026");
    assert_eq!(ui.cfg().recent_lots, ["L/5/2026", "L/4/2026"]);
    // nazaj na prejšnjega z enim klikom
    ui.click("Nov lot...");
    ui.click("L/4/2026");
    assert_eq!(ui.cfg().fields.lot, "L/4/2026");
    let ui = ui.restart(&format!("podatki:{ROUND}"));
    assert_eq!(ui.cfg().fields.lot, "L/4/2026");
}

#[test]
fn free_text_lot_typed_in_the_dialog_survives() {
    let mut ui = Ui::new(&format!("podatki:{ROUND}"), with_lot("12/26")).tall();
    ui.click("Nov lot...");
    // za obliko, ki je program ne pozna, je polje prazno
    ui.fill("npr. L/1/2026", "L-2026-LIPA");
    ui.click("Uporabi");
    assert_eq!(ui.cfg().fields.lot, "L-2026-LIPA");
    ui.click("Naprej na tisk");
    ui.print();
    let ui = ui.restart(&format!("podatki:{ROUND}"));
    assert_eq!(ui.cfg().fields.lot, "L-2026-LIPA");
    assert!(ui.sees("L-2026-LIPA"));
}

#[test]
fn a_printer_setting_chosen_in_its_window_is_saved_and_printed() {
    let out = Temp::new();
    let log = out.0.join("lp.log");
    fake_system();
    std::env::set_var("MEDENE_LP_LOG", &log);
    let mut ui = Ui::new(&format!("podatki:{ROUND}"), used_sheet(0, 3));
    ui.click("Naprej na tisk");
    ui.click("Nastavitve tiskalnika...");
    ui.wait_for("Vrsta papirja");
    assert!(ui.sees("Vse možnosti tiskalnika") && !ui.sees("Two-Sided") && !ui.sees("Media Size"));
    // zadnji izbirnik v oknu so barve
    ui.click("Privzeto tiskalnika");
    ui.click("sivine");
    ui.click("V redu");
    ui.print();
    let args = std::fs::read_to_string(&log).unwrap();
    assert!(args.lines().any(|l| l == "ColorModel=Gray"), "{args}");
    ui.click("V redu");
    let ui = ui.restart(&format!("podatki:{ROUND}"));
    assert_eq!(ui.cfg().printer_option(PRINTER, "ColorModel").as_deref(), Some("Gray"));
}

/// Dolgo ime tiskalnika ne sme razširiti levega stolpca: med njim in predogledom je sicer črn pas.
#[test]
fn a_long_printer_name_keeps_the_left_column_in_place() {
    let left = |name: &'static str| {
        let ui = Ui::new("tisk", move |c| {
            c.template_id = ROUND.into();
            c.printer = name.into();
        });
        assert_eq!(ui.cfg().printer, name);
        let texts = ui.texts();
        texts.iter().find(|(t, _)| t == "Tako bo videti natisnjena pola.").expect("napis nad predogledom").1.left()
    };
    assert_eq!(left("PISARNA-MFP-COLOR-WWMM-NADSTROPJE1"), left(PRINTER));
}

/// Na zaslonu za tisk je ob manjkajočem čebelarju gumb, ki odpre obrazec; po vpisu se lahko tiska.
#[test]
fn missing_beekeeper_is_entered_from_the_print_screen() {
    let mut ui = Ui::new("tisk", |c| {
        c.template_id = ROUND.into();
        (c.fields.packer_name, c.fields.packer_address) = (String::new(), String::new());
    });
    assert!(ui.sees("Manjka ime čebelarja.") && !ui.sees("»Čebelarji«"));
    ui.click("Vpiši čebelarja...");
    ui.fill("npr. Janez Novak", "Ana Kovač");
    ui.fill("npr. Glavna ulica 1, 1000 Ljubljana", "Glavna ulica 1, 1000 Ljubljana");
    ui.click("Shrani");
    assert_eq!(ui.cfg().fields.packer_name, "Ana Kovač");
    assert!(!ui.sees("Manjka ime čebelarja.") && ui.sees("Pripravljeno"));
}
