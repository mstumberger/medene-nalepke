//! Uporabniški vmesnik (egui): okno s tremi zasloni - izbira, oblikovanje in tisk.
pub mod about;
pub mod editor;
mod fill;
mod import_dialog;
mod help;
mod print_screen;
mod product_form;
mod appearance;
mod batch_form;
pub mod profiles;
mod session;
mod setup_screen;
mod start;
pub(crate) use start::fold;
pub mod theme;
mod thumbs;
pub mod updates;

pub use editor::EditorScreen;
pub use print_screen::{labels_phrase, safe_file_name, AppState, PrintScreen, RenderKey, Series, SeriesField};
pub use session::{Nav, OpenDesign, Session, Undo, Window};
pub use start::{filter_sheets, gallery_order, shape_text, Groups, ShapeFilter, DesignGroup, FESTIVE, NEWEST};
pub use thumbs::Thumbs;

use crate::config::Store;
use crate::msstore;
use crate::data::safety;
use crate::setup::Setup;
use crate::update::{replace, Engine, Installed, Restart};
use eframe::egui::{self, RichText};
use fill::FillScreen;
use help::BackupsWindow;
use setup_screen::SetupScreen;
use profiles::ProfilesWindow;
use start::{Request, StartScreen};
use std::ffi::OsString;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use updates::Updates;

const TITLE: &str = "Medene nalepke";
const SAVE_DELAY: Duration = Duration::from_secs(1);
const SAVE_RETRY: Duration = Duration::from_secs(30);
const TOAST_TIME: Duration = Duration::from_secs(4);
/// obvestilo z gumbom »Razveljavi« ostane dlje
const UNDO_TIME: Duration = Duration::from_secs(15);
/// Kako pogosto se zapiše osnutek dizajna z neshranjenimi spremembami.
const DRAFT_DELAY: Duration = Duration::from_secs(2);
/// Širina gumba »Nova različica« v vrhu okna.
const PILL_ROOM: f32 = 175.0;
/// Najmanjša širina (pt), pri kateri je na vrhu okna še vidno ime dizajna.
const TITLE_ROOM: f32 = 90.0;
const MIN_WINDOW: [f32; 2] = [1100.0, 720.0];

#[derive(Clone, Copy, PartialEq)]
enum View {
    Start,
    Fill,
    Edit,
    Print,
}

/// Kar čaka, da uporabnik odloči o neshranjenih spremembah odprtega dizajna.
enum Pending {
    Open(Request),
    Print,
    Close,
    /// zamenja program z novo različico in ga znova zažene
    Update,
}

/// Kam uporabnik odhaja od odprtega dizajna.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Leave<'a> {
    /// odpre dizajn s to oznako v urejevalniku
    Open(&'a str),
    /// na zaslon za tisk (tudi z istim dizajnom: tiska se samo shranjeno)
    Print,
    /// zapre okno
    Close,
}

/// Ali je treba pred odhodom vprašati o neshranjenih spremembah. `open` = (oznaka, neshranjen).
pub fn asks_unsaved(open: Option<(&str, bool)>, leave: Leave) -> bool {
    let Some((id, true)) = open else { return false };
    match leave {
        Leave::Open(other) => other != id,
        Leave::Print | Leave::Close => true,
    }
}

/// Uporabnikov odgovor v oknu o neshranjenih spremembah.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    Save,
    Discard,
    Cancel,
}

/// Kaj program naredi po odgovoru.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    /// shrani na isto mesto in nadaljuje
    Save,
    /// odpre "Shrani kot..." in nadaljuje šele, ko je shranjeno
    SaveAs,
    /// vrne shranjeni dizajn in nadaljuje
    Discard,
    /// ostane, kjer je
    Stay,
}

pub fn unsaved_outcome(answer: Answer, builtin: bool) -> Outcome {
    match answer {
        Answer::Save if builtin => Outcome::SaveAs,
        Answer::Save => Outcome::Save,
        Answer::Discard => Outcome::Discard,
        Answer::Cancel => Outcome::Stay,
    }
}

/// Zavrže neshranjene spremembe: odprt dizajn je spet tak, kot je shranjen (tak gre tudi na tisk).
pub fn discard_changes(session: &mut Session) {
    let Some(id) = session.current.as_ref().map(|c| c.id.clone()) else { return };
    if let Err(e) = session.open_design(&id) {
        session.current = None;
        session.error = Some(e);
    }
}

/// »na 1 nalepki«, »na 5 nalepkah«
fn labels_count(n: usize) -> String {
    format!("{n} {}", if n == 1 { "nalepki" } else { "nalepkah" })
}

