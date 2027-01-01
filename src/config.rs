//! Nastavitve, prednastavitve in uporabnikove predloge.
//!
//! Datoteke v mapi z nastavitvami: `nastavitve.toml`, `predloge/<id>.toml`, `logotipi/`, `pisave/`, `pole.toml`.
//!
//! Varnost: oznake predlog in imena logotipov (od uporabnika ali iz datotek) so nezaupljivi podatki.
//! Pot iz njih sestavimo šele po preverjanju (`safe_id`), da ni mogoče poseči izven mape.
use crate::batch::Batch;
use crate::model::{Fields, Group};
use crate::print::options::{self, PrinterOption};
use crate::profile::Profile;
use crate::render::image_mime;
use crate::fonts::{self, FontInfo};
use crate::sheet::{builtin_sheets, parse_sheets, Calibration, Job, LabelShape, PageStyle, SheetDef, MAX_PAGE_MM, MAX_SLOTS};
use crate::template::{all_builtin, builtin, Template, BUILTIN};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const CONFIG_FILE: &str = "nastavitve.toml";
const BACKUP_FILE: &str = "nastavitve.toml.pokvarjeno";
const TEMPLATE_DIR: &str = "predloge";
const LOGO_DIR: &str = "logotipi";
const FONT_DIR: &str = "pisave";
/// Sem gredo datoteke, ki jih ni mogoče prebrati.
const BROKEN_DIR: &str = "pokvarjeno";
const SHEET_FILE: &str = "pole.toml";
const MAX_IMPORT_BYTES: u64 = 20 * 1024 * 1024;
/// Predloge in seznami pol so majhne besedilne datoteke; večjih ne beremo.
const MAX_TEXT_BYTES: u64 = 1024 * 1024;
/// Uvožena risba ima lahko veliko točk.
const MAX_TEMPLATE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_NAME_CHARS: usize = 80;
const MAX_SLUG_CHARS: usize = 60;
const MAX_BRIGHTNESS: f64 = 0.30;
/// Koliko nazadnje odprtih dizajnov si zapomnimo.
pub const MAX_RECENT: usize = 12;
/// Koliko nazadnje uporabljenih pisav ponudi izbirnik in največje število priljubljenih.
pub const MAX_RECENT_FONTS: usize = 5;
pub const MAX_FAVOURITE_FONTS: usize = 200;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct PrinterSettings {
    /// nanj je že bila poslana preizkusna stran ali nalepke
    #[serde(skip_serializing_if = "is_false")]
    pub tested: bool,
    /// ključ = id pole
    pub calibration: BTreeMap<String, Calibration>,
    /// Windows DEVMODE v base64, "" če ga ni
    pub devmode: String,
    /// preliv pri tisku (mm) po polah; česar ni, je kot v dizajnu
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub bleed: BTreeMap<String, f64>,
    /// izbrane nastavitve tiskalnika CUPS (ključ = vrednost); česar ni, velja privzeto tiskalnika
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub options: BTreeMap<String, String>,
}

fn is_false(b: &bool) -> bool {
    !b
}

/// Videz programa.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Appearance {
    #[default]
    Light,
    Dark,
    /// kot ga ima nastavljen računalnik
    System,
}

/// Preverjanje novih različic programa.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct UpdateSettings {
    /// ob zagonu, največ enkrat na dan
    pub auto: bool,
    /// čas zadnjega odgovora (sekunde od 1. 1. 1970)
    pub checked: i64,
    /// zadnja znana novejša različica, npr. "1.0.3" (nezaupljiv podatek, pred uporabo se preveri)
    pub known: String,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        UpdateSettings { auto: true, checked: 0, known: String::new() }
    }
}

/// Shranjena izbira za en klik, npr. "Gozdni 900 g - Jože".
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Preset {
    pub name: String,
    pub template_id: String,
    pub fields: Fields,
    pub brightness: f64,
}

impl Default for Preset {
    fn default() -> Self {
        Preset {
            name: String::new(),
            template_id: BUILTIN[0].0.to_string(),
            fields: Fields::default(),
            brightness: 0.0,
        }
    }
}

/// Shranjena vsebina v knjižnici (vrsta medu, količina, rok, polnilec ...).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Record {
    pub name: String,
    pub fields: Fields,
}

/// Uvožena slika ali logotip.
#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    /// ime datoteke v mapi s slikami, kot se zapiše v `Element::Image`
    pub name: String,
    pub path: PathBuf,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Config {
    pub fields: Fields,
    pub template_id: String,
    pub sheet_id: String,
    pub brightness: f64,
    /// zadnji uporabljeni loti, najnovejši prvi (največ `RECENT_LOTS`)
    pub recent_lots: Vec<String>,
    /// nazadnje uporabljen tiskalnik, "" = noben
    pub printer: String,
    /// v vodniku izbrano »Brez tiskalnika«: program ga ne izbere sam
    #[serde(skip_serializing_if = "is_false")]
    pub no_printer: bool,
    pub printers: BTreeMap<String, PrinterSettings>,
    pub presets: Vec<Preset>,
    pub start_slot: usize,
    /// 0 = "napolni polo"
    pub count: usize,
    pub copies: u32,
    /// knjižnica vsebin
    pub records: Vec<Record>,
    /// zadnji tisk (pola in vsebina mest)
    pub job: Job,
    /// oznake nazadnje odprtih dizajnov, najnovejši prvi
    pub recent: Vec<String>,
    /// nazadnje izbrane pisave, najnovejše prve (največ `MAX_RECENT_FONTS`)
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub font_recent: Vec<String>,
    /// pisave z zvezdico v izbirniku
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub font_favorites: Vec<String>,
    /// črte in zrcaljenje na strani
    pub style: PageStyle,
    /// začetni zaslon: dizajni po zadnji uporabi namesto po imenu
    pub sort_recent: bool,
    /// začetni vodnik je končan ali preskočen
    pub setup_done: bool,
    /// vsa orodja namesto preprostega načina
    pub advanced: bool,
    /// svetel, temen ali kot sistem
    pub appearance: Appearance,
    /// brez prehodov in drugih gibanj
    pub less_motion: bool,
    /// nove različice programa
    pub updates: UpdateSettings,
    /// čebelarji; vsebine se nanje sklicujejo z oznako
    pub profiles: Vec<Profile>,
    /// dizajn -> čebelar, za katerega je narejen
    pub design_profiles: BTreeMap<String, String>,
    /// predtiskan dizajn -> zamik besedila glede na sliko na nalepki (mm desno, mm dol)
    pub text_offsets: BTreeMap<String, [f64; 2]>,
    /// skupina izdelkov -> vsebina, ki počaka, medtem ko je izbran dizajn druge skupine
    pub other_fields: BTreeMap<String, Fields>,
    /// predtiskan dizajn -> nazadnje vpisana količina
    pub design_quantity: BTreeMap<String, String>,
    /// datum polnjenja in čas uporabnosti; samo za računanje, zato se ne shranita
    #[serde(skip)]
    pub batch: Batch,
    /// dizajni, za katere je uporabnik potrdil tisk brez obveznih podatkov; velja do izhoda iz
    /// programa, zato se ne shrani
    #[serde(skip)]
    pub unchecked: BTreeSet<String>,
}

