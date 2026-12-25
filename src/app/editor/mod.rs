//! Zaslon "Oblikuj": platno, plasti in lastnosti odprtega dizajna.
mod add;
mod assets;
mod canvas;
mod gallery;
mod help;
pub mod history;
mod icons;
mod layers;
pub mod ops;
pub mod fontpicker;
mod props;
mod reference;

pub use add::{add_layer, decorations, outline_decorations, Decor, NewLayer, Preset, FIELDS, SHAPES};
pub use help::SHORTCUTS;

use super::session::{Nav, Session};
use super::theme;
use crate::model::Fields;
use crate::template::{Element, Template};
use canvas::{Canvas, Tool};
use eframe::egui::{self, Event, Key, KeyboardShortcut, Modifiers, RichText};
use history::History;
use icons::Icon;
use ops::{AlignTo, ZMove};

/// Kaj se vidi na platnu.
pub(crate) struct View {
    pub grid: bool,
    pub safe: bool,
    pub bleed: bool,
    pub rulers: bool,
    pub snap: bool,
    /// obarvana preliv in varni rob
    pub tint: bool,
    /// samo to, kar ostane po izrezu, brez pomožnih črt
    pub preview: bool,
}

pub(crate) struct Rename {
    pub idx: usize,
    pub text: String,
    pub focus: bool,
}

/// Stanje urejanja, skupno platnu in ploščam.
pub(crate) struct Editing {
    /// izbrane plasti, urejene po mestu
    pub selected: Vec<usize>,
    pub history: History,
    pub view: View,
    /// polje z besedilom izbrane plasti naj dobi fokus
    pub focus_text: bool,
    pub rename: Option<Rename>,
    pub dragged_row: Option<usize>,
    pub tool: Tool,
    /// skopirani slog besedila
    pub style: Option<ops::TextStyle>,
    pub align_to: AlignTo,
    /// okno z bližnjicami
    pub help: bool,
    pub assets: Option<assets::Window>,
    /// okno s knjižnico slik in že narisane sličice
    gallery: gallery::Gallery,
    /// vzorčna vsebina samo za predogled; shranjeni podatki se ne spremenijo
    pub kind: Option<String>,
    pub quantity: Option<String>,
    pub lock_aspect: bool,
    /// zadnja shranjena vsebina (da razveljavitev do nje ni več "neshranjena")
    saved: Option<Template>,
    /// plasti, kopirane s Ctrl+C, če sistemsko odložišče ne deluje
    clip: String,
}

impl Editing {
    pub fn template(&self, s: &Session) -> Option<Template> {
        s.current.as_ref().map(|c| c.template.clone())
    }

    /// Vsebina predogleda.
    pub fn fields(&self, s: &Session) -> Fields {
        let mut base = s.sample_fields();
        if let Some(t) = s.current.as_ref().map(|c| &c.template) {
            // odprt dizajn lahko med urejanjem dobi drug izdelek; neobvezni podatki naj bodo vidni
            base = s.cfg.fields_for(&base, t).with_sample();
            let text = t.all_text();
            if text.contains("{poreklo}") && base.region.trim().is_empty() {
                base.region = "gorenjski".into();
            }
            base.cold |= text.contains("{hladilnik_1}") || text.contains("{hladilnik_2}");
        }
        ops::sample_fields(&base, self.kind.as_deref(), self.quantity.as_deref())
    }

    /// Uveljavi spremembo: korak v zgodovini in oznaka neshranjenega.
    pub fn commit(&mut self, s: &mut Session, new: Template, label: &str, key: Option<u64>) {
        let Some(c) = s.current.as_mut() else { return };
        let new = new.sanitized();
        if new == c.template {
            return;
        }
        self.history.record(&c.template, label, key);
        c.template = new;
        c.dirty = true;
    }

    /// Zamenja predogled brez novega koraka v zgodovini (korak pred njim ostane).
    pub fn preview(&mut self, s: &mut Session, new: Template) {
        if let Some(c) = s.current.as_mut() {
            c.template = new.sanitized();
            c.dirty = self.saved.as_ref() != Some(&c.template);
        }
    }

    /// Razveljavi predogled, kot da ga ni bilo.
    pub fn discard_preview(&mut self, s: &mut Session) {
        if let Some(t) = self.history.discard() {
            self.preview(s, t);
        }
    }

