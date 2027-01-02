//! Predloga nalepke: oblika + seznam elementov (TOML). Vgrajene predloge so v `templates/`,
//! uporabnikove v mapi z nastavitvami, zato se nova predloga doda brez prevajanja.
use crate::model::Group;
use crate::reference::{Reference, MAX_REFERENCES};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

fn d_true() -> bool { true }
fn one() -> f64 { 1.0 }
fn black() -> String { "#000000".into() }
fn is_zero(v: &f64) -> bool { *v == 0.0 }
fn is_true(v: &bool) -> bool { *v }
fn is_false(v: &bool) -> bool { !*v }
fn is_no_group(v: &u32) -> bool { *v == 0 }
fn is_one(v: &f64) -> bool { *v == 1.0 }

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Template {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub shape: Shape,
    /// predtiskana nalepka: natisne se samo besedilo
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overprint: Option<Overprint>,
    #[serde(rename = "element", default)]
    pub elements: Vec<Layer>,
    /// predloge za poravnavo: samo na zaslonu, nikoli na tisku
    #[serde(rename = "reference", default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<Reference>,
}

/// Kar je na kupljeni nalepki že natisnjeno, zato tega naše besedilo ne ponovi.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Fixed {
    /// ime izdelka ("cvetlični MED", "MEDICA", "CVETNI PRAH")
    Ime,
    /// besede "Uporabno najmanj do"
    Rok,
    /// črka L pred številko lota
    Lot,
}

impl Fixed {
    pub const ALL: [(Fixed, &'static str); 3] =
        [(Fixed::Ime, "Ime izdelka"), (Fixed::Rok, "Besede »Uporabno najmanj do«"), (Fixed::Lot, "Črka L pred lotom")];
}

/// Podatki o predtiskani nalepki.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Overprint {
    /// za kateri izdelek je nalepka
    pub group: Group,
    /// oznaka pole, za katero so lege izmerjene; "" = katera koli enako velika
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sheet: String,
    /// običajna količina na tej nalepki, npr. "900 g"
    #[serde(skip_serializing_if = "String::is_empty")]
    pub quantity: String,
    /// že natisnjena država porekla; "" = države na nalepki še ni
    #[serde(skip_serializing_if = "String::is_empty")]
    pub country: String,
    pub printed: Vec<Fixed>,
}

impl Overprint {
    pub fn has(&self, f: Fixed) -> bool {
        self.printed.contains(&f)
    }
    fn sanitized(&self) -> Overprint {
        let short = |s: &str| s.chars().filter(|c| !c.is_control()).take(80).collect::<String>().trim().to_string();
        let mut printed = self.printed.clone();
        printed.truncate(16);
        Overprint { group: self.group, sheet: short(&self.sheet), quantity: short(&self.quantity), country: short(&self.country), printed }
    }
}

/// Plast dizajna: element z imenom, vidnostjo, zaklepom in prosojnostjo.
/// `name` in `opacity` sta v TOML zapisana kot `layer_name` in `layer_opacity`, da se ne pomešata s
/// ključi elementov (npr. `opacity` notranje črte).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Layer {
    #[serde(rename = "layer_name", default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default = "d_true", skip_serializing_if = "is_true")]
    pub visible: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    /// plasti z isto številko (razen 0) urejevalnik premika kot eno; izris je ne bere
    #[serde(rename = "layer_group", default, skip_serializing_if = "is_no_group")]
    pub group: u32,
    #[serde(rename = "layer_opacity", default = "one", skip_serializing_if = "is_one")]
    pub opacity: f64,
    #[serde(flatten)]
    pub el: Element,
    /// preliv, črtkanje in nastavitve slike (stare datoteke tega nimajo)
    #[serde(default, skip_serializing_if = "Style::is_default")]
    pub style: Style,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum GradientKind {
    #[default]
    Linear,
    Radial,
}

/// Preliv 2 do 4 barv. `angle` (stopinje) velja za ravni preliv: 0 = z leve na desno, 90 = od zgoraj navzdol.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Gradient {
    #[serde(default)]
    pub kind: GradientKind,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub angle: f64,
    pub stops: Vec<Stop>,
}

pub const MAX_GRADIENT_STOPS: usize = 4;

/// Videz plasti, ki ne sodi v sam element.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Style {
    /// nadomesti polno barvo ozadja, pravokotnika, elipse ali lika
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gradient: Option<Gradient>,
    /// [črtica, presledek] v mm za obrobo pravokotnika, elipse ali lika
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dash: Option<[f64; 2]>,
    /// slika: zrcaljenje
    #[serde(skip_serializing_if = "is_false")]
    pub flip_h: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub flip_v: bool,
    /// slika: raztegni čez ves okvir (razmerje stranic ni ohranjeno)
    #[serde(skip_serializing_if = "is_false")]
    pub stretch: bool,
    /// lik: luknje po pravilu sodo-liho (tako jih zapišejo nekateri uvoženi SVG)
    #[serde(skip_serializing_if = "is_false")]
    pub even_odd: bool,
    /// prostor, kamor se količina vpiše s pisalom: pravila na to samo opozorijo
    #[serde(skip_serializing_if = "is_false")]
    pub handwritten: bool,
    /// slika: odrezani deleži [levo, zgoraj, desno, spodaj]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crop: Option<[f64; 4]>,
}

impl Style {
    pub fn is_default(&self) -> bool {
        *self == Style::default()
    }
    pub fn sanitized(&self) -> Style {
        let mut s = self.clone();
        if let Some(g) = &mut s.gradient {
            g.angle = num(g.angle, -360.0, 360.0, 0.0);
            g.stops.truncate(MAX_GRADIENT_STOPS);
            for st in &mut g.stops {
                st.offset = num(st.offset, 0.0, 1.0, 0.0);
                st.color = safe_color(&st.color);
            }
        }
        if s.gradient.as_ref().is_some_and(|g| g.stops.len() < 2) {
            s.gradient = None;
        }
        if let Some(d) = &mut s.dash {
            d.iter_mut().for_each(|v| *v = num(*v, 0.05, 500.0, 1.0));
        }
        if let Some(c) = &mut s.crop {
            c.iter_mut().for_each(|v| *v = num(*v, 0.0, 0.95, 0.0));
            // vsaj 5 % slike mora ostati po obeh oseh
            for (a, b) in [(0, 2), (1, 3)] {
                if c[a] + c[b] > 0.95 {
                    c[b] = 0.95 - c[a];
                }
            }
        }
        s
    }
}

/// Točka lika v merah okvirja: (-0,5; -0,5) levo zgoraj, (0,5; 0,5) desno spodaj.
/// `hin` in `hout` sta kontrolni točki (v istih merah) pred točko in za njo.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub struct Node {
    pub x: f64,
    pub y: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hin: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hout: Option<[f64; 2]>,
    /// s to točko se začne nov obris istega lika (npr. luknja v črki)
    #[serde(default, skip_serializing_if = "is_false")]
    pub start: bool,
}

impl Node {
    pub fn new(x: f64, y: f64) -> Node {
        Node { x, y, hin: None, hout: None, start: false }
    }
}

pub const MAX_NODES: usize = 500;

/// Odseki lika kot pari mest točk; vsak obris se sklene sam vase.
pub fn node_segments(nodes: &[Node], closed: bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut first = 0;
    for i in 0..nodes.len() {
        if nodes.get(i + 1).is_some_and(|n| !n.start) {
            out.push((i, i + 1));
        } else {
            if closed && i > first {
                out.push((i, first));
            }
            first = i + 1;
        }
    }
    out
}

/// Okvir točk (x0, y0, x1, y1), tudi vzdolž Bezierjevih lokov.
fn node_bounds(nodes: &[Node], closed: bool) -> (f64, f64, f64, f64) {
    let mut b = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut add = |x: f64, y: f64| b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
    for n in nodes {
        add(n.x, n.y);
    }
    for (i, j) in node_segments(nodes, closed) {
        let (a, z) = (nodes[i], nodes[j]);
        if a.hout.is_none() && z.hin.is_none() {
            continue;
        }
        let (c1, c2) = (a.hout.unwrap_or([a.x, a.y]), z.hin.unwrap_or([z.x, z.y]));
        for k in 1..32 {
            let t = k as f64 / 32.0;
            let u = 1.0 - t;
            let f = |p0: f64, p1: f64, p2: f64, p3: f64| u * u * u * p0 + 3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t * p3;
            add(f(a.x, c1[0], c2[0], z.x), f(a.y, c1[1], c2[1], z.y));
        }
    }
    b
}

/// Točke v poljubnih enotah (npr. mm s platna) pretvori v (sredina, širina, višina, točke v merah okvirja).
/// `None`, če je točk premalo.
pub fn normalize_nodes(nodes: &[Node], closed: bool) -> Option<((f64, f64), f64, f64, Vec<Node>)> {
    if nodes.len() < 2 {
        return None;
    }
    let (x0, y0, x1, y1) = node_bounds(nodes, closed);
    let (w, h) = ((x1 - x0).max(0.1), (y1 - y0).max(0.1));
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let r = |v: f64| (v * 100_000.0).round() / 100_000.0;
    let p = |q: [f64; 2]| [r((q[0] - cx) / w), r((q[1] - cy) / h)];
    let out = nodes
        .iter()
        .map(|n| {
            let [x, y] = p([n.x, n.y]);
            Node { x, y, hin: n.hin.map(p), hout: n.hout.map(p), start: n.start }
        })
        .collect();
    Some(((cx, cy), w, h, out))
}

impl From<Element> for Layer {
    fn from(el: Element) -> Self {
        Layer { name: String::new(), visible: true, locked: false, group: 0, opacity: 1.0, el, style: Style::default() }
    }
}

