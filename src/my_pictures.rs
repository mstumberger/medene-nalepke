//! »Moje slike«: uporabnikove slike v galeriji, kopije v mapi `slike/` s seznamom imen.
//!
//! Varnost: izbrana datoteka je nezaupljiv podatek. SVG gre skozi isti pregled in čiščenje kot uvoz
//! risbe, rastrska slika se mora res dati prebrati, velikost datoteke in število pik sta omejena.
//! Ime datoteke v mapi sestavi program; izvirno ime je samo napis in ni nikoli del poti.
use crate::app::fold;
use crate::config::{file_slug, read_limited, safe_id, write_atomic, Store};
use crate::data::safety::guarded;
use crate::{import, render};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

const DIR: &str = "slike";
const INDEX: &str = "seznam.toml";
/// Največja velikost ene izbrane datoteke (10 MB).
const MAX_FILE_BYTES: u64 = import::MAX_IMPORT_BYTES;
/// Vse moje slike skupaj; gredo tudi v varnostno kopijo, ki ima svojo mejo.
const MAX_TOTAL_BYTES: u64 = 60 * 1024 * 1024;
/// Daljša stranica rastrske slike v pikah; večje se ob uvozu pomanjšajo.
const MAX_SIDE: u32 = 2000;
/// Največji PNG po pomanjšanju; fotografije s preveč podrobnostmi se pomanjšajo še bolj.
const MAX_PNG_BYTES: usize = 6 * 1024 * 1024;
const MAX_NAME_CHARS: usize = 80;

const NOT_A_PICTURE: &str = "To ni slika vrste SVG, PNG ali JPG. Izberi drugo datoteko.";
const BROKEN: &str = "Slika je pokvarjena ali je ni mogoče prebrati. Odpri jo v programu za slike, shrani kot PNG in poskusi znova.";
const TOO_MANY_PIXELS: &str = "Slika ima preveč pik. Pomanjšaj jo v programu za slike in poskusi znova.";
const TOO_COMPLEX: &str = "Risba je preveč zapletena. Shrani jo kot PNG in poskusi znova.";
const NOT_SAVED: &str = "Slike ni bilo mogoče shraniti. Preveri, ali je na disku dovolj prostora.";
const GONE: &str = "Te slike ni več med mojimi slikami.";

#[derive(Clone, Debug, PartialEq)]
pub struct OwnPicture {
    /// ime datoteke v mapi `slike/`
    pub file: String,
    /// napis, ki ga vidi uporabnik
    pub name: String,
}

#[derive(Debug, PartialEq)]
pub enum Added {
    New(OwnPicture),
    /// ista vsebina je že med slikami (pod tem imenom)
    Duplicate(OwnPicture),
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Index {
    slika: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    datoteka: String,
    ime: String,
}

pub fn dir(store: &Store) -> PathBuf {
    store.dir().join(DIR)
}

/// Napis brez krmilnih znakov; lahko je prazen.
fn clean_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    name.trim().chars().take(MAX_NAME_CHARS).collect::<String>().trim_end().to_string()
}

/// Navadne datoteke s slikami (brez povezav in skritih datotek).
fn files(store: &Store) -> Vec<String> {
    let mut all: Vec<String> = fs::read_dir(dir(store))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| safe_id(n) && render::image_mime(Path::new(n)).is_some())
        .collect();
    all.sort();
    all
}

fn read_index(store: &Store) -> Index {
    let bytes = read_limited(&dir(store).join(INDEX), 1024 * 1024).ok();
    bytes.and_then(|b| toml::from_str(std::str::from_utf8(&b).ok()?).ok()).unwrap_or_default()
}

fn write_index(store: &Store, index: &Index) -> Result<(), String> {
    let text = toml::to_string(index).map_err(|_| NOT_SAVED)?;
    write_atomic(&dir(store).join(INDEX), text.as_bytes()).map_err(|_| NOT_SAVED.into())
}

/// Slika brez zapisa na seznamu (ali s pokvarjenim seznamom) ima ime po datoteki.
fn named(index: &Index, file: String) -> OwnPicture {
    let listed = index.slika.iter().find(|e| e.datoteka == file).map(|e| clean_name(&e.ime)).filter(|n| !n.is_empty());
    let name = listed.unwrap_or_else(|| file.rsplit_once('.').map_or(file.as_str(), |(stem, _)| stem).to_string());
    OwnPicture { file, name }
}

