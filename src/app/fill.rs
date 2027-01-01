//! Preprosti način, 2. korak: podatki na nalepki in velik predogled z ugotovitvami.
use super::batch_form;
use super::print_screen::{date_row, number_combo_ids, text_field, unchecked_body};
use super::product_form::{self, Needs};
use super::profiles::{self, Pick};
use super::session::{Nav, Session, Window};
use super::theme::{self, Icon, Tone};
use super::thumbs::Thumbs;
use crate::enlarge;
use crate::model::{Date, Group};
use crate::rules::{self, Finding, Level, Topic};
use eframe::egui::{self, RichText};

const FORM_W: f32 = 500.0;
/// Daljša stranica predogleda v pikah.
const PREVIEW_PX: f64 = 1200.0;

pub struct FillScreen {
    preview: Thumbs,
    /// ključ vsebine in ugotovitve zanjo
    checked: Option<(String, Vec<Finding>)>,
    /// na nalepki ni prostora za večje številke: predlagane druge (oznaka, ime)
    no_room: Option<Vec<(String, String)>>,
    /// vpis v odprtem oknu »Nov lot«
    new_lot: Option<String>,
    /// napake izrisa (npr. manjkajoča slika); teh potrditev tiska ne odpravi
    broken: Vec<String>,
    /// odprto okno za potrditev tiska brez obveznih podatkov
    anyway: bool,
}

impl Default for FillScreen {
    fn default() -> Self {
        FillScreen { preview: Thumbs::with_size(3, PREVIEW_PX), checked: None, no_room: None, new_lot: None, broken: Vec::new(), anyway: false }
    }
}