/// Odprto okno, ki je skupno vsem zaslonom.
enum Open {
    Profiles(Box<ProfilesWindow>),
    Help,
    Rules,
    Backups(BackupsWindow),
    Appearance,
    About(about::AboutWindow),
    /// nova različica
    Update,
    /// program je pravkar posodobljen; kaj je novega
    Updated(String),
    /// čez celo okno
    Setup(Box<SetupScreen>),
    /// sporočilo (naslov, besedilo)
    Notice(&'static str, String),
}

/// Celoten program; `frame` nariše eno sliko (tudi brez okna, za preverjanje).
pub struct App {
    session: Session,
    open: Option<Open>,
    view: View,
    start: StartScreen,
    fill: FillScreen,
    editor: EditorScreen,
    print: PrintScreen,
    pending: Option<Pending>,
    /// kar sledi, ko je v oknu "Shrani kot..." dizajn shranjen
    after_save: Option<Pending>,
    /// ko se okno sme zapreti brez vprašanja
    closing: bool,
    last_seen: crate::config::Config,
    changed_at: Option<Instant>,
    save_failed: bool,
    toast: Option<(String, Instant)>,
    /// zadnji zapis osnutka
    draft_at: Instant,
    draft_failed: bool,
    /// napaka, ki je že v dnevniku
    logged: Option<String>,
    updates: Updates,
    /// nova različica, ki se zažene, ko se okno zapre
    restart: Arc<Mutex<Option<Restart>>>,
}

impl App {
    /// `screen`: `nov`, `tisk`, `uredi:<oznaka dizajna>`, `podatki:<oznaka dizajna>` ali ime okna (za preverjanje videza).
    pub fn new(ctx: &egui::Context, session: Session, screen: Option<&str>) -> App {
        theme::setup(ctx);
        let mut app = App {
            last_seen: session.cfg.clone(),
            changed_at: session.has_unsaved().then(Instant::now),
            session,
            open: None,
            view: View::Start,
            start: StartScreen::default(),
            fill: FillScreen::default(),
            editor: EditorScreen::new(),
            print: PrintScreen::new(),
            pending: None,
            after_save: None,
            closing: false,
            save_failed: false,
            toast: None,
            draft_at: Instant::now(),
            draft_failed: false,
            logged: None,
            updates: Updates::default(),
            restart: Arc::default(),
        };
        app.start_up(ctx, screen.is_none());
        match screen {
            Some("nov") => app.start.new_design(),
            Some(other) if other.starts_with("uvoz:") => import_dialog::open(&mut app.session, std::path::Path::new(&other["uvoz:".len()..])),
            Some("tisk") => app.go(Nav::Print),
            Some("vodnik") => app.session.window = Some(Window::Setup),
            Some("cebelarji") => app.session.window = Some(Window::Profiles),
            Some("pomoc") => app.session.window = Some(Window::Help),
            Some("pravila") => app.session.window = Some(Window::Rules),
            Some("videz") => app.session.window = Some(Window::Appearance),
            Some("o-programu") => app.session.window = Some(Window::About),
            Some("kopije") => app.session.window = Some(Window::Backups),
            Some(other) => match other.strip_prefix("uredi:") {
                Some(id) => app.go(Nav::Edit(id.to_string())),
                None => match other.strip_prefix("podatki:") {
                    Some(id) => {
                        app.open(Request::Edit(id.to_string()));
                        app.view = View::Fill;
                    }
                    None => app.session.error = Some(format!("Neznan zaslon: {other}")),
                },
            },
            None => {}
        }
        app
    }

    /// Vklopi posodabljanje; brez tega klica program nikoli ne uporabi omrežja. `clock` vrne sekunde
    /// od 1. 1. 1970, `automatic` dovoli dnevno preverjanje.
    pub fn with_updates(mut self, ctx: &egui::Context, engine: Engine, clock: fn() -> i64, automatic: bool) -> App {
        if self.open.is_none() {
            self.open = replace::take_news(self.session.store.dir(), engine.current).map(Open::Updated);
        }
        self.updates = Updates::new(engine, clock);
        if automatic {
            self.updates.daily(ctx, &self.session.cfg);
        }
        self
    }

    /// Kam program odloži novo različico, ki naj se zažene po zaprtju okna.
    pub fn restart_slot(&self) -> Arc<Mutex<Option<Restart>>> {
        self.restart.clone()
    }

