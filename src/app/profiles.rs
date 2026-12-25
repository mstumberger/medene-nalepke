//! Čebelarji: izbirnik na obrazcih, obrazec s podatki in okno s seznamom.
use super::session::{Session, Window};
use super::theme;
use crate::config::{Config, Store};
use crate::model::PACKER_LABELS;
use crate::profile::Profile;
use eframe::egui::{self, RichText};

/// Kaj je uporabnik izbral v izbirniku.
pub enum Pick {
    Use(String),
    Open(Window),
}

fn field(ui: &mut egui::Ui, label: &str, text: &mut String, hint: &str) -> egui::Response {
    ui.label(label);
    ui.add(theme::input(text, hint))
}

/// Izbira čebelarja za eno nalepko; `current` je oznaka zdajšnjega.
pub fn picker(ui: &mut egui::Ui, id: &str, cfg: &Config, current: &str) -> Option<Pick> {
    let pick = choice(ui, id, cfg, current);
    if cfg.profiles.is_empty() {
        return pick;
    }
    pick.or(edit_button(ui))
}

/// Gumb, ki odpre seznam čebelarjev.
pub fn edit_button(ui: &mut egui::Ui) -> Option<Pick> {
    let button = ui.add(theme::quiet_button("Uredi čebelarje...").icon(theme::Icon::Pencil));
    button.on_hover_text("Popravi podatke ali dodaj novega čebelarja.").clicked().then_some(Pick::Open(Window::Profiles))
}

/// Samo izbirnik (brez gumba za urejanje).
pub fn choice(ui: &mut egui::Ui, id: &str, cfg: &Config, current: &str) -> Option<Pick> {
    let mut pick = None;
    if cfg.profiles.is_empty() {
        let add = ui.add(theme::button("Vpiši čebelarja..."));
        return add.on_hover_text("Ime in naslov sta na nalepki obvezna.").clicked().then_some(Pick::Open(Window::NewProfile));
    }
    let shown = cfg.profile(current).map_or("(drugi podatki)", |p| p.name.as_str());
    theme::combo(id).width(ui.available_width()).truncate().selected_text(shown).show_ui(ui, |ui| {
        for p in &cfg.profiles {
            let item = ui.selectable_label(p.id == current, format!("{}, {}", p.name, p.address));
            if item.clicked() && p.id != current {
                pick = Some(Pick::Use(p.id.clone()));
            }
        }
    });
    pick
}

/// Polja s podatki čebelarja. Vrne napako, če logotipa ni mogoče uvoziti.
/// `missing`: po neuspelem shranjevanju dobi prazno obvezno polje rdeč rob, ob `true` še kazalec.
pub fn form(ui: &mut egui::Ui, store: &Store, p: &mut Profile, missing: Option<bool>) -> Option<String> {
    let mut error = None;
    let name_empty = p.name.trim().is_empty();
    let name = field(ui, "Ime in priimek ali ime kmetije (obvezno)", &mut p.name, "npr. Janez Novak");
    let address = field(ui, "Poln naslov (obvezno)", &mut p.address, "npr. Glavna ulica 1, 1000 Ljubljana");
    if let Some(focus) = missing {
        let empty = [(name, name_empty), (address, p.address.trim().is_empty())];
        for (i, (r, _)) in empty.iter().filter(|(_, empty)| *empty).enumerate() {
            // odziv meri samo besedilo, rob polja je za toliko širši (`theme::input`)
            let frame = r.rect.expand2(egui::vec2(10.0, 8.0));
            ui.painter().rect_stroke(frame, 6.0, egui::Stroke::new(2.0_f32, theme::RED), egui::StrokeKind::Inside);
            if focus && i == 0 {
                r.request_focus();
            }
        }
    }
    if let Some(hint) = p.address_hint() {
        theme::notice(ui, theme::Tone::Warn, hint);
    }
    field(ui, "Telefon (ni obvezen)", &mut p.phone, "npr. 01 234 56 78");
    ui.label("Pred imenom na nalepki piše");
    ui.horizontal(|ui| {
        for label in PACKER_LABELS {
            theme::choice(ui, &mut p.label, label.to_string(), *label);
        }
    });
    field(ui, "Od kod je tvoj med (država porekla)", &mut p.country, "npr. Slovenija");
    // neobvezno je zloženo, dokler ni nič vpisano
    if p.logo.is_empty() && p.registration.is_empty() {
        theme::question(ui, "Več (ni obvezno)", |ui| extras(ui, store, p, &mut error));
    } else {
        extras(ui, store, p, &mut error);
    }
    error
}

