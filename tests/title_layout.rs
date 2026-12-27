//! Ime medu na vgrajenih dizajnih: z vsakim običajnim imenom mora biti videti namerno postavljeno.
//!
//! Pravilo za vsak dizajn in vsako ime iz `NAMES`:
//! - višina črk je vedno enaka: dolgo ime se zoži, nikoli pomanjša (`scale` = 1), in to ne pod
//!   `FLOOR` prvotne širine; zadnja beseda se nikoli ne odreže;
//! - črnilo je na sredini (ali na svojem robu) na `CENTRE_MM` natančno in vsaj `EDGE_MM` od reza;
//! - ime se ne dotika ničesar (`GAP_MM`): ali je v celoti na mirni podlagi ali povsem mimo plasti;
//! - podnaslov ima isto os kot ime.
//!
//! Merijo se narisane točke, ne okvirji besedila: okras nima okvirja, okvir slike pa je večji od
//! risbe. Plasti se rišejo vsaka zase, tako kot pri preverjanju količine v `src/enlarge.rs`.
use medene_nalepke::model::Fields;
use medene_nalepke::output::rasterize;
use medene_nalepke::render::{render, text_fit, Options, Rendered};
use medene_nalepke::template::{builtin, preview_kind, Align, Element, Template, TextEl, BUILTIN};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

pub const NAMES: [&str; 15] = [
    "Gozdni med", "Cvetlični med", "Akacijev med", "Lipov med", "Kostanjev med", "Hojev med", "Smrekov med", "Ajdov med",
    "Med lipa kostanj", "Pozno cvetlični med", "Regratov med", "Med oljne ogrščice", "Kremni med", "Med s satjem",
    "Ognjičev med",
];
/// Točk na milimeter.
const PX: f64 = 8.0;
/// Točka šteje za narisano od te prekrivnosti naprej.
const INK: u8 = 48;
/// Najmanjši razmik med imenom in sosedi. Pol milimetra se pri običajni razdalji še vidi kot razmik.
const GAP_MM: f64 = 0.5;
/// Najmanjša oddaljenost imena od reza: pole se pri tiskanju zamaknejo za milimeter ali dva.
const EDGE_MM: f64 = 3.0;
const CENTRE_MM: f64 = 0.3;
/// Najmočnejša zožitev črk. Pod sedmimi desetinami so navpične poteze krepkih pisav vidno tanjše od
/// vodoravnih in ime ni več videti kot ista pisava.
const FLOOR: f64 = 0.70;
/// Klasični dizajni so posnetek stare tiskane nalepke z velikim obrobljenim imenom med črtama; tam
/// velja meja programa (`render::MIN_CONDENSE`), pod katero bi se začela manjšati višina.
const FLOOR_CLASSIC: f64 = 0.65;
/// Največja razlika sosednjih točk podlage, da je še mirna (preliv da, rob lika ne).
const CALM: u8 = 16;

struct Picture {
    w: usize,
    h: usize,
    rgba: Vec<u8>,
}

impl Picture {
    fn of(svg: &str) -> Picture {
        let pm = rasterize(svg, PX, false).unwrap();
        Picture { w: pm.width() as usize, h: pm.height() as usize, rgba: pm.data().to_vec() }
    }
    fn at(&self, i: usize) -> &[u8] {
        &self.rgba[4 * i..4 * i + 4]
    }
    fn ink(&self) -> Vec<usize> {
        (0..self.w * self.h).filter(|i| self.at(*i)[3] >= INK).collect()
    }
}

fn text(t: &Template, i: usize) -> Option<&TextEl> {
    match &t.elements[i].el {
        Element::Text(te) => Some(te),
        _ => None,
    }
}

fn find(t: &Template, keys: &[&str]) -> Option<usize> {
    (0..t.elements.len()).find(|i| text(t, *i).is_some_and(|te| te.runs.iter().any(|r| keys.iter().any(|k| r.text.contains(k)))))
}

