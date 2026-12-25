//! Leva plošča: knjižnica dizajnov in vsebin ter obrazec trenutne vsebine.
use super::dialogs::Dialog;
use super::slot_panel::{date_row, number_combo_ids, text_field};
use super::{theme, App};
use crate::app::Thumbs;
use crate::app::batch_form;
use crate::app::product_form::{self, Needs};
use crate::app::profiles::{self, Pick};
use crate::model::{Date, Group};
use eframe::egui::{self, RichText};

const WIDTH: f32 = 320.0;
const NARROW_WIDTH: f32 = 280.0;
const THUMB: f32 = 64.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Designs,
    Records,
}

impl App {
    pub(super) fn library_panel(&mut self, ctx: &egui::Context) {
        let width = if super::narrow(ctx) { NARROW_WIDTH } else { WIDTH };
        egui::SidePanel::left("knjiznica").frame(theme::panel_frame().inner_margin(egui::Margin { left: 14, right: 4, top: 10, bottom: 0 })).exact_width(width).resizable(false).show(ctx, |ui| {
            theme::dense(ui);
            ui.label(RichText::new("Knjižnica").font(theme::display(theme::SECTION)));
            theme::segmented(ui, &mut self.tab, &[(Tab::Designs, "Dizajni"), (Tab::Records, "Vsebine")]);
            let fields = &self.state.cfg.fields;
            let summary = format!("Trenutno: {} {}, {}", fields.kind.trim(), fields.quantity.trim(), fields.lot.trim());
            ui.add(egui::Label::new(theme::muted(summary)).truncate());
            let missing = self.state.cfg.fields.missing();
            if !missing.is_empty() {
                let text = format!("Vsebini manjka: {}.", missing.join(", "));
                ui.add(egui::Label::new(RichText::new(text).color(theme::RED).size(theme::HINT)).wrap());
                if self.tab == Tab::Designs && ui.button("Vpiši podatke").on_hover_text("Odpre vnos podatkov za nalepko.").clicked() {
                    self.tab = Tab::Records;
                }
            }
            ui.add_space(2.0);
            egui::ScrollArea::vertical().id_salt(("knjiznica", self.tab == Tab::Designs)).auto_shrink([false, false]).show(
                ui,
                |ui| {
                    // prostor za drsnik na desni
                    ui.set_max_width(ui.available_width() - 12.0);
                    match self.tab {
                        Tab::Designs => self.designs(ui),
                        Tab::Records => self.records(ui),
                    }
                    ui.add_space(12.0);
                },
            );
        });
    }

