//! Platno: slika nalepke, povečava in premik pogleda, izbiranje in vlečenje plasti ter pomožne črte.
use super::ops::{self, Badge, Frame, Guide, Handle, Measure, PathEdit, Side};
use super::Editing;
use crate::app::session::Session;
use crate::app::theme;
use crate::model::Fields;
use crate::output;
use crate::reference;
use crate::render::{Geom, Rendered};
use crate::template::{Element, Template};
use eframe::egui::{self, pos2, vec2, Color32, CursorIcon, Key, PointerButton, Pos2, Rect, Sense, Shape, Stroke};
use std::time::{Duration, Instant};

/// Točk na mm pri 100 % (96 točk na palec).
const PT_PER_MM: f64 = 96.0 / 25.4;
pub const MIN_ZOOM: f64 = 0.2;
pub const MAX_ZOOM: f64 = 32.0;
/// Največja gostota slike nalepke in njena največja stranica.
const MAX_PX_PER_MM: f64 = 40.0;
const MAX_TEXTURE: f64 = 4096.0;
/// Med vlečenjem in tipkanjem se slika obnovi največ tako pogosto ...
const FAST_GAP: Duration = Duration::from_millis(30);
/// ... in naj ne stane več od tega (sicer manjša gostota).
const FAST_COST: f64 = 0.025;
/// Manjša slika ni bistveno hitrejša: pripravo dizajna je treba opraviti ne glede na velikost.
const FAST_PIXELS: f64 = 300_000.0;
/// Koliko po zadnji spremembi se nariše polna kakovost.
const SETTLE: Duration = Duration::from_millis(180);
const RULER: f32 = 20.0;
const HANDLE: f32 = 4.5;
const HANDLE_REACH: f32 = 9.0;
const ROTATE_GAP: f32 = 26.0;
/// Razdalja lepljenja v točkah na zaslonu.
const SNAP_PT: f64 = 6.0;

const GUIDE: Color32 = Color32::from_rgb(214, 0, 128);
const SAFE: Color32 = Color32::from_rgb(0, 130, 90);

/// Ključ v pomnilniku egui: polje, ki čaka na barvo s pipeto, in izbrana barva.
pub const PICK_TARGET: &str = "pipeta";
pub const PICKED: &str = "pipeta-barva";

/// Orodje na platnu.
#[derive(Default)]
pub(crate) enum Tool {
    #[default]
    Select,
    /// risanje novega lika
    Pen(PathEdit),
    /// urejanje točk lika `idx`; `node` = izbrana točka
    Nodes { idx: usize, node: Option<usize> },
    /// premikanje predloge za poravnavo `idx` z miško
    Reference(usize),
}

struct Drawn {
    template: Template,
    fields: Fields,
    rendered: Rendered,
    badges: Vec<(usize, Badge)>,
}

struct Texture {
    handle: egui::TextureHandle,
    rev: u64,
    density: f64,
    /// (preliv, predogled)
    look: (bool, bool),
}

#[derive(Clone, Copy)]
enum Part {
    Node(usize),
    Handle(usize, Side),
}

enum Drag {
    Pan,
    Move { origin: Template, start: (f64, f64), idxs: Vec<usize>, rect: Option<ops::Rect>, lines: (Vec<f64>, Vec<f64>) },
    Handle { origin: Template, start: (f64, f64), idx: usize, geom: Geom, handle: Handle },
    Rotate { origin: Template, idx: usize, centre: (f64, f64), offset_deg: f64 },
    /// izbiranje z okvirjem; prej izbrane plasti ostanejo
    Area { start: (f64, f64), keep: Vec<usize> },
    /// povečava ali zasuk več plasti hkrati
    Set { origin: Template, items: Vec<Option<Geom>>, idxs: Vec<usize>, bounds: ops::Rect, handle: Handle, start: (f64, f64) },
    /// vlečenje ročice nove točke peresa
    PenHandle(usize),
    Node { origin: Template, geom: Geom, path: PathEdit, part: Part },
}

pub struct Canvas {
    zoom: f64,
    /// točka nalepke (mm na strani) na sredini platna
    centre: (f64, f64),
    /// pogled se prilagaja oknu, dokler ga uporabnik ne spremeni
    fit: bool,
    drawn: Option<Drawn>,
    rev: u64,
    texture: Option<Texture>,
    /// izmerjen čas izrisa ene pike
    cost: f64,
    changed_at: Instant,
    raster_at: Instant,
    zoomed_at: Instant,
    drag: Option<Drag>,
    drag_no: u64,
    guides: Vec<Guide>,
    measures: Vec<Measure>,
    /// kazalec v mm na strani
    pub pointer: Option<(f64, f64)>,
    rect: Rect,
}

impl Canvas {
    pub fn new() -> Canvas {
        let now = Instant::now();
        Canvas {
            zoom: 1.0,
            centre: (0.0, 0.0),
            fit: true,
            drawn: None,
            rev: 0,
            texture: None,
            cost: 0.0,
            changed_at: now,
            raster_at: now,
            zoomed_at: now,
            drag: None,
            drag_no: 0,
            guides: Vec::new(),
            measures: Vec::new(),
            pointer: None,
            rect: Rect::NOTHING,
        }
    }