/// Moje slike, nazadnje dodane najprej (vrstni red seznama); slike brez zapisa so na koncu.
pub fn list(store: &Store) -> Vec<OwnPicture> {
    let index = read_index(store);
    let mut all: Vec<OwnPicture> = files(store).into_iter().map(|f| named(&index, f)).collect();
    all.sort_by_cached_key(|p| std::cmp::Reverse(index.slika.iter().position(|e| e.datoteka == p.file).map_or(0, |i| i + 1)));
    all
}

/// Mesta slik v `all`, ki imajo v imenu vse iskane besede.
pub fn search(all: &[OwnPicture], query: &str) -> Vec<usize> {
    let query = fold(query);
    let words: Vec<&str> = query.split_whitespace().collect();
    all.iter()
        .enumerate()
        .filter(|(_, p)| {
            let name = fold(&p.name);
            words.iter().all(|w| name.contains(w))
        })
        .map(|(i, _)| i)
        .collect()
}

/// Skopira izbrano datoteko med moje slike.
pub fn add(store: &Store, source: &Path) -> Result<Added, String> {
    let bytes = read_limited(source, MAX_FILE_BYTES).map_err(|e| match e.kind() {
        std::io::ErrorKind::InvalidData => "Datoteka je prevelika (največ 10 MB). Pomanjšaj jo in poskusi znova.",
        _ => "Datoteke ni mogoče prebrati.",
    })?;
    let name = source.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    insert(store, &name, &bytes, Some(MAX_TOTAL_BYTES))
}

/// Slika iz varnostne kopije: isti pregledi, brez omejitve skupne velikosti.
pub(crate) fn restore(store: &Store, name: &str, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("Slika v datoteki ni veljavna.".into());
    }
    insert(store, name, bytes, None).map(|_| ())
}

fn insert(store: &Store, name: &str, raw: &[u8], limit: Option<u64>) -> Result<Added, String> {
    // napaka v bralniku slik ne sme ustaviti programa
    let (bytes, ext) = std::panic::catch_unwind(|| prepare(raw)).unwrap_or_else(|_| Err(BROKEN.into()))?;
    let mut total = 0;
    for file in files(store) {
        let Ok(old) = read_limited(&dir(store).join(&file), MAX_FILE_BYTES) else { continue };
        if old == raw || old == bytes {
            return Ok(Added::Duplicate(named(&read_index(store), file)));
        }
        total += old.len() as u64;
    }
    if limit.is_some_and(|max| total + bytes.len() as u64 > max) {
        return Err("Med mojimi slikami ni več prostora (skupaj največ 60 MB). Odstrani katero, ki je ne potrebuješ.".into());
    }
    let mut name = clean_name(name);
    if name.is_empty() {
        name = "Slika".into();
    }
    let base = file_slug(&name, "slika");
    let mut file = format!("{base}.{ext}");
    let mut n = 2u32;
    while fs::symlink_metadata(dir(store).join(&file)).is_ok() {
        file = format!("{base}-{n}.{ext}");
        n += 1;
    }
    let path = dir(store).join(&file);
    write_atomic(&path, &bytes).map_err(|_| NOT_SAVED)?;
    let mut index = read_index(store);
    index.slika.retain(|e| e.datoteka != file);
    index.slika.push(Entry { datoteka: file.clone(), ime: name.clone() });
    if let Err(e) = write_index(store, &index) {
        let _ = fs::remove_file(path);
        return Err(e);
    }
    Ok(Added::New(OwnPicture { file, name }))
}

pub fn rename(store: &Store, file: &str, name: &str) -> Result<(), String> {
    let name = clean_name(name);
    if name.is_empty() {
        return Err("Vpiši ime slike.".into());
    }
    if !files(store).iter().any(|f| f == file) {
        return Err(GONE.into());
    }
    let mut index = read_index(store);
    match index.slika.iter_mut().find(|e| e.datoteka == file) {
        // na istem mestu: preimenovana slika se v galeriji ne premakne
        Some(e) => e.ime = name,
        None => index.slika.insert(0, Entry { datoteka: file.to_string(), ime: name }),
    }
    write_index(store, &index)
}

/// Odstrani sliko iz galerije. Dizajni imajo svojo kopijo, zato jo obdržijo.
pub fn remove(store: &Store, file: &str) -> Result<(), String> {
    if !files(store).iter().any(|f| f == file) {
        return Err(GONE.into());
    }
    fs::remove_file(dir(store).join(file)).map_err(|_| "Te slike ni mogoče odstraniti.")?;
    let mut index = read_index(store);
    index.slika.retain(|e| e.datoteka != file);
    write_index(store, &index)
}

