//! Prosto raztegovanje besedila z ročaji okvirja: velikost, širina in višina, brez skritih mej.
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2};
use medene_nalepke::app::editor::ops::{self, Handle};
use medene_nalepke::app::{theme, EditorScreen, Session};
use medene_nalepke::config::Store;
use medene_nalepke::import;
use medene_nalepke::model::Fields;
use medene_nalepke::output;
use medene_nalepke::render::{render, text_fit, Geom, Options, Rendered};
use medene_nalepke::sheet::{sheet_svg, SheetDef};
use medene_nalepke::template::{all_builtin, builtin, Align, Element, Layer, Place, RunDef, Shape, Stretch, Template, TextEl};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

struct Temp(PathBuf);

impl Temp {
    fn new() -> Temp {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("medene-free-text-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Urejevalnik v egui brez okna z izbrano plastjo `idx`.
struct Window {
    ctx: egui::Context,
    screen: EditorScreen,
    s: Session,
    time: f64,
    idx: usize,
    id: String,
    tmp: Temp,
}

/// Odmik ročaja od okvirja na zaslonu.
const HANDLE_PT: f32 = 4.5;

impl Window {
    fn new(t: &Template, idx: usize) -> Window {
        let tmp = Temp::new();
        let store = Store::new(&tmp.0);
        let id = store.save_template("Preizkus", t).unwrap();
        let mut s = Session::new(store);
        s.open_design(&id).unwrap();
        let ctx = egui::Context::default();
        theme::setup(&ctx);
        let mut w = Window { ctx, screen: EditorScreen::new(), s, time: 0.0, idx, id, tmp };
        for _ in 0..3 {
            w.frame(vec![], Modifiers::NONE);
        }
        let at = match w.geom() {
            Geom::Box { cx, cy, .. } => (cx, cy),
            Geom::Arc { cx, cy, r, a0, a1, height, bottom, .. } => {
                let (a, r) = ((a0 + a1) / 2.0, if bottom { r - height / 2.0 } else { r + height / 2.0 });
                (cx + r * a.sin(), cy - r * a.cos())
            }
            Geom::Whole => panic!("ni besedilo"),
        };
        w.click(at);
        assert_eq!(w.screen.selected(), [idx]);
        w
    }
    fn frame(&mut self, events: Vec<Event>, modifiers: Modifiers) {
        self.time += 0.1;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1360.0, 860.0))),
            time: Some(self.time),
            focused: true,
            modifiers,
            events,
            ..Default::default()
        };
        let (screen, s) = (&mut self.screen, &mut self.s);
        let _ = self.ctx.run(input, |ctx| {
            screen.ui(ctx, s);
        });
    }
    fn button(pos: Pos2, pressed: bool, modifiers: Modifiers) -> Event {
        Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers }
    }
    fn click(&mut self, at: (f64, f64)) {
        let at = self.screen.screen_of(at);
        self.time += 1.0;
        for e in [Event::PointerMoved(at), Self::button(at, true, Modifiers::NONE), Self::button(at, false, Modifiers::NONE)] {
            self.frame(vec![e], Modifiers::NONE);
        }
        self.frame(vec![], Modifiers::NONE);
    }
    /// Povleče ročaj za (dx, dy) mm na strani.
    fn drag(&mut self, h: Handle, dx: f64, dy: f64, m: Modifiers) {
        let g = self.geom();
        let p = self.screen.screen_of(corner(&g, h));
        let (sx, sy) = h.sign();
        let turn = match g {
            Geom::Box { rot_deg, .. } => rot_deg,
            Geom::Arc { a0, a1, .. } => (if sx < 0.0 { a0 } else { a1 }).to_degrees(),
            Geom::Whole => 0.0,
        };
        let (s, c) = turn.to_radians().sin_cos();
        let from = p + egui::vec2((sx * c - sy * s) as f32, (sx * s + sy * c) as f32) * HANDLE_PT;
        let (o, q) = (self.screen.screen_of((0.0, 0.0)), self.screen.screen_of((dx, dy)));
        let to = from + (q - o);
        self.frame(vec![Event::PointerMoved(from)], m);
        self.frame(vec![Self::button(from, true, m)], m);
        for k in [0.3, 0.7, 1.0] {
            self.frame(vec![Event::PointerMoved(from + (to - from) * k)], m);
        }
        self.frame(vec![Self::button(to, false, m)], m);
        self.frame(vec![], m);
    }
    fn undo(&mut self) {
        let m = Modifiers::COMMAND;
        let e = |pressed| Event::Key { key: Key::Z, physical_key: None, pressed, repeat: false, modifiers: m };
        self.frame(vec![e(true)], m);
        self.frame(vec![e(false)], m);
    }
    /// Vzorčni podatki, s katerimi riše platno.
    fn fields(&self) -> Fields {
        ops::sample_fields(&self.s.cfg.fields_for(&self.s.sample_fields(), self.t()).with_sample(), None, None)
    }
    fn t(&self) -> &Template {
        &self.s.current.as_ref().unwrap().template
    }
    fn rendered(&self) -> Rendered {
        self.s.render_design(self.t(), &self.fields(), "")
    }
    fn geom(&self) -> Geom {
        self.rendered().items[self.idx].unwrap()
    }
}