impl FillScreen {
    pub fn ui(&mut self, ctx: &egui::Context, s: &mut Session) -> Option<Nav> {
        let Some(id) = s.current.as_ref().map(|c| c.id.clone()) else { return Some(Nav::Start) };
        if s.current.as_ref().is_some_and(|c| c.template.group() != s.cfg.fields.product.group()) {
            // dizajn je v urejevalniku dobil drug izdelek
            s.select_design(&id);
        }
        self.check(s);
        let mut nav = None;
        self.buttons(ctx, s, &id, &mut nav);
        egui::SidePanel::left("podatki").frame(theme::panel_frame()).exact_width(FORM_W).resizable(false).show_separator_line(false).show(ctx, |ui| {
            let out = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 14.0);
                form(ui, s, &id, &mut self.new_lot);
                ui.add_space(14.0);
            });
            theme::scroll_fade(ui, &out, theme::PAGE_BG);
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::CANVAS_BG.get())).show(ctx, |ui| self.preview(ui, s));
        self.no_room_dialog(ctx, s, &mut nav);
        self.anyway_dialog(ctx, s, &id, &mut nav);
        batch_form::new_lot_dialog(ctx, &mut s.cfg, &mut self.new_lot);
        nav
    }

    /// Za številke te količine na nalepki ni prostora: pove to in ponudi nalepke, na katerih je.
    fn no_room_dialog(&mut self, ctx: &egui::Context, s: &Session, nav: &mut Option<Nav>) {
        let Some(others) = &self.no_room else { return };
        let quantity = s.cfg.fields.quantity.trim();
        let mut stay = false;
        let closed = theme::modal(ctx, "ni-prostora", "Na tej nalepki ni dovolj prostora", 520.0, |ui| {
            ui.add(egui::Label::new(format!("Za {quantity} morajo biti številke večje, a bi se na tej nalepki dotikale drugega besedila. Nalepka je ostala, kakršna je.")).wrap());
            ui.add_space(8.0);
            let wide = egui::vec2(ui.available_width(), 44.0);
            if others.is_empty() {
                ui.add(egui::Label::new("Tudi na drugih nalepkah ni prostora. Vpiši manjšo količino ali klikni »Uredi oblikovanje«.").wrap());
            } else {
                ui.label("Izberi nalepko, na kateri je prostora dovolj (podatki ostanejo):");
                for (id, name) in others {
                    if ui.add(theme::button(name).min_size(wide)).clicked() {
                        *nav = Some(Nav::Open(id.clone()));
                    }
                }
            }
            theme::actions(ui, |ui| stay = ui.add(theme::button("Prekliči")).clicked());
        });
        if closed || stay || nav.is_some() {
            self.no_room = None;
        }
    }

    /// Obvezni podatki manjkajo: na tisk gre uporabnik šele po tej potrditvi.
    fn anyway_dialog(&mut self, ctx: &egui::Context, s: &mut Session, id: &str, nav: &mut Option<Nav>) {
        if !self.anyway {
            return;
        }
        let reasons: Vec<String> = self.findings(Level::Block).map(|f| f.text.clone()).collect();
        let (mut ok, mut cancel) = (false, false);
        cancel |= theme::modal(ctx, "vseeno-natisni", rules::UNCHECKED_TITLE, 520.0, |ui| {
            unchecked_body(ui, &reasons);
            theme::actions(ui, |ui| {
                ok = ui.add(theme::danger_button(rules::UNCHECKED_BUTTON)).clicked();
                cancel |= ui.add(theme::button(rules::UNCHECKED_FIX)).clicked();
            });
        });
        if ok {
            s.cfg.unchecked.insert(id.to_string());
            *nav = Some(Nav::Print);
        }
        if ok || cancel || reasons.is_empty() {
            self.anyway = false;
        }
    }

    /// Ugotovitve se izračunajo na novo samo ob spremembi.
    fn check(&mut self, s: &Session) {
        let Some(c) = &s.current else { return };
        let key = Thumbs::key(&c.template, &s.cfg.fields);
        if self.checked.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        let r = s.render_design(&c.template, &s.cfg.fields, "");
        let mut found = rules::check(&c.template, &s.cfg.fields, &r);
        self.broken.clone_from(&r.problems);
        found.extend(r.problems.iter().map(|p| Finding { level: Level::Block, topic: Topic::Other, text: p.clone() }));
        // na tem zaslonu je gumb za čebelarja levo zgoraj
        let button = if s.cfg.profiles.is_empty() { "Vpiši čebelarja..." } else { "Uredi čebelarje..." };
        for finding in found.iter_mut().filter(|f| f.topic == Topic::Packer) {
            finding.text = finding.text.replace("Vpiši ga pod »Čebelarji«.", &format!("Levo zgoraj klikni »{button}«."));
        }
        self.checked = Some((key, found));
    }

    fn findings(&self, level: Level) -> impl Iterator<Item = &Finding> {
        self.checked.iter().flat_map(|(_, f)| f).filter(move |f| f.level == level)
    }

    fn buttons(&mut self, ctx: &egui::Context, s: &mut Session, id: &str, nav: &mut Option<Nav>) {
        let missing = self.findings(Level::Block).next().is_some();
        // napake izrisa ostanejo zapora; kar zahtevajo pravila, sme uporabnik potrditi
        let confirmed = missing && self.broken.is_empty() && s.cfg.unchecked.contains(id);
        let blocked = missing && !confirmed;
        let can_confirm = blocked && self.broken.is_empty();
        let only_date = self.findings(Level::Block).all(|f| f.topic == Topic::Date);
        egui::TopBottomPanel::bottom("podatki-gumbi").frame(theme::footer_frame()).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.add(theme::button("Nazaj").icon(Icon::Back)).on_hover_text("Izberi drugo nalepko. Vpisani podatki ostanejo.").clicked() {
                    *nav = Some(Nav::Start);
                }
                let edit = ui.add(theme::button("Uredi oblikovanje").icon(Icon::Pencil));
                if edit.on_hover_text("Spremeni barve, pisave, slike in postavitev nalepke.").clicked() {
                    *nav = Some(Nav::Edit(id.to_string()));
                }
                if ui.add(theme::quiet_button("Kaj mora biti na nalepki")).on_hover_text("Pravila v preprostih besedah.").clicked() {
                    s.window = Some(Window::Rules);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // manjkajo samo obvezni podatki: gumb ostane živ in najprej vpraša za potrditev
                    let next = ui.add_enabled(!blocked || can_confirm, theme::primary_button("Naprej na tisk").min_size(egui::vec2(180.0, 46.0)));
                    if next.on_disabled_hover_text("Najprej popravi, kar je napisano z rdečo.").clicked() {
                        if can_confirm {
                            self.anyway = true;
                        } else {
                            *nav = Some(Nav::Print);
                        }
                    }
                    if blocked {
                        let what = if only_date { "Najprej popravi: Uporabno najmanj do." } else { "Najprej popravi rdeče označeno." };
                        theme::status(ui, Tone::Error, what);
                    } else if confirmed {
                        theme::status(ui, Tone::Warn, "Tisk brez obveznih podatkov je potrjen.");
                    } else if ui.available_width() > 240.0 {
                        theme::status(ui, Tone::Good, "Obvezni podatki so vpisani.");
                    }
                });
            });
        });
    }

    fn preview(&mut self, ui: &mut egui::Ui, s: &mut Session) {
        // kdor je potrdil tisk brez obveznih podatkov, opozoril o njih ne potrebuje
        let confirmed = self.broken.is_empty() && s.current.as_ref().is_some_and(|c| s.cfg.unchecked.contains(&c.id));
        let blocks: Vec<Finding> = self.findings(Level::Block).filter(|_| !confirmed).cloned().collect();
        let hints: Vec<String> = self.findings(Level::Warn).filter(|_| !confirmed).map(|f| f.text.clone()).collect();
        let mut enlarge = false;
        if !blocks.is_empty() || !hints.is_empty() {
            let frame = egui::Frame::new().fill(theme::PAGE_BG.get()).inner_margin(egui::Margin { left: 16, right: 8, top: 12, bottom: 12 });
            egui::TopBottomPanel::bottom("ugotovitve").frame(frame).show_separator_line(false).show_inside(ui, |ui| {
                egui::ScrollArea::vertical().max_height(230.0).min_scrolled_height(130.0).auto_shrink([false, true]).show(ui, |ui| {
                    ui.set_max_width(ui.available_width() - 14.0);
                    if !blocks.is_empty() {
                        theme::notice_box(ui, Tone::Error, |ui| {
                            ui.label(RichText::new("To je treba popraviti").font(theme::bold(theme::LABEL)).color(theme::RED));
                            for f in &blocks {
                                ui.add(egui::Label::new(RichText::new(format!("•  {}", f.text))).wrap());
                                if f.topic == Topic::Size {
                                    enlarge |= ui.add(theme::button("Povečaj številke")).on_hover_text("Program sam poveča številke neto količine.").clicked();
                                }
                            }
                        });
                    }
                    if !hints.is_empty() {
                        theme::notice_box(ui, Tone::Warn, |ui| {
                            ui.label(RichText::new("Preveri še").font(theme::bold(theme::LABEL)).color(theme::ORANGE));
                            for text in &hints {
                                ui.add(egui::Label::new(RichText::new(format!("•  {text}"))).wrap());
                            }
                        });
                    }
                });
            });
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::CANVAS_BG.get()).inner_margin(28.0)).show_inside(ui, |ui| {
            let (Some(c), Some((key, _))) = (&s.current, &self.checked) else { return };
            let texture = self.preview.get(ui.ctx(), key, || s.render_design(&c.template, &s.cfg.fields, ""));
            let (space, size) = (ui.available_size(), texture.size_vec2());
            let k = (space.x / size.x).min(space.y / size.y).max(0.01);
            ui.centered_and_justified(|ui| ui.add(egui::Image::new(egui::load::SizedTexture::new(texture.id(), size * k))));
        });
        if enlarge {
            let (fields, assets) = (s.cfg.fields.clone(), s.store.assets_dir());
            let done = s.current.as_mut().is_some_and(|c| {
                let ok = enlarge::enlarge_quantity(&mut c.template, &fields, Some(&assets));
                c.dirty |= ok;
                ok
            });
            if done {
                s.toast = Some("Številke so povečane. Preglej, ali je nalepka še lepa.".into());
            } else {
                let current = s.current.as_ref().map_or("", |c| c.id.as_str());
                let others = enlarge::designs_with_room(&s.designs, current, &fields, Some(&assets));
                self.no_room = Some(others.into_iter().filter_map(|id| Some((id.clone(), s.design(&id)?.name.clone()))).collect());
            }
        }
    }
}

