//! Nastavitve tiskalnika iz CUPS (Linux in macOS): branje v ozadju in gradniki zanje.
use super::dialogs::{room, Dialog};
use super::{theme, App};
use crate::print::options::{self, PrinterOption, Role};
use crate::print;
use eframe::egui::{self, RichText};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

const DEFAULT: &str = "Privzeto tiskalnika";

/// Nastavitve enega tiskalnika: še se berejo ali so prebrane.
pub(super) enum Loaded {
    Loading(Receiver<Vec<PrinterOption>>),
    Ready(Vec<PrinterOption>),
}

/// Slovensko ime vrednosti; če bi dve dobili enako, se doda še ime tiskalnika.
fn shown(option: &PrinterOption, value: &str) -> String {
    let label = options::value_label(value);
    let twice = option.choices.iter().filter(|c| options::value_label(c) == label).count() > 1;
    if twice {
        format!("{label} ({value})")
    } else {
        label
    }
}

impl App {
    /// Enkrat na sliko: za izbrani tiskalnik prebere nastavitve (samo ob menjavi) in pobere izpis.
    pub(super) fn poll_options(&mut self, ctx: &egui::Context) {
        if !print::HAS_PRINTER_OPTIONS || !self.printer_ready() {
            return;
        }
        let printer = &self.state.cfg.printer;
        match &self.printer_options {
            Some((name, Loaded::Loading(rx))) if name == printer => {
                let list = match rx.try_recv() {
                    Ok(list) => list,
                    Err(TryRecvError::Empty) => return,
                    Err(TryRecvError::Disconnected) => Vec::new(),
                };
                let printer = printer.clone();
                // prazen seznam je lahko le trenutna napaka, zato takrat izbire ostanejo
                if !list.is_empty() {
                    self.state.cfg.drop_stale_options(&printer, &list);
                }
                self.printer_options = Some((printer, Loaded::Ready(list)));
            }
            Some((name, _)) if name == printer => {}
            _ => {
                let (tx, rx) = channel();
                let (ctx, name) = (ctx.clone(), printer.clone());
                self.printer_options = Some((name.clone(), Loaded::Loading(rx)));
                std::thread::spawn(move || {
                    // napaka pri pošiljanju pomeni, da je izbran že drug tiskalnik
                    let _ = tx.send(print::printer_options(&name));
                    ctx.request_repaint();
                });
            }
        }
    }

    /// Gradniki za nastavitve izbranega tiskalnika; `id` loči ploščo od okna.
    pub(super) fn printer_options_ui(&mut self, ui: &mut egui::Ui, id: &str) {
        if !self.printer_ready() {
            ui.label(theme::muted("Tiskalnik ni izbran."));
            return;
        }
        let printer = self.state.cfg.printer.clone();
        let list = match &self.printer_options {
            Some((name, Loaded::Ready(list))) if *name == printer => list.clone(),
            _ => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(theme::muted("Berem nastavitve tiskalnika..."));
                });
                return;
            }
        };
        if list.is_empty() {
            ui.add(egui::Label::new("Ta tiskalnik ne ponuja dodatnih nastavitev.").wrap());
            return;
        }
        let (main, other) = options::split(&list);
        for (role, option) in main {
            self.option_picker(ui, id, &printer, role.label(), option);
            if role == Role::Borderless {
                ui.add(egui::Label::new(theme::muted("Brez robov lahko tiskalnik sliko poveča. Po spremembi natisni preizkusno stran.")).wrap());
            }
        }
        if !other.is_empty() {
            ui.add_space(6.0);
            egui::CollapsingHeader::new("Vse možnosti tiskalnika").id_salt((id, "vse-moznosti")).show(ui, |ui| {
                for option in other {
                    self.option_picker(ui, id, &printer, &option.label, option);
                }
            });
        }
        ui.add_space(6.0);
        ui.add(egui::Label::new(theme::muted("Velikosti papirja in merila tu ni: določi ju program po izbrani poli, da nalepke ostanejo na mestu.")).wrap());
    }

    fn option_picker(&mut self, ui: &mut egui::Ui, id: &str, printer: &str, label: &str, option: &PrinterOption) {
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new(label)).wrap());
        let current = self.state.cfg.printer_option(printer, &option.key).filter(|v| option.choices.contains(v));
        let mut chosen = current.clone();
        let text = chosen.as_deref().map_or_else(|| DEFAULT.to_string(), |v| shown(option, v));
        let combo = theme::combo((id, "moznost", &option.key)).width(ui.available_width() - 8.0).truncate().selected_text(text);
        let response = combo.show_ui(ui, |ui| {
            ui.selectable_value(&mut chosen, None, DEFAULT);
            for value in &option.choices {
                ui.selectable_value(&mut chosen, Some(value.clone()), shown(option, value));
            }
        });
        if let Some(default) = &option.default {
            response.response.on_hover_text(format!("{DEFAULT}: {}", shown(option, default)));
        }
        if chosen != current {
            self.state.cfg.set_printer_option(printer, &option.key, chosen);
        }
    }

    pub(super) fn printer_options_dialog(&mut self, ctx: &egui::Context) -> Option<Dialog> {
        let mut ok = false;
        let closed = theme::modal(ctx, "nastavitve-tiskalnika", "Nastavitve tiskalnika", 460.0, |ui| {
            if self.printer_ready() {
                ui.add(egui::Label::new(theme::muted(&self.state.cfg.printer)).wrap());
            }
            egui::ScrollArea::vertical().max_height(room(ctx, 230.0)).show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 12.0);
                self.printer_options_ui(ui, "okno");
            });
            ui.add_space(8.0);
            theme::actions(ui, |ui| ok = ui.add(theme::primary_button("V redu")).clicked());
        });
        (!ok && !closed).then_some(Dialog::PrinterOptions)
    }
}