/// Točka okvirja pri ročaju (mm na strani).
fn corner(g: &Geom, h: Handle) -> (f64, f64) {
    let (sx, sy) = h.sign();
    match *g {
        Geom::Box { cx, cy, w, h, rot_deg } => {
            let (s, c) = rot_deg.to_radians().sin_cos();
            let (x, y) = (sx * w / 2.0, sy * h / 2.0);
            (cx + x * c - y * s, cy + x * s + y * c)
        }
        Geom::Arc { cx, cy, r, a0, a1, height, under, bottom } => {
            let (inner, outer) = if bottom { (r - height, r + under) } else { (r - under, r + height) };
            let (r, a) = (if sy < 0.0 { outer } else { inner }, if sx < 0.0 { a0 } else { a1 });
            (cx + r * a.sin(), cy - r * a.cos())
        }
        Geom::Whole => panic!("ni besedilo"),
    }
}

fn size(g: &Geom) -> (f64, f64) {
    match *g {
        Geom::Box { w, h, .. } => (w, h),
        Geom::Arc { r, a0, a1, height, .. } => ((a1 - a0) * r, height),
        Geom::Whole => panic!("ni besedilo"),
    }
}

fn index(t: &Template, code: &str) -> usize {
    t.elements.iter().position(|l| matches!(&l.el, Element::Text(te) if te.runs.iter().any(|r| r.text.contains(code)))).unwrap()
}
fn text(t: &Template, i: usize) -> &TextEl {
    match &t.elements[i].el {
        Element::Text(te) => te,
        other => panic!("ni besedilo: {other:?}"),
    }
}
/// Okrogla nalepka 60 mm z izbranim napisom GOZDNI MED.
fn title() -> Window {
    let t = builtin("klasicna-okrogla-60").unwrap();
    let i = index(&t, "{VRSTA}");
    let w = Window::new(&t, i);
    assert_eq!(w.fields().values()["VRSTA"], "GOZDNI MED");
    w
}

/// Prej je bila največja širina tega napisa tetiva kroga (dobrih 40 mm), velike črke pa ob njej visoke okrog 5 mm.
#[test]
fn a_corner_makes_the_title_more_than_twice_as_large_as_the_old_limit() {
    let mut w = title();
    w.drag(Handle::SE, 100.0, 20.0, Modifiers::NONE);
    let (wide, high) = size(&w.geom());
    assert!(wide > 2.0 * 41.6 && high > 2.0 * 5.0, "{wide} x {high}");
}

