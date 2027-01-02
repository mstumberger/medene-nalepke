//! Preprosti način, 3. korak: koliko nalepk, katera pola in tiskalnik; pola se zapolni sama.
use super::dialogs::{After, Dialog};
use crate::app::batch_form;
use super::theme::{Icon, Tone};
use super::{labels_phrase, shorten, theme, App, Nav};
use crate::app::session::Window;
use crate::output::Format;
use crate::rules;
use eframe::egui::{self, RichText};

const WIDTH: f32 = 424.0;
/// Razlaga izbire preliva pri tisku.
const BLEED_HELP: &str = "Manjši preliv porabi manj črnila. Pri 0 mm se ob majhnem zamiku pokaže bel rob; po nastavitvi položaja je dobra vrednost okrog 1 mm.";

impl App {
    pub(super) fn simple(&self) -> bool {
        !self.state.cfg.advanced
    }

    /// Na poli so različne nalepke, sestavljene v naprednem načinu: uporabnik izbere, kaj se natisne.
    /// Dokler ne izbere, zaslona za oknom ni mogoče uporabljati.
    pub(super) fn leftover_dialog(&mut self, ctx: &egui::Context) {
        let name = self.state.template().name.clone();
        let (mut replace, mut keep) = (false, false);
        let closed = theme::modal(ctx, "nalepke-od-prej", "Na poli so še nalepke od prej", 520.0, |ui| {
            ui.add(egui::Label::new(format!("Na poli so različne nalepke, ki si jih sestavil prej. Zdaj si izbral nalepko »{name}«. Kaj želiš?")).wrap());
            ui.add_space(12.0);
            let wide = egui::vec2(ui.available_width(), 48.0);
            replace = ui.add(theme::primary_button("Natisni izbrano nalepko").min_size(wide)).clicked();
            ui.add(egui::Label::new(theme::muted("Na vseh mestih bo izbrana nalepka. Prejšnjo polo lahko še vrneš z gumbom »Razveljavi«.")).wrap());
            ui.add_space(8.0);
            keep = ui.add(theme::button("Obdrži prejšnjo polo").min_size(wide)).clicked();
            ui.add(egui::Label::new(theme::muted("Vklopi se »Napredno«, kjer vidiš, kaj je na poli, in jo lahko natisneš.")).wrap());
        });
        if replace {
            self.state.replace_leftover();
        } else if keep {
            self.state.cfg.advanced = true;
        } else if closed {
            // brez odločitve se ne zgodi nič: nazaj na podatke izbrane nalepke
            self.nav = Some(Nav::Fill);
        }
    }

    /// Izbira "Preliv pri tisku" od 0 mm do preliva dizajna, po pol milimetra. Pri dizajnu brez
    /// preliva (in pri dotisku besedila) je ni.
    pub(super) fn bleed_picker(&mut self, ui: &mut egui::Ui, width: f32) -> Option<egui::Response> {
        let most = self.state.design_bleed();
        if most <= 0.0 {
            return None;
        }
        let mm = |v: f64| format!("{} mm", v.to_string().replace('.', ","));
        let as_design = format!("kot v dizajnu ({})", mm(most));
        let current = self.state.print_bleed().filter(|b| *b < most);
        let mut chosen = current;
        let shown = current.map_or_else(|| as_design.clone(), mm);
        let combo = theme::combo("preliv-pri-tisku").width(width).selected_text(shown).show_ui(ui, |ui| {
            ui.selectable_value(&mut chosen, None, as_design);
            let mut v = ((most * 2.0).ceil() - 1.0) / 2.0;
            while v >= 0.0 {
                ui.selectable_value(&mut chosen, Some(v), mm(v));
                v -= 0.5;
            }
        });
        if chosen != current {
            self.state.set_print_bleed(chosen);
        }
        Some(combo.response.on_hover_text(BLEED_HELP))
    }