impl Layer {
    /// Ime plasti ali privzeto ime glede na vrsto elementa.
    pub fn display_name(&self) -> String {
        if !self.name.trim().is_empty() {
            return self.name.trim().to_string();
        }
        if let Element::Image { file, .. } = &self.el {
            if let Some((clip, _)) = crate::clipart::named(file) {
                return format!("Slika: {}", clip.name);
            }
        }
        let fixed = match &self.el {
            Element::Text(t) => {
                let all: String = t.runs.iter().map(|r| r.text.as_str()).collect();
                let short: String = all.trim().chars().take(28).collect();
                return if short.is_empty() { "Besedilo".into() } else { format!("Besedilo: {short}") };
            }
            Element::Background { .. } => "Ozadje",
            Element::Field { .. } => "Zobčasto polje",
            Element::Dots { .. } => "Pike",
            Element::Ornament { kind, .. } => kind.name(),
            Element::Honeycomb { .. } => "Satovje",
            Element::InnerLine { .. } => "Notranja črta",
            Element::CutOutline { .. } => "Črta reza",
            Element::Traces { .. } => "Tiskane sledi",
            Element::Bees { .. } => "Čebelici",
            Element::BeeOutline { .. } => "Črtna čebelica",
            Element::Image { .. } => "Slika",
            Element::RectShape { .. } => "Pravokotnik",
            Element::EllipseShape { .. } => "Elipsa",
            Element::LineShape { .. } => "Črta",
            Element::Path { .. } => "Lik",
            Element::Barcode { symbology: Symbology::Qr, .. } => "Koda QR",
            Element::Barcode { .. } => "Črtna koda",
        };
        fixed.to_string()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Shape {
    /// Okrogla nalepka. Vse mere elementov so v mm od središča (y navzdol).
    Round {
        diameter: f64,
        bleed: f64,
        /// polmer notranje (rdeče) črte; 0 = brez notranje črte, satovje sega do reza
        #[serde(default)]
        inner_r: f64,
        /// kot (od vrha), pri katerem se črta spodaj odpre; 0 = sklenjen krog
        #[serde(default)]
        open_deg: f64,
        /// polmer spodnjega, odprtega dela notranjega polja
        #[serde(default)]
        low_r: f64,
    },
    /// Odsek kolobarja za amforo. Mere elementov: `d` = globina od zgornjega roba.
    Amphora {
        /// širina med zgornjima vogaloma
        width: f64,
        /// rob okrog linije reza
        margin: f64,
    },
    /// Pravokotna nalepka z zaobljenimi vogali. Mere elementov v mm od središča (y navzdol).
    Rect {
        width: f64,
        height: f64,
        #[serde(default)]
        corner_r: f64,
        #[serde(default)]
        bleed: f64,
    },
    /// Ovalna nalepka. Mere elementov v mm od središča (y navzdol).
    Ellipse {
        width: f64,
        height: f64,
        #[serde(default)]
        bleed: f64,
    },
    /// Nalepka za kozarec, ki se navzdol širi (`render::Jar`). Mere elementov v mm od središča okvirja
    /// BREZ izbokline (y navzdol).
    Jar {
        /// širina pri spodnjih vogalih
        width: f64,
        /// višina brez izbokline
        height: f64,
        /// koliko je sredina zgornjega oziroma spodnjega roba nižje od njegovih koncev
        #[serde(default)]
        top_sag: f64,
        #[serde(default)]
        bottom_sag: f64,
        #[serde(default)]
        corner_r: f64,
        /// polmer izbokline zgoraj na sredini; 0 = brez nje
        #[serde(default)]
        bump_r: f64,
        #[serde(default)]
        bleed: f64,
    },
}

/// Izmerjene nalepke za kozarce »slovenski med« (brez preliva, z izboklino).
pub const JAR_SIZES: [(&str, Shape); 3] = [
    ("Velik (720 ml, 900 g)", Shape::Jar { width: 91.93, height: 57.58, top_sag: 1.22, bottom_sag: 1.93, corner_r: 2.0, bump_r: 13.01, bleed: 0.0 }),
    ("Srednji (370 ml, 450 g)", Shape::Jar { width: 78.86, height: 49.39, top_sag: 0.97, bottom_sag: 1.57, corner_r: 2.0, bump_r: 11.13, bleed: 0.0 }),
    ("Mali (212 ml, 250 g)", Shape::Jar { width: 68.82, height: 43.57, top_sag: 0.94, bottom_sag: 1.34, corner_r: 1.8, bump_r: 9.64, bleed: 0.0 }),
];

impl Shape {
    /// Okrogla, pravokotna, ovalna in za kozarec: mere elementov so od središča nalepke.
    pub fn is_centred(&self) -> bool {
        !matches!(self, Shape::Amphora { .. })
    }
    /// Oblika z veljavnimi merami (datoteke predlog so nezaupljive).
    pub fn sanitized(&self) -> Shape {
        let side = |v: f64| num(v, 1.0, MAX_LABEL_MM, 60.0);
        let bl = |v: f64| num(v, 0.0, 50.0, 0.0);
        match *self {
            Shape::Round { diameter, bleed, inner_r, open_deg, low_r } => {
                let d = side(diameter);
                Shape::Round {
                    diameter: d,
                    bleed: bl(bleed),
                    inner_r: num(inner_r, 0.0, d, 0.0),
                    open_deg: num(open_deg, 0.0, 180.0, 0.0),
                    low_r: num(low_r, 0.0, d, 0.0),
                }
            }
            Shape::Amphora { width, margin } => Shape::Amphora { width: num(width, 5.0, MAX_LABEL_MM, 78.0), margin: num(margin, 0.0, 50.0, 1.0) },
            Shape::Rect { width, height, corner_r, bleed } => {
                let (w, h) = (side(width), side(height));
                Shape::Rect { width: w, height: h, corner_r: num(corner_r, 0.0, w.min(h) / 2.0, 0.0), bleed: bl(bleed) }
            }
            Shape::Ellipse { width, height, bleed } => Shape::Ellipse { width: side(width), height: side(height), bleed: bl(bleed) },
            Shape::Jar { width, height, top_sag, bottom_sag, corner_r, bump_r, bleed } => {
                let (w, h) = (side(width), side(height));
                Shape::Jar {
                    width: w,
                    height: h,
                    top_sag: num(top_sag, 0.0, h / 4.0, 0.0),
                    bottom_sag: num(bottom_sag, 0.0, h / 4.0, 0.0),
                    corner_r: num(corner_r, 0.0, w.min(h) / 4.0, 0.0),
                    bump_r: num(bump_r, 0.0, w / 3.0, 0.0),
                    bleed: bl(bleed),
                }
            }
        }
    }
}

/// Največja mera nalepke (mm).
pub const MAX_LABEL_MM: f64 = 1000.0;

/// Končno število v mejah; NaN in neskončno dobita vrednost `def`.
pub(crate) fn num(v: f64, lo: f64, hi: f64, def: f64) -> f64 {
    if v.is_finite() { v.clamp(lo, hi) } else { def }
}

/// Barva gre neposredno v atribut SVG, zato sme vsebovati le znake zapisa barve
/// (#RRGGBB, ime ali rgb(...)). Vse drugo, tudi `url(...)`, postane črna.
fn safe_color(c: &str) -> String {
    let c = c.trim();
    let ok = !c.is_empty()
        && c.len() <= 40
        && c.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '#' | '(' | ')' | ',' | '.' | '%' | ' ' | '-'))
        && !c.to_ascii_lowercase().contains("url");
    if ok { c.to_string() } else { black() }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Stop {
    pub offset: f64,
    pub color: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum HoneyMode {
    /// okrogla: vse polje, proti robu izrazitejše
    Radial,
    /// amfora: dve gruči levo in desno
    Clusters,
    /// amfora: samo ob straneh
    Sides,
    /// amfora: povsod, na sredini bledo, ob robu nekaj celic zapolnjenih z medom
    Warm,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    /// besedilo se začne v x
    Left,
    /// x je sredina besedila
    #[default]
    Center,
    /// besedilo se konča v x
    Right,
}
fn is_center(a: &Align) -> bool { *a == Align::Center }

/// Raztezanje črk po eni osi: 1 = naravna oblika pisave.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(transparent)]
pub struct Stretch(pub f64);

impl Default for Stretch {
    fn default() -> Self {
        Stretch(1.0)
    }
}
fn is_natural(s: &Stretch) -> bool { *s == Stretch::default() }

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// ravna vrstica (okrogla, pravokotna, ovalna)
    #[default]
    Line,
    /// lok po zgornjem delu kroga (okrogla)
    ArcTop,
    /// lok po spodnjem delu kroga (okrogla)
    ArcBottom,
    /// lok, vzporeden zgornjemu robu (amfora)
    Arc,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RunDef {
    /// besedilo z vezavami na polja, npr. "{oznaka}: " ali "{VRSTA}"
    pub text: String,
    pub font: String,
    pub weight: u16,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    /// velikost v mm
    pub size: f64,
    /// razmik črk v em
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tracking: f64,
    #[serde(default = "black")]
    pub color: String,
}

/// Velike črke dela besedila.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Caps {
    #[default]
    Normal,
    /// vse z velikimi
    Upper,
    /// male črke kot pomanjšane velike
    Small,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Symbology {
    #[default]
    Ean13,
    Ean8,
    Qr,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct TextEl {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    pub place: Place,
    /// Line: osnovnica (mm od središča)
    #[serde(default, skip_serializing_if = "is_zero")]
    pub y: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub x: f64,
    /// ArcTop/ArcBottom: polmer osnovnice
    #[serde(default, skip_serializing_if = "is_zero")]
    pub r: f64,
    /// ArcTop/ArcBottom: največji razpon v stopinjah
    #[serde(default, skip_serializing_if = "is_zero")]
    pub max_deg: f64,
    /// Arc: globina osnovnice od zgornjega roba (ali od spodnjega, če `from_bottom`)
    #[serde(default, skip_serializing_if = "is_zero")]
    pub d: f64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub from_bottom: bool,
    /// Arc: odmik od poševnih stranic
    #[serde(default, skip_serializing_if = "is_zero")]
    pub margin: f64,
    /// Arc: zamik vzdolž loka
    #[serde(default, skip_serializing_if = "is_zero")]
    pub offset: f64,
    /// Line: največja širina = tetiva kroga s polmerom `fit_r` na višini `fit_y`
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fit_r: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fit_y: f64,
    /// Line: največja širina v mm
    #[serde(default, skip_serializing_if = "is_zero")]
    pub max_width: f64,
    /// predolgo besedilo se ne zoži, ampak takoj pomanjša (privzeto se najprej zoži in ohrani višino)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_condense: bool,
    /// brez samodejnega prilagajanja: besedilo je vedno narisano v nastavljeni velikosti
    #[serde(default, skip_serializing_if = "is_false")]
    pub no_fit: bool,
    /// širina (mm), ki jo je uporabnik dal besedilu, ko mu je sam nastavil velikost; prostor za besedilo
    /// ni nikoli ožji od nje. 0 = velja samo prostor po obliki nalepke
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fit_width: f64,
    /// raztezanje črk po širini in po višini
    #[serde(default, skip_serializing_if = "is_natural")]
    pub stretch_x: Stretch,
    #[serde(default, skip_serializing_if = "is_natural")]
    pub stretch_y: Stretch,
    /// Line: zasuk okrog sidra (x, y) v stopinjah, + v smeri urinega kazalca
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation: f64,
    /// Line: na kateri del besedila se nanaša x
    #[serde(default, skip_serializing_if = "is_center")]
    pub align: Align,
    /// ArcTop/ArcBottom: središče kroga (mm od središča nalepke)
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cx: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cy: f64,
    /// ArcTop/ArcBottom: kje na krogu je sredina besedila (stopinje, + v smeri urinega kazalca);
    /// 0 = zgoraj pri ArcTop, spodaj pri ArcBottom
    #[serde(default, skip_serializing_if = "is_zero")]
    pub center_deg: f64,
    /// obroba črk (barva) in njena debelina
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub stroke_width: f64,
    /// Line in loki: širina, pri kateri se besedilo samo prelomi (mm); 0 = brez preloma
    #[serde(default, skip_serializing_if = "is_zero")]
    pub wrap_width: f64,
    /// razmik med vrsticami kot večkratnik velikosti pisave; 0 = 1,2
    #[serde(default, skip_serializing_if = "is_zero")]
    pub line_spacing: f64,
    /// velike črke po delih (isto zaporedje kot `runs`; manjkajoči = brez)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub caps: Vec<Caps>,
    pub runs: Vec<RunDef>,
}

impl TextEl {
    pub fn caps_of(&self, run: usize) -> Caps {
        self.caps.get(run).copied().unwrap_or_default()
    }
}

/// Vrsta medenega okraska.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OrnamentKind {
    Honeycomb,
    Meadow,
    Garland,
    Sunburst,
    Linden,
    Frame,
    Drips,
    Sprigs,
    LindenBranch,
    Chestnut,
    Acacia,
    Fir,
    Buckwheat,
    RetroSun,
    HexBand,
    Folk,
    Deco,
    LineBlooms,
    Winter,
    Wreath,
    Bee,
    Spruces,
    ChristmasStar,
    HollyWreath,
    SnowVillage,
    RedRibbon,
    HollySprigs,
    Fireworks,
    NicholasBoot,
    PussyWillow,
    EasterEggs,
    BeeHearts,
    Bouquet,
    Party,
    Nursery,
    Rings,
    Laurel,
    Gratitude,
    GiftBand,
}

impl OrnamentKind {
    /// Vrsta, ime v meniju in privzeti barvi.
    pub const ALL: [(OrnamentKind, &'static str, &'static str, &'static str); 39] = [
        (OrnamentKind::Honeycomb, "Satovje, ki zbledi", "#C98A20", "#F6C14A"),
        (OrnamentKind::Meadow, "Travnik s cvetjem", "#5E7F2E", "#E2962B"),
        (OrnamentKind::Garland, "Venec s cvetjem in čebelami", "#5E7F2E", "#F0A81C"),
        (OrnamentKind::Sunburst, "Sončni žarki", "#F5C33B", "#FFE9A6"),
        (OrnamentKind::Linden, "Lipovi listi", "#6F8F35", "#E9C349"),
        (OrnamentKind::Frame, "Dvojni okvir z vogali", "#7A4E12", "#F0A81C"),
        (OrnamentKind::Drips, "Kaplje medu", "#E99B12", "#FFD97A"),
        (OrnamentKind::Sprigs, "Vejici v vogalih", "#5E7F4E", "#E8B44A"),
        (OrnamentKind::LindenBranch, "Cvetoča lipova veja", "#5F8235", "#E2B93B"),
        (OrnamentKind::Chestnut, "Kostanjevi listi z ježicami", "#4F6B2A", "#7A3B17"),
        (OrnamentKind::Acacia, "Akacijevi grozdi", "#6E8B3D", "#FFFBE8"),
        (OrnamentKind::Fir, "Smrekove veje s storži", "#2F4F3A", "#8A5A2B"),
        (OrnamentKind::Buckwheat, "Cvetoča ajda", "#5B7030", "#E9A0A8"),
        (OrnamentKind::RetroSun, "Retro sonce in valovi", "#C4501F", "#E8A531"),
        (OrnamentKind::HexBand, "Pasova satovja", "#B9791A", "#F4C552"),
        (OrnamentKind::Folk, "Ljudski rob s tulipani", "#9E2B25", "#1F4E6B"),
        (OrnamentKind::Deco, "Okvir s pahljačami", "#C9A24B", "#1A1A1A"),
        (OrnamentKind::LineBlooms, "Črtne rože", "#2B2B2B", "#8A8A8A"),
        (OrnamentKind::Winter, "Snežinke in zvezde", "#FFFFFF", "#E8C66A"),
        (OrnamentKind::Wreath, "Venec s srčkom", "#7C8F6A", "#D9A0A0"),
        (OrnamentKind::Bee, "Velika čebelica", "#3A2A12", "#FFC93C"),
        (OrnamentKind::Spruces, "Smrekov gozd", "#1F3D2F", "#6E8B6A"),
        (OrnamentKind::ChristmasStar, "Zvezda in smrekove vejice", "#E9C46A", "#5E9A6E"),
        (OrnamentKind::HollyWreath, "Venec iz bodike s pentljo", "#2E6B3F", "#B5262E"),
        (OrnamentKind::SnowVillage, "Zasnežena vas", "#F4F8FF", "#FFD66B"),
        (OrnamentKind::RedRibbon, "Rdeča pentlja", "#B01E2C", "#C9A24B"),
        (OrnamentKind::HollySprigs, "Vejici bodike za trak", "#174A34", "#B5262E"),
        (OrnamentKind::Fireworks, "Ognjemet", "#F5CF6B", "#9FD4F0"),
        (OrnamentKind::NicholasBoot, "Miklavžev škorenj in sladkarije", "#1F2A55", "#F2B518"),
        (OrnamentKind::PussyWillow, "Vrbove mačice", "#7A5A34", "#EDEAE2"),
        (OrnamentKind::EasterEggs, "Pirhi z vzorci", "#A8231F", "#FFF6E6"),
        (OrnamentKind::BeeHearts, "Srčki in čebelici", "#C02B4C", "#F29AB0"),
        (OrnamentKind::Bouquet, "Šopek cvetja", "#C0456E", "#9B7BC0"),
        (OrnamentKind::Party, "Zastavice in baloni", "#E4572E", "#F3A712"),
        (OrnamentKind::Nursery, "Luna in zvezde", "#8FB8D8", "#F5C869"),
        (OrnamentKind::Rings, "Prstana in evkaliptus", "#A85F4A", "#8FA68E"),
        (OrnamentKind::Laurel, "Lovorov venec z zvezdami", "#D9B45C", "#B08D3E"),
        (OrnamentKind::Gratitude, "Napis s šopkom", "#5E7D5A", "#F2C14E"),
        (OrnamentKind::GiftBand, "Darilni pas", "#8C6A2F", "#D8B66A"),
    ];

    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|k| k.0 == self).map_or("Okras", |k| k.1)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Element {
    /// Medeni okrasek čez vso nalepko, ki sledi njenemu obrisu.
    Ornament {
        kind: OrnamentKind,
        color: String,
        color2: String,
    },
    /// Ozadje do konca preliva (rjav rob). `stops` = radialni preliv namesto barve.
    Background {
        color: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        stops: Vec<Stop>,
    },
    /// Polje z radialnim prelivom in zobčastim robom.
    /// Okrogla: r_base, r_tip, teeth. Amfora: inset, pitch, tooth.
    Field {
        stops: Vec<Stop>,
        #[serde(default, skip_serializing_if = "is_zero")]
        r_base: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        r_tip: f64,
        #[serde(default)]
        teeth: u32,
        #[serde(default, skip_serializing_if = "is_zero")]
        inset: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        pitch: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        tooth: f64,
    },
    /// Vrsta pik v robu. Okrogla: r, count. Amfora: inset, pitch.
    Dots {
        color: String,
        dot_r: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        r: f64,
        #[serde(default)]
        count: u32,
        #[serde(default, skip_serializing_if = "is_zero")]
        inset: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        pitch: f64,
    },
    /// Satovje.
    Honeycomb {
        mode: HoneyMode,
        cell: f64,
        color: String,
        stroke_width: f64,
        /// Warm: barva zapolnjenih celic
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<String>,
        /// Amfora: izrez [zgoraj, spodaj, stranice]; brez = cela nalepka
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clip: Option<[f64; 3]>,
    },
    /// Notranja (rdeča) črta. Okrogla: iz oblike (inner_r, open_deg). Amfora: odmiki.
    InnerLine {
        color: String,
        width: f64,
        #[serde(default = "one", skip_serializing_if = "is_one")]
        opacity: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        top: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        bottom: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        side: f64,
    },
    /// Tanka črta po liniji reza (amfora).
    CutOutline { color: String, width: f64 },
    /// Kratki okrasni sledi s krogcem ob vsaki strani (amfora).
    Traces { colors: [String; 2], pad_fill: String },
    /// Barvni čebelici levo in desno od besedila `anchor`, s črtkano potjo.
    Bees {
        anchor: String,
        gap: f64,
        y: f64,
        scale: f64,
        #[serde(default = "d_true")]
        trail: bool,
    },
    /// Črtna čebelica. Okrogla: x, y. Amfora: d.
    BeeOutline {
        color: String,
        scale: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        x: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        y: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        d: f64,
    },
    Text(TextEl),
    // Prosti elementi. x, y = SREDIŠČE elementa v mm od središča nalepke;
    // pri amfori x = mm vzdolž loka od sredine, y = globina od zgornjega roba.
    /// Slika ali uporabnikov logotip; razmerje stranic se ohrani znotraj w × h.
    Image {
        /// ime v mapi s slikami ali absolutna pot (svg, png, jpg)
        file: String,
        #[serde(default)]
        x: f64,
        #[serde(default)]
        y: f64,
        w: f64,
        h: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        rotation: f64,
    },
    RectShape {
        #[serde(default)]
        x: f64,
        #[serde(default)]
        y: f64,
        w: f64,
        h: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        corner_r: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        rotation: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<String>,
        #[serde(default, skip_serializing_if = "is_zero")]
        stroke_width: f64,
    },
    EllipseShape {
        #[serde(default)]
        x: f64,
        #[serde(default)]
        y: f64,
        rx: f64,
        ry: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        rotation: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<String>,
        #[serde(default, skip_serializing_if = "is_zero")]
        stroke_width: f64,
    },
    LineShape {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        #[serde(default = "black")]
        stroke: String,
        stroke_width: f64,
        /// [črtica, presledek] v mm
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dash: Option<[f64; 2]>,
    },
    /// Lik ali lomljena črta iz točk v merah okvirja w × h.
    Path {
        #[serde(default)]
        x: f64,
        #[serde(default)]
        y: f64,
        w: f64,
        h: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        rotation: f64,
        #[serde(default = "d_true", skip_serializing_if = "is_true")]
        closed: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<String>,
        #[serde(default, skip_serializing_if = "is_zero")]
        stroke_width: f64,
        points: Vec<Node>,
    },
    /// Črtna koda ali QR; mirni rob je del okvirja w × h.
    Barcode {
        #[serde(default)]
        x: f64,
        #[serde(default)]
        y: f64,
        w: f64,
        h: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        rotation: f64,
        symbology: Symbology,
        /// vsebina z vezavami na polja, kot pri besedilu
        data: String,
        #[serde(default = "black")]
        color: String,
        /// podlaga pod kodo z mirnim robom; brez = prosojno
        #[serde(default, skip_serializing_if = "Option::is_none")]
        background: Option<String>,
        /// EAN: brez izpisanih števk
        #[serde(default, skip_serializing_if = "is_false")]
        hide_digits: bool,
    },
}

impl Element {
    /// Element z veljavnimi števili in barvami. Veljavnih vrednosti ne spremeni.
    pub fn sanitized(&self) -> Element {
        let mut e = self.clone();
        let pos = |v: &mut f64| *v = num(*v, -2000.0, 2000.0, 0.0);
        let len = |v: &mut f64| *v = num(*v, 0.0, 2000.0, 0.0);
        let size = |v: &mut f64| *v = num(*v, 0.1, 2000.0, 1.0);
        let scale = |v: &mut f64| *v = num(*v, 0.01, 100.0, 1.0);
        let deg = |v: &mut f64| *v = num(*v, -36_000.0, 36_000.0, 0.0);
        let col = |c: &mut String| *c = safe_color(c);
        let ocol = |c: &mut Option<String>| {
            if let Some(c) = c {
                *c = safe_color(c);
            }
        };
        let grad = |v: &mut Vec<Stop>| {
            v.truncate(64);
            for s in v {
                s.offset = num(s.offset, 0.0, 1.0, 0.0);
                s.color = safe_color(&s.color);
            }
        };
        match &mut e {
            Element::Background { color, stops } => {
                col(color);
                grad(stops);
            }
            Element::Field { stops, r_base, r_tip, teeth, inset, pitch, tooth } => {
                grad(stops);
                [r_base, r_tip, inset, pitch, tooth].into_iter().for_each(len);
                *teeth = (*teeth).min(2000);
            }
            Element::Dots { color, dot_r, r, count, inset, pitch } => {
                col(color);
                [dot_r, r, inset, pitch].into_iter().for_each(len);
                *count = (*count).min(2000);
            }
            Element::Ornament { color, color2, .. } => {
                col(color);
                col(color2);
            }
            Element::Honeycomb { cell, color, stroke_width, fill, clip, .. } => {
                *cell = num(*cell, 0.3, 500.0, 2.0);
                col(color);
                ocol(fill);
                len(stroke_width);
                if let Some(c) = clip {
                    c.iter_mut().for_each(len);
                }
            }
            Element::InnerLine { color, width, opacity, top, bottom, side } => {
                col(color);
                [width, top, bottom, side].into_iter().for_each(len);
                *opacity = num(*opacity, 0.0, 1.0, 1.0);
            }
            Element::CutOutline { color, width } => {
                col(color);
                len(width);
            }
            Element::Traces { colors, pad_fill } => {
                colors.iter_mut().for_each(col);
                col(pad_fill);
            }
            Element::Bees { gap, y, scale: sc, .. } => {
                pos(gap);
                pos(y);
                scale(sc);
            }
            Element::BeeOutline { color, scale: sc, x, y, d } => {
                col(color);
                scale(sc);
                [x, y, d].into_iter().for_each(pos);
            }
            Element::Text(t) => {
                [&mut t.x, &mut t.y, &mut t.d, &mut t.offset, &mut t.fit_y, &mut t.cx, &mut t.cy].into_iter().for_each(pos);
                [&mut t.r, &mut t.margin, &mut t.fit_r, &mut t.max_width, &mut t.stroke_width].into_iter().for_each(len);
                t.max_deg = num(t.max_deg, 0.0, 360.0, 0.0);
                deg(&mut t.rotation);
                deg(&mut t.center_deg);
                ocol(&mut t.stroke);
                for r in &mut t.runs {
                    r.size = num(r.size, MIN_FONT_MM, MAX_FONT_MM, 2.5);
                    r.tracking = num(r.tracking, -0.5, 10.0, 0.0);
                    r.color = safe_color(&r.color);
                }
                len(&mut t.wrap_width);
                t.fit_width = num(t.fit_width, 0.0, MAX_FIT_MM, 0.0);
                for s in [&mut t.stretch_x, &mut t.stretch_y] {
                    s.0 = num(s.0, MIN_STRETCH, MAX_STRETCH, 1.0);
                }
                t.line_spacing = num(t.line_spacing, 0.0, 5.0, 0.0);
                t.caps.truncate(t.runs.len());
            }
            Element::Image { x, y, w, h, rotation, .. } => {
                pos(x);
                pos(y);
                size(w);
                size(h);
                deg(rotation);
            }
            Element::RectShape { x, y, w, h, corner_r, rotation, fill, stroke, stroke_width } => {
                pos(x);
                pos(y);
                size(w);
                size(h);
                *corner_r = num(*corner_r, 0.0, w.min(*h) / 2.0, 0.0);
                deg(rotation);
                ocol(fill);
                ocol(stroke);
                len(stroke_width);
            }
            Element::EllipseShape { x, y, rx, ry, rotation, fill, stroke, stroke_width } => {
                pos(x);
                pos(y);
                size(rx);
                size(ry);
                deg(rotation);
                ocol(fill);
                ocol(stroke);
                len(stroke_width);
            }
            Element::LineShape { x1, y1, x2, y2, stroke, stroke_width, dash } => {
                [x1, y1, x2, y2].into_iter().for_each(pos);
                col(stroke);
                len(stroke_width);
                if let Some(d) = dash {
                    d.iter_mut().for_each(|v| *v = num(*v, 0.05, 500.0, 1.0));
                }
            }
            Element::Path { x, y, w, h, rotation, fill, stroke, stroke_width, points, .. } => {
                pos(x);
                pos(y);
                size(w);
                size(h);
                deg(rotation);
                ocol(fill);
                ocol(stroke);
                len(stroke_width);
                points.truncate(MAX_NODES);
                let c = |v: &mut f64| *v = num(*v, -10.0, 10.0, 0.0);
                for n in points {
                    c(&mut n.x);
                    c(&mut n.y);
                    [&mut n.hin, &mut n.hout].into_iter().flatten().flatten().for_each(c);
                }
            }
            Element::Barcode { x, y, w, h, rotation, data, color, background, .. } => {
                pos(x);
                pos(y);
                size(w);
                size(h);
                deg(rotation);
                col(color);
                ocol(background);
                if data.chars().count() > MAX_DATA_CHARS {
                    *data = data.chars().take(MAX_DATA_CHARS).collect();
                }
            }
        }
        e
    }
}

/// Najdaljša vsebina kode (znakov).
pub const MAX_DATA_CHARS: usize = 1000;

/// Meji velikosti pisave pri izrisu (mm).
pub const MIN_FONT_MM: f64 = 0.3;
/// Tehnična meja: večkrat večje črke od največje nalepke, ki je še smiselna.
pub const MAX_FONT_MM: f64 = 1000.0;
/// Meji raztezanja črk (besedilo ne izgine in se ne obrne).
pub const MIN_STRETCH: f64 = 0.05;
pub const MAX_STRETCH: f64 = 50.0;
const MAX_FIT_MM: f64 = 1e6;

impl Template {
    pub fn from_toml(s: &str) -> Result<Self, String> {
        // starejši dizajni imajo napačne besede pred rokom uporabe
        let s = &s.replace("Uporabiti najmanj do", "Uporabno najmanj do");
        toml::from_str(s).or_else(|e| without_old_logo(s).ok_or_else(|| format!("Napaka v predlogi: {e}")))
    }
    pub fn to_toml(&self) -> String {
        toml::to_string(self).expect("predloga se da zapisati")
    }
    /// Skupina izdelkov, za katero je dizajn.
    pub fn group(&self) -> Group {
        self.overprint.as_ref().map_or(Group::default(), |o| o.group)
    }
    /// Ali je to na kupljeni nalepki že natisnjeno.
    pub fn already(&self, f: Fixed) -> bool {
        self.overprint.as_ref().is_some_and(|o| o.has(f))
    }
    pub fn is_round(&self) -> bool {
        matches!(self.shape, Shape::Round { .. })
    }
    /// Predloga, varna za izris: nobenega NaN, negativnih velikosti ali tujega SVG v barvah.
    pub fn sanitized(&self) -> Template {
        Template {
            name: self.name.clone(),
            description: self.description.clone(),
            shape: self.shape.sanitized(),
            overprint: self.overprint.as_ref().map(Overprint::sanitized),
            elements: self
                .elements
                .iter()
                .map(|l| Layer { opacity: num(l.opacity, 0.0, 1.0, 1.0), el: l.el.sanitized(), style: l.style.sanitized(), ..l.clone() })
                .collect(),
            references: self.references.iter().take(MAX_REFERENCES).map(Reference::sanitized).collect(),
        }
    }
    /// Vsa vidna besedila predloge skupaj; skrita plast se ne natisne, zato ne šteje (za preverjanje, ali so obvezni podatki sploh na nalepki).
    /// Ali ima dizajn prazen prostor, kamor se količina vpiše s pisalom.
    pub fn quantity_by_hand(&self) -> bool {
        self.elements.iter().any(|l| l.visible && l.style.handwritten)
    }

    pub fn all_text(&self) -> String {
        let mut s = String::new();
        for l in self.elements.iter().filter(|l| l.visible && l.opacity > 0.0) {
            if let Element::Text(t) = &l.el {
                for r in &t.runs {
                    s.push_str(&r.text);
                    s.push('\n');
                }
            }
        }
        s
    }
}

/// Predloge iz starejših različic imajo lahko element `logo` (logotip, narisan v programu), ki ga ni
/// več: ta plast odpade, ostalo ostane. `None`, če takega elementa ni ali je predloga tudi sicer napačna.
fn without_old_logo(s: &str) -> Option<Template> {
    let mut table: toml::Table = toml::from_str(s).ok()?;
    let elements = table.get_mut("element")?.as_array_mut()?;
    let before = elements.len();
    elements.retain(|e| e.get("type").and_then(|t| t.as_str()) != Some("logo"));
    if elements.len() == before {
        return None;
    }
    table.try_into().ok()
}

/// Vgrajene predloge: (id, TOML).
pub const BUILTIN: &[(&str, &str)] = &[
    // za vsakim dizajnom stoji isti dizajn brez prevoda (`-sl`)
    ("klasicna-okrogla-60", include_str!("../templates/klasicna-okrogla-60.toml")),
    ("klasicna-okrogla-60-sl", include_str!("../templates/klasicna-okrogla-60-sl.toml")),
    ("klasicna-amfora", include_str!("../templates/klasicna-amfora.toml")),
    ("klasicna-pravokotna", include_str!("../templates/klasicna-pravokotna.toml")),
    ("klasicna-pravokotna-sl", include_str!("../templates/klasicna-pravokotna-sl.toml")),
    ("klasicna-ovalna", include_str!("../templates/klasicna-ovalna.toml")),
    ("klasicna-ovalna-sl", include_str!("../templates/klasicna-ovalna-sl.toml")),
    ("klasicna-okrogla-rumena", include_str!("../templates/klasicna-okrogla-rumena.toml")),
    ("klasicna-okrogla-rumena-sl", include_str!("../templates/klasicna-okrogla-rumena-sl.toml")),
    ("klasicna-okrogla-oranzna", include_str!("../templates/klasicna-okrogla-oranzna.toml")),
    ("klasicna-okrogla-oranzna-sl", include_str!("../templates/klasicna-okrogla-oranzna-sl.toml")),
    ("darilo-okrogla", include_str!("../templates/darilo-okrogla.toml")),
    ("darilo-okrogla-sl", include_str!("../templates/darilo-okrogla-sl.toml")),
    ("dvojezicna-okrogla", include_str!("../templates/dvojezicna-okrogla.toml")),
    ("dvojezicna-okrogla-sl", include_str!("../templates/dvojezicna-okrogla-sl.toml")),
    ("rocna-kolicina", include_str!("../templates/rocna-kolicina.toml")),
    ("rocna-kolicina-sl", include_str!("../templates/rocna-kolicina-sl.toml")),
    ("nordijska-kvadratna-80", include_str!("../templates/nordijska-kvadratna-80.toml")),
    ("nordijska-kvadratna-80-sl", include_str!("../templates/nordijska-kvadratna-80-sl.toml")),
    ("lekarniska-pokoncna-64x72", include_str!("../templates/lekarniska-pokoncna-64x72.toml")),
    ("lekarniska-pokoncna-64x72-sl", include_str!("../templates/lekarniska-pokoncna-64x72-sl.toml")),
    ("kraft-99x68", include_str!("../templates/kraft-99x68.toml")),
    ("kraft-99x68-sl", include_str!("../templates/kraft-99x68-sl.toml")),
    ("crno-zlata-80", include_str!("../templates/crno-zlata-80.toml")),
    ("crno-zlata-80-sl", include_str!("../templates/crno-zlata-80-sl.toml")),
    ("travniska-99x68", include_str!("../templates/travniska-99x68.toml")),
    ("travniska-99x68-sl", include_str!("../templates/travniska-99x68-sl.toml")),
    ("retro-sonce-80", include_str!("../templates/retro-sonce-80.toml")),
    ("retro-sonce-80-sl", include_str!("../templates/retro-sonce-80-sl.toml")),
    ("satje-65", include_str!("../templates/satje-65.toml")),
    ("satje-65-sl", include_str!("../templates/satje-65-sl.toml")),
    ("lipa-pokoncna-64x72", include_str!("../templates/lipa-pokoncna-64x72.toml")),
    ("lipa-pokoncna-64x72-sl", include_str!("../templates/lipa-pokoncna-64x72-sl.toml")),
    ("kostanj-95", include_str!("../templates/kostanj-95.toml")),
    ("kostanj-95-sl", include_str!("../templates/kostanj-95-sl.toml")),
    ("akacija-99x93", include_str!("../templates/akacija-99x93.toml")),
    ("akacija-99x93-sl", include_str!("../templates/akacija-99x93-sl.toml")),
    ("plakat-99x139", include_str!("../templates/plakat-99x139.toml")),
    ("plakat-99x139-sl", include_str!("../templates/plakat-99x139-sl.toml")),
    ("ljudska-95", include_str!("../templates/ljudska-95.toml")),
    ("ljudska-95-sl", include_str!("../templates/ljudska-95-sl.toml")),
    ("pasteli-80", include_str!("../templates/pasteli-80.toml")),
    ("pasteli-80-sl", include_str!("../templates/pasteli-80-sl.toml")),
    ("linijska-99x57", include_str!("../templates/linijska-99x57.toml")),
    ("linijska-99x57-sl", include_str!("../templates/linijska-99x57-sl.toml")),
    ("trak-pokrov-145x17", include_str!("../templates/trak-pokrov-145x17.toml")),
    ("trak-pokrov-145x17-sl", include_str!("../templates/trak-pokrov-145x17-sl.toml")),
    ("gozdni-pas-192x62", include_str!("../templates/gozdni-pas-192x62.toml")),
    ("gozdni-pas-192x62-sl", include_str!("../templates/gozdni-pas-192x62-sl.toml")),
    ("cebelica-80", include_str!("../templates/cebelica-80.toml")),
    ("cebelica-80-sl", include_str!("../templates/cebelica-80-sl.toml")),
    ("praznicna-80", include_str!("../templates/praznicna-80.toml")),
    ("praznicna-80-sl", include_str!("../templates/praznicna-80-sl.toml")),
    ("hojev-69", include_str!("../templates/hojev-69.toml")),
    ("hojev-69-sl", include_str!("../templates/hojev-69-sl.toml")),
    ("ajdova-76", include_str!("../templates/ajdova-76.toml")),
    ("ajdova-76-sl", include_str!("../templates/ajdova-76-sl.toml")),
    ("porocna-80", include_str!("../templates/porocna-80.toml")),
    ("cvetlicna-ovalna-92x76", include_str!("../templates/cvetlicna-ovalna-92x76.toml")),
    ("cvetlicna-ovalna-92x76-sl", include_str!("../templates/cvetlicna-ovalna-92x76-sl.toml")),
    ("dvojezicna-ovalna-95x53", include_str!("../templates/dvojezicna-ovalna-95x53.toml")),
    ("dvojezicna-ovalna-95x53-sl", include_str!("../templates/dvojezicna-ovalna-95x53-sl.toml")),
    ("svecana-ovalna-90x135", include_str!("../templates/svecana-ovalna-90x135.toml")),
    ("svecana-ovalna-90x135-sl", include_str!("../templates/svecana-ovalna-90x135-sl.toml")),
    ("bozic-zvezda-80", include_str!("../templates/bozic-zvezda-80.toml")),
    ("bozic-zvezda-80-sl", include_str!("../templates/bozic-zvezda-80-sl.toml")),
    ("bozic-venec-76", include_str!("../templates/bozic-venec-76.toml")),
    ("bozic-venec-76-sl", include_str!("../templates/bozic-venec-76-sl.toml")),
    ("bozic-vas-99x68", include_str!("../templates/bozic-vas-99x68.toml")),
    ("bozic-vas-99x68-sl", include_str!("../templates/bozic-vas-99x68-sl.toml")),
    ("bozic-pentlja-90x135", include_str!("../templates/bozic-pentlja-90x135.toml")),
    ("bozic-pentlja-90x135-sl", include_str!("../templates/bozic-pentlja-90x135-sl.toml")),
    ("praznicni-trak-145x17", include_str!("../templates/praznicni-trak-145x17.toml")),
    ("novo-leto-80", include_str!("../templates/novo-leto-80.toml")),
    ("novo-leto-80-sl", include_str!("../templates/novo-leto-80-sl.toml")),
    ("miklavz-99x93", include_str!("../templates/miklavz-99x93.toml")),
    ("miklavz-99x93-sl", include_str!("../templates/miklavz-99x93-sl.toml")),
    ("velika-noc-macice-99x68", include_str!("../templates/velika-noc-macice-99x68.toml")),
    ("velika-noc-macice-99x68-sl", include_str!("../templates/velika-noc-macice-99x68-sl.toml")),
    ("velika-noc-pirhi-88", include_str!("../templates/velika-noc-pirhi-88.toml")),
    ("velika-noc-pirhi-88-sl", include_str!("../templates/velika-noc-pirhi-88-sl.toml")),
    ("valentinova-80", include_str!("../templates/valentinova-80.toml")),
    ("valentinova-80-sl", include_str!("../templates/valentinova-80-sl.toml")),
    ("za-mamo-92x76", include_str!("../templates/za-mamo-92x76.toml")),
    ("za-mamo-92x76-sl", include_str!("../templates/za-mamo-92x76-sl.toml")),
    ("rojstni-dan-95", include_str!("../templates/rojstni-dan-95.toml")),
    ("rojstni-dan-95-sl", include_str!("../templates/rojstni-dan-95-sl.toml")),
    ("rojstvo-80", include_str!("../templates/rojstvo-80.toml")),
    ("poroka-evkaliptus-64x72", include_str!("../templates/poroka-evkaliptus-64x72.toml")),
    ("poroka-evkaliptus-64x72-sl", include_str!("../templates/poroka-evkaliptus-64x72-sl.toml")),
    ("jubilej-80", include_str!("../templates/jubilej-80.toml")),
    ("jubilej-80-sl", include_str!("../templates/jubilej-80-sl.toml")),
    ("hvala-99x57", include_str!("../templates/hvala-99x57.toml")),
    ("hvala-99x57-sl", include_str!("../templates/hvala-99x57-sl.toml")),
    ("poslovno-darilo-192x62", include_str!("../templates/poslovno-darilo-192x62.toml")),
    ("poslovno-darilo-192x62-sl", include_str!("../templates/poslovno-darilo-192x62-sl.toml")),
    ("butik-slonokoscena-92x76", include_str!("../templates/butik-slonokoscena-92x76.toml")),
    ("butik-slonokoscena-92x76-sl", include_str!("../templates/butik-slonokoscena-92x76-sl.toml")),
    ("butik-temna-80", include_str!("../templates/butik-temna-80.toml")),
    ("butik-temna-80-sl", include_str!("../templates/butik-temna-80-sl.toml")),
    ("crni-salon-64x72", include_str!("../templates/crni-salon-64x72.toml")),
    ("crni-salon-64x72-sl", include_str!("../templates/crni-salon-64x72-sl.toml")),
    ("lekarna-pri-cebeli-64x72", include_str!("../templates/lekarna-pri-cebeli-64x72.toml")),
    ("lekarna-pri-cebeli-64x72-sl", include_str!("../templates/lekarna-pri-cebeli-64x72-sl.toml")),
    ("zeliscarski-list-99x68", include_str!("../templates/zeliscarski-list-99x68.toml")),
    ("zeliscarski-list-99x68-sl", include_str!("../templates/zeliscarski-list-99x68-sl.toml")),
    ("stara-etiketa-95x53", include_str!("../templates/stara-etiketa-95x53.toml")),
    ("cmrlj-crno-bel-99x57", include_str!("../templates/cmrlj-crno-bel-99x57.toml")),
    ("cmrlj-crno-bel-99x57-sl", include_str!("../templates/cmrlj-crno-bel-99x57-sl.toml")),
    ("sodobna-bela-80", include_str!("../templates/sodobna-bela-80.toml")),
    ("sodobna-bela-80-sl", include_str!("../templates/sodobna-bela-80-sl.toml")),
    ("zrak-okrogla-60", include_str!("../templates/zrak-okrogla-60.toml")),
    ("zrak-okrogla-60-sl", include_str!("../templates/zrak-okrogla-60-sl.toml")),
    ("stolpec-192x62", include_str!("../templates/stolpec-192x62.toml")),
    ("stolpec-192x62-sl", include_str!("../templates/stolpec-192x62-sl.toml")),
    ("trznica-99x93", include_str!("../templates/trznica-99x93.toml")),
    ("trznica-99x93-sl", include_str!("../templates/trznica-99x93-sl.toml")),
    ("veliki-plakat-99x139", include_str!("../templates/veliki-plakat-99x139.toml")),
    ("veliki-plakat-99x139-sl", include_str!("../templates/veliki-plakat-99x139-sl.toml")),
    ("sejemski-krog-92", include_str!("../templates/sejemski-krog-92.toml")),
    ("sejemski-krog-92-sl", include_str!("../templates/sejemski-krog-92-sl.toml")),
    ("kmecka-hisa-99x68", include_str!("../templates/kmecka-hisa-99x68.toml")),
    ("kmecka-hisa-99x68-sl", include_str!("../templates/kmecka-hisa-99x68-sl.toml")),
    ("tabla-okrogla-80", include_str!("../templates/tabla-okrogla-80.toml")),
    ("tabla-okrogla-80-sl", include_str!("../templates/tabla-okrogla-80-sl.toml")),
    ("sivkin-vrt-64x72", include_str!("../templates/sivkin-vrt-64x72.toml")),
    ("sivkin-vrt-64x72-sl", include_str!("../templates/sivkin-vrt-64x72-sl.toml")),
    ("zlati-podpis-76", include_str!("../templates/zlati-podpis-76.toml")),
    ("zlati-podpis-76-sl", include_str!("../templates/zlati-podpis-76-sl.toml")),
    ("makov-ples-ovalna-90x135", include_str!("../templates/makov-ples-ovalna-90x135.toml")),
    ("makov-ples-ovalna-90x135-sl", include_str!("../templates/makov-ples-ovalna-90x135-sl.toml")),
    ("zeleni-trak-145x17", include_str!("../templates/zeleni-trak-145x17.toml")),
    ("soncni-krog-69", include_str!("../templates/soncni-krog-69.toml")),
    ("soncni-krog-69-sl", include_str!("../templates/soncni-krog-69-sl.toml")),
    ("deteljica-65", include_str!("../templates/deteljica-65.toml")),
    ("deteljica-65-sl", include_str!("../templates/deteljica-65-sl.toml")),
    ("strojepis-kraft-99x57", include_str!("../templates/strojepis-kraft-99x57.toml")),
    ("strojepis-kraft-99x57-sl", include_str!("../templates/strojepis-kraft-99x57-sl.toml")),
    ("postni-zig-60", include_str!("../templates/postni-zig-60.toml")),
    ("cebelnjak-95", include_str!("../templates/cebelnjak-95.toml")),
    ("cebelnjak-95-sl", include_str!("../templates/cebelnjak-95-sl.toml")),
    // najnovejši so zadnji: nove okrogle nalepke
    ("koncnica-rumena-80", include_str!("../templates/koncnica-rumena-80.toml")),
    ("koncnica-modra-76", include_str!("../templates/koncnica-modra-76.toml")),
    ("koncnica-rdeca-80", include_str!("../templates/koncnica-rdeca-80.toml")),
    ("lekarna-lesorez-60", include_str!("../templates/lekarna-lesorez-60.toml")),
    ("lekarna-ajda-63", include_str!("../templates/lekarna-ajda-63.toml")),
    ("lekarna-zajbelj-60", include_str!("../templates/lekarna-zajbelj-60.toml")),
    ("obroc-smreka-80", include_str!("../templates/obroc-smreka-80.toml")),
    ("obroc-lipa-76", include_str!("../templates/obroc-lipa-76.toml")),
    ("obroc-kostanj-80", include_str!("../templates/obroc-kostanj-80.toml")),
    ("kapa-cvetlicna-60", include_str!("../templates/kapa-cvetlicna-60.toml")),
    ("kapa-regrat-60", include_str!("../templates/kapa-regrat-60.toml")),
    ("pas-satje-63", include_str!("../templates/pas-satje-63.toml")),
    ("pas-kostanj-60", include_str!("../templates/pas-kostanj-60.toml")),
    ("pas-dimnik-63", include_str!("../templates/pas-dimnik-63.toml")),
    ("stolpec-ajda-80", include_str!("../templates/stolpec-ajda-80.toml")),
    ("stolpec-zajbelj-80", include_str!("../templates/stolpec-zajbelj-80.toml")),
    ("stolpec-satje-76", include_str!("../templates/stolpec-satje-76.toml")),
    ("kot-geometrija-69", include_str!("../templates/kot-geometrija-69.toml")),
    ("kot-akacija-72", include_str!("../templates/kot-akacija-72.toml")),
    ("gozdni-rob-63", include_str!("../templates/gozdni-rob-63.toml")),
    ("gozdna-noc-60", include_str!("../templates/gozdna-noc-60.toml")),
    ("zlata-matica-76", include_str!("../templates/zlata-matica-76.toml")),
    ("zlata-lipa-72", include_str!("../templates/zlata-lipa-72.toml")),
    ("zlati-kostanj-76", include_str!("../templates/zlati-kostanj-76.toml")),
    ("sestkotnik-med-80", include_str!("../templates/sestkotnik-med-80.toml")),
    ("sestkotnik-crn-80", include_str!("../templates/sestkotnik-crn-80.toml")),
    ("zig-kraft-cebelnjak-69", include_str!("../templates/zig-kraft-cebelnjak-69.toml")),
    ("zig-kraft-storz-66", include_str!("../templates/zig-kraft-storz-66.toml")),
    ("kovanec-sivka-88", include_str!("../templates/kovanec-sivka-88.toml")),
    ("kovanec-kos-85", include_str!("../templates/kovanec-kos-85.toml")),
    ("plakat-krepka-88", include_str!("../templates/plakat-krepka-88.toml")),
    ("plakat-rdeca-85", include_str!("../templates/plakat-rdeca-85.toml")),
    ("venec-pomlad-88", include_str!("../templates/venec-pomlad-88.toml")),
    ("cipka-idrijska-85", include_str!("../templates/cipka-idrijska-85.toml")),
    ("cipka-rozete-88", include_str!("../templates/cipka-rozete-88.toml")),
    ("cvet-soncnica-76", include_str!("../templates/cvet-soncnica-76.toml")),
    ("cvet-marjetica-72", include_str!("../templates/cvet-marjetica-72.toml")),
    ("cvet-regrat-76", include_str!("../templates/cvet-regrat-76.toml")),
    ("vejici-sivka-72", include_str!("../templates/vejici-sivka-72.toml")),
    ("vejici-klas-76", include_str!("../templates/vejici-klas-76.toml")),
    ("vejici-ajda-72", include_str!("../templates/vejici-ajda-72.toml")),
    ("travnik-regrat-80", include_str!("../templates/travnik-regrat-80.toml")),
    ("travnik-marjetice-76", include_str!("../templates/travnik-marjetice-76.toml")),
    ("progasta-66", include_str!("../templates/progasta-66.toml")),
    ("oblak-63", include_str!("../templates/oblak-63.toml")),
    ("medved-88", include_str!("../templates/medved-88.toml")),
    ("trak-cebelnjak-76", include_str!("../templates/trak-cebelnjak-76.toml")),
    ("trak-smreka-80", include_str!("../templates/trak-smreka-80.toml")),
    ("trak-zlati-kos-76", include_str!("../templates/trak-zlati-kos-76.toml")),
    ("pecat-zlati-60", include_str!("../templates/pecat-zlati-60.toml")),
    ("pecat-modri-63", include_str!("../templates/pecat-modri-63.toml")),
    ("kozarec-med-85", include_str!("../templates/kozarec-med-85.toml")),
    ("kozarec-modri-88", include_str!("../templates/kozarec-modri-88.toml")),
    ("kaplje-medu-69", include_str!("../templates/kaplje-medu-69.toml")),
    ("kaplje-gozd-72", include_str!("../templates/kaplje-gozd-72.toml")),
    ("letnice-hrast-76", include_str!("../templates/letnice-hrast-76.toml")),
    ("letnice-hoja-72", include_str!("../templates/letnice-hoja-72.toml")),
    ("hrib-cebelnjak-80", include_str!("../templates/hrib-cebelnjak-80.toml")),
    ("hrib-gore-85", include_str!("../templates/hrib-gore-85.toml")),
    ("karo-rdeci-69", include_str!("../templates/karo-rdeci-69.toml")),
    ("karo-zeleni-66", include_str!("../templates/karo-zeleni-66.toml")),
    ("karo-modri-69", include_str!("../templates/karo-modri-69.toml")),
    ("emajl-modri-60", include_str!("../templates/emajl-modri-60.toml")),
    ("emajl-zeleni-63", include_str!("../templates/emajl-zeleni-63.toml")),
    ("krogi-medeni-72", include_str!("../templates/krogi-medeni-72.toml")),
    ("krogi-meta-69", include_str!("../templates/krogi-meta-69.toml")),
    ("deko-crna-80", include_str!("../templates/deko-crna-80.toml")),
    ("deko-smaragd-76", include_str!("../templates/deko-smaragd-76.toml")),
    ("vezenina-rdeca-80", include_str!("../templates/vezenina-rdeca-80.toml")),
    ("ptici-modra-76", include_str!("../templates/ptici-modra-76.toml")),
    ("ptici-rdeca-72", include_str!("../templates/ptici-rdeca-72.toml")),
    ("druzina-sivka-80", include_str!("../templates/druzina-sivka-80.toml")),
    ("druzina-bela-85", include_str!("../templates/druzina-bela-85.toml")),
    ("let-cebele-72", include_str!("../templates/let-cebele-72.toml")),
    ("let-cebele-mak-69", include_str!("../templates/let-cebele-mak-69.toml")),
    ("dva-stolpca-matica-88", include_str!("../templates/dva-stolpca-matica-88.toml")),
    ("dva-stolpca-tocilo-92", include_str!("../templates/dva-stolpca-tocilo-92.toml")),
    ("tri-celice-80", include_str!("../templates/tri-celice-80.toml")),
    ("tri-celice-kostanj-76", include_str!("../templates/tri-celice-kostanj-76.toml")),
    ("panji-v-vrsti-80", include_str!("../templates/panji-v-vrsti-80.toml")),
    ("casopis-88", include_str!("../templates/casopis-88.toml")),
    ("orodje-kraft-66", include_str!("../templates/orodje-kraft-66.toml")),
    ("orodje-belo-63", include_str!("../templates/orodje-belo-63.toml")),
    ("nacrt-panj-80", include_str!("../templates/nacrt-panj-80.toml")),
    ("nacrt-dimnik-76", include_str!("../templates/nacrt-dimnik-76.toml")),
    ("soncni-zarki-72", include_str!("../templates/soncni-zarki-72.toml")),
    ("soncni-zarki-lipa-69", include_str!("../templates/soncni-zarki-lipa-69.toml")),
    ("pokrov-obroc-medeni-45", include_str!("../templates/pokrov-obroc-medeni-45.toml")),
    ("pokrov-obroc-gozdni-48", include_str!("../templates/pokrov-obroc-gozdni-48.toml")),
    ("pokrov-obroc-crni-45", include_str!("../templates/pokrov-obroc-crni-45.toml")),
    ("pokrov-40-bel", include_str!("../templates/pokrov-40-bel.toml")),
    ("pokrov-40-temen", include_str!("../templates/pokrov-40-temen.toml")),
    ("pokrov-42-lipa", include_str!("../templates/pokrov-42-lipa.toml")),
    ("pokrov-satje-51", include_str!("../templates/pokrov-satje-51.toml")),
    ("pokrov-satje-kremni-54", include_str!("../templates/pokrov-satje-kremni-54.toml")),
    ("pokrov-lok-moder-48", include_str!("../templates/pokrov-lok-moder-48.toml")),
    ("pokrov-lok-kostanj-51", include_str!("../templates/pokrov-lok-kostanj-51.toml")),
    ("pokrov-dva-mak-51", include_str!("../templates/pokrov-dva-mak-51.toml")),
    ("pokrov-dva-ajda-54", include_str!("../templates/pokrov-dva-ajda-54.toml")),
    ("pokrov-cvet-roza-54", include_str!("../templates/pokrov-cvet-roza-54.toml")),
    ("pokrov-cvet-akacija-54", include_str!("../templates/pokrov-cvet-akacija-54.toml")),
    ("jantarni-rob-99x57", include_str!("../templates/jantarni-rob-99x57.toml")),
    ("cetrtine-80", include_str!("../templates/cetrtine-80.toml")),
    ("amfora-crna-78", include_str!("../templates/amfora-crna-78.toml")),
    ("cesnjeva-veja-69", include_str!("../templates/cesnjeva-veja-69.toml")),
    ("smrekova-ovalna-90x62", include_str!("../templates/smrekova-ovalna-90x62.toml")),
    ("velike-crke-99x68", include_str!("../templates/velike-crke-99x68.toml")),
    ("polno-satje-80", include_str!("../templates/polno-satje-80.toml")),
    ("porcelan-95x53", include_str!("../templates/porcelan-95x53.toml")),
    ("diagonala-80", include_str!("../templates/diagonala-80.toml")),
    ("stevilcnica-80", include_str!("../templates/stevilcnica-80.toml")),
    ("herbarij-arnika-99x68", include_str!("../templates/herbarij-arnika-99x68.toml")),
    ("amfora-lipa-78", include_str!("../templates/amfora-lipa-78.toml")),
    ("terakota-92x76", include_str!("../templates/terakota-92x76.toml")),
    ("pikcasta-66", include_str!("../templates/pikcasta-66.toml")),
    ("osmerokotnik-80", include_str!("../templates/osmerokotnik-80.toml")),
    ("obrazec-76", include_str!("../templates/obrazec-76.toml")),
    ("lesorez-kos-99x93", include_str!("../templates/lesorez-kos-99x93.toml")),
    ("retro-napis-95x53", include_str!("../templates/retro-napis-95x53.toml")),
    ("medeni-valovi-72", include_str!("../templates/medeni-valovi-72.toml")),
    ("stampiljka-kraft-64x72", include_str!("../templates/stampiljka-kraft-64x72.toml")),
    ("amfora-bela-78", include_str!("../templates/amfora-bela-78.toml")),
    ("plastnice-85", include_str!("../templates/plastnice-85.toml")),
    ("razglednica-105x74", include_str!("../templates/razglednica-105x74.toml")),
    ("ajdovo-polje-92x76", include_str!("../templates/ajdovo-polje-92x76.toml")),
    ("crno-bela-63", include_str!("../templates/crno-bela-63.toml")),
    ("ovoj-satje-200x60", include_str!("../templates/ovoj-satje-200x60.toml")),
    ("zastavica-72", include_str!("../templates/zastavica-72.toml")),
    ("soncnicno-polje-90x135", include_str!("../templates/soncnicno-polje-90x135.toml")),
    ("secesija-64x72", include_str!("../templates/secesija-64x72.toml")),
    ("amfora-kraft-78", include_str!("../templates/amfora-kraft-78.toml")),
    ("okno-v-poletje-80", include_str!("../templates/okno-v-poletje-80.toml")),
    ("tanka-crta-99x42", include_str!("../templates/tanka-crta-99x42.toml")),
    ("velik-cvet-80", include_str!("../templates/velik-cvet-80.toml")),
    ("matica-sepija-90x62", include_str!("../templates/matica-sepija-90x62.toml")),
    ("velika-kolicina-69", include_str!("../templates/velika-kolicina-69.toml")),
    ("solski-zvezek-99x68", include_str!("../templates/solski-zvezek-99x68.toml")),
    ("crna-ovalna-95x53", include_str!("../templates/crna-ovalna-95x53.toml")),
    ("amfora-pas-78", include_str!("../templates/amfora-pas-78.toml")),
    ("polmesec-76", include_str!("../templates/polmesec-76.toml")),
    ("amfora-travnik-78", include_str!("../templates/amfora-travnik-78.toml")),
    // nalepke za kozarec »Slovenski med« (tri velikosti, z izboklino zgoraj in brez nje), brez angleščine
    ("akacijev-grozd-kozarec-92", include_str!("../templates/akacijev-grozd-kozarec-92.toml")),
    ("soncni-cvet-kozarec-92", include_str!("../templates/soncni-cvet-kozarec-92.toml")),
    ("lipov-pas-kozarec-92", include_str!("../templates/lipov-pas-kozarec-92.toml")),
    ("kostanjev-list-kozarec-92", include_str!("../templates/kostanjev-list-kozarec-92.toml")),
    ("smrekov-rob-kozarec-92", include_str!("../templates/smrekov-rob-kozarec-92.toml")),
    ("gozdno-satje-kozarec-92", include_str!("../templates/gozdno-satje-kozarec-92.toml")),
    ("hojeva-noc-kozarec-92", include_str!("../templates/hojeva-noc-kozarec-92.toml")),
    ("ajdova-noc-kozarec-92", include_str!("../templates/ajdova-noc-kozarec-92.toml")),
    ("pisani-travnik-kozarec-92", include_str!("../templates/pisani-travnik-kozarec-92.toml")),
    ("akacijeva-cebela-kozarec-92", include_str!("../templates/akacijeva-cebela-kozarec-92.toml")),
    ("kostanjeva-skorja-kozarec-92", include_str!("../templates/kostanjeva-skorja-kozarec-92.toml")),
    ("lipov-cvet-kozarec-92", include_str!("../templates/lipov-cvet-kozarec-92.toml")),
    ("gozdna-jasa-kozarec-92", include_str!("../templates/gozdna-jasa-kozarec-92.toml")),
    ("smrekova-silhueta-kozarec-92", include_str!("../templates/smrekova-silhueta-kozarec-92.toml")),
    ("ajdova-pesem-kozarec-92", include_str!("../templates/ajdova-pesem-kozarec-92.toml")),
    ("hojev-storz-kozarec-92", include_str!("../templates/hojev-storz-kozarec-92.toml")),
    ("akacijeva-crta-kozarec-79", include_str!("../templates/akacijeva-crta-kozarec-79.toml")),
    ("kostanjeva-vinjeta-kozarec-79", include_str!("../templates/kostanjeva-vinjeta-kozarec-79.toml")),
    ("gozdni-krog-kozarec-79", include_str!("../templates/gozdni-krog-kozarec-79.toml")),
    ("ajdovo-cvetje-kozarec-79", include_str!("../templates/ajdovo-cvetje-kozarec-79.toml")),
    ("cvetni-venec-kozarec-69", include_str!("../templates/cvetni-venec-kozarec-69.toml")),
    ("lipov-listic-kozarec-69", include_str!("../templates/lipov-listic-kozarec-69.toml")),
    ("smrekov-vrh-kozarec-69", include_str!("../templates/smrekov-vrh-kozarec-69.toml")),
    ("hojeva-proga-kozarec-69", include_str!("../templates/hojeva-proga-kozarec-69.toml")),
    // za pole, ki prej niso imele nobenega dizajna
    ("drobna-crta-64x38", include_str!("../templates/drobna-crta-64x38.toml")),
    ("zlat-kot-64x38", include_str!("../templates/zlat-kot-64x38.toml")),
    ("vrvica-kraft-64x47", include_str!("../templates/vrvica-kraft-64x47.toml")),
    ("modri-rob-64x34", include_str!("../templates/modri-rob-64x34.toml")),
    ("gozdni-greben-99x38", include_str!("../templates/gozdni-greben-99x38.toml")),
    ("sivkina-vejica-99x38", include_str!("../templates/sivkina-vejica-99x38.toml")),
    ("crno-bela-vrstica-99x34", include_str!("../templates/crno-bela-vrstica-99x34.toml")),
    ("babicin-karo-70x37", include_str!("../templates/babicin-karo-70x37.toml")),
    ("poletno-sonce-70x42", include_str!("../templates/poletno-sonce-70x42.toml")),
    ("planinski-105x37", include_str!("../templates/planinski-105x37.toml")),
    ("nocni-salon-105x42", include_str!("../templates/nocni-salon-105x42.toml")),
    ("ljudski-ptici-60", include_str!("../templates/ljudski-ptici-60.toml")),
    ("okence-51", include_str!("../templates/okence-51.toml")),
    ("dan-cebel-57", include_str!("../templates/dan-cebel-57.toml")),
    ("siroka-medena-95x34", include_str!("../templates/siroka-medena-95x34.toml")),
];

/// Besedilo za kupljene predtiskane pole: (id, TOML). Lege so iz spletnega orodja, ne izmerjene.
pub const PREPRINTED: &[(&str, &str)] = &[
    ("czs-velika", include_str!("../templates/czs-velika.toml")),
    ("czs-srednja", include_str!("../templates/czs-srednja.toml")),
    ("czs-mala", include_str!("../templates/czs-mala.toml")),
    ("czs-likerji", include_str!("../templates/czs-likerji.toml")),
    ("czs-cvetni-prah", include_str!("../templates/czs-cvetni-prah.toml")),
];

/// Vsi vgrajeni dizajni, navadni in za predtiskane pole.
pub fn all_builtin() -> impl Iterator<Item = &'static (&'static str, &'static str)> {
    BUILTIN.iter().chain(PREPRINTED)
}

pub fn builtin(id: &str) -> Option<Template> {
    all_builtin()
        .find(|(i, _)| *i == id)
        .map(|(_, s)| Template::from_toml(s).expect("vgrajena predloga je veljavna"))
}

/// Podatki kataloga v glavi datoteke vgrajenega dizajna (pred prvo tabelo). Niso del dizajna:
/// `Template` jih nima, zato ne pridejo na tisk, v kopijo ali v izvoženo datoteko.
#[derive(Deserialize, Default)]
struct Catalogue {
    #[serde(default)]
    preview_kind: Option<String>,
    #[serde(default)]
    theme: Option<String>,
}

fn catalogue(id: &str) -> Option<&'static Catalogue> {
    static HEADS: OnceLock<HashMap<&'static str, Catalogue>> = OnceLock::new();
    let heads = HEADS.get_or_init(|| {
        // dovolj je glava pred prvo tabelo; cele predloge ni treba brati še enkrat
        let head = |s: &str| toml::from_str::<Catalogue>(s.split("\n[").next().unwrap_or_default()).unwrap_or_default();
        all_builtin().map(|(id, s)| (*id, head(s))).collect()
    });
    heads.get(id)
}

/// Vrsta medu, s katero galerija pokaže vgrajeni dizajn: vrstica `preview_kind = "..."` v glavi njegove
/// datoteke (neobvezna).
pub fn preview_kind(id: &str) -> Option<&'static str> {
    catalogue(id)?.preview_kind.as_deref()
}

