//! Uvoz SVG: ena slika, razstavljanje na plasti in obramba pred sovražnimi datotekami.
mod common;
use common::Temp;
use medene_nalepke::import::{self, Imported};
use medene_nalepke::model::Fields;
use medene_nalepke::output;
use medene_nalepke::render::{render, Options};
use medene_nalepke::template::{Element, Shape, Template};
use std::time::{Duration, Instant};

const PX: f64 = 8.0;

fn svg(body: &str) -> String {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="60mm" height="40mm" viewBox="0 0 600 400">{body}</svg>"#)
}

/// Sintetična risba: barve, luknje, prelivi, preoblikovanja, obrobe.
const ART: &str = r##"<defs>
  <linearGradient id="l" gradientUnits="userSpaceOnUse" x1="20" y1="0" x2="280" y2="0"><stop offset="0" stop-color="#d00000"/><stop offset="1" stop-color="#0000d0"/></linearGradient>
  <radialGradient id="r" cx="0.5" cy="0.5" r="0.5"><stop offset="0" stop-color="#ffffff"/><stop offset="1" stop-color="#008000"/></radialGradient>
</defs>
<rect x="20" y="20" width="260" height="120" fill="url(#l)"/>
<circle cx="450" cy="100" r="80" fill="url(#r)"/>
<path d="M40 180h160v160h-160z M80 220v80h80v-80z" fill="#222222"/>
<path fill-rule="evenodd" d="M240 180h160v160h-160z M280 220h80v80h-80z" fill="#a05000"/>
<g transform="translate(430 190) rotate(10)"><rect width="120" height="100" fill="#f0b000" stroke="#000000" stroke-width="8" opacity="0.8"/></g>
<path d="M30 370 Q150 330 300 370 T570 360" fill="none" stroke="#700070" stroke-width="6"/>"##;

fn shape() -> Shape {
    Shape::Rect { width: 60.0, height: 40.0, corner_r: 0.0, bleed: 0.0 }
}

fn import(temp: &Temp, text: &str, split: bool) -> Imported {
    let art = import::parse(text.as_bytes()).unwrap();
    import::design(&temp.store(), &art, "preizkus", shape(), split).unwrap()
}

fn draw(temp: &Temp, t: &Template) -> tiny_skia::Pixmap {
    let options = Options { assets_dir: Some(temp.store().assets_dir()), ..Default::default() };
    let r = render(t, &Fields::reference().values(), &options);
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    output::rasterize(&r.svg(false), PX, true).unwrap()
}

/// Delež pik, ki se opazno razlikujejo.
fn differs(a: &tiny_skia::Pixmap, b: &tiny_skia::Pixmap) -> f64 {
    assert_eq!((a.width(), a.height()), (b.width(), b.height()));
    let off = a.pixels().iter().zip(b.pixels()).filter(|(p, q)| {
        [(p.red(), q.red()), (p.green(), q.green()), (p.blue(), q.blue())].iter().any(|(x, y)| x.abs_diff(*y) > 24)
    });
    off.count() as f64 / a.pixels().len() as f64
}

fn count(t: &Template) -> (usize, usize) {
    let paths = t.elements.iter().filter(|l| matches!(l.el, Element::Path { .. })).count();
    let images = t.elements.iter().filter(|l| matches!(l.el, Element::Image { .. })).count();
    (paths, images)
}