    pub fn zoom(&self) -> f64 {
        self.zoom
    }
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }
    /// Prilagodi pogled oknu.
    pub fn fit(&mut self) {
        self.fit = true;
    }
    /// Povečava okrog sredine platna.
    pub fn set_zoom(&mut self, zoom: f64) {
        self.zoom_about(zoom, self.rect.center());
    }
    /// Točka zaslona za točko na strani (mm).
    pub fn screen_of(&self, p: (f64, f64)) -> Pos2 {
        self.to_screen(p)
    }
    /// Naslednji izris naj znova prebere pisave in slike.
    pub fn invalidate(&mut self) {
        self.drawn = None;
    }

    fn zoom_about(&mut self, zoom: f64, at: Pos2) {
        let fixed = self.to_mm(at);
        self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        self.fit = false;
        self.zoomed_at = Instant::now();
        let now = self.to_mm(at);
        self.centre.0 += fixed.0 - now.0;
        self.centre.1 += fixed.1 - now.1;
    }

    /// točk na mm
    fn scale(&self) -> f64 {
        self.zoom * PT_PER_MM
    }
    fn to_screen(&self, p: (f64, f64)) -> Pos2 {
        let k = self.scale();
        self.rect.center() + vec2(((p.0 - self.centre.0) * k) as f32, ((p.1 - self.centre.1) * k) as f32)
    }
    fn to_mm(&self, p: Pos2) -> (f64, f64) {
        let d = p - self.rect.center();
        (self.centre.0 + d.x as f64 / self.scale(), self.centre.1 + d.y as f64 / self.scale())
    }

    /// Izriše dizajn, če se je od zadnjič spremenil, in vrne lege plasti ter opozorila.
    pub fn refresh(&mut self, s: &Session, t: &Template, fields: &Fields) -> &Rendered {
        let same = self.drawn.as_ref().is_some_and(|d| d.template == *t && d.fields == *fields);
        if !same {
            self.drawn = None;
            self.rev += 1;
            self.changed_at = Instant::now();
        }
        let drawn = self.drawn.get_or_insert_with(|| {
            let rendered = s.render_design(t, fields, "");
            let badges = ops::badges(t, &rendered.items, &fields.values());
            Drawn { rendered, badges, template: t.clone(), fields: fields.clone() }
        });
        &drawn.rendered
    }

    pub fn rendered(&self) -> Option<&Rendered> {
        self.drawn.as_ref().map(|d| &d.rendered)
    }

    fn items(&self) -> &[Option<Geom>] {
        self.drawn.as_ref().map_or(&[], |d| &d.rendered.items)
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, s: &mut Session, ed: &mut Editing, menu: impl FnOnce(&mut egui::Ui, &mut Session, &mut Editing)) {
        let full = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(full, Sense::click_and_drag());
        self.rect = if ed.view.rulers { Rect::from_min_max(full.min + vec2(RULER, RULER), full.max) } else { full };
        let Some(t) = ed.template(s) else { return };
        let (w, h) = ops::page_size(&t.shape);
        if self.fit {
            let room = self.rect.size() - vec2(36.0, 36.0);
            self.zoom = ((room.x as f64 / w).min(room.y as f64 / h) / PT_PER_MM).clamp(MIN_ZOOM, MAX_ZOOM);
            self.centre = (w / 2.0, h / 2.0);
        }
        self.navigate(ui, &resp, (w, h));
        self.pointer = resp.hover_pos().filter(|p| self.rect.contains(*p)).map(|p| self.to_mm(p));
        let picking = ui.data(|d| d.get_temp::<egui::Id>(egui::Id::new(PICK_TARGET)));
        match picking {
            Some(target) => self.pick(ui, &resp, target),
            None if ed.view.preview => self.pan_only(ui, &t, &resp),
            None => match ed.tool {
                Tool::Select => self.interact(ui, s, ed, &resp),
                Tool::Pen(_) => self.pen(ui, s, ed, &resp),
                Tool::Nodes { .. } => self.nodes(ui, s, ed, &resp),
                Tool::Reference(idx) => self.move_reference(ui, s, ed, &resp, idx),
            },
        }

        let Some(t) = ed.template(s) else { return };
        let fields = ed.fields(s);
        self.refresh(s, &t, &fields);
        self.rasterize(ui.ctx(), &s.store.assets_dir(), (ed.view.bleed && !ed.view.preview, ed.view.preview));
        self.paint(ui, &t, ed, full);
        if !matches!(ed.tool, Tool::Pen(_)) && !ed.view.preview {
            resp.context_menu(|ui| menu(ui, s, ed));
        }
    }

    // ---------- pogled ----------

    fn navigate(&mut self, ui: &egui::Ui, resp: &egui::Response, page: (f64, f64)) {
        if !resp.contains_pointer() {
            return;
        }
        let Some(at) = ui.input(|i| i.pointer.latest_pos()) else { return };
        let (mut zoom, mut pan) = (ui.input(|i| i.zoom_delta()) as f64, vec2(0.0, 0.0));
        ui.input(|i| {
            for e in &i.events {
                let egui::Event::MouseWheel { unit, delta, modifiers } = e else { continue };
                if modifiers.ctrl || modifiers.command {
                    continue; // že v zoom_delta
                }
                match unit {
                    // kolesce miške povečuje, s Shift premika vodoravno
                    egui::MouseWheelUnit::Line if modifiers.shift => pan.x += (delta.x + delta.y) * 40.0,
                    egui::MouseWheelUnit::Line => {
                        zoom *= (delta.y as f64 * 0.18).exp();
                        pan.x += delta.x * 40.0;
                    }
                    // sledilna ploščica: dva prsta premikata
                    egui::MouseWheelUnit::Point => pan += *delta,
                    egui::MouseWheelUnit::Page => pan += *delta * 300.0,
                }
            }
        });
        if zoom.is_finite() && (zoom - 1.0).abs() > 1e-6 {
            self.zoom_about(self.zoom * zoom, at);
        }
        if pan != vec2(0.0, 0.0) {
            self.pan(pan, page);
        }
    }

    fn pan(&mut self, by: egui::Vec2, page: (f64, f64)) {
        self.fit = false;
        let k = self.scale();
        // nalepka ne uide z zaslona
        self.centre.0 = (self.centre.0 - by.x as f64 / k).clamp(-page.0 * 0.5, page.0 * 1.5);
        self.centre.1 = (self.centre.1 - by.y as f64 / k).clamp(-page.1 * 0.5, page.1 * 1.5);
    }

    // ---------- miška ----------

    /// Ročaji edine izbrane, nezaklenjene plasti, v točkah zaslona.
    fn handles(&self, t: &Template, selected: &[usize]) -> Vec<(Handle, Pos2)> {
        let [idx] = selected else { return Vec::new() };
        let (Some(l), Some(Some(g))) = (t.elements.get(*idx), self.items().get(*idx)) else { return Vec::new() };
        if l.locked {
            return Vec::new();
        }
        let pad = HANDLE as f64 / self.scale();
        let mut list: Vec<(Handle, Pos2)> = ops::handles(&l.el, &t.shape, g, pad).into_iter().map(|(h, x, y)| (h, self.to_screen((x, y)))).collect();
        if let Geom::Box { cx, cy, w, h, rot_deg } = *g {
            let k = self.scale();
            // ročaji na sredini stranic le, če je zanje prostor
            let line = matches!(l.el, Element::LineShape { .. });
            // tudi drobno besedilo se da raztegniti
            let (wide, high) = if matches!(l.el, Element::Text(_)) { (16.0, 14.0) } else { (40.0, 30.0) };
            list.retain(|(hd, _)| match hd {
                Handle::N | Handle::S => w * k >= wide,
                Handle::E | Handle::W => line || h * k >= high,
                _ => true,
            });
            if ops::rotation(&l.el, &t.shape).is_some() {
                let (s, c) = rot_deg.to_radians().sin_cos();
                let up = h / 2.0 + ROTATE_GAP as f64 / k;
                list.push((Handle::Rotate, self.to_screen((cx + up * s, cy - up * c))));
            }
        }
        list
    }

    /// Okvir in ročaji nabora več nezaklenjenih plasti.
    fn set_handles(&self, t: &Template, selected: &[usize]) -> Option<(ops::Rect, Vec<(Handle, Pos2)>)> {
        if selected.len() < 2 {
            return None;
        }
        let free: Vec<usize> = selected.iter().copied().filter(|&i| t.elements.get(i).is_some_and(|l| !l.locked)).collect();
        let b = ops::set_bounds(self.items(), &free)?;
        let pad = HANDLE as f64 / self.scale() * 2.0;
        let (x0, y0, x1, y1) = (b.x0 - pad, b.y0 - pad, b.x1 + pad, b.y1 + pad);
        let mut list: Vec<(Handle, Pos2)> = [(Handle::NW, x0, y0), (Handle::NE, x1, y0), (Handle::SE, x1, y1), (Handle::SW, x0, y1)]
            .map(|(h, x, y)| (h, self.to_screen((x, y))))
            .to_vec();
        list.push((Handle::Rotate, self.to_screen((b.centre().0, y0 - ROTATE_GAP as f64 / self.scale()))));
        Some((b, list))
    }

    fn handle_at(&self, t: &Template, selected: &[usize], at: Pos2) -> Option<Handle> {
        let near = |p: &Pos2| p.distance(at);
        let list = self.set_handles(t, selected).map_or_else(|| self.handles(t, selected), |s| s.1);
        list.into_iter().filter(|(_, p)| near(p) <= HANDLE_REACH).min_by(|a, b| near(&a.1).total_cmp(&near(&b.1))).map(|(h, _)| h)
    }

    fn interact(&mut self, ui: &egui::Ui, s: &mut Session, ed: &mut Editing, resp: &egui::Response) {
        let Some(t) = ed.template(s) else { return };
        let (mods, space) = ui.input(|i| (i.modifiers, i.key_down(Key::Space)));
        let space = space && !ui.ctx().wants_keyboard_input();
        let add = mods.shift || mods.command;

        if resp.drag_started() {
            let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(resp.rect.center());
            if resp.drag_started_by(PointerButton::Middle) || (space && resp.drag_started_by(PointerButton::Primary)) {
                self.drag = Some(Drag::Pan);
            } else if resp.drag_started_by(PointerButton::Primary) {
                self.drag_no += 1;
                self.drag = self.begin(&t, ed, origin, add);
            }
        }
        if let Some(drag) = self.drag.take() {
            let at = ui.input(|i| i.pointer.latest_pos()).unwrap_or(resp.rect.center());
            if let Drag::Pan = drag {
                let page = ops::page_size(&t.shape);
                self.pan(ui.input(|i| i.pointer.delta()), page);
            } else {
                self.apply(s, ed, &drag, self.to_mm(at), mods);
            }
            if resp.dragged() && !resp.drag_stopped() {
                self.drag = Some(drag);
            } else {
                self.guides.clear();
            }
        } else if resp.clicked() || resp.secondary_clicked() {
            let hit = resp.interact_pointer_pos().and_then(|p| {
                let (x, y) = self.to_mm(p);
                ops::hit_test(self.items(), &t.elements, x, y)
            });
            match hit {
                Some(i) if resp.secondary_clicked() => {
                    if !ed.selected.contains(&i) {
                        ed.select(&t, i);
                    }
                }
                Some(i) if add => ed.toggle_unit(&t, i),
                Some(i) if resp.double_clicked() => {
                    // dvojni klik seže v skupino in odpre besedilo ali točke lika
                    ed.selected = vec![i];
                    match t.elements[i].el {
                        Element::Text(_) => ed.focus_text = true,
                        Element::Path { .. } if !t.elements[i].locked => ed.tool = Tool::Nodes { idx: i, node: None },
                        _ => {}
                    }
                }
                Some(i) => ed.select(&t, i),
                None if add || resp.secondary_clicked() => {}
                None => ed.selected.clear(),
            }
        }
        let cursor = match &self.drag {
            Some(Drag::Pan) => Some(CursorIcon::Grabbing),
            Some(Drag::Move { .. }) => Some(CursorIcon::Move),
            Some(Drag::Handle { handle, geom, .. }) => Some(handle_cursor(*handle, geom)),
            Some(Drag::Rotate { .. }) => Some(CursorIcon::Grabbing),
            Some(Drag::Area { .. }) => Some(CursorIcon::Crosshair),
            Some(Drag::Set { handle, .. }) => Some(if *handle == Handle::Rotate { CursorIcon::Grabbing } else { handle_cursor(*handle, &Geom::Whole) }),
            Some(Drag::PenHandle(_) | Drag::Node { .. }) => Some(CursorIcon::Grabbing),
            None if space && resp.hovered() => Some(CursorIcon::Grab),
            None => resp.hover_pos().and_then(|p| {
                if let Some(h) = self.handle_at(&t, &ed.selected, p) {
                    let g = if ed.selected.len() > 1 { Some(Geom::Whole) } else { ed.selected.first().and_then(|&i| *self.items().get(i)?) };
                    return Some(g.map_or(CursorIcon::Grab, |g| handle_cursor(h, &g)));
                }
                let (x, y) = self.to_mm(p);
                if ops::hits_any(self.items(), &t.elements, &ed.selected, x, y) {
                    return Some(CursorIcon::Move);
                }
                ops::hit_test(self.items(), &t.elements, x, y).map(|_| CursorIcon::PointingHand)
            }),
        };
        if let Some(c) = cursor {
            ui.ctx().set_cursor_icon(c);
        }
    }

    /// Kaj se začne z vlečenjem na tem mestu.
    fn begin(&mut self, t: &Template, ed: &mut Editing, origin: Pos2, add: bool) -> Option<Drag> {
        let start = self.to_mm(origin);
        if let Some(handle) = self.handle_at(t, &ed.selected, origin) {
            if ed.selected.len() > 1 {
                let (bounds, _) = self.set_handles(t, &ed.selected)?;
                return Some(Drag::Set { origin: t.clone(), items: self.items().to_vec(), idxs: ed.selected.clone(), bounds, handle, start });
            }
            let idx = *ed.selected.first()?;
            let geom = (*self.items().get(idx)?)?;
            let mut from = t.clone();
            if let (Handle::Rotate, Geom::Box { cx, cy, .. }) = (handle, geom) {
                let now = ops::rotation(&t.elements[idx].el, &t.shape)?;
                let pointer = (start.0 - cx).atan2(cy - start.1).to_degrees();
                return Some(Drag::Rotate { origin: from, idx, centre: (cx, cy), offset_deg: now - pointer });
            }
            // samodejno zoženo ali pomanjšano besedilo: vlečenje izhaja iz tega, kar uporabnik vidi
            if let (true, Some(d)) = (handle.sign() != (0.0, 0.0), &self.drawn) {
                ops::settle_text(&mut from, idx, &d.fields.values_for(t));
            }
            return Some(Drag::Handle { origin: from, start, idx, geom, handle });
        }
        if !ops::hits_any(self.items(), &t.elements, &ed.selected, start.0, start.1) {
            match ops::hit_test(self.items(), &t.elements, start.0, start.1) {
                Some(i) if add => ed.toggle_unit(t, i),
                Some(i) => ed.select(t, i),
                None => {
                    if !add {
                        ed.selected.clear();
                    }
                    return Some(Drag::Area { start, keep: ed.selected.clone() });
                }
            }
        }
        let idxs: Vec<usize> = ed.selected.iter().copied().filter(|&i| t.elements.get(i).is_some_and(|l| !l.locked)).collect();
        let boxes = idxs.iter().filter_map(|&i| match self.items().get(i) {
            Some(Some(g @ Geom::Box { .. })) => ops::geom_rect(g),
            _ => None,
        });
        let rect = boxes.reduce(ops::Rect::union);
        let lines = ops::guide_lines(t, self.items(), &idxs, ed.view.safe);
        Some(Drag::Move { origin: t.clone(), start, idxs, rect, lines })
    }

    /// Vedno iz stanja pred vlečenjem, da se napake zaokroževanja in lepljenja ne seštevajo.
    fn apply(&mut self, s: &mut Session, ed: &mut Editing, drag: &Drag, at: (f64, f64), mods: egui::Modifiers) {
        self.guides.clear();
        let key = Some(self.drag_no ^ 0x7072_656D_696B_0000);
        let tolerance = SNAP_PT / self.scale();
        let snapping = ed.view.snap && !mods.alt;
        match drag {
            Drag::Pan => {}
            Drag::Move { origin, start, idxs, rect, lines } => {
                let mut t = origin.clone();
                let (mut dx, mut dy) = (at.0 - start.0, at.1 - start.1);
                let arc = matches!(idxs.as_slice(), [i] if matches!(self.items().get(*i), Some(Some(Geom::Arc { .. }))));
                if mods.shift && !arc {
                    if dx.abs() > dy.abs() { dy = 0.0 } else { dx = 0.0 }
                }
                self.measures.clear();
                if let (Some(r), true) = (rect, snapping) {
                    let moved = ops::Rect { x0: r.x0 + dx, y0: r.y0 + dy, x1: r.x1 + dx, y1: r.y1 + dy };
                    let (sx, sy, guides) = ops::snap_rect(moved, &lines.0, &lines.1, tolerance);
                    // s Shift ostane druga os pri miru
                    let free = |d: f64, s: f64| if mods.shift && d == 0.0 { 0.0 } else { s };
                    (dx, dy) = (dx + free(dx, sx), dy + free(dy, sy));
                    self.guides = guides;
                    let moved = ops::Rect { x0: r.x0 + dx, y0: r.y0 + dy, x1: r.x1 + dx, y1: r.y1 + dy };
                    let others: Vec<ops::Rect> = self
                        .items()
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| !idxs.contains(i) && origin.elements.get(*i).is_some_and(|l| l.visible))
                        .filter_map(|(_, g)| g.filter(|g| matches!(g, Geom::Box { .. })).and_then(|g| ops::geom_rect(&g)))
                        .collect();
                    self.measures = ops::measures(moved, &others, ops::label_rect(&origin.shape, 0.0));
                }
                for &i in idxs {
                    ops::drag_layer(&mut t, i, *start, (start.0 + dx, start.1 + dy));
                }
                if let ([i], true, true) = (idxs.as_slice(), arc, snapping) {
                    self.guides = ops::snap_arc(&mut t, *i, tolerance);
                }
                ed.commit(s, t, "Premik", key);
            }
            Drag::Handle { origin, start, idx, geom, handle } => {
                let mut t = origin.clone();
                // slika in besedilo naj se na vogalu ne raztegneta, zato zanju velja obratno
                let keep = mods.shift != matches!(t.elements[*idx].el, Element::Image { .. } | Element::Text(_));
                let (mut dx, mut dy) = (at.0 - start.0, at.1 - start.1);
                if let (true, false, Geom::Box { rot_deg, .. }) = (snapping, keep, geom) {
                    if *rot_deg == 0.0 && !matches!(t.elements[*idx].el, Element::Text(_) | Element::LineShape { .. }) {
                        if let Some(r) = ops::geom_rect(geom) {
                            let (xs, ys) = ops::guide_lines(origin, self.items(), &[*idx], ed.view.safe);
                            (dx, dy, self.guides) = ops::snap_edges(r, *handle, (dx, dy), &xs, &ys, tolerance);
                        }
                    }
                }
                ops::resize_layer(&mut t, *idx, geom, *handle, dx, dy, keep);
                if handle.sign() != (0.0, 0.0) {
                    let values = ed.fields(s).values_for(&t);
                    ops::keep_text_size(&mut t, *idx, &values);
                }
                if snapping && matches!(handle, Handle::AngleStart | Handle::AngleEnd) {
                    self.guides = ops::snap_arc(&mut t, *idx, tolerance);
                }
                ed.commit(s, t, "Velikost", key);
            }
            Drag::Rotate { origin, idx, centre, offset_deg } => {
                let mut t = origin.clone();
                let deg = (at.0 - centre.0).atan2(centre.1 - at.1).to_degrees() + offset_deg;
                ops::rotate_layer(&mut t, *idx, Some(*centre), deg, mods.shift);
                ed.commit(s, t, "Zasuk", key);
            }
            Drag::Area { start, keep } => {
                let Some(t) = ed.template(s) else { return };
                let r = ops::Rect { x0: start.0, y0: start.1, x1: at.0, y1: at.1 };
                let mut sel = keep.clone();
                sel.extend(ops::inside_rect(self.items(), &t.elements, r));
                ed.selected = ops::expand_groups(&t, &sel);
            }
            Drag::Set { origin, items, idxs, bounds, handle, start } => {
                let mut t = origin.clone();
                let c = bounds.centre();
                let tr = if *handle == Handle::Rotate {
                    let angle = |p: (f64, f64)| (p.0 - c.0).atan2(c.1 - p.1).to_degrees();
                    let mut turn = ops::normal_deg(angle(at) - angle(*start));
                    if mods.shift {
                        turn = (turn / 15.0).round() * 15.0;
                    }
                    ops::Transform { pivot: c, scale: 1.0, rotate_deg: turn }
                } else {
                    let (sx, sy) = handle.sign();
                    let (w, h) = (bounds.x1 - bounds.x0, bounds.y1 - bounds.y0);
                    let pivot = (c.0 - sx * w / 2.0, c.1 - sy * h / 2.0);
                    let (gx, gy) = (sx * (at.0 - start.0), sy * (at.1 - start.1));
                    let scale = 1.0 + (gx * w + gy * h) / (w * w + h * h).max(1e-9);
                    ops::Transform { pivot, scale: scale.max(0.05), rotate_deg: 0.0 }
                };
                ops::transform_set(&mut t, items, idxs, tr);
                ed.commit(s, t, if *handle == Handle::Rotate { "Zasuk" } else { "Velikost" }, key);
            }
            Drag::PenHandle(i) => {
                if let Tool::Pen(path) = &mut ed.tool {
                    path.drag_out(*i, at);
                }
            }
            Drag::Node { origin, geom, path, part } => {
                let Tool::Nodes { idx, .. } = ed.tool else { return };
                let mut edit = path.clone();
                match *part {
                    Part::Node(i) => edit.move_node(i, at),
                    Part::Handle(i, side) => edit.move_handle(i, side, at, !mods.alt),
                }
                let mut t = origin.clone();
                ops::write_path(&mut t, idx, geom, &edit);
                ed.commit(s, t, "Točke lika", key);
            }
        }
    }

    // ---------- druga orodja ----------

    /// Vlečenje premakne izbrano predlogo; zaklenjena se ne premakne.
    fn move_reference(&mut self, ui: &egui::Ui, s: &mut Session, ed: &mut Editing, resp: &egui::Response, idx: usize) {
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Move);
        }
        if resp.drag_started() {
            self.drag_no += 1;
        }
        if !resp.dragged_by(PointerButton::Primary) {
            return;
        }
        let Some(mut t) = ed.template(s) else { return };
        let (from, to) = (self.to_mm(pos2(0.0, 0.0)), self.to_mm(pos2(0.0, 0.0) + resp.drag_delta()));
        if let Some(r) = t.references.get_mut(idx).filter(|r| !r.locked) {
            (r.x, r.y) = (r.x + to.0 - from.0, r.y + to.1 - from.1);
            ed.commit(s, t, "Premik predloge", Some(0x5245_4600 + self.drag_no as u64));
        }
    }

    fn pan_only(&mut self, ui: &egui::Ui, t: &Template, resp: &egui::Response) {
        self.drag = None;
        if resp.dragged() {
            self.pan(ui.input(|i| i.pointer.delta()), ops::page_size(&t.shape));
        }
    }

    /// Pipeta: klik na nalepko prebere barvo pod kazalcem.
    fn pick(&mut self, ui: &egui::Ui, resp: &egui::Response, target: egui::Id) {
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
        if !(resp.clicked() || resp.secondary_clicked()) {
            return;
        }
        let color = match (&self.drawn, resp.interact_pointer_pos(), resp.clicked()) {
            (Some(d), Some(p), true) => ops::color_at(&d.rendered, self.to_mm(p)),
            _ => None,
        };
        ui.data_mut(|d| {
            d.remove::<egui::Id>(egui::Id::new(PICK_TARGET));
            if let Some(c) = color {
                d.insert_temp(egui::Id::new(PICKED), (target, c));
            }
        });
        ui.ctx().request_repaint();
    }

    fn near(&self, p: (f64, f64), at: Pos2) -> bool {
        self.to_screen(p).distance(at) <= HANDLE_REACH
    }

    /// Klik doda točko, vlečenje ji da ročici; klik na prvo točko lik sklene, dvojni klik konča.
    fn pen(&mut self, ui: &egui::Ui, s: &mut Session, ed: &mut Editing, resp: &egui::Response) {
        let pan = ui.input(|i| i.pointer.middle_down() || i.key_down(Key::Space));
        if pan {
            if resp.dragged() {
                if let Some(t) = ed.template(s) {
                    self.pan(ui.input(|i| i.pointer.delta()), ops::page_size(&t.shape));
                }
            }
            return;
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
        let mut finish = None;
        if resp.drag_started_by(PointerButton::Primary) {
            if let (Tool::Pen(path), Some(at)) = (&mut ed.tool, ui.input(|i| i.pointer.press_origin())) {
                let i = path.add(self.to_mm(at));
                self.drag = Some(Drag::PenHandle(i));
            }
        }
        if let Some(drag @ Drag::PenHandle(_)) = self.drag.take() {
            if let Some(at) = ui.input(|i| i.pointer.latest_pos()) {
                self.apply(s, ed, &drag, self.to_mm(at), ui.input(|i| i.modifiers));
            }
            if resp.dragged() && !resp.drag_stopped() {
                self.drag = Some(drag);
            }
        } else if resp.double_clicked() && self.on_last_point(ed, resp) {
            // egui šteje dva hitra klika za dvojnega tudi na različnih mestih
            finish = Some(false);
        } else if resp.clicked() {
            if let (Tool::Pen(path), Some(at)) = (&mut ed.tool, resp.interact_pointer_pos()) {
                match path.nodes.first().map(|n| (n.x, n.y)) {
                    Some(first) if path.nodes.len() > 2 && self.near(first, at) => finish = Some(true),
                    _ => {
                        path.add(self.to_mm(at));
                    }
                }
            }
        }
        if let Some(closed) = finish {
            ed.finish_pen(s, closed);
        }
    }

    fn on_last_point(&self, ed: &Editing, resp: &egui::Response) -> bool {
        let Tool::Pen(path) = &ed.tool else { return false };
        path.nodes.last().zip(resp.interact_pointer_pos()).is_some_and(|(n, at)| self.near((n.x, n.y), at))
    }

    fn node_part(&self, path: &PathEdit, selected: Option<usize>, at: Pos2) -> Option<Part> {
        // ročici izbrane točke imata prednost
        if let Some((i, n)) = selected.and_then(|i| Some((i, path.nodes.get(i)?))) {
            for (side, h) in [(Side::Out, n.hout), (Side::In, n.hin)] {
                if h.is_some_and(|h| self.near((h[0], h[1]), at)) {
                    return Some(Part::Handle(i, side));
                }
            }
        }
        path.nodes.iter().position(|n| self.near((n.x, n.y), at)).map(Part::Node)
    }

    fn nodes(&mut self, ui: &egui::Ui, s: &mut Session, ed: &mut Editing, resp: &egui::Response) {
        let Some(t) = ed.template(s) else { return };
        let Tool::Nodes { idx, node } = ed.tool else { return };
        let found = self.items().get(idx).copied().flatten().and_then(|g| Some((g, ops::path_of(&t, idx, &g)?)));
        let Some((geom, path)) = found.filter(|_| !t.elements[idx].locked) else {
            ed.tool = Tool::Select;
            return;
        };
        if resp.drag_started() {
            let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(resp.rect.center());
            if resp.drag_started_by(PointerButton::Primary) && !ui.input(|i| i.key_down(Key::Space)) {
                if let Some(part) = self.node_part(&path, node, origin) {
                    let (Part::Node(i) | Part::Handle(i, _)) = part;
                    ed.tool = Tool::Nodes { idx, node: Some(i) };
                    self.drag_no += 1;
                    self.drag = Some(Drag::Node { origin: t.clone(), geom, path: path.clone(), part });
                }
            } else {
                self.drag = Some(Drag::Pan);
            }
        }
        if let Some(drag) = self.drag.take() {
            if let Drag::Pan = drag {
                self.pan(ui.input(|i| i.pointer.delta()), ops::page_size(&t.shape));
            } else if let Some(at) = ui.input(|i| i.pointer.latest_pos()) {
                self.apply(s, ed, &drag, self.to_mm(at), ui.input(|i| i.modifiers));
            }
            if resp.dragged() && !resp.drag_stopped() {
                self.drag = Some(drag);
            }
            return;
        }
        let Some(at) = resp.interact_pointer_pos().filter(|_| resp.clicked()) else { return };
        let mut edit = path.clone();
        let hit = self.node_part(&path, node, at);
        match hit {
            Some(Part::Node(i)) => {
                if resp.double_clicked() {
                    edit.toggle_smooth(i);
                }
                ed.tool = Tool::Nodes { idx, node: Some(i) };
            }
            Some(Part::Handle(..)) => {}
            None => {
                let on_line = edit.clone().insert_at(self.to_mm(at), HANDLE_REACH as f64 / self.scale()).is_some();
                if on_line && resp.double_clicked() {
                    let new = edit.insert_at(self.to_mm(at), HANDLE_REACH as f64 / self.scale());
                    ed.tool = Tool::Nodes { idx, node: new };
                } else if !on_line {
                    ed.tool = Tool::Select;
                }
            }
        }
        if edit != path {
            ed.edit(s, "Točke lika", |t| {
                ops::write_path(t, idx, &geom, &edit);
            });
        }
    }

    // ---------- slika ----------

    /// Obnovi sliko nalepke, kadar je zastarela ali premalo ostra.
    fn rasterize(&mut self, ctx: &egui::Context, assets: &std::path::Path, look: (bool, bool)) {
        let Some(d) = &self.drawn else { return };
        let (w, h) = (d.rendered.w.max(0.1), d.rendered.h.max(0.1));
        let needed = (self.scale() * ctx.pixels_per_point() as f64).min(MAX_PX_PER_MM).min(MAX_TEXTURE / w.max(h));
        let pixels = needed * needed * w * h;
        let busy = self.dragging() || self.changed_at.elapsed() < SETTLE;
        // prvi izris je vedno poln
        let fast = busy && self.texture.is_some();
        let density = if fast { needed * ((FAST_COST / self.cost.max(1e-12)).max(FAST_PIXELS) / pixels).sqrt().clamp(0.2, 1.0) } else { needed };
        if let Some(t) = &self.texture {
            let stale = t.rev != self.rev || t.look != look;
            if !stale {
                if t.density >= needed * 0.98 && t.density <= needed * 1.6 {
                    return;
                }
                // večja ostrina počaka na konec spreminjanja in povečevanja
                let wait = SETTLE.saturating_sub(self.changed_at.elapsed().min(self.zoomed_at.elapsed()));
                if self.dragging() || wait > Duration::ZERO {
                    ctx.request_repaint_after(wait.max(Duration::from_millis(20)));
                    return;
                }
            } else if fast {
                let wait = FAST_GAP.saturating_sub(self.raster_at.elapsed());
                if wait > Duration::ZERO {
                    ctx.request_repaint_after(wait);
                    return;
                }
            }
        }
        let started = Instant::now();
        // v predogledu po izrezu je videti samo izdelek, zato brez predlog
        let references = if look.1 { String::new() } else { reference::svg(&d.template.references, d.rendered.centred_size(), Some(assets)) };
        let image = match output::rasterize(&reference::label_preview(&d.rendered, &references, !look.0), density, false) {
            Ok(pm) => egui::ColorImage::from_rgba_premultiplied([pm.width() as usize, pm.height() as usize], pm.data()),
            Err(_) => egui::ColorImage::new([1, 1], Color32::TRANSPARENT),
        };
        self.cost = started.elapsed().as_secs_f64() / (image.pixels.len() as f64).max(1.0);
        self.raster_at = Instant::now();
        match &mut self.texture {
            Some(t) => {
                t.handle.set(image, egui::TextureOptions::LINEAR);
                (t.rev, t.density, t.look) = (self.rev, density, look);
            }
            None => {
                let handle = ctx.load_texture("urejevalnik", image, egui::TextureOptions::LINEAR);
                self.texture = Some(Texture { handle, rev: self.rev, density, look });
            }
        }
        if density < needed * 0.98 {
            ctx.request_repaint_after(SETTLE);
        }
    }

    // ---------- risanje ----------

    fn path(&self, points: &[(f64, f64)]) -> Vec<Pos2> {
        points.iter().map(|p| self.to_screen(*p)).collect()
    }

    fn paint(&self, ui: &egui::Ui, t: &Template, ed: &Editing, full: Rect) {
        let all = ui.painter_at(full);
        all.rect_filled(full, 0.0, theme::CANVAS_BG);
        let p = ui.painter_at(self.rect);
        let (w, h) = ops::page_size(&t.shape);
        let page = Rect::from_two_pos(self.to_screen((0.0, 0.0)), self.to_screen((w, h)));
        if let Some(tex) = &self.texture {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            p.image(tex.handle.id(), page, uv, Color32::WHITE);
        }
        let origin = Frame::new(&t.shape).centre();
        if ed.view.preview {
            // samo to, kar ostane po izrezu
            if ed.view.rulers {
                self.rulers(&all, full, origin);
            }
            return;
        }
        if ed.view.tint {
            self.tint(&p, t);
        }
        if ed.view.grid {
            self.grid(&p.with_clip_rect(page.intersect(self.rect)), origin, (w, h));
        }
        let closed = |mut v: Vec<Pos2>| {
            v.extend(v.first().copied());
            v
        };
        let cut = closed(self.path(&ops::outline(&t.shape, 0.0)));
        if ed.view.bleed && t.shape.is_centred() {
            let bleed = closed(self.path(&bleed_outline(t)));
            p.extend(Shape::dashed_line(&bleed, Stroke::new(1.0_f32, Color32::from_gray(110)), 5.0, 4.0));
        }
        p.add(Shape::line(cut.clone(), Stroke::new(2.5_f32, Color32::from_white_alpha(150))));
        p.add(Shape::line(cut, Stroke::new(1.0_f32, Color32::from_gray(40))));
        if ed.view.safe {
            let safe = closed(self.path(&ops::outline(&t.shape, ops::SAFE_MM)));
            p.extend(Shape::dashed_line(&safe, Stroke::new(1.0_f32, SAFE), 6.0, 5.0));
        }

        match &ed.tool {
            Tool::Select => self.paint_selection(&p, t, ed),
            Tool::Reference(_) => {}
            Tool::Pen(path) => self.paint_path(&p, path, None),
            Tool::Nodes { idx, node } => {
                if let Some(Some(g)) = self.items().get(*idx) {
                    if let Some(path) = ops::path_of(t, *idx, g) {
                        self.paint_path(&p, &path, *node);
                    }
                }
            }
        }
        self.paint_badges(ui, &p);
        for g in &self.guides {
            let line = Stroke::new(1.0_f32, GUIDE);
            match *g {
                Guide::V(x) => p.vline(self.to_screen((x, 0.0)).x, self.rect.y_range(), line),
                Guide::H(y) => p.hline(self.rect.x_range(), self.to_screen((0.0, y)).y, line),
            };
        }
        if matches!(self.drag, Some(Drag::Move { .. })) {
            for m in &self.measures {
                let (a, b) = (self.to_screen(m.from), self.to_screen(m.to));
                if a.distance(b) < 12.0 {
                    continue;
                }
                p.line_segment([a, b], Stroke::new(1.0_f32, GUIDE));
                let text = format!("{} mm", super::props::decimal(m.mm, 1));
                let galley = p.layout_no_wrap(text, egui::FontId::proportional(12.0), Color32::WHITE);
                let place = Rect::from_center_size(a + (b - a) / 2.0, galley.size() + vec2(8.0, 2.0));
                p.rect_filled(place, 3.0, GUIDE);
                p.galley(place.min + vec2(4.0, 1.0), galley, Color32::WHITE);
            }
        }
        if let (Some(Drag::Area { start, .. }), Some(at)) = (&self.drag, ui.input(|i| i.pointer.latest_pos())) {
            let r = Rect::from_two_pos(self.to_screen(*start), at);
            p.rect(r, 0.0, theme::SELECT.get().gamma_multiply(0.12), Stroke::new(1.0_f32, theme::SELECT), egui::StrokeKind::Middle);
        }
        if ed.view.rulers {
            self.rulers(&all, full, origin);
        }
    }

    fn paint_selection(&self, p: &egui::Painter, t: &Template, ed: &Editing) {
        if self.drag.is_none() {
            if let Some((x, y)) = self.pointer {
                if let Some(i) = ops::hit_test(self.items(), &t.elements, x, y).filter(|i| !ed.selected.contains(i)) {
                    self.selection(p, i, Stroke::new(1.0_f32, theme::SELECT));
                }
            }
        }
        for &i in &ed.selected {
            let locked = t.elements.get(i).is_some_and(|l| l.locked);
            let color = if locked { theme::MUTED } else { theme::SELECT };
            self.selection(p, i, Stroke::new(1.5_f32, color));
        }
        if matches!(self.drag, Some(Drag::Move { .. } | Drag::Area { .. })) {
            return;
        }
        match self.set_handles(t, &ed.selected) {
            Some((b, handles)) => {
                let pad = HANDLE as f64 / self.scale() * 2.0;
                let r = Rect::from_two_pos(self.to_screen((b.x0 - pad, b.y0 - pad)), self.to_screen((b.x1 + pad, b.y1 + pad)));
                let edge = Stroke::new(1.5_f32, theme::SELECT);
                p.extend(Shape::dashed_line(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()], edge, 5.0, 4.0));
                for (h, pos) in handles {
                    if h == Handle::Rotate {
                        p.line_segment([pos, pos2(pos.x, r.top())], edge);
                        p.circle(pos, HANDLE + 0.5, Color32::WHITE, edge);
                    } else {
                        p.rect(Rect::from_center_size(pos, vec2(HANDLE, HANDLE) * 2.0), 1.0, Color32::WHITE, edge, egui::StrokeKind::Middle);
                    }
                }
            }
            None => self.paint_handles(p, t, &ed.selected),
        }
    }

    fn paint_path(&self, p: &egui::Painter, path: &PathEdit, selected: Option<usize>) {
        let line = Stroke::new(1.5_f32, theme::SELECT);
        // prejšnji obrisi sestavljenega lika se narišejo vsak posebej
        let mut parts: Vec<PathEdit> = path.nodes.chunk_by(|_, b| !b.start).map(|c| PathEdit { nodes: c.to_vec(), closed: path.closed }).collect();
        let tail = parts.pop().unwrap_or_default();
        for part in &parts {
            let mut pts = self.path(&part.flatten());
            pts.extend(pts.first().copied().filter(|_| path.closed));
            p.add(Shape::line(pts, line));
        }
        let mut pts = self.path(&tail.flatten());
        if let (Some(&first), Some(last)) = (pts.first(), pts.last().copied()) {
            // nedokončana črta peresa sledi kazalcu
            match (self.drag.is_none() && !path.closed && selected.is_none(), self.pointer) {
                (true, Some(at)) => p.extend(Shape::dashed_line(&[last, self.to_screen(at)], line, 4.0, 4.0)),
                _ if path.closed && last != first => pts.push(first),
                _ => {}
            }
        }
        p.add(Shape::line(pts.clone(), Stroke::new(3.5_f32, Color32::from_white_alpha(170))));
        p.add(Shape::line(pts, line));
        for (i, n) in path.nodes.iter().enumerate() {
            let at = self.to_screen((n.x, n.y));
            if selected == Some(i) {
                for h in [n.hin, n.hout].into_iter().flatten() {
                    let h = self.to_screen((h[0], h[1]));
                    p.line_segment([at, h], Stroke::new(1.0_f32, theme::SELECT));
                    p.circle(h, HANDLE, Color32::WHITE, line);
                }
            }
            let fill = if selected == Some(i) { theme::SELECT.get() } else { Color32::WHITE };
            p.rect(Rect::from_center_size(at, vec2(HANDLE, HANDLE) * 2.0), 1.0, fill, line, egui::StrokeKind::Middle);
        }
    }

    /// Preliv rdeče, pas med rezom in varnim robom zeleno.
    fn tint(&self, p: &egui::Painter, t: &Template) {
        let cut = ops::outline(&t.shape, 0.0);
        let band = |outer: &[(f64, f64)], inner: &[(f64, f64)], color: Color32| {
            if outer.len() != inner.len() || outer.len() < 3 {
                return;
            }
            let mut mesh = egui::Mesh::default();
            for (a, b) in outer.iter().zip(inner) {
                mesh.colored_vertex(self.to_screen(*a), color);
                mesh.colored_vertex(self.to_screen(*b), color);
            }
            let n = outer.len() as u32;
            for i in 0..n {
                let (a, b) = (2 * i, 2 * ((i + 1) % n));
                mesh.add_triangle(a, a + 1, b);
                mesh.add_triangle(b, a + 1, b + 1);
            }
            p.add(Shape::mesh(mesh));
        };
        if t.shape.is_centred() {
            band(&bleed_outline(t), &cut, Color32::from_rgba_unmultiplied(220, 40, 40, 60));
        }
        band(&cut, &ops::outline(&t.shape, ops::SAFE_MM), Color32::from_rgba_unmultiplied(0, 150, 90, 45));
    }

    /// Opozorilne značke v desnem zgornjem kotu plasti.
    fn paint_badges(&self, ui: &egui::Ui, p: &egui::Painter) {
        let Some(d) = &self.drawn else { return };
        for &(i, badge) in &d.badges {
            let Some(r) = d.rendered.items.get(i).copied().flatten().and_then(|g| ops::geom_rect(&g)) else { continue };
            let at = self.to_screen((r.x1, r.y0));
            p.circle(at, 8.0, theme::ORANGE.of(false), Stroke::new(1.5_f32, Color32::WHITE));
            p.text(at, egui::Align2::CENTER_CENTER, "!", theme::bold(13.0), Color32::WHITE);
            if ui.input(|i| i.pointer.hover_pos()).is_some_and(|h| h.distance(at) <= 10.0) {
                let text = match badge {
                    Badge::SmallText(mm) => format!("Črke so velike le {} mm in jih bo težko prebrati.", super::props::decimal(mm, 2)),
                    Badge::Outside => "Sega čez rob nalepke.".to_string(),
                };
                egui::show_tooltip_at_pointer(ui.ctx(), ui.layer_id(), egui::Id::new("znacka"), |ui| ui.label(text));
            }
        }
    }

    fn selection(&self, p: &egui::Painter, idx: usize, stroke: Stroke) {
        if let Some(Some(g)) = self.items().get(idx) {
            let pts = self.path(&ops::geom_outline(g, HANDLE as f64 / self.scale()));
            if !pts.is_empty() {
                p.add(Shape::closed_line(pts.clone(), Stroke::new(stroke.width + 2.0, Color32::from_white_alpha(140))));
                p.add(Shape::closed_line(pts, stroke));
            }
        }
    }

    fn paint_handles(&self, p: &egui::Painter, t: &Template, selected: &[usize]) {
        let handles = self.handles(t, selected);
        let edge = Stroke::new(1.5_f32, theme::SELECT);
        let at = |h: Handle| handles.iter().find(|x| x.0 == h).map(|x| x.1);
        // krog, po katerem teče besedilo
        if let (Some(c), Some(Some(Geom::Arc { r, .. }))) = (at(Handle::Centre), selected.first().and_then(|&i| self.items().get(i))) {
            p.circle_stroke(c, (r * self.scale()) as f32, Stroke::new(1.0_f32, theme::SELECT.get().gamma_multiply(0.45)));
        }
        if let (Some(r), Some(Some(Geom::Box { cx, cy, .. }))) = (at(Handle::Rotate), selected.first().and_then(|&i| self.items().get(i))) {
            let c = self.to_screen((*cx, *cy));
            let dir = (c - r).normalized();
            p.line_segment([r, r + dir * (ROTATE_GAP - HANDLE)], edge);
        }
        for (h, pos) in &handles {
            match h {
                Handle::Rotate | Handle::AngleStart | Handle::AngleEnd => {
                    p.circle(*pos, HANDLE + 0.5, Color32::WHITE, edge);
                }
                Handle::Centre => {
                    for d in [vec2(7.0, 0.0), vec2(0.0, 7.0)] {
                        p.line_segment([*pos - d, *pos + d], Stroke::new(3.5_f32, Color32::from_white_alpha(170)));
                        p.line_segment([*pos - d, *pos + d], edge);
                    }
                }
                Handle::Radius => {
                    let d = HANDLE + 1.5;
                    let pts = vec![*pos + vec2(0.0, -d), *pos + vec2(d, 0.0), *pos + vec2(0.0, d), *pos + vec2(-d, 0.0)];
                    p.add(Shape::convex_polygon(pts, Color32::WHITE, edge));
                }
                _ => {
                    let r = Rect::from_center_size(*pos, vec2(HANDLE, HANDLE) * 2.0);
                    p.rect(r, 1.0, Color32::WHITE, edge, egui::StrokeKind::Middle);
                }
            }
        }
    }

    fn grid(&self, p: &egui::Painter, origin: (f64, f64), page: (f64, f64)) {
        let k = self.scale();
        let steps: &[(f64, u8)] = if k >= 6.0 { &[(1.0, 45), (5.0, 110)] } else { &[(5.0, 90)] };
        for &(step, alpha) in steps {
            let stroke = Stroke::new(1.0_f32, Color32::from_black_alpha(alpha));
            for i in (-(origin.0 / step).floor() as i32)..=((page.0 - origin.0) / step).floor() as i32 {
                p.vline(self.to_screen((origin.0 + i as f64 * step, 0.0)).x, p.clip_rect().y_range(), stroke);
            }
            for i in (-(origin.1 / step).floor() as i32)..=((page.1 - origin.1) / step).floor() as i32 {
                p.hline(p.clip_rect().x_range(), self.to_screen((0.0, origin.1 + i as f64 * step)).y, stroke);
            }
        }
    }

    /// Ravnili v mm; ničla je na sredini nalepke.
    fn rulers(&self, p: &egui::Painter, full: Rect, origin: (f64, f64)) {
        let k = self.scale();
        let top = Rect::from_min_max(full.min, pos2(full.right(), full.top() + RULER));
        let left = Rect::from_min_max(full.min, pos2(full.left() + RULER, full.bottom()));
        p.rect_filled(top, 0.0, theme::CARD_BG);
        p.rect_filled(left, 0.0, theme::CARD_BG);
        let line = Stroke::new(1.0_f32, theme::BORDER);
        p.hline(full.x_range(), top.bottom(), line);
        p.vline(left.right(), full.y_range(), line);
        // razmik številk vsaj 45 točk
        let major = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0].into_iter().find(|m| m * k >= 45.0).unwrap_or(200.0);
        let minor = major / if major == 2.0 || major == 20.0 { 4.0 } else { 5.0 };
        let tick = Stroke::new(1.0_f32, theme::MUTED);
        let font = egui::FontId::proportional(11.0);
        let (a, b) = (self.to_mm(self.rect.min), self.to_mm(self.rect.max));
        let numbers = p.with_clip_rect(Rect::from_min_max(pos2(left.right(), full.top()), top.max));
        for i in ((a.0 - origin.0) / minor).floor() as i64..=((b.0 - origin.0) / minor).ceil() as i64 {
            let v = i as f64 * minor;
            let x = self.to_screen((origin.0 + v, 0.0)).x;
            let big = (v / major - (v / major).round()).abs() < 1e-6;
            numbers.vline(x, top.bottom() - if big { RULER } else { 5.0 }..=top.bottom(), tick);
            if big {
                numbers.text(pos2(x + 2.0, top.top()), egui::Align2::LEFT_TOP, format!("{v:.0}"), font.clone(), theme::MUTED.get());
            }
        }
        let numbers = p.with_clip_rect(Rect::from_min_max(pos2(full.left(), top.bottom()), left.max));
        for i in ((a.1 - origin.1) / minor).floor() as i64..=((b.1 - origin.1) / minor).ceil() as i64 {
            let v = i as f64 * minor;
            let y = self.to_screen((0.0, origin.1 + v)).y;
            let big = (v / major - (v / major).round()).abs() < 1e-6;
            numbers.hline(left.right() - if big { RULER } else { 5.0 }..=left.right(), y, tick);
            if big {
                numbers.text(pos2(left.left() + 1.0, y + 1.0), egui::Align2::LEFT_TOP, format!("{v:.0}"), font.clone(), theme::MUTED.get());
            }
        }
        // kje je kazalec
        if let Some(m) = self.pointer {
            let s = self.to_screen(m);
            p.vline(s.x, top.y_range(), Stroke::new(1.0_f32, GUIDE));
            p.hline(left.x_range(), s.y, Stroke::new(1.0_f32, GUIDE));
        }
        p.rect_filled(Rect::from_min_size(full.min, vec2(RULER, RULER)), 0.0, theme::CARD_BG);
    }
}

