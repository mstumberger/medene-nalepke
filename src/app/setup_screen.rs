//! Začetni vodnik čez celo okno: čebelar, tiskalnik in pola.
use super::session::Session;
use super::start::{filter_sheets, sheet_row};
use super::{profiles, theme};
use crate::print;
use crate::setup::{Setup, Step};
use eframe::egui::{self, RichText};
use std::sync::mpsc::{channel, Receiver};

const WIDTH: f32 = 720.0;

type Found = (Result<Vec<String>, String>, Option<String>);

pub struct SetupScreen {
    setup: Setup,
    query: String,
    printers: Option<Result<Vec<String>, String>>,
    waiting: Option<Receiver<Found>>,
}

fn text(ui: &mut egui::Ui, s: &str) {
    ui.add(egui::Label::new(RichText::new(s).size(18.0)).wrap());
}

impl SetupScreen {
    pub fn new(ctx: &egui::Context, s: &Session) -> SetupScreen {
        let mut screen = SetupScreen { setup: Setup::new(&s.cfg), query: String::new(), printers: None, waiting: None };
        screen.find_printers(ctx);
        screen
    }

    fn find_printers(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // napaka pri pošiljanju pomeni, da je vodnik že zaprt
            let _ = tx.send((print::list_printers(), print::default_printer()));
            ctx.request_repaint();
        });
        self.waiting = Some(rx);
    }

    /// `false`, ko je vodnik končan ali preskočen.
    pub fn ui(&mut self, ctx: &egui::Context, s: &mut Session) -> bool {
        if let Some((list, default)) = self.waiting.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.waiting = None;
            if let Ok(list) = &list {
                if !list.contains(&self.setup.printer) {
                    self.setup.printer = default.filter(|d| list.contains(d)).or(list.first().cloned()).unwrap_or_default();
                }
            }
            self.printers = Some(list);
        }
        let mut stays = true;
        egui::TopBottomPanel::bottom("vodnik-gumbi").frame(egui::Frame::new().fill(theme::CARD_BG.get()).inner_margin(14.0)).show(ctx, |ui| {
            if let Some(e) = &self.setup.error {
                ui.vertical_centered(|ui| ui.label(RichText::new(e).color(theme::RED).size(18.0)));
                ui.add_space(6.0);
            }
            let side = ((ui.available_width() - WIDTH) / 2.0).max(0.0);
            ui.horizontal(|ui| {
                ui.add_space(side);
                if self.setup.step != Step::Welcome && ui.add(theme::button("Nazaj")).on_hover_text("Na prejšnji korak. Vpisani podatki ostanejo.").clicked() {
                    self.setup.back();
                }
                if self.setup.step != Step::Done && ui.add(theme::button("Preskoči")).on_hover_text("Podatke lahko vpišeš tudi pozneje.").clicked() {
                    self.setup.skip(&mut s.cfg);
                    stays = false;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(side);
                    let label = match self.setup.step {
                        Step::Welcome => "Začni",
                        Step::Done => "Izberi nalepko",
                        _ => "Naprej",
                    };
                    if ui.add(theme::primary_button(label).min_size(egui::vec2(180.0, 46.0))).clicked() && self.setup.next(&mut s.cfg) {
                        stays = false;
                    }
                });
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let side = ((ui.available_width() - WIDTH) / 2.0).max(0.0);
                ui.horizontal_top(|ui| {
                    ui.add_space(side);
                    ui.vertical(|ui| {
                        ui.set_width(WIDTH.min(ui.available_width()));
                        self.step_ui(ui, s);
                    });
                });
            });
        });
        stays
    }

    fn step_ui(&mut self, ui: &mut egui::Ui, s: &mut Session) {
        ui.add_space(28.0);
        let title = match self.setup.step {
            Step::Welcome => "Pozdrav!",
            Step::Beekeeper => "1 od 2: Podatki o čebelarju",
            Step::Printer => "2 od 2: Tiskalnik in pola z nalepkami",
            Step::Done => "Vse je pripravljeno",
        };
        ui.label(RichText::new(title).font(theme::bold(30.0)));
        ui.add_space(10.0);
        match self.setup.step {
            Step::Welcome => {
                text(ui, "S tem programom narediš in natisneš nalepke za kozarce medu.");
                text(ui, "Najprej te vprašam za ime in naslov, ker morata biti na vsaki nalepki, nato še za tiskalnik. Podatke vpišeš samo enkrat in jih lahko pozneje kadar koli spremeniš.");
                ui.add_space(8.0);
                text(ui, "Vse ostane na tvojem računalniku.");
            }
            Step::Beekeeper => {
                theme::card_frame(false).inner_margin(18.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let before = self.setup.profile.clone();
                    if let Some(e) = profiles::form(ui, &s.store, &mut self.setup.profile) {
                        self.setup.error = Some(e);
                    } else if self.setup.profile != before {
                        // opozorilo izgine, ko uporabnik začne popravljati
                        self.setup.error = None;
                    }
                });
                ui.add_space(6.0);
                ui.label(theme::muted("Če nalepke delaš še za koga, ga pozneje dodaš v meniju »Več« - »Čebelarji...«."));
            }
            Step::Printer => self.printer_ui(ui, s),
            Step::Done => {
                text(ui, "Zdaj izberi nalepko, vpiši vrsto medu in natisni.");
                ui.add_space(8.0);
                if self.setup.printer.is_empty() {
                    text(ui, "Tiskalnik lahko izbereš pozneje. Do takrat nalepke shraniš kot PDF.");
                } else {
                    text(ui, "Pred prvim tiskom na nalepke ti bo program ponudil preizkusno stran na navadnem papirju.");
                }
                text(ui, "Če se kje zatakne, klikni »Pomoč« zgoraj desno.");
            }
        }
    }

    fn printer_ui(&mut self, ui: &mut egui::Ui, s: &Session) {
        let ctx = ui.ctx().clone();
        ui.label(RichText::new("Tiskalnik").font(theme::bold(21.0)));
        match &self.printers {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Iščem tiskalnike...");
                });
            }
            Some(Ok(list)) if !list.is_empty() => {
                for p in list {
                    ui.radio_value(&mut self.setup.printer, p.clone(), RichText::new(p).size(18.0));
                }
                ui.radio_value(&mut self.setup.printer, String::new(), RichText::new("Brez tiskalnika, nalepke shranim kot PDF").size(18.0));
            }
            Some(_) => {
                ui.add(egui::Label::new(RichText::new("Noben tiskalnik ni najden. Prižgi ga in klikni »Poišči znova« ali pa nadaljuj brez njega.").color(theme::ORANGE)).wrap());
            }
        }
        if ui.add_enabled(self.waiting.is_none(), theme::button("Poišči znova")).on_hover_text("Še enkrat pogleda, kateri tiskalniki so priključeni.").clicked() {
            self.printers = None;
            self.find_printers(&ctx);
        }
        ui.add_space(12.0);
        ui.label(RichText::new("Pola z nalepkami").font(theme::bold(21.0)));
        ui.add(egui::Label::new("Oznaka je natisnjena na škatli ali na robu pole, npr. L7104REV. Če je še nimaš, pusti izbrano; pozneje jo lahko zamenjaš.").wrap());
        ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .hint_text("Išči po oznaki ali velikosti, npr. L7160 ali 60")
                .desired_width(f32::INFINITY)
                .margin(egui::vec2(8.0, 8.0)),
        );
        theme::card_frame(false).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("pole-vodnik").max_height(240.0).auto_shrink([false, false]).show(ui, |ui| {
                let found = filter_sheets(&s.sheets, &self.query);
                if found.is_empty() {
                    ui.label("Nobena pola se ne ujema. Polo po meri dodaš pozneje na zaslonu »Natisni«.");
                }
                let chosen = |i: &usize| s.sheets[*i].id != self.setup.sheet;
                let mut found = found;
                // izbrana je na vrhu, da se vidi brez drsenja
                found.sort_by_key(chosen);
                for i in found {
                    let x = &s.sheets[i];
                    if sheet_row(ui, x, x.id == self.setup.sheet).clicked() {
                        self.setup.sheet = x.id.clone();
                    }
                }
            });
        });
    }
}