#[test]
fn artboard_size_suggests_the_shape() {
    let art = import::parse(svg(ART).as_bytes()).unwrap();
    assert!((art.width - 60.0).abs() < 0.01 && (art.height - 40.0).abs() < 0.01);
    assert_eq!(import::suggested_shape(&art), Shape::Rect { width: 60.0, height: 40.0, corner_r: 0.0, bleed: 2.0 });
    let square = import::parse(br##"<svg xmlns="http://www.w3.org/2000/svg" width="50mm" height="50mm"><rect width="10" height="10"/></svg>"##).unwrap();
    assert!(matches!(import::suggested_shape(&square), Shape::Round { diameter, .. } if (diameter - 50.0).abs() < 0.11));
}

#[test]
fn one_picture_and_exploded_layers_look_the_same() {
    let temp = Temp::new();
    let one = import(&temp, &svg(ART), false);
    assert_eq!(count(&one.template), (0, 1));
    let parts = import(&temp, &svg(ART), true);
    let (paths, images) = count(&parts.template);
    assert!(paths >= 6 && images == 0, "{paths} {images} {:?}", parts.report);
    let off = differs(&draw(&temp, &one.template), &draw(&temp, &parts.template));
    assert!(off < 0.01, "razlika {off}");
    // prelivi so ostali prelivi, dizajn preživi zapis v datoteko
    assert_eq!(parts.template.elements.iter().filter(|l| l.style.gradient.is_some()).count(), 2);
    assert_eq!(Template::from_toml(&parts.template.to_toml()).unwrap(), parts.template);
}

#[test]
fn effects_become_one_picture_each_and_are_reported() {
    let body = r##"<defs>
      <mask id="m"><rect width="600" height="400" fill="#ffffff"/><circle cx="150" cy="200" r="60" fill="#000000"/></mask>
      <filter id="f"><feGaussianBlur stdDeviation="6"/></filter>
      <pattern id="p" width="20" height="20" patternUnits="userSpaceOnUse"><rect width="10" height="10" fill="#800000"/></pattern>
      <clipPath id="c"><circle cx="450" cy="100" r="60"/></clipPath>
    </defs>
    <g transform="translate(10 5)"><g mask="url(#m)"><rect x="60" y="120" width="200" height="160" fill="#004080"/></g></g>
    <g filter="url(#f)"><rect x="300" y="240" width="100" height="100" fill="#008040"/></g>
    <rect x="450" y="240" width="100" height="100" fill="url(#p)"/>
    <g clip-path="url(#c)"><rect x="380" y="30" width="140" height="140" fill="#c08000"/></g>"##;
    let temp = Temp::new();
    let one = import(&temp, &svg(body), false);
    let parts = import(&temp, &svg(body), true);
    assert_eq!(count(&parts.template), (0, 4), "{:?}", parts.report);
    assert!(parts.report.iter().any(|r| r.contains("učinki") && r.ends_with("4.")), "{:?}", parts.report);
    let off = differs(&draw(&temp, &one.template), &draw(&temp, &parts.template));
    assert!(off < 0.015, "razlika {off}");
}

#[test]
fn blending_keeps_what_is_underneath_visible() {
    let body = r##"<rect x="100" y="100" width="300" height="60" fill="#102030"/>
    <g style="mix-blend-mode:multiply"><rect x="60" y="60" width="480" height="200" fill="#fcc208"/></g>
    <rect x="100" y="300" width="100" height="50" fill="#008000"/>"##;
    let temp = Temp::new();
    let (one, parts) = (import(&temp, &svg(body), false), import(&temp, &svg(body), true));
    assert_eq!(count(&parts.template), (2, 1), "{:?}", parts.report);
    assert!(parts.report.iter().any(|r| r.contains("mešanjem")));
    let off = differs(&draw(&temp, &one.template), &draw(&temp, &parts.template));
    assert!(off < 0.01, "razlika {off}");
}

#[test]
fn gradients_named_in_css_classes_are_accepted() {
    let mut body = String::from("<defs>");
    for i in 0..40 {
        body += &format!(r##"<linearGradient id="g{i}"><stop offset="0" stop-color="#000"/><stop offset="1" stop-color="#fff"/></linearGradient>"##);
    }
    body += "</defs><style>";
    for i in 0..40 {
        body += &format!(".c{i}{{fill:url(#g{i})}}");
    }
    body += "</style>";
    for i in 0..3000 {
        body += &format!(r##"<rect class="c{}" x="{}" y="10" width="2" height="2"/>"##, i % 40, i % 500);
    }
    let temp = Temp::new();
    import(&temp, &svg(&body), false);
}

#[test]
fn artboard_clip_of_illustrator_stays_editable_and_text_becomes_outlines() {
    let body = r##"<defs><clipPath id="a"><rect width="600" height="400"/></clipPath></defs>
    <g clip-path="url(#a)"><text x="40" y="220" font-family="Ni take pisave" font-size="90" fill="#000000">Med 8</text></g>"##;
    let temp = Temp::new();
    let parts = import(&temp, &svg(body), true);
    let (paths, images) = count(&parts.template);
    assert!(paths >= 1 && images == 0, "{paths} {images} {:?}", parts.report);
    assert!(parts.report.iter().any(|r| r.contains("Besedilo")));
    assert!(parts.template.elements.iter().any(|l| matches!(&l.el, Element::Path { points, .. } if points.iter().any(|p| p.start))));
    let drawn = draw(&temp, &parts.template);
    // črke stojijo tam, kjer jih ima ena slika
    let one = import(&temp, &svg(body), false);
    assert!(drawn.pixels().iter().filter(|p| p.red() < 80).count() > 300);
    let off = differs(&draw(&temp, &one.template), &drawn);
    assert!(off < 0.01, "razlika {off}");
}

#[test]
fn reused_shapes_keep_their_size() {
    // tako zapiše črke pretvornik iz PDF: obris v <defs>, na mestu <use> s pomanjšavo
    let body = r##"<defs><path id="g" d="M0 0 L1000 0 L1000 1000 L0 1000 Z"/></defs>
    <use xlink:href="#g" transform="matrix(0.1 0 0 -0.1 100 200)" fill="#000000"/>
    <g transform="translate(20 10)"><use xlink:href="#g" x="300" y="100" transform="scale(0.5 0.2)" fill="#000000"/></g>"##;
    let temp = Temp::new();
    let (one, parts) = (import(&temp, &svg(body), false), import(&temp, &svg(body), true));
    assert_eq!(count(&parts.template), (2, 0));
    let off = differs(&draw(&temp, &one.template), &draw(&temp, &parts.template));
    assert!(off < 0.01, "razlika {off}");
}

#[test]
fn many_points_are_split_into_several_layers() {
    let mut d = String::new();
    for i in 0..300 {
        let (x, y) = ((i % 30) * 19, (i / 30) * 30);
        d.push_str(&format!("M{x} {y}h12v20h-12z "));
    }
    let temp = Temp::new();
    let parts = import(&temp, &svg(&format!(r##"<path d="{d}" fill="#000000"/>"##)), true);
    assert!(count(&parts.template).0 >= 3);
    assert!(parts.template.elements.iter().all(|l| matches!(&l.el, Element::Path { points, .. } if points.len() <= 500)));
}

#[test]
fn too_many_parts_fall_back_to_one_picture() {
    // vsak drugačne barve, zato se ne združijo
    let body: String = (0..900).map(|i| format!(r##"<rect x="{}" y="{}" width="8" height="8" fill="#{:06x}"/>"##, (i % 60) * 10, (i / 60) * 20, i * 7)).collect();
    let temp = Temp::new();
    let parts = import(&temp, &svg(&body), true);
    assert_eq!(count(&parts.template), (0, 1));
    assert!(parts.report[0].contains("preveč delov"));
}

fn refused(text: &[u8]) -> bool {
    let start = Instant::now();
    let out = import::parse(text).is_err();
    assert!(start.elapsed() < Duration::from_secs(10));
    out
}

#[test]
fn hostile_files_are_refused_quickly() {
    // gnezdenje
    let deep = svg(&format!("{}<rect width=\"9\" height=\"9\"/>{}", "<g>".repeat(100_000), "</g>".repeat(100_000)));
    assert!(refused(deep.as_bytes()));
    // ogromne mere
    assert!(refused(br#"<svg xmlns="http://www.w3.org/2000/svg" width="1e9" height="1e9"><rect width="5" height="5"/></svg>"#));
    // razvijanje entitet ("billion laughs") in zunanje entitete
    let mut laughs = String::from("<?xml version=\"1.0\"?><!DOCTYPE svg [<!ENTITY a0 \"haha\">");
    for i in 1..10 {
        laughs.push_str(&format!("<!ENTITY a{i} \"{}\">", format!("&a{};", i - 1).repeat(10)));
    }
    laughs.push_str("]><svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\"><text>&a9;</text></svg>");
    assert!(refused(laughs.as_bytes()));
    assert!(refused(br#"<!DOCTYPE svg [<!ENTITY x SYSTEM "file:///etc/passwd">]><svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><text>&x;</text></svg>"#));
    // bomba iz <use>
    let mut bomb = String::from(r#"<defs><rect id="u0" width="1" height="1"/>"#);
    for i in 1..12 {
        bomb.push_str(&format!(r##"<g id="u{i}">{}</g>"##, format!(r##"<use xlink:href="#u{}"/>"##, i - 1).repeat(10)));
    }
    bomb.push_str(r##"</defs><use xlink:href="#u11"/>"##);
    assert!(refused(svg(&bomb).as_bytes()));
    assert!(refused(svg(r#"<filter id="f"><feMorphology radius="100000"/></filter><g filter="url(#f)"><rect width="9" height="9"/></g>"#).as_bytes()));
    assert!(refused(&[0x1f, 0x8b, 8, 0, 0]));
    assert!(refused(b"\xff\xfe\x00"));
    assert!(refused(b"<html></html>"));
    assert!(refused(&vec![b' '; 11 * 1024 * 1024]));
}

#[test]
fn illustrator_doctype_with_plain_entities_is_accepted() {
    let text = r#"<?xml version="1.0"?><!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd" [<!ENTITY ns_svg "http://www.w3.org/2000/svg">]><svg xmlns="&ns_svg;" width="20mm" height="20mm"><rect width="10" height="10"/></svg>"#;
    assert!(import::parse(text.as_bytes()).is_ok());
}

#[test]
fn outside_references_and_scripts_are_never_read_or_kept() {
    let temp = Temp::new();
    let secret = temp.write("skrivnost.svg", svg(r##"<rect width="600" height="400" fill="#ff00ff"/>"##).as_bytes());
    let body = format!(
        r##"<script>alert(1)</script>
        <image href="{0}" width="600" height="400"/>
        <image xlink:href="file://{0}" width="600" height="400"/>
        <image href="http://example.invalid/a.png" width="600" height="400"/>
        <image href="data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHdpZHRoPSI5IiBoZWlnaHQ9IjkiPjxyZWN0IHdpZHRoPSI5IiBoZWlnaHQ9IjkiLz48L3N2Zz4=" width="600" height="400"/>
        <rect width="10" height="10" fill="#000000" onclick="alert(1)"/>"##,
        secret.display()
    );
    for split in [false, true] {
        let got = import(&temp, &svg(&body), split);
        let pm = draw(&temp, &got.template);
        assert!(!pm.pixels().iter().any(|p| p.red() > 240 && p.green() < 20 && p.blue() > 240));
        for a in temp.store().assets() {
            let data = String::from_utf8_lossy(&std::fs::read(&a.path).unwrap()).into_owned();
            assert!(!data.contains("script") && !data.contains("alert") && !data.contains("example.invalid") && !data.contains("skrivnost"));
        }
    }
}