    /// Ob zagonu: obnovi osnutek po nenadnem koncu, ponudi kopijo ali začetni vodnik in naredi dnevno kopijo.
    fn start_up(&mut self, ctx: &egui::Context, windows: bool) {
        let recovered = self.session.recover_draft();
        if recovered {
            self.view = View::Edit;
        }
        if self.session.config_lost && !safety::backups(&self.session.store).is_empty() {
            self.open = Some(Open::Backups(BackupsWindow::new(&self.session)));
        } else if recovered {
            let name = self.session.current.as_ref().map(|c| c.template.name.clone()).unwrap_or_default();
            let text = format!("Program se zadnjič ni pravilno zaprl. Spremembe na dizajnu »{name}« so obnovljene, niso pa še shranjene. Klikni »Shrani«, če jih želiš obdržati.");
            self.open = Some(Open::Notice("Tvoje delo je obnovljeno", text));
        } else if windows && Setup::needed(&self.session.cfg) {
            self.open = Some(Open::Setup(Box::new(SetupScreen::new(ctx, &self.session))));
        }
        // prazne nastavitve po okvari ne smejo izriniti dobrih kopij
        if !self.session.config_lost && self.session.store.dir().exists() {
            let (store, cfg) = (self.session.store.clone(), self.session.cfg.clone());
            std::thread::spawn(move || {
                if let Err(e) = safety::daily_backup(&store, &cfg) {
                    safety::log_error(store.dir(), &format!("Samodejna kopija: {e}"));
                }
            });
        }
    }

    fn asks(&self, leave: Leave) -> bool {
        asks_unsaved(self.session.current.as_ref().map(|c| (c.id.as_str(), c.dirty)), leave)
    }

    fn is_open(&self, id: &str) -> bool {
        self.session.current.as_ref().is_some_and(|c| c.id == id)
    }

    fn go(&mut self, nav: Nav) {
        // med tiskom ali shranjevanjem PDF ostanemo, da se rezultat obdela
        if self.print.busy() {
            return;
        }
        match nav {
            Nav::Start => self.view = View::Start,
            Nav::Edit(id) => self.request(Request::Edit(id)),
            Nav::Open(id) => self.request(Request::Open(id)),
            Nav::Fill if self.session.current.is_some() => self.view = View::Fill,
            // nazadnje uporabljena nalepka
            Nav::Fill => self.request(Request::Open(self.session.cfg.template_id.clone())),
            Nav::Print => {
                if self.asks(Leave::Print) {
                    self.pending = Some(Pending::Print);
                } else {
                    self.show_print();
                }
            }
        }
    }

    fn show_print(&mut self) {
        if let Some(id) = self.session.current.as_ref().map(|c| c.id.clone()) {
            self.session.select_design(&id);
        }
        self.view = View::Print;
    }

    /// V preprostem načinu je odprta nalepka vedno tista, ki se tiska (v naprednem je lahko
    /// uporabnik v knjižnici izbral drug dizajn, kot ga ima odprtega).
    fn match_chosen(&mut self) {
        let chosen = self.session.cfg.template_id.clone();
        if self.session.cfg.advanced || self.is_open(&chosen) {
            return;
        }
        match self.session.current.as_ref().filter(|c| c.dirty).map(|c| c.id.clone()) {
            // neshranjenega dela ne zapremo
            Some(id) => self.session.select_design(&id),
            None => {
                if let Err(e) = self.session.open_design(&chosen) {
                    self.session.error = Some(e);
                }
            }
        }
        self.editor = EditorScreen::new();
    }

    /// Ime v vrhu okna: odprta nalepka, na zaslonu za tisk pa tisto, kar je na poli.
    fn title(&self) -> String {
        let s = &self.session;
        let open = || s.current.as_ref().map(|c| format!("{}{}", c.template.name, if c.dirty { " (ni shranjeno)" } else { "" }));
        if self.view != View::Print {
            return open().unwrap_or_default();
        }
        let name = |id: &str| s.design(id).map_or_else(|| "Dizajna ni več".to_string(), |d| d.name.clone());
        let slots = &s.cfg.job.slots;
        let mut ids = slots.iter().flatten().map(|c| c.design_id.as_str());
        let first = ids.next().unwrap_or(&s.cfg.template_id);
        if ids.any(|id| id != first) {
            "Različne nalepke na poli".into()
        } else if s.cfg.advanced {
            name(first)
        } else {
            name(&s.cfg.template_id)
        }
    }

