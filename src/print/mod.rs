//! Tiskanje v točni fizični velikosti: Windows GDI (`windows.rs`) ali CUPS (`cups.rs`).
//! Nikoli »prilagodi strani«: 1 mm v SVG je 1 mm na papirju.
use crate::sheet::{A4_H, A4_W};
use std::collections::BTreeMap;

#[cfg(not(windows))]
pub mod cups;
pub mod options;
#[cfg(windows)]
mod windows;

#[cfg(not(windows))]
use self::cups as sistem;
#[cfg(windows)]
use self::windows as sistem;

/// Eno opravilo za tiskalnik: vse strani po vrsti, v `copies` kompletih.
pub struct PrintJob<'a> {
    pub printer: &'a str,
    /// Ime dokumenta v čakalni vrsti.
    pub title: &'a str,
    /// Strani, SVG v mm, vse velikosti `paper`, besedilo že v krivuljah.
    pub pages: &'a [String],
    /// Širina in višina papirja v mm.
    pub paper: (f64, f64),
    /// Število kompletov, vsaj 1.
    pub copies: u32,
    /// Shranjen Windows DEVMODE (drugje se ne upošteva).
    pub devmode: Option<&'a [u8]>,
    /// Shranjene nastavitve CUPS za ta tiskalnik (v Windows se ne upoštevajo).
    pub options: &'a BTreeMap<String, String>,
}

/// Ali sistem pozna gonilnikovo okno z nastavitvami (samo Windows).
pub const HAS_DRIVER_DIALOG: bool = cfg!(windows);

/// Ali program sam ponudi nastavitve tiskalnika (CUPS); v Windows ima gonilnik svoje okno.
pub const HAS_PRINTER_OPTIONS: bool = cfg!(not(windows));

/// Nastavitve, ki jih za tiskalnik lahko izbere uporabnik; prazno, če jih ne pove.
pub fn printer_options(printer: &str) -> Vec<options::PrinterOption> {
    #[cfg(not(windows))]
    return options::offered(options::parse(&cups::read_options(printer)));
    #[cfg(windows)]
    {
        let _ = printer;
        Vec::new()
    }
}

pub(crate) const NEDOSEGLJIV: &str = "Tiskalnik ni dosegljiv. Preveri, ali je prižgan in povezan.";

pub fn list_printers() -> Result<Vec<String>, String> {
    sistem::list_printers()
}

pub fn default_printer() -> Option<String> {
    sistem::default_printer()
}

pub fn print(job: &PrintJob) -> Result<(), String> {
    if job.copies == 0 {
        return Err("Število kopij mora biti vsaj 1.".into());
    }
    if job.pages.is_empty() {
        return Err("Ni nobene strani za tisk.".into());
    }
    sistem::print(job)
}

/// Odpre gonilnikovo okno z nastavitvami (Windows). `Ok(Some(bajti))`: uporabnik je potrdil,
/// to je nov DEVMODE za shranjevanje; `Ok(None)`: preklical. Drugje: napaka z razlago.
pub fn printer_properties(printer: &str, current: Option<&[u8]>) -> Result<Option<Vec<u8>>, String> {
    sistem::printer_properties(printer, current)
}

// --- čisti izračuni (prevedeni in testirani na vseh sistemih) ---

/// Položaj v pikah naprave za `mm` od FIZIČNEGA roba papirja. Izhodišče naprave je v kotu
/// natisljivega območja, zato se odšteje `offset` (PHYSICALOFFSETX/Y).
pub fn dest_px(mm: f64, dpi: i32, offset: i32) -> i32 {
    (mm / 25.4 * f64::from(dpi)).round() as i32 - offset
}

/// Razreže sliko strani A4 (`src_h` vrstic = 297 mm) na pasove po `band` vrstic.
/// Vrne `(src_y, src_h, dst_y, dst_h)`. Zaokrožen je vsak ROB (ne višina), zato se
/// sosednja pasova natanko stikata: brez prekrivanja in brez reže.
pub fn band_rects(src_h: u32, band: u32, dpi_y: i32, offset_y: i32) -> Vec<(u32, u32, i32, i32)> {
    band_rects_for(A4_H, src_h, band, dpi_y, offset_y)
}

