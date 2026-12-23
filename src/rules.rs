//! Pravila označevanja medu in za druge izdelke samo tista, ki so v virih potrjena (viri: `SOURCES`). Kar predpis zahteva, ustavi tisk (`Level::Block`);
//! nasveti in verjetne napake so opozorila (`Level::Warn`), ki jih uporabnik lahko pusti.
//!
//! Vsako sporočilo pove, kaj je narobe in kako se to popravi. Kar v virih ni potrjeno, tu ni pravilo.
use crate::model::{alcohol_number, bare_lot, Date, Fields, Group, Precision, Product, FRESH};
use crate::profile::full_address;
use crate::render::{render, Amph, Options, Printed, Rendered};
use crate::template::{Element, Fixed, Shape, Template, TextEl};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// zahteva predpisa: tisk ni dovoljen
    Block,
    /// nasvet: uporabnik odloči sam
    Warn,
}

/// Česa se ugotovitev tiče.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    Name,
    Quantity,
    Date,
    Lot,
    Packer,
    Origin,
    Size,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub level: Level,
    pub topic: Topic,
    pub text: String,
}

/// Viri za okno »Kaj mora biti na nalepki«.
pub const SOURCES: &[(&str, &str)] = &[
    ("Ministrstvo za kmetijstvo: nova pravila označevanja medu", "https://www.gov.si/novice/2026-06-15-nova-pravila-oznacevanja-medu-so-pomemben-korak-v-boju-proti-potvorbam/"),
    ("Čebelarska zveza Slovenije: primer pravilne nalepke", "https://czs.si/wp-content/uploads/2025/12/Kartica_tisk_ponatis1.pdf"),
    ("Pravilnik o kakovosti in označevanju medu", "https://pisrs.si/pregledPredpisa?id=PRAV16093"),
    ("Uredba (EU) 1169/2011 o informacijah o živilih", "https://eur-lex.europa.eu/legal-content/SL/TXT/HTML/?uri=CELEX:02011R1169-20250401"),
    ("Pravilnik o označevanju serije (lota)", "https://pisrs.si/pregledPredpisa?id=PRAV12209"),
    ("Predpis o količinah predpakiranih izdelkov", "https://pisrs.si/api/datoteke/integracije/352503902"),
];

/// Pod to površino nalepke (cm²) zadošča manjša pisava.
pub const SMALL_AREA_CM2: f64 = 80.0;
const X_HEIGHT_MM: f64 = 1.2;
const X_HEIGHT_SMALL_MM: f64 = 0.9;
/// Zaokroževanje mer v predlogi ne sme biti kršitev.
const TOLERANCE_MM: f64 = 0.005;
const OLD_BLENDS: &str = "mešanica medu";
const BAKING: &str = "samo za kuhanje in peko";

#[derive(Default)]
struct Findings(Vec<Finding>);

impl Findings {
    fn add(&mut self, level: Level, topic: Topic, text: impl Into<String>) {
        let finding = Finding { level, topic, text: text.into() };
        if !self.0.contains(&finding) {
            self.0.push(finding);
        }
    }
    fn block(&mut self, topic: Topic, text: impl Into<String>) {
        self.add(Level::Block, topic, text);
    }
    fn warn(&mut self, topic: Topic, text: impl Into<String>) {
        self.add(Level::Warn, topic, text);
    }
}

