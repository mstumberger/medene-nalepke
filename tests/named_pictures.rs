//! Slike iz knjižnice v predlogah: `file = "slika:<oznaka>"`, po želji z barvo `#rrggbb`.
mod common;

use common::Temp;
use medene_nalepke::clipart::{self, CLIPS};
use medene_nalepke::config::Config;
use medene_nalepke::data::package;
use medene_nalepke::model::Fields;
use medene_nalepke::output;
use medene_nalepke::render::{render, Options, Rendered};
use medene_nalepke::template::{all_builtin, builtin, Element, Layer, Shape, Template};

const BEE: &str = "slika:cmrlj-gravura";

fn design(file: &str) -> Template {
    let mut t = medene_nalepke::template::blank(Shape::Rect { width: 40.0, height: 40.0, corner_r: 0.0, bleed: 0.0 }, "s sliko");
    t.elements.truncate(1);
    t.elements.push(Layer::from(Element::Image { file: file.into(), x: 0.0, y: 0.0, w: 30.0, h: 30.0, rotation: 0.0 }));
    t
}

fn draw(t: &Template, assets: Option<std::path::PathBuf>) -> Rendered {
    render(t, &Fields::reference().values(), &Options { assets_dir: assets, ..Default::default() })
}

fn pixels(r: &Rendered) -> Vec<u8> {
    output::rasterize(&r.svg(false), 6.0, true).unwrap().data().to_vec()
}

fn empty() -> Rendered {
    let mut t = design(BEE);
    t.elements.truncate(1);
    draw(&t, None)
}

#[test]
fn a_gallery_picture_is_drawn_without_any_file() {
    let r = draw(&design(BEE), None);
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert!(pixels(&r) != pixels(&empty()), "PNG");
    assert!(r.svg(false).contains("data:image/svg+xml;base64,"), "SVG");
    let blank = output::pdf(&empty().svg(false)).unwrap();
    assert!(output::pdf(&r.svg(false)).unwrap().len() > blank.len() + 2000, "PDF");
}

#[test]
fn recolour_changes_the_drawing_and_a_picture_with_many_colours_stays() {
    let black = pixels(&draw(&design(BEE), None));
    let red = draw(&design(&format!("{BEE}#ff0000")), None);
    assert!(red.problems.is_empty(), "{:?}", red.problems);
    assert!(pixels(&red) != black);
    assert!(pixels(&red).chunks(4).any(|p| p[0] > 200 && p[1] < 40 && p[2] < 40), "rdeča");

    let many = CLIPS.iter().find(|c| clipart::recolour(c.svg, "#ff0000").is_none()).unwrap();
    let plain = draw(&design(&format!("slika:{}", many.slug)), None);
    let asked = draw(&design(&format!("slika:{}#ff0000", many.slug)), None);
    assert!(asked.problems.is_empty() && pixels(&plain) == pixels(&asked));
}

#[test]
fn a_wrong_or_hostile_name_is_a_missing_picture_and_reads_no_file() {
    // datoteke s temi imeni obstajajo v mapi slik, pa se ne smejo prebrati
    let tmp = Temp::new();
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><rect width="1" height="1" fill="#000000"/></svg>"##;
    tmp.write("assets/x.svg", svg);
    tmp.write("assets/slika:moja.svg", svg);
    let assets = tmp.0.join("assets");
    let long = format!("slika:{}", "a".repeat(100_000));
    for name in [
        "slika:",
        "slika:ni-take-slike",
        "slika:moja.svg",
        "slika:../x",
        "slika:../x.svg",
        "slika:/etc/passwd",
        "slika:a#zzzzzz",
        "slika:cmrlj-gravura#zzzzzz",
        "slika:cmrlj-gravura#fff",
        "slika:cmrlj-gravura#ff0000ff",
        "slika:cmrlj-gravura#ff0000\"/>",
        "slika:Cmrlj-gravura",
        long.as_str(),
    ] {
        let r = draw(&design(name), Some(assets.clone()));
        assert_eq!(r.problems.len(), 1, "{name:.60}");
        assert!(r.problems[0].contains("ni mogoče prebrati") && r.problems[0].len() < 200, "{}", r.problems[0]);
        assert!(pixels(&r) == pixels(&empty()), "{name:.60}");
        assert!(clipart::named(name).is_none(), "{name:.60}");
    }
}

#[test]
fn the_layer_is_named_after_the_picture() {
    assert_eq!(design(BEE).elements[1].display_name(), "Slika: Čmrlj, gravura");
    assert_eq!(design("slika:ni-take-slike").elements[1].display_name(), "Slika");
}

fn file_of(t: &Template) -> &str {
    let Element::Image { file, .. } = &t.elements[1].el else { panic!("ni slike") };
    file
}

#[test]
fn packages_and_backups_keep_the_reference_without_copying_a_file() {
    let name = format!("{BEE}#8a6d1f");
    let t = design(&name);
    let (first, other, third) = (Temp::new(), Temp::new(), Temp::new());
    let text = package::export_design(&first.store(), &t).unwrap();
    assert!(!text.contains("[[image]]"), "slika ni del paketa");
    let store = other.store();
    let id = package::import_design(&store, text.as_bytes()).unwrap();
    let imported = store.templates().into_iter().find(|d| d.id == id).unwrap().template;
    assert_eq!(file_of(&imported), name);
    assert!(store.assets().is_empty());
    assert!(pixels(&draw(&imported, Some(store.assets_dir()))) == pixels(&draw(&t, None)));

    let backup = package::export_backup(&store, &Config::default()).unwrap();
    let store = third.store();
    package::import_backup(&store, backup.as_bytes()).unwrap();
    let restored = store.templates().into_iter().find(|d| !d.builtin).unwrap().template;
    assert_eq!(file_of(&restored), name);
    assert!(store.assets().is_empty());
}

#[test]
fn every_gallery_name_in_a_built_in_design_exists() {
    for (id, _) in all_builtin() {
        for layer in &builtin(id).unwrap().elements {
            if let Element::Image { file, .. } = &layer.el {
                if clipart::is_named(file) {
                    assert!(clipart::named(file).is_some(), "{id}: {file}");
                }
            }
        }
    }
}
