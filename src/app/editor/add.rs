//! Nove plasti s smiselnimi privzetimi vrednostmi za obliko nalepke.
use super::ops::{default_radius, parse_hex, safe_width_at, Frame, DEFAULT_MAX_DEG};
use crate::template::{normalize_nodes, Element, HoneyMode, Layer, Node, OrnamentKind, Place, RunDef, Shape, Stop, Symbology, Template, TextEl};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decor {
    Ornament(crate::template::OrnamentKind),
    Background,
    Field,
    Dots,
    Honeycomb,
    InnerLine,
    CutOutline,
    Traces,
    Bees,
    BeeOutline,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NewLayer {
    Text,
    TextTop,
    TextBottom,
    /// besedilo s podatkom iz `FIELDS` (mesto v seznamu)
    Field(usize),
    /// ime slike v mapi s slikami in razmerje širina : višina
    Image { file: String, aspect: f64 },
    Rect,
    Ellipse,
    Line,
    /// lik iz točk
    Path(Preset),
    Barcode(Symbology),
    Decor(Decor),
}

/// Pripravljeni liki.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Preset {
    Triangle,
    /// število krakov in razmerje notranjega polmera do zunanjega
    Star { points: u32, inner: f64 },
    Hexagon,
    Arrow,
    Heart,
    Drop,
}

/// Liki v meniju.
pub const SHAPES: &[(&str, Preset)] = &[
    ("Trikotnik", Preset::Triangle),
    ("Zvezda", Preset::Star { points: 5, inner: 0.45 }),
    ("Šestkotnik", Preset::Hexagon),
    ("Puščica", Preset::Arrow),
    ("Srce", Preset::Heart),
    ("Kaplja", Preset::Drop),
];

/// Kode v meniju.
pub const CODES: &[(&str, Symbology)] = &[("Črtna koda EAN-13", Symbology::Ean13), ("Črtna koda EAN-8", Symbology::Ean8), ("Koda QR", Symbology::Qr)];

/// Točke lika v poljubnih enotah (y navzdol); vsi liki so zaprti.
fn preset_nodes(p: Preset) -> Vec<Node> {
    let n = |x: f64, y: f64| Node::new(x, y);
    let curve = |x: f64, y: f64, hin: Option<[f64; 2]>, hout: Option<[f64; 2]>| Node { x, y, hin, hout, start: false };
    // točka na krogu; kot od vrha v smeri urinega kazalca
    let at = |r: f64, i: f64, of: f64| {
        let a = 2.0 * PI * i / of;
        n(r * a.sin(), -r * a.cos())
    };
    match p {
        Preset::Triangle => vec![n(0.0, -0.866), n(1.0, 0.866), n(-1.0, 0.866)],
        Preset::Star { points, inner } => {
            let k = points.clamp(3, 60);
            let inner = if inner.is_finite() { inner.clamp(0.05, 1.0) } else { 0.45 };
            (0..2 * k).map(|i| at(if i % 2 == 0 { 1.0 } else { inner }, i as f64, 2.0 * k as f64)).collect()
        }
        Preset::Hexagon => (0..6).map(|i| at(1.0, i as f64 + 0.5, 6.0)).collect(),
        Preset::Arrow => vec![n(0.0, 0.3), n(1.2, 0.3), n(1.2, 0.0), n(2.0, 0.6), n(1.2, 1.2), n(1.2, 0.9), n(0.0, 0.9)],
        // zareza zgoraj, okrogli krili z navpičnima bokoma in ostra konica
        Preset::Heart => vec![
            curve(0.0, 0.25, Some([0.09, 0.02]), Some([-0.09, 0.02])),
            curve(-0.5, 0.32, Some([-0.5, -0.04]), Some([-0.5, 0.6])),
            curve(0.0, 0.95, Some([-0.18, 0.74]), Some([0.18, 0.74])),
            curve(0.5, 0.32, Some([0.5, 0.6]), Some([0.5, -0.04])),
        ],
        Preset::Drop => vec![
            curve(0.0, -1.3, None, None),
            curve(0.8, 0.2, Some([0.35, -0.7]), Some([0.8, 0.642])),
            curve(0.0, 1.0, Some([0.442, 1.0]), Some([-0.442, 1.0])),
            curve(-0.8, 0.2, Some([-0.8, 0.642]), Some([-0.35, -0.7])),
        ],
    }
}

