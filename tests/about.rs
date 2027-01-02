//! Okno »O programu«: povezave, podpora razvoju in odpiranje okna brez zaslona.
mod common;

use medene_nalepke::about::*;
use medene_nalepke::data::safety::safe_link;

const ACCOUNT: BankTransfer = BankTransfer { recipient: "Janez Novak", iban: "SI56 0000 0000 0000 000", bic: None, purpose: "Prispevek" };

#[test]
fn support_has_only_the_channels_with_a_value() {
    let (a, b) = ("https://example.invalid/a", "https://example.invalid/b");
    assert!(channels(None, None, None).is_empty());
    assert_eq!(channels(Some(a), None, None), [Channel::Sponsors(a)]);
    assert_eq!(channels(None, Some(b), None), [Channel::Donate(b)]);
    assert_eq!(channels(None, None, Some(ACCOUNT)), [Channel::Bank(ACCOUNT)]);
    assert_eq!(channels(Some(a), Some(b), Some(ACCOUNT)), [Channel::Sponsors(a), Channel::Donate(b), Channel::Bank(ACCOUNT)]);
}

#[test]
fn iban_is_shown_in_fours_and_copied_without_spaces() {
    assert_eq!(grouped_iban("SI56000000000000000"), "SI56 0000 0000 0000 000");
    assert_eq!(grouped_iban("SI56 0000 0000 0000 000"), "SI56 0000 0000 0000 000");
    assert_eq!(compact_iban("SI56 0000 0000 0000 000"), "SI56000000000000000");
}

#[test]
fn only_plain_https_addresses_are_opened() {
    for url in [SOURCE_URL, ISSUES_URL, LICENSE_URL, "https://example.invalid/donate?id=1&c=EUR"] {
        assert!(safe_link(url), "{url}");
    }
    for url in [
        "",
        "http://example.invalid",
        "HTTPS://example.invalid",
        "file:///etc/passwd",
        "/usr/bin/true",
        "C:\\Windows\\notepad.exe",
        "-https://example.invalid",
        "--help",
        " https://example.invalid",
        "https://",
        "https:///etc/passwd",
        "https://-x",
        "https://example.invalid/a b",
        "https://example.invalid/\n",
        "https://example.invalid/\t",
        "https://example.invalid/\"x",
        "https://example.invalid/\0",
    ] {
        assert!(!safe_link(url), "{url:?}");
    }
}

/// Javni repozitorij: program sme kazati samo nanj.
#[test]
fn links_point_only_to_the_repository() {
    assert_eq!(SOURCE_URL, "https://github.com/mstumberger/medene-nalepke");
    assert_eq!(ISSUES_URL, format!("{SOURCE_URL}/issues"));
    assert!(LICENSE_URL.starts_with(&format!("{SOURCE_URL}/")) && LICENSE_URL.ends_with("/LICENSE"));
}

#[cfg(target_os = "linux")]
mod window {
    use super::*;
    use crate::common::Temp;
    use eframe::egui::{self, vec2, Event, Key, OutputCommand, Pos2, Rect, Shape};
    use medene_nalepke::app::about::AboutWindow;
    use medene_nalepke::app::{theme, App, Session};
    use medene_nalepke::config::Config;
    use medene_nalepke::data::safety;
    use medene_nalepke::msstore;
    use std::sync::Once;
    use std::time::Duration;

