//! SVG -> bitna slika (predogled, tisk) in SVG -> PDF.
use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tiny_skia::Pixmap;

/// Največja slika: A4 pri 1200 dpi (približno 139 milijonov pik) še gre.
const MAX_PIXELS: u64 = 160_000_000;

pub(crate) fn parse(svg: &str, dpi: f32) -> Result<usvg::Tree, String> {
    // Slike so v SVG vedno vdelane (data:). Poti do datotek v SVG ne beremo: vsebina je nezaupljiva.
    let opt = usvg::Options {
        dpi,
        image_href_resolver: usvg::ImageHrefResolver { resolve_string: Box::new(|_, _| None), ..Default::default() },
        ..Default::default()
    };
    usvg::Tree::from_str(svg, &opt).map_err(|e| format!("Napaka pri branju SVG: {e}"))
}

/// Rastrira SVG (enote mm) pri `px_per_mm`. `white`: belo ozadje namesto prosojnega.
pub fn rasterize(svg: &str, px_per_mm: f64, white: bool) -> Result<Pixmap, String> {
    let tree = parse(svg, 96.0)?;
    // usvg pretvori mm v px pri 96 dpi
    let k = (px_per_mm * 25.4 / 96.0) as f32;
    let size = tree.size();
    let w = (size.width() * k).round().max(1.0) as u32;
    let h = (size.height() * k).round().max(1.0) as u32;
    if w as u64 * h as u64 > MAX_PIXELS {
        return Err("Slika je prevelika".into());
    }
    let mut pm = Pixmap::new(w, h).ok_or("Slika je prevelika")?;
    if white {
        pm.fill(tiny_skia::Color::WHITE);
    }
    let ts = tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height());
    resvg::render(&tree, ts, &mut pm.as_mut());
    Ok(pm)
}

pub fn dpi_to_px_per_mm(dpi: f64) -> f64 {
    dpi / 25.4
}

pub fn png(svg: &str, dpi: f64, white: bool) -> Result<Vec<u8>, String> {
    rasterize(svg, dpi_to_px_per_mm(dpi), white)?.encode_png().map_err(|e| e.to_string())
}

/// PDF z eno stranjo v velikosti SVG (A4 = 210 × 297 mm). Besedilo je že v krivuljah.
pub fn pdf(svg: &str) -> Result<Vec<u8>, String> {
    // 72 enot na palec kot v PDF, zato je 1 mm v SVG točno 1 mm v PDF. Pri drugačni ločljivosti
    // svg2pdf 0.13 pomanjša stran, prelivov pa ne: na poli bi bili zamaknjeni in videti kot ena barva.
    let tree = parse(svg, 72.0)?;
    let page = svg2pdf::PageOptions { dpi: 72.0 };
    svg2pdf::to_pdf(&tree, svg2pdf::ConversionOptions::default(), page).map_err(|e| format!("Napaka pri izdelavi PDF: {e}"))
}

/// Velikost prve strani PDF v mm (iz /MediaBox). Za teste.
pub fn pdf_page_size_mm(pdf: &[u8]) -> Option<(f64, f64)> {
    let pos = pdf.windows(9).position(|w| w == b"/MediaBox")?;
    let rest = &pdf[pos + 9..(pos + 120).min(pdf.len())];
    let s = String::from_utf8_lossy(rest);
    let inner = s.split('[').nth(1)?.split(']').next()?;
    let n: Vec<f64> = inner.split_whitespace().filter_map(|t| t.parse().ok()).collect();
    if n.len() != 4 {
        return None;
    }
    Some(((n[2] - n[0]) * 25.4 / 72.0, (n[3] - n[1]) * 25.4 / 72.0))
}