fn low(s: &str) -> String {
    s.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "3,95"
fn mm(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').replace('.', ",")
}

// ---------- mere ----------

/// Površina nalepke v cm². Predpis govori o največji površini embalaže, načina merjenja pa viri ne
/// povedo; program vzame površino nalepke.
pub fn label_area_cm2(shape: &Shape) -> f64 {
    let mm2 = match shape.sanitized() {
        Shape::Round { diameter, .. } => std::f64::consts::PI * (diameter / 2.0).powi(2),
        Shape::Rect { width, height, .. } => width * height,
        Shape::Ellipse { width, height, .. } => std::f64::consts::PI * width * height / 4.0,
        Shape::Amphora { width, margin } => {
            let g = Amph::new(width, margin);
            g.half * (g.r_out.powi(2) - g.r_in.powi(2))
        }
    };
    mm2 / 100.0
}

/// Najmanjša višina malih črk (črka x) za obvezne podatke.
pub fn min_x_height(shape: &Shape) -> f64 {
    if label_area_cm2(shape) < SMALL_AREA_CM2 { X_HEIGHT_SMALL_MM } else { X_HEIGHT_MM }
}

/// Najmanjša višina številk neto količine.
pub fn min_digit_height(grams: f64) -> f64 {
    match grams {
        g if g <= 50.0 => 2.0,
        g if g <= 200.0 => 3.0,
        g if g <= 1000.0 => 4.0,
        _ => 6.0,
    }
}

// ---------- neto količina ----------

/// Število in enota, kot sta vpisana: "450gr." -> ("450", 450, "gr").
fn number_unit(s: &str) -> Option<(String, f64, String)> {
    let s = s.trim().trim_end_matches('.').trim();
    let split = s.find(|c: char| !(c.is_ascii_digit() || matches!(c, ',' | '.'))).filter(|i| *i > 0)?;
    let (number, unit) = s.split_at(split);
    let number = number.trim_end_matches(['.', ',']);
    let value: f64 = number.replace(',', ".").parse().ok()?;
    (value > 0.0).then(|| (number.replace('.', ","), value, unit.trim().to_lowercase()))
}

/// Število in enota mase, če je zapis razumljiv: "450gr." -> (450, "g").
fn quantity_parts(s: &str) -> Option<(String, f64, &'static str)> {
    let (number, value, unit) = number_unit(s)?;
    let unit = match unit.as_str() {
        "g" | "gr" | "gram" | "grama" | "grame" | "gramov" => "g",
        "kg" | "kilogram" | "kilograma" | "kilograme" | "kilogramov" => "kg",
        _ => return None,
    };
    Some((number, value, unit))
}

/// Število in enota prostornine: "375ml" -> (375, "ml").
fn volume_parts(s: &str) -> Option<(String, f64, &'static str)> {
    let (number, value, unit) = number_unit(s)?;
    let unit = match unit.as_str() {
        "ml" | "mililitrov" => "ml",
        "cl" | "centilitrov" => "cl",
        "l" | "liter" | "litra" | "litre" | "litrov" => "l",
        _ => return None,
    };
    Some((number, value, unit))
}

/// Prostornina v mililitrih.
pub fn millilitres(s: &str) -> Option<f64> {
    volume_parts(s).map(|(_, value, unit)| match unit {
        "l" => value * 1000.0,
        "cl" => value * 10.0,
        _ => value,
    })
}

/// Pravilno zapisana količina za izdelek: masa pri medu in cvetnem prahu, prostornina pri pijačah.
pub fn normal_for(product: Product, s: &str) -> Option<String> {
    match product.group() {
        Group::Spirits => volume_parts(s).map(|(number, _, unit)| format!("{number} {unit}")),
        _ => normal_quantity(s),
    }
}

/// Pravilno zapisana količina ("450 g", "1,5 kg"), če je jasno, kaj je mišljeno.
pub fn normal_quantity(s: &str) -> Option<String> {
    quantity_parts(s).map(|(number, _, unit)| format!("{number} {unit}"))
}

pub fn grams(s: &str) -> Option<f64> {
    quantity_parts(s).map(|(_, value, unit)| if unit == "kg" { value * 1000.0 } else { value })
}

fn check_quantity(f: &Fields, out: &mut Findings) {
    let q = f.quantity.trim();
    let (units, example) = match f.product.group() {
        Group::Honey => ("g ali kg", "450 g"),
        Group::Spirits => ("ml, cl ali l", "375 ml"),
        Group::Pollen => ("g ali kg", "50 g"),
    };
    if q.is_empty() {
        out.block(Topic::Quantity, format!("Manjka neto količina. Izberi jo ali vpiši, npr. {example}."));
        return;
    }
    match normal_for(f.product, q) {
        None => out.block(Topic::Quantity, format!("Neto količina »{q}« ni pravilna. Vpiši število in {units}, npr. {example}.")),
        Some(right) if right != q => out.block(Topic::Quantity, format!("Neto količina »{q}« ni pravilno zapisana. Vpiši jo tako: {right}.")),
        Some(_) => {}
    }
}

// ---------- država porekla ----------

/// Države z deleži: "Slovenija 70 %, Hrvaška 30 %".
pub fn countries(s: &str) -> Vec<(String, Option<f64>)> {
    s.replace(" in ", ",")
        .split([',', ';', '/', '+'])
        // decimalna vejica deleža ("33,5 %") ne loči držav
        .fold(Vec::<String>::new(), |mut parts, part| {
            let decimal = part.trim_end().ends_with('%') && part.trim_start().starts_with(|c: char| c.is_ascii_digit());
            match parts.last_mut() {
                Some(last) if decimal && last.ends_with(|c: char| c.is_ascii_digit()) => {
                    last.push('.');
                    last.push_str(part);
                }
                _ => parts.push(part.to_string()),
            }
            parts
        })
        .iter()
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .map(|part| {
            let digits = part.find(|c: char| c.is_ascii_digit());
            let share = digits.and_then(|i| part[i..].trim().strip_suffix('%')?.trim().parse().ok());
            let name = match digits {
                Some(i) if share.is_some() => &part[..i],
                _ => part,
            };
            (name.trim().to_string(), share)
        })
        .collect()
}

fn check_origin(f: &Fields, out: &mut Findings) {
    let text = low(&f.country);
    if text.is_empty() {
        out.block(Topic::Origin, "Manjka država porekla. Vpiši državo, v kateri je bil med pridelan, npr. Slovenija.");
        return;
    }
    if text.contains(OLD_BLENDS) || matches!(text.as_str(), "eu" | "evropska unija") {
        out.block(Topic::Origin, "Zapis »mešanica medu« ali »EU« ni več dovoljen. Naštej vse države z deleži, npr. Slovenija 70 %, Hrvaška 30 %.");
        return;
    }
    let list = countries(&f.country);
    if list.len() < 2 {
        return;
    }
    let shares: Vec<f64> = list.iter().filter_map(|(name, share)| share.filter(|_| !name.is_empty())).collect();
    if shares.len() < list.len() {
        out.block(Topic::Origin, "Pri medu iz več držav mora vsaka imeti svoj delež. Vpiši npr. Slovenija 70 %, Hrvaška 30 %.");
        return;
    }
    if shares.windows(2).any(|w| w[1] > w[0]) {
        out.block(Topic::Origin, "Države porekla morajo biti naštete od največjega deleža do najmanjšega. Zamenjaj vrstni red.");
    }
    let sum: f64 = shares.iter().sum();
    if (sum - 100.0).abs() > 1.0 {
        out.block(Topic::Origin, format!("Deleži držav porekla morajo skupaj znašati 100 %, zdaj znašajo {} %. Popravi deleže.", mm(sum)));
    }
}

// ---------- ime ----------

fn check_name(f: &Fields, out: &mut Findings) {
    let name = low(&f.kind);
    if name.is_empty() {
        out.block(Topic::Name, "Manjka vrsta medu. Izberi jo na seznamu, npr. Cvetlični med.");
        return;
    }
    for word in ["domači med", "naravni med"] {
        if name.contains(word) {
            out.warn(Topic::Name, format!("Ime »{word}« ni dovoljeno, ker je zavajajoče. Izberi npr. Cvetlični med ali Gozdni med."));
        }
    }
    if name.contains("slovenski med") {
        out.warn(Topic::Name, "Ime »Slovenski med« smejo uporabljati samo čebelarji s potrdilom (certifikatom). Če ga nimaš, izberi drugo ime.");
    }
    for word in ["kočevski gozdni med", "kraški med", "istrski med", "istarski med"] {
        if name.contains(word) {
            out.warn(Topic::Name, format!("Ime »{word}« je zaščiteno in dovoljeno samo s potrdilom (certifikatom). Če ga nimaš, izberi drugo ime."));
        }
    }
    if name.contains("cvetnim prahom") || name.contains("med z ") {
        out.warn(Topic::Name, "Med z dodatki ni več samo »med«: na nalepki naj bo opisano, kaj vsebuje (sestavine). Te podatke dodaj v dizajn.");
    }
    let known = name.split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "med" | "medu" | "samotok"));
    if !known {
        out.warn(Topic::Name, format!("V imenu »{}« ni besede »med«. Vpiši npr. Lipov med.", f.kind.trim()));
    }
}

