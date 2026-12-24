//! Barve programa. Vsaka ima svetlo in temno različico; zaslon uporablja samo imena.
//! Kontrast besedila na svoji podlagi je vsaj 4,5 : 1 (preverja `tests/theme.rs`).
use eframe::egui::Color32;
use std::cell::Cell;

thread_local! {
    /// ali se zdajšnja slika riše v temnem videzu (`super::sync`)
    static DARK: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn set_dark(dark: bool) {
    DARK.set(dark);
}

pub fn is_dark() -> bool {
    DARK.get()
}

/// Barva po namenu. Kjer egui sprejme `impl Into<Color32>`, jo podamo kar tako, drugje z `get`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Token {
    Page,
    Card,
    Sunk,
    Canvas,
    Border,
    Edge,
    Text,
    Muted,
    Faint,
    Primary,
    PrimaryHover,
    PrimaryDeep,
    OnPrimary,
    Accent,
    AccentSoft,
    Error,
    ErrorSoft,
    Danger,
    OnDanger,
    Warn,
    WarnSoft,
    Good,
    GoodSoft,
    Header,
    HeaderRaised,
    HeaderLine,
    OnHeader,
    OnHeaderMuted,
    Select,
    Column,
    Row,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

impl Token {
    /// (svetli, temni videz)
    const fn pair(self) -> (u32, u32) {
        match self {
            Token::Page => (0xFAF5EB, 0x1E1712),
            Token::Card => (0xFFFEFA, 0x2A211A),
            Token::Sunk => (0xF3EADA, 0x17110D),
            Token::Canvas => (0xE9E7E3, 0x3A3836),
            Token::Border => (0xE5D9C4, 0x46382B),
            Token::Edge => (0x947E62, 0x8F7A62),
            Token::Text => (0x2E1B0E, 0xF7ECDB),
            Token::Muted => (0x6A5541, 0xC6B299),
            Token::Faint => (0xA8957C, 0x7D6A55),
            Token::Primary => (0xF6AE2D, 0xF6AE2D),
            Token::PrimaryHover => (0xFFC252, 0xFFC252),
            Token::PrimaryDeep => (0xC67F0C, 0xB06F08),
            Token::OnPrimary => (0x2E1707, 0x2E1707),
            Token::Accent => (0x8A4700, 0xF8BD55),
            Token::AccentSoft => (0xFCE6B8, 0x4F3713),
            Token::Error => (0xA53C25, 0xF39A80),
            Token::ErrorSoft => (0xF9E2D8, 0x482519),
            Token::Danger => (0xA53C25, 0xB3452C),
            Token::OnDanger => (0xFFF8F2, 0xFFF8F2),
            Token::Warn => (0x7D5200, 0xF1C467),
            Token::WarnSoft => (0xFBEDC8, 0x41320F),
            Token::Good => (0x3C6728, 0xA9CF8B),
            Token::GoodSoft => (0xE2EDD2, 0x2A3A1E),
            Token::Header => (0x35200F, 0x120C08),
            Token::HeaderRaised => (0x4C3119, 0x2B2017),
            Token::HeaderLine => (0x7A5530, 0x5C4630),
            Token::OnHeader => (0xFFF4DC, 0xFFF4DC),
            Token::OnHeaderMuted => (0xD8BD97, 0xCDB28C),
            Token::Select => (0x1F62B0, 0x3E8BE0),
            Token::Column => (0x0000CC, 0x9DB4FF),
            Token::Row => (0xCC0000, 0xFF918A),
        }
    }

    /// Barva v zahtevanem videzu.
    pub fn of(self, dark: bool) -> Color32 {
        let (light, night) = self.pair();
        rgb(if dark { night } else { light })
    }

    /// Barva v zdajšnjem videzu.
    pub fn get(self) -> Color32 {
        self.of(is_dark())
    }
}

impl From<Token> for Color32 {
    fn from(t: Token) -> Color32 {
        t.get()
    }
}

/// Poudarek v besedilu in črtah: povezave, izbrano.
pub const ACCENT: Token = Token::Accent;
pub const ACCENT_SOFT: Token = Token::AccentSoft;
/// Napaka (žgana glina, ne živo rdeča).
pub const RED: Token = Token::Error;
/// Opozorilo.
pub const ORANGE: Token = Token::Warn;
pub const GREEN: Token = Token::Good;
pub const TEXT: Token = Token::Text;
pub const MUTED: Token = Token::Muted;
/// Izklopljene ikone in drugi znaki, ki niso besedilo.
pub const FAINT: Token = Token::Faint;
pub const BORDER: Token = Token::Border;
/// Rob vnosnega polja ali gumba.
pub const EDGE: Token = Token::Edge;
pub const PAGE_BG: Token = Token::Page;
pub const CARD_BG: Token = Token::Card;
/// Ugreznjena podlaga: drsniki, vrstice, žlebovi preklopnikov.
pub const SUNK: Token = Token::Sunk;
/// Nevtralna podlaga pod nalepkami, da njihove barve ostanejo resnične.
pub const CANVAS_BG: Token = Token::Canvas;
/// Med: samo za naslednji korak.
pub const PRIMARY: Token = Token::Primary;
pub const ON_PRIMARY: Token = Token::OnPrimary;
/// Izbira na platnu in poli; medena črta se na medeni nalepki ne bi videla.
pub const SELECT: Token = Token::Select;
/// Kalibracija: modri stolpci in rdeče vrstice kot na preizkusni strani; v temnem videzu svetlejši.
pub const COLUMN: Token = Token::Column;
pub const ROW: Token = Token::Row;
