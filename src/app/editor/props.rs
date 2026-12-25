//! Plošča z lastnostmi izbranih plasti oziroma celega dizajna.
use super::add::{self, Preset};
use super::icons::{self, Icon};
use super::layers::{image_menu, replace_image, title_name};
use super::ops::{self, AlignTo, Axis, ColorRef, Edge, Param, SameSize};
use super::canvas::{PICKED, PICK_TARGET};
use super::{Editing, Tool};
use crate::app::session::Session;
use crate::app::start::shape_text;
use crate::app::theme;
use crate::barcode;
use crate::fonts;
use crate::model::{Fields, Group, HOME_COUNTRY};
use crate::output;
use crate::render::{text_fit, Geom, Rendered, DEFAULT_LINE_SPACING};
use crate::rules::{self, Level};
use crate::template::{convert, Align, Caps, Element, Fixed, Gradient, GradientKind, HoneyMode, Layer, Overprint, Place, RunDef, Shape, Stop, Style, Symbology, Template, TextEl, MAX_DATA_CHARS, MAX_GRADIENT_STOPS, MAX_STRETCH, MIN_STRETCH};
use crate::text;
use eframe::egui::{self, vec2, Color32, DragValue, Id, Response, RichText, Sense, Stroke, TextEdit};
use std::collections::HashMap;

/// Širina številskih in izbirnih polj.
const FIELD_W: f32 = 116.0;

/// Ključ, pod katerim gumb na plošči dizajna prosi za okno "Format nalepke".
const FORMAT_ASKED: &str = "format-nalepke-odpri";

/// Oblike v oknu "Format nalepke" s privzetimi merami.
const FORMATS: &[(&str, Shape)] = &[
    ("Okrogla", Shape::Round { diameter: 60.0, bleed: 3.0, inner_r: 0.0, open_deg: 0.0, low_r: 0.0 }),
    ("Pravokotna", Shape::Rect { width: 90.0, height: 55.0, corner_r: 3.0, bleed: 2.0 }),
    ("Ovalna", Shape::Ellipse { width: 80.0, height: 55.0, bleed: 2.0 }),
    ("Amfora", Shape::Amphora { width: 78.0, margin: 1.0 }),
];

/// Decimalna vejica, brez odvečnih ničel, največ `max` mest.
pub fn decimal(v: f64, max: usize) -> String {
    let s = format!("{v:.max$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    if s == "-0" { "0".into() } else { s.replace('.', ",") }
}

/// Opozorila dizajna: (besedilo, resno).
pub fn messages(t: &Template, fields: &Fields, r: &Rendered) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = r.problems.iter().map(|p| (p.clone(), true)).collect();
    out.extend(rules::check_label(t, fields, r).into_iter().map(|f| (f.text, f.level == Level::Block)));
    for w in &r.warnings {
        if w.scale < 0.999 {
            out.push((format!("»{}« je pomanjšano na {:.0} %, da ne gre čez omejitev.", w.text, w.scale * 100.0), false));
        }
    }
    out
}

/// Kaj se je med risanjem plošče spremenilo.
struct Change<'a> {
    rendered: &'a Rendered,
    /// (ključ polja za združevanje v zgodovini, opis)
    last: Option<(Option<u64>, &'static str)>,
    palette: Vec<String>,
    copy_style: bool,
    paste_style: bool,
    edit_nodes: Option<usize>,
}

impl<'a> Change<'a> {
    fn new(rendered: &'a Rendered, palette: Vec<String>) -> Self {
        Change { rendered, last: None, palette, copy_style: false, paste_style: false, edit_nodes: None }
    }
}

impl Change<'_> {
    /// Sprememba polja; zaporedne spremembe istega polja so en korak.
    fn field(&mut self, r: &Response, what: &'static str) {
        if r.changed() {
            self.last = Some((Some(r.id.value()), what));
        }
    }
    /// Samostojna sprememba (gumb, izbira).
    fn step(&mut self, what: &'static str) {
        self.last = Some((None, what));
    }
}

#[derive(Default)]
pub struct Props {
    /// imena pisav, narisana z lastno pisavo
    samples: HashMap<String, egui::TextureHandle>,
    /// ciljna oblika, dokler je odprto okno "Format nalepke"
    format: Option<Shape>,
}

impl Props {
    /// Vrne `true`, če se je spremenil seznam pisav.
    pub fn ui(&mut self, ui: &mut egui::Ui, s: &mut Session, ed: &mut Editing, r: &Rendered) -> bool {
        let Some(mut t) = ed.template(s) else { return false };
        let mut ch = Change::new(r, ops::used_colors(&t));
        let mut fonts_changed = false;
        egui::ScrollArea::vertical().auto_shrink([false, false]).drag_to_scroll(false).show(ui, |ui| {
            // prostor za drsnik
            ui.set_max_width(ui.available_width() - 10.0);
            match ed.selected.clone().as_slice() {
                [] => {
                    document(ui, s, ed, &mut t, r, &mut ch);
                    self.format_dialog(ui.ctx(), s, &mut t, &mut ch);
                }
                [idx] if *idx < t.elements.len() => {
                    self.format = None;
                    ui.push_id(("lastnosti", *idx), |ui| fonts_changed = self.layer(ui, s, ed, &mut t, *idx, &mut ch));
                }
                many => {
                    self.format = None;
                    several(ui, ed, &mut t, many, &mut ch);
                }
            }
            ui.add_space(12.0);
        });
        if let Some((key, what)) = ch.last {
            ed.commit(s, t, what, key);
        }
        if ch.copy_style {
            ed.copy_style(ui.ctx(), s);
        }
        if ch.paste_style {
            ed.paste_style(s);
        }
        if let Some(idx) = ch.edit_nodes {
            ed.tool = Tool::Nodes { idx, node: None };
        }
        if fonts_changed {
            self.samples.clear();
        }
        fonts_changed
    }

