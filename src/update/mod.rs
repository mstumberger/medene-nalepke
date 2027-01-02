//! Posodabljanje programa: preverjanje, prenos, podpis in zamenjava datoteke.
//!
//! VARNOST: vse, kar pride iz omrežja (odgovor o izdaji, seznam vsot, podpis, program, preusmeritve),
//! je nezaupljiv podatek. Namesti se samo program, čigar vsota je v seznamu, ki ga je podpisal
//! lastnik ključa iz `javni-kljuc.txt`, in samo, če je podpisana različica višja od sedanje.
//! Brez ključa ali ob kateri koli napaki se ne namesti nič.
//! Program iz paketa Debian posodobi sistem (`deb`), po istih preverjanjih in z geslom uporabnika.
pub mod check;
pub mod deb;
pub mod download;
pub mod net;
pub mod replace;
pub mod sign;

pub use check::{Offer, Version};
pub use download::Verified;
pub use replace::{Installed, Restart};

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

/// Zakaj posodobitev ni uspela. Brez besedila iz omrežja, da ga ni mogoče podtakniti v okno ali dnevnik.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// strežnik ni dosegljiv
    Offline,
    /// preveč vprašanj z istega naslova IP
    Busy,
    /// odgovor ni tak, kot mora biti
    Answer,
    /// prenos se je prekinil
    Broken,
    /// podpis, različica ali vsota ni prava
    Unsafe,
    /// v programu ni javnega ključa ali izdaja ni podpisana
    Unsigned,
    /// datoteke ni mogoče zapisati ali zamenjati
    Disk,
    Cancelled,
}

impl Fault {
    /// Stavek za uporabnika.
    pub fn text(self) -> &'static str {
        match self {
            Fault::Offline => "Ni povezave z internetom. Poskusi pozneje.",
            Fault::Busy => "Strežnik je trenutno zaseden. Poskusi čez eno uro.",
            Fault::Answer => "Podatkov o novi različici ni mogoče prebrati. Poskusi pozneje.",
            Fault::Broken => "Prenos se je prekinil. Poskusi še enkrat.",
            Fault::Unsafe => "Posodobitev ni varna, zato je nisem namestil.",
            Fault::Unsigned => "Te različice program ne more namestiti sam. Prenesi jo s spletne strani.",
            Fault::Disk => "Nove različice ni mogoče shraniti. Preveri prostor na disku.",
            Fault::Cancelled => "Prenos je preklican.",
        }
    }
}

/// Vse, kar posodabljanje potrebuje od zunaj; preizkusi podtaknejo svoje.
pub struct Engine {
    pub net: Box<dyn net::Net>,
    /// `None`: v programu ni ključa, zato se ne namesti nič
    pub key: Option<sign::PublicKey>,
    pub current: Version,
    /// ime datoteke s programom v izdaji
    pub asset: &'static str,
    /// datoteka programa, ki teče; `None`, če je ni mogoče ugotoviti
    pub exe: Option<PathBuf>,
    /// mapa Prenosi, če programa ni mogoče zamenjati
    pub downloads: Option<PathBuf>,
    /// orodja sistema s paketi Debian; `None`: program se posodablja samo kot datoteka
    pub packages: Option<deb::System>,
    /// naenkrat en prenos: preklicani mora najprej pobrisati svojo datoteko
    pub loading: Mutex<()>,
}

impl Engine {
    /// Pravo omrežje in prave poti. Kliče ga samo zagon okna. `None` v različici za Microsoft Store:
    /// to posodablja trgovina.
    pub fn real() -> Option<Engine> {
        if crate::msstore::STORE {
            return None;
        }
        Some(Engine {
            net: Box::<net::Https>::default(),
            key: sign::built_in_key(),
            current: Version::current()?,
            asset: check::ASSET?,
            // takoj ob zagonu: po zamenjavi bi sistem vrnil pot stare datoteke
            exe: std::env::current_exe().ok(),
            downloads: directories::UserDirs::new().and_then(|d| d.download_dir().map(PathBuf::from)),
            packages: deb::System::real(),
            loading: Mutex::default(),
        })
    }

    /// Vpraša za najnovejšo izdajo. `None`: ni novejše.
    pub fn check(&self) -> Result<Option<Offer>, Fault> {
        let mut offer = check::check(self.net.as_ref(), self.current, self.asset)?;
        // vprašanje sistemu traja, zato šele, ko je kaj novega
        if let Some(offer) = offer.as_mut().filter(|o| o.package.is_some()) {
            if !self.is_package() {
                offer.package = None;
            }
        }
        Ok(offer)
    }

    /// Ali program, ki teče, pripada nameščenemu paketu Debian.
    fn is_package(&self) -> bool {
        self.packages.as_ref().zip(self.exe.as_ref()).is_some_and(|(system, exe)| system.owns(exe))
    }

    /// Ali sme program to izdajo namestiti sam.
    pub fn can_install(&self, offer: &Offer) -> bool {
        self.key.is_some() && offer.signed
    }

    pub fn download(&self, offer: &Offer, cancel: &AtomicBool, progress: &dyn Fn(u64, u64)) -> Result<Verified, Fault> {
        let _one = self.loading.lock().unwrap_or_else(|e| e.into_inner());
        download::download(self, offer, cancel, progress)
    }

    /// Pri paketu počaka na geslo in konec namestitve, zato tega ne kliči iz niti okna.
    pub fn install(&self, new: Verified) -> Result<Installed, Fault> {
        replace::install(self, new)
    }
}
