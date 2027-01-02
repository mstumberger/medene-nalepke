//! Vzorčni podatki, lega besedila, barve in številske lastnosti.
use super::*;
// ---------- podatki ----------

/// Podatki, ki jih lahko vsebuje besedilo: (vezava, opis).
pub const BINDINGS: &[(&str, &str)] = &[
    ("vrsta", "Vrsta medu"),
    ("VRSTA", "Vrsta medu (velike črke)"),
    ("podnaslov", "Podnaslov (angleško ime)"),
    ("kolicina", "Neto količina"),
    ("rok", "Rok uporabe"),
    ("rok_kratko", "Rok uporabe (kratek zapis)"),
    ("lot", "Lot (serija)"),
    ("drzava", "Država porekla"),
    ("DRZAVA", "Država porekla (velike črke)"),
    ("oznaka", "Oznaka polnilca (Polnil)"),
    ("polnilec", "Polnilec: ime, naslov, telefon"),
    ("ime", "Ime polnilca"),
    ("naslov", "Naslov polnilca"),
    ("telefon", "Telefon polnilca"),
    ("naslov_tel", "Naslov in telefon"),
    ("stevilka", "Registrska številka čebelarja"),
    ("vrsta_kratko", "Vrsta brez besede med (cvetlični)"),
    ("lot_stevilka", "Lot brez črke L"),
    ("poreklo", "Poreklo: pokrajina (gorenjski)"),
    ("ulica", "Naslov: ulica"),
    ("posta", "Naslov: pošta in kraj"),
    ("alkohol", "Alkohol (12 % vol)"),
    ("hladilnik_1", "Hramba v hladilniku, 1. vrstica"),
    ("hladilnik_2", "Hramba v hladilniku, 2. vrstica"),
    ("navodilo", "Navodilo (v eni vrstici)"),
    ("navodilo_1", "Navodilo, 1. vrstica"),
    ("navodilo_2", "Navodilo, 2. vrstica"),
];

/// Vstavi `{key}` na mesto kazalca (v znakih; brez njega na konec). Vrne novo mesto kazalca.
pub fn insert_binding(text: &mut String, key: &str, cursor: Option<usize>) -> usize {
    let n = text.chars().count();
    let at = cursor.unwrap_or(n).min(n);
    let byte = text.char_indices().nth(at).map_or(text.len(), |(b, _)| b);
    let tag = format!("{{{key}}}");
    text.insert_str(byte, &tag);
    at + tag.chars().count()
}

/// Vsebina za urejanje: prazna polja dobijo vzorčne podatke, da je vsako besedilo vidno.
pub fn sample_fields(base: &Fields, kind: Option<&str>, quantity: Option<&str>) -> Fields {
    let mut f = base.clone();
    if let Some(k) = kind {
        if k != f.kind {
            f.subtitle = english_for(k).unwrap_or(&f.subtitle).to_string();
        }
        f.kind = k.to_string();
    }
    if let Some(q) = quantity {
        f.quantity = q.to_string();
    }
    let sample = Fields::default();
    let put = |v: &mut String, s: &str| {
        if v.trim().is_empty() {
            *v = s.to_string();
        }
    };
    put(&mut f.kind, &sample.kind);
    put(&mut f.subtitle, &sample.subtitle);
    f.subtitle_on = true;
    put(&mut f.quantity, &sample.quantity);
    put(&mut f.lot, &sample.lot);
    put(&mut f.country, &sample.country);
    put(&mut f.packer_label, &sample.packer_label);
    put(&mut f.packer_name, "Janez Novak");
    put(&mut f.packer_address, "Glavna ulica 1, 1000 Ljubljana");
    put(&mut f.packer_phone, "01 234 56 78");
    put(&mut f.note, &sample.note);
    if !f.best_before.is_valid() {
        f.best_before = sample.best_before;
    }
    f
}

// ---------- pretvorba lege besedila ----------

