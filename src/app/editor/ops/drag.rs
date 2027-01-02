//! Ročaji, premik, velikost in zasuk ene plasti.
use super::*;
use crate::render::{self, text_fit};

// ---------- ročaji ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    NW,
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
    /// zasuk
    Rotate,
    /// polmer besedila v krogu
    Radius,
    /// začetek in konec besedila v krogu: drsenje po krogu
    AngleStart,
    AngleEnd,
    /// središče kroga
    Centre,
}

impl Handle {
    /// Smer ročaja od sredine okvirja: -1, 0 ali 1 po obeh oseh.
    pub fn sign(self) -> (f64, f64) {
        match self {
            Handle::NW => (-1.0, -1.0),
            Handle::N => (0.0, -1.0),
            Handle::NE => (1.0, -1.0),
            Handle::E => (1.0, 0.0),
            Handle::SE => (1.0, 1.0),
            Handle::S => (0.0, 1.0),
            Handle::SW => (-1.0, 1.0),
            Handle::W => (-1.0, 0.0),
            _ => (0.0, 0.0),
        }
    }
}

const CORNERS: [Handle; 4] = [Handle::NW, Handle::NE, Handle::SE, Handle::SW];
const EDGES: [Handle; 4] = [Handle::N, Handle::E, Handle::S, Handle::W];

/// Ročaji plasti s točkami na strani (brez ročaja za zasuk, ki je odmaknjen za stalno razdaljo na zaslonu).
/// `pad` = odmik ročajev od okvirja v mm.
pub fn handles(el: &Element, shape: &Shape, g: &Geom, pad: f64) -> Vec<(Handle, f64, f64)> {
    match (el, *g) {
        (Element::LineShape { x1, y1, x2, y2, .. }, _) => {
            let f = Frame::new(shape);
            let (a, b) = (f.to_page(*x1, *y1), f.to_page(*x2, *y2));
            vec![(Handle::W, a.0, a.1), (Handle::E, b.0, b.1)]
        }
        (Element::Text(_), Geom::Arc { cx, cy, a0, a1, .. }) => {
            let (ri, ro) = arc_band(g).unwrap_or((0.0, 0.0));
            let mid = (a0 + a1) / 2.0;
            let at = |r: f64, a: f64| (cx + r * a.sin(), cy - r * a.cos());
            let da = pad / ro.max(MIN_SIDE_MM);
            let (top, s, e) = (at(ro + pad, mid), at((ri + ro) / 2.0, a0 - da), at((ri + ro) / 2.0, a1 + da));
            // vogali: levo je začetek loka, zgoraj je zunanja stran
            let corner = |hd: Handle| {
                let (sx, sy) = hd.sign();
                let p = at(if sy < 0.0 { ro + pad } else { (ri - pad).max(0.0) }, if sx < 0.0 { a0 - da } else { a1 + da });
                (hd, p.0, p.1)
            };
            let mut out = vec![(Handle::Radius, top.0, top.1), (Handle::AngleStart, s.0, s.1), (Handle::AngleEnd, e.0, e.1)];
            if shape.is_centred() || matches!(el, Element::Text(t) if !is_line(t)) {
                out.push((Handle::Centre, cx, cy));
            }
            out.extend(CORNERS.map(corner));
            out
        }
        (_, Geom::Box { cx, cy, w, h, rot_deg }) => {
            let (s, c) = rot_deg.to_radians().sin_cos();
            let at = |hd: Handle| {
                let (sx, sy) = hd.sign();
                let (x, y) = (sx * (w / 2.0 + pad), sy * (h / 2.0 + pad));
                (hd, cx + x * c - y * s, cy + x * s + y * c)
            };
            let list: &[Handle] = match el {
                Element::Text(_) | Element::Image { .. } | Element::RectShape { .. } | Element::EllipseShape { .. } | Element::Path { .. } | Element::Barcode { .. } => &EDGES,
                Element::Bees { .. } | Element::BeeOutline { .. } => &[],
                _ => return Vec::new(),
            };
            // vogali na koncu: pri majhnem okvirju imajo prednost
            list.iter().chain(&CORNERS).map(|&hd| at(hd)).collect()
        }
        _ => Vec::new(),
    }
}

