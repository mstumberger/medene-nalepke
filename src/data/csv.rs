//! Uvoz CSV (ena vrstica = ena nalepka). Vsebina je nezaupljiva: omejena velikost, celice so
//! samo besedilo (nobene formule se ne izračunajo), napačne vrstice se javijo in preskočijo.

/// Znaki Windows-1250 od 0x80 do 0xFF.
const CP1250: &str = "\u{20AC}\u{FFFD}\u{201A}\u{FFFD}\u{201E}\u{2026}\u{2020}\u{2021}\u{FFFD}\u{2030}\u{0160}\u{2039}\u{015A}\u{0164}\u{017D}\u{0179}\u{FFFD}\u{2018}\u{2019}\u{201C}\u{201D}\u{2022}\u{2013}\u{2014}\u{FFFD}\u{2122}\u{0161}\u{203A}\u{015B}\u{0165}\u{017E}\u{017A}\u{00A0}\u{02C7}\u{02D8}\u{0141}\u{00A4}\u{0104}\u{00A6}\u{00A7}\u{00A8}\u{00A9}\u{015E}\u{00AB}\u{00AC}\u{00AD}\u{00AE}\u{017B}\u{00B0}\u{00B1}\u{02DB}\u{0142}\u{00B4}\u{00B5}\u{00B6}\u{00B7}\u{00B8}\u{0105}\u{015F}\u{00BB}\u{013D}\u{02DD}\u{013E}\u{017C}\u{0154}\u{00C1}\u{00C2}\u{0102}\u{00C4}\u{0139}\u{0106}\u{00C7}\u{010C}\u{00C9}\u{0118}\u{00CB}\u{011A}\u{00CD}\u{00CE}\u{010E}\u{0110}\u{0143}\u{0147}\u{00D3}\u{00D4}\u{0150}\u{00D6}\u{00D7}\u{0158}\u{016E}\u{00DA}\u{0170}\u{00DC}\u{00DD}\u{0162}\u{00DF}\u{0155}\u{00E1}\u{00E2}\u{0103}\u{00E4}\u{013A}\u{0107}\u{00E7}\u{010D}\u{00E9}\u{0119}\u{00EB}\u{011B}\u{00ED}\u{00EE}\u{010F}\u{0111}\u{0144}\u{0148}\u{00F3}\u{00F4}\u{0151}\u{00F6}\u{00F7}\u{0159}\u{016F}\u{00FA}\u{0171}\u{00FC}\u{00FD}\u{0163}\u{02D9}";
use crate::model::{english_for, Date, Fields, Precision};

pub const MAX_BYTES: u64 = 1024 * 1024;
pub const MAX_ROWS: usize = 2000;
pub const MAX_COLUMNS: usize = 40;
pub const MAX_CELL_CHARS: usize = 500;
/// Največ nalepk iz ene vrstice in iz cele datoteke.
pub const MAX_COUNT: usize = 500;
pub const MAX_LABELS: usize = 5000;

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub header: Vec<String>,
    /// (številka vrstice v datoteki, celice)
    pub rows: Vec<(usize, Vec<String>)>,
}

/// Kam gre stolpec.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Kind,
    Subtitle,
    Quantity,
    BestBefore,
    Lot,
    Country,
    PackerName,
    PackerAddress,
    PackerPhone,
    Count,
}

