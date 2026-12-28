//! Sredina zaslona: orodna vrstica in velika, povečljiva stran s klikljivimi mesti.
use super::state::AppState;
use super::{theme, App};
use theme::{icons, Icon};
use crate::output;
use crate::render::Amph;
use crate::sheet::{Calibration, LabelShape};
use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use std::f32::consts::PI;

/// Največja stranica slike strani v pikah.
const MAX_PX: f32 = 3200.0;
const ZOOM: std::ops::RangeInclusive<f32> = 0.5..=6.0;
const ZOOM_STEP: f32 = 1.25;

/// Slika strani; na novo se nariše samo ob spremembi.
pub struct PageView {
    name: &'static str,
    key: Option<(u64, [u32; 2])>,
    texture: Option<Result<egui::TextureHandle, String>>,
    /// 1 = cela stran v oknu
    pub zoom: f32,
}

impl PageView {
    pub fn new(name: &'static str) -> PageView {
        PageView { name, key: None, texture: None, zoom: 1.0 }
    }

    /// Nariše stran v velikosti `size` (točke) in vrne njen pravokotnik.
    pub fn show(&mut self, ui: &mut egui::Ui, state: &AppState, cal: &Calibration, size: egui::Vec2) -> (egui::Response, Rect) {
        self.show_svg(ui, size, state.page_signature(cal), state.sheet().page().0, || state.screen_page_svg(cal))
    }

    /// Kot `show` za poljubno stran, široko `page_w` mm; `signature` pove, kdaj jo je treba narisati znova.
    pub fn show_svg(&mut self, ui: &mut egui::Ui, size: egui::Vec2, signature: u64, page_w: f64, svg: impl FnOnce() -> String) -> (egui::Response, Rect) {
        let (response, painter) = ui.allocate_painter(size, egui::Sense::click_and_drag());
        let rect = response.rect;
        // papir leži na podlagi; senca in rob sta zunaj njega, izris pole ostane tak, kot je
        ui.painter().add(theme::lift_shadow(0.5).as_shape(rect, 0));
        ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0_f32, theme::BORDER), egui::StrokeKind::Outside);
        // rastrira se samo, ko se stran vidi
        if ui.is_rect_visible(rect) {
            let ppp = ui.ctx().pixels_per_point();
            let k = (MAX_PX / (size.max_elem() * ppp)).min(1.0) * ppp;
            let px = [(size.x * k).round() as u32, (size.y * k).round() as u32];
            let key = (signature, px);
            if self.key != Some(key) {
                let per_mm = f64::from(px[0]) / page_w;
                self.texture = Some(output::rasterize(&svg(), per_mm, false).map(|pm| {
                    let image = egui::ColorImage::from_rgba_premultiplied([pm.width() as usize, pm.height() as usize], pm.data());
                    ui.ctx().load_texture(self.name, image, egui::TextureOptions::LINEAR)
                }));
                self.key = Some(key);
            }
        }
        match &self.texture {
            Some(Ok(t)) => {
                let uv = Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0));
                painter.image(t.id(), rect, uv, Color32::WHITE);
            }
            Some(Err(e)) => {
                let text = format!("Predogleda ni mogoče pokazati. {e}");
                painter.text(rect.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(16.0), theme::RED.get());
            }
            None => {}
        }
        (response, rect)
    }
}