/// Večstranski PDF, ena stran na SVG, vsaka v njegovi velikosti.
pub fn pdf_pages(pages: &[String]) -> Result<Vec<u8>, String> {
    if let [one] = pages {
        return pdf(one);
    }
    if pages.is_empty() {
        return Err("Ni nobene strani za izvoz.".into());
    }
    let fail = |e: String| format!("Napaka pri izdelavi PDF: {e}");
    let mut next = Ref::new(1);
    let (catalog, tree_id) = (next.bump(), next.bump());
    let mut out = Pdf::new();
    out.catalog(catalog).pages(tree_id);
    let mut ids = Vec::new();
    for svg in pages {
        // kot pri eni strani: pri 72 enotah na palec je 1 mm v SVG točno 1 mm v PDF
        let tree = parse(svg, 72.0)?;
        let (chunk, object) =
            svg2pdf::to_chunk(&tree, svg2pdf::ConversionOptions::default()).map_err(|e| fail(e.to_string()))?;
        let mut map = HashMap::new();
        let chunk = chunk.renumber(|old| *map.entry(old).or_insert_with(|| next.bump()));
        let object = *map.get(&object).ok_or_else(|| fail("manjka predmet strani".into()))?;
        let (page_id, content_id) = (next.bump(), next.bump());
        let (w, h) = (tree.size().width(), tree.size().height());
        let name = Name(b"S");
        let mut content = Content::new();
        content.save_state();
        content.transform([w, 0.0, 0.0, h, 0.0, 0.0]);
        content.x_object(name);
        content.restore_state();
        out.stream(content_id, &content.finish());
        let mut page = out.page(page_id);
        page.media_box(Rect::new(0.0, 0.0, w, h));
        page.parent(tree_id);
        page.contents(content_id);
        page.resources().x_objects().pair(name, object);
        page.finish();
        out.extend(&chunk);
        ids.push(page_id);
    }
    let count = ids.len() as i32;
    out.pages(tree_id).kids(ids).count(count);
    Ok(out.finish())
}

/// Število strani v PDF (predmeti `/Type /Page`). Za teste.
pub fn pdf_page_count(pdf: &[u8]) -> usize {
    const KEY: &[u8] = b"/Type /Page";
    pdf.windows(KEY.len() + 1).filter(|w| w.starts_with(KEY) && w[KEY.len()] != b's').count()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Format {
    Pdf,
    Png,
    Svg,
}

impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Format::Pdf => "PDF",
            Format::Png => "PNG",
            Format::Svg => "SVG",
        }
    }
    pub fn extension(self) -> &'static str {
        match self {
            Format::Pdf => "pdf",
            Format::Png => "png",
            Format::Svg => "svg",
        }
    }
}

/// "pot/ime.png" -> "pot/ime-2.png".
fn numbered(path: &Path, n: usize) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ext = path.extension().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!("{stem}-{n}.{ext}"))
}

/// Zapiše strani: PDF v eno datoteko, PNG in SVG po eno datoteko na stran (pri več straneh s
/// številko v imenu). Obstoječe oštevilčene datoteke ne prepiše. Vrne zapisane poti.
pub fn write_export(format: Format, pages: &[String], dpi: f64, path: &Path) -> Result<Vec<PathBuf>, String> {
    let write = |path: &Path, data: &[u8]| {
        std::fs::write(path, data)
            .map_err(|_| format!("Datoteke {} ni mogoče zapisati. Morda je odprta v drugem programu.", path.display()))
    };
    if format == Format::Pdf {
        write(path, &pdf_pages(pages)?)?;
        return Ok(vec![path.to_path_buf()]);
    }
    let paths: Vec<PathBuf> = if pages.len() == 1 {
        vec![path.to_path_buf()]
    } else {
        (1..=pages.len()).map(|n| numbered(path, n)).collect()
    };
    // ime brez številke je uporabnik potrdil v oknu, oštevilčenih ni videl
    if pages.len() > 1 {
        if let Some(taken) = paths.iter().find(|p| p.exists()) {
            return Err(format!("Datoteka {} že obstaja. Izberi drugo ime.", taken.display()));
        }
    }
    for (svg, path) in pages.iter().zip(&paths) {
        match format {
            Format::Png => write(path, &png(svg, dpi, true)?)?,
            _ => write(path, svg.as_bytes())?,
        }
    }
    Ok(paths)
}
