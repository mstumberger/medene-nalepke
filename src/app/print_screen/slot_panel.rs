//! Desna plošča: izbrana mesta (dizajn, hitri popravek, svetlost) in seznam težav.
use super::library::years;
use super::{theme, App};
use crate::app::product_form::{self, Needs};
use crate::app::profiles::{self, Pick};
use crate::model::{Date, Group};
use eframe::egui::{self, RichText};
use std::ops::RangeInclusive;

const WIDTH: f32 = 290.0;
const NARROW_WIDTH: f32 = 260.0;
/// Širina izbirnika z besedo ob polju s predlogi.
const CHOOSE_W: f32 = 90.0;

pub fn text_field(ui: &mut egui::Ui, text: &mut String, hint: &str) -> egui::Response {
    let mut field = egui::TextEdit::singleline(text).hint_text(theme::placeholder(hint)).desired_width(f32::INFINITY).margin(egui::vec2(10.0, 8.0));
    if roomy(ui) {
        // enako kot izbirniki ob njih
        field = field.font(egui::FontId::proportional(theme::LABEL)).margin(egui::vec2(14.0, 8.0));
    }
    ui.add(field)
}

/// Preprosti obrazci imajo zračne mere, plošče naprednega načina (`theme::dense`) pa goste.
pub fn roomy(ui: &egui::Ui) -> bool {
    ui.spacing().interact_size.y >= 36.0
}

/// Vnosno polje s spustnim seznamom predlogov na desni, oboje znotraj širine plošče.
/// Vrne odziv polja.
pub fn field_with_choices(ui: &mut egui::Ui, id: &str, value: &mut String, choices: &[&str]) -> egui::Response {
    let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
        // beseda pove, kaj puščica ponuja; v ozki plošči bi polje postalo premajhno
        let named = row.x - CHOOSE_W - ui.spacing().item_spacing.x >= 140.0;
        let (width, text) = if named { (CHOOSE_W, "Izberi") } else { (16.0, "") };
        theme::combo(id).width(width).selected_text(text).show_ui(ui, |ui| {
            for choice in choices {
                ui.selectable_value(value, choice.to_string(), *choice);
            }
        });
        text_field(ui, value, "")
    })
    .inner
}

/// Oznake treh spustnih seznamov datuma na enem obrazcu.
pub fn number_combo_ids(form: &str) -> [String; 3] {
    ["dan", "mesec", "leto"].map(|part| format!("{form}-{part}"))
}

const MONTH_NAMES: [&str; 12] =
    ["januar", "februar", "marec", "april", "maj", "junij", "julij", "avgust", "september", "oktober", "november", "december"];

fn number_combo(ui: &mut egui::Ui, id: &str, value: &mut u32, range: RangeInclusive<u32>) -> egui::Response {
    let months = *range.end() == 12;
    // dovolj visoko za vseh 12 mesecev
    let combo = theme::combo(id).width(28.0).height(560.0).selected_text(value.to_string());
    combo.show_ui(ui, |ui| {
        if months {
            // nižje vrstice (pisava ostane), da je vseh 12 vidnih tudi v nizkem oknu
            ui.spacing_mut().interact_size.y = 28.0;
            ui.spacing_mut().button_padding.y = 2.0;
            ui.spacing_mut().item_spacing.y = 2.0;
        }
        // ob odprtju se seznam zapelje na izbrano vrednost
        let (key, pass) = (egui::Id::new(("odprt-seznam", id)), ui.ctx().cumulative_pass_nr());
        let before = ui.data(|d| d.get_temp::<u64>(key));
        let opened = before.is_none_or(|p| p + 2 < pass);
        ui.data_mut(|d| d.insert_temp(key, pass));
        for v in range {
            let name = if months { format!("{v} - {}", MONTH_NAMES[v as usize - 1]) } else { v.to_string() };
            let item = ui.selectable_value(value, v, name);
            if opened && v == *value {
                item.scroll_to_me(Some(egui::Align::Center));
            }
        }
    })
    .response
}

