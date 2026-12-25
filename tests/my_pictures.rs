//! »Moje slike«: dodajanje z računalnika, nezaupljive datoteke, preimenovanje, odstranitev,
//! varnostna kopija in pot skozi okno (lažni izbirnik datotek `tests/fixtures/fake-cups/zenity`).
mod common;

use common::Temp;
use eframe::egui::{self, pos2, vec2, Event, Key, Modifiers, Pos2, Rect, Shape as Paint};
use medene_nalepke::app::{App, Session};
use medene_nalepke::config::{Config, Store};
use medene_nalepke::data::{package, safety};
use medene_nalepke::model::Fields;
use medene_nalepke::my_pictures::{self, add, dir, list, load, remove, rename, search, Added, OwnPicture};
use medene_nalepke::output;
use medene_nalepke::render::{render, Options};
use medene_nalepke::template::{Element, Template};
use std::path::{Path, PathBuf};
use std::time::Duration;

const DESIGN: &str = "klasicna-okrogla-60";
const MENU: &str = "Slika iz galerije...";
const ADD: &str = "+ Dodaj svojo sliko...";

const BEE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="30"><ellipse cx="20" cy="15" rx="18" ry="12" fill="#c8930a"/></svg>"##;

const HOSTILE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="40" height="40" onload="alert(1)">
<script>alert("x")</script>
<image href="http://example.invalid/sled.png" width="10" height="10"/>
<image xlink:href="file:///etc/passwd" width="10" height="10"/>
<foreignObject width="10" height="10"><body xmlns="http://www.w3.org/1999/xhtml"><iframe src="http://example.invalid/"/></body></foreignObject>
<a xlink:href="javascript:alert(2)"><rect width="30" height="30" fill="#000"/></a>
</svg>"##;

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut pm = tiny_skia::Pixmap::new(w, h).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(200, 147, 10, 255));
    pm.encode_png().unwrap()
}

fn jpeg() -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/slike/foto.jpg")).unwrap()
}

/// Mere PNG iz glave.
fn png_size(b: &[u8]) -> (u32, u32) {
    let n = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    (n(16), n(20))
}

fn added(store: &Store, path: &Path) -> OwnPicture {
    match add(store, path) {
        Ok(Added::New(p)) => p,
        other => panic!("{}: {other:?}", path.display()),
    }
}

/// Vse datoteke pod mapo, z relativnimi potmi.
fn tree(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            if e.path().is_dir() {
                todo.push(e.path());
            } else {
                out.push(e.path().strip_prefix(root).unwrap().to_string_lossy().into_owned());
            }
        }
    }
    out.sort();
    out
}

