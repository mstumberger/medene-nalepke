//! Začetni vodnik čez celo okno: čebelar, tiskalnik in pola.
use super::session::Session;
use super::start::{filter_sheets, sheet_row};
use super::{
    profiles,
    theme::{self, Tone},
};
use crate::print;
use crate::setup::{Setup, Step};
use eframe::egui::{self, RichText};
use std::sync::mpsc::{channel, Receiver};

const WIDTH: f32 = 760.0;

type Found = (Result<Vec<String>, String>, Option<String>);

pub struct SetupScreen {
    setup: Setup,
    query: String,
    printers: Option<Result<Vec<String>, String>>,
    waiting: Option<Receiver<Found>>,
    /// po neuspelem »Naprej« gre kazalec v manjkajoče polje
    focus_missing: bool,
}

fn text(ui: &mut egui::Ui, s: &str) {
    ui.add(egui::Label::new(RichText::new(s).size(theme::LABEL)).wrap());
}

impl SetupScreen {
    pub fn new(ctx: &egui::Context, s: &Session) -> SetupScreen {
        let mut screen = SetupScreen { setup: Setup::new(&s.cfg), query: String::new(), printers: None, waiting: None, focus_missing: false };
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
                if !self.setup.no_printer && !list.contains(&self.setup.printer) {
                    self.setup.printer = default.filter(|d| list.contains(d)).or(list.first().cloned()).unwrap_or_default();
                }
            }
            self.printers = Some(list);
        }
        let mut stays = true;
        egui::TopBottomPanel::bottom("vodnik-gumbi").frame(theme::footer_frame()).show(ctx, |ui| {
            if let Some(e) = &self.setup.error {
                let side = ((ui.available_width() - WIDTH) / 2.0).max(0.0);
                ui.horizontal(|ui| {
                    ui.add_space(side);
                    ui.vertical(|ui| {
                        ui.set_width(WIDTH.min(ui.available_width()));
                        theme::notice(ui, Tone::Error, e);
                    });
                });
                ui.add_space(4.0);
            }
            let side = ((ui.available_width() - WIDTH) / 2.0).max(0.0);
            ui.horizontal(|ui| {
                ui.add_space(side);
                if self.setup.step != Step::Welcome && ui.add(theme::button("Nazaj")).on_hover_text("Na prejšnji korak. Vpisani podatki ostanejo.").clicked() {
                    self.setup.back();
                }
                if self.setup.step != Step::Done && ui.add(theme::quiet_button("Preskoči")).on_hover_text("Podatke lahko vpišeš tudi pozneje.").clicked() {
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
                    if ui.add(theme::primary_button(label).min_size(egui::vec2(180.0, 46.0))).clicked() {
                        if self.setup.next(&mut s.cfg) {
                            stays = false;
                        }
                        self.focus_missing = self.setup.error.is_some();
                    }
                });
            });
        });
        self.head(ctx);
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

    /// Temen vrh z znakom in koraki vodnika.
    fn head(&self, ctx: &egui::Context) {
        let frame = egui::Frame::new().fill(theme::Token::Header.get()).inner_margin(egui::Margin::symmetric(16, 10));
        egui::TopBottomPanel::top("vodnik-vrh").frame(frame).show_separator_line(false).show(ctx, |ui| {
            let area = ui.max_rect().expand2(egui::vec2(16.0, 10.0));
            theme::art::honeycomb(ui.painter(), egui::Rect::from_min_max(egui::pos2(area.center().x, area.top()), egui::pos2(area.right(), area.top() + 64.0)), 17.0, theme::Token::HeaderRaised.get());
            ui.horizontal(|ui| {
                let (logo, _) = ui.allocate_exact_size(egui::vec2(40.0, 44.0), egui::Sense::hover());
                theme::art::mark(ui.painter(), logo.center(), 18.0);
                ui.label(RichText::new("Medene nalepke").font(theme::display(25.0)).color(theme::Token::OnHeader));
                let here = match self.setup.step {
                    Step::Welcome => 0,
                    Step::Beekeeper => 1,
                    Step::Printer => 2,
                    Step::Done => 3,
                };
                // celice povedo, kje v vodniku je uporabnik
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (dots, _) = ui.allocate_exact_size(egui::vec2(4.0 * 26.0, 40.0), egui::Sense::hover());
                    for i in 0..4 {
                        let (fill, edge) = if i <= here { (theme::PRIMARY, theme::Token::PrimaryHover) } else { (theme::Token::HeaderRaised, theme::Token::HeaderLine) };
                        let at = egui::pos2(dots.left() + 13.0 + 26.0 * i as f32, dots.center().y);
                        theme::art::cell(ui.painter(), at, if i == here { 11.0 } else { 8.0 }, fill, egui::Stroke::new(1.5_f32, edge));
                    }
                    ui.label(RichText::new(format!("Korak {} od 4", here + 1)).size(theme::BODY).color(theme::Token::OnHeaderMuted));
                });
            });
        });
    }

    /// Uvod in konec: besedilo levo, narisan kozarec desno.
    fn with_jar(ui: &mut egui::Ui, title: &str, blank: bool, body: impl FnOnce(&mut egui::Ui)) {
        // nekoliko nad sredino okna
        ui.add_space(((ui.ctx().screen_rect().height() - 520.0) * 0.4).max(20.0));
        let frame = theme::card_frame(false).inner_margin(28.0).shadow(theme::lift_shadow(0.3));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width() - 244.0);
                    ui.label(RichText::new(title).font(theme::display(38.0)));
                    ui.add_space(8.0);
                    body(ui);
                });
                // skupaj z razmikom med stolpcema 24 px do celice s kozarcem
                ui.add_space(14.0);
                let (area, _) = ui.allocate_exact_size(egui::vec2(220.0, 270.0), egui::Sense::hover());
                theme::art::cell(ui.painter(), area.center(), 128.0, theme::ACCENT_SOFT, egui::Stroke::NONE);
                theme::art::jar(ui.painter(), area.shrink2(egui::vec2(30.0, 30.0)), blank);
            });
        });
    }

    fn step_ui(&mut self, ui: &mut egui::Ui, s: &mut Session) {
        let title = match self.setup.step {
            Step::Welcome => "Pozdrav!",
            Step::Beekeeper => "Podatki o čebelarju",
            Step::Printer => "Tiskalnik in pola z nalepkami",
            Step::Done => "Vse je pripravljeno",
        };
        if matches!(self.setup.step, Step::Beekeeper | Step::Printer) {
            ui.add_space(16.0);
            theme::title(ui, title);
            ui.add_space(6.0);
        }
        match self.setup.step {
            Step::Welcome => Self::with_jar(ui, title, true, |ui| {
                text(ui, "S tem programom narediš in natisneš nalepke za kozarce medu.");
                text(ui, "Najprej te vprašam za ime in naslov, ker morata biti na vsaki nalepki, nato še za tiskalnik. Podatke vpišeš samo enkrat in jih lahko pozneje kadar koli spremeniš.");
                ui.add_space(8.0);
                theme::notice(ui, Tone::Good, "Vse ostane na tvojem računalniku.");
            }),
            Step::Beekeeper => {
                theme::card_frame(false).inner_margin(18.0).shadow(theme::lift_shadow(0.0)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let before = self.setup.profile.clone();
                    let mark = self.setup.error.is_some().then(|| std::mem::take(&mut self.focus_missing));
                    if let Some(e) = profiles::form(ui, &s.store, &mut self.setup.profile, mark) {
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
                let printer = !self.setup.printer.is_empty();
                Self::with_jar(ui, title, false, |ui| {
                    text(ui, "Zdaj izberi nalepko, vpiši vrsto medu in natisni.");
                    ui.add_space(8.0);
                    text(
                        ui,
                        if printer {
                            "Pred prvim tiskom na nalepke ti bo program ponudil preizkusno stran na navadnem papirju."
                        } else {
                            "Tiskalnik lahko izbereš pozneje. Do takrat nalepke shraniš kot PDF."
                        },
                    );
                    text(ui, "Če se kje zatakne, klikni »Pomoč« zgoraj desno.");
                });
            }
        }
    }

    fn printer_ui(&mut self, ui: &mut egui::Ui, s: &Session) {
        let ctx = ui.ctx().clone();
        theme::card(ui, |ui| {
            ui.label(RichText::new("Tiskalnik").font(theme::display(theme::SECTION)));
            match &self.printers {
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Iščem tiskalnike...");
                    });
                }
                Some(Ok(list)) if !list.is_empty() => {
                    for p in list {
                        if ui.radio_value(&mut self.setup.printer, p.clone(), RichText::new(p).size(theme::LABEL)).clicked() {
                            self.setup.no_printer = false;
                        }
                    }
                    if ui.radio_value(&mut self.setup.printer, String::new(), RichText::new("Brez tiskalnika, nalepke shranim kot PDF").size(theme::LABEL)).clicked() {
                        self.setup.no_printer = true;
                    }
                }
                Some(_) => {
                    theme::notice(ui, Tone::Warn, "Noben tiskalnik ni najden. Prižgi ga in klikni »Poišči znova« ali pa nadaljuj brez njega.");
                }
            }
            if ui.add_enabled(self.waiting.is_none(), theme::button("Poišči znova")).on_hover_text("Še enkrat pogleda, kateri tiskalniki so priključeni.").clicked() {
                self.printers = None;
                self.find_printers(&ctx);
            }
        });
        theme::card(ui, |ui| {
            ui.label(RichText::new("Pola z nalepkami").font(theme::display(theme::SECTION)));
            ui.add(egui::Label::new("Oznaka je natisnjena na škatli ali na robu pole, npr. L7104REV. Če je še nimaš, pusti izbrano; pozneje jo lahko zamenjaš.").wrap());
            theme::search(ui, &mut self.query, "Išči po oznaki ali velikosti, npr. L7160 ali 60", f32::INFINITY);
            ui.add_space(4.0);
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