/// Širina nalepke znotraj varnega roba na višini `y` od središča.
pub fn safe_width_at(shape: &Shape, y: f64) -> f64 {
    let half = |a: f64, b: f64| {
        let (a, b) = (a / 2.0 - SAFE_MM, b / 2.0 - SAFE_MM);
        if a <= 0.0 || b <= 0.0 { 0.0 } else { a * (1.0 - (y / b).powi(2)).max(0.0).sqrt() }
    };
    let w = match shape.sanitized() {
        Shape::Round { diameter: d, .. } => 2.0 * half(d, d),
        Shape::Ellipse { width, height, .. } => 2.0 * half(width, height),
        Shape::Rect { width, .. } => width - 2.0 * SAFE_MM,
        Shape::Amphora { width, .. } => width * 0.85,
        Shape::Jar { .. } => Jar::of(shape).map_or(0.0, |g| g.width_at(y)) - 2.0 * SAFE_MM,
    };
    r3(w.max(5.0))
}

/// Privzeti polmer besedila v krogu: 75 % polmera reza oziroma polovice krajše stranice.
pub fn default_radius(shape: &Shape) -> f64 {
    let side = match shape.sanitized() {
        Shape::Round { diameter, .. } => diameter,
        Shape::Rect { width, height, .. } | Shape::Ellipse { width, height, .. } | Shape::Jar { width, height, .. } => width.min(height),
        Shape::Amphora { width, .. } => width,
    };
    r3((side / 2.0 * 0.75).max(MIN_RADIUS_MM))
}

/// Največji razpon novega besedila v krogu.
pub const DEFAULT_MAX_DEG: f64 = 250.0;

/// Preklopi besedilo med ravno vrstico in krogom (zgoraj, spodaj). Vsebina in slog ostaneta;
/// sredina besedila ostane približno na istem mestu. Na amfori preklaplja med robom in krogom
/// s prosto postavljenim središčem.
pub fn set_place(t: &mut Template, idx: usize, place: Place) {
    if let Frame::Amphora(g) = Frame::new(&t.shape) {
        set_place_amphora(t, idx, &g, place);
        return;
    }
    let shape = t.shape.clone();
    let Some(l) = t.elements.get_mut(idx) else { return };
    let Element::Text(te) = &mut l.el else { return };
    let from_line = is_line(te);
    match place {
        Place::Line | Place::Arc => {
            if from_line {
                return;
            }
            let a = te.center_deg.to_radians() + if te.place == Place::ArcBottom { PI } else { 0.0 };
            te.x = r3(te.cx + te.r * a.sin());
            te.y = r3(te.cy - te.r * a.cos());
            te.rotation = r3(normal_deg(te.center_deg));
            te.align = Default::default();
            te.max_width = safe_width_at(&shape, te.y);
            te.fit_r = 0.0;
            te.fit_y = 0.0;
            te.place = Place::Line;
        }
        Place::ArcTop | Place::ArcBottom => {
            if from_line {
                // vrstica dovolj visoko oziroma nizko ostane na svojem mestu, sicer privzeti polmer
                let r = if place == Place::ArcTop { -te.y } else { te.y };
                let full = default_radius(&shape);
                te.r = if te.x == 0.0 && r >= full * 0.4 { r } else { full };
                (te.cx, te.cy, te.center_deg) = (0.0, 0.0, 0.0);
                if te.max_deg <= 0.0 {
                    te.max_deg = DEFAULT_MAX_DEG;
                }
            }
            te.place = place;
        }
    }
    finish(l);
}

fn set_place_amphora(t: &mut Template, idx: usize, g: &Amph, place: Place) {
    let Some(l) = t.elements.get_mut(idx) else { return };
    let Element::Text(te) = &mut l.el else { return };
    match place {
        Place::ArcTop | Place::ArcBottom => {
            if is_line(te) {
                te.r = r3(g.depth() * 0.4);
                (te.cx, te.cy, te.center_deg) = (0.0, r3(g.depth() / 2.0), 0.0);
                if te.max_deg <= 0.0 {
                    te.max_deg = DEFAULT_MAX_DEG;
                }
            }
            te.place = place;
        }
        Place::Line | Place::Arc => {
            if !is_line(te) {
                (te.d, te.offset, te.from_bottom) = (r3(g.depth() / 2.0), 0.0, false);
                te.place = Place::Arc;
            }
        }
    }
    finish(l);
}

// ---------- barve ----------

/// "#RRGGBB" ali "RRGGBB" (tudi "#RGB") v velike črke; drugo ni veljavna barva.
pub fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let s = s.trim();
    let h = s.strip_prefix('#').unwrap_or(s);
    if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = |a: &str| u8::from_str_radix(a, 16).ok();
    match h.len() {
        6 => Some([n(&h[0..2])?, n(&h[2..4])?, n(&h[4..6])?]),
        3 => Some([n(&h[0..1])? * 17, n(&h[1..2])? * 17, n(&h[2..3])? * 17]),
        _ => None,
    }
}