impl Target {
    pub const ALL: [Target; 10] = [
        Target::Kind,
        Target::Subtitle,
        Target::Quantity,
        Target::BestBefore,
        Target::Lot,
        Target::Country,
        Target::PackerName,
        Target::PackerAddress,
        Target::PackerPhone,
        Target::Count,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Target::Kind => "Vrsta medu",
            Target::Subtitle => "Angleški podnaslov",
            Target::Quantity => "Neto količina",
            Target::BestBefore => "Uporabno najmanj do",
            Target::Lot => "Lot",
            Target::Country => "Država porekla",
            Target::PackerName => "Polnilec - ime",
            Target::PackerAddress => "Polnilec - naslov",
            Target::PackerPhone => "Polnilec - telefon",
            Target::Count => "Število nalepk",
        }
    }

    fn aliases(self) -> &'static [&'static str] {
        match self {
            Target::Kind => &["vrsta", "vrsta medu", "med", "kind"],
            Target::Subtitle => &["podnaslov", "angleški podnaslov", "subtitle"],
            Target::Quantity => &["količina", "kolicina", "neto količina", "quantity"],
            Target::BestBefore => &["rok", "uporabno do", "uporabno najmanj do", "best before"],
            Target::Lot => &["lot", "serija"],
            Target::Country => &["država", "drzava", "država porekla", "country"],
            Target::PackerName => &["ime", "polnilec", "ime polnilca"],
            Target::PackerAddress => &["naslov", "naslov polnilca"],
            Target::PackerPhone => &["telefon"],
            Target::Count => &["count", "število", "stevilo", "kosov", "število nalepk"],
        }
    }
}

/// Za vsak cilj stolpec (ali nič).
pub type Mapping = Vec<(Target, usize)>;

/// Stolpci, katerih naslov se ujema z znanim imenom.
pub fn guess_mapping(header: &[String]) -> Mapping {
    Target::ALL
        .iter()
        .filter_map(|&t| {
            let at = header.iter().position(|h| t.aliases().contains(&h.trim().to_lowercase().as_str()))?;
            Some((t, at))
        })
        .collect()
}

/// UTF-8 (z oznako BOM ali brez), sicer Windows-1250.
pub fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => {
            let high: Vec<char> = CP1250.chars().collect();
            bytes.iter().map(|&b| if b < 0x80 { b as char } else { high[usize::from(b - 0x80)] }).collect()
        }
    }
}

/// Ločilo je tisto, ki ga je v prvi vrstici (zunaj narekovajev) več.
fn delimiter(text: &str) -> char {
    let (mut quoted, mut commas, mut semicolons) = (false, 0, 0);
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => commas += 1,
            ';' if !quoted => semicolons += 1,
            '\n' if !quoted => break,
            _ => {}
        }
    }
    if semicolons > commas {
        ';'
    } else {
        ','
    }
}

pub fn parse(bytes: &[u8]) -> Result<Table, String> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Datoteka CSV je prevelika (največ 1 MB).".into());
    }
    let text = decode(bytes);
    if text.contains('\0') {
        return Err("To ni besedilna datoteka CSV.".into());
    }
    let sep = delimiter(&text);
    let mut records: Vec<(usize, Vec<String>)> = Vec::new();
    let (mut row, mut cell, mut quoted) = (Vec::new(), String::new(), false);
    let (mut line, mut start) = (1usize, 1usize);
    let mut chars = text.chars().chain(['\n']).peekable();
    while let Some(c) = chars.next() {
        if c == '\n' {
            line += 1;
        }
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    cell.push('"');
                }
                '"' => quoted = false,
                c => cell.push(c),
            }
        } else if c == '"' && cell.is_empty() {
            quoted = true;
        } else if c == sep || c == '\n' {
            // kontrolni znaki (tudi nove vrstice v narekovajih) na nalepki nimajo pomena
            let clean: String = cell.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
            row.push(clean.trim().to_string());
            cell.clear();
            if row.len() > MAX_COLUMNS {
                return Err(format!("Datoteka CSV ima preveč stolpcev (največ {MAX_COLUMNS})."));
            }
            if c == '\n' {
                if row.iter().any(|c| !c.is_empty()) {
                    records.push((start, std::mem::take(&mut row)));
                    if records.len() > MAX_ROWS + 1 {
                        return Err(format!("Datoteka CSV ima preveč vrstic (največ {MAX_ROWS})."));
                    }
                } else {
                    row.clear();
                }
                start = line;
            }
        } else if c != '\r' {
            cell.push(c);
        }
    }
    if quoted {
        return Err("V datoteki CSV manjka zaključni narekovaj.".into());
    }
    if records.len() < 2 {
        return Err("Datoteka CSV mora imeti vrstico z imeni stolpcev in vsaj eno vrstico s podatki.".into());
    }
    let header = records.remove(0).1;
    Ok(Table { header, rows: records })
}

