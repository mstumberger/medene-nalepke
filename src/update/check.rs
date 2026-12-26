//! Preverjanje, ali je izšla nova različica.
use super::deb;
use super::net::{self, Net, API_HOST};
use super::Fault;
use serde::Deserialize;
use std::fmt;
use std::time::Duration;

/// Naslov repozitorija je stalnica; iz odgovora se ne vzame noben naslov.
const LATEST_URL: &str = "https://api.github.com/repos/mstumberger/medene-nalepke/releases/latest";
const DOWNLOAD_URL: &str = "https://github.com/mstumberger/medene-nalepke/releases/download";
/// Stran za ročni prenos.
pub const RELEASES_URL: &str = "https://github.com/mstumberger/medene-nalepke/releases/latest";

/// Program v izdaji za ta sistem; `None`: zanj ni izdaje.
pub const ASSET: Option<&str> = if cfg!(all(windows, target_arch = "x86_64")) {
    Some("medene-nalepke.exe")
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("medene-nalepke-linux-x86_64")
} else {
    None
};
pub const SUMS: &str = "SHA256SUMS.txt";
pub const SIGNATURE: &str = "SHA256SUMS.txt.sig";

const MAX_JSON: u64 = 1024 * 1024;
/// Največja velikost programa.
pub const MAX_PROGRAM: u64 = 150 * 1024 * 1024;
const MAX_NOTES: usize = 2000;
const MAX_NOTE_LINES: usize = 40;
const CHECK_TIME: Duration = Duration::from_secs(45);
const DAY: i64 = 86_400;

/// Različica programa: tri števila.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    /// `1.0.2`: natanko tri števila brez vodilnih ničel, brez česar koli drugega.
    pub fn parse(s: &str) -> Option<Version> {
        let number = |p: &str| {
            let plain = !p.is_empty() && p.len() <= 6 && p.bytes().all(|b| b.is_ascii_digit()) && (p == "0" || !p.starts_with('0'));
            plain.then(|| p.parse().ok()).flatten()
        };
        let mut parts = s.split('.').map(number);
        let version = Version(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }

    /// `v1.0.2`
    pub fn parse_tag(s: &str) -> Option<Version> {
        Version::parse(s.strip_prefix('v')?)
    }

    /// Različica tega programa (iz Cargo.toml).
    pub fn current() -> Option<Version> {
        Version::parse(env!("CARGO_PKG_VERSION"))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// Novejša različica, ki je na voljo.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub version: Version,
    /// kaj je novega: očiščeno golo besedilo
    pub notes: String,
    /// velikost programa, kot jo je navedel strežnik (za prikaz napredka in zgornjo mejo)
    pub size: u64,
    /// izdaja ima seznam vsot in podpis
    pub signed: bool,
    /// velikost paketa Debian, če je v izdaji in ga ta program potrebuje
    pub package: Option<u64>,
}

impl Offer {
    /// Naslov datoteke te izdaje, sestavljen iz stalnic in preverjene različice.
    pub fn url(&self, name: &'static str) -> String {
        format!("{DOWNLOAD_URL}/v{}/{name}", self.version)
    }

    /// Naslov paketa Debian te izdaje, prav tako samo iz stalnic in različice.
    pub fn package_url(&self) -> String {
        format!("{DOWNLOAD_URL}/v{}/{}", self.version, deb::file_name(self.version))
    }

    /// Koliko bajtov bo prenesenih (za prikaz napredka).
    pub fn download_size(&self) -> u64 {
        self.package.unwrap_or(self.size)
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    #[serde(default)]
    body: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    state: String,
}

/// `None`: ni novejše različice za ta sistem.
pub fn check(net: &dyn Net, current: Version, asset: &str) -> Result<Option<Offer>, Fault> {
    let body = net::fetch(net, LATEST_URL, &[API_HOST], CHECK_TIME)?;
    // prekinjena povezava pri tem majhnem odgovoru je za uporabnika isto kot brez povezave
    let bytes = net::read_small(body, MAX_JSON).map_err(|e| if e == Fault::Broken { Fault::Offline } else { e })?;
    let release: Release = serde_json::from_slice(&bytes).map_err(|_| Fault::Answer)?;
    let newer = Version::parse_tag(&release.tag_name).filter(|v| *v > current && !release.draft && !release.prerelease);
    let Some(version) = newer else { return Ok(None) };
    let size = |name: &str| release.assets.iter().find(|a| a.name == name && a.state == "uploaded").map(|a| a.size);
    let Some(program) = size(asset) else { return Ok(None) };
    let package = size(&deb::file_name(version));
    if [Some(program), package].into_iter().flatten().any(|s| s == 0 || s > MAX_PROGRAM) {
        return Err(Fault::Answer);
    }
    let signed = size(SUMS).is_some() && size(SIGNATURE).is_some();
    Ok(Some(Offer { version, notes: plain_notes(release.body.as_deref().unwrap_or_default()), size: program, signed, package }))
}

/// Ali je čas za samodejno preverjanje. Ura, prestavljena nazaj, ga ne sme ustaviti za vedno.
pub fn due(last: i64, now: i64) -> bool {
    !(0..DAY).contains(&now.saturating_sub(last))
}

/// Znak, ki sme v okno: brez krmilnih znakov ter nevidnih znakov in znakov za smer pisave.
fn visible(c: char) -> bool {
    !c.is_control() && !matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')
}

/// Opis izdaje kot golo besedilo: brez naslovov spletnih strani in oznak Markdown, omejene dolžine.
pub fn plain_notes(body: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    // omejitev že pred obdelavo
    for line in body.chars().take(4 * MAX_NOTES).collect::<String>().lines() {
        let line: String = line.chars().map(|c| if c == '\t' { ' ' } else { c }).filter(|c| visible(*c)).collect();
        let line = line.trim();
        // stalna vrstica in naslov samodejnega opisa GitHub ne povesta ničesar novega
        if line.contains("Full Changelog") || line.ends_with("# What's Changed") {
            continue;
        }
        // samodejni opis GitHub: »* Naslov by @ime in https://...«
        let line = line.split(" by @").next().unwrap_or_default();
        let line = match line.strip_prefix("* ").or(line.strip_prefix("- ")) {
            Some(rest) => format!("- {rest}"),
            None => line.trim_start_matches('#').trim_start().to_string(),
        };
        let words: Vec<&str> = line.split_whitespace().filter(|w| !w.contains("://")).collect();
        let line = words.join(" ").replace("**", "");
        if !line.is_empty() && line != "-" {
            out.push(line);
        }
    }
    let long = out.len() > MAX_NOTE_LINES;
    out.truncate(MAX_NOTE_LINES);
    let text = out.join("\n");
    if long || text.chars().count() > MAX_NOTES {
        return text.chars().take(MAX_NOTES).collect::<String>() + "...";
    }
    text
}