pub fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// Barve elementa z opisom.
pub enum ColorRef<'a> {
    Always(&'a mut String),
    /// lahko je tudi brez barve
    Optional(&'a mut Option<String>),
}

/// Vse barve elementa razen prelivov in nizov besedila.
pub fn colors(el: &mut Element) -> Vec<(&'static str, ColorRef<'_>)> {
    use ColorRef::{Always, Optional};
    match el {
        Element::Background { color, stops } if stops.is_empty() => vec![("Barva", Always(color))],
        Element::Ornament { color, color2, .. } => vec![("Barva", Always(color)), ("Druga barva", Always(color2))],
        Element::Dots { color, .. } => vec![("Barva pik", Always(color))],
        Element::Honeycomb { color, mode, fill, .. } => {
            let mut v = vec![("Barva črt", Always(color))];
            if *mode == crate::template::HoneyMode::Warm {
                v.push(("Med v celicah", Optional(fill)));
            }
            v
        }
        Element::InnerLine { color, .. } | Element::CutOutline { color, .. } | Element::BeeOutline { color, .. } => vec![("Barva črte", Always(color))],
        Element::Traces { colors: [a, b], pad_fill } => vec![("Zgornja sled", Always(a)), ("Spodnja sled", Always(b)), ("Krogec", Always(pad_fill))],
        Element::Text(t) => vec![("Obroba črk", Optional(&mut t.stroke))],
        Element::Path { fill, stroke, .. } => vec![("Polnilo", Optional(fill)), ("Obroba", Optional(stroke))],
        Element::Barcode { color, background, .. } => vec![("Barva kode", Always(color)), ("Podlaga", Optional(background))],
        Element::RectShape { fill, stroke, .. } | Element::EllipseShape { fill, stroke, .. } => vec![("Polnilo", Optional(fill)), ("Obroba", Optional(stroke))],
        Element::LineShape { stroke, .. } => vec![("Barva črte", Always(stroke))],
        _ => Vec::new(),
    }
}

/// Barve, ki so že v dizajnu (brez ponovitev, največ 24), na koncu črna in bela.
pub fn used_colors(t: &Template) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |c: &str| {
        if let Some(c) = parse_hex(c).map(hex) {
            if !out.contains(&c) {
                out.push(c);
            }
        }
    };
    for l in &t.elements {
        let mut el = l.el.clone();
        match &el {
            Element::Text(te) => te.runs.iter().for_each(|r| add(&r.color)),
            Element::Background { stops, .. } | Element::Field { stops, .. } => stops.iter().for_each(|s| add(&s.color)),
            _ => {}
        }
        l.style.gradient.iter().flat_map(|g| &g.stops).for_each(|s| add(&s.color));
        for (_, c) in colors(&mut el) {
            match c {
                ColorRef::Always(c) => add(c),
                ColorRef::Optional(c) => c.iter().for_each(|c| add(c)),
            }
        }
    }
    out.retain(|c| c != "#000000" && c != "#FFFFFF");
    out.truncate(22);
    out.extend(["#000000".to_string(), "#FFFFFF".to_string()]);
    out
}

// ---------- številske lastnosti ----------

pub enum Value<'a> {
    Float(&'a mut f64),
    Count(&'a mut u32),
}

/// Številska lastnost elementa z opisom in smiselnimi mejami.
pub struct Param<'a> {
    pub label: &'static str,
    pub unit: &'static str,
    pub lo: f64,
    pub hi: f64,
    pub step: f64,
    pub value: Value<'a>,
}

impl Param<'_> {
    pub fn get(&self) -> f64 {
        match &self.value {
            Value::Float(v) => **v,
            Value::Count(v) => **v as f64,
        }
    }
    /// Nastavi vrednost v mejah; NaN in neskončno se ne upoštevata.
    pub fn set(&mut self, v: f64) {
        if !v.is_finite() {
            return;
        }
        let v = v.clamp(self.lo, self.hi);
        match &mut self.value {
            Value::Float(x) => **x = v,
            Value::Count(x) => **x = v.round() as u32,
        }
    }
}

fn p<'a>(label: &'static str, value: &'a mut f64, lo: f64, hi: f64, step: f64) -> Param<'a> {
    Param { label, unit: " mm", lo, hi, step, value: Value::Float(value) }
}

