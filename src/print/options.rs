//! Nastavitve tiskalnika iz `lpoptions -p <tiskalnik> -l` (CUPS). Čiste funkcije.
//!
//! VARNOST: izpis je nezaupljiv (prihaja iz gonilnika ali z omrežnega tiskalnika). Ključ in vrednost
//! gresta v `lp` samo, če sta iz kratkega varnega nabora znakov in ju je tiskalnik res ponudil.
use std::collections::BTreeMap;

const MAX_OPTIONS: usize = 80;
const MAX_CHOICES: usize = 120;
const MAX_TOKEN: usize = 64;
const MAX_LABEL: usize = 60;

/// Ena nastavitev tiskalnika.
#[derive(Clone, Debug, PartialEq)]
pub struct PrinterOption {
    pub key: String,
    /// ime, kot ga pove CUPS
    pub label: String,
    pub choices: Vec<String>,
    /// izbira, ki jo ima tiskalnik zdaj (v izpisu z zvezdico)
    pub default: Option<String>,
}

/// Nastavitve, ki jih pri nalepkah pokažemo z razumljivim imenom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role {
    Media,
    Source,
    Quality,
    Color,
    Borderless,
}

impl Role {
    pub const ALL: [Role; 5] = [Role::Media, Role::Source, Role::Quality, Role::Color, Role::Borderless];

    pub fn label(self) -> &'static str {
        match self {
            Role::Media => "Vrsta papirja",
            Role::Source => "Pladenj ali vir papirja",
            Role::Quality => "Kakovost",
            Role::Color => "Barve",
            Role::Borderless => "Tisk brez robov",
        }
    }

    /// Ključi CUPS in gonilnikov, po prednosti.
    fn keys(self) -> &'static [&'static str] {
        match self {
            Role::Media => &["MediaType", "media-type", "StpMediaType", "CNMediaType", "BRMediaType"],
            Role::Source => &["InputSlot", "media-source", "BRInputSlot"],
            Role::Quality => &["cupsPrintQuality", "StpQuality", "Resolution", "OutputMode", "BRResolution"],
            Role::Color => &["ColorModel", "print-color-mode", "ColorMode", "BRMonoColor", "CNColorMode"],
            Role::Borderless => &["Borderless", "StpFullBleed"],
        }
    }
}

/// Ključ ali vrednost, ki sme v ukaz: brez presledkov (`lp -o` jih razume kot več nastavitev),
/// ločil in začetnega minusa.
pub fn safe_token(s: &str) -> bool {
    s.len() <= MAX_TOKEN
        && s.starts_with(|c: char| c.is_ascii_alphanumeric())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+'))
}

/// Velikost papirja, merilo, postavitev na strani in obojestranski tisk bi pokvarili umerjeno polo,
/// zato o njih odloča samo program.
pub fn blocked(key: &str) -> bool {
    let k: String = key.chars().filter(|c| !matches!(c, '-' | '_')).flat_map(char::to_lowercase).collect();
    const PARTS: [&str; 13] = [
        "pagesize", "pageregion", "mediasize", "mediacol", "scaling", "scaleto", "shrink", "fittopage", "fitplot",
        "numberup", "orientation", "mirror", "duplex",
    ];
    const WHOLE: [&str; 14] = [
        "media", "sides", "nup", "scale", "landscape", "booklet", "copies", "collate", "pageranges", "pageset",
        "papersize", "paperdimension", "imageablearea", "printquality",
    ];
    PARTS.iter().any(|p| k.contains(p)) || WHOLE.contains(&k.as_str())
}

fn clean_label(s: &str) -> String {
    let s: String = s.chars().filter(|c| !c.is_control()).collect();
    s.trim().chars().take(MAX_LABEL).collect()
}