/// Točke lika v merah okvirja in njegovo razmerje širina : višina.
pub fn preset_points(p: Preset) -> (Vec<Node>, f64) {
    match normalize_nodes(&preset_nodes(p), true) {
        Some((_, w, h, points)) => (points, w / h),
        None => (Vec::new(), 1.0),
    }
}

/// Pripravljena besedila s podatki: (ime v meniju, vsebina).
pub const FIELDS: &[(&str, &str)] = &[
    ("Vrsta medu", "{VRSTA}"),
    ("Podnaslov (angleško ime)", "{podnaslov}"),
    ("Neto količina", "Neto količina: {kolicina}"),
    ("Rok uporabe", "Uporabno najmanj do {rok}"),
    ("Lot (serija)", "{lot}"),
    ("Država porekla", "Država porekla: {drzava}"),
    ("Polnilec z naslovom", "{oznaka}: {polnilec}"),
    ("Ime polnilca", "{ime}"),
    ("Naslov polnilca", "{naslov}"),
    ("Telefon polnilca", "{telefon}"),
    ("Navodilo, 1. vrstica", "{navodilo_1}"),
    ("Navodilo, 2. vrstica", "{navodilo_2}"),
    ("Vrsta brez besede med", "{vrsta_kratko}"),
    ("Lot brez črke L", "{lot_stevilka}"),
    ("Poreklo: pokrajina", "{poreklo}"),
    ("Ulica polnilca", "{ulica}"),
    ("Pošta in kraj polnilca", "{posta}"),
    ("Alkohol", "{alkohol}"),
    ("Hramba v hladilniku, 1. vrstica", "{hladilnik_1}"),
    ("Hramba v hladilniku, 2. vrstica", "{hladilnik_2}"),
];

/// Okrasi za meni. Zobčasto polje, pike in notranja črta sledijo obrisu vsake oblike,
/// čebelici pa stojita ob besedilu tudi na amfori.
pub fn decorations(shape: &Shape) -> Vec<(Decor, &'static str)> {
    let mut v = vec![
        (Decor::Background, "Ozadje"),
        (Decor::Field, "Zobčasto polje"),
        (Decor::Dots, "Pike ob robu"),
        (Decor::Honeycomb, "Satovje"),
        (Decor::InnerLine, "Notranja črta"),
        (Decor::Bees, "Čebelici ob besedilu"),
    ];
    if shape.is_centred() {
        v.push((Decor::BeeOutline, "Črtna čebelica"));
    } else {
        v.extend([
            (Decor::CutOutline, "Črta po robu reza"),
            (Decor::Traces, "Tiskane sledi"),
            (Decor::BeeOutline, "Črtna čebelica"),
        ]);
    }
    v
}

/// Okrasi iz menija, ki na tej obliki sledijo obrisu oziroma loku šele od različice 3.
pub fn outline_decorations(shape: &Shape) -> Vec<(Decor, &'static str)> {
    let lifted = |d: Decor| match shape {
        Shape::Round { .. } => false,
        Shape::Rect { .. } | Shape::Ellipse { .. } | Shape::Jar { .. } => matches!(d, Decor::Field | Decor::Dots | Decor::InnerLine),
        Shape::Amphora { .. } => d == Decor::Bees,
    };
    decorations(shape).into_iter().filter(|d| lifted(d.0)).collect()
}