#[track_caller]
fn close(a: f64, b: f64, tolerance: f64) {
    assert!((a - b).abs() <= tolerance, "{a} != {b}");
}
#[track_caller]
fn close_at(a: (f64, f64), b: (f64, f64), tolerance: f64) {
    assert!((a.0 - b.0).hypot(a.1 - b.1) <= tolerance, "{a:?} != {b:?}");
}
/// Zaslon ima cele točke, zato je natančnost vlečenja približno desetinka milimetra.
const MOUSE_MM: f64 = 0.15;
const EDGES: [Handle; 4] = [Handle::N, Handle::E, Handle::S, Handle::W];
const CORNERS: [Handle; 4] = [Handle::NW, Handle::NE, Handle::SE, Handle::SW];

fn opposite(h: Handle) -> Handle {
    let (x, y) = h.sign();
    EDGES.into_iter().chain(CORNERS).find(|o| o.sign() == (-x, -y)).unwrap()
}
fn plain(shape: Shape, te: TextEl) -> Template {
    let paper = Element::Background { color: "#FFFFFF".into(), stops: vec![] };
    let elements = [paper, Element::Text(te)].into_iter().map(Layer::from).collect();
    Template { name: "Preizkus".into(), description: String::new(), shape, overprint: None, elements, references: Vec::new() }
}
fn rect() -> Shape {
    Shape::Rect { width: 80.0, height: 40.0, corner_r: 0.0, bleed: 2.0 }
}
fn run(content: &str, size: f64) -> RunDef {
    RunDef { text: content.into(), font: "barlow".into(), weight: 700, italic: false, size, tracking: 0.0, color: "#112233".into() }
}
/// Razpon temnih točk (x0, y0, x1, y1) v mm na nalepki, široki `page` mm.
fn ink(svg: &str, page: f64) -> [f64; 4] {
    let pm = output::rasterize(svg, 10.0, true).unwrap();
    let k = page / pm.width() as f64;
    let mut out = [f64::MAX, f64::MAX, 0.0, 0.0];
    for (i, p) in pm.pixels().iter().enumerate().filter(|(_, p)| p.red() < 128) {
        assert_eq!(p.alpha(), 255);
        let (x, y) = ((i as u32 % pm.width()) as f64 * k, (i as u32 / pm.width()) as f64 * k);
        out = [out[0].min(x), out[1].min(y), out[2].max(x + k), out[3].max(y + k)];
    }
    out
}

#[test]
fn side_handles_change_only_the_width_and_top_handles_only_the_height() {
    let mut w = title();
    let before = w.geom();
    let font = text(w.t(), w.idx).runs[0].size;
    let (w0, h0) = size(&before);
    for h in EDGES {
        let (sx, sy) = h.sign();
        // daleč čez nekdanjo mejo in čez rob nalepke
        for by in [25.0, 9.0, -2.0] {
            w.drag(h, sx * by, sy * by, Modifiers::NONE);
            let g = w.geom();
            let (wide, high) = size(&g);
            close(wide, w0 + sx.abs() * by, MOUSE_MM);
            close(high, h0 + sy.abs() * by, MOUSE_MM);
            close_at(corner(&g, opposite(h)), corner(&before, opposite(h)), 0.02);
            // velikost pisave ostane, spremeni se samo raztezanje v tej osi
            let te = text(w.t(), w.idx);
            assert_eq!(te.runs[0].size, font);
            assert_eq!(te.stretch_y == Stretch(1.0), sy == 0.0, "{h:?}");
            w.undo();
            assert_eq!(w.geom(), before);
        }
    }
}

#[test]
fn corners_scale_in_proportion_and_follow_the_pointer() {
    let mut w = title();
    let before = w.geom();
    let (w0, h0) = size(&before);
    for h in CORNERS {
        let (sx, sy) = h.sign();
        for k in [2.0, 0.6] {
            let (dx, dy) = (sx * (k - 1.0) * w0, sy * (k - 1.0) * h0);
            w.drag(h, dx, dy, Modifiers::NONE);
            let g = w.geom();
            close(size(&g).0, k * w0, 2.0 * MOUSE_MM);
            close(size(&g).1, k * h0, MOUSE_MM);
            let p = corner(&before, h);
            close_at(corner(&g, h), (p.0 + dx, p.1 + dy), 2.0 * MOUSE_MM);
            close_at(corner(&g, opposite(h)), corner(&before, opposite(h)), 0.02);
            assert_eq!(text(w.t(), w.idx).stretch_y, Stretch(1.0));
            w.undo();
            assert_eq!(w.geom(), before);
        }
        // Shift: vsaka os zase, kot pri sliki
        w.drag(h, sx * 4.0, sy * 6.0, Modifiers::SHIFT);
        close(size(&w.geom()).0, w0 + 4.0, MOUSE_MM);
        close(size(&w.geom()).1, h0 + 6.0, MOUSE_MM);
        w.undo();
    }
}

