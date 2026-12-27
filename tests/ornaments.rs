//! Medeni okraski, novi vgrajeni dizajni, prostor za ročno količino in obroba imena.
use medene_nalepke::model::Fields;
use medene_nalepke::rules::{self, Level};
use medene_nalepke::template::{self, Element, Layer, OrnamentKind};
use medene_nalepke::render;

fn draw(t: &template::Template) -> render::Rendered {
    render::render(t, &Fields::reference().values_for(t), &render::Options::default())
}

#[test]
fn every_built_in_design_passes_the_rules_with_sample_data() {
    for (id, _) in template::BUILTIN {
        let t = template::builtin(id).unwrap();
        let f = Fields::reference();
        let r = draw(&t);
        let blocked: Vec<String> = rules::check(&t, &f, &r).into_iter().filter(|x| x.level == Level::Block).map(|x| x.text).collect();
        assert!(blocked.is_empty() && r.problems.is_empty(), "{id}: {blocked:?} {:?}", r.problems);
    }
}

#[test]
fn every_ornament_draws_on_every_shape_in_its_colours() {
    for id in ["klasicna-okrogla-60", "klasicna-amfora", "klasicna-pravokotna", "klasicna-ovalna"] {
        let shape = template::builtin(id).unwrap().shape;
        for (kind, name, ..) in OrnamentKind::ALL {
            let mut t = template::blank(shape.clone(), name);
            t.elements.truncate(1);
            let plain = draw(&t).svg(false);
            t.elements.push(Layer::from(Element::Ornament { kind, color: "#123456".into(), color2: "#654321".into() }));
            let r = draw(&t);
            let svg = r.svg(false);
            assert!(r.problems.is_empty() && svg.len() > plain.len() + 200, "{id} {name}");
            assert!(svg.contains("#123456"), "{id} {name}");
            assert!(!svg.contains("NaN") && !svg.contains("inf,"), "{id} {name}");
            let back = template::Template::from_toml(&t.to_toml()).unwrap();
            assert_eq!(back, t, "{id} {name}");
        }
    }
}

#[test]
fn a_box_for_handwriting_is_a_warning_and_never_silent() {
    let t = template::builtin("rocna-kolicina").unwrap();
    for quantity in ["900 g", ""] {
        let mut f = Fields::reference();
        f.quantity = quantity.into();
        let found = rules::check(&t, &f, &draw(&t));
        assert!(found.iter().any(|x| x.level == Level::Warn && x.text.contains("količino vpiši ročno")), "{found:?}");
        assert!(found.iter().all(|x| x.level != Level::Block), "{found:?}");
    }
    // brez označenega okvira je manjkajoča količina še vedno napaka
    let mut bare = t.clone();
    bare.elements.iter_mut().for_each(|l| l.style.handwritten = false);
    assert!(rules::check(&bare, &Fields::reference(), &draw(&bare)).iter().any(|x| x.level == Level::Block));
}

#[test]
fn both_languages_follow_the_chosen_honey() {
    let t = template::builtin("dvojezicna-okrogla").unwrap();
    let mut f = Fields::reference();
    f.country = "Hrvaška".into();
    let v = f.values_for(&t);
    assert_eq!(v["drzava_en"], "Croatia");
    assert_eq!(v["podnaslov"], "FOREST HONEY");
}

#[test]
fn an_empty_logo_slot_is_only_a_hint_on_screen() {
    let t = template::builtin("darilo-okrogla").unwrap();
    let r = draw(&t);
    assert!(r.preview_svg(true).contains("stroke-dasharray=\"1.2 0.8\""));
    assert!(!r.svg(true).contains("stroke-dasharray=\"1.2 0.8\""));
}

#[test]
fn the_name_outline_is_one_switch() {
    let mut t = template::builtin("dvojezicna-okrogla").unwrap();
    assert_eq!(rules::name_outline(&t), Some(false));
    let plain = draw(&t).svg(false);
    rules::set_name_outline(&mut t, true);
    assert_eq!(rules::name_outline(&t), Some(true));
    assert_ne!(draw(&t).svg(false), plain);
    rules::set_name_outline(&mut t, false);
    assert_eq!(draw(&t).svg(false), plain);
}
