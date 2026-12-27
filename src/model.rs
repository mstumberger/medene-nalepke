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
    ("Regratov med", "DANDELION HONEY"),
    ("Med oljne ogrščice", "RAPESEED HONEY"),
    ("Ognjičev med", "MARIGOLD HONEY"),
    ("Kremni med", "CREAMED HONEY"),
    ("Med s satjem", "CHUNK HONEY"),
    ("Med s cvetnim prahom", "HONEY WITH POLLEN"),
];

pub const QUANTITIES: &[&str] = &["250 g", "450 g", "500 g", "900 g", "1000 g"];
pub const PACKER_LABELS: &[&str] = &["Polnil", "Pridelal in polnil"];
pub const DEFAULT_NOTE: &str = "Med kristalizira – utekočinimo ga pri največ 40 °C.";
pub const DEFAULT_NOTE_EN: &str = "Honey crystallises – liquefy at max. 40 °C.";

/// Angleško ime države; neznana ostane, kot je vpisana.
fn english_country(country: &str) -> String {
    const NAMES: &[(&str, &str)] = &[
        ("slovenija", "Slovenia"),
        ("hrvaška", "Croatia"),
        ("avstrija", "Austria"),
        ("italija", "Italy"),
        ("madžarska", "Hungary"),
        ("srbija", "Serbia"),
        ("bosna in hercegovina", "Bosnia and Herzegovina"),
        ("nemčija", "Germany"),
    ];
    let k = country.to_lowercase();
    NAMES.iter().find(|n| n.0 == k).map_or_else(|| country.to_string(), |n| n.1.to_string())
}

/// Skupina izdelkov z enakimi podatki na nalepki.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    #[default]
    Honey,
    /// liker, medica in žganje
    Spirits,
    Pollen,
}

impl Group {
    /// Ključ v nastavitvah.
    pub fn key(self) -> &'static str {
        match self {
            Group::Honey => "med",
            Group::Spirits => "pijaca",
            Group::Pollen => "cvetni_prah",
        }
    }
    pub const ALL: [Group; 3] = [Group::Honey, Group::Spirits, Group::Pollen];
    pub fn label(self) -> &'static str {
        match self {
            Group::Honey => "Med",
            Group::Spirits => "Liker, medica, žganje",
            Group::Pollen => "Cvetni prah",
        }
    }
}

/// Kaj je v kozarcu ali steklenici.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Product {
    #[default]
    Honey,
    Liqueur,
    Mead,
    Spirit,
    Pollen,
}

impl Product {
    pub fn group(self) -> Group {
        match self {
            Product::Honey => Group::Honey,
            Product::Liqueur | Product::Mead | Product::Spirit => Group::Spirits,
            Product::Pollen => Group::Pollen,
        }
    }
    pub fn is_honey(&self) -> bool {
        *self == Product::Honey
    }
    pub fn label(self) -> &'static str {
        match self {
            Product::Honey => "Med",
            Product::Liqueur => "Medeni liker",
            Product::Mead => "Medica",
            Product::Spirit => "Medeno žganje",
            Product::Pollen => "Cvetni prah",
        }
    }
    /// Predlogi za vrsto, v spolu izdelka (sladki liker, sladka medica, sladko žganje).
    pub fn kinds(self) -> Vec<&'static str> {
        match self {
            Product::Honey => HONEY_TYPES.iter().map(|(sl, _)| *sl).collect(),
            Product::Liqueur => vec!["sladki", "polsladki", "suhi"],
            Product::Mead => vec!["sladka", "polsladka", "suha", "polsuha"],
            Product::Spirit => vec!["sladko", "polsladko", "suho"],
            Product::Pollen => vec![FRESH, "liofiliziran", "posušen"],
        }
    }
    pub fn quantities(self) -> &'static [&'static str] {
        match self.group() {
            Group::Honey => QUANTITIES,
            Group::Spirits => &["200 ml", "350 ml", "375 ml", "500 ml", "700 ml"],
            Group::Pollen => &["50 g", "100 g", "150 g", "200 g", "250 g"],
        }
    }
}

/// Vrsta cvetnega prahu, ki sodi v hladilnik.
pub const FRESH: &str = "svež";

/// Država, znotraj katere so spodnje pokrajine.
pub const HOME_COUNTRY: &str = "Slovenija";

/// Poreklo znotraj Slovenije (neobvezno).
pub const REGIONS: &[&str] = &[
    "pomurski", "podravski", "koroški", "savinjski", "zasavski", "posavski", "dolenjski", "belokranjski", "osrednjeslovenski",
    "gorenjski", "notranjski", "goriški", "primorski",
];

/// Navodilo za hrambo svežega cvetnega prahu v dveh vrsticah.
pub const COLD_NOTE: [&str; 2] = ["Svež cvetni prah", "hranite v hladilniku."];