/// Koliko lotov ponudi okno »Nov lot...« za hitro vrnitev.
pub const RECENT_LOTS: usize = 5;

/// Največji zamik besedila na predtiskani nalepki v eno smer (mm).
pub const MAX_TEXT_OFFSET_MM: f64 = 20.0;

impl Default for Config {
    fn default() -> Self {
        Config {
            fields: Fields::default(),
            template_id: BUILTIN[0].0.into(),
            sheet_id: "L7104REV".into(),
            brightness: 0.0,
            recent_lots: Vec::new(),
            printer: String::new(),
            no_printer: false,
            printers: BTreeMap::new(),
            presets: Vec::new(),
            start_slot: 0,
            count: 0,
            copies: 1,
            records: Vec::new(),
            job: Job::default(),
            recent: Vec::new(),
            font_recent: Vec::new(),
            font_favorites: Vec::new(),
            style: PageStyle::default(),
            sort_recent: false,
            setup_done: false,
            advanced: false,
            appearance: Appearance::default(),
            less_motion: false,
            updates: UpdateSettings::default(),
            profiles: Vec::new(),
            design_profiles: BTreeMap::new(),
            text_offsets: BTreeMap::new(),
            other_fields: BTreeMap::new(),
            design_quantity: BTreeMap::new(),
            batch: Batch::default(),
            unchecked: BTreeSet::new(),
        }
    }
}

fn clamp_brightness(b: f64) -> f64 {
    if b.is_finite() {
        b.clamp(-MAX_BRIGHTNESS, MAX_BRIGHTNESS)
    } else {
        0.0
    }
}

fn finite(c: &Calibration) -> bool {
    [c.left, c.top, c.pitch_x, c.pitch_y].iter().all(|v| v.is_finite())
}

/// Shranjena vsebina ima svoj lot; če ga nima, ostane sedanji.
fn with_lot(mut saved: Fields, current: &str) -> Fields {
    if saved.lot.trim().is_empty() {
        saved.lot = current.to_string();
    }
    saved
}

impl Config {
    /// Shranjena kalibracija za tiskalnik in polo, sicer privzeta vrednost pole. Popravki so vedno
    /// dolgi toliko, kot ima pola stolpcev in vrstic, tudi če se je pola po meri spremenila.
    pub fn calibration(&self, printer: &str, sheet: &SheetDef) -> Calibration {
        self.printers
            .get(printer)
            .and_then(|p| p.calibration.get(&sheet.id))
            .filter(|c| finite(c))
            .cloned()
            .unwrap_or_else(|| sheet.default_calibration())
            .fitted(sheet)
    }

    pub fn set_calibration(&mut self, printer: &str, sheet_id: &str, c: Calibration) {
        self.printers.entry(printer.to_string()).or_default().calibration.insert(sheet_id.to_string(), c);
    }

    /// Omejitev preliva za tiskalnik in polo; `None` = kot v dizajnu (vrednosti iz datoteke so nezaupljive).
    pub fn print_bleed(&self, printer: &str, sheet_id: &str) -> Option<f64> {
        let b = *self.printers.get(printer)?.bleed.get(sheet_id)?;
        (b.is_finite() && b >= 0.0).then_some(b)
    }

    pub fn set_print_bleed(&mut self, printer: &str, sheet_id: &str, bleed: Option<f64>) {
        match bleed {
            Some(b) => {
                self.printers.entry(printer.to_string()).or_default().bleed.insert(sheet_id.to_string(), b);
            }
            None => {
                if let Some(p) = self.printers.get_mut(printer) {
                    p.bleed.remove(sheet_id);
                }
            }
        }
    }

    /// Zamik besedila glede na sliko predtiskane nalepke (vrednosti iz datoteke so nezaupljive).
    pub fn text_offset(&self, design_id: &str) -> (f64, f64) {
        let [x, y] = self.text_offsets.get(design_id).copied().unwrap_or_default();
        let clean = |v: f64| if v.is_finite() { v.clamp(-MAX_TEXT_OFFSET_MM, MAX_TEXT_OFFSET_MM) } else { 0.0 };
        (clean(x), clean(y))
    }

    pub fn set_text_offset(&mut self, design_id: &str, dx: f64, dy: f64) {
        self.text_offsets.insert(design_id.to_string(), [dx, dy]);
        if self.text_offset(design_id) == (0.0, 0.0) {
            self.text_offsets.remove(design_id);
        }
    }

    /// `base`, prilagojen izdelku dizajna: čebelar ostane, ostalo je zadnja ali začetna vsebina te
    /// skupine izdelkov, z njo tudi njen lot (nova skupina dobi nazadnje uporabljenega). Pri isti skupini se ne spremeni nič.
    pub fn fields_for(&self, base: &Fields, t: &Template) -> Fields {
        let group = t.group();
        if base.product.group() == group {
            return base.clone();
        }
        let kept = self.other_fields.get(group.key()).filter(|f| f.product.group() == group).cloned();
        let fresh = || {
            let quantity = t.overprint.as_ref().map(|o| o.quantity.trim().to_string()).filter(|q| !q.is_empty());
            let f = Fields::fresh(group);
            Fields { quantity: quantity.unwrap_or(f.quantity.clone()), ..f }
        };
        let lot = kept.as_ref().map(|f| &f.lot).filter(|l| !l.trim().is_empty()).unwrap_or(&base.lot).clone();
        Fields {
            lot,
            packer_label: base.packer_label.clone(),
            packer_name: base.packer_name.clone(),
            packer_address: base.packer_address.clone(),
            packer_phone: base.packer_phone.clone(),
            packer_number: base.packer_number.clone(),
            packer_logo: base.packer_logo.clone(),
            profile: base.profile.clone(),
            ..kept.unwrap_or_else(fresh)
        }
    }

