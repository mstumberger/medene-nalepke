//! Kalibracija: slika preizkusne strani s poljem za vsak stolpec in vrstico. Uporabnik prepiše
//! številke, ki jih pokaže lestvica na papirju; program premakne tisk v nasprotno smer.
use super::dialogs::{millimetres, room, Dialog};
use super::page::{outline, PageView};
use super::state::MAX_OFFSET_MM;
use super::{theme, App};
use crate::sheet::{self, correction_text, row_name, Calibration, SheetDef};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Stroke};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Največje branje z lestvice (mm).
const READING_MM: f64 = 5.0;
/// Sivi obrisi pole na sliki strani; papir je bel v obeh videzih.
const NOMINAL: Color32 = Color32::from_gray(170);

const FIELD: egui::Vec2 = egui::vec2(52.0, 32.0);
/// Najmanjša razdalja med sosednjima poljema.
const COL_GAP: f32 = 56.0;
/// Pod to razdaljo gre popravek pod poljem v dve vrstici (število in smer).
const WIDE_GAP: f32 = 72.0;
const ROW_GAP: f32 = 37.0;
/// Prostor nad sliko: številka, polje, skupni popravek in vodilna črta.
const HEAD: f32 = 106.0;
/// Prostor levo od slike: črka, polje, skupni popravek in vodilna črta.
const SIDE: f32 = 150.0;
const HELP_WIDTH: f32 = 306.0;

const STEPS: &str = "1. Natisni preizkusno stran na navaden papir.\n\
2. Položi jo na polo z nalepkami in poglej proti svetlobi.\n\
3. Odčitaj, pri kateri številki na lestvici je pravi rob nalepke, in jo prepiši v polje. \
Tudi minus.";

const PITCH_HELP: &str = "Štiri številke za celo mrežo. Če je zgornja leva nalepka na mestu, spodnje ali desne pa vse \
bolj uhajajo, popravi korak. Spremembe tu veljajo takoj.";

/// Kar je vpisano v oknu in še ni uporabljeno.
pub struct CalibrationForm {
    cols: Vec<f64>,
    rows: Vec<f64>,
    /// nazadnje spremenjeno polje; njegova vrednost gre z gumbom »Enako za vse« povsod
    last_col: usize,
    last_row: usize,
    /// dosedanji popravki stolpcev in vrstic naj se zavržejo
    cleared: bool,
    /// dodatni zamik cele strani (+ desno, dol)
    shift: (f64, f64),
    note: Option<&'static str>,
    picture: PageView,
}

impl CalibrationForm {
    pub fn new() -> CalibrationForm {
        CalibrationForm {
            cols: Vec::new(),
            rows: Vec::new(),
            last_col: 0,
            last_row: 0,
            cleared: false,
            shift: (0.0, 0.0),
            note: None,
            picture: PageView::new("kalibracija"),
        }
    }

    /// Polj je toliko, kot ima pola stolpcev in vrstic.
    fn fit(&mut self, sheet: &SheetDef) {
        let (cols, rows) = (sheet.cols.max(1) as usize, sheet.rows.max(1) as usize);
        if (self.cols.len(), self.rows.len()) != (cols, rows) {
            (self.cols, self.rows) = (vec![0.0; cols], vec![0.0; rows]);
            (self.last_col, self.last_row) = (0, 0);
        }
    }

    /// Kalibracija, ki bi veljala po gumbu »Uporabi«.
    fn target(&self, old: &Calibration, sheet: &SheetDef) -> Calibration {
        let base = if self.cleared { old.without_corrections() } else { old.clone() };
        let mut new = base.with_readings(sheet, &self.cols, &self.rows);
        if self.shift != (0.0, 0.0) {
            new = new.offset(self.shift.0, self.shift.1);
        }
        new
    }

    /// Prazna polja; opomba in slika ostaneta.
    fn empty(&mut self) {
        self.cols.fill(0.0);
        self.rows.fill(0.0);
        self.shift = (0.0, 0.0);
        self.cleared = false;
    }

    fn same_cols(&mut self) {
        let v = self.cols.get(self.last_col).copied().unwrap_or(0.0);
        self.cols.fill(v);
    }

