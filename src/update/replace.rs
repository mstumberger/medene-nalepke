//! Zamenjava datoteke programa. Datoteke, ki teče, ni mogoče prepisati ne na Windows ne na Linuxu,
//! preimenovati pa jo je: tekoči program postane `<ime>.staro`, novi dobi njegovo ime. Če kateri
//! korak ne uspe, se prejšnji program vrne na svoje mesto.
use super::check::plain_notes;
use super::download::beside;
pub use super::download::{DOWNLOADED, NEW};
use super::{deb, Engine, Fault, Verified, Version};
use crate::config::{read_limited, write_atomic};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use std::{fs, io, thread};

/// Končnica prejšnjega programa, dokler se novi ne zažene.
pub const OLD: &str = ".staro";
/// Stikalo, s katerim prejšnji program zažene novega.
pub const FLAG: &str = "--po-posodobitvi";

const TRIES: u32 = 5;
const TRY_PAUSE: Duration = Duration::from_millis(200);
/// Toliko časa prejšnji program počaka, ali se bo novi takoj ustavil.
const WATCH: Duration = Duration::from_secs(3);
/// Prejšnja datoteka se izbriše šele, ko prejšnji program zanesljivo ne teče več.
const CLEAN_AFTER: Duration = Duration::from_secs(6);

/// Preimenuje; protivirusni program datoteko včasih za hip zadrži, zato poskusi večkrat.
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let mut left = TRIES;
    loop {
        left -= 1;
        match fs::rename(from, to) {
            Err(e) if left > 0 && e.kind() == ErrorKind::PermissionDenied => thread::sleep(TRY_PAUSE),
            done => return done,
        }
    }
}

/// Na mesto programa `exe` postavi `new`, prejšnji ostane kot `.staro`. Ob napaki je na mestu prejšnji.
pub fn swap(exe: &Path, new: &Path) -> io::Result<()> {
    let old = beside(exe, OLD);
    rename(exe, &old)?;
    rename(new, exe).inspect_err(|_| {
        put_back(exe);
    })
}

/// Vrne prejšnji program na njegovo mesto. `false`, če to ni uspelo.
fn put_back(exe: &Path) -> bool {
    let old = beside(exe, OLD);
    // zadnja možnost je kopija: na mestu programa mora ostati delujoč program
    old.is_file() && (rename(&old, exe).is_ok() || fs::copy(&old, exe).is_ok())
}

/// Kaj je nastalo.
#[derive(Debug)]
pub enum Installed {
    /// nova različica je na mestu programa; zažene se, ko se okno zapre
    Replaced(Restart),
    /// programa ni bilo mogoče zamenjati, preverjena nova različica je tukaj
    Saved(PathBuf),
    /// paket ni nameščen, preverjen je tukaj
    SavedPackage(PathBuf, deb::Refusal),
}

pub(super) fn install(engine: &Engine, new: Verified) -> Result<Installed, Fault> {
    if !new.unchanged() {
        return Err(Fault::Unsafe);
    }
    if new.is_package() {
        return install_package(engine, new);
    }
    let exe = match &engine.exe {
        Some(exe) if new.in_place => exe,
        _ => return save(new),
    };
    if swap(exe, new.file.path()).is_ok() {
        new.file.keep();
        return Ok(Installed::Replaced(Restart { exe: exe.clone(), package: false }));
    }
    save(new.copy_to(engine.downloads.as_ref().ok_or(Fault::Disk)?)?)
}

/// Paket namesti sistem. Če ga ne, preverjen paket počaka v mapi Prenosi.
fn install_package(engine: &Engine, new: Verified) -> Result<Installed, Fault> {
    let system = engine.packages.as_ref().ok_or(Fault::Disk)?;
    let Err(refusal) = system.install(&new) else {
        return Ok(Installed::Replaced(Restart { exe: system.program.clone(), package: true }));
    };
    // kopija se pri tem še enkrat primerja z vsoto
    let copy = new.copy_to(engine.downloads.as_ref().ok_or(Fault::Disk)?)?;
    Ok(Installed::SavedPackage(settle(copy, &deb::file_name(new.version))?, refusal))
}

fn save(new: Verified) -> Result<Installed, Fault> {
    settle(new, DOWNLOADED).map(Installed::Saved)
}

/// Datoteka v mapi Prenosi dobi končno ime.
fn settle(new: Verified, name: &str) -> Result<PathBuf, Fault> {
    let path = new.file.path().with_file_name(name);
    rename(new.file.path(), &path).map_err(|_| Fault::Disk)?;
    new.file.keep();
    Ok(path)
}