/// Obris mesta v točkah zaslona; `grow` ga razširi (točke).
pub(super) fn outline(label: LabelShape, r: Rect, grow: f32) -> Vec<Pos2> {
    let c = r.center();
    let (hw, hh) = (r.width() / 2.0 + grow, r.height() / 2.0 + grow);
    match label {
        LabelShape::Round { .. } | LabelShape::Ellipse { .. } => (0..90)
            .map(|i| {
                let a = i as f32 / 90.0 * 2.0 * PI;
                c + egui::vec2(hw * a.cos(), hh * a.sin())
            })
            .collect(),
        LabelShape::Rect { width, corner_r, .. } => {
            let cr = ((corner_r as f32 / width as f32) * r.width() + grow).clamp(0.0, hw.min(hh));
            let corners = [(1.0, 1.0, 0.0), (-1.0, 1.0, 0.5), (-1.0, -1.0, 1.0), (1.0, -1.0, 1.5)];
            corners
                .into_iter()
                .flat_map(|(sx, sy, start): (f32, f32, f32)| {
                    let centre = c + egui::vec2(sx * (hw - cr), sy * (hh - cr));
                    (0..=8).map(move |i| {
                        let a = (start + i as f32 / 16.0) * PI;
                        centre + egui::vec2(cr * a.cos(), cr * a.sin())
                    })
                })
                .collect()
        }
        LabelShape::Amphora { width } => {
            let g = Amph::new(width, 0.0);
            let k = r.width() as f64 / g.page_w.max(1.0);
            let at = |radius: f64, phi: f64| {
                let (x, y) = g.pt(radius, phi);
                r.min + egui::vec2((x * k) as f32, (y * k) as f32)
            };
            let angle = |i: usize| -g.half + 2.0 * g.half * i as f64 / 32.0;
            let top = (0..=32).map(|i| at(g.r_out, angle(i)));
            let bottom = (0..=32).rev().map(|i| at(g.r_in, angle(i)));
            top.chain(bottom).collect()
        }
        LabelShape::Jar { .. } => {
            let Some(g) = label.jar() else { return Vec::new() };
            let k = f64::from(r.width()) / g.page_w.max(1.0);
            let points = g.points(f64::from(grow) / k.max(1e-6));
            points.into_iter().map(|(x, y)| r.min + egui::vec2((x * k) as f32, (y * k) as f32)).collect()
        }
    }
}