/// "Glavna ulica 1, 1000 Ljubljana" -> ulica, pošta s krajem.
pub fn split_address(s: &str) -> (&str, &str) {
    match s.trim().rsplit_once(',') {
        Some((street, town)) => (street.trim(), town.trim()),
        None => (s.trim(), ""),
    }
}

/// Lot brez uvodne črke L, za nalepke, na katerih je L že natisnjen.
pub fn bare_lot(s: &str) -> &str {
    s.trim().trim_start_matches(['L', 'l']).trim_start_matches([':', '/', '.', '-', ' '])
}

/// Številka deleža alkohola iz "12", "12 %" ali "12,5 vol. %".
pub fn alcohol_number(s: &str) -> Option<f64> {
    let digits: String = s.trim().chars().take_while(|c| c.is_ascii_digit() || matches!(c, ',' | '.')).collect();
    let rest = s.trim()[digits.len()..].to_lowercase();
    let clean = rest.chars().all(|c| c.is_whitespace() || matches!(c, '%' | '.' | 'v' | 'o' | 'l'));
    let value: f64 = digits.replace(',', ".").parse().ok()?;
    (clean && value > 0.0 && value < 100.0).then_some(value)
}

/// "12 % vol"; nerazumljiv zapis ostane, kot je vpisan.
fn alcohol_text(s: &str) -> String {
    let s = s.trim();
    match alcohol_number(s) {
        Some(_) => {
            let number: String = s.chars().take_while(|c| c.is_ascii_digit() || matches!(c, ',' | '.')).collect();
            format!("{} % vol", number.replace('.', ","))
        }
        None => s.to_string(),
    }
}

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
    /// Isti dan čez toliko mesecev; če ga v tistem mesecu ni, zadnji dan meseca (31. 1. in 1 mesec
    /// je 28. 2.). Velja za datume z dnem in mesecem.
    pub fn add_months(self, months: u32) -> Date {
        let at = i64::from(self.year) * 12 + i64::from(self.month.max(1)) - 1 + i64::from(months);
        let (year, month) = (at.div_euclid(12) as i32, at.rem_euclid(12) as u32 + 1);
        Date { day: self.day.min(Self::days_in_month(month, year)), month, year }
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
    /// izdelek; starejše datoteke poznajo samo med
    #[serde(skip_serializing_if = "Product::is_honey")]
    pub product: Product,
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
    /// poreklo znotraj Slovenije, npr. "gorenjski" (neobvezno)
    #[serde(skip_serializing_if = "String::is_empty")]
    pub region: String,
    /// delež alkohola, npr. "12"
    #[serde(skip_serializing_if = "String::is_empty")]
    pub alcohol: String,
    /// natisni navodilo za hrambo v hladilniku (cvetni prah)
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cold: bool,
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
            product: Product::Honey,
            kind: "Gozdni med".into(),
            subtitle: "FOREST HONEY".into(),
            subtitle_on: true,
            quantity: "900 g".into(),
            best_before: Date { day: 31, month: 12, year: year + 2 },
            lot: format!("L/1/{year}"),
            country: HOME_COUNTRY.into(),
            region: String::new(),
            alcohol: String::new(),
            cold: false,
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
    /// Začetna vsebina za skupino izdelkov. Česar program ne more vedeti (vrsta, rok uporabe
    /// cvetnega prahu, alkohol), ostane prazno, da uporabnik vpiše sam.
    pub fn fresh(group: Group) -> Self {
        let f = Fields::default();
        let bare = |product, quantity: &str| Fields {
            product,
            kind: String::new(),
            subtitle: String::new(),
            subtitle_on: false,
            quantity: quantity.into(),
            note: String::new(),
            note_en: String::new(),
            ..Fields::default()
        };
        match group {
            Group::Honey => f,
            Group::Spirits => bare(Product::Liqueur, "375 ml"),
            Group::Pollen => Fields { best_before: Date { day: 0, month: 0, year: 0 }, ..bare(Product::Pollen, "50 g") },
        }
    }

    /// Zamenja izdelek v isti skupini; vrsta dobi pravi spol ("sladki" liker, "sladka" medica).
    pub fn set_product(&mut self, product: Product) {
        let stem = |s: &str| s.trim().to_lowercase().trim_end_matches(['i', 'a', 'o']).to_string();
        let old = stem(&self.kind);
        let listed = self.product.kinds().iter().any(|k| stem(k) == old);
        match product.kinds().into_iter().find(|k| stem(k) == old) {
            Some(k) => self.kind = k.into(),
            None if listed => self.kind.clear(),
            None => {}
        }
        self.product = product;
    }

    /// Za predogled: kar na izdelku brez vpisanih podatkov manjka, dobi vzorec.
    pub fn with_sample(mut self) -> Self {
        let group = self.product.group();
        if group == Group::Honey {
            return self;
        }
        if self.kind.trim().is_empty() {
            self.kind = self.product.kinds()[0].into();
        }
        if group == Group::Spirits && self.alcohol.trim().is_empty() {
            self.alcohol = "18".into();
        }
        if !self.best_before.is_valid() {
            self.best_before = Date { day: 31, month: 12, year: Date::today().year + 1 };
        }
        self
    }

    /// Vzorčni (izmišljeni) podatki za predoglede, ukazno vrstico in teste.
    pub fn reference() -> Self {
        Fields {
            product: Product::Honey,
            kind: "Gozdni med".into(),
            subtitle: "FOREST HONEY".into(),
            subtitle_on: true,
            quantity: "900 g".into(),
            best_before: Date { day: 31, month: 12, year: 2028 },
            lot: "L/4/2026".into(),
            country: HOME_COUNTRY.into(),
            region: "gorenjski".into(),
            alcohol: "12".into(),
            cold: true,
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
    /// Za predtiskane nalepke še {vrsta_kratko} ("cvetlični"), {lot_stevilka} (brez L), {poreklo}, {alkohol},
    /// {ulica}, {posta}, {hladilnik_1} in {hladilnik_2}.
    pub fn values(&self) -> Values {
        let mut v = Values::new();
        let mut put = |k: &str, s: String| {
            v.insert(k.to_string(), s);
        };
        let kind = self.kind.trim();
        let short = kind.to_lowercase();
        // pri drugih izdelkih je vrsta samo pridevnik, zato pred njo stoji ime izdelka
        let full = match self.product {
            Product::Honey => kind.to_string(),
            p => join(&[p.label(), &short], ", "),
        };
        put("VRSTA", full.to_uppercase());
        put("vrsta", full);
        let honey = short.strip_suffix(" med").filter(|_| self.product.is_honey());
        put("vrsta_kratko", honey.unwrap_or(&short).trim().to_string());
        put("podnaslov", if self.subtitle_on { self.subtitle.trim().to_string() } else { String::new() });
        put("kolicina", self.quantity.trim().to_string());
        let ok = self.best_before.is_valid();
        put("rok", if ok { self.best_before.long() } else { String::new() });
        put("rok_kratko", if ok { self.best_before.short() } else { String::new() });
        put("lot", self.lot.trim().to_string());
        put("lot_stevilka", bare_lot(&self.lot).to_string());
        put("drzava", self.country.trim().to_string());
        put("DRZAVA", self.country.trim().to_uppercase());
        put("drzava_en", english_country(self.country.trim()));
        put("poreklo", if self.is_home() { self.region.trim().to_string() } else { String::new() });
        put("alkohol", alcohol_text(&self.alcohol));
        for (key, text) in ["hladilnik_1", "hladilnik_2"].iter().zip(COLD_NOTE) {
            put(key, if self.cold { text.to_string() } else { String::new() });
        }
        put("oznaka", self.packer_label.trim().to_string());
        put("ime", self.packer_name.trim().to_string());
        put("naslov", self.packer_address.trim().to_string());
        let (street, town) = split_address(&self.packer_address);
        put("ulica", street.to_string());
        put("posta", town.to_string());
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

    /// Samo slovensko poreklo, torej sme ob njem stati pokrajina.
    pub fn is_home(&self) -> bool {
        self.country.trim().to_lowercase() == HOME_COUNTRY.to_lowercase()
    }

    /// Vezave za dani dizajn: če na njem ni prostora za poreklo, gre pokrajina k državi
    /// ("Slovenija (gorenjski med)"), ki sama vedno ostane.
    pub fn values_for(&self, t: &Template) -> Values {
        let mut v = self.values();
        let region = self.region.trim();
        if self.is_home() && !region.is_empty() && !t.all_text().contains("{poreklo}") {
            let what = match self.product.group() {
                Group::Honey => "med",
                Group::Pollen => "cvetni prah",
                Group::Spirits => return v,
            };
            let text = format!("{} ({region} {what})", self.country.trim());
            v.insert("DRZAVA".into(), text.to_uppercase());
            v.insert("drzava".into(), text);
        }
        v
    }

    /// Lot ni obvezen, če rok uporabe pove dan in mesec. Na pijačah roka ni, zato je lot nujen.
    pub fn lot_optional(&self) -> bool {
        self.product.group() != Group::Spirits && self.best_before.precision() == Some(Precision::Day)
    }

    /// Manjkajoči obvezni podatki za ta izdelek. Prazen seznam = tisk je dovoljen.
    pub fn missing(&self) -> Vec<&'static str> {
        let mut m = Vec::new();
        let group = self.product.group();
        if group == Group::Honey && self.kind.trim().is_empty() {
            m.push("vrsta medu");
        }
        if self.quantity.trim().is_empty() || !self.quantity.chars().any(|c| c.is_ascii_digit()) {
            m.push("neto količina");
        }
        if group != Group::Spirits && !self.best_before.is_valid() {
            m.push("rok uporabe (uporabno najmanj do)");
        }
        if group == Group::Honey && self.country.trim().is_empty() {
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
    if !has(&["kolicina"]) && !t.quantity_by_hand() {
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
