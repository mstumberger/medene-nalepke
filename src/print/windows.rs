//! Windows: tiskanje prek GDI, nastavitve prek gonilnika (DEVMODE).
use super::{band_rects_for, bgr_row, dest_px, devmode_len_ok, is_a4_size, paper_matches, unsupported_paper};
use super::{PrintJob, NEDOSEGLJIV};
use super::{DEVMODE_LEN, DM_EXTRA_AT, DM_MIN_SIZE, DM_SIZE_AT};
use crate::output;
use std::mem::{offset_of, size_of};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_CANCELLED, HANDLE, HWND};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Printing::*;
use windows::Win32::Storage::Xps::{AbortDoc, EndDoc, EndPage, StartDocW, StartPage, DOCINFOW};
use windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
use windows::Win32::UI::WindowsAndMessaging::{IDCANCEL, IDOK};

// Konstante, ki jih rabi čisti izračun `devmode_len_ok`, se morajo ujemati s pravo strukturo.
const _: () = {
    assert!(size_of::<DEVMODEW>() == DEVMODE_LEN);
    assert!(offset_of!(DEVMODEW, dmSize) == DM_SIZE_AT);
    assert!(offset_of!(DEVMODEW, dmDriverExtra) == DM_EXTRA_AT);
    assert!(offset_of!(DEVMODEW, Anonymous2) + size_of::<DEVMODEW_1>() == DM_MIN_SIZE);
};

const DPI: f64 = 600.0;
/// Vrstic slike na en klic StretchDIBits: malo pomnilnika, gonilniki so zadovoljni.
const PAS: u32 = 256;

const NAPAKA_NASTAVITEV: &str = "Nastavitev tiskalnika ni mogoče prebrati. Preveri, ali je gonilnik pravilno nameščen.";
const NAPAKA_TISKA: &str = "Tiskanje ni uspelo in je bilo prekinjeno. Preveri tiskalnik in poskusi znova.";

/// UTF-16 z ničlo na koncu; kontrolni znaki (tudi NUL sredi niza) se izločijo.
fn wide(s: &str) -> Vec<u16> {
    let cisto: String = s.chars().filter(|c| !c.is_control()).collect();
    cisto.encode_utf16().chain([0]).collect()
}

/// Odprt tiskalnik; zapre se sam.
struct Printer {
    handle: HANDLE,
    name: Vec<u16>,
}

impl Printer {
    fn open(name: &str) -> Result<Self, String> {
        if name.trim().is_empty() {
            return Err("Tiskalnik ni izbran. Izberi ga na seznamu.".into());
        }
        if name.chars().any(char::is_control) {
            return Err("Ime tiskalnika ni veljavno. Izberi tiskalnik na seznamu.".into());
        }
        let name = wide(name);
        let mut handle = HANDLE::default();
        // SAFETY: `name` se konča z ničlo in živi čez klic, `handle` je veljaven izhodni kazalec
        unsafe { OpenPrinterW(PCWSTR(name.as_ptr()), &mut handle, None) }.map_err(|_| NEDOSEGLJIV.to_string())?;
        Ok(Printer { handle, name })
    }

    /// `out` mora biti iz `empty_devmode`, `input` pa iz `DevMode` (glej SAFETY).
    fn document_properties(&self, hwnd: HWND, out: Option<&mut DevMode>, input: Option<&DevMode>, mode: DEVMODE_FIELD_FLAGS) -> i32 {
        let out = out.map(|d| d.buf.as_mut_ptr().cast::<DEVMODEW>());
        let input = input.map(|d| d.buf.as_ptr().cast::<DEVMODEW>());
        // SAFETY: tiskalnik je odprt, ime ima ničlo; medpomnilnika sta poravnana na 8, izhodni je
        // velik, kolikor zahteva gonilnik, vhodni ima vse bajte, ki jih napoveduje
        unsafe { DocumentPropertiesW(hwnd, self.handle, PCWSTR(self.name.as_ptr()), out, input, mode.0) }
    }