    fn same_rows(&mut self) {
        let v = self.rows.get(self.last_row).copied().unwrap_or(0.0);
        self.rows.fill(v);
    }
}

/// Lege polj ob središčih stolpcev ali vrstic; pregosta polja se razmaknejo enakomerno.
fn spread(centres: &[f32], gap: f32) -> Vec<f32> {
    let dense = centres.windows(2).any(|w| w[1] - w[0] < gap);
    if !dense {
        return centres.to_vec();
    }
    let middle = (centres[0] + centres[centres.len() - 1]) / 2.0;
    let half = gap * (centres.len() - 1) as f32 / 2.0;
    (0..centres.len()).map(|i| middle - half + gap * i as f32).collect()
}

/// Veliko polje za eno branje; sprejme vejico, piko in minus. Vrne, ali se je vrednost spremenila.
fn reading(ui: &mut egui::Ui, centre: Pos2, value: &mut f64, colour: Color32, hover: &str) -> egui::Response {
    ui.scope(|ui| {
        ui.style_mut().text_styles.insert(egui::TextStyle::Button, theme::bold(20.0));
        ui.spacing_mut().button_padding = egui::vec2(4.0, 2.0);
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1.5_f32, colour);
        let field = egui::DragValue::new(value)
            .range(-READING_MM..=READING_MM)
            .speed(0.02)
            .fixed_decimals(1)
            .custom_formatter(|n, _| if n == 0.0 { "0".into() } else { format!("{n:.1}").replace('.', ",") })
            .custom_parser(|s| s.trim().replace(',', ".").replace('\u{2212}', "-").parse().ok());
        let r = ui.put(Rect::from_center_size(centre, FIELD), field);
        if r.changed() {
            // korak 0,1 mm; -0 se ne pokaže
            *value = (*value * 10.0).round() / 10.0 + 0.0;
        }
        r.on_hover_text(hover)
    })
    .inner
}

/// Slika, ki razloži branje: siva črta je pravi rob nalepke pri +1.
fn legend(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(HELP_WIDTH - 14.0, 104.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, f32::from(theme::RADIUS_SMALL), theme::SUNK);
    let (blue, red, ink) = (theme::COLUMN.get(), theme::ROW.get(), theme::TEXT.get());
    let small = FontId::proportional(14.0);
    let step = 20.0;
    let across = egui::pos2(rect.left() + 58.0, rect.top() + 30.0);
    let down = egui::pos2(rect.left() + 186.0, rect.center().y);
    for k in -2..=2_i32 {
        let half = if k % 2 == 0 { 9.0 } else { 6.0 };
        let name = if k > 0 { format!("+{k}") } else { k.to_string() };
        // + je na lestvici levo oziroma zgoraj
        let x = across.x - k as f32 * step;
        p.line_segment([egui::pos2(x, across.y - half), egui::pos2(x, across.y + half)], Stroke::new(1.5_f32, blue));
        p.text(egui::pos2(x, across.y + 19.0), Align2::CENTER_CENTER, &name, small.clone(), blue);
        let y = down.y - k as f32 * (step - 1.0);
        p.line_segment([egui::pos2(down.x - half, y), egui::pos2(down.x + half, y)], Stroke::new(1.5_f32, red));
        p.text(egui::pos2(down.x + 22.0, y), Align2::CENTER_CENTER, &name, small.clone(), red);
    }
    let edge = Stroke::new(5.0_f32, theme::FAINT);
    let x = across.x - step;
    p.line_segment([egui::pos2(x, rect.top() + 5.0), egui::pos2(x, across.y + 9.0)], edge);
    let y = down.y - step + 1.0;
    p.line_segment([egui::pos2(down.x - 22.0, y), egui::pos2(down.x + 9.0, y)], edge);
    p.text(egui::pos2(rect.left() + 8.0, rect.bottom() - 26.0), Align2::LEFT_CENTER, "vpišeš 1:", small.clone(), ink);
    p.text(egui::pos2(rect.left() + 8.0, rect.bottom() - 10.0), Align2::LEFT_CENTER, "tisk gre 1 mm levo", small.clone(), ink);
    p.text(egui::pos2(rect.left() + 224.0, down.y - 16.0), Align2::LEFT_CENTER, "vpišeš 1:", small.clone(), ink);
    p.text(egui::pos2(rect.left() + 224.0, down.y), Align2::LEFT_CENTER, "tisk gre", small.clone(), ink);
    p.text(egui::pos2(rect.left() + 224.0, down.y + 16.0), Align2::LEFT_CENTER, "1 mm gor", small, ink);
}

