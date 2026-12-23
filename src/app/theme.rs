//! Videz programa: pisave, barve, razmiki in skupni gradniki vseh zaslonov.
use crate::fonts;
use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, RichText, Stroke};

/// Edina poudarjena barva (modra).
pub const ACCENT: Color32 = Color32::from_rgb(29, 90, 166);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(214, 229, 248);
pub const RED: Color32 = Color32::from_rgb(178, 24, 24);
pub const ORANGE: Color32 = Color32::from_rgb(140, 80, 0);
pub const TEXT: Color32 = Color32::from_gray(20);
pub const MUTED: Color32 = Color32::from_gray(90);
pub const BORDER: Color32 = Color32::from_gray(205);
pub const PAGE_BG: Color32 = Color32::from_rgb(244, 244, 242);
pub const CARD_BG: Color32 = Color32::WHITE;
/// Podlaga pod sličicami in predogledom, da se belo ozadje nalepke loči od kartice.
pub const CANVAS_BG: Color32 = Color32::from_rgb(232, 232, 229);
pub const RADIUS: u8 = 8;

const BOLD: &str = "krepko";

/// Krepka pisava dane velikosti.
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

pub fn setup(ctx: &egui::Context) {
    use egui::{FontData, FontDefinitions, TextStyle};
    let mut defs = FontDefinitions::default();
    for (name, weight) in [("nunito", 600), ("nunito-krepko", 800)] {
        defs.font_data.insert(name.into(), FontData::from_static(fonts::raw("nunito", weight)).into());
    }
    let proportional = defs.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, "nunito".into());
    let mut heavy = proportional.clone();
    heavy.insert(0, "nunito-krepko".into());
    defs.families.insert(FontFamily::Name(BOLD.into()), heavy);
    ctx.set_fonts(defs);
    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(15.0)),
            (TextStyle::Body, FontId::proportional(17.0)),
            (TextStyle::Monospace, FontId::monospace(16.0)),
            (TextStyle::Button, FontId::proportional(18.0)),
            (TextStyle::Heading, bold(21.0)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.interact_size.y = 32.0;
        style.spacing.icon_width = 22.0;
        style.spacing.icon_width_inner = 14.0;
        style.spacing.combo_height = 420.0;
        let v = &mut style.visuals;
        v.panel_fill = PAGE_BG;
        v.window_fill = CARD_BG;
        v.extreme_bg_color = CARD_BG;
        v.selection.bg_fill = ACCENT_SOFT;
        v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
        v.hyperlink_color = ACCENT;
        // vidni robovi vnosnih polj in potrditvenih kvadratkov
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_gray(150));
        for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(6);
            // temnejše besedilo za slabše oči; namigi v poljih ostanejo bledi
            w.fg_stroke.color = TEXT;
        }
    });
}

/// Glavni gumb zaslona: poln, v poudarjeni barvi.
pub fn primary_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.into()).color(Color32::WHITE).font(bold(18.0)))
        .fill(ACCENT)
        .min_size(egui::vec2(130.0, 40.0))
}

/// Navaden velik gumb.
pub fn button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(text.into()).min_size(egui::vec2(110.0, 40.0))
}

/// Naslov razdelka.
pub fn section_header(ui: &mut egui::Ui, title: &str) {
    ui.add_space(10.0);
    ui.label(RichText::new(title).font(bold(21.0)));
    ui.add_space(2.0);
}

/// Okvir kartice ali plošče; izbrana ima poudarjen rob.
pub fn card_frame(selected: bool) -> egui::Frame {
    egui::Frame::new()
        .fill(CARD_BG)
        .stroke(if selected { Stroke::new(2.0_f32, ACCENT) } else { Stroke::new(1.0_f32, BORDER) })
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(10.0)
}

/// Okno nad zaslonom z naslovom. Vrne `true`, ko ga uporabnik zapre z Esc ali klikom ob njem.
pub fn modal(ctx: &egui::Context, id: &str, title: &str, width: f32, body: impl FnOnce(&mut egui::Ui)) -> bool {
    let frame = egui::Frame::popup(&ctx.style()).inner_margin(18.0);
    egui::Modal::new(egui::Id::new(id))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.heading(title);
            ui.add_space(6.0);
            body(ui);
        })
        .should_close()
}

/// Manj pomembno besedilo.
pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(MUTED).size(15.0)
}
