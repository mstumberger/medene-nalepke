//! Posodobitev programa, nameščenega iz paketa Debian. Datoteke v `/usr/bin` program ne more in ne
//! sme zamenjati sam: preverjen paket odda sistemu, ki uporabnika prej vpraša za geslo (`pkexec`).
//!
//! VARNOST: s pravicami skrbnika teče samo stalen ukaz `SCRIPT`. Vanj ni vstavljen noben podatek;
//! edini spremenljivi argument je vsota iz podpisanega seznama. Paket dobi po odprti datoteki in ne
//! po poti, ga prepiše v mapo, do katere ima dostop samo skrbnik, tam še enkrat preveri vsoto in
//! namesti prav to kopijo. Kdor bi datoteko uporabnika po preverjanju zamenjal, doseže le zavrnitev.
use super::check::Version;
use super::download::Verified;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read, Seek};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const PACKAGE: &str = "medene-nalepke";
/// Kamor paket postavi program.
const PROGRAM: &str = "/usr/bin/medene-nalepke";
const DPKG_QUERY: &str = "/usr/bin/dpkg-query";
const PKEXEC: &str = "/usr/bin/pkexec";
/// Mapa za prenos v uporabnikovi mapi za začasne podatke.
const FOLDER: &str = "medene-nalepke-posodobitev";

/// Preverjen paket pred namestitvijo.
pub(super) const PRIVATE_MODE: u32 = 0o400;
/// Paket v mapi Prenosi: prebrati ga mora tudi namestitveni program sistema.
pub(super) const SHARED_MODE: u32 = 0o644;

/// Toliko časa ima sistem za odgovor, ali je program iz paketa.
const QUERY_TIME: Duration = Duration::from_secs(5);
const QUERY_STEP: Duration = Duration::from_millis(10);
const MAX_QUERY: u64 = 4096;

/// Stalen ukaz, ki teče s pravicami skrbnika. Vhod je paket, `$1` je njegova vsota.
/// `apt-get` in ne `dpkg -i`: ta bi paket razpakiral, še preden bi opazil, da mu kaj manjka, in
/// ostal bi program, ki se ne zažene. Vprašanj ne postavlja; odgovora ob prvi namestitvi ostaneta.
/// Kode 64 do 66 so samo njegove, zato 126 in 127 vedno pomenita `pkexec`. Omejitev: `MAX_PROGRAM`.
pub const SCRIPT: &str = concat!(
    "PATH=/usr/sbin:/usr/bin:/sbin:/bin; export PATH; umask 022; ",
    "d=$(mktemp -d /var/tmp/medene-nalepke.XXXXXXXXXX) || exit 64; ",
    "trap 'rm -rf -- \"$d\"' EXIT; ",
    "head -c 157286400 >\"$d/paket.deb\" || exit 64; ",
    "printf '%s  %s\\n' \"$1\" \"$d/paket.deb\" | sha256sum -c --status - || exit 65; ",
    "DEBIAN_FRONTEND=noninteractive apt-get -q -y --no-remove --no-install-recommends ",
    "-o DPkg::Lock::Timeout=60 install \"$d/paket.deb\" </dev/null || exit 66"
);

/// Ime paketa v izdaji; sestavljeno samo iz stalnic in preverjene različice.
pub fn file_name(version: Version) -> String {
    format!("{PACKAGE}_{version}_amd64.deb")
}

/// Ukaz za ročno namestitev iz mape s paketom.
pub fn by_hand(name: &str) -> String {
    format!("sudo apt install ./{name}")
}

/// Zakaj sistem paketa ni namestil.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// uporabnik je zaprl okno za geslo ali nima pravice
    Cancelled,
    /// sistem nima programa, ki vpraša za geslo
    NoPrompt,
    Failed,
}

impl Refusal {
    /// Stavek za uporabnika.
    pub fn text(self) -> &'static str {
        match self {
            Refusal::Cancelled => "Namestitev ni bila potrjena z geslom, zato se ni nič spremenilo.",
            Refusal::NoPrompt => "Sistem ne more vprašati za geslo, zato se ni nič spremenilo.",
            Refusal::Failed => "Sistemu nove različice ni uspelo namestiti.",
        }
    }
}

/// Orodja in poti sistema; preizkusi podtaknejo svoje.
pub struct System {
    /// kje je program, kadar je iz paketa
    pub program: PathBuf,
    pub dpkg_query: PathBuf,
    pub pkexec: PathBuf,
    /// uporabnikova mapa za začasne podatke
    pub cache: PathBuf,
}