    pub(super) fn simple_panels(&mut self, ctx: &egui::Context) {
        self.simple_buttons(ctx);
        egui::SidePanel::left("preprosti-tisk").frame(theme::panel_frame()).exact_width(WIDTH).resizable(false).show_separator_line(false).show(ctx, |ui| {
            let out = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 14.0);
                self.simple_form(ui);
            });
            theme::scroll_fade(ui, &out, theme::PAGE_BG);
        });
        let frame = egui::Frame::new().fill(theme::CANVAS_BG.get()).inner_margin(egui::Margin { left: 16, right: 8, top: 12, bottom: 8 });
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let pages = self.state.pages();
                if pages > 1 {
                    if ui.add_enabled(self.state.page > 0, theme::button("Prejšnja stran")).on_hover_text("Pokaže prejšnjo stran.").clicked() {
                        self.state.set_page(self.state.page - 1);
                    }
                    ui.label(format!("Stran {} od {pages}", self.state.page + 1));
                    if ui.add_enabled(self.state.page + 1 < pages, theme::button("Naslednja stran")).on_hover_text("Pokaže naslednjo stran.").clicked() {
                        self.state.set_page(self.state.page + 1);
                    }
                } else {
                    ui.label(RichText::new("Tako bo videti natisnjena pola.").color(theme::MUTED));
                }
            });
            self.page_area(ui);
        });
    }

    fn simple_form(&mut self, ui: &mut egui::Ui) {
        theme::title(ui, "Tiskanje");
        ui.add_space(4.0);
        theme::card(ui, |ui| self.count_form(ui));
        theme::card(ui, |ui| self.start_form(ui));
        theme::card(ui, |ui| self.paper_form(ui));
        theme::card(ui, |ui| self.place_form(ui));
        ui.add_space(8.0);
    }

    /// Koliko nalepk, tudi izračunano iz kilogramov.
    fn count_form(&mut self, ui: &mut egui::Ui) {
        theme::field_label(ui, "Koliko nalepk?");
        let capacity = self.state.capacity();
        let whole = capacity - self.state.cfg.start_slot.min(capacity - 1);
        let mut count = self.state.cfg.count;
        if ui.radio(count == 0, RichText::new(format!("Vsa prazna mesta na poli ({whole})")).size(theme::LABEL)).clicked() {
            count = 0;
        }
        ui.horizontal(|ui| {
            if ui.radio(count > 0, RichText::new("Število:").size(theme::LABEL)).clicked() && count == 0 {
                count = whole;
            }
            if ui.add_enabled(count > 1, theme::step_button(Icon::Minus).named("Manj")).on_hover_text("Ena manj").clicked() {
                count -= 1;
            }
            let mut shown = if count == 0 { whole } else { count };
            let field = egui::DragValue::new(&mut shown).range(1..=self.state.max_labels()).speed(0.2);
            if ui.add_sized([70.0, 40.0], field).on_hover_text("Klikni in vpiši število.").changed() {
                count = shown;
            }
            if ui.add(theme::step_button(Icon::Plus).named("Več")).on_hover_text("Ena več").clicked() {
                count = (shown + 1).min(self.state.max_labels());
            }
        });
        let fields = &self.state.cfg.fields;
        let labels = if count == 0 { whole } else { count };
        if let Some(n) = batch_form::calculator(ui, labels, &fields.quantity, fields.product.group(), self.state.max_labels(), &mut self.amount) {
            count = n;
        }
        self.state.cfg.count = count;
    }

    /// Koliko mest na poli je že porabljenih.
    fn start_form(&mut self, ui: &mut egui::Ui) {
        theme::field_label(ui, "Je pola že načeta?");
        let capacity = self.state.capacity();
        let mut skip = self.state.cfg.start_slot.min(capacity - 1);
        ui.horizontal(|ui| {
            ui.label("Preskoči prvih");
            if ui.add_enabled(skip > 0, theme::step_button(Icon::Minus).named("Manj")).on_hover_text("Eno mesto manj").clicked() {
                skip -= 1;
            }
            ui.add_sized([60.0, 40.0], egui::DragValue::new(&mut skip).range(0..=capacity - 1).speed(0.1)).on_hover_text("Koliko nalepk na začetku pole je že porabljenih.");
            if ui.add_enabled(skip + 1 < capacity, theme::step_button(Icon::Plus).named("Več")).on_hover_text("Eno mesto več").clicked() {
                skip += 1;
            }
            ui.label("mest");
        });
        self.state.cfg.start_slot = skip;
        ui.add(egui::Label::new(theme::muted(if skip == 0 { "Pola je cela. Pri načeti poli lahko tudi klikneš na sliki prvo prazno mesto." } else { "Štej od leve proti desni, od zgoraj navzdol. Za celo polo nastavi 0." })).wrap());
    }

    /// Pola in tiskalnik.
    fn paper_form(&mut self, ui: &mut egui::Ui) {
        theme::field_label(ui, "Pola z nalepkami");
        if let Some(text) = self.sheet_reminder() {
            ui.add(egui::Label::new(text).wrap());
        }
        let name = self.state.sheet().name;
        let wide = egui::vec2(ui.available_width(), 40.0);
        if ui.add(theme::button(&name).picker().min_size(wide)).on_hover_text("Klikni za izbiro druge pole.").clicked() {
            self.dialog = Some(Dialog::Sheets { query: String::new() });
        }

        theme::field_label(ui, "Tiskalnik");
        let selected = match self.state.cfg.printer.as_str() {
            "" => "ni izbran".to_string(),
            p => p.to_string(),
        };
        // brez skrajšanja bi dolgo ime razširilo kartico čez rob plošče
        let combo = theme::combo("tiskalnik-preprosto").width(ui.available_width()).truncate().selected_text(selected.as_str());
        let combo = combo.show_ui(ui, |ui| {
            for p in &self.printers {
                ui.selectable_value(&mut self.state.cfg.printer, p.clone(), p);
            }
        });
        combo.response.on_hover_text(selected);
        ui.horizontal(|ui| {
            let idle = self.printer_list.is_none();
            if ui.add_enabled(idle, theme::button("Osveži")).on_hover_text("Še enkrat poišče priključene tiskalnike.").clicked() {
                self.refresh_printers(ui.ctx());
            }
            if (crate::print::HAS_DRIVER_DIALOG || crate::print::HAS_PRINTER_OPTIONS)
                && ui.add_enabled(self.printer_ready(), theme::button("Nastavitve tiskalnika...")).on_hover_text("Odpre okno tiskalnika (papir, kakovost).").clicked()
            {
                self.printer_settings();
            }
        });
        if let Some(e) = &self.printer_error {
            theme::notice(ui, Tone::Warn, e);
        }
    }

    /// Položaj tiska in preliv.
    fn place_form(&mut self, ui: &mut egui::Ui) {
        theme::field_label(ui, "Ali se nalepke natisnejo na pravo mesto?");
        ui.horizontal_wrapped(|ui| {
            if ui.add(theme::button("Preizkusna stran...")).on_hover_text("Natisne obrise nalepk na navaden papir, da jih primerjaš s polo.").clicked() {
                self.dialog = Some(Dialog::TestPage { calibrating: false });
            }
            if ui.add(theme::button("Nastavi položaj...")).on_hover_text("Če je tisk zamaknjen, tukaj popraviš zamik.").clicked() {
                self.dialog = Some(Dialog::calibration());
            }
        });
        if self.state.overprint_design().is_some() {
            ui.add(egui::Label::new("Nalepka je že potiskana. Preveri, ali pride besedilo na pravo mesto med že natisnjene besede.").wrap());
            if ui.add(theme::button("Zamik besedila...")).on_hover_text("Stran za preverjanje na navadnem papirju in premik besedila.").clicked() {
                self.dialog = Some(Dialog::TextOffset);
            }
        }
        if self.state.design_bleed() > 0.0 {
            theme::field_label(ui, "Preliv pri tisku");
            self.bleed_picker(ui, ui.available_width());
            ui.add(egui::Label::new(theme::muted(BLEED_HELP)).wrap());
        }
    }

    fn simple_buttons(&mut self, ctx: &egui::Context) {
        let mut blockers = self.state.blockers();
        // vse nalepke so enake, zato naštevanje mest samo moti
        for b in &mut blockers {
            if let Some((_, text)) = b.split_once(": ").filter(|(place, _)| place.starts_with("Mest") || place.starts_with("Stran")) {
                *b = text.to_string();
            }
        }
        // »Čebelarji« so v meniju; tu je gumb kar ob sporočilu, izbira obstoječega pa je korak nazaj
        let nobody = self.state.cfg.profiles.is_empty();
        let packer = blockers.iter().any(|b| b.contains(rules::PACKER_FIX));
        for b in &mut blockers {
            let there = if nobody { "" } else { "Klikni »Nazaj na podatke« in izberi čebelarja." };
            *b = b.replace(rules::PACKER_FIX, there).trim_end().to_string();
        }
        let advice = self.state.advice();
        let paper = self.state.paper_note();
        egui::TopBottomPanel::bottom("preprosti-gumbi").frame(theme::footer_frame()).show(ctx, |ui| {
            let hints: Vec<String> = advice.iter().chain(&paper).cloned().collect();
            // prazno drsno območje bi vrstico povečalo za razmik in bi med koraki poskočila
            if !blockers.is_empty() || !hints.is_empty() {
                egui::ScrollArea::vertical().max_height(110.0).min_scrolled_height(110.0).auto_shrink([false, true]).show(ui, |ui| {
                    for (tone, lines) in [(Tone::Error, &blockers), (Tone::Warn, &hints)] {
                        if !lines.is_empty() {
                            theme::notice_box(ui, tone, |ui| {
                                for text in lines {
                                    ui.add(egui::Label::new(RichText::new(text).color(tone.ink())).wrap());
                                }
                                if tone == Tone::Error && packer && nobody {
                                    let add = ui.add(theme::button("Vpiši čebelarja..."));
                                    if add.on_hover_text("Ime in naslov sta na nalepki obvezna.").clicked() {
                                        self.window = Some(Window::NewProfile);
                                    }
                                }
                            });
                        }
                    }
                });
            }
            ui.horizontal(|ui| {
                if ui.add(theme::button("Nazaj na podatke").icon(Icon::Back)).on_hover_text("Popravi, kar piše na nalepki.").clicked() {
                    self.nav = Some(Nav::Fill);
                }
                let idle = self.job.is_none();
                // manjkajo samo obvezni podatki: gumba ostaneta živa in najprej vprašata za potrditev
                let confirm = !blockers.is_empty() && idle && self.state.confirmable();
                let ok = (blockers.is_empty() || confirm) && idle;
                let ready = self.printer_ready();
                // brez tiskalnika je »Shrani PDF« glavni gumb, na mestu gumba »Natisni«
                let pdf_first = !ready && self.printer_list.is_none();
                let mut save = false;
                let pdf_help = "Shrani polo v datoteko, da jo natisneš drugje.";
                let fix = "Najprej popravi, kar piše z rdečo.";
                if !pdf_first {
                    let button = ui.add_enabled(ok, theme::button("Shrani PDF"));
                    save = button.on_hover_text(pdf_help).on_disabled_hover_text(fix).clicked();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let size = egui::vec2(180.0, 46.0);
                    if pdf_first {
                        let button = ui.add_enabled(ok, theme::primary_button("Shrani PDF").min_size(size));
                        save = button.on_hover_text(pdf_help).on_disabled_hover_text(fix).clicked();
                    } else {
                        let print = ui.add_enabled(ok && ready, theme::primary_button("Natisni").icon(Icon::Printer).min_size(size));
                        if print.on_disabled_hover_text(fix).clicked() {
                            if confirm {
                                self.dialog = Some(Dialog::PrintAnyway(After::Print));
                            } else {
                                self.ask_print();
                            }
                        }
                    }
                    if !ready && blockers.is_empty() {
                        theme::status(ui, Tone::Warn, "Tiskalnik ni izbran. Shraniš lahko PDF.");
                    } else if blockers.is_empty() {
                        let mut text = format!("Pripravljeno: {}", labels_phrase(self.state.filled_count()));
                        // tiskalnik je v ozkem oknu pod robom; pred klikom mora biti viden
                        if ui.available_width() >= 420.0 {
                            text = format!("{text}, tiskalnik {}", shorten(&self.state.cfg.printer, 24));
                        }
                        theme::status(ui, Tone::Good, &text);
                    }
                });
                if save && confirm {
                    self.dialog = Some(Dialog::PrintAnyway(After::Pdf));
                } else if save {
                    let (name, pages) = (self.state.file_name(Format::Pdf.extension()), self.state.export_pages());
                    self.save_file(ctx, Format::Pdf, &name, pages, false);
                }
            });
        });
    }
}