    /// Okno "Format nalepke": druga oblika ali velikost, plasti se preračunajo.
    fn format_dialog(&mut self, ctx: &egui::Context, s: &mut Session, t: &mut Template, ch: &mut Change) {
        let asked = ctx.data_mut(|d| d.remove_temp::<bool>(Id::new(FORMAT_ASKED))).unwrap_or(false);
        if asked {
            self.format = Some(t.shape.clone());
        }
        let Some(mut target) = self.format.clone() else { return };
        let (mut apply, mut cancel) = (false, false);
        cancel |= theme::modal(ctx, "format-nalepke", "Format nalepke", 460.0, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (name, shape) in FORMATS {
                    let same = std::mem::discriminant(&target) == std::mem::discriminant(shape);
                    if theme::chip(ui, same, *name).clicked() && !same {
                        target = if std::mem::discriminant(&t.shape) == std::mem::discriminant(shape) { t.shape.clone() } else { shape.clone() };
                    }
                }
            });
            // isto polje kot pri merah dizajna, spremembe veljajo šele ob potrditvi
            let mut unused = Change::new(ch.rendered, Vec::new());
            for p in ops::shape_params(&mut target) {
                number(ui, p, &mut unused, "Format nalepke");
            }
            let dropped = convert(t, &target).1;
            if !dropped.is_empty() {
                theme::notice(ui, theme::Tone::Warn, &format!("Te plasti bodo odstranjene: {}.", dropped.join(", ")));
            }
            ui.add(egui::Label::new(theme::muted("Plasti se premaknejo in povečajo sorazmerno. Spremembo lahko razveljaviš.")).wrap());
            theme::actions(ui, |ui| {
                apply = ui.add(theme::primary_button("Pretvori")).on_hover_text("Nalepko spremeni v izbrano obliko in velikost.").clicked();
                cancel = ui.add(theme::button("Prekliči")).clicked();
            });
        });
        if apply {
            let (new, dropped) = convert(t, &target);
            if !dropped.is_empty() {
                s.toast = Some(format!("Odstranjene plasti: {}.", dropped.join(", ")));
            }
            *t = new;
            ch.step("Format nalepke");
        }
        self.format = (!apply && !cancel).then_some(target);
    }

    fn layer(&mut self, ui: &mut egui::Ui, s: &mut Session, ed: &mut Editing, t: &mut Template, idx: usize, ch: &mut Change) -> bool {
        let geom = ch.rendered.items.get(idx).copied().flatten();
        let mut fonts_changed = false;
        ui.add(egui::Label::new(RichText::new(title_name(&t.elements[idx], &ed.fields(s).values())).font(theme::display(theme::BODY + 3.0))).truncate());
        layer_basics(ui, t, &[idx], ch);
        if t.elements[idx].locked {
            ui.label(theme::muted("Plast je zaklenjena, zato je ni mogoče premakniti na platnu."));
        }
        if geom.is_some_and(|g| g != Geom::Whole) {
            align_buttons(ui, t, &[idx], ch);
        }
        let shape = t.shape.clone();
        if matches!(t.elements[idx].el, Element::Text(_)) {
            fonts_changed = self.text(ui, s, ed, t, idx, ch);
        } else {
            other(ui, s, ed, t, idx, &shape, ch);
        }
        fonts_changed
    }

    fn text(&mut self, ui: &mut egui::Ui, s: &mut Session, ed: &mut Editing, t: &mut Template, idx: usize, ch: &mut Change) -> bool {
        let geom = ch.rendered.items.get(idx).copied().flatten();
        let shape = t.shape.clone();
        let mut fonts_changed = false;
        // ---- vsebina in slog ----
        let values = ed.fields(s).values_for(t);
        let condense = text_fit(t, idx, &values).map_or(1.0, |f| f.condense);
        let Element::Text(te) = &mut t.elements[idx].el else { return false };
        heading(ui, "Vsebina in slog");
        ui.horizontal(|ui| {
            if ui.button("Kopiraj slog").on_hover_text("Ctrl+Alt+C").clicked() {
                ch.copy_style = true;
            }
            if ui.add_enabled(ed.style.is_some(), egui::Button::new("Prilepi slog")).on_hover_text("Ctrl+Alt+V").clicked() {
                ch.paste_style = true;
            }
        });
        if te.runs.is_empty() {
            ui.label(theme::muted("Besedilo nima nobenega dela."));
        }
        let many = te.runs.len() > 1;
        let before = te.clone();
        let (mut remove, mut swap, mut copy_style) = (None, None, None);
        for i in 0..te.runs.len() {
            let last = i + 1 == te.runs.len();
            egui::Frame::new().fill(theme::PAGE_BG.get()).corner_radius(theme::RADIUS_SMALL + 2).inner_margin(10.0).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                if many {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{}. del", i + 1)).font(theme::bold(theme::HINT)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if icons::sized_button(ui, Icon::Close, "Odstrani ta del", true, 26.0, true).clicked() {
                                remove = Some(i);
                            }
                            if icons::sized_button(ui, Icon::Down, "Premakni za naslednjega", !last, 26.0, true).clicked() {
                                swap = Some((i, i + 1));
                            }
                            if icons::sized_button(ui, Icon::Up, "Premakni pred prejšnjega", i > 0, 26.0, true).clicked() {
                                swap = Some((i - 1, i));
                            }
                        });
                    });
                }
                let focus = i == 0 && std::mem::take(&mut ed.focus_text);
                ui.push_id(("del", i), |ui| {
                    fonts_changed |= self.run(ui, s, &mut te.runs[i], (idx, i), focus, ch);
                    caps_row(ui, te, i, ch);
                });
                if many && ui.button("Uporabi slog za vse dele").on_hover_text("Isti slog za celotno besedilo.").clicked() {
                    copy_style = Some(i);
                }
            });
        }
        let resized = te.runs.iter().zip(&before.runs).any(|(a, b)| a.size != b.size);
        let (width, height) = stretch_rows(ui, te, condense, ch);
        if resized || width || height {
            ops::typed_text_size(t, idx, &before, width, &values);
        }
        let Element::Text(te) = &mut t.elements[idx].el else { return fonts_changed };
        if let Some((a, b)) = swap {
            te.caps.resize(te.runs.len(), Caps::Normal);
            te.caps.swap(a, b);
            te.runs.swap(a, b);
            ch.step("Vrstni red delov");
        }
        if let Some(i) = copy_style {
            let caps = te.caps_of(i);
            te.caps = if caps == Caps::Normal { Vec::new() } else { vec![caps; te.runs.len()] };
            let from = te.runs[i].clone();
            for r in &mut te.runs {
                *r = RunDef { text: std::mem::take(&mut r.text), ..from.clone() };
            }
            ch.step("Slog besedila");
        }
        if let Some(i) = remove {
            if i < te.caps.len() {
                te.caps.remove(i);
            }
            te.runs.remove(i);
            ch.step("Odstranjen del besedila");
        }
        if ui.button("+ Dodaj del besedila").on_hover_text("Del z drugačno pisavo, velikostjo ali barvo v isti vrstici").clicked() {
            let mut new = te.runs.last().cloned().unwrap_or(RunDef {
                text: String::new(),
                font: "barlow".into(),
                weight: 700,
                italic: false,
                size: 3.0,
                tracking: 0.0,
                color: "#1A1A1A".into(),
            });
            new.text = " novo".into();
            te.runs.push(new);
            ch.step("Dodan del besedila");
        }

        // ---- lega ----
        heading(ui, "Lega");
        {
            let now = if ops::is_line(te) { Place::Line } else { te.place };
            let mut chosen = now;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let straight = if shape.is_centred() { "Ravno" } else { "Ob robu" };
                for (place, name) in [(Place::Line, straight), (Place::ArcTop, "Krog zgoraj"), (Place::ArcBottom, "Krog spodaj")] {
                    theme::choice(ui, &mut chosen, place, name);
                }
            });
            if chosen != now {
                ops::set_place(t, idx, chosen);
                ch.step("Lega besedila");
            }
        }
        let Element::Text(te) = &mut t.elements[idx].el else { return fonts_changed };
        if !shape.is_centred() && ops::is_line(te) {
            let mut below = te.from_bottom;
            if ui.checkbox(&mut below, "Meri od spodnjega roba").changed() {
                if let ops::Frame::Amphora(g) = ops::Frame::new(&shape) {
                    te.d = g.depth() - te.d;
                }
                te.from_bottom = below;
                ch.step("Lega besedila");
            }
        }
        for p in ops::text_params(te, &shape) {
            number(ui, p, ch, "Lega besedila");
        }
        let paragraph = te.wrap_width > 0.0 || te.runs.iter().any(|r| r.text.contains('\n'));
        if paragraph || (shape.is_centred() && ops::is_line(te)) {
            let mut align = te.align;
            let label = if paragraph { "Poravnava vrstic" } else { "Poravnava v vrstici" };
            row(ui, label, |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (a, icon, hint) in [
                    (Align::Right, Icon::AlignRight, "Besedilo se konča v tej točki"),
                    (Align::Center, Icon::AlignCenter, "Točka je sredina besedila"),
                    (Align::Left, Icon::AlignLeft, "Besedilo se začne v tej točki"),
                ] {
                    let resp = icons::button(ui, icon, hint, true);
                    if te.align == a {
                        ui.painter().rect_stroke(resp.rect, f32::from(theme::RADIUS_SMALL), Stroke::new(2.0_f32, theme::ACCENT), egui::StrokeKind::Inside);
                    }
                    if resp.clicked() {
                        align = a;
                    }
                }
            });
            if align != te.align {
                match &geom {
                    Some(g) => ops::set_align(te, g, align),
                    None => te.align = align,
                }
                ch.step("Poravnava besedila");
            }
        }

        // ---- odstavek ----
        heading(ui, "Odstavek");
        ui.add(egui::Label::new(theme::muted("Enter v besedilu začne novo vrstico.")).wrap());
        number(ui, Param { label: "Prelom pri širini (0 = brez)", unit: " mm", lo: 0.0, hi: 500.0, step: 0.5, value: ops::Value::Float(&mut te.wrap_width) }, ch, "Prelom besedila");
        let mut spacing = if te.line_spacing > 0.0 { te.line_spacing } else { DEFAULT_LINE_SPACING };
        let before = spacing;
        number(ui, Param { label: "Razmik med vrsticami", unit: " x", lo: 0.5, hi: 3.0, step: 0.01, value: ops::Value::Float(&mut spacing) }, ch, "Razmik med vrsticami");
        if spacing != before {
            te.line_spacing = spacing;
        }

        // ---- omejitev ----
        heading(ui, "Prostor za besedilo");
        // pri več vrsticah ali velikih črkah okvira ni mogoče primerjati z eno vrstico
        let shown = !paragraph && te.caps.is_empty() && te.runs.iter().any(|r| !r.text.is_empty());
        let scale = geom.filter(|_| shown).map_or(1.0, |g| ops::shown_scale(te, &g, &ed.fields(s).values()));
        ui.add(egui::Label::new(theme::muted(if shape.is_centred() {
            "Daljše besedilo se samo pomanjša, da ostane v tem prostoru. 0 = brez omejitve."
        } else {
            "Daljše besedilo se samo pomanjša, da ostane med stranicama nalepke. 0 = običajni odmik."
        })).wrap());
        if scale < 0.999 {
            let text = format!("Zdaj je pomanjšano na {:.0} %.", scale * 100.0);
            ui.label(RichText::new(text).color(theme::ORANGE));
        }
        if te.fit_width > 0.0 && !te.no_fit {
            ui.add(egui::Label::new(theme::muted(format!("Ročno nastavljena širina: {} mm. Daljše besedilo se prilagodi tej širini.", decimal(te.fit_width, 1)))).wrap());
        }
        let room = |te: &TextEl| (te.max_width, te.fit_r, te.fit_y, te.margin, te.max_deg);
        let old_room = room(te);
        let mut limits = ops::limit_params(te, &shape);
        let extra = limits.split_off(1);
        for p in limits {
            number(ui, p, ch, "Prostor za besedilo");
        }
        if !extra.is_empty() {
            egui::CollapsingHeader::new("Prilagajanje krogu").id_salt("omejitev-krog").show(ui, |ui| {
                ui.add(egui::Label::new(theme::muted("Vrstica ne gre čez krog s tem polmerom (na dani višini od središča).")).wrap());
                for p in extra {
                    number(ui, p, ch, "Prostor za besedilo");
                }
            });
        }
        if room(te) != old_room {
            // vpisan prostor spet velja, tudi če je ožji od ročno nastavljene širine
            te.fit_width = 0.0;
        }
        let mut fits = !te.no_fit;
        let c = ui
            .checkbox(&mut fits, "Samodejno prilagodi dolgemu besedilu")
            .on_hover_text("Daljše ime medu se samo prilagodi prostoru. Brez kljukice je besedilo vedno natisnjeno v nastavljeni velikosti, tudi če gre čez rob.");
        te.no_fit = !fits;
        ch.field(&c, "Samodejno prilagajanje");
        let mut keep = !te.no_condense;
        let c = ui
            .add_enabled(fits, egui::Checkbox::new(&mut keep, "Daljše besedilo zoži, višina ostane"))
            .on_hover_text("Ko besedilo ne gre v prostor, se črke najprej zožijo. Pisava se pomanjša šele, ko to ni dovolj.");
        te.no_condense = !keep;
        ch.field(&c, "Zoženje besedila");

        // ---- obroba ----
        heading(ui, "Obroba črk");
        let mut stroke = te.stroke.clone();
        if optional_color(ui, "Barva obrobe", &mut stroke, "#FFFFFF", ch) {
            if stroke.is_some() && te.stroke_width <= 0.0 {
                te.stroke_width = 0.3;
            }
            te.stroke = stroke;
        }
        if te.stroke.is_some() {
            number(ui, Param { label: "Debelina obrobe", unit: " mm", lo: 0.0, hi: 10.0, step: 0.02, value: ops::Value::Float(&mut te.stroke_width) }, ch, "Obroba črk");
        }
        fonts_changed
    }

    /// En del besedila: vsebina, pisava, velikost, razmik in barva.
    fn run(&mut self, ui: &mut egui::Ui, s: &mut Session, run: &mut RunDef, at: (usize, usize), focus: bool, ch: &mut Change) -> bool {
        let mut fonts_changed = false;
        let id = Id::new(("besedilo-dela", at));
        let field = ui.add(TextEdit::multiline(&mut run.text).id(id).desired_rows(1).desired_width(f32::INFINITY).margin(vec2(6.0, 5.0)));
        ch.field(&field, "Besedilo");
        if focus {
            field.request_focus();
        }
        // koda v oklepajih sama ne pove, kaj se natisne
        if let Some((name, _)) = add::FIELDS.iter().find(|(_, code)| *code == run.text) {
            ui.label(theme::muted(format!("Podatek: {name}")));
        }
        ui.menu_button("Vstavi podatek", |ui| {
            ui.set_min_width(240.0);
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                for (key, name) in ops::BINDINGS {
                    if ui.button(*name).on_hover_text(format!("{{{key}}}")).clicked() {
                        let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id);
                        let cursor = state.as_ref().and_then(|s| s.cursor.char_range()).map(|r| r.primary.index);
                        let end = ops::insert_binding(&mut run.text, key, cursor);
                        if let Some(state) = &mut state {
                            state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(end))));
                            state.clone().store(ui.ctx(), id);
                        }
                        ch.step("Vstavljen podatek");
                        ui.close_menu();
                    }
                }
            });
        });

        let families = fonts::families();
        let faces = families.iter().find(|f| f.name == run.font).map(|f| f.faces.clone()).unwrap_or_default();
        row(ui, "Pisava", |ui| {
            theme::combo("pisava").width(ui.available_width().min(170.0)).selected_text(ops::family_label(&run.font)).show_ui(ui, |ui| {
                for f in &families {
                    if self.font_row(ui, &f.name, f.name == run.font).clicked() && f.name != run.font {
                        run.font = f.name.clone();
                        if let Some((w, i)) = ops::nearest_face(&f.faces, run.weight, run.italic) {
                            (run.weight, run.italic) = (w, i);
                        }
                        ch.step("Pisava");
                        ui.close_menu();
                    }
                }
                ui.separator();
                if ui.button("Uvozi pisavo...").on_hover_text("Doda pisavo iz datoteke.").clicked() {
                    let dialog = rfd::FileDialog::new().set_title("Izberi pisavo").add_filter("Pisave", &["ttf", "otf"]);
                    if let Some(path) = dialog.pick_file() {
                        match s.store.import_font(&path) {
                            Ok(info) => {
                                s.toast = Some(format!("Pisava »{}« je uvožena.", info.family));
                                (run.font, run.weight, run.italic) = (info.family, info.weight, info.italic);
                                ch.step("Pisava");
                                fonts_changed = true;
                            }
                            Err(e) => s.error = Some(e),
                        }
                    }
                }
            });
        });
        if faces.is_empty() {
            ui.label(RichText::new("Te pisave ni na računalniku, zato je uporabljena Barlow.").color(theme::ORANGE).size(14.0));
        } else {
            row(ui, "Debelina", |ui| {
                // prikazan je rez, ki se dejansko nariše
                let now = ops::nearest_face(&faces, run.weight, run.italic).unwrap_or((run.weight, run.italic));
                theme::combo("debelina").width(ui.available_width().min(170.0)).selected_text(ops::face_name(now.0, now.1)).show_ui(ui, |ui| {
                    for &(w, i) in &faces {
                        if ui.selectable_label(now == (w, i), ops::face_name(w, i)).clicked() && (run.weight, run.italic) != (w, i) {
                            (run.weight, run.italic) = (w, i);
                            ch.step("Debelina pisave");
                        }
                    }
                });
            });
        }
        let pt = run.size * 72.0 / 25.4;
        for (i, p) in ops::run_params(run).into_iter().enumerate() {
            if i == 0 {
                number_with(ui, p, ch, "Velikost besedila", Some(format!("{} pt", decimal(pt, 1))));
            } else {
                number(ui, p, ch, "Razmik med črkami");
            }
        }
        color(ui, "Barva", &mut run.color, ch);
        fonts_changed
    }

    /// Vrstica v seznamu pisav: ime, narisano s to pisavo.
    fn font_row(&mut self, ui: &mut egui::Ui, family: &str, selected: bool) -> Response {
        const H: f32 = 28.0;
        const MAX_W: f32 = 300.0;
        let ctx = ui.ctx().clone();
        let tex = self.samples.entry(family.to_string()).or_insert_with(|| {
            let (w, i) = fonts::families().iter().find(|f| f.name == family).and_then(|f| ops::nearest_face(&f.faces, 600, false)).unwrap_or((600, false));
            let run = text::Run { text: ops::family_label(family), family: family.into(), weight: w, italic: i, size: 18.0, tracking: 0.0, color: "#FFFFFF".into(), xscale: 1.0 };
            let total = text::width(std::slice::from_ref(&run));
            let width = (total + 4.0).clamp(1.0, MAX_W as f64);
            let body = text::place(&[run], total, |d| (total / 2.0 + 2.0 + d, 20.0, 0.0), None);
            let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width:.1}mm" height="{H}mm" viewBox="0 0 {width:.1} {H}">{body}</svg>"#);
            let image = match output::rasterize(&svg, ctx.pixels_per_point() as f64, false) {
                Ok(pm) => egui::ColorImage::from_rgba_premultiplied([pm.width() as usize, pm.height() as usize], pm.data()),
                Err(_) => egui::ColorImage::new([1, 1], Color32::TRANSPARENT),
            };
            ctx.load_texture(format!("pisava-{family}"), image, egui::TextureOptions::LINEAR)
        });
        let size = tex.size_vec2() / ctx.pixels_per_point();
        let (rect, resp) = ui.allocate_exact_size(vec2(size.x.max(ui.available_width()), H), Sense::click());
        if selected || resp.hovered() {
            ui.painter().rect_filled(rect, 4.0, if selected { theme::ACCENT_SOFT } else { theme::PAGE_BG });
        }
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        // vzorec je bel in dobi barvo besedila, zato se vidi v svetlem in temnem videzu
        ui.painter().image(tex.id(), egui::Rect::from_min_size(rect.min, size), uv, theme::TEXT.get());
        resp.on_hover_text(ops::family_label(family))
    }
}

