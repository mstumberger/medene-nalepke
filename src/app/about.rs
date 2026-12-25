//! Okno »O programu«: različica, avtor in licence.
use super::theme::{self, Token};
use crate::about::{AUTHOR, ISSUES_URL, LICENSE_URL, SOURCE_URL};
use crate::data::safety;
use eframe::egui::{self, RichText};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Stanje odprtega okna.
#[derive(Default)]
pub struct AboutWindow {
    /// naslov, ki ga ni bilo mogoče odpreti, in sporočilo o tem
    failed: Option<(&'static str, String)>,
}

impl AboutWindow {
    fn link(&mut self, ui: &mut egui::Ui, text: &str, url: &'static str) {
        if ui.add(theme::button(text)).on_hover_text(url).clicked() {
            self.failed = safety::open_link(url).err().map(|e| (url, e));
        }
    }

    /// Znak programa z imenom in različico.
    fn heading(ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            let (logo, _) = ui.allocate_exact_size(egui::vec2(56.0, 60.0), egui::Sense::hover());
            theme::art::mark(ui.painter(), logo.center(), 27.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(super::TITLE).font(theme::display(theme::SECTION)));
                ui.label(theme::muted(format!("Različica {VERSION}")));
            });
        });
    }

    fn body(&mut self, ui: &mut egui::Ui) {
        Self::heading(ui);
        ui.add_space(6.0);
        wrapped(ui, "Program za oblikovanje in tiskanje nalepk za kozarce medu. Je brezplačen in z odprto kodo.");

        theme::section_header(ui, "Avtor");
        ui.label(RichText::new(AUTHOR).font(theme::bold(theme::LABEL)));
        ui.horizontal_wrapped(|ui| {
            self.link(ui, "Izvorna koda na GitHubu", SOURCE_URL);
            self.link(ui, "Sporoči napako ali predlog", ISSUES_URL);
        });

        theme::section_header(ui, "Licence");
        wrapped(ui, "Program: GPL-3.0-or-later.");
        wrapped(ui, "Pisave: SIL Open Font License 1.1, Special Elite pa Apache License 2.0.");
        wrapped(ui, "Priložene sličice: CC0 (javna last), z Openclipart.");
        ui.add_space(2.0);
        self.link(ui, "Besedilo licence programa", LICENSE_URL);
    }

    /// `false`, ko se okno zapre.
    pub fn ui(&mut self, ctx: &egui::Context) -> bool {
        let mut close = false;
        let closed = theme::modal(ctx, "o-programu", "O programu", 600.0, |ui| {
            let height = (ctx.screen_rect().height() - 224.0).max(200.0);
            theme::dialog_scroll(ui, height, |ui| self.body(ui));
            // pod drsnim delom, da je napaka vedno vidna
            if let Some((url, message)) = &self.failed {
                ui.add_space(6.0);
                theme::notice_box(ui, theme::Tone::Error, |ui| {
                    ui.add(egui::Label::new(RichText::new(message).color(Token::Text)).wrap());
                    ui.add(egui::Label::new(*url).selectable(true).wrap());
                });
            }
            ui.add_space(8.0);
            theme::actions(ui, |ui| close = ui.add(theme::primary_button("Zapri")).clicked());
        });
        !(close || closed)
    }
}

fn wrapped(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(text).wrap());
}