/// Rob preliva. Pri pravokotni nalepki brez zaobljenih vogalov je oster, kot ga nariše izris.
fn bleed_outline(t: &Template) -> Vec<(f64, f64)> {
    use crate::template::Shape::{Amphora, Ellipse, Jar, Rect as Square, Round};
    match t.shape.sanitized() {
        Round { bleed, .. } | Square { bleed, .. } | Ellipse { bleed, .. } | Jar { bleed, .. } => ops::outline(&t.shape, -bleed),
        Amphora { .. } => Vec::new(),
    }
}

fn handle_cursor(h: Handle, g: &Geom) -> CursorIcon {
    let base = match h {
        Handle::Rotate => return CursorIcon::Grab,
        Handle::Centre => return CursorIcon::Move,
        Handle::AngleStart | Handle::AngleEnd => return CursorIcon::Grab,
        Handle::Radius => match *g {
            Geom::Arc { a0, a1, .. } => ((a0 + a1) / 2.0).to_degrees(),
            _ => 0.0,
        },
        _ => {
            let (sx, sy) = h.sign();
            let turn = match *g {
                Geom::Box { rot_deg, .. } => rot_deg,
                Geom::Arc { a0, a1, .. } => (if sx < 0.0 { a0 } else { a1 }).to_degrees(),
                Geom::Whole => 0.0,
            };
            sx.atan2(-sy).to_degrees() + turn
        }
    };
    // osem smeri, nasprotni sta enaki
    match (base / 45.0).round().rem_euclid(4.0) as i32 {
        0 => CursorIcon::ResizeVertical,
        1 => CursorIcon::ResizeNeSw,
        2 => CursorIcon::ResizeHorizontal,
        _ => CursorIcon::ResizeNwSe,
    }
}