/// Velike črke enega dela besedila.
fn caps_row(ui: &mut egui::Ui, te: &mut TextEl, i: usize, ch: &mut Change) {
    let names = [(Caps::Normal, "Kot je vpisano"), (Caps::Upper, "Same velike"), (Caps::Small, "Pomanjšane velike")];
    let now = te.caps_of(i);
    let mut chosen = now;
    row(ui, "Velike črke", |ui| {
        let shown = names.iter().find(|n| n.0 == now).map_or("", |n| n.1);
        theme::combo("velike").width(ui.available_width().min(170.0)).selected_text(shown).show_ui(ui, |ui| {
            for (c, name) in names {
                ui.selectable_value(&mut chosen, c, name);
            }
        });
    });
    if chosen != now {
        te.caps.resize(te.runs.len(), Caps::Normal);
        te.caps[i] = chosen;
        while te.caps.last() == Some(&Caps::Normal) {
            te.caps.pop();
        }
        ch.step("Velike črke");
    }
}

// ---------- gradniki ----------

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(10.0);
    let line = ui.available_rect_before_wrap();
    ui.painter().hline(line.x_range(), line.top(), Stroke::new(1.0_f32, theme::BORDER));
    ui.add_space(6.0);
    ui.label(RichText::new(text).font(theme::bold(theme::BODY)));
}