/// Slika preizkusne strani s polji nad stolpci in ob vrsticah.
fn picture(ui: &mut egui::Ui, form: &mut CalibrationForm, sheet: &SheetDef, new: &Calibration, space: egui::Vec2, enabled: bool) {
    let (page_w, page_h) = (sheet.page().0 as f32, sheet.page().1 as f32);
    let (n_cols, n_rows) = (form.cols.len(), form.rows.len());
    let fields = egui::vec2(n_cols as f32 * COL_GAP, n_rows as f32 * ROW_GAP);
    let area = egui::vec2((space.x - SIDE - 6.0).max(fields.x), (space.y - HEAD - 6.0).max(fields.y));
    let k = (area.x / page_w).min(area.y / page_h);
    let size = egui::vec2(page_w, page_h) * k;
    let box_size = size.max(fields);
    // ozka pola pride na sredino prostora
    let full = egui::vec2(SIDE, HEAD) + box_size;
    let bottom = if full.y > space.y { 10.0 } else { 0.0 };
    let pad = ((space.x - full.x) / 2.0 - 4.0).max(0.0);
    let (canvas, _) = ui.allocate_exact_size(full + egui::vec2(pad, bottom), egui::Sense::hover());
    let canvas = Rect::from_min_size(canvas.min + egui::vec2(pad, 0.0), full);
    // prostor je že zaseden; polja in slika v njem ne smejo premikati postavitve okna
    let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(canvas));
    let page = Rect::from_min_size(canvas.min + egui::vec2(SIDE, HEAD) + (box_size - size) / 2.0, size);

    let mut key = DefaultHasher::new();
    format!("{sheet:?}{new:?}").hash(&mut key);
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(page), |ui| {
        form.picture.show_svg(ui, size, key.finish(), f64::from(page_w), || sheet::test_page_svg(sheet, new));
    });

    let (w, h) = sheet.label.size();
    let (w, h) = (w as f32 * k, h as f32 * k);
    let place = |(x, y): (f64, f64)| Rect::from_min_size(page.min + egui::vec2(x as f32, y as f32) * k, egui::vec2(w, h));
    let real: Vec<Rect> = sheet.slot_origins(&sheet.nominal).into_iter().map(place).collect();
    let print: Vec<Rect> = sheet.slot_origins(new).into_iter().map(place).collect();
    let painter = ui.painter().clone();
    painter.rect_stroke(page, 0.0, Stroke::new(1.0_f32, theme::BORDER), egui::StrokeKind::Outside);
    for r in &real {
        painter.add(egui::Shape::closed_line(outline(sheet.label, *r, 0.0), Stroke::new(3.0_f32, NOMINAL)));
    }
    for r in &print {
        painter.add(egui::Shape::closed_line(outline(sheet.label, *r, 0.0), Stroke::new(1.5_f32, theme::SELECT.of(false))));
    }

    let at = |i: usize| real.get(i).map_or(page.center(), |r| r.center());
    let col_centres: Vec<f32> = (0..n_cols).map(|c| at(c).x).collect();
    let row_centres: Vec<f32> = (0..n_rows).map(|r| at(r * n_cols).y).collect();
    let small = FontId::proportional(15.0);
    let faint = |c: Color32| Stroke::new(1.0_f32, c.gamma_multiply(0.5));
    // napisi in polja so na podlagi okna, pasova ob izbranem polju pa na belem papirju
    let (blue, red, ink) = (theme::COLUMN.get(), theme::ROW.get(), theme::TEXT.get());
    ui.add_enabled_ui(enabled, |ui| {
        let columns = spread(&col_centres, COL_GAP);
        let tight = columns.windows(2).any(|w| w[1] - w[0] < WIDE_GAP);
        for (i, x) in columns.into_iter().enumerate() {
            let top = canvas.top();
            painter.text(egui::pos2(x, top + 11.0), Align2::CENTER_CENTER, (i + 1).to_string(), theme::bold(18.0), blue);
            let hover = format!("Stolpec {}: številka na modri lestvici ob levem robu nalepke (mm).", i + 1);
            let r = reading(ui, egui::pos2(x, top + 39.0), &mut form.cols[i], blue, &hover);
            let total = correction_text(new.col(i), ["levo", "desno"]);
            let total = if tight { total.replace(' ', "\n") } else { total };
            for (line, text) in total.lines().enumerate() {
                painter.text(egui::pos2(x, top + 59.0 + 16.0 * line as f32), Align2::CENTER_TOP, text, small.clone(), ink);
            }
            painter.line_segment([egui::pos2(x, top + 95.0), egui::pos2(col_centres[i], page.top())], faint(blue));
            if r.changed() {
                form.last_col = i;
                form.note = None;
            }
            if r.gained_focus() {
                r.scroll_to_me(None);
            }
            if r.has_focus() {
                let band = Rect::from_x_y_ranges(col_centres[i] - w / 2.0..=col_centres[i] + w / 2.0, page.y_range());
                painter.rect_filled(band, 0.0, theme::COLUMN.of(false).gamma_multiply(0.10));
            }
        }
        for (j, y) in spread(&row_centres, ROW_GAP).into_iter().enumerate() {
            let left = canvas.left();
            painter.text(egui::pos2(left + 13.0, y), Align2::CENTER_CENTER, row_name(j), theme::bold(18.0), red);
            let hover = format!("Vrstica {}: številka na rdeči lestvici ob zgornjem robu nalepke (mm).", row_name(j));
            let r = reading(ui, egui::pos2(left + 54.0, y), &mut form.rows[j], red, &hover);
            painter.text(egui::pos2(left + 84.0, y), Align2::LEFT_CENTER, correction_text(new.row(j), ["gor", "dol"]), small.clone(), ink);
            painter.line_segment([egui::pos2(left + 136.0, y), egui::pos2(page.left(), row_centres[j])], faint(red));
            if r.changed() {
                form.last_row = j;
                form.note = None;
            }
            if r.gained_focus() {
                r.scroll_to_me(None);
            }
            if r.has_focus() {
                let band = Rect::from_x_y_ranges(page.x_range(), row_centres[j] - h / 2.0..=row_centres[j] + h / 2.0);
                painter.rect_filled(band, 0.0, theme::ROW.of(false).gamma_multiply(0.10));
            }
        }
    });
}