    /// Sprememba v enem koraku.
    pub fn edit(&mut self, s: &mut Session, label: &str, f: impl FnOnce(&mut Template)) {
        if let Some(mut t) = self.template(s) {
            f(&mut t);
            self.commit(s, t, label, None);
        }
    }

    /// Izbere plast, z njo vso skupino.
    pub fn select(&mut self, t: &Template, idx: usize) {
        self.selected = ops::expand_groups(t, &[idx]);
    }

    /// Doda ali odvzame plast z vso njeno skupino.
    pub fn toggle_unit(&mut self, t: &Template, idx: usize) {
        let unit = ops::expand_groups(t, &[idx]);
        if self.selected.contains(&idx) {
            self.selected.retain(|i| !unit.contains(i));
        } else {
            self.selected.extend(unit);
            self.selected = ops::clean_selection(&self.selected, t.elements.len());
        }
    }

    pub fn group(&mut self, s: &mut Session) {
        let sel = self.selected.clone();
        let mut done = false;
        self.edit(s, "Skupina", |t| done = ops::group(t, &sel));
        if done {
            if let Some(t) = self.template(s) {
                self.selected = ops::expand_groups(&t, &sel);
            }
        }
    }

    pub fn ungroup(&mut self, s: &mut Session) {
        let sel = self.selected.clone();
        self.edit(s, "Razveza skupine", |t| {
            ops::ungroup(t, &sel);
        });
    }

    /// Zaklene vse izbrane; če so že vse zaklenjene, jih odklene.
    pub fn toggle_locked(&mut self, s: &mut Session) {
        let sel = self.selected.clone();
        self.edit(s, "Zaklep plasti", |t| {
            let all = sel.iter().all(|&i| t.elements.get(i).is_some_and(|l| l.locked));
            ops::set_locked(t, &sel, !all);
        });
    }

    pub fn toggle_hidden(&mut self, s: &mut Session) {
        let sel = self.selected.clone();
        self.edit(s, "Vidnost plasti", |t| {
            let all_hidden = sel.iter().all(|&i| t.elements.get(i).is_some_and(|l| !l.visible));
            ops::set_visible(t, &sel, all_hidden);
        });
    }

    pub fn copy_style(&mut self, ctx: &egui::Context, s: &mut Session) {
        let found = s.current.as_ref().and_then(|c| self.selected.iter().find_map(|&i| c.template.elements.get(i).and_then(ops::TextStyle::of)));
        match found {
            Some(style) => {
                self.style = Some(style);
                // brez vsebine v odložišču Ctrl+Alt+V ne bi prišel do programa
                ctx.copy_text(STYLE_CLIP.into());
                s.toast = Some("Slog besedila je skopiran.".into());
            }
            None => s.toast = Some("Najprej izberi besedilo, katerega slog želiš skopirati.".into()),
        }
    }

    pub fn paste_style(&mut self, s: &mut Session) {
        let Some(style) = self.style.clone() else {
            s.toast = Some("Najprej skopiraj slog (Ctrl+Alt+C).".into());
            return;
        };
        let sel = self.selected.clone();
        self.edit(s, "Slog besedila", |t| {
            ops::apply_style(t, &sel, &style);
        });
    }

    /// Začne risanje s peresom.
    pub fn start_pen(&mut self) {
        self.selected.clear();
        self.view.preview = false;
        self.tool = Tool::Pen(Default::default());
    }

    /// Konča risanje: iz točk nastane lik (če sta vsaj dve).
    pub fn finish_pen(&mut self, s: &mut Session, closed: bool) {
        let Tool::Pen(mut path) = std::mem::take(&mut self.tool) else { return };
        path.closed = closed;
        let mut added = None;
        self.edit(s, "Nov lik", |t| {
            let ink = add::ink(t);
            added = ops::new_path(t, &path, &ink);
        });
        if let Some(i) = added {
            self.selected = vec![i];
        }
    }

    pub fn toggle(&mut self, idx: usize) {
        match self.selected.iter().position(|&i| i == idx) {
            Some(k) => {
                self.selected.remove(k);
            }
            None => {
                self.selected.push(idx);
                self.selected.sort_unstable();
            }
        }
    }

