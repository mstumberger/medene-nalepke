//! Knjižnica slik: seznam, vsaka risba skozi izris programa, iskanje in okno v urejevalniku
//! (kliki v celem programu brez okna), nato shranjevanje, paket .nalepka in PDF.
mod common;

use common::Temp;
use eframe::egui::{self, pos2, vec2, Event, Key, Modifiers, Pos2, Rect, Shape as Paint};
use medene_nalepke::app::{App, Session};
use medene_nalepke::clipart::{recolour, search, Category, Look, CLIPS, COLOURS};
use medene_nalepke::config::{Config, Store};
use medene_nalepke::data::{package, safety};
use medene_nalepke::model::Fields;
use medene_nalepke::output;
use medene_nalepke::render::{clean_svg, render, Options, Rendered};
use medene_nalepke::template::{Element, Layer, Shape, Template};
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

const DESIGN: &str = "klasicna-okrogla-60";
const MENU: &str = "Slika iz galerije...";

fn art() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/slike")
}

fn show(t: &Template, assets: PathBuf) -> Rendered {
    render(t, &Fields::reference().values(), &Options { assets_dir: Some(assets), ..Default::default() })
}

// ---------- seznam ----------

#[test]
fn catalogue_has_302_entries_with_unique_slugs_names_categories_and_looks() {
    assert_eq!(CLIPS.len(), 302);
    let slugs: HashSet<&str> = CLIPS.iter().map(|c| c.slug).collect();
    let names: HashSet<&str> = CLIPS.iter().map(|c| c.name).collect();
    assert_eq!((slugs.len(), names.len()), (CLIPS.len(), CLIPS.len()));
    for c in CLIPS {
        assert!(!c.name.trim().is_empty() && !c.keywords.trim().is_empty(), "{}", c.slug);
        assert!(c.slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'), "{}", c.slug);
    }
    for category in Category::ALL {
        assert!(CLIPS.iter().any(|c| c.category == category), "{category:?}");
    }
    for look in Look::ALL {
        assert!(CLIPS.iter().any(|c| c.look == look), "{look:?}");
    }
}

/// Zapis licenc in mapa se ujemata v obe smeri; vsaka vrstica ima vir, avtorja (izvirne risbe ga nimajo), CC0, naslov in datum.
#[test]
fn every_file_has_a_licence_row_and_every_row_has_a_file() {
    let record = std::fs::read_to_string(art().join("LICENCES.md")).unwrap();
    let rows: Vec<Vec<&str>> = record.lines().filter(|l| l.starts_with("| ") && l.contains(".svg |")).map(|l| l.trim_matches('|').split('|').map(str::trim).collect()).collect();
    assert_eq!(rows.len(), CLIPS.len());
    for row in &rows {
        let [file, name, source, author, licence, title, date] = row[..] else { panic!("{row:?}") };
        let clip = CLIPS.iter().find(|c| format!("{}.svg", c.slug) == file).unwrap_or_else(|| panic!("{file} ni na seznamu"));
        assert_eq!(clip.name, name, "{file}");
        let downloaded = source.starts_with("https://openclipart.org/detail/") && author.starts_with('@');
        let drawn = source == "izvirna risba za ta program" && author == "-";
        assert!((downloaded || drawn) && licence == "CC0 1.0", "{row:?}");
        assert!(!title.is_empty() && date.len() == 10, "{row:?}");
    }
    let files: HashSet<String> = std::fs::read_dir(art()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| n.ends_with(".svg")).collect();
    assert_eq!(files.len(), CLIPS.len());
    assert!(CLIPS.iter().all(|c| files.contains(&format!("{}.svg", c.slug))), "vsaka datoteka je na seznamu");
}

/// Vdelane datoteke so samo risbe: brez skript, dogodkov, zunanjih sklicev in vgrajenih slik,
/// z viewBox; posamezna največ 130 kB, vse skupaj največ 9 MB.
#[test]
fn pictures_carry_no_active_content_and_stay_small() {
    let mut total = 0;
    for c in CLIPS {
        let text = std::str::from_utf8(c.svg).unwrap();
        let lower = text.to_lowercase();
        for marker in ["<script", "<foreignobject", "<image", "<!doctype", "<!entity", "javascript:", "data:", "@import", "<iframe", "<animate", "<set "] {
            assert!(!lower.contains(marker), "{}: {marker}", c.slug);
        }
        // atributi dogodkov (onload=, onclick= ...)
        assert!(!lower.split(|ch: char| ch.is_whitespace()).any(|w| w.starts_with("on") && w.contains('=')), "{}", c.slug);
        for link in lower.split("href=").skip(1) {
            assert!(link.starts_with("\"#") || link.starts_with("'#"), "{}: zunanji sklic", c.slug);
        }
        for link in lower.split("url(").skip(1) {
            assert!(link.starts_with('#') || link.starts_with("\"#") || link.starts_with("'#") || link.starts_with("&quot;#"), "{}: url()", c.slug);
        }
        assert!(lower.contains("viewbox="), "{}", c.slug);
        assert!(c.svg.len() <= 130_000, "{}: {} B", c.slug, c.svg.len());
        total += c.svg.len();
    }
    assert!(total <= 9 * 1024 * 1024, "{total} B");
}

#[test]
fn single_colour_pictures_can_be_recoloured_and_others_cannot() {
    let clip = |slug: &str| CLIPS.iter().find(|c| c.slug == slug).unwrap();
    let gold = COLOURS.iter().find(|c| c.0 == "Zlata").unwrap().1;
    let out = recolour(clip("kaplja").svg, gold).unwrap();
    let text = String::from_utf8(out.clone()).unwrap();
    assert!(text.contains(gold) && !text.contains("#000000") && clean_svg(&out).is_some());
    // več barv ali preliv: ostane, kot je
    assert!(recolour(clip("cebelica-vesela").svg, gold).is_none());
    assert!(recolour(clip("satje-z-medom").svg, gold).is_none());
    let many = CLIPS.iter().filter(|c| recolour(c.svg, gold).is_some()).count();
    assert!(many >= 60, "enobarvnih je {many}");
}

/// Vsaka risba gre skozi čiščenje SVG in izris programa; narisano je v svojem okvirju in nikjer drugje.
#[test]
fn every_picture_renders_inside_its_own_frame() {
    const PX: f64 = 4.0;
    let mut wrong = Vec::new();
    for c in CLIPS {
        assert!(clean_svg(c.svg).is_some(), "{}", c.slug);
        let picture = Element::Image { file: format!("{}.svg", c.slug), x: 0.0, y: 0.0, w: 20.0, h: 20.0, rotation: 0.0 };
        let t = Template {
            name: "Slika".into(),
            description: String::new(),
            shape: Shape::Rect { width: 60.0, height: 60.0, corner_r: 0.0, bleed: 0.0 },
            overprint: None,
            elements: vec![Layer::from(picture)],
            references: Vec::new(),
        };
        let pm = output::rasterize(&show(&t, art()).svg(false), PX, false).unwrap();
        let (mut inside, mut outside) = (0, 0);
        for (i, p) in pm.pixels().iter().enumerate() {
            if p.alpha() == 0 {
                continue;
            }
            let (x, y) = ((i as u32 % pm.width()) as f64 / PX, (i as u32 / pm.width()) as f64 / PX);
            // okvir 20 mm na sredini nalepke 60 mm, z robom za glajenje
            if (19.5..40.5).contains(&x) && (19.5..40.5).contains(&y) {
                inside += 1;
            } else {
                outside += 1;
            }
        }
        if inside == 0 || outside > 0 {
            wrong.push((c.slug, inside, outside));
        }
    }
    assert!(wrong.is_empty(), "(slika, pik v okvirju, pik zunaj): {wrong:?}");
}

#[test]
fn search_ignores_diacritics_and_case_and_keeps_the_category() {
    let slugs = |q: &str, k: Option<Category>| search(q, k, None).into_iter().map(|i| CLIPS[i].slug).collect::<Vec<_>>();
    assert_eq!(slugs("cebela", None), slugs("ČEBELA", None));
    assert!(slugs("čebela", None).contains(&"cebela-silhueta"));
    assert!(slugs("bee", None).contains(&"cebela-silhueta"));
    for q in ["lipa", "linden", "LIPOV CVET", "lipov"] {
        assert!(slugs(q, None).contains(&"lipa-drevo") && slugs(q, None).contains(&"lipov-list"), "{q}");
    }
    assert!(slugs("sončnica", None).contains(&"soncnica"));
    assert_eq!(slugs("soncnica", None), slugs("sončnica", None));
    for (q, slug) in [("robinija", "akacija"), ("bozic", "jelka-okrasena"), ("velika noc", "pirhi-trije"), ("cmrlj", "cmrlj-gravura"), ("poroka", "prstana-zlata")] {
        assert!(slugs(q, None).contains(&slug), "{q}");
    }
    assert_eq!(slugs("", None).len(), CLIPS.len());
    assert!(slugs("med kozarec", Some(Category::Med)).contains(&"kozarec-medu-preprost"));
    assert!(slugs("lipa", Some(Category::Cebele)).is_empty());
    assert!(!slugs("lipa", None).contains(&"cebela-in-tulipani"));
    assert!(slugs("ni take slike", None).is_empty());

    let drawn = search("", Some(Category::Cebele), Some(Look::Gravura));
    assert!(!drawn.is_empty() && drawn.iter().all(|&i| CLIPS[i].category == Category::Cebele && CLIPS[i].look == Look::Gravura));
    assert_eq!(Look::ALL.iter().map(|&l| search("", None, Some(l)).len()).sum::<usize>(), CLIPS.len());
}

// ---------- okno v urejevalniku ----------

struct Ui {
    ctx: egui::Context,
    app: App,
    time: f64,
    shapes: Vec<egui::epaint::ClippedShape>,
    store: Store,
    _dir: Temp,
}

fn flat<'a>(shape: &'a Paint, out: &mut Vec<&'a Paint>) {
    match shape {
        Paint::Vec(list) => list.iter().for_each(|s| flat(s, out)),
        s => out.push(s),
    }
}