    /// Prazen medpomnilnik v velikosti, ki jo za ta tiskalnik zahteva gonilnik.
    fn empty_devmode(&self) -> Result<DevMode, String> {
        let n = self.document_properties(HWND::default(), None, None, DEVMODE_FIELD_FLAGS(0));
        match usize::try_from(n) {
            Ok(n) if n > 0 => Ok(DevMode::zeroed(n)),
            _ => Err(NAPAKA_NASTAVITEV.into()),
        }
    }

    /// Gonilnik preveri `input` in ga združi s svojimi nastavitvami.
    fn merge(&self, input: &DevMode) -> Result<DevMode, String> {
        let mut out = self.empty_devmode()?;
        if self.document_properties(HWND::default(), Some(&mut out), Some(input), DM_IN_BUFFER | DM_OUT_BUFFER) != IDOK.0 {
            return Err(NAPAKA_NASTAVITEV.into());
        }
        Ok(out)
    }

    /// Shranjene nastavitve, če so celovite in jih gonilnik sprejme.
    fn stored(&self, bytes: Option<&[u8]>) -> Option<DevMode> {
        self.merge(&DevMode::from_bytes(bytes?)?).ok()
    }

    /// Nastavitve za tisk: shranjene ali privzete z najboljšo kakovostjo, papir zahtevane velikosti
    /// pokončno v 100 %.
    fn job_devmode(&self, bytes: Option<&[u8]>, paper: (f64, f64)) -> Result<DevMode, String> {
        let mut dm = match self.stored(bytes) {
            Some(dm) => dm,
            None => {
                let mut dm = self.empty_devmode()?;
                if self.document_properties(HWND::default(), Some(&mut dm), None, DM_OUT_BUFFER) != IDOK.0 {
                    return Err(NAPAKA_NASTAVITEV.into());
                }
                set_best_quality(dm.get_mut());
                dm
            }
        };
        force_paper(dm.get_mut(), paper);
        self.merge(&dm)
    }
}

impl Drop for Printer {
    fn drop(&mut self) {
        // SAFETY: `handle` je odprl OpenPrinterW in se zapre samo tukaj
        let _ = unsafe { ClosePrinter(self.handle) };
    }
}

/// DEVMODEW skupaj z gonilnikovim dodatkom. `u64` da poravnavo, ki je `Vec<u8>` ne jamči.
/// Vedno ima vsaj size_of::<DEVMODEW>() bajtov.
struct DevMode {
    buf: Vec<u64>,
    len: usize,
}

impl DevMode {
    fn zeroed(len: usize) -> Self {
        let len = len.max(DEVMODE_LEN);
        DevMode { buf: vec![0; len.div_ceil(8)], len }
    }

    /// VARNOST: bajti so iz datoteke; pokvarjene ali odrezane zavrne.
    fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if !devmode_len_ok(bytes) {
            return None;
        }
        let mut dm = Self::zeroed(bytes.len());
        for (cilj, kos) in dm.buf.iter_mut().zip(bytes.chunks(8)) {
            let mut b = [0; 8];
            b[..kos.len()].copy_from_slice(kos);
            *cilj = u64::from_ne_bytes(b);
        }
        Some(dm)
    }

    fn to_bytes(&self) -> Vec<u8> {
        let mut b: Vec<u8> = self.buf.iter().flat_map(|v| v.to_ne_bytes()).collect();
        b.truncate(self.len);
        b
    }

    fn get_mut(&mut self) -> &mut DEVMODEW {
        // SAFETY: poravnano na 8, vsaj size_of::<DEVMODEW>() inicializiranih bajtov; polja so sama
        // cela števila, zato je veljaven vsak vzorec bitov
        unsafe { &mut *self.buf.as_mut_ptr().cast::<DEVMODEW>() }
    }
}

fn set_best_quality(dm: &mut DEVMODEW) {
    // pisanje v polje unije je varno; vsi člani unije so cela števila
    dm.Anonymous1.Anonymous1.dmPrintQuality = DMRES_HIGH as i16;
    dm.dmColor = DMCOLOR_COLOR;
    // z dmYResolution bi dmPrintQuality pomenil ločljivost v dpi, ne stopnje kakovosti
    dm.dmFields &= !DM_YRESOLUTION;
    dm.dmFields |= DM_PRINTQUALITY | DM_COLOR;
}

