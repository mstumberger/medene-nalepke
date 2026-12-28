//! Pola: mesta nalepk, sestava strani in testna stran za poravnavo.
//!
//! Mere pol lahko pridejo iz uporabnikove datoteke, zato so nezaupljive: vsaka funkcija tu
//! prenese tudi nesmiselne vrednosti (NaN, 0, ogromna mreža) brez panike.
use crate::model::Fields;
use crate::render::{ellipse_path, placeholder, rect_path, Amph, Jar, Rendered};
use crate::template::{num, Shape, Template, MAX_LABEL_MM};
use crate::text::{self, Outline, Run};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::fmt::Write;

pub const A4_W: f64 = 210.0;
pub const A4_H: f64 = 297.0;
/// Največ mest na eni poli in največja stranica pole (mm).
pub const MAX_SLOTS: usize = 500;
pub const MAX_PAGE_MM: f64 = 2000.0;
/// Največ strani v enem tisku.
pub const MAX_PAGES: usize = 50;
/// Največja razlika mer, pri kateri nalepka še velja za isto velikost (mm).
const FIT_MM: f64 = 0.6;

/// Največji popravek enega stolpca ali vrstice (mm).
pub const MAX_CORRECTION_MM: f64 = 20.0;
/// Do tu (mm) popravki še veljajo za enakomerne in gredo v štiri številke.
const LINEAR_MM: f64 = 0.1;

/// Ime vrstice na preizkusni strani in zaslonu: A, B, ... Z, AA, AB ...
pub fn row_name(row: usize) -> String {
    let letter = char::from(b'A' + (row % 26) as u8);
    if row < 26 { letter.to_string() } else { format!("{}{letter}", row_name(row / 26 - 1)) }
}

/// Popravek z besedo namesto predznaka, npr. "0,5 levo"; `names` sta smeri za minus in plus.
pub fn correction_text(v: f64, names: [&str; 2]) -> String {
    let text = format!("{:.2}", v.abs()).replace('.', ",");
    let text = text.trim_end_matches('0').trim_end_matches(',');
    if text == "0" || text.is_empty() {
        return "0".into();
    }
    format!("{text} {}", names[usize::from(v > 0.0)])
}

/// Kam gre tisk: štiri številke za mrežo in popravki po stolpcih in vrsticah.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Calibration {
    /// levi rob papirja do roba prve nalepke
    pub left: f64,
    /// zgornji rob papirja do roba prve nalepke
    pub top: f64,
    pub pitch_x: f64,
    pub pitch_y: f64,
    /// za koliko mm gre stolpec še desno (minus = levo); manjkajoči stolpci nimajo popravka
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub col_dx: Vec<f64>,
    /// za koliko mm gre vrstica še dol (minus = gor); manjkajoče vrstice nimajo popravka
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub row_dy: Vec<f64>,
}

fn correction(v: f64) -> f64 {
    num(v, -MAX_CORRECTION_MM, MAX_CORRECTION_MM, 0.0)
}

/// Popravki za natanko `n` stolpcev ali vrstic; brez popravkov je seznam prazen.
fn fit_length(list: &[f64], n: u32) -> Vec<f64> {
    let n = (n as usize).min(MAX_SLOTS);
    let all: Vec<f64> = (0..n).map(|i| correction(list.get(i).copied().unwrap_or(0.0))).collect();
    if all.iter().any(|v| *v != 0.0) { all } else { Vec::new() }
}

/// Popravki po novem branju s preizkusne strani: tisk gre v nasprotno smer od prebranega.
fn subtract(old: &[f64], readings: &[f64], n: u32) -> Vec<f64> {
    let at = |list: &[f64], i: usize| correction(list.get(i).copied().unwrap_or(0.0));
    let new: Vec<f64> = (0..(n as usize).min(MAX_SLOTS))
        .map(|i| ((at(old, i) - at(readings, i)) * 100.0).round() / 100.0)
        .collect();
    fit_length(&new, n)
}

/// Premica `a + b * i` skozi popravke, če nobeden ne odstopa za več kot `LINEAR_MM`.
fn line_through(list: &[f64]) -> Option<(f64, f64)> {
    let n = list.len() as f64;
    if list.is_empty() {
        return None;
    }
    let (mean_i, mean_v) = ((n - 1.0) / 2.0, list.iter().sum::<f64>() / n);
    let spread: f64 = (0..list.len()).map(|i| (i as f64 - mean_i).powi(2)).sum();
    let common: f64 = list.iter().enumerate().map(|(i, v)| (i as f64 - mean_i) * (v - mean_v)).sum();
    let b = if spread > 0.0 { common / spread } else { 0.0 };
    let a = mean_v - b * mean_i;
    list.iter().enumerate().all(|(i, v)| (a + b * i as f64 - v).abs() <= LINEAR_MM + 1e-9).then_some((a, b))
}

impl Calibration {
    /// Vse nalepke zamaknjene za (dx, dy) mm; korak in popravki ostanejo enaki.
    pub fn offset(&self, dx: f64, dy: f64) -> Calibration {
        Calibration { left: self.left + dx, top: self.top + dy, ..self.clone() }
    }
    fn finite(&self) -> Calibration {
        let f = |v: f64| num(v, -MAX_PAGE_MM, MAX_PAGE_MM, 0.0);
        let list = |l: &[f64]| l.iter().take(MAX_SLOTS).map(|v| correction(*v)).collect();
        Calibration {
            left: f(self.left),
            top: f(self.top),
            pitch_x: f(self.pitch_x),
            pitch_y: f(self.pitch_y),
            col_dx: list(&self.col_dx),
            row_dy: list(&self.row_dy),
        }
    }
    /// Popravek stolpca (+ desno); 0, če ga ni.
    pub fn col(&self, i: usize) -> f64 {
        self.col_dx.get(i).copied().unwrap_or(0.0)
    }
    /// Popravek vrstice (+ dol); 0, če ga ni.
    pub fn row(&self, j: usize) -> f64 {
        self.row_dy.get(j).copied().unwrap_or(0.0)
    }
    /// Popravka sta dolga točno toliko, kot ima pola stolpcev in vrstic (ali prazna).
    pub fn fitted(&self, sheet: &SheetDef) -> Calibration {
        Calibration { col_dx: fit_length(&self.col_dx, sheet.cols), row_dy: fit_length(&self.row_dy, sheet.rows), ..self.clone() }
    }
    /// Sedanjim popravkom doda številke, prebrane s preizkusne strani, natisnjene s to kalibracijo.
    /// Prebrano +1 pomeni, da je tisk 1 mm preveč desno (stolpec) ali prenizko (vrstica), zato gre
    /// 1 mm levo ali gor.
    pub fn with_readings(&self, sheet: &SheetDef, cols: &[f64], rows: &[f64]) -> Calibration {
        Calibration {
            col_dx: subtract(&self.col_dx, cols, sheet.cols),
            row_dy: subtract(&self.row_dy, rows, sheet.rows),
            ..self.clone()
        }
    }
    /// Samo štiri številke, brez popravkov po stolpcih in vrsticah.
    pub fn without_corrections(&self) -> Calibration {
        Calibration { col_dx: Vec::new(), row_dy: Vec::new(), ..self.clone() }
    }
    /// Enakomerne popravke (do 0,1 mm natančno) prenese v rob in korak. Vsaka smer zase;
    /// `None`, če ni kaj prenesti.
    pub fn simplified(&self, sheet: &SheetDef) -> Option<Calibration> {
        let mut c = self.fitted(sheet);
        let (x, y) = (line_through(&c.col_dx), line_through(&c.row_dy));
        let round = |v: f64| (v * 10_000.0).round() / 10_000.0;
        if let Some((a, b)) = x {
            (c.left, c.pitch_x, c.col_dx) = (round(c.left + a), round(c.pitch_x + b), Vec::new());
        }
        if let Some((a, b)) = y {
            (c.top, c.pitch_y, c.row_dy) = (round(c.top + a), round(c.pitch_y + b), Vec::new());
        }
        (x.is_some() || y.is_some()).then_some(c)
    }
}