    pub fn select_all(&mut self, s: &Session) {
        if let Some(c) = &s.current {
            let l = &c.template.elements;
            self.selected = (0..l.len()).filter(|&i| l[i].visible && !l[i].locked).collect();
            self.tool = Tool::Select;
        }
    }

    pub fn delete(&mut self, s: &mut Session) {
        let sel = std::mem::take(&mut self.selected);
        let mut kept = Vec::new();
        self.edit(s, "Izbris", |t| kept = ops::delete_layers(t, &sel));
        if !kept.is_empty() {
            s.toast = Some("Zaklenjenih plasti ni mogoče izbrisati. Najprej jih odkleni.".into());
        }
        self.selected = kept;
    }

    pub fn duplicate(&mut self, s: &mut Session) {
        let mut sel = std::mem::take(&mut self.selected);
        self.edit(s, "Podvojitev", |t| sel = ops::duplicate_layers(t, &sel));
        self.selected = sel;
    }

    pub fn z_order(&mut self, s: &mut Session, to: ZMove) {
        let mut sel = std::mem::take(&mut self.selected);
        self.edit(s, "Vrstni red plasti", |t| sel = ops::z_order(t, &sel, to));
        self.selected = sel;
    }

    fn step(&mut self, s: &mut Session, redo: bool) {
        let Some(c) = s.current.as_mut() else { return };
        let other = if redo { self.history.redo(&c.template) } else { self.history.undo(&c.template) };
        if let Some(t) = other {
            c.template = t;
            c.dirty = self.saved.as_ref() != Some(&c.template);
            self.rename = None;
        }
    }

    fn cut(&mut self, ctx: &egui::Context, s: &mut Session) {
        self.copy(ctx, s);
        self.delete(s);
    }

    fn copy(&mut self, ctx: &egui::Context, s: &Session) {
        if let (Some(c), false) = (&s.current, self.selected.is_empty()) {
            self.clip = ops::layers_to_text(&c.template, &self.selected);
            ctx.copy_text(self.clip.clone());
        }
    }

    fn paste(&mut self, s: &mut Session, clip: &str) {
        if clip == STYLE_CLIP {
            return;
        }
        let mut added = Vec::new();
        let own = self.clip.clone();
        self.edit(s, "Lepljenje", |t| {
            added = ops::paste_layers(t, clip);
            if added.is_empty() {
                added = ops::paste_layers(t, &own);
            }
        });
        if !added.is_empty() {
            self.selected = added;
        }
    }
}

pub struct EditorScreen {
    canvas: Canvas,
    ed: Editing,
    props: props::Props,
    /// okno "Shrani kot...": ime in napaka
    save_as: Option<(String, Option<String>, bool)>,
}

impl Default for EditorScreen {
    fn default() -> Self {
        EditorScreen::new()
    }
}

/// »Nazaj« vodi na prejšnji korak: v preprostem načinu na vpis podatkov.
fn back(s: &Session) -> Nav {
    if s.cfg.advanced {
        Nav::Start
    } else {
        Nav::Fill
    }
}

impl EditorScreen {
    pub fn new() -> Self {
        EditorScreen {
            canvas: Canvas::new(),
            ed: Editing {
                selected: Vec::new(),
                history: History::new(),
                view: View { grid: false, safe: true, bleed: true, rulers: true, snap: true, tint: false, preview: false },
                focus_text: false,
                rename: None,
                dragged_row: None,
                tool: Tool::Select,
                style: None,
                align_to: AlignTo::Selection,
                help: false,
                assets: None,
                gallery: Default::default(),
                kind: None,
                quantity: None,
                lock_aspect: true,
                saved: None,
                clip: String::new(),
            },
            props: props::Props::default(),
            save_as: None,
        }
    }

    /// Izbrane plasti (za preizkuse brez okna).
    pub fn selected(&self) -> &[usize] {
        &self.ed.selected
    }
    /// Točka zaslona za točko nalepke v mm (za preizkuse brez okna).
    pub fn screen_of(&self, p: (f64, f64)) -> egui::Pos2 {
        self.canvas.screen_of(p)
    }