// ---------- rok in lot ----------

fn months_between(from: Date, to: Date) -> i32 {
    (to.year - from.year) * 12 + to.month as i32 - from.month as i32
}

fn check_date(f: &Fields, today: Date, out: &mut Findings) {
    let d = f.best_before;
    let Some(precision) = d.precision() else {
        out.block(Topic::Date, "Rok uporabe manjka ali ne obstaja. Izberi pravi dan, mesec in leto.");
        return;
    };
    // zadnji dan, ki ga zapis še pomeni
    let last = match precision {
        Precision::Day => d,
        Precision::Month => Date { day: Date::days_in_month(d.month, d.year), ..d },
        Precision::Year => Date { day: 31, month: 12, year: d.year },
    };
    if (last.year, last.month, last.day) < (today.year, today.month, today.day) {
        out.warn(Topic::Date, format!("Rok uporabe ({}) je že mimo. Preveri datum.", d.long()));
        return;
    }
    let months = months_between(today, last);
    if precision == Precision::Year && months < 18 {
        out.warn(Topic::Date, "Samo leto zadošča, če je med uporaben več kot 18 mesecev. Dodaj še mesec.");
    }
    if precision == Precision::Month && months < 3 {
        out.warn(Topic::Date, "Če je med uporaben manj kot 3 mesece, mora biti v roku tudi dan. Izberi dan, mesec in leto.");
    }
}