impl App {
    pub(super) fn page_panel(&mut self, ctx: &egui::Context) {
        let bar = egui::Frame::new().fill(theme::CARD_BG.get()).inner_margin(egui::Margin::symmetric(12, 8));
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::CANVAS_BG.get())).show(ctx, |ui| {
            egui::TopBottomPanel::top("pola-orodja").frame(bar).show_inside(ui, |ui| {
                theme::toolbar(ui);
                self.toolbar(ui);
                self.page_tabs(ui);
            });
            let area = egui::Frame::new().inner_margin(egui::Margin { left: 12, right: 6, top: 8, bottom: 6 });
            egui::CentralPanel::default().frame(area).show_inside(ui, |ui| self.page_body(ui));
        });
    }

    /// Navodila nad polo in pola.
    fn page_body(&mut self, ui: &mut egui::Ui) {
        if self.state.cfg.style.mirror {
            theme::notice(ui, theme::Tone::Info, "Predogled ni zrcaljen; izpis bo.");
        }
        if self.state.filled_count() == 0 {
            theme::notice_box(ui, theme::Tone::Info, |ui| {
                let hint = "Klikni Zapolni vse ali klikni posamezno mesto.";
                ui.add(egui::Label::new(egui::RichText::new(hint).font(theme::bold(theme::LABEL)).color(theme::ACCENT)).wrap());
            });
        }
        if let Some(reason) = self.state.misfit(&self.state.cfg.template_id) {
            theme::notice(ui, theme::Tone::Warn, &format!("{reason} Izberi drug dizajn v knjižnici ali drugo polo."));
        }
        self.page_area(ui);
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let can_fill = self.state.misfit(&self.state.cfg.template_id).is_none();
        let any_selected = !self.state.selected.is_empty();
        let filled = self.state.filled_count() > 0;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            if super::narrow(ui.ctx()) {
                // v ozkem oknu gre orodna vrstica v dve vrstici, da stran ostane velika
                ui.style_mut().override_font_id = Some(egui::FontId::proportional(15.0));
                ui.spacing_mut().button_padding.x = 7.0;
            }
            if ui.add_enabled(can_fill, egui::Button::new("Zapolni vse")).on_hover_text("Trenutna vsebina na vsa mesta te strani.").clicked() {
                let content = self.state.current_content();
                self.state.fill_all(content);
            }
            if ui.add_enabled(can_fill, egui::Button::new("Zapolni prazne")).on_hover_text("Trenutna vsebina samo na prazna mesta te strani.").clicked() {
                let content = self.state.current_content();
                self.state.fill_empty(content);
            }
            let mut tool = None;
            ui.menu_button("Polnjenje...", |ui| {
                if ui.add_enabled(can_fill, egui::Button::new("Zapolni število...")).on_hover_text("Trenutno vsebino da na izbrano število mest.").clicked() {
                    tool = Some(0);
                    ui.close_menu();
                }
                if ui.add_enabled(can_fill, egui::Button::new("Serija...")).on_hover_text("Nalepke z zaporednimi številkami lota.").clicked() {
                    tool = Some(1);
                    ui.close_menu();
                }
                if ui.add_enabled(can_fill, egui::Button::new("Uvoz CSV...")).on_hover_text("Vsebine nalepk iz razpredelnice.").clicked() {
                    tool = Some(2);
                    ui.close_menu();
                }
            });
            match tool {
                Some(0) => self.dialog = Some(super::dialogs::Dialog::FillCount { count: self.state.capacity(), skip: 0 }),
                Some(1) => self.dialog = Some(self.open_series()),
                Some(_) => self.open_csv(),
                None => {}
            }
            if ui
                .add_enabled(filled && crate::data::series::increment(&self.state.cfg.fields.lot, 0).is_some(), egui::Button::new("Številči lot"))
                .on_hover_text(format!(
                    "Izbrana (ali vsa zapolnjena) mesta dobijo zaporedne lote od {} naprej.",
                    self.state.cfg.fields.lot.trim()
                ))
                .clicked()
            {
                self.state.number_lots();
            }
            ui.separator();
            if ui.button("Izberi vse").on_hover_text("Izbere vsa mesta te strani.").clicked() {
                self.state.select_all();
            }
            let source = self.state.copy_source().filter(|_| self.state.selected.len() > 1);
            let copy = ui.add_enabled(source.is_some(), egui::Button::new("Kopiraj v izbrane"));
            let copy = match source {
                Some(i) => copy.on_hover_text(format!("Vsebino mesta {} kopira na vsa izbrana mesta.", i + 1)),
                None => copy.on_disabled_hover_text("Klikni zapolnjeno mesto, nato s Ctrl ali Shift še druga."),
            };
            if copy.clicked() {
                self.state.copy_to_selected();
            }
            if ui.add_enabled(any_selected, egui::Button::new("Počisti izbrane")).on_hover_text("Odstrani nalepke z izbranih mest.").clicked() {
                self.state.clear_selected();
            }
            if ui.add_enabled(filled, egui::Button::new("Počisti vse")).on_hover_text("Odstrani nalepke z vseh strani.").clicked() {
                self.dialog = Some(super::dialogs::Dialog::Clear(false));
            }
            ui.separator();
            if icons::button(ui, Icon::Undo, "Razveljavi (Ctrl+Z)", self.state.can_undo()).clicked() {
                self.state.undo();
            }
            if icons::button(ui, Icon::Redo, "Ponovi (Ctrl+Y)", self.state.can_redo()).clicked() {
                self.state.redo();
            }
        });
    }

    fn page_tabs(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if super::narrow(ui.ctx()) {
                ui.style_mut().override_font_id = Some(egui::FontId::proportional(15.0));
                ui.spacing_mut().button_padding.x = 7.0;
            }
            ui.spacing_mut().interact_size.y = 34.0;
            ui.label("Stran");
            for p in 0..self.state.pages() {
                if theme::chip(ui, p == self.state.page, format!("{}", p + 1)).on_hover_text("Pokaže to stran.").clicked() {
                    self.state.set_page(p);
                }
            }
            if ui.button("Dodaj").on_hover_text("Nova prazna stran.").clicked() {
                self.state.add_page();
            }
            if ui.button("Podvoji").on_hover_text("Kopija te strani.").clicked() {
                self.state.duplicate_page();
            }
            if ui.add_enabled(self.state.pages() > 1, egui::Button::new("Izbriši")).on_hover_text("Izbriše to stran.").clicked() {
                if self.state.page_range().any(|i| self.state.slot(i).is_some()) {
                    self.dialog = Some(super::dialogs::Dialog::Clear(true));
                } else {
                    self.state.delete_page();
                }
            }
            ui.separator();
            if ui.button("Prilagodi").on_hover_text("Cela stran v oknu.").clicked() {
                self.page.zoom = 1.0;
            }
            if icons::sized_button(ui, Icon::Minus, "Pomanjšaj", true, 34.0, true).clicked() {
                self.page.zoom /= ZOOM_STEP;
            }
            if icons::sized_button(ui, Icon::Plus, "Povečaj", true, 34.0, true).clicked() {
                self.page.zoom *= ZOOM_STEP;
            }
            // v ozkem oknu je 100 % samoumevno in bi vrstico samo prelomilo
            if !super::narrow(ui.ctx()) || (self.page.zoom - 1.0).abs() > 0.005 {
                ui.label(theme::muted(format!("{:.0} %", self.page.zoom * 100.0)));
            }
            ui.separator();
            let total = self.state.pages() * self.state.capacity();
            ui.label(theme::muted(format!("{} od {total} mest", self.state.filled_count())));
        });
    }

    pub(super) fn page_area(&mut self, ui: &mut egui::Ui) {
        let space = ui.available_size();
        let (page_w, page_h) = self.state.sheet().page();
        let fit = ((space.x - 16.0) / page_w as f32).min((space.y - 16.0) / page_h as f32).max(0.2);
        // Ctrl + kolesce nad stranjo
        if ui.rect_contains_pointer(ui.available_rect_before_wrap()) {
            self.page.zoom *= ui.input(|i| i.zoom_delta());
        }
        self.page.zoom = self.page.zoom.clamp(*ZOOM.start(), *ZOOM.end());
        let size = egui::vec2(page_w as f32, page_h as f32) * fit * self.page.zoom;
        egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
            // stran na sredini, dokler je manjša od prostora
            let pad = ((space.x - size.x) / 2.0).max(0.0);
            ui.horizontal_top(|ui| {
                ui.add_space(pad);
                let cal = self.state.calibration();
                let (response, rect) = self.page.show(ui, &self.state, &cal, size);
                self.slots(ui, response, rect, &cal);
            });
        });
    }

    /// Obrisi mest, njihove številke in kliki.
    fn slots(&mut self, ui: &mut egui::Ui, response: egui::Response, page: Rect, cal: &Calibration) {
        let sheet = self.state.sheet();
        let k = page.width() / sheet.page().0 as f32;
        let (w, h) = sheet.label.size();
        let rects: Vec<Rect> = sheet
            .slot_origins(cal)
            .into_iter()
            .map(|(x, y)| {
                let min = page.min + egui::vec2(x as f32, y as f32) * k;
                Rect::from_min_size(min, egui::vec2(w as f32, h as f32) * k)
            })
            .collect();
        // oznake mest so skupne vsem stranem; `base` je prvo mesto te strani
        let base = self.state.page_range().start;
        if response.dragged() {
            ui.scroll_with_delta(response.drag_delta());
        }
        let mut blocked = vec![Vec::new(); rects.len()];
        for b in self.state.slot_blockers() {
            if let Some(list) = b.slot.checked_sub(base).and_then(|i| blocked.get_mut(i)) {
                list.push(b.reason);
            }
        }
        let painter = ui.painter().with_clip_rect(ui.clip_rect());
        // papir je bel v obeh videzih
        let (ink, red) = (theme::MUTED.of(false), theme::RED.of(false));
        for (i, r) in rects.iter().enumerate() {
            let content = self.state.slot(base + i);
            // linija reza: kje se nalepka res konča (preliv sega čeznjo); dvobarvna, da se vidi
            // na svetlih in temnih nalepkah
            for line in [Stroke::new(2.5_f32, Color32::from_white_alpha(210)), Stroke::new(1.0_f32, ink)] {
                painter.add(egui::Shape::closed_line(outline(sheet.label, *r, 0.0), line));
            }
            if content.is_none() {
                let size = (r.height().min(r.width()) * 0.25).clamp(9.0, 28.0);
                let number = (i + 1).to_string();
                painter.text(r.center(), egui::Align2::CENTER_CENTER, number, egui::FontId::proportional(size), ink);
            }
            if !blocked[i].is_empty() {
                painter.add(egui::Shape::closed_line(outline(sheet.label, *r, 0.0), Stroke::new(3.0_f32, red)));
                let badge = egui::pos2(r.center().x, r.top() + r.height() * 0.5);
                painter.circle_filled(badge, 11.0, red);
                painter.text(badge, egui::Align2::CENTER_CENTER, "!", theme::bold(16.0), Color32::WHITE);
            }
            if !self.simple() && self.state.selected.contains(&(base + i)) {
                let width = if self.state.primary == Some(base + i) { 4.0_f32 } else { 2.5 };
                let grow = if blocked[i].is_empty() { 1.0 } else { 4.0 };
                painter.add(egui::Shape::closed_line(outline(sheet.label, *r, grow), Stroke::new(width, theme::SELECT.of(false))));
            }
        }
        let under = |pos: Pos2| {
            rects
                .iter()
                .enumerate()
                .filter(|(_, r)| r.contains(pos))
                .min_by(|a, b| a.1.center().distance_sq(pos).total_cmp(&b.1.center().distance_sq(pos)))
                .map(|(i, _)| i)
        };
        if response.clicked() {
            if let Some(i) = response.interact_pointer_pos().and_then(under) {
                if self.simple() {
                    if base == 0 {
                        self.state.cfg.start_slot = i;
                    }
                    return;
                }
                let m = ui.input(|input| input.modifiers);
                // pisanje v polju se konča, da Delete spet velja za mesta
                ui.memory_mut(|mem| {
                    if let Some(id) = mem.focused() {
                        mem.surrender_focus(id);
                    }
                });
                if response.double_clicked() && self.state.slot(base + i).is_some() {
                    self.state.click(base + i, false, false);
                    self.focus_edit = true;
                } else {
                    self.state.click(base + i, m.command, m.shift);
                }
            }
        }
        if let Some(i) = response.hover_pos().and_then(under) {
            let mut text = self.tooltip(base + i, &blocked[i]);
            if self.simple() && base == 0 {
                text.push_str("\nKlikni, če naj bo to prva nalepka.");
            }
            response.on_hover_ui_at_pointer(|ui| {
                ui.label(text);
                for reason in &blocked[i] {
                    ui.colored_label(theme::RED, reason);
                }
            });
        }
    }

    fn tooltip(&self, i: usize, problems: &[String]) -> String {
        let name = self.state.slot_name(i);
        let Some(c) = self.state.slot(i) else { return format!("{name}: prazno") };
        let design = self.state.design(&c.design_id).map_or("dizajna ni več", |d| d.name.as_str());
        let f = &c.fields;
        let note = if problems.is_empty() { "" } else { "\nNe more se natisniti:" };
        format!(
            "{name}: {design}\n{} {}, {}, uporabno do {}{note}",
            f.kind.trim(),
            f.quantity.trim(),
            f.lot.trim(),
            f.best_before.long()
        )
    }
}