/// Trenutni zasuk elementa, če ga podpira (ravno besedilo, slika, pravokotnik, elipsa).
pub fn rotation(el: &Element, shape: &Shape) -> Option<f64> {
    match el {
        Element::Text(t) if shape.is_centred() && is_line(t) => Some(t.rotation),
        Element::Image { rotation, .. } | Element::RectShape { rotation, .. } | Element::EllipseShape { rotation, .. } | Element::Path { rotation, .. } | Element::Barcode { rotation, .. } => Some(*rotation),
        _ => None,
    }
}

/// Ravna vrstica (na okrogli, pravokotni in ovalni nalepki).
pub fn is_line(t: &TextEl) -> bool {
    matches!(t.place, Place::Line | Place::Arc)
}

// ---------- premikanje ----------

/// Premakne plast za (dx, dy) mm na strani. Besedilo v krogu: premik sredine besedila polarno.
/// Okrasi čez vso nalepko ostanejo.
pub fn move_layer(t: &mut Template, idx: usize, dx: f64, dy: f64) {
    let Some(from) = anchor(t, idx) else { return };
    drag_layer(t, idx, from, (from.0 + dx, from.1 + dy));
}

/// Točka plasti na strani, ki se pri premiku premakne natanko za premik.
pub(super) fn anchor(t: &Template, idx: usize) -> Option<(f64, f64)> {
    let f = Frame::new(&t.shape);
    Some(match (&t.elements.get(idx)?.el, &f) {
        (Element::Text(te), Frame::Amphora(g)) if is_line(te) => {
            let r = amphora_r(g, te);
            g.pt(r, te.offset / r)
        }
        (Element::Text(te), f) if !is_line(te) => {
            let (x, y) = circle_centre(f, te);
            let turn = match f {
                Frame::Amphora(g) => (x - g.cx).atan2(g.cy - y),
                Frame::Centred { .. } => 0.0,
            };
            let a = turn + te.center_deg.to_radians() + if te.place == Place::ArcBottom { PI } else { 0.0 };
            (x + te.r * a.sin(), y - te.r * a.cos())
        }
        _ => (0.0, 0.0),
    })
}

pub(super) fn amphora_r(g: &Amph, te: &TextEl) -> f64 {
    (g.r_out - if te.from_bottom { g.depth() - te.d } else { te.d }).max(1.0)
}

/// Središče kroga besedila na strani.
pub(super) fn circle_centre(f: &Frame, te: &TextEl) -> (f64, f64) {
    f.to_page(te.cx, te.cy)
}

/// Povlečenje plasti s točke `from` na `to` (mm na strani). Pri besedilu v krogu sprememba kota kazalca
/// okrog središča spremeni `center_deg`, sprememba razdalje od središča pa `r`; na amfori `offset` in `d`.
pub fn drag_layer(t: &mut Template, idx: usize, from: (f64, f64), to: (f64, f64)) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    if !finite(&[from.0, from.1, dx, dy]) || idx >= t.elements.len() {
        return;
    }
    let f = Frame::new(&t.shape);
    // premik točke v merah predloge (na amfori vzdolž loka in po globini)
    let shift = |x: &mut f64, y: &mut f64| {
        let p = f.to_page(*x, *y);
        let q = f.from_page(p.0 + dx, p.1 + dy);
        (*x, *y) = (r3(q.0), r3(q.1));
    };
    // sprememba kota in razdalje kazalca okrog središča
    let polar = |cx: f64, cy: f64| {
        let a = |p: (f64, f64)| (p.0 - cx).atan2(cy - p.1);
        let r = |p: (f64, f64)| (p.0 - cx).hypot(p.1 - cy);
        (normal_rad(a(to) - a(from)), r(to) - r(from))
    };
    let l = &mut t.elements[idx];
    match &mut l.el {
        Element::Text(te) => match &f {
            Frame::Amphora(g) if is_line(te) => {
                let (da, dr) = polar(g.cx, g.cy);
                let r = amphora_r(g, te);
                let new_r = (r + dr).clamp(1.0, g.r_out + 20.0);
                te.offset = r3((te.offset / r + da) * new_r);
                te.d = r3(te.d + if te.from_bottom { new_r - r } else { r - new_r });
            }
            f if !is_line(te) => {
                let (cx, cy) = circle_centre(f, te);
                let (da, dr) = polar(cx, cy);
                te.center_deg = r3(normal_deg(te.center_deg + da.to_degrees()));
                te.r = r3((te.r + dr).max(MIN_RADIUS_MM));
            }
            _ => {
                te.x = r3(te.x + dx);
                te.y = r3(te.y + dy);
                // omejitev širine s krogom velja za novo višino
                if te.fit_r > 0.0 {
                    te.fit_y = r3(te.fit_y + dy);
                }
            }
        },
        Element::Image { x, y, .. } | Element::RectShape { x, y, .. } | Element::EllipseShape { x, y, .. } | Element::Path { x, y, .. } | Element::Barcode { x, y, .. } => shift(x, y),
        Element::LineShape { x1, y1, x2, y2, .. } => {
            shift(x1, y1);
            shift(x2, y2);
        }
        Element::BeeOutline { x, y, d, .. } => match &f {
            Frame::Amphora(_) => *d = r3(*d + dy),
            Frame::Centred { .. } => {
                *x = r3(*x + dx);
                *y = r3(*y + dy);
            }
        },
        // vodoravno ju postavi besedilo med njima
        Element::Bees { y, .. } => *y = r3(*y + dy),
        _ => return,
    }
    finish(l);
}