/// Slog vgrajenega dizajna; po njem so dizajni na začetnem zaslonu razdeljeni v skupine.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Theme {
    Classic,
    Floral,
    Forest,
    Bees,
    Modern,
    Elegant,
    Vintage,
    Folk,
    Playful,
    Bold,
    Festive,
}

impl Theme {
    /// V vrstnem redu, kot so skupine na zaslonu.
    pub const ALL: [Theme; 11] = [
        Theme::Classic,
        Theme::Floral,
        Theme::Forest,
        Theme::Bees,
        Theme::Modern,
        Theme::Elegant,
        Theme::Vintage,
        Theme::Folk,
        Theme::Playful,
        Theme::Bold,
        Theme::Festive,
    ];

    /// Zapis v datoteki dizajna: `theme = "..."`.
    pub fn key(self) -> &'static str {
        match self {
            Theme::Classic => "klasicne",
            Theme::Floral => "cvetlicne",
            Theme::Forest => "gozdne",
            Theme::Bees => "cebele",
            Theme::Modern => "sodobne",
            Theme::Elegant => "elegantne",
            Theme::Vintage => "starinske",
            Theme::Folk => "ljudske",
            Theme::Playful => "vesele",
            Theme::Bold => "krepke",
            Theme::Festive => "praznicne",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Theme::Classic => "Klasične",
            Theme::Floral => "Cvetlične",
            Theme::Forest => "Gozd in drevje",
            Theme::Bees => "Čebele in satje",
            Theme::Modern => "Sodobne",
            Theme::Elegant => "Elegantne",
            Theme::Vintage => "Starinske",
            Theme::Folk => "Ljudske in domače",
            Theme::Playful => "Vesele",
            Theme::Bold => "Krepke za stojnico",
            Theme::Festive => "Praznične",
        }
    }
}