    fn proceed(&mut self, ctx: &egui::Context, pending: Pending) {
        match pending {
            Pending::Open(request) => self.open(request),
            Pending::Print => self.show_print(),
            Pending::Close => {
                self.closing = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Pending::Update => self.replace_program(ctx),
        }
    }

    /// Ko je nova različica prenesena in preverjena: vpraša o neshranjenih spremembah in jo namesti.
    fn finish_update(&mut self, ctx: &egui::Context) {
        if self.print.busy() || !self.updates.take_ready() {
            return;
        }
        if self.asks(Leave::Close) {
            self.ask_before_leaving(Pending::Update);
        } else {
            self.replace_program(ctx);
        }
    }

    /// Zamenja datoteko programa in zapre okno po isti poti kot običajno; novi program se zažene šele,
    /// ko so nastavitve shranjene (`run_window`).
    fn replace_program(&mut self, ctx: &egui::Context) {
        let dir = self.session.store.dir().to_path_buf();
        match self.updates.install(ctx, &dir) {
            Some(Installed::Replaced(restart)) => self.restart_with(ctx, restart),
            // okno pove, da sistem namešča paket, kje je nova različica ali kaj je šlo narobe
            Some(_) | None => self.open = Some(Open::Update),
        }
    }

    /// Zapre okno; `restart` se zažene za njim.
    fn restart_with(&mut self, ctx: &egui::Context, restart: Restart) {
        *self.restart.lock().unwrap_or_else(|e| e.into_inner()) = Some(restart);
        self.proceed(ctx, Pending::Close);
    }

    fn ask_before_leaving(&mut self, pending: Pending) {
        // odprto okno "Shrani kot..." da prednost vprašanju
        self.editor = EditorScreen::new();
        self.after_save = None;
        self.pending = Some(pending);
        // vodnik je čez celo okno in bi skril vprašanje
        self.open = None;
    }

    /// Odpre dizajn; če bi s tem izgubili spremembe drugega, najprej vpraša.
    fn request(&mut self, request: Request) {
        let leave = match &request {
            Request::Open(id) | Request::Edit(id) => Leave::Open(id),
            Request::Print(_) => Leave::Print,
        };
        if self.asks(leave) {
            self.pending = Some(Pending::Open(request));
        } else {
            self.open(request);
        }
    }

    fn open(&mut self, request: Request) {
        let (id, view) = match request {
            Request::Open(id) if !self.session.cfg.advanced => (id, View::Fill),
            Request::Open(id) | Request::Edit(id) => (id, View::Edit),
            Request::Print(id) => (id, View::Print),
        };
        if !self.is_open(&id) {
            if let Err(e) = self.session.open_design(&id) {
                self.session.error = Some(e);
                return;
            }
            self.editor = EditorScreen::new();
        } else {
            self.session.cfg.touch_recent(&id);
            self.session.select_design(&id);
        }
        self.view = view;
    }

    fn top_bar(&mut self, ctx: &egui::Context) {
        let mut nav = None;
        let has_design = self.session.current.is_some();
        let free = !self.print.busy();
        let frame = egui::Frame::new().fill(theme::Token::Header.get()).inner_margin(egui::Margin::symmetric(16, 10));
        egui::TopBottomPanel::top("vrh").frame(frame).show_separator_line(false).show(ctx, |ui| {
            let area = ui.max_rect().expand2(egui::vec2(16.0, 10.0));
            theme::art::honeycomb(ui.painter(), egui::Rect::from_min_max(egui::pos2(area.center().x, area.top()), egui::pos2(area.right(), area.top() + 64.0)), 17.0, theme::Token::HeaderRaised.get());
            theme::on_header(ui);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                // v preprostem načinu to ni korak, ampak stranska pot iz 2. koraka
                let aside = self.view == View::Edit && !self.session.cfg.advanced;
                let (logo, _) = ui.allocate_exact_size(egui::vec2(40.0, 44.0), egui::Sense::hover());
                theme::art::mark(ui.painter(), logo.center(), 18.0);
                // z dodatnim gumbom bi v ozkem oknu zmanjkalo prostora; ime programa je tudi na vrhu okna
                let pill = if self.updates.available(&self.session.cfg).is_some() { PILL_ROOM } else { 0.0 };
                if ui.available_width() >= pill + if aside { 1200.0 } else { 1040.0 } {
                    ui.add_space(8.0);
                    ui.label(RichText::new(TITLE).font(theme::display(25.0)).color(theme::Token::OnHeader));
                }
                ui.add_space(if ui.available_width() > 1000.0 { 28.0 } else { 12.0 });
                let mut steps = if self.session.cfg.advanced {
                    vec![
                        ("1 Izberi", View::Start, Nav::Start, free),
                        ("2 Oblikuj", View::Edit, Nav::Edit(String::new()), free && has_design),
                        ("3 Natisni", View::Print, Nav::Print, free),
                    ]
                } else {
                    vec![
                        ("1 Izberi", View::Start, Nav::Start, free),
                        ("2 Vpiši podatke", View::Fill, Nav::Fill, free && has_design),
                        ("3 Natisni", View::Print, Nav::Print, free && has_design),
                    ]
                };
                if aside {
                    steps.insert(2, ("Uredi oblikovanje", View::Edit, Nav::Edit(String::new()), has_design));
                }
                let here = steps.iter().position(|s| s.1 == self.view).unwrap_or(0);
                for (i, (text, _, target, enabled)) in steps.into_iter().enumerate() {
                    if i > 0 {
                        theme::step_line(ui, i <= here);
                    }
                    let state = match i.cmp(&here) {
                        std::cmp::Ordering::Less => theme::StepState::Done,
                        std::cmp::Ordering::Equal => theme::StepState::Current,
                        std::cmp::Ordering::Greater => theme::StepState::Next,
                    };
                    let mut response = theme::step(ui, text, state, enabled);
                    if !enabled {
                        response = response.on_hover_text("Najprej izberi nalepko.");
                    }
                    if response.clicked() {
                        nav = Some(target);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    self.menu(ui);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add_space(12.0);
                        // v ozkem oknu bi od imena ostale samo tri pike
                        if ui.available_width() >= TITLE_ROOM {
                            ui.add(egui::Label::new(RichText::new(self.title()).size(theme::HINT).color(theme::Token::OnHeaderMuted)).truncate());
                        }
                    });
                });
            });
        });
        self.error_bar(ctx);
        match nav {
            // korak "Oblikuj" se vrne k odprtemu dizajnu
            Some(Nav::Edit(_)) => self.view = View::Edit,
            Some(other) => self.go(other),
            None => {}
        }
    }

    /// Napaka pod vrhom okna, z gumbom za zapiranje in potjo do podrobnosti.
    fn error_bar(&mut self, ctx: &egui::Context) {
        let Some(e) = self.session.error.clone() else { return };
        let frame = egui::Frame::new().fill(theme::PAGE_BG.get()).inner_margin(egui::Margin { left: 16, right: 16, top: 10, bottom: 4 });
        egui::TopBottomPanel::top("napaka-vrstica").frame(frame).show_separator_line(false).show(ctx, |ui| {
            let bar = egui::Frame::new().fill(theme::Token::ErrorSoft.get()).corner_radius(theme::RADIUS_SMALL + 2).inner_margin(egui::Margin::symmetric(12, 6));
            bar.show(ui, |ui| {
                ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 40.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(theme::button("Zapri").min_size(egui::vec2(80.0, 36.0))).clicked() {
                        self.session.error = None;
                    }
                    let folder = ui.add(theme::quiet_button("Odpri mapo z dnevnikom"));
                    if folder.on_hover_text("V datoteki dnevnik-napak.txt so podrobnosti za tistega, ki ti pomaga.").clicked() {
                        help::open_data_folder(&mut self.session);
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let (icon, _) = ui.allocate_exact_size(egui::Vec2::splat(20.0), egui::Sense::hover());
                        theme::icons::paint(ui.painter(), icon, theme::Icon::Warn, theme::RED);
                        let font = egui::TextStyle::Body.resolve(ui.style());
                        let lines = ui.painter().layout(e.clone(), font, theme::RED.get(), ui.available_width()).rows.len();
                        let text = egui::Label::new(RichText::new(e).color(theme::RED)).wrap();
                        if lines > 3 {
                            egui::ScrollArea::vertical().id_salt("napaka").max_height(80.0).show(ui, |ui| ui.add(text));
                        } else {
                            ui.add(text);
                        }
                    });
                });
            });
        });
    }

    /// Gumbi na desni strani vrha (od desne proti levi).
    fn menu(&mut self, ui: &mut egui::Ui) {
        if ui.add(theme::header_button("Pomoč")).on_hover_text("Navodila po korakih in rešitve težav.").clicked() {
            self.session.window = Some(Window::Help);
        }
        let normal = ui.spacing().interact_size.y;
        ui.spacing_mut().interact_size.y = theme::HIT;
        ui.menu_button(RichText::new("Več").color(theme::Token::OnHeader), |ui| {
            ui.set_min_width(250.0);
            for (text, window) in [
                ("Čebelarji...", Window::Profiles),
                ("Kaj mora biti na nalepki...", Window::Rules),
                ("Varnostne kopije...", Window::Backups),
                ("Začetni vodnik...", Window::Setup),
                ("Videz...", Window::Appearance),
                ("O programu...", Window::About),
            ] {
                if ui.button(text).clicked() {
                    self.session.window = Some(window);
                    ui.close_menu();
                }
            }
            ui.separator();
            if ui.button("Odpri mapo z dnevnikom").on_hover_text("V njej je datoteka dnevnik-napak.txt s podrobnostmi o napakah.").clicked() {
                help::open_data_folder(&mut self.session);
                ui.close_menu();
            }
        })
        .response
        .on_hover_text("Čebelarji, pravila, varnostne kopije, začetni vodnik, videz in podatki o programu.");
        ui.spacing_mut().interact_size.y = normal;
        // 21: rob kvadratka se mora videti na temnem vrhu
        let edge = ui.visuals().widgets.inactive.bg_stroke;
        ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, theme::Token::OnHeaderMuted);
        let text = RichText::new("Napredno").color(theme::Token::OnHeader);
        let advanced = ui.add_enabled(!self.print.busy(), egui::Checkbox::new(&mut self.session.cfg.advanced, text));
        ui.visuals_mut().widgets.inactive.bg_stroke = edge;
        if advanced.on_hover_text("Vsa orodja: urejanje oblike, mešane pole, serije in uvoz seznamov. Brez kljukice je program preprost.").changed()
            && self.session.cfg.advanced
            && self.view == View::Fill
        {
            self.view = View::Edit;
        }
        // v ozkem oknu med urejanjem ne sme prekriti koraka »Natisni«; pokaže se na drugih zaslonih
        let room = ui.available_width() >= PILL_ROOM;
        if let Some(version) = self.updates.available(&self.session.cfg).filter(|_| room) {
            let pill = theme::header_button("Nova različica").icon(theme::Icon::Refresh);
            if ui.add(pill).on_hover_text(format!("Na voljo je različica {version}.")).clicked() {
                self.session.window = Some(Window::Update);
            }
        }
    }

    fn show_toast(&mut self, ctx: &egui::Context) {
        if let Some(text) = self.session.toast.take() {
            self.toast = Some((text, Instant::now()));
        }
        let Some((text, since)) = &self.toast else { return };
        let undo = self.session.undo.is_some();
        let Some(left) = (if undo { UNDO_TIME } else { TOAST_TIME }).checked_sub(since.elapsed()) else {
            self.toast = None;
            self.session.undo = None;
            return;
        };
        if theme::toast(ctx, text, undo.then_some(("Razveljavi", "Vrne, kar je bilo pravkar izbrisano."))) {
            if let Err(e) = self.session.undo_delete() {
                self.session.error = Some(e);
            }
        }
        ctx.request_repaint_after(left);
    }

    /// Okna, ki jih odpre kateri koli zaslon.
    fn shared_windows(&mut self, ctx: &egui::Context) {
        if let Some(id) = import_dialog::show(ctx, &mut self.session) {
            self.go(Nav::Edit(id));
        }
        if let Some(window) = self.session.window.take() {
            self.open = Some(match window {
                Window::Profiles => Open::Profiles(Box::default()),
                Window::NewProfile => Open::Profiles(Box::new(ProfilesWindow::new_profile())),
                Window::Help => Open::Help,
                Window::Rules => Open::Rules,
                Window::Backups => Open::Backups(BackupsWindow::new(&self.session)),
                Window::Appearance => Open::Appearance,
                Window::About => {
                    self.updates.forget_outcome();
                    Open::About(Default::default())
                }
                Window::Update => {
                    self.updates.opened(ctx);
                    Open::Update
                }
                Window::Setup => Open::Setup(Box::new(SetupScreen::new(ctx, &self.session))),
            });
        }
        let stays = match &mut self.open {
            None => return,
            Some(Open::Profiles(w)) => w.ui(ctx, &mut self.session),
            Some(Open::Help) => help::help(ctx, &mut self.session),
            Some(Open::Rules) => help::rules(ctx),
            Some(Open::Appearance) => appearance::ui(ctx, &mut self.session.cfg),
            Some(Open::About(w)) => {
                let stays = w.ui(ctx, &mut self.updates, &mut self.session.cfg);
                if self.updates.take_show() {
                    self.session.window = Some(Window::Update);
                }
                stays
            }
            Some(Open::Update) => self.updates.window(ctx),
            Some(Open::Updated(notes)) => updates::updated(ctx, notes),
            Some(Open::Backups(w)) => w.ui(ctx, &mut self.session),
            // nariše se namesto zaslona (`update`)
            Some(Open::Setup(_)) => true,
            Some(Open::Notice(title, text)) => {
                let mut ok = false;
                let closed = theme::modal(ctx, "obvestilo-okno", title, 520.0, |ui| {
                    ui.add(egui::Label::new(text.as_str()).wrap());
                    theme::actions(ui, |ui| ok = ui.add(theme::primary_button("V redu")).clicked());
                });
                !(ok || closed)
            }
        };
        if !stays {
            self.open = None;
        }
    }

    /// Okno o neshranjenih spremembah.
    fn unsaved_dialog(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.pending.take() else { return };
        let name = self.session.current.as_ref().map(|c| c.template.name.clone()).unwrap_or_default();
        let builtin = self.session.current.as_ref().is_some_and(|c| c.builtin);
        let mut answer = None;
        let closed = theme::modal(ctx, "neshranjeno", "Neshranjene spremembe", 480.0, |ui| {
            ui.add(egui::Label::new(format!("Dizajn »{name}« ima spremembe, ki niso shranjene.")).wrap());
            if matches!(pending, Pending::Print) {
                ui.add(egui::Label::new("Na tisk gre shranjeni dizajn. Če spremembe zavržeš, se natisne brez njih.").wrap());
            }
            theme::actions(ui, |ui| {
                let save = if builtin { "Shrani kot..." } else { "Shrani" };
                if ui.add(theme::primary_button(save)).clicked() {
                    answer = Some(Answer::Save);
                }
                if ui.add(theme::button("Prekliči")).clicked() {
                    answer = Some(Answer::Cancel);
                }
                if ui.add(theme::quiet_button("Zavrzi")).on_hover_text("Spremembe se izgubijo, ostane prej shranjeni dizajn.").clicked() {
                    answer = Some(Answer::Discard);
                }
            });
        });
        let Some(answer) = answer.or(closed.then_some(Answer::Cancel)) else {
            self.pending = Some(pending);
            return;
        };
        match unsaved_outcome(answer, builtin) {
            Outcome::Save => match self.session.save_current() {
                Ok(()) => self.proceed(ctx, pending),
                Err(e) => self.session.error = Some(e),
            },
            Outcome::SaveAs => {
                self.editor.open_save_as(&self.session);
                self.after_save = Some(pending);
            }
            Outcome::Discard => {
                discard_changes(&mut self.session);
                // zgodovina urejevalnika bi sicer znala vrniti zavržene spremembe
                self.editor = EditorScreen::new();
                self.proceed(ctx, pending);
            }
            Outcome::Stay => {}
        }
    }

    /// Okno "Shrani kot..." (iz urejevalnika ali iz okna o neshranjenih spremembah).
    fn save_as_dialog(&mut self, ctx: &egui::Context) {
        let Some(saved) = self.editor.save_dialog(ctx, &mut self.session) else { return };
        if let Some(pending) = self.after_save.take().filter(|_| saved) {
            self.proceed(ctx, pending);
        }
    }

    /// Zapiše osnutek in nove napake.
    fn safeguard(&mut self, ctx: &egui::Context) {
        if self.session.error != self.logged {
            self.logged.clone_from(&self.session.error);
            if let Some(e) = &self.logged {
                safety::log_error(self.session.store.dir(), e);
            }
        }
        let dirty = self.session.current.as_ref().is_some_and(|c| c.dirty);
        if dirty && self.draft_at.elapsed() < DRAFT_DELAY {
            ctx.request_repaint_after(DRAFT_DELAY);
            return;
        }
        self.draft_at = Instant::now();
        match self.session.save_draft() {
            Ok(()) => self.draft_failed = false,
            Err(e) if !self.draft_failed => {
                self.draft_failed = true;
                self.session.error = Some(e);
            }
            Err(_) => {}
        }
    }

    /// Shrani nastavitve kmalu po zadnji spremembi.
    fn autosave(&mut self, ctx: &egui::Context) {
        if self.session.cfg_dirty || self.session.cfg != self.last_seen {
            self.session.cfg_dirty = false;
            self.last_seen = self.session.cfg.clone();
            self.changed_at = Some(Instant::now());
        }
        let Some(changed) = self.changed_at else { return };
        let delay = if self.save_failed { SAVE_RETRY } else { SAVE_DELAY };
        let waited = changed.elapsed();
        if waited < delay {
            ctx.request_repaint_after(delay - waited);
            return;
        }
        if !self.session.has_unsaved() {
            self.changed_at = None;
            return;
        }
        match self.session.save_config() {
            Ok(()) => {
                self.changed_at = None;
                self.save_failed = false;
            }
            Err(e) => {
                // sporočilo samo enkrat, poskusi pa še naprej
                if !self.save_failed {
                    self.session.error = Some(e);
                }
                self.save_failed = true;
                self.changed_at = Some(Instant::now());
                ctx.request_repaint_after(SAVE_RETRY);
            }
        }
    }
}

