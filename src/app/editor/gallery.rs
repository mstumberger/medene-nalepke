//! Okno "Slike": vgrajena knjižnica risb z iskanjem in skupinami. Sličice riše ozadna nit,
//! zato se okno odpre takoj. Izbrana slika se shrani med uvožene slike, enako kot slika iz datoteke.
use super::{add, Editing, NewLayer, Tool};
use crate::app::session::Session;
use crate::app::theme;
use crate::clipart::{self, Category, Clip, CLIPS};
use crate::{output, render};
use eframe::egui::{self, pos2, vec2, Align, Color32, ColorImage, Key, Rect, Sense, Stroke, StrokeKind, TextureHandle, Vec2};
use std::sync::mpsc::{channel, Receiver, Sender};

/// Daljša stranica sličice v pikah.
const THUMB_PX: f32 = 240.0;
const CARD_W: f32 = 148.0;
const CARD_H: f32 = 174.0;
const GAP: f32 = 10.0;
/// Višina belega polja s sličico.
const PAPER_H: f32 = 116.0;

#[derive(Clone, Default)]
enum Thumb {
    #[default]
    Missing,
    Asked,
    Ready(TextureHandle),
}

#[derive(Default)]
pub(crate) struct Gallery {
    open: bool,
    query: String,
    category: Option<Category>,
    /// iskalno polje naj ob odprtju dobi tipkovnico
    focus: bool,
    thumbs: Vec<Thumb>,
    /// naročila ozadni niti in narisane sličice; nit konča, ko pošiljatelja ni več
    worker: Option<(Sender<usize>, Receiver<(usize, ColorImage)>)>,
}

/// Sličica slike iz knjižnice; skozi isto čiščenje kot vsaka slika SVG.
fn draw(clip: &Clip) -> Option<ColorImage> {
    let (svg, w, h) = render::clean_svg(clip.svg)?;
    let tree = output::parse(std::str::from_utf8(&svg).ok()?, 96.0).ok()?;
    let k = THUMB_PX / w.max(h) as f32;
    let (pw, ph) = ((w as f32 * k).round().max(1.0), (h as f32 * k).round().max(1.0));
    let mut pm = tiny_skia::Pixmap::new(pw as u32, ph as u32)?;
    let size = tree.size();
    resvg::render(&tree, tiny_skia::Transform::from_scale(pw / size.width(), ph / size.height()), &mut pm.as_mut());
    Some(ColorImage::from_rgba_premultiplied([pm.width() as usize, pm.height() as usize], pm.data()))
}

