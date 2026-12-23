//! Izvoz za tiskarno: PDF s prelivom in obreznimi oznakami ter posebej PDF samo z linijo reza v
//! posebni barvi (`CutContour`), ki jo razume rezalni stroj.
use crate::output;
use crate::render::Rendered;
use crate::sheet::{self, PageStyle, RenderedSlot, SheetDef};
use pdf_writer::writers::ColorSpace;
use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use usvg::tiny_skia_path::{PathSegment, Point};

/// Ime posebne barve za rez.
pub const CUT_COLOR: &str = "CutContour";
/// Debelina linije reza v točkah.
const HAIRLINE_PT: f32 = 0.25;
const MARK_MM: f64 = 4.0;

/// Dve datoteki za tiskarno.
pub struct Shop {
    pub artwork: Vec<u8>,
    pub cut: Vec<u8>,
}

fn open(w: f64, h: f64) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w:.3}mm\" height=\"{h:.3}mm\" viewBox=\"0 0 {w:.3} {h:.3}\">\n"
    )
}

/// Ena nalepka v velikosti reza s prelivom dizajna in obreznimi oznakami.
pub fn single(r: &Rendered) -> Result<Shop, String> {
    let bleed = r.bleed();
    let margin = bleed + MARK_MM + 1.5;
    // mere reza: izris vključuje preliv na vseh straneh
    let (cw, ch) = (r.w - 2.0 * bleed, r.h - 2.0 * bleed);
    let (w, h) = (cw + 2.0 * margin, ch + 2.0 * margin);
    let shift = margin - bleed;
    let mut art = open(w, h);
    let _ = writeln!(
        art,
        "<defs><clipPath id=\"tiskarna\"><path d=\"{}\"/></clipPath></defs>\n<g transform=\"translate({shift:.3},{shift:.3})\"><g clip-path=\"url(#tiskarna)\">{}</g></g>",
        r.grown_cut(bleed),
        r.body
    );
    let (start, end) = (bleed + 1.0, bleed + 1.0 + MARK_MM);
    let mut marks = String::new();
    for (x, sx) in [(margin, -1.0), (margin + cw, 1.0)] {
        for (y, sy) in [(margin, -1.0), (margin + ch, 1.0)] {
            let _ = write!(marks, "M{:.3},{y:.3} H{:.3} M{x:.3},{:.3} V{:.3} ", x + sx * start, x + sx * end, y + sy * start, y + sy * end);
        }
    }
    let _ = writeln!(art, "<path d=\"{}\" fill=\"none\" stroke=\"#000000\" stroke-width=\"0.1\"/>\n</svg>", marks.trim_end());
    let mut cut = open(w, h);
    let _ = writeln!(cut, "<path transform=\"translate({shift:.3},{shift:.3})\" d=\"{}\" fill=\"none\" stroke=\"#000000\"/>\n</svg>", r.cut);
    Ok(Shop { artwork: output::pdf(&art)?, cut: cut_pdf(&cut)? })
}

/// Cela stran pole na merah proizvajalca (brez zamikov tiskalnika), s prelivom in oznakami.
pub fn page(slots: &[Option<RenderedSlot>], sheet: &SheetDef) -> Result<Shop, String> {
    let cal = sheet.default_calibration();
    // tiskarna oznake potrebuje tudi pri že izrezanih polah
    let marked = SheetDef { die_cut: false, ..sheet.clone() };
    let style = PageStyle { cut_lines: false, crop_marks: true, mirror: false, bleed: None };
    let art = sheet::compose_styled(slots, &marked, &cal, false, &style);
    let (w, h) = sheet.page();
    let mut cut = open(w, h);
    for ((cx, cy), slot) in sheet.centres(&cal).into_iter().zip(slots) {
        let Some(RenderedSlot { rendered: r, .. }) = slot else { continue };
        let _ = writeln!(
            cut,
            "<path transform=\"translate({:.3},{:.3})\" d=\"{}\" fill=\"none\" stroke=\"#000000\"/>",
            cx - r.w / 2.0,
            cy - r.h / 2.0,
            r.cut
        );
    }
    cut.push_str("</svg>\n");
    Ok(Shop { artwork: output::pdf(&art)?, cut: cut_pdf(&cut)? })
}