/// Premik vseh izbranih, nezaklenjenih plasti.
pub fn nudge(t: &mut Template, idxs: &[usize], dx: f64, dy: f64) {
    for &i in idxs {
        if t.elements.get(i).is_some_and(|l| !l.locked) {
            move_layer(t, i, dx, dy);
        }
    }
}

// ---------- velikost in zasuk ----------

/// Pomnoži velikosti vseh nizov; vse ostanejo v 0,5 ... 60 mm. Vrne dejanski faktor.
pub fn scale_text(te: &mut TextEl, f: f64) -> f64 {
    if !f.is_finite() || te.runs.is_empty() {
        return 1.0;
    }
    let min = te.runs.iter().map(|r| r.size).fold(f64::INFINITY, f64::min);
    let max = te.runs.iter().map(|r| r.size).fold(0.0, f64::max);
    // razmerja med nizi se ohranijo, dokler je mogoče
    let f = f.clamp((MIN_SIZE_MM / min).min(1.0), (MAX_SIZE_MM / max).max(1.0));
    for r in &mut te.runs {
        r.size = r3((r.size * f).clamp(MIN_SIZE_MM, MAX_SIZE_MM));
    }
    f
}

/// Raztegne črke po eni osi; `side` = trenutna mera okvirja v tej osi. Vrne dejanski faktor: okvir ne
/// izgine in se ne obrne.
fn stretch_by(s: &mut Stretch, f: f64, side: f64) -> f64 {
    if !f.is_finite() || side <= 0.0 {
        return 1.0;
    }
    let old = s.0;
    let least = (old * (MIN_SIDE_MM / side).min(1.0)).max(MIN_STRETCH);
    s.0 = r5((old * f).clamp(least, MAX_STRETCH));
    s.0 / old
}

/// Širina prostora (mm) za besedilo te širine; zaokrožena navzgor, da se besedilo zaradi nje ne zoži.
pub(super) fn room_for(width: f64) -> f64 {
    ((width + 0.002) * 1000.0).ceil() / 1000.0
}

/// Kar je samodejno prilagajanje pri teh podatkih zožilo ali pomanjšalo, zapiše v velikost in raztezanje.
/// Slika se ne spremeni; od tu naprej izhaja sprememba velikosti iz tega, kar uporabnik vidi.
pub fn settle_text(t: &mut Template, idx: usize, values: &Values) {
    let Some(fit) = text_fit(t, idx, values) else { return };
    let Element::Text(te) = &mut t.elements[idx].el else { return };
    if fit.scale < 1.0 {
        te.runs.iter_mut().for_each(|r| r.size = r3(r.size * fit.scale));
    }
    if fit.condense < 1.0 {
        te.stretch_x.0 = r5(te.stretch_x.0 * fit.condense);
    }
    // prelomi vrstic ostanejo isti
    te.wrap_width = r3(te.wrap_width * fit.condense * fit.scale);
    te.fit_width = room_for(fit.width);
    finish(&mut t.elements[idx]);
}