/// Kot `band_rects`, za stran višine `page_h` mm.
pub fn band_rects_for(page_h: f64, src_h: u32, band: u32, dpi_y: i32, offset_y: i32) -> Vec<(u32, u32, i32, i32)> {
    let band = band.max(1);
    let rob = |vrstica: u32| dest_px(f64::from(vrstica) * page_h / f64::from(src_h), dpi_y, offset_y);
    let mut out = Vec::new();
    let mut y = 0;
    while y < src_h {
        let h = band.min(src_h - y);
        let (zgoraj, spodaj) = (rob(y), rob(y + h));
        out.push((y, h, zgoraj, spodaj - zgoraj));
        y += h;
    }
    out
}

/// Ali je papir, ki ga je gonilnik res izbral, A4? Dopusti 10 mm, ker ga načini »brez roba«
/// malo povečajo; Letter (216 x 279 mm) odpade.
pub fn paper_is_a4(w_px: i32, h_px: i32, dpi_x: i32, dpi_y: i32) -> bool {
    paper_matches((A4_W, A4_H), (w_px, h_px), (dpi_x, dpi_y))
}

/// Ali je A4 (do pol milimetra).
pub fn is_a4_size((w, h): (f64, f64)) -> bool {
    (w - A4_W).abs() <= 0.5 && (h - A4_H).abs() <= 0.5
}

/// Ali je gonilnik izbral papir zahtevane velikosti (mm). A4 dopusti 10 mm, druge velikosti 3 mm.
pub fn paper_matches((w, h): (f64, f64), (w_px, h_px): (i32, i32), (dpi_x, dpi_y): (i32, i32)) -> bool {
    let slack = if is_a4_size((w, h)) { 10.0 } else { 3.0 };
    let blizu = |px: i32, dpi: i32, mm: f64| dpi > 0 && (f64::from(px) * 25.4 / f64::from(dpi) - mm).abs() <= slack;
    blizu(w_px, dpi_x, w) && blizu(h_px, dpi_y, h)
}

/// Milimetri za sporočila in imena: "100", "63.5".
pub fn mm_text(v: f64) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").unwrap_or(&s).to_string()
}

/// Ime velikosti za CUPS: "A4" ali "Custom.100x150mm".
pub fn media_name(paper: (f64, f64)) -> String {
    if is_a4_size(paper) {
        "A4".into()
    } else {
        format!("Custom.{}x{}mm", mm_text(paper.0), mm_text(paper.1))
    }
}

/// Sporočilo, ko tiskalnik velikosti ne podpira.
pub fn unsupported_paper((w, h): (f64, f64)) -> String {
    format!(
        "Tiskalnik sporoča, da papirja {} x {} mm ne podpira, zato ni natisnjeno nič. Izberi drug tiskalnik ali shrani PDF.",
        mm_text(w),
        mm_text(h)
    )
}

/// Vrstico RGBA DODA v `out` kot BGR (24 bitov), dopolnjeno z ničlami na večkratnik 4 bajtov.
pub fn bgr_row(rgba: &[u8], out: &mut Vec<u8>) {
    let piksli = rgba.chunks_exact(4);
    let bajti = piksli.len() * 3;
    out.reserve(bajti.next_multiple_of(4));
    for p in piksli {
        out.extend_from_slice(&[p[2], p[1], p[0]]);
    }
    out.resize(out.len() + bajti.next_multiple_of(4) - bajti, 0);
}

/// size_of::<DEVMODEW>(); `windows.rs` to ob prevajanju primerja s pravo strukturo.
pub(crate) const DEVMODE_LEN: usize = 220;
/// Odmika polj dmSize in dmDriverExtra v DEVMODEW (prav tako preverjena v `windows.rs`).
pub(crate) const DM_SIZE_AT: usize = 68;
pub(crate) const DM_EXTRA_AT: usize = 70;
/// Konec zadnjega polja, ki ga popravljamo sami (dmNup): krajši javni del je pokvarjen.
pub(crate) const DM_MIN_SIZE: usize = 184;

/// VARNOST: shranjen DEVMODE pride iz datoteke, zato mu ne zaupamo. Gonilnik bere
/// dmSize + dmDriverExtra bajtov, torej jih mora medpomnilnik res imeti.
pub fn devmode_len_ok(bytes: &[u8]) -> bool {
    if bytes.len() < DEVMODE_LEN {
        return false;
    }
    let polje = |i: usize| usize::from(u16::from_le_bytes([bytes[i], bytes[i + 1]]));
    let (velikost, dodatek) = (polje(DM_SIZE_AT), polje(DM_EXTRA_AT));
    velikost >= DM_MIN_SIZE && bytes.len() >= velikost + dodatek
}