    /// Količina za predtiskan dizajn: nazadnje vpisana ali tista, za katero je narejen.
    fn quantity_for(&self, id: &str, t: &Template) -> Option<String> {
        let o = t.overprint.as_ref()?;
        Some(self.design_quantity.get(id).unwrap_or(&o.quantity).trim().to_string()).filter(|q| !q.is_empty())
    }

    /// Vsebina, kakršna bi bila po izbiri tega dizajna, z vzorci namesto praznega (za sličice).
    pub fn preview_fields(&self, id: &str, t: &Template) -> Fields {
        let mut f = self.fields_for(&self.fields, t);
        if id != self.template_id {
            f.quantity = self.quantity_for(id, t).unwrap_or(f.quantity);
        }
        f.with_sample()
    }

    /// Izbere dizajn in mu prilagodi trenutno vsebino. `old`: dizajn, ki je bil izbran prej.
    pub fn use_design(&mut self, id: &str, t: &Template, old: Option<&Template>) {
        if id != self.template_id && old.is_some_and(|t| t.overprint.is_some()) {
            self.design_quantity.insert(self.template_id.clone(), self.fields.quantity.clone());
        }
        let new = self.fields_for(&self.fields, t);
        if new.product.group() != self.fields.product.group() {
            let old = std::mem::replace(&mut self.fields, new);
            let group: Group = old.product.group();
            self.other_fields.insert(group.key().to_string(), old);
        }
        if id != self.template_id {
            if let Some(q) = self.quantity_for(id, t) {
                self.fields.quantity = q;
            }
        }
        self.select_design(id);
    }

    /// Nazaj na privzeto vrednost pole.
    pub fn reset_calibration(&mut self, printer: &str, sheet_id: &str) {
        if let Some(p) = self.printers.get_mut(printer) {
            p.calibration.remove(sheet_id);
        }
    }

    /// Dekodiran DEVMODE; `None`, če je prazen ali neveljaven.
    pub fn devmode(&self, printer: &str) -> Option<Vec<u8>> {
        let s = &self.printers.get(printer)?.devmode;
        BASE64.decode(s.trim()).ok().filter(|b| !b.is_empty())
    }

    pub fn set_devmode(&mut self, printer: &str, bytes: &[u8]) {
        self.printers.entry(printer.to_string()).or_default().devmode = BASE64.encode(bytes);
    }

    pub fn printer_option(&self, printer: &str, key: &str) -> Option<String> {
        self.printers.get(printer)?.options.get(key).cloned()
    }

    /// `None` = privzeto tiskalnika (nič se ne shrani).
    pub fn set_printer_option(&mut self, printer: &str, key: &str, value: Option<String>) {
        match value {
            Some(v) => {
                self.printers.entry(printer.to_string()).or_default().options.insert(key.to_string(), v);
            }
            None => {
                if let Some(p) = self.printers.get_mut(printer) {
                    p.options.remove(key);
                }
            }
        }
    }

    /// Zavrže shranjene izbire, ki jih tiskalnik ne ponuja več.
    pub fn drop_stale_options(&mut self, printer: &str, offered: &[PrinterOption]) {
        if let Some(p) = self.printers.get_mut(printer) {
            let keep = options::accepted(offered, &p.options);
            p.options.retain(|k, v| keep.iter().any(|(key, value)| key == k && value == v));
        }
    }

    /// Lot da na začetek seznama zadnjih; vsak je na njem samo enkrat.
    pub fn remember_lot(&mut self, lot: &str) {
        let lot = lot.trim();
        if lot.is_empty() {
            return;
        }
        self.recent_lots.retain(|l| l != lot);
        self.recent_lots.insert(0, lot.to_string());
        self.recent_lots.truncate(RECENT_LOTS);
    }

    /// Uporabnik začne (ali spet vzame) lot; prejšnji ostane med zadnjimi. Prazen ne naredi nič.
    pub fn start_lot(&mut self, lot: &str) {
        let lot = lot.trim().to_string();
        if lot.is_empty() {
            return;
        }
        let old = self.fields.lot.clone();
        self.remember_lot(&old);
        self.remember_lot(&lot);
        self.fields.lot = lot;
    }

    /// Shrani trenutno izbiro; enako ime zamenja staro. Prazno ime se ne shrani.
    pub fn save_preset(&mut self, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let preset = Preset {
            name: name.to_string(),
            template_id: self.template_id.clone(),
            fields: self.fields.clone(),
            brightness: self.brightness,
        };
        match self.presets.iter_mut().find(|p| p.name == name) {
            Some(p) => *p = preset,
            None => self.presets.push(preset),
        }
    }

    /// Povrne prednastavitev z njenim lotom. `false`, če je ni.
    pub fn apply_preset(&mut self, name: &str) -> bool {
        let Some(p) = self.presets.iter().find(|p| p.name == name.trim()).cloned() else {
            return false;
        };
        self.template_id = p.template_id;
        self.fields = with_lot(p.fields, &self.fields.lot);
        self.brightness = clamp_brightness(p.brightness);
        true
    }

    pub fn delete_preset(&mut self, name: &str) {
        self.presets.retain(|p| p.name != name.trim());
    }

    /// Dizajn postane zadnji uporabljeni.
    pub fn touch_font(&mut self, family: &str) {
        self.font_recent.retain(|f| f != family);
        self.font_recent.insert(0, family.to_string());
        self.font_recent.truncate(MAX_RECENT_FONTS);
    }

    pub fn toggle_favourite_font(&mut self, family: &str) {
        match self.font_favorites.iter().position(|f| f == family) {
            Some(i) => {
                self.font_favorites.remove(i);
            }
            None if self.font_favorites.len() < MAX_FAVOURITE_FONTS => self.font_favorites.push(family.to_string()),
            None => {}
        }
    }

    pub fn touch_recent(&mut self, id: &str) {
        self.recent.retain(|r| r != id);
        self.recent.insert(0, id.to_string());
        self.recent.truncate(MAX_RECENT);
    }