/// Velikost, ki jo je nastavil uporabnik, obvelja: prostor za besedilo je najmanj tako širok kot
/// besedilo pri teh podatkih. Daljše besedilo se pozneje še vedno prilagodi temu prostoru.
pub fn keep_text_size(t: &mut Template, idx: usize, values: &Values) {
    let Some(fit) = text_fit(t, idx, values) else { return };
    let Element::Text(te) = &mut t.elements[idx].el else { return };
    te.fit_width = room_for(fit.full);
    finish(&mut t.elements[idx]);
}

/// Uveljavi velikost ali raztezanje, vpisano v lastnostih: `before` je besedilo pred vpisom. Vpisano
/// velja za to, kar je narisano, zato se prej samodejno zoženo besedilo ne zoži še enkrat.
/// `width` = vpisana je širina črk.
pub fn typed_text_size(t: &mut Template, idx: usize, before: &TextEl, width: bool, values: &Values) {
    let Some(Element::Text(typed)) = t.elements.get(idx).map(|l| l.el.clone()) else { return };
    t.elements[idx].el = Element::Text(before.clone());
    settle_text(t, idx, values);
    let Element::Text(te) = &mut t.elements[idx].el else { return };
    let mut new = TextEl { wrap_width: te.wrap_width, fit_width: te.fit_width, ..typed };
    for ((n, old), shown) in new.runs.iter_mut().zip(&before.runs).zip(&te.runs) {
        if n.size == old.size {
            n.size = shown.size;
        }
    }
    if !width {
        new.stretch_x = te.stretch_x;
    }
    *te = new;
    keep_text_size(t, idx, values);
}

/// Narisana širina in višina besedila `idx` (mm), od prve do zadnje in od najvišje do najnižje točke črk;
/// pri besedilu v krogu vzdolž loka. `None`, če plast ni besedilo ali je prazna.
pub fn text_size(t: &Template, idx: usize, values: &Values) -> Option<(f64, f64)> {
    let l = t.elements.get(idx).filter(|l| matches!(l.el, Element::Text(_)))?;
    let layer = Layer { visible: true, ..l.clone() };
    let one = Template { name: String::new(), description: String::new(), shape: t.shape.clone(), overprint: None, elements: vec![layer], references: Vec::new() };
    let geom = render::render(&one, values, &render::Options::default()).items.first().copied().flatten()?;
    let size = match geom {
        Geom::Box { w, h, .. } => (w, h),
        Geom::Arc { height, under, .. } => (text_fit(t, idx, values)?.ink, height + under),
        Geom::Whole => return None,
    };
    (size.0 > 0.0 && size.1 > 0.0).then_some(size)
}

/// Nastavi narisano širino ali višino besedila v mm. S `keep` se črke povečajo sorazmerno (spremeni se
/// velikost pisave), sicer se raztegnejo samo v tej osi. Sidro besedila ostane na mestu.
pub fn set_text_side(t: &mut Template, idx: usize, width: bool, mm: f64, keep: bool, values: &Values) {
    let Some((w, h)) = text_size(t, idx, values).filter(|_| mm.is_finite() && mm > 0.0) else { return };
    settle_text(t, idx, values);
    let Element::Text(te) = &mut t.elements[idx].el else { return };
    let side = if width { w } else { h };
    let wider = match (keep, width) {
        (true, _) => scale_text(te, mm / side),
        (false, true) => stretch_by(&mut te.stretch_x, mm / side, side),
        (false, false) => {
            stretch_by(&mut te.stretch_y, mm / side, side);
            1.0
        }
    };
    te.wrap_width = r3(te.wrap_width * wider);
    finish(&mut t.elements[idx]);
    keep_text_size(t, idx, values);
}

