//! Videz programa: pisave, mere, svetli in temni slog ter skupni gradniki vseh zaslonov.
//!
//! Zasloni ne poznajo barv in velikosti, ampak samo imena od tukaj.
pub mod art;
pub mod icons;
mod palette;
mod widgets;

pub use icons::Icon;
pub use palette::*;
pub use widgets::*;

use crate::config::Appearance;
use crate::fonts;
use eframe::egui::{self, style::ScrollStyle, Color32, CornerRadius, FontFamily, FontId, Shadow, Stroke, Theme, ThemePreference};

/// Zaobljenost vnosnih polj in gumbov, kartic in oken.
pub const RADIUS_SMALL: u8 = 8;
pub const RADIUS: u8 = 14;
pub const RADIUS_LARGE: u8 = 18;

/// Naslov zaslona, okna in razdelka (pisava `display`).
pub const TITLE: f32 = 30.0;
pub const DIALOG_TITLE: f32 = 26.0;
pub const SECTION: f32 = 23.0;
/// Oznaka polja in napis na glavnem gumbu (pisava `bold`).
pub const LABEL: f32 = 18.0;
pub const BODY: f32 = 17.0;
/// Pojasnila; manjšega besedila v programu ni, razen na merilih urejevalnika.
pub const HINT: f32 = 15.0;

/// Višina glavnih gumbov.
pub const HIT: f32 = 40.0;

/// Trajanje prehodov (s).
const MOTION: f32 = 0.14;

const BOLD: &str = "krepko";
const DISPLAY: &str = "naslov";

/// Krepka pisava dane velikosti.
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

/// Pisava naslovov (Rokkitt, ista kot na nalepkah).
pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(DISPLAY.into()))
}

/// Mehka rjava senca: 0 = kartica, 1 = dvignjena kartica.
pub fn lift_shadow(lift: f32) -> Shadow {
    let mix = |a: f32, b: f32| a + (b - a) * lift;
    let strength = if is_dark() { 2.2 } else { 1.0 };
    Shadow { offset: [0, mix(2.0, 9.0) as i8], blur: mix(8.0, 24.0) as u8, spread: 0, color: shade((mix(22.0, 52.0) * strength) as u8, is_dark()) }
}

/// Barva sence: rjava v svetlem videzu; v temnem črna, ker bi bila rjava svetlejša od zatemnjene podlage.
fn shade(alpha: u8, dark: bool) -> Color32 {
    let (r, g, b) = if dark { (0, 0, 0) } else { (46, 27, 14) };
    Color32::from_rgba_unmultiplied(r, g, b, alpha)
}

fn install_fonts(ctx: &egui::Context) {
    use egui::{FontData, FontDefinitions, FontTweak};
    let mut defs = FontDefinitions::default();
    for (name, weight) in [("nunito", 600), ("nunito-krepko", 800)] {
        defs.font_data.insert(name.into(), FontData::from_static(fonts::raw("nunito", weight)).into());
    }
    // Rokkitt ima nizke male črke
    let slab = FontData::from_static(fonts::raw("rokkitt", 800)).tweak(FontTweak { scale: 1.08, y_offset_factor: 0.04, ..Default::default() });
    defs.font_data.insert("rokkitt".into(), slab.into());
    let proportional = defs.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, "nunito".into());
    let mut heavy = proportional.clone();
    heavy.insert(0, "nunito-krepko".into());
    let mut slab = heavy.clone();
    slab.insert(0, "rokkitt".into());
    defs.families.insert(FontFamily::Name(BOLD.into()), heavy);
    defs.families.insert(FontFamily::Name(DISPLAY.into()), slab);
    ctx.set_fonts(defs);
}

