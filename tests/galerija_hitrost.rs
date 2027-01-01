//! Drsenje po seznamu dizajnov ne sme čakati na sličice. Meri izris okna brez okna in grafične kartice:
//!   cargo test --release --test galerija_hitrost -- --nocapture
#![cfg(target_os = "linux")]
mod common;

use common::Temp;
use eframe::egui::{self, vec2, Event, Pos2, Rect};
use medene_nalepke::app::{App, Session};
use medene_nalepke::config::Config;
use medene_nalepke::model::Fields;
use std::time::{Duration, Instant};

struct Ui {
    ctx: egui::Context,
    app: App,
    time: f64,
    _dir: Temp,
}

impl Ui {
    fn new() -> Ui {
        Ui::at(None)
    }

    fn at(screen: Option<&str>) -> Ui {
        std::env::set_var("PATH", concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fake-cups"));
        let dir = Temp::new();
        let cfg = Config { fields: Fields::reference(), setup_done: true, ..Config::default() };
        dir.write("nastavitve/nastavitve.toml", toml::to_string(&cfg).unwrap().as_bytes());
        let ctx = egui::Context::default();
        let app = App::new(&ctx, Session::new(dir.store()), screen);
        Ui { ctx, app, time: 0.0, _dir: dir }
    }

    /// En prehod okna; vrne čas izrisa v ms.
    fn step(&mut self, events: Vec<Event>) -> f64 {
        self.time += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 900.0))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let started = Instant::now();
        let _ = self.ctx.run(input, |ctx| app.frame(ctx));
        started.elapsed().as_secs_f64() * 1e3
    }

    fn wheel(&mut self, dy: f32) -> f64 {
        self.step(vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, dy), modifiers: Default::default() }])
    }
}

/// Izpiše čase in vrne 95. percentil.
fn report(name: &str, mut ms: Vec<f64>) -> f64 {
    ms.sort_by(|a, b| a.total_cmp(b));
    let over = ms.iter().filter(|m| **m > 16.6).count();
    let at = |q: f64| ms[((ms.len() - 1) as f64 * q) as usize];
    println!(
        "{name:28} prehodov {:4}  mediana {:6.2} ms  p95 {:6.2} ms  najvec {:7.2} ms  nad 16,6 ms: {over}",
        ms.len(),
        at(0.5),
        at(0.95),
        at(1.0)
    );
    at(0.95)
}

#[test]
fn scrolling_the_design_list() {
    let mut ui = Ui::new();
    let first: Vec<f64> = (0..4).map(|_| ui.step(Vec::new())).collect();
    ui.step(vec![Event::PointerMoved(Pos2::new(800.0, 500.0))]);
    // sličice v ozadju naj pridejo, kot bi prišle v pravem oknu
    let rest = |ui: &mut Ui| {
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(4));
            ui.step(Vec::new());
        }
    };
    rest(&mut ui);
    let idle: Vec<f64> = (0..120).map(|_| ui.step(Vec::new())).collect();
    // 400 prehodov po 90 pik: čez ves seznam
    let down: Vec<f64> = (0..400).map(|_| ui.wheel(-90.0)).collect();
    rest(&mut ui);
    let up: Vec<f64> = (0..400).map(|_| ui.wheel(90.0)).collect();
    rest(&mut ui);
    let again: Vec<f64> = (0..400).map(|_| ui.wheel(-90.0)).collect();
    report("prvi prehodi", first);
    report("mirovanje", idle);
    // Ko so se sličice risale v niti okna, je bil ta čas okoli 60 ms; zdaj je okoli 1 ms. Meja je en
    // prehod zaslona pri 60 Hz, da test ne pade zaradi zasedenega računalnika.
    for (name, ms) in [("drsenje dol (prvic)", down), ("drsenje gor", up), ("drsenje dol (drugic)", again)] {
        let p95 = report(name, ms);
        assert!(p95 < 16.6, "{name}: 95 % prehodov mora biti krajših od 16,6 ms, je {p95:.1} ms");
    }
}

#[test]
fn the_print_screen_with_its_design_list() {
    let mut ui = Ui::at(Some("tisk"));
    let first: Vec<f64> = (0..4).map(|_| ui.step(Vec::new())).collect();
    for _ in 0..60 {
        std::thread::sleep(Duration::from_millis(4));
        ui.step(Vec::new());
    }
    let idle: Vec<f64> = (0..120).map(|_| ui.step(Vec::new())).collect();
    report("tisk: prvi prehodi", first);
    report("tisk: mirovanje", idle);
}