#[test]
fn one_undo_restores_the_text_exactly() {
    let mut w = title();
    let before = w.t().clone();
    w.drag(Handle::E, 12.0, 0.0, Modifiers::NONE);
    assert!(*w.t() != before);
    w.undo();
    assert_eq!(*w.t(), before);
}

#[test]
fn the_dropped_size_stays_after_moving_saving_and_reopening() {
    let mut w = title();
    w.drag(Handle::SE, 45.0, 8.0, Modifiers::NONE);
    w.drag(Handle::N, 0.0, -5.0, Modifiers::NONE);
    let (g, body) = (w.geom(), w.rendered().body);
    for _ in 0..3 {
        w.frame(vec![], Modifiers::NONE);
    }
    assert_eq!(w.geom(), g);

    let saved = Template::from_toml(&w.t().to_toml()).unwrap();
    assert_eq!(saved, *w.t());
    w.s.store.update_template(&w.id, w.t()).unwrap();
    let store = Store::new(&w.tmp.0);
    let mut s = Session::new(store);
    s.open_design(&w.id).unwrap();
    let again = &s.current.as_ref().unwrap().template;
    assert_eq!(again.elements, w.t().elements);
    assert_eq!(s.render_design(again, &w.fields(), "").body, body);

    // proti robu nalepke je po obliki prostora manj; nastavljena velikost vseeno ostane
    let mut moved = w.t().clone();
    ops::move_layer(&mut moved, w.idx, 0.0, 14.0);
    let r = w.s.render_design(&moved, &w.fields(), "");
    assert_eq!(size(&r.items[w.idx].unwrap()), size(&g));
}

#[test]
fn an_automatically_condensed_text_is_resized_from_what_is_shown() {
    for caps in [false, true] {
        let te = TextEl { max_width: 20.0, no_condense: caps, runs: vec![run("Neto ", 3.0), run("Zelo dolgo besedilo", 6.0)], ..Default::default() };
        let mut w = Window::new(&plain(rect(), te), 1);
        let (w0, h0) = size(&w.geom());
        // okvir je malo ožji od prostora: praznega prostora ob črkah ne kaže
        assert!(w0 < 20.0 && w0 > 19.5, "{w0}");
        close(text_fit(w.t(), 1, &w.fields().values()).unwrap().width, 20.0, 1e-6);
        w.drag(Handle::E, 10.0, 0.0, Modifiers::NONE);
        close(size(&w.geom()).0, 30.0, MOUSE_MM);
        close(size(&w.geom()).1, h0, 0.01);
        w.drag(Handle::S, 0.0, 4.0, Modifiers::NONE);
        close(size(&w.geom()).0, 30.0, MOUSE_MM);
        close(size(&w.geom()).1, h0 + 4.0, MOUSE_MM);
        // razmerje med deloma ostane
        let te = text(w.t(), 1);
        close(te.runs[1].size / te.runs[0].size, 2.0, 2e-3);
    }
}