/// Obroba okoli imena medu z enim klikom (na predtiskani nalepki ne).
fn name_outline(ui: &mut egui::Ui, s: &mut Session) {
    let Some(current) = s.current.as_mut().filter(|c| c.template.overprint.is_none()) else { return };
    let Some(mut on) = rules::name_outline(&current.template) else { return };
    if ui.checkbox(&mut on, "Obroba okoli imena").on_hover_text("Ime je z obrobo bolj vidno na pisanem ozadju.").changed() {
        rules::set_name_outline(&mut current.template, on);
        current.dirty = true;
    }
}

fn form(ui: &mut egui::Ui, s: &mut Session, design: &str, new_lot: &mut Option<String>) {
    theme::title(ui, "Kaj naj piše na nalepki?");
    ui.add_space(4.0);
    theme::card(ui, |ui| {
        // gumb za urejanje je v vrstici z naslovom polja, da kartica ni previsoka
        let mut edit = None;
        ui.horizontal(|ui| {
            ui.vertical(|ui| theme::field_label(ui, "Čebelar"));
            if !s.cfg.profiles.is_empty() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| edit = profiles::edit_button(ui));
            }
        });
        match edit.or(profiles::choice(ui, "cebelar-podatki", &s.cfg, &s.cfg.fields.profile)) {
            Some(Pick::Use(id)) => s.cfg.assign_profile(design, &id),
            Some(Pick::Open(window)) => s.window = Some(window),
            None => {}
        }
    });
    let Some(needs) = s.current.as_ref().map(|c| Needs::of(&c.template)) else { return };
    theme::card(ui, |ui| contents(ui, s, &needs));
    theme::card(ui, |ui| dates_and_lot(ui, s, &needs, new_lot));
    if needs.country || needs.group != Group::Spirits {
        theme::card(ui, |ui| {
            theme::field_label(ui, "Država porekla");
            product_form::origin(ui, "pokrajina-podatki", &mut s.cfg.fields, &needs);
        });
    }
    if !needs.extras || needs.group != Group::Honey {
        return;
    }
    let f = &mut s.cfg.fields;
    theme::question(ui, "Dodatno: angleško ime in navodilo", |ui| {
        ui.checkbox(&mut f.subtitle_on, "Izpiši angleško ime");
        ui.add_enabled_ui(f.subtitle_on, |ui| text_field(ui, &mut f.subtitle, "npr. FOREST HONEY"));
        ui.label("Navodilo o kristalizaciji (ni obvezno)");
        ui.add(egui::TextEdit::multiline(&mut f.note).desired_rows(2).desired_width(f32::INFINITY).margin(egui::vec2(10.0, 8.0)));
    });
}