fn fields(name: &str) -> Fields {
    let mut f = Fields::reference();
    f.kind = name.into();
    // najdaljši običajni prevod, da podnaslov zasede ves svoj prostor
    f.subtitle = "LATE BLOSSOM HONEY".into();
    f
}

fn draw(t: &Template, f: &Fields) -> Rendered {
    render(t, &f.values_for(t), &Options::default())
}

fn only(t: &Template, keep: usize) -> Template {
    let mut one = t.clone();
    for (i, l) in one.elements.iter_mut().enumerate() {
        l.visible = l.visible && i == keep;
    }
    one
}

/// Točke, ki so od danih oddaljene največ `px`.
fn grown(ink: &[usize], w: usize, h: usize, px: usize) -> Vec<bool> {
    let mut on = vec![false; w * h];
    let mut out = on.clone();
    ink.iter().for_each(|i| on[*i] = true);
    for &i in ink {
        let (x, y) = (i % w, i / w);
        out[i] = true;
        // notranjosti ni treba širiti
        if x > 0 && x + 1 < w && y > 0 && y + 1 < h && on[i - 1] && on[i + 1] && on[i - w] && on[i + w] {
            continue;
        }
        for yy in y.saturating_sub(px)..=(y + px).min(h - 1) {
            out[yy * w + x.saturating_sub(px)..=yy * w + (x + px).min(w - 1)].fill(true);
        }
    }
    out
}

fn layer_name(t: &Template, i: usize) -> String {
    match &t.elements[i].el {
        Element::Text(te) => format!("besedilo »{}«", te.id),
        Element::Ornament { kind, .. } => format!("okras {kind:?}"),
        Element::Image { file, .. } => format!("slika {file}"),
        el => format!("{el:?}").chars().take_while(|c| c.is_alphanumeric()).collect(),
    }
}

