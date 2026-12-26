//! Okno "Slike": vgrajena knjižnica risb in uporabnikove slike (»Moje slike«) z iskanjem in
//! skupinami. Sličice riše ozadna nit, zato se okno odpre takoj. Izbrana slika se shrani med
//! uvožene slike, enako kot slika iz datoteke, zato jo dizajn obdrži, tudi če jo iz galerije odstraniš.
use super::{add, Editing, NewLayer, Tool};
use crate::app::session::Session;
use crate::app::theme;
use crate::clipart::{self, Category, Look, CLIPS, COLOURS};
use crate::config::Store;
use crate::my_pictures::{self, Added, OwnPicture};
use crate::{output, render};
use eframe::egui::{self, pos2, vec2, Align, Color32, ColorImage, Key, Rect, Sense, Stroke, StrokeKind, TextureHandle, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

/// Daljša stranica sličice v pikah.
const THUMB_PX: f32 = 240.0;
const CARD_W: f32 = 148.0;
/// Širša kartica, da sta pod njo gumba »Preimenuj« in »Odstrani«.
const OWN_CARD_W: f32 = 176.0;
const CARD_H: f32 = 174.0;
const GAP: f32 = 10.0;
/// Višina belega polja s sličico.
const PAPER_H: f32 = 116.0;
/// Višina gumbov pod mojo sliko.
const BUTTONS_H: f32 = 32.0;
/// Toliko sporočil o dodajanju se izpiše; ostala samo preštejemo.
const SHOWN_MESSAGES: usize = 3;
const ADD: &str = "+ Dodaj svojo sliko...";

#[derive(Clone, Copy, Default, PartialEq)]
enum Filter {
    #[default]
    All,
    Mine,
    Kind(Category),
}

/// Kaj kaže okno.
#[derive(Default)]
enum View {
    #[default]
    Grid,
    Rename { file: String, name: String, focus: bool },
    Remove(OwnPicture),
}

/// Ena kartica v mreži.
#[derive(Clone, Copy)]
enum Item {
    Own(usize),
    Clip(usize),
}

#[derive(Clone)]
enum Thumb {
    Asked,
    Ready(TextureHandle),
}

enum Draw {
    /// risba iz knjižnice, po želji v drugi barvi
    Clip(usize, Option<&'static str>),
    Own(Store, String),
}

/// Naročila ozadni niti in narisane sličice; nit konča, ko pošiljatelja ni več.
type Worker = (Sender<(String, Draw)>, Receiver<(String, ColorImage)>);

#[derive(Default)]
pub(crate) struct Gallery {
    open: bool,
    query: String,
    filter: Filter,
    /// slog vgrajenih risb (`None` = vsi)
    look: Option<Look>,
    /// barva enobarvnih risb (`None` = izvirna)
    colour: Option<&'static str>,
    view: View,
    /// iskalno polje naj ob odprtju dobi tipkovnico
    focus: bool,
    mine: Vec<OwnPicture>,
    /// izid zadnjega dodajanja ali napaka
    messages: Vec<(bool, String)>,
    thumbs: HashMap<String, Thumb>,
    worker: Option<Worker>,
}

/// Sličica risbe SVG; skozi isto čiščenje kot vsaka slika SVG.
fn draw_svg(data: &[u8]) -> Option<ColorImage> {
    let (svg, w, h) = render::clean_svg(data)?;
    let tree = output::parse(std::str::from_utf8(&svg).ok()?, 96.0).ok()?;
    let k = THUMB_PX / w.max(h) as f32;
    let (pw, ph) = ((w as f32 * k).round().max(1.0), (h as f32 * k).round().max(1.0));
    let mut pm = tiny_skia::Pixmap::new(pw as u32, ph as u32)?;
    let size = tree.size();
    resvg::render(&tree, tiny_skia::Transform::from_scale(pw / size.width(), ph / size.height()), &mut pm.as_mut());
    Some(color_image(&pm))
}

fn color_image(pm: &tiny_skia::Pixmap) -> ColorImage {
    ColorImage::from_rgba_premultiplied([pm.width() as usize, pm.height() as usize], pm.data())
}

fn draw(job: &Draw) -> Option<ColorImage> {
    match job {
        Draw::Clip(i, colour) => {
            let svg = CLIPS.get(*i)?.svg;
            match colour.and_then(|c| clipart::recolour(svg, c)) {
                Some(other) => draw_svg(&other),
                None => draw_svg(svg),
            }
        }
        Draw::Own(store, file) => {
            let bytes = my_pictures::load(store, file).ok()?;
            if file.ends_with(".svg") {
                draw_svg(&bytes)
            } else {
                my_pictures::preview(&bytes, THUMB_PX as u32).map(|pm| color_image(&pm))
            }
        }
    }
}

fn start_worker(ctx: egui::Context) -> Worker {
    let (ask, wanted) = channel::<(String, Draw)>();
    let (done, drawn) = channel();
    std::thread::spawn(move || {
        for (key, job) in wanted {
            let image = std::panic::catch_unwind(|| draw(&job)).ok().flatten();
            let image = image.unwrap_or_else(|| ColorImage::new([1, 1], Color32::TRANSPARENT));
            if done.send((key, image)).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
    (ask, drawn)
}

/// Ključ sličice moje slike (ne sme se ujemati z vgrajenimi).
fn own_key(file: &str) -> String {
    format!("moja/{file}")
}

/// Izbirnik datotek; `None`, ko uporabnik prekliče.
fn pick_files() -> Option<Vec<PathBuf>> {
    // fotoaparati pišejo končnice z velikimi črkami, izbirnik na Linuxu pa jih loči
    let ext = ["svg", "png", "jpg", "jpeg", "SVG", "PNG", "JPG", "JPEG"];
    rfd::FileDialog::new().set_title("Izberi slike za galerijo").add_filter("Slike (SVG, PNG, JPG)", &ext).pick_files()
}

impl Gallery {
    pub fn show_window(&mut self) {
        self.open = true;
        self.focus = true;
        self.query.clear();
        self.filter = Filter::All;
        self.look = None;
        self.colour = None;
        self.view = View::Grid;
        self.messages.clear();
    }

    fn receive(&mut self, ctx: &egui::Context) {
        let Some((_, drawn)) = &self.worker else { return };
        for (key, image) in drawn.try_iter() {
            let texture = ctx.load_texture(format!("galerija-{key}"), image, egui::TextureOptions::LINEAR);
            self.thumbs.insert(key, Thumb::Ready(texture));
        }
    }

    /// Sličica, če je že narisana; sicer jo naroči.
    fn thumb(&mut self, ctx: &egui::Context, key: String, job: impl FnOnce() -> Draw) -> Option<TextureHandle> {
        match self.thumbs.get(&key) {
            Some(Thumb::Ready(texture)) => return Some(texture.clone()),
            Some(Thumb::Asked) => {}
            None => {
                let (ask, _) = self.worker.get_or_insert_with(|| start_worker(ctx.clone()));
                if ask.send((key.clone(), job())).is_ok() {
                    self.thumbs.insert(key, Thumb::Asked);
                }
            }
        }
        None
    }

    fn found(&self) -> Vec<Item> {
        let own = || my_pictures::search(&self.mine, &self.query).into_iter().map(Item::Own);
        let clips = |k| clipart::search(&self.query, k, self.look).into_iter().map(Item::Clip);
        match self.filter {
            // uporabnikove slike nimajo sloga
            Filter::All if self.look.is_some() => clips(None).collect(),
            Filter::All => own().chain(clips(None)).collect(),
            Filter::Mine => own().collect(),
            Filter::Kind(k) => clips(Some(k)).collect(),
        }
    }

    /// Doda izbrane datoteke in pokaže »Moje slike«.
    fn add_files(&mut self, store: &Store, files: &[PathBuf]) {
        self.messages.clear();
        let mut kept = false;
        for path in files {
            let file: String = path.file_name().map(|n| n.to_string_lossy().chars().take(60).collect()).unwrap_or_default();
            match my_pictures::add(store, path) {
                Ok(Added::New(p)) => {
                    // datoteka z istim imenom je lahko prej pripadala odstranjeni sliki
                    self.thumbs.remove(&own_key(&p.file));
                    kept = true;
                }
                Ok(Added::Duplicate(p)) => {
                    kept = true;
                    self.messages.push((false, format!("»{file}« je že med mojimi slikami z imenom »{}«, zato ni dodana še enkrat.", p.name)));
                }
                Err(e) => self.messages.push((true, format!("»{file}« ni dodana. {e}"))),
            }
        }
        // napake najprej, da jih štetje ne skrije
        self.messages.sort_by_key(|m| !m.0);
        self.mine = my_pictures::list(store);
        if kept {
            self.filter = Filter::Mine;
            self.query.clear();
        }
    }

    fn card(&mut self, ui: &mut egui::Ui, name: &str, width: f32, key: String, job: impl FnOnce() -> Draw) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(vec2(width, CARD_H), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
        if !ui.is_rect_visible(rect) {
            return resp;
        }
        let radius = f32::from(theme::RADIUS);
        let lit = resp.hovered() || resp.has_focus();
        let stroke = if lit { Stroke::new(2.0_f32, theme::PRIMARY) } else { Stroke::new(1.0_f32, theme::BORDER) };
        ui.painter().rect(rect, radius, theme::CARD_BG, stroke, StrokeKind::Inside);
        // bel "papir" tudi v temnem videzu: črna risba mora ostati vidna; za belo barvo siv
        let paper = Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2(width - 16.0, PAPER_H));
        let white = if self.colour == Some("#ffffff") { Color32::from_gray(120) } else { Color32::WHITE };
        ui.painter().rect_filled(paper, f32::from(theme::RADIUS_SMALL), white);
        if let Some(texture) = self.thumb(ui.ctx(), key, job) {
            let room = paper.shrink(7.0);
            let size = texture.size_vec2();
            let size: Vec2 = size * (room.width() / size.x).min(room.height() / size.y);
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            ui.painter().image(texture.id(), Rect::from_center_size(room.center(), size), uv, Color32::WHITE);
        }
        let mut job = egui::text::LayoutJob::simple(name.to_string(), egui::FontId::proportional(theme::HINT), theme::TEXT.get(), width - 14.0);
        job.halign = Align::Center;
        job.wrap.max_rows = 2;
        let galley = ui.fonts(|f| f.layout_job(job));
        let middle = (paper.bottom() + rect.bottom()) / 2.0;
        ui.painter().galley(pos2(rect.center().x, middle - galley.size().y / 2.0), galley, theme::TEXT.get());
        resp
    }

    /// Mreža kartic. Vrne izbrano sliko.
    fn grid(&mut self, ui: &mut egui::Ui, store: &Store, found: &[Item]) -> Option<Item> {
        let mut chosen = None;
        let mut change = None;
        // v »Moje slike« imajo kartice gumbe
        let manage = self.filter == Filter::Mine;
        let (width, height) = if manage { (OWN_CARD_W, CARD_H + 4.0 + BUTTONS_H) } else { (CARD_W, CARD_H) };
        let columns = (((ui.available_width() - 14.0 + GAP) / (width + GAP)) as usize).max(1);
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        let salt = (self.query.clone(), self.filter == Filter::All, manage, self.look.map(Look::label));
        egui::ScrollArea::vertical().id_salt(salt).auto_shrink([false, false]).show_rows(ui, height, found.len().div_ceil(columns), |ui, rows| {
            for row in rows {
                ui.horizontal_top(|ui| {
                    for &item in found.iter().skip(row * columns).take(columns) {
                        match item {
                            Item::Clip(i) => {
                                let clip = &CLIPS[i];
                                let colour = self.colour;
                                let key = colour.map_or_else(|| clip.slug.to_string(), |c| format!("{}{c}", clip.slug));
                                let card = |ui: &mut egui::Ui| self.card(ui, clip.name, width, key, || Draw::Clip(i, colour));
                                if ui.push_id(clip.slug, card).inner.clicked() {
                                    chosen = Some(item);
                                }
                            }
                            Item::Own(i) => {
                                let own = self.mine[i].clone();
                                let key = own_key(&own.file);
                                ui.push_id(&key, |ui| {
                                    ui.vertical(|ui| {
                                        ui.set_width(width);
                                        ui.spacing_mut().item_spacing.y = 4.0;
                                        let job = || Draw::Own(store.clone(), own.file.clone());
                                        if self.card(ui, &own.name, width, key.clone(), job).clicked() {
                                            chosen = Some(item);
                                        }
                                        if manage {
                                            change = own_buttons(ui, &own).or(change.take());
                                        }
                                    });
                                });
                            }
                        }
                    }
                });
            }
        });
        if let Some(view) = change {
            self.view = view;
        }
        chosen
    }

    fn messages(&self, ui: &mut egui::Ui) {
        if self.messages.is_empty() {
            return;
        }
        let tone = if self.messages.iter().any(|m| m.0) { theme::Tone::Error } else { theme::Tone::Info };
        theme::notice_box(ui, tone, |ui| {
            for (_, text) in self.messages.iter().take(SHOWN_MESSAGES) {
                ui.add(egui::Label::new(egui::RichText::new(text).color(tone.ink())).wrap());
            }
            let more = self.messages.len().saturating_sub(SHOWN_MESSAGES);
            if more > 0 {
                ui.label(egui::RichText::new(format!("Še sporočil: {more}")).color(tone.ink()));
            }
        });
        ui.add_space(6.0);
    }

    /// Iskanje, skupine, slike in spodnja vrstica. Vrne izbrano sliko, `add` in `close`.
    fn browse(&mut self, ui: &mut egui::Ui, store: &Store, add: &mut bool, close: &mut bool) -> Option<Item> {
        let mut chosen = None;
        let search = theme::search(ui, &mut self.query, "Išči, npr. čebela, lipa ali okvir", f32::INFINITY);
        if std::mem::take(&mut self.focus) {
            search.request_focus();
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let mut picked = theme::choice(ui, &mut self.filter, Filter::All, "Vse").changed();
            picked |= theme::choice(ui, &mut self.filter, Filter::Mine, "Moje slike").changed();
            for c in Category::ALL {
                picked |= theme::choice(ui, &mut self.filter, Filter::Kind(c), c.label()).changed();
            }
            if picked {
                self.messages.clear();
            }
        });
        ui.add_space(4.0);
        let count = if self.filter == Filter::Mine { None } else { Some(self.found().len()) };
        if let Some(count) = count {
            self.look_row(ui, count);
        }
        ui.add_space(6.0);
        // višina glave (iskanje, skupine, slog) se spreminja s širino okna
        let head = ui.cursor().top() - search.rect.top();
        let top = ui.cursor().top();
        self.messages(ui);
        let used = ui.cursor().top() - top;
        let found = self.found();
        // Enter v iskalnem polju vzame prvi zadetek
        if search.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            chosen = found.first().copied();
        }
        let height = (ui.ctx().screen_rect().height() - 232.0 - head - used).clamp(CARD_H, 3.0 * CARD_H + 2.0 * GAP);
        ui.allocate_ui(vec2(ui.available_width(), height), |ui| {
            ui.set_min_size(ui.available_size());
            if !found.is_empty() {
                chosen = self.grid(ui, store, &found).or(chosen);
            } else if self.filter == Filter::Mine && self.mine.is_empty() {
                theme::empty_state(ui, "Tu še ni tvojih slik. Dodaj svoj znak, fotografijo ali risbo z računalnika in ostala bo tu za vse nalepke.");
                ui.add_space(8.0);
                *add |= ui.add(theme::primary_button(ADD)).clicked();
            } else {
                theme::empty_state(ui, "Nobena slika se ne ujema. Poskusi z drugo besedo ali izberi »Vse«.");
            }
        });
        ui.add_space(8.0);
        let empty = self.filter == Filter::Mine && self.mine.is_empty();
        theme::actions(ui, |ui| {
            // v prazni skupini je gumb že sredi okna
            if !empty {
                *add |= ui.add(theme::primary_button(ADD)).clicked();
            }
            *close = ui.add(theme::button("Zapri")).clicked();
            ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
                let hint = if self.filter == Filter::Mine {
                    "Klik na sliko jo doda na sredino nalepke."
                } else {
                    "Klik ali Enter doda sliko na sredino nalepke. Priložene slike so v javni lasti (CC0)."
                };
                ui.add(egui::Label::new(theme::muted(hint)).wrap());
            });
        });
        chosen
    }
}