/// Številske lastnosti elementa, ki imajo na tej obliki nalepke učinek (besedilo ima svojo ploščo).
pub fn params<'a>(el: &'a mut Element, shape: &Shape) -> Vec<Param<'a>> {
    let round = shape.is_centred();
    let pos = 500.0;
    let deg = |value: &'a mut f64| Param { label: "Zasuk", unit: "°", lo: -180.0, hi: 180.0, step: 1.0, value: Value::Float(value) };
    let factor = |value: &'a mut f64| Param { label: "Velikost", unit: " x", lo: 0.1, hi: 20.0, step: 0.02, value: Value::Float(value) };
    let around = matches!(shape, Shape::Round { .. });
    let count = |label, value: &'a mut u32, lo: f64| Param { label, unit: "", lo, hi: 400.0, step: 1.0, value: Value::Count(value) };
    // na amfori x teče vzdolž loka, y pa je globina
    let (xl, yl) = if round { ("Levo - desno", "Gor - dol") } else { ("Vzdolž loka", "Od zgornjega roba") };
    match el {
        Element::Field { r_base, r_tip, teeth, inset, pitch, tooth, .. } => {
            if around {
                vec![
                    p("Polmer med zobci", r_base, 1.0, 300.0, 0.1),
                    p("Polmer konic", r_tip, 1.0, 300.0, 0.1),
                    count("Število zobcev", teeth, 3.0),
                ]
            } else {
                vec![
                    p("Odmik od roba", inset, 0.0, 30.0, 0.05),
                    p("Razmik zobcev", pitch, 0.3, 20.0, 0.05),
                    p("Globina zobcev", tooth, 0.0, 10.0, 0.05),
                ]
            }
        }
        Element::Ornament { .. } => Vec::new(),
        Element::Dots { dot_r, r, count: n, inset, pitch, .. } => {
            let mut v = vec![p("Polmer pike", dot_r, 0.05, 10.0, 0.02)];
            if around {
                v.extend([p("Polmer kroga s pikami", r, 0.5, 300.0, 0.1), count("Število pik", n, 1.0)]);
            } else {
                v.extend([p("Odmik od roba", inset, 0.0, 30.0, 0.05), p("Razmik pik", pitch, 0.3, 20.0, 0.05)]);
            }
            v
        }
        Element::Honeycomb { cell, stroke_width, clip, .. } => {
            let mut v = vec![p("Velikost celice", cell, 0.5, 30.0, 0.05), p("Debelina črt", stroke_width, 0.02, 5.0, 0.01)];
            if let (Some([a, b, c]), false) = (clip, round) {
                v.extend([
                    p("Odmik zgoraj", a, 0.0, 40.0, 0.1),
                    p("Odmik spodaj", b, 0.0, 40.0, 0.1),
                    p("Odmik ob straneh", c, 0.0, 40.0, 0.1),
                ]);
            }
            v
        }
        Element::InnerLine { width, opacity, top, bottom, side, .. } => {
            let mut v = vec![
                p("Debelina črte", width, 0.05, 10.0, 0.05),
                Param { label: "Vidnost črte", unit: "", lo: 0.0, hi: 1.0, step: 0.01, value: Value::Float(opacity) },
            ];
            if !around {
                v.extend([
                    p("Odmik zgoraj", top, 0.0, 40.0, 0.1),
                    p("Odmik spodaj", bottom, 0.0, 40.0, 0.1),
                    p("Odmik ob straneh", side, 0.0, 40.0, 0.1),
                ]);
            }
            v
        }
        Element::CutOutline { width, .. } => vec![p("Debelina črte", width, 0.05, 10.0, 0.05)],
        Element::Bees { gap, y, scale, .. } => {
            vec![p("Odmik od besedila", gap, -50.0, 100.0, 0.1), p("Gor - dol", y, -pos, pos, 0.1), factor(scale)]
        }
        Element::BeeOutline { scale, x, y, d, .. } => {
            let mut v = vec![factor(scale)];
            if round {
                v.extend([p(xl, x, -pos, pos, 0.1), p(yl, y, -pos, pos, 0.1)]);
            } else {
                v.push(p(yl, d, -20.0, pos, 0.1));
            }
            v
        }
        Element::Image { x, y, w, h, rotation, .. } => {
            vec![p(xl, x, -pos, pos, 0.1), p(yl, y, -pos, pos, 0.1), p("Širina", w, MIN_SIDE_MM, 1000.0, 0.1), p("Višina", h, MIN_SIDE_MM, 1000.0, 0.1), deg(rotation)]
        }
        Element::RectShape { x, y, w, h, corner_r, rotation, stroke_width, .. } => vec![
            p(xl, x, -pos, pos, 0.1),
            p(yl, y, -pos, pos, 0.1),
            p("Širina", w, MIN_SIDE_MM, 1000.0, 0.1),
            p("Višina", h, MIN_SIDE_MM, 1000.0, 0.1),
            p("Zaobljenost vogalov", corner_r, 0.0, 500.0, 0.1),
            deg(rotation),
            p("Debelina obrobe", stroke_width, 0.0, 50.0, 0.05),
        ],
        Element::EllipseShape { x, y, rx, ry, rotation, stroke_width, .. } => vec![
            p(xl, x, -pos, pos, 0.1),
            p(yl, y, -pos, pos, 0.1),
            p("Polovična širina", rx, MIN_SIDE_MM / 2.0, 500.0, 0.1),
            p("Polovična višina", ry, MIN_SIDE_MM / 2.0, 500.0, 0.1),
            deg(rotation),
            p("Debelina obrobe", stroke_width, 0.0, 50.0, 0.05),
        ],
        Element::LineShape { x1, y1, x2, y2, stroke_width, dash, .. } => {
            let mut v = vec![
                p("Začetek: levo - desno", x1, -pos, pos, 0.1),
                p("Začetek: gor - dol", y1, -pos, pos, 0.1),
                p("Konec: levo - desno", x2, -pos, pos, 0.1),
                p("Konec: gor - dol", y2, -pos, pos, 0.1),
                p("Debelina črte", stroke_width, 0.02, 50.0, 0.05),
            ];
            if let Some([a, b]) = dash {
                v.extend([p("Dolžina črtice", a, 0.1, 100.0, 0.05), p("Presledek", b, 0.1, 100.0, 0.05)]);
            }
            v
        }
        Element::Path { x, y, w, h, rotation, stroke_width, .. } => vec![
            p(xl, x, -pos, pos, 0.1),
            p(yl, y, -pos, pos, 0.1),
            p("Širina", w, MIN_SIDE_MM, 1000.0, 0.1),
            p("Višina", h, MIN_SIDE_MM, 1000.0, 0.1),
            deg(rotation),
            p("Debelina obrobe", stroke_width, 0.0, 50.0, 0.05),
        ],
        Element::Barcode { x, y, w, h, rotation, .. } => {
            vec![p(xl, x, -pos, pos, 0.1), p(yl, y, -pos, pos, 0.1), p("Širina", w, MIN_SIDE_MM, 1000.0, 0.1), p("Višina", h, MIN_SIDE_MM, 1000.0, 0.1), deg(rotation)]
        }
        Element::Background { .. } | Element::Traces { .. } | Element::Text(_) => Vec::new(),
    }
}

