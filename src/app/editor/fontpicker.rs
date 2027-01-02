//! Izbirnik pisav: iskanje, skupine, vzorci v lastni pisavi, priljubljene, nedavne in dobri pari.
//! Odpre se namesto plošče z lastnostmi, da je nalepka ves čas vidna.
use super::icons::{self, Icon};
use super::ops;
use super::Editing;
use crate::app::session::Session;
use crate::app::theme;
use crate::fonts::{self, FamilyInfo};
use crate::output;
use crate::template::{Element, RunDef, Template};
use crate::text;
use eframe::egui::{self, pos2, vec2, Color32, Id, Key, Modifiers, Rect, Sense, TextEdit};
use std::collections::HashMap;

pub const DEFAULT_SAMPLE: &str = "Gozdni med 450 g čšž";
const RECENT: &str = "Nedavne";
const FAVOURITES: &str = "Priljubljene";
const IMPORTED: &str = "Uvožene";
/// Dobri pari: pisava za naslov, pisava za drobno besedilo.
pub const PAIRS: &[(&str, &str)] = &[
    ("playfair-display", "source-sans-3"),
    ("abril-fatface", "raleway"),
    ("cormorant-garamond", "montserrat"),
    ("alfa-slab-one", "roboto-condensed"),
    ("lobster", "work-sans"),
    ("dancing-script", "lora"),
    ("bebas-neue", "archivo-narrow"),
    ("great-vibes", "eb-garamond"),
    ("dm-serif-display", "dm-sans"),
    ("cinzel", "spectral"),
    ("instrument-serif", "figtree"),
    ("anton", "roboto"),
    ("parisienne", "open-sans"),
    ("alegreya", "alegreya-sans"),
];
const ROW: f32 = 62.0;
const SAMPLE_HEIGHT: f64 = 36.0;

/// Vrstica seznama: skupina in družina.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub group: &'static str,
    pub family: String,
}

/// Male črke brez strešic, da iskanje najde »rocne« in »ROČNE«.
fn fold(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'č' | 'ć' => 'c',
            'š' => 's',
            'ž' => 'z',
            'đ' => 'd',
            c => c,
        })
        .collect()
}

/// Samo ena skupina; `None` = vse pisave.
pub fn only(entries: Vec<Entry>, group: Option<&str>) -> Vec<Entry> {
    match group {
        Some(g) => entries.into_iter().filter(|e| e.group == g).collect(),
        None => entries,
    }
}

/// Seznam, kot ga pokaže izbirnik. Med iskanjem ni razdelkov z nedavnimi in priljubljenimi.
pub fn list(families: &[FamilyInfo], query: &str, recent: &[String], favourites: &[String]) -> Vec<Entry> {
    let query = fold(query);
    let known = |name: &&String| fonts::is_built_in(name) || families.iter().any(|f| &f.name == *name);
    let mut out = Vec::new();
    let mut add = |group: &'static str, family: &str| {
        if query.is_empty() || fold(&ops::family_label(family)).contains(&query) || fold(group).contains(&query) {
            out.push(Entry { group, family: family.to_string() });
        }
    };
    if query.is_empty() {
        recent.iter().filter(known).for_each(|f| add(RECENT, f));
        favourites.iter().filter(known).for_each(|f| add(FAVOURITES, f));
    }
    for (group, names) in fonts::CATEGORIES.iter() {
        names.iter().for_each(|f| add(group, f));
    }
    families.iter().filter(|f| !fonts::is_built_in(&f.name)).for_each(|f| add(IMPORTED, &f.name));
    out
}

/// Nastavi družino in njej najbližji rez.
fn set_family(run: &mut RunDef, families: &[FamilyInfo], family: &str, weight: u16, italic: bool) {
    run.font = family.to_string();
    (run.weight, run.italic) = families.iter().find(|f| f.name == family).and_then(|f| ops::nearest_face(&f.faces, weight, italic)).unwrap_or((weight, italic));
}