    pub fn ui(&mut self, ctx: &egui::Context, s: &mut Session) -> Option<Nav> {
        let mut nav = None;
        let Some(c) = &s.current else {
            egui::CentralPanel::default().show(ctx, |ui| {
                theme::empty_state(ui, "Noben dizajn ni odprt.");
                if ui.add(theme::button("Nazaj na izbiro")).on_hover_text("Izberi drugo nalepko.").clicked() {
                    nav = Some(back(s));
                }
            });
            return nav;
        };
        // shraniti ga zna tudi ogrodje (okno o neshranjenih spremembah)
        if !c.dirty && self.ed.saved.as_ref() != Some(&c.template) {
            self.ed.saved = Some(c.template.clone());
        }
        self.keyboard(ctx, s);
        self.tidy(s);

        self.toolbar(ctx, s, &mut nav);
        let frame = |fill| egui::Frame::new().fill(fill).inner_margin(egui::Margin::symmetric(10, 10));
        egui::SidePanel::left("urejevalnik-plasti").frame(frame(theme::PAGE_BG.get())).resizable(true).default_width(244.0).width_range(200.0..=360.0).show(ctx, |ui| {
            compact(ui);
            reference::panel(ui, s, &mut self.ed);
            layers::panel(ui, s, &mut self.ed);
        });
        self.tidy(s);
        // lege plasti in opozorila za ploščo z lastnostmi
        if let Some(t) = self.ed.template(s) {
            let fields = self.ed.fields(s);
            self.canvas.refresh(s, &t, &fields);
        }
        egui::SidePanel::right("urejevalnik-lastnosti").frame(frame(theme::CARD_BG.get())).resizable(true).default_width(334.0).width_range(310.0..=480.0).show(ctx, |ui| {
            compact(ui);
            if let Some(r) = self.canvas.rendered() {
                if self.props.ui(ui, s, &mut self.ed, r) {
                    self.canvas.invalidate();
                }
            }
        });
        self.tidy(s);
        self.status(ctx, s);
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::CANVAS_BG.get())).show(ctx, |ui| {
            self.canvas.ui(ui, s, &mut self.ed, layers::layer_menu);
        });
        self.tidy(s);
        help::show(ctx, &mut self.ed.help);
        assets::show(ctx, s, &mut self.ed);
        gallery::show(ctx, s, &mut self.ed);
        self.tidy(s);
        self.ed.history.set_held(ctx.input(|i| i.pointer.any_down()));
        nav
    }

    /// Izbira nikoli ne kaže na plast, ki je ni.
    fn tidy(&mut self, s: &Session) {
        let n = s.current.as_ref().map_or(0, |c| c.template.elements.len());
        self.ed.selected = ops::clean_selection(&self.ed.selected, n);
        if self.ed.rename.as_ref().is_some_and(|r| r.idx >= n) {
            self.ed.rename = None;
        }
        if let Tool::Reference(idx) = self.ed.tool {
            let movable = s.current.as_ref().and_then(|c| c.template.references.get(idx)).is_some_and(|r| !r.locked && r.visible);
            if !movable {
                self.ed.tool = Tool::Select;
            }
        }
        if let Tool::Nodes { idx, .. } = self.ed.tool {
            let path = s.current.as_ref().and_then(|c| c.template.elements.get(idx)).is_some_and(|l| matches!(l.el, Element::Path { .. }));
            if !path || self.ed.selected != [idx] {
                self.ed.tool = Tool::Select;
            }
        }
    }

    fn save(&mut self, s: &mut Session) {
        let Some(c) = &s.current else { return };
        if c.builtin {
            self.open_save_as(s);
            return;
        }
        match s.save_current() {
            Ok(()) => s.toast = Some("Dizajn je shranjen.".into()),
            Err(e) => s.error = Some(e),
        }
    }

    pub(super) fn open_save_as(&mut self, s: &Session) {
        if let Some(c) = &s.current {
            self.save_as = Some((format!("{} - kopija", c.template.name), None, true));
        }
    }

    /// Nariše okno "Shrani kot...", če je odprto. Ko se zapre, vrne, ali je bil dizajn shranjen.
    pub(super) fn save_dialog(&mut self, ctx: &egui::Context, s: &mut Session) -> Option<bool> {
        let (mut name, mut error, focus) = self.save_as.take()?;
        let builtin = s.current.as_ref().is_some_and(|c| c.builtin);
        let (mut save, mut cancel) = (false, false);
        cancel |= theme::modal(ctx, "shrani-kot", "Shrani kot nov dizajn", 460.0, |ui| {
            if builtin {
                ui.add(egui::Label::new("Vgrajena predloga ostane nespremenjena, tvoja različica se shrani med »Moji dizajni«.").wrap());
                ui.add_space(6.0);
            }
            ui.label("Ime");
            let field = ui.add(theme::input(&mut name, ""));
            if focus {
                field.request_focus();
            }
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if let Some(e) = &error {
                theme::notice(ui, theme::Tone::Error, e);
            }
            ui.add_space(10.0);
            theme::actions(ui, |ui| {
                let filled = !name.trim().is_empty();
                save = ui.add_enabled(filled, theme::primary_button("Shrani")).clicked() || (enter && filled);
                cancel = ui.add(theme::button("Prekliči")).clicked();
            });
        });
        if cancel {
            return Some(false);
        }
        if save {
            match s.save_current_as(&name) {
                Ok(_) => {
                    s.toast = Some(format!("Shranjeno kot »{}«.", name.trim()));
                    return Some(true);
                }
                Err(e) => error = Some(e),
            }
        }
        self.save_as = Some((name, error, false));
        None
    }

    fn toolbar(&mut self, ctx: &egui::Context, s: &mut Session, nav: &mut Option<Nav>) {
        let frame = egui::Frame::new().fill(theme::CARD_BG.get()).inner_margin(egui::Margin::symmetric(10, 7));
        egui::TopBottomPanel::top("urejevalnik-orodja").frame(frame).show(ctx, |ui| {
            compact(ui);
            theme::quiet_look(ui);
            // na ozkem oknu ime ostane samo v vrstici programa
            let wide = ui.available_width() > 1240.0;
            ui.horizontal(|ui| {
                ui.set_min_height(39.0);
                ui.spacing_mut().item_spacing.x = 6.0;
                if ui.add(theme::quiet_button("Nazaj").icon(theme::Icon::Back)).on_hover_text("Nazaj na izbiro dizajna").clicked() {
                    *nav = Some(back(s));
                }
                if let (Some(c), true) = (&s.current, wide) {
                    ui.scope(|ui| {
                        ui.set_max_width(220.0);
                        ui.add(egui::Label::new(RichText::new(&c.template.name).font(theme::bold(theme::BODY))).truncate());
                    });
                }
                ui.separator();
                let hint = |what: &str, step: Option<&str>, keys: &str| step.map_or(format!("{what} ({keys})"), |l| format!("{what}: {l} ({keys})"));
                let h = &self.ed.history;
                let (undo_hint, redo_hint) = (hint("Razveljavi", h.undo_label(), "Ctrl+Z"), hint("Ponovi", h.redo_label(), "Ctrl+Y"));
                let (can_undo, can_redo) = (h.can_undo(), h.can_redo());
                if icons::button(ui, Icon::Undo, &undo_hint, can_undo).clicked() {
                    self.ed.step(s, false);
                }
                if icons::button(ui, Icon::Redo, &redo_hint, can_redo).clicked() {
                    self.ed.step(s, true);
                }
                ui.separator();
                ui.menu_button("Pogled", |ui| {
                    ui.set_min_width(220.0);
                    let v = &mut self.ed.view;
                    ui.checkbox(&mut v.bleed, "Pokaži preliv");
                    ui.checkbox(&mut v.safe, "Varni rob (3,5 mm)");
                    ui.checkbox(&mut v.grid, "Mreža (1 in 5 mm)");
                    ui.checkbox(&mut v.rulers, "Ravnili");
                    ui.checkbox(&mut v.snap, "Pametna vodila (Alt izklopi)");
                    ui.checkbox(&mut v.tint, "Obarvaj preliv in varni rob");
                    ui.checkbox(&mut v.preview, "Predogled po izrezu (O)");
                    ui.separator();
                    if ui.button("Slike in pisave...").on_hover_text("Seznam uvoženih slik in pisav.").clicked() {
                        self.ed.assets = Some(assets::Window::default());
                        ui.close_menu();
                    }
                    if ui.button("Bližnjice na tipkovnici (F1)").on_hover_text("Seznam tipk za hitrejše delo.").clicked() {
                        self.ed.help = true;
                        ui.close_menu();
                    }
                });
                ui.separator();
                let zoom = self.canvas.zoom();
                if icons::button(ui, Icon::Minus, "Pomanjšaj (Ctrl+-)", true).clicked() {
                    self.canvas.set_zoom(zoom / 1.25);
                }
                ui.menu_button(format!("{:.0} %", zoom * 100.0), |ui| {
                    for z in [0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0] {
                        if ui.button(format!("{:.0} %", z * 100.0)).clicked() {
                            self.canvas.set_zoom(z);
                            ui.close_menu();
                        }
                    }
                });
                if icons::button(ui, Icon::Plus, "Povečaj (Ctrl++)", true).clicked() {
                    self.canvas.set_zoom(zoom * 1.25);
                }
                if ui.button("Prilagodi").on_hover_text("Cela nalepka (Ctrl+0)").clicked() {
                    self.canvas.fit();
                }
                if ui.button("100 %").on_hover_text("Prava velikost (Ctrl+1)").clicked() {
                    self.canvas.set_zoom(1.0);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let next = theme::primary_button("Naprej na tisk").min_size(egui::vec2(0.0, 34.0)).font(theme::bold(theme::BODY));
                    if ui.add(next).clicked() {
                        *nav = Some(Nav::Print);
                    }
                    if ui.button("Shrani kot...").on_hover_text("Shrani kot nov dizajn z drugim imenom.").clicked() {
                        self.open_save_as(s);
                    }
                    if ui.button("Shrani").on_hover_text("Ctrl+S").clicked() {
                        self.save(s);
                    }
                });
            });
        });
    }

    fn status(&mut self, ctx: &egui::Context, s: &Session) {
        let frame = egui::Frame::new().fill(theme::CARD_BG.get()).inner_margin(egui::Margin::symmetric(8, 3));
        egui::TopBottomPanel::bottom("urejevalnik-stanje").frame(frame).show(ctx, |ui| {
            let (Some(c), Some(r)) = (&s.current, self.canvas.rendered()) else { return };
            let count = props::messages(&c.template, &self.ed.fields(s), r).len();
            ui.horizontal(|ui| {
                ui.set_min_height(24.0);
                let hint = match self.ed.tool {
                    Tool::Pen(_) => Some("Pero: klik doda točko, povleci za lok. Klik na prvo točko sklene, Enter ali dvojni klik konča, Esc prekliče."),
                    Tool::Nodes { .. } => Some("Točke: povleci točko ali ročico. Dvojni klik na črto doda točko, na točko jo zgladi. Delete izbriše, Esc konča."),
                    Tool::Reference(_) => Some("Premikanje predloge: povleci z miško. Esc ali Enter konča."),
                    Tool::Select => self.ed.view.preview.then_some("Predogled po izrezu. Tipka O ga zapre."),
                };
                if let Some(h) = hint {
                    ui.add(egui::Label::new(RichText::new(h).size(14.0).color(theme::ACCENT)).truncate());
                    return;
                }
                let small = |t: String| RichText::new(t).size(14.0);
                let at = self.canvas.pointer.map(|(x, y)| ops::Frame::new(&c.template.shape).from_page(x, y));
                let (a, b) = if c.template.shape.is_centred() { ("x", "y") } else { ("vzdolž loka", "globina") };
                let show = |v: Option<f64>| v.map_or("-".to_string(), |v| props::decimal(v, 1));
                ui.add_sized(
                    [if c.template.shape.is_centred() { 150.0 } else { 220.0 }, 20.0],
                    egui::Label::new(small(format!("{a} {}   {b} {} mm", show(at.map(|p| p.0)), show(at.map(|p| p.1))))).truncate(),
                );
                ui.separator();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if count > 0 {
                        let text = small(format!("Opozorila: {count}")).color(theme::ORANGE);
                        if ui.add(egui::Button::new(text).small()).on_hover_text("Pokaži opozorila").clicked() {
                            self.ed.selected.clear();
                        }
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(small(selection_text(&c.template, r, &self.ed.selected, &self.ed.fields(s).values()))).truncate());
                    });
                });
            });
        });
    }

    fn remove_node(&mut self, s: &mut Session, idx: usize, node: usize) {
        let Some(t) = self.ed.template(s) else { return };
        let Some(Some(g)) = self.canvas.rendered().and_then(|r| r.items.get(idx).copied()) else { return };
        let Some(mut path) = ops::path_of(&t, idx, &g) else { return };
        if path.remove(node) {
            self.ed.edit(s, "Izbris točke", |t| {
                ops::write_path(t, idx, &g, &path);
            });
            self.ed.tool = Tool::Nodes { idx, node: None };
        } else {
            s.toast = Some("Lik potrebuje vsaj dve točki.".into());
        }
    }

    fn keyboard(&mut self, ctx: &egui::Context, s: &mut Session) {
        // med pisanjem, v odprtem oknu ali med vlečenjem bližnjice mirujejo
        // izbirnik pisav sam bere puščice, Enter in Esc
        if self.props.picking() || ctx.wants_keyboard_input() || self.save_as.is_some() || self.canvas.dragging() || ctx.memory(|m| m.top_modal_layer().is_some()) {
            return;
        }
        let ctrl = |k: Key| KeyboardShortcut::new(Modifiers::COMMAND, k);
        let hit = |sc: KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(&sc));
        // bližnjica s Shift mora biti pred enako brez njega
        let redo = hit(KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)) || hit(ctrl(Key::Y));
        if redo {
            self.ed.step(s, true);
        } else if hit(ctrl(Key::Z)) {
            self.ed.step(s, false);
        }
        if hit(ctrl(Key::S)) {
            self.save(s);
        }
        if hit(ctrl(Key::D)) {
            self.ed.duplicate(s);
        }
        let shift = |k: Key| KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, k);
        if hit(shift(Key::G)) {
            self.ed.ungroup(s);
        } else if hit(ctrl(Key::G)) {
            self.ed.group(s);
        }
        for (back, front, key) in [(ZMove::Backward, ZMove::Back, Key::OpenBracket), (ZMove::Forward, ZMove::Front, Key::CloseBracket)] {
            if hit(shift(key)) {
                self.ed.z_order(s, front);
            } else if hit(ctrl(key)) {
                self.ed.z_order(s, back);
            }
        }
        let plain = |k: Key| ctx.input(|i| !i.modifiers.command && !i.modifiers.alt && i.key_pressed(k));
        // nekatere razporeditve tipkovnic pri funkcijskih tipkah javijo še Alt
        if ctx.input(|i| i.key_pressed(Key::F1)) {
            self.ed.help = true;
        }
        if plain(Key::P) {
            self.ed.start_pen();
        }
        if plain(Key::O) {
            self.ed.view.preview = !self.ed.view.preview;
            self.ed.tool = Tool::Select;
            self.ed.selected.clear();
        }
        if hit(ctrl(Key::A)) {
            self.ed.select_all(s);
        }
        // egui bi z istimi tipkami spremenil velikost celega vmesnika
        if hit(ctrl(Key::Num0)) {
            self.canvas.fit();
        }
        if hit(ctrl(Key::Num1)) {
            self.canvas.set_zoom(1.0);
        }
        if hit(ctrl(Key::Plus)) || hit(ctrl(Key::Equals)) {
            self.canvas.set_zoom(self.canvas.zoom() * 1.25);
        }
        if hit(ctrl(Key::Minus)) {
            self.canvas.set_zoom(self.canvas.zoom() / 1.25);
        }
        let popup = ctx.memory(|m| m.any_popup_open()) || ctx.is_context_menu_open();
        let pressed = |k: Key| ctx.input(|i| i.key_pressed(k));
        // Esc najprej odloži pipeto
        let pick = egui::Id::new(canvas::PICK_TARGET);
        if pressed(Key::Escape) && ctx.data(|d| d.get_temp::<egui::Id>(pick)).is_some() {
            ctx.data_mut(|d| d.remove::<egui::Id>(pick));
            return;
        }
        let remove = pressed(Key::Delete) || pressed(Key::Backspace);
        match &mut self.ed.tool {
            // med risanjem in urejanjem točk tipke veljajo za točke
            Tool::Pen(path) => {
                if remove {
                    path.nodes.pop();
                }
                if pressed(Key::Escape) {
                    self.ed.tool = Tool::Select;
                } else if pressed(Key::Enter) {
                    self.ed.finish_pen(s, false);
                }
                return;
            }
            &mut Tool::Nodes { idx, node } => {
                if pressed(Key::Escape) || pressed(Key::Enter) {
                    self.ed.tool = Tool::Select;
                } else if let (true, Some(n)) = (remove, node) {
                    self.remove_node(s, idx, n);
                }
                return;
            }
            Tool::Reference(_) => {
                if pressed(Key::Escape) || pressed(Key::Enter) {
                    self.ed.tool = Tool::Select;
                }
                return;
            }
            Tool::Select => {}
        }
        if !popup && pressed(Key::Escape) {
            self.ed.selected.clear();
        }
        if remove && !self.ed.selected.is_empty() {
            self.ed.delete(s);
        }
        let (mut dx, mut dy) = (0.0, 0.0);
        ctx.input(|i| {
            let step = if i.modifiers.shift { 1.0 } else { 0.1 };
            let n = |k: Key| i.num_presses(k) as f64 * step;
            dx = n(Key::ArrowRight) - n(Key::ArrowLeft);
            dy = n(Key::ArrowDown) - n(Key::ArrowUp);
        });
        if (dx, dy) != (0.0, 0.0) && !self.ed.selected.is_empty() {
            if let Some(mut t) = self.ed.template(s) {
                ops::nudge(&mut t, &self.ed.selected, dx, dy);
                self.ed.commit(s, t, "Premik", Some(NUDGE_KEY));
            }
        }
        let events: Vec<Event> = ctx.input(|i| i.events.iter().filter(|e| matches!(e, Event::Copy | Event::Cut | Event::Paste(_))).cloned().collect());
        // egui Ctrl+Alt+C in V javi kot kopiranje in lepljenje; Alt pomeni slog
        let alt = ctx.input(|i| i.modifiers.alt);
        for e in events {
            match e {
                Event::Copy if alt => self.ed.copy_style(ctx, s),
                Event::Copy => self.ed.copy(ctx, s),
                Event::Cut => self.ed.cut(ctx, s),
                Event::Paste(_) if alt => self.ed.paste_style(s),
                Event::Paste(text) => self.ed.paste(s, &text),
                _ => {}
            }
        }
    }
}

