//! Izris nalepke v SVG (enote mm).
use crate::barcode;
use crate::clipart;
use crate::pyrand::PyRandom;
pub use crate::jar::Jar;
use crate::template::*;
use crate::text::{self, Outline, Run};
use base64::Engine;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::f64::consts::PI;
use std::fmt::Write;
use std::path::{Component, Path, PathBuf};

pub type Values = HashMap<String, String>;

/// Najmanjša še berljiva velikost besedila (mm).
pub const MIN_TEXT_MM: f64 = 2.0;

#[derive(Clone, Debug, Default)]
pub struct Options {
    /// -0.30 ... +0.30; spreminja svetlost polj in robov, ne besedila
    pub brightness: f64,
    /// predpona vseh `id` in sklicev nanje, da je lahko v enem SVG več različnih nalepk
    /// (upoštevajo se samo ASCII črke, števke, `_` in `-`)
    pub id_prefix: String,
    /// mapa s slikami; relativna imena v `Element::Image` veljajo samo znotraj nje
    pub assets_dir: Option<PathBuf>,
    /// zamik besedila na predtiskani nalepki (mm desno, mm dol); drugih dizajnov ne premakne
    pub text_offset: (f64, f64),
}

/// Lega narisane plasti v koordinatah SVG nalepke (mm, izhodišče levo zgoraj, s prelivom).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Geom {
    /// Pravokotnik s središčem (cx, cy), zasukan za `rot_deg` v smeri urinega kazalca.
    Box { cx: f64, cy: f64, w: f64, h: f64, rot_deg: f64 },
    /// Besedilo na krogu. Kota a0 < a1 v radianih od vrha v smeri urinega kazalca, `r` = osnovnica.
    /// Črke segajo za `height` navzven in za `under` navznoter, pri `bottom` pa obratno.
    Arc { cx: f64, cy: f64, r: f64, a0: f64, a1: f64, height: f64, under: f64, bottom: bool },
    /// Okras čez vso nalepko (ozadje, polje, pike, satovje, črte).
    Whole,
}

#[derive(Clone, Debug)]
pub struct Warning {
    /// začetek besedila, da uporabnik ve, katera vrstica je mišljena
    pub text: String,
    /// faktor pomanjšanja (1.0 = ni pomanjšano)
    pub scale: f64,
    /// najmanjša velikost v vrstici po pomanjšanju (mm)
    pub min_size: f64,
}

impl Warning {
    pub fn too_small(&self) -> bool {
        self.min_size < MIN_TEXT_MM - 1e-9
    }
}

/// Velikosti natisnjenega besedila (po zožitvi in pomanjšanju), za pravila označevanja.
#[derive(Clone, Debug, PartialEq)]
pub struct Printed {
    /// besedilo iz predloge, z vezavami
    pub source: String,
    pub text: String,
    /// najmanjša višina male črke x (mm)
    pub x_height: f64,
    /// višina števk neto količine (mm); `None`, če je v besedilu ni
    pub quantity_height: Option<f64>,
}

pub struct Rendered {
    /// vsebina brez korenskega <svg>
    pub body: String,
    pub w: f64,
    pub h: f64,
    /// linija reza (SVG pot v koordinatah nalepke)
    pub cut: String,
    pub warnings: Vec<Warning>,
    /// po ena vrstica za vsako vidno besedilo
    pub prints: Vec<Printed>,
    /// po ena lega za vsako plast; `None` = plast ni narisana
    pub items: Vec<Option<Geom>>,
    /// težave s sporočilom za uporabnika (manjkajoča slika, napačen polmer ...)
    pub problems: Vec<String>,
    /// samo besedilo za predtiskano nalepko
    pub overprint: bool,
    /// nevtralna podlaga predtiskane nalepke; samo za zaslon, nikoli za tisk ali datoteko
    pub placeholder: String,
    /// oblika dizajna (očiščene mere), za omejitev preliva pri tisku
    pub shape: Shape,
    /// opombe o praznih mestih (logotip); samo za zaslon
    pub hints: String,
}

impl Rendered {
    /// Preliv dizajna v mm: pri amfori je to rob okrog linije reza.
    pub fn bleed(&self) -> f64 {
        bleed_of(&self.shape)
    }

    /// Linija reza, povečana za `d` mm na vse strani (v koordinatah nalepke).
    pub fn grown_cut(&self, d: f64) -> String {
        let d = num(d, 0.0, MAX_LABEL_MM, 0.0);
        let (cx, cy) = (self.w / 2.0, self.h / 2.0);
        match self.shape {
            Shape::Round { diameter, .. } => ellipse_path(cx, cy, diameter / 2.0 + d, diameter / 2.0 + d),
            Shape::Rect { width, height, corner_r, .. } => rect_path(cx, cy, width / 2.0 + d, height / 2.0 + d, corner_r + d),
            Shape::Ellipse { width, height, .. } => offset_ellipse(cx, cy, width / 2.0, height / 2.0, d),
            Shape::Amphora { width, margin } => Amph::new(width, margin).inset_path(-d, -d, -d),
            Shape::Jar { .. } => Jar::of(&self.shape).map_or(String::new(), |g| g.grown(d)),
        }
    }

    /// Mere okvirja z levim zgornjim kotom v (0, 0), ki ima na sredini izhodišče elementov. Izboklina
    /// nalepke za kozarec stran podaljša samo navzgor, zato to ni vedno sredina strani.
    pub fn centred_size(&self) -> (f64, f64) {
        Jar::of(&self.shape).map_or((self.w, self.h), |g| (2.0 * g.cx, 2.0 * g.cy))
    }

    /// Samostojen SVG ene nalepke. `clip_to_cut`: pokaži samo to, kar ostane po izrezu.
    pub fn svg(&self, clip_to_cut: bool) -> String {
        self.document(clip_to_cut, "")
    }

    /// Območje, ki ga pokriva besedilo v ravnih vrsticah (x0, y0, x1, y1), brez zamika.
    pub fn text_area(&self) -> Option<(f64, f64, f64, f64)> {
        let boxes = self.items.iter().flatten().filter_map(|g| match *g {
            Geom::Box { cx, cy, w, h, rot_deg } => {
                let (sn, cs) = rot_deg.to_radians().sin_cos();
                let (hw, hh) = ((w * cs).abs() / 2.0 + (h * sn).abs() / 2.0, (w * sn).abs() / 2.0 + (h * cs).abs() / 2.0);
                Some((cx - hw, cy - hh, cx + hw, cy + hh))
            }
            _ => None,
        });
        boxes.reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
    }

    /// Kot `svg`, za zaslon: pri predtiskani nalepki je pod besedilom nevtralna podlaga.
    pub fn preview_svg(&self, clip_to_cut: bool) -> String {
        let mut svg = self.document(clip_to_cut, &self.placeholder);
        if let Some(end) = svg.rfind("</svg>") {
            svg.insert_str(end, &self.hints);
        }
        svg
    }

    /// Kot `preview_svg`, s predlogami za poravnavo (`reference::svg`): čez dizajn, pri dotisku
    /// besedila pa med podlago in besedilom. Samo za zaslon.
    pub(crate) fn screen_svg(&self, clip_to_cut: bool, references: &str) -> String {
        if self.overprint {
            return self.document(clip_to_cut, &format!("{}{references}", self.placeholder));
        }
        let mut svg = self.preview_svg(clip_to_cut);
        if let Some(end) = svg.rfind("</svg>") {
            svg.insert_str(end, references);
        }
        svg
    }

    fn document(&self, clip_to_cut: bool, under: &str) -> String {
        let (open, close) = if clip_to_cut {
            (
                format!(
                    r#"<defs><clipPath id="cutclip"><path d="{}"/></clipPath></defs><g clip-path="url(#cutclip)">"#,
                    self.cut
                ),
                "</g>",
            )
        } else {
            (String::new(), "")
        };
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w:.3}mm\" height=\"{h:.3}mm\" viewBox=\"0 0 {w:.3} {h:.3}\">\n{open}{under}{body}{close}\n</svg>\n",
            w = self.w,
            h = self.h,
            body = self.body
        )
    }
}

// ---------- pomožne funkcije ----------

/// Preliv oblike v mm.
pub fn bleed_of(shape: &Shape) -> f64 {
    match *shape {
        Shape::Round { bleed, .. } | Shape::Rect { bleed, .. } | Shape::Ellipse { bleed, .. } | Shape::Jar { bleed, .. } => bleed,
        Shape::Amphora { margin, .. } => margin,
    }
}

/// Vzporednica elipse na razdalji `d` navzven (točke vzdolž normal).
fn offset_ellipse(cx: f64, cy: f64, rx: f64, ry: f64, d: f64) -> String {
    const N: usize = 240;
    let mut s = String::new();
    for i in 0..N {
        let (sn, cs) = (i as f64 / N as f64 * 2.0 * PI).sin_cos();
        let (nx, ny) = (cs / rx.max(0.1), sn / ry.max(0.1));
        let len = nx.hypot(ny).max(1e-9);
        let (x, y) = (cx + rx * cs + d * nx / len, cy + ry * sn + d * ny / len);
        let _ = write!(s, "{}{x:.3},{y:.3} ", if i == 0 { "M" } else { "L" });
    }
    s.push('Z');
    s
}

fn subst(s: &str, v: &Values) -> String {
    let mut out = s.to_string();
    if out.contains('{') {
        for (k, val) in v {
            out = out.replace(&format!("{{{k}}}"), val);
        }
    }
    out
}

/// Posvetli (b > 0) ali potemni (b < 0) barvo #RRGGBB.
pub fn adjust(color: &str, b: f64) -> String {
    if b == 0.0 || color.len() != 7 || !color.is_ascii() || !color.starts_with('#') {
        return color.to_string();
    }
    let p = |i: usize| u8::from_str_radix(&color[i..i + 2], 16).ok();
    let (Some(r), Some(g), Some(bl)) = (p(1), p(3), p(5)) else {
        return color.to_string();
    };
    let f = |c: u8| -> u8 {
        let c = c as f64;
        let v = if b > 0.0 { c + (255.0 - c) * b } else { c * (1.0 + b) };
        v.round().clamp(0.0, 255.0) as u8
    };
    format!("#{:02X}{:02X}{:02X}", f(r), f(g), f(bl))
}