/// Oblika in velikost ene nalepke na poli.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LabelShape {
    Round {
        diameter: f64,
    },
    Rect {
        width: f64,
        height: f64,
        #[serde(default)]
        corner_r: f64,
    },
    Ellipse {
        width: f64,
        height: f64,
    },
    /// samo na navideznih polah (`SheetDef::auto_for`), izrez po črti
    Amphora {
        width: f64,
    },
    /// za kozarec, ki se navzdol širi (glej `Shape::Jar`)
    Jar {
        width: f64,
        /// višina brez izbokline
        height: f64,
        #[serde(default)]
        top_sag: f64,
        #[serde(default)]
        bottom_sag: f64,
        #[serde(default)]
        corner_r: f64,
        #[serde(default)]
        bump_r: f64,
    },
}

impl LabelShape {
    /// Geometrija nalepke za kozarec (brez preliva); `None` za druge oblike.
    pub fn jar(&self) -> Option<Jar> {
        match *self {
            LabelShape::Jar { width, height, top_sag, bottom_sag, corner_r, bump_r } => {
                Some(Jar::new(width, height, top_sag, bottom_sag, corner_r, bump_r, 0.0))
            }
            _ => None,
        }
    }
    /// Širina in višina reza v mm, pri nalepki za kozarec skupaj z izboklino.
    pub fn size(&self) -> (f64, f64) {
        let s = |v: f64| num(v, 0.1, MAX_LABEL_MM, 1.0);
        match *self {
            LabelShape::Round { diameter } => (s(diameter), s(diameter)),
            LabelShape::Rect { width, height, .. } | LabelShape::Ellipse { width, height } => (s(width), s(height)),
            LabelShape::Amphora { width } => {
                let g = Amph::new(width, 0.0);
                (g.page_w, g.page_h)
            }
            LabelShape::Jar { .. } => self.jar().map_or((1.0, 1.0), |g| g.size()),
        }
    }
    /// Oblika reza za dano obliko dizajna.
    pub fn of(shape: &Shape) -> LabelShape {
        match shape.sanitized() {
            Shape::Round { diameter, .. } => LabelShape::Round { diameter },
            Shape::Rect { width, height, corner_r, .. } => LabelShape::Rect { width, height, corner_r },
            Shape::Ellipse { width, height, .. } => LabelShape::Ellipse { width, height },
            Shape::Amphora { width, .. } => LabelShape::Amphora { width },
            Shape::Jar { width, height, top_sag, bottom_sag, corner_r, bump_r, .. } => {
                LabelShape::Jar { width, height, top_sag, bottom_sag, corner_r, bump_r }
            }
        }
    }
    /// Obris reza (SVG pot) z levim zgornjim kotom v (0, 0).
    pub fn outline(&self) -> String {
        let (w, h) = self.size();
        let (hw, hh) = (w / 2.0, h / 2.0);
        match *self {
            LabelShape::Rect { corner_r, .. } => rect_path(hw, hh, hw, hh, num(corner_r, 0.0, hw.min(hh), 0.0)),
            LabelShape::Round { .. } | LabelShape::Ellipse { .. } => ellipse_path(hw, hh, hw, hh),
            LabelShape::Amphora { width } => Amph::new(width, 0.0).cut(),
            LabelShape::Jar { .. } => self.jar().map_or(String::new(), |g| g.cut()),
        }
    }
}

fn a4_w() -> f64 { A4_W }
fn a4_h() -> f64 { A4_H }
fn d_true() -> bool { true }
fn is_true(v: &bool) -> bool { *v }

/// Pola z enakimi nalepkami v mreži.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(try_from = "SheetRaw")]
pub struct SheetDef {
    pub id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub vendor: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub code: String,
    pub name: String,
    pub page_w: f64,
    pub page_h: f64,
    pub cols: u32,
    pub rows: u32,
    pub label: LabelShape,
    /// nalepke so že izrezane; `false` = navaden list, ob nalepki se natisne črta za rezanje
    #[serde(skip_serializing_if = "is_true")]
    pub die_cut: bool,
    /// nalepke so že potiskane: nanje gredo samo dizajni, ki dotiskajo besedilo
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub preprinted: bool,
    /// mere po podatkih dobavitelja
    pub nominal: Calibration,
    /// izmerjena privzeta kalibracija (če je znana)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub calibrated: Option<Calibration>,
}

/// Zapis v datoteki; starejše datoteke imajo namesto `label` samo `diameter`.
#[derive(Deserialize)]
struct SheetRaw {
    id: String,
    #[serde(default)]
    vendor: String,
    #[serde(default)]
    code: String,
    name: String,
    #[serde(default = "a4_w")]
    page_w: f64,
    #[serde(default = "a4_h")]
    page_h: f64,
    cols: u32,
    rows: u32,
    label: Option<LabelShape>,
    diameter: Option<f64>,
    #[serde(default = "d_true")]
    die_cut: bool,
    #[serde(default)]
    preprinted: bool,
    nominal: Calibration,
    calibrated: Option<Calibration>,
}