    /// Po preimenovanju predloge popravi vse, kar kaže nanjo.
    pub fn rename_template_id(&mut self, old: &str, new: &str) {
        if self.template_id == old {
            self.template_id = new.to_string();
        }
        for p in self.presets.iter_mut().filter(|p| p.template_id == old) {
            p.template_id = new.to_string();
        }
        for r in self.recent.iter_mut().filter(|r| *r == old) {
            *r = new.to_string();
        }
        for s in self.job.slots.iter_mut().flatten().filter(|s| s.design_id == old) {
            s.design_id = new.to_string();
        }
        if let Some(p) = self.design_profiles.remove(old) {
            self.design_profiles.insert(new.to_string(), p);
        }
        if let Some(o) = self.text_offsets.remove(old) {
            self.text_offsets.insert(new.to_string(), o);
        }
        if let Some(q) = self.design_quantity.remove(old) {
            self.design_quantity.insert(new.to_string(), q);
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TemplateEntry {
    pub id: String,
    pub name: String,
    pub builtin: bool,
    pub template: Template,
}

fn builtin_entry(id: &str) -> Option<TemplateEntry> {
    builtin(id).map(|t| TemplateEntry { id: id.to_string(), name: t.name.clone(), builtin: true, template: t })
}

fn is_builtin(id: &str) -> bool {
    all_builtin().any(|(i, _)| i.eq_ignore_ascii_case(id))
}

/// Varnost: oznaka sme biti le ime datoteke neposredno v mapi (brez poti, pogona ali "..").
pub(crate) fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('.')
        && !id.contains("..")
        && !id.contains(|c: char| matches!(c, '/' | '\\' | ':') || c.is_control())
}

/// Imena naprav, ki jih Windows ne dovoli kot imena datotek.
fn reserved(s: &str) -> bool {
    matches!(s, "con" | "prn" | "aux" | "nul")
        || (s.len() == 4 && (s.starts_with("com") || s.starts_with("lpt")) && s.ends_with(|c: char| c.is_ascii_digit()))
}

/// Ime datoteke iz poljubnega besedila: male črke, brez šumnikov, ločila kot "-". Lahko je prazno.
fn slug(name: &str) -> String {
    let mut s = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'č' | 'ć' => 'c',
            'š' => 's',
            'ž' => 'z',
            'đ' => 'd',
            other => other,
        };
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.is_empty() && !s.ends_with('-') {
            s.push('-');
        }
    }
    s.truncate(MAX_SLUG_CHARS);
    s.trim_end_matches('-').to_string()
}

pub(crate) fn file_slug(name: &str, fallback: &str) -> String {
    let s = slug(name);
    if s.is_empty() {
        fallback.to_string()
    } else if reserved(&s) {
        format!("{s}-{fallback}")
    } else {
        s
    }
}

/// Ključ za razvrščanje po slovensko (č za c, š za s, ž za z).
fn sort_key(name: &str) -> String {
    name.to_lowercase().replace('č', "c~").replace('ć', "c~~").replace('đ', "d~").replace('š', "s~").replace('ž', "z~")
}

fn check_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() {
        Err("Vpiši ime predloge.".into())
    } else if name.chars().count() > MAX_NAME_CHARS {
        Err("Ime predloge je predolgo. Vpiši krajše ime.".into())
    } else {
        Ok(name)
    }
}

/// Prebere navadno datoteko, ne večjo od `max`.
pub(crate) fn read_limited(path: &Path, max: u64) -> std::io::Result<Vec<u8>> {
    if !fs::metadata(path)?.is_file() {
        return Err(ErrorKind::InvalidInput.into());
    }
    let mut buf = Vec::new();
    fs::File::open(path)?.take(max + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > max {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(buf)
}

fn read_text(path: &Path) -> Option<String> {
    String::from_utf8(read_limited(path, MAX_TEXT_BYTES).ok()?).ok()
}

/// Zapis v začasno datoteko v isti mapi in preimenovanje: stara datoteka ni nikoli na pol zapisana.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let dir = path.parent().ok_or(ErrorKind::InvalidInput)?;
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".zapis-{}-{}.tmp", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
    let result = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

pub(crate) fn parse_config(bytes: &[u8]) -> Option<Config> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut c: Config = toml::from_str(text).ok()?;
    c.brightness = clamp_brightness(c.brightness);
    for p in &mut c.presets {
        p.brightness = clamp_brightness(p.brightness);
    }
    for s in c.job.slots.iter_mut().flatten() {
        s.brightness = clamp_brightness(s.brightness);
    }
    let mut seen = std::collections::HashSet::new();
    c.recent.retain(|id| seen.insert(id.clone()));
    c.recent.truncate(MAX_RECENT);
    c.font_recent.truncate(MAX_RECENT_FONTS);
    c.font_favorites.truncate(MAX_FAVOURITE_FONTS);
    // Datoteka iz prve različice nima ključa `records`: vsaka prednastavitev postane vsebina v knjižnici.
    // Ključ se odtlej vedno zapiše, zato se izbrisana vsebina ne vrne.
    let keys = text.parse::<toml::Table>().ok()?;
    if !keys.contains_key("records") {
        c.records = c.presets.iter().map(|p| Record { name: p.name.clone(), fields: p.fields.clone() }).collect();
    }
    // Pred različico s čebelarji so bili podatki polnilca samo v vsebinah.
    if !keys.contains_key("profiles") {
        c.migrate_profiles();
    }
    c.sync_profiles();
    Some(c)
}

fn valid_sheet(s: &SheetDef) -> bool {
    let page = |v: f64| (10.0..=MAX_PAGE_MM).contains(&v);
    let sides = match s.label {
        LabelShape::Round { diameter } => [diameter, diameter],
        LabelShape::Rect { width, height, .. } | LabelShape::Ellipse { width, height } => [width, height],
        LabelShape::Amphora { width } => [width, width],
        // mera z izboklino
        LabelShape::Jar { width, height, .. } if width > 0.0 && height > 0.0 => [width, height.max(s.label.size().1)],
        LabelShape::Jar { .. } => [0.0, 0.0],
    };
    // korak šteje le, če je v tej smeri več nalepk
    let cal = |c: &Calibration| finite(c) && (s.cols == 1 || c.pitch_x > 0.0) && (s.rows == 1 || c.pitch_y > 0.0);
    !s.id.trim().is_empty()
        && s.cols >= 1
        && s.rows >= 1
        && s.cols as u64 * s.rows as u64 <= MAX_SLOTS as u64
        && page(s.page_w)
        && page(s.page_h)
        && sides[0] > 0.0
        && sides[1] > 0.0
        && sides[0] <= s.page_w
        && sides[1] <= s.page_h
        && cal(&s.nominal)
        && s.calibrated.as_ref().map_or(true, cal)
}

/// Besedila pri uvozu datoteke.
struct ImportKind {
    dir: &'static str,
    ext: &'static [&'static str],
    fallback: &'static str,
    bad_name: &'static str,
    bad_type: &'static str,
    unreadable: &'static str,
    too_big: &'static str,
    not_saved: &'static str,
}