/// Slog vgrajenega dizajna: vrstica `theme = "..."` v glavi njegove datoteke. Predtiskane nalepke je nimajo.
pub fn theme(id: &str) -> Option<Theme> {
    let key = catalogue(id)?.theme.as_deref()?;
    Theme::ALL.into_iter().find(|t| t.key() == key)
}

/// Vezave, ki se izpišejo v angleščini.
const ENGLISH: [&str; 2] = ["{podnaslov}", "{drzava_en}"];

impl Template {
    /// Ali je na dizajnu tudi angleški prevod.
    pub fn has_english(&self) -> bool {
        let text = self.all_text();
        ENGLISH.iter().any(|k| text.contains(k))
    }
}

/// Prazen dizajn dane oblike: belo ozadje in eno vzorčno besedilo (vrsta medu).
pub fn blank(shape: Shape, name: &str) -> Template {
    let shape = shape.sanitized();
    let run = |size: f64| RunDef {
        text: "{vrsta}".into(),
        font: "nunito".into(),
        weight: 800,
        italic: false,
        size,
        tracking: 0.0,
        color: "#1A1A1A".into(),
    };
    let size = |side: f64| (side * 0.1).clamp(2.5, 9.0);
    let text = match shape {
        Shape::Amphora { width, margin } => {
            let depth = crate::render::Amph::new(width, margin).depth();
            TextEl { place: Place::Arc, d: depth * 0.5, margin: 4.0, runs: vec![run(size(depth))], ..Default::default() }
        }
        Shape::Round { diameter: w, .. } => line(w * 0.8, run(size(w))),
        Shape::Rect { width, height, .. } | Shape::Ellipse { width, height, .. } | Shape::Jar { width, height, .. } => {
            line(width * 0.85, run(size(width.min(height * 1.6))))
        }
    };
    let white = Element::Background { color: "#FFFFFF".into(), stops: Vec::new() };
    Template {
        name: name.to_string(),
        description: String::new(),
        shape,
        overprint: None,
        elements: vec![white.into(), Element::Text(text).into()],
        references: Vec::new(),
    }
}