impl App {
    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn frame(&mut self, ctx: &egui::Context) {
        theme::sync(ctx, self.session.cfg.appearance, self.session.cfg.less_motion);
        self.updates.poll(&mut self.session.cfg, self.session.store.dir());
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.print.busy() || self.updates.installing() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            } else if self.asks(Leave::Close) && !self.closing {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.ask_before_leaving(Pending::Close);
            }
        }
        if let Some(Open::Setup(screen)) = &mut self.open {
            if !screen.ui(ctx, &mut self.session) {
                self.open = None;
                self.view = View::Start;
            }
            self.safeguard(ctx);
            self.autosave(ctx);
            return;
        }
        self.top_bar(ctx);
        let nav = match self.view {
            View::Fill => self.fill.ui(ctx, &mut self.session),
            View::Start => {
                if let Some(request) = self.start.ui(ctx, &mut self.session) {
                    self.request(request);
                }
                None
            }
            View::Edit => self.editor.ui(ctx, &mut self.session),
            View::Print => {
                self.match_chosen();
                self.print.ui(ctx, &mut self.session)
            }
        };
        if let Some(nav) = nav {
            self.go(nav);
        }
        self.save_as_dialog(ctx);
        self.unsaved_dialog(ctx);
        self.shared_windows(ctx);
        self.finish_update(ctx);
        if let Some(restart) = self.updates.take_installed() {
            self.restart_with(ctx, restart);
        }
        self.show_toast(ctx);
        self.safeguard(ctx);
        self.autosave(ctx);
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // neshranjen dizajn ostane v osnutku; po »Shrani« ali »Zavrzi« se osnutek počisti
        if let Err(e) = self.session.save_draft() {
            safety::log_error(self.session.store.dir(), &e);
        }
        if self.session.has_unsaved() {
            if let Err(e) = self.session.save_config() {
                // okno se zapira, sporočila v njem ni več mogoče pokazati
                rfd::MessageDialog::new().set_title(TITLE).set_description(e).show();
            }
        }
    }
}

