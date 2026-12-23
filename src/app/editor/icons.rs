//! Drobne ikone, narisane s črtami (neodvisne od znakov v pisavah).
use crate::app::theme;
use crate::template::{Element, Place};
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Sense, Shape, Stroke, StrokeKind};
use std::f32::consts::PI;

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Text,
    TextCircle,
    Image,
    Rect,
    Ellipse,
    Line,
    Path,
    Barcode,
    Decor,
    Eye,
    EyeOff,
    Lock,
    Unlock,
    Undo,
    Redo,
    Up,
    Down,
    Copy,
    Close,
    AlignLeft,
    AlignCenter,
    AlignRight,
    AlignTop,
    AlignMiddle,
    AlignBottom,
}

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

/// Nariše ikono v kvadrat `r`.
pub fn paint(p: &egui::Painter, r: Rect, icon: Icon, color: Color32) {
    let s = Stroke::new((r.width() / 11.0).max(1.2), color);
    let at = |x: f32, y: f32| r.min + vec2(x * r.width(), y * r.height());
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(pts.iter().map(|&(x, y)| at(x, y)).collect::<Vec<Pos2>>(), s));
    };
    // lok okrog (cx, cy); koti od desne v smeri urinega kazalca
    let arc = |cx: f32, cy: f32, rx: f32, ry: f32, a: f32, b: f32| {
        let pts: Vec<Pos2> = (0..=20)
            .map(|i| {
                let t = a + (b - a) * i as f32 / 20.0;
                at(cx + rx * t.cos(), cy + ry * t.sin())
            })
            .collect();
        p.add(Shape::line(pts, s));
    };
    let boxed = |x0: f32, y0: f32, x1: f32, y1: f32| {
        p.rect_stroke(Rect::from_min_max(at(x0, y0), at(x1, y1)), 1.0, s, StrokeKind::Middle);
    };
    match icon {
        Icon::Text => {
            line(&[(0.15, 0.3), (0.15, 0.15), (0.85, 0.15), (0.85, 0.3)]);
            line(&[(0.5, 0.15), (0.5, 0.87)]);
            line(&[(0.35, 0.87), (0.65, 0.87)]);
        }
        Icon::TextCircle => {
            arc(0.5, 1.0, 0.45, 0.45, PI, 2.0 * PI);
            line(&[(0.3, 0.05), (0.7, 0.05)]);
            line(&[(0.5, 0.05), (0.5, 0.42)]);
        }
        Icon::Image => {
            boxed(0.08, 0.15, 0.92, 0.85);
            line(&[(0.1, 0.75), (0.38, 0.42), (0.58, 0.66), (0.72, 0.52), (0.9, 0.75)]);
            p.circle_filled(at(0.7, 0.33), r.width() * 0.07, color);
        }
        Icon::Rect => boxed(0.1, 0.22, 0.9, 0.78),
        Icon::Ellipse => arc(0.5, 0.5, 0.42, 0.3, 0.0, 2.0 * PI),
        Icon::Line => line(&[(0.12, 0.85), (0.88, 0.15)]),
        Icon::Path => line(&[(0.5, 0.1), (0.9, 0.42), (0.74, 0.88), (0.26, 0.88), (0.1, 0.42), (0.5, 0.1)]),
        Icon::Barcode => {
            for (x, w) in [(0.1, 0.1), (0.28, 0.04), (0.42, 0.14), (0.66, 0.05), (0.8, 0.1)] {
                p.rect_filled(Rect::from_min_max(at(x, 0.18), at(x + w, 0.82)), 0.0, color);
            }
        }
        Icon::Decor => {
            let pts: Vec<(f32, f32)> = (0..=6).map(|i| (PI / 3.0 * i as f32 + PI / 6.0).sin_cos()).map(|(y, x)| (0.5 + 0.43 * x, 0.5 + 0.43 * y)).collect();
            line(&pts);
        }
        Icon::Eye | Icon::EyeOff => {
            arc(0.5, 0.78, 0.5, 0.5, PI * 1.2, PI * 1.8);
            arc(0.5, 0.22, 0.5, 0.5, PI * 0.2, PI * 0.8);
            p.circle_filled(at(0.5, 0.5), r.width() * 0.13, color);
            if icon == Icon::EyeOff {
                line(&[(0.15, 0.9), (0.85, 0.1)]);
            }
        }
        Icon::Lock | Icon::Unlock => {
            p.rect_filled(Rect::from_min_max(at(0.2, 0.48), at(0.8, 0.92)), 1.0, color);
            if icon == Icon::Lock {
                arc(0.5, 0.45, 0.2, 0.32, PI, 2.0 * PI);
            } else {
                arc(0.72, 0.45, 0.2, 0.32, PI, 2.0 * PI);
            }
        }
        Icon::Undo | Icon::Redo => {
            let m = |x: f32| if icon == Icon::Undo { x } else { 1.0 - x };
            let pts: Vec<(f32, f32)> = (0..=16)
                .map(|i| -PI / 2.0 + PI * i as f32 / 16.0)
                .map(|a| (m(0.6 + 0.27 * a.cos()), 0.58 + 0.27 * a.sin()))
                .collect();
            line(&[(m(0.12), 0.31), (m(0.6), 0.31)]);
            line(&pts);
            line(&[(m(0.6), 0.85), (m(0.35), 0.85)]);
            line(&[(m(0.32), 0.1), (m(0.12), 0.31), (m(0.32), 0.52)]);
        }
        Icon::Up => line(&[(0.18, 0.65), (0.5, 0.32), (0.82, 0.65)]),
        Icon::Down => line(&[(0.18, 0.35), (0.5, 0.68), (0.82, 0.35)]),
        Icon::Copy => {
            boxed(0.32, 0.32, 0.9, 0.9);
            line(&[(0.18, 0.7), (0.1, 0.7), (0.1, 0.1), (0.7, 0.1), (0.7, 0.18)]);
        }
        Icon::Close => {
            line(&[(0.2, 0.2), (0.8, 0.8)]);
            line(&[(0.8, 0.2), (0.2, 0.8)]);
        }
        Icon::AlignLeft | Icon::AlignCenter | Icon::AlignRight | Icon::AlignTop | Icon::AlignMiddle | Icon::AlignBottom => {
            let (edge, vertical) = match icon {
                Icon::AlignLeft => (0.08, true),
                Icon::AlignCenter => (0.5, true),
                Icon::AlignRight => (0.92, true),
                Icon::AlignTop => (0.08, false),
                Icon::AlignMiddle => (0.5, false),
                _ => (0.92, false),
            };
            let bar = |a0: f32, a1: f32, b0: f32, b1: f32| {
                let (x0, y0, x1, y1) = if vertical { (a0, b0, a1, b1) } else { (b0, a0, b1, a1) };
                p.rect_filled(Rect::from_two_pos(at(x0, y0), at(x1, y1)), 0.0, color);
            };
            for (len, b0) in [(0.7, 0.2), (0.45, 0.6)] {
                let a0 = if edge < 0.3 { 0.16 } else if edge > 0.7 { 0.84 - len } else { 0.5 - len / 2.0 };
                bar(a0, a0 + len, b0, b0 + 0.2);
            }
            if vertical {
                line(&[(edge, 0.02), (edge, 0.98)]);
            } else {
                line(&[(0.02, edge), (0.98, edge)]);
            }
        }
    }
}

/// Gumb z ikono in namigom.
pub fn button(ui: &mut egui::Ui, icon: Icon, hint: &str, enabled: bool) -> egui::Response {
    sized_button(ui, icon, hint, enabled, 30.0, true)
}

/// Gumb velikosti `size`; brez okvirja je viden le ob prehodu z miško.
pub fn sized_button(ui: &mut egui::Ui, icon: Icon, hint: &str, enabled: bool, size: f32, frame: bool) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, hint));
    if ui.is_rect_visible(r) {
        let v = if enabled { ui.style().interact(&resp) } else { &ui.visuals().widgets.noninteractive };
        if frame || (enabled && resp.hovered()) {
            ui.painter().rect(r.shrink(0.5), 5.0, v.weak_bg_fill, v.bg_stroke, StrokeKind::Inside);
        }
        let color = if enabled { theme::TEXT } else { Color32::from_gray(170) };
        paint(ui.painter(), Rect::from_center_size(pos2(r.center().x, r.center().y), vec2(size, size) * 0.5), icon, color);
    }
    resp.on_hover_text(hint)
}