/// Opis levo, polje desno.
fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            add(ui);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(label).truncate());
            });
        });
    });
}

fn number(ui: &mut egui::Ui, p: Param, ch: &mut Change, what: &'static str) {
    number_with(ui, p, ch, what, None);
}

fn number_with(ui: &mut egui::Ui, mut p: Param, ch: &mut Change, what: &'static str, note: Option<String>) {
    let label = p.label;
    row(ui, label, |ui| {
        // delež 0 ... 1 je prikazan v odstotkih
        let share = p.unit.is_empty() && p.hi == 1.0;
        let k = if share { 100.0 } else { 1.0 };
        let mut v = p.get() * k;
        let count = matches!(p.value, ops::Value::Count(_));
        let decimals = if count || share { 0 } else { 2 };
        let field = DragValue::new(&mut v)
            .range(p.lo * k..=p.hi * k)
            .clamp_existing_to_range(false)
            .speed(p.step * k)
            .custom_formatter(move |v, _| decimal(v, decimals))
            .custom_parser(|s| s.trim().replace(',', ".").parse().ok())
            .suffix(if share { " %" } else { p.unit });
        let r = ui.add_sized([FIELD_W, 28.0], field).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        if r.changed() {
            p.set(v / k);
            ch.field(&r, what);
        }
        if let Some(n) = note {
            ui.label(theme::muted(n));
        }
    });
}

/// Barva: vzorec, ki odpre izbirnik, in polje #RRGGBB. Vrne `true` ob spremembi.
fn color_widget(ui: &mut egui::Ui, value: &mut String, ch: &mut Change) -> bool {
    let id = ui.next_auto_id().with("barva");
    let rgb = ops::parse_hex(value).unwrap_or([0, 0, 0]);
    let mut changed = false;

    // polje: med pisanjem svoja kopija, da nedokončan zapis ne spremeni dizajna
    let text_id = id.with("zapis");
    let mut typed = ui.data(|d| d.get_temp::<String>(text_id)).unwrap_or_else(|| value.clone());
    let field = ui.add(TextEdit::singleline(&mut typed).id(id.with("polje")).desired_width(74.0).margin(vec2(5.0, 5.0)).char_limit(40));
    if field.changed() {
        if let Some(c) = ops::parse_hex(&typed).filter(|_| typed.trim().trim_start_matches('#').len() == 6) {
            *value = ops::hex(c);
            remember_color(ui.ctx(), value);
            ch.field(&field, "Barva");
            changed = true;
        }
    }
    if field.has_focus() {
        let bad = ops::parse_hex(&typed).is_none();
        if bad {
            ui.painter().rect_stroke(field.rect, 4.0, Stroke::new(1.5_f32, theme::RED), egui::StrokeKind::Outside);
        }
        ui.data_mut(|d| d.insert_temp(text_id, typed));
    } else {
        if field.lost_focus() {
            // kratek zapis #RGB se uveljavi ob izhodu
            if let Some(c) = ops::parse_hex(&typed).map(ops::hex).filter(|c| c != value) {
                *value = c;
                ch.step("Barva");
                changed = true;
            }
        }
        ui.data_mut(|d| d.remove::<String>(text_id));
    }

    let (rect, swatch) = ui.allocate_exact_size(vec2(34.0, 26.0), Sense::click());
    ui.painter().rect(rect, 4.0, Color32::from_rgb(rgb[0], rgb[1], rgb[2]), Stroke::new(1.0_f32, Color32::from_gray(110)), egui::StrokeKind::Inside);
    let popup = id.with("izbirnik");
    let swatch = swatch.on_hover_text("Izberi barvo").on_hover_cursor(egui::CursorIcon::PointingHand);
    // barva, ki jo je s platna prebrala pipeta za to polje
    let picked = ui.data(|d| d.get_temp::<(Id, String)>(Id::new(PICKED))).filter(|p| p.0 == id);
    if let Some((_, c)) = picked {
        ui.data_mut(|d| d.remove::<(Id, String)>(Id::new(PICKED)));
        remember_color(ui.ctx(), &c);
        *value = c;
        ch.step("Barva");
        changed = true;
    }
    if swatch.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup));
    }
    egui::popup::popup_below_widget(ui, popup, &swatch, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
        ui.set_min_width(240.0);
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        let recent = ui.data(|d| d.get_temp::<Vec<String>>(Id::new(RECENT))).unwrap_or_default();
        for (title, list) in [("Barve v tem dizajnu", ch.palette.clone()), ("Nedavne", recent)] {
            if list.is_empty() {
                continue;
            }
            ui.label(theme::muted(title));
            for line in list.chunks(8) {
                ui.horizontal(|ui| {
                    for c in line {
                        let [r, g, b] = ops::parse_hex(c).unwrap_or_default();
                        let (q, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
                        let edge = if resp.hovered() { Stroke::new(2.0_f32, theme::ACCENT) } else { Stroke::new(1.0_f32, Color32::from_gray(150)) };
                        ui.painter().rect(q, 4.0, Color32::from_rgb(r, g, b), edge, egui::StrokeKind::Inside);
                        if resp.on_hover_text(c).clicked() {
                            value.clone_from(c);
                            remember_color(ui.ctx(), c);
                            ch.step("Barva");
                            changed = true;
                        }
                    }
                });
            }
        }
        if ui.button("Pipeta").on_hover_text("Klikni na nalepko, da prevzameš barvo").clicked() {
            ui.data_mut(|d| d.insert_temp(Id::new(PICK_TARGET), id));
            ui.memory_mut(|m| m.close_popup());
        }
        ui.add_space(4.0);
        let mut picked = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        ui.spacing_mut().slider_width = 200.0;
        if egui::color_picker::color_picker_color32(ui, &mut picked, egui::color_picker::Alpha::Opaque) {
            let new = ops::hex([picked.r(), picked.g(), picked.b()]);
            if new != *value {
                ui.data_mut(|d| d.insert_temp(popup.with("izbrana"), new.clone()));
                *value = new;
                ch.last = Some((Some(popup.value()), "Barva"));
                changed = true;
            }
        }
    });
    // barva iz drsnikov se zapomni, ko se vlečenje konča
    if !ui.input(|i| i.pointer.any_down()) {
        if let Some(c) = ui.data(|d| d.get_temp::<String>(popup.with("izbrana"))) {
            ui.data_mut(|d| d.remove::<String>(popup.with("izbrana")));
            remember_color(ui.ctx(), &c);
        }
    }
    changed
}

