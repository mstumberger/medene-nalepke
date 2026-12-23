//! Razstavljanje drevesa usvg na plasti: liki (barva, obroba, preliv), slike in, kjer tega ne
//! znamo (maske, filtri, mešanje, izrezi, vzorci), slika celega poddrevesa pri 600 dpi.
use crate::config::Store;
use crate::render;
use crate::template::{normalize_nodes, Element, Gradient, GradientKind, Layer, Node as Point, Stop, Style, MAX_NODES};
use std::f64::consts::PI;
use usvg::tiny_skia_path::{PathSegment, Transform};
use usvg::{Group, Node, Paint};

/// Največ plasti; nad tem je urejanje neuporabno.
const MAX_LAYERS: usize = 400;
const MAX_SUBPATHS: usize = 5000;
const DPI: f64 = 600.0;
/// Največ pik ene slike in vseh skupaj.
const MAX_PICTURE_PX: f64 = 25e6;
const MAX_TOTAL_PX: f64 = 100e6;
const MAX_SIDE_PX: f64 = 8000.0;

pub enum Failure {
    /// preveč delov za plasti
    TooMany,
    Message(String),
}

#[derive(Default)]
struct Notes {
    effects: usize,
    complex: usize,
    strokes: usize,
    lost: usize,
    blends: usize,
}

struct Walk<'a> {
    store: &'a Store,
    name: &'a str,
    /// mm na enoto risbe
    mm: f64,
    /// sredina risalne površine v enotah risbe
    centre: (f64, f64),
    layers: Vec<Layer>,
    notes: Notes,
    pixels: f64,
    group: u32,
    /// preoblikovanje od otrok trenutne skupine do risbe, sestavljeno kot pri izrisu (resvg);
    /// `abs_transform` pri `<use>` in besedilu ne drži
    base: Transform,
    /// okviri likov, združenih v zadnji plasti (x0, y0, x1, y1)
    merged: Vec<[f64; 4]>,
    /// vse narisano doslej (samo pri risbah z mešanjem barv): plast z mešanjem brez podlage ni prava
    backdrop: Option<tiny_skia::Pixmap>,
    backdrop_k: f64,
    /// skupina je na podlago že narisana v celoti, njeni deli ne več
    drawn: bool,
}

pub fn layers(store: &Store, tree: &usvg::Tree, mm: f64, name: &str) -> Result<(Vec<Layer>, Vec<String>), Failure> {
    let centre = (f64::from(tree.size().width()) / 2.0, f64::from(tree.size().height()) / 2.0);
    let mut w = Walk { store, name, mm, centre, layers: Vec::new(), notes: Notes::default(), pixels: 0.0, group: 0, base: tree.root().transform(), merged: Vec::new(), backdrop: None, backdrop_k: 1.0, drawn: false };
    if blends(tree.root()) {
        let size = tree.size();
        let (pw, ph) = (f64::from(size.width()), f64::from(size.height()));
        w.backdrop_k = scale_for(pw, ph, mm);
        w.backdrop = tiny_skia::Pixmap::new((pw * w.backdrop_k).ceil() as u32, (ph * w.backdrop_k).ceil() as u32);
        if let Some(b) = &mut w.backdrop {
            b.fill(tiny_skia::Color::WHITE);
        }
    }
    w.group(tree.root(), 1.0)?;
    let mut report = Vec::new();
    let mut say = |n: usize, text: &str| {
        if n > 0 {
            report.push(format!("{text}: {n}."));
        }
    };
    say(w.notes.effects, "Delov z učinki (maske, sence, izrezi, vzorci), ki so postali slika");
    say(w.notes.complex, "Likov z zapletenim prelivom ali obrisom, ki so postali slika");
    say(w.notes.strokes, "Poenostavljenih obrob (preliv, konice ali črtkanje)");
    say(w.notes.blends, "Delov z mešanjem barv, ki so postali slika skupaj s tem, kar je pod njimi");
    say(w.notes.lost, "Delov, ki jih ni bilo mogoče narisati");
    Ok((w.layers, report))
}

/// Slika vse risbe v PNG (za uvoz kot ena slika, kadar vektorska ne gre).
pub fn whole_png(tree: &usvg::Tree, mm: f64) -> Result<Vec<u8>, String> {
    const FAIL: &str = "Risbe ni mogoče narisati.";
    let size = tree.size();
    let (w, h) = (f64::from(size.width()), f64::from(size.height()));
    let k = scale_for(w, h, mm);
    let mut pm = tiny_skia::Pixmap::new((w * k).ceil() as u32, (h * k).ceil() as u32).ok_or(FAIL)?;
    resvg::render(tree, tiny_skia::Transform::from_scale(k as f32, k as f32), &mut pm.as_mut());
    pm.encode_png().map_err(|_| FAIL.to_string())
}