/// Začetek za predtiskano nalepko dane oblike: samo podatki, ki se običajno dotiskajo.
pub fn blank_overprint(shape: Shape, name: &str, sheet: &str) -> Template {
    let shape = shape.sanitized();
    let (w, h) = extent(&shape);
    let amphora = !shape.is_centred();
    let size = (h * 0.055).clamp(2.6, 4.5);
    let rows = ["{vrsta}", "{kolicina}", "Uporabno najmanj do: {rok}", "Lot: {lot}", "Država porekla: {drzava}", "{ime}", "{naslov}"];
    let step = size * 1.35;
    // vrstice v spodnjih dveh tretjinah, kjer je na kupljenih nalepkah običajno prostor
    let first = h * 0.62 - step * (rows.len() as f64 - 1.0) / 2.0;
    let elements = rows
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let run = RunDef { text: (*text).into(), font: "barlow".into(), weight: 500, italic: false, size, tracking: 0.0, color: black() };
            let depth = first + step * i as f64;
            let el = if amphora {
                TextEl { place: Place::Arc, d: depth, margin: 4.0, runs: vec![run], ..Default::default() }
            } else {
                TextEl { y: depth - h / 2.0, max_width: w * 0.7, runs: vec![run], ..Default::default() }
            };
            Element::Text(el).into()
        })
        .collect();
    let overprint = Some(Overprint { sheet: sheet.to_string(), ..Default::default() });
    Template { name: name.to_string(), description: String::new(), shape, overprint, elements, references: Vec::new() }
}