/// Nedavno uporabljene barve v pomnilniku okna.
const RECENT: &str = "nedavne-barve";

fn remember_color(ctx: &egui::Context, color: &str) {
    ctx.data_mut(|d| ops::push_recent(d.get_temp_mut_or_default::<Vec<String>>(Id::new(RECENT)), color));
}

fn color(ui: &mut egui::Ui, label: &str, value: &mut String, ch: &mut Change) -> bool {
    let mut changed = false;
    row(ui, label, |ui| changed = color_widget(ui, value, ch));
    changed
}

/// Barva, ki je lahko tudi izklopljena. `start` = barva ob vklopu.
fn optional_color(ui: &mut egui::Ui, label: &str, value: &mut Option<String>, start: &str, ch: &mut Change) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(c) = value {
                changed |= color_widget(ui, c, ch);
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let mut on = value.is_some();
                if ui.checkbox(&mut on, label).changed() {
                    *value = on.then(|| start.to_string());
                    ch.step("Barva");
                    changed = true;
                }
            });
        });
    });
    changed
}

/// Raztezanje črk v odstotkih; pri širini je všteto tudi samodejno zoženje, torej kar je narisano.
/// Vrne, ali sta se spremenili širina in višina.
fn stretch_rows(ui: &mut egui::Ui, te: &mut TextEl, condense: f64, ch: &mut Change) -> (bool, bool) {
    let percent = |v: f64| (v * 1000.0).round() / 10.0;
    let shown = (percent(te.stretch_x.0 * condense), percent(te.stretch_y.0));
    let (mut w, mut h) = shown;
    for (label, v) in [("Širina črk", &mut w), ("Višina črk", &mut h)] {
        number(ui, Param { label, unit: " %", lo: MIN_STRETCH * 100.0, hi: MAX_STRETCH * 100.0, step: 0.5, value: ops::Value::Float(v) }, ch, "Raztezanje besedila");
    }
    let natural = (100.0, 100.0);
    if ui.add_enabled(shown != natural, egui::Button::new("Črke na 100 %")).on_hover_text("Naravna oblika pisave, brez raztezanja.").clicked() {
        (w, h) = natural;
        ch.step("Raztezanje besedila");
    }
    if w != shown.0 {
        te.stretch_x.0 = w / 100.0;
    }
    if h != shown.1 {
        te.stretch_y.0 = h / 100.0;
    }
    (w != shown.0, h != shown.1)
}

/// Preliv: barve od sredine navzven.
fn stops_editor(ui: &mut egui::Ui, stops: &mut Vec<Stop>, (min, max): (usize, usize), ch: &mut Change) {
    let mut remove = None;
    let n = stops.len();
    for (i, stop) in stops.iter_mut().enumerate() {
        ui.push_id(("preliv", i), |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icons::sized_button(ui, Icon::Close, "Odstrani barvo", n > min, 26.0, true).clicked() {
                        remove = Some(i);
                    }
                    color_widget(ui, &mut stop.color, ch);
                    let mut v = stop.offset * 100.0;
                    let field = DragValue::new(&mut v)
                        .range(0.0..=100.0)
                        .clamp_existing_to_range(false)
                        .speed(0.5)
                        .custom_formatter(|v, _| decimal(v, 0))
                        .suffix(" %");
                    let r = ui.add_sized([64.0, 28.0], field).on_hover_text("0 % = sredina, 100 % = rob");
                    if r.changed() {
                        stop.offset = v / 100.0;
                        ch.field(&r, "Preliv");
                    }
                });
            });
        });
    }
    if let Some(i) = remove {
        stops.remove(i);
        ch.step("Preliv");
    }
    if n < max && ui.button("+ Dodaj barvo preliva").on_hover_text("Še ena barva v prelivu.").clicked() {
        let last = stops.last().map_or("#FFC83A".to_string(), |s| s.color.clone());
        stops.push(Stop { offset: 1.0, color: last });
        ch.step("Preliv");
    }
}

/// Vidnost, zaklep in prekrivnost ene ali več plasti.
fn layer_basics(ui: &mut egui::Ui, t: &mut Template, idxs: &[usize], ch: &mut Change) {
    let all = |t: &Template, f: fn(&Layer) -> bool| idxs.iter().all(|&i| f(&t.elements[i]));
    ui.horizontal(|ui| {
        let mut visible = all(t, |l| l.visible);
        if ui.checkbox(&mut visible, "Vidna").changed() {
            idxs.iter().for_each(|&i| t.elements[i].visible = visible);
            ch.step("Vidnost plasti");
        }
        let mut locked = all(t, |l| l.locked);
        if ui.checkbox(&mut locked, "Zaklenjena").changed() {
            idxs.iter().for_each(|&i| t.elements[i].locked = locked);
            ch.step("Zaklep plasti");
        }
    });
    let mut opacity = idxs.first().map_or(1.0, |&i| t.elements[i].opacity);
    let before = opacity;
    number(ui, Param { label: "Prekrivnost", unit: "", lo: 0.0, hi: 1.0, step: 0.01, value: ops::Value::Float(&mut opacity) }, ch, "Prekrivnost");
    if opacity != before {
        idxs.iter().for_each(|&i| t.elements[i].opacity = opacity);
    }
}