fn check_lot(f: &Fields, out: &mut Findings) {
    let lot = f.lot.trim();
    if lot.is_empty() {
        if f.product.group() == Group::Spirits {
            out.block(Topic::Lot, "Manjka lot (številka serije). Na tej nalepki ni roka uporabe z dnem, zato je lot obvezen. Vpiši npr. L/1/2026.");
        } else if !f.lot_optional() {
            out.block(Topic::Lot, "Manjka lot (številka serije). Obvezen je, kadar v roku uporabe ni dneva. Vpiši npr. L/1/2026 ali izberi rok z dnem.");
        }
        return;
    }
    let bare = lot.trim_start_matches(['L', 'l']).trim_start_matches([':', '/', ' ']);
    let parts: Vec<Option<u32>> = bare.split(['.', '/', '-']).map(|p| p.trim().parse().ok()).collect();
    if let [Some(day), Some(month), Some(year)] = parts[..] {
        if (Date { day, month, year: year as i32 }).precision() == Some(Precision::Day) {
            out.warn(Topic::Lot, "Lot naj ne bo zapisan kot datum, da ga kupec ne zamenja z rokom uporabe. Vpiši npr. L/1/2026.");
        }
    }
}

fn check_packer(f: &Fields, out: &mut Findings) {
    const FIX: &str = "Vpiši ga pod »Čebelarji«.";
    if f.packer_name.trim().is_empty() {
        out.block(Topic::Packer, format!("Manjka ime čebelarja. {FIX}"));
    }
    if f.packer_address.trim().is_empty() {
        out.block(Topic::Packer, format!("Manjka naslov čebelarja. {FIX}"));
    } else if !full_address(&f.packer_address) {
        // zapisi naslovov so različni, zato samo opozorilo
        out.warn(Topic::Packer, "Naslov čebelarja mora biti poln: ulica s hišno številko, pošta in kraj, npr. Glavna ulica 1, 1000 Ljubljana.");
    }
}