impl System {
    /// Poti so stalnice in se ne iščejo po `PATH`.
    pub fn real() -> Option<System> {
        if !cfg!(target_os = "linux") {
            return None;
        }
        let cache = directories::BaseDirs::new()?.cache_dir().to_path_buf();
        Some(System { program: PROGRAM.into(), dpkg_query: DPKG_QUERY.into(), pkexec: PKEXEC.into(), cache })
    }

    /// Ali je `exe` program iz nameščenega paketa. Ob vsakem dvomu `false`.
    pub(super) fn owns(&self, exe: &Path) -> bool {
        // primerjava zapisa: `Path` bi enačil tudi `/usr//bin/./...`
        if exe.as_os_str() != self.program.as_os_str() || !fs::symlink_metadata(exe).is_ok_and(|m| m.is_file()) {
            return false;
        }
        let status = self.query(&["-W".as_ref(), "-f=${db:Status-Status}".as_ref(), PACKAGE.as_ref()]);
        if status.as_deref() != Some(b"installed") {
            return false;
        }
        let expected = [PACKAGE.as_bytes(), b": ", self.program.as_os_str().as_encoded_bytes(), b"\n"].concat();
        self.query(&["-S".as_ref(), self.program.as_os_str()]) == Some(expected)
    }

    /// Kratek odgovor `dpkg-query`; `None` ob napaki, predolgem odgovoru ali prepočasnem sistemu.
    fn query(&self, args: &[&OsStr]) -> Option<Vec<u8>> {
        let mut command = Command::new(&self.dpkg_query);
        command.args(args).env_clear().env("LC_ALL", "C").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = command.spawn().ok()?;
        let end = Instant::now() + QUERY_TIME;
        // kratek odgovor gre v cev v celoti, zato ga je dovolj prebrati na koncu
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() < end => thread::sleep(QUERY_STEP),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        };
        let mut out = Vec::new();
        child.stdout.take()?.take(MAX_QUERY + 1).read_to_end(&mut out).ok()?;
        (status.success() && out.len() as u64 <= MAX_QUERY).then_some(out)
    }

    /// Nova prazna mapa samo za uporabnika. Povezave ali česa drugega na njenem mestu ne uporabi.
    pub(super) fn folder(&self) -> io::Result<Folder> {
        fs::create_dir_all(&self.cache)?;
        let path = self.cache.join(FOLDER);
        match fs::symlink_metadata(&path) {
            Ok(old) if old.is_dir() => fs::remove_dir_all(&path)?,
            Ok(_) => return Err(io::ErrorKind::AlreadyExists.into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let mut builder = fs::DirBuilder::new();
        builder.recursive(false);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        // če je medtem na tem mestu nastalo kar koli, to ne uspe
        builder.create(&path)?;
        Ok(Folder(path))
    }

    /// Pospravi ostanek prekinjene posodobitve.
    pub(super) fn clean(&self) {
        let path = self.cache.join(FOLDER);
        if fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir()) {
            let _ = fs::remove_dir_all(path);
        }
    }

    /// Sistem vpraša za geslo in namesti paket. Ko ukaz enkrat teče, ga nič ne prekine in ni
    /// časovne omejitve: prekinjena namestitev bi bila slabša od počasne.
    pub(super) fn install(&self, new: &Verified) -> Result<(), Refusal> {
        if !self.pkexec.is_file() {
            return Err(Refusal::NoPrompt);
        }
        // ista odprta datoteka, ki je bila pravkar preverjena, je tudi vhod ukaza
        let mut package = File::open(new.file.path()).map_err(|_| Refusal::Failed)?;
        if !new.matches(&package) || package.rewind().is_err() {
            return Err(Refusal::Failed);
        }
        let sum: String = new.sum.iter().map(|b| format!("{b:02x}")).collect();
        let mut command = Command::new(&self.pkexec);
        // brez vprašanja v terminalu, ki ga uporabnik okna ne vidi
        command.args(["--disable-internal-agent", "/bin/sh", "-c", SCRIPT, PACKAGE, &sum]);
        // izpis namestitve gre samo v dnevnik napak, nikoli v okno
        command.current_dir("/").stdin(package).stdout(io::stderr()).stderr(Stdio::inherit());
        // Ctrl+C v terminalu, iz katerega teče program, ne sme prekiniti namestitve
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        match command.status().map(|s| s.code()) {
            Ok(Some(0)) => Ok(()),
            Ok(Some(126 | 127)) => Err(Refusal::Cancelled),
            other => {
                eprintln!("Paket ni nameščen: {other:?}");
                Err(Refusal::Failed)
            }
        }
    }
}

/// Mapa za prenos; izbriše se, ko paketa ne potrebuje nihče več.
pub(super) struct Folder(PathBuf);

impl Folder {
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