/// Temna ali bela, kar se bolje vidi na ozadju dizajna.
pub(super) fn ink(t: &Template) -> String {
    let back = t.elements.iter().rev().filter(|l| l.visible).find_map(|l| match &l.el {
        Element::Background { stops, .. } | Element::Field { stops, .. } if !stops.is_empty() => Some(stops[0].color.clone()),
        Element::Background { color, .. } => Some(color.clone()),
        _ => None,
    });
    let dark = back.and_then(|c| parse_hex(&c)).is_some_and(|[r, g, b]| 0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64 <= 110.0);
    if dark { "#FFFFFF".into() } else { "#1A1A1A".into() }
}

/// Doda plast in vrne njeno mesto. Besedila, slike in liki pridejo na vrh, okrasi čez vso nalepko pa pod besedila.
pub fn add_layer(t: &mut Template, new: &NewLayer) -> usize {
    let shape = t.shape.sanitized();
    // na predtiskano nalepko se dotiskuje s črno
    let ink = if t.overprint.is_some() { "#000000".to_string() } else { ink(t) };
    // krajša mera nalepke
    let side = match shape {
        Shape::Round { diameter, .. } => diameter,
        Shape::Rect { width, height, .. } | Shape::Ellipse { width, height, .. } | Shape::Jar { width, height, .. } => width.min(height),
        Shape::Amphora { .. } => depth(&shape),
    };
    // sredina nalepke v merah predloge
    let (cx, cy) = if shape.is_centred() { (0.0, 0.0) } else { (0.0, r2(depth(&shape) / 2.0)) };
    let el = match new {
        NewLayer::Text => text(&shape, "Besedilo", 700, side, &ink, Place::Line),
        NewLayer::TextTop => circle_text(&shape, side, &ink, false),
        NewLayer::TextBottom => circle_text(&shape, side, &ink, true),
        NewLayer::Field(i) => {
            let content = FIELDS.get(*i).map_or("{vrsta}", |f| f.1);
            text(&shape, content, 700, side, &ink, Place::Line)
        }
        NewLayer::Image { file, aspect } => {
            let a = if aspect.is_finite() && *aspect > 0.0 { aspect.clamp(0.05, 20.0) } else { 1.0 };
            let box_side = side * 0.4;
            let (w, h) = if a >= 1.0 { (box_side, box_side / a) } else { (box_side * a, box_side) };
            Element::Image { file: file.clone(), x: cx, y: cy, w: r2(w), h: r2(h), rotation: 0.0 }
        }
        NewLayer::Rect => Element::RectShape {
            x: cx,
            y: cy,
            w: r2(side * 0.4),
            h: r2(side * 0.25),
            corner_r: 0.0,
            rotation: 0.0,
            fill: None,
            stroke: Some(ink),
            stroke_width: 0.4,
        },
        NewLayer::Ellipse => Element::EllipseShape {
            x: cx,
            y: cy,
            rx: r2(side * 0.2),
            ry: r2(side * 0.125),
            rotation: 0.0,
            fill: None,
            stroke: Some(ink),
            stroke_width: 0.4,
        },
        NewLayer::Line => {
            let h = r2(side * 0.25);
            Element::LineShape { x1: cx - h, y1: cy, x2: cx + h, y2: cy, stroke: ink, stroke_width: 0.4, dash: None }
        }
        NewLayer::Path(p) => {
            let (points, aspect) = preset_points(*p);
            let box_side = side * 0.35;
            let (w, h) = if aspect >= 1.0 { (box_side, box_side / aspect) } else { (box_side * aspect, box_side) };
            Element::Path { x: cx, y: cy, w: r2(w), h: r2(h), rotation: 0.0, closed: true, fill: Some("#F2B233".into()), stroke: None, stroke_width: 0.0, points }
        }
        NewLayer::Barcode(symbology) => {
            let (w, h, data) = match symbology {
                Symbology::Ean13 => {
                    let w = (side * 0.6).clamp(18.0, 31.0);
                    (w, w * 0.6, "383000000000")
                }
                Symbology::Ean8 => {
                    let w = (side * 0.45).clamp(16.0, 22.0);
                    (w, w * 0.75, "3830000")
                }
                Symbology::Qr => {
                    let w = (side * 0.35).clamp(12.0, 25.0);
                    (w, w, "{vrsta}, {kolicina}, lot {lot}, rok {rok_kratko}")
                }
            };
            Element::Barcode {
                x: cx,
                y: cy,
                w: r2(w),
                h: r2(h),
                rotation: 0.0,
                symbology: *symbology,
                data: data.into(),
                color: "#000000".into(),
                background: Some("#FFFFFF".into()),
                hide_digits: false,
            }
        }
        NewLayer::Decor(d) => decor(t, &shape, *d, ink),
    };
    let whole = |l: &Layer| {
        matches!(
            l.el,
            Element::Background { .. } | Element::Ornament { .. } | Element::Field { .. } | Element::Dots { .. } | Element::Honeycomb { .. } | Element::InnerLine { .. } | Element::CutOutline { .. } | Element::Traces { .. }
        )
    };
    let after = |f: &dyn Fn(&Layer) -> bool| t.elements.iter().rposition(f).map_or(0, |i| i + 1);
    let at = match new {
        NewLayer::Decor(Decor::Background) => after(&|l| matches!(l.el, Element::Background { .. })),
        NewLayer::Decor(Decor::Bees | Decor::BeeOutline) => t.elements.len(),
        NewLayer::Decor(_) => after(&whole),
        _ => t.elements.len(),
    };
    t.elements.insert(at, Layer::from(el.sanitized()));
    at
}

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn depth(shape: &Shape) -> f64 {
    match Frame::new(shape) {
        Frame::Amphora(g) => g.depth(),
        Frame::Centred { oy, .. } => 2.0 * oy,
    }
}