/// Izbira celega datuma: dan, mesec in leto.
pub fn full_date_row(ui: &mut egui::Ui, ids: &[String; 3], date: &mut Date) {
    if roomy(ui) {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.spacing_mut().interact_size.y = theme::HIT;
        ui.spacing_mut().button_padding.x = 10.0;
    } else {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.spacing_mut().button_padding.x = 6.0;
    }
    number_combo(ui, &ids[0], &mut date.day, 1..=31);
    number_combo(ui, &ids[1], &mut date.month, 1..=12);
    theme::combo(&ids[2]).width(48.0).selected_text(date.year.to_string()).show_ui(ui, |ui| {
        let now = Date::today().year;
        for year in now - 3..=now + 1 {
            ui.selectable_value(&mut date.year, year, year.to_string());
        }
    });
}

/// Izbira datuma "uporabno najmanj do".
pub fn date_row(ui: &mut egui::Ui, ids: &[String; 3], date: &mut Date) {
    // napačen datum je označen na samih seznamih
    let wrong = date.year == 0 || !date.is_valid();
    let frame = |ui: &egui::Ui, r: &egui::Response| {
        if wrong {
            let stroke = egui::Stroke::new(2.0_f32, theme::RED);
            ui.painter().rect_stroke(r.rect.expand(1.0), 6.0, stroke, egui::StrokeKind::Outside);
        }
    };
    ui.horizontal(|ui| {
        ui.set_min_height(40.0);
        // trije seznami morajo iti tudi v ožjo desno ploščo
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.spacing_mut().button_padding.x = 6.0;
        if roomy(ui) {
            // višina vrstice, da polja niso za piko zamaknjena
            ui.spacing_mut().interact_size.y = theme::HIT;
        }
        if date.day > 0 {
            let r = number_combo(ui, &ids[0], &mut date.day, 1..=31);
            frame(ui, &r);
        }
        if date.month > 0 {
            let r = number_combo(ui, &ids[1], &mut date.month, 1..=12);
            frame(ui, &r);
        }
        let year = theme::combo(&ids[2]).width(48.0).selected_text(if date.year == 0 { "leto".to_string() } else { date.year.to_string() }).show_ui(ui, |ui| {
            for year in years() {
                ui.selectable_value(&mut date.year, year, year.to_string());
            }
        });
        frame(ui, &year.response);
    });
    // obvestilo je pred ploščicami, da je vidno brez drsenja
    if date.year == 0 {
        theme::notice(ui, theme::Tone::Error, "Izberi rok uporabe.");
    } else if !date.is_valid() {
        theme::notice(ui, theme::Tone::Error, "Ta datum ne obstaja. Popravi dan ali mesec.");
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 6.0);
        let shown = (date.day > 0, date.month > 0);
        if theme::chip(ui, shown.0, "z dnem").on_hover_text("Uporabno najmanj do 31. 12. 2028").clicked() && !shown.0 {
            date.month = if shown.1 { date.month } else { 12 };
            date.day = Date::days_in_month(date.month, date.year);
        }
        if theme::chip(ui, !shown.0 && shown.1, "samo mesec").on_hover_text("Uporabno najmanj do konca decembra 2028; lot je obvezen").clicked() {
            (date.day, date.month) = (0, if shown.1 { date.month } else { 12 });
        }
        if theme::chip(ui, !shown.1, "samo leto").on_hover_text("Uporabno najmanj do konca 2028; lot je obvezen").clicked() {
            (date.day, date.month) = (0, 0);
        }
    });
}