#[test]
fn rotated_text_is_stretched_along_its_own_axes() {
    for deg in [30.0f64, 90.0, -135.0] {
        for align in [Align::Left, Align::Center, Align::Right] {
            let te = TextEl { rotation: deg, align, max_width: 10.0, runs: vec![run("Napis", 5.0)], ..Default::default() };
            let mut w = Window::new(&plain(rect(), te), 1);
            let before = w.geom();
            let (w0, h0) = size(&before);
            let (s, c) = deg.to_radians().sin_cos();
            for (h, dx, dy) in [(Handle::E, 6.0, 0.0), (Handle::W, -6.0, 0.0), (Handle::S, 0.0, 4.0), (Handle::N, 0.0, -4.0), (Handle::SE, w0, h0)] {
                w.drag(h, dx * c - dy * s, dx * s + dy * c, Modifiers::NONE);
                let g = w.geom();
                close(size(&g).0, w0 + dx.abs(), 2.0 * MOUSE_MM);
                close(size(&g).1, h0 + dy.abs(), 2.0 * MOUSE_MM);
                close_at(corner(&g, opposite(h)), corner(&before, opposite(h)), 0.02);
                assert!(matches!(g, Geom::Box { rot_deg, .. } if rot_deg == deg));
                w.undo();
            }
        }
    }
}

#[test]
fn curved_text_grows_from_its_corners() {
    let round = Shape::Round { diameter: 60.0, bleed: 3.0, inner_r: 0.0, open_deg: 0.0, low_r: 0.0 };
    let circle = |place| TextEl { place, r: 18.0, max_deg: 60.0, runs: vec![run("Besedilo v krogu", 3.0)], ..Default::default() };
    let amphora = Shape::Amphora { width: 78.0, margin: 1.0 };
    let edge = TextEl { place: Place::Arc, d: 20.0, margin: 26.0, runs: vec![run("Besedilo ob robu", 4.0)], ..Default::default() };
    for (shape, te) in [(round.clone(), circle(Place::ArcTop)), (round, circle(Place::ArcBottom)), (amphora, edge)] {
        let mut w = Window::new(&plain(shape, te), 1);
        let Geom::Arc { cx, cy, r, a0, a1, height, under, bottom } = w.geom() else { panic!() };
        for h in CORNERS {
            let (sx, sy) = h.sign();
            let p = corner(&w.geom(), h);
            // cilj: vogal pri 1,5-krat večjem besedilu z isto osnovnico in sredino
            let k = 1.5;
            let half = k * (a1 - a0) / 2.0;
            let high = k * height;
            let big = Geom::Arc { cx, cy, r, a0: (a0 + a1) / 2.0 - half, a1: (a0 + a1) / 2.0 + half, height: high, under: k * under, bottom };
            let q = corner(&big, h);
            w.drag(h, q.0 - p.0, q.1 - p.1, Modifiers::NONE);
            let g = w.geom();
            // zunanji ročaj je točen; pri notranjem ga odmik od okvirja malo zmoti
            let off = if (sy < 0.0) != bottom { 0.04 } else { 0.08 };
            close(size(&g).0 / ((a1 - a0) * r), k, off);
            close(size(&g).1 / height, k, off);
            let Geom::Arc { a0: b0, a1: b1, .. } = g else { panic!() };
            close(b0 + b1, a0 + a1, 1e-6);
            assert!(sx != 0.0);
            w.undo();
        }
    }
}

#[test]
fn text_never_vanishes_or_flips() {
    let mut w = title();
    for h in EDGES.into_iter().chain(CORNERS) {
        for m in [Modifiers::NONE, Modifiers::SHIFT] {
            let (sx, sy) = h.sign();
            w.drag(h, -sx * 70.0, -sy * 40.0, m);
            let (wide, high) = size(&w.geom());
            // najmanjša pisava je 0,5 mm; velike črke so pri njej visoke 0,3 mm
            assert!(wide >= 0.45 && high >= 0.3, "{h:?}: {wide} x {high}");
            let te = text(w.t(), w.idx);
            assert!(te.runs[0].size >= 0.5 && te.stretch_x.0 > 0.0 && te.stretch_y.0 > 0.0);
            w.undo();
        }
    }
}