/// Logotip in registrska številka.
fn extras(ui: &mut egui::Ui, store: &Store, p: &mut Profile, error: &mut Option<String>) {
    ui.horizontal(|ui| {
        ui.label("Logotip (ni obvezen)");
        let text = if p.logo.is_empty() { "Izberi sliko..." } else { "Zamenjaj sliko..." };
        if ui.add(theme::button(text)).on_hover_text("Slika SVG, PNG ali JPG. Pokaže se na dizajnih, ki imajo prostor za logotip čebelarja.").clicked() {
            let dialog = rfd::FileDialog::new().set_title("Izberi logotip").add_filter("Slike", &["svg", "png", "jpg", "jpeg"]);
            if let Some(path) = dialog.pick_file() {
                match store.import_logo(&path) {
                    Ok(saved) => p.logo = saved.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                    Err(e) => *error = Some(e),
                }
            }
        }
        if !p.logo.is_empty() {
            ui.add(egui::Label::new(theme::muted(&p.logo)).truncate());
            if ui.add(theme::quiet_button("Odstrani")).on_hover_text("Na nalepkah tega čebelarja ne bo logotipa.").clicked() {
                p.logo.clear();
            }
        }
    });
    field(ui, "Registrska številka (ni obvezna, na nalepki samo, če jo dodaš v dizajn)", &mut p.registration, "");
}

/// Višina vsebine vrstice v seznamu čebelarjev.
const ROW_H: f32 = 52.0;

/// Celica satovja z začetnicama imena.
fn initials(ui: &mut egui::Ui, name: &str) {
    let text: String = name.split_whitespace().filter_map(|w| w.chars().next()).take(2).flat_map(char::to_uppercase).collect();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::hover());
    ui.painter().add(egui::Shape::convex_polygon(theme::art::hexagon(rect.center(), 21.0), theme::ACCENT_SOFT.get(), egui::Stroke::NONE));
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text, theme::bold(theme::BODY), theme::ACCENT.get());
}

/// Okno s seznamom čebelarjev.
#[derive(Default)]
pub struct ProfilesWindow {
    edit: Option<Profile>,
    error: Option<String>,
    delete: Option<String>,
    /// po shranjevanju se zapre celo okno
    single: bool,
}

impl ProfilesWindow {
    /// Odprt obrazec za novega čebelarja.
    pub fn new_profile() -> ProfilesWindow {
        ProfilesWindow { edit: Some(Profile::default()), single: true, ..Default::default() }
    }

    /// `false`, ko se okno zapre.
    pub fn ui(&mut self, ctx: &egui::Context, s: &mut Session) -> bool {
        if let Some(id) = self.delete.clone() {
            self.delete_ui(ctx, s, &id);
            return true;
        }
        if self.edit.is_some() {
            return self.edit_ui(ctx, s);
        }
        self.list_ui(ctx, s)
    }