fn align_buttons(ui: &mut egui::Ui, t: &mut Template, idxs: &[usize], ch: &mut Change) {
    // besedilo v krogu se poravna samo s sredino
    let boxes = idxs.iter().any(|&i| matches!(ch.rendered.items.get(i), Some(Some(Geom::Box { .. }))));
    let centred = t.shape.is_centred();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (edge, icon, hint) in [
            (Edge::Left, Icon::AlignLeft, "Na levi varni rob"),
            (Edge::Center, Icon::AlignCenter, "Na sredino (levo - desno)"),
            (Edge::Right, Icon::AlignRight, "Na desni varni rob"),
            (Edge::Top, Icon::AlignTop, "Na zgornji varni rob"),
            (Edge::Middle, Icon::AlignMiddle, "Na sredino (gor - dol)"),
            (Edge::Bottom, Icon::AlignBottom, "Na spodnji varni rob"),
        ] {
            let works = boxes || edge == Edge::Center || (edge == Edge::Middle && centred);
            if icons::button(ui, icon, hint, works).clicked() {
                let to = ops::label_rect(&t.shape, ops::SAFE_MM);
                for &i in idxs {
                    if let (Some(Some(g)), false) = (ch.rendered.items.get(i), t.elements[i].locked) {
                        ops::align_layer(t, i, g, to, edge);
                    }
                }
                ch.step("Poravnava");
            }
        }
    });
}

// ---------- več plasti ----------

fn several(ui: &mut egui::Ui, ed: &mut Editing, t: &mut Template, idxs: &[usize], ch: &mut Change) {
    let idxs = ops::clean_selection(idxs, t.elements.len());
    ui.label(RichText::new(format!("Izbranih plasti: {}", idxs.len())).font(theme::display(theme::BODY + 3.0)));
    layer_basics(ui, t, &idxs, ch);
    let units = ops::units(t, &idxs).len();
    let grouped = idxs.iter().any(|&i| t.elements[i].group != 0);
    ui.horizontal(|ui| {
        if ui.add_enabled(units > 1, egui::Button::new("Združi")).on_hover_text("Ctrl+G").clicked() && ops::group(t, &idxs) {
            ch.step("Skupina");
        }
        if ui.add_enabled(grouped, egui::Button::new("Razveži")).on_hover_text("Ctrl+Shift+G").clicked() && ops::ungroup(t, &idxs) {
            ch.step("Razveza skupine");
        }
    });

    heading(ui, "Poravnava");
    ui.horizontal_wrapped(|ui| {
        theme::choice(ui, &mut ed.align_to, AlignTo::Selection, "Med izbranimi");
        theme::choice(ui, &mut ed.align_to, AlignTo::Label, "Na nalepko");
    });
    // ena sama enota se nima česa poravnati med sabo
    let to = if units > 1 { ed.align_to } else { AlignTo::Label };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (edge, icon, hint) in EDGE_BUTTONS {
            if icons::button(ui, icon, hint, true).clicked() {
                ops::align_set(t, &ch.rendered.items, &idxs, edge, to);
                ch.step("Poravnava");
            }
        }
    });
    heading(ui, "Enaki razmiki");
    ui.horizontal(|ui| {
        for (name, axis) in [("Vodoravno", Axis::Horizontal), ("Navpično", Axis::Vertical)] {
            if ui.add_enabled(units > 2, egui::Button::new(name)).on_disabled_hover_text("Izberi vsaj tri plasti").clicked() {
                ops::distribute(t, &ch.rendered.items, &idxs, axis);
                ch.step("Razporeditev");
            }
        }
    });
    heading(ui, "Enaka velikost");
    ui.horizontal(|ui| {
        for (name, what) in [("Širina", SameSize::Width), ("Višina", SameSize::Height), ("Oboje", SameSize::Both)] {
            if ui.button(name).on_hover_text("Liki, slike in kode dobijo mero največjega").clicked() {
                ops::same_size(t, &idxs, what);
                ch.step("Enaka velikost");
            }
        }
    });
    ui.add_space(6.0);
    ui.add(egui::Label::new(theme::muted("Ročaji na platnu povečajo in zasukajo vse izbrane hkrati.")).wrap());
}

const EDGE_BUTTONS: [(Edge, Icon, &str); 6] = [
    (Edge::Left, Icon::AlignLeft, "Po levem robu"),
    (Edge::Center, Icon::AlignCenter, "Po sredini (levo - desno)"),
    (Edge::Right, Icon::AlignRight, "Po desnem robu"),
    (Edge::Top, Icon::AlignTop, "Po zgornjem robu"),
    (Edge::Middle, Icon::AlignMiddle, "Po sredini (gor - dol)"),
    (Edge::Bottom, Icon::AlignBottom, "Po spodnjem robu"),
];

// ---------- slike, liki in okrasi ----------

fn other(ui: &mut egui::Ui, s: &mut Session, ed: &mut Editing, t: &mut Template, idx: usize, shape: &Shape, ch: &mut Change) {
    if !ops::supported(&t.elements[idx].el, shape) {
        ui.label(RichText::new("Te plasti ta oblika nalepke ne nariše.").color(theme::ORANGE));
    }
    // besedila, ob katera se postavijo čebelice in znak
    let texts: Vec<(usize, String, String)> = t
        .elements
        .iter()
        .enumerate()
        .filter_map(|(i, l)| match &l.el {
            Element::Text(te) => Some((i, te.id.clone(), l.display_name())),
            _ => None,
        })
        .collect();
    let mut anchor_to = None;
    let Layer { el, style, .. } = &mut t.elements[idx];
    match el {
        Element::Image { file, .. } => {
            let name = file.clone();
            ui.add(egui::Label::new(theme::muted(format!("Datoteka: {name}"))).truncate()).on_hover_text(&name);
            let mut new = None;
            ui.menu_button("Zamenjaj sliko", |ui| new = image_menu(ui, s));
            image_editor(ui, style, ch);
            if let Some(new) = new {
                replace_image(s, el, new);
                ch.step("Zamenjana slika");
            }
        }
        Element::Background { color, stops } => {
            let mut gradient = !stops.is_empty();
            if ui.checkbox(&mut gradient, "Preliv barv od sredine navzven").changed() {
                if gradient {
                    *stops = vec![Stop { offset: 0.0, color: "#FFFFFF".into() }, Stop { offset: 1.0, color: color.clone() }];
                } else {
                    *color = stops.last().map_or(color.clone(), |s| s.color.clone());
                    stops.clear();
                }
                ch.step("Ozadje");
            }
            if !stops.is_empty() {
                stops_editor(ui, stops, (1, 64), ch);
            }
            gradient_editor(ui, style, color, ch);
        }
        Element::RectShape { fill, .. } | Element::EllipseShape { fill, .. } => {
            gradient_editor(ui, style, fill.as_deref().unwrap_or("#F2B233"), ch);
            dash_editor(ui, style, ch);
        }
        Element::Path { fill, closed, points, w, h, .. } => {
            if ui.button("Uredi točke").on_hover_text("Premikanje, dodajanje in brisanje točk na platnu").clicked() {
                ch.edit_nodes = Some(idx);
            }
            let c = ui.checkbox(closed, "Sklenjen lik");
            ch.field(&c, "Lik");
            preset_menu(ui, points, w, h, ch);
            gradient_editor(ui, style, fill.as_deref().unwrap_or("#F2B233"), ch);
            dash_editor(ui, style, ch);
        }
        Element::Barcode { symbology, data, hide_digits, .. } => {
            let values = ed.fields(s).values();
            barcode_editor(ui, symbology, data, hide_digits, &values, ch);
        }
        Element::Field { stops, .. } => {
            heading(ui, "Barve od sredine navzven");
            stops_editor(ui, stops, (1, 64), ch);
        }
        Element::Honeycomb { mode, clip, fill, .. } if !shape.is_centred() => {
            let names = [(HoneyMode::Clusters, "Dve gruči"), (HoneyMode::Sides, "Ob straneh"), (HoneyMode::Warm, "Povsod, nekaj celic z medom")];
            let now = names.iter().find(|n| n.0 == *mode).unwrap_or(&names[0]).1;
            row(ui, "Vzorec", |ui| {
                theme::combo("satovje").width(170.0).selected_text(now).show_ui(ui, |ui| {
                    for (m, name) in names {
                        if ui.selectable_label(*mode == m, name).clicked() && *mode != m {
                            *mode = m;
                            if m == HoneyMode::Warm && fill.is_none() {
                                *fill = Some("#F2B233".into());
                            }
                            ch.step("Vzorec satovja");
                        }
                    }
                });
            });
            let mut inner = clip.is_some();
            if ui.checkbox(&mut inner, "Samo znotraj odmikov od roba").changed() {
                *clip = inner.then_some([7.9, 7.6, 5.2]);
                ch.step("Satovje");
            }
        }
        Element::Bees { anchor, trail, .. } => {
            anchor_to = anchor_combo(ui, &texts, anchor);
            let c = ui.checkbox(trail, "Črtkana pot za čebelicama");
            ch.field(&c, "Čebelici");
        }
        Element::LineShape { dash, .. } => {
            let mut on = dash.is_some();
            if ui.checkbox(&mut on, "Črtkana").changed() {
                *dash = on.then_some([1.0, 0.8]);
                ch.step("Črta");
            }
        }
        _ => {}
    }

    let before = ops::sides(el);
    if before.is_some() {
        ui.checkbox(&mut ed.lock_aspect, "Ohrani razmerje stranic");
    }
    let what = "Lastnosti plasti";
    for p in ops::params(el, shape) {
        number(ui, p, ch, what);
    }
    if let (Some(before), true) = (before, ed.lock_aspect) {
        ops::keep_sides(el, before);
    }
    for (label, c) in ops::colors(el) {
        match c {
            ColorRef::Always(c) => {
                ui.push_id(label, |ui| color(ui, label, c, ch));
            }
            ColorRef::Optional(c) => {
                ui.push_id(label, |ui| optional_color(ui, label, c, "#F2B233", ch));
            }
        }
    }
    if matches!(el, Element::InnerLine { .. }) && matches!(shape, Shape::Round { .. }) {
        heading(ui, "Potek črte");
        ui.add(egui::Label::new(theme::muted("Satovje sega samo do te črte.")).wrap());
        for p in ops::inner_params(&mut t.shape) {
            number(ui, p, ch, "Notranja črta");
        }
    }
    if let Some(target) = anchor_to {
        let id = target.and_then(|i| ops::ensure_text_id(t, i)).unwrap_or_default();
        if let Element::Bees { anchor, .. } = &mut t.elements[idx].el {
            *anchor = id;
        }
        ch.step("Ob besedilu");
    }
}