/// Liker, medica in žganje: viri zanje ne navajajo posebnih pravil, zato samo opozorila.
fn check_spirits(f: &Fields, out: &mut Findings) {
    if f.kind.trim().is_empty() {
        out.warn(Topic::Name, format!("Ni izbrano, kakšen je izdelek ({}). Izberi na seznamu.", f.product.kinds().join(", ")));
    }
    let alcohol = f.alcohol.trim();
    if alcohol.is_empty() {
        out.warn(Topic::Other, "Ni vpisan delež alkohola. Vpiši število, npr. 18.");
    } else if alcohol_number(alcohol).is_none() {
        out.warn(Topic::Other, format!("Delež alkohola »{alcohol}« ni razumljiv. Vpiši samo število, npr. 18."));
    }
}

fn check_pollen(f: &Fields, out: &mut Findings) {
    let kind = low(&f.kind);
    if kind.is_empty() {
        out.warn(Topic::Name, "Ni izbrana vrsta cvetnega prahu (svež, liofiliziran ali posušen). Izberi jo na seznamu.");
    }
    if kind == FRESH && !f.cold {
        out.warn(Topic::Other, "Svež cvetni prah sodi v hladilnik. Obkljukaj »Natisni: hranite v hladilniku«.");
    }
}

/// Preveri vpisane podatke; `today` je današnji datum.
pub fn check_fields_at(f: &Fields, today: Date) -> Vec<Finding> {
    let mut out = Findings::default();
    let group = f.product.group();
    match group {
        Group::Honey => check_name(f, &mut out),
        Group::Spirits => check_spirits(f, &mut out),
        Group::Pollen => check_pollen(f, &mut out),
    }
    check_quantity(f, &mut out);
    // za pijače viri roka uporabe ne zahtevajo
    if group != Group::Spirits {
        check_date(f, today, &mut out);
    }
    check_lot(f, &mut out);
    check_packer(f, &mut out);
    // zapis države z deleži je pravilo samo za med
    if group == Group::Honey {
        check_origin(f, &mut out);
    }
    out.0
}

pub fn check_fields(f: &Fields) -> Vec<Finding> {
    check_fields_at(f, Date::today())
}

// ---------- nalepka ----------

/// Podatek na nalepki: vezave, ime v sporočilu in področje.
const PRINTED: &[(&[&str], &str, Topic)] = &[
    (&["{vrsta}", "{VRSTA}", "{vrsta_kratko}"], "vrsta medu", Topic::Name),
    (&["{kolicina}"], "neto količina", Topic::Quantity),
    (&["{rok}", "{rok_kratko}"], "rok uporabe", Topic::Date),
    (&["{lot}", "{lot_stevilka}"], "lot", Topic::Lot),
    (&["{drzava}", "{DRZAVA}"], "država porekla", Topic::Origin),
    (&["{ime}", "{polnilec}"], "ime čebelarja", Topic::Packer),
    (&["{naslov}", "{polnilec}", "{naslov_tel}", "{ulica}"], "naslov čebelarja", Topic::Packer),
];

/// Ali je podatek že na kupljeni nalepki in ga ni treba dotiskati.
fn preprinted(t: &Template, topic: Topic) -> bool {
    match topic {
        Topic::Name => t.already(Fixed::Ime),
        Topic::Origin => t.overprint.as_ref().is_some_and(|o| !o.country.is_empty()),
        _ => false,
    }
}