/// Stranici slike ali lika.
pub fn sides(el: &Element) -> Option<(f64, f64)> {
    match el {
        Element::Image { w, h, .. } | Element::RectShape { w, h, .. } | Element::Path { w, h, .. } | Element::Barcode { w, h, .. } => Some((*w, *h)),
        Element::EllipseShape { rx, ry, .. } => Some((*rx, *ry)),
        _ => None,
    }
}

/// Če se je od `before` spremenila ena stranica, drugo prilagodi v enakem razmerju.
pub fn keep_sides(el: &mut Element, before: (f64, f64)) {
    if let Element::Image { w, h, .. } | Element::RectShape { w, h, .. } | Element::EllipseShape { rx: w, ry: h, .. } | Element::Path { w, h, .. } | Element::Barcode { w, h, .. } = el {
        if before.0 <= 0.0 || before.1 <= 0.0 {
            return;
        }
        if *w != before.0 {
            *h = r3((before.1 * *w / before.0).clamp(MIN_SIDE_MM / 2.0, 1000.0));
        } else if *h != before.1 {
            *w = r3((before.0 * *h / before.1).clamp(MIN_SIDE_MM / 2.0, 1000.0));
        }
    }
}

/// Mere oblike nalepke.
pub fn shape_params(shape: &mut Shape) -> Vec<Param<'_>> {
    match shape {
        Shape::Round { diameter, bleed, .. } => vec![p("Premer", diameter, 10.0, 300.0, 0.5), p("Preliv", bleed, 0.0, 10.0, 0.1)],
        Shape::Rect { width, height, corner_r, bleed } => vec![
            p("Širina", width, 10.0, 300.0, 0.5),
            p("Višina", height, 10.0, 300.0, 0.5),
            p("Zaobljenost vogalov", corner_r, 0.0, 150.0, 0.1),
            p("Preliv", bleed, 0.0, 10.0, 0.1),
        ],
        Shape::Ellipse { width, height, bleed } => {
            vec![p("Širina", width, 10.0, 300.0, 0.5), p("Višina", height, 10.0, 300.0, 0.5), p("Preliv", bleed, 0.0, 10.0, 0.1)]
        }
        Shape::Amphora { width, margin } => vec![p("Širina zgoraj", width, 30.0, 200.0, 0.5), p("Rob okrog reza", margin, 0.0, 10.0, 0.1)],
        Shape::Jar { width, height, bleed, .. } => {
            vec![p("Širina", width, 10.0, 300.0, 0.5), p("Višina", height, 10.0, 300.0, 0.5), p("Preliv", bleed, 0.0, 10.0, 0.1)]
        }
    }
}