/// Izbira besedila, ob katerem stoji okras. Vrne novo izbiro (`Some(None)` = brez besedila).
fn anchor_combo(ui: &mut egui::Ui, texts: &[(usize, String, String)], anchor: &str) -> Option<Option<usize>> {
    let now = texts.iter().find(|t| !anchor.is_empty() && t.1 == anchor);
    let mut out = None;
    ui.label("Ob besedilu");
    theme::combo("sidro").width(ui.available_width() - 10.0).selected_text(now.map_or("(brez)", |t| t.2.as_str())).truncate().show_ui(ui, |ui| {
        if ui.selectable_label(now.is_none(), "(brez)").clicked() {
            out = Some(None);
        }
        for (i, id, name) in texts {
            if ui.selectable_label(!anchor.is_empty() && id == anchor, name).clicked() {
                out = Some(Some(*i));
            }
        }
    });
    out
}

/// Preliv lika ali ozadja (raven ali krožni, 2 do 4 barve).
fn gradient_editor(ui: &mut egui::Ui, style: &mut Style, base: &str, ch: &mut Change) {
    let now = style.gradient.as_ref().map(|g| g.kind);
    let mut chosen = now;
    row(ui, "Preliv polnila", |ui| {
        let name = |k: Option<GradientKind>| match k {
            None => "Brez",
            Some(GradientKind::Linear) => "Raven",
            Some(GradientKind::Radial) => "Krožni",
        };
        theme::combo("preliv-lika").width(ui.available_width().min(150.0)).selected_text(name(now)).show_ui(ui, |ui| {
            for k in [None, Some(GradientKind::Linear), Some(GradientKind::Radial)] {
                ui.selectable_value(&mut chosen, k, name(k));
            }
        });
    });
    if chosen != now {
        style.gradient = chosen.map(|kind| {
            let mut g = style.gradient.take().unwrap_or_else(|| Gradient {
                kind,
                angle: 90.0,
                stops: vec![Stop { offset: 0.0, color: "#FFFFFF".into() }, Stop { offset: 1.0, color: base.into() }],
            });
            g.kind = kind;
            g
        });
        ch.step("Preliv");
    }
    let Some(g) = &mut style.gradient else { return };
    if g.kind == GradientKind::Linear {
        number(ui, Param { label: "Kot preliva", unit: "°", lo: -180.0, hi: 180.0, step: 1.0, value: ops::Value::Float(&mut g.angle) }, ch, "Preliv");
    }
    stops_editor(ui, &mut g.stops, (2, MAX_GRADIENT_STOPS), ch);
}

/// Črtkana obroba lika.
fn dash_editor(ui: &mut egui::Ui, style: &mut Style, ch: &mut Change) {
    let mut on = style.dash.is_some();
    if ui.checkbox(&mut on, "Črtkana obroba").changed() {
        style.dash = on.then_some([1.0, 0.8]);
        ch.step("Obroba");
    }
    if let Some([a, b]) = &mut style.dash {
        number(ui, Param { label: "Dolžina črtice", unit: " mm", lo: 0.1, hi: 100.0, step: 0.05, value: ops::Value::Float(a) }, ch, "Obroba");
        number(ui, Param { label: "Presledek", unit: " mm", lo: 0.1, hi: 100.0, step: 0.05, value: ops::Value::Float(b) }, ch, "Obroba");
    }
}

/// Zrcaljenje, razmerje stranic in izrez slike.
fn image_editor(ui: &mut egui::Ui, style: &mut Style, ch: &mut Change) {
    for (value, label) in [(&mut style.flip_h, "Zrcali levo - desno"), (&mut style.flip_v, "Zrcali gor - dol")] {
        let c = ui.checkbox(value, label);
        ch.field(&c, "Zrcaljenje slike");
    }
    let mut keep = !style.stretch;
    if ui.checkbox(&mut keep, "Ohrani razmerje slike").changed() {
        style.stretch = !keep;
        ch.step("Razmerje slike");
    }
    egui::CollapsingHeader::new("Izrez slike").id_salt("izrez").show(ui, |ui| {
        let mut crop = style.crop.unwrap_or_default();
        let before = crop;
        for (value, label) in crop.iter_mut().zip(["Odreži levo", "Odreži zgoraj", "Odreži desno", "Odreži spodaj"]) {
            number(ui, Param { label, unit: "", lo: 0.0, hi: 0.9, step: 0.005, value: ops::Value::Float(value) }, ch, "Izrez slike");
        }
        if crop != before {
            style.crop = (crop != [0.0; 4]).then_some(crop);
        }
    });
}

/// Zamenja točke lika z enim od pripravljenih; zvezdi se nastavita število krakov in globina.
fn preset_menu(ui: &mut egui::Ui, points: &mut Vec<crate::template::Node>, w: &mut f64, h: &mut f64, ch: &mut Change) {
    let id = Id::new("zvezda");
    let (mut count, mut inner) = ui.data(|d| d.get_temp::<(u32, f64)>(id)).unwrap_or((5, 0.45));
    let mut chosen = None;
    ui.menu_button("Zamenjaj obliko", |ui| {
        for (name, preset) in add::SHAPES {
            if ui.button(*name).clicked() {
                chosen = Some(match preset {
                    Preset::Star { .. } => Preset::Star { points: count, inner },
                    other => *other,
                });
                ui.close_menu();
            }
        }
    });
    egui::CollapsingHeader::new("Zvezda").id_salt("zvezda").show(ui, |ui| {
        let mut unused = Change::new(ch.rendered, Vec::new());
        let before = (count, inner);
        number(ui, Param { label: "Število krakov", unit: "", lo: 3.0, hi: 60.0, step: 0.2, value: ops::Value::Count(&mut count) }, &mut unused, "Zvezda");
        number(ui, Param { label: "Notranji polmer", unit: "", lo: 0.05, hi: 1.0, step: 0.01, value: ops::Value::Float(&mut inner) }, &mut unused, "Zvezda");
        if before != (count, inner) || ui.button("Uporabi zvezdo").on_hover_text("Spremeni obliko v zvezdo.").clicked() {
            chosen = Some(Preset::Star { points: count, inner });
        }
    });
    ui.data_mut(|d| d.insert_temp(id, (count, inner)));
    if let Some(preset) = chosen {
        let (new, aspect) = add::preset_points(preset);
        // širina ostane, višina po razmerju nove oblike
        *h = (*w / aspect).clamp(ops::MIN_SIDE_MM, 1000.0);
        *points = new;
        ch.step("Oblika lika");
    }
}

