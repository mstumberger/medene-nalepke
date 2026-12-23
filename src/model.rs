//! Podatki, ki jih uporabnik vpiše, in njihova pretvorba v vrednosti za predlogo.
use crate::render::Values;
use crate::template::Template;
use serde::{Deserialize, Serialize};

/// Vrste medu z angleškim podnaslovom.
pub const HONEY_TYPES: &[(&str, &str)] = &[
    ("Gozdni med", "FOREST HONEY"),
    ("Cvetlični med", "FLOWER HONEY"),
    ("Akacijev med", "ACACIA HONEY"),
    ("Lipov med", "LINDEN HONEY"),
    ("Kostanjev med", "CHESTNUT HONEY"),
    ("Hojev med", "FIR HONEY"),
    ("Smrekov med", "SPRUCE HONEY"),
    ("Ajdov med", "BUCKWHEAT HONEY"),
    ("Ognjičev med", "MARIGOLD HONEY"),
    ("Med s cvetnim prahom", "HONEY WITH POLLEN"),
];

pub const QUANTITIES: &[&str] = &["250 g", "450 g", "500 g", "900 g", "1000 g"];
pub const PACKER_LABELS: &[&str] = &["Polnil", "Pridelal in polnil"];
pub const DEFAULT_NOTE: &str = "Med kristalizira – utekočinimo ga pri največ 40 °C.";
pub const DEFAULT_NOTE_EN: &str = "Honey crystallises – liquefy at max. 40 °C.";

pub fn english_for(kind: &str) -> Option<&'static str> {
    let k = kind.trim().to_lowercase();
    HONEY_TYPES.iter().find(|(sl, _)| sl.to_lowercase() == k).map(|(_, en)| *en)
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub day: u32,
    pub month: u32,
    pub year: i32,
}

/// Kako natančen je zapisan rok uporabe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precision {
    Day,
    Month,
    Year,
}

/// Imena mesecev v rodilniku ("konca decembra 2028").
const MONTHS: [&str; 12] =
    ["januarja", "februarja", "marca", "aprila", "maja", "junija", "julija", "avgusta", "septembra", "oktobra", "novembra", "decembra"];

