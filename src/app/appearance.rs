//! Okno »Videz«: svetel, temen ali kot sistem in izklop gibanja.
use super::theme::{self, icons, Icon, Token};
use crate::config::{Appearance, Config};
use eframe::egui::{self, pos2, vec2, Align2, Rect, Sense, Stroke, StrokeKind};

const OPTIONS: [(Appearance, &str, Icon); 3] =
    [(Appearance::Light, "Svetel", Icon::Sun), (Appearance::Dark, "Temen", Icon::Moon), (Appearance::System, "Kot sistem", Icon::Screen)];

/// Pomanjšan zaslon v svetlem ali temnem videzu.
fn miniature(p: &egui::Painter, r: Rect, dark: bool) {
    let c = |t: Token| t.of(dark);
    p.rect_filled(r, 0.0, c(Token::Page));
    p.rect_filled(Rect::from_min_size(r.min, vec2(r.width(), 16.0)), 0.0, c(Token::Header));
    theme::art::cell(p, r.min + vec2(12.0, 8.0), 5.0, c(Token::Primary), Stroke::NONE);
    let card = Rect::from_min_max(r.min + vec2(12.0, 28.0), pos2(r.right() - 12.0, r.bottom() - 12.0));
    p.rect(card, 6.0, c(Token::Card), Stroke::new(1.0_f32, c(Token::Border)), StrokeKind::Inside);
    for (y, w, t) in [(12.0, 0.5, Token::Text), (22.0, 0.7, Token::Muted)] {
        p.rect_filled(Rect::from_min_size(card.min + vec2(12.0, y), vec2(card.width() * w, 5.0)), 2.5, c(t));
    }
    p.rect_filled(Rect::from_min_size(pos2(card.right() - 54.0, card.bottom() - 20.0), vec2(44.0, 12.0)), 4.0, c(Token::Primary));
}

fn option(ui: &mut egui::Ui, selected: bool, value: Appearance, name: &str, icon: Icon) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(168.0, 160.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, selected, name));
    let p = ui.painter();
    let edge = if selected { Stroke::new(2.5_f32, Token::PrimaryDeep) } else if resp.hovered() || resp.has_focus() { Stroke::new(1.5_f32, theme::ACCENT) } else { Stroke::new(1.0_f32, theme::BORDER) };
    p.rect_filled(rect, f32::from(theme::RADIUS), if selected { theme::ACCENT_SOFT } else { theme::CARD_BG });
    let picture = Rect::from_min_max(rect.min + vec2(10.0, 10.0), pos2(rect.right() - 10.0, rect.bottom() - 46.0));
    match value {
        Appearance::Light => miniature(p, picture, false),
        Appearance::Dark => miniature(p, picture, true),
        Appearance::System => {
            // levo svetel, desno temen
            let (left, right) = picture.split_left_right_at_fraction(0.5);
            miniature(&p.with_clip_rect(left), picture, false);
            miniature(&p.with_clip_rect(right), picture, true);
        }
    }
    p.rect(rect, f32::from(theme::RADIUS), egui::Color32::TRANSPARENT, edge, StrokeKind::Inside);
    let y = rect.bottom() - 23.0;
    let ink = if selected { theme::ACCENT } else { theme::TEXT };
    icons::paint(p, Rect::from_center_size(pos2(rect.left() + 26.0, y), vec2(18.0, 18.0)), icon, ink);
    p.text(pos2(rect.left() + 44.0, y), Align2::LEFT_CENTER, name, theme::bold(theme::BODY), ink.get());
    resp.clicked()
}

/// `false`, ko se okno zapre.
pub fn ui(ctx: &egui::Context, cfg: &mut Config) -> bool {
    let mut close = false;
    let closed = theme::modal(ctx, "videz", "Videz", 528.0, |ui| {
        ui.label("Izberi, kar je tvojim očem prijetneje. Nalepke so v obeh videzih enake.");
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for (value, name, icon) in OPTIONS {
                if option(ui, cfg.appearance == value, value, name, icon) {
                    cfg.appearance = value;
                }
            }
        });
        ui.add_space(8.0);
        ui.checkbox(&mut cfg.less_motion, "Manj animacij").on_hover_text("Gumbi, kartice in okna se prikažejo brez prehodov.");
        theme::actions(ui, |ui| close = ui.add(theme::primary_button("Končano")).clicked());
    });
    !(close || closed)
}