impl TryFrom<SheetRaw> for SheetDef {
    type Error = String;
    fn try_from(r: SheetRaw) -> Result<Self, String> {
        let label = r
            .label
            .or(r.diameter.map(|diameter| LabelShape::Round { diameter }))
            .ok_or_else(|| format!("pola {} nima oblike nalepke", r.id))?;
        Ok(SheetDef {
            id: r.id,
            vendor: r.vendor,
            code: r.code,
            name: r.name,
            page_w: r.page_w,
            page_h: r.page_h,
            cols: r.cols,
            rows: r.rows,
            label,
            die_cut: r.die_cut,
            preprinted: r.preprinted,
            nominal: r.nominal,
            calibrated: r.calibrated,
        })
    }
}

#[derive(Deserialize)]
struct SheetFile {
    sheet: Vec<SheetDef>,
}

pub const BUILTIN_SHEETS: &str = include_str!("../templates/pole.toml");

pub fn parse_sheets(s: &str) -> Result<Vec<SheetDef>, String> {
    toml::from_str::<SheetFile>(s).map(|f| f.sheet).map_err(|e| format!("Napaka v seznamu pol: {e}"))
}

pub fn builtin_sheets() -> Vec<SheetDef> {
    parse_sheets(BUILTIN_SHEETS).expect("vgrajene pole so veljavne")
}

impl SheetDef {
    pub fn default_calibration(&self) -> Calibration {
        self.calibrated.as_ref().unwrap_or(&self.nominal).clone()
    }
    pub fn capacity(&self) -> usize {
        (self.cols as u64 * self.rows as u64).min(MAX_SLOTS as u64) as usize
    }
    /// Ali dizajn te oblike sodi na polo: enaka vrsta oblike in mere do 0,6 mm narazen.
    pub fn fits(&self, shape: &Shape) -> bool {
        let other = LabelShape::of(shape);
        let ((w, h), (ow, oh)) = (self.label.size(), other.size());
        std::mem::discriminant(&self.label) == std::mem::discriminant(&other)
            && (w - ow).abs() <= FIT_MM + 1e-9
            && (h - oh).abs() <= FIT_MM + 1e-9
            // enako visoka nalepka z izboklino in brez nje nista isti
            && match (self.label.jar(), other.jar()) {
                (Some(a), Some(b)) => (a.bump_above() - b.bump_above()).abs() <= FIT_MM + 1e-9,
                _ => true,
            }
    }
    /// Ali se dizajn sme natisniti na to polo: prave mere, na potiskane nalepke samo besedilo, samo
    /// besedilo pa ne na navaden list.
    pub fn accepts(&self, t: &Template) -> bool {
        let place = if t.overprint.is_some() { self.die_cut || self.preprinted } else { !self.preprinted };
        place && self.fits(&t.shape)
    }
    /// Ali je to pola, za katero so narejene lege besedila tega dizajna.
    pub fn made_for(&self, t: &Template) -> bool {
        t.overprint.as_ref().is_some_and(|o| !o.sheet.is_empty() && o.sheet == self.id)
    }
    /// Levi zgornji koti rezov po vrsticah (levo zgoraj je prvi).
    pub fn slot_origins(&self, c: &Calibration) -> Vec<(f64, f64)> {
        let c = c.finite();
        (0..self.rows)
            .flat_map(|j| (0..self.cols).map(move |i| (i, j)))
            .take(self.capacity())
            .map(|(i, j)| {
                let (dx, dy) = (c.col(i as usize), c.row(j as usize));
                (c.left + i as f64 * c.pitch_x + dx, c.top + j as f64 * c.pitch_y + dy)
            })
            .collect()
    }
    /// Središča nalepk po vrsticah (levo zgoraj je prva).
    pub fn centres(&self, c: &Calibration) -> Vec<(f64, f64)> {
        let (w, h) = self.label.size();
        self.slot_origins(c).into_iter().map(|(x, y)| (x + w / 2.0, y + h / 2.0)).collect()
    }
    /// Navidezna pola na navadnem listu A4 za obliko, ki se izreže po črti: amfore v ugnezdenih
    /// vrsticah, druge oblike v mreži s 3 mm razmika.
    pub fn auto_for(shape: &Shape) -> SheetDef {
        let label = LabelShape::of(shape);
        let (cols, rows, nominal) = if let Shape::Amphora { width, margin } = shape.sanitized() {
            let g = Amph::new(width, margin);
            let (cols, rows, mut c) = amphora_grid(&g);
            c.left += margin;
            c.top += margin;
            (cols, rows, c)
        } else {
            const GAP: f64 = 3.0;
            const EDGE: f64 = 5.0;
            let (w, h) = label.size();
            let n = |page: f64, size: f64| (((page - 2.0 * EDGE + GAP) / (size + GAP)).floor() as usize).max(1);
            let cols = n(A4_W, w).min(MAX_SLOTS);
            let rows = n(A4_H, h).min(MAX_SLOTS / cols).max(1);
            let first = |page: f64, size: f64, n: usize| (page - (n as f64 * (size + GAP) - GAP)) / 2.0;
            let c = Calibration { left: first(A4_W, w, cols), top: first(A4_H, h, rows), pitch_x: w + GAP, pitch_y: h + GAP, ..Calibration::default() };
            (cols, rows, c)
        };
        SheetDef {
            id: "auto".into(),
            vendor: String::new(),
            code: String::new(),
            name: "Navaden list A4 (izrez po črti)".into(),
            page_w: A4_W,
            page_h: A4_H,
            cols: cols as u32,
            rows: rows as u32,
            label,
            die_cut: false,
            preprinted: false,
            nominal,
            calibrated: None,
        }
    }
    /// Velikost strani v razumnih mejah.
    pub fn page(&self) -> (f64, f64) {
        (num(self.page_w, 10.0, MAX_PAGE_MM, A4_W), num(self.page_h, 10.0, MAX_PAGE_MM, A4_H))
    }
}

/// Mreža amfor na A4: stolpci drug ob drugem, vrstice ugnezdene (spodnji lok ene se prilega
/// zgornjemu loku naslednje). `left`/`top` sta kot strani prve nalepke (z robom).
fn amphora_grid(g: &Amph) -> (usize, usize, Calibration) {
    let margin = 4.0;
    let cols = (((A4_W - 2.0 * margin) / g.page_w).floor() as usize).clamp(1, MAX_SLOTS);
    let pitch_y = g.depth() + 2.5;
    let rows = (((A4_H - 2.0 * margin - g.page_h) / pitch_y).floor() as usize + 1).min(MAX_SLOTS / cols).max(1);
    let left = (A4_W - cols as f64 * g.page_w) / 2.0;
    let top = (A4_H - ((rows - 1) as f64 * pitch_y + g.page_h)) / 2.0;
    (cols, rows, Calibration { left, top, pitch_x: g.page_w, pitch_y, ..Calibration::default() })
}

