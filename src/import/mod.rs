//! Uvoz SVG (in PDF/AI) kot urejevalnega dizajna. Vsebina datoteke je nezaupljiva: velikost,
//! gnezdenje in število elementov so omejeni, zunanjih sklicev in skript ne beremo.
mod explode;
mod guard;
mod pdf;

use crate::config::Store;
use crate::fonts;
use crate::render;
use crate::template::{Element, Layer, Shape, Style, Template};
use std::path::Path;
use std::sync::{Arc, OnceLock};
use usvg::fontdb;

/// Največja velikost datoteke za uvoz.
pub const MAX_IMPORT_BYTES: u64 = 10 * 1024 * 1024;
/// Največja stranica risbe v mm.
const MAX_ART_MM: f64 = 2000.0;
const MM_PER_PX: f64 = 25.4 / 96.0;

/// Prebrana risba.
pub struct Art {
    tree: usvg::Tree,
    /// velikost risalne površine v mm
    pub width: f64,
    pub height: f64,
    /// v datoteki je besedilo (postane obrisi)
    pub has_text: bool,
    /// PDF ima več strani; uvožena je prva
    pub more_pages: bool,
}

impl Art {
    /// Risba kot očiščen SVG: brez skript in sklicev navzven, besedilo kot obrisi.
    pub(crate) fn clean(&self) -> String {
        self.tree.to_string(&usvg::WriteOptions::default())
    }

    /// Koliko mm je ena enota drevesa.
    fn mm_per_unit(&self) -> f64 {
        self.width / f64::from(self.tree.size().width())
    }
}

/// Uvožen dizajn in kaj se je pri tem poenostavilo (za uporabnika).
pub struct Imported {
    pub template: Template,
    pub report: Vec<String>,
}

fn fonts_db() -> Arc<fontdb::Database> {
    static DB: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        for data in fonts::all_data() {
            db.load_font_data(data.to_vec());
        }
        // neznana družina pade na vgrajeno pisavo, ne glede na to, kaj ima računalnik
        db.set_serif_family("Barlow");
        db.set_sans_serif_family("Barlow");
        db.set_monospace_family("JetBrains Mono");
        Arc::new(db)
    })
    .clone()
}

/// Pisave za to risbo: stisnjene vgrajene se dodajo le, če jih risba omenja.
fn fonts_for(text: &str) -> Arc<fontdb::Database> {
    let named = fonts::packed_data_named_in(text);
    let mut db = fonts_db();
    if !named.is_empty() {
        let own = Arc::make_mut(&mut db);
        named.into_iter().for_each(|data| own.load_font_data(data));
    }
    db
}

/// Sliko iz `data:` sprejme le, če je res rastrska in razumno velika; vgnezden SVG odpade.
fn raster(data: Arc<Vec<u8>>) -> Option<usvg::ImageKind> {
    let (kind, (w, h)) = match render::sniff_raster(&data)? {
        ("image/png", size) => (usvg::ImageKind::PNG(data), size),
        ("image/jpeg", size) => (usvg::ImageKind::JPEG(data), size),
        _ => return None,
    };
    (w.checked_mul(h)? <= 40_000_000 && w > 0 && h > 0).then_some(kind)
}

/// Prebere SVG. Sporočilo o napaki je za uporabnika.
pub fn parse(bytes: &[u8]) -> Result<Art, String> {
    let text = guard::check(bytes)?;
    let options = usvg::Options {
        fontdb: fonts_for(text.text),
        font_family: "Barlow".into(),
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, data, _| raster(data)),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(text.text, &options).map_err(|_| "Datoteke SVG ni mogoče prebrati.".to_string())?;
    let (width, height) = (f64::from(tree.size().width()) * MM_PER_PX, f64::from(tree.size().height()) * MM_PER_PX);
    if !(width.is_finite() && height.is_finite() && width >= 1.0 && height >= 1.0 && width <= MAX_ART_MM && height <= MAX_ART_MM) {
        return Err("Risalna površina je premajhna ali prevelika (od 1 mm do 2 m).".into());
    }
    if !tree.root().has_children() {
        return Err("V datoteki ni nič vidnega.".into());
    }
    Ok(Art { tree, width, height, has_text: text.has_text, more_pages: false })
}

/// Prebere datoteko SVG, AI ali PDF z diska, največ `MAX_IMPORT_BYTES`.
pub fn read(path: &Path) -> Result<Art, String> {
    let bytes = read_limited(path)?;
    // .ai iz Illustratorja je znotraj PDF, zato odloča vsebina in ne končnica
    if bytes.starts_with(b"%PDF") {
        parse_pdf(bytes)
    } else {
        parse(&bytes)
    }
}