/// Rok uporabe. Dan 0 pomeni samo mesec in leto, dan in mesec 0 pa samo leto.
impl Date {
    pub fn days_in_month(month: u32, year: i32) -> u32 {
        match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 => {
                if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 { 29 } else { 28 }
            }
            _ => 0,
        }
    }
    pub fn is_valid(&self) -> bool {
        self.precision().is_some()
    }
    /// `None`, če datum ne obstaja.
    pub fn precision(&self) -> Option<Precision> {
        if !(2000..=2200).contains(&self.year) {
            return None;
        }
        match (self.day, self.month) {
            (0, 0) => Some(Precision::Year),
            (0, 1..=12) => Some(Precision::Month),
            (d, 1..=12) if d <= Self::days_in_month(self.month, self.year) => Some(Precision::Day),
            _ => None,
        }
    }
    /// Zapis brez dneva: "konca decembra 2028" ali "konca 2028".
    fn end_of(&self) -> Option<String> {
        match self.precision()? {
            Precision::Day => None,
            Precision::Month => Some(format!("konca {} {}", MONTHS[self.month as usize - 1], self.year)),
            Precision::Year => Some(format!("konca {}", self.year)),
        }
    }
    /// Nadaljevanje besed "Uporabno najmanj do": "31. 12. 2028" ali "konca decembra 2028".
    pub fn long(&self) -> String {
        self.end_of().unwrap_or_else(|| format!("{}. {}. {}", self.day, self.month, self.year))
    }
    /// "31.12.2028"; brez dneva enako kot `long`
    pub fn short(&self) -> String {
        self.end_of().unwrap_or_else(|| format!("{}.{}.{}", self.day, self.month, self.year))
    }
    /// Današnji datum (UTC) iz sistemske ure.
    pub fn today() -> Date {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        Self::from_days(secs.div_euclid(86_400))
    }
    /// Dnevi od 1. 1. 1970 (algoritem H. Hinnanta).
    pub fn from_days(z: i64) -> Date {
        let z = z + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = (yoe + era * 400 + if month <= 2 { 1 } else { 0 }) as i32;
        Date { day, month, year }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Fields {
    /// vrsta medu, npr. "Gozdni med"
    pub kind: String,
    /// angleški podnaslov
    pub subtitle: String,
    pub subtitle_on: bool,
    /// neto količina, npr. "900 g"
    pub quantity: String,
    pub best_before: Date,
    pub lot: String,
    pub country: String,
    /// "Polnil" ali "Pridelal in polnil"
    pub packer_label: String,
    pub packer_name: String,
    pub packer_address: String,
    pub packer_phone: String,
    /// registrska številka in logotip čebelarja
    #[serde(skip_serializing_if = "String::is_empty")]
    pub packer_number: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub packer_logo: String,
    /// oznaka čebelarja, čigar podatki so zgoraj; "" = vpisani drugje (npr. uvoz CSV)
    #[serde(skip_serializing_if = "String::is_empty")]
    pub profile: String,
    pub note: String,
    pub note_en: String,
    pub bilingual: bool,
}

impl Default for Fields {
    fn default() -> Self {
        let year = Date::today().year;
        Fields {
            kind: "Gozdni med".into(),
            subtitle: "FOREST HONEY".into(),
            subtitle_on: true,
            quantity: "900 g".into(),
            best_before: Date { day: 31, month: 12, year: year + 2 },
            lot: format!("L/1/{year}"),
            country: "Slovenija".into(),
            packer_label: "Polnil".into(),
            packer_name: String::new(),
            packer_address: String::new(),
            packer_phone: String::new(),
            packer_number: String::new(),
            packer_logo: String::new(),
            profile: String::new(),
            note: DEFAULT_NOTE.into(),
            note_en: DEFAULT_NOTE_EN.into(),
            bilingual: false,
        }
    }
}

/// Razdeli besedilo na dve čim bolj enaki vrstici (na presledku; "40 °C" ostane skupaj).
pub fn split_balanced(s: &str) -> (String, String) {
    let s = s.trim();
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len() as i64;
    let mut best: Option<(i64, usize)> = None;
    for (i, ch) in chars.iter().enumerate() {
        if *ch != ' ' {
            continue;
        }
        // ne loči števila od enote
        if chars.get(i + 1) == Some(&'°') {
            continue;
        }
        let diff = (2 * i as i64 - n).abs();
        if best.map_or(true, |(d, _)| diff < d) {
            best = Some((diff, i));
        }
    }
    match best {
        Some((_, i)) if n > 24 => (
            chars[..i].iter().collect::<String>().trim().to_string(),
            chars[i + 1..].iter().collect::<String>().trim().to_string(),
        ),
        _ => (s.to_string(), String::new()),
    }
}

fn join(parts: &[&str], sep: &str) -> String {
    parts.iter().map(|p| p.trim()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(sep)
}

impl Fields {
    /// Vzorčni (izmišljeni) podatki za predoglede, ukazno vrstico in teste.
    pub fn reference() -> Self {
        Fields {
            kind: "Gozdni med".into(),
            subtitle: "FOREST HONEY".into(),
            subtitle_on: true,
            quantity: "900 g".into(),
            best_before: Date { day: 31, month: 12, year: 2028 },
            lot: "L/4/2026".into(),
            country: "Slovenija".into(),
            packer_label: "Polnil".into(),
            packer_name: "Janez Novak".into(),
            packer_address: "Glavna ulica 1, 1000 Ljubljana".into(),
            packer_phone: "01 234 56 78".into(),
            packer_number: String::new(),
            packer_logo: String::new(),
            profile: String::new(),
            note: DEFAULT_NOTE.into(),
            note_en: DEFAULT_NOTE_EN.into(),
            bilingual: false,
        }
    }

    /// Vezave, ki jih lahko uporabi predloga: {vrsta}, {VRSTA}, {podnaslov}, {kolicina}, {rok},
    /// {rok_kratko}, {lot}, {drzava}, {DRZAVA}, {oznaka}, {ime}, {naslov}, {telefon}, {polnilec},
    /// {naslov_tel}, {telefon_locilo}, {stevilka}, {logotip} (slika), {navodilo}, {navodilo_1}, {navodilo_2}.
    pub fn values(&self) -> Values {
        let mut v = Values::new();
        let mut put = |k: &str, s: String| {
            v.insert(k.to_string(), s);
        };
        let kind = self.kind.trim();
        put("vrsta", kind.to_string());
        put("VRSTA", kind.to_uppercase());
        put("podnaslov", if self.subtitle_on { self.subtitle.trim().to_string() } else { String::new() });
        put("kolicina", self.quantity.trim().to_string());
        let ok = self.best_before.is_valid();
        put("rok", if ok { self.best_before.long() } else { String::new() });
        put("rok_kratko", if ok { self.best_before.short() } else { String::new() });
        put("lot", self.lot.trim().to_string());
        put("drzava", self.country.trim().to_string());
        put("DRZAVA", self.country.trim().to_uppercase());
        put("oznaka", self.packer_label.trim().to_string());
        put("ime", self.packer_name.trim().to_string());
        put("naslov", self.packer_address.trim().to_string());
        put("telefon", self.packer_phone.trim().to_string());
        put("stevilka", self.packer_number.trim().to_string());
        put("logotip", self.packer_logo.clone());
        put("polnilec", join(&[&self.packer_name, &self.packer_address, &self.packer_phone], ", "));
        put("naslov_tel", join(&[&self.packer_address, &self.packer_phone], " · "));
        put("telefon_locilo", if self.packer_phone.trim().is_empty() { String::new() } else { "   ·   ".into() });
        let note = self.note.trim();
        let en = self.note_en.trim();
        if self.bilingual && !en.is_empty() {
            put("navodilo", join(&[note, en], " / "));
            put("navodilo_1", note.to_string());
            put("navodilo_2", en.to_string());
        } else {
            let (a, b) = split_balanced(note);
            put("navodilo", note.to_string());
            put("navodilo_1", a);
            put("navodilo_2", b);
        }
        v
    }

    /// Lot ni obvezen, če rok uporabe pove dan in mesec.
    pub fn lot_optional(&self) -> bool {
        self.best_before.precision() == Some(Precision::Day)
    }

    /// Manjkajoči obvezni podatki (EU pravila za med). Prazen seznam = tisk je dovoljen.
    pub fn missing(&self) -> Vec<&'static str> {
        let mut m = Vec::new();
        if self.kind.trim().is_empty() {
            m.push("vrsta medu");
        }
        if self.quantity.trim().is_empty() || !self.quantity.chars().any(|c| c.is_ascii_digit()) {
            m.push("neto količina");
        }
        if !self.best_before.is_valid() {
            m.push("rok uporabe (uporabno najmanj do)");
        }
        if self.country.trim().is_empty() {
            m.push("država porekla");
        }
        if self.lot.trim().is_empty() && !self.lot_optional() {
            m.push("lot");
        }
        if self.packer_name.trim().is_empty() {
            m.push("ime polnilca");
        }
        if self.packer_address.trim().is_empty() {
            m.push("naslov polnilca");
        }
        m
    }
}

/// Obvezni podatki, ki jih predloga sploh ne izpiše (napaka v uporabnikovi predlogi).
pub fn template_missing(t: &Template) -> Vec<&'static str> {
    let txt = t.all_text();
    let has = |keys: &[&str]| keys.iter().any(|k| txt.contains(&format!("{{{k}}}")));
    let mut m = Vec::new();
    if !has(&["vrsta", "VRSTA"]) {
        m.push("vrsta medu");
    }
    if !has(&["kolicina"]) {
        m.push("neto količina");
    }
    if !has(&["rok", "rok_kratko"]) {
        m.push("rok uporabe");
    }
    if !has(&["drzava", "DRZAVA"]) {
        m.push("država porekla");
    }
    if !has(&["lot"]) {
        m.push("lot");
    }
    if !has(&["ime", "polnilec"]) {
        m.push("ime polnilca");
    }
    if !has(&["naslov", "polnilec", "naslov_tel"]) {
        m.push("naslov polnilca");
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_splits_into_two_lines() {
        let (a, b) = split_balanced(DEFAULT_NOTE);
        assert_eq!(a, "Med kristalizira – utekočinimo");
        assert_eq!(b, "ga pri največ 40 °C.");
    }

    #[test]
    fn dates() {
        assert_eq!(Date::from_days(0), Date { day: 1, month: 1, year: 1970 });
        assert_eq!(Date::from_days(20_810), Date { day: 23, month: 12, year: 2026 });
        assert!(!Date { day: 31, month: 2, year: 2028 }.is_valid());
        assert!(Date { day: 29, month: 2, year: 2028 }.is_valid());
        assert_eq!(Date { day: 31, month: 12, year: 2028 }.long(), "31. 12. 2028");
    }

    #[test]
    fn mandatory_fields_block_printing() {
        let mut f = Fields::reference();
        assert!(f.missing().is_empty());
        f.lot.clear();
        f.packer_address = "  ".into();
        // rok z dnem in mesecem: lot ni obvezen
        assert_eq!(f.missing(), vec!["naslov polnilca"]);
        f.best_before.day = 0;
        assert_eq!(f.missing(), vec!["lot", "naslov polnilca"]);
    }

    #[test]
    fn builtin_templates_carry_all_mandatory_data() {
        for (id, _) in crate::template::BUILTIN {
            let t = crate::template::builtin(id).unwrap();
            assert!(template_missing(&t).is_empty(), "{id}: {:?}", template_missing(&t));
        }
    }
}