/// Kar mora veljati samo za besedilo na predtiskani nalepki.
fn check_overprint(t: &Template, f: &Fields, out: &mut Findings) {
    let Some(o) = &t.overprint else { return };
    let text = t.all_text();
    let country = f.country.trim();
    if !o.country.is_empty() && !country.is_empty() && low(&o.country) != low(country) {
        out.block(
            Topic::Origin,
            format!("Na kupljeni nalepki je že natisnjena država porekla {}, vpisana pa je {country}. Za to vsebino uporabi drugo nalepko.", o.country),
        );
    }
    if o.has(Fixed::Lot) && text.contains("{lot}") && low(&f.lot).starts_with('l') {
        out.warn(Topic::Lot, "Črka L je na nalepki že natisnjena in bo dvakrat. V »Uredi oblikovanje« uporabi podatek »Lot brez črke L«.");
    }
}

fn has(p: &Printed, keys: &[&str]) -> bool {
    keys.iter().any(|k| p.source.contains(k))
}

/// Preveri izrisano nalepko: ali so vsi podatki na njej, z obveznimi besedami in dovolj veliki.
pub fn check_label(t: &Template, f: &Fields, r: &Rendered) -> Vec<Finding> {
    let mut out = Findings::default();
    let min_x = min_x_height(&t.shape);
    let template_text = t.all_text();
    let group = f.product.group();
    if t.group() != group {
        out.block(
            Topic::Other,
            format!("Ta dizajn je za izdelek »{}«, vpisani podatki pa so za »{}«. Izberi drug dizajn ali druge podatke.", t.group().label(), group.label()),
        );
        return out.0;
    }
    check_overprint(t, f, &mut out);
    let whole_address = ["{naslov}", "{polnilec}", "{naslov_tel}"].iter().any(|k| template_text.contains(k));
    if template_text.contains("{ulica}") && !template_text.contains("{posta}") && !whole_address {
        out.block(Topic::Packer, "Na dizajnu je samo ulica čebelarja, manjkata pošta in kraj. Dodaj ju v »Uredi oblikovanje« (Dodaj - Podatek).");
    }
    if group == Group::Honey && template_text.contains("{vrsta_kratko}") && !low(&f.kind).is_empty() && !low(&f.kind).ends_with(" med") {
        out.warn(Topic::Name, format!("Na tej nalepki se natisne samo prvi del imena pred besedo »med«. Preveri, ali je »{}« na njej pravilno.", f.kind.trim()));
    }
    if group == Group::Spirits && !f.alcohol.trim().is_empty() && !template_text.contains("{alkohol}") {
        out.warn(Topic::Other, "Na dizajnu ni prostora za delež alkohola. Dodaj ga v »Uredi oblikovanje« (Dodaj - Podatek).");
    }
    for (keys, name, topic) in PRINTED {
        let topic = *topic;
        let name = if topic == Topic::Name && group != Group::Honey { &"ime izdelka" } else { name };
        let needed = match topic {
            Topic::Date => group != Group::Spirits,
            Topic::Origin => group == Group::Honey,
            _ => true,
        };
        if topic == Topic::Quantity && t.quantity_by_hand() && !keys.iter().any(|k| template_text.contains(k)) {
            out.warn(topic, "Na nalepki je prazen okvir: količino vpiši ročno, s številkami, visokimi vsaj 4 mm (nad 1 kg vsaj 6 mm).");
            continue;
        }
        if !keys.iter().any(|k| template_text.contains(k)) {
            if !needed || preprinted(t, topic) || (topic == Topic::Lot && f.lot_optional()) {
                continue;
            }
            out.block(topic, format!("Na dizajnu ni prostora za podatek: {name}. Izberi drug dizajn ali ga dodaj v »Uredi oblikovanje« (Dodaj - Podatek)."));
            continue;
        }
        if topic == Topic::Quantity {
            continue;
        }
        // pošta je drugi del naslova
        let part = |p: &Printed| *name == "naslov čebelarja" && has(p, &["{posta}"]);
        let x = r.prints.iter().filter(|p| has(p, keys) || part(p)).map(|p| p.x_height).reduce(f64::min);
        let Some(x) = x.filter(|x| *x < min_x - TOLERANCE_MM) else { continue };
        let text = format!(
            "Premajhne črke ({name}): male črke so visoke {} mm, biti morajo vsaj {} mm. Skrajšaj besedilo ali povečaj pisavo v »Uredi oblikovanje«.",
            mm(x),
            mm(min_x)
        );
        // višina črk lota je v virih samo priporočilo
        out.add(if topic == Topic::Lot { Level::Warn } else { Level::Block }, topic, text);
    }

    let quantity: Vec<&Printed> = r.prints.iter().filter(|p| has(p, &["{kolicina}"])).collect();
    if let Some(grams) = grams(&f.quantity) {
        let min = min_digit_height(grams);
        let height = quantity.iter().filter_map(|p| p.quantity_height).reduce(f64::max);
        if let Some(h) = height.filter(|h| grams >= 5.0 && *h < min - TOLERANCE_MM) {
            out.block(
                Topic::Size,
                format!("Številke neto količine so visoke {} mm, za {} morajo biti vsaj {} mm. Povečaj jih v »Uredi oblikovanje« ali izberi drug dizajn.", mm(h), f.quantity.trim(), mm(min)),
            );
        }
    }
    if quantity.iter().any(|p| ["teža", "najmanj", "približno"].iter().any(|w| low(&p.text).contains(w))) {
        out.block(Topic::Quantity, "Ob količini ne sme pisati »teža« ali »najmanj«. V »Uredi oblikovanje« zapiši »Neto količina«.");
    }

    let printed = low(&r.prints.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" "));
    let dates = || r.prints.iter().filter(|p| has(p, &["{rok}", "{rok_kratko}"]));
    if !t.already(Fixed::Rok) && f.best_before.precision().is_some() && dates().next().is_some() && !printed.contains("uporabno najmanj do") {
        out.block(Topic::Date, "Pred rokom mora pisati »Uporabno najmanj do«. Popravi besedilo v »Uredi oblikovanje«.");
    }
    if group == Group::Honey && !preprinted(t, Topic::Origin) && !f.country.trim().is_empty() && !printed.contains("porekl") {
        out.warn(Topic::Origin, "Ob državi naj piše »Država porekla:«. Popravi besedilo v »Uredi oblikovanje«.");
    }
    if group == Group::Honey && low(&f.kind).contains("pekovski med") && !printed.contains(BAKING) {
        out.block(Topic::Name, format!("Pri pekovskem medu mora ob imenu pisati »{BAKING}«. Vpiši: Pekovski med, {BAKING}."));
    }
    if !f.lot.trim().is_empty() && !t.already(Fixed::Lot) {
        // "L" je lahko v samem lotu ali v besedilu pred njim ("Lot 12", "L 12")
        let marked = |p: &Printed| {
            let text = low(&p.text);
            let lot = low(if has(p, &["{lot}"]) { &f.lot } else { bare_lot(&f.lot) });
            text.match_indices(&lot).any(|(i, _)| {
                let before = text[..i].trim_end_matches([' ', ':', '.', '/']);
                lot.starts_with('l') || before.ends_with("lot") || before == "l" || before.ends_with(" l")
            })
        };
        let lots: Vec<&Printed> = r.prints.iter().filter(|p| has(p, &["{lot}", "{lot_stevilka}"])).collect();
        if !lots.is_empty() && !lots.iter().any(|p| marked(p)) {
            out.block(Topic::Lot, format!("Pred številko lota mora biti črka L. Vpiši npr. L {}.", f.lot.trim()));
        }
    }
    for word in ["zdravil", "zdravi ", "krepi ", "preprečuje"] {
        if printed.contains(word) {
            let what = if group == Group::Honey { "Medu" } else { "Izdelku" };
            out.warn(Topic::Other, format!("{what} ni dovoljeno pripisovati zdravilnih učinkov. Odstrani tako besedilo z nalepke."));
        }
    }
    let faint = r.prints.iter().filter(|p| p.x_height < X_HEIGHT_SMALL_MM - TOLERANCE_MM);
    for p in faint.filter(|p| !PRINTED.iter().any(|(keys, _, _)| has(p, keys))) {
        let start: String = p.text.trim().chars().take(28).collect();
        out.warn(Topic::Size, format!("Besedilo »{start}« bo težko berljivo. Skrajšaj ga ali povečaj pisavo."));
    }
    out.0
}