impl Ui {
    fn new() -> Ui {
        let dir = Temp::new();
        let store = dir.store();
        let cfg = Config { fields: Fields::reference(), ..Config::default() };
        dir.write("nastavitve/nastavitve.toml", toml::to_string(&cfg).unwrap().as_bytes());
        let ctx = egui::Context::default();
        let app = App::new(&ctx, Session::new(store.clone()), Some(&format!("uredi:{DESIGN}")));
        // dnevna kopija nastane v ozadju; mapa se sme izbrisati šele po njej
        for _ in 0..200 {
            if !safety::backups(&store).is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let mut ui = Ui { ctx, app, time: 0.0, shapes: Vec::new(), store, _dir: dir };
        ui.settle();
        ui
    }

    fn step(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let modifiers = events.iter().find_map(|e| if let Event::Key { modifiers, .. } = e { Some(*modifiers) } else { None });
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100.0, 720.0))),
            time: Some(self.time),
            modifiers: modifiers.unwrap_or_default(),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        self.shapes = self.ctx.run(input, |ctx| app.frame(ctx)).shapes;
    }

    fn settle(&mut self) {
        (0..6).for_each(|_| self.step(Vec::new()));
    }

    fn texts(&self) -> Vec<(String, Rect)> {
        let mut out = Vec::new();
        for clipped in &self.shapes {
            let mut list = Vec::new();
            flat(&clipped.shape, &mut list);
            for s in list {
                if let Paint::Text(t) = s {
                    let rect = t.galley.mesh_bounds.translate(t.pos.to_vec2());
                    if clipped.clip_rect.intersects(rect) {
                        out.push((t.galley.text().to_string(), rect));
                    }
                }
            }
        }
        out
    }

    fn sees(&self, text: &str) -> bool {
        self.texts().iter().any(|(t, _)| t == text)
    }

    fn click(&mut self, text: &str) {
        let texts = self.texts();
        let found = texts.iter().rev().find(|(t, _)| t == text);
        let pos = found.unwrap_or_else(|| panic!("ni besedila »{text}«: {:?}", texts.iter().map(|(t, _)| t).collect::<Vec<_>>())).1.center();
        let button = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.step(vec![Event::PointerMoved(pos)]);
        self.step(vec![button(true)]);
        self.step(vec![button(false)]);
        // miška stran od kartic in gumbov
        self.step(vec![Event::PointerMoved(pos2(1.0, 719.0))]);
        self.settle();
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.step(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]);
        self.step(vec![Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers }]);
        self.settle();
    }

    fn type_text(&mut self, text: &str) {
        self.step(vec![Event::Text(text.into())]);
        self.settle();
    }

    fn open_gallery(&mut self) {
        self.click("+ Dodaj");
        self.click(MENU);
        assert!(self.sees("Slike") && self.sees("Ločila in vogali"), "okno z galerijo se odpre");
    }

    fn design(&self) -> Template {
        self.app.session().current.as_ref().unwrap().template.clone()
    }

    fn pictures(&self) -> Vec<String> {
        self.design().elements.iter().filter_map(|l| if let Element::Image { file, .. } = &l.el { Some(file.clone()) } else { None }).collect()
    }
}