/// Naslovu (vsi deli plasti `title`) da prvo pisavo, vsem manjšim besedilom drugo; pisava z nižjimi
/// malimi črkami se ustrezno poveča.
pub fn apply_pair(t: &mut Template, title: usize, families: &[FamilyInfo], (head, body): (&str, &str)) {
    let size = |el: &Element| match el {
        Element::Text(te) => te.runs.iter().map(|r| r.size).reduce(f64::max),
        _ => None,
    };
    let Some(limit) = t.elements.get(title).and_then(|l| size(&l.el)) else { return };
    for (i, layer) in t.elements.iter_mut().enumerate() {
        let small = i != title && !layer.locked && size(&layer.el).is_some_and(|s| s < limit);
        let Element::Text(te) = &mut layer.el else { continue };
        for run in &mut te.runs {
            let (weight, italic) = (run.weight, run.italic);
            if i == title {
                set_family(run, families, head, 700, italic);
            } else if small {
                let x = |r: &RunDef| text::metrics(&r.font, r.weight, r.italic).x_height;
                let before = x(run);
                set_family(run, families, body, weight, italic);
                // male črke ne smejo postati nižje: zakonska najmanjša višina ostane dosežena
                run.size *= (before / x(run)).max(1.0);
            }
        }
    }
}

struct Open {
    layer: usize,
    run: usize,
    query: String,
    /// prikazana skupina; `None` = vse
    group: Option<&'static str>,
    sample: String,
    original: RunDef,
    /// dizajn, kot ga je pustil izbirnik; če ga spremeni kaj drugega, se izbirnik zapre
    expected: Template,
    /// v zgodovini je že korak za ta izbor
    recorded: bool,
    /// vrstica, na kateri je tipkovnica
    cursor: Entry,
    scroll: bool,
    focus: bool,
}

#[derive(Default)]
pub(super) struct State {
    open: Option<Open>,
    /// narisani vzorci po družinah, za eno vzorčno besedilo
    samples: HashMap<String, egui::TextureHandle>,
    drawn_for: (String, u32),
}

fn run_of(t: &Template, layer: usize, run: usize) -> Option<&RunDef> {
    match t.elements.get(layer).map(|l| &l.el) {
        Some(Element::Text(te)) => te.runs.get(run),
        _ => None,
    }
}

impl State {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn open(&mut self, ctx: &egui::Context, s: &Session, ed: &Editing, layer: usize, run: usize) {
        let Some(t) = ed.template(s) else { return };
        let Some(original) = run_of(&t, layer, run).cloned() else { return };
        let Element::Text(te) = &t.elements[layer].el else { return };
        let mut sample: String = te.runs.iter().map(|r| r.text.as_str()).collect();
        for (key, value) in ed.fields(s).values_for(&t) {
            sample = sample.replace(&format!("{{{key}}}"), &value);
        }
        let sample: String = sample.lines().next().unwrap_or_default().trim().chars().take(40).collect();
        let cursor = Entry { group: "", family: original.font.clone() };
        let sample = if sample.is_empty() { DEFAULT_SAMPLE.to_string() } else { sample };
        self.open = Some(Open { layer, run, query: String::new(), group: None, sample, original, expected: t, recorded: false, cursor, scroll: true, focus: true });
        ctx.request_repaint();
    }

    /// Pokaže dizajn v predogledu; prvi predogled naredi korak v zgodovini.
    fn show(open: &mut Open, s: &mut Session, ed: &mut Editing, t: Template) {
        if open.recorded {
            ed.preview(s, t);
        } else {
            ed.commit(s, t, "Pisava", None);
            open.recorded = ed.template(s).as_ref() != Some(&open.expected);
        }
        if let Some(t) = ed.template(s) {
            open.expected = t;
        }
    }

    fn choose(open: &mut Open, s: &mut Session, ed: &mut Editing, families: &[FamilyInfo], family: &str) {
        let Some(mut t) = ed.template(s) else { return };
        let Element::Text(te) = &mut t.elements[open.layer].el else { return };
        let original = &open.original;
        if family == original.font {
            (te.runs[open.run].font, te.runs[open.run].weight, te.runs[open.run].italic) = (original.font.clone(), original.weight, original.italic);
        } else {
            set_family(&mut te.runs[open.run], families, family, original.weight, original.italic);
        }
        Self::show(open, s, ed, t);
    }

