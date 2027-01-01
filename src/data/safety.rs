//! Varnost podatkov: osnutek odprtega dizajna, samodejne kopije in dnevnik napak.
//! Osnutek in kopije so datoteke z diska, zato se berejo kot nezaupljiv vhod (omejitve, preverjanje).
use super::{log, package};
use crate::config::{read_limited, write_atomic, Config, Store};
use crate::msstore;
use crate::template::Template;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const DRAFT_FILE: &str = "osnutek.toml";
const MAX_DRAFT_BYTES: u64 = 4 * 1024 * 1024;
const BACKUP_DIR: &str = "kopije";
/// Koliko samodejnih kopij ostane.
pub const KEEP_BACKUPS: usize = 10;
pub const ERROR_FILE: &str = "dnevnik-napak.txt";
const MAX_ERROR_BYTES: u64 = 1024 * 1024;

// ---------- osnutek ----------

/// Odprt dizajn z neshranjenimi spremembami.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub id: String,
    pub builtin: bool,
    pub template: Template,
}

#[derive(Serialize, Deserialize)]
struct DraftFile {
    id: String,
    builtin: bool,
    design: String,
}

pub fn save_draft(store: &Store, d: &Draft) -> Result<(), String> {
    const FAIL: &str = "Osnutka dizajna ni bilo mogoče shraniti. Preveri prostor na disku.";
    let file = DraftFile { id: d.id.clone(), builtin: d.builtin, design: d.template.to_toml() };
    let text = toml::to_string(&file).map_err(|_| FAIL)?;
    write_atomic(&store.dir().join(DRAFT_FILE), text.as_bytes()).map_err(|_| FAIL.into())
}

/// Osnutek, ki je ostal po nenadnem koncu programa. Pokvarjen osnutek se preskoči.
pub fn load_draft(store: &Store) -> Option<Draft> {
    let bytes = read_limited(&store.dir().join(DRAFT_FILE), MAX_DRAFT_BYTES).ok()?;
    let file: DraftFile = toml::from_str(std::str::from_utf8(&bytes).ok()?).ok()?;
    Some(Draft { id: file.id, builtin: file.builtin, template: Template::from_toml(&file.design).ok()? })
}

pub fn clear_draft(store: &Store) {
    // če datoteke ni, ni kaj počistiti
    let _ = fs::remove_file(store.dir().join(DRAFT_FILE));
}

// ---------- samodejne kopije ----------

#[derive(Clone, Debug, PartialEq)]
pub struct Backup {
    pub path: PathBuf,
    /// "23. 12. 2026 ob 13:17"
    pub label: String,
}

pub fn backup_dir(store: &Store) -> PathBuf {
    store.dir().join(BACKUP_DIR)
}

/// "2026-12-23-1317-00" -> "23. 12. 2026 ob 13:17"
fn backup_label(stem: &str) -> Option<String> {
    let parts: Vec<&str> = stem.split('-').collect();
    let [year, month, day, time, n] = parts[..] else { return None };
    let number = |s: &str| s.parse::<u32>().ok();
    number(n)?;
    let (hour, minute) = (time.get(..2)?, time.get(2..)?);
    Some(format!("{}. {}. {} ob {:02}:{:02}", number(day)?, number(month)?, number(year)?, number(hour)?, number(minute)?))
}

/// Samodejne kopije, najnovejša prva.
pub fn backups(store: &Store) -> Vec<Backup> {
    let mut all: Vec<Backup> = fs::read_dir(backup_dir(store))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == package::BACKUP_EXT))
        .filter_map(|path| Some(Backup { label: backup_label(path.file_stem()?.to_str()?)?, path }))
        .collect();
    all.sort_by(|a, b| b.path.cmp(&a.path));
    all
}

/// Zapiše kopijo vseh podatkov s časom `now` ("2026-12-23 13:17") in izbriše najstarejše.
pub fn backup_at(store: &Store, cfg: &Config, now: &str) -> Result<PathBuf, String> {
    let text = package::export_backup(store, cfg)?;
    let stem = now.replace(' ', "-").replace(':', "");
    let dir = backup_dir(store);
    let path = (0..100)
        .map(|n| dir.join(format!("{stem}-{n:02}.{}", package::BACKUP_EXT)))
        .find(|p| !p.exists())
        .ok_or("Kopije ni bilo mogoče shraniti.")?;
    write_atomic(&path, text.as_bytes()).map_err(|_| "Kopije ni bilo mogoče shraniti. Preveri prostor na disku.")?;
    for old in backups(store).into_iter().skip(KEEP_BACKUPS) {
        // stara kopija, ki je ni mogoče izbrisati, ne škodi
        let _ = fs::remove_file(old.path);
    }
    Ok(path)
}