/// Levi zgornji kot strani vsake amfore na A4.
pub fn amphora_slots(g: &Amph) -> Vec<(f64, f64)> {
    let (cols, rows, c) = amphora_grid(g);
    (0..rows)
        .flat_map(|j| (0..cols).map(move |i| (i, j)))
        .map(|(i, j)| (c.left + i as f64 * c.pitch_x, c.top + j as f64 * c.pitch_y))
        .collect()
}

/// Pola, na kateri se dizajn dejansko natisne: izbrana, če ima nalepke iste vrste, sicer navidezna.
fn effective(t: &Template, sheet: &SheetDef, cal: &Calibration) -> (SheetDef, Calibration) {
    if std::mem::discriminant(&sheet.label) == std::mem::discriminant(&LabelShape::of(&t.shape)) {
        (sheet.clone(), cal.clone())
    } else {
        let auto = SheetDef::auto_for(&t.shape);
        let cal = auto.nominal.clone();
        (auto, cal)
    }
}

/// Koliko nalepk gre na en list.
pub fn capacity(t: &Template, sheet: &SheetDef) -> usize {
    effective(t, sheet, &sheet.nominal).0.capacity()
}

/// Levi zgornji koti (v mm na strani), kamor pride posamezna nalepka; `start` šteje od 0.
pub fn positions(t: &Template, r: &Rendered, sheet: &SheetDef, cal: &Calibration, start: usize, count: usize) -> Vec<(f64, f64)> {
    let (sheet, cal) = effective(t, sheet, cal);
    let all = sheet.centres(&cal).into_iter().map(|(x, y)| (x - r.w / 2.0, y - r.h / 2.0));
    all.skip(start).take(count).collect()
}

/// Kaj je na enem mestu pole.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct SlotContent {
    pub design_id: String,
    pub fields: Fields,
    pub brightness: f64,
}

/// Tisk: pola in vsebina vsakega mesta (`None` = prazno mesto).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(from = "JobFile", into = "JobFile")]
pub struct Job {
    pub sheet_id: String,
    /// vsa mesta vseh strani po vrsti; dolžina = število strani * `per_page`
    pub slots: Vec<Option<SlotContent>>,
    /// mest na eni strani; 0 = še ni določeno (ena stran, tudi starejše datoteke)
    pub per_page: usize,
}

/// Zapis tiska v TOML, ki praznih vrednosti v seznamu ne pozna: različne vsebine so naštete
/// enkrat, `slots` pa za vsako mesto hrani zaporedno številko vsebine (-1 = prazno).
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct JobFile {
    sheet_id: String,
    slots: Vec<i64>,
    #[serde(skip_serializing_if = "is_zero_usize")]
    per_page: usize,
    contents: Vec<SlotContent>,
}

fn is_zero_usize(n: &usize) -> bool {
    *n == 0
}

impl From<Job> for JobFile {
    fn from(j: Job) -> JobFile {
        let mut contents: Vec<SlotContent> = Vec::new();
        let slots = j
            .slots
            .into_iter()
            .map(|s| {
                let Some(s) = s else { return -1 };
                let i = contents.iter().position(|c| *c == s).unwrap_or_else(|| {
                    contents.push(s);
                    contents.len() - 1
                });
                i as i64
            })
            .collect();
        JobFile { sheet_id: j.sheet_id, slots, per_page: j.per_page, contents }
    }
}

impl From<JobFile> for Job {
    fn from(f: JobFile) -> Job {
        let get = |i: i64| usize::try_from(i).ok().and_then(|i| f.contents.get(i)).cloned();
        // nezaupljive vrednosti: največ `MAX_PAGES` strani po `MAX_SLOTS` mest
        let per_page = if f.per_page <= MAX_SLOTS { f.per_page } else { 0 };
        let limit = if per_page == 0 { MAX_SLOTS } else { per_page * MAX_PAGES };
        Job { slots: f.slots.iter().take(limit).map(|i| get(*i)).collect(), sheet_id: f.sheet_id, per_page }
    }
}

impl Job {
    /// Prazen tisk za dano polo.
    pub fn new(sheet: &SheetDef) -> Job {
        Job { sheet_id: sheet.id.clone(), slots: vec![None; sheet.capacity()], per_page: sheet.capacity() }
    }
}

/// Izrisana vsebina enega mesta. Mesta z enakim `key` si delijo isti izris.
#[derive(Clone, Copy)]
pub struct RenderedSlot<'a> {
    pub key: usize,
    pub rendered: &'a Rendered,
}

fn page_open((w, h): (f64, f64)) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">\n"
    )
}