#[test]
fn paragraphs_keep_their_line_breaks() {
    let te = TextEl { wrap_width: 22.0, runs: vec![run("Med je naravno živilo iz slovenskih gozdov in travnikov", 3.0)], ..Default::default() };
    let mut w = Window::new(&plain(rect(), te), 1);
    let lines = |w: &Window| w.rendered().body.matches("<path fill=\"#112233\"").count();
    let (n, (w0, h0)) = (lines(&w), size(&w.geom()));
    assert!(n > 2);
    for (h, dx, dy) in [(Handle::E, 15.0, 0.0), (Handle::S, 0.0, 10.0), (Handle::SE, w0, h0), (Handle::W, 8.0, 0.0)] {
        w.drag(h, dx, dy, Modifiers::NONE);
        let (wide, high) = size(&w.geom());
        close(wide, w0 + h.sign().0 * dx, 2.0 * MOUSE_MM);
        close(high, h0 + dy, 2.0 * MOUSE_MM);
        assert_eq!(lines(&w), n, "{h:?}");
        w.undo();
    }
}

// ---------- samodejno prilagajanje ----------

#[test]
fn long_names_still_fit_an_untouched_design_and_the_frame_the_user_made() {
    let long = |w: &Window| Fields { kind: "Pozno cvetlični med z lipo".into(), ..w.fields() };
    let mut w = title();
    let r = w.s.render_design(w.t(), &long(&w), "");
    assert!(size(&r.items[w.idx].unwrap()).0 <= 40.67);

    // ožje od oblike nalepke: daljše ime ima ves prostor nalepke; višina ostane, kot jo je nastavil
    w.drag(Handle::E, -20.0, 0.0, Modifiers::NONE);
    let (wide, high) = size(&w.s.render_design(w.t(), &long(&w), "").items[w.idx].unwrap());
    assert!(wide <= 40.67 && wide > size(&w.geom()).0, "{wide} {high}");
    w.undo();

    // širše: daljše ime ostane v širini, ki jo je nastavil uporabnik
    w.drag(Handle::SE, 16.0, 3.0, Modifiers::NONE);
    let mine = size(&w.geom()).0;
    assert!(mine > 46.0);
    let g = w.s.render_design(w.t(), &long(&w), "").items[w.idx].unwrap();
    close(text_fit(w.t(), w.idx, &long(&w).values()).unwrap().width, text(w.t(), w.idx).fit_width, 0.01);
    close(size(&g).0, mine, 0.5);

    // brez prilagajanja: vedno v nastavljeni velikosti
    let mut free = w.t().clone();
    if let Element::Text(te) = &mut free.elements[w.idx].el {
        te.no_fit = true;
    }
    let g = w.s.render_design(&free, &long(&w), "").items[w.idx].unwrap();
    assert!(size(&g).0 > mine * 1.5);
    assert_eq!(size(&w.s.render_design(&free, &w.fields(), "").items[w.idx].unwrap()).0, mine);
}

#[test]
fn a_typed_size_or_width_is_drawn_as_typed() {
    let te = TextEl { max_width: 20.0, runs: vec![run("Dolgo besedilo", 4.5)], ..Default::default() };
    let t = plain(rect(), te);
    let values = Fields::reference().values();
    let geom = |t: &Template| size(&render(t, &values, &Options::default()).items[1].unwrap());
    let (w0, h0) = geom(&t);
    close(text_fit(&t, 1, &values).unwrap().width, 20.0, 1e-6);
    let before = text(&t, 1).clone();
    let typed = |change: fn(&mut TextEl), width: bool| {
        let mut t = t.clone();
        let Element::Text(te) = &mut t.elements[1].el else { panic!() };
        change(te);
        ops::typed_text_size(&mut t, 1, &before, width, &values);
        t
    };
    // dvakrat večja pisava: dvakrat večje od tega, kar se je videlo
    let big = typed(|te| te.runs[0].size = 9.0, false);
    close(geom(&big).0, 2.0 * w0, 0.02);
    close(geom(&big).1, 2.0 * h0, 0.02);
    assert_eq!(text(&big, 1).runs[0].size, 9.0);
    // širina 100 %: naravna širina, čeprav je po obliki prostora manj
    let natural = typed(|te| te.stretch_x = Stretch(1.0), true);
    assert_eq!(text(&natural, 1).stretch_x, Stretch(1.0));
    assert!(geom(&natural).0 > 1.2 * w0);
    close(geom(&natural).1, h0, 1e-6);
    // tudi pomanjšano besedilo ima vpisano velikost, ne pomanjšane
    let mut tight = t.clone();
    let Element::Text(te) = &mut tight.elements[1].el else { panic!() };
    te.max_width = 8.0;
    let old = te.clone();
    te.runs[0].size = 9.0;
    ops::typed_text_size(&mut tight, 1, &old, false, &values);
    close(geom(&tight).1, 2.0 * h0, 0.02);
    let tall = typed(|te| te.stretch_y = Stretch(1.5), false);
    close(geom(&tall).0, w0, 0.01);
    close(geom(&tall).1, 1.5 * h0, 0.01);
}