/// Mere, ki sledijo širini nalepke za kozarec: ob spremembi širine ostanejo v istem razmerju.
pub fn keep_ratio(before: f64, after: f64, rest: [&mut f64; 4]) {
    if before > 0.0 && after > 0.0 && before != after && (after / before).is_finite() {
        rest.into_iter().for_each(|v| *v = r5(*v * after / before));
    }
}

/// Nalepki za kozarec, ki je bila prej široka `before` mm, prilagodi loka, vogale in izboklino; drugih
/// oblik ne spremeni.
pub fn follow_width(shape: &mut Shape, before: f64) {
    if let Shape::Jar { width, top_sag, bottom_sag, corner_r, bump_r, .. } = shape {
        keep_ratio(before, *width, [top_sag, bottom_sag, corner_r, bump_r]);
    }
}

/// Širina nalepke za kozarec (drugod 0), za `follow_width`.
pub fn jar_width(shape: &Shape) -> f64 {
    if let Shape::Jar { width, .. } = shape { *width } else { 0.0 }
}

/// Nalepki za kozarec nastavi širino in v razmerju z njo druge mere razen višine.
pub fn resize_jar(shape: &mut Shape, to: f64) {
    let before = jar_width(shape);
    if let Shape::Jar { width, .. } = shape {
        *width = to;
    }
    follow_width(shape, before);
}

/// Mere notranje črte okrogle nalepke; satovje sega do nje.
pub fn inner_params(shape: &mut Shape) -> Vec<Param<'_>> {
    match shape {
        Shape::Round { inner_r, open_deg, low_r, .. } => vec![
            p("Polmer črte", inner_r, 0.0, 150.0, 0.1),
            Param { label: "Konec črte od vrha (0 = cel krog)", unit: "°", lo: 0.0, hi: 180.0, step: 1.0, value: Value::Float(open_deg) },
            p("Polmer polja spodaj", low_r, 0.0, 150.0, 0.1),
        ],
        _ => Vec::new(),
    }
}

// ---------- pisave ----------

/// Najbližji rez družine: najprej enak nagib, nato najbližja debelina.
pub fn nearest_face(faces: &[(u16, bool)], weight: u16, italic: bool) -> Option<(u16, bool)> {
    faces.iter().copied().min_by_key(|(w, i)| (*i != italic, w.abs_diff(weight)))
}

pub fn face_name(weight: u16, italic: bool) -> String {
    let w = match weight {
        0..=349 => "Tanka",
        350..=449 => "Običajna",
        450..=549 => "Srednja",
        550..=649 => "Polkrepka",
        650..=749 => "Krepka",
        750..=849 => "Zelo krepka",
        _ => "Najkrepkejša",
    };
    format!("{w}{} ({weight})", if italic { " ležeča" } else { "" })
}

/// "barlow-condensed" -> "Barlow Condensed"; imena uvoženih pisav ostanejo.
pub fn family_label(name: &str) -> String {
    if let Some(label) = crate::fonts::label(name) {
        return label.to_string();
    }
    if name.chars().any(|c| c.is_uppercase() || c == ' ') {
        return name.to_string();
    }
    name.split('-')
        .map(|w| {
            // kratice v imenih pisav
            if ["eb", "im", "sc"].contains(&w) {
                return w.to_uppercase();
            }
            let mut c = w.chars();
            c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
        })
        .collect::<Vec<String>>()
        .join(" ")
}