impl Gallery {
    /// Vrstica s slogom, barvo enobarvnih risb in številom zadetkov.
    fn look_row(&mut self, ui: &mut egui::Ui, count: usize) {
        ui.horizontal_wrapped(|ui| {
            ui.label(theme::muted("Slog:"));
            theme::choice(ui, &mut self.look, None, "Vsi");
            for look in Look::ALL {
                theme::choice(ui, &mut self.look, Some(look), look.label());
            }
            ui.add_space(12.0);
            ui.label(theme::muted("Barva:")).on_hover_text("Velja za enobarvne risbe. Druge ostanejo, kot so.");
            swatch(ui, &mut self.colour, None, "Izvirna");
            for (name, colour) in COLOURS {
                swatch(ui, &mut self.colour, Some(colour), name);
            }
            ui.add_space(12.0);
            ui.label(theme::muted(&format!("Najdenih: {count}")));
        });
    }
}

/// Krožec z barvo; izvirna barva je narisana kot prečrtan krožec.
fn swatch(ui: &mut egui::Ui, current: &mut Option<&'static str>, value: Option<&'static str>, name: &str) {
    let (rect, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::RadioButton, true, name));
    let fill = value.and_then(|c| Color32::from_hex(c).ok()).unwrap_or(Color32::WHITE);
    ui.painter().circle(rect.center(), 8.0, fill, Stroke::new(1.0_f32, theme::BORDER));
    if value.is_none() {
        let d = vec2(5.5, -5.5);
        ui.painter().line_segment([rect.center() - d, rect.center() + d], Stroke::new(1.5_f32, Color32::from_gray(90)));
    }
    if *current == value {
        ui.painter().circle_stroke(rect.center(), 10.0, Stroke::new(2.0_f32, theme::PRIMARY));
    }
    if resp.on_hover_text(name).clicked() {
        *current = value;
    }
}