/// Karkoli je v nastavitvah: zahtevani papir (A4 ali po meri), pokončno, ena kopija, brez povečave in brez obojestranskega tiska.
fn force_paper(dm: &mut DEVMODEW, paper: (f64, f64)) {
    // dolžina, širina in ime obrazca bi preglasili dmPaperSize
    dm.dmFields &= !(DM_PAPERLENGTH | DM_PAPERWIDTH | DM_FORMNAME);
    dm.dmFields |= DM_ORIENTATION | DM_PAPERSIZE | DM_COPIES;
    let ima = |bit: DEVMODE_FIELD_FLAGS| dm.dmFields.0 & bit.0 != 0;
    let (povecava, obojestransko, vec_na_stran) = (ima(DM_SCALE), ima(DM_DUPLEX), ima(DM_NUP));
    dm.Anonymous1.Anonymous1.dmOrientation = DMORIENT_PORTRAIT as i16;
    if is_a4_size(paper) {
        dm.Anonymous1.Anonymous1.dmPaperSize = DMPAPER_A4 as i16;
    } else {
        // mere po meri so v desetinkah milimetra
        let tenth = |mm: f64| (mm * 10.0).round().clamp(1.0, f64::from(i16::MAX)) as i16;
        dm.dmFields |= DM_PAPERWIDTH | DM_PAPERLENGTH;
        dm.Anonymous1.Anonymous1.dmPaperSize = DMPAPER_USER as i16;
        dm.Anonymous1.Anonymous1.dmPaperWidth = tenth(paper.0);
        dm.Anonymous1.Anonymous1.dmPaperLength = tenth(paper.1);
    }
    dm.Anonymous1.Anonymous1.dmCopies = 1;
    if povecava {
        dm.Anonymous1.Anonymous1.dmScale = 100;
    }
    // kopije so ponovljene strani: obojestransko bi druga pola prišla na hrbet prve
    if obojestransko {
        dm.dmDuplex = DMDUP_SIMPLEX;
    }
    if vec_na_stran {
        dm.Anonymous2.dmNup = DMNUP_ONEUP;
    }
}

pub fn list_printers() -> Result<Vec<String>, String> {
    const NAPAKA: &str = "Seznama tiskalnikov ni mogoče prebrati. Preveri, ali storitev »Tiskanje v ozadju« teče.";
    let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
    let mut buf: Vec<u64> = Vec::new();
    // med klicema se lahko seznam podaljša, zato nekaj poskusov
    for _ in 0..5 {
        let (mut needed, mut count) = (0u32, 0u32);
        // SAFETY: rezina pokriva natanko inicializiran `buf`, u8 nima zahtev po poravnavi
        let bajti = unsafe { std::slice::from_raw_parts_mut(buf.as_mut_ptr().cast::<u8>(), buf.len() * 8) };
        // SAFETY: medpomnilnik in izhodna kazalca živijo čez klic, velikost poda rezina
        let ok = unsafe { EnumPrintersW(flags, PCWSTR::null(), 4, Some(bajti), &mut needed, &mut count) };
        if ok.is_ok() {
            // SAFETY: ob uspehu je na začetku `count` struktur PRINTER_INFO_4W (raven 4), `buf` je
            // poravnan na 8; pri praznem seznamu je kazalec neničeln in dolžina 0
            let info = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<PRINTER_INFO_4W>(), count as usize) };
            return Ok(info
                .iter()
                .filter(|p| !p.pPrinterName.is_null())
                // SAFETY: ime kaže v `buf`, ki še živi, in se konča z ničlo
                .map(|p| String::from_utf16_lossy(unsafe { p.pPrinterName.as_wide() }))
                .collect());
        }
        if needed as usize <= buf.len() * 8 {
            break;
        }
        buf = vec![0; (needed as usize).div_ceil(8)];
    }
    Err(NAPAKA.into())
}