/// Pik na enoto risbe: 600 dpi, a ne več, kot zmore pomnilnik.
fn scale_for(w: f64, h: f64, mm: f64) -> f64 {
    let k = mm * DPI / 25.4;
    k.min(MAX_SIDE_PX / w.max(h).max(1e-9)).min((MAX_PICTURE_PX / (w * h).max(1e-9)).sqrt())
}

fn map(t: Transform, x: f32, y: f32) -> (f64, f64) {
    let f = f64::from;
    (f(t.sx) * f(x) + f(t.kx) * f(y) + f(t.tx), f(t.ky) * f(x) + f(t.sy) * f(y) + f(t.ty))
}

fn hex(c: usvg::Color) -> String {
    format!("#{:02X}{:02X}{:02X}", c.red, c.green, c.blue)
}

/// Okvir lika (x0, y0, x1, y1); druge plasti ga nimajo.
fn frame(el: &Element) -> Option<[f64; 4]> {
    match el {
        Element::Path { x, y, w, h, .. } => Some([x - w / 2.0, y - h / 2.0, x + w / 2.0, y + h / 2.0]),
        _ => None,
    }
}

/// Ali je v skupini kaj, kar se meša s podlago.
fn blends(g: &Group) -> bool {
    g.blend_mode() != usvg::BlendMode::Normal || g.children().iter().any(|c| matches!(c, Node::Group(c) if blends(c)))
}

fn drawable(g: &Group) -> usize {
    g.children()
        .iter()
        .map(|c| match c {
            Node::Group(g) => drawable(g),
            _ => 1,
        })
        .sum()
}

/// Ali je izrez le pravokotnik, ki vsebine ne obreže (tako Illustrator zapiše risalno površino).
/// `outer`: preoblikovanje do skupine `g` (brez njenega lastnega).
fn harmless_clip(g: &Group, outer: Transform, page: (f64, f64)) -> bool {
    let Some(clip) = g.clip_path() else { return true };
    if clip.clip_path().is_some() {
        return false;
    }
    let own = outer.pre_concat(g.transform());
    let mut root = clip.root();
    let mut inside = clip.transform().pre_concat(root.transform());
    let path = loop {
        match root.children() {
            [Node::Path(p)] => break p,
            [Node::Group(inner)] if inner.clip_path().is_none() => {
                root = inner;
                inside = inside.pre_concat(inner.transform());
            }
            _ => return false,
        }
    };
    let t = own.pre_concat(inside);
    let mut points = Vec::new();
    for s in path.data().segments() {
        match s {
            PathSegment::MoveTo(p) | PathSegment::LineTo(p) => points.push(map(t, p.x, p.y)),
            PathSegment::Close => {}
            _ => return false,
        }
    }
    let xs = points.iter().map(|p| p.0);
    let ys = points.iter().map(|p| p.1);
    let (x0, x1) = (xs.clone().fold(f64::INFINITY, f64::min), xs.fold(f64::NEG_INFINITY, f64::max));
    let (y0, y1) = (ys.clone().fold(f64::INFINITY, f64::min), ys.fold(f64::NEG_INFINITY, f64::max));
    let near = |v: f64, a: f64, b: f64| (v - a).abs() < 0.01 || (v - b).abs() < 0.01;
    if points.len() > 5 || !points.iter().all(|p| near(p.0, x0, x1) && near(p.1, y0, y1)) {
        return false;
    }
    let covers = |a: f64, b: f64, c: f64, d: f64| x0 <= a + 0.5 && y0 <= b + 0.5 && x1 >= c - 0.5 && y1 >= d - 0.5;
    let Some(b) = g.stroke_bounding_box().transform(own) else { return false };
    covers(0.0, 0.0, page.0, page.1) || covers(b.left().into(), b.top().into(), b.right().into(), b.bottom().into())
}

/// Obris: točke v mm od sredine nalepke in ali je sklenjen.
struct Sub {
    nodes: Vec<Point>,
    closed: bool,
}