/// Širina in višina, vpisani v mm, sta natanko to, kar se natisne; brez razmerja se druga mera ne premakne.
#[test]
fn typed_millimetres_are_the_printed_size() {
    let values = Fields::reference().values();
    let round = Shape::Round { diameter: 90.0, bleed: 3.0, inner_r: 0.0, open_deg: 0.0, low_r: 0.0 };
    let line = |content: &str| TextEl { x: 2.0, y: 3.0, runs: vec![run(content, 5.0)], ..Default::default() };
    let circle = TextEl { place: Place::ArcTop, r: 30.0, max_deg: 90.0, runs: vec![run("Gozdni med", 5.0)], ..Default::default() };
    let tight = TextEl { max_width: 9.0, ..line("Predolgo ime medu") };
    for te in [line("Gozdni med"), line("Prva\ndruga vrstica"), TextEl { rotation: 30.0, ..line("Med") }, circle, tight] {
        let t = plain(round.clone(), te);
        let (w, h) = ops::text_size(&t, 1, &values).unwrap();
        let typed = |width: bool, mm: f64, keep: bool| {
            let mut t = t.clone();
            ops::set_text_side(&mut t, 1, width, mm, keep, &values);
            (ops::text_size(&t, 1, &values).unwrap(), t)
        };
        let ((nw, nh), wide) = typed(true, 1.4 * w, false);
        close(nw, 1.4 * w, 0.01);
        close(nh, h, 0.01);
        assert_eq!((text(&wide, 1).x, text(&wide, 1).y), (text(&t, 1).x, text(&t, 1).y), "sidro ostane");
        let ((nw, nh), _) = typed(false, 0.6 * h, false);
        close(nw, w, 0.01);
        close(nh, 0.6 * h, 0.01);
        let ((nw, nh), _) = typed(false, 1.5 * h, true);
        close(nh, 1.5 * h, 0.01);
        close(nw / w, 1.5, 0.005);
    }
    // na sliki je okvir res tako velik
    let mut t = plain(round, line("Gozdni med"));
    ops::set_text_side(&mut t, 1, true, 40.0, false, &values);
    ops::set_text_side(&mut t, 1, false, 9.0, false, &values);
    let [x0, y0, x1, y1] = ink(&render(&t, &values, &Options::default()).svg(false), 96.0);
    close(x1 - x0, 40.0, 0.2);
    close(y1 - y0, 9.0, 0.2);
    // neveljaven vpis ne spremeni ničesar
    let before = t.clone();
    for bad in [f64::NAN, 0.0, -3.0] {
        ops::set_text_side(&mut t, 1, true, bad, false, &values);
    }
    assert_eq!(t, before);
}

// ---------- zapis, pravila, tisk ----------

#[test]
fn untouched_designs_are_saved_without_the_new_fields() {
    for (id, _) in all_builtin() {
        let t = builtin(id).unwrap();
        let saved = t.to_toml();
        for key in ["stretch_x", "stretch_y", "fit_width", "no_fit"] {
            assert!(!saved.contains(key), "{id}: {key}");
        }
        assert_eq!(Template::from_toml(&saved).unwrap(), t, "{id}");
    }
    // pokvarjena števila se popravijo
    let te = TextEl { stretch_x: Stretch(f64::NAN), stretch_y: Stretch(-3.0), fit_width: f64::INFINITY, runs: vec![run("a", 3.0)], ..Default::default() };
    let t = plain(rect(), te).sanitized();
    let te = text(&t, 1);
    assert!(te.stretch_x == Stretch(1.0) && te.stretch_y.0 > 0.0 && te.fit_width.is_finite());
}