fn start_worker(ctx: egui::Context) -> (Sender<usize>, Receiver<(usize, ColorImage)>) {
    let (ask, wanted) = channel::<usize>();
    let (done, drawn) = channel();
    std::thread::spawn(move || {
        for i in wanted {
            let image = CLIPS.get(i).and_then(draw).unwrap_or_else(|| ColorImage::new([1, 1], Color32::TRANSPARENT));
            if done.send((i, image)).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
    (ask, drawn)
}

impl Gallery {
    pub fn show_window(&mut self) {
        self.open = true;
        self.focus = true;
        self.query.clear();
        self.category = None;
    }

    fn receive(&mut self, ctx: &egui::Context) {
        self.thumbs.resize(CLIPS.len(), Thumb::Missing);
        let Some((_, drawn)) = &self.worker else { return };
        for (i, image) in drawn.try_iter() {
            self.thumbs[i] = Thumb::Ready(ctx.load_texture(format!("galerija-{i}"), image, egui::TextureOptions::LINEAR));
        }
    }

    /// Sličica, če je že narisana; sicer jo naroči.
    fn thumb(&mut self, ctx: &egui::Context, i: usize) -> Option<TextureHandle> {
        match &self.thumbs[i] {
            Thumb::Ready(texture) => return Some(texture.clone()),
            Thumb::Asked => {}
            Thumb::Missing => {
                let (ask, _) = self.worker.get_or_insert_with(|| start_worker(ctx.clone()));
                if ask.send(i).is_ok() {
                    self.thumbs[i] = Thumb::Asked;
                }
            }
        }
        None
    }

    fn card(&mut self, ui: &mut egui::Ui, i: usize) -> egui::Response {
        let clip = &CLIPS[i];
        let (rect, resp) = ui.allocate_exact_size(vec2(CARD_W, CARD_H), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, clip.name));
        if !ui.is_rect_visible(rect) {
            return resp;
        }
        let radius = f32::from(theme::RADIUS);
        let lit = resp.hovered() || resp.has_focus();
        let stroke = if lit { Stroke::new(2.0_f32, theme::PRIMARY) } else { Stroke::new(1.0_f32, theme::BORDER) };
        ui.painter().rect(rect, radius, theme::CARD_BG, stroke, StrokeKind::Inside);
        // bel "papir" tudi v temnem videzu: črna risba mora ostati vidna
        let paper = Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2(CARD_W - 16.0, PAPER_H));
        ui.painter().rect_filled(paper, f32::from(theme::RADIUS_SMALL), Color32::WHITE);
        if let Some(texture) = self.thumb(ui.ctx(), i) {
            let room = paper.shrink(7.0);
            let size = texture.size_vec2();
            let size: Vec2 = size * (room.width() / size.x).min(room.height() / size.y);
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            ui.painter().image(texture.id(), Rect::from_center_size(room.center(), size), uv, Color32::WHITE);
        }
        let mut job = egui::text::LayoutJob::simple(clip.name.to_string(), egui::FontId::proportional(theme::HINT), theme::TEXT.get(), CARD_W - 14.0);
        job.halign = Align::Center;
        job.wrap.max_rows = 2;
        let galley = ui.fonts(|f| f.layout_job(job));
        let middle = (paper.bottom() + rect.bottom()) / 2.0;
        ui.painter().galley(pos2(rect.center().x, middle - galley.size().y / 2.0), galley, theme::TEXT.get());
        resp
    }

    /// Mreža kartic. Vrne izbrano sliko.
    fn grid(&mut self, ui: &mut egui::Ui, found: &[usize]) -> Option<usize> {
        let mut chosen = None;
        let columns = (((ui.available_width() - 14.0 + GAP) / (CARD_W + GAP)) as usize).max(1);
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        egui::ScrollArea::vertical().id_salt((&self.query, self.category.map(Category::label))).auto_shrink([false, false]).show_rows(
            ui,
            CARD_H,
            found.len().div_ceil(columns),
            |ui, rows| {
                for row in rows {
                    ui.horizontal(|ui| {
                        for &i in found.iter().skip(row * columns).take(columns) {
                            if ui.push_id(CLIPS[i].slug, |ui| self.card(ui, i)).inner.clicked() {
                                chosen = Some(i);
                            }
                        }
                    });
                }
            },
        );
        chosen
    }
}

/// Doda sliko iz knjižnice na sredino nalepke kot eno spremembo.
fn insert(s: &mut Session, ed: &mut Editing, clip: &Clip) {
    let Some(mut t) = ed.template(s) else { return };
    let file = match s.store.add_image(&format!("{}.svg", clip.slug), clip.svg) {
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
    let screen = ctx.screen_rect();
    let width = (screen.width() - 120.0).min(6.0 * (CARD_W + GAP) + 4.0);
    let mut chosen = None;
    let mut close = false;
    let dismissed = theme::modal(ctx, "galerija-slik", "Slike", width, |ui| {
        let search = theme::search(ui, &mut g.query, "Išči, npr. čebela, lipa ali okvir", f32::INFINITY);
        if std::mem::take(&mut g.focus) {
            search.request_focus();
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            theme::choice(ui, &mut g.category, None, "Vse");
            for c in Category::ALL {
                theme::choice(ui, &mut g.category, Some(c), c.label());
            }
        });
        ui.add_space(8.0);
        let found = clipart::search(&g.query, g.category);
        // Enter v iskalnem polju vzame prvi zadetek
        if search.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            chosen = found.first().copied();
        }
        let height = (screen.height() - 350.0).clamp(CARD_H, 3.0 * CARD_H + 2.0 * GAP);
        ui.allocate_ui(vec2(ui.available_width(), height), |ui| {
            ui.set_min_size(ui.available_size());
            if found.is_empty() {
                theme::empty_state(ui, "Nobena slika se ne ujema. Poskusi z drugo besedo ali izberi »Vse«.");
            } else {
                chosen = g.grid(ui, &found).or(chosen);
            }
        });
        ui.add_space(8.0);
        theme::actions(ui, |ui| {
            close = ui.add(theme::button("Zapri")).clicked();
            ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(theme::muted("Klik ali Enter doda sliko na sredino nalepke. Vse slike so v javni lasti (CC0).")).wrap());
            });
        });
    });
    if let Some(i) = chosen {
        g.open = false;
        insert(s, ed, &CLIPS[i]);
    } else if close || dismissed {
        g.open = false;
    }
}
