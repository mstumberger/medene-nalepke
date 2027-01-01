//! Okno "Slike in pisave": uvožene datoteke, kje so uporabljene, izbris in zamenjava slike.
use super::{ops, Editing};
use crate::app::session::Session;
use crate::app::theme;
use crate::fonts;
use crate::template::Template;
use eframe::egui::{self, RichText};
use std::path::PathBuf;

struct FontFile {
    file: String,
    path: PathBuf,
    family: Option<String>,
}

enum Target {
    Image(String),
    Font(PathBuf),
}

#[derive(Default)]
pub(crate) struct Window {
    /// prebrane ob prvem izrisu in po spremembi
    fonts: Option<Vec<FontFile>>,
    /// kar čaka na potrditev izbrisa, z opozorilom
    confirm: Option<(Target, String)>,
}

fn read_fonts(s: &Session) -> Vec<FontFile> {
    s.store
        .font_files()
        .into_iter()
        .map(|(file, path)| {
            // registracija iste vsebine ne naredi nič novega, pove pa ime družine
            let family = std::fs::metadata(&path)
                .ok()
                .filter(|m| m.len() <= 20 * 1024 * 1024)
                .and_then(|_| std::fs::read(&path).ok())
                .and_then(|b| fonts::register(b).ok())
                .map(|i| i.family);
            FontFile { file, path, family }
        })
        .collect()
}

/// Vsi dizajni: shranjeni in odprti z morebitnimi neshranjenimi spremembami.
fn all(s: &Session) -> impl Iterator<Item = &Template> {
    s.designs.iter().map(|d| &d.template).chain(s.current.iter().map(|c| &c.template))
}

/// Kje je slika uporabljena: imena dizajnov in čebelarjev, ki jo imajo za logotip.
pub(super) fn image_users(s: &Session, name: &str) -> Vec<String> {
    let mut users = ops::used_by(all(s), |t| ops::uses_image(t, name));
    users.extend(s.cfg.profiles.iter().filter(|p| p.logo == name).map(|p| format!("čebelar {}", p.name)));
    users
}

/// Uvozi novo sliko in vanjo preusmeri vse sklice na staro. Stara datoteka ostane.
pub(super) fn replace(s: &mut Session, ed: &mut Editing, old: &str, source: &std::path::Path) -> Result<(), String> {
    let new = s.store.import_logo(source)?.file_name().ok_or("Slike ni bilo mogoče shraniti.")?.to_string_lossy().into_owned();
    let open = s.current.as_ref().map(|c| (c.id.clone(), c.dirty));
    for d in s.designs.to_vec() {
        if d.builtin {
            continue;
        }
        let mut t = d.template.clone();
        if ops::repoint_image(&mut t, old, &new) {
            s.store.update_template(&d.id, &t)?;
        }
    }
    s.reload_designs();
    ed.edit(s, "Zamenjana slika", |t| {
        ops::repoint_image(t, old, &new);
    });
    // odprti uporabnikov dizajn je na disku že popravljen
    if let (Some(c), Some((id, false))) = (s.current.as_mut(), open) {
        if c.id == id && !c.builtin {
            c.dirty = false;
        }
    }
    Ok(())
}