    fn designs(&mut self, ui: &mut egui::Ui) {
        for (id, reason) in self.state.design_list() {
            let Some(design) = self.state.design(&id) else { continue };
            let name = design.name.clone();
            let fields = self.state.cfg.preview_fields(&id, &design.template);
            let key = Thumbs::key(&design.template, &fields);
            let state = &self.state;
            let texture = self.thumbs.get(ui.ctx(), &key, || {
                let options = crate::render::Options { assets_dir: Some(state.store.assets_dir()), ..Default::default() };
                crate::render::render(&design.template, &fields.values_for(&design.template), &options)
            });
            let selected = self.state.cfg.template_id == id;
            let fits = reason.is_none();
            let frame = theme::card_frame(selected).inner_margin(8.0);
            let response = frame
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let size = texture.size_vec2();
                        let k = (THUMB - 6.0) / size.x.max(size.y).max(1.0);
                        let tint = if fits { egui::Color32::WHITE } else { egui::Color32::from_white_alpha(80) };
                        let ground = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(THUMB, THUMB));
                        ui.painter().rect_filled(ground, f32::from(theme::RADIUS_SMALL), theme::CANVAS_BG);
                        ui.allocate_ui(egui::vec2(THUMB, THUMB), |ui| {
                            ui.centered_and_justified(|ui| {
                                ui.add(egui::Image::new(egui::load::SizedTexture::new(texture.id(), size * k)).tint(tint));
                            });
                        });
                        ui.vertical(|ui| {
                            let text = RichText::new(&name).font(theme::bold(theme::BODY));
                            let text = if fits { text } else { text.color(theme::MUTED) };
                            ui.add(egui::Label::new(text).wrap().selectable(false));
                            if let Some(reason) = &reason {
                                ui.add(egui::Label::new(theme::muted(reason).size(13.0)).wrap().selectable(false));
                            }
                        });
                    });
                })
                .response
                .interact(if fits { egui::Sense::click() } else { egui::Sense::hover() });
            if response.clicked() {
                self.state.choose_design(&id);
            }
        }
    }

    fn records(&mut self, ui: &mut egui::Ui) {
        if ui.button("Shrani trenutno vsebino kot...").on_hover_text("Shrani podatke pod imenom, da jih drugič samo izbereš.").clicked() {
            self.dialog = Some(Dialog::RecordName { old: None, name: String::new(), error: None });
        }
        let names: Vec<String> = self.state.cfg.records.iter().map(|r| r.name.clone()).collect();
        if names.is_empty() {
            theme::notice(ui, theme::Tone::Info, "Ni še nobene shranjene vsebine.");
        }
        let selected = self.state.selected_slots();
        for name in names {
            theme::card_frame(false).inner_margin(6.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(egui::Label::new(RichText::new(&name).font(theme::bold(theme::BODY))).truncate());
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Uporabi").on_hover_text("Naredi za trenutno vsebino.").clicked() {
                        self.state.apply_record(&name);
                    }
                    let here = ui.add_enabled(!selected.is_empty(), egui::Button::new("Na izbrana"));
                    if here.on_hover_text("Vpiše vsebino na izbrana mesta.").clicked() {
                        self.state.apply_record_to(&selected, &name);
                    }
                    if ui.button("Preimenuj").on_hover_text("Spremeni ime shranjene vsebine.").clicked() {
                        self.dialog = Some(Dialog::RecordName { old: Some(name.clone()), name: name.clone(), error: None });
                    }
                    if ui.button("Izbriši").on_hover_text("Prej vpraša; izbris lahko takoj razveljaviš.").clicked() {
                        self.dialog = Some(Dialog::DeleteRecord(name.clone()));
                    }
                });
            });
        }
        ui.separator();
        self.record_form(ui);
    }

    /// Obrazec trenutne vsebine.
    fn record_form(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Trenutna vsebina").font(theme::display(theme::SECTION)));
        ui.add(egui::Label::new(theme::muted(
            "Velja za mesta, ki jih zapolniš od zdaj.",
        ))
        .wrap());

        let needs = Needs::of(&self.state.template().template);
        let group = self.state.cfg.fields.product.group();
        theme::field_label(ui, product_form::kind_title(group));
        let mut picked = self.state.cfg.fields.clone();
        product_form::kind(ui, "med", &mut picked, &needs);
        if picked.product != self.state.cfg.fields.product {
            self.state.cfg.fields.set_product(picked.product);
        } else if picked.kind != self.state.cfg.fields.kind {
            self.state.set_honey_kind(&picked.kind);
        }
        product_form::cold(ui, &mut self.state.cfg.fields, &needs);

        if group == Group::Honey && needs.extras {
            theme::field_label(ui, "Angleški podnaslov");
            ui.checkbox(&mut self.state.cfg.fields.subtitle_on, "Izpiši angleški podnaslov");
            let mut subtitle = self.state.cfg.fields.subtitle.clone();
            ui.add_enabled_ui(self.state.cfg.fields.subtitle_on, |ui| {
                if text_field(ui, &mut subtitle, "").changed() {
                    self.state.set_subtitle(&subtitle);
                }
            });
        }

        theme::field_label(ui, product_form::quantity_title(group));
        product_form::quantity(ui, &mut self.state.cfg.fields);
        if group == Group::Spirits {
            theme::field_label(ui, "Alkohol");
            product_form::alcohol(ui, &mut self.state.cfg.fields);
        }

        theme::field_label(ui, if group == Group::Pollen { "Datum pobiranja" } else { "Datum polnjenja" });
        batch_form::filling(ui, "trenutno", &mut self.state.cfg);

        if needs.date {
            theme::field_label(ui, "Uporabno najmanj do");
            date_row(ui, &number_combo_ids("trenutno"), &mut self.state.cfg.fields.best_before);
            if group == Group::Honey && ui.button("31. 12. čez dve leti").on_hover_text("Nastavi zadnji dan leta čez dve leti.").clicked() {
                self.state.best_before_in_two_years();
            }
        }

        theme::field_label(ui, "Lot");
        text_field(ui, &mut self.state.cfg.fields.lot, "");
        batch_form::lot_options(ui, &mut self.state.cfg);
        ui.horizontal(|ui| {
            ui.label("Naslednja številka");
            let mut number = self.state.cfg.lot_number;
            if ui.add(egui::DragValue::new(&mut number).range(1..=999_999).speed(0.05)).changed() {
                self.state.set_lot_number(number);
            }
        });

        if needs.country || group != Group::Spirits {
            theme::field_label(ui, "Država porekla");
            product_form::origin(ui, "pokrajina-trenutne", &mut self.state.cfg.fields, &needs);
        }

        theme::field_label(ui, "Čebelar");
        match profiles::picker(ui, "cebelar-trenutne", &self.state.cfg, &self.state.cfg.fields.profile) {
            Some(Pick::Use(id)) => self.state.choose_profile(&id),
            Some(Pick::Open(window)) => self.window = Some(window),
            None => {}
        }
        let mut f = self.state.cfg.fields.clone();

        if group != Group::Honey || !needs.extras {
            return;
        }
        theme::field_label(ui, "Navodilo o kristalizaciji");
        let note = |text| egui::TextEdit::multiline(text).desired_rows(2).desired_width(f32::INFINITY);
        ui.add(note(&mut f.note));
        ui.checkbox(&mut f.bilingual, "Dvojezično (SLO/ENG)");
        if f.bilingual {
            ui.label("Angleško besedilo");
            ui.add(note(&mut f.note_en));
        }
        if f != self.state.cfg.fields {
            self.state.set_current_fields(f);
        }
    }
}

/// Leta, ki jih ponudi izbira datuma.
pub fn years() -> std::ops::RangeInclusive<i32> {
    let now = Date::today().year;
    now - 1..=now + 10
}
