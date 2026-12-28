//! Plošča "Predloga za poravnavo" v urejevalniku: uvoz, vidnost, lega, velikost in zaklep.
use super::canvas::Tool;
use super::Editing;
use crate::app::session::Session;
use crate::app::theme;
use crate::reference::{Reference, MAX_REFERENCES};
use crate::template::{Shape, Template};
use eframe::egui::{self, RichText};
use std::path::Path;

/// Širina nalepke v mm, na katero se postavi nova predloga.
fn label_width(t: &Template) -> f64 {
    match t.shape {
        Shape::Round { diameter, .. } => diameter,
        Shape::Rect { width, .. } | Shape::Ellipse { width, .. } | Shape::Amphora { width, .. } | Shape::Jar { width, .. } => width,
    }
}

/// Uvozi sliko v mapo programa in jo doda kot predlogo čez celo širino nalepke.
pub(super) fn add(s: &mut Session, ed: &mut Editing, source: &Path) -> Result<(), String> {
    let Some(t) = ed.template(s) else { return Ok(()) };
    if t.references.len() >= MAX_REFERENCES {
        return Err(format!("Dizajn ima lahko največ {MAX_REFERENCES} predloge za poravnavo."));
    }
    let saved = s.store.import_logo(source)?;
    let file = saved.file_name().ok_or("Slike ni bilo mogoče shraniti.")?.to_string_lossy().into_owned();
    let w = label_width(&t);
    ed.edit(s, "Dodana predloga za poravnavo", |t| t.references.push(Reference { file, w, ..Default::default() }));
    Ok(())
}

pub(super) fn add_from_file(s: &mut Session, ed: &mut Editing) {
    let dialog = rfd::FileDialog::new().set_title("Izberi sliko za poravnavo").add_filter("Slike", &["png", "jpg", "jpeg", "svg"]);
    if let Some(path) = dialog.pick_file() {
        if let Err(e) = add(s, ed, &path) {
            s.error = Some(e);
        }
    }
}

/// Plošča pod seznamom plasti; brez predlog je ni.
pub(super) fn panel(ui: &mut egui::Ui, s: &mut Session, ed: &mut Editing) {
    let Some(mut t) = ed.template(s) else { return };
    if t.references.is_empty() {
        return;
    }
    let before = t.references.clone();
    let mut remove = None;
    let height = (ui.available_height() * 0.55).min(330.0);
    egui::TopBottomPanel::bottom("predloge-za-poravnavo").resizable(false).exact_height(height).show_inside(ui, |ui| {
        ui.add_space(4.0);
        ui.label(RichText::new("Predloga za poravnavo").font(theme::bold(theme::BODY)));
        ui.add(egui::Label::new(theme::muted("Samo na zaslonu, nikoli se ne natisne.")).wrap());
        egui::ScrollArea::vertical().id_salt("predloge").auto_shrink([false, false]).show(ui, |ui| {
            for (i, r) in t.references.iter_mut().enumerate() {
                ui.separator();
                ui.horizontal(|ui| {
                    ui.checkbox(&mut r.visible, "Pokaži");
                    ui.checkbox(&mut r.locked, "Zakleni").on_hover_text("Zaklenjene predloge ni mogoče po nesreči premakniti.");
                    if ui.button("Odstrani").on_hover_text("Odstrani predlogo iz dizajna.").clicked() {
                        remove = Some(i);
                    }
                });
                ui.add(egui::Label::new(theme::muted(r.file.clone())).truncate());
                let mut percent = r.opacity * 100.0;
                if ui.add(egui::Slider::new(&mut percent, 5.0..=100.0).suffix(" %").fixed_decimals(0).text("vidnost")).changed() {
                    r.opacity = percent / 100.0;
                }
                ui.add_enabled_ui(!r.locked, |ui| {
                    let field = |ui: &mut egui::Ui, text: &str, v: &mut f64| {
                        ui.horizontal(|ui| {
                            ui.add_sized([96.0, 20.0], egui::Label::new(text));
                            ui.add(egui::DragValue::new(v).speed(0.2).suffix(" mm").max_decimals(1));
                        });
                    };
                    field(ui, "Širina", &mut r.w);
                    field(ui, "Desno/levo", &mut r.x);
                    field(ui, "Dol/gor", &mut r.y);
                    let moving = matches!(ed.tool, Tool::Reference(at) if at == i);
                    let text = if moving { "Končaj premikanje" } else { "Premakni z miško" };
                    if ui.add_enabled(r.visible, egui::SelectableLabel::new(moving, text)).clicked() {
                        ed.tool = if moving { Tool::Select } else { Tool::Reference(i) };
                        ed.selected.clear();
                    }
                });
            }
        });
    });
    if let Some(i) = remove {
        t.references.remove(i);
        ed.tool = Tool::Select;
    }
    if t.references != before {
        // zaporedni popravki iste vrednosti so en korak razveljavitve
        ed.commit(s, t, "Predloga za poravnavo", Some(0x5245_4650));
    }
}