#[test]
fn svg_png_and_jpg_are_copied_listed_searched_and_survive_a_restart() {
    let t = Temp::new();
    let store = t.store();
    let sources = [t.write("Čebelji znak.svg", BEE.as_bytes()), t.write("logo.PNG", &png(30, 20)), t.write("Moja fotografija.jpg", &jpeg())];
    let files: Vec<String> = sources.iter().map(|p| added(&store, p).file).collect();
    assert_eq!(files, ["cebelji-znak.svg", "logo.png", "moja-fotografija.jpg"]);
    sources.iter().for_each(|p| std::fs::remove_file(p).unwrap());

    // nov zagon na isti mapi
    let again = Store::new(store.dir());
    let all = list(&again);
    assert_eq!(all.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Moja fotografija", "logo", "Čebelji znak"], "nazadnje dodane najprej");
    assert_eq!(search(&all, "CEBEL"), [2]);
    assert_eq!(search(&all, "znak čebelji"), [2]);
    assert!(search(&all, "lipa").is_empty());
    for p in &all {
        load(&again, &p.file).unwrap();
    }
    assert_eq!(load(&again, "moja-fotografija.jpg").unwrap(), jpeg(), "majhna slika ostane, kot je");
}

#[test]
fn rename_keeps_the_file_and_the_place_and_refuses_an_empty_name() {
    let t = Temp::new();
    let store = t.store();
    added(&store, &t.write("a.svg", BEE.as_bytes()));
    added(&store, &t.write("b.png", &png(8, 8)));
    rename(&store, "a.svg", "  Naš znak\n ").unwrap();
    let all = list(&store);
    assert_eq!((all[1].file.as_str(), all[1].name.as_str()), ("a.svg", "Naš znak"));
    assert_eq!(search(&all, "nas"), [1]);
    assert!(rename(&store, "a.svg", "   ").is_err());
    assert!(rename(&store, "ni-je.svg", "x").is_err());
    // pokvarjen seznam imen ne izgubi slik
    std::fs::write(dir(&store).join("seznam.toml"), b"to ni TOML [").unwrap();
    assert_eq!(list(&store).len(), 2);
}

#[test]
fn hostile_svg_keeps_only_the_drawing() {
    let t = Temp::new();
    let store = t.store();
    let p = added(&store, &t.write("zlobna.svg", HOSTILE.as_bytes()));
    let stored = String::from_utf8(load(&store, &p.file).unwrap()).unwrap();
    for bad in ["script", "onload", "alert", "example.invalid", "passwd", "foreignObject", "iframe", "javascript", "href"] {
        assert!(!stored.contains(bad), "{bad}: {stored}");
    }
    assert!(stored.contains("<path"), "{stored}");
}

#[test]
fn broken_oversized_and_foreign_files_are_refused_with_advice() {
    let t = Temp::new();
    let store = t.store();
    let refused = |name: &str, data: &[u8]| {
        let e = add(&store, &t.write(name, data)).expect_err(name);
        assert!(e.ends_with('.'), "{name}: {e}");
        e
    };
    assert!(refused("opis.png", b"to je besedilo").contains("To ni slika"));
    assert!(refused("prazna.jpg", b"").contains("To ni slika"));
    refused("odrezana.png", &png(50, 50)[..40]);
    refused("odrezana.jpg", &jpeg()[..30]);
    refused("pokvarjena.svg", b"<svg xmlns=\"http://www.w3.org/2000/svg\"><rect");
    refused("stisnjena.svg", &[0x1f, 0x8b, 8, 0, 0]);
    let mut big = BEE.as_bytes().to_vec();
    big.resize(10 * 1024 * 1024 + 1, b' ');
    assert!(refused("velika.svg", &big).contains("največ 10 MB"));
    // glava trdi, da ima slika 400 milijonov pik
    let mut bomb = png(1, 1);
    bomb[16..20].copy_from_slice(&20_000u32.to_be_bytes());
    bomb[20..24].copy_from_slice(&20_000u32.to_be_bytes());
    assert!(refused("bomba.png", &bomb).contains("preveč pik"));
    assert!(add(&store, &t.0.join("ni-je.png")).is_err());
    assert!(list(&store).is_empty());
}

#[test]
fn large_pictures_are_scaled_down_and_phone_photos_turned_upright() {
    let t = Temp::new();
    let store = t.store();
    let p = added(&store, &t.write("siroka.png", &png(4500, 900)));
    assert_eq!(png_size(&load(&store, &p.file).unwrap()), (2000, 400));

    // zapis EXIF z zasukom 6 (telefon pokonci)
    let plain = jpeg();
    let exif: &[u8] = b"\xFF\xE1\x00\x22Exif\0\0MM\x00\x2A\x00\x00\x00\x08\x00\x01\x01\x12\x00\x03\x00\x00\x00\x01\x00\x06\x00\x00\x00\x00\x00\x00";
    let turned = [&plain[..2], exif, &plain[2..]].concat();
    let p = added(&store, &t.write("pokonci.jpg", &turned));
    assert_eq!(p.file, "pokonci.png", "zasukana se shrani kot PNG");
    let upright = png_size(&load(&store, &p.file).unwrap());
    // ista fotografija brez zapisa: širina in višina sta zamenjani
    let q = added(&store, &t.write("lezece.jpg", &plain));
    let preview = load(&store, &q.file).unwrap();
    assert_eq!(preview, plain);
    let n = plain.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
    let word = |i: usize| u32::from(u16::from_be_bytes([plain[i], plain[i + 1]]));
    let (w, h) = (word(n + 7), word(n + 5));
    assert!(w != h, "vzorec mora biti pravokoten: {w} x {h}");
    assert_eq!(upright, (h, w));
}

#[test]
fn the_same_content_is_not_added_twice() {
    let t = Temp::new();
    let store = t.store();
    let first = added(&store, &t.write("znak.svg", BEE.as_bytes()));
    assert_eq!(add(&store, &t.write("drugo ime.svg", BEE.as_bytes())), Ok(Added::Duplicate(first.clone())));
    // tudi že shranjena (očiščena) vsebina je ista slika
    assert_eq!(add(&store, &dir(&store).join(&first.file)), Ok(Added::Duplicate(first)));
    assert_eq!(list(&store).len(), 1);
    // druga vsebina z istim imenom dobi številko
    assert_eq!(added(&store, &t.write("b/znak.svg", BEE.replace("#c8930a", "#000000").as_bytes())).file, "znak-2.svg");
}

#[test]
fn odd_names_stay_inside_the_folder() {
    let t = Temp::new();
    let store = t.store();
    for (i, name) in ["..\\..\\zunaj.png", "a..b:c*?.png", "CON.png", "....png", "  .skrita.png"].iter().enumerate() {
        let p = added(&store, &t.write(&format!("izvor/{name}"), &png(4 + i as u32, 4)));
        assert!(p.file.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.') && !p.file.contains(".."), "{}", p.file);
    }
    assert_eq!(list(&store).len(), 5);
    assert!(tree(store.dir()).iter().all(|f| f.starts_with("slike/")), "{:?}", tree(store.dir()));
    t.write("nastavitve/skrivnost.svg", BEE.as_bytes());
    for escape in ["../skrivnost.svg", "/etc/passwd", "seznam.toml", "."] {
        assert!(load(&store, escape).is_err() && remove(&store, escape).is_err() && rename(&store, escape, "x").is_err(), "{escape}");
    }
    assert!(store.dir().join("skrivnost.svg").exists());
}

#[test]
fn backup_carries_own_pictures_and_their_names_are_untrusted() {
    let t = Temp::new();
    let store = t.store();
    added(&store, &t.write("znak.svg", BEE.as_bytes()));
    rename(&store, "znak.svg", "Naš znak").unwrap();
    added(&store, &t.write("foto.jpg", &jpeg()));
    let backup = package::export_backup(&store, &Config::default()).unwrap();

    let other = Temp::new();
    package::import_backup(&other.store(), backup.as_bytes()).unwrap();
    assert_eq!(list(&other.store()).iter().map(|p| p.name.clone()).collect::<Vec<_>>().len(), 2);
    assert!(list(&other.store()).iter().any(|p| p.name == "Naš znak"));
    // ponovna obnova ne podvoji
    package::import_backup(&other.store(), backup.as_bytes()).unwrap();
    assert_eq!(list(&other.store()).len(), 2);

    let evil = backup.replace("name = \"Naš znak\"", "name = \"../../../zunaj\"");
    assert_ne!(evil, backup);
    let third = Temp::new();
    package::import_backup(&third.store(), evil.as_bytes()).unwrap();
    assert!(tree(&third.0).iter().all(|f| f.starts_with("nastavitve/")), "{:?}", tree(&third.0));
    assert!(list(&third.store()).iter().any(|p| p.file == "zunaj.svg"));
}

// ---------- okno v urejevalniku ----------

struct Ui {
    ctx: egui::Context,
    app: App,
    time: f64,
    shapes: Vec<egui::epaint::ClippedShape>,
    store: Store,
    dir: Temp,
}

fn flat<'a>(shape: &'a Paint, out: &mut Vec<&'a Paint>) {
    match shape {
        Paint::Vec(list) => list.iter().for_each(|s| flat(s, out)),
        s => out.push(s),
    }
}

impl Ui {
    fn open(dir: Temp) -> Ui {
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
        let mut ui = Ui { ctx, app, time: 0.0, shapes: Vec::new(), store, dir };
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

    fn sees_part(&self, part: &str) -> bool {
        self.texts().iter().any(|(t, _)| t.contains(part))
    }

    fn click(&mut self, text: &str) {
        let texts = self.texts();
        let found = texts.iter().rev().find(|(t, _)| t == text);
        let pos = found.unwrap_or_else(|| panic!("ni besedila »{text}«: {:?}", texts.iter().map(|(t, _)| t).collect::<Vec<_>>())).1.center();
        let button = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.step(vec![Event::PointerMoved(pos)]);
        self.step(vec![button(true)]);
        self.step(vec![button(false)]);
        self.step(vec![Event::PointerMoved(pos2(1.0, 719.0))]);
        self.settle();
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.step(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]);
        self.step(vec![Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers }]);
        self.settle();
    }

    fn open_mine(&mut self) {
        self.click("+ Dodaj");
        self.click(MENU);
        self.click("Moje slike");
    }

    /// Klik na gumb za dodajanje; izbirnik vrne dane datoteke.
    fn pick(&mut self, files: &[PathBuf]) {
        let joined = files.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("|");
        std::env::set_var("MEDENE_SHRANI", joined);
        self.click(ADD);
    }

    fn design(&self) -> Template {
        self.app.session().current.as_ref().unwrap().template.clone()
    }

    fn pictures(&self) -> Vec<String> {
        self.design().elements.iter().filter_map(|l| if let Element::Image { file, .. } = &l.el { Some(file.clone()) } else { None }).collect()
    }

    fn drawn(&self) -> tiny_skia::Pixmap {
        let svg = render(&self.design(), &Fields::reference().values(), &Options { assets_dir: Some(self.store.assets_dir()), ..Default::default() }).svg(false);
        output::rasterize(&svg, 6.0, false).unwrap()
    }
}

