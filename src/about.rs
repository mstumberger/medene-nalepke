//! Podatki za okno »O programu«: naslovi povezav. Vsi so stalnice programa.

pub const SOURCE_URL: &str = "https://github.com/mstumberger/medene-nalepke";
pub const ISSUES_URL: &str = "https://github.com/mstumberger/medene-nalepke/issues";
pub const LICENSE_URL: &str = "https://github.com/mstumberger/medene-nalepke/blob/main/LICENSE";
/// uporabniško ime avtorja na GitHubu
pub const AUTHOR: &str = "mstumberger";

// Podpora razvoju. Kanal z `None` se ne nariše; dokler so vsi trije `None`, razdelka ni.
pub const SPONSORS_URL: Option<&str> = None;
/// PayPal ali Buy Me a Coffee
pub const DONATE_URL: Option<&str> = None;
pub const BANK: Option<BankTransfer> = None;

/// Podatki za nakazilo na račun.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BankTransfer {
    pub recipient: &'static str,
    pub iban: &'static str,
    pub bic: Option<&'static str>,
    pub purpose: &'static str,
}

/// En način podpore.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Channel {
    Sponsors(&'static str),
    Donate(&'static str),
    Bank(BankTransfer),
}

/// Kanali, ki imajo vrednost, v vrstnem redu izrisa. Prazen seznam: razdelka ni.
pub fn channels(sponsors: Option<&'static str>, donate: Option<&'static str>, bank: Option<BankTransfer>) -> Vec<Channel> {
    [sponsors.map(Channel::Sponsors), donate.map(Channel::Donate), bank.map(Channel::Bank)].into_iter().flatten().collect()
}

/// IBAN v skupinah po štiri znake.
pub fn grouped_iban(iban: &str) -> String {
    let chars: Vec<char> = compact_iban(iban).chars().collect();
    chars.chunks(4).map(String::from_iter).collect::<Vec<_>>().join(" ")
}

/// IBAN brez presledkov, za kopiranje v banko.
pub fn compact_iban(iban: &str) -> String {
    iban.chars().filter(|c| !c.is_whitespace()).collect()
}