/// Povleče ročaj za (dx, dy) mm na strani. `g` je lega plasti pred vlečenjem.
/// Okvir: nasprotni ročaj ostane na mestu; čebelice se povečajo sorazmerno.
/// Besedilo: ročaj na stranici raztegne črke samo po tej osi, vogal jih poveča sorazmerno
/// (brez `keep_aspect` prosto po obeh oseh). Besedilo v krogu: še polmer ali kot. Črta: W in E sta krajišči (`keep_aspect` = koti po 15 stopinj).
pub fn resize_layer(t: &mut Template, idx: usize, g: &Geom, handle: Handle, dx: f64, dy: f64, keep_aspect: bool) {
    if !finite(&[dx, dy]) || idx >= t.elements.len() {
        return;
    }
    let frame = Frame::new(&t.shape);
    let l = &mut t.elements[idx];
    match (&mut l.el, *g) {
        (Element::LineShape { x1, y1, x2, y2, .. }, _) => {
            let (moved, fixed) = match handle {
                Handle::W => ((x1, y1), (*x2, *y2)),
                Handle::E => ((x2, y2), (*x1, *y1)),
                _ => return,
            };
            let p = frame.to_page(*moved.0, *moved.1);
            let mut q = (p.0 + dx, p.1 + dy);
            if keep_aspect {
                let c = frame.to_page(fixed.0, fixed.1);
                let (len, a) = ((q.0 - c.0).hypot(q.1 - c.1), (q.1 - c.1).atan2(q.0 - c.0));
                let a = ((a.to_degrees() / 15.0).round() * 15.0).to_radians();
                q = (c.0 + len * a.cos(), c.1 + len * a.sin());
            }
            let v = frame.from_page(q.0, q.1);
            (*moved.0, *moved.1) = (r3(v.0), r3(v.1));
        }
        (Element::Text(te), Geom::Arc { cx, cy, r, a0, a1, height, under, .. }) => {
            let mid = (a0 + a1) / 2.0;
            let turn = |a: f64| {
                let p = (cx + r * a.sin() + dx, cy - r * a.cos() + dy);
                normal_rad((p.0 - cx).atan2(cy - p.1) - a)
            };
            match (handle, &frame) {
                (Handle::Centre, f) if !is_line(te) => {
                    let p = circle_centre(f, te);
                    let q = f.from_page(p.0 + dx, p.1 + dy);
                    (te.cx, te.cy) = (r3(q.0), r3(q.1));
                }
                (Handle::Radius, _) => {
                    let dr = dx * mid.sin() - dy * mid.cos();
                    match &frame {
                        Frame::Amphora(_) if is_line(te) => te.d = r3(te.d + if te.from_bottom { dr } else { -dr }),
                        _ => te.r = r3((te.r + dr).max(MIN_RADIUS_MM)),
                    }
                }
                (Handle::AngleStart | Handle::AngleEnd, _) => {
                    let da = turn(if handle == Handle::AngleStart { a0 } else { a1 });
                    match &frame {
                        Frame::Amphora(_) if is_line(te) => te.offset = r3(te.offset + da * r),
                        _ => te.center_deg = r3(normal_deg(te.center_deg + da.to_degrees())),
                    }
                }
                (Handle::NW | Handle::NE | Handle::SE | Handle::SW, f) => {
                    let (sx, sy) = handle.sign();
                    // osnovnica prve vrstice in sredina besedila ostaneta na mestu
                    let base = match f {
                        Frame::Amphora(g) if is_line(te) => amphora_r(g, te),
                        _ => te.r.max(MIN_RADIUS_MM),
                    };
                    let (ri, ro) = arc_band(g).unwrap_or((r, r));
                    let (edge, rim) = (if sx < 0.0 { a0 } else { a1 }, if sy < 0.0 { ro } else { ri });
                    let (along, up) = ((edge - mid) * base, rim - base);
                    let p = (cx + rim * edge.sin() + dx, cy - rim * edge.cos() + dy);
                    let turn = normal_rad((p.0 - cx).atan2(cy - p.1) - edge);
                    let (to_along, to_up) = (along + turn * base, (p.0 - cx).hypot(p.1 - cy) - base);
                    if along == 0.0 {
                        return;
                    }
                    if keep_aspect {
                        let k = scale_text(te, (along * to_along + up * to_up) / (along * along + up * up));
                        te.wrap_width = r3(te.wrap_width * k);
                    } else {
                        let k = stretch_by(&mut te.stretch_x, to_along / along, 2.0 * along.abs());
                        te.wrap_width = r3(te.wrap_width * k);
                        // na strani brez spodnjih delov črk je rob okvirja na osnovnici, zato tam šteje cela višina
                        let side = height + under;
                        let f = if up.abs() > side / 2.0 { to_up / up } else { 1.0 + (to_up - up) * sy.signum() * -1.0 / side };
                        stretch_by(&mut te.stretch_y, f, side);
                    }
                }
                _ => return,
            }
        }
        (el, Geom::Box { cx, cy, w, h, rot_deg }) => {
            let (sx, sy) = handle.sign();
            if (sx, sy) == (0.0, 0.0) || w <= 0.0 || h <= 0.0 {
                return;
            }
            let (s, c) = rot_deg.to_radians().sin_cos();
            let page = |x: f64, y: f64| (cx + x * c - y * s, cy + x * s + y * c);
            // povečanje okvirja v njegovih lastnih oseh
            let (gx, gy) = (sx * (dx * c + dy * s), sy * (dy * c - dx * s));
            // sorazmerni faktor: premik ročaja, projiciran na smer od nasprotnega ročaja
            let (dw, dh) = (sx.abs() * w, sy.abs() * h);
            let f = 1.0 + (gx * dw + gy * dh) / (dw * dw + dh * dh);
            // nespremenljiva točka
            let fixed = page(-sx * w / 2.0, -sy * h / 2.0);
            let about = |p: (f64, f64), f: f64| (fixed.0 + f * (p.0 - fixed.0), fixed.1 + f * (p.1 - fixed.1));
            match el {
                Element::Image { x, y, w: ew, h: eh, .. } | Element::RectShape { x, y, w: ew, h: eh, .. } | Element::Path { x, y, w: ew, h: eh, .. } | Element::Barcode { x, y, w: ew, h: eh, .. } => {
                    let (nw, nh) = new_sides(w, h, gx, gy, f, keep_aspect);
                    let q = page(sx * (nw - w) / 2.0, sy * (nh - h) / 2.0);
                    let v = frame.from_page(q.0, q.1);
                    (*x, *y, *ew, *eh) = (r3(v.0), r3(v.1), r3(nw), r3(nh));
                }
                Element::EllipseShape { x, y, rx, ry, .. } => {
                    let (nw, nh) = new_sides(w, h, gx, gy, f, keep_aspect);
                    let q = page(sx * (nw - w) / 2.0, sy * (nh - h) / 2.0);
                    let v = frame.from_page(q.0, q.1);
                    (*x, *y, *rx, *ry) = (r3(v.0), r3(v.1), r3(nw / 2.0), r3(nh / 2.0));
                }
                Element::Text(te) => {
                    let (fx, fy) = if keep_aspect && sx != 0.0 && sy != 0.0 {
                        let f = scale_text(te, f);
                        (f, f)
                    } else {
                        let x = if sx == 0.0 { 1.0 } else { stretch_by(&mut te.stretch_x, 1.0 + gx / w, w) };
                        let y = if sy == 0.0 { 1.0 } else { stretch_by(&mut te.stretch_y, 1.0 + gy / h, h) };
                        (x, y)
                    };
                    te.wrap_width = r3(te.wrap_width * fx);
                    // sidro se premakne v oseh besedila, nasprotna stran okvirja ostane na mestu
                    let p = frame.to_page(te.x, te.y);
                    let (px, py) = (p.0 - fixed.0, p.1 - fixed.1);
                    let (ax, ay) = (fx * (px * c + py * s), fy * (py * c - px * s));
                    let q = (fixed.0 + ax * c - ay * s, fixed.1 + ax * s + ay * c);
                    let v = frame.from_page(q.0, q.1);
                    if te.fit_r > 0.0 {
                        te.fit_y = r3(te.fit_y + v.1 - te.y);
                    }
                    (te.x, te.y) = (r3(v.0), r3(v.1));
                }
                Element::BeeOutline { x, y, scale, .. } => {
                    let new = (*scale * f).clamp(0.1, 20.0);
                    if let Frame::Centred { .. } = frame {
                        let p = frame.to_page(*x, *y);
                        let q = about(p, new / *scale);
                        let v = frame.from_page(q.0, q.1);
                        (*x, *y) = (r3(v.0), r3(v.1));
                    }
                    *scale = r3(new);
                }
                Element::Bees { scale, .. } => *scale = r3((*scale * f).clamp(0.1, 20.0)),
                _ => return,
            }
        }
        _ => return,
    }
    finish(l);
}

