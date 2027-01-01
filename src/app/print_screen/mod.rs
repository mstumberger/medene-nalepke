//! Zaslon "Natisni": sestavljanje pole po mestih, kalibracija, tisk in izvoz v ozadju.
mod calibrate;
mod dialogs;
mod history;
mod library;
mod page;
mod printer;
mod simple;
mod slot_panel;
mod state;
mod tools;

pub(super) use slot_panel::{date_row, field_with_choices, full_date_row, number_combo_ids, roomy, text_field};
pub(super) use state::set_kind;
pub use dialogs::unchecked_body;
pub use state::{labels_phrase, safe_file_name, AppState, RenderKey, Series, SeriesField};

use super::session::{Nav, Session, Window};
use super::theme::{self, Tone};
use super::thumbs::Thumbs;
use crate::data::log;
use crate::shop;
use crate::output::{self, Format};
use crate::print::{self, PrintJob};
use dialogs::{After, Dialog};
use eframe::egui::{self, RichText};
use library::Tab;
use page::PageView;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};


/// Kaj je bilo poslano na tiskalnik.
#[derive(Clone, Copy, PartialEq)]
enum Sent {
    /// prave nalepke; pola se potem šteje za porabljeno
    Labels,
    /// preizkusna stran z obrisi
    Outlines,
    /// stran z okvirji za predtiskane nalepke
    Frames,
}

#[derive(Clone, PartialEq)]
enum JobKind {
    Print(Sent),
    /// vrsta datoteke za sporočilo ("PDF", "PNG", "SVG"), kam in `true`, če so v njej prave nalepke
    Save(&'static str, PathBuf, bool),
}

struct Job {
    kind: JobKind,
    /// zapis v dnevnik, če delo uspe
    entry: log::Entry,
    done: Receiver<Result<(), String>>,
}

type PrinterList = (Result<Vec<String>, String>, Option<String>);

/// Zaslon za tisk; `ui` potrebuje sejo, zato se stanje naredi ob prvem prikazu.
#[derive(Default)]
pub struct PrintScreen {
    inner: Option<App>,
}

impl PrintScreen {
    pub fn new() -> PrintScreen {
        PrintScreen::default()
    }

    /// Tisk ali shranjevanje še teče; takrat se zaslona ne sme zapustiti.
    pub fn busy(&self) -> bool {
        self.inner.as_ref().is_some_and(|a| a.job.is_some())
    }

    pub fn ui(&mut self, ctx: &egui::Context, s: &mut Session) -> Option<Nav> {
        let app = self.inner.get_or_insert_with(|| App::new(ctx, AppState::for_session(s)));
        app.state.borrow_session(s);
        if !app.started {
            app.started = true;
            app.state.commit();
        }
        app.poll_printers();
        app.poll_options(ctx);
        app.poll_job();
        if app.simple() {
            let leftover = app.state.simple_step();
            app.simple_panels(ctx);
            if leftover {
                // nobeno odprto okno ne sme natisniti stare pole
                app.dialog = None;
                app.leftover_dialog(ctx);
            }
        } else {
            app.state.in_advanced();
            app.shortcuts(ctx);
            app.bottom_bar(ctx);
            app.library_panel(ctx);
            app.slot_panel(ctx);
            app.page_panel(ctx);
        }
        app.dialogs(ctx);
        // tiskalnik, izbran na seznamu, velja namesto izbire »Brez tiskalnika«
        if !app.state.cfg.printer.is_empty() {
            app.state.cfg.no_printer = false;
        }
        // korak zgodovine šele, ko je sprememba končana (vlečenje drsnika, tipkanje)
        if !ctx.input(|i| i.pointer.any_down()) && !ctx.wants_keyboard_input() {
            app.state.commit();
        }
        app.state.return_session(s);
        if let Some(window) = app.window.take() {
            s.window = Some(window);
        }
        app.nav.take()
    }
}

struct App {
    state: AppState,
    tab: Tab,
    thumbs: Thumbs,
    page: PageView,
    confirm_page: PageView,
    dialog: Option<Dialog>,
    /// sporočila za uporabnika (naslov, besedilo)
    messages: VecDeque<(String, String)>,
    printers: Vec<String>,
    printer_error: Option<String>,
    printer_list: Option<Receiver<PrinterList>>,
    /// nastavitve CUPS za tiskalnik z danim imenom
    printer_options: Option<(String, printer::Loaded)>,
    job: Option<Job>,
    nav: Option<Nav>,
    /// skupno okno, ki naj se odpre
    window: Option<Window>,
    /// desna plošča naj postavi kazalec v prvo polje hitrega popravka
    focus_edit: bool,
    /// skupna količina (kg ali l), vpisana v računalo nalepk
    amount: Option<f64>,
    /// začetno stanje zgodovine je zapisano
    started: bool,
}

impl App {
    fn new(ctx: &egui::Context, state: AppState) -> App {
        let mut app = App {
            tab: Tab::Designs,
            thumbs: Thumbs::new(),
            page: PageView::new("pola"),
            confirm_page: PageView::new("potrditev"),
            dialog: None,
            messages: VecDeque::new(),
            printers: Vec::new(),
            printer_error: None,
            printer_list: None,
            printer_options: None,
            job: None,
            nav: None,
            window: None,
            focus_edit: false,
            amount: None,
            started: false,
            state,
        };
        app.refresh_printers(ctx);
        app
    }