impl App {
    pub(super) fn slot_panel(&mut self, ctx: &egui::Context) {
        let width = if super::narrow(ctx) { NARROW_WIDTH } else { WIDTH };
        egui::SidePanel::right("mesto").frame(theme::panel_frame().inner_margin(egui::Margin { left: 14, right: 4, top: 10, bottom: 0 })).exact_width(width).resizable(false).show(ctx, |ui| {
            theme::dense(ui);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 12.0);
                self.selection(ui);
                self.problem_list(ui);
                if crate::print::HAS_PRINTER_OPTIONS {
                    ui.add_space(12.0);
                    // v ozki plošči gre naslov v dve vrstici; širši bi razrinil polja čez rob
                    ui.add(egui::Label::new(RichText::new("Nastavitve tiskalnika").font(theme::display(theme::SECTION))).wrap());
                    self.printer_options_ui(ui, "plosca");
                }
                ui.add_space(12.0);
            });
        });
    }

    fn selection(&mut self, ui: &mut egui::Ui) {
        let selected = self.state.selected_slots();
        let title = match selected.as_slice() {
            [] => "Izbrano mesto".to_string(),
            [one] => self.state.slot_name(*one),
            more => format!("Izbranih mest: {}", more.len()),
        };
        ui.label(RichText::new(title).font(theme::display(theme::SECTION)));
        if selected.is_empty() {
            ui.add(egui::Label::new(theme::muted(
                "Klikni mesto na poli. Ctrl-klik doda mesto, Shift-klik izbere obseg, dvojni klik odpre popravek.",
            ))
            .wrap());
            return;
        }
        let filled: Vec<usize> = selected.iter().copied().filter(|i| self.state.slot(*i).is_some()).collect();
        if filled.len() < selected.len() {
            let can = self.state.misfit(&self.state.cfg.template_id).is_none();
            if ui.add_enabled(can, egui::Button::new("Zapolni prazna izbrana")).on_hover_text("Trenutno vsebino da na izbrana prazna mesta.").clicked() {
                let content = self.state.current_content();
                for &i in selected.iter().filter(|i| !filled.contains(i)) {
                    self.state.set(i, content.clone());
                }
            }
        }
        // glavno mesto, katerega vrednosti so prikazane
        let shown = self.state.primary.filter(|i| filled.contains(i)).or_else(|| filled.first().copied());
        let Some(content) = shown.and_then(|i| self.state.slot(i)).cloned() else {
            ui.label(theme::muted("Mesto je prazno."));
            return;
        };
        if filled.len() > 1 {
            ui.add(egui::Label::new(theme::muted("Sprememba polja velja za vsa zapolnjena izbrana mesta.")).wrap());
        }
        for i in filled.iter().copied() {
            let problems = self.state.slot_problems(i);
            if !problems.is_empty() {
                let text = format!("{}: {}", self.state.slot_name(i), problems.join(" "));
                theme::notice(ui, theme::Tone::Error, &text);
                break;
            }
        }

        ui.add_space(6.0);
        ui.label("Dizajn");
        let mut design = content.design_id.clone();
        let name = self.state.design(&design).map_or_else(|| "(ni več)".to_string(), |d| d.name.clone());
        theme::combo("dizajn-mesta").width(ui.available_width() - 8.0).truncate().selected_text(name).show_ui(
            ui,
            |ui| {
                for (id, reason) in self.state.design_list() {
                    let Some(d) = self.state.design(&id) else { continue };
                    let item = egui::SelectableLabel::new(id == design, &d.name);
                    let response = ui.add_enabled(reason.is_none(), item);
                    if response.on_disabled_hover_text(reason.unwrap_or_default()).clicked() {
                        design = id;
                    }
                }
            },
        );
        if design != content.design_id {
            self.state.apply_design_to(&filled, &design);
        }

        let needs = self.state.design(&content.design_id).map_or_else(|| Needs::of(&self.state.template().template), |d| Needs::of(&d.template));
        self.quick_edit(ui, &filled, &content.fields, &needs);

        ui.add_space(6.0);
        ui.label("Svetlost barv");
        let mut percent = (content.brightness * 100.0).round() as i32;
        if ui.add(egui::Slider::new(&mut percent, -30..=30).suffix(" %")).changed() {
            self.state.edit_slots(&filled, |c| c.brightness = f64::from(percent) / 100.0);
        }

        ui.add_space(8.0);
        if ui.button("Odpri dizajn v urejevalniku").on_hover_text("Spremeni videz te nalepke.").clicked() && self.state.design(&content.design_id).is_some() {
            self.nav = Some(super::Nav::Edit(content.design_id.clone()));
        }
        if ui.button("Počisti").on_hover_text("Odstrani nalepko s tega mesta.").clicked() {
            self.state.clear_selected();
        }
    }

    /// Popravek vsebine neposredno na mestu; spremeni se samo popravljeno polje.
    fn quick_edit(&mut self, ui: &mut egui::Ui, filled: &[usize], shown: &crate::model::Fields, needs: &Needs) {
        let mut f = shown.clone();
        ui.add_space(6.0);
        let group = shown.product.group();
        ui.label(product_form::kind_title(group));
        let field = product_form::kind(ui, "med-mesta", &mut f, needs);
        if std::mem::take(&mut self.focus_edit) {
            field.request_focus();
            field.scroll_to_me(Some(egui::Align::Center));
        }
        product_form::cold(ui, &mut f, needs);
        if group == Group::Honey && needs.extras {
            ui.checkbox(&mut f.subtitle_on, "Angleški podnaslov");
            ui.add_enabled_ui(f.subtitle_on, |ui| text_field(ui, &mut f.subtitle, ""));
        }
        ui.label(product_form::quantity_title(group));
        field_with_choices(ui, "kolicina-mesta", &mut f.quantity, f.product.quantities());
        if group == Group::Spirits {
            ui.label("Alkohol");
            product_form::alcohol(ui, &mut f);
        }
        if needs.date {
            ui.label("Uporabno najmanj do");
            date_row(ui, &number_combo_ids("mesto"), &mut f.best_before);
        }
        ui.label("Lot");
        text_field(ui, &mut f.lot, "");
        if needs.country || group != Group::Spirits {
            ui.label("Država porekla");
            product_form::origin(ui, "pokrajina-mesta", &mut f, needs);
        }
        ui.label("Čebelar");
        match profiles::picker(ui, "cebelar-mesta", &self.state.cfg, &shown.profile) {
            Some(Pick::Use(id)) => self.state.apply_profile_to(filled, &id),
            Some(Pick::Open(window)) => self.window = Some(window),
            None => {}
        }

        if f == *shown {
            return;
        }
        if f.product != shown.product {
            self.state.edit_slots(filled, |c| {
                if c.fields.product.group() == group {
                    c.fields.set_product(f.product);
                }
            });
        }
        if f.kind != shown.kind {
            self.state.edit_slots(filled, |c| super::state::set_kind(&mut c.fields, &f.kind));
        }
        self.state.edit_slots(filled, |c| {
            let to = &mut c.fields;
            if f.subtitle_on != shown.subtitle_on {
                to.subtitle_on = f.subtitle_on;
            }
            if f.subtitle != shown.subtitle {
                to.subtitle.clone_from(&f.subtitle);
            }
            if f.quantity != shown.quantity {
                to.quantity.clone_from(&f.quantity);
            }
            if f.best_before != shown.best_before {
                to.best_before = f.best_before;
            }
            if f.lot != shown.lot {
                to.lot.clone_from(&f.lot);
            }
            if f.region != shown.region {
                to.region.clone_from(&f.region);
            }
            if f.alcohol != shown.alcohol {
                to.alcohol.clone_from(&f.alcohol);
            }
            if f.cold != shown.cold {
                to.cold = f.cold;
            }
            if f.country != shown.country {
                to.country.clone_from(&f.country);
            }
        });
    }

    fn problem_list(&mut self, ui: &mut egui::Ui) {
        if self.state.filled_count() == 0 {
            return;
        }
        let blockers = self.state.blockers();
        if blockers.is_empty() {
            return;
        }
        ui.add_space(10.0);
        theme::notice_box(ui, theme::Tone::Error, |ui| {
            ui.label(RichText::new("Težave").font(theme::bold(theme::LABEL)).color(theme::RED));
            for line in blockers {
                ui.add(egui::Label::new(RichText::new(line).size(theme::HINT)).wrap());
            }
        });
    }
}