fn text(shape: &Shape, content: &str, weight: u16, side: f64, color: &str, place: Place) -> Element {
    let size = r2((side * 0.06).clamp(2.2, 8.0));
    let run = RunDef { text: content.into(), font: "barlow".into(), weight, italic: false, size, tracking: 0.0, color: color.into() };
    let base = TextEl { runs: vec![run], ..Default::default() };
    Element::Text(match place {
        // na amfori teče vsako besedilo vzdolž loka
        _ if !shape.is_centred() => TextEl { place: Place::Arc, d: r2(depth(shape) / 2.0), margin: 4.0, ..base },
        Place::ArcTop | Place::ArcBottom => TextEl { place, r: default_radius(shape), max_deg: DEFAULT_MAX_DEG, ..base },
        _ => {
            let y = r2(size * 0.35);
            TextEl { place: Place::Line, y, max_width: safe_width_at(shape, y), ..base }
        }
    })
}

/// Besedilo v krogu; na amfori s prosto postavljenim središčem na sredini globine.
fn circle_text(shape: &Shape, side: f64, color: &str, bottom: bool) -> Element {
    let place = if bottom { Place::ArcBottom } else { Place::ArcTop };
    let mut el = text(shape, "Besedilo v krogu", 700, side, color, place);
    if let (Element::Text(te), false) = (&mut el, shape.is_centred()) {
        let d = depth(shape);
        te.place = place;
        (te.r, te.cy, te.max_deg) = (r2(d * 0.4), r2(d / 2.0), DEFAULT_MAX_DEG);
        (te.d, te.margin) = (0.0, 0.0);
    }
    el
}