fn style(style: &mut egui::Style, dark: bool) {
    use egui::TextStyle;
    let c = |t: Token| t.of(dark);
    style.text_styles = [
        (TextStyle::Small, FontId::proportional(HINT)),
        (TextStyle::Body, FontId::proportional(BODY)),
        (TextStyle::Monospace, FontId::monospace(16.0)),
        (TextStyle::Button, FontId::proportional(LABEL)),
        (TextStyle::Heading, display(DIALOG_TITLE)),
    ]
    .into();
    let s = &mut style.spacing;
    s.item_spacing = egui::vec2(10.0, 8.0);
    s.button_padding = egui::vec2(14.0, 7.0);
    s.interact_size.y = 36.0;
    s.icon_width = 24.0;
    s.icon_width_inner = 14.0;
    s.icon_spacing = 8.0;
    s.combo_height = 420.0;
    s.menu_margin = egui::Margin::same(8);
    s.tooltip_width = 420.0;
    // drsnik se vidi tudi brez miške nad njim
    s.scroll = ScrollStyle { bar_width: 10.0, floating_width: 6.0, handle_min_length: 40.0, dormant_handle_opacity: 0.45, ..ScrollStyle::floating() };

    let v = &mut style.visuals;
    v.dark_mode = dark;
    v.panel_fill = c(PAGE_BG);
    v.window_fill = c(CARD_BG);
    v.window_stroke = Stroke::new(1.0_f32, c(BORDER));
    v.window_corner_radius = CornerRadius::same(RADIUS);
    v.menu_corner_radius = CornerRadius::same(12);
    let deep = if dark { 150 } else { 60 };
    v.window_shadow = Shadow { offset: [0, 14], blur: 44, spread: 0, color: shade(deep + 20, dark) };
    v.popup_shadow = Shadow { offset: [0, 6], blur: 20, spread: 0, color: shade(deep, dark) };
    v.extreme_bg_color = if dark { c(SUNK) } else { Color32::WHITE };
    v.faint_bg_color = c(SUNK);
    v.code_bg_color = c(SUNK);
    v.warn_fg_color = c(ORANGE);
    v.error_fg_color = c(RED);
    v.selection.bg_fill = c(ACCENT_SOFT);
    v.selection.stroke = Stroke::new(1.5_f32, c(ACCENT));
    v.hyperlink_color = c(ACCENT);
    v.slider_trailing_fill = true;
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);
    let looks = [
        (&mut v.widgets.noninteractive, CARD_BG, BORDER),
        (&mut v.widgets.inactive, CARD_BG, EDGE),
        (&mut v.widgets.hovered, ACCENT_SOFT, Token::PrimaryDeep),
        (&mut v.widgets.active, ACCENT_SOFT, ACCENT),
        (&mut v.widgets.open, ACCENT_SOFT, Token::PrimaryDeep),
    ];
    for (w, fill, edge) in looks {
        // enako kot veliki gumbi (`Btn`), da imajo gumbi, polja in izbirniki en sam radij
        w.corner_radius = CornerRadius::same(RADIUS_SMALL + 2);
        w.weak_bg_fill = c(fill);
        w.bg_fill = c(fill);
        w.bg_stroke = Stroke::new(1.0_f32, c(edge));
        w.fg_stroke = Stroke::new(1.5_f32, c(TEXT));
        w.expansion = 0.0;
    }
    // drsni gumb in kljukica
    v.widgets.active.fg_stroke = Stroke::new(2.0_f32, c(ACCENT));
}

/// Pisave in oba sloga; kliče se enkrat ob zagonu.
pub fn setup(ctx: &egui::Context) {
    install_fonts(ctx);
    for theme in [Theme::Light, Theme::Dark] {
        ctx.style_mut_of(theme, |s| style(s, theme == Theme::Dark));
    }
    ctx.options_mut(|o| o.fallback_theme = Theme::Light);
    sync(ctx, Appearance::Light, false);
}

/// Uveljavi izbrani videz; kliče se pred vsako sliko, ker se lahko spremeni tudi videz sistema.
pub fn sync(ctx: &egui::Context, appearance: Appearance, less_motion: bool) {
    let wanted = match appearance {
        Appearance::Light => ThemePreference::Light,
        Appearance::Dark => ThemePreference::Dark,
        Appearance::System => ThemePreference::System,
    };
    if ctx.options(|o| o.theme_preference) != wanted {
        ctx.set_theme(wanted);
    }
    set_dark(ctx.theme() == Theme::Dark);
    let time = if less_motion { 0.0 } else { MOTION };
    if ctx.style().animation_time != time {
        ctx.all_styles_mut(|s| s.animation_time = time);
    }
}

/// Ožji razmiki za zaslone z veliko orodji (napredni tisk); besedilo ostane enako veliko.
pub fn dense(ui: &mut egui::Ui) {
    let s = ui.spacing_mut();
    s.button_padding = egui::vec2(12.0, 6.0);
    s.interact_size.y = 32.0;
    s.icon_width = 22.0;
}

/// Orodna vrstica: mirni gumbi brez roba, da izstopa samo glavni.
pub fn toolbar(ui: &mut egui::Ui) {
    dense(ui);
    quiet_look(ui);
}

/// Gumbi brez roba, brez spremembe velikosti.
pub fn quiet_look(ui: &mut egui::Ui) {
    let w = &mut ui.visuals_mut().widgets.inactive;
    w.weak_bg_fill = SUNK.get();
    w.bg_stroke = Stroke::new(1.0_f32, SUNK);
}
