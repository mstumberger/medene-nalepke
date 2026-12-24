//! Barve svetlega in temnega videza ter nastavitev videza.
use eframe::egui::{self, Color32};
use medene_nalepke::app::theme::{self, Token};
use medene_nalepke::config::{Appearance, Config};

fn luminance(c: Color32) -> f64 {
    let part = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.039_28 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * part(c.r()) + 0.7152 * part(c.g()) + 0.0722 * part(c.b())
}

fn contrast(a: Color32, b: Color32) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn text_is_readable_in_both_themes() {
    use Token::*;
    let text: [(Token, &[Token]); 12] = [
        (Text, &[Page, Card, Sunk, Canvas, AccentSoft, ErrorSoft, WarnSoft, GoodSoft]),
        (Muted, &[Page, Card, Sunk, Canvas, AccentSoft]),
        (Accent, &[Page, Card, Sunk, AccentSoft]),
        (Error, &[Page, Card, ErrorSoft]),
        (Warn, &[Page, Card, Canvas, WarnSoft]),
        (Good, &[Page, Card, GoodSoft]),
        (OnPrimary, &[Primary, PrimaryHover]),
        (OnDanger, &[Danger]),
        (OnHeader, &[Header, HeaderRaised]),
        (OnHeaderMuted, &[Header, HeaderRaised]),
        (Text, &[Card]),
        (Muted, &[Card]),
    ];
    for dark in [false, true] {
        for (ink, grounds) in text {
            for ground in grounds {
                let k = contrast(ink.of(dark), ground.of(dark));
                assert!(k >= 4.5, "{ink:?} na {ground:?}, temen {dark}: {k:.2}");
            }
        }
        // robovi polj in izbira niso besedilo: 3 : 1
        for (line, ground) in [(Edge, Page), (Edge, Card), (Select, Canvas)] {
            let k = contrast(line.of(dark), ground.of(dark));
            assert!(k >= 3.0, "{line:?} na {ground:?}, temen {dark}: {k:.2}");
        }
    }
}

/// Nalepko presojamo po barvah, zato podlaga pod njo nima svoje.
#[test]
fn ground_under_labels_is_neutral() {
    for dark in [false, true] {
        let c = Token::Canvas.of(dark);
        let (r, g, b) = (i32::from(c.r()), i32::from(c.g()), i32::from(c.b()));
        assert!((r - g).abs() <= 6 && (g - b).abs() <= 6, "{c:?}");
    }
}

#[test]
fn appearance_switches_colours_and_motion() {
    let ctx = egui::Context::default();
    theme::setup(&ctx);
    assert_eq!(Color32::from(theme::PAGE_BG), Token::Page.of(false));
    assert!(ctx.style().animation_time > 0.0);
    theme::sync(&ctx, Appearance::Dark, true);
    assert_eq!(Color32::from(theme::PAGE_BG), Token::Page.of(true));
    assert_eq!(ctx.style().visuals.panel_fill, Token::Page.of(true));
    assert_eq!(ctx.style().animation_time, 0.0);
    // brez podatka o sistemu velja svetli videz
    theme::sync(&ctx, Appearance::System, false);
    assert_eq!(ctx.style().visuals.panel_fill, Token::Page.of(false));
    assert!(ctx.style().animation_time > 0.0);
}

#[test]
fn old_settings_open_with_light_theme_and_motion() {
    let old: Config = toml::from_str("setup_done = true\nadvanced = true").unwrap();
    assert_eq!((old.appearance, old.less_motion), (Appearance::Light, false));
    let new = Config { appearance: Appearance::System, less_motion: true, ..old };
    let back: Config = toml::from_str(&toml::to_string(&new).unwrap()).unwrap();
    assert_eq!((back.appearance, back.less_motion), (Appearance::System, true));
}