/// Edini test, ki odpre izbirnik (okolje procesa je skupno).
#[test]
fn add_insert_rename_and_remove_in_the_gallery_window() {
    std::env::set_var("PATH", concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fake-cups"));
    std::env::set_var("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent");
    std::env::remove_var("DISPLAY");
    std::env::remove_var("WAYLAND_DISPLAY");
    let mut ui = Ui::open(Temp::new());
    let before = ui.design();
    ui.open_mine();
    assert!(ui.sees_part("Tu še ni tvojih slik"));

    let files = [
        ui.dir.write("izvor/Naš znak.svg", BEE.as_bytes()),
        ui.dir.write("izvor/opis.png", b"to je besedilo"),
        ui.dir.write("izvor/Panj doma.png", &png(60, 40)),
    ];
    ui.pick(&files);
    assert!(ui.sees("Naš znak") && ui.sees("Panj doma"), "dobre slike so dodane");
    assert!(ui.sees_part("»opis.png« ni dodana. To ni slika"));
    ui.pick(&files[..1]);
    assert!(ui.sees_part("je že med mojimi slikami z imenom »Naš znak«"));
    assert_eq!(list(&ui.store).len(), 2);

    // iskanje v vseh slikah najde tudi mojo; klik jo doda na nalepko
    ui.click("Vse");
    ui.click("Išči, npr. čebela, lipa ali okvir");
    ui.step(vec![Event::Text("panj doma".into())]);
    ui.settle();
    assert!(ui.sees("Panj doma") && !ui.sees("Nakladni panj"));
    ui.click("Panj doma");
    assert_eq!(ui.pictures(), ["panj-doma.png"]);
    ui.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(ui.design(), before, "en korak nazaj");
    ui.key(Key::Y, Modifiers::COMMAND);
    assert_eq!(ui.pictures(), ["panj-doma.png"]);
    let with_picture = ui.drawn();

    ui.open_mine();
    // »Preimenuj« zadnje kartice: »Naš znak«, ker so nazadnje dodane najprej
    assert_eq!(list(&ui.store)[1].name, "Naš znak");
    ui.click("Preimenuj");
    assert!(ui.sees("Preimenuj sliko"));
    // Esc zapre okno že prvič, tudi ko ima polje tipkovnico
    ui.key(Key::Escape, Modifiers::NONE);
    assert!(!ui.sees("Preimenuj sliko") && ui.sees("Moje slike"), "Esc vrne v galerijo");
    ui.click("Odstrani");
    assert!(ui.sees("Odstrani sliko"), "prvi klik po zapiranju deluje");
    ui.key(Key::Escape, Modifiers::NONE);
    ui.click("Preimenuj");
    ui.key(Key::A, Modifiers::COMMAND);
    ui.step(vec![Event::Text("Stari znak".into())]);
    ui.settle();
    ui.click("Shrani ime");
    assert!(ui.sees("Stari znak") && !ui.sees("Naš znak"));

    rename(&ui.store, "panj-doma.png", "Panj").unwrap();
    ui.key(Key::Escape, Modifiers::NONE);
    ui.open_mine();
    ui.click("Odstrani");
    assert!(ui.sees_part("Nalepke, ki jo že uporabljajo, jo obdržijo."));
    ui.click("Prekliči");
    assert_eq!(list(&ui.store).len(), 2);
    while !list(&ui.store).is_empty() {
        ui.click("Odstrani");
        ui.click("Odstrani iz galerije");
    }
    assert!(ui.sees_part("Tu še ni tvojih slik"));
    assert!(my_pictures::list(&ui.store).is_empty());
    assert_eq!(ui.pictures(), ["panj-doma.png"]);
    assert!(ui.drawn().data() == with_picture.data(), "dizajn sliko obdrži");
}
