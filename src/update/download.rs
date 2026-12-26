//! Prenos nove različice. Vrstni red je pomemben: seznam vsot in podpis, preverjen podpis, šele
//! nato branje seznama, prenos programa v novo datoteko in primerjava vsote. Datoteka, ki ni
//! preverjena, nikoli ne dobi pravice za zagon in se ob vsaki napaki izbriše.
use super::check::{Offer, MAX_PROGRAM, SIGNATURE, SUMS};
use super::deb;
use super::net::{self, DOWNLOAD_HOSTS};
use super::sign::{self, MAX_SUMS};
use super::{Engine, Fault, Version};
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Končnica prenesene datoteke, preden postane program.
pub const NEW: &str = ".novo";
/// Ime nove različice v mapi Prenosi.
pub const DOWNLOADED: &str = if cfg!(windows) { "medene-nalepke-nova.exe" } else { "medene-nalepke-nova" };

const SMALL_TIME: Duration = Duration::from_secs(60);
/// Počasna povezava: 40 MB pri 200 kb/s je dobrih 25 minut.
const PROGRAM_TIME: Duration = Duration::from_secs(45 * 60);
const SIGNATURE_BYTES: u64 = 64;

/// `medene-nalepke.exe` -> `medene-nalepke.exe.novo`
pub fn beside(path: &Path, ending: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(ending);
    PathBuf::from(name)
}

/// Datoteka, ki se izbriše, če je nihče ne prevzame.
pub(super) struct Partial {
    path: PathBuf,
    kept: bool,
}