/// Gumba pod mojo sliko; vrne okno, ki naj se odpre.
fn own_buttons(ui: &mut egui::Ui, own: &OwnPicture) -> Option<View> {
    let mut view = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.spacing_mut().button_padding = vec2(6.0, 4.0);
        let size = vec2((OWN_CARD_W - 6.0) / 2.0, BUTTONS_H);
        let button = |text| egui::Button::new(egui::RichText::new(text).size(theme::HINT)).min_size(size);
        if ui.add(button("Preimenuj")).clicked() {
            view = Some(View::Rename { file: own.file.clone(), name: own.name.clone(), focus: true });
        }
        if ui.add(button("Odstrani")).clicked() {
            view = Some(View::Remove(own.clone()));
        }
    });
    view
}

/// Okno za novo ime. `true`, ko je uporabnik končal.
fn rename_window(ctx: &egui::Context, store: &Store, file: &str, name: &mut String, focus: &mut bool, error: &mut Vec<(bool, String)>) -> bool {
    let (mut save, mut cancel) = (false, false);
    let dismissed = theme::modal(ctx, "galerija-ime", "Preimenuj sliko", 480.0, |ui| {
        theme::field_label(ui, "Ime slike");
        let field = ui.add(theme::input(name, "npr. Naš znak"));
        if std::mem::take(focus) {
            field.request_focus();
        }
        save = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        for (_, text) in error.iter() {
            theme::notice(ui, theme::Tone::Error, text);
        }
        ui.add_space(10.0);
        theme::actions(ui, |ui| {
            save |= ui.add(theme::primary_button("Shrani ime")).clicked();
            cancel = ui.add(theme::button("Prekliči")).clicked();
        });
    });
    if save {
        match my_pictures::rename(store, file, name) {
            Ok(()) => return true,
            Err(e) => *error = vec![(true, e)],
        }
    }
    cancel || dismissed
}