const LOGO_IMPORT: ImportKind = ImportKind {
    dir: LOGO_DIR,
    ext: &["svg", "png", "jpg", "jpeg"],
    fallback: "logotip",
    bad_name: "Ime datoteke z logotipom ni dovoljeno. Datoteko preimenuj in poskusi znova.",
    bad_type: "Logotip mora biti slika vrste SVG, PNG ali JPG.",
    unreadable: "Datoteke z logotipom ni mogoče prebrati.",
    too_big: "Datoteka z logotipom je prevelika (največ 20 MB).",
    not_saved: "Logotipa ni bilo mogoče shraniti.",
};

const FONT_IMPORT: ImportKind = ImportKind {
    dir: FONT_DIR,
    ext: &["ttf", "otf"],
    fallback: "pisava",
    bad_name: "Ime datoteke s pisavo ni dovoljeno. Datoteko preimenuj in poskusi znova.",
    bad_type: "Pisava mora biti datoteka vrste TTF ali OTF.",
    unreadable: "Datoteke s pisavo ni mogoče prebrati.",
    too_big: "Datoteka s pisavo je prevelika (največ 20 MB).",
    not_saved: "Pisave ni bilo mogoče shraniti.",
};

/// Mapa z vsemi uporabnikovimi datotekami.
#[derive(Clone, Debug)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Store {
        Store { dir: dir.into() }
    }

    pub fn default_dir() -> PathBuf {
        directories::ProjectDirs::from("", "", "medene-nalepke")
            .map(|d| d.config_dir().to_path_buf())
            // brez domače mape (zelo redko): mapa ob programu
            .unwrap_or_else(|| PathBuf::from("medene-nalepke-nastavitve"))
    }

    pub fn open_default() -> Store {
        Store::new(Self::default_dir())
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Manjkajoča ali pokvarjena datoteka da privzete nastavitve.
    pub fn load(&self) -> Config {
        self.load_report().0
    }

    /// Kot `load`, poleg tega sporočilo za uporabnika, če datoteke ni bilo mogoče prebrati.
    pub fn load_report(&self) -> (Config, Option<String>) {
        let path = self.dir.join(CONFIG_FILE);
        let bytes = match fs::read(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == ErrorKind::NotFound => return (Config::default(), None),
            Err(_) => {
                let msg = "Shranjenih nastavitev ni bilo mogoče prebrati, zato so uporabljene začetne.";
                return (Config::default(), Some(msg.into()));
            }
        };
        if let Some(c) = parse_config(&bytes) {
            return (c, None);
        }
        let msg = match self.backup_broken(&bytes) {
            Ok(copy) => format!(
                "Shranjene nastavitve so pokvarjene, zato so uporabljene začetne. Stara datoteka je shranjena kot {}.",
                copy.display()
            ),
            Err(_) => format!(
                "Shranjene nastavitve so pokvarjene, zato so uporabljene začetne. Kopije datoteke {} ni bilo mogoče narediti.",
                path.display()
            ),
        };
        (Config::default(), Some(msg))
    }

    /// Kopija pokvarjene datoteke. Starejše kopije z drugo vsebino ne prepiše.
    fn backup_broken(&self, bytes: &[u8]) -> std::io::Result<PathBuf> {
        let mut n = 1u32;
        loop {
            let name = if n == 1 { BACKUP_FILE.to_string() } else { format!("{BACKUP_FILE}-{n}") };
            let copy = self.dir.join(name);
            match fs::read(&copy) {
                Ok(old) if old == bytes => return Ok(copy),
                Ok(_) => n += 1,
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    write_atomic(&copy, bytes)?;
                    return Ok(copy);
                }
                Err(e) => return Err(e),
            }
        }
    }

    pub fn save(&self, c: &Config) -> Result<(), String> {
        const FAIL: &str = "Nastavitev ni bilo mogoče shraniti. Preveri, ali je na disku dovolj prostora.";
        let text = toml::to_string(c).map_err(|_| FAIL.to_string())?;
        let path = self.dir.join(CONFIG_FILE);
        // pokvarjene datoteke ne prepišemo brez kopije
        match fs::read(&path) {
            Ok(old) if parse_config(&old).is_none() => {
                self.backup_broken(&old).map_err(|_| FAIL.to_string())?;
            }
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(_) => return Err(FAIL.into()),
        }
        write_atomic(&path, text.as_bytes()).map_err(|_| FAIL.into())
    }

    fn template_path(&self, id: &str) -> Option<PathBuf> {
        safe_id(id).then(|| self.dir.join(TEMPLATE_DIR).join(format!("{id}.toml")))
    }

    /// Uporabnikova predloga. Povezav (symlink) ne beremo: kažejo lahko izven mape.
    fn user_template(&self, id: &str) -> Option<TemplateEntry> {
        let path = self.template_path(id)?;
        if is_builtin(id) || !fs::symlink_metadata(&path).ok()?.is_file() {
            return None;
        }
        let t = Template::from_toml(&String::from_utf8(read_limited(&path, MAX_TEMPLATE_BYTES).ok()?).ok()?).ok()?;
        Some(TemplateEntry { id: id.to_string(), name: t.name.clone(), builtin: false, template: t })
    }

    /// Berljive uporabnikove predloge (po imenu) in sporočila o neberljivih.
    fn scan_templates(&self) -> (Vec<TemplateEntry>, Vec<String>) {
        let mut found = Vec::new();
        let mut errors = Vec::new();
        let entries = match fs::read_dir(self.dir.join(TEMPLATE_DIR)) {
            Ok(e) => e,
            Err(e) if e.kind() == ErrorKind::NotFound => return (found, errors),
            Err(_) => return (found, vec!["Mape s tvojimi predlogami ni mogoče odpreti.".into()]),
        };
        for path in entries.flatten().map(|e| e.path()) {
            if path.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }
            match path.file_stem().and_then(|s| s.to_str()).and_then(|id| self.user_template(id)) {
                Some(t) => found.push(t),
                None => errors.push(format!(
                    "Predloge v datoteki »{}« ni mogoče prebrati, zato je ni na seznamu.",
                    path.file_name().unwrap_or_default().to_string_lossy()
                )),
            }
        }
        found.sort_by_cached_key(|t| (sort_key(&t.name), t.id.clone()));
        errors.sort();
        (found, errors)
    }

    /// Pokvarjeno datoteko umakne v mapo `pokvarjeno`, da ne moti naslednjih zagonov.
    fn set_aside(&self, path: &Path) -> bool {
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else { return false };
        let dir = self.dir.join(BROKEN_DIR);
        if fs::create_dir_all(&dir).is_err() {
            return false;
        }
        let mut target = dir.join(&name);
        let mut n = 2u32;
        while fs::symlink_metadata(&target).is_ok() {
            target = dir.join(format!("{n}-{name}"));
            n += 1;
        }
        fs::rename(path, target).is_ok()
    }

    /// Umakne dizajne, pisave, slike in pole, ki jih ni mogoče razumeti. Vrne sporočila; ker datotek
    /// potem ni več, se vsako pokaže le enkrat. Datoteka, ki je ni mogoče odpreti (npr. zaklenjena), ostane.
    pub fn quarantine(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut aside = |path: &Path, what: &str| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if self.set_aside(path) {
                out.push(format!("{what} »{name}« je pokvarjena. Umaknjena je v mapo »{BROKEN_DIR}«, vse drugo dela naprej."));
            }
        };
        // `Ok(None)`: vsebine ni mogoče razumeti; `Err`: datoteke ni mogoče odpreti
        let text = |path: &Path| match read_limited(path, MAX_TEXT_BYTES) {
            Ok(b) => Ok(String::from_utf8(b).ok()),
            Err(e) if e.kind() == ErrorKind::InvalidData => Ok(None),
            Err(e) => Err(e),
        };
        let has_ext = |path: &Path, list: &[&str]| path.extension().and_then(|e| e.to_str()).is_some_and(|e| list.contains(&e.to_ascii_lowercase().as_str()));
        for (_, path) in self.plain_files(TEMPLATE_DIR) {
            if has_ext(&path, &["toml"]) && text(&path).is_ok_and(|s| !s.is_some_and(|s| Template::from_toml(&s).is_ok())) {
                aside(&path, "Datoteka z dizajnom");
            }
        }
        for (_, path) in self.font_files() {
            if has_ext(&path, FONT_IMPORT.ext) && read_limited(&path, MAX_IMPORT_BYTES).is_ok_and(|b| fonts::register(b).is_err()) {
                aside(&path, "Datoteka s pisavo");
            }
        }
        for a in self.assets() {
            if read_limited(&a.path, MAX_IMPORT_BYTES).is_ok() && crate::render::image_aspect(&a.path).is_none() {
                aside(&a.path, "Slika");
            }
        }
        let sheets = self.dir.join(SHEET_FILE);
        if text(&sheets).is_ok_and(|s| !s.is_some_and(|s| parse_sheets(&s).is_ok())) {
            aside(&sheets, "Datoteka s tvojimi polami");
        }
        out
    }

    /// Najprej vgrajene (v vrstnem redu `all_builtin`), nato uporabnikove po imenu.
    pub fn templates(&self) -> Vec<TemplateEntry> {
        let mut all: Vec<TemplateEntry> = all_builtin().filter_map(|(id, _)| builtin_entry(id)).collect();
        all.extend(self.scan_templates().0);
        all
    }

    pub fn template_errors(&self) -> Vec<String> {
        self.scan_templates().1
    }

    pub fn find_template(&self, id: &str) -> Option<TemplateEntry> {
        builtin_entry(id).or_else(|| self.user_template(id))
    }

    /// Prosta oznaka za ime. `own` je oznaka predloge, ki jo preimenujemo (ta ne šteje kot zasedena).
    fn free_id(&self, name: &str, own: Option<&str>) -> String {
        // primerjava brez velikih črk: Windows in macOS jih v imenih datotek ne ločita
        let taken: Vec<String> = fs::read_dir(self.dir.join(TEMPLATE_DIR))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .map(|n| n.to_lowercase())
            .filter(|n| own.map_or(true, |o| *n != format!("{}.toml", o.to_lowercase())))
            .collect();
        let base = file_slug(name, "predloga");
        let mut id = base.clone();
        let mut n = 2u32;
        while is_builtin(&id) || taken.contains(&format!("{id}.toml")) {
            id = format!("{base}-{n}");
            n += 1;
        }
        id
    }

    fn write_template(&self, path: &Path, name: &str, t: &Template) -> Result<(), String> {
        let mut t = t.clone();
        t.name = name.to_string();
        write_atomic(path, t.to_toml().as_bytes()).map_err(|_| "Predloge ni bilo mogoče shraniti.".into())
    }

    /// "Podvoji in shrani pod novim imenom". Vrne novo oznako.
    pub fn save_template(&self, name: &str, t: &Template) -> Result<String, String> {
        let name = check_name(name)?;
        let id = self.free_id(name, None);
        let path = self.template_path(&id).ok_or("Predloge ni bilo mogoče shraniti.")?;
        self.write_template(&path, name, t)?;
        Ok(id)
    }

    /// Samo uporabnikove predloge. Vrne novo oznako.
    pub fn rename_template(&self, id: &str, new_name: &str) -> Result<String, String> {
        if is_builtin(id) {
            return Err("Vgrajene predloge ni mogoče preimenovati. Najprej jo podvoji.".into());
        }
        let name = check_name(new_name)?;
        let old = self.user_template(id).ok_or("Te predloge ni mogoče najti ali prebrati.")?;
        let old_path = self.template_path(id).ok_or("Te predloge ni mogoče najti ali prebrati.")?;
        let new_id = self.free_id(name, Some(id));
        let new_path = self.template_path(&new_id).ok_or("Predloge ni bilo mogoče preimenovati.")?;
        // najprej nova vsebina na staro mesto, nato preimenovanje: nikoli dveh kopij ali nobene
        self.write_template(&old_path, name, &old.template)?;
        if new_id != id {
            fs::rename(&old_path, &new_path).map_err(|_| "Predloge ni bilo mogoče preimenovati.".to_string())?;
        }
        Ok(new_id)
    }

    /// Samo uporabnikove predloge (tudi neberljive).
    pub fn delete_template(&self, id: &str) -> Result<(), String> {
        if is_builtin(id) {
            return Err("Vgrajene predloge ni mogoče izbrisati. Najprej jo podvoji.".into());
        }
        let path = self.template_path(id).ok_or("Te predloge ni mogoče izbrisati.")?;
        fs::remove_file(path).map_err(|_| "Te predloge ni mogoče izbrisati.".into())
    }

    /// Shrani spremenjen dizajn na isto mesto (samo uporabnikove predloge). Ime vzame iz `t.name`.
    pub fn update_template(&self, id: &str, t: &Template) -> Result<(), String> {
        if is_builtin(id) {
            return Err("Vgrajene predloge ni mogoče spremeniti. Najprej jo podvoji.".into());
        }
        const MISSING: &str = "Te predloge ni mogoče najti, zato je shrani kot novo.";
        let path = self.template_path(id).ok_or(MISSING)?;
        if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
            return Err(MISSING.into());
        }
        self.write_template(&path, check_name(&t.name)?, t)
    }

    /// Preveri ime, vrsto in velikost izvorne datoteke. Vrne vsebino, osnovo imena in končnico.
    fn read_import(&self, source: &Path, k: &ImportKind) -> Result<(Vec<u8>, String, String), String> {
        if source.components().any(|c| c == Component::ParentDir) {
            return Err(k.bad_name.into());
        }
        let file = source.file_name().ok_or(k.bad_name)?.to_string_lossy();
        if file.contains("..") || file.contains('\\') {
            return Err(k.bad_name.into());
        }
        let (stem, ext) = file.rsplit_once('.').unwrap_or((&file, ""));
        let ext = ext.to_ascii_lowercase();
        if !k.ext.contains(&ext.as_str()) {
            return Err(k.bad_type.into());
        }
        let bytes = read_limited(source, MAX_IMPORT_BYTES)
            .map_err(|e| if e.kind() == ErrorKind::InvalidData { k.too_big } else { k.unreadable })?;
        Ok((bytes, file_slug(stem, k.fallback), ext))
    }

    /// Ista datoteka se ne podvaja, druga z istim imenom dobi številko.
    fn write_import(&self, bytes: &[u8], base: &str, ext: &str, k: &ImportKind) -> Result<PathBuf, String> {
        let dir = self.dir.join(k.dir);
        let mut target = dir.join(format!("{base}.{ext}"));
        let mut n = 2u32;
        while fs::symlink_metadata(&target).is_ok() {
            if read_limited(&target, MAX_IMPORT_BYTES).is_ok_and(|old| old == bytes) {
                return Ok(target);
            }
            target = dir.join(format!("{base}-{n}.{ext}"));
            n += 1;
        }
        write_atomic(&target, bytes).map_err(|_| k.not_saved)?;
        Ok(target)
    }

    /// Shrani sliko iz paketa (vsebina in ime sta nezaupljiva, pot iz imena se ne upošteva).
    /// Vrne ime v mapi s slikami.
    pub(crate) fn add_image(&self, name: &str, bytes: &[u8]) -> Result<String, String> {
        const BAD: &str = "Slika v datoteki ni veljavna.";
        let file = name.rsplit(['/', '\\']).next().unwrap_or("");
        let (stem, ext) = file.rsplit_once('.').ok_or(BAD)?;
        let ext = ext.to_ascii_lowercase();
        if !LOGO_IMPORT.ext.contains(&ext.as_str()) || bytes.len() as u64 > MAX_IMPORT_BYTES {
            return Err(BAD.into());
        }
        let base = file_slug(stem, LOGO_IMPORT.fallback);
        let existed: Vec<PathBuf> = self.assets().into_iter().map(|a| a.path).collect();
        let path = self.write_import(bytes, &base, &ext, &LOGO_IMPORT)?;
        // vsebina mora res biti slika te vrste
        if crate::render::image_aspect(&path).is_none() {
            if !existed.contains(&path) {
                let _ = fs::remove_file(&path);
            }
            return Err(BAD.into());
        }
        Ok(path.file_name().ok_or(BAD)?.to_string_lossy().into_owned())
    }

    /// Shrani pisavo iz paketa, če je veljavna.
    pub(crate) fn add_font(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let file = name.rsplit(['/', '\\']).next().unwrap_or("");
        let (stem, ext) = file.rsplit_once('.').unwrap_or((file, ""));
        let ext = ext.to_ascii_lowercase();
        if !FONT_IMPORT.ext.contains(&ext.as_str()) || bytes.len() as u64 > MAX_IMPORT_BYTES {
            return Err("Pisava v datoteki ni veljavna.".into());
        }
        fonts::register(bytes.to_vec())?;
        self.write_import(bytes, &file_slug(stem, FONT_IMPORT.fallback), &ext, &FONT_IMPORT).map(|_| ())
    }

    /// Uporabnikove pisave: (ime datoteke, pot).
    pub(crate) fn font_files(&self) -> Vec<(String, PathBuf)> {
        let mut files = self.plain_files(FONT_DIR);
        files.sort();
        files
    }

    /// Zapiše predlogo pod dano oznako (obnovitev kopije); obstoječo z isto oznako zamenja.
    pub(crate) fn restore_template(&self, id: &str, t: &Template) -> Result<(), String> {
        const FAIL: &str = "Predloge ni bilo mogoče shraniti.";
        if is_builtin(id) || !safe_id(id) {
            return Err(FAIL.into());
        }
        let path = self.template_path(id).ok_or(FAIL)?;
        self.write_template(&path, &t.name, t)
    }

    /// Kopira svg/png/jpg (do 20 MB) v mapo `logotipi` in vrne novo pot.
    pub fn import_logo(&self, source: &Path) -> Result<PathBuf, String> {
        let (bytes, base, ext) = self.read_import(source, &LOGO_IMPORT)?;
        self.write_import(&bytes, &base, &ext, &LOGO_IMPORT)
    }

    /// Mapa z uvoženimi slikami in logotipi (za `render::Options::assets_dir`).
    pub fn assets_dir(&self) -> PathBuf {
        self.dir.join(LOGO_DIR)
    }

    /// Uvožene slike in logotipi po imenu.
    pub fn assets(&self) -> Vec<Asset> {
        let mut all: Vec<Asset> = self
            .plain_files(LOGO_DIR)
            .into_iter()
            .filter(|(_, path)| image_mime(path).is_some())
            .map(|(name, path)| Asset { name, path })
            .collect();
        all.sort_by_cached_key(|a| sort_key(&a.name));
        all
    }

    /// Izbriše uvoženo sliko z danim imenom (ne pot).
    pub fn delete_asset(&self, name: &str) -> Result<(), String> {
        const FAIL: &str = "Te slike ni mogoče izbrisati.";
        if !safe_id(name) || image_mime(Path::new(name)).is_none() {
            return Err(FAIL.into());
        }
        fs::remove_file(self.assets_dir().join(name)).map_err(|_| FAIL.into())
    }

    /// Navadne datoteke v podmapi (brez povezav in skritih datotek).
    fn plain_files(&self, dir: &str) -> Vec<(String, PathBuf)> {
        fs::read_dir(self.dir.join(dir))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .filter_map(|e| Some((e.file_name().into_string().ok()?, e.path())))
            .filter(|(name, _)| safe_id(name))
            .collect()
    }

    pub fn fonts_dir(&self) -> PathBuf {
        self.dir.join(FONT_DIR)
    }

    /// Preveri pisavo ttf/otf (do 20 MB), jo kopira v mapo `pisave` in takoj da na voljo.
    pub fn import_font(&self, source: &Path) -> Result<FontInfo, String> {
        let (bytes, base, ext) = self.read_import(source, &FONT_IMPORT)?;
        let info = fonts::register(bytes.clone())?;
        self.write_import(&bytes, &base, &ext, &FONT_IMPORT)?;
        Ok(info)
    }

    /// Naloži vse uvožene pisave (ob zagonu). Vrne sporočila o neberljivih.
    pub fn load_fonts(&self) -> Vec<String> {
        let mut files = self.plain_files(FONT_DIR);
        files.sort();
        let mut errors = Vec::new();
        for (name, path) in files {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if !FONT_IMPORT.ext.contains(&ext.as_str()) {
                continue;
            }
            let loaded = read_limited(&path, MAX_IMPORT_BYTES).map_err(|_| ()).and_then(|b| fonts::register(b).map_err(|_| ()));
            if loaded.is_err() {
                errors.push(format!("Pisave v datoteki »{name}« ni mogoče prebrati, zato je ni na seznamu."));
            }
        }
        errors
    }

    /// Uporabnikov `pole.toml`: veljavne pole in morebitno sporočilo o napaki.
    fn user_sheets(&self) -> (Vec<SheetDef>, Vec<String>) {
        let path = self.dir.join(SHEET_FILE);
        if fs::symlink_metadata(&path).is_err() {
            return (Vec::new(), Vec::new());
        }
        let Some(all) = read_text(&path).and_then(|s| parse_sheets(&s).ok()) else {
            return (Vec::new(), vec!["Datoteke s tvojimi polami (pole.toml) ni mogoče prebrati.".into()]);
        };
        let total = all.len();
        let good: Vec<SheetDef> = all.into_iter().filter(valid_sheet).collect();
        let errors = if good.len() < total {
            vec!["Nekatere pole v datoteki pole.toml imajo napačne mere in niso na seznamu.".into()]
        } else {
            Vec::new()
        };
        (good, errors)
    }

    /// Vgrajene pole in tiste iz `pole.toml` (enak id zamenja vgrajeno).
    pub fn sheets(&self) -> Vec<SheetDef> {
        let mut all = builtin_sheets();
        for s in self.user_sheets().0 {
            match all.iter_mut().find(|a| a.id == s.id) {
                Some(a) => *a = s,
                None => all.push(s),
            }
        }
        all
    }

    pub fn sheet_errors(&self) -> Vec<String> {
        self.user_sheets().1
    }
}