/// Vsebina moje slike. Preveri jo še enkrat, ker je datoteko v mapi lahko kdo zamenjal.
pub fn load(store: &Store, file: &str) -> Result<Vec<u8>, String> {
    if !files(store).iter().any(|f| f == file) {
        return Err(GONE.into());
    }
    let bytes = read_limited(&dir(store).join(file), MAX_FILE_BYTES).map_err(|_| BROKEN)?;
    match render::image_mime(Path::new(file)) {
        Some("image/svg+xml") => {
            guarded(|| import::parse(&bytes).map(|_| ()))?;
        }
        _ => {
            size(&bytes)?;
        }
    }
    Ok(bytes)
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF];

/// Preverjena in očiščena vsebina za shranjevanje ter končnica. O vrsti odloča vsebina, ne ime.
fn prepare(raw: &[u8]) -> Result<(Vec<u8>, &'static str), String> {
    let ext = if raw.starts_with(PNG) {
        "png"
    } else if raw.starts_with(JPEG) {
        "jpg"
    } else if raw.windows(4).any(|w| w == b"<svg") || raw.windows(5).any(|w| w == b":svg ") {
        let svg = import::parse(raw)?.clean().into_bytes();
        render::clean_svg(&svg).ok_or(TOO_COMPLEX)?;
        return Ok((svg, "svg"));
    } else {
        return Err(NOT_A_PICTURE.into());
    };
    let (w, h) = size(raw)?;
    let full = decode(raw, w, h).ok_or(BROKEN)?;
    let turned = if ext == "jpg" { orientation(raw) } else { 1 };
    if turned == 1 && w.max(h) <= MAX_SIDE {
        return Ok((raw.to_vec(), ext));
    }
    let mut side = w.max(h).min(MAX_SIDE);
    loop {
        let png = scaled(&full, turned, side).and_then(|p| p.encode_png().ok()).ok_or(BROKEN)?;
        if png.len() <= MAX_PNG_BYTES || side <= 500 {
            return Ok((png, "png"));
        }
        side = side * 3 / 4;
    }
}

/// Mere v pikah, če jih ni preveč.
fn size(raw: &[u8]) -> Result<(u32, u32), String> {
    let (_, (w, h)) = render::sniff_raster(raw).ok_or(BROKEN)?;
    if w == 0 || h == 0 {
        return Err(BROKEN.into());
    }
    if w.checked_mul(h).is_none_or(|n| n > render::MAX_IMAGE_PIXELS) {
        return Err(TOO_MANY_PIXELS.into());
    }
    Ok((w as u32, h as u32))
}

/// Vse pike slike PNG ali JPG. JPG prebere resvg (isti bralnik kot pri izrisu nalepke).
fn decode(raw: &[u8], w: u32, h: u32) -> Option<Pixmap> {
    if raw.starts_with(PNG) {
        return Pixmap::decode_png(raw).ok();
    }
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}" height="{h}"><image width="{w}" height="{h}" xlink:href="data:image/jpeg;base64,{}"/></svg>"#,
        BASE64.encode(raw)
    );
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).ok()?;
    let mut out = Pixmap::new(w, h)?;
    resvg::render(&tree, Transform::identity(), &mut out.as_mut());
    // pri pokvarjeni datoteki ostane slika prazna
    out.pixels().iter().any(|p| p.alpha() > 0).then_some(out)
}

/// Preverjena rastrska slika, pomanjšana na daljšo stranico `side` (za sličico v galeriji).
pub fn preview(raw: &[u8], side: u32) -> Option<Pixmap> {
    let (w, h) = size(raw).ok()?;
    let turned = if raw.starts_with(JPEG) { orientation(raw) } else { 1 };
    scaled(&decode(raw, w, h)?, turned, side.min(w.max(h)))
}