#[test]
fn rules_and_warnings_use_the_drawn_height() {
    let mut t = plain(rect(), TextEl { runs: vec![run("{kolicina}", 5.0)], ..Default::default() });
    let r = |t: &Template| render(t, &Fields::reference().values(), &Options::default());
    let (digits, x) = (r(&t).prints[0].quantity_height.unwrap(), r(&t).prints[0].x_height);
    assert!(r(&t).warnings.is_empty());
    let set = |t: &mut Template, x: f64, y: f64| {
        let Element::Text(te) = &mut t.elements[1].el else { panic!() };
        (te.stretch_x, te.stretch_y) = (Stretch(x), Stretch(y));
    };
    set(&mut t, 1.0, 2.0);
    close(r(&t).prints[0].quantity_height.unwrap(), 2.0 * digits, 1e-9);
    close(r(&t).prints[0].x_height, 2.0 * x, 1e-9);
    set(&mut t, 2.0, 1.0);
    close(r(&t).prints[0].x_height, x, 1e-9);
    // stisnjeno po višini: opozorilo o premajhnem besedilu in o premajhnih številkah
    set(&mut t, 1.0, 0.3);
    close(r(&t).warnings[0].min_size, 1.5, 1e-9);
    let sizes = |t: &Template| medene_nalepke::rules::check_label(t, &Fields::reference(), &r(t)).into_iter().filter(|f| f.topic == medene_nalepke::rules::Topic::Size).count();
    let low = sizes(&t);
    set(&mut t, 1.0, 2.0);
    assert!(low > sizes(&t), "{low}");
}

/// Črke so res tam, kjer je okvir: na sliki, v SVG in v PDF.
#[test]
fn letters_and_pdf_match_the_stretched_frame() {
    let draw = |x: f64, y: f64| {
        let te = TextEl { stretch_x: Stretch(x), stretch_y: Stretch(y), runs: vec![run("HHH", 5.0)], ..Default::default() };
        render(&plain(rect(), te), &Fields::reference().values(), &Options::default())
    };
    let [x0, y0, x1, y1] = ink(&draw(1.0, 1.0).svg(false), 84.0);
    let r = draw(3.0, 2.5);
    let big @ [a0, b0, a1, b1] = ink(&r.svg(false), 84.0);
    close(a1 - a0, 3.0 * (x1 - x0), 0.4);
    close(b1 - b0, 2.5 * (y1 - y0), 0.4);
    // osnovnica in sredina ostaneta
    close(b1, y1, 0.15);
    close(a0 + a1, x0 + x1, 0.25);
    let w = size(&r.items[1].unwrap()).0;
    close(a1 - a0, w, 0.2);

    // pola za tisk nosi iste krivulje
    let letters = r.body.lines().find(|l| l.contains("#112233")).unwrap();
    let sheet = SheetDef::auto_for(&rect());
    assert!(sheet_svg(&plain(rect(), TextEl::default()), &r, &sheet, &sheet.nominal, 0, 1, false).contains(letters));

    // PDF, prebran z drugo knjižnico: iste črke na istem mestu
    let pdf = output::pdf(&r.svg(false)).unwrap();
    close(output::pdf_page_size_mm(&pdf).unwrap().0, 84.0, 0.05);
    let tmp = Temp::new();
    let store = Store::new(&tmp.0);
    let art = import::parse_pdf(pdf).unwrap();
    let page = import::design(&store, &art, "Iz PDF", Shape::Rect { width: 84.0, height: 44.0, corner_r: 0.0, bleed: 0.0 }, false).unwrap().template;
    let r = render(&page, &Fields::reference().values(), &Options { assets_dir: Some(store.assets_dir()), ..Default::default() });
    close(r.w, 84.0, 1e-9);
    for (p, q) in ink(&r.svg(false), 84.0).into_iter().zip(big) {
        close(p, q, 0.25);
    }
}