/// Vrsta in vsebina črtne kode ali kode QR.
fn barcode_editor(ui: &mut egui::Ui, symbology: &mut Symbology, data: &mut String, hide_digits: &mut bool, values: &crate::render::Values, ch: &mut Change) {
    let names = [(Symbology::Ean13, "EAN-13"), (Symbology::Ean8, "EAN-8"), (Symbology::Qr, "QR")];
    ui.horizontal(|ui| {
        for (kind, name) in names {
            if ui.selectable_label(*symbology == kind, name).clicked() && *symbology != kind {
                *symbology = kind;
                ch.step("Vrsta kode");
            }
        }
    });
    ui.label("Vsebina");
    let id = Id::new("vsebina-kode");
    let f = ui.add(TextEdit::singleline(data).id(id).desired_width(f32::INFINITY).margin(vec2(6.0, 5.0)).char_limit(MAX_DATA_CHARS));
    ch.field(&f, "Vsebina kode");
    ui.menu_button("Vstavi podatek", |ui| {
        ui.set_min_width(240.0);
        egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
            for (key, name) in ops::BINDINGS {
                if ui.button(*name).on_hover_text(format!("{{{key}}}")).clicked() {
                    ops::insert_binding(data, key, None);
                    ch.step("Vstavljen podatek");
                    ui.close_menu();
                }
            }
        });
    });
    let mut text = data.clone();
    for (k, v) in values {
        text = text.replace(&format!("{{{k}}}"), v);
    }
    let problem = match symbology {
        Symbology::Ean13 => barcode::ean(&text, 13).err(),
        Symbology::Ean8 => barcode::ean(&text, 8).err(),
        Symbology::Qr => barcode::qr(&text).err(),
    };
    if let Some(p) = problem {
        theme::notice(ui, theme::Tone::Error, &p);
    }
    if *symbology != Symbology::Qr {
        ui.add(egui::Label::new(theme::muted("Vpiši vse števke ali brez zadnje (kontrolna se izračuna).")).wrap());
        let mut show = !*hide_digits;
        if ui.checkbox(&mut show, "Izpiši števke pod črtami").changed() {
            *hide_digits = !show;
            ch.step("Števke kode");
        }
    }
}

// ---------- dizajn ----------

fn document(ui: &mut egui::Ui, s: &Session, ed: &mut Editing, t: &mut Template, r: &Rendered, ch: &mut Change) {
    ui.label(RichText::new("Dizajn").font(theme::display(theme::BODY + 3.0)));
    ui.label("Ime");
    let f = ui.add(TextEdit::singleline(&mut t.name).id_salt("ime-dizajna").desired_width(f32::INFINITY).margin(vec2(6.0, 5.0)).char_limit(80));
    ch.field(&f, "Ime dizajna");
    if t.name.trim().is_empty() {
        theme::notice(ui, theme::Tone::Error, "Dizajn potrebuje ime.");
    }

    heading(ui, "Nalepka");
    ui.label(theme::muted(shape_text(&t.shape)));
    for p in ops::shape_params(&mut t.shape) {
        number(ui, p, ch, "Velikost nalepke");
    }
    ui.add(egui::Label::new(theme::muted("Sprememba velikosti ne premakne plasti. Preliv je barva čez rob reza, da po izrezu ni belih robov.")).wrap());
    if ui.button("Format nalepke...").on_hover_text("Druga oblika ali velikost, plasti se preračunajo").clicked() {
        ui.data_mut(|d| d.insert_temp(Id::new(FORMAT_ASKED), true));
        ui.ctx().request_repaint();
    }

    overprint(ui, t, ch);

    heading(ui, "Vzorčni podatki");
    ui.add(egui::Label::new(theme::muted("Samo za predogled tukaj. Prave podatke vpišeš pri tisku.")).wrap());
    let fields = ed.fields(s);
    sample(ui, crate::app::product_form::kind_title(fields.product.group()), &fields.kind, fields.product.kinds().into_iter(), &mut ed.kind);
    sample(ui, "Neto količina", &fields.quantity, fields.product.quantities().iter().copied(), &mut ed.quantity);

    heading(ui, "Opozorila");
    let list = messages(t, &fields, r);
    if list.is_empty() {
        theme::status(ui, theme::Tone::Good, "Vse je v redu.");
    }
    for (text, serious) in list {
        theme::notice(ui, if serious { theme::Tone::Error } else { theme::Tone::Warn }, &text);
    }
}

/// Ali se natisne samo besedilo in kaj je na kupljeni nalepki že natisnjeno.
fn overprint(ui: &mut egui::Ui, t: &mut Template, ch: &mut Change) {
    heading(ui, "Predtiskana nalepka");
    let mut on = t.overprint.is_some();
    if ui.checkbox(&mut on, "Natisni samo besedilo").on_hover_text("Za kupljene pole, na katerih je slika nalepke že natisnjena.").changed() {
        t.overprint = on.then(Overprint::default);
        ch.step("Predtiskana nalepka");
    }
    let Some(o) = &mut t.overprint else { return };
    ui.label("Izdelek");
    theme::combo("skupina-izdelkov").selected_text(o.group.label()).show_ui(ui, |ui| {
        for g in Group::ALL {
            if ui.selectable_value(&mut o.group, g, g.label()).changed() {
                ch.step("Izdelek na nalepki");
            }
        }
    });
    ui.label("Na kupljeni nalepki je že natisnjeno:");
    for (fixed, text) in Fixed::ALL {
        let mut on = o.has(fixed);
        if ui.checkbox(&mut on, text).changed() {
            o.printed.retain(|f| *f != fixed);
            if on {
                o.printed.push(fixed);
            }
            ch.step("Že natisnjeni podatki");
        }
    }
    let mut on = !o.country.is_empty();
    if ui.checkbox(&mut on, format!("Država porekla: {HOME_COUNTRY}")).changed() {
        o.country = if on { HOME_COUNTRY.to_string() } else { String::new() };
        ch.step("Že natisnjeni podatki");
    }
    ui.add(egui::Label::new(theme::muted("Podatkov, ki tu niso označeni, na nalepki ne sme manjkati: dodaj jih kot besedilo.")).wrap());
}

/// Polje s ponujenimi vrednostmi; prazno vrne podatek iz nastavitev.
fn sample<'a>(ui: &mut egui::Ui, label: &str, now: &str, options: impl Iterator<Item = &'a str>, value: &mut Option<String>) {
    ui.push_id(label, |ui| {
        ui.label(label);
        ui.horizontal(|ui| {
            let mut text = value.clone().unwrap_or_else(|| now.to_string());
            let f = ui.add(TextEdit::singleline(&mut text).id_salt("vrednost").desired_width(ui.available_width() - 90.0).margin(vec2(6.0, 5.0)).char_limit(80));
            if f.changed() {
                *value = Some(text);
            } else if f.lost_focus() && value.as_ref().is_some_and(|v| v.trim().is_empty()) {
                *value = None;
            }
            ui.menu_button("Izberi", |ui| {
                for o in options {
                    if ui.button(o).clicked() {
                        *value = Some(o.to_string());
                        ui.close_menu();
                    }
                }
            });
        });
    });
}
