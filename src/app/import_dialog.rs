//! Okno "Uvozi SVG": izbira datoteke, potrditev oblike in velikosti, poročilo po uvozu.
use super::session::Session;
use super::theme;
use crate::import::{self, Art};
use crate::template::Shape;
use eframe::egui::{self, RichText};
use std::path::Path;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Round,
    Rect,
    Ellipse,
}

pub(crate) struct ImportDialog {
    art: Art,
    name: String,
    kind: Kind,
    width: f64,
    height: f64,
    split: bool,
    error: Option<String>,
    /// po uvozu: (oznaka novega dizajna, kaj je bilo poenostavljeno)
    done: Option<(String, Vec<String>)>,
}

/// Gumb za uvoz: izbere datoteko in odpre okno.
pub(crate) fn pick(s: &mut Session) {
    let dialog = rfd::FileDialog::new().set_title("Uvozi SVG, AI ali PDF").add_filter("Slike SVG, AI ali PDF", &["svg", "ai", "pdf"]);
    if let Some(path) = dialog.pick_file() {
        open(s, &path);
    }
}

/// Prebere datoteko in odpre okno; napako pokaže uporabniku.
pub(crate) fn open(s: &mut Session, path: &Path) {
    match ImportDialog::new(path) {
        Ok(d) => s.import = Some(Box::new(d)),
        Err(e) => s.error = Some(e),
    }
}

impl ImportDialog {
    fn new(path: &Path) -> Result<ImportDialog, String> {
        let art = import::read(path)?;
        let name: String = path.file_stem().map(|n| n.to_string_lossy().chars().take(60).collect()).unwrap_or_default();
        let (kind, width, height) = match import::suggested_shape(&art) {
            Shape::Round { diameter, .. } => (Kind::Round, diameter, diameter),
            Shape::Rect { width, height, .. } => (Kind::Rect, width, height),
            _ => (Kind::Rect, art.width, art.height),
        };
        Ok(ImportDialog { art, name, kind, width, height, split: true, error: None, done: None })
    }

    fn shape(&self) -> Shape {
        let (width, height) = (self.width, self.height);
        match self.kind {
            Kind::Round => Shape::Round { diameter: width, bleed: 2.0, inner_r: 0.0, open_deg: 0.0, low_r: 0.0 },
            Kind::Rect => Shape::Rect { width, height, corner_r: 0.0, bleed: 2.0 },
            Kind::Ellipse => Shape::Ellipse { width, height, bleed: 2.0 },
        }
    }

    fn create(&mut self, s: &mut Session) {
        let name = self.name.trim();
        let name = if name.is_empty() { "Uvožena nalepka" } else { name };
        let result = import::design(&s.store, &self.art, name, self.shape(), self.split)
            .and_then(|i| Ok((s.store.save_template(name, &i.template)?, i.report)));
        match result {
            Ok(done) => {
                s.reload_designs();
                self.done = Some(done);
            }
            Err(e) => self.error = Some(e),
        }
    }
}

/// Nariše okno. Vrne oznako dizajna, ki naj se odpre v urejevalniku.
pub(crate) fn show(ctx: &egui::Context, s: &mut Session) -> Option<String> {
    let mut d = s.import.take()?;
    let mut close = false;
    let mut open = None;
    let dismissed = theme::modal(ctx, "uvoz-svg", "Uvoz risbe", 520.0, |ui| {
        if let Some((id, report)) = &d.done {
            ui.label("Nov dizajn je shranjen med tvoje dizajne.");
            ui.label("Besedilo iz datoteke je risba. Pred tiskom dodaj polja s podatki (+ Dodaj - Polje s podatkom).");
            ui.add_space(6.0);
            for line in report {
                ui.add(egui::Label::new(RichText::new(line).color(theme::ORANGE)).wrap());
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.add(theme::primary_button("Odpri v urejevalniku")).clicked() {
                    open = Some(id.clone());
                }
                if ui.add(theme::button("Zapri")).clicked() {
                    close = true;
                }
            });
            return;
        }
        let mm = |v: f64| format!("{v:.1}").replace('.', ",");
        ui.label(format!("Risba v datoteki meri {} × {} mm.", mm(d.art.width), mm(d.art.height)));
        ui.add(egui::Label::new(theme::muted("Preveri obliko in velikost nalepke. Risba se ji v celoti prilega.")).wrap());
        ui.add_space(8.0);
        egui::Grid::new("uvoz-mere").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            ui.label("Ime");
            ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(300.0));
            ui.end_row();
            ui.label("Oblika");
            ui.horizontal(|ui| {
                ui.radio_value(&mut d.kind, Kind::Round, "okrogla");
                ui.radio_value(&mut d.kind, Kind::Rect, "pravokotna");
                ui.radio_value(&mut d.kind, Kind::Ellipse, "ovalna");
            });
            ui.end_row();
            let size = |ui: &mut egui::Ui, text: &str, v: &mut f64| {
                ui.label(text);
                let field = egui::DragValue::new(v)
                    .range(10.0..=300.0)
                    .speed(0.2)
                    .custom_formatter(|n, _| format!("{n:.1}").replace('.', ","))
                    .custom_parser(|s| s.trim().replace(',', ".").parse().ok())
                    .suffix(" mm");
                ui.add_sized([110.0, 30.0], field);
                ui.end_row();
            };
            if d.kind == Kind::Round {
                size(ui, "Premer", &mut d.width);
            } else {
                size(ui, "Širina", &mut d.width);
                size(ui, "Višina", &mut d.height);
            }
        });
        ui.add_space(8.0);
        ui.radio_value(&mut d.split, true, "Razstavi na plasti (like in barve lahko urejaš)");
        ui.radio_value(&mut d.split, false, "Ena slika čez vso nalepko (videti natanko tako kot v datoteki)");
        if let Some(e) = &d.error {
            ui.add(egui::Label::new(RichText::new(e).color(theme::RED)).wrap());
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.add(theme::primary_button("Uvozi")).clicked() {
                d.create(s);
            }
            if ui.add(theme::button("Prekliči")).clicked() {
                close = true;
            }
        });
    });
    if open.is_none() && !close && !dismissed {
        s.import = Some(d);
    }
    open
}
