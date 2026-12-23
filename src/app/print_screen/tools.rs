//! Okna za polnjenje (število, serija, CSV), dnevnik tiska in čarovnika za kalibracijo.
use super::dialogs::{millimetres, room, Dialog};
use super::state::{Series, SeriesField, AUTO_SHEET};
use super::{labels_phrase, theme, App};
use crate::app::batch_form;
use crate::data::{csv, log, series};
use crate::sheet::{self, Calibration, SlotContent};
use eframe::egui::{self, RichText};

pub struct CsvDialog {
    table: csv::Table,
    mapping: csv::Mapping,
}

pub struct Wizard {
    /// kalibracija, s katero je natisnjena testna stran
    printed: Calibration,
    /// `true`: napake v štirih vogalih namesto središč prve in zadnje nalepke
    corners: bool,
    centres: [(f64, f64); 2],
    errors: [(f64, f64); 4],
}

fn line(c: &Calibration) -> String {
    let f = |v: f64| format!("{v:.2}").replace('.', ",");
    format!("levo {}, zgoraj {}, korak {} x {} mm", f(c.left), f(c.top), f(c.pitch_x), f(c.pitch_y))
}

impl App {
    pub(super) fn open_wizard(&mut self) -> Dialog {
        let sheet = self.state.sheet();
        let printed = self.state.calibration();
        let centres = sheet.centres(&printed);
        let first = centres.first().copied().unwrap_or_default();
        let last = centres.last().copied().unwrap_or_default();
        Dialog::Wizard(Box::new(Wizard { printed, corners: false, centres: [first, last], errors: [(0.0, 0.0); 4] }))
    }