fn new_sides(w: f64, h: f64, gx: f64, gy: f64, f: f64, keep: bool) -> (f64, f64) {
    if keep {
        let f = f.clamp(MIN_SIDE_MM / w.min(h), 2000.0 / w.max(h));
        (w * f, h * f)
    } else {
        ((w + gx).clamp(MIN_SIDE_MM, 2000.0), (h + gy).clamp(MIN_SIDE_MM, 2000.0))
    }
}

/// Zasuka plast na `deg` stopinj (+ v smeri urinega kazalca), z `snap` na večkratnik 15.
/// `pivot` = točka na strani, ki ostane na mestu (sredina okvirja); brez nje sidro elementa.
pub fn rotate_layer(t: &mut Template, idx: usize, pivot: Option<(f64, f64)>, deg: f64, snap: bool) {
    let shape = t.shape.clone();
    let Some(l) = t.elements.get_mut(idx) else { return };
    let Some(old) = rotation(&l.el, &shape) else { return };
    if !deg.is_finite() {
        return;
    }
    let new = r3(normal_deg(if snap { (deg / 15.0).round() * 15.0 } else { deg }));
    match &mut l.el {
        Element::Text(te) => {
            if let Some((px, py)) = pivot.filter(|p| finite(&[p.0, p.1])) {
                let f = Frame::new(&shape);
                let p = f.to_page(te.x, te.y);
                let (s, c) = (new - old).to_radians().sin_cos();
                let (dx, dy) = (p.0 - px, p.1 - py);
                let v = f.from_page(px + dx * c - dy * s, py + dx * s + dy * c);
                (te.x, te.y) = (r3(v.0), r3(v.1));
            }
            te.rotation = new;
        }
        Element::Image { rotation, .. } | Element::RectShape { rotation, .. } | Element::EllipseShape { rotation, .. } | Element::Path { rotation, .. } | Element::Barcode { rotation, .. } => *rotation = new,
        _ => return,
    }
    finish(l);
}