    fn message(&mut self, title: &str, text: impl Into<String>) {
        self.messages.push_back((title.to_string(), text.into()));
    }

    /// Delete počisti izbrana mesta, Ctrl+A izbere vsa; med pisanjem v polje ne delujeta.
    fn shortcuts(&mut self, ctx: &egui::Context) {
        let popup = ctx.memory(|m| m.any_popup_open());
        if popup || self.dialog.is_some() || !self.messages.is_empty() || self.job.is_some() || ctx.wants_keyboard_input() {
            return;
        }
        let (delete, all, none) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::Delete),
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::A),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
            )
        });
        let (redo, undo) = ctx.input_mut(|i| {
            let shift = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
            // najprej Ctrl+Shift+Z, ker bi ga Ctrl+Z sicer ujel
            (
                i.consume_key(shift, egui::Key::Z) | i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y),
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z),
            )
        });
        if undo {
            self.state.undo();
        }
        if redo {
            self.state.redo();
        }
        if delete {
            self.state.clear_selected();
        }
        if all {
            self.state.select_all();
        }
        if none {
            self.state.select_none();
        }
    }

    fn refresh_printers(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // napaka pri pošiljanju pomeni, da je okno že zaprto
            let _ = tx.send((print::list_printers(), print::default_printer()));
            ctx.request_repaint();
        });
        self.printer_list = Some(rx);
        // »Osveži« prebere tudi nastavitve znova
        self.printer_options = None;
    }

    fn poll_printers(&mut self) {
        let Some(rx) = &self.printer_list else { return };
        let (list, default) = match rx.try_recv() {
            Ok(v) => v,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => (Err("Seznama tiskalnikov ni mogoče prebrati.".into()), None),
        };
        self.printer_list = None;
        match list {
            Ok(list) => {
                self.printer_error = list.is_empty().then(|| "Ni najdenega tiskalnika. Lahko shraniš PDF.".to_string());
                if !self.state.cfg.no_printer && !list.is_empty() && !list.contains(&self.state.cfg.printer) {
                    self.state.cfg.printer = default.filter(|d| list.contains(d)).unwrap_or_else(|| list[0].clone());
                }
                self.printers = list;
            }
            Err(e) => {
                self.printers.clear();
                self.printer_error = Some(e);
            }
        }
    }

    /// Ali je na seznamu izbran tiskalnik, na katerega se da tiskati.
    fn printer_ready(&self) -> bool {
        self.printers.contains(&self.state.cfg.printer)
    }

    fn start_job(
        &mut self,
        ctx: &egui::Context,
        kind: JobKind,
        entry: log::Entry,
        work: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) {
        let (tx, done) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // napaka pri pošiljanju pomeni, da je okno že zaprto
            let _ = tx.send(work());
            ctx.request_repaint();
        });
        self.job = Some(Job { kind, entry, done });
    }

    /// Pošlje strani na izbrani tiskalnik.
    fn print_pages(
        &mut self,
        ctx: &egui::Context,
        title: String,
        pages: Vec<String>,
        entry: log::Entry,
        copies: u32,
        what: Sent,
    ) {
        let printer = self.state.cfg.printer.clone();
        let devmode = self.state.cfg.devmode(&printer);
        let paper = self.state.paper();
        let options = self.state.cfg.printers.get(&printer).map(|p| p.options.clone()).unwrap_or_default();
        self.start_job(ctx, JobKind::Print(what), entry, move || {
            print::print(&PrintJob { printer: &printer, title: &title, pages: &pages, paper, copies, devmode: devmode.as_deref(), options: &options })
        });
    }

    /// Vpraša za datoteko in jo v ozadju zapiše (PNG in SVG: po ena datoteka na stran).
    fn save_file(&mut self, ctx: &egui::Context, format: Format, file_name: &str, pages: Vec<String>, test: bool) {
        let (kind, extension) = (format.name(), format.extension());
        let Some(mut path) = rfd::FileDialog::new()
            .set_title(format!("Shrani {kind}"))
            .add_filter(kind, &[extension])
            .set_file_name(file_name)
            .save_file()
        else {
            return;
        };
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case(extension)) {
            let mut name = path.into_os_string();
            name.push(format!(".{extension}"));
            path = PathBuf::from(name);
        }
        let dpi = f64::from(self.state.png_dpi);
        let target = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let mut entry = self.state.log_entry(kind, &target, 1);
        if test {
            entry.sheet = format!("{} (preizkusna stran)", entry.sheet);
            entry.row.clear();
        }
        self.start_job(ctx, JobKind::Save(kind, path.clone(), !test), entry, move || {
            output::write_export(format, &pages, dpi, &path).map(|_| ())
        });
    }

    /// Vpraša za ime in zapiše PDF z nalepkami ter PDF z linijo reza.
    fn save_for_shop(&mut self, ctx: &egui::Context, whole_page: bool) {
        let files = match self.state.shop_files(whole_page) {
            Ok(f) => f,
            Err(e) => return self.message("Za tiskarno", e),
        };
        let Some(mut path) = rfd::FileDialog::new()
            .set_title("Shrani za tiskarno")
            .add_filter("PDF", &["pdf"])
            .set_file_name(self.state.file_name("pdf"))
            .save_file()
        else {
            return;
        };
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
            let mut name = path.into_os_string();
            name.push(".pdf");
            path = PathBuf::from(name);
        }
        let target = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let entry = self.state.log_entry("PDF", &target, 1);
        self.start_job(ctx, JobKind::Save("PDF", path.clone(), false), entry, move || shop::write(&files, &path));
    }

    fn poll_job(&mut self) {
        let Some(job) = &self.job else { return };
        let result = match job.done.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Priprava strani ni uspela. Poskusi znova.".into()),
        };
        let Some(job) = self.job.take() else { return };
        if result.is_ok() {
            if let Err(e) = log::append(self.state.store.dir(), job.entry) {
                self.message("Dnevnik tiska", e);
            }
        }
        match (job.kind, result) {
            (JobKind::Print(what), Ok(())) => {
                let printer = self.state.cfg.printer.clone();
                self.state.mark_printed(&printer);
                let adjust = if self.simple() { "v levem stolpcu spodaj klikni »Nastavi položaj...«" } else { "v spodnji vrstici klikni »Kalibracija...«" };
                let mut text = match what {
                    Sent::Labels => "Poslano na tiskalnik.".to_string(),
                    Sent::Frames => "Stran z okvirji je poslana na tiskalnik.\n\nPoloži jo na potiskano polo in ju poglej proti svetlobi. Vogali morajo biti na vogalih nalepk, v okvirju pa bo besedilo. Če je treba, ga v tem oknu premakni.".to_string(),
                    Sent::Outlines => format!("Preizkusna stran je poslana na tiskalnik.\n\nPoloži jo na polo z nalepkami in ju poglej proti svetlobi. Če se obrisi ujemajo, lahko natisneš nalepke. Če se ne ujemajo, {adjust}."),
                };
                if what == Sent::Labels {
                    if let Err(e) = self.state.after_output() {
                        text = format!("{text}\n{e}");
                    }
                    if let Some(note) = self.sheet_used() {
                        text = format!("{text}\n{note}");
                    }
                }
                self.message("Tiskanje", text);
            }
            (JobKind::Print(_), Err(e)) => self.message("Tiskanje ni uspelo", e),
            (JobKind::Save(kind, path, labels), Ok(())) => {
                let mut text = format!("{kind} je shranjen: {}", path.display());
                if kind == "PDF" {
                    text.push_str("\nOdpri ga in natisni v pravi velikosti (100 %).");
                }
                if let Some(e) = labels.then(|| self.state.after_output().err()).flatten() {
                    text = format!("{text}\n{e}");
                }
                if let Some(note) = labels.then(|| self.sheet_used()).flatten() {
                    text = format!("{text}\n{note}");
                }
                let folder = path.parent().map(PathBuf::from).unwrap_or_default();
                self.dialog = Some(Dialog::Saved { kind, text, folder });
            }
            (JobKind::Save(kind, ..), Err(e)) => self.message(&format!("{kind} ni shranjen"), e),
        }
    }

    /// Preprosti način: natisnjena ali shranjena mesta na poli so porabljena.
    fn sheet_used(&mut self) -> Option<String> {
        if !self.simple() {
            return None;
        }
        self.state.use_up_sheet().unwrap_or_else(Some)
    }

    fn printer_settings(&mut self) {
        if print::HAS_PRINTER_OPTIONS {
            self.dialog = Some(Dialog::PrinterOptions);
            return;
        }
        let printer = self.state.cfg.printer.clone();
        let current = self.state.cfg.devmode(&printer);
        // brez gonilnikovega okna (`print::HAS_DRIVER_DIALOG`) klic vrne razlago
        match print::printer_properties(&printer, current.as_deref()) {
            Ok(Some(devmode)) if print::HAS_DRIVER_DIALOG => self.state.cfg.set_devmode(&printer, &devmode),
            Ok(_) => {}
            Err(e) => self.message("Nastavitve tiskalnika", e),
        }
    }

    fn bottom_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("spodaj").frame(theme::footer_frame().inner_margin(egui::Margin::symmetric(16, 8))).show(ctx, |ui| {
            theme::dense(ui);
            ui.spacing_mut().interact_size.y = 37.0;
            ui.horizontal_wrapped(|ui| self.setup_row(ui));
            let blockers = self.state.blockers();
            let allowed = blockers.is_empty();
            let paper = self.state.paper_note();
            ui.horizontal_wrapped(|ui| self.output_row(ui, allowed));
            if let Some(e) = &self.printer_error {
                theme::notice(ui, Tone::Warn, e);
            }
            if !allowed {
                let more = blockers.len().saturating_sub(2);
                let mut reason = format!("Tisk in izvoz nista mogoča. {}", blockers[..blockers.len() - more].join("; "));
                if more > 0 {
                    reason.push_str(&format!(" (in še {more}, glej seznam na desni)"));
                }
                theme::notice(ui, Tone::Error, &reason).on_hover_text(blockers.join("\n"));
            }
            let hints: Vec<String> = self.state.advice().into_iter().take(2).chain(paper).collect();
            if !hints.is_empty() {
                theme::notice_box(ui, Tone::Warn, |ui| {
                    for line in hints {
                        ui.add(egui::Label::new(RichText::new(line).color(theme::ORANGE)).wrap());
                    }
                });
            }
        });
    }

    fn ask_print(&mut self) {
        // predogled pokaže stran, ki se res natisne
        if let Some(&first) = self.state.filled_pages().first() {
            if !self.state.filled_pages().contains(&self.state.page) {
                self.state.set_page(first);
            }
        }
        self.dialog = Some(Dialog::ConfirmPrint);
    }

    fn setup_row(&mut self, ui: &mut egui::Ui) {
        if narrow(ui.ctx()) {
            ui.spacing_mut().button_padding.x = 8.0;
        }
        ui.label("Pola");
        let name = self.state.sheet().name;
        // v ozkem oknu krajše, da puščica izbirnika ne porine kopij v novo vrstico
        let room = if narrow(ui.ctx()) { 21 } else { 44 };
        let pick = theme::button(shorten(&name, room)).picker().min_size(egui::vec2(200.0, 37.0));
        if ui.add(pick).on_hover_text(format!("{name}\nKlikni za izbiro druge pole.")).clicked() {
            self.dialog = Some(Dialog::Sheets { query: String::new() });
        }
        ui.label("Tiskalnik");
        let selected = match self.state.cfg.printer.as_str() {
            "" => "ni izbran".to_string(),
            p => shorten(p, 26),
        };
        let width = if narrow(ui.ctx()) { 170.0 } else { 200.0 };
        theme::combo("tiskalnik").width(width).selected_text(selected).show_ui(ui, |ui| {
            for p in &self.printers {
                ui.selectable_value(&mut self.state.cfg.printer, p.clone(), p);
            }
        });
        if ui.add_enabled(self.printer_list.is_none(), egui::Button::new("Osveži")).on_hover_text("Še enkrat poišče priključene tiskalnike.").clicked() {
            self.refresh_printers(ui.ctx());
        }
        if ui.add_enabled(self.printer_ready(), egui::Button::new("Nastavitve...")).on_hover_text("Nastavitve tiskalnika (papir, kakovost).").clicked() {
            self.printer_settings();
        }
        if ui.button("Kalibracija...").on_hover_text("Popravi zamik, če nalepke niso natisnjene na pravo mesto.").clicked() {
            self.dialog = Some(Dialog::calibration());
        }
        if self.state.overprint_design().is_some()
            && ui.button("Zamik besedila...").on_hover_text("Premakne besedilo glede na sliko na predtiskani nalepki.").clicked()
        {
            self.dialog = Some(Dialog::TextOffset);
        }
        ui.label("Kopije");
        let mut copies = self.state.copies();
        if ui.add(egui::DragValue::new(&mut copies).range(1..=99).speed(0.05)).changed() {
            self.state.cfg.copies = copies;
        }
    }

    fn output_row(&mut self, ui: &mut egui::Ui, allowed: bool) {
        let ctx = ui.ctx().clone();
        let idle = self.job.is_none();
        let ready = self.printer_ready();
        // manjkajo samo obvezni podatki: gumbi ostanejo živi in najprej vprašajo za potrditev
        let confirm = !allowed && idle && self.state.confirmable();
        let enabled = (allowed || confirm) && idle;
        for (format, text) in [(Format::Pdf, "Shrani PDF"), (Format::Png, "Shrani PNG"), (Format::Svg, "Shrani SVG")] {
            if !ui.add_enabled(enabled, theme::button(text)).clicked() {
                continue;
            }
            if confirm {
                self.dialog = Some(Dialog::PrintAnyway(After::Unlock));
            } else {
                let (name, pages) = (self.state.file_name(format.extension()), self.state.export_pages());
                self.save_file(&ctx, format, &name, pages, false);
            }
        }
        let shop = ui.add_enabled(enabled && self.state.overprint_design().is_none(), theme::button("Za tiskarno..."));
        if shop.on_hover_text("PDF s prelivom in obreznimi oznakami ter posebej linija reza.").clicked() {
            self.dialog = Some(if confirm { Dialog::PrintAnyway(After::Unlock) } else { Dialog::Shop { whole_page: false } });
        }
        ui.label("PNG");
        theme::combo("dpi").width(80.0).selected_text(format!("{} dpi", self.state.png_dpi)).show_ui(ui, |ui| {
            for dpi in [300, 600] {
                ui.selectable_value(&mut self.state.png_dpi, dpi, format!("{dpi} dpi"));
            }
        });
        if ui.button("Dnevnik tiska...").on_hover_text("Kaj je bilo natisnjeno in kdaj.").clicked() {
            self.dialog = Some(self.open_log());
        }
        ui.end_row();
        // na začetku vrstice: izbirnik na desnem robu ne bi prešel v novo in bi bil odrezan
        if self.state.design_bleed() > 0.0 {
            ui.label("Preliv pri tisku");
            self.bleed_picker(ui, 180.0);
        }
        ui.checkbox(&mut self.state.apply_offsets, "Uporabi zamike tiskalnika").on_hover_text(
            "Velja za PDF, PNG in SVG. Brez kljukice so nalepke na merah proizvajalca pole. \
             Tisk vedno uporabi zamike.",
        );
        if !self.state.sheet().die_cut {
            ui.checkbox(&mut self.state.cfg.style.cut_lines, "Črte za rez");
            ui.checkbox(&mut self.state.cfg.style.crop_marks, "Obrezne oznake");
        }
        ui.checkbox(&mut self.state.cfg.style.mirror, "Zrcali stran");
        // glavni gumb je tako kot povsod spodaj desno
        if ui.available_size_before_wrap().x < 200.0 {
            ui.end_row();
        }
        let room = egui::vec2(ui.available_size_before_wrap().x, 43.0);
        ui.allocate_ui_with_layout(room, egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let button = theme::primary_button("Natisni").icon(theme::Icon::Printer).min_size(egui::vec2(180.0, 43.0));
            if ui.add_enabled(enabled && ready, button).clicked() {
                if confirm {
                    self.dialog = Some(Dialog::PrintAnyway(After::Print));
                } else {
                    self.ask_print();
                }
            }
        });
    }
}

/// Okno blizu najmanjše velikosti: plošče in vrstice so ožje.
fn narrow(ctx: &egui::Context) -> bool {
    ctx.screen_rect().width() < 1250.0
}

/// Predolgo ime skrajša s tremi pikami.
fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max.saturating_sub(3)).collect();
    format!("{}...", cut.trim_end())
}