/// Poveča številke neto količine na predpisano višino. `false`, če zanje na dizajnu ni dovolj prostora.
pub fn enlarge_quantity(t: &mut Template, f: &Fields) -> bool {
    let Some(grams) = grams(&f.quantity) else { return false };
    let min = min_digit_height(grams);
    // višina in ali je vrstica s količino pomanjšana, ker ne gre v svojo širino
    let height = |t: &Template| {
        let r = render(t, &f.values(), &Options::default());
        let p = r.prints.iter().filter(|p| p.quantity_height.is_some()).max_by(|a, b| a.quantity_height.partial_cmp(&b.quantity_height).unwrap_or(std::cmp::Ordering::Equal))?;
        let squeezed = r.warnings.iter().any(|w| w.scale < 0.999 && p.text.trim().starts_with(w.text.trim()));
        Some((p.quantity_height?, squeezed))
    };
    let mut new = t.clone();
    for _ in 0..4 {
        let Some((h, squeezed)) = height(&new).filter(|(h, _)| *h > 0.0) else { return false };
        if squeezed {
            return false;
        }
        if h >= min {
            *t = new;
            return true;
        }
        for layer in &mut new.elements {
            let Element::Text(te) = &mut layer.el else { continue };
            for run in te.runs.iter_mut().filter(|r| r.text.contains("{kolicina}")) {
                // na desetinko navzgor, kot v urejevalniku
                run.size = (run.size * min / h * 10.0).ceil() / 10.0;
            }
        }
    }
    false
}

