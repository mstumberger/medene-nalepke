//! Posodabljanje programa: preverjanje, prenos, podpis in zamenjava datoteke.
//!
//! VARNOST: vse, kar pride iz omrežja (odgovor o izdaji, seznam vsot, podpis, program, preusmeritve),
//! je nezaupljiv podatek. Namesti se samo program, čigar vsota je v seznamu, ki ga je podpisal
//! lastnik ključa iz `javni-kljuc.txt`, in samo, če je podpisana različica višja od sedanje.
//! Brez ključa ali ob kateri koli napaki se ne namesti nič.
pub mod check;
pub mod net;

pub use check::{Offer, Version};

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