pub fn default_printer() -> Option<String> {
    let mut n = 0u32;
    // SAFETY: s praznim medpomnilnikom funkcija samo zapiše potrebno dolžino v `n`
    let _ = unsafe { GetDefaultPrinterW(PWSTR::null(), &mut n) };
    if n == 0 {
        return None;
    }
    let mut buf = vec![0u16; n as usize];
    // SAFETY: `buf` ima `n` znakov, kolikor jih funkciji napovemo
    if !unsafe { GetDefaultPrinterW(PWSTR(buf.as_mut_ptr()), &mut n) }.as_bool() {
        return None;
    }
    let ime = String::from_utf16_lossy(buf.split(|&c| c == 0).next()?);
    (!ime.is_empty()).then_some(ime)
}

pub fn printer_properties(printer: &str, current: Option<&[u8]>) -> Result<Option<Vec<u8>>, String> {
    let p = Printer::open(printer)?;
    let vhod = p.stored(current);
    let mut out = p.empty_devmode()?;
    let mut mode = DM_IN_PROMPT | DM_OUT_BUFFER;
    if vhod.is_some() {
        mode |= DM_IN_BUFFER;
    }
    // SAFETY: funkcija nima argumentov; brez aktivnega okna v tej niti vrne ničelni HWND, kar je dovoljeno
    let hwnd = unsafe { GetActiveWindow() };
    match p.document_properties(hwnd, Some(&mut out), vhod.as_ref(), mode) {
        r if r == IDOK.0 => Ok(Some(out.to_bytes())),
        r if r == IDCANCEL.0 => Ok(None),
        _ => Err("Okna z nastavitvami tiskalnika ni mogoče odpreti. Preveri, ali je gonilnik pravilno nameščen.".into()),
    }
}

/// Kontekst naprave; sprosti se sam.
struct Dc(HDC);

impl Dc {
    fn caps(&self, kaj: GET_DEVICE_CAPS_INDEX) -> i32 {
        // SAFETY: kontekst je veljaven, dokler živi `self`
        unsafe { GetDeviceCaps(self.0, kaj) }
    }
}

impl Drop for Dc {
    fn drop(&mut self) {
        // SAFETY: kontekst je ustvaril CreateDCW in se sprosti samo tukaj
        let _ = unsafe { DeleteDC(self.0) };
    }
}

/// Začet dokument; če ni končan s `finish`, se prekliče (pred sprostitvijo konteksta).
struct Doc<'a> {
    dc: &'a Dc,
    koncan: bool,
}

impl<'a> Doc<'a> {
    fn start(dc: &'a Dc, title: &str) -> Result<Self, String> {
        let title = wide(title);
        let info = DOCINFOW { cbSize: size_of::<DOCINFOW>() as i32, lpszDocName: PCWSTR(title.as_ptr()), ..Default::default() };
        // SAFETY: `info` in `title` (z ničlo na koncu) živita čez klic, kontekst je veljaven
        if unsafe { StartDocW(dc.0, &info) } <= 0 {
            // SAFETY: bere samo kodo zadnje napake te niti
            let preklic = unsafe { GetLastError() } == ERROR_CANCELLED;
            return Err(if preklic { "Tiskanje je preklicano.".into() } else { NEDOSEGLJIV.to_string() });
        }
        Ok(Doc { dc, koncan: false })
    }

    fn finish(mut self) -> Result<(), String> {
        // SAFETY: dokument je začet, kontekst je veljaven
        if unsafe { EndDoc(self.dc.0) } <= 0 {
            return Err(NAPAKA_TISKA.into());
        }
        self.koncan = true;
        Ok(())
    }
}

impl Drop for Doc<'_> {
    fn drop(&mut self) {
        if !self.koncan {
            // SAFETY: dokument je začet in ni končan, kontekst še živi
            unsafe { AbortDoc(self.dc.0) };
        }
    }
}