impl App {
    pub(super) fn calibration_dialog(&mut self, ctx: &egui::Context, mut form: Box<CalibrationForm>) -> Option<Dialog> {
        let sheet = self.state.sheet();
        form.fit(&sheet);
        let can = self.can_calibrate();
        let old = self.state.calibration();
        let new = form.target(&old, &sheet);
        let printer = if self.state.cfg.printer.is_empty() { "ni izbran" } else { &self.state.cfg.printer };
        let head = format!("Tiskalnik: {printer}. Pola: {}.", sheet.name);
        let screen = ctx.screen_rect().size();
        let width = (screen.x - 64.0).clamp(400.0, 1240.0);
        let height = room(ctx, 196.0);
        let (mut test, mut apply, mut close, mut wizard) = (false, false, false, false);
        close |= theme::modal(ctx, "kalibracija", "Kalibracija", width, |ui| {
            ui.add(egui::Label::new(head).truncate());
            ui.horizontal_top(|ui| {
                let space = egui::vec2(width - HELP_WIDTH - 6.0, height);
                ui.allocate_ui(space, |ui| {
                    let sheet_view = egui::ScrollArea::both().id_salt("slika-kalibracije").auto_shrink([false, true]).max_height(height).show(ui, |ui| {
                        // desno ostane prostor, da se drsnik ne dotakne polj
                        picture(ui, &mut form, &sheet, &new, space - egui::vec2(14.0, 0.0), can);
                    });
                    theme::scroll_fade(ui, &sheet_view, theme::CARD_BG);
                });
                let help = egui::ScrollArea::vertical().id_salt("navodila-kalibracije").auto_shrink([false, true]).max_height(height).show(ui, |ui| {
                    ui.vertical(|ui| {
                        // ožji razmiki, da je »Napredno« vidno tudi v nizkem oknu
                        theme::dense(ui);
                        ui.spacing_mut().button_padding.y = 3.0;
                        ui.spacing_mut().item_spacing.y = 4.0;
                        // desno ostane prostor za drsnik
                        ui.set_width(HELP_WIDTH - 14.0);
                        self.calibration_help(ui, &mut form, &sheet, can, &mut wizard);
                    });
                });
                theme::scroll_fade(ui, &help, theme::CARD_BG);
            });
            ui.add_space(4.0);
            // glavni gumb skrajno desno; sporočilo dobi prostor, ki ostane na levi
            theme::actions(ui, |ui| {
                apply = ui.add_enabled(can && new != old, theme::primary_button("Uporabi")).clicked();
                close |= ui.add(theme::quiet_button("Zapri")).clicked();
                test = ui
                    .add(theme::button("Preizkusna stran..."))
                    .on_hover_text("Natisne to stran na navaden papir. Vpisane številke se prej uporabijo.")
                    .clicked();
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if new != old {
                        ui.add(egui::Label::new(RichText::new("Vpisano še ni shranjeno: klikni »Uporabi«.").color(theme::ORANGE)).truncate());
                    } else if let Some(note) = form.note {
                        ui.add(egui::Label::new(note).truncate());
                    }
                });
            });
        });
        // uporabnik je medtem lahko spremenil tudi štiri številke pod »Napredno«
        if (apply || test) && can {
            let new = form.target(&self.state.calibration(), &sheet);
            if new != self.state.calibration() {
                self.state.set_calibration(new);
            }
            form.empty();
            form.note = Some("Shranjeno. Natisni novo preizkusno stran in preveri.");
        }
        if test {
            return Some(Dialog::TestPage { calibrating: true });
        }
        if wizard {
            return Some(self.open_wizard());
        }
        (!close).then_some(Dialog::Calibration(form))
    }

    fn calibration_help(&mut self, ui: &mut egui::Ui, form: &mut CalibrationForm, sheet: &SheetDef, can: bool, wizard: &mut bool) {
        if !can {
            theme::notice(ui, theme::Tone::Error, "Navaden list se ne kalibrira: izreže se po natisnjeni črti.");
        }
        ui.add(egui::Label::new(STEPS).wrap());
        legend(ui);
        ui.add(egui::Label::new(theme::muted("Ob polju piše skupni popravek. Nova branja se mu prištejejo.")).wrap());
        ui.add(egui::Label::new(theme::muted("Sivo: mere pole. Modro: kam gre tisk.")).wrap());
        ui.add_enabled_ui(can, |ui| {
            let hover = "Številko, ki si jo nazadnje vpisal, prepiše v vsa polja.";
            if ui.add(theme::button("Enako za vse stolpce")).on_hover_text(hover).clicked() {
                form.same_cols();
                form.note = None;
            }
            if ui.add(theme::button("Enako za vse vrstice")).on_hover_text(hover).clicked() {
                form.same_rows();
                form.note = None;
            }
            if ui.add(theme::quiet_button("Ponastavi")).on_hover_text("Izprazni polja in odstrani vse popravke stolpcev in vrstic.").clicked() {
                form.empty();
                form.cleared = true;
                form.note = Some("Popravkov stolpcev in vrstic ni.");
            }
            theme::question(ui, "Napredno", |ui| self.four_numbers(ui, form, sheet, wizard));
        });
    }

    /// Štiri številke mreže, dodatni zamik, čarovnik in poenostavitev.
    fn four_numbers(&mut self, ui: &mut egui::Ui, form: &mut CalibrationForm, sheet: &SheetDef, wizard: &mut bool) {
        ui.add(egui::Label::new(theme::muted(PITCH_HELP)).wrap());
        let old = self.state.calibration();
        let mut new = old.clone();
        egui::Grid::new("mere").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            let Calibration { left, top, pitch_x, pitch_y, .. } = &mut new;
            millimetres(ui, "Levi rob", left, -60.0..=300.0);
            millimetres(ui, "Zgornji rob", top, -60.0..=400.0);
            millimetres(ui, "Korak vodoravno", pitch_x, 1.0..=300.0);
            millimetres(ui, "Korak navpično", pitch_y, 1.0..=400.0);
            millimetres(ui, "Dodatni zamik X", &mut form.shift.0, -MAX_OFFSET_MM..=MAX_OFFSET_MM);
            millimetres(ui, "Dodatni zamik Y", &mut form.shift.1, -MAX_OFFSET_MM..=MAX_OFFSET_MM);
        });
        ui.add(egui::Label::new(theme::muted("Dodatni zamik premakne vse nalepke (plus = desno in dol); velja po »Uporabi«.")).wrap());
        if new != old {
            self.state.set_calibration(new);
        }
        let simple = self.state.calibration().simplified(sheet);
        let button = ui.add_enabled(simple.is_some(), theme::button("Poenostavi"));
        let button = button
            .on_hover_text("Enakomerne popravke stolpcev in vrstic prenese v rob in korak.")
            .on_disabled_hover_text("Popravkov ni ali pa niso enakomerni (do 0,1 mm), zato ostanejo po stolpcih in vrsticah.");
        if button.clicked() {
            if let Some(c) = simple {
                self.state.set_calibration(c);
                form.note = Some("Enakomerni popravki so zdaj v robu in koraku.");
            }
        }
        *wizard = ui.add(theme::button("Čarovnik...")).on_hover_text("Iz meritev z ravnilom izračuna štiri številke.").clicked();
        if ui.add(theme::button("Izmerjene privzete vrednosti")).on_hover_text("Vrednosti, izmerjene na pravi poli; popravki se izbrišejo.").clicked() {
            self.state.reset_calibration();
            form.empty();
        }
        if ui.add(theme::button("Vrednosti proizvajalca")).on_hover_text("Vrednosti iz načrta proizvajalca pole; popravki se izbrišejo.").clicked() {
            self.state.nominal_calibration();
            form.empty();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round12() -> SheetDef {
        sheet::builtin_sheets().into_iter().find(|s| s.id == "L7104REV").unwrap()
    }

    #[test]
    fn same_value_goes_from_the_last_field_to_all() {
        let mut f = CalibrationForm::new();
        f.fit(&round12());
        f.cols[1] = 0.7;
        f.last_col = 1;
        f.rows[3] = -0.4;
        f.last_row = 3;
        f.same_cols();
        f.same_rows();
        assert_eq!((f.cols, f.rows), (vec![0.7; 3], vec![-0.4; 4]));
    }

    #[test]
    fn typed_readings_add_up_and_reset_forgets_the_corrections() {
        let s = round12();
        let mut f = CalibrationForm::new();
        f.fit(&s);
        assert_eq!(f.target(&s.nominal, &s), s.nominal, "prazna polja ne spremenijo ničesar");
        f.cols[0] = 1.0;
        let first = f.target(&s.nominal, &s);
        assert_eq!(first.col_dx, [-1.0, 0.0, 0.0]);
        f.empty();
        f.cols[0] = -0.2;
        assert_eq!(f.target(&first, &s).col_dx, [-0.8, 0.0, 0.0]);
        f.empty();
        f.cleared = true;
        assert_eq!(f.target(&first, &s), s.nominal);
    }

    #[test]
    fn another_sheet_starts_with_empty_fields() {
        let s = round12();
        let mut f = CalibrationForm::new();
        f.fit(&s);
        f.cols[2] = 3.0;
        f.last_col = 2;
        f.fit(&SheetDef { cols: 2, rows: 6, ..s });
        assert_eq!((f.cols.as_slice(), f.rows.len(), f.last_col), (&[0.0, 0.0][..], 6, 0));
    }

    #[test]
    fn dense_fields_do_not_overlap() {
        assert_eq!(spread(&[10.0, 90.0], 64.0), [10.0, 90.0]);
        let s = spread(&[0.0, 20.0, 40.0], 64.0);
        assert_eq!(s, [-44.0, 20.0, 84.0]);
        assert_eq!(spread(&[5.0], 64.0), [5.0]);
    }
}