/// Kolikokrat je besedilo na nalepki pomanjšano zaradi omejitve širine (1 = ni).
pub fn shown_scale(te: &TextEl, g: &Geom, values: &Values) -> f64 {
    let runs: Vec<text::Run> = te
        .runs
        .iter()
        .map(|r| text::Run {
            text: fill(&r.text, values),
            family: r.font.clone(),
            weight: r.weight,
            italic: r.italic,
            size: r.size,
            tracking: r.tracking,
            color: String::new(),
            xscale: te.stretch_x.0,
        })
        .collect();
    // okvir se prilega črnilu, zato se z njim primerja črnilo
    let (left, right) = text::bearings(&runs);
    let shown = match *g {
        Geom::Box { w, .. } => w,
        Geom::Arc { r, a0, a1, .. } => (a1 - a0) * r,
        Geom::Whole => return 1.0,
    };
    let full = text::width(&runs) - left - right;
    if full <= 0.0 || shown <= 0.0 {
        return 1.0;
    }
    let ratio = (shown / full).min(1.0);
    // zoženje črk ne spremeni velikosti pisave
    if te.no_condense { ratio } else { (ratio / crate::render::MIN_CONDENSE).min(1.0) }
}

/// Besedilo z vstavljenimi podatki.
pub fn fill(s: &str, values: &Values) -> String {
    let mut out = s.to_string();
    if out.contains('{') {
        for (k, v) in values {
            out = out.replace(&format!("{{{k}}}"), v);
        }
    }
    out
}