fn is_name(te: &TextEl) -> bool {
    te.runs.iter().any(|r| r.text.contains("{vrsta}") || r.text.contains("{VRSTA}"))
}

/// Ali ima ime medu obrobo; `None`, če imena na dizajnu ni.
pub fn name_outline(t: &Template) -> Option<bool> {
    let names: Vec<&TextEl> = t.elements.iter().filter_map(|l| match &l.el { Element::Text(te) if is_name(te) => Some(te), _ => None }).collect();
    (!names.is_empty()).then(|| names.iter().any(|te| te.stroke.is_some() && te.stroke_width > 0.0))
}

/// Vklopi ali izklopi obrobo imena: temne črke dobijo svetlo, svetle pa temno.
pub fn set_name_outline(t: &mut Template, on: bool) {
    for layer in &mut t.elements {
        let Element::Text(te) = &mut layer.el else { continue };
        if !is_name(te) {
            continue;
        }
        let Some(run) = te.runs.first() else { continue };
        let channel = |i: usize| run.color.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).map_or(0.0, f64::from);
        let dark = 0.299 * channel(1) + 0.587 * channel(3) + 0.114 * channel(5) < 110.0;
        (te.stroke, te.stroke_width) =
            if on { (Some(if dark { "#FFFFFF" } else { "#1D1D1B" }.to_string()), (run.size * 0.07 * 100.0).round() / 100.0) } else { (None, 0.0) };
    }
}

/// Vse skupaj: podatki in izris.
pub fn check(t: &Template, f: &Fields, r: &Rendered) -> Vec<Finding> {
    let mut out = check_fields(f);
    if t.quantity_by_hand() && !t.all_text().contains("{kolicina}") {
        // vpisana količina se na tej nalepki ne natisne
        out.retain(|found| found.topic != Topic::Quantity);
    }
    out.extend(check_label(t, f, r));
    out
}