/// Prva stran PDF (ali AI) kot risba.
pub fn parse_pdf(bytes: Vec<u8>) -> Result<Art, String> {
    let page = pdf::first_page(bytes)?;
    let mut art = parse(page.svg.as_bytes())?;
    // SVG iz pretvornika je brez enot: mere strani so v točkah
    let k = (page.width * 25.4 / 72.0) / art.width;
    (art.width, art.height) = (art.width * k, art.height * k);
    art.more_pages = page.pages > 1;
    Ok(art)
}

fn read_limited(path: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let fail = || "Datoteke ni mogoče prebrati.".to_string();
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).map_err(|_| fail())?;
    if !file.metadata().map_err(|_| fail())?.is_file() {
        return Err(fail());
    }
    file.take(MAX_IMPORT_BYTES + 1).read_to_end(&mut bytes).map_err(|_| fail())?;
    if bytes.len() as u64 > MAX_IMPORT_BYTES {
        return Err("Datoteka je prevelika (največ 10 MB).".into());
    }
    Ok(bytes)
}

/// Polovični meri oblike.
fn half(shape: &Shape) -> (f64, f64) {
    match *shape {
        Shape::Round { diameter, .. } => (diameter / 2.0, diameter / 2.0),
        Shape::Rect { width, height, .. } | Shape::Ellipse { width, height, .. } | Shape::Jar { width, height, .. } => (width / 2.0, height / 2.0),
        Shape::Amphora { width, .. } => (width / 2.0, width / 4.0),
    }
}

/// Predlagana oblika za risbo: okrogla pri kvadratni površini, sicer pravokotna.
pub fn suggested_shape(art: &Art) -> Shape {
    let r = |v: f64| (v * 10.0).round() / 10.0;
    let (w, h) = (r(art.width).clamp(10.0, 300.0), r(art.height).clamp(10.0, 300.0));
    if (w - h).abs() < 0.5 {
        Shape::Round { diameter: w, bleed: 2.0, inner_r: 0.0, open_deg: 0.0, low_r: 0.0 }
    } else {
        Shape::Rect { width: w, height: h, corner_r: 0.0, bleed: 2.0 }
    }
}

/// Naredi dizajn iz risbe. `split`: razstavi na plasti, sicer ena slika čez vso nalepko.
/// Slike shrani v mapo programa; dizajna ne shrani.
pub fn design(store: &Store, art: &Art, name: &str, shape: Shape, split: bool) -> Result<Imported, String> {
    let shape = shape.sanitized();
    let (hw, hh) = half(&shape);
    // risba se v celoti prilega obliki in je na sredini
    let fit = (2.0 * hw / art.width).min(2.0 * hh / art.height);
    let mut report = Vec::new();
    let mut elements = Vec::new();
    if split {
        match explode::layers(store, &art.tree, art.mm_per_unit() * fit, name) {
            Ok((layers, notes)) => (elements, report) = (layers, notes),
            Err(explode::Failure::TooMany) => report.push("Risba ima preveč delov, zato je uvožena kot ena slika.".to_string()),
            Err(explode::Failure::Message(e)) => return Err(e),
        }
    }
    if elements.is_empty() {
        elements = vec![whole(store, art, fit, name)?];
    } else if art.has_text {
        report.push("Besedilo je pretvorjeno v obrise; preveri, ali je pisava prava.".to_string());
    }
    if art.more_pages {
        report.push("Datoteka ima več strani; uvožena je prva.".to_string());
    }
    let template = Template {
        name: name.to_string(),
        description: "Uvoženo iz datoteke.".into(),
        shape,
        overprint: None,
        elements,
        references: Vec::new(),
    };
    Ok(Imported { template: template.sanitized(), report })
}

/// Vsa risba kot ena slikovna plast.
fn whole(store: &Store, art: &Art, fit: f64, name: &str) -> Result<Layer, String> {
    let svg = art.tree.to_string(&usvg::WriteOptions::default());
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    let (w, h) = (round(art.width * fit), round(art.height * fit));
    // prevelike risbe za vektorsko sliko se narišejo v pike
    let file = match store.add_image(&format!("{name}.svg"), svg.as_bytes()) {
        Ok(file) if render::image_aspect(&store.assets_dir().join(&file)).is_some() => file,
        _ => {
            let png = explode::whole_png(&art.tree, art.mm_per_unit() * fit)?;
            store.add_image(&format!("{name}.png"), &png)?
        }
    };
    let el = Element::Image { file, x: 0.0, y: 0.0, w, h, rotation: 0.0 };
    Ok(Layer { name: "Uvožena risba".into(), style: Style { stretch: true, ..Default::default() }, ..el.into() })
}
