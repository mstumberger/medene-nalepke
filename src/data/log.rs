//! Dnevnik tiska in izvoza: `dnevnik.toml` v mapi s podatki; ko je poln, se preimenuje v
//! `dnevnik-star.toml` (prejšnji star se zavrže).
use crate::config::{read_limited, write_atomic};
use crate::model::Date;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

pub const LOG_FILE: &str = "dnevnik.toml";
pub const OLD_FILE: &str = "dnevnik-star.toml";
/// Največ zapisov v eni datoteki.
pub const MAX_ENTRIES: usize = 1000;
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
/// Vrstic (različnih vsebin) v enem zapisu.
pub const MAX_ROWS: usize = 100;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Row {
    pub design: String,
    pub kind: String,
    pub quantity: String,
    pub lot: String,
    pub best_before: String,
    /// število natisnjenih nalepk (z vsemi kopijami)
    pub count: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Entry {
    /// "2026-12-23 14:05"
    pub time: String,
    /// "tisk", "PDF", "PNG" ali "SVG"
    pub output: String,
    /// tiskalnik ali ime datoteke
    pub target: String,
    pub sheet: String,
    pub row: Vec<Row>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct File {
    entry: Vec<Entry>,
}

/// Zadnja nedelja v marcu ali oktobru (oba imata 31 dni), kot dnevi od 1. 1. 1970.
fn last_sunday(year: i32, month: u32) -> i64 {
    // dnevi do 31. v mesecu (algoritem H. Hinnanta, mesec marec = 0)
    let y = i64::from(year);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (i64::from(month) - 3) + 2) / 5 + 30;
    let day = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    // 1. 1. 1970 je bil četrtek
    day - (day + 4).rem_euclid(7)
}

/// Slovenski krajevni čas (CET, poleti CEST po pravilu EU) za sekunde od 1. 1. 1970 UTC.
pub fn local_time(secs: i64) -> String {
    let year = Date::from_days(secs.div_euclid(86_400)).year;
    let change = |month| last_sunday(year, month) * 86_400 + 3600;
    let offset = if (change(3)..change(10)).contains(&secs) { 7200 } else { 3600 };
    let t = secs + offset;
    let d = Date::from_days(t.div_euclid(86_400));
    let s = t.rem_euclid(86_400);
    format!("{:04}-{:02}-{:02} {:02}:{:02}", d.year, d.month, d.day, s / 3600, s % 3600 / 60)
}

pub fn now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    local_time(secs)
}

fn read(path: &Path) -> Result<Vec<Entry>, ()> {
    match read_limited(path, MAX_FILE_BYTES) {
        Ok(b) => String::from_utf8(b).ok().and_then(|s| toml::from_str::<File>(&s).ok()).map(|f| f.entry).ok_or(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(_) => Err(()),
    }
}

/// Doda zapis. Pokvarjen dnevnik se preimenuje in ohrani.
pub fn append(dir: &Path, mut entry: Entry) -> Result<(), String> {
    const FAIL: &str = "Zapisa v dnevnik tiska ni bilo mogoče shraniti.";
    entry.row.truncate(MAX_ROWS);
    let path = dir.join(LOG_FILE);
    let mut entries = match read(&path) {
        Ok(e) => e,
        Err(()) => {
            let mut n = 1;
            while dir.join(format!("{LOG_FILE}.pokvarjen-{n}")).exists() {
                n += 1;
            }
            fs::rename(&path, dir.join(format!("{LOG_FILE}.pokvarjen-{n}"))).map_err(|_| FAIL)?;
            Vec::new()
        }
    };
    if entries.len() >= MAX_ENTRIES {
        fs::rename(&path, dir.join(OLD_FILE)).map_err(|_| FAIL)?;
        entries.clear();
    }
    entries.push(entry);
    let text = toml::to_string(&File { entry: entries }).map_err(|_| FAIL)?;
    write_atomic(&path, text.as_bytes()).map_err(|_| FAIL.into())
}

/// Vsi zapisi, najnovejši prvi.
pub fn load(dir: &Path) -> Vec<Entry> {
    let mut all = read(&dir.join(OLD_FILE)).unwrap_or_default();
    all.extend(read(&dir.join(LOG_FILE)).unwrap_or_default());
    all.reverse();
    all
}

/// Zapisi, v katerih so vse iskane besede (brez razlike med velikimi in malimi črkami).
pub fn search<'a>(entries: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let query = query.to_lowercase();
    entries
        .iter()
        .filter(|e| {
            let mut all = format!("{} {} {} {}", e.time, e.output, e.target, e.sheet);
            for r in &e.row {
                all.push_str(&format!(" {} {} {} {} {}", r.design, r.kind, r.quantity, r.lot, r.best_before));
            }
            let all = all.to_lowercase();
            query.split_whitespace().all(|w| all.contains(w))
        })
        .collect()
}

/// Celica za CSV. VARNOST: besedilo, ki bi ga preglednica vzela za formulo, dobi opuščaj.
fn cell(s: &str) -> String {
    let s = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.to_string() };
    if s.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

/// CSV s podpičji in oznako BOM (tako ga slovenski Excel odpre s šumniki).
pub fn to_csv(entries: &[&Entry]) -> String {
    let mut out = String::from("\u{feff}Čas;Izhod;Tiskalnik ali datoteka;Pola;Dizajn;Vrsta;Količina;Lot;Uporabno do;Nalepk\r\n");
    let empty = [Row::default()];
    for e in entries {
        let rows: &[Row] = if e.row.is_empty() { &empty } else { &e.row };
        for r in rows {
            let count = r.count.to_string();
            let cells = [&e.time, &e.output, &e.target, &e.sheet, &r.design, &r.kind, &r.quantity, &r.lot, &r.best_before, &count];
            out.push_str(&cells.map(|c| cell(c)).join(";"));
            out.push_str("\r\n");
        }
    }
    out
}