pub(super) fn show(ctx: &egui::Context, s: &mut Session, ed: &mut Editing) {
    let Some(mut w) = ed.assets.take() else { return };
    let files = w.fonts.take().unwrap_or_else(|| read_fonts(s));
    let mut close = false;
    let mut delete = None;
    let mut swap = None;
    let mut answer = None;
    let dismissed = theme::modal(ctx, "slike-in-pisave", "Slike in pisave", 640.0, |ui| {
        if let Some((_, warning)) = &w.confirm {
            ui.add(egui::Label::new(warning).wrap());
            theme::actions(ui, |ui| {
                if ui.add(theme::danger_button("Izbriši")).clicked() {
                    answer = Some(true);
                }
                if ui.add(theme::button("Prekliči")).clicked() {
                    answer = Some(false);
                }
            });
            return;
        }
        egui::ScrollArea::vertical().max_height(ui.ctx().screen_rect().height() - 220.0).auto_shrink([false, true]).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 14.0);
            theme::section_header(ui, "Slike in logotipi");
            let images = s.store.assets();
            if images.is_empty() {
                theme::notice(ui, theme::Tone::Info, "Ni uvoženih slik.");
            }
            for a in &images {
                let users = image_users(s, &a.name);
                entry(ui, &a.name, &users, |ui| {
                    if ui.button("Izbriši").on_hover_text("Izbriše datoteko iz programa.").clicked() {
                        delete = Some((Target::Image(a.name.clone()), a.name.clone(), users.clone()));
                    }
                    if ui.button("Zamenjaj...").on_hover_text("Zamenja sliko v vseh dizajnih.").clicked() {
                        swap = Some(a.name.clone());
                    }
                });
            }
            theme::section_header(ui, "Pisave");
            if files.is_empty() {
                theme::notice(ui, theme::Tone::Info, "Ni uvoženih pisav.");
            }
            for f in &files {
                let users = f.family.as_ref().map_or_else(Vec::new, |family| ops::used_by(all(s), |t| ops::uses_font(t, family)));
                let name = f.family.as_ref().map_or_else(|| f.file.clone(), |family| format!("{family} ({})", f.file));
                entry(ui, &name, &users, |ui| {
                    if ui.button("Izbriši").on_hover_text("Izbriše datoteko iz programa.").clicked() {
                        delete = Some((Target::Font(f.path.clone()), name.clone(), users.clone()));
                    }
                });
            }
            ui.add_space(4.0);
            ui.label(theme::muted("Izbrisana pisava ostane na voljo do ponovnega zagona programa."));
        });
        ui.add_space(8.0);
        theme::actions(ui, |ui| close = ui.add(theme::button("Zapri")).clicked());
    });
    w.fonts = Some(files);
    if let Some((target, name, users)) = delete {
        let warning = ops::delete_warning(&users).map_or_else(|| format!("Izbrišem »{name}«?"), |w| format!("Izbrišem »{name}«? {w}"));
        w.confirm = Some((target, warning));
    }
    match answer {
        Some(true) => {
            let result = match w.confirm.take() {
                Some((Target::Image(name), _)) => s.store.delete_asset(&name),
                Some((Target::Font(path), _)) => std::fs::remove_file(path).map_err(|_| "Te pisave ni mogoče izbrisati.".to_string()),
                None => Ok(()),
            };
            if let Err(e) = result {
                s.error = Some(e);
            }
            w.fonts = None;
        }
        Some(false) => w.confirm = None,
        None => {}
    }
    if let Some(old) = swap {
        let dialog = rfd::FileDialog::new().set_title("Izberi novo sliko").add_filter("Slike", &["svg", "png", "jpg", "jpeg"]);
        if let Some(path) = dialog.pick_file() {
            match replace(s, ed, &old, &path) {
                Ok(()) => s.toast = Some("Slika je zamenjana v vseh tvojih dizajnih.".into()),
                Err(e) => s.error = Some(e),
            }
        }
    }
    // Esc pri potrditvi zapre samo potrditev
    if dismissed && w.confirm.is_some() {
        w.confirm = None;
    } else if close || dismissed {
        return;
    }
    ed.assets = Some(w);
}

fn entry(ui: &mut egui::Ui, name: &str, users: &[String], buttons: impl FnOnce(&mut egui::Ui)) {
    theme::card_frame(false).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                buttons(ui);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(name).font(theme::bold(theme::BODY))).truncate());
                });
            });
        });
        let used = if users.is_empty() { "Ni v uporabi.".to_string() } else { format!("Uporablja: {}", users.join(", ")) };
        ui.add(egui::Label::new(theme::muted(used)).wrap());
    });
}