/// Kaj je pri imenu medu narobe na tem dizajnu; prazno, če nič.
pub fn title_problems(id: &str, t: &Template) -> Vec<String> {
    let Some(ti) = find(t, &["{vrsta}", "{VRSTA}"]) else { return vec![format!("{id}: na dizajnu ni imena medu")] };
    let te = text(t, ti).unwrap();
    let floor = if id.starts_with("klasicna-") { FLOOR_CLASSIC } else { FLOOR };
    let mut out = Vec::new();
    // vsako ugotovitev samo enkrat, z najslabšim imenom
    let mut worst: BTreeMap<&str, (f64, String)> = BTreeMap::new();
    let mut note = |what: &'static str, by: f64, text: String| {
        if worst.get(what).is_none_or(|(old, _)| by > *old) {
            worst.insert(what, (by, text));
        }
    };
    if let Some(sub) = find(t, &["{podnaslov}"]).and_then(|i| text(t, i)) {
        if (sub.x, sub.align) != (te.x, te.align) {
            out.push(format!("{id}: podnaslov ima drugo os (x = {}) kot ime (x = {})", sub.x, te.x));
        }
    }

    let empty = draw(t, &fields(NAMES[0]));
    let cut = Picture::of(&format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{0}mm" height="{1}mm" viewBox="0 0 {0} {1}"><path d="{2}"/></svg>"##,
        empty.w, empty.h, empty.cut
    ));
    let (w, h) = (cut.w, cut.h);
    let mut titles: Vec<(&str, Vec<bool>)> = Vec::new();
    for name in NAMES {
        let f = fields(name);
        let r = draw(&only(t, ti), &f);
        let written = r.prints.iter().map(|p| p.text.as_str()).collect::<String>();
        if written.to_lowercase() != name.to_lowercase() {
            out.push(format!("{id}: namesto »{name}« piše »{written}«"));
        }
        let fit = text_fit(t, ti, &f.values_for(t)).unwrap();
        if fit.scale < 0.999 {
            note("višina", 1.0 - fit.scale, format!("»{name}« je pomanjšano na {:.2}", fit.scale));
        }
        if fit.condense < floor - 0.0005 {
            note("zožitev", 1.0 - fit.condense, format!("»{name}« je zoženo na {:.3}, najmanj {floor:.2}", fit.condense));
        }
        let ink = Picture::of(&r.svg(false)).ink();
        let (x0, x1) = (ink.iter().map(|i| i % w).min().unwrap() as f64 / PX, (ink.iter().map(|i| i % w).max().unwrap() + 1) as f64 / PX);
        let anchor = r.w / 2.0 + te.x;
        let outline = if te.stroke.is_some() { te.stroke_width } else { 0.0 };
        let off = match te.align {
            Align::Center => (x0 + x1) / 2.0 - anchor,
            Align::Left => x0 + outline / 2.0 - anchor,
            Align::Right => x1 - outline / 2.0 - anchor,
        };
        if off.abs() > CENTRE_MM {
            note("poravnava", off.abs(), format!("»{name}« je {off:+.2} mm od svoje osi"));
        }
        if te.max_width > 0.0 && x1 - x0 > te.max_width + outline + 2.0 / PX {
            note("širina", x1 - x0, format!("»{name}« je široko {:.1} mm, prostora je {:.1} mm", x1 - x0, te.max_width));
        }
        let near_cut = grown(&ink, w, h, (EDGE_MM * PX) as usize);
        let outside = near_cut.iter().enumerate().filter(|(i, on)| **on && cut.at(*i)[3] < INK).count();
        if outside > 0 {
            note("rez", outside as f64, format!("»{name}« je bliže kot {EDGE_MM} mm od reza"));
        }
        titles.push((name, grown(&ink, w, h, (GAP_MM * PX) as usize)));
    }

    let near: Vec<usize> = (0..w * h).filter(|i| titles.iter().any(|(_, on)| on[*i])).collect();
    let above = ti + 1..t.elements.len();
    // spodnje plasti od vrha navzdol: kar je pod mirno podlago imena, se ne vidi
    for i in above.clone().chain((0..ti).rev()) {
        let layer = &t.elements[i];
        // satovje pod imenom je pri klasičnih dizajnih bleda podlaga čez vse polje
        if !layer.visible || matches!(layer.el, Element::Honeycomb { .. }) {
            continue;
        }
        if matches!(layer.el, Element::Background { .. }) {
            break;
        }
        let pic = Picture::of(&draw(&only(t, i), &fields(NAMES[0])).svg(false));
        let hit = near.iter().filter(|p| pic.at(**p)[3] >= INK).count();
        if hit == 0 {
            continue;
        }
        let name = layer_name(t, i);
        let full = near.iter().all(|p| pic.at(*p)[3] >= INK);
        if above.contains(&i) || !full {
            let who = titles.iter().filter(|(_, on)| near.iter().any(|p| on[*p] && pic.at(*p)[3] >= INK)).map(|(n, _)| *n);
            out.push(format!("{id}: {name} je bliže kot {GAP_MM} mm pri: {}", who.collect::<Vec<_>>().join(", ")));
            continue;
        }
        let edge = |p: usize, q: usize| q < w * h && pic.at(p).iter().zip(pic.at(q)).any(|(a, b)| a.abs_diff(*b) > CALM);
        let near_set = |q: usize| near.binary_search(&q).is_ok();
        if near.iter().any(|p| [p + 1, p + w].iter().any(|q| near_set(*q) && edge(*p, *q))) {
            out.push(format!("{id}: {name} ima pod imenom risbo, ne mirne podlage"));
        }
        if layer.opacity >= 1.0 && near.iter().all(|p| pic.at(*p)[3] >= 250) {
            break;
        }
    }
    out.extend(worst.into_values().map(|(_, text)| format!("{id}: {text}")));
    out
}

/// Dela na več nitih, ker je izrisov več tisoč.
pub fn all_problems(designs: &[(String, Template)]) -> Vec<String> {
    let (next, found) = (AtomicUsize::new(0), Mutex::new(BTreeMap::new()));
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                while let Some((id, t)) = designs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let problems = title_problems(id, t);
                    found.lock().unwrap().insert(id.clone(), problems);
                }
            });
        }
    });
    found.into_inner().unwrap().into_values().flatten().collect()
}