    fn accept(&mut self, s: &mut Session, ed: &mut Editing) {
        let Some(open) = self.open.take() else { return };
        if !open.recorded {
            return;
        }
        if ed.template(s).as_ref() == ed.history.previous() {
            ed.history.discard();
        } else if let Some(run) = run_of(&open.expected, open.layer, open.run) {
            if run.font != open.original.font {
                s.cfg.touch_font(&run.font);
            }
        }
    }

    fn cancel(&mut self, s: &mut Session, ed: &mut Editing) {
        if self.open.take().is_some_and(|o| o.recorded) {
            ed.discard_preview(s);
        }
    }

    /// Nariše izbirnik, če je odprt, in vrne, ali se je spremenil seznam pisav; `None`, če je zaprt.
    pub fn ui(&mut self, ui: &mut egui::Ui, s: &mut Session, ed: &mut Editing) -> Option<bool> {
        let open = self.open.as_ref()?;
        // druga izbira ali sprememba dizajna od drugod: kar je na nalepki, ostane
        if ed.selected != [open.layer] || ed.template(s).as_ref() != Some(&open.expected) {
            self.accept(s, ed);
            return None;
        }
        let modal = ui.ctx().memory(|m| m.top_modal_layer().is_some());
        let key = |k: Key| !modal && ui.ctx().input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let (escape, enter) = (key(Key::Escape), key(Key::Enter));
        let step = i32::from(key(Key::ArrowDown)) - i32::from(key(Key::ArrowUp));
        if escape {
            self.cancel(s, ed);
            // lastnosti se narišejo še v isti sliki, sicer se plošča zoži
            return None;
        }

        let families = fonts::families();
        let open = self.open.as_mut()?;
        let mut entries = only(list(&families, &open.query, &s.cfg.font_recent, &s.cfg.font_favorites), open.group);
        let at = entries.iter().position(|e| *e == open.cursor).or_else(|| {
            let mut same = entries.iter().enumerate().filter(|(_, e)| e.family == open.cursor.family);
            // ob odprtju vrstica v skupini, ne med nedavnimi
            same.find(|(_, e)| e.group != RECENT && e.group != FAVOURITES).map(|(i, _)| i).or_else(|| entries.iter().position(|e| e.family == open.cursor.family))
        });
        if step != 0 && !entries.is_empty() {
            let next = at.map_or(0, |i| (i as i32 + step).clamp(0, entries.len() as i32 - 1) as usize);
            open.cursor = entries[next].clone();
            open.scroll = true;
            Self::choose(open, s, ed, &families, &entries[next].family);
        } else if let Some(i) = at {
            open.cursor = entries[i].clone();
        }

        let (mut done, mut cancel, mut import, mut pair, mut chosen, mut star) = (enter, false, false, None, None, None);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Pisava").font(theme::display(theme::BODY + 3.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                cancel = ui.button("Prekliči").on_hover_text("Vrne prejšnjo pisavo (Esc).").clicked();
                done |= ui.button(egui::RichText::new("Končano").font(theme::bold(theme::BODY))).on_hover_text("Obdrži izbrano pisavo (Enter).").clicked();
            });
        });
        let search = theme::search(ui, &mut open.query, "Išči pisavo", ui.available_width());
        if std::mem::take(&mut open.focus) {
            search.request_focus();
        }
        let mut groups = vec![(None, "Vse skupine")];
        groups.extend([RECENT, FAVOURITES].into_iter().chain(fonts::CATEGORIES.iter().map(|c| c.0)).chain([IMPORTED]).map(|g| (Some(g), g)));
        let shown = open.group.unwrap_or("Vse skupine");
        let before = open.group;
        theme::combo("skupina-pisav").width(ui.available_width()).height(420.0).selected_text(shown).show_ui(ui, |ui| {
            for (group, name) in groups {
                ui.selectable_value(&mut open.group, group, name);
            }
        });
        if open.group != before || search.changed() {
            open.scroll = true;
            entries = only(list(&families, &open.query, &s.cfg.font_recent, &s.cfg.font_favorites), open.group);
        }
        ui.label(theme::muted("Vzorčno besedilo"));
        ui.add(TextEdit::singleline(&mut open.sample).id(Id::new("vzorec-pisave")).desired_width(f32::INFINITY).margin(vec2(6.0, 5.0)));
        egui::CollapsingHeader::new("Dobri pari").show(ui, |ui| {
            ui.add(egui::Label::new(theme::muted("Izbrano besedilo je naslov, vsa manjša besedila dobijo drugo pisavo.")).wrap());
            // v nizkem oknu mora seznam pisav pod pari ostati viden
            egui::ScrollArea::vertical().id_salt("dobri-pari").max_height(150.0).show(ui, |ui| {
                for &(head, body) in PAIRS {
                    if ui.button(format!("{} + {}", ops::family_label(head), ops::family_label(body))).clicked() {
                        pair = Some((head, body));
                    }
                }
            });
        });
        ui.add_space(4.0);

        let sample = if open.sample.trim().is_empty() { DEFAULT_SAMPLE.to_string() } else { open.sample.clone() };
        let current = run_of(&open.expected, open.layer, open.run).map(|r| r.font.clone()).unwrap_or_default();
        let ppp = ui.ctx().pixels_per_point();
        if self.drawn_for != (sample.clone(), ppp.to_bits()) {
            self.samples.clear();
            self.drawn_for = (sample.clone(), ppp.to_bits());
        }
        // hitro listanje mimo mnogo pisav ne sme ustaviti okna: ostali vzorci pridejo v naslednji sliki
        let started = std::time::Instant::now();
        let mut rows = egui::ScrollArea::vertical().id_salt("seznam-pisav").auto_shrink([false, false]).drag_to_scroll(false);
        if open.scroll && !entries.contains(&open.cursor) {
            // izbrane pisave ni med prikazanimi: seznam se začne na vrhu
            rows = rows.vertical_scroll_offset(0.0);
            open.scroll = false;
        }
        rows.show(ui, |ui| {
            // prostor za drsnik
            ui.set_max_width(ui.available_width() - 10.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            let mut group = "";
            for e in &entries {
                if e.group != group {
                    group = e.group;
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(group).font(theme::bold(theme::BODY)).color(theme::ACCENT));
                }
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
                let label = ops::family_label(&e.family);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
                if open.scroll && *e == open.cursor {
                    // brez drsenja mimo vseh pisav
                    ui.scroll_to_rect_animation(rect, Some(egui::Align::Center), egui::style::ScrollAnimation::none());
                    open.scroll = false;
                }
                let star_rect = Rect::from_min_size(pos2(rect.right() - 32.0, rect.top() + 2.0), vec2(30.0, 30.0));
                let favourite = s.cfg.font_favorites.contains(&e.family);
                let id = ui.id().with(("zvezdica", e.group, &e.family));
                let star_resp = ui.interact(star_rect, id, Sense::click()).on_hover_text(if favourite { "Odstrani iz priljubljenih" } else { "Dodaj med priljubljene" });
                if star_resp.clicked() {
                    star = Some(e.family.clone());
                } else if resp.clicked() {
                    chosen = Some(e.clone());
                }
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                // vzorec se nariše šele, ko je vrstica vidna
                if !self.samples.contains_key(&e.family) && started.elapsed().as_millis() < 25 {
                    self.samples.insert(e.family.clone(), draw(ui.ctx(), &families, &e.family, &sample));
                }
                let tex = self.samples.get(&e.family);
                let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                let selected = e.family == current;
                if selected || resp.hovered() {
                    p.rect_filled(rect, 6.0, if selected { theme::ACCENT_SOFT } else { theme::PAGE_BG });
                }
                if *e == open.cursor {
                    p.rect_stroke(rect, 6.0, egui::Stroke::new(2.0_f32, theme::ACCENT), egui::StrokeKind::Inside);
                }
                p.text(rect.min + vec2(8.0, 4.0), egui::Align2::LEFT_TOP, &label, egui::FontId::proportional(theme::HINT), theme::MUTED.get());
                if let Some(tex) = tex {
                    let size = tex.size_vec2() / ppp;
                    let place = Rect::from_min_size(pos2((rect.left() + 4.0).round(), (rect.top() + 23.0).round()), size);
                    // vzorec je bel in dobi barvo besedila, zato se vidi v svetlem in temnem videzu
                    p.image(tex.id(), place, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), theme::TEXT.get());
                } else {
                    ui.ctx().request_repaint();
                }
                icons::paint(&p, star_rect.shrink(7.0), if favourite { Icon::StarFull } else { Icon::Star }, if favourite { theme::PRIMARY.get() } else { theme::MUTED.get() });
            }
            if entries.is_empty() {
                theme::notice(ui, theme::Tone::Info, "V tej skupini ni pisave, ki bi se ujemala z iskanjem.");
            }
            ui.add_space(8.0);
            import = ui.button("Uvozi pisavo...").on_hover_text("Doda eno ali več pisav iz datotek TTF ali OTF.").clicked();
        });

        let mut fonts_changed = false;
        if let Some(family) = star {
            s.cfg.toggle_favourite_font(&family);
        }
        if let Some(e) = chosen {
            Self::choose(open, s, ed, &families, &e.family);
            open.cursor = e;
        }
        if import {
            let dialog = rfd::FileDialog::new().set_title("Izberi pisave").add_filter("Pisave", &["ttf", "otf"]);
            for path in dialog.pick_files().unwrap_or_default() {
                match s.store.import_font(&path) {
                    Ok(info) => {
                        s.toast = Some(format!("Pisava »{}« je uvožena.", info.family));
                        Self::choose(open, s, ed, &fonts::families(), &info.family);
                        open.cursor = Entry { group: IMPORTED, family: info.family };
                        open.query.clear();
                        (open.scroll, fonts_changed) = (true, true);
                        self.samples.clear();
                    }
                    Err(e) => s.error = Some(e),
                }
            }
        }
        if let Some(pair) = pair {
            if let Some(mut t) = ed.template(s) {
                apply_pair(&mut t, open.layer, &families, pair);
                Self::show(open, s, ed, t);
                done = true;
            }
        }
        if cancel {
            self.cancel(s, ed);
        } else if done {
            self.accept(s, ed);
        }
        Some(fonts_changed)
    }
}

