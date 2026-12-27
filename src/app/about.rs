//! Okno »O programu«: različica, avtor, licence in podpora razvoju.
use super::theme::{self, Token};
use crate::about::{
    channels, compact_iban, grouped_iban, BankTransfer, Channel, AUTHOR, BANK, DONATE_URL, ISSUES_URL, LICENSE_URL, SOURCE_URL, SPONSORS_URL,
};
use super::updates::Updates;
use crate::config::Config;
use crate::data::safety;
use eframe::egui::{self, RichText};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Sponzorstvo, prispevek prek spleta in nakazilo na račun.
pub type Support = (Option<&'static str>, Option<&'static str>, Option<BankTransfer>);

/// Stanje odprtega okna.
#[derive(Default)]
pub struct AboutWindow {
    /// naslov, ki ga ni bilo mogoče odpreti, in sporočilo o tem
    failed: Option<(&'static str, String)>,
    /// IBAN je bil pravkar kopiran
    copied: bool,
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

    /// Razdelek »Podpri razvoj«; brez nastavljenih kanalov ne nariše ničesar.
    pub fn support(&mut self, ui: &mut egui::Ui, sponsors: Option<&'static str>, donate: Option<&'static str>, bank: Option<BankTransfer>) {
        let list = channels(sponsors, donate, bank);
        if list.is_empty() {
            return;
        }
        theme::section_header(ui, "Podpri razvoj");
        wrapped(ui, "Če ti program pomaga, lahko podpreš njegov razvoj.");
        ui.horizontal_wrapped(|ui| {
            for channel in &list {
                match *channel {
                    Channel::Sponsors(url) => self.link(ui, "GitHub Sponsors", url),
                    Channel::Donate(url) => self.link(ui, "Prispevaj prek spleta", url),
                    Channel::Bank(_) => {}
                }
            }
        });
        for channel in list {
            if let Channel::Bank(account) = channel {
                self.bank(ui, account);
            }
        }
    }

    fn bank(&mut self, ui: &mut egui::Ui, account: BankTransfer) {
        theme::card(ui, |ui| {
            ui.label(RichText::new("Nakazilo na račun").font(theme::bold(theme::LABEL)));
            field(ui, "Prejemnik", account.recipient);
            ui.label(theme::muted("IBAN"));
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::Label::new(grouped_iban(account.iban)).selectable(true));
                ui.add_space(8.0);
                let text = if self.copied { "Kopirano" } else { "Kopiraj" };
                if ui.add(theme::button(text)).on_hover_text("Kopira IBAN brez presledkov.").clicked() {
                    ui.ctx().copy_text(compact_iban(account.iban));
                    self.copied = true;
                }
            });
            if let Some(bic) = account.bic {
                field(ui, "BIC", bic);
            }
            field(ui, "Namen", account.purpose);
            // tu pride plačilna koda QR (potrebuje specifikacijo plačilnega QR; kasnejša naloga)
        });
    }

    fn body(&mut self, ui: &mut egui::Ui, (sponsors, donate, bank): Support, updates: Option<(&mut Updates, &mut Config)>) {
        Self::heading(ui);
        ui.add_space(6.0);
        wrapped(ui, "Program za oblikovanje in tiskanje nalepk za kozarce medu. Izvorna koda je prosto dostopna.");
        if let Some((updates, cfg)) = updates {
            updates.section(ui, cfg);
        }

        theme::section_header(ui, "Avtor");
        ui.label(RichText::new(AUTHOR).font(theme::bold(theme::LABEL)));
        ui.horizontal_wrapped(|ui| {
            self.link(ui, "Izvorna koda na GitHubu", SOURCE_URL);
            self.link(ui, "Sporoči napako ali predlog", ISSUES_URL);
        });

        theme::section_header(ui, "Licence");
        wrapped(ui, "Program: Licenca Medene nalepke 1.0.");
        wrapped(ui, "Za male čebelarje je brezplačen; če imaš več kot 40 panjev, ga uporabljaš v podjetju ali bi ga rad prodajal, prej vprašaj avtorja na GitHubu.");
        wrapped(ui, "Pisave: SIL Open Font License 1.1, Special Elite pa Apache License 2.0.");
        wrapped(ui, "Priložene sličice: CC0 (javna last), z Openclipart.");
        ui.add_space(2.0);
        self.link(ui, "Besedilo licence programa", LICENSE_URL);

        self.support(ui, sponsors, donate, bank);
    }

    /// `false`, ko se okno zapre.
    pub fn ui(&mut self, ctx: &egui::Context, updates: &mut Updates, cfg: &mut Config) -> bool {
        self.window(ctx, (SPONSORS_URL, DONATE_URL, BANK), Some((updates, cfg)))
    }

    /// Kot `ui`, z danimi kanali podpore (za preverjanje izpolnjenega okna).
    pub fn show(&mut self, ctx: &egui::Context, support: Support) -> bool {
        self.window(ctx, support, None)
    }

    fn window(&mut self, ctx: &egui::Context, support: Support, updates: Option<(&mut Updates, &mut Config)>) -> bool {
        let mut close = false;
        let closed = theme::modal(ctx, "o-programu", "O programu", 600.0, |ui| {
            let height = (ctx.screen_rect().height() - 224.0).max(200.0);
            theme::dialog_scroll(ui, height, |ui| self.body(ui, support, updates));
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

fn field(ui: &mut egui::Ui, name: &str, value: &str) {
    ui.label(theme::muted(name));
    ui.add(egui::Label::new(value).selectable(true).wrap());
}

fn wrapped(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(text).wrap());
}