// ---------- lastnosti besedila ----------

/// Lega besedila (odvisna od oblike nalepke in od tega, ali je ravno ali v krogu).
pub fn text_params<'a>(te: &'a mut TextEl, shape: &Shape) -> Vec<Param<'a>> {
    let deg = |label, value: &'a mut f64| Param { label, unit: "°", lo: -180.0, hi: 180.0, step: 1.0, value: Value::Float(value) };
    if !shape.is_centred() && is_line(te) {
        let edge = if te.from_bottom { "Od spodnjega roba" } else { "Od zgornjega roba" };
        return vec![p(edge, &mut te.d, -20.0, 500.0, 0.05), p("Vzdolž loka", &mut te.offset, -500.0, 500.0, 0.1)];
    }
    if is_line(te) {
        return vec![p("Levo - desno", &mut te.x, -500.0, 500.0, 0.1), p("Gor - dol", &mut te.y, -500.0, 500.0, 0.1), deg("Zasuk", &mut te.rotation)];
    }
    vec![
        p("Polmer kroga", &mut te.r, MIN_RADIUS_MM, 500.0, 0.1),
        deg("Zasuk po krogu", &mut te.center_deg),
        p("Središče: levo - desno", &mut te.cx, -500.0, 500.0, 0.1),
        p("Središče: gor - dol", &mut te.cy, -500.0, 500.0, 0.1),
    ]
}

/// Prostor za besedilo; daljše besedilo se pomanjša. 0 = brez omejitve.
pub fn limit_params<'a>(te: &'a mut TextEl, shape: &Shape) -> Vec<Param<'a>> {
    if !shape.is_centred() && is_line(te) {
        return vec![p("Odmik od stranic", &mut te.margin, 0.0, 60.0, 0.1)];
    }
    if is_line(te) {
        return vec![
            p("Največja širina", &mut te.max_width, 0.0, 500.0, 0.5),
            p("Polmer kroga, v katerem ostane", &mut te.fit_r, 0.0, 500.0, 0.1),
            p("Višina v tem krogu", &mut te.fit_y, -500.0, 500.0, 0.1),
        ];
    }
    vec![Param { label: "Največji razpon", unit: "°", lo: 0.0, hi: 360.0, step: 1.0, value: Value::Float(&mut te.max_deg) }]
}

/// Velikost, razmik in obroba enega niza.
pub fn run_params(r: &mut crate::template::RunDef) -> Vec<Param<'_>> {
    vec![
        p("Velikost", &mut r.size, MIN_SIZE_MM, MAX_SIZE_MM, 0.05),
        Param { label: "Razmik med črkami", unit: "", lo: -0.2, hi: 2.0, step: 0.01, value: Value::Float(&mut r.tracking) },
    ]
}

/// Spremeni, na kateri del besedila se nanaša x; besedilo ostane na mestu.
/// `ink` = širina črnila (`render::Fit::ink`), ker se poravna črnilo in ne okvir.
pub fn set_align(te: &mut TextEl, g: &Geom, ink: f64, align: Align) {
    let Geom::Box { .. } = *g else { return };
    let at = |a: Align| match a {
        Align::Left => -ink / 2.0,
        Align::Center => 0.0,
        Align::Right => ink / 2.0,
    };
    let d = at(align) - at(te.align);
    let (s, c) = te.rotation.to_radians().sin_cos();
    te.x = r3(te.x + d * c);
    te.y = r3(te.y + d * s);
    te.align = align;
}

/// Oznaka besedila, na katero se sklicujejo čebelice in znak; če je nima, dobi novo.
pub fn ensure_text_id(t: &mut Template, idx: usize) -> Option<String> {
    let used: Vec<String> = t
        .elements
        .iter()
        .filter_map(|l| match &l.el {
            Element::Text(te) => Some(te.id.clone()),
            _ => None,
        })
        .collect();
    let Element::Text(te) = &mut t.elements.get_mut(idx)?.el else { return None };
    if te.id.is_empty() {
        te.id = (1..).map(|n| format!("besedilo-{n}")).find(|n| !used.contains(n))?;
    }
    Some(te.id.clone())
}