    pub(super) fn wizard_dialog(&mut self, ctx: &egui::Context, mut w: Box<Wizard>) -> Option<Dialog> {
        let sheet = self.state.sheet();
        let (mut apply, mut test, mut cancel) = (false, false, false);
        let result = if w.corners {
            sheet::wizard_from_errors(&sheet, &w.printed, w.errors)
        } else {
            sheet::wizard_from_centres(&sheet, &w.printed, w.centres[0], w.centres[1])
        };
        cancel |= theme::modal(ctx, "carovnik", "Čarovnik za kalibracijo", 560.0, |ui| {
            egui::ScrollArea::vertical().max_height(room(ctx, 200.0)).show(ui, |ui| {
                ui.add(egui::Label::new("Natisni preizkusno stran na navaden papir v velikosti 100 % in jo izmeri.").wrap());
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut w.corners, false, "Središči prve in zadnje nalepke");
                    ui.selectable_value(&mut w.corners, true, "Napake v štirih vogalih");
                });
                egui::Grid::new("meritve").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                    if w.corners {
                        let names = ["Levo zgoraj", "Desno zgoraj", "Levo spodaj", "Desno spodaj"];
                        for (name, e) in names.iter().zip(&mut w.errors) {
                            millimetres(ui, &format!("{name}: preveč desno"), &mut e.0, -20.0..=20.0);
                            millimetres(ui, &format!("{name}: prenizko"), &mut e.1, -20.0..=20.0);
                        }
                    } else {
                        let names = ["Prvi križec (levo zgoraj)", "Zadnji križec (desno spodaj)"];
                        for (name, c) in names.iter().zip(&mut w.centres) {
                            millimetres(ui, &format!("{name}: od levega roba"), &mut c.0, 0.0..=sheet.page_w);
                            millimetres(ui, &format!("{name}: od zgornjega roba"), &mut c.1, 0.0..=sheet.page_h);
                        }
                    }
                });
                if w.corners {
                    ui.add(egui::Label::new(theme::muted("Če je natis preveč levo ali previsoko, vpiši število z minusom.")).wrap());
                }
                ui.add_space(8.0);
                ui.add(egui::Label::new(format!("Prej: {}", line(&w.printed))).wrap());
                match &result {
                    Ok(new) => ui.add(egui::Label::new(RichText::new(format!("Potem: {}", line(new))).strong()).wrap()),
                    Err(e) => ui.add(egui::Label::new(RichText::new(e).color(theme::RED)).wrap()),
                };
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                apply = ui.add_enabled(result.is_ok(), theme::primary_button("Uporabi")).clicked();
                test = ui.add(theme::button("Preizkusna stran...")).on_hover_text("Natisne obrise nalepk za merjenje.").clicked();
                cancel = ui.add(theme::button("Zapri")).clicked();
            });
        });
        if apply {
            if let Ok(new) = result {
                self.state.set_calibration(new);
            }
            return None;
        }
        if test {
            return Some(Dialog::TestPage);
        }
        (!cancel).then_some(Dialog::Wizard(w))
    }

    pub(super) fn can_calibrate(&self) -> bool {
        self.state.sheet().id != AUTO_SHEET
    }

    pub(super) fn fill_count_dialog(&mut self, ctx: &egui::Context, mut count: usize, mut skip: usize) -> Option<Dialog> {
        let (mut ok, mut cancel) = (false, false);
        cancel |= theme::modal(ctx, "stevilo", "Zapolni določeno število", 460.0, |ui| {
            ui.add(egui::Label::new("Trenutna vsebina gre na prazna mesta od te strani naprej; po potrebi se dodajo strani.").wrap());
            ui.horizontal(|ui| {
                ui.label("Število nalepk");
                ui.add(egui::DragValue::new(&mut count).range(1..=csv::MAX_LABELS).speed(0.5));
            });
            let f = &self.state.cfg.fields;
            if let Some(n) = batch_form::calculator(ui, count, &f.quantity, f.product.group(), csv::MAX_LABELS, &mut self.amount) {
                count = n;
            }
            ui.horizontal(|ui| {
                ui.label("Preskoči prvih mest");
                ui.add(egui::DragValue::new(&mut skip).range(0..=self.state.capacity() - 1).speed(0.1)).on_hover_text("Koliko nalepk na začetku te strani je že porabljenih.");
            });
            ui.horizontal(|ui| {
                ok = ui.add(theme::primary_button("Zapolni")).clicked();
                cancel = ui.add(theme::button("Prekliči")).clicked();
            });
        });
        if ok {
            let content = self.state.current_content();
            self.place_labels(skip, &[(content, count)], Vec::new());
            return None;
        }
        (!cancel).then_some(Dialog::FillCount { count, skip })
    }

    /// Postavi nalepke in pove, česa ni šlo.
    fn place_labels(&mut self, skip: usize, items: &[(SlotContent, usize)], mut notes: Vec<String>) {
        let (placed, wanted) = self.state.place_after(skip, items);
        if placed < wanted {
            notes.insert(0, format!("Zmanjkalo je strani: postavljenih je {placed} od {wanted} nalepk."));
        }
        if !notes.is_empty() {
            let more = notes.len().saturating_sub(12);
            notes.truncate(12);
            if more > 0 {
                notes.push(format!("... in še {more}."));
            }
            self.message("Polnjenje", format!("Postavljeno: {}.\n{}", labels_phrase(placed), notes.join("\n")));
        }
    }

    pub(super) fn open_series(&self) -> Dialog {
        let range = self.state.page_range();
        let start = self.state.selected.iter().next().copied().unwrap_or(range.start);
        let count = match self.state.selected.len() {
            0 | 1 => range.end.saturating_sub(start),
            n => n,
        };
        let series = Series { field: SeriesField::Lot, start, count: count.max(1), step: 1, per_page: false };
        Dialog::Series { series, error: None }
    }

    pub(super) fn series_dialog(&mut self, ctx: &egui::Context, mut sr: Series, mut error: Option<String>) -> Option<Dialog> {
        let (mut ok, mut cancel) = (false, false);
        let start_name = self.state.slot_name(sr.start);
        cancel |= theme::modal(ctx, "serija", "Serija", 500.0, |ui| {
            ui.add(egui::Label::new("Trenutna vsebina na zaporednih mestih, številka v izbranem polju narašča.").wrap());
            egui::Grid::new("serija-polja").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                ui.label("Polje");
                egui::ComboBox::from_id_salt("serija-polje").selected_text(sr.field.label()).show_ui(ui, |ui| {
                    for f in SeriesField::ALL {
                        ui.selectable_value(&mut sr.field, f, f.label());
                    }
                });
                ui.end_row();
                ui.label("Od");
                ui.label(&start_name);
                ui.end_row();
                ui.label("Število nalepk");
                ui.add(egui::DragValue::new(&mut sr.count).range(1..=csv::MAX_LABELS).speed(0.5));
                ui.end_row();
                ui.label("Korak");
                ui.add(egui::DragValue::new(&mut sr.step).range(1..=1000).speed(0.1));
                ui.end_row();
            });
            ui.checkbox(&mut sr.per_page, "Ista številka po celi strani, naslednja stran naprej");
            let mut fields = self.state.cfg.fields.clone();
            let first = sr.field.get(&mut fields).clone();
            let example = match series::increment(&first, u64::from(sr.step)) {
                Some(next) => format!("Prva: {first}, naslednja: {next}"),
                None => format!("V polju ni številke: »{first}«"),
            };
            ui.add(egui::Label::new(theme::muted(example)).wrap());
            if let Some(e) = &error {
                ui.add(egui::Label::new(RichText::new(e).color(theme::RED)).wrap());
            }
            ui.horizontal(|ui| {
                ok = ui.add(theme::primary_button("Zapolni")).clicked();
                cancel = ui.add(theme::button("Prekliči")).clicked();
            });
        });
        if ok {
            let content = self.state.current_content();
            match self.state.fill_series(content, sr) {
                Ok(placed) => {
                    if placed < sr.count {
                        self.message("Serija", format!("Zmanjkalo je strani: postavljenih je {placed} od {}.", sr.count));
                    }
                    return None;
                }
                Err(e) => error = Some(e),
            }
        }
        (!cancel).then_some(Dialog::Series { series: sr, error })
    }

    pub(super) fn open_csv(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Uvoz CSV")
            .add_filter("CSV", &["csv", "CSV", "txt"])
            .pick_file()
        else {
            return;
        };
        let table = crate::config::read_limited(&path, csv::MAX_BYTES)
            .map_err(|_| "Datoteke ni mogoče prebrati ali je prevelika (največ 1 MB).".to_string())
            .and_then(|b| csv::parse(&b));
        match table {
            Ok(table) => {
                let mapping = csv::guess_mapping(&table.header);
                self.dialog = Some(Dialog::Csv(Box::new(CsvDialog { table, mapping })));
            }
            Err(e) => self.message("Uvoz CSV", e),
        }
    }

    pub(super) fn csv_dialog(&mut self, ctx: &egui::Context, mut d: Box<CsvDialog>) -> Option<Dialog> {
        let (mut ok, mut cancel) = (false, false);
        let (labels, errors) = csv::labels(&d.table, &d.mapping, &self.state.cfg.fields);
        let total: usize = labels.iter().map(|(_, n)| n).sum();
        cancel |= theme::modal(ctx, "csv", "Uvoz CSV", 560.0, |ui| {
            egui::ScrollArea::vertical().max_height(room(ctx, 220.0)).show(ui, |ui| {
                ui.add(egui::Label::new("Ena vrstica je ena nalepka (ali toliko, kot pravi število). Prazna celica ali nepovezano polje vzame trenutno vsebino.").wrap());
                egui::Grid::new("csv-stolpci").num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
                    for target in csv::Target::ALL {
                        ui.label(target.label());
                        let now = d.mapping.iter().find(|m| m.0 == target).map(|m| m.1);
                        let mut chosen = now;
                        let text = chosen.and_then(|i| d.table.header.get(i)).map_or("-", String::as_str);
                        egui::ComboBox::from_id_salt(target.label()).width(220.0).selected_text(text).show_ui(ui, |ui| {
                            ui.selectable_value(&mut chosen, None, "-");
                            for (i, h) in d.table.header.iter().enumerate() {
                                ui.selectable_value(&mut chosen, Some(i), h);
                            }
                        });
                        if chosen != now {
                            d.mapping.retain(|m| m.0 != target);
                            d.mapping.extend(chosen.map(|i| (target, i)));
                        }
                        ui.end_row();
                    }
                });
                for e in errors.iter().take(20) {
                    ui.add(egui::Label::new(RichText::new(e).color(theme::RED).size(15.0)).wrap());
                }
                if errors.len() > 20 {
                    ui.label(format!("... in še {} napak.", errors.len() - 20));
                }
            });
            ui.label(format!("Uvozi se {}; preskočenih vrstic: {}.", labels_phrase(total), errors.len()));
            ui.horizontal(|ui| {
                ok = ui.add_enabled(total > 0, theme::primary_button("Uvozi")).clicked();
                cancel = ui.add(theme::button("Prekliči")).clicked();
            });
        });
        if ok {
            let base = self.state.current_content();
            let items: Vec<(SlotContent, usize)> =
                labels.into_iter().map(|(fields, n)| (SlotContent { fields, ..base.clone() }, n)).collect();
            self.place_labels(0, &items, errors);
            return None;
        }
        (!cancel).then_some(Dialog::Csv(d))
    }

    pub(super) fn open_log(&self) -> Dialog {
        Dialog::Log { entries: log::load(self.state.store.dir()), query: String::new() }
    }

    pub(super) fn log_dialog(&mut self, ctx: &egui::Context, entries: Vec<log::Entry>, mut query: String) -> Option<Dialog> {
        let (mut export, mut cancel) = (false, false);
        cancel |= theme::modal(ctx, "dnevnik", "Dnevnik tiska", 720.0, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut query)
                    .hint_text("Išči po lotu, datumu, vrsti, tiskalniku ...")
                    .desired_width(f32::INFINITY),
            );
            let found = log::search(&entries, &query);
            egui::ScrollArea::vertical().max_height(room(ctx, 240.0)).auto_shrink([false, false]).show(ui, |ui| {
                if found.is_empty() {
                    ui.label(if entries.is_empty() { "Dnevnik je še prazen." } else { "Noben zapis se ne ujema." });
                }
                for e in found.iter().take(200) {
                    ui.separator();
                    let head = format!("{}  {}  {}  ({})", e.time, e.output, e.target, e.sheet);
                    ui.add(egui::Label::new(RichText::new(head).strong()).wrap());
                    for r in &e.row {
                        let text = format!(
                            "{} x {} {}, {}, do {} - {}",
                            r.count, r.kind, r.quantity, r.lot, r.best_before, r.design
                        );
                        ui.add(egui::Label::new(text).wrap());
                    }
                }
            });
            ui.horizontal(|ui| {
                export = ui.add_enabled(!found.is_empty(), theme::button("Izvozi CSV...")).on_hover_text("Shrani dnevnik v datoteko za razpredelnico.").clicked();
                cancel = ui.add(theme::button("Zapri")).clicked();
            });
        });
        if export {
            let text = log::to_csv(&log::search(&entries, &query));
            if let Some(path) =
                rfd::FileDialog::new().set_title("Shrani dnevnik").add_filter("CSV", &["csv"]).set_file_name("dnevnik.csv").save_file()
            {
                match std::fs::write(&path, text) {
                    Ok(()) => self.message("Dnevnik tiska", "Dnevnik je shranjen."),
                    Err(_) => self.message("Dnevnik tiska", "Datoteke ni mogoče zapisati."),
                }
            }
        }
        (!cancel).then_some(Dialog::Log { entries, query })
    }
}
