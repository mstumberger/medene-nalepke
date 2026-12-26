//! Predloge za poravnavo: slike (npr. sken predtiskane pole ali stare nalepke), ki se pokažejo
//! samo na zaslonu. Izris nalepke (`render::render`) jih ne pozna, zato ne morejo priti na tisk
//! ali v datoteko; dodajata jih samo urejevalnik in predogled pole.
use crate::render::{self, Rendered};
use crate::template::{num, MAX_LABEL_MM};
use serde::{Deserialize, Serialize};
use std::fmt::Write;
use std::path::Path;

/// Največ predlog v enem dizajnu.
pub const MAX_REFERENCES: usize = 4;
const MAX_FILE_CHARS: usize = 1000;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Reference {
    /// ime v mapi s slikami (png, jpg, svg)
    pub file: String,
    /// središče glede na sredino nalepke (mm desno, mm dol)
    pub x: f64,
    pub y: f64,
    /// širina v mm; višina sledi razmerju slike
    pub w: f64,
    /// 0,05 ... 1
    pub opacity: f64,
    pub visible: bool,
    pub locked: bool,
}

impl Default for Reference {
    fn default() -> Self {
        Reference { file: String::new(), x: 0.0, y: 0.0, w: 60.0, opacity: 0.4, visible: true, locked: false }
    }
}

impl Reference {
    /// Vrednosti iz datoteke so nezaupljive.
    pub fn sanitized(&self) -> Reference {
        let far = 2.0 * MAX_LABEL_MM;
        Reference {
            file: self.file.chars().take(MAX_FILE_CHARS).collect(),
            x: num(self.x, -far, far, 0.0),
            y: num(self.y, -far, far, 0.0),
            w: num(self.w, 1.0, far, 60.0),
            opacity: num(self.opacity, 0.05, 1.0, 0.4),
            visible: self.visible,
            locked: self.locked,
        }
    }
}

/// SVG vidnih predlog v koordinatah nalepke velikosti `w` × `h`. Manjkajoča slika se preskoči.
pub fn svg(references: &[Reference], (w, h): (f64, f64), assets: Option<&Path>) -> String {
    let mut s = String::new();
    for r in references.iter().take(MAX_REFERENCES).map(Reference::sanitized).filter(|r| r.visible) {
        let Some(path) = render::resolve_image(&r.file, assets) else { continue };
        let Some(aspect) = render::picture_aspect(&path) else { continue };
        let rh = (r.w / aspect).min(4.0 * MAX_LABEL_MM);
        let (x, y) = (w / 2.0 + r.x - r.w / 2.0, h / 2.0 + r.y - rh / 2.0);
        if let Some(tag) = render::image_tag(&path, x, y, r.w, rh) {
            let _ = writeln!(s, r#"<g class="predloga" opacity="{:.2}">{tag}</g>"#, r.opacity);
        }
    }
    s
}

/// Ena nalepka za zaslon: predloge čez dizajn, pri dotisku besedila pa pod besedilom.
pub fn label_preview(rendered: &Rendered, references: &str, clip_to_cut: bool) -> String {
    rendered.screen_svg(clip_to_cut, references)
}

/// Predogled pole (`page`) s predlogami na zasedenih mestih: (levi zgornji kot nalepke, predloge).
pub fn page_preview(page: String, places: &[((f64, f64), &str)]) -> String {
    let Some(end) = page.rfind("</svg>") else { return page };
    let mut out = page[..end].to_string();
    for ((x, y), refs) in places.iter().filter(|(_, refs)| !refs.is_empty()) {
        let _ = writeln!(out, r#"<g transform="translate({x:.3},{y:.3})">{refs}</g>"#);
    }
    out.push_str("</svg>\n");
    out
}