fn stops_svg(stops: &[Stop], b: f64) -> String {
    stops
        .iter()
        .map(|s| format!(r#"<stop offset="{}" stop-color="{}"/>"#, s.offset, adjust(&s.color, b)))
        .collect()
}

fn hex_pts(x: f64, y: f64, a: f64) -> String {
    (0..6)
        .map(|q| {
            let t = (60.0 * q as f64 + 30.0).to_radians();
            format!("{:.2},{:.2}", x + a * t.cos(), y + a * t.sin())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Največja velikost datoteke s sliko in število njenih pik (zaščita pred zlonamernimi datotekami).
const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;
pub(crate) const MAX_IMAGE_PIXELS: u64 = 100_000_000;

/// Vrsta slike glede na končnico.
pub(crate) fn image_mime(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "svg" => Some("image/svg+xml"),
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        _ => None,
    }
}

/// Širina in višina slike JPEG iz odseka SOF.
fn jpeg_size(b: &[u8]) -> Option<(u64, u64)> {
    if !b.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut i = 2;
    loop {
        while *b.get(i)? == 0xFF && *b.get(i + 1)? == 0xFF {
            i += 1;
        }
        let m = *b.get(i + 1)?;
        if b[i] != 0xFF {
            return None;
        }
        let word = |k: usize| Some(((*b.get(k)? as u64) << 8) | *b.get(k + 1)? as u64);
        if (0xC0..=0xCF).contains(&m) && !matches!(m, 0xC4 | 0xC8 | 0xCC) {
            return Some((word(i + 7)?, word(i + 5)?));
        }
        i += 2 + word(i + 2)? as usize;
    }
}

/// Vrsta in mere (v pikah) rastrske slike PNG ali JPEG.
pub(crate) fn sniff_raster(b: &[u8]) -> Option<(&'static str, (u64, u64))> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") && b.len() >= 24 {
        let n = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as u64;
        return Some(("image/png", (n(16), n(20))));
    }
    Some(("image/jpeg", jpeg_size(b)?))
}

/// Ali je vsebina res slika te vrste in ni prevelika.
fn image_ok(mime: &str, b: &[u8]) -> bool {
    let size = match mime {
        "image/svg+xml" => return b.windows(4).any(|w| w == b"<svg"),
        "image/png" => {
            if !b.starts_with(b"\x89PNG\r\n\x1a\n") || b.len() < 24 {
                return false;
            }
            let n = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as u64;
            Some((n(16), n(20)))
        }
        _ => jpeg_size(b),
    };
    size.is_some_and(|(w, h)| w > 0 && h > 0 && w * h <= MAX_IMAGE_PIXELS)
}

/// Največja datoteka SVG, ki jo sprejmemo kot sliko, in največji izpis po čiščenju.
const MAX_SVG_BYTES: usize = 5 * 1024 * 1024;
const MAX_CLEAN_SVG_BYTES: usize = 20 * 1024 * 1024;

/// SVG je nezaupljiv: razčleni ga usvg in ga zapiše nazaj, tako da ostane samo risba. Skripte,
/// dogodki in sklici na druge datoteke ali omrežje odpadejo. Vrne vsebino in mere.
pub fn clean_svg(data: &[u8]) -> Option<(Vec<u8>, f64, f64)> {
    // stisnjen SVG (svgz) se lahko napihne čez vse meje
    if data.len() > MAX_SVG_BYTES || data.starts_with(&[0x1F, 0x8B]) {
        return None;
    }
    let resolver = usvg::ImageHrefResolver {
        resolve_string: Box::new(|_, _| None),
        // vgrajene slike: samo png in jpg znosne velikosti (brez gnezdenih SVG)
        resolve_data: Box::new(|mime, data, _| match mime {
            "image/png" if image_ok("image/png", &data) => Some(usvg::ImageKind::PNG(data)),
            "image/jpg" | "image/jpeg" if image_ok("image/jpeg", &data) => Some(usvg::ImageKind::JPEG(data)),
            _ => None,
        }),
    };
    let tree = usvg::Tree::from_data(data, &usvg::Options { image_href_resolver: resolver, ..Default::default() }).ok()?;
    let (w, h) = (tree.size().width() as f64, tree.size().height() as f64);
    let mut out = tree.to_string(&usvg::WriteOptions::default());
    if out.len() > MAX_CLEAN_SVG_BYTES || !out.starts_with("<svg ") {
        return None;
    }
    // brez viewBox se slika v brskalniku ne bi raztegnila na okvir
    if !out.split('>').next().is_some_and(|head| head.contains("viewBox")) {
        out.insert_str(5, &format!(r#"viewBox="0 0 {w} {h}" "#));
    }
    Some((out.into_bytes(), w, h))
}

/// Od kod pride slika: datoteka ali knjižnica v programu (ime `slika:...`).
pub(crate) enum Picture {
    File(PathBuf),
    Clip(Arc<Cleaned>),
}

/// Očiščena risba in njeni meri.
pub(crate) type Cleaned = (Vec<u8>, f64, f64);

/// Pripravljena risba iz knjižnice. Gravure so velike, zato se vsaka (z barvo) pripravi le enkrat.
fn clip_picture(file: &str) -> Option<Picture> {
    /// barve so iz datotek predlog, zato zaloga ne sme rasti brez meje
    const MAX_CACHED: usize = 256;
    static CACHE: LazyLock<Mutex<HashMap<String, Arc<Cleaned>>>> = LazyLock::new(Mutex::default);
    let cached = CACHE.lock().unwrap_or_else(PoisonError::into_inner).get(file).cloned();
    if let Some(picture) = cached {
        return Some(Picture::Clip(picture));
    }
    let picture = Arc::new(clean_svg(&clipart::named_svg(file)?)?);
    let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    if cache.len() >= MAX_CACHED {
        cache.clear();
    }
    cache.insert(file.to_string(), Arc::clone(&picture));
    Some(Picture::Clip(picture))
}

/// Preverjena slika: vrsta, vsebina za vgradnjo, širina in višina.
fn load_image(picture: &Picture) -> Option<(&'static str, Vec<u8>, f64, f64)> {
    let path = match picture {
        Picture::File(path) => path,
        Picture::Clip(svg) => return Some(("image/svg+xml", svg.0.clone(), svg.1, svg.2)),
    };
    let mime = image_mime(path)?;
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_IMAGE_BYTES {
        return None;
    }
    let b = std::fs::read(path).ok()?;
    if !image_ok(mime, &b) {
        return None;
    }
    let (data, w, h) = match mime {
        "image/svg+xml" => clean_svg(&b)?,
        "image/png" => {
            let n = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as f64;
            let (w, h) = (n(16), n(20));
            (b, w, h)
        }
        _ => {
            let (w, h) = jpeg_size(&b)?;
            (b, w as f64, h as f64)
        }
    };
    (w > 0.0 && h > 0.0).then_some((mime, data, w, h))
}

/// Razmerje širina : višina slike svg, png ali jpg (za velikost okvirja ob dodajanju).
pub fn image_aspect(path: &Path) -> Option<f64> {
    load_image(&Picture::File(path.to_path_buf())).map(|(_, _, w, h)| w / h)
}

/// Enako za sliko iz knjižnice (`slika:...`).
pub fn clip_aspect(file: &str) -> Option<f64> {
    picture_aspect(&clip_picture(file)?)
}

pub(crate) fn picture_aspect(picture: &Picture) -> Option<f64> {
    load_image(picture).map(|(_, _, w, h)| w / h)
}

/// Varnost: ime slike v predlogi je nezaupljivo. Relativno ime velja samo znotraj `assets`
/// (tudi prek simbolnih povezav), absolutna pot samo za obstoječo krajevno sliko.
/// Namesto imena datoteke v `Element::Image`: logotip čebelarja, ki je na nalepki.
pub const PROFILE_LOGO: &str = "{logotip}";

pub(crate) fn resolve_image(file: &str, assets: Option<&Path>) -> Option<Picture> {
    // slika iz knjižnice: nikoli pot na disku
    if clipart::is_named(file) {
        return clip_picture(file);
    }
    resolve_file(file, assets).map(Picture::File)
}

fn resolve_file(file: &str, assets: Option<&Path>) -> Option<PathBuf> {
    let p = Path::new(file);
    // omrežne poti (\\strežnik\...) bi že ob branju povzročile prijavo na tuj računalnik
    if file.starts_with("\\\\") || file.starts_with("//") || p.components().any(|c| c == Component::ParentDir) {
        return None;
    }
    image_mime(p)?;
    if p.is_absolute() {
        return p.is_file().then(|| p.to_path_buf());
    }
    if file.contains(['\\', ':']) || !p.components().all(|c| matches!(c, Component::Normal(_))) {
        return None;
    }
    let dir = assets?.canonicalize().ok()?;
    let full = dir.join(p).canonicalize().ok()?;
    (full.starts_with(&dir) && full.is_file() && image_mime(&full).is_some()).then_some(full)
}

pub(crate) fn image_tag(picture: &Picture, x: f64, y: f64, w: f64, h: f64) -> Option<String> {
    let (mime, data, _, _) = load_image(picture)?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(data);
    Some(format!(
        r#"<image x="{x:.3}" y="{y:.3}" width="{w:.3}" height="{h:.3}" preserveAspectRatio="xMidYMid meet" xlink:href="data:{mime};base64,{b64}"/>"#
    ))
}

/// Slika z izrezom, zrcaljenjem ali raztegom v okviru w × h s središčem (cx, cy).
fn styled_image(picture: &Picture, cx: f64, cy: f64, w: f64, h: f64, st: &Style) -> Option<String> {
    if !st.flip_h && !st.flip_v && !st.stretch && st.crop.is_none() {
        return image_tag(picture, cx - w / 2.0, cy - h / 2.0, w, h);
    }
    let (mime, data, iw, ih) = load_image(picture)?;
    let [l, t, r, b] = st.crop.unwrap_or_default();
    let (vx, vy, vw, vh) = (l * iw, t * ih, (1.0 - l - r) * iw, (1.0 - t - b) * ih);
    let (fw, fh) = if st.stretch {
        (w, h)
    } else {
        let k = (w / vw).min(h / vh);
        (vw * k, vh * k)
    };
    let b64 = base64::engine::general_purpose::STANDARD.encode(data);
    let svg = format!(
        r#"<svg x="{:.3}" y="{:.3}" width="{fw:.3}" height="{fh:.3}" viewBox="{vx:.3} {vy:.3} {vw:.3} {vh:.3}" preserveAspectRatio="none" overflow="hidden"><image width="{iw}" height="{ih}" preserveAspectRatio="none" xlink:href="data:{mime};base64,{b64}"/></svg>"#,
        cx - fw / 2.0,
        cy - fh / 2.0
    );
    if !st.flip_h && !st.flip_v {
        return Some(svg);
    }
    let (sx, sy) = (if st.flip_h { -1 } else { 1 }, if st.flip_v { -1 } else { 1 });
    Some(format!(r#"<g transform="translate({cx:.3} {cy:.3}) scale({sx} {sy}) translate({:.3} {:.3})">{svg}</g>"#, -cx, -cy))
}

fn image_problem(file: &str) -> String {
    let path = Path::new(file);
    let shown = if clipart::is_named(file) { file.into() } else { path.file_name().unwrap_or(path.as_os_str()).to_string_lossy() };
    let name: String = shown.chars().filter(|c| !c.is_control()).take(60).collect();
    format!("Slike »{name}« ni mogoče prebrati, zato je ni na nalepki.")
}

/// Najdaljše besedilo enega niza (znakov).
const MAX_RUN_CHARS: usize = 2000;

struct Line {
    runs: Vec<Run>,
    width: f64,
    /// premik (mm), da je poravnano črnilo in ne širina s praznim prostorom ob skrajnih črkah
    nudge: f64,
}

struct Laid {
    /// premik okvirja, da je črnilo najširše vrstice natanko na njegovi sredini
    nudge: f64,
    /// širina tega črnila (mm)
    ink: f64,
    lines: Vec<Line>,
    /// širina najdaljše vrstice
    total: f64,
    /// razmik med osnovnicami (mm)
    lh: f64,
    /// raztezanje črk po višini
    tall: f64,
    /// samodejno prilagajanje: zoženje črk in nato pomanjšanje (1 = ni)
    condense: f64,
    scale: f64,
}

impl Laid {
    fn runs(&self) -> impl Iterator<Item = &Run> {
        self.lines.iter().flat_map(|l| &l.runs)
    }
    /// Črnilo vsake vrstice (mm). Okvir ni nikoli nižji od male črke x, da ga je pri vezaju ali piki
    /// še mogoče prijeti; vrstica brez črnila ga nima.
    fn inks(&self) -> impl Iterator<Item = (usize, &Line, text::Ink)> {
        let least = self.runs().max_by(|a, b| a.size.total_cmp(&b.size)).map_or(0.0, |r| text::metrics(&r.family, r.weight, r.italic).x_height * r.size * self.tall);
        self.lines.iter().enumerate().filter_map(move |(i, l)| {
            let ink = text::ink(&l.runs, self.tall)?;
            Some((i, l, text::Ink { top: ink.top.max(least), bottom: ink.bottom.min(0.0), ..ink }))
        })
    }
    /// Kako daleč od zadnje osnovnice sega črnilo besedila v krogu: (na stran vrha črk, na drugo stran).
    fn band(&self, r: f64, bottom: bool) -> (f64, f64) {
        let radius = |i: usize| if bottom { r + self.lh * i as f64 } else { (r - self.lh * i as f64).max(MIN_ARC_R) };
        let last = radius(self.lines.len().saturating_sub(1));
        self.inks().fold((0.0, 0.0), |(up, under): (f64, f64), (i, _, ink)| {
            let base = if bottom { last - radius(i) } else { radius(i) - last };
            (up.max(base + ink.top), under.max(-base - ink.bottom))
        })
    }
}

/// Največje število vrstic enega besedila.
const MAX_LINES: usize = 50;
/// Privzeti razmik med vrsticami (večkratnik velikosti pisave).
pub const DEFAULT_LINE_SPACING: f64 = 1.2;
/// Velikost malih črk pri pomanjšanih velikih.
const SMALL_CAPS: f64 = 0.75;

/// Doda niz z velikimi črkami po izbiri.
fn push_caps(out: &mut Vec<Run>, run: Run, caps: Caps) {
    match caps {
        Caps::Normal => out.push(run),
        Caps::Upper => out.push(Run { text: run.text.to_uppercase(), ..run }),
        Caps::Small => {
            let mut chars = run.text.chars().peekable();
            while let Some(first) = chars.peek().copied() {
                let small = first.is_lowercase();
                let mut part = String::new();
                while let Some(c) = chars.next_if(|c| *c == '\n' || c.is_lowercase() == small) {
                    part.extend(if small { c.to_uppercase().collect::<String>() } else { c.to_string() }.chars());
                }
                let size = if small { run.size * SMALL_CAPS } else { run.size };
                out.push(Run { text: part, size, ..run.clone() });
            }
        }
    }
}

/// Doda niz na konec vrstice; enak slog se združi v en niz.
fn append(line: &mut Vec<Run>, run: Run) {
    match line.last_mut() {
        Some(l) if (&l.family, l.weight, l.italic, l.size, l.tracking, &l.color) == (&run.family, run.weight, run.italic, run.size, run.tracking, &run.color) => {
            l.text.push_str(&run.text)
        }
        _ => line.push(run),
    }
}

/// Razdeli nize na vrstice pri znakih za novo vrstico in po potrebi prelomi med besedami.
fn split_lines(runs: Vec<Run>, wrap: f64) -> Vec<Vec<Run>> {
    // vrstice kot nizi besed; beseda lahko sega čez več nizov
    let mut hard: Vec<Vec<Vec<Run>>> = vec![vec![Vec::new()]];
    for r in runs {
        for (i, part) in r.text.split('\n').enumerate() {
            if i > 0 && hard.len() < MAX_LINES {
                hard.push(vec![Vec::new()]);
            }
            let Some(line) = hard.last_mut() else { continue };
            for token in part.split_inclusive(' ') {
                let text: String = token.chars().filter(|c| !c.is_control()).collect();
                if let Some(word) = line.last_mut() {
                    word.push(Run { text, ..r.clone() });
                }
                if token.ends_with(' ') {
                    line.push(Vec::new());
                }
            }
        }
    }
    let mut out: Vec<Vec<Run>> = Vec::new();
    for words in hard {
        let mut line: Vec<Run> = Vec::new();
        let mut used = 0.0;
        for word in words {
            if wrap > 0.0 {
                let mut bare = word.clone();
                if let Some(last) = bare.last_mut() {
                    last.text.truncate(last.text.trim_end().len());
                }
                if used > 0.0 && used + text::width(&bare) > wrap + 1e-9 && out.len() + 1 < MAX_LINES {
                    trim_end(&mut line);
                    out.push(std::mem::take(&mut line));
                    used = 0.0;
                }
                used += text::width(&word);
            }
            word.into_iter().for_each(|r| append(&mut line, r));
        }
        if wrap > 0.0 {
            trim_end(&mut line);
        }
        out.push(line);
    }
    out.truncate(MAX_LINES);
    out
}

fn trim_end(line: &mut [Run]) {
    if let Some(last) = line.last_mut() {
        last.text.truncate(last.text.trim_end().len());
    }
}

/// Najmočnejše zoženje črk, preden se besedilo začne manjšati.
pub const MIN_CONDENSE: f64 = 0.65;

/// Kako je besedilo narisano glede na nastavljeno velikost.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// samodejno zoženje črk in nato pomanjšanje (1 = ni)
    pub condense: f64,
    pub scale: f64,
    /// narisana širina (mm) in širina brez prilagajanja
    pub width: f64,
    pub full: f64,
    /// širina črnila najširše vrstice, brez praznega prostora ob robovih (mm)
    pub ink: f64,
}

/// Samodejno prilagajanje besedila `idx` pri teh podatkih; `None`, če plast ni besedilo ali je prazna.
pub fn text_fit(t: &Template, idx: usize, v: &Values) -> Option<Fit> {
    let el = t.elements.get(idx)?.el.sanitized();
    let Element::Text(te) = &el else { return None };
    let shape = t.shape.sanitized();
    let room = match shape {
        Shape::Amphora { width, margin } => amphora_room(&Amph::new(width, margin), te),
        _ => centred_room(te, Jar::of(&shape).as_ref()),
    };
    let l = lay(te, v, room, &mut Vec::new())?;
    Some(Fit { condense: l.condense, scale: l.scale, width: l.total, full: l.total / (l.condense * l.scale), ink: l.ink })
}

/// Odmik besedila brez svoje širine od stranic nalepke za kozarec in najmanjši prostor zanj (mm).
const JAR_TEXT_MARGIN: f64 = 2.0;
const JAR_LEAST_ROOM: f64 = 5.0;

/// Prostor za besedilo po obliki nalepke (okrogla, pravokotna, ovalna, za kozarec).
fn centred_room(te: &TextEl, jar: Option<&Jar>) -> Option<f64> {
    match te.place {
        Place::Line | Place::Arc => {
            let mut lim = f64::INFINITY;
            if te.max_width > 0.0 {
                lim = lim.min(te.max_width);
            } else if let Some(g) = jar {
                lim = (g.text_width_at(te.y) - 2.0 * JAR_TEXT_MARGIN).max(JAR_LEAST_ROOM);
            }
            if te.fit_r > 0.0 {
                lim = lim.min(chord(te.fit_y, te.fit_r));
            }
            lim.is_finite().then_some(lim)
        }
        Place::ArcTop | Place::ArcBottom => circle_room(te),
    }
}

/// Prostor za besedilo na amfori: med poševnima stranicama.
fn amphora_room(g: &Amph, te: &TextEl) -> Option<f64> {
    let margin = if te.margin > 0.0 { te.margin } else { 4.2 };
    match te.place {
        Place::Line | Place::Arc => Some(g.avail(amphora_text_r(g, te), margin)),
        Place::ArcTop | Place::ArcBottom => circle_room(te),
    }
}

fn circle_room(te: &TextEl) -> Option<f64> {
    (te.max_deg > 0.0).then(|| te.max_deg.to_radians() * te.r.max(MIN_ARC_R))
}

/// Globina osnovnice besedila na amfori.
fn amphora_text_d(g: &Amph, te: &TextEl) -> f64 {
    if te.from_bottom { g.depth() - te.d } else { te.d }
}

/// Polmer osnovnice; globina iz predloge ne sme čez središče loka.
fn amphora_text_r(g: &Amph, te: &TextEl) -> f64 {
    (g.r_out - amphora_text_d(g, te)).max(1.0)
}

/// Razreši vezave, izmeri, prelomi in po potrebi zoži ali pomanjša besedilo na `limit` mm.
/// Širina, ki jo je besedilu dal uporabnik (`fit_width`), ima prednost pred ožjim prostorom.
fn lay(t: &TextEl, v: &Values, limit: Option<f64>, warnings: &mut Vec<Warning>) -> Option<Laid> {
    let mut runs: Vec<Run> = Vec::new();
    for (i, r) in t.runs.iter().enumerate() {
        let run = Run {
            text: subst(&r.text, v).chars().take(MAX_RUN_CHARS).collect(),
            family: r.font.clone(),
            weight: r.weight,
            italic: r.italic,
            size: r.size,
            tracking: r.tracking,
            color: r.color.clone(),
            xscale: t.stretch_x.0,
        };
        push_caps(&mut runs, run, t.caps_of(i));
    }
    runs.retain(|r| !r.text.is_empty());
    if runs.iter().all(|r| r.text.trim().is_empty()) {
        return None;
    }
    let mut limit = limit.filter(|l| *l > 0.0);
    let mut lines = if t.wrap_width > 0.0 || runs.iter().any(|r| r.text.contains('\n')) {
        // predolga beseda se v širini preloma pomanjša
        if t.wrap_width > 0.0 {
            limit = Some(limit.map_or(t.wrap_width, |l| l.min(t.wrap_width)));
        }
        split_lines(runs, t.wrap_width)
    } else {
        vec![runs]
    };
    let widest = |lines: &[Vec<Run>]| lines.iter().map(|l| text::width(l)).fold(0.0, f64::max);
    let smallest = |lines: &[Vec<Run>]| lines.iter().flatten().map(|r| r.size).fold(f64::INFINITY, f64::min);
    let mut total = widest(&lines);
    let (mut condense, mut scale) = (1.0, 1.0);
    if let Some(lim) = limit.filter(|_| !t.no_fit).map(|l| l.max(t.fit_width)) {
        if total > lim {
            // najprej zoži črke (višina ostane), šele nato pomanjšaj pisavo
            if !t.no_condense {
                condense = (lim / total).max(MIN_CONDENSE);
                lines = lines.iter().map(|l| text::condensed(l, condense)).collect();
                total = widest(&lines);
            }
            // pisava nikoli ni manjša od najmanjše dovoljene
            scale = (lim / total).max(MIN_FONT_MM / smallest(&lines)).min(1.0);
            lines = lines.iter().map(|l| text::scaled(l, scale)).collect();
            total = widest(&lines);
        }
    }
    let tall = t.stretch_y.0;
    let min_size = smallest(&lines) * tall;
    if scale < 0.999 || min_size < MIN_TEXT_MM - 1e-9 {
        let label: String = lines.iter().flatten().map(|r| r.text.as_str()).collect::<String>();
        let label: String = label.trim().chars().take(28).collect();
        warnings.push(Warning { text: label, scale, min_size });
    }
    let size = lines.iter().flatten().map(|r| r.size).fold(0.0, f64::max);
    let lh = size * tall * if t.line_spacing > 0.0 { t.line_spacing } else { DEFAULT_LINE_SPACING };
    let lines = lines
        .into_iter()
        .map(|runs| {
            let (left, right) = text::bearings(&runs);
            let nudge = match t.align {
                Align::Left => -left,
                Align::Center => (right - left) / 2.0,
                Align::Right => right,
            };
            Line { width: text::width(&runs), runs, nudge }
        })
        .collect::<Vec<_>>();
    let empty = lines.iter().max_by(|a, b| a.width.total_cmp(&b.width)).map_or(0.0, |l| {
        let (left, right) = text::bearings(&l.runs);
        left + right
    });
    Some(Laid { nudge: side(t.align) * empty / 2.0, ink: total - empty, lines, total, lh, tall, condense, scale })
}

fn printed(t: &TextEl, v: &Values, l: &Laid) -> Printed {
    let metrics = |r: &Run| text::metrics(&r.family, r.weight, r.italic);
    let written = || l.runs().filter(|r| !r.text.trim().is_empty());
    // v istem nizu je lahko še drugo besedilo, zato štejejo nizi s količino
    let number: String = v.get("kolicina").map_or("", String::as_str).chars().take_while(|c| !c.is_whitespace()).collect();
    let quantity = written().filter(|r| !number.is_empty() && r.text.contains(&number));
    let source: String = t.runs.iter().map(|r| r.text.as_str()).collect();
    Printed {
        quantity_height: quantity.filter(|_| source.contains("{kolicina}")).map(|r| metrics(r).digit_height * r.size * l.tall).reduce(f64::min),
        source,
        text: l.lines.iter().map(|line| line.runs.iter().map(|r| r.text.as_str()).collect::<String>()).collect::<Vec<_>>().join(" "),
        x_height: written().map(|r| metrics(r).x_height * r.size * l.tall).reduce(f64::min).unwrap_or(0.0),
    }
}

/// -1 = leva, 0 = sredinska, 1 = desna poravnava.
fn side(a: Align) -> f64 {
    match a {
        Align::Left => -1.0,
        Align::Center => 0.0,
        Align::Right => 1.0,
    }
}

/// Ravno besedilo s sidrom (ax, ay); vrstice si sledijo pravokotno na osnovnico.
fn straight_text(te: &TextEl, l: &Laid, ax: f64, ay: f64, out: &mut String) -> Geom {
    let ol = outline_of(te);
    let rot = te.rotation.to_radians();
    let (sn, cs) = rot.sin_cos();
    let shift = |w: f64| match te.align {
        Align::Left => w / 2.0,
        Align::Center => 0.0,
        Align::Right => -w / 2.0,
    };
    for (i, line) in l.lines.iter().enumerate() {
        let (s, down) = (shift(line.width) + line.nudge, l.lh * i as f64);
        out.push_str(&text::place_tall(&line.runs, line.width, l.tall, |d| (ax + (d + s) * cs - down * sn, ay + (d + s) * sn + down * cs, rot), ol.as_ref()));
    }
    // okvir se tesno prilega črkam, v oseh besedila
    let frame = l.inks().map(|(i, line, ink)| {
        let (start, base) = (shift(line.width) + line.nudge - line.width / 2.0, l.lh * i as f64);
        (start + ink.left, start + ink.right, base - ink.top, base - ink.bottom)
    });
    let (x0, x1, y0, y1) = frame.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1), a.2.min(b.2), a.3.max(b.3))).unwrap_or_default();
    let (s, ly) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    Geom::Box { cx: ax + s * cs - ly * sn, cy: ay + s * sn + ly * cs, w: x1 - x0, h: y1 - y0, rot_deg: te.rotation }
}

/// Besedilo na krogu s središčem (acx, acy). `mid` = kot sredine besedila od vrha (rad).
fn circle_text(te: &TextEl, l: &Laid, (acx, acy): (f64, f64), mid: f64, bottom: bool, out: &mut String) -> Geom {
    let ol = outline_of(te);
    let r = te.r.max(MIN_ARC_R);
    let half = l.total / 2.0 / r;
    let mut last = r;
    for (i, line) in l.lines.iter().enumerate() {
        // naslednja vrstica je pod prejšnjo: zgoraj bliže središču, spodaj dlje od njega
        let ri = if bottom { r + l.lh * i as f64 } else { (r - l.lh * i as f64).max(MIN_ARC_R) };
        let turn = if l.lines.len() > 1 { side(te.align) * (half - line.width / 2.0 / ri) } else { 0.0 };
        out.push_str(&text::place_tall(&line.runs, line.width, l.tall, |d| {
            // sredina okvirja je na nastavljenem kotu
            let d = d + line.nudge - l.nudge;
            let th = if bottom { PI + mid - turn - d / ri } else { mid + turn + d / ri };
            (acx + ri * th.sin(), acy - ri * th.cos(), if bottom { th - PI } else { th })
        }, ol.as_ref()));
        last = ri;
    }
    let c = if bottom { PI + mid } else { mid };
    let (height, under) = l.band(r, bottom);
    let half = l.ink / 2.0 / r;
    Geom::Arc { cx: acx, cy: acy, r: last, a0: c - half, a1: c + half, height, under, bottom }
}

fn outline_of(t: &TextEl) -> Option<Outline<'_>> {
    t.stroke.as_deref().map(|c| Outline { color: c, width: t.stroke_width })
}

pub(crate) fn color_bee(x: f64, y: f64, s: f64, flip: bool) -> String {
    let sx = if flip { -s } else { s };
    format!(
        concat!(
            r##"<g transform="translate({:.2},{:.2}) scale({},{})" stroke="#000" stroke-width="0.22" stroke-linejoin="round">"##,
            r##"<ellipse cx="-0.3" cy="-1.25" rx="0.75" ry="1.05" transform="rotate(-25 -0.3 -1.25)" fill="#FFFFFF"/>"##,
            r##"<ellipse cx="0.55" cy="-1.2" rx="0.7" ry="1.0" transform="rotate(20 0.55 -1.2)" fill="#FFFFFF"/>"##,
            r##"<ellipse cx="0" cy="0" rx="1.9" ry="1.2" fill="#FFC400"/>"##,
            r##"<path d="M-0.9,-1.05 Q-1.15,0 -0.9,1.05 M0.0,-1.2 Q-0.25,0 0.0,1.2 M0.85,-1.05 Q0.6,0 0.85,1.05" fill="none" stroke-width="0.42"/>"##,
            r##"<circle cx="2.05" cy="-0.25" r="0.75" fill="#000"/>"##,
            r##"<path d="M2.4,-0.85 Q2.7,-1.6 3.2,-1.7 M-1.9,0 L-2.5,0.05" fill="none"/>"##,
            "</g>\n"
        ),
        x, y, sx, s
    )
}

fn trail(x: f64, y: f64, flip: bool) -> String {
    let s = if flip { -1.0 } else { 1.0 };
    let p = [(-2.2, 0.4), (-3.3, 1.5), (-4.4, 1.1), (-4.1, 0.1), (-3.2, 0.4), (-3.4, 2.0), (-4.3, 3.0)];
    let q = |i: usize| format!("{:.2},{:.2}", x + s * p[i].0, y + p[i].1);
    format!(
        "<path d=\"M{} C{} {} {} C{} {} {}\" fill=\"none\" stroke=\"#3A1C00\" stroke-width=\"0.2\" stroke-dasharray=\"0.55 0.45\" stroke-linecap=\"round\"/>\n",
        q(0), q(1), q(2), q(3), q(4), q(5), q(6)
    )
}

fn outline_bee(cx: f64, cy: f64, s: f64, color: &str) -> String {
    format!(
        concat!(
            r#"<g transform="translate({:.3},{:.3}) scale({})" fill="none" stroke="{}" stroke-width="0.28" stroke-linecap="round">"#,
            r#"<ellipse cx="-1.05" cy="-0.95" rx="1.25" ry="0.75" transform="rotate(25 -1.05 -0.95)"/>"#,
            r#"<ellipse cx="1.05" cy="-0.95" rx="1.25" ry="0.75" transform="rotate(-25 1.05 -0.95)"/>"#,
            r#"<ellipse cx="0" cy="0.55" rx="0.85" ry="1.45"/>"#,
            r#"<path d="M-0.8,0.15 H0.8 M-0.78,0.85 H0.78 M-0.5,1.5 H0.5"/>"#,
            r#"<circle cx="0" cy="-1.15" r="0.5"/>"#,
            r#"<path d="M-0.25,-1.6 Q-0.6,-2.3 -1.0,-2.35 M0.25,-1.6 Q0.6,-2.3 1.0,-2.35"/>"#,
            r#"<path d="M-0.85,0.3 L-2.1,0.0 M-0.85,0.8 L-2.0,1.2 M0.85,0.3 L2.1,0.0 M0.85,0.8 L2.0,1.2"/>"#,
            "</g>\n"
        ),
        cx, cy, s, color
    )
}

/// Izris nalepke. Predloga je nezaupljiva, zato jo najprej očistimo (`Template::sanitized`).
pub fn render(t: &Template, v: &Values, o: &Options) -> Rendered {
    let t = &mut t.sanitized();
    let overprint = t.overprint.is_some();
    if overprint {
        // vse razen besedila je na kupljeni nalepki že natisnjeno
        for l in t.elements.iter_mut().filter(|l| !matches!(l.el, Element::Text(_))) {
            l.visible = false;
        }
    }
    let o = &Options { brightness: num(o.brightness, -1.0, 1.0, 0.0), ..o.clone() };
    let mut r = match t.shape {
        Shape::Amphora { width, margin } => amphora(t, &Amph::new(width, margin), v, o),
        _ => centred(t, v, o),
    };
    if overprint {
        // besedilo ne potrebuje izrezov in prelivov, zato na poli ostanejo samo črke
        if let Some((_, text)) = r.body.split_once("</defs>\n") {
            r.body = text.to_string();
        }
        let (dx, dy) = (num(o.text_offset.0, -MAX_LABEL_MM, MAX_LABEL_MM, 0.0), num(o.text_offset.1, -MAX_LABEL_MM, MAX_LABEL_MM, 0.0));
        if (dx, dy) != (0.0, 0.0) {
            r.body = format!("<g transform=\"translate({dx:.3},{dy:.3})\">\n{}</g>\n", r.body);
        }
        r.overprint = true;
        r.placeholder = placeholder(&r.cut, r.w, r.h, Jar::of(&t.shape).map_or(0.0, |g| g.bump_above()));
    }
    r
}

/// Nevtralna podlaga za zaslon: siv obris nalepke in črtkano območje z napisom "predtiskano".
/// Namenoma ne kaže nobene prave nalepke. `bump` je višina izbokline, pod katero se območje začne.
pub(crate) fn placeholder(cut: &str, w: f64, h: f64, bump: f64) -> String {
    let (bw, bh) = (w * 0.56, (h - bump) * 0.17);
    let (x0, y0) = ((w - bw) / 2.0, bump + (h - bump) * 0.07);
    let mut s = format!(r##"<path d="{cut}" fill="#F1F1F1" stroke="#B5B5B5" stroke-width="0.3"/>"##);
    let mut d = String::new();
    // poševne črte, odrezane na robovih območja
    let step = (bh / 4.0).max(0.8);
    for i in 1..((bw + bh) / step).ceil() as usize {
        let k = i as f64 * step;
        let (a, b) = ((k - bh).max(0.0), k.min(bw));
        let _ = write!(d, "M{:.2},{:.2} L{:.2},{:.2} ", x0 + a, y0 + k - a, x0 + b, y0 + k - b);
    }
    let _ = write!(s, r##"<path d="{}" fill="none" stroke="#D2D2D2" stroke-width="0.2"/>"##, d.trim_end());
    let run = |size: f64| [Run { text: "predtiskano".into(), family: "barlow".into(), weight: 600, italic: false, size, tracking: 0.0, color: "#8A8A8A".into(), xscale: 1.0 }];
    let size = (bh * 0.55).min(bw * 0.8 / text::width(&run(1.0)).max(0.1));
    let run = run(size);
    let halo = Outline { color: "#F1F1F1", width: size * 0.35 };
    s.push_str(&text::place(&run, text::width(&run), |q| (w / 2.0 + q, y0 + bh / 2.0 + size * 0.25, 0.0), Some(&halo)));
    s
}

// ---------- skupno ----------

/// Kar prosti elementi potrebujejo od nalepke.
struct Sheet<'a> {
    o: &'a Options,
    v: &'a Values,
    problems: &'a mut Vec<String>,
    defs: &'a mut String,
    ids: &'a mut Ids,
}

/// Oznake (`id`) v telesu nalepke: s predpono, ponovljene dobijo številko.
struct Ids {
    prefix: String,
    used: HashMap<String, u32>,
}

impl Ids {
    fn new(o: &Options) -> Ids {
        let ok = |c: &char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
        Ids { prefix: o.id_prefix.chars().filter(ok).collect(), used: HashMap::new() }
    }
    fn get(&mut self, base: &str) -> String {
        let n = self.used.entry(base.to_string()).or_insert(0);
        *n += 1;
        if *n == 1 { format!("{}{base}", self.prefix) } else { format!("{}{base}-{n}", self.prefix) }
    }
}

/// Doda izris plasti in po potrebi njeno prosojnost.
fn push_layer(s: &mut String, opacity: f64, out: &str) {
    if opacity < 1.0 && !out.is_empty() {
        let _ = writeln!(s, r#"<g opacity="{opacity}">{out}</g>"#);
    } else {
        s.push_str(out);
    }
}

/// Velikost celice satovja, pri kateri na strani ni nesmiselno veliko celic.
fn safe_cell(cell: f64, w: f64, h: f64) -> f64 {
    cell.max((w * h / 100_000.0).sqrt())
}

/// Zaobljen pravokotnik kot pot; `hw`, `hh` sta polovični meri.
pub(crate) fn rect_path(cx: f64, cy: f64, hw: f64, hh: f64, r: f64) -> String {
    let (l, t, rt, b) = (cx - hw, cy - hh, cx + hw, cy + hh);
    if r <= 0.0 {
        return format!("M{l:.3},{t:.3} H{rt:.3} V{b:.3} H{l:.3} Z");
    }
    format!(
        "M{:.3},{t:.3} H{:.3} A{r:.3},{r:.3} 0 0 1 {rt:.3},{:.3} V{:.3} A{r:.3},{r:.3} 0 0 1 {:.3},{b:.3} H{:.3} A{r:.3},{r:.3} 0 0 1 {l:.3},{:.3} V{:.3} A{r:.3},{r:.3} 0 0 1 {:.3},{t:.3} Z",
        l + r, rt - r, t + r, b - r, rt - r, l + r, b - r, t + r, l + r
    )
}

pub(crate) fn ellipse_path(cx: f64, cy: f64, rx: f64, ry: f64) -> String {
    format!(
        "M{:.3},{cy:.3} A{rx:.3},{ry:.3} 0 1 1 {:.3},{cy:.3} A{rx:.3},{ry:.3} 0 1 1 {:.3},{cy:.3} Z",
        cx - rx, cx + rx, cx - rx
    )
}

fn paint(fill: &Option<String>, stroke: &Option<String>, width: f64, dash: Option<[f64; 2]>) -> String {
    let mut s = format!(r#"fill="{}""#, fill.as_deref().unwrap_or("none"));
    if let Some(c) = stroke {
        let _ = write!(s, r#" stroke="{c}" stroke-width="{width}""#);
        if let Some([a, b]) = dash {
            let _ = write!(s, r#" stroke-dasharray="{a} {b}""#);
        }
    }
    s
}

/// Zapiše preliv v `defs` in vrne sklic nanj. Koordinate so v okvirju lika.
fn gradient_fill(g: &Gradient, b: f64, defs: &mut String, ids: &mut Ids) -> String {
    let id = ids.get("grd");
    let stops = stops_svg(&g.stops, b);
    match g.kind {
        GradientKind::Linear => {
            let (sn, cs) = g.angle.to_radians().sin_cos();
            // črta preliva je dovolj dolga, da sta oba vogala v skrajnih barvah
            let k = (cs.abs() + sn.abs()) / 2.0;
            let _ = write!(
                defs,
                r#"<linearGradient id="{id}" x1="{:.4}" y1="{:.4}" x2="{:.4}" y2="{:.4}">{stops}</linearGradient>"#,
                0.5 - cs * k, 0.5 - sn * k, 0.5 + cs * k, 0.5 + sn * k
            );
        }
        GradientKind::Radial => {
            let _ = write!(defs, r#"<radialGradient id="{id}" cx="0.5" cy="0.5" r="0.5">{stops}</radialGradient>"#);
        }
    }
    format!("url(#{id})")
}

/// Polnilo lika: preliv ima prednost pred barvo.
fn shape_fill(fill: &Option<String>, style: &Style, defs: &mut String, ids: &mut Ids) -> Option<String> {
    style.gradient.as_ref().map(|g| gradient_fill(g, 0.0, defs, ids)).or_else(|| fill.clone())
}

/// Pot lika v okvirju w × h s središčem (cx, cy).
fn node_path(nodes: &[Node], closed: bool, cx: f64, cy: f64, w: f64, h: f64) -> String {
    let p = |q: [f64; 2]| format!("{:.3},{:.3}", cx + q[0] * w, cy + q[1] * h);
    let mut d = String::new();
    // vsak obris posebej (luknje v črkah so svoji obrisi)
    for part in nodes.chunk_by(|_, next| !next.start) {
        let first = part[0];
        let _ = write!(d, "{}M{}", if d.is_empty() { "" } else { " " }, p([first.x, first.y]));
        let segments = if closed { part.len() } else { part.len() - 1 };
        for i in 0..segments {
            let (a, z) = (part[i], part[(i + 1) % part.len()]);
            if a.hout.is_none() && z.hin.is_none() {
                let _ = write!(d, " L{}", p([z.x, z.y]));
            } else {
                let _ = write!(d, " C{} {} {}", p(a.hout.unwrap_or([a.x, a.y])), p(z.hin.unwrap_or([z.x, z.y])), p([z.x, z.y]));
            }
        }
        if closed {
            d.push_str(" Z");
        }
    }
    d
}

/// Najmanjši še zanesljivo berljiv modul kode (mm).
pub const MIN_MODULE_MM: f64 = 0.25;

/// Pravokotnik kot del poti.
fn module(d: &mut String, x: f64, y: f64, w: f64, h: f64) {
    let _ = write!(d, "M{x:.4},{y:.4}h{w:.4}v{h:.4}h{:.4}Z", -w);
}

/// Koda v okvirju w × h s središčem (cx, cy). Vrne risbo in velikost modula.
fn barcode_svg(symbology: Symbology, data: &str, (cx, cy, w, h): (f64, f64, f64, f64), color: &str, background: Option<&str>, hide_digits: bool) -> Result<(String, f64), String> {
    let (x0, y0) = (cx - w / 2.0, cy - h / 2.0);
    let mut bars = String::new();
    let mut digits_svg = String::new();
    let m = match symbology {
        Symbology::Qr => {
            let (n, dark) = barcode::qr(data)?;
            // mirni rob so 4 moduli na vsaki strani
            let m = w.min(h) / (n + 8) as f64;
            let (qx, qy) = (cx - n as f64 * m / 2.0, cy - n as f64 * m / 2.0);
            for (row, cells) in dark.chunks(n).enumerate() {
                let mut i = 0;
                while i < n {
                    let len = cells[i..].iter().take_while(|c| **c).count();
                    if len > 0 {
                        module(&mut bars, qx + i as f64 * m, qy + row as f64 * m, len as f64 * m, m);
                    }
                    i += len.max(1);
                }
            }
            m
        }
        Symbology::Ean13 | Symbology::Ean8 => {
            let len = if symbology == Symbology::Ean13 { 13 } else { 8 };
            let code = barcode::ean(data, len)?;
            let (left, right) = barcode::ean_quiet(len);
            let count = code.modules.len();
            let m = w / (left + count + right) as f64;
            let size = if hide_digits { 0.0 } else { (8.0 * m).min(h * 0.25) };
            let short = h - 0.95 * size;
            let half = if len == 13 { 6 } else { 4 };
            let middle = 3 + half * 7;
            let guard = |i: usize| i < 3 || i + 3 >= count || (middle..middle + 5).contains(&i);
            let mut i = 0;
            while i < count {
                if !code.modules[i] {
                    i += 1;
                    continue;
                }
                let start = i;
                while i < count && code.modules[i] && guard(i) == guard(start) {
                    i += 1;
                }
                let tall = if guard(start) { short + 0.5 * size } else { short };
                module(&mut bars, x0 + (left + start) as f64 * m, y0, (i - start) as f64 * m, tall);
            }
            if !hide_digits {
                let mut digit = |d: u8, at: f64| {
                    let run = [Run { text: d.to_string(), family: "jetbrains-mono".into(), weight: 500, italic: false, size, tracking: 0.0, color: color.into(), xscale: 1.0 }];
                    let tw = text::width(&run);
                    digits_svg.push_str(&text::place(&run, tw, |q| (x0 + at * m + q, y0 + h - 0.05 * size, 0.0), None));
                };
                let skip = len - 2 * half;
                if skip == 1 {
                    digit(code.digits[0], left as f64 - 5.0);
                }
                for k in 0..half {
                    digit(code.digits[skip + k], (left + 3 + 7 * k) as f64 + 3.5);
                    digit(code.digits[skip + half + k], (left + middle + 5 + 7 * k) as f64 + 3.5);
                }
            }
            m
        }
    };
    let back = background.map_or(String::new(), |c| format!("<rect x=\"{x0:.3}\" y=\"{y0:.3}\" width=\"{w:.3}\" height=\"{h:.3}\" fill=\"{c}\"/>\n"));
    Ok((format!("{back}<path d=\"{bars}\" fill=\"{color}\"/>\n{digits_svg}"), m))
}

/// Prosti elementi (slika, liki, črta, kode). `at` pretvori mere predloge v točko na strani
/// in krajevni zasuk (rad); `curved` = ravna črta v merah predloge je na strani lok.
fn free_element(layer: &Layer, at: impl Fn(f64, f64) -> (f64, f64, f64), curved: bool, sheet: &mut Sheet) -> Option<(String, Geom)> {
    let Sheet { o, v, problems, defs, ids } = sheet;
    let (el, style) = (&layer.el, &layer.style);
    let frame = |x: f64, y: f64, rotation: f64| {
        let (px, py, a) = at(x, y);
        let deg = rotation + a.to_degrees();
        let tr = if deg == 0.0 { String::new() } else { format!(r#" transform="rotate({deg:.3} {px:.3} {py:.3})""#) };
        (px, py, deg, tr)
    };
    match el {
        Element::Image { file, x, y, w, h, rotation } => {
            let (cx, cy, rot_deg, tr) = frame(*x, *y, *rotation);
            let geom = Geom::Box { cx, cy, w: *w, h: *h, rot_deg };
            let logo = v.get("logotip").map_or("", String::as_str);
            // čebelar brez logotipa: okvir ostane (v urejevalniku ga je mogoče izbrati), natisne se nič
            if file == PROFILE_LOGO && logo.is_empty() {
                return Some((String::new(), geom));
            }
            let file = if file == PROFILE_LOGO { logo } else { file.as_str() };
            let img = resolve_image(file, o.assets_dir.as_deref()).and_then(|p| styled_image(&p, cx, cy, *w, *h, style));
            let Some(img) = img else {
                problems.push(image_problem(file));
                return None;
            };
            let img = if tr.is_empty() { format!("{img}\n") } else { format!("<g{tr}>{img}</g>\n") };
            Some((img, geom))
        }
        Element::RectShape { x, y, w, h, corner_r, rotation, fill, stroke, stroke_width } => {
            let (cx, cy, rot_deg, tr) = frame(*x, *y, *rotation);
            let rx = if *corner_r > 0.0 { format!(r#" rx="{corner_r:.3}""#) } else { String::new() };
            let out = format!(
                "<rect x=\"{:.3}\" y=\"{:.3}\" width=\"{w:.3}\" height=\"{h:.3}\"{rx} {}{tr}/>\n",
                cx - w / 2.0, cy - h / 2.0, paint(&shape_fill(fill, style, defs, ids), stroke, *stroke_width, style.dash)
            );
            Some((out, Geom::Box { cx, cy, w: *w, h: *h, rot_deg }))
        }
        Element::EllipseShape { x, y, rx, ry, rotation, fill, stroke, stroke_width } => {
            let (cx, cy, rot_deg, tr) = frame(*x, *y, *rotation);
            let out = format!("<ellipse cx=\"{cx:.3}\" cy=\"{cy:.3}\" rx=\"{rx:.3}\" ry=\"{ry:.3}\" {}{tr}/>\n", paint(&shape_fill(fill, style, defs, ids), stroke, *stroke_width, style.dash));
            Some((out, Geom::Box { cx, cy, w: 2.0 * rx, h: 2.0 * ry, rot_deg }))
        }
        Element::LineShape { x1, y1, x2, y2, stroke, stroke_width, dash } => {
            let n = if curved { 48 } else { 1 };
            let pts: Vec<(f64, f64)> = (0..=n)
                .map(|i| {
                    let u = i as f64 / n as f64;
                    let (x, y, _) = at(x1 + (x2 - x1) * u, y1 + (y2 - y1) * u);
                    (x, y)
                })
                .collect();
            let d: Vec<String> = pts.iter().map(|(x, y)| format!("{x:.3},{y:.3}")).collect();
            let da = dash.map_or(String::new(), |[a, b]| format!(r#" stroke-dasharray="{a} {b}""#));
            let out = format!("<path d=\"M{}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"{stroke_width}\"{da}/>\n", d.join(" L"));
            // okvir vzdolž tetive od prve do zadnje točke
            let (a, b) = (pts[0], pts[n]);
            let ang = (b.1 - a.1).atan2(b.0 - a.0);
            let (sn, cs) = ang.sin_cos();
            let (mut lo, mut hi) = ((f64::INFINITY, f64::INFINITY), (f64::NEG_INFINITY, f64::NEG_INFINITY));
            for (x, y) in &pts {
                let (dx, dy) = (x - a.0, y - a.1);
                let (u, w) = (dx * cs + dy * sn, dy * cs - dx * sn);
                lo = (lo.0.min(u), lo.1.min(w));
                hi = (hi.0.max(u), hi.1.max(w));
            }
            let (mu, mw) = ((lo.0 + hi.0) / 2.0, (lo.1 + hi.1) / 2.0);
            let geom = Geom::Box {
                cx: a.0 + mu * cs - mw * sn,
                cy: a.1 + mu * sn + mw * cs,
                w: hi.0 - lo.0,
                h: hi.1 - lo.1 + stroke_width,
                rot_deg: ang.to_degrees(),
            };
            Some((out, geom))
        }
        Element::Path { x, y, w, h, rotation, closed, fill, stroke, stroke_width, points } => {
            let (cx, cy, rot_deg, tr) = frame(*x, *y, *rotation);
            let fill = if *closed { shape_fill(fill, style, defs, ids) } else { fill.clone() };
            let d = node_path(points, *closed, cx, cy, *w, *h);
            let out = if d.is_empty() {
                String::new()
            } else {
                let rule = if style.even_odd { " fill-rule=\"evenodd\"" } else { "" };
                format!("<path d=\"{d}\" {}{rule} stroke-linejoin=\"round\"{tr}/>\n", paint(&fill, stroke, *stroke_width, style.dash))
            };
            Some((out, Geom::Box { cx, cy, w: *w, h: *h, rot_deg }))
        }
        Element::Barcode { x, y, w, h, rotation, symbology, data, color, background, hide_digits } => {
            let (cx, cy, rot_deg, tr) = frame(*x, *y, *rotation);
            let geom = Geom::Box { cx, cy, w: *w, h: *h, rot_deg };
            match barcode_svg(*symbology, &subst(data, v), (cx, cy, *w, *h), color, background.as_deref(), *hide_digits) {
                Ok((svg, m)) => {
                    if m < MIN_MODULE_MM {
                        problems.push("Koda je premajhna za zanesljivo branje, povečaj jo.".into());
                    }
                    let svg = if tr.is_empty() { svg } else { format!("<g{tr}>{svg}</g>\n") };
                    Some((svg, geom))
                }
                // neveljavna vsebina: nič ne narišemo, plast pa ostane izbirljiva
                Err(e) => {
                    problems.push(e);
                    Some((String::new(), geom))
                }
            }
        }
        _ => None,
    }
}

// ---------- obris pravokotne in ovalne nalepke ----------

/// Obris, pomaknjen navznoter, kot gost zaprt mnogokotnik v smeri urinega kazalca, in njegova pot.
/// (hw, hh) sta polovični meri reza, (top, bottom, side) odmiki.
fn inset_outline(shape: &Shape, cx: f64, cy: f64, (top, bottom, side): (f64, f64, f64)) -> (Vec<(f64, f64)>, String) {
    let (hw, hh, corner, ellipse) = match *shape {
        Shape::Rect { width, height, corner_r, .. } => (width / 2.0, height / 2.0, corner_r, false),
        Shape::Ellipse { width, height, .. } => (width / 2.0, height / 2.0, 0.0, true),
        Shape::Jar { .. } => return Jar::of(shape).map(|g| (g.inset_points((top, bottom, side)), g.inset_path((top, bottom, side)))).unwrap_or_default(),
        _ => return (Vec::new(), String::new()),
    };
    // od nalepke mora vedno še kaj ostati
    let side = side.min(hw - 0.1);
    let top = top.min(2.0 * hh - 0.2);
    let bottom = bottom.min(2.0 * hh - 0.2 - top);
    let (ix, iy) = (hw - side, hh - (top + bottom) / 2.0);
    let cy = cy + (top - bottom) / 2.0;
    const N: usize = 90;
    if ellipse {
        let pts = (0..4 * N)
            .map(|i| {
                let a = 2.0 * PI * i as f64 / (4 * N) as f64;
                (cx + ix * a.sin(), cy - iy * a.cos())
            })
            .collect();
        return (pts, ellipse_path(cx, cy, ix, iy));
    }
    let r = (corner - side.max(top).max(bottom)).clamp(0.0, ix.min(iy));
    let mut pts = Vec::new();
    for (sx, sy, start) in [(1.0, -1.0, 0.0), (1.0, 1.0, 90.0), (-1.0, 1.0, 180.0), (-1.0, -1.0, 270.0f64)] {
        let steps = if r > 0.0 { N } else { 0 };
        for i in 0..=steps {
            let a = (start + 90.0 * i as f64 / steps.max(1) as f64).to_radians();
            pts.push((cx + sx * (ix - r) + r * a.sin(), cy + sy * (iy - r) - r * a.cos()));
        }
    }
    (pts, rect_path(cx, cy, ix, iy, r))
}

/// Največ pik ali zobcev po obodu.
const MAX_AROUND: usize = 2000;

/// `n` enako razmaknjenih točk po zaprtem obodu (prva točka je ponovljena na koncu `pts`).
pub(crate) fn evenly(pts: &[(f64, f64)], n: usize) -> Vec<(f64, f64)> {
    let seg: Vec<f64> = pts.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).collect();
    let total: f64 = seg.iter().sum();
    let step = total / n as f64;
    let mut out = Vec::with_capacity(n);
    let (mut acc, mut i) = (0.0, 0usize);
    for k in 0..n {
        let target = k as f64 * step;
        while i + 1 < seg.len() && acc + seg[i] < target {
            acc += seg[i];
            i += 1;
        }
        let u = if seg[i] > 0.0 { (target - acc) / seg[i] } else { 0.0 };
        out.push((pts[i].0 + (pts[i + 1].0 - pts[i].0) * u, pts[i].1 + (pts[i + 1].1 - pts[i].1) * u));
    }
    out
}

pub(crate) fn length(pts: &[(f64, f64)]) -> f64 {
    pts.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum()
}

/// Zobčast obod iz zaprtega mnogokotnika: vsaka druga točka je pomaknjena za `tooth` navznoter.
fn zigzag_closed(mut pts: Vec<(f64, f64)>, pitch: f64, tooth: f64) -> Vec<(f64, f64)> {
    let Some(first) = pts.first().copied() else { return Vec::new() };
    pts.push(first);
    let mut n = ((length(&pts) / pitch) as usize).clamp(4, MAX_AROUND);
    n += n % 2;
    let out = evenly(&pts, n);
    (0..n)
        .map(|k| {
            let (x, y) = out[k];
            if k % 2 == 1 {
                let (px, py) = out[k - 1];
                let (nx, ny) = out[(k + 1) % n];
                let (tx, ty) = (nx - px, ny - py);
                let l = tx.hypot(ty).max(1e-9);
                // obod teče v smeri urinega kazalca, zato je notranja normala (-ty, tx)
                (x - ty / l * tooth, y + tx / l * tooth)
            } else {
                (x, y)
            }
        })
        .collect()
}

/// Okvir od (x0, y0) do (x1, y1).
fn span_box(x0: f64, y0: f64, x1: f64, y1: f64) -> Geom {
    Geom::Box { cx: (x0 + x1) / 2.0, cy: (y0 + y1) / 2.0, w: x1 - x0, h: y1 - y0, rot_deg: 0.0 }
}

/// Lega črtne čebelice (skrajne točke risbe v `outline_bee`).
fn outline_bee_geom(cx: f64, cy: f64, s: f64) -> Geom {
    span_box(cx - 2.38 * s, cy - 2.49 * s, cx + 2.38 * s, cy + 2.14 * s)
}

// ---------- okrogla, pravokotna, ovalna, za kozarec ----------

fn chord(dy: f64, r: f64) -> f64 {
    2.0 * (r * r - dy * dy).max(0.0).sqrt()
}

/// Nalepka, pri kateri so mere elementov od središča.
fn centred(t: &Template, v: &Values, o: &Options) -> Rendered {
    let b = o.brightness;
    // polovični meri reza in preliv
    let (hw, hh, bleed) = match t.shape {
        Shape::Round { diameter, bleed, .. } => (diameter / 2.0, diameter / 2.0, bleed),
        Shape::Rect { width, height, bleed, .. } | Shape::Ellipse { width, height, bleed } | Shape::Jar { width, height, bleed, .. } => {
            (width / 2.0, height / 2.0, bleed)
        }
        Shape::Amphora { width, .. } => (width / 2.0, width / 2.0, 0.0),
    };
    let jar = Jar::of(&t.shape);
    let is_round = t.is_round();
    // izhodišče elementov na strani in višina strani: izboklina stran podaljša samo navzgor
    let (cx, cy) = (hw + bleed, hh + bleed + jar.map_or(0.0, |g| g.bump_above()));
    let page_h = cy + (hh + bleed);
    let ptc = |r: f64, th: f64| (cx + r * th.sin(), cy - r * th.cos());
    let cut = match t.shape {
        Shape::Rect { corner_r, .. } => rect_path(cx, cy, hw, hh, corner_r),
        Shape::Round { .. } => format!(
            "M{:.3},{cy:.3} A{hw},{hw} 0 1 1 {:.3},{cy:.3} A{hw},{hw} 0 1 1 {:.3},{cy:.3} Z",
            cx - hw, cx + hw, cx - hw
        ),
        Shape::Jar { .. } => jar.map_or(String::new(), |g| g.cut()),
        _ => ellipse_path(cx, cy, hw, hh),
    };
    // polje satovja, pot notranje črte in polmer polja (samo okrogla)
    let (area, line_d, clip_r) = match t.shape {
        Shape::Round { inner_r, open_deg, low_r, .. } if inner_r > 0.0 => {
            if open_deg > 0.0 && low_r > inner_r {
                let a = open_deg.to_radians();
                let (x1, y1) = ptc(inner_r, -a);
                let (x2, y2) = ptc(inner_r, a);
                let (x3, y3) = ptc(low_r, a);
                let (x4, y4) = ptc(low_r, -a);
                (
                    format!("M{x1:.3},{y1:.3} A{inner_r},{inner_r} 0 1 1 {x2:.3},{y2:.3} L{x3:.3},{y3:.3} A{low_r},{low_r} 0 0 1 {x4:.3},{y4:.3} Z"),
                    Some(format!("M{x1:.3},{y1:.3} A{inner_r},{inner_r} 0 1 1 {x2:.3},{y2:.3}")),
                    low_r,
                )
            } else {
                let d = format!(
                    "M{:.3},{cy:.3} A{inner_r},{inner_r} 0 1 1 {:.3},{cy:.3} A{inner_r},{inner_r} 0 1 1 {:.3},{cy:.3} Z",
                    cx - inner_r, cx + inner_r, cx - inner_r
                );
                (d.clone(), Some(d), inner_r)
            }
        }
        _ => (cut.clone(), None, hw),
    };
    // pravokotna in ovalna: notranja črta je obris, pomaknjen navznoter
    let inner_of = |top, bottom, side| inset_outline(&t.shape, cx, cy, (top, bottom, side));

    let mut warnings = Vec::new();
    let mut prints = Vec::new();
    let mut problems = Vec::new();
    // najprej izmeri vsa besedila (čebelice se postavijo glede na širino podnaslova)
    let mut laid: Vec<Option<Laid>> = Vec::new();
    let mut widths: HashMap<&str, f64> = HashMap::new();
    for layer in &t.elements {
        let Element::Text(te) = &layer.el else {
            laid.push(None);
            continue;
        };
        // skrito besedilo ohrani svojo širino (sidro čebelic), opozoril pa ne daje
        let mut hidden = Vec::new();
        let l = lay(te, v, centred_room(te, jar.as_ref()), if layer.visible { &mut warnings } else { &mut hidden });
        if let Some(l) = &l {
            if layer.visible && layer.opacity > 0.0 {
                prints.push(printed(te, v, l));
            }
            if !te.id.is_empty() {
                widths.insert(te.id.as_str(), l.total);
            }
        }
        laid.push(l);
    }

    let mut ids = Ids::new(o);
    let inner_id = ids.get("inner");
    let mut defs = format!(r#"<clipPath id="{inner_id}"><path d="{area}"/></clipPath>"#);
    let mut s = String::new();
    let mut items = Vec::with_capacity(t.elements.len());
    let mut hints = String::new();
    for (layer, laid) in t.elements.iter().zip(laid) {
        if !layer.visible {
            items.push(None);
            continue;
        }
        if let Element::Image { file, x, y, w, h, .. } = &layer.el {
            if file == PROFILE_LOGO && v.get("logotip").is_none_or(|l| l.is_empty()) {
                hints.push_str(&logo_hint(cx + x, cy + y, *w, *h));
            }
        }
        let mut out = String::new();
        let geom = match &layer.el {
            Element::Background { color, stops } => {
                let fill = if let Some(g) = &layer.style.gradient {
                    gradient_fill(g, b, &mut defs, &mut ids)
                } else if stops.is_empty() {
                    adjust(color, b)
                } else {
                    let id = ids.get("bgg");
                    let place = match t.shape {
                        Shape::Round { .. } => format!(r#"cx="{cx}" cy="{cy}" r="{cx}" gradientUnits="userSpaceOnUse""#),
                        Shape::Rect { .. } | Shape::Jar { .. } => format!(r#"cx="{cx:.3}" cy="{cy:.3}" r="{:.3}" gradientUnits="userSpaceOnUse""#, cx.hypot(cy)),
                        // eliptični preliv: enotski krog, raztegnjen na nalepko
                        _ => format!(r#"cx="0" cy="0" r="1" gradientUnits="userSpaceOnUse" gradientTransform="translate({cx:.3} {cy:.3}) scale({cx:.3} {cy:.3})""#),
                    };
                    let _ = write!(defs, r#"<radialGradient id="{id}" {place}>{}</radialGradient>"#, stops_svg(stops, b));
                    format!("url(#{id})")
                };
                let _ = match t.shape {
                    Shape::Round { .. } => writeln!(out, r#"<circle cx="{cx}" cy="{cy}" r="{cx}" fill="{fill}"/>"#),
                    Shape::Rect { corner_r, .. } => {
                        let r = if corner_r > 0.0 { corner_r + bleed } else { 0.0 };
                        writeln!(out, r#"<path d="{}" fill="{fill}"/>"#, rect_path(cx, cy, cx, cy, r))
                    }
                    Shape::Jar { .. } => writeln!(out, r#"<path d="{}" fill="{fill}"/>"#, jar.map_or(String::new(), |g| g.grown(bleed))),
                    _ => writeln!(out, r#"<path d="{}" fill="{fill}"/>"#, ellipse_path(cx, cy, cx, cy)),
                };
                Some(Geom::Whole)
            }
            Element::Field { stops, r_base, r_tip, teeth, .. } if is_round => {
                let id = ids.get("fld");
                let _ = write!(defs, r#"<radialGradient id="{id}" cx="{cx:.1}" cy="{cy:.1}" r="{hw:.1}" gradientUnits="userSpaceOnUse">{}</radialGradient>"#, stops_svg(stops, b));
                let n = (*teeth).max(3);
                let pts: Vec<String> = (0..2 * n)
                    .map(|i| {
                        let th = PI * i as f64 / n as f64;
                        let r = if i % 2 == 1 { *r_tip } else { *r_base };
                        let (x, y) = ptc(r, th);
                        format!("{x:.3},{y:.3}")
                    })
                    .collect();
                let _ = writeln!(out, r#"<path d="M{} Z" fill="url(#{id})"/>"#, pts.join(" L"));
                Some(Geom::Whole)
            }
            Element::Dots { color, dot_r, r, count, .. } if is_round => {
                let col = adjust(color, b);
                for i in 0..*count {
                    let th = 2.0 * PI * (i as f64 + 0.5) / *count as f64;
                    let (x, y) = ptc(*r, th);
                    let _ = writeln!(out, r#"<circle cx="{x:.3}" cy="{y:.3}" r="{dot_r}" fill="{col}"/>"#);
                }
                Some(Geom::Whole)
            }
            // pravokotna in ovalna: okrasi sledijo obrisu; zapis samo z merami kroga (brez odmikov) tu ne velja
            Element::Field { stops, inset, pitch, tooth, .. } if *pitch > 0.0 => {
                let id = ids.get("fld");
                let _ = write!(defs, r#"<radialGradient id="{id}" cx="{cx:.3}" cy="{cy:.3}" r="{:.3}" gradientUnits="userSpaceOnUse">{}</radialGradient>"#, hw.hypot(hh), stops_svg(stops, b));
                let (outline, _) = inner_of(*inset, *inset, *inset);
                let pts: Vec<String> = zigzag_closed(outline, pitch.max(0.3), *tooth).iter().map(|(x, y)| format!("{x:.3},{y:.3}")).collect();
                let _ = writeln!(out, r#"<path d="M{} Z" fill="url(#{id})"/>"#, pts.join(" L"));
                Some(Geom::Whole)
            }
            Element::Dots { color, dot_r, inset, pitch, .. } if *pitch > 0.0 => {
                let col = adjust(color, b);
                let (mut outline, _) = inner_of(*inset, *inset, *inset);
                if let Some(first) = outline.first().copied() {
                    outline.push(first);
                    let n = ((length(&outline) / pitch.max(0.3)).round() as usize).clamp(4, MAX_AROUND);
                    for (x, y) in evenly(&outline, n) {
                        let _ = writeln!(out, r#"<circle cx="{x:.3}" cy="{y:.3}" r="{dot_r}" fill="{col}"/>"#);
                    }
                }
                Some(Geom::Whole)
            }
            Element::Honeycomb { cell, color, stroke_width, .. } => {
                let a = safe_cell(*cell, 2.0 * cx, 2.0 * cy);
                let (w, h) = (3f64.sqrt() * a, 1.5 * a);
                let _ = write!(out, r#"<g clip-path="url(#{inner_id})" fill="none" stroke="{}" stroke-width="{}">"#, adjust(color, b), stroke_width);
                for j in -2..(2.0 * cy / h) as i32 + 3 {
                    for i in -2..(2.0 * cx / w) as i32 + 3 {
                        let x = i as f64 * w + if j.rem_euclid(2) == 1 { w / 2.0 } else { 0.0 };
                        let y = j as f64 * h;
                        // oddaljenost od središča: 1 = rob polja
                        let u = if is_round {
                            let d = (x - cx).hypot(y - cy);
                            if d > clip_r + a {
                                continue;
                            }
                            d / clip_r
                        } else {
                            ((x - cx) / hw).hypot((y - cy) / hh)
                        };
                        let op = (0.22 + 0.45 * u.powi(2)).min(0.7);
                        let _ = write!(out, r#"<polygon points="{}" opacity="{op:.2}"/>"#, hex_pts(x, y, a));
                    }
                }
                out.push_str("</g>\n");
                Some(Geom::Whole)
            }
            Element::InnerLine { color, width, opacity, top, bottom, side } if !is_round && top.max(*bottom).max(*side) > 0.0 => {
                let op = if *opacity < 1.0 { format!(r#" opacity="{opacity}""#) } else { String::new() };
                let _ = writeln!(out, r#"<path d="{}" fill="none" stroke="{color}" stroke-width="{width}"{op}/>"#, inner_of(*top, *bottom, *side).1);
                Some(Geom::Whole)
            }
            Element::InnerLine { color, width, opacity, .. } => line_d.as_ref().map(|line_d| {
                let op = if *opacity < 1.0 { format!(r#" opacity="{opacity}""#) } else { String::new() };
                let _ = writeln!(out, r#"<path d="{line_d}" fill="none" stroke="{color}" stroke-width="{width}" stroke-linecap="round"{op}/>"#);
                Geom::Whole
            }),
            Element::Bees { anchor, gap, y, scale, trail: tr } => {
                // brez podnaslova čebelici ostaneta na običajnem mestu
                let w = widths.get(anchor.as_str()).copied().unwrap_or(18.0);
                let (xl, xr, yy) = (cx - w / 2.0 - gap, cx + w / 2.0 + gap, cy + y);
                if *tr {
                    out.push_str(&trail(xl, yy, false));
                    out.push_str(&trail(xr, yy, true));
                }
                out.push_str(&color_bee(xl, yy, *scale, false));
                out.push_str(&color_bee(xr, yy, *scale, true));
                let (side, low) = if *tr { ((2.6 * scale).max(4.2), (1.3 * scale).max(3.1)) } else { (2.6 * scale, 1.3 * scale) };
                Some(span_box(xl - side, yy - 2.4 * scale, xr + side, yy + low))
            }
            Element::BeeOutline { color, scale, x, y, .. } => {
                out.push_str(&outline_bee(cx + x, cy + y, *scale, color));
                Some(outline_bee_geom(cx + x, cy + y, *scale))
            }
            Element::Text(te) => laid.map(|l| {
                if matches!(te.place, Place::ArcTop | Place::ArcBottom) && te.r < MIN_ARC_R {
                    problems.push("Polmer kroga za besedilo v krogu je premajhen.".into());
                }
                match te.place {
                    Place::Line | Place::Arc => straight_text(te, &l, cx + te.x, cy + te.y, &mut out),
                    Place::ArcTop | Place::ArcBottom => {
                        circle_text(te, &l, (cx + te.cx, cy + te.cy), te.center_deg.to_radians(), te.place == Place::ArcBottom, &mut out)
                    }
                }
            }),
            Element::Image { .. } | Element::RectShape { .. } | Element::EllipseShape { .. } | Element::LineShape { .. } | Element::Path { .. } | Element::Barcode { .. } => {
                let mut sheet = Sheet { o, v, problems: &mut problems, defs: &mut defs, ids: &mut ids };
                free_element(layer, |x, y| (cx + x, cy + y, 0.0), false, &mut sheet).map(|(svg, geom)| {
                    out.push_str(&svg);
                    geom
                })
            }
            Element::Ornament { kind, color, color2 } => {
                let inset = |d: f64| match t.shape {
                    Shape::Round { .. } => (0..360).map(|i| ptc(cx - bleed - d, f64::from(i).to_radians())).collect(),
                    _ => inner_of(d, d, d).0,
                };
                let frame = crate::ornaments::Frame { inset: &inset, cx, cy: page_h / 2.0, w: 2.0 * cx, h: page_h, round: is_round };
                let art = crate::ornaments::draw(*kind, &frame, &adjust(color, b), &adjust(color2, b));
                // okrasek gre do konca preliva, ne le do notranjega polja
                let paper = match t.shape {
                    Shape::Round { .. } => ellipse_path(cx, cy, cx, cy),
                    Shape::Jar { .. } => jar.map_or(String::new(), |g| g.grown(bleed)),
                    Shape::Rect { corner_r, .. } => rect_path(cx, cy, cx, cy, if corner_r > 0.0 { corner_r + bleed } else { 0.0 }),
                    _ => ellipse_path(cx, cy, cx, cy),
                };
                let id = ids.get("orn");
                let _ = write!(defs, r#"<clipPath id="{id}"><path d="{paper}"/></clipPath>"#);
                let _ = writeln!(out, r#"<g clip-path="url(#{id})">{art}</g>"#);
                Some(Geom::Whole)
            }
            Element::Field { .. } | Element::Dots { .. } | Element::CutOutline { .. } | Element::Traces { .. } => None,
        };
        push_layer(&mut s, layer.opacity, &out);
        items.push(geom);
    }
    Rendered { body: format!("<defs>{defs}</defs>\n{s}"), w: 2.0 * cx, h: page_h, cut, warnings, prints, items, problems, overprint: false, placeholder: String::new(), shape: t.shape.clone(), hints }
}

/// Okvir z napisom na mestu logotipa, dokler ga čebelar nima.
fn logo_hint(cx: f64, cy: f64, w: f64, h: f64) -> String {
    let size = (w / 9.0).clamp(1.0, 4.0);
    let toml = format!(
        "id = \"\"\nplace = \"line\"\nmax_width = {w}\nruns = [{{ text = \"tu pride logotip\", font = \"nunito\", weight = 700, size = {size}, color = \"#5F5F5F\" }}]"
    );
    let mut out = format!(
        "<rect x=\"{:.3}\" y=\"{:.3}\" width=\"{w:.3}\" height=\"{h:.3}\" rx=\"1\" fill=\"#FFFFFF\" fill-opacity=\"0.7\" stroke=\"#7A7A7A\" stroke-width=\"0.25\" stroke-dasharray=\"1.2 0.8\"/>\n",
        cx - w / 2.0,
        cy - h / 2.0
    );
    if let Ok(te) = toml::from_str::<TextEl>(&toml) {
        let mut ignored = Vec::new();
        if let Some(l) = lay(&te, &Values::new(), Some(w * 0.9), &mut ignored) {
            straight_text(&te, &l, cx, cy + size * 0.35, &mut out);
        }
    }
    out
}

/// Najmanjši polmer kroga za besedilo (mm).
const MIN_ARC_R: f64 = 0.5;

// ---------- amfora ----------

/// Geometrija odseka kolobarja.
pub struct Amph {
    pub half: f64,
    pub r_out: f64,
    pub r_in: f64,
    pub cx: f64,
    pub cy: f64,
    pub page_w: f64,
    pub page_h: f64,
}

impl Amph {
    pub fn new(width: f64, m: f64) -> Self {
        // mere iz datoteke so nezaupljive
        let (width, m) = (num(width, 5.0, MAX_LABEL_MM, 78.0), num(m, 0.0, 50.0, 1.0));
        let half = (840.0f64 / 3324.0).atan();
        let r_out = width / 2.0 / half.sin();
        let r_in = r_out * 2477.5 / 3428.0;
        let cx = r_out * half.sin() + m;
        let cy = r_out + m;
        Amph { half, r_out, r_in, cx, cy, page_w: 2.0 * cx, page_h: cy - r_in * half.cos() + m }
    }
    pub fn depth(&self) -> f64 {
        self.r_out - self.r_in
    }
    /// a = kot od navpičnice, + v desno
    pub fn pt(&self, r: f64, a: f64) -> (f64, f64) {
        (self.cx + r * a.sin(), self.cy - r * a.cos())
    }
    pub fn sector(&self, ro: f64, ri: f64, half: f64) -> String {
        let (x1, y1) = self.pt(ro, -half);
        let (x2, y2) = self.pt(ro, half);
        let (x3, y3) = self.pt(ri, half);
        let (x4, y4) = self.pt(ri, -half);
        format!("M{x1:.3},{y1:.3} A{ro:.3},{ro:.3} 0 0 1 {x2:.3},{y2:.3} L{x3:.3},{y3:.3} A{ri:.3},{ri:.3} 0 0 0 {x4:.3},{y4:.3} Z")
    }
    pub fn cut(&self) -> String {
        self.sector(self.r_out, self.r_in, self.half)
    }
    fn side_angle(&self, r: f64, ds: f64) -> f64 {
        self.half - (ds / r).clamp(-1.0, 1.0).asin()
    }
    /// Odmiki, pri katerih od nalepke še kaj ostane.
    fn safe_inset(&self, dt: f64, db: f64, ds: f64) -> (f64, f64, f64) {
        let dt = dt.min(self.depth() - 0.1);
        (dt, db.min(self.depth() - 0.1 - dt), ds.min(self.r_in * self.half.sin() * 0.98))
    }
    /// oblika nalepke, zamaknjena navznoter (stranice vzporedno)
    fn inset_path(&self, dt: f64, db: f64, ds: f64) -> String {
        let (dt, db, ds) = self.safe_inset(dt, db, ds);
        let (ro, ri) = (self.r_out - dt, self.r_in + db);
        let (a1, a2) = (self.side_angle(ro, ds), self.side_angle(ri, ds));
        let (x1, y1) = self.pt(ro, -a1);
        let (x2, y2) = self.pt(ro, a1);
        let (x3, y3) = self.pt(ri, a2);
        let (x4, y4) = self.pt(ri, -a2);
        format!("M{x1:.3},{y1:.3} A{ro:.3},{ro:.3} 0 0 1 {x2:.3},{y2:.3} L{x3:.3},{y3:.3} A{ri:.3},{ri:.3} 0 0 0 {x4:.3},{y4:.3} Z")
    }
    /// uporabna dolžina loka na polmeru r
    fn avail(&self, r: f64, margin: f64) -> f64 {
        2.0 * (self.half - (margin / r).clamp(-1.0, 1.0).asin()) * r
    }
    /// točke po obodu, zamaknjenem za dt/db/ds, z razmikom približno `pitch`
    fn contour(&self, dt: f64, db: f64, ds: f64, pitch: f64) -> Vec<(f64, f64)> {
        let (dt, db, ds) = self.safe_inset(dt, db, ds);
        let (ro, ri) = (self.r_out - dt, self.r_in + db);
        let top = 2.0 * self.side_angle(ro, ds) * ro;
        let side = ro - ri;
        let bot = 2.0 * self.side_angle(ri, ds) * ri;
        let mut pts = Vec::new();
        for (edge, len) in [(0, top), (1, side), (2, bot), (3, side)] {
            let mut n = ((len / pitch).round_ties_even() as i64).max(2);
            if n % 2 == 1 {
                n += 1;
            }
            for i in 0..n {
                let u = i as f64 / n as f64;
                pts.push(match edge {
                    0 => {
                        let a = self.side_angle(ro, ds);
                        self.pt(ro, -a + 2.0 * a * u)
                    }
                    1 => {
                        let r = ro + (ri - ro) * u;
                        self.pt(r, self.side_angle(r, ds))
                    }
                    2 => {
                        let a = self.side_angle(ri, ds);
                        self.pt(ri, a - 2.0 * a * u)
                    }
                    _ => {
                        let r = ri + (ro - ri) * u;
                        self.pt(r, -self.side_angle(r, ds))
                    }
                });
            }
        }
        pts
    }
    /// zobčast obod: vsaka druga točka je pomaknjena za `tooth` navznoter
    fn zigzag(&self, d: f64, pitch: f64, tooth: f64) -> Vec<(f64, f64)> {
        zigzag_closed(self.contour(d, d, d, pitch / 4.0), pitch, tooth)
    }
}

fn amphora(t: &Template, g: &Amph, v: &Values, o: &Options) -> Rendered {
    let b = o.brightness;
    let mut warnings = Vec::new();
    let mut prints = Vec::new();
    let mut problems = Vec::new();
    let mut laid: Vec<Option<Laid>> = Vec::new();
    // id -> (širina, zamik, globina)
    let mut info: HashMap<&str, (f64, f64, f64)> = HashMap::new();
    for layer in &t.elements {
        let Element::Text(te) = &layer.el else {
            laid.push(None);
            continue;
        };
        let mut hidden = Vec::new();
        let l = lay(te, v, amphora_room(g, te), if layer.visible { &mut warnings } else { &mut hidden });
        if let Some(l) = &l {
            if layer.visible && layer.opacity > 0.0 {
                prints.push(printed(te, v, l));
            }
            if !te.id.is_empty() {
                info.insert(te.id.as_str(), (l.total, te.offset, amphora_text_d(g, te)));
            }
        }
        laid.push(l);
    }

    // mere prostih elementov (vzdolž loka, globina) -> točka na strani in zasuk
    let at = |x: f64, y: f64| {
        let r = (g.r_out - y).max(1.0);
        let phi = x / r;
        let (px, py) = g.pt(r, phi);
        (px, py, phi)
    };

    let lab = g.cut();
    let mut ids = Ids::new(o);
    let lab_id = ids.get("lab");
    let mut defs = format!(r#"<clipPath id="{lab_id}"><path d="{lab}"/></clipPath>"#);
    let mut s = String::new();
    let mut n_clip = 0;
    let mut items = Vec::with_capacity(t.elements.len());
    for (layer, laid) in t.elements.iter().zip(laid) {
        if !layer.visible {
            items.push(None);
            continue;
        }
        let mut out = String::new();
        let geom = match &layer.el {
            Element::Background { color, stops } => {
                let fill = if let Some(gr) = &layer.style.gradient {
                    gradient_fill(gr, b, &mut defs, &mut ids)
                } else if stops.is_empty() {
                    adjust(color, b)
                } else {
                    let id = ids.get("bgg");
                    let _ = write!(defs, r#"<radialGradient id="{id}" gradientUnits="userSpaceOnUse" cx="{:.2}" cy="{:.2}" r="{:.2}">{}</radialGradient>"#,
                        g.cx, g.page_h * 0.48, g.page_w * 0.62, stops_svg(stops, b));
                    format!("url(#{id})")
                };
                let _ = writeln!(out, r#"<g clip-path="url(#{lab_id})"><path d="{}" fill="{fill}"/></g>"#, g.sector(g.r_out + 3.0, g.r_in - 3.0, g.half + 0.05));
                Some(Geom::Whole)
            }
            Element::Field { stops, inset, pitch, tooth, .. } => {
                let id = ids.get("fld");
                let _ = write!(defs, r#"<radialGradient id="{id}" gradientUnits="userSpaceOnUse" cx="{:.2}" cy="{:.2}" r="{:.2}">{}</radialGradient>"#,
                    g.cx, g.page_h * 0.5, g.page_w * 0.6, stops_svg(stops, b));
                let pts: Vec<String> = g.zigzag(*inset, pitch.max(0.3), *tooth).iter().map(|(x, y)| format!("{x:.3},{y:.3}")).collect();
                let _ = writeln!(out, r#"<g clip-path="url(#{lab_id})"><path d="M{} Z" fill="url(#{id})"/></g>"#, pts.join(" L"));
                Some(Geom::Whole)
            }
            Element::Dots { color, dot_r, inset, pitch, .. } => {
                let col = adjust(color, b);
                let _ = write!(out, r#"<g clip-path="url(#{lab_id})">"#);
                for (x, y) in g.contour(*inset, *inset, *inset, pitch.max(0.3)) {
                    let _ = write!(out, r#"<circle cx="{x:.3}" cy="{y:.3}" r="{dot_r}" fill="{col}"/>"#);
                }
                out.push_str("</g>\n");
                Some(Geom::Whole)
            }
            Element::Honeycomb { mode, cell, color, stroke_width, fill, clip } => {
                let clip_id = match clip {
                    Some([ct, cb, cs]) => {
                        n_clip += 1;
                        let id = ids.get(&format!("hc{n_clip}"));
                        let _ = write!(defs, r#"<clipPath id="{id}"><path d="{}"/></clipPath>"#, g.inset_path(*ct, *cb, *cs));
                        id
                    }
                    None => lab_id.clone(),
                };
                let a = safe_cell(*cell, g.page_w, g.page_h);
                let (w, h) = (3f64.sqrt() * a, 1.5 * a);
                let rows = (g.page_h / h) as i32 + 3;
                let cols = (g.page_w / w) as i32 + 3;
                let mut rnd = PyRandom::new(7);
                let (mut cells, mut fills) = (String::new(), String::new());
                for j in -1..rows {
                    for i in -1..cols {
                        let x = i as f64 * w + if j.rem_euclid(2) == 1 { w / 2.0 } else { 0.0 };
                        let y = j as f64 * h;
                        let dx = (x - g.cx).abs() / (g.page_w / 2.0);
                        match mode {
                            HoneyMode::Clusters | HoneyMode::Radial => {
                                let dl = ((x - (g.cx - 20.0)) / 22.0).hypot((y - g.page_h * 0.55) / 18.0);
                                let dr = ((x - (g.cx + 20.0)) / 22.0).hypot((y - g.page_h * 0.55) / 18.0);
                                let dm = dl.min(dr);
                                if dm > 1.0 {
                                    continue;
                                }
                                let op = 0.55 * (1.0 - dm).powf(0.6);
                                let _ = write!(cells, r#"<polygon points="{}" opacity="{op:.2}"/>"#, hex_pts(x, y, a));
                            }
                            HoneyMode::Sides => {
                                if dx < 0.62 {
                                    continue;
                                }
                                let _ = write!(cells, r#"<polygon points="{}"/>"#, hex_pts(x, y, a));
                            }
                            HoneyMode::Warm => {
                                let op = 0.10 + 0.70 * ((dx - 0.40) / 0.60).max(0.0).powf(1.4);
                                let _ = write!(cells, r#"<polygon points="{}" opacity="{op:.2}"/>"#, hex_pts(x, y, a));
                                let dd = y - (g.cy - g.r_out);
                                let lim = if dd < 27.0 { 0.60 } else { 0.80 };
                                if dx > lim && rnd.random() < 0.25 + (dx - lim) * 2.2 {
                                    let fo = 0.30 + 0.45 * rnd.random();
                                    let _ = write!(fills, r#"<polygon points="{}" opacity="{fo:.2}"/>"#, hex_pts(x, y, (a - 0.45).max(0.0)));
                                }
                            }
                        }
                    }
                }
                let _ = write!(out, r#"<g clip-path="url(#{clip_id})">"#);
                if !fills.is_empty() {
                    let fc = adjust(fill.as_deref().unwrap_or("#F2B233"), b);
                    let _ = write!(out, r#"<g fill="{fc}" stroke="none">{fills}</g>"#);
                }
                let _ = writeln!(out, r#"<g fill="none" stroke="{}" stroke-width="{stroke_width}">{cells}</g></g>"#, adjust(color, b));
                Some(Geom::Whole)
            }
            Element::Ornament { kind, color, color2 } => {
                let inset = |d: f64| g.contour(d, d, d, 0.5);
                let frame = crate::ornaments::Frame { inset: &inset, cx: g.cx, cy: g.page_h / 2.0, w: g.page_w, h: g.page_h, round: false };
                let art = crate::ornaments::draw(*kind, &frame, &adjust(color, b), &adjust(color2, b));
                let _ = writeln!(out, r#"<g clip-path="url(#{lab_id})">{art}</g>"#);
                Some(Geom::Whole)
            }
            Element::InnerLine { color, width, opacity, top, bottom, side } => {
                let op = if *opacity < 1.0 { format!(r#" opacity="{opacity}""#) } else { String::new() };
                let _ = writeln!(out, r#"<path d="{}" fill="none" stroke="{color}" stroke-width="{width}"{op}/>"#, g.inset_path(*top, *bottom, *side));
                Some(Geom::Whole)
            }
            Element::CutOutline { color, width } => {
                let _ = writeln!(out, r#"<path d="{lab}" fill="none" stroke="{color}" stroke-width="{width}"/>"#);
                Some(Geom::Whole)
            }
            Element::Traces { colors, pad_fill } => {
                for sgn in [-1.0f64, 1.0] {
                    for (d, ln, col) in [(17.9, 4.2, &colors[0]), (23.0, 3.4, &colors[1])] {
                        let r = (g.r_out - d).max(2.5);
                        let a0 = sgn * (g.half - (2.0 / r).asin());
                        let (x0, y0) = g.pt(r, a0);
                        let a1 = a0 - sgn * ln / r;
                        let (x1, y1) = g.pt(r, a1);
                        let a2 = a1 - sgn * 1.6 / r;
                        let (x2, y2) = g.pt(r - 1.6, a2);
                        let sweep = if sgn > 0.0 { 0 } else { 1 };
                        let _ = writeln!(out,
                            r#"<path d="M{x0:.2},{y0:.2} A{r:.2},{r:.2} 0 0 {sweep} {x1:.2},{y1:.2} L{x2:.2},{y2:.2}" fill="none" stroke="{col}" stroke-width="0.35" stroke-linecap="round" opacity="0.75"/><circle cx="{x2:.2}" cy="{y2:.2}" r="0.55" fill="{}" stroke="{col}" stroke-width="0.35" opacity="0.9"/>"#,
                            adjust(pad_fill, b));
                    }
                }
                Some(Geom::Whole)
            }
            Element::BeeOutline { color, scale, d, .. } => {
                let (x, y) = g.pt((g.r_out - d).max(0.0), 0.0);
                out.push_str(&outline_bee(x, y, *scale, color));
                Some(outline_bee_geom(x, y, *scale))
            }
            Element::Text(te) => laid.map(|l| match te.place {
                Place::Line | Place::Arc => {
                    let r = amphora_text_r(g, te);
                    let ol = outline_of(te);
                    let half = l.total / 2.0;
                    let mut last = r;
                    for (i, line) in l.lines.iter().enumerate() {
                        let ri = (r - l.lh * i as f64).max(1.0);
                        // več vrstic: poravnava znotraj najdaljše
                        let turn = if l.lines.len() > 1 { side(te.align) * (half / r - line.width / 2.0 / ri) } else { 0.0 };
                        let base = if i == 0 { te.offset } else { te.offset / r * ri };
                        out.push_str(&text::place_tall(&line.runs, line.width, l.tall, |q| {
                            let phi = (q + line.nudge - l.nudge + base) / ri + turn;
                            let (x, y) = g.pt(ri, phi);
                            (x, y, phi)
                        }, ol.as_ref()));
                        last = ri;
                    }
                    let (height, under) = l.band(r, false);
                    let half = l.ink / 2.0;
                    Geom::Arc {
                        cx: g.cx,
                        cy: g.cy,
                        r: last,
                        a0: (te.offset - half) / r,
                        a1: (te.offset + half) / r,
                        height,
                        under,
                        bottom: false,
                    }
                }
                // krog s prosto postavljenim središčem (cx vzdolž loka, cy globina)
                Place::ArcTop | Place::ArcBottom => {
                    if te.r < MIN_ARC_R {
                        problems.push("Polmer kroga za besedilo v krogu je premajhen.".into());
                    }
                    let (x, y, turn) = at(te.cx, te.cy);
                    circle_text(te, &l, (x, y), turn + te.center_deg.to_radians(), te.place == Place::ArcBottom, &mut out)
                }
            }),
            Element::Image { .. } | Element::RectShape { .. } | Element::EllipseShape { .. } | Element::LineShape { .. } | Element::Path { .. } | Element::Barcode { .. } => {
                let mut sheet = Sheet { o, v, problems: &mut problems, defs: &mut defs, ids: &mut ids };
                free_element(layer, at, true, &mut sheet).map(|(svg, geom)| {
                    out.push_str(&svg);
                    geom
                })
            }
            Element::Bees { anchor, gap, y, scale, trail: tr } => {
                let (w, offset, depth) = info.get(anchor.as_str()).copied().unwrap_or((18.0, 0.0, g.depth() / 2.0));
                let r = (g.r_out - y).max(1.0);
                // sredina besedila: zamik je zapisan na polmeru njegove osnovnice
                let mid = offset / (g.r_out - depth).max(1.0);
                let half = (w / 2.0 + gap) / r;
                for (a, flip) in [(mid - half, false), (mid + half, true)] {
                    let (x, yy) = g.pt(r, a);
                    let _ = write!(out, r#"<g transform="rotate({:.3} {x:.3} {yy:.3})">"#, a.to_degrees());
                    if *tr {
                        out.push_str(&trail(x, yy, flip));
                    }
                    out.push_str(&color_bee(x, yy, *scale, flip));
                    out.push_str("</g>\n");
                }
                let (reach, low) = if *tr { ((2.6 * scale).max(4.2), (1.3 * scale).max(3.1)) } else { (2.6 * scale, 1.3 * scale) };
                let (px, py) = g.pt(r - (low - 2.4 * scale) / 2.0, mid);
                Some(Geom::Box { cx: px, cy: py, w: 2.0 * (half * r + reach), h: 2.4 * scale + low, rot_deg: mid.to_degrees() })
            }
        };
        push_layer(&mut s, layer.opacity, &out);
        items.push(geom);
    }
    Rendered { body: format!("<defs>{defs}</defs>\n{s}"), w: g.page_w, h: g.page_h, cut: lab, warnings, prints, items, problems, overprint: false, placeholder: String::new(), shape: t.shape.clone(), hints: String::new() }
}
