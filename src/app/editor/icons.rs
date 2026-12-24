//! Ikone urejevalnika: skupna družina (`theme::icons`) in ikona za vsako vrsto plasti.
pub use crate::app::theme::icons::{button, paint, sized_button, Icon};
use crate::template::{Element, Place};

pub fn of(el: &Element) -> Icon {
    match el {
        Element::Text(t) if matches!(t.place, Place::Line) => Icon::Text,
        Element::Text(_) => Icon::TextCircle,
        Element::Image { .. } => Icon::Image,
        Element::RectShape { .. } => Icon::Rect,
        Element::EllipseShape { .. } => Icon::Ellipse,
        Element::LineShape { .. } => Icon::Line,
        Element::Path { .. } => Icon::Path,
        Element::Barcode { .. } => Icon::Barcode,
        _ => Icon::Decor,
    }
}