fn decor(t: &mut Template, shape: &Shape, d: Decor, ink: String) -> Element {
    let r = match shape {
        Shape::Round { diameter, .. } => diameter / 2.0,
        _ => 30.0,
    };
    // zobci, pike in notranja črta imajo na okrogli nalepki polmere, drugod odmike od roba
    let round = matches!(shape, Shape::Round { .. });
    let stop = |offset: f64, color: &str| Stop { offset, color: color.into() };
    let honey = || vec![stop(0.0, "#FFC83A"), stop(0.75, "#F8B42C"), stop(1.0, "#F0A21E")];
    match d {
        Decor::Ornament(kind) => {
            let (color, color2) = OrnamentKind::ALL.iter().find(|k| k.0 == kind).map_or(("#7A4E12", "#F0A81C"), |k| (k.2, k.3));
            Element::Ornament { kind, color: color.into(), color2: color2.into() }
        }
        Decor::Background => Element::Background { color: "#FFE7A8".into(), stops: Vec::new() },
        Decor::Field if round => {
            Element::Field { stops: honey(), r_base: r2(r * 0.9), r_tip: r2(r * 0.857), teeth: 64, inset: 0.0, pitch: 0.0, tooth: 0.0 }
        }
        Decor::Field => Element::Field { stops: honey(), r_base: 0.0, r_tip: 0.0, teeth: 0, inset: 2.6, pitch: 1.7, tooth: 1.25 },
        Decor::Dots if round => Element::Dots { color: "#FFC400".into(), dot_r: 0.32, r: r2(r * 0.948), count: 72, inset: 0.0, pitch: 0.0 },
        Decor::Dots => Element::Dots { color: "#FDC20C".into(), dot_r: 0.28, r: 0.0, count: 0, inset: 1.25, pitch: 1.7 },
        Decor::Honeycomb => Element::Honeycomb {
            mode: if shape.is_centred() { HoneyMode::Radial } else { HoneyMode::Sides },
            cell: 2.0,
            color: "#C98A20".into(),
            stroke_width: 0.2,
            fill: None,
            clip: None,
        },
        Decor::InnerLine => {
            // črta okrogle nalepke je zapisana v obliki; brez polmera se ne bi narisala
            if let Shape::Round { diameter, inner_r, .. } = &mut t.shape {
                if *inner_r <= 0.0 {
                    *inner_r = r2(*diameter * 0.42);
                }
            }
            let (top, side) = if round { (0.0, 0.0) } else { (2.0, 2.0) };
            Element::InnerLine { color: "#A50F0F".into(), width: 0.3, opacity: 1.0, top, bottom: top, side }
        }
        Decor::CutOutline => Element::CutOutline { color: ink, width: 0.2 },
        Decor::Traces => Element::Traces { colors: ["#C98A20".into(), "#A04C16".into()], pad_fill: "#FFE7A8".into() },
        Decor::Bees => {
            // ob podnaslovu, sicer ob vrsti medu, sicer ob katerem koli ravnem besedilu z oznako
            let named = |key: &str| {
                t.elements.iter().find_map(|l| match &l.el {
                    Element::Text(te) if matches!(te.place, Place::Line | Place::Arc) && !te.id.is_empty() && te.runs.iter().any(|r| r.text.contains(key)) => {
                        // na amfori je lega globina od zgornjega roba
                        let y = match shape {
                            Shape::Amphora { .. } if te.from_bottom => depth(shape) - te.d,
                            Shape::Amphora { .. } => te.d,
                            _ => te.y,
                        };
                        Some((te.id.clone(), y))
                    }
                    _ => None,
                })
            };
            let fallback = if shape.is_centred() { 0.0 } else { depth(shape) / 2.0 };
            let (anchor, y) = named("{podnaslov}").or_else(|| named("{VRSTA}")).or_else(|| named("{vrsta}")).unwrap_or((String::new(), fallback));
            Element::Bees { anchor, gap: 4.0, y: r2(y - 0.7), scale: 0.8, trail: true }
        }
        Decor::BeeOutline => Element::BeeOutline { color: "#A04C16".into(), scale: 1.25, x: 0.0, y: 0.0, d: if shape.is_centred() { 0.0 } else { r2(depth(shape) / 2.0) } },
    }
}