impl Partial {
    /// Nova prazna datoteka, dostopna samo uporabniku. Obstoječe (ali povezave na njenem mestu) ne odpre.
    pub fn create(path: PathBuf) -> std::io::Result<(Partial, File)> {
        match fs::remove_file(&path) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = options.open(&path)?;
        Ok((Partial { path, kept: false }, file))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Datoteka je na svojem mestu, ne briši je več.
    pub fn keep(mut self) {
        self.kept = true;
    }
}

impl Drop for Partial {
    fn drop(&mut self) {
        if !self.kept {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Prenesen program s pravim podpisom in vsoto.
pub struct Verified {
    pub(super) file: Partial,
    pub(super) sum: [u8; 32],
    pub(super) version: Version,
    /// je v mapi programa in ga lahko zamenja
    pub(super) in_place: bool,
    /// začasna mapa paketa Debian; brez nje je to program ob programu ali datoteka v mapi Prenosi
    pub(super) folder: Option<deb::Folder>,
}

const PROGRAM_MODE: u32 = 0o755;

impl Verified {
    pub fn version(&self) -> Version {
        self.version
    }

    pub fn in_place(&self) -> bool {
        self.in_place
    }

    /// Paket Debian: namesti ga sistem, ki prej vpraša za geslo.
    pub fn is_package(&self) -> bool {
        self.folder.is_some()
    }
}

pub(super) fn download(engine: &Engine, offer: &Offer, cancel: &AtomicBool, progress: &dyn Fn(u64, u64)) -> Result<Verified, Fault> {
    let key = engine.key.as_ref().ok_or(Fault::Unsigned)?;
    if !offer.signed {
        return Err(Fault::Unsigned);
    }
    let small = |name, max| net::read_small(net::fetch(engine.net.as_ref(), &offer.url(name), &DOWNLOAD_HOSTS, SMALL_TIME)?, max);
    let sums = small(SUMS, MAX_SUMS)?;
    let signature = small(SIGNATURE, SIGNATURE_BYTES).map_err(|e| if e == Fault::Answer { Fault::Unsafe } else { e })?;
    if !key.verify(&sums, &signature) {
        return Err(Fault::Unsafe);
    }
    // ime paketa je iz ponujene različice, ta pa mora biti enaka podpisani (spodaj)
    let package = offer.package.zip(engine.packages.as_ref()).and_then(|(size, system)| {
        let (version, sum) = sign::read_sums(&sums, &deb::file_name(offer.version))?;
        Some((version, sum, size, system))
    });
    // brez paketa v podpisanem seznamu ostane običajna pot z eno datoteko
    let (version, sum) = match &package {
        Some((version, sum, ..)) => (*version, *sum),
        None => sign::read_sums(&sums, engine.asset).ok_or(Fault::Unsafe)?,
    };
    // podpisana različica odloča: stare podpisane izdaje ni mogoče podtakniti kot nove
    if version != offer.version || version <= engine.current {
        return Err(Fault::Unsafe);
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(Fault::Cancelled);
    }

    let (url, size, mode) = match &package {
        Some((_, _, size, _)) => (offer.package_url(), *size, deb::PRIVATE_MODE),
        None => (offer.url(engine.asset), offer.size, PROGRAM_MODE),
    };
    let body = net::fetch(engine.net.as_ref(), &url, &DOWNLOAD_HOSTS, PROGRAM_TIME)?;
    let (file, mut out, in_place, folder) = match &package {
        Some((.., system)) => {
            let folder = system.folder().map_err(|_| Fault::Disk)?;
            let (file, out) = Partial::create(folder.path().join(deb::file_name(version))).map_err(|_| Fault::Disk)?;
            (file, out, false, Some(folder))
        }
        None => {
            let (file, out, in_place) = target(engine)?;
            (file, out, in_place, None)
        }
    };
    let total = size.min(MAX_PROGRAM);
    let got = copy(body, &mut out, total, |done| {
        progress(done, total);
        !cancel.load(Ordering::Relaxed)
    })?;
    if got != sum {
        return Err(Fault::Unsafe);
    }
    finish(out, mode).map_err(|_| Fault::Disk)?;
    Ok(Verified { file, sum, version, in_place, folder })
}

/// Datoteka ob programu; če mapa ni zapisljiva, v mapi Prenosi.
fn target(engine: &Engine) -> Result<(Partial, File, bool), Fault> {
    if let Some(exe) = engine.exe.as_ref().filter(|e| e.is_file()) {
        if let Ok((partial, file)) = Partial::create(beside(exe, NEW)) {
            return Ok((partial, file, true));
        }
    }
    let dir = engine.downloads.as_ref().ok_or(Fault::Disk)?;
    let (partial, file) = Partial::create(beside(&dir.join(DOWNLOADED), NEW)).map_err(|_| Fault::Disk)?;
    Ok((partial, file, false))
}

/// Prepiše natanko `total` bajtov in sproti računa vsoto. `step` vrne `false`, ko je prenos preklican.
fn copy(mut from: impl Read, to: &mut File, total: u64, step: impl Fn(u64) -> bool) -> Result<[u8; 32], Fault> {
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    let mut done = 0;
    loop {
        if !step(done) {
            return Err(Fault::Cancelled);
        }
        let n = match from.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return Err(Fault::Broken),
        };
        done += n as u64;
        if done > total {
            return Err(Fault::Unsafe);
        }
        hash.update(&buffer[..n]);
        to.write_all(&buffer[..n]).map_err(|_| Fault::Disk)?;
    }
    if done < total {
        return Err(Fault::Broken);
    }
    Ok(hash.finalize().into())
}

/// Preverjena datoteka: na disk in s pravicami `mode` (program dobi pravico za zagon).
fn finish(file: File, mode: u32) -> std::io::Result<()> {
    // Windows teh pravic ne pozna
    #[cfg(not(unix))]
    let _ = mode;
    #[cfg(unix)]
    file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(mode))?;
    file.sync_all()
}

impl Verified {
    /// Ali je datoteka še vedno ista kot ob prenosu (med prenosom in zamenjavo lahko mine nekaj časa).
    pub(super) fn unchanged(&self) -> bool {
        File::open(self.file.path()).is_ok_and(|file| self.matches(&file))
    }

    /// Ali ima odprta datoteka pravo vsoto (bere od trenutnega mesta do konca).
    pub(super) fn matches(&self, mut file: &File) -> bool {
        let mut sum = || {
            let mut hash = Sha256::new();
            let mut buffer = vec![0; 64 * 1024];
            loop {
                match file.read(&mut buffer).ok()? {
                    0 => return Some(<[u8; 32]>::from(hash.finalize())),
                    n => hash.update(&buffer[..n]),
                }
            }
        };
        sum() == Some(self.sum)
    }

    /// Preverjena kopija v mapi `dir` (ko programa ni mogoče zamenjati ali paketa ne namestiti).
    pub(super) fn copy_to(&self, dir: &Path) -> Result<Verified, Fault> {
        let mode = if self.is_package() { deb::SHARED_MODE } else { PROGRAM_MODE };
        let from = File::open(self.file.path()).map_err(|_| Fault::Disk)?;
        let total = from.metadata().map_err(|_| Fault::Disk)?.len();
        let (file, mut out) = Partial::create(beside(&dir.join(DOWNLOADED), NEW)).map_err(|_| Fault::Disk)?;
        if copy(from, &mut out, total, |_| true)? != self.sum {
            return Err(Fault::Unsafe);
        }
        finish(out, mode).map_err(|_| Fault::Disk)?;
        Ok(Verified { file, sum: self.sum, version: self.version, in_place: false, folder: None })
    }
}