// ---------- uporabnikove pole in vsebine ----------

#[derive(Serialize)]
struct SheetList<'a> {
    sheet: &'a [SheetDef],
}

fn is_builtin_sheet(id: &str) -> bool {
    builtin_sheets().iter().any(|s| s.id.eq_ignore_ascii_case(id))
}

impl Store {
    /// Vse pole iz `pole.toml`, tudi tiste z napačnimi merami, da jih prepis ne izgubi.
    fn sheets_on_disk(&self) -> Result<Vec<SheetDef>, String> {
        const BROKEN: &str = "Datoteke s tvojimi polami (pole.toml) ni mogoče prebrati, zato je ne spreminjam.";
        let path = self.dir.join(SHEET_FILE);
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
            _ => read_text(&path).and_then(|s| parse_sheets(&s).ok()).ok_or_else(|| BROKEN.into()),
        }
    }

    fn write_sheets(&self, sheets: &[SheetDef]) -> Result<(), String> {
        const FAIL: &str = "Pole ni bilo mogoče shraniti.";
        let text = toml::to_string(&SheetList { sheet: sheets }).map_err(|_| FAIL.to_string())?;
        // večje datoteke program ne bi več prebral
        if text.len() as u64 > MAX_TEXT_BYTES {
            return Err("Shranjenih pol je preveč. Katero najprej izbriši.".into());
        }
        write_atomic(&self.dir.join(SHEET_FILE), text.as_bytes()).map_err(|_| FAIL.into())
    }

    /// Shrani uporabnikovo polo v `pole.toml`; pola z enako oznako se zamenja.
    pub fn save_sheet(&self, s: &SheetDef) -> Result<(), String> {
        if !safe_id(&s.id) || s.id.trim() != s.id {
            return Err("Oznaka pole ni dovoljena.".into());
        }
        if is_builtin_sheet(&s.id) {
            return Err("Vgrajene pole ni mogoče spremeniti. Shrani jo pod drugo oznako.".into());
        }
        if !valid_sheet(s) {
            return Err("Mere pole niso veljavne.".into());
        }
        let mut all = self.sheets_on_disk()?;
        match all.iter_mut().find(|a| a.id == s.id) {
            Some(a) => *a = s.clone(),
            None => all.push(s.clone()),
        }
        self.write_sheets(&all)
    }

    /// Izbriše uporabnikovo polo iz `pole.toml`.
    pub fn delete_sheet(&self, id: &str) -> Result<(), String> {
        if is_builtin_sheet(id) {
            return Err("Vgrajene pole ni mogoče izbrisati.".into());
        }
        let mut all = self.sheets_on_disk()?;
        let before = all.len();
        all.retain(|s| s.id != id);
        if all.len() == before {
            return Err("Te pole ni mogoče najti.".into());
        }
        self.write_sheets(&all)
    }
}

impl Config {
    /// Naloži vsebino iz knjižnice z njenim lotom. `false`, če vsebine s tem imenom ni.
    pub fn apply_record(&mut self, name: &str) -> bool {
        let Some(r) = self.records.iter().find(|r| r.name == name.trim()) else {
            return false;
        };
        self.fields = with_lot(r.fields.clone(), &self.fields.lot);
        true
    }
}