/// Obrisi iz SVG kot tanke črte v posebni barvi.
fn cut_pdf(svg: &str) -> Result<Vec<u8>, String> {
    let tree = output::parse(svg, 72.0)?;
    let (w, h) = (tree.size().width(), tree.size().height());
    let mut content = Content::new();
    content.set_stroke_color_space(pdf_writer::types::ColorSpaceOperand::Named(Name(b"Rez")));
    content.set_stroke_color([1.0]);
    content.set_line_width(HAIRLINE_PT);
    draw(tree.root(), h, &mut content);

    let (catalog, pages, page_id, content_id) = (Ref::new(1), Ref::new(2), Ref::new(3), Ref::new(4));
    let mut pdf = Pdf::new();
    pdf.catalog(catalog).pages(pages);
    pdf.pages(pages).kids([page_id]).count(1);
    let mut page = pdf.page(page_id);
    page.media_box(Rect::new(0.0, 0.0, w, h));
    page.parent(pages);
    page.contents(content_id);
    let mut resources = page.resources();
    let mut spaces = resources.color_spaces();
    let mut separation = spaces.insert(Name(b"Rez")).start::<ColorSpace>().separation(Name(CUT_COLOR.as_bytes()));
    separation.alternate_color_space().device_cmyk();
    separation.tint_exponential().domain([0.0, 1.0]).c0([0.0, 0.0, 0.0, 0.0]).c1([0.0, 1.0, 0.0, 0.0]).n(1.0);
    drop(separation);
    spaces.finish();
    resources.finish();
    page.finish();
    pdf.stream(content_id, &content.finish());
    Ok(pdf.finish())
}

fn draw(group: &usvg::Group, height: f32, out: &mut Content) {
    for node in group.children() {
        match node {
            usvg::Node::Group(g) => draw(g, height, out),
            usvg::Node::Path(p) => {
                let t = p.abs_transform();
                // PDF meri od spodnjega roba
                let at = |mut q: Point| {
                    t.map_point(&mut q);
                    (q.x, height - q.y)
                };
                let mut last = (0.0, 0.0);
                for segment in p.data().segments() {
                    match segment {
                        PathSegment::MoveTo(a) => {
                            last = at(a);
                            out.move_to(last.0, last.1);
                        }
                        PathSegment::LineTo(a) => {
                            last = at(a);
                            out.line_to(last.0, last.1);
                        }
                        PathSegment::QuadTo(c, a) => {
                            let (c, a) = (at(c), at(a));
                            let toward = |from: (f32, f32)| (from.0 + (c.0 - from.0) * 2.0 / 3.0, from.1 + (c.1 - from.1) * 2.0 / 3.0);
                            let (c1, c2) = (toward(last), toward(a));
                            out.cubic_to(c1.0, c1.1, c2.0, c2.1, a.0, a.1);
                            last = a;
                        }
                        PathSegment::CubicTo(c1, c2, a) => {
                            let (c1, c2) = (at(c1), at(c2));
                            last = at(a);
                            out.cubic_to(c1.0, c1.1, c2.0, c2.1, last.0, last.1);
                        }
                        PathSegment::Close => {
                            out.close_path();
                        }
                    }
                }
                out.stroke();
            }
            _ => {}
        }
    }
}

/// Ime datoteke z linijo reza ob `path`: "nalepke.pdf" -> "nalepke-rez.pdf".
pub fn cut_path(path: &Path) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!("{stem}-rez.pdf"))
}

/// Zapiše obe datoteki; obstoječe datoteke z linijo reza ne prepiše.
pub fn write(shop: &Shop, path: &Path) -> Result<(), String> {
    let cut = cut_path(path);
    if cut.exists() {
        return Err(format!("Datoteka {} že obstaja. Izberi drugo ime.", cut.display()));
    }
    for (to, data) in [(path, &shop.artwork), (cut.as_path(), &shop.cut)] {
        std::fs::write(to, data).map_err(|_| format!("Datoteke {} ni mogoče zapisati. Morda je odprta v drugem programu.", to.display()))?;
    }
    Ok(())
}