#[test]
fn gallery_inserts_one_centred_picture_and_one_undo_removes_it() {
    let mut ui = Ui::new();
    let before = ui.design();
    assert!(ui.pictures().is_empty());
    ui.open_gallery();
    assert!(ui.sees("Čebela v letu, gravura"));
    // iskalno polje ima tipkovnico že ob odprtju
    ui.type_text("lipa");
    assert!(ui.sees("Lipa, drevo") && ui.sees("Lipov list") && !ui.sees("Čebela v letu, gravura"));
    ui.click("Lipov list");
    assert!(!ui.sees("Ločila in vogali"), "okno se zapre");
    assert_eq!(ui.pictures(), ["lipov-list.svg"]);
    let after = ui.design();
    assert_eq!(after.elements.len(), before.elements.len() + 1);
    let Element::Image { x, y, w, h, .. } = &after.elements.last().unwrap().el else { panic!("slika je na vrhu") };
    assert_eq!((*x, *y), (0.0, 0.0));
    assert!((w.max(*h) - 24.0).abs() < 0.02, "40 % od 60 mm: {w} x {h}");
    ui.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(ui.design(), before);
}

#[test]
fn enter_takes_the_first_match_escape_closes_and_no_match_says_so() {
    let mut ui = Ui::new();
    let before = ui.design();
    ui.open_gallery();
    ui.type_text("ni take slike");
    assert!(ui.sees("Nobena slika se ne ujema. Poskusi z drugo besedo ali izberi »Vse«."));
    ui.key(Key::Enter, Modifiers::NONE);
    assert_eq!(ui.design(), before);
    ui.key(Key::Escape, Modifiers::NONE);
    assert!(!ui.sees("Ločila in vogali"));
    ui.open_gallery();
    ui.click("Panji");
    assert!(ui.sees(&format!("Najdenih: {}", search("", Some(Category::Panji), None).len())));
    assert!(ui.sees("Nakladni panj") || ui.sees("Panj na stojalu"));
    ui.click("Vse");
    ui.open_search("čebela");
    ui.key(Key::Enter, Modifiers::NONE);
    assert_eq!(ui.pictures(), [format!("{}.svg", CLIPS[search("cebela", None, None)[0]].slug)]);
}