/// Ravna vrstica na sredini, največ `max_width` mm.
fn line(max_width: f64, run: RunDef) -> TextEl {
    // osnovnica malo pod sredino, da so velike črke navpično na sredini
    TextEl { place: Place::Line, y: run.size * 0.35, max_width, runs: vec![run], ..Default::default() }
}

// ---------- sprememba oblike in velikosti ----------

/// Ali se element na tej obliki sploh nariše.
pub fn supported(el: &Element, shape: &Shape) -> bool {
    let amphora = !shape.is_centred();
    match el {
        Element::CutOutline { .. } | Element::Traces { .. } => amphora,
        _ => true,
    }
}

/// Mere nalepke (širina, višina) in, pri amfori, globina.
fn extent(shape: &Shape) -> (f64, f64) {
    match *shape {
        Shape::Round { diameter, .. } => (diameter, diameter),
        Shape::Rect { width, height, .. } | Shape::Ellipse { width, height, .. } | Shape::Jar { width, height, .. } => (width, height),
        Shape::Amphora { width, margin } => (width, crate::render::Amph::new(width, margin).depth()),
    }
}

/// Pretvori predlogo v drugo obliko ali velikost: lege se raztegnejo po oseh, velikosti sorazmerno
/// (po manjšem faktorju), okrasi dobijo mere nove oblike. Vrne novo predlogo in imena plasti,
/// ki jih nova oblika ne pozna in so izpuščene.
pub fn convert(t: &Template, to: &Shape) -> (Template, Vec<String>) {
    let t = t.sanitized();
    let mut to = to.sanitized();
    let from = t.shape.clone();
    let ((ow, oh), (nw, nh)) = (extent(&from), extent(&to));
    let (sx, sy) = (nw / ow, nh / oh);
    let k = sx.min(sy);
    let (a0, a1) = (!from.is_centred(), !to.is_centred());
    let r = |v: f64| (v * 1000.0).round() / 1000.0;
    // lega: x od sredine; y od sredine (okrogla ...) oziroma globina (amfora)
    let px = |x: f64| r(x * sx);
    let py = |y: f64| {
        let centred = if a0 { y - oh / 2.0 } else { y };
        r(centred * sy + if a1 { nh / 2.0 } else { 0.0 })
    };
    let half = nw.min(nh) / 2.0;
    // notranja črta okrogle nalepke je zapisana v obliki
    let wants_line = t.elements.iter().any(|l| matches!(l.el, Element::InnerLine { .. }));
    if let Shape::Round { diameter, inner_r, open_deg, low_r, .. } = &mut to {
        if let Shape::Round { diameter: d0, inner_r: i0, open_deg: o0, low_r: l0, .. } = from {
            let q = *diameter / d0;
            if *inner_r <= 0.0 {
                (*inner_r, *open_deg, *low_r) = (r(i0 * q), o0, r(l0 * q));
            }
        }
        if wants_line && *inner_r <= 0.0 {
            *inner_r = r(*diameter * 0.42);
        }
    }
    let round_to = matches!(to, Shape::Round { .. });
    let round_from = matches!(from, Shape::Round { .. });
    let mut dropped = Vec::new();
    let mut elements = Vec::new();
    for l in &t.elements {
        if !supported(&l.el, &to) {
            dropped.push(l.display_name());
            continue;
        }
        let mut l = l.clone();
        if let Some(d) = &mut l.style.dash {
            d.iter_mut().for_each(|v| *v = r(*v * k));
        }
        match &mut l.el {
            Element::Background { .. } | Element::Traces { .. } => {}
            Element::Field { r_base, r_tip, teeth, inset, pitch, tooth, .. } => {
                if round_to {
                    if round_from {
                        (*r_base, *r_tip) = (r(*r_base * k), r(*r_tip * k));
                    } else {
                        (*r_base, *r_tip, *teeth) = (r(half * 0.9), r(half * 0.857), 64);
                        (*inset, *pitch, *tooth) = (0.0, 0.0, 0.0);
                    }
                } else if round_from {
                    (*inset, *pitch, *tooth) = (r(half * 0.1), 1.7, 1.25);
                    (*r_base, *r_tip, *teeth) = (0.0, 0.0, 0);
                } else {
                    (*inset, *tooth) = (r(*inset * k), r(*tooth * k));
                }
            }
            Element::Dots { dot_r, r: ring, count, inset, pitch, .. } => {
                if round_to {
                    if round_from {
                        *ring = r(*ring * k);
                    } else {
                        (*ring, *count, *inset, *pitch) = (r(half * 0.948), 72, 0.0, 0.0);
                    }
                } else if round_from {
                    (*inset, *pitch) = (r(half * 0.05), 1.7);
                    (*ring, *count) = (0.0, 0);
                } else {
                    *inset = r(*inset * k);
                }
                *dot_r = r(*dot_r * k.min(1.5));
            }
            Element::Honeycomb { mode, clip, .. } => {
                if a0 != a1 {
                    *mode = if a1 { HoneyMode::Sides } else { HoneyMode::Radial };
                    *clip = None;
                } else if let Some(c) = clip {
                    c.iter_mut().for_each(|v| *v = r(*v * k));
                }
            }
            Element::InnerLine { top, bottom, side, .. } => {
                if round_from && !round_to {
                    (*top, *bottom, *side) = (r(half * 0.15), r(half * 0.15), r(half * 0.15));
                } else {
                    (*top, *bottom, *side) = (r(*top * k), r(*bottom * k), r(*side * k));
                }
            }
            Element::CutOutline { .. } | Element::Ornament { .. } => {}
            Element::Bees { gap, y, scale, .. } => {
                (*gap, *y, *scale) = (r(*gap * k), py(*y), r(*scale * k));
            }
            Element::BeeOutline { scale, x, y, d, .. } => {
                let old = if a0 { (0.0, *d) } else { (*x, *y) };
                if a1 {
                    (*x, *y, *d) = (0.0, 0.0, py(old.1));
                } else {
                    (*x, *y, *d) = (px(old.0), py(old.1), 0.0);
                }
                *scale = r(*scale * k);
            }
            Element::Text(te) => {
                for run in &mut te.runs {
                    run.size = r((run.size * k).clamp(MIN_FONT_MM, MAX_FONT_MM));
                }
                te.stroke_width = r(te.stroke_width * k);
                te.fit_width = r(te.fit_width * k);
                (te.wrap_width, te.max_width, te.margin) = (r(te.wrap_width * sx), r(te.max_width * sx), r(te.margin * sx));
                (te.r, te.cx, te.cy) = (r(te.r * k), px(te.cx), py(te.cy));
                let size = te.runs.iter().map(|x| x.size).fold(0.0, f64::max);
                match (te.place, a0, a1) {
                    (Place::Line | Place::Arc, false, false) => {
                        (te.x, te.y) = (px(te.x), py(te.y));
                        (te.fit_r, te.fit_y) = (r(te.fit_r * k), r(te.fit_y * sy));
                    }
                    (Place::Line | Place::Arc, true, true) => {
                        (te.d, te.offset) = (r(te.d * sy), px(te.offset));
                    }
                    // amfora -> ravna vrstica
                    (Place::Line | Place::Arc, true, false) => {
                        let depth = if te.from_bottom { oh - te.d } else { te.d };
                        te.place = Place::Line;
                        (te.x, te.y) = (px(te.offset), py(depth));
                        (te.d, te.offset, te.from_bottom, te.margin) = (0.0, 0.0, false, 0.0);
                        te.max_width = r(nw * 0.85);
                    }
                    // ravna vrstica -> lok na amfori
                    (Place::Line | Place::Arc, false, true) => {
                        te.place = Place::Arc;
                        te.d = py(te.y).clamp(size.min(nh), nh);
                        te.offset = px(te.x);
                        (te.x, te.y, te.rotation, te.fit_r, te.fit_y, te.max_width, te.margin) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 4.0);
                        te.align = Align::Center;
                    }
                    // besedilo v krogu ohrani krog; polmer in središče sta že preračunana
                    (Place::ArcTop | Place::ArcBottom, _, _) => {}
                }
            }
            Element::Image { x, y, w, h, .. } => {
                (*x, *y, *w, *h) = (px(*x), py(*y), r(*w * k), r(*h * k));
            }
            Element::RectShape { x, y, w, h, corner_r, stroke_width, .. } => {
                (*x, *y, *w, *h) = (px(*x), py(*y), r(*w * k), r(*h * k));
                (*corner_r, *stroke_width) = (r(*corner_r * k), r(*stroke_width * k));
            }
            Element::EllipseShape { x, y, rx, ry, stroke_width, .. } => {
                (*x, *y, *rx, *ry, *stroke_width) = (px(*x), py(*y), r(*rx * k), r(*ry * k), r(*stroke_width * k));
            }
            Element::LineShape { x1, y1, x2, y2, stroke_width, dash, .. } => {
                (*x1, *y1, *x2, *y2, *stroke_width) = (px(*x1), py(*y1), px(*x2), py(*y2), r(*stroke_width * k));
                if let Some(d) = dash {
                    d.iter_mut().for_each(|v| *v = r(*v * k));
                }
            }
            Element::Path { x, y, w, h, stroke_width, .. } => {
                (*x, *y, *w, *h, *stroke_width) = (px(*x), py(*y), r(*w * k), r(*h * k), r(*stroke_width * k));
            }
            Element::Barcode { x, y, w, h, .. } => {
                (*x, *y, *w, *h) = (px(*x), py(*y), r(*w * k), r(*h * k));
            }
        }
        l.el = l.el.sanitized();
        elements.push(l);
    }
    (Template { name: t.name.clone(), description: t.description.clone(), shape: to, overprint: t.overprint.clone(), elements, references: t.references.clone() }, dropped)
}