/// "31.12.2028", "31. 12. 2028" ali "2028-12-31".
pub fn parse_date(s: &str) -> Option<Date> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let parts: Vec<&str> = s.trim_end_matches('.').split(['.', '-']).collect();
    let [a, b, c] = parts.as_slice() else { return None };
    let (day, year) = if a.len() == 4 { (c, a) } else { (a, c) };
    let date = Date { day: day.parse().ok()?, month: b.parse().ok()?, year: year.parse().ok()? };
    (date.precision() == Some(Precision::Day)).then_some(date)
}

fn apply(row: &[String], mapping: &Mapping, base: &Fields) -> Result<(Fields, usize), String> {
    let mut f = base.clone();
    let mut count = 1;
    let cell = |at: usize| -> Result<&str, String> {
        let v = row.get(at).ok_or("premalo stolpcev")?;
        if v.chars().count() > MAX_CELL_CHARS {
            return Err("predolgo besedilo v celici".into());
        }
        Ok(v)
    };
    let mut subtitle = None;
    // ime, naslov in telefon iz vrstice
    let mut packer: [Option<String>; 3] = Default::default();
    for &(target, at) in mapping {
        let v = cell(at)?;
        // prazna celica pomeni: ostane trenutna vrednost
        if v.is_empty() {
            continue;
        }
        match target {
            Target::Kind => {
                if v != f.kind {
                    f.subtitle = english_for(v).unwrap_or("").to_string();
                }
                f.kind = v.to_string();
            }
            Target::Subtitle => subtitle = Some(v.to_string()),
            Target::Quantity => f.quantity = v.to_string(),
            Target::BestBefore => f.best_before = parse_date(v).ok_or_else(|| format!("neveljaven datum »{v}«"))?,
            Target::Lot => f.lot = v.to_string(),
            Target::Country => f.country = v.to_string(),
            Target::PackerName => packer[0] = Some(v.to_string()),
            Target::PackerAddress => packer[1] = Some(v.to_string()),
            Target::PackerPhone => packer[2] = Some(v.to_string()),
            Target::Count => {
                count = v
                    .parse()
                    .ok()
                    .filter(|n| (1..=MAX_COUNT).contains(n))
                    .ok_or_else(|| format!("število nalepk mora biti od 1 do {MAX_COUNT}, ne »{v}«"))?;
            }
        }
    }
    if let Some(s) = subtitle {
        f.subtitle = s;
    }
    // drug polnilec: noben podatek izbranega čebelarja ne sme ostati ob njem
    if packer.iter().any(Option::is_some) {
        let [name, address, phone] = packer;
        f.packer_name = name.unwrap_or_default();
        f.packer_address = address.unwrap_or_default();
        f.packer_phone = phone.unwrap_or_default();
        f.packer_number.clear();
        f.packer_logo.clear();
        f.profile.clear();
    }
    Ok((f, count))
}

/// Vsebine s številom nalepk in sporočila o preskočenih vrsticah.
pub fn labels(table: &Table, mapping: &Mapping, base: &Fields) -> (Vec<(Fields, usize)>, Vec<String>) {
    let (mut out, mut errors, mut total) = (Vec::new(), Vec::new(), 0usize);
    for (line, row) in &table.rows {
        let result = if row.len() > table.header.len() {
            Err("več celic kot stolpcev (preveri ločilo in narekovaje)".to_string())
        } else {
            apply(row, mapping, base)
        };
        match result {
            Ok((f, n)) if total + n <= MAX_LABELS => {
                total += n;
                out.push((f, n));
            }
            Ok(_) => errors.push(format!("Vrstica {line}: presežena je meja {MAX_LABELS} nalepk.")),
            Err(e) => errors.push(format!("Vrstica {line}: {e}.")),
        }
    }
    (out, errors)
}