    /// Brez programov in namizja: klik na povezavo ne more zagnati brskalnika.
    fn no_programs() {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            std::env::set_var("PATH", "/nonexistent");
            std::env::set_var("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent");
            std::env::remove_var("DISPLAY");
            std::env::remove_var("WAYLAND_DISPLAY");
        });
    }

    struct Ui {
        ctx: egui::Context,
        draw: Box<dyn FnMut(&egui::Context)>,
        time: f64,
        texts: Vec<(String, Rect)>,
        copied: Vec<String>,
        _dir: Option<Temp>,
    }

    fn collect(shape: &Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
        match shape {
            Shape::Vec(list) => list.iter().for_each(|s| collect(s, clip, out)),
            Shape::Text(t) => {
                let rect = t.galley.mesh_bounds.translate(t.pos.to_vec2());
                if clip.intersects(rect) {
                    out.push((t.galley.text().to_string(), rect));
                }
            }
            _ => {}
        }
    }

    impl Ui {
        fn new(ctx: egui::Context, draw: Box<dyn FnMut(&egui::Context)>, dir: Option<Temp>) -> Ui {
            let mut ui = Ui { ctx, draw, time: 0.0, texts: Vec::new(), copied: Vec::new(), _dir: dir };
            ui.settle();
            ui
        }

        fn app(screen: Option<&str>) -> Ui {
            no_programs();
            let dir = Temp::new();
            let cfg = Config { setup_done: true, ..Config::default() };
            dir.write("nastavitve/nastavitve.toml", toml::to_string(&cfg).unwrap().as_bytes());
            let store = dir.store();
            let ctx = egui::Context::default();
            let mut app = App::new(&ctx, Session::new(store.clone()), screen);
            // dnevna kopija nastane v ozadju; mapa se sme izbrisati šele po njej
            for _ in 0..200 {
                if !safety::backups(&store).is_empty() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Ui::new(ctx, Box::new(move |ctx| app.frame(ctx)), Some(dir))
        }

        /// Samo okno, z danimi kanali podpore; visok zaslon, da ni treba drseti.
        fn filled(sponsors: Option<&'static str>, donate: Option<&'static str>, bank: Option<BankTransfer>) -> Ui {
            no_programs();
            let ctx = egui::Context::default();
            theme::setup(&ctx);
            let mut window = AboutWindow::default();
            Ui::new(ctx, Box::new(move |ctx| assert!(window.show(ctx, (sponsors, donate, bank)))), None)
        }

        fn step(&mut self, events: Vec<Event>) {
            self.time += 0.05;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360.0, 1700.0))),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let out = self.ctx.run(input, &mut self.draw);
            self.texts.clear();
            for clipped in &out.shapes {
                collect(&clipped.shape, clipped.clip_rect, &mut self.texts);
            }
            self.copied.extend(out.platform_output.commands.into_iter().filter_map(|c| match c {
                OutputCommand::CopyText(text) => Some(text),
                _ => None,
            }));
        }

        fn settle(&mut self) {
            (0..6).for_each(|_| self.step(Vec::new()));
        }

        fn sees(&self, part: &str) -> bool {
            self.texts.iter().any(|(t, _)| t.contains(part))
        }

        fn click(&mut self, text: &str) {
            let pos = self.texts.iter().rev().find(|(t, _)| t == text).unwrap_or_else(|| panic!("ni besedila »{text}«: {:?}", self.texts)).1.center();
            let button = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            self.step(vec![Event::PointerMoved(pos)]);
            self.step(vec![button(true)]);
            self.step(vec![button(false)]);
            self.settle();
        }

        fn escape(&mut self) {
            self.step(vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
            self.settle();
        }
    }

    #[test]
    fn store_build_names_the_store_in_place_of_the_updater() {
        let mut ui = Ui::app(None);
        ui.click("Več");
        ui.click("O programu...");
        assert_eq!(ui.sees(msstore::UPDATES_NOTE), msstore::STORE);
        assert!(!ui.sees("Preveri zdaj"));
    }

    #[test]
    fn opens_from_the_menu_and_closes() {
        let mut ui = Ui::app(None);
        assert!(!ui.sees("O programu"));
        ui.click("Več");
        ui.click("O programu...");
        assert!(ui.sees(&format!("Različica {}", env!("CARGO_PKG_VERSION"))));
        assert!(ui.sees("mstumberger") && ui.sees("Licenca Medene nalepke 1.0") && ui.sees("več kot 40 panjev"));
        assert_eq!(ui.sees("Podpri razvoj"), !channels(SPONSORS_URL, DONATE_URL, BANK).is_empty());
        ui.escape();
        assert!(!ui.sees("Različica"));
        ui.click("Več");
        ui.click("O programu...");
        ui.click("Zapri");
        assert!(!ui.sees("Različica"));
    }

    #[test]
    fn address_is_shown_when_it_cannot_be_opened() {
        let mut ui = Ui::app(Some("o-programu"));
        assert!(!ui.sees(SOURCE_URL));
        ui.click("Sporoči napako ali predlog");
        assert!(ui.sees("Naslova ni mogoče odpreti") && ui.sees(ISSUES_URL));
    }

    #[test]
    fn section_is_drawn_only_for_set_channels() {
        let none = Ui::filled(None, None, None);
        assert!(!none.sees("Podpri razvoj"));

        let sponsors = Ui::filled(Some("https://example.invalid/a"), None, None);
        assert!(sponsors.sees("Podpri razvoj") && sponsors.sees("GitHub Sponsors"));
        assert!(!sponsors.sees("Prispevaj prek spleta") && !sponsors.sees("IBAN"));

        let donate = Ui::filled(None, Some("https://example.invalid/b"), None);
        assert!(donate.sees("Podpri razvoj") && donate.sees("Prispevaj prek spleta"));
        assert!(!donate.sees("GitHub Sponsors") && !donate.sees("IBAN"));

        let mut bank = Ui::filled(None, None, Some(ACCOUNT));
        assert!(bank.sees("Podpri razvoj") && bank.sees("Janez Novak") && bank.sees("SI56 0000 0000 0000 000") && bank.sees("Prispevek"));
        assert!(!bank.sees("GitHub Sponsors") && !bank.sees("Prispevaj prek spleta") && !bank.sees("BIC"));
        bank.click("Kopiraj");
        assert_eq!(bank.copied, ["SI56000000000000000"]);
        assert!(bank.sees("Kopirano"));

        let all = Ui::filled(Some("https://example.invalid/a"), Some("https://example.invalid/b"), Some(BankTransfer { bic: Some("XXXXSI2X"), ..ACCOUNT }));
        assert!(all.sees("GitHub Sponsors") && all.sees("Prispevaj prek spleta") && all.sees("XXXXSI2X"));
    }
}