    fn list_ui(&mut self, ctx: &egui::Context, s: &mut Session) -> bool {
        let mut close = false;
        let closed = theme::modal(ctx, "cebelarji", "Čebelarji", 640.0, |ui| {
            ui.add(egui::Label::new("Podatke vpišeš enkrat, uporabijo se na vseh nalepkah čebelarja. Na eni nalepki je vedno samo en čebelar.").wrap());
            let height = (ctx.screen_rect().height() - 330.0).max(160.0);
            theme::dialog_scroll(ui, height, |ui| {
                if s.cfg.profiles.is_empty() {
                    theme::empty_state(ui, "Na seznamu ni še nikogar.");
                }
                for p in &s.cfg.profiles {
                    theme::card_frame(false).show(ui, |ui| {
                        let row = egui::vec2(ui.available_width(), ROW_H);
                        ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.set_min_height(ROW_H);
                            if ui.add(theme::quiet_button("Odstrani")).on_hover_text("Odstrani čebelarja s seznama.").clicked() {
                                self.delete = Some(p.id.clone());
                            }
                            if ui.add(theme::button("Uredi")).on_hover_text("Popravi ime, naslov, telefon ali logotip.").clicked() {
                                self.edit = Some(p.clone());
                            }
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                initials(ui, &p.name);
                                let text = egui::vec2(ui.available_width(), 46.0);
                                ui.allocate_ui_with_layout(text, egui::Layout::top_down(egui::Align::Min), |ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.add(egui::Label::new(RichText::new(&p.name).font(theme::bold(theme::LABEL))).truncate());
                                    let phone = if p.phone.is_empty() { String::new() } else { format!(", {}", p.phone) };
                                    ui.add(egui::Label::new(theme::muted(format!("{}{phone}", p.address))).truncate());
                                });
                            });
                        });
                    });
                }
            });
            ui.add_space(8.0);
            theme::actions(ui, |ui| {
                if ui.add(theme::primary_button("+ Dodaj čebelarja")).on_hover_text("Vpiši podatke še enega čebelarja.").clicked() {
                    self.edit = Some(Profile::default());
                }
                close = ui.add(theme::button("Zapri")).clicked();
            });
        });
        !(close || closed)
    }

    fn edit_ui(&mut self, ctx: &egui::Context, s: &mut Session) -> bool {
        let Some(p) = &mut self.edit else { return true };
        let new = p.id.is_empty();
        let (mut save, mut cancel) = (false, false);
        let title = if new { "Nov čebelar" } else { "Podatki čebelarja" };
        // okno ob zapiranju tipko porabi, zato jo preberemo prej
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        // klik ob oknu ga ne zapre: vpisani podatki bi se izgubili
        theme::modal(ctx, "cebelar", title, 560.0, |ui| {
            let height = (ctx.screen_rect().height() - 220.0).max(200.0);
            egui::ScrollArea::vertical().max_height(height).auto_shrink([false, true]).show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 14.0);
                if let Some(e) = form(ui, &s.store, p, None) {
                    self.error = Some(e);
                }
            });
            if let Some(e) = &self.error {
                theme::notice(ui, theme::Tone::Error, e);
            }
            ui.add_space(8.0);
            theme::actions(ui, |ui| {
                save = ui.add(theme::primary_button("Shrani")).clicked();
                cancel = ui.add(theme::button("Prekliči")).clicked();
            });
        });
        // Esc zapre samo še prazen obrazec, da se vpisano ne izgubi
        cancel |= esc && new && *p == Profile::default();
        if save {
            let result = if new { s.cfg.add_profile(p.clone()).map(Some) } else { s.cfg.update_profile(p.clone()).map(|_| None) };
            match result {
                Ok(added) => {
                    if let Some(id) = added.filter(|_| self.single) {
                        s.cfg.use_profile(&id);
                    }
                    s.toast = Some("Podatki čebelarja so shranjeni.".into());
                    cancel = true;
                }
                Err(e) => self.error = Some(e),
            }
        }
        if cancel {
            self.edit = None;
            self.error = None;
            return !self.single;
        }
        true
    }

    fn delete_ui(&mut self, ctx: &egui::Context, s: &mut Session, id: &str) {
        let name = s.cfg.profile(id).map(|p| p.name.clone()).unwrap_or_default();
        let heir = s.cfg.profiles.iter().find(|p| p.id != id).map(|p| p.name.clone());
        let uses = s.cfg.profile_uses(id);
        let (mut ok, mut cancel) = (false, false);
        cancel |= theme::modal(ctx, "odstrani-cebelarja", "Odstrani čebelarja", 500.0, |ui| {
            match &heir {
                None => {
                    ui.add(egui::Label::new("To je edini čebelar, zato ga ni mogoče odstraniti. Izberi »Uredi« in popravi njegove podatke.").wrap());
                }
                Some(heir) => {
                    ui.add(egui::Label::new(format!("Odstranim čebelarja »{name}«?")).wrap());
                    if uses > 0 {
                        let text = format!("Je na {} na poli. Te nalepke dobijo podatke čebelarja »{heir}«.", super::labels_count(uses));
                        theme::notice(ui, theme::Tone::Warn, &text);
                    }
                }
            }
            ui.add_space(10.0);
            theme::actions(ui, |ui| {
                if heir.is_some() {
                    ok = ui.add(theme::danger_button("Odstrani")).clicked();
                }
                cancel |= ui.add(theme::button(if heir.is_some() { "Prekliči" } else { "V redu" })).clicked();
            });
        });
        if ok {
            if let Err(e) = s.delete_profile(id) {
                s.error = Some(e);
            }
        }
        if ok || cancel {
            self.delete = None;
        }
    }
}
