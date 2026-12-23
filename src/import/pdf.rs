//! AI (z združljivostjo PDF) ali PDF: prva stran v SVG, ta gre po isti poti kot uvoz SVG.
//! Vsebina je nezaupljiva: razčlenjevanje teče v svoji niti s časovno omejitvijo.
use hayro_svg::hayro_interpret::InterpreterSettings;
use hayro_svg::hayro_syntax::Pdf;
use hayro_svg::{convert, RenderCache, SvgRenderSettings};
use std::sync::mpsc;
use std::time::Duration;

const TIME_LIMIT: Duration = Duration::from_secs(30);

pub struct Page {
    pub svg: String,
    /// širina strani v točkah (1/72 palca)
    pub width: f64,
    pub pages: usize,
}

pub fn first_page(bytes: Vec<u8>) -> Result<Page, String> {
    let (send, receive) = mpsc::channel();
    std::thread::Builder::new()
        .name("uvoz-pdf".into())
        .stack_size(16 * 1024 * 1024)
        .spawn(move || {
            let _ = send.send(render(bytes));
        })
        .map_err(|_| FAIL.to_string())?;
    // panika v niti zapre kanal, predolgo delo poteče
    receive.recv_timeout(TIME_LIMIT).map_err(|_| FAIL.to_string())?
}

const FAIL: &str = "Te datoteke ne znamo prebrati. V programu Illustrator ali Inkscape jo shrani kot SVG in uvozi SVG.";

fn render(bytes: Vec<u8>) -> Result<Page, String> {
    let pdf = Pdf::new(bytes).map_err(|_| FAIL.to_string())?;
    let pages = pdf.pages();
    let page = pages.iter().next().ok_or(FAIL)?;
    let (width, _) = page.render_dimensions();
    let svg = convert(page, &RenderCache::new(), &InterpreterSettings::default(), &SvgRenderSettings::default());
    Ok(Page { svg, width: f64::from(width), pages: pages.len() })
}