/// Vsebina odložišča po kopiranju sloga (plasti se iz nje ne prilepijo).
const STYLE_CLIP: &str = "medene-nalepke: slog besedila";

const NUDGE_KEY: u64 = 0x7075_7363_6963_6500;

/// Manjši razmiki za orodja in plošče, da vse gre tudi v najmanjše okno.
fn compact(ui: &mut egui::Ui) {
    use egui::{FontId, TextStyle};
    let st = ui.style_mut();
    st.text_styles.insert(TextStyle::Body, FontId::proportional(15.5));
    st.text_styles.insert(TextStyle::Button, FontId::proportional(15.5));
    st.spacing.item_spacing = egui::vec2(8.0, 6.0);
    st.spacing.button_padding = egui::vec2(8.0, 4.0);
    st.spacing.interact_size.y = 28.0;
    st.spacing.icon_width = 20.0;
    st.spacing.icon_width_inner = 12.0;
}

/// Opis izbire v vrstici stanja.
fn selection_text(t: &Template, r: &crate::render::Rendered, selected: &[usize], values: &crate::render::Values) -> String {
    use crate::render::Geom;
    let d = |v: f64| props::decimal(v, 1);
    match selected {
        [] => "Nič ni izbrano".into(),
        [i] => {
            let Some(l) = t.elements.get(*i) else { return String::new() };
            let size = match r.items.get(*i).copied().flatten() {
                Some(Geom::Box { w, h, .. }) => format!("   {} x {} mm", d(w), d(h)),
                Some(Geom::Arc { r, a0, a1, .. }) if t.shape.is_centred() => format!("   polmer {} mm, razpon {}°", d(r), props::decimal((a1 - a0).to_degrees(), 0)),
                Some(Geom::Arc { r, a0, a1, .. }) => format!("   dolžina {} mm", d((a1 - a0) * r)),
                Some(Geom::Whole) => "   cela nalepka".into(),
                None if l.visible => "   (ni ničesar za narisati)".into(),
                None => "   (skrito)".into(),
            };
            format!("{}{size}", layers::title_name(l, values))
        }
        many => format!("Izbranih plasti: {}", many.len()),
    }
}