impl Sub {
    fn bounds(&self) -> (f64, f64, f64, f64) {
        let all = self.nodes.iter().flat_map(|n| [Some([n.x, n.y]), n.hin, n.hout]).flatten();
        all.fold((f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY), |b, [x, y]| {
            (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y))
        })
    }
}

/// Obrise razdeli v skupine z največ `MAX_NODES` točkami; obrisi, ki se prekrivajo (luknje v
/// črkah), ostanejo skupaj. `None`, če ena sama gruča presega mejo.
fn chunks(subs: &[Sub]) -> Option<Vec<Vec<usize>>> {
    let boxes: Vec<_> = subs.iter().map(Sub::bounds).collect();
    let mut parent: Vec<usize> = (0..subs.len()).collect();
    fn root(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    for i in 0..subs.len() {
        for j in 0..i {
            let (a, b) = (boxes[i], boxes[j]);
            if a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3 {
                let (x, y) = (root(&mut parent, i), root(&mut parent, j));
                parent[x] = y;
            }
        }
    }
    let mut clusters: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut at = std::collections::HashMap::new();
    for i in 0..subs.len() {
        let r = root(&mut parent, i);
        let k = *at.entry(r).or_insert_with(|| {
            clusters.push((0, Vec::new()));
            clusters.len() - 1
        });
        clusters[k].0 += subs[i].nodes.len();
        clusters[k].1.push(i);
    }
    let mut out: Vec<(usize, Vec<usize>)> = Vec::new();
    for (n, members) in clusters {
        if n > MAX_NODES {
            return None;
        }
        match out.last_mut() {
            Some(last) if last.0 + n <= MAX_NODES => {
                last.0 += n;
                last.1.extend(members);
            }
            _ => out.push((n, members)),
        }
    }
    Some(out.into_iter().map(|c| c.1).collect())
}

fn colour_at(stops: &[(f64, usvg::Color)], s: f64) -> usvg::Color {
    let i = stops.iter().position(|p| p.0 >= s).unwrap_or(stops.len());
    if i == 0 {
        return stops[0].1;
    }
    if i == stops.len() {
        return stops[i - 1].1;
    }
    let ((a, ca), (b, cb)) = (stops[i - 1], stops[i]);
    let k = if b > a { (s - a) / (b - a) } else { 1.0 };
    let mix = |x: u8, y: u8| (f64::from(x) + (f64::from(y) - f64::from(x)) * k).round() as u8;
    usvg::Color::new_rgb(mix(ca.red, cb.red), mix(ca.green, cb.green), mix(ca.blue, cb.blue))
}

/// Barve preliva od 0 do 1; `None`, če jih je več, kot jih zna naš preliv.
fn stops(stops: &[(f64, usvg::Color)]) -> Option<Vec<Stop>> {
    let mut out = vec![Stop { offset: 0.0, color: hex(colour_at(stops, 0.0)) }];
    out.extend(stops.iter().filter(|p| p.0 > 1e-3 && p.0 < 1.0 - 1e-3).map(|p| Stop { offset: p.0, color: hex(p.1) }));
    out.push(Stop { offset: 1.0, color: hex(colour_at(stops, 1.0)) });
    (out.len() <= crate::template::MAX_GRADIENT_STOPS).then_some(out)
}

impl Walk<'_> {
    fn group(&mut self, g: &Group, opacity: f64) -> Result<(), Failure> {
        for child in g.children() {
            match child {
                Node::Group(c) => {
                    let own = f64::from(c.opacity().get());
                    let effect = c.mask().is_some()
                        || !c.filters().is_empty()
                        || c.blend_mode() != usvg::BlendMode::Normal
                        || !harmless_clip(c, self.base, (self.centre.0 * 2.0, self.centre.1 * 2.0))
                        || (own < 1.0 && drawable(c) > 1);
                    if effect {
                        self.picture(child, opacity, |n| &mut n.effects)?;
                    } else if own < 1.0 {
                        self.on_backdrop(child);
                        let was = std::mem::replace(&mut self.drawn, true);
                        let done = self.inside(c, opacity * own);
                        self.drawn = was;
                        done?;
                    } else {
                        self.inside(c, opacity)?;
                    }
                }
                Node::Path(p) => {
                    if p.is_visible() {
                        self.on_backdrop(child);
                        self.path(child, p, opacity)?;
                    }
                }
                Node::Image(i) => {
                    if i.is_visible() {
                        self.on_backdrop(child);
                        self.image(child, i, opacity)?;
                    }
                }
                // obrisi besedila; lego dajejo skupine okrog besedila
                Node::Text(t) => self.inside(t.flattened(), opacity)?,
            }
        }
        Ok(())
    }

    fn on_backdrop(&mut self, node: &Node) {
        let Some(shift) = node.abs_layer_bounding_box() else { return };
        if self.drawn {
            return;
        }
        let k = self.backdrop_k as f32;
        let t = tiny_skia::Transform::from_scale(k, k).pre_concat(self.base).pre_translate(shift.x(), shift.y());
        if let Some(b) = &mut self.backdrop {
            resvg::render_node(node, t, &mut b.as_mut());
        }
    }

    fn inside(&mut self, g: &Group, opacity: f64) -> Result<(), Failure> {
        let outer = self.base;
        self.base = outer.pre_concat(g.transform());
        let done = self.group(g, opacity);
        self.base = outer;
        done
    }

    fn push(&mut self, name: &str, el: Element, opacity: f64, style: Style, group: u32) -> Result<(), Failure> {
        if self.join(&el, opacity, &style) {
            return Ok(());
        }
        self.merged = frame(&el).into_iter().collect();
        if self.layers.len() >= MAX_LAYERS {
            return Err(Failure::TooMany);
        }
        let name = format!("{name} {}", self.layers.len() + 1);
        self.layers.push(Layer { name, opacity, style, group, ..el.into() });
        Ok(())
    }

    /// Lik enakega videza kot zadnja plast, ki se nobenega njenega lika ne dotika (npr. naslednja
    /// črka), se ji pridruži: en napis tako ne postane sto plasti, videz pa ostane isti.
    fn join(&mut self, el: &Element, opacity: f64, style: &Style) -> bool {
        let Some(new) = frame(el) else { return false };
        let Some(last) = self.layers.last_mut() else { return false };
        if last.opacity != opacity || last.style != *style || style.gradient.is_some() {
            return false;
        }
        let apart = |b: &[f64; 4]| new[2] <= b[0] || b[2] <= new[0] || new[3] <= b[1] || b[3] <= new[1];
        if self.merged.is_empty() || !self.merged.iter().all(apart) {
            return false;
        }
        let (
            Element::Path { x, y, w, h, closed, fill, stroke, stroke_width, points, .. },
            Element::Path { x: nx, y: ny, w: nw, h: nh, closed: nc, fill: nf, stroke: ns, stroke_width: nsw, points: np, .. },
        ) = (&mut last.el, el)
        else {
            return false;
        };
        if (*closed, &*fill, &*stroke, *stroke_width) != (*nc, nf, ns, *nsw) || points.len() + np.len() > MAX_NODES {
            return false;
        }
        let page = |points: &[Point], (x, y, w, h): (f64, f64, f64, f64)| {
            let p = move |q: [f64; 2]| [x + q[0] * w, y + q[1] * h];
            points
                .iter()
                .map(|n| {
                    let [px, py] = p([n.x, n.y]);
                    Point { x: px, y: py, hin: n.hin.map(p), hout: n.hout.map(p), start: n.start }
                })
                .collect::<Vec<_>>()
        };
        let mut nodes = page(points, (*x, *y, *w, *h));
        let at = nodes.len();
        nodes.extend(page(np, (*nx, *ny, *nw, *nh)));
        nodes[at].start = true;
        let Some(((cx, cy), cw, ch, joined)) = normalize_nodes(&nodes, *closed) else { return false };
        let r = |v: f64| (v * 1000.0).round() / 1000.0;
        (*x, *y, *w, *h, *points) = (r(cx), r(cy), r(cw), r(ch), joined);
        self.merged.push(new);
        true
    }

    /// Točka risbe v mm od sredine nalepke.
    fn at(&self, (x, y): (f64, f64)) -> (f64, f64) {
        ((x - self.centre.0) * self.mm, (y - self.centre.1) * self.mm)
    }

    /// Nariše vozlišče pri 600 dpi in ga doda kot sliko.
    fn picture(&mut self, node: &Node, opacity: f64, count: fn(&mut Notes) -> &mut usize) -> Result<(), Failure> {
        let (pw, ph) = (self.centre.0 * 2.0, self.centre.1 * 2.0);
        // `render_node` odšteje ta okvir; kjer vozlišče res je, povemo sami
        let Some(shift) = node.abs_layer_bounding_box() else { return Ok(()) };
        let local = match node {
            Node::Group(g) => g.layer_bounding_box().to_rect().transform(self.base.pre_concat(g.transform())),
            Node::Path(p) => p.stroke_bounding_box().transform(self.base),
            Node::Image(i) => usvg::Rect::from_xywh(0.0, 0.0, i.size().width(), i.size().height()).and_then(|r| r.transform(self.base)),
            Node::Text(t) => t.stroke_bounding_box().transform(self.base),
        };
        let Some(placed) = local else { return Ok(()) };
        // kar je daleč zunaj risalne površine, ne bo na nalepki
        let x0 = f64::from(placed.left()).max(-0.25 * pw);
        let y0 = f64::from(placed.top()).max(-0.25 * ph);
        let x1 = f64::from(placed.right()).min(1.25 * pw);
        let y1 = f64::from(placed.bottom()).min(1.25 * ph);
        if x1 - x0 <= 0.0 || y1 - y0 <= 0.0 {
            return Ok(());
        }
        let mixes = self.backdrop.is_some() && matches!(node, Node::Group(g) if blends(g));
        // pri mešanju se slika ujema s pikami podlage
        let (k, x0, y0) = if mixes {
            let k = self.backdrop_k;
            (k, (x0 * k).floor() / k, (y0 * k).floor() / k)
        } else {
            (scale_for(x1 - x0, y1 - y0, self.mm), x0, y0)
        };
        let (w, h) = (((x1 - x0) * k).ceil().max(1.0), ((y1 - y0) * k).ceil().max(1.0));
        self.pixels += w * h;
        if self.pixels > MAX_TOTAL_PX {
            return Err(Failure::TooMany);
        }
        let Some(mut pm) = tiny_skia::Pixmap::new(w as u32, h as u32) else {
            self.notes.lost += 1;
            return Ok(());
        };
        let t = tiny_skia::Transform::from_scale(k as f32, k as f32)
            .pre_translate(-x0 as f32, -y0 as f32)
            .pre_concat(self.base)
            .pre_translate(shift.x(), shift.y());
        if resvg::render_node(node, t, &mut pm.as_mut()).is_none() {
            self.notes.lost += 1;
            return Ok(());
        }
        if pm.pixels().iter().all(|p| p.alpha() == 0) {
            return Ok(());
        }
        // del skupine, ki je na podlagi že narisana, se ne nariše še enkrat
        self.on_backdrop(node);
        if let (true, Some(under)) = (mixes, &self.backdrop) {
            let (ox, oy) = ((x0 * k).round() as i64, (y0 * k).round() as i64);
            let width = pm.width() as usize;
            for (i, pixel) in pm.pixels_mut().iter_mut().enumerate() {
                let (x, y) = (ox + (i % width) as i64, oy + (i / width) as i64);
                let below = u32::try_from(x).ok().zip(u32::try_from(y).ok()).and_then(|(x, y)| under.pixel(x, y));
                let (a, Some(b)) = (pixel.alpha(), below) else { continue };
                let part = |v: u8| (u16::from(v) * u16::from(a) / 255) as u8;
                if let Some(mixed) = tiny_skia::PremultipliedColorU8::from_rgba(part(b.red()), part(b.green()), part(b.blue()), a) {
                    *pixel = mixed;
                }
            }
        }
        let png = pm.encode_png().map_err(|_| Failure::Message("Slike ni bilo mogoče shraniti.".into()))?;
        let file = self.store.add_image(&format!("{}.png", self.name), &png).map_err(Failure::Message)?;
        let (w, h) = (w / k, h / k);
        let (x, y) = self.at((x0 + w / 2.0, y0 + h / 2.0));
        let el = Element::Image { file, x, y, w: w * self.mm, h: h * self.mm, rotation: 0.0 };
        if mixes {
            self.notes.blends += 1;
        } else {
            *count(&mut self.notes) += 1;
        }
        // prosojnost je pri mešani sliki že v barvah
        self.push("Slika", el, if mixes { 1.0 } else { opacity }, Style { stretch: true, ..Default::default() }, 0)
    }

    /// Vgrajena rastrska slika ostane slika; zasukana ali popačena se nariše na novo.
    fn image(&mut self, node: &Node, i: &usvg::Image, opacity: f64) -> Result<(), Failure> {
        let t = self.base;
        let (data, ext) = match i.kind() {
            usvg::ImageKind::PNG(d) => (d, "png"),
            usvg::ImageKind::JPEG(d) => (d, "jpg"),
            _ => return self.picture(node, opacity, |n| &mut n.effects),
        };
        if t.kx != 0.0 || t.ky != 0.0 || t.sx <= 0.0 || t.sy <= 0.0 || render::sniff_raster(data).is_none() {
            return self.picture(node, opacity, |n| &mut n.effects);
        }
        let file = self.store.add_image(&format!("{}.{ext}", self.name), data).map_err(Failure::Message)?;
        let (w, h) = (f64::from(i.size().width()), f64::from(i.size().height()));
        let (x0, y0) = map(t, 0.0, 0.0);
        let (x1, y1) = map(t, w as f32, h as f32);
        let (x, y) = self.at(((x0 + x1) / 2.0, (y0 + y1) / 2.0));
        let el = Element::Image { file, x, y, w: (x1 - x0) * self.mm, h: (y1 - y0) * self.mm, rotation: 0.0 };
        self.push("Slika", el, opacity, Style { stretch: true, ..Default::default() }, 0)
    }

    fn outlines(&self, p: &usvg::Path) -> Vec<Sub> {
        let t = self.base;
        let pt = |q: usvg::tiny_skia_path::Point| {
            let (x, y) = self.at(map(t, q.x, q.y));
            [x, y]
        };
        let mut subs: Vec<Sub> = Vec::new();
        let mut current = Sub { nodes: Vec::new(), closed: false };
        let mut start = [0.0, 0.0];
        let mut flush = |s: &mut Sub| {
            let mut done = std::mem::replace(s, Sub { nodes: Vec::new(), closed: false });
            // zadnja točka na prvi je pri sklenjenem obrisu odveč
            if done.closed && done.nodes.len() > 2 {
                let (first, last) = (done.nodes[0], done.nodes[done.nodes.len() - 1]);
                if (first.x - last.x).abs() < 1e-4 && (first.y - last.y).abs() < 1e-4 {
                    done.nodes[0].hin = last.hin;
                    done.nodes.pop();
                }
            }
            if done.nodes.len() > 1 {
                subs.push(done);
            }
        };
        for s in p.data().segments() {
            if current.nodes.is_empty() && !matches!(s, PathSegment::MoveTo(_) | PathSegment::Close) {
                current.nodes.push(Point::new(start[0], start[1]));
            }
            match s {
                PathSegment::MoveTo(q) => {
                    flush(&mut current);
                    start = pt(q);
                    current.nodes.push(Point::new(start[0], start[1]));
                }
                PathSegment::LineTo(q) => {
                    let q = pt(q);
                    current.nodes.push(Point::new(q[0], q[1]));
                }
                PathSegment::QuadTo(c, q) => {
                    let (c, q) = (pt(c), pt(q));
                    let Some(prev) = current.nodes.last_mut() else { continue };
                    let third = |a: [f64; 2]| [a[0] + (c[0] - a[0]) * 2.0 / 3.0, a[1] + (c[1] - a[1]) * 2.0 / 3.0];
                    prev.hout = Some(third([prev.x, prev.y]));
                    current.nodes.push(Point { hin: Some(third(q)), ..Point::new(q[0], q[1]) });
                }
                PathSegment::CubicTo(a, b, q) => {
                    let q = pt(q);
                    let Some(prev) = current.nodes.last_mut() else { continue };
                    prev.hout = Some(pt(a));
                    current.nodes.push(Point { hin: Some(pt(b)), ..Point::new(q[0], q[1]) });
                }
                PathSegment::Close => {
                    current.closed = true;
                    flush(&mut current);
                }
            }
        }
        flush(&mut current);
        subs
    }

    fn path(&mut self, node: &Node, p: &usvg::Path, opacity: f64) -> Result<(), Failure> {
        let pattern = |x: Option<&Paint>| matches!(x, Some(Paint::Pattern(_)));
        if pattern(p.fill().map(|f| f.paint())) || pattern(p.stroke().map(|s| s.paint())) {
            return self.picture(node, opacity, |n| &mut n.effects);
        }
        let subs = self.outlines(p);
        if subs.is_empty() {
            return Ok(());
        }
        if subs.len() > MAX_SUBPATHS {
            return self.picture(node, opacity, |n| &mut n.complex);
        }
        self.group += 1;
        let group = self.group;
        let before = self.layers.len();
        // en sam sklenjen lik z obrobo ostane ena plast
        let together = match (p.fill(), p.stroke()) {
            (Some(f), Some(s)) => f.opacity() == s.opacity() && p.paint_order() == usvg::PaintOrder::FillAndStroke && subs.iter().all(|s| s.closed),
            _ => false,
        };
        let all: Vec<usize> = (0..subs.len()).collect();
        let mut jobs: Vec<(Vec<usize>, bool, bool, bool)> = Vec::new(); // (obrisi, sklenjen, polnilo, obroba)
        if together {
            jobs.push((all.clone(), true, true, true));
        } else {
            let fill = p.fill().map(|_| (all.clone(), true, true, false));
            let stroke = p.stroke().map(|_| {
                [true, false].map(|closed| (all.iter().copied().filter(|&i| subs[i].closed == closed).collect::<Vec<_>>(), closed, false, true))
            });
            let stroke = stroke.into_iter().flatten().filter(|j| !j.0.is_empty());
            if p.paint_order() == usvg::PaintOrder::FillAndStroke {
                jobs.extend(fill.into_iter().chain(stroke));
            } else {
                jobs.extend(stroke.chain(fill));
            }
        }
        for (members, closed, filled, stroked) in jobs {
            let picked: Vec<Sub> = members.iter().map(|&i| Sub { nodes: subs[i].nodes.clone(), closed: subs[i].closed }).collect();
            let Some(parts) = chunks(&picked) else {
                self.layers.truncate(before);
                return self.picture(node, opacity, |n| &mut n.complex);
            };
            for part in parts {
                let mut nodes = Vec::new();
                for (k, &i) in part.iter().enumerate() {
                    let at = nodes.len();
                    nodes.extend_from_slice(&picked[i].nodes);
                    nodes[at].start = k > 0;
                }
                let Some(((x, y), w, h, points)) = normalize_nodes(&nodes, closed) else { continue };
                let mut style = Style::default();
                let (mut fill, mut stroke, mut stroke_width, mut alpha) = (None, None, 0.0, 1.0);
                if let (true, Some(f)) = (filled, p.fill()) {
                    alpha = f64::from(f.opacity().get());
                    style.even_odd = f.rule() == usvg::FillRule::EvenOdd;
                    let Some((color, gradient, fade)) = self.paint(f.paint(), self.base, (x - w / 2.0, y - h / 2.0, w, h)) else {
                        self.layers.truncate(before);
                        return self.picture(node, opacity, |n| &mut n.complex);
                    };
                    (fill, style.gradient, alpha) = (Some(color), gradient, alpha * fade);
                }
                if let (true, Some(s)) = (stroked, p.stroke()) {
                    let t = self.base;
                    let k = f64::from((t.sx * t.sy - t.kx * t.ky).abs()).sqrt() * self.mm;
                    let (color, fade) = match s.paint() {
                        Paint::Color(c) => (hex(*c), 1.0),
                        Paint::LinearGradient(g) => (g.stops().first().map_or_else(|| "#000000".into(), |s| hex(s.color())), 1.0),
                        Paint::RadialGradient(g) => (g.stops().first().map_or_else(|| "#000000".into(), |s| hex(s.color())), 1.0),
                        Paint::Pattern(_) => ("#000000".into(), 1.0),
                    };
                    if !filled {
                        alpha = f64::from(s.opacity().get()) * fade;
                    }
                    stroke_width = f64::from(s.width().get()) * k;
                    let dash = s.dasharray().filter(|d| !d.is_empty());
                    style.dash = dash.map(|d| [f64::from(d[0]) * k, f64::from(d[1 % d.len()]) * k]);
                    let odd_cap = !closed && s.linecap() != usvg::LineCap::Butt;
                    if !matches!(s.paint(), Paint::Color(_)) || dash.is_some_and(|d| d.len() > 2) || odd_cap {
                        self.notes.strokes += 1;
                    }
                    stroke = Some(color);
                }
                let r = |v: f64| (v * 1000.0).round() / 1000.0;
                let el = Element::Path { x: r(x), y: r(y), w: r(w), h: r(h), rotation: 0.0, closed, fill, stroke, stroke_width: r(stroke_width), points };
                self.push("Lik", el, opacity * alpha, style, group)?;
            }
        }
        // ena sama plast ne potrebuje skupine
        if self.layers.len() == before + 1 {
            self.layers[before].group = 0;
        }
        Ok(())
    }

    /// Polnilo: barva, preliv in prosojnost barv preliva. `None`, če ga naš lik ne zna.
    fn paint(&self, paint: &Paint, t: Transform, (bx, by, bw, bh): (f64, f64, f64, f64)) -> Option<(String, Option<Gradient>, f64)> {
        type Colours = Vec<(f64, usvg::Color)>;
        let read = |s: &[usvg::Stop]| -> Option<(Colours, f64)> {
            let fade = f64::from(s.first()?.opacity().get());
            // različno prosojnih barv preliva ne znamo
            s.iter().all(|p| (f64::from(p.opacity().get()) - fade).abs() < 0.01).then_some(())?;
            Some((s.iter().map(|p| (f64::from(p.offset().get()), p.color())).collect(), fade))
        };
        // gradientne koordinate -> mm od sredine nalepke: p = origin + m * q
        let into = |g: Transform| {
            let m = t.pre_concat(g);
            let origin = self.at((m.tx.into(), m.ty.into()));
            let [a, b, c, d] = [m.sx, m.kx, m.ky, m.sy].map(|v| f64::from(v) * self.mm);
            (origin, [a, b, c, d])
        };
        match paint {
            Paint::Color(c) => Some((hex(*c), None, 1.0)),
            Paint::LinearGradient(g) => {
                (g.spread_method() == usvg::SpreadMethod::Pad).then_some(())?;
                let (colours, fade) = read(g.stops())?;
                let ((ox, oy), [a, b, c, d]) = into(g.transform());
                let det = a * d - b * c;
                (det.abs() > 1e-12).then_some(())?;
                let (x1, y1) = (f64::from(g.x1()), f64::from(g.y1()));
                let (dx, dy) = (f64::from(g.x2()) - x1, f64::from(g.y2()) - y1);
                let len = dx * dx + dy * dy;
                (len > 1e-12).then_some(())?;
                // vrednost preliva v točki okvirja lika (u, v od 0 do 1)
                let value = |u: f64, v: f64| {
                    let (px, py) = (bx + u * bw - ox, by + v * bh - oy);
                    let (qx, qy) = ((d * px - b * py) / det, (a * py - c * px) / det);
                    ((qx - x1) * dx + (qy - y1) * dy) / len
                };
                let base = value(0.0, 0.0);
                let (ax, ay) = (value(1.0, 0.0) - base, value(0.0, 1.0) - base);
                let angle = ay.atan2(ax);
                let (sn, cs) = angle.sin_cos();
                let k = (cs.abs() + sn.abs()) / 2.0;
                let first = ax * (0.5 - cs * k) + ay * (0.5 - sn * k) + base;
                let span = ax.hypot(ay) * 2.0 * k;
                (span > 1e-9).then_some(())?;
                let moved: Vec<_> = colours.iter().map(|&(o, c)| ((o - first) / span, c)).collect();
                let stops = stops(&moved)?;
                let color = stops[0].color.clone();
                Some((color, Some(Gradient { kind: GradientKind::Linear, angle: angle * 180.0 / PI, stops }), fade))
            }
            Paint::RadialGradient(g) => {
                (g.spread_method() == usvg::SpreadMethod::Pad).then_some(())?;
                let (colours, fade) = read(g.stops())?;
                let ((ox, oy), [a, b, c, d]) = into(g.transform());
                let (cx, cy, r) = (f64::from(g.cx()), f64::from(g.cy()), f64::from(g.r().get()));
                ((f64::from(g.fx()) - cx).hypot(f64::from(g.fy()) - cy) < 0.02 * r).then_some(())?;
                ((b * r).abs() < 0.02 * bw && (c * r).abs() < 0.02 * bh).then_some(())?;
                let centre = ((ox + a * cx + b * cy - bx) / bw, (oy + c * cx + d * cy - by) / bh);
                let (rx, ry) = ((a * r).abs() / bw, (d * r).abs() / bh);
                // naš krožni preliv je vedno na sredini okvirja in se mu prilega
                ((centre.0 - 0.5).abs() < 0.05 && (centre.1 - 0.5).abs() < 0.05 && (rx - ry).abs() < 0.08).then_some(())?;
                let grow = (rx + ry) / 2.0 / 0.5;
                let moved: Vec<_> = colours.iter().map(|&(o, c)| (o * grow, c)).collect();
                let stops = stops(&moved)?;
                let color = stops[0].color.clone();
                Some((color, Some(Gradient { kind: GradientKind::Radial, angle: 0.0, stops }), fade))
            }
            Paint::Pattern(_) => None,
        }
    }
}