/// Potrditev odstranitve. `Some(true)`: odstrani, `Some(false)`: prekliči.
fn remove_window(ctx: &egui::Context, own: &OwnPicture) -> Option<bool> {
    let mut answer = None;
    let dismissed = theme::modal(ctx, "galerija-odstrani", "Odstrani sliko", 480.0, |ui| {
        let question = format!("Odstranim sliko »{}« iz galerije?", own.name);
        ui.add(egui::Label::new(question).wrap());
        ui.add(egui::Label::new("Nalepke, ki jo že uporabljajo, jo obdržijo. Tudi izvirna datoteka na računalniku ostane.").wrap());
        ui.add_space(10.0);
        theme::actions(ui, |ui| {
            if ui.add(theme::danger_button("Odstrani iz galerije")).clicked() {
                answer = Some(true);
            }
            if ui.add(theme::button("Prekliči")).clicked() {
                answer = Some(false);
            }
        });
    });
    answer.or(dismissed.then_some(false))
}

/// Doda izbrano sliko na sredino nalepke kot eno spremembo.
fn insert(s: &mut Session, ed: &mut Editing, item: Item) {
    let Some(mut t) = ed.template(s) else { return };
    let added = match item {
        Item::Clip(i) => {
            let clip = &CLIPS[i];
            match ed.gallery.colour.and_then(|c| Some((c, clipart::recolour(clip.svg, c)?))) {
                // drugo ime, da ostane izvirna slika v drugih nalepkah taka, kot je
                Some((c, svg)) => s.store.add_image(&format!("{}-{}.svg", clip.slug, c.trim_start_matches('#')), &svg),
                None => s.store.add_image(&format!("{}.svg", clip.slug), clip.svg),
            }
        }
        Item::Own(i) => {
            let Some(own) = ed.gallery.mine.get(i) else { return };
            my_pictures::load(&s.store, &own.file).and_then(|bytes| s.store.add_image(&own.file, &bytes))
        }
    };
    let file = match added {
        Ok(file) => file,
        Err(e) => {
            s.error = Some(e);
            return;
        }
    };
    let aspect = render::image_aspect(&s.image_path(&file)).unwrap_or(1.0);
    let at = add::add_layer(&mut t, &NewLayer::Image { file, aspect });
    ed.commit(s, t, "Slika iz galerije", None);
    ed.selected = vec![at];
    ed.tool = Tool::Select;
    ed.view.preview = false;
}