/// Kaj je v kozarcu in koliko.
fn contents(ui: &mut egui::Ui, s: &mut Session, needs: &Needs) {
    let f = &mut s.cfg.fields;
    theme::field_label(ui, product_form::kind_title(needs.group));
    product_form::kind(ui, "med-podatki", f, needs);
    ui.label(theme::muted("Drugo ime lahko kar vpišeš v polje."));
    product_form::cold(ui, f, needs);
    name_outline(ui, s);
    let f = &mut s.cfg.fields;

    theme::field_label(ui, product_form::quantity_title(needs.group));
    if product_form::quantity(ui, f).on_hover_text("Druga količina: število, presledek in enota.").lost_focus() {
        // »450gr« postane »450 g«, brez spraševanja
        if let Some(right) = rules::normal_for(f.product, &f.quantity) {
            f.quantity = right;
        }
    }
    if s.current.as_ref().is_some_and(|c| c.template.quantity_by_hand()) {
        ui.add(egui::Label::new(theme::muted("Na tem dizajnu je okvir prazen: količino na nalepko vpišeš s pisalom.")).wrap());
    }
    if needs.group == Group::Spirits {
        theme::field_label(ui, "Alkohol");
        product_form::alcohol(ui, &mut s.cfg.fields);
    }
}

fn dates_and_lot(ui: &mut egui::Ui, s: &mut Session, needs: &Needs, new_lot: &mut Option<String>) {
    // najprej obvezni rok, nato neobvezni datum polnjenja
    if needs.date {
        let f = &mut s.cfg.fields;
        theme::field_label(ui, "Uporabno najmanj do");
        date_row(ui, &number_combo_ids("podatki"), &mut f.best_before);
        if needs.group == Group::Honey && ui.add(theme::button("31. 12. čez dve leti")).on_hover_text("Nastavi zadnji dan leta čez dve leti.").clicked() {
            f.best_before = Date { day: 31, month: 12, year: Date::today().year + 2 };
        }
    }

    theme::field_label(ui, if needs.group == Group::Pollen { "Datum pobiranja (ni obvezno)" } else { "Datum polnjenja (ni obvezno)" });
    batch_form::filling(ui, "podatki", &mut s.cfg);
    let year = Date::today().year;

    theme::field_label(ui, "Lot (številka serije)");
    batch_form::lot_field(ui, &mut s.cfg, &format!("npr. L/1/{year}"), new_lot).on_hover_text("Po lotu prepoznaš, iz katere serije je izdelek.");
    batch_form::lot_options(ui, &mut s.cfg);
}