pub fn print(job: &PrintJob) -> Result<(), String> {
    let printer = Printer::open(job.printer)?;
    let dm = printer.job_devmode(job.devmode, job.paper)?;
    // SAFETY: ime ima ničlo, DEVMODE je pravkar potrdil gonilnik; oba živita čez klic
    let hdc = unsafe { CreateDCW(PCWSTR::null(), PCWSTR(printer.name.as_ptr()), PCWSTR::null(), Some(dm.buf.as_ptr().cast())) };
    if hdc.is_invalid() {
        return Err(NEDOSEGLJIV.into());
    }
    let dc = Dc(hdc);
    let (dpi_x, dpi_y) = (dc.caps(LOGPIXELSX), dc.caps(LOGPIXELSY));
    if !paper_matches(job.paper, (dc.caps(PHYSICALWIDTH), dc.caps(PHYSICALHEIGHT)), (dpi_x, dpi_y)) {
        return Err(if is_a4_size(job.paper) {
            "Tiskalnik ni sprejel papirja A4 v pokončni legi. V nastavitvah tiskalnika izberi A4.".into()
        } else {
            unsupported_paper(job.paper)
        });
    }
    let render = |svg: &str| output::rasterize(svg, output::dpi_to_px_per_mm(DPI), true);
    // ena stran se nariše enkrat; pri več straneh sproti, da v pomnilniku ni več velikih slik
    let single = match job.pages {
        [one] => Some(render(one)?),
        _ => None,
    };
    let doc = Doc::start(&dc, job.title)?;
    for _ in 0..job.copies {
        for svg in job.pages {
            let rendered;
            let slika = match &single {
                Some(s) => s,
                None => {
                    rendered = render(svg)?;
                    &rendered
                }
            };
            // SAFETY: dokument je začet, kontekst je veljaven
            if unsafe { StartPage(dc.0) } <= 0 {
                return Err(NAPAKA_TISKA.into());
            }
            draw(&dc, slika, job.paper, dpi_x, dpi_y)?;
            // SAFETY: stran je začeta, kontekst je veljaven
            if unsafe { EndPage(dc.0) } <= 0 {
                return Err(NAPAKA_TISKA.into());
            }
        }
    }
    doc.finish()
}

/// Nariše celo stran od fizičnega roba papirja, pas za pasom.
fn draw(dc: &Dc, slika: &tiny_skia::Pixmap, paper: (f64, f64), dpi_x: i32, dpi_y: i32) -> Result<(), String> {
    let (off_x, off_y) = (dc.caps(PHYSICALOFFSETX), dc.caps(PHYSICALOFFSETY));
    let natisljivo = dc.caps(VERTRES);
    let x = dest_px(0.0, dpi_x, off_x);
    let w = dest_px(paper.0, dpi_x, off_x) - x;
    // SAFETY: kontekst je veljaven; po HALFTONE je treba po dokumentaciji nastaviti izhodišče čopiča
    let ok = unsafe { SetStretchBltMode(dc.0, HALFTONE) != 0 && SetBrushOrgEx(dc.0, 0, 0, None).as_bool() };
    if !ok {
        return Err(NAPAKA_TISKA.into());
    }
    let sirina = slika.width() as usize * 4;
    let mut bgr = Vec::new();
    for (sy, sh, dy, dh) in band_rects_for(paper.1, slika.height(), PAS, dpi_y, off_y) {
        // pas v celoti zunaj natisljivega območja: nič za narisati, klic pa bi lahko vrnil 0
        if dh <= 0 || dy + dh <= 0 || dy >= natisljivo {
            continue;
        }
        bgr.clear();
        // od spodaj navzgor (pozitiven biHeight), kar razume vsak gonilnik
        let pas = &slika.data()[sy as usize * sirina..(sy + sh) as usize * sirina];
        for vrstica in pas.chunks_exact(sirina).rev() {
            bgr_row(vrstica, &mut bgr);
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: slika.width() as i32,
                biHeight: sh as i32,
                biPlanes: 1,
                biBitCount: 24,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: `bgr` ima `sh` vrstic, dopolnjenih na 4 bajte, točno kot opisuje `info`; oba živita čez klic
        let r = unsafe {
            StretchDIBits(
                dc.0, x, dy, w, dh, 0, 0, slika.width() as i32, sh as i32,
                Some(bgr.as_ptr().cast()), &info, DIB_RGB_COLORS, SRCCOPY,
            )
        };
        if r == 0 || r == GDI_ERROR {
            return Err(NAPAKA_TISKA.into());
        }
    }
    Ok(())
}