#[test]
fn the_honey_name_sits_right_on_every_design_with_every_name() {
    let designs: Vec<(String, Template)> = BUILTIN.iter().map(|(id, _)| (id.to_string(), builtin(id).unwrap())).collect();
    let wrong = all_problems(&designs);
    assert!(wrong.is_empty(), "{} težav:\n{}", wrong.len(), wrong.join("\n"));
}

/// Tudi ime, ki ga kaže slika v galeriji, je med preverjenimi, zato velja zanj isto pravilo.
#[test]
fn the_name_in_the_catalogue_is_one_of_the_checked_names() {
    for (id, _) in BUILTIN {
        let kind = preview_kind(id).unwrap();
        assert!(NAMES.contains(&kind), "{id}: {kind}");
    }
}

/// Pravilo mora res najti slabo postavljeno ime, sicer zgornji test ne pove ničesar.
#[test]
fn a_badly_placed_name_is_found() {
    let good = builtin("sodobna-bela-80").unwrap();
    let ti = find(&good, &["{VRSTA}"]).unwrap();
    let with = |change: &dyn Fn(&mut TextEl)| {
        let mut t = good.clone();
        let Element::Text(te) = &mut t.elements[ti].el else { unreachable!() };
        change(te);
        title_problems("poskus", &t).join("\n")
    };
    assert_eq!(with(&|_| {}), "");
    assert!(with(&|te| te.x += 1.0).contains("drugo os"));
    assert!(with(&|te| te.y -= 3.0).contains("besedilo »podnaslov«"));
    assert!(with(&|te| te.max_width = 50.0).contains("je zoženo na"));
    assert!(with(&|te| te.max_width = 30.0).contains("je pomanjšano na"));
    assert!(with(&|te| (te.runs[0].size, te.max_width) = (12.0, 90.0)).contains("od reza"));
}

/// Skrajni točki črnila (mm od sredine) edinega besedila na praznem dizajnu.
fn ink_edges(words: &str, tracking: f64, align: &str) -> (f64, f64) {
    let source = format!(
        "name = \"x\"\n[shape]\nkind = \"rect\"\nwidth = 90.0\nheight = 30.0\n\n[[element]]\ntype = \"text\"\nid = \"a\"\nplace = \"line\"\ny = 3.0\nalign = \"{align}\"\n\
         runs = [{{ text = \"{words}\", font = \"barlow-condensed\", weight = 600, size = 8.0, color = \"#000000\", tracking = {tracking} }}]\n"
    );
    let r = draw(&Template::from_toml(&source).unwrap(), &fields("Gozdni med"));
    let p = Picture::of(&r.svg(false));
    // podlaga je bela, zato šteje temna točka in ne prekrivnost
    let dark: Vec<usize> = (0..p.w * p.h).filter(|i| p.at(*i)[0] < 128 && p.at(*i)[3] > 128).map(|i| i % p.w).collect();
    let mm = |x: usize| (x as f64 - p.w as f64 / 2.0) / PX;
    (mm(*dark.iter().min().unwrap()), mm(*dark.iter().max().unwrap() + 1))
}

/// Poravnano je črnilo: razmik za zadnjo črko in prazen prostor ob skrajnih črkah ne štejeta.
#[test]
fn text_is_aligned_by_its_ink() {
    for tracking in [0.0, 0.3] {
        for words in ["LIPOV", "Jaz", "A"] {
            let (a, b) = ink_edges(words, tracking, "center");
            assert!(((a + b) / 2.0).abs() <= 0.15, "{words} {tracking}: {a} {b}");
            let (a, _) = ink_edges(words, tracking, "left");
            assert!(a.abs() <= 0.15, "{words} {tracking}: levi rob {a}");
            let (_, b) = ink_edges(words, tracking, "right");
            assert!(b.abs() <= 0.15, "{words} {tracking}: desni rob {b}");
        }
    }
    // namerni presledek na začetku ostane
    assert!(ink_edges("  LIPOV", 0.0, "left").0 > 1.0);
}
