//! Popravki po preizkusu uporabnosti, čez cel program brez okna, z lažnim tiskalnikom
//! (`tests/fixtures/fake-cups`: `lpstat`, `lp` in `zenity`).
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
        let mut ui = Ui { ctx, app, time: 0.0, shapes: Vec::new(), dir };
        ui.settle();
        // seznam tiskalnikov pride iz druge niti
        std::thread::sleep(Duration::from_millis(200));
        ui.settle();
        ui
    }

    /// Zapre program in ga odpre znova nad isto mapo.
    fn restart(self, screen: &str) -> Ui {
        let Ui { mut app, dir, .. } = self;
        eframe::App::on_exit(&mut app, None);
        drop(app);
        Ui::open(screen, dir)
    }

    fn step(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360.0, 860.0))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        self.shapes = self.ctx.run(input, |ctx| app.frame(ctx)).shapes;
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