pub(super) fn show(ctx: &egui::Context, s: &mut Session, ed: &mut Editing) {
    if !ed.gallery.open {
        return;
    }
    let g = &mut ed.gallery;
    g.receive(ctx);
    // seznam se prebere ob odprtju (`focus` je takrat še postavljen) in po vsaki spremembi
    if g.focus {
        g.mine = my_pictures::list(&s.store);
    }
    match std::mem::take(&mut g.view) {
        View::Grid => {}
        View::Rename { file, mut name, mut focus } => {
            if rename_window(ctx, &s.store, &file, &mut name, &mut focus, &mut g.messages) {
                g.messages.clear();
                g.mine = my_pictures::list(&s.store);
                // okno z mrežo se nariše šele naslednjič; brez tega bi se prvi klik izgubil
                ctx.request_repaint();
            } else {
                g.view = View::Rename { file, name, focus };
            }
            return;
        }
        View::Remove(own) => {
            match remove_window(ctx, &own) {
                Some(true) => {
                    g.messages.clear();
                    if let Err(e) = my_pictures::remove(&s.store, &own.file) {
                        g.messages.push((true, e));
                    }
                    g.thumbs.remove(&own_key(&own.file));
                    g.mine = my_pictures::list(&s.store);
                    ctx.request_repaint();
                }
                Some(false) => ctx.request_repaint(),
                None => g.view = View::Remove(own),
            }
            return;
        }
    }
    let width = (ctx.screen_rect().width() - 120.0).min(6.0 * (CARD_W + GAP) + 4.0);
    let (mut chosen, mut add, mut close) = (None, false, false);
    let dismissed = theme::modal(ctx, "galerija-slik", "Slike", width, |ui| {
        chosen = g.browse(ui, &s.store, &mut add, &mut close);
    });
    if add {
        if let Some(files) = pick_files().filter(|f| !f.is_empty()) {
            g.add_files(&s.store, &files);
        }
    } else if let Some(item) = chosen {
        g.open = false;
        insert(s, ed, item);
    } else if close || dismissed {
        g.open = false;
    }
}