/// Vzorec besedila v dani družini, bel na prozornem.
fn draw(ctx: &egui::Context, families: &[FamilyInfo], family: &str, sample: &str) -> egui::TextureHandle {
    let (weight, italic) = families.iter().find(|f| f.name == family).and_then(|f| ops::nearest_face(&f.faces, 500, false)).unwrap_or((500, false));
    let m = text::metrics(family, weight, italic);
    let size = (SAMPLE_HEIGHT / (m.ascender + m.descender + 0.15)).min(25.0);
    let run = text::Run { text: sample.into(), family: family.into(), weight, italic, size, tracking: 0.0, color: "#FFFFFF".into(), xscale: 1.0 };
    let total = text::width(std::slice::from_ref(&run));
    // rob za zavihke pisanih pisav, ki segajo čez svojo širino
    let pad = 0.3 * size;
    let width = (total + 2.0 * pad).clamp(1.0, 600.0);
    let height = (m.ascender + m.descender + 0.15) * size;
    let base = (m.ascender + 0.07) * size;
    let body = text::place(&[run], total, |d| (total / 2.0 + pad + d, base, 0.0), None);
    let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width:.1}mm" height="{height:.1}mm" viewBox="0 0 {width:.1} {height:.1}">{body}</svg>"#);
    let image = match output::rasterize(&svg, ctx.pixels_per_point() as f64, false) {
        Ok(pm) => egui::ColorImage::from_rgba_premultiplied([pm.width() as usize, pm.height() as usize], pm.data()),
        Err(_) => egui::ColorImage::new([1, 1], Color32::TRANSPARENT),
    };
    ctx.load_texture(format!("pisava-{family}"), image, egui::TextureOptions::LINEAR)
}