/// Izrez, da preliv ne seže v sosednjo nalepko: največ polovica koraka v vsako smer.
/// Pri eni sami vrstici ali stolpcu korak ne pomeni ničesar, zato takrat ne omejuje.
fn slot_clip(r: &Rendered, sheet: &SheetDef, cal: &Calibration) -> String {
    let limit = |n: u32, pitch: f64| if n > 1 && pitch > 0.0 { pitch } else { f64::INFINITY };
    let (px, py) = (limit(sheet.cols, cal.pitch_x), limit(sheet.rows, cal.pitch_y));
    if r.overprint {
        // obris kupljene nalepke je ocena, zamik pa premakne besedilo: omejuje samo sosednja nalepka
        let side = |size: f64, pitch: f64| if pitch.is_finite() { pitch } else { size * 2.0 };
        let (w, h) = (side(r.w, px), side(r.h, py));
        return format!(r#"<rect x="{:.3}" y="{:.3}" width="{w:.3}" height="{h:.3}"/>"#, (r.w - w) / 2.0, (r.h - h) / 2.0);
    }
    match sheet.label {
        LabelShape::Round { .. } => {
            let rr = (r.w.max(r.h) / 2.0).min(px.min(py) / 2.0);
            format!(r#"<circle cx="{:.3}" cy="{:.3}" r="{rr:.3}"/>"#, r.w / 2.0, r.h / 2.0)
        }
        // vrstice amfor so ugnezdene, zato pravokotnik s polovico koraka ne velja
        LabelShape::Amphora { .. } => format!(r#"<rect width="{:.3}" height="{:.3}"/>"#, r.w, r.h),
        LabelShape::Rect { .. } | LabelShape::Ellipse { .. } | LabelShape::Jar { .. } => {
            let (w, h) = (r.w.min(px), r.h.min(py));
            format!(r#"<rect x="{:.3}" y="{:.3}" width="{w:.3}" height="{h:.3}"/>"#, (r.w - w) / 2.0, (r.h - h) / 2.0)
        }
    }
}

/// Dodatki na strani. Črte veljajo samo za pole, ki niso izrezane.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct PageStyle {
    /// tanka črta za rezanje okrog nalepke
    pub cut_lines: bool,
    /// obrezne oznake ob vogalih nalepke
    pub crop_marks: bool,
    /// zrcalna slika (za folije in prenosni papir); predogled z robovi ni zrcaljen
    pub mirror: bool,
    /// največji preliv pri tisku (mm) okrog linije reza; `None` = kot v dizajnu. Nastavitev velja za
    /// tiskalnik in polo, zato se z videzom strani ne shrani.
    #[serde(skip)]
    pub bleed: Option<f64>,
}

impl Default for PageStyle {
    fn default() -> Self {
        PageStyle { cut_lines: true, crop_marks: false, mirror: false, bleed: None }
    }
}

const MARK_OFFSET_MM: f64 = 0.4;
const MARK_MM: f64 = 2.5;

/// Obrezne oznake okrog pravokotnika nalepke (x, y, w, h) na mestu (col, row) mreže. Oznaka se
/// skrajša, da ne seže v sosednjo nalepko; pri ugnezdenih amforah mreže ni, zato jih ni.
fn crop_marks(out: &mut String, sheet: &SheetDef, cal: &Calibration, (col, row): (u32, u32), (x, y, w, h): (f64, f64, f64, f64)) {
    if matches!(sheet.label, LabelShape::Amphora { .. }) {
        return;
    }
    let length = |neighbour: bool, gap: f64| {
        let room = if neighbour { gap - MARK_OFFSET_MM } else { MARK_MM };
        room.min(MARK_MM)
    };
    let (gap_x, gap_y) = (cal.pitch_x - w, cal.pitch_y - h);
    let sides = [
        (-1.0, x, length(col > 0, gap_x)),
        (1.0, x + w, length(col + 1 < sheet.cols, gap_x)),
    ];
    let ends = [
        (-1.0, y, length(row > 0, gap_y)),
        (1.0, y + h, length(row + 1 < sheet.rows, gap_y)),
    ];
    let mut d = String::new();
    for (dx, cx, lx) in sides {
        for (dy, cy, ly) in ends {
            if lx > 0.0 {
                let _ = write!(d, "M{:.3},{cy:.3} h{:.3} ", cx + dx * MARK_OFFSET_MM, dx * lx);
            }
            if ly > 0.0 {
                let _ = write!(d, "M{cx:.3},{:.3} v{:.3} ", cy + dy * MARK_OFFSET_MM, dy * ly);
            }
        }
    }
    if !d.is_empty() {
        let _ = writeln!(out, r##"<path class="obrez" d="{}" fill="none" stroke="#000000" stroke-width="0.1"/>"##, d.trim_end());
    }
}

/// Stran z različnimi nalepkami: `job_slots[i]` je vsebina mesta `i`, `None` = prazno.
/// Vsak različen izris mora imeti svoj `key` in biti narejen s svojo `Options::id_prefix`.
/// `guides`: bela stran in robovi vseh mest (samo za predogled na zaslonu, ne za tisk).
pub fn compose_svg(job_slots: &[Option<RenderedSlot>], sheet: &SheetDef, cal: &Calibration, guides: bool) -> String {
    compose_styled(job_slots, sheet, cal, guides, &PageStyle::default())
}

/// Kot `compose_svg`, z izbranimi dodatki.
pub fn compose_styled(
    job_slots: &[Option<RenderedSlot>],
    sheet: &SheetDef,
    cal: &Calibration,
    guides: bool,
    style: &PageStyle,
) -> String {
    let cal = cal.finite();
    let page = sheet.page();
    let mut s = page_open(page);
    let mirrored = style.mirror && !guides;
    let mut marks = String::new();
    let mut defined: Vec<usize> = Vec::new();
    for slot in job_slots.iter().take(sheet.capacity()).flatten() {
        if defined.contains(&slot.key) {
            continue;
        }
        defined.push(slot.key);
        let (k, r) = (slot.key, slot.rendered);
        // omejitev preliva: dotisk besedila preliva nima, pri dovolj velikem pa ni kaj rezati
        let limit = style.bleed.filter(|b| !r.overprint && b.is_finite() && *b < r.bleed() - 1e-9);
        let (clip, body) = match limit {
            Some(b) => (
                format!(r#"<clipPath id="pola-preliv-{k}"><path d="{}"/></clipPath>"#, r.grown_cut(b)),
                Cow::Owned(format!(r#"<g clip-path="url(#pola-preliv-{k})">{}</g>"#, r.body)),
            ),
            None => (String::new(), Cow::Borrowed(r.body.as_str())),
        };
        let _ = writeln!(
            s,
            r#"<defs>{clip}<clipPath id="pola-rez-{k}">{}</clipPath><g id="pola-nalepka-{k}" clip-path="url(#pola-rez-{k})">{body}</g></defs>"#,
            slot_clip(r, sheet, &cal)
        );
    }
    if guides {
        let _ = writeln!(s, r##"<rect width="{}" height="{}" fill="#FFFFFF"/>"##, page.0, page.1);
        let d = sheet.label.outline();
        let (w, h) = sheet.label.size();
        let under = placeholder(&d, w, h, sheet.label.jar().map_or(0.0, |g| g.bump_above()));
        for (i, (x, y)) in sheet.slot_origins(&cal).into_iter().enumerate() {
            let overprint = job_slots.get(i).and_then(Option::as_ref).is_some_and(|r| r.rendered.overprint);
            let _ = if sheet.preprinted || overprint {
                writeln!(s, r##"<g transform="translate({x:.3},{y:.3})">{under}</g>"##)
            } else {
                writeln!(s, r##"<path transform="translate({x:.3},{y:.3})" d="{d}" fill="#F3F3F3" stroke="#BBBBBB" stroke-width="0.25"/>"##)
            };
        }
    }
    if mirrored {
        let _ = writeln!(s, r#"<g transform="matrix(-1 0 0 1 {} 0)">"#, page.0);
    }
    let cols = sheet.cols.max(1);
    let (w, h) = sheet.label.size();
    for (i, ((cx, cy), slot)) in sheet.centres(&cal).into_iter().zip(job_slots).enumerate() {
        let Some(RenderedSlot { key, rendered: r }) = slot else { continue };
        let (x, y) = (cx - r.w / 2.0, cy - r.h / 2.0);
        let _ = writeln!(s, r##"<use xlink:href="#pola-nalepka-{key}" x="{x:.3}" y="{y:.3}"/>"##);
        if r.overprint {
            continue;
        }
        if !sheet.die_cut && style.crop_marks {
            let place = (i as u32 % cols, i as u32 / cols);
            crop_marks(&mut marks, sheet, &cal, place, (cx - w / 2.0, cy - h / 2.0, w, h));
        }
        if !sheet.die_cut && style.cut_lines {
            // tanka črta za rezanje
            let _ = writeln!(s, r##"<path transform="translate({x:.3},{y:.3})" d="{}" fill="none" stroke="#777777" stroke-width="0.1"/>"##, r.cut);
        }
    }
    // oznake pridejo čez vse nalepke, da jih preliv ne prekrije
    s.push_str(&marks);
    if mirrored {
        s.push_str("</g>\n");
    }
    s.push_str("</svg>\n");
    s
}

/// Stran z isto nalepko na zaporednih mestih.
pub fn sheet_svg(t: &Template, r: &Rendered, sheet: &SheetDef, cal: &Calibration, start: usize, count: usize, guides: bool) -> String {
    let (sheet, cal) = effective(t, sheet, cal);
    let end = start.saturating_add(count);
    let slots: Vec<Option<RenderedSlot>> =
        (0..sheet.capacity()).map(|i| (i >= start && i < end).then_some(RenderedSlot { key: 0, rendered: r })).collect();
    compose_svg(&slots, &sheet, &cal, guides)
}

fn label(txt: &str, x: f64, y: f64, size: f64, anchor_middle: bool) -> String {
    tinted(txt, x, y, size, anchor_middle, "#000000")
}

fn tinted(txt: &str, x: f64, y: f64, size: f64, anchor_middle: bool, color: &str) -> String {
    let run = [Run { text: txt.into(), family: "barlow".into(), weight: 500, italic: false, size, tracking: 0.0, color: color.into(), xscale: 1.0 }];
    let w = text::width(&run);
    let cx = if anchor_middle { x } else { x + w / 2.0 };
    // bela obroba: napis ostane berljiv tudi čez obris nalepke
    let halo = Outline { color: "#FFFFFF", width: 0.6 };
    text::place(&run, w, |d| (cx + d, y, 0.0), Some(&halo))
}

/// Napis na sredini, po potrebi pomanjšan na `max` mm.
fn fitted(txt: &str, x: f64, y: f64, size: f64, max: f64) -> String {
    let run = [Run { text: txt.into(), family: "barlow".into(), weight: 500, italic: false, size, tracking: 0.0, color: "#000000".into(), xscale: 1.0 }];
    let w = text::width(&run);
    label(txt, x, y, if w > max { size * max / w } else { size }, true)
}

const FOOTER_MM: f64 = 2.2;

/// Noga testne strani, po vrsticah od zgoraj: mere, navodilo in sedanji popravki.
fn footer_lines(sheet: &SheetDef, cal: &Calibration) -> Vec<String> {
    let f = |v: f64| format!("{v:.2}").replace('.', ",");
    let list = |values: &[f64], name: &dyn Fn(usize) -> String, words: [&str; 2]| {
        let some: Vec<String> =
            values.iter().enumerate().filter(|(_, v)| **v != 0.0).map(|(i, v)| format!("{} ({})", name(i), correction_text(*v, words))).collect();
        some.join(", ")
    };
    let cal = cal.fitted(sheet);
    let mut lines = vec![
        format!("{}: levo {} / zgoraj {} / korak {} × {} mm.", sheet.name, f(cal.left), f(cal.top), f(cal.pitch_x), f(cal.pitch_y)),
        "Natisni 100 %, položi na polo in poglej proti svetlobi. Odčitaj, kje je rob nalepke: modra lestvica za stolpec, rdeča za vrstico.".into(),
    ];
    if !cal.col_dx.is_empty() {
        lines.push(format!("Popravki stolpcev (mm): {}.", list(&cal.col_dx, &|i| (i + 1).to_string(), ["levo", "desno"])));
    }
    if !cal.row_dy.is_empty() {
        lines.push(format!("Popravki vrstic (mm): {}.", list(&cal.row_dy, &row_name, ["gor", "dol"])));
    }
    if lines.len() == 2 {
        lines.push("Popravkov po stolpcih in vrsticah ni.".into());
    }
    lines
}

/// Levi rob reza na polovici višine (od leve stranice okvirja nalepke): pri amfori in nalepki za
/// kozarec je stranica poševna.
fn left_edge(shape: &LabelShape) -> f64 {
    if let Some(g) = shape.jar() {
        return g.left_at(g.page_h / 2.0 - g.cy);
    }
    let LabelShape::Amphora { width } = *shape else { return 0.0 };
    let g = Amph::new(width, 0.0);
    let ((x1, y1), (x2, y2)) = (g.pt(g.r_out, -g.half), g.pt(g.r_in, -g.half));
    x1 + (x2 - x1) * ((g.page_h / 2.0 - y1) / (y2 - y1)).clamp(0.0, 1.0)
}

/// Testna stran za poravnavo: rob vsake nalepke,
/// križec v središču, rdeča lestvica v mm na zgornjem robu, modra na levem, črta 100 mm za merilo.
/// Ob modri je številka stolpca, ob rdeči črka vrstice. Pri majhnih nalepkah je modra samo v prvi in
/// zadnji vrstici, rdeča pa v prvem in zadnjem stolpcu, tako da ima vsak stolpec in vrstica svojo.
/// Lestvica pove, za koliko je TISK zamaknjen: če je pravi rob nalepke levo od natisnjenega, je tisk
/// preveč desno, zato je + na levi oziroma zgornji strani ničle.
pub fn test_page_svg(sheet: &SheetDef, cal: &Calibration) -> String {
    let cal = &cal.finite();
    let (pw, ph) = sheet.page();
    let mut s = page_open((pw, ph));
    let _ = writeln!(s, r#"<rect width="{pw}" height="{ph}" fill="white"/>"#);
    let (w, h) = sheet.label.size();
    let outline = sheet.label.outline();
    let small = w.min(h);
    // pol dolžine lestvice v mm
    let n = ((small / 3.0).floor() as i32).clamp(1, 5);
    let everywhere = small >= 30.0;
    let cross = 3f64.min(small / 4.0);
    let side = left_edge(&sheet.label);
    // sredina zgornjega roba nalepke za kozarec je nižje od vogalov
    let lower = sheet.label.jar().map_or(0.0, |g| g.top_at_axis());
    let name_size = (small / 6.0).clamp(1.8, 4.5);
    for (i, (left, top)) in sheet.slot_origins(cal).into_iter().enumerate() {
        let (x, y) = (left + w / 2.0, top + h / 2.0);
        let (col, row) = (i as u32 % sheet.cols, i as u32 / sheet.cols);
        let red = everywhere || col == 0 || col + 1 == sheet.cols;
        let blue = everywhere || row == 0 || row + 1 == sheet.rows;
        let (edge, rim) = (left + side, top + lower);
        let _ = writeln!(s, r##"<path transform="translate({left:.3},{top:.3})" d="{outline}" fill="none" stroke="#000" stroke-width="0.2"/>"##);
        let _ = writeln!(s, r##"<path d="M{:.2},{y:.2} H{:.2} M{x:.2},{:.2} V{:.2}" stroke="#000" stroke-width="0.2"/>"##, x - cross, x + cross, y - cross, y + cross);
        for k in -n..=n {
            let half = if k % n == 0 { 2.2 } else { 1.2 };
            let kk = k as f64;
            if red {
                // vodoravne črtice okrog zgornjega roba nalepke
                let _ = writeln!(s, r##"<path d="M{:.2},{:.2} H{:.2}" stroke="#c00" stroke-width="0.15"/>"##, x - half, rim + kk, x + half);
            }
            if blue {
                // navpične črtice okrog levega roba nalepke
                let _ = writeln!(s, r##"<path d="M{:.2},{:.2} V{:.2}" stroke="#00c" stroke-width="0.15"/>"##, edge + kk, y - half, y + half);
            }
        }
        for (k, t) in [(-n, format!("+{n}")), (0, "0".into()), (n, format!("-{n}"))] {
            if red {
                s.push_str(&label(&t, x + 3.2, rim + k as f64 + 0.6, 1.9, false));
            }
            if blue {
                s.push_str(&label(&t, edge + k as f64, y + 4.2, 1.9, true));
            }
        }
        if blue {
            let name = (col + 1).to_string();
            let text = tinted(&name, edge + f64::from(n) + 0.4, y - 0.7, name_size, false, "#0000cc");
            let _ = writeln!(s, r#"<g class="stolpec" aria-label="{name}">{text}</g>"#);
        }
        if red {
            let name = row_name(row as usize);
            let text = tinted(&name, x - 2.6 - name_size * 0.35, rim + 0.6 + name_size * 0.7, name_size, true, "#cc0000");
            let _ = writeln!(s, r#"<g class="vrstica" aria-label="{name}">{text}</g>"#);
        }
    }
    // merilna črta: 100 mm, na ožjih listih krajša
    let len = if pw >= 120.0 { 100.0 } else if pw >= 60.0 { 50.0 } else { 5.0 };
    let (mid, a, b) = (pw / 2.0, pw / 2.0 - len / 2.0, pw / 2.0 + len / 2.0);
    let _ = writeln!(s, r##"<path d="M{a},8 H{b} M{a},6 V10 M{b},6 V10 M{mid},7 V9" stroke="#000" stroke-width="0.3"/>"##);
    s.push_str(&fitted(&format!("ta črta mora meriti točno {len} mm (sicer tiskalnik pomanjšuje)"), mid, 5.0, 2.8, pw - 10.0_f64.min(pw / 2.0)));
    let lines = footer_lines(sheet, cal);
    for (i, line) in lines.iter().enumerate() {
        let y = ph - 5.0 - 3.5 * (lines.len() - 1 - i) as f64;
        s.push_str(&fitted(line, mid, y, FOOTER_MM, pw - 10.0_f64.min(pw / 2.0)));
    }
    s.push_str("</svg>\n");
    s
}

/// Dolžina kotnih črtic na strani z okvirji (mm).
const TICK_MM: f64 = 3.0;

/// Stran z okvirji za predtiskane pole: na vogalih vsake nalepke kratki črtici, okrog besedila pa
/// okvir (`area` v merah nalepke, premaknjen za `offset`). Drugega na strani namenoma ni.
pub fn tick_page_svg(sheet: &SheetDef, cal: &Calibration, area: Option<(f64, f64, f64, f64)>, offset: (f64, f64)) -> String {
    let (w, h) = sheet.label.size();
    let (x0, y0, x1, y1) = area.unwrap_or((w * 0.1, h * 0.1, w * 0.9, h * 0.9));
    let tick = TICK_MM.min(w / 4.0).min(h / 4.0);
    let mut s = page_open(sheet.page());
    for (left, top) in sheet.slot_origins(cal) {
        let mut d = String::new();
        for (x, dx) in [(left, tick), (left + w, -tick)] {
            for (y, dy) in [(top, tick), (top + h, -tick)] {
                let _ = write!(d, "M{:.3},{y:.3} H{x:.3} V{:.3} ", x + dx, y + dy);
            }
        }
        let _ = writeln!(s, r##"<path class="vogali" d="{}" fill="none" stroke="#000000" stroke-width="0.2"/>"##, d.trim_end());
        let frame = rect_path(left + (x0 + x1) / 2.0 + offset.0, top + (y0 + y1) / 2.0 + offset.1, (x1 - x0) / 2.0, (y1 - y0) / 2.0, 0.0);
        let _ = writeln!(s, r##"<path class="okvir" d="{frame}" fill="none" stroke="#000000" stroke-width="0.2"/>"##);
    }
    s.push_str("</svg>\n");
    s
}

// ---------- čarovnik za kalibracijo ----------

/// Največje odstopanje merila, ki ga še verjamemo (tiskalnik sicer ne tiska v 100 %).
const MAX_SCALE_ERROR: f64 = 0.05;

/// Ena os: za zahtevana položaja `p` je tiskalnik natisnil `a`, želimo pa `t`. Tiskalnik je
/// linearen (`a = k * p + o`). Vrne `(prvi položaj, merilo)` za nov zahtevek.
fn solve_axis(p: [f64; 2], a: [f64; 2], t: [f64; 2]) -> Result<[f64; 2], String> {
    const BAD: &str = "Meritve niso smiselne. Preveri, ali si meril v milimetrih in ali je tisk v velikosti 100 %.";
    if a.iter().any(|v| !v.is_finite()) {
        return Err(BAD.into());
    }
    let k = if (p[1] - p[0]).abs() < 1e-6 { 1.0 } else { (a[1] - a[0]) / (p[1] - p[0]) };
    // ena sama nalepka v tej smeri: odmik iz povprečja obeh meritev
    let o = if (p[1] - p[0]).abs() < 1e-6 { (a[0] + a[1]) / 2.0 - p[0] } else { a[0] - k * p[0] };
    if !k.is_finite() || (k - 1.0).abs() > MAX_SCALE_ERROR || o.abs() > 30.0 {
        return Err(BAD.into());
    }
    Ok([(t[0] - o) / k, (t[1] - o) / k])
}

/// Središči prve (levo zgoraj) in zadnje (desno spodaj) nalepke pri dani kalibraciji.
fn corner_centres(sheet: &SheetDef, c: &Calibration) -> [(f64, f64); 2] {
    let (w, h) = sheet.label.size();
    let (i, j) = (sheet.cols.max(1) - 1, sheet.rows.max(1) - 1);
    let first = (c.left + c.col(0) + w / 2.0, c.top + c.row(0) + h / 2.0);
    let last = (
        c.left + f64::from(i) * c.pitch_x + c.col(i as usize) + w / 2.0,
        c.top + f64::from(j) * c.pitch_y + c.row(j as usize) + h / 2.0,
    );
    [first, last]
}

fn solve(sheet: &SheetDef, printed: &Calibration, measured: [(f64, f64); 2]) -> Result<Calibration, String> {
    let p = corner_centres(sheet, printed);
    let t = corner_centres(sheet, &sheet.nominal);
    let x = solve_axis([p[0].0, p[1].0], [measured[0].0, measured[1].0], [t[0].0, t[1].0])?;
    let y = solve_axis([p[0].1, p[1].1], [measured[0].1, measured[1].1], [t[0].1, t[1].1])?;
    // popravki po stolpcih in vrsticah ostanejo, zato jih mreža ne sme šteti še enkrat
    let (i, j) = (sheet.cols.max(1) as usize - 1, sheet.rows.max(1) as usize - 1);
    let x = [x[0] - printed.col(0), x[1] - printed.col(i)];
    let y = [y[0] - printed.row(0), y[1] - printed.row(j)];
    let (w, h) = sheet.label.size();
    let round = |v: f64| (v * 100.0).round() / 100.0;
    let pitch = |n: u32, v: [f64; 2], old: f64| if n > 1 { round((v[1] - v[0]) / f64::from(n - 1)) } else { old };
    Ok(Calibration {
        left: round(x[0] - w / 2.0),
        top: round(y[0] - h / 2.0),
        pitch_x: pitch(sheet.cols, x, printed.pitch_x),
        pitch_y: pitch(sheet.rows, y, printed.pitch_y),
        ..printed.clone()
    })
}

/// Nova kalibracija iz izmerjenih središč prve in zadnje nalepke (mm od levega in zgornjega roba
/// papirja) na testni strani, natisnjeni s kalibracijo `printed`.
pub fn wizard_from_centres(
    sheet: &SheetDef,
    printed: &Calibration,
    first: (f64, f64),
    last: (f64, f64),
) -> Result<Calibration, String> {
    solve(sheet, printed, [first, last])
}

/// Nova kalibracija iz napak v štirih vogalih (levo zgoraj, desno zgoraj, levo spodaj, desno
/// spodaj): za koliko mm je natis preveč desno (x) in prenizko (y) glede na nalepko.
pub fn wizard_from_errors(sheet: &SheetDef, printed: &Calibration, e: [(f64, f64); 4]) -> Result<Calibration, String> {
    let t = corner_centres(sheet, &sheet.nominal);
    let mean = |a: f64, b: f64| (a + b) / 2.0;
    let first = (t[0].0 + mean(e[0].0, e[2].0), t[0].1 + mean(e[0].1, e[1].1));
    let last = (t[1].0 + mean(e[1].0, e[3].0), t[1].1 + mean(e[2].1, e[3].1));
    solve(sheet, printed, [first, last])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l7104() -> SheetDef {
        builtin_sheets().into_iter().find(|s| s.id == "L7104REV").unwrap()
    }

    #[test]
    fn nominal_centres() {
        let s = l7104();
        let c = s.centres(&s.nominal);
        assert_eq!(c.len(), 12);
        for j in 0..4 {
            for i in 0..3 {
                let (x, y) = c[j * 3 + i];
                assert!((x - (8.0 + 30.0 + i as f64 * 67.0)).abs() < 1e-9);
                assert!((y - (18.0 + 30.0 + j as f64 * 67.0)).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn calibrated_centres_match_measured_sheet() {
        // levi zgornji kot nalepke s 3 mm preliva = središče - 33
        let s = l7104();
        let cal = s.default_calibration();
        assert_eq!(cal, Calibration { left: 8.38, top: 18.24, pitch_x: 66.90, pitch_y: 66.69, ..Calibration::default() });
        let c = s.centres(&cal);
        let expect = [(5.38, 15.24), (72.28, 15.24), (139.18, 15.24), (5.38, 81.93), (139.18, 215.31)];
        for (idx, (ex, ey)) in [0usize, 1, 2, 3, 11].into_iter().zip(expect) {
            assert!((c[idx].0 - 33.0 - ex).abs() < 0.006, "x {idx}");
            assert!((c[idx].1 - 33.0 - ey).abs() < 0.006, "y {idx}");
        }
    }

    #[test]
    fn builtin_sheets_fit_on_their_page_and_ids_are_unique() {
        let all = builtin_sheets();
        assert_eq!(all.len(), 96);
        assert_eq!(all[0].id, "L7104REV", "privzeta pola ostane prva");
        let ids: std::collections::BTreeSet<_> = all.iter().map(|s| s.id.to_lowercase()).collect();
        assert_eq!(ids.len(), all.len());
        for s in &all {
            let (w, h) = s.label.size();
            assert_eq!((s.page_w, s.page_h), (A4_W, A4_H), "{}", s.id);
            for cal in [s.nominal.clone(), s.default_calibration()] {
                let slots = s.slot_origins(&cal);
                assert_eq!(slots.len(), (s.cols * s.rows) as usize, "{}", s.id);
                for (x, y) in slots {
                    assert!(x >= 0.0 && x + w <= s.page_w + 1e-9 && y >= 0.0 && y + h <= s.page_h + 1e-9, "{}: {x} {y}", s.id);
                }
                // nalepke se ne prekrivajo
                assert!(s.cols == 1 || cal.pitch_x >= w - 1e-9, "{}", s.id);
                assert!(s.rows == 1 || cal.pitch_y >= h - 1e-9, "{}", s.id);
            }
        }
    }

    #[test]
    fn test_page_footer_fits_on_page() {
        for s in builtin_sheets() {
            for line in footer_lines(&s, &s.default_calibration()) {
                let run = [Run { text: line.clone(), family: "barlow".into(), weight: 500, italic: false, size: FOOTER_MM, tracking: 0.0, color: "#000000".into(), xscale: 1.0 }];
                assert!(text::width(&run) <= A4_W - 10.0, "predolga vrstica: {line}");
            }
        }
    }

    #[test]
    fn amphora_slots_fit_and_do_not_collide() {
        let g = Amph::new(78.0, 1.0);
        let slots = amphora_slots(&g);
        assert_eq!(slots.len(), 12);
        for (x, y) in &slots {
            assert!(*x >= 3.0 && x + g.page_w <= A4_W - 3.0);
            assert!(*y >= 3.0 && y + g.page_h <= A4_H - 3.0);
        }
        // navpični korak mora pustiti vsaj 1 mm med spodnjim vogalom ene in zgornjim lokom naslednje
        let pitch = slots[2].1 - slots[0].1;
        let xc = g.r_in * g.half.sin();
        let worst = (g.r_out * g.r_out - xc * xc).sqrt() - (g.r_in * g.r_in - xc * xc).sqrt();
        assert!(pitch - worst >= 1.0, "razmik {}", pitch - worst);
    }
}