#[test]
fn style_filter_and_colour_change_what_is_inserted() {
    let mut ui = Ui::new();
    ui.open_gallery();
    assert!(ui.sees(&format!("Najdenih: {}", CLIPS.len())));
    ui.click("Silhuete");
    assert!(ui.sees(&format!("Najdenih: {}", search("", None, Some(Look::Silhueta)).len())));
    ui.open_search("kaplja");
    ui.colour("Zlata");
    ui.click("Kaplja");
    assert_eq!(ui.pictures(), ["kaplja-b8860b.svg"]);
    let file = std::fs::read_to_string(ui.store.assets_dir().join("kaplja-b8860b.svg")).unwrap();
    assert!(file.contains("#b8860b"));
}

impl Ui {
    /// Klik na krožec z barvo; krožec nima besedila, zato ga poiščemo ob napisu »Barva:«.
    fn colour(&mut self, name: &str) {
        let label = self.texts().into_iter().find(|(t, _)| t == "Barva:").unwrap().1;
        let index = COLOURS.iter().position(|c| c.0 == name).unwrap() + 1;
        // krožci so široki 20, med njimi je razmik vmesnika
        let step = 20.0 + self.ctx.style().spacing.item_spacing.x;
        let pos = pos2(label.right() + self.ctx.style().spacing.item_spacing.x + 10.0 + step * index as f32, label.center().y);
        let button = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.step(vec![Event::PointerMoved(pos)]);
        self.step(vec![button(true)]);
        self.step(vec![button(false)]);
        self.step(vec![Event::PointerMoved(pos2(1.0, 719.0))]);
        self.settle();
    }

    /// Klik v prazno iskalno polje in vpis.
    fn open_search(&mut self, text: &str) {
        self.click("Išči, npr. čebela, lipa ali okvir");
        self.type_text(text);
    }
}

#[test]
fn inserted_picture_survives_save_package_and_pdf() {
    let mut ui = Ui::new();
    let without = ui.design();
    ui.open_gallery();
    ui.click("Čebela v letu, gravura");
    let t = ui.design();
    let file = "cebela-od-spredaj-gravura.svg";
    assert_eq!(ui.pictures(), [file]);
    // v mapi programa je vsebina slike, ne le njeno ime
    assert_eq!(std::fs::read(ui.store.assets_dir().join(file)).unwrap(), CLIPS[0].svg);

    let id = ui.store.save_template("S čebelo", &t).unwrap();
    let loaded = ui.store.templates().into_iter().find(|d| d.id == id).unwrap().template;
    assert_eq!(loaded.elements, t.elements);
    let picture = |t: &Template, assets: PathBuf| output::rasterize(&show(t, assets).svg(false), 8.0, false).unwrap();
    let original = picture(&t, ui.store.assets_dir());
    assert!(original.data() != picture(&without, ui.store.assets_dir()).data(), "slika se vidi");
    assert!(original.data() == picture(&loaded, ui.store.assets_dir()).data());

    let text = package::export_design(&ui.store, &t).unwrap();
    let other = Temp::new();
    let store = other.store();
    let id = package::import_design(&store, text.as_bytes()).unwrap();
    let imported = store.templates().into_iter().find(|d| d.id == id).unwrap().template;
    assert!(original.data() == picture(&imported, store.assets_dir()).data());

    let pdf = |t: &Template| output::pdf(&show(t, ui.store.assets_dir()).svg(false)).unwrap();
    assert!(pdf(&t).len() > pdf(&without).len() + 2000, "risba je v PDF");
}
