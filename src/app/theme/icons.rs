//! Ena družina ikon, narisanih s črtami (neodvisne od znakov v pisavah).
use super::palette::{FAINT, TEXT};
use eframe::egui::{self, vec2, Color32, Pos2, Rect, Sense, Shape, Stroke, StrokeKind};
use std::f32::consts::PI;

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Text,
    TextCircle,
    Image,
    Rect,
    Ellipse,
    Circle,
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
    Amphora,
    Jar,
    Search,
    Check,
    Warn,
    Info,
    Back,
    Next,
    Plus,
    Minus,
    Printer,
    Pencil,
    Folder,
    Import,
    Refresh,
    Sun,
    Moon,
    Screen,
    More,
    Star,
    StarFull,
}

/// Nariše ikono v kvadrat `r`.
pub fn paint(p: &egui::Painter, r: Rect, icon: Icon, color: impl Into<Color32>) {
    let color: Color32 = color.into();
    let s = Stroke::new((r.width() / 11.0).max(1.4), color);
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
        Icon::Star | Icon::StarFull => {
            let pts: Vec<Pos2> = (0..10)
                .map(|i| {
                    let a = -PI / 2.0 + PI * i as f32 / 5.0;
                    let q = if i % 2 == 0 { 0.48 } else { 0.21 };
                    at(0.5 + q * a.cos(), 0.54 + q * a.sin())
                })
                .collect();
            if icon == Icon::StarFull {
                // zvezda ni izbočena: petkotnik v sredini in pet krakov
                let inner: Vec<Pos2> = pts.iter().skip(1).step_by(2).copied().collect();
                p.add(Shape::convex_polygon(inner, color, Stroke::NONE));
                for i in (0..10).step_by(2) {
                    p.add(Shape::convex_polygon(vec![pts[(i + 9) % 10], pts[i], pts[i + 1]], color, Stroke::NONE));
                }
            }
            p.add(Shape::closed_line(pts, s));
        }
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
        Icon::Circle => arc(0.5, 0.5, 0.4, 0.4, 0.0, 2.0 * PI),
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
        Icon::Amphora => {
            arc(0.5, 1.1, 0.72, 0.9, PI * 1.25, PI * 1.75);
            arc(0.5, 1.1, 0.4, 0.42, PI * 1.25, PI * 1.75);
            line(&[(0.0, 0.46), (0.22, 0.8)]);
            line(&[(1.0, 0.46), (0.78, 0.8)]);
        }
        Icon::Jar => {
            // trapez z izboklino zgoraj; zgornji in spodnji rob se na sredini spustita
            let hill = (0..=12).map(|i| PI * (1.04 + 0.92 * i as f32 / 12.0)).map(|a| (0.5 + 0.17 * a.cos(), 0.31 + 0.19 * a.sin()));
            let mut pts = vec![(0.05, 0.84), (0.11, 0.26)];
            pts.extend(hill);
            pts.extend([(0.89, 0.26), (0.95, 0.84), (0.72, 0.89), (0.5, 0.9), (0.28, 0.89), (0.05, 0.84), (0.06, 0.74)]);
            line(&pts);
        }
        Icon::Search => {
            arc(0.43, 0.43, 0.31, 0.31, 0.0, 2.0 * PI);
            line(&[(0.66, 0.66), (0.92, 0.92)]);
        }
        Icon::Check => line(&[(0.12, 0.54), (0.4, 0.8), (0.88, 0.22)]),
        Icon::Warn | Icon::Info => {
            if icon == Icon::Warn {
                line(&[(0.5, 0.08), (0.95, 0.88), (0.05, 0.88), (0.5, 0.08), (0.95, 0.88)]);
                line(&[(0.5, 0.38), (0.5, 0.6)]);
                p.circle_filled(at(0.5, 0.74), s.width * 0.75, color);
            } else {
                arc(0.5, 0.5, 0.44, 0.44, 0.0, 2.0 * PI);
                line(&[(0.5, 0.46), (0.5, 0.74)]);
                p.circle_filled(at(0.5, 0.29), s.width * 0.75, color);
            }
        }
        Icon::Back | Icon::Next => {
            let m = |x: f32| if icon == Icon::Back { x } else { 1.0 - x };
            line(&[(m(0.1), 0.5), (m(0.9), 0.5)]);
            line(&[(m(0.42), 0.18), (m(0.1), 0.5), (m(0.42), 0.82)]);
        }
        Icon::Plus => {
            line(&[(0.5, 0.12), (0.5, 0.88)]);
            line(&[(0.12, 0.5), (0.88, 0.5)]);
        }
        Icon::Minus => line(&[(0.12, 0.5), (0.88, 0.5)]),
        Icon::Printer => {
            line(&[(0.26, 0.34), (0.26, 0.08), (0.74, 0.08), (0.74, 0.34)]);
            line(&[(0.26, 0.74), (0.08, 0.74), (0.08, 0.34), (0.92, 0.34), (0.92, 0.74), (0.74, 0.74)]);
            boxed(0.26, 0.56, 0.74, 0.92);
        }
        Icon::Pencil => {
            line(&[(0.1, 0.9), (0.17, 0.64), (0.7, 0.11), (0.89, 0.3), (0.36, 0.83), (0.1, 0.9)]);
            line(&[(0.58, 0.23), (0.77, 0.42)]);
        }
        Icon::Folder => line(&[(0.08, 0.84), (0.08, 0.18), (0.4, 0.18), (0.5, 0.32), (0.92, 0.32), (0.92, 0.84), (0.08, 0.84), (0.08, 0.7)]),
        Icon::Import => {
            line(&[(0.5, 0.06), (0.5, 0.62)]);
            line(&[(0.27, 0.4), (0.5, 0.63), (0.73, 0.4)]);
            line(&[(0.1, 0.64), (0.1, 0.9), (0.9, 0.9), (0.9, 0.64)]);
        }
        Icon::Refresh => {
            arc(0.5, 0.52, 0.37, 0.37, -PI * 0.25, PI * 1.3);
            line(&[(0.5, 0.24), (0.78, 0.26), (0.8, -0.02)]);
        }
        Icon::Sun => {
            arc(0.5, 0.5, 0.2, 0.2, 0.0, 2.0 * PI);
            for i in 0..8 {
                let (y, x) = (PI / 4.0 * i as f32).sin_cos();
                line(&[(0.5 + 0.33 * x, 0.5 + 0.33 * y), (0.5 + 0.47 * x, 0.5 + 0.47 * y)]);
            }
        }
        Icon::Moon => {
            let tip = |a: f32| (0.46 + 0.4 * a.cos(), 0.52 + 0.4 * a.sin());
            let mut pts: Vec<(f32, f32)> = (0..=20).map(|i| tip(0.1 + PI * 1.32 * i as f32 / 20.0)).collect();
            pts.extend((0..=14).map(|i| PI * 1.05 - PI * 0.98 * i as f32 / 14.0).map(|a| (0.68 + 0.33 * a.cos(), 0.36 + 0.33 * a.sin())));
            pts.push(pts[0]);
            line(&pts);
        }
        Icon::Screen => {
            boxed(0.06, 0.12, 0.94, 0.7);
            line(&[(0.5, 0.7), (0.5, 0.9)]);
            line(&[(0.28, 0.9), (0.72, 0.9)]);
        }
        Icon::More => {
            for x in [0.18, 0.5, 0.82] {
                p.circle_filled(at(x, 0.5), r.width() * 0.085, color);
            }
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
            ui.painter().rect(r.shrink(0.5), 7.0, v.weak_bg_fill, v.bg_stroke, StrokeKind::Inside);
        }
        let color = if enabled { TEXT } else { FAINT };
        paint(ui.painter(), Rect::from_center_size(r.center(), vec2(size, size) * 0.5), icon, color);
    }
    resp.on_hover_text(hint)
}