/// Ikona okna; je v programu, da ta ostane ena sama datoteka.
pub fn window_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../../assets/ikone/icon-256.png")).unwrap_or_default()
}

/// Odpre okno na danem zaslonu (`None` = začetni). `args`: s čim se po posodobitvi zažene nova različica.
pub fn run_at(store: Store, screen: Option<String>, args: &[OsString]) -> Result<(), String> {
    run_engine(store, screen, args, Engine::real())
}

/// Posodabljanje, ki ga sme imeti ta različica: tista za Microsoft Store nima nobenega.
pub fn engine_for_build(engine: Option<Engine>) -> Option<Engine> {
    engine.filter(|_| !msstore::STORE)
}

/// Kot `run_at`, z danim posodabljanjem; `None`: brez njega.
pub fn run_engine(store: Store, screen: Option<String>, args: &[OsString], engine: Option<Engine>) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            // ime okna za Wayland in X11, da ga namizje poveže z datoteko .desktop
            .with_app_id("medene-nalepke")
            .with_icon(window_icon())
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size(MIN_WINDOW),
        ..Default::default()
    };
    let session = Session::new(store);
    let engine = engine_for_build(engine);
    let restart: Arc<Mutex<Option<Restart>>> = Arc::default();
    let slot = restart.clone();
    eframe::run_native(
        "medene-nalepke",
        options,
        Box::new(move |cc| {
            let mut app = App::new(&cc.egui_ctx, session, screen.as_deref());
            app.restart = slot;
            if let Some(engine) = engine {
                replace::clean_up(&engine);
                // zaslon, odprt za preverjanje videza, ne preverja ničesar v omrežju
                app = app.with_updates(&cc.egui_ctx, engine, updates::now, screen.is_none());
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| format!("Okna programa ni mogoče odpreti: {e}"))?;
    // okno je zaprto in vse je shranjeno; šele zdaj sme novi program prebrati nastavitve
    let restart = restart.lock().unwrap_or_else(|e| e.into_inner()).take();
    restart.map_or(Ok(()), |r| r.start(args))
}

pub fn run_with(store: Store) -> Result<(), String> {
    run_at(store, None, &[])
}

pub fn run() -> Result<(), String> {
    run_with(Store::open_default())
}