/// Dnevna kopija: `None`, če je današnja že narejena.
pub fn daily_backup_at(store: &Store, cfg: &Config, now: &str) -> Result<Option<PathBuf>, String> {
    let day = now.split(' ').next().unwrap_or(now);
    let done = backups(store).first().is_some_and(|b| b.path.file_name().is_some_and(|n| n.to_string_lossy().starts_with(day)));
    if done {
        return Ok(None);
    }
    backup_at(store, cfg, now).map(Some)
}

pub fn daily_backup(store: &Store, cfg: &Config) -> Result<Option<PathBuf>, String> {
    daily_backup_at(store, cfg, &log::now())
}

/// Obnovi kopijo iz datoteke. Pred tem shrani zdajšnje stanje, da je tudi obnovo mogoče razveljaviti.
pub fn restore(store: &Store, cfg: &Config, path: &Path) -> Result<Config, String> {
    let bytes = read_limited(path, package::MAX_BACKUP_BYTES).map_err(|_| "Kopije ni mogoče prebrati ali je prevelika.")?;
    backup_at(store, cfg, &log::now())?;
    package::import_backup(store, &bytes)
}

// ---------- dnevnik napak ----------

/// Doda zapis v dnevnik napak. Prevelik dnevnik se začne znova, prejšnji ostane kot `.star`.
pub fn log_error(dir: &Path, text: &str) {
    let path = dir.join(ERROR_FILE);
    // neuspeh zapisa ne sme povzročiti nove napake
    let _ = fs::create_dir_all(dir);
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_ERROR_BYTES) {
        let _ = fs::rename(&path, dir.join(format!("{ERROR_FILE}.star")));
    }
    let line = format!("{} (različica {}, {}) {text}\n", log::now(), env!("CARGO_PKG_VERSION"), std::env::consts::OS);
    let _ = fs::OpenOptions::new().create(true).append(true).open(path).and_then(|mut f| f.write_all(line.as_bytes()));
}

/// Vsaka nepričakovana napaka (tudi v ozadju) se zapiše v dnevnik v mapi `dir`.
pub fn install_panic_log(dir: PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log_error(&dir, &format!("NEPRIČAKOVANA NAPAKA: {info}"));
        previous(info);
    }));
}

/// Požene `work`; nepričakovano napako spremeni v sporočilo za uporabnika.
pub fn guarded<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|_| {
        Err("Program se je nepričakovano ustavil. Tvoje delo je shranjeno.\nZaženi program še enkrat in nadaljuj, kjer si končal.".into())
    })
}

/// Pokaže mapo v raziskovalcu datotek.
pub fn open_folder(dir: &Path) -> Result<(), String> {
    let dir = &msstore::folder_to_open(dir);
    let program = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let mut child = std::process::Command::new(program)
        .arg(dir)
        .spawn()
        .map_err(|_| format!("Mape ni mogoče odpreti. Najdeš jo tukaj: {}", dir.display()))?;
    // počaka v ozadju, da za programom ne ostane končan proces
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Ali sme naslov do programa za odpiranje: samo `https://` z imenom strežnika, brez presledkov,
/// novih vrstic, narekovajev in drugih znakov, ki v naslovu nimajo mesta.
pub fn safe_link(url: &str) -> bool {
    url.strip_prefix("https://").is_some_and(|rest| {
        rest.starts_with(|c: char| c.is_ascii_alphanumeric()) && rest.chars().all(|c| c.is_ascii_graphic() && !"\"'<>\\^`{|}".contains(c))
    })
}

/// Odpre naslov v spletnem brskalniku. Sprejme samo stalnice programa, nikoli besedila iz datoteke
/// ali od uporabnika.
pub fn open_link(url: &'static str) -> Result<(), String> {
    const FAILED: &str = "Naslova ni mogoče odpreti. Kopiraj ga v spletni brskalnik:";
    if !safe_link(url) {
        return Err(FAILED.into());
    }
    let program = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let mut command = std::process::Command::new(program);
    // explorer naslov z »=« ali »,« razume pravilno le v narekovajih; `safe_link` narekovaje zavrne
    #[cfg(windows)]
    std::os::windows::process::CommandExt::raw_arg(&mut command, format!("\"{url}\""));
    #[cfg(not(windows))]
    command.arg(url);
    let mut child = command.spawn().map_err(|_| FAILED)?;
    std::thread::spawn(move || child.wait());
    Ok(())
}