/// Zasukana po zapisu EXIF in pomanjšana, da daljša stranica meri `side` pik.
fn scaled(full: &Pixmap, turned: u16, side: u32) -> Option<Pixmap> {
    // po polovicah, da pri velikem pomanjšanju ne nastane vzorec
    let mut halved: Option<Pixmap> = None;
    loop {
        let src = halved.as_ref().unwrap_or(full);
        if src.width().max(src.height()) < side.saturating_mul(2) || src.width().min(src.height()) < 2 {
            break;
        }
        let mut half = Pixmap::new(src.width() / 2, src.height() / 2)?;
        let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
        half.draw_pixmap(0, 0, src.as_ref(), &paint, Transform::from_scale(0.5, 0.5), None);
        halved = Some(half);
    }
    let src = halved.as_ref().unwrap_or(full);
    let (w, h) = (src.width() as f32, src.height() as f32);
    let turn = match turned {
        2 => Transform::from_row(-1.0, 0.0, 0.0, 1.0, w, 0.0),
        3 => Transform::from_row(-1.0, 0.0, 0.0, -1.0, w, h),
        4 => Transform::from_row(1.0, 0.0, 0.0, -1.0, 0.0, h),
        5 => Transform::from_row(0.0, 1.0, 1.0, 0.0, 0.0, 0.0),
        6 => Transform::from_row(0.0, 1.0, -1.0, 0.0, h, 0.0),
        7 => Transform::from_row(0.0, -1.0, -1.0, 0.0, h, w),
        8 => Transform::from_row(0.0, -1.0, 1.0, 0.0, 0.0, w),
        _ => Transform::identity(),
    };
    let (w, h) = if turned >= 5 { (h, w) } else { (w, h) };
    let k = (side as f32 / w.max(h)).min(1.0);
    let (ow, oh) = ((w * k).round().max(1.0), (h * k).round().max(1.0));
    // brez pomanjšanja se pike samo prestavijo, da se fotografija ne zamegli
    let quality = if k < 1.0 { FilterQuality::Bicubic } else { FilterQuality::Nearest };
    let smooth = PixmapPaint { quality, ..Default::default() };
    let mut out = Pixmap::new(ow as u32, oh as u32)?;
    out.draw_pixmap(0, 0, src.as_ref(), &smooth, turn.post_scale(ow / w, oh / h), None);
    Some(out)
}

/// Zasuk fotografije iz zapisa EXIF (1 do 8); brez zapisa 1.
fn orientation(jpeg: &[u8]) -> u16 {
    let mut i = 2;
    while let Some(&[0xFF, marker, a, b]) = jpeg.get(i..i + 4) {
        let length = usize::from(u16::from_be_bytes([a, b]));
        if marker == 0xDA || length < 2 {
            break;
        }
        if marker == 0xE1 {
            if let Some(tiff) = jpeg.get(i + 4..i + 2 + length).and_then(|s| s.strip_prefix(b"Exif\0\0")) {
                return tiff_orientation(tiff).unwrap_or(1);
            }
        }
        i += 2 + length;
    }
    1
}

fn tiff_orientation(t: &[u8]) -> Option<u16> {
    let little = t.starts_with(b"II");
    let short = |at: usize| {
        let b = [*t.get(at)?, *t.get(at.checked_add(1)?)?];
        Some(if little { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) })
    };
    let long = |at: usize| {
        let b: [u8; 4] = t.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some((if little { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }) as usize)
    };
    let first = long(4)?;
    for n in 0..usize::from(short(first)?) {
        let entry = first.checked_add(2 + n * 12)?;
        if short(entry)? == 0x0112 {
            return short(entry + 8).filter(|v| (1..=8).contains(v));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kam pride levi zgornji in desni zgornji kot pri vsakem zasuku EXIF.
    #[test]
    fn every_exif_turn_moves_the_corners_where_it_should() {
        let mut src = Pixmap::new(6, 4).unwrap();
        let red = tiny_skia::ColorU8::from_rgba(255, 0, 0, 255).premultiply();
        let blue = tiny_skia::ColorU8::from_rgba(0, 0, 255, 255).premultiply();
        src.pixels_mut()[0] = red;
        src.pixels_mut()[5] = blue;
        // (zasuk, rdeč kot, moder kot)
        let cases = [
            (1, (0, 0), (5, 0)),
            (2, (5, 0), (0, 0)),
            (3, (5, 3), (0, 3)),
            (4, (0, 3), (5, 3)),
            (5, (0, 0), (0, 5)),
            (6, (3, 0), (3, 5)),
            (7, (3, 5), (3, 0)),
            (8, (0, 5), (0, 0)),
        ];
        for (turned, a, b) in cases {
            let out = scaled(&src, turned, 6).unwrap();
            assert_eq!((out.width(), out.height()), if turned >= 5 { (4, 6) } else { (6, 4) }, "{turned}");
            assert_eq!((out.pixel(a.0, a.1), out.pixel(b.0, b.1)), (Some(red), Some(blue)), "zasuk {turned}");
        }
    }
}
