//! Risbe v vektorjih: celica satovja, znak programa, satovje v vrhu okna in kozarec.
use super::palette::{Token, PRIMARY};
use eframe::egui::{epaint::PathShape, pos2, vec2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};
use std::f32::consts::PI;

/// Pokončna celica satovja s polmerom `r`.
pub fn hexagon(c: Pos2, r: f32) -> Vec<Pos2> {
    (0..6).map(|i| PI / 3.0 * i as f32 - PI / 2.0).map(|a| c + r * vec2(a.cos(), a.sin())).collect()
}

pub fn cell(p: &Painter, c: Pos2, r: f32, fill: impl Into<Color32>, stroke: impl Into<Stroke>) {
    p.add(Shape::Path(PathShape::convex_polygon(hexagon(c, r), fill, stroke.into())));
}

/// Satovje, ki proti levi izginja; samo okras, zato komaj vidno.
pub fn honeycomb(p: &Painter, area: Rect, r: f32, color: Color32) {
    let p = p.with_clip_rect(area.intersect(p.clip_rect()));
    let (w, h) = (r * 3.0_f32.sqrt(), r * 1.5);
    let rows = (area.height() / h).ceil() as i32 + 1;
    let cols = (area.width() / w).ceil() as i32 + 1;
    for row in 0..rows {
        for col in 0..cols {
            let shift = if row % 2 == 0 { 0.0 } else { w / 2.0 };
            let c = pos2(area.right() - col as f32 * w - shift, area.top() + row as f32 * h);
            let near = ((c.x - area.left()) / area.width()).clamp(0.0, 1.0);
            p.add(Shape::closed_line(hexagon(c, r), Stroke::new(1.5_f32, color.gamma_multiply(near * near))));
        }
    }
}

fn drop(c: Pos2, r: f32) -> Vec<Pos2> {
    let mut pts = vec![c - vec2(0.0, 2.1 * r)];
    pts.extend((0..=16).map(|i| -PI / 6.0 + (4.0 * PI / 3.0) * i as f32 / 16.0).map(|a| c + r * vec2(a.cos(), a.sin())));
    pts
}

/// Znak programa: celica, čez njo nalepka s kapljo (poenostavljena ikona).
pub fn mark(p: &Painter, c: Pos2, r: f32) {
    cell(p, c, r, PRIMARY, Stroke::new(r * 0.09, Color32::from_rgb(255, 224, 138)));
    let label = Rect::from_center_size(c, vec2(r * 2.05, r * 0.78));
    p.rect_filled(label.expand(r * 0.09), r * 0.2, Token::Header);
    p.rect_filled(label, r * 0.12, Color32::from_rgb(255, 246, 221));
    p.add(Shape::convex_polygon(drop(c + vec2(-0.55 * r, 0.1 * r), r * 0.17), Color32::from_rgb(224, 138, 18), Stroke::NONE));
    for (y, w) in [(-0.13, 1.0), (0.13, 0.7)] {
        let line = Rect::from_min_size(c + vec2(-0.22 * r, y * r - 0.07 * r), vec2(w * r, 0.14 * r));
        p.rect_filled(line, 0.07 * r, Color32::from_rgb(122, 76, 34));
    }
}

/// Kozarec medu z nalepko; `blank` = nalepka je še prazna (črtkana).
pub fn jar(p: &Painter, area: Rect, blank: bool) {
    let k = (area.width() / 100.0).min(area.height() / 120.0);
    let o = area.center() - vec2(50.0, 60.0) * k;
    let at = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(o + vec2(x0, y0) * k, o + vec2(x1, y1) * k);
    let round = |r: f32| CornerRadius::same((r * k).round().clamp(0.0, 255.0) as u8);
    let line = Stroke::new((2.4 * k).max(1.5), Token::Text);
    // steklo, med in odsev
    p.rect(at(10.0, 24.0, 90.0, 116.0), round(14.0), Token::Card, line, StrokeKind::Middle);
    let honey = CornerRadius { nw: 0, ne: 0, sw: round(10.0).sw, se: round(10.0).se };
    p.rect_filled(at(14.0, 36.0, 86.0, 112.0), honey, PRIMARY);
    p.rect_filled(at(14.0, 36.0, 86.0, 40.0), 0.0, Token::PrimaryHover);
    p.rect_filled(at(19.0, 44.0, 23.0, 104.0), round(2.0), Color32::from_white_alpha(90));
    // pokrov
    p.rect(at(14.0, 6.0, 86.0, 24.0), round(5.0), Token::HeaderRaised, line, StrokeKind::Middle);
    for i in 0..7 {
        let x = 22.0 + 9.3 * i as f32;
        p.line_segment([o + vec2(x, 11.0) * k, o + vec2(x, 19.0) * k], Stroke::new(1.4 * k, Token::HeaderLine));
    }
    let label = at(24.0, 52.0, 76.0, 98.0);
    let ink = Color32::from_rgb(122, 76, 34);
    p.rect_filled(label, round(4.0), Color32::from_rgb(255, 246, 221));
    if blank {
        let edge = label.shrink(4.0 * k);
        let corners = [edge.left_top(), edge.right_top(), edge.right_bottom(), edge.left_bottom(), edge.left_top()];
        p.extend(Shape::dashed_line(&corners, Stroke::new(1.6 * k, ink), 4.0 * k, 3.0 * k));
        for d in [vec2(6.0, 0.0), vec2(0.0, 6.0)] {
            p.line_segment([label.center() - d * k, label.center() + d * k], Stroke::new(2.4 * k, ink));
        }
    } else {
        cell(p, label.center_top() + vec2(0.0, 13.0 * k), 7.0 * k, PRIMARY, Stroke::new(1.5 * k, ink));
        for (y, w) in [(26.0, 36.0), (33.0, 26.0), (39.0, 30.0)] {
            let c = label.center_top() + vec2(0.0, y * k);
            p.rect_filled(Rect::from_center_size(c, vec2(w, 3.2) * k), 1.6 * k, ink);
        }
    }
}
