//! Okna nad zaslonom: sporočila, tisk, kalibracija, izbira in pola po meri, vsebine.
use super::state::{Series, AUTO_SHEET, MAX_OFFSET_MM};
use super::tools::{CsvDialog, Wizard};
use crate::app::product_form::Needs;
use super::{labels_phrase, theme, App, JobKind, Sent};
use crate::config::MAX_TEXT_OFFSET_MM;
use crate::data::log;
use crate::output::Format;
use crate::model::Group;
use crate::sheet::{Calibration, LabelShape, SheetDef, A4_H, A4_W};
use crate::template::Fixed;
use eframe::egui::{self, RichText};
use std::ops::RangeInclusive;
use std::path::PathBuf;

pub enum Dialog {
    ConfirmPrint,
    /// datoteka je shranjena; `next_lot`: vprašaj, ali gre lot naprej
    Saved { kind: &'static str, text: String, folder: PathBuf, next_lot: Option<String> },
    TestPage,
    /// dodatni zamik, ki se ob zaprtju prišteje k robovoma
    Calibration { dx: f64, dy: f64 },
    /// zamik besedila glede na sliko predtiskane nalepke
    TextOffset,
    Sheets { query: String },
    CustomSheet { sheet: Box<SheetDef>, error: Option<String> },
    DeleteSheet(SheetDef),
    RecordName { old: Option<String>, name: String, error: Option<String> },
    DeleteRecord(String),
    /// počisti vsa mesta ali (`true`) izbriše prikazano stran
    Clear(bool),
    Wizard(Box<Wizard>),
    /// število nalepk in koliko prvih mest strani preskoči
    FillCount { count: usize, skip: usize },
    Series { series: Series, error: Option<String> },
    Csv(Box<CsvDialog>),
    Log { entries: Vec<log::Entry>, query: String },
    /// izvoz za tiskarno; `true` = cela stran namesto ene nalepke
    Shop { whole_page: bool },
}

impl Dialog {
    pub fn calibration() -> Dialog {
        Dialog::Calibration { dx: 0.0, dy: 0.0 }
    }
}

const CALIBRATION_HELP: &str = "Natisni preizkusno stran na navaden papir in jo proti svetlobi položi na polo nalepk. \
Na rdeči (zgoraj) in modri (levo) lestvici odčitaj, kje je pravi rob nalepke, in to število prištej k \
»Zgornji rob« oziroma »Levi rob«.";

const PITCH_HELP: &str = "Če je zgornja leva nalepka na mestu, spodnje ali desne pa vse bolj uhajajo, \
popravi še »Korak navpično« ali »Korak vodoravno«. Tiskaj vedno v velikosti 100 %.";

fn big(text: &str) -> theme::Btn {
    theme::button(text)
}

/// Polje za milimetre v mreži; sprejme decimalno vejico.
pub(super) fn millimetres(ui: &mut egui::Ui, label: &str, value: &mut f64, range: RangeInclusive<f64>) {
    ui.label(label);
    ui.add_sized(
        [110.0, 30.0],
        egui::DragValue::new(value)
            .range(range)
            .speed(0.01)
            .custom_formatter(|n, _| format!("{n:.2}").replace('.', ","))
            .custom_parser(|s| s.trim().replace(',', ".").parse().ok())
            .suffix(" mm"),
    );
    ui.end_row();
}

/// Višina, ki v oknu ostane za drsljivo vsebino.
pub(super) fn room(ctx: &egui::Context, others: f32) -> f32 {
    (ctx.screen_rect().height() - others).max(160.0)
}

/// Koliko pol gre v tiskalnik, kadar tisk ne gre na eno.
fn sheets_to_insert(pages: usize, used: bool) -> String {
    let (two, few) = (pages % 100 == 2, matches!(pages % 100, 3 | 4));
    if !used {
        let word = if two { "poli" } else if few { "pole" } else { "pol" };
        return format!("V tiskalnik vstavi {pages} {word} z nalepkami.");
    }
    let rest = pages - 1;
    let whole = match rest % 100 {
        _ if rest == 1 => "celo".to_string(),
        2 => format!("{rest} celi"),
        3 | 4 => format!("{rest} cele"),
        _ => format!("{rest} celih"),
    };
    let word = if two { "poli" } else if few { "pole" } else { "pol" };
    format!("V tiskalnik vstavi {pages} {word}: najprej načeto, nato {whole}.")
}

/// Prazna pola za obrazec "po meri".
fn draft() -> SheetDef {
    SheetDef {
        id: String::new(),
        vendor: String::new(),
        code: String::new(),
        name: "Moja pola".into(),
        page_w: A4_W,
        page_h: A4_H,
        cols: 3,
        rows: 7,
        label: LabelShape::Rect { width: 63.5, height: 38.1, corner_r: 2.0 },
        die_cut: true,
        preprinted: false,
        nominal: Calibration { left: 7.2, top: 15.1, pitch_x: 66.0, pitch_y: 38.1, ..Calibration::default() },
        calibrated: None,
    }
}

fn label_fields(ui: &mut egui::Ui, label: &mut LabelShape) {
    let (w, h) = label.size();
    let corner = match *label {
        LabelShape::Rect { corner_r, .. } => corner_r,
        _ => 2.0,
    };
    ui.label("Oblika");
    ui.horizontal(|ui| {
        let options = [
            ("Pravokotna", LabelShape::Rect { width: w, height: h, corner_r: corner }),
            ("Okrogla", LabelShape::Round { diameter: w }),
            ("Ovalna", LabelShape::Ellipse { width: w, height: h }),
        ];
        for (text, value) in options {
            let same = std::mem::discriminant(label) == std::mem::discriminant(&value);
            if theme::chip(ui, same, text).clicked() {
                *label = value;
            }
        }
    });
    ui.end_row();
    match label {
        LabelShape::Round { diameter } => millimetres(ui, "Premer", diameter, 5.0..=200.0),
        LabelShape::Rect { width, height, corner_r } => {
            millimetres(ui, "Širina", width, 5.0..=300.0);
            millimetres(ui, "Višina", height, 5.0..=300.0);
            millimetres(ui, "Polmer vogalov", corner_r, 0.0..=50.0);
        }
        LabelShape::Ellipse { width, height } => {
            millimetres(ui, "Širina", width, 5.0..=300.0);
            millimetres(ui, "Višina", height, 5.0..=300.0);
        }
        LabelShape::Amphora { .. } => {}
    }
}

impl App {
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(job) = &self.job {
            // okno samo pokaže, da delo poteka; zapre se, ko je delo končano
            let (title, text) = match &job.kind {
                JobKind::Print(_) => ("Tiskanje", "Pripravljam tisk..."),
                JobKind::Save(..) => ("Shranjevanje", "Pripravljam datoteko..."),
            };
            theme::modal(ctx, "delo", title, 320.0, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(text);
                });
            });
            return;
        }
        if let Some((title, text)) = self.messages.front().cloned() {
            let mut ok = false;
            let closed = theme::modal(ctx, "sporocilo", &title, 460.0, |ui| {
                ui.add(egui::Label::new(text).wrap());
                ui.add_space(10.0);
                theme::actions(ui, |ui| ok = ui.add(theme::primary_button("V redu")).clicked());
            });
            if ok || closed {
                self.messages.pop_front();
            }
            return;
        }
        let Some(dialog) = self.dialog.take() else { return };
        // `Some`: okno ostane odprto
        self.dialog = match dialog {
            Dialog::ConfirmPrint => self.print_dialog(ctx),
            Dialog::Saved { kind, text, folder, next_lot } => self.saved_dialog(ctx, kind, text, folder, next_lot),
            Dialog::TestPage => self.test_page_dialog(ctx),
            Dialog::Calibration { dx, dy } => self.calibration_dialog(ctx, dx, dy),
            Dialog::TextOffset => self.text_offset_dialog(ctx),
            Dialog::Sheets { query } => self.sheets_dialog(ctx, query),
            Dialog::CustomSheet { sheet, error } => self.custom_sheet_dialog(ctx, sheet, error),
            Dialog::DeleteSheet(sheet) => self.delete_sheet_dialog(ctx, sheet),
            Dialog::RecordName { old, name, error } => self.record_dialog(ctx, old, name, error),
            Dialog::DeleteRecord(name) => self.delete_record_dialog(ctx, name),
            Dialog::Clear(page) => {
                let (title, question) = if page { ("Izbriši stran", "Izbrišem to stran z vsemi nalepkami na njej?") } else { ("Počisti vse", "Odstranim vse nalepke z vseh strani?") };
                let question = format!("{question} Z gumbom »Razveljavi« jih lahko vrneš.");
                let (ok, cancel) = Self::confirm(ctx, title, &question, title);
                if ok && page {
                    self.state.delete_page();
                } else if ok {
                    self.state.clear_all();
                }
                (!ok && !cancel).then_some(Dialog::Clear(page))
            }
            Dialog::Wizard(w) => self.wizard_dialog(ctx, w),
            Dialog::FillCount { count, skip } => self.fill_count_dialog(ctx, count, skip),
            Dialog::Series { series, error } => self.series_dialog(ctx, series, error),
            Dialog::Csv(d) => self.csv_dialog(ctx, d),
            Dialog::Log { entries, query } => self.log_dialog(ctx, entries, query),
            Dialog::Shop { whole_page } => self.shop_dialog(ctx, whole_page),
        };
    }

    fn saved_dialog(&mut self, ctx: &egui::Context, kind: &'static str, text: String, folder: PathBuf, next_lot: Option<String>) -> Option<Dialog> {
        let (mut open, mut yes, mut close) = (false, false, false);
        let closed = theme::modal(ctx, "shranjeno", kind, 520.0, |ui| {
            ui.add(egui::Label::new(&text).wrap());
            if let Some(lot) = &next_lot {
                ui.add_space(8.0);
                ui.add(egui::Label::new(RichText::new(format!("Ali boš te nalepke natisnil? Naslednji lot bo {lot}.")).font(theme::bold(theme::LABEL))).wrap());
            }
            ui.add_space(10.0);
            theme::actions(ui, |ui| {
                if next_lot.is_some() {
                    yes = ui.add(theme::primary_button("Da, nov lot")).clicked();
                    close = ui.add(big("Ne")).clicked();
                } else {
                    close = ui.add(theme::primary_button("V redu")).clicked();
                }
                open = ui.add(big("Odpri mapo")).clicked();
            });
        });
        if open {
            if let Err(e) = crate::data::safety::open_folder(&folder) {
                self.message("Mapa", e);
            }
        }
        if yes {
            if let Err(e) = self.state.after_print() {
                self.message("Lot", e);
            }
        }
        // klik ob oknu ne odgovori na vprašanje o lotu
        let done = yes || close || (closed && next_lot.is_none());
        (!done).then_some(Dialog::Saved { kind, text, folder, next_lot })
    }

    fn shop_dialog(&mut self, ctx: &egui::Context, mut whole_page: bool) -> Option<Dialog> {
        let (mut save, mut cancel) = (false, false);
        cancel |= theme::modal(ctx, "za-tiskarno", "Za tiskarno", 520.0, |ui| {
            ui.label("Če nalepke tiska tiskarna, ji pošlji dve datoteki, ki ju program naredi hkrati:");
            ui.label("1. PDF z nalepko: barva sega čez rob (preliv), ob vogalih so obrezne oznake.");
            ui.label("2. PDF z enakim imenom in končnico -rez: samo linija reza v posebni barvi CutContour, za rezalni stroj.");
            ui.add_space(6.0);
            ui.radio_value(&mut whole_page, false, "Ena nalepka");
            ui.radio_value(&mut whole_page, true, "Cela pola (prikazana stran, brez zamikov tiskalnika)");
            ui.add_space(8.0);
            theme::actions(ui, |ui| {
                save = ui.add(theme::primary_button("Shrani...")).clicked();
                cancel = ui.add(theme::button("Prekliči")).clicked();
            });
        });
        if save {
            self.save_for_shop(ctx, whole_page);
        }
        (!save && !cancel).then_some(Dialog::Shop { whole_page })
    }

    /// "Na nalepki: ..." za potrditev tiska.
    fn on_label(&self) -> Option<String> {
        let c = self.state.cfg.job.slots.iter().flatten().next()?;
        let design = &self.state.design(&c.design_id)?.template;
        let f = &c.fields;
        let kind = f.kind.trim();
        let mut parts = vec![if kind.is_empty() { f.product.label().to_string() } else { kind.to_string() }];
        if !design.quantity_by_hand() && !f.quantity.trim().is_empty() {
            parts.push(f.quantity.trim().to_string());
        }
        if !f.lot.trim().is_empty() {
            parts.push(format!("lot {}", f.lot.trim()));
        }
        if Needs::of(design).date && f.best_before.is_valid() {
            parts.push(format!("uporabno do {}", f.best_before.long()));
        }
        Some(format!("Na nalepki: {}", parts.join(", ")))
    }

    /// Ime izdelka je na kupljeni poli, zato mora biti v tiskalniku prava.
    pub(super) fn sheet_reminder(&self) -> Option<String> {
        let mut kinds: Vec<String> = Vec::new();
        for c in self.state.cfg.job.slots.iter().flatten() {
            let Some(o) = self.state.design(&c.design_id).and_then(|d| d.template.overprint.as_ref()) else { continue };
            let what = if o.group == Group::Honey { c.fields.kind.trim() } else { c.fields.product.label() };
            if o.has(Fixed::Ime) && !kinds.iter().any(|k| k == what) {
                kinds.push(what.to_string());
            }
        }
        match kinds.as_slice() {
            [] => None,
            [one] => Some(format!("V tiskalnik vstavi že potiskano polo za: {one}. Ime je na njej že natisnjeno.")),
            _ => Some(format!("Na strani so različni izdelki ({}), ime pa je na kupljeni poli že natisnjeno. Preveri, ali je vstavljena prava.", kinds.join(", "))),
        }
    }

    fn print_dialog(&mut self, ctx: &egui::Context) -> Option<Dialog> {
        let (mut ok, mut cancel, mut test) = (false, false, false);
        let first = self.state.first_print();
        let copies_shown = !self.simple();
        cancel |= theme::modal(ctx, "tisk", "Tiskanje", 520.0, |ui| {
            let question = format!("Natisni {} na {}?", labels_phrase(self.state.total_labels()), self.state.cfg.printer);
            ui.add(egui::Label::new(RichText::new(question).font(theme::bold(21.0))).wrap());
            // v preprostem načinu so vse nalepke enake
            if let Some(line) = (!copies_shown).then(|| self.on_label()).flatten() {
                ui.add(egui::Label::new(RichText::new(line).font(theme::bold(theme::LABEL))).wrap());
            }
            ui.add(egui::Label::new(format!("Pola: {}", self.state.sheet().name)).wrap());
            let pages = self.state.filled_pages().len();
            if pages > 1 {
                let used = !copies_shown && self.state.cfg.start_slot > 0;
                ui.add(egui::Label::new(sheets_to_insert(pages, used)).wrap());
            }
            if let Some(note) = self.state.paper_note() {
                ui.add(egui::Label::new(RichText::new(note).color(theme::ORANGE)).wrap());
            }
            if self.state.cfg.style.mirror {
                ui.colored_label(theme::ORANGE, "Stran se natisne zrcaljeno.");
            }
            if first {
                theme::card_frame(true).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("Prvič tiskaš na ta tiskalnik").font(theme::bold(18.0)));
                    ui.add(egui::Label::new("Najprej natisni preizkusno stran na navaden papir, da ne pokvariš nalepk.").wrap());
                    test = ui.add_enabled(self.printer_ready(), theme::primary_button("Natisni preizkusno stran...")).clicked();
                });
            } else if let Some(text) = self.sheet_reminder() {
                ui.add(egui::Label::new(RichText::new(text).color(theme::ORANGE)).wrap());
            } else {
                ui.add(egui::Label::new(theme::muted("Ali je pola z nalepkami v tiskalniku in pravilno obrnjena?")).wrap());
            }
            if copies_shown {
                ui.horizontal(|ui| {
                ui.label("Število kopij (kompletov)");
                let mut copies = self.state.copies();
                if ui.add(egui::DragValue::new(&mut copies).range(1..=99).speed(0.05)).changed() {
                    self.state.cfg.copies = copies;
                }
                });
            }
            // predogled se prilagodi oknu, da gumba ostaneta vidna
            let (w, h) = self.state.sheet().page();
            // vrstica »Na nalepki« vzame nekaj višine
            let others = if first { 470.0 } else { 370.0 } + if copies_shown { 0.0 } else { 50.0 };
            let k = (500.0 / w as f32).min(room(ctx, others) / h as f32);
            ui.vertical_centered(|ui| {
                let cal = self.state.calibration();
                self.confirm_page.show(ui, &self.state, &cal, egui::vec2(w as f32, h as f32) * k);
            });
            ui.add_space(8.0);
            theme::actions(ui, |ui| {
                ok = ui.add_enabled(self.printer_ready(), if first { theme::quiet_button("Vseeno natisni nalepke") } else { theme::primary_button("Natisni") }).clicked();
                cancel = ui.add(big("Prekliči")).clicked();
            });
        });
        if test {
            return Some(Dialog::TestPage);
        }
        // še enkrat preverimo: tisk brez obveznih podatkov ni dovoljen
        if ok && self.state.blockers().is_empty() {
            let title = self.state.pdf_file_name().trim_end_matches(".pdf").to_string();
            let pages = self.state.print_pages();
            let copies = self.state.copies();
            let entry = self.state.log_entry("tisk", &self.state.cfg.printer, copies);
            self.print_pages(ctx, title, pages, entry, copies, Sent::Labels);
            return None;
        }
        (!cancel).then_some(Dialog::ConfirmPrint)
    }

    fn test_page_dialog(&mut self, ctx: &egui::Context) -> Option<Dialog> {
        let paper = self.state.paper_note();
        let ready = self.printer_ready();
        let (mut print, mut pdf, mut cancel) = (false, false, false);
        cancel |= theme::modal(ctx, "testna", "Preizkusna stran", 520.0, |ui| {
            if let Some(paper) = &paper {
                ui.add(egui::Label::new(RichText::new(paper).color(theme::ORANGE)).wrap());
            }
            if ready {
                ui.label(format!("Natisnem preizkusno stran na {}?", self.state.cfg.printer));
            } else {
                ui.label("Tiskalnik ni izbran. Preizkusno stran lahko shraniš kot PDF.");
            }
            ui.add(egui::Label::new(format!("Pola: {}", self.state.sheet().name)).wrap());
            ui.label("V tiskalnik vstavi navaden papir.");
            ui.add_space(10.0);
            theme::actions(ui, |ui| {
                print = ui.add_enabled(ready, theme::primary_button("Natisni")).clicked();
                pdf = ui.add(big("Shrani kot PDF")).on_hover_text("Shrani stran v datoteko, da jo natisneš drugje.").clicked();
                cancel = ui.add(big("Prekliči")).clicked();
            });
        });
        if print {
            let svg = self.state.test_page_svg();
            let mut entry = self.state.log_entry("tisk", &self.state.cfg.printer, 1);
            entry.sheet = format!("{} (preizkusna stran)", entry.sheet);
            entry.row.clear();
            self.print_pages(ctx, "Preizkusna stran".into(), vec![svg], entry, 1, Sent::Outlines);
        } else if pdf {
            let svg = self.state.test_page_svg();
            self.save_file(ctx, Format::Pdf, "Preizkusna stran.pdf", vec![svg], true);
        }
        (!print && !pdf && !cancel).then_some(Dialog::TestPage)
    }

    /// Zamik besedila na predtiskani nalepki in stran z okvirji zanj.
    fn text_offset_dialog(&mut self, ctx: &egui::Context) -> Option<Dialog> {
        let (id, name) = self.state.overprint_design().map(|d| (d.id.clone(), d.name.clone()))?;
        let old = self.state.cfg.text_offset(&id);
        let (mut dx, mut dy) = old;
        let ready = self.printer_ready();
        let (mut print, mut pdf, mut ok, mut sheet, mut zero) = (false, false, false, false, false);
        let closed = theme::modal(ctx, "zamik-besedila", "Zamik besedila", 600.0, |ui| {
            egui::ScrollArea::vertical().max_height(room(ctx, 190.0)).show(ui, |ui| {
                ui.add(egui::Label::new(theme::muted(format!("Nalepka: {name}"))).wrap());
                let step = |ui: &mut egui::Ui, title: &str, text: &str| {
                    ui.add_space(4.0);
                    ui.label(RichText::new(title).font(theme::bold(18.0)));
                    ui.add(egui::Label::new(text).wrap());
                };
                step(ui, "1. Natisni stran z okvirji", "V tiskalnik vstavi navaden papir. Natisnejo se samo vogali nalepk in okvir na vsaki nalepki.");
                ui.horizontal(|ui| {
                    print = ui.add_enabled(ready, theme::primary_button("Natisni stran z okvirji")).on_disabled_hover_text("Tiskalnik ni izbran.").clicked();
                    pdf = ui.add(big("Shrani kot PDF")).on_hover_text("Shrani stran v datoteko, da jo natisneš drugje.").clicked();
                });
                step(ui, "2. Primerjaj s kupljeno polo", "Papir položi na potiskano polo in ju poglej proti svetlobi. Vogali morajo biti na vogalih nalepk (do 1 mm razlike je v redu). Če niso, najprej popravi položaj cele pole.");
                sheet = ui.button("Nastavi položaj cele pole...").on_hover_text("Premakne vse nalepke skupaj; velja za ta tiskalnik in polo.").clicked();
                step(ui, "3. Premakni besedilo", "V okvirju bo besedilo. Če na nalepki pokriva sliko ali že natisnjene besede, vpiši, za koliko milimetrov naj se premakne.");
                for (text, less, more, value) in [("Levo ali desno", "Levo", "Desno", &mut dx), ("Gor ali dol", "Gor", "Dol", &mut dy)] {
                    ui.horizontal(|ui| {
                        ui.add_sized([130.0, 36.0], egui::Label::new(text));
                        if ui.add(big(less).min_size(egui::vec2(80.0, 36.0))).on_hover_text("Premakne za pol milimetra.").clicked() {
                            *value -= 0.5;
                        }
                        let field = egui::DragValue::new(value)
                            .range(-MAX_TEXT_OFFSET_MM..=MAX_TEXT_OFFSET_MM)
                            .speed(0.02)
                            .custom_formatter(|n, _| format!("{n:.1}").replace('.', ","))
                            .custom_parser(|s| s.trim().replace(',', ".").parse().ok())
                            .suffix(" mm");
                        ui.add_sized([100.0, 36.0], field).on_hover_text("Plus je desno oziroma dol, minus levo oziroma gor.");
                        if ui.add(big(more).min_size(egui::vec2(80.0, 36.0))).on_hover_text("Premakne za pol milimetra.").clicked() {
                            *value += 0.5;
                        }
                    });
                }
                ui.add(egui::Label::new(theme::muted("Zamik velja samo za to nalepko. Po spremembi natisni stran z okvirji še enkrat.")).wrap());
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ok = ui.add(theme::primary_button("Končano")).clicked();
                zero = ui.add_enabled((dx, dy) != (0.0, 0.0), big("Brez zamika")).on_hover_text("Besedilo gre nazaj na začetno mesto.").clicked();
            });
        });
        if zero {
            (dx, dy) = (0.0, 0.0);
        }
        if (dx, dy) != old {
            self.state.cfg.set_text_offset(&id, dx, dy);
        }
        if print || pdf {
            let svg = self.state.tick_page_svg();
            if print {
                let mut entry = self.state.log_entry("tisk", &self.state.cfg.printer, 1);
                entry.sheet = format!("{} (stran z okvirji)", entry.sheet);
                entry.row.clear();
                self.print_pages(ctx, "Stran z okvirji".into(), vec![svg], entry, 1, Sent::Frames);
            } else {
                self.save_file(ctx, Format::Pdf, "Stran z okvirji.pdf", vec![svg], true);
            }
        }
        if sheet {
            return Some(Dialog::calibration());
        }
        (!ok && !closed).then_some(Dialog::TextOffset)
    }

    fn calibration_dialog(&mut self, ctx: &egui::Context, mut dx: f64, mut dy: f64) -> Option<Dialog> {
        let printer = self.state.cfg.printer.clone();
        let sheet = self.state.sheet();
        let auto = sheet.id == AUTO_SHEET;
        let old = self.state.calibration();
        let mut new = old.clone();
        let (mut measured, mut nominal, mut add, mut test, mut ok) = (false, false, false, false, false);
        let mut wizard = false;
        let can = self.can_calibrate();
        let closed = theme::modal(ctx, "kalibracija", "Kalibracija", 560.0, |ui| {
            egui::ScrollArea::vertical().max_height(room(ctx, 200.0)).show(ui, |ui| {
                let name = if printer.is_empty() { "ni izbran" } else { &printer };
                ui.label(format!("Tiskalnik: {name}"));
                ui.add(egui::Label::new(format!("Pola: {}", sheet.name)).wrap());
                if auto {
                    ui.colored_label(theme::RED, "Navaden list se ne kalibrira: izreže se po natisnjeni črti.");
                }
                ui.add(egui::Label::new(theme::muted(CALIBRATION_HELP)).wrap());
                ui.add(egui::Label::new(theme::muted(PITCH_HELP)).wrap());
                ui.add_enabled_ui(!auto, |ui| {
                    egui::Grid::new("mere").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                        let Calibration { left, top, pitch_x, pitch_y, .. } = &mut new;
                        millimetres(ui, "Levi rob", left, -60.0..=300.0);
                        millimetres(ui, "Zgornji rob", top, -60.0..=400.0);
                        millimetres(ui, "Korak vodoravno", pitch_x, 1.0..=300.0);
                        millimetres(ui, "Korak navpično", pitch_y, 1.0..=400.0);
                        millimetres(ui, "Dodatni zamik X", &mut dx, -MAX_OFFSET_MM..=MAX_OFFSET_MM);
                        millimetres(ui, "Dodatni zamik Y", &mut dy, -MAX_OFFSET_MM..=MAX_OFFSET_MM);
                    });
                    ui.add(egui::Label::new(theme::muted(
                        "Dodatni zamik se prišteje k levemu in zgornjemu robu (plus = desno in dol).",
                    ))
                    .wrap());
                    ui.horizontal_wrapped(|ui| {
                        add = ui.button("Prištej zamik").on_hover_text("Vpisani zamik prišteje sedanjemu.").clicked();
                        measured = ui.button("Izmerjene privzete vrednosti").on_hover_text("Vrednosti, izmerjene na pravi poli.").clicked();
                        nominal = ui.button("Vrednosti proizvajalca").on_hover_text("Vrednosti iz načrta proizvajalca pole.").clicked();
                    });
                });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                test = ui.add(big("Natisni preizkusno stran")).on_hover_text("Natisne obrise nalepk na navaden papir.").clicked();
                wizard = ui.add_enabled(can, big("Čarovnik...")).on_hover_text("Iz meritev na preizkusni strani sam izračuna zamik.").clicked();
                ok = ui.add(big("Zapri")).clicked();
            });
        });
        let closing = ok || closed || test || wizard;
        if measured {
            self.state.reset_calibration();
        } else if nominal {
            self.state.nominal_calibration();
        } else if new != old {
            self.state.set_calibration(new);
        }
        if add || closing {
            self.state.add_offset(dx, dy);
            (dx, dy) = (0.0, 0.0);
        }
        if test {
            return Some(Dialog::TestPage);
        }
        if wizard {
            return Some(self.open_wizard());
        }
        (!closing).then_some(Dialog::Calibration { dx, dy })
    }

    fn sheets_dialog(&mut self, ctx: &egui::Context, mut query: String) -> Option<Dialog> {
        let chosen = self.state.sheet().id;
        let (mut pick, mut delete, mut custom, mut cancel) = (None, None, false, false);
        cancel |= theme::modal(ctx, "pole", "Izberi polo", 640.0, |ui| {
            theme::search(ui, &mut query, "Išči po kodi, meri ali obliki, npr. L7160 ali 63x38", f32::INFINITY);
            let (fitting, all) = self.state.sheet_choices(&query);
            egui::ScrollArea::vertical().max_height(room(ctx, 260.0)).auto_shrink([false, false]).show(ui, |ui| {
                let mut row = |ui: &mut egui::Ui, s: &SheetDef| {
                    ui.horizontal(|ui| {
                        if self.state.is_user_sheet(&s.id) && ui.button("Izbriši").on_hover_text("Izbriše to polo po meri.").clicked() {
                            delete = Some(s.clone());
                        }
                        let text = format!("{} ({} x {})", s.name, s.cols, s.rows);
                        let text = if s.id == AUTO_SHEET { s.name.clone() } else { text };
                        if ui.add(egui::SelectableLabel::new(s.id == chosen, text)).clicked() {
                            pick = Some(s.id.clone());
                        }
                    });
                };
                ui.label(RichText::new("Za ta dizajn").font(theme::bold(18.0)));
                if fitting.is_empty() {
                    ui.label(theme::muted("Nobena pola s seznama ne ustreza."));
                }
                for s in &fitting {
                    row(ui, s);
                }
                row(ui, &self.state.auto_sheet());
                ui.add_space(10.0);
                ui.label(RichText::new("Vse pole").font(theme::bold(18.0)));
                for s in &all {
                    ui.push_id(("vse", &s.id), |ui| row(ui, s));
                }
            });
            ui.add_space(8.0);
            theme::actions(ui, |ui| {
                cancel = ui.add(big("Zapri")).clicked();
                custom = ui.add(big("Pola po meri...")).on_hover_text("Vpiši mere pole, ki je ni na seznamu.").clicked();
            });
        });
        if let Some(sheet) = delete {
            return Some(Dialog::DeleteSheet(sheet));
        }
        if custom {
            return Some(Dialog::CustomSheet { sheet: Box::new(draft()), error: None });
        }
        if let Some(id) = pick {
            let dropped = self.state.set_sheet(&id);
            if dropped > 0 {
                self.message("Pola", format!("Na to polo ne gre vse: odstranjenih je {}.", labels_phrase(dropped)));
            }
            return None;
        }
        (!cancel).then_some(Dialog::Sheets { query })
    }

    fn custom_sheet_dialog(&mut self, ctx: &egui::Context, mut sheet: Box<SheetDef>, mut error: Option<String>) -> Option<Dialog> {
        let (mut save, mut cancel) = (false, false);
        cancel |= theme::modal(ctx, "po-meri", "Pola po meri", 480.0, |ui| {
            egui::ScrollArea::vertical().max_height(room(ctx, 200.0)).show(ui, |ui| {
                egui::Grid::new("pola-po-meri").num_columns(2).spacing([16.0, 5.0]).show(ui, |ui| {
                    ui.label("Ime");
                    ui.add(egui::TextEdit::singleline(&mut sheet.name).desired_width(260.0));
                    ui.end_row();
                    label_fields(ui, &mut sheet.label);
                    ui.label("Stolpci");
                    ui.add(egui::DragValue::new(&mut sheet.cols).range(1..=50).speed(0.05));
                    ui.end_row();
                    ui.label("Vrstice");
                    ui.add(egui::DragValue::new(&mut sheet.rows).range(1..=50).speed(0.05));
                    ui.end_row();
                    millimetres(ui, "Levi rob", &mut sheet.nominal.left, 0.0..=300.0);
                    millimetres(ui, "Zgornji rob", &mut sheet.nominal.top, 0.0..=400.0);
                    millimetres(ui, "Korak vodoravno", &mut sheet.nominal.pitch_x, 1.0..=300.0);
                    millimetres(ui, "Korak navpično", &mut sheet.nominal.pitch_y, 1.0..=400.0);
                    millimetres(ui, "Širina strani", &mut sheet.page_w, 20.0..=1000.0);
                    millimetres(ui, "Višina strani", &mut sheet.page_h, 20.0..=1000.0);
                });
                ui.checkbox(&mut sheet.die_cut, "Nalepke so že izrezane (brez črte za rezanje)");
                ui.checkbox(&mut sheet.preprinted, "Nalepke so že potiskane (natisne se samo besedilo)");
            });
            if let Some(e) = &error {
                theme::notice(ui, theme::Tone::Error, e);
            }
            ui.add_space(8.0);
            theme::actions(ui, |ui| {
                save = ui.add(theme::primary_button("Shrani")).clicked();
                cancel = ui.add(big("Prekliči")).clicked();
            });
        });
        if cancel {
            return None;
        }
        if save {
            match self.state.save_custom_sheet((*sheet).clone()) {
                Ok(_) => return None,
                Err(e) => error = Some(e),
            }
        }
        Some(Dialog::CustomSheet { sheet, error })
    }

    fn confirm(ctx: &egui::Context, title: &str, question: &str, yes: &str) -> (bool, bool) {
        let (mut ok, mut cancel) = (false, false);
        cancel |= theme::modal(ctx, "potrdi", title, 460.0, |ui| {
            ui.add(egui::Label::new(question).wrap());
            ui.add_space(10.0);
            theme::actions(ui, |ui| {
                ok = ui.add(theme::danger_button(yes)).clicked();
                cancel = ui.add(big("Prekliči")).clicked();
            });
        });
        (ok, cancel)
    }

    fn delete_sheet_dialog(&mut self, ctx: &egui::Context, sheet: SheetDef) -> Option<Dialog> {
        let question = format!("Izbrišem polo »{}«?", sheet.name);
        let (ok, cancel) = Self::confirm(ctx, "Izbriši polo", &question, "Izbriši");
        if ok {
            if let Err(e) = self.state.delete_custom_sheet(&sheet.id) {
                self.message("Pola", e);
            }
        }
        (!ok && !cancel).then_some(Dialog::DeleteSheet(sheet))
    }

    fn record_dialog(
        &mut self,
        ctx: &egui::Context,
        old: Option<String>,
        mut name: String,
        mut error: Option<String>,
    ) -> Option<Dialog> {
        let (mut save, mut cancel) = (false, false);
        let title = if old.is_some() { "Preimenuj vsebino" } else { "Shrani vsebino" };
        cancel |= theme::modal(ctx, "ime-vsebine", title, 460.0, |ui| {
            ui.label("Ime, npr. Gozdni 900 g");
            let field = ui.add(theme::input(&mut name, ""));
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if let Some(e) = &error {
                theme::notice(ui, theme::Tone::Error, e);
            }
            ui.add_space(10.0);
            theme::actions(ui, |ui| {
                let filled = !name.trim().is_empty();
                save = ui.add_enabled(filled, theme::primary_button("Shrani")).clicked() || (enter && filled);
                cancel = ui.add(big("Prekliči")).clicked();
            });
        });
        if cancel {
            return None;
        }
        if save {
            let result = match &old {
                Some(old) => self.state.rename_record(old, &name),
                None => self.state.save_record(&name),
            };
            match result {
                Ok(()) => return None,
                Err(e) => error = Some(e),
            }
        }
        Some(Dialog::RecordName { old, name, error })
    }

    fn delete_record_dialog(&mut self, ctx: &egui::Context, name: String) -> Option<Dialog> {
        let question = format!("Izbrišem vsebino »{name}«?");
        let (ok, cancel) = Self::confirm(ctx, "Izbriši vsebino", &question, "Izbriši");
        if ok {
            self.state.delete_record(&name);
        }
        (!ok && !cancel).then_some(Dialog::DeleteRecord(name))
    }
}