/// Vrstica `Ključ/Ime: izbira *privzeta izbira`; vse drugo (npr. sporočilo o napaki) se preskoči.
fn parse_line(line: &str) -> Option<PrinterOption> {
    // za izbirami ni »: «, prevedeno ime nastavitve pa ga lahko ima
    let (head, rest) = line.rsplit_once(": ")?;
    let (key, label) = head.split_once('/')?;
    if !safe_token(key) {
        return None;
    }
    let mut choices: Vec<String> = Vec::new();
    let mut default = None;
    for word in rest.split_whitespace() {
        let (starred, word) = word.strip_prefix('*').map_or((false, word), |w| (true, w));
        let value = word.split('/').next().unwrap_or_default();
        // »Custom.WIDTHxHEIGHT« je vzorec, ne izbira
        if !safe_token(value) || value.starts_with("Custom.") || choices.iter().any(|c| c == value) {
            continue;
        }
        if starred {
            default = Some(value.to_string());
        }
        choices.push(value.to_string());
        if choices.len() == MAX_CHOICES {
            break;
        }
    }
    let label = clean_label(label);
    let label = if label.is_empty() { key.to_string() } else { label };
    Some(PrinterOption { key: key.to_string(), label, choices, default })
}

/// Celoten izpis `lpoptions -l`.
pub fn parse(out: &str) -> Vec<PrinterOption> {
    let mut list: Vec<PrinterOption> = Vec::new();
    for option in out.lines().filter_map(parse_line) {
        if list.len() < MAX_OPTIONS && !list.iter().any(|o| o.key == option.key) {
            list.push(option);
        }
    }
    list
}

/// Nastavitve, ki jih sme izbirati uporabnik: dovoljene in z vsaj dvema izbirama.
pub fn offered(all: Vec<PrinterOption>) -> Vec<PrinterOption> {
    all.into_iter().filter(|o| !blocked(&o.key) && o.choices.len() > 1).collect()
}

/// Razdeli na razumljive (po vrstnem redu `Role::ALL`) in ostale.
pub fn split(options: &[PrinterOption]) -> (Vec<(Role, &PrinterOption)>, Vec<&PrinterOption>) {
    let main: Vec<(Role, &PrinterOption)> = Role::ALL
        .into_iter()
        .filter_map(|role| {
            let found = role.keys().iter().find_map(|k| options.iter().find(|o| o.key.eq_ignore_ascii_case(k)))?;
            Some((role, found))
        })
        .collect();
    let other = options.iter().filter(|o| !main.iter().any(|(_, m)| m.key == o.key)).collect();
    (main, other)
}

/// Shranjene izbire, ki jih tiskalnik še ponuja; samo te gredo v `lp`.
pub fn accepted(options: &[PrinterOption], saved: &BTreeMap<String, String>) -> Vec<(String, String)> {
    saved
        .iter()
        .filter(|(key, value)| {
            safe_token(key) && safe_token(value) && !blocked(key)
                && options.iter().any(|o| o.key == **key && o.choices.contains(value))
        })
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

/// Ali nastavitev določa kakovost; takrat program svoje ne pošlje.
pub fn sets_quality(key: &str) -> bool {
    Role::Quality.keys().iter().any(|k| k.eq_ignore_ascii_case(key))
}

/// Slovensko ime za pogoste vrednosti; drugim ostane ime tiskalnika.
pub fn value_label(value: &str) -> String {
    let known = match value.to_ascii_lowercase().replace(['-', '_'], "").as_str() {
        "auto" | "automatic" | "autoselect" => "samodejno",
        "plain" | "plainpaper" | "stationery" => "navaden papir",
        "labels" => "nalepke",
        "glossy" => "sijajni papir",
        "matte" => "mat papir",
        "cardstock" => "tanek karton",
        "envelope" => "ovojnica",
        "manual" | "manualfeed" | "bypasstray" => "ročni podajalnik",
        "rear" => "zadnji podajalnik",
        "tray1" => "pladenj 1",
        "tray2" => "pladenj 2",
        "tray3" => "pladenj 3",
        "draft" => "osnutek",
        "normal" => "običajna",
        "high" | "best" => "visoka",
        "gray" | "grayscale" | "devicegray" | "monochrome" => "sivine",
        "rgb" | "color" => "barvno",
        "cmyk" => "barvno (CMYK)",
        "black" => "črno",
        "true" | "on" => "da",
        "false" | "off" => "ne",
        "none" => "brez",
        _ => return value.to_string(),
    };
    known.to_string()
}