/// Zagon nove različice po zamenjavi.
#[derive(Debug)]
pub struct Restart {
    exe: PathBuf,
    /// namestil ga je sistem, prejšnjega programa ni več
    package: bool,
}

impl Restart {
    /// Zažene novi program. Če se ne zažene ali se takoj ustavi z napako, vrne prejšnjega.
    pub fn start(self, args: &[OsString]) -> Result<(), String> {
        if self.runs(args) {
            return Ok(());
        }
        if self.package {
            return Err("Nova različica je nameščena, a se ni zagnala. Tvoje delo je shranjeno.\nZaženi program še enkrat.".into());
        }
        if put_back(&self.exe) {
            return Err("Nova različica se ni zagnala, zato je ostala prejšnja. Tvoje delo je shranjeno.\nZaženi program še enkrat.".into());
        }
        Err(format!("Nova različica se ni zagnala. Tvoje delo je shranjeno.\nPrejšnji program je v datoteki {}.", beside(&self.exe, OLD).display()))
    }

    fn runs(&self, args: &[OsString]) -> bool {
        let mut left = TRIES;
        let mut child = loop {
            left -= 1;
            match Command::new(&self.exe).args(args).arg(FLAG).stdin(Stdio::null()).spawn() {
                Ok(child) => break child,
                // datoteko še drži kdo drug (protivirusni program)
                Err(_) if left > 0 => thread::sleep(TRY_PAUSE),
                Err(_) => return false,
            }
        };
        let step = Duration::from_millis(100);
        for _ in 0..WATCH.as_millis() / step.as_millis() {
            match child.try_wait() {
                Ok(Some(status)) => return status.success(),
                Ok(None) => thread::sleep(step),
                Err(_) => return true,
            }
        }
        true
    }
}

/// Izbriše ostanek prekinjenega prenosa ob programu in v mapi Prenosi.
pub fn clean_partial(exe: Option<&Path>, downloads: Option<&Path>) {
    let paths = [exe.map(|e| beside(e, NEW)), downloads.map(|d| beside(&d.join(DOWNLOADED), NEW))];
    for path in paths.into_iter().flatten() {
        let _ = fs::remove_file(path);
    }
}

/// Izbriše prejšnji program. `false`, če je še tam (na Windows, dokler teče).
pub fn clean_old(exe: &Path) -> bool {
    // brez programa na njegovem mestu je `.staro` edini, ki deluje
    let old = beside(exe, OLD);
    !exe.is_file() || !old.exists() || fs::remove_file(&old).is_ok()
}

/// Ob zagonu pospravi za prejšnjo posodobitvijo.
pub fn clean_up(engine: &Engine) {
    clean_partial(engine.exe.as_deref(), engine.downloads.as_deref());
    if let Some(system) = &engine.packages {
        system.clean();
    }
    let Some(exe) = engine.exe.clone().filter(|e| beside(e, OLD).exists()) else { return };
    thread::spawn(move || {
        for _ in 0..TRIES {
            thread::sleep(CLEAN_AFTER);
            if clean_old(&exe) {
                break;
            }
        }
    });
}

// ---------- obvestilo po posodobitvi ----------

const NEWS_FILE: &str = "posodobitev.toml";
const MAX_NEWS: u64 = 64 * 1024;

#[derive(Serialize, Deserialize)]
struct News {
    version: String,
    notes: String,
}

/// Novi program naj ob zagonu enkrat pove, kaj je novega.
pub fn remember_news(dir: &Path, version: Version, notes: &str) {
    let news = News { version: version.to_string(), notes: notes.to_string() };
    // brez obvestila posodobitev vseeno velja
    if let Ok(text) = toml::to_string(&news) {
        let _ = write_atomic(&dir.join(NEWS_FILE), text.as_bytes());
    }
}

/// Kaj je novega v različici `current`, če je pravkar nameščena. Drugič vrne `None`.
pub fn take_news(dir: &Path, current: Version) -> Option<String> {
    let path = dir.join(NEWS_FILE);
    let bytes = read_limited(&path, MAX_NEWS);
    let _ = fs::remove_file(&path);
    let news: News = toml::from_str(std::str::from_utf8(&bytes.ok()?).ok()?).ok()?;
    (Version::parse(&news.version) == Some(current)).then(|| plain_notes(&news.notes))
}
