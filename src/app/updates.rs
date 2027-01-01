//! Nova različica programa: dnevno preverjanje v ozadju, okno z opisom, prenos in razdelek v oknu
//! »O programu«. Omrežje in datoteke so v `crate::update`; tu sta samo stanje in izris.
use super::theme::{self, Tone};
use crate::config::Config;
use crate::data::safety;
use crate::msstore;
use crate::update::check::{due, RELEASES_URL};
use crate::update::deb::{self, Refusal};
use crate::update::{replace, Engine, Fault, Installed, Offer, Restart, Verified, Version};
use eframe::egui::{self, RichText};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

const WIDTH: f32 = 560.0;
/// Kako pogosto se med prenosom osveži napredek.
const REDRAW: Duration = Duration::from_millis(100);

/// Sekunde od 1. 1. 1970.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Kje je prenos nove različice.
#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Loading(Download),
    /// prenesena in preverjena, čaka na zamenjavo
    Ready(Verified),
    /// sistem namešča paket (vpraša za geslo)
    Installing(Version, Receiver<Result<Installed, Fault>>),
    /// programa ni bilo mogoče zamenjati, nova različica je v tej datoteki
    Saved(PathBuf),
    /// paket ni nameščen, preverjen je v tej datoteki
    SavedPackage(PathBuf, Refusal),
    Failed(Fault),
}

struct Download {
    result: Receiver<Result<Verified, Fault>>,
    cancel: Arc<AtomicBool>,
    done: Arc<AtomicU64>,
    total: u64,
}

/// Izid preverjanja, ki ga je zahteval uporabnik.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Latest,
    Newer(Version),
    Failed(Fault),
}

/// Brez `Engine` (privzeto) ne naredi in ne pokaže ničesar.
#[derive(Default)]
pub struct Updates {
    engine: Option<Arc<Engine>>,
    clock: Option<fn() -> i64>,
    checking: Option<Receiver<Result<Option<Offer>, Fault>>>,
    /// izid zanima uporabnika; napake samodejnega preverjanja ostanejo tihe
    asked: bool,
    outcome: Option<Outcome>,
    offer: Option<Offer>,
    phase: Phase,
    /// uporabnik je kliknil »Posodobi in znova zaženi«
    go: bool,
    /// sistem je namestil paket, program se lahko znova zažene
    installed: Option<Restart>,
    /// okno »O programu« želi odpreti okno z novo različico
    show: bool,
    /// strani za prenos ni bilo mogoče odpreti
    link_failed: Option<String>,
}

/// Prejeto sporočilo iz ozadja; nit, ki se je ustavila brez odgovora, je napaka.
fn received<T>(rx: &Receiver<Result<T, Fault>>) -> Option<Result<T, Fault>> {
    match rx.try_recv() {
        Ok(result) => Some(result),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Err(Fault::Broken)),
    }
}

impl Updates {
    pub fn new(engine: Engine, clock: fn() -> i64) -> Updates {
        Updates { engine: Some(Arc::new(engine)), clock: Some(clock), ..Default::default() }
    }

    fn time(&self) -> i64 {
        self.clock.map_or(0, |clock| clock())
    }

    /// Samodejno preverjanje ob zagonu: če je vklopljeno in danes še ni bilo odgovora.
    pub fn daily(&mut self, ctx: &egui::Context, cfg: &Config) {
        if cfg.updates.auto && due(cfg.updates.checked, self.time()) {
            self.start_check(ctx);
        }
    }

    /// Uporabnik želi vedeti, ali je kaj novega.
    fn ask(&mut self, ctx: &egui::Context) {
        self.asked = true;
        self.outcome = None;
        self.start_check(ctx);
    }

    fn start_check(&mut self, ctx: &egui::Context) {
        let Some(engine) = self.engine.clone().filter(|_| self.checking.is_none()) else { return };
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // okno je lahko medtem že zaprto
            let _ = tx.send(engine.check());
            ctx.request_repaint();
        });
        self.checking = Some(rx);
    }

    /// Prevzame rezultate iz ozadja.
    pub fn poll(&mut self, cfg: &mut Config, dir: &Path) {
        let log = |fault: Fault| {
            if !matches!(fault, Fault::Offline | Fault::Cancelled) {
                safety::log_error(dir, &format!("Posodobitev: {fault:?}"));
            }
        };
        if let Some(result) = self.checking.as_ref().and_then(received) {
            self.checking = None;
            if result != Err(Fault::Offline) {
                cfg.updates.checked = self.time();
            }
            let outcome = match result {
                Ok(Some(offer)) => {
                    cfg.updates.known = offer.version.to_string();
                    let version = offer.version;
                    self.offer = Some(offer);
                    Outcome::Newer(version)
                }
                Ok(None) => {
                    cfg.updates.known.clear();
                    self.offer = None;
                    Outcome::Latest
                }
                Err(fault) => {
                    log(fault);
                    Outcome::Failed(fault)
                }
            };
            if std::mem::take(&mut self.asked) {
                self.outcome = Some(outcome);
            }
        }
        if let Phase::Loading(download) = &self.phase {
            if let Some(result) = received(&download.result) {
                self.phase = match result {
                    Ok(new) => Phase::Ready(new),
                    Err(Fault::Cancelled) => Phase::Idle,
                    Err(fault) => {
                        log(fault);
                        Phase::Failed(fault)
                    }
                };
            }
        }
        if let Phase::Installing(version, result) = &self.phase {
            if let Some(result) = received(result) {
                let version = *version;
                self.phase = Phase::Idle;
                if let Some(Installed::Replaced(restart)) = self.finished(dir, version, result) {
                    self.installed = Some(restart);
                }
            }
        }
    }

    /// Sistem pravkar namešča paket; okno se takrat ne sme zapreti.
    pub fn installing(&self) -> bool {
        matches!(self.phase, Phase::Installing(..))
    }

    /// Enkrat, ko je paket nameščen.
    pub fn take_installed(&mut self) -> Option<Restart> {
        self.installed.take()
    }

    /// Znana novejša različica.
    pub fn available(&self, cfg: &Config) -> Option<Version> {
        let current = self.engine.as_ref()?.current;
        self.offer.as_ref().map(|o| o.version).or_else(|| Version::parse(&cfg.updates.known)).filter(|v| *v > current)
    }

    /// Okno z novo različico se je pravkar odprlo.
    pub fn opened(&mut self, ctx: &egui::Context) {
        self.link_failed = None;
        if matches!(self.phase, Phase::Failed(_)) {
            self.phase = Phase::Idle;
        }
        // znana je samo številka iz prejšnjega zagona
        if self.offer.is_none() {
            self.ask(ctx);
        }
    }

    pub fn forget_outcome(&mut self) {
        self.outcome = None;
    }

    pub fn take_show(&mut self) -> bool {
        std::mem::take(&mut self.show)
    }

    /// `true` enkrat, ko je nova različica pripravljena in jo uporabnik želi namestiti.
    pub fn take_ready(&mut self) -> bool {
        matches!(self.phase, Phase::Ready(_)) && std::mem::take(&mut self.go)
    }

    /// Namesti preneseno različico. `None`: ni uspelo ali pa paket še namešča sistem; to pokaže okno.
    pub fn install(&mut self, ctx: &egui::Context, dir: &Path) -> Option<Installed> {
        let engine = self.engine.clone()?;
        let Phase::Ready(new) = std::mem::take(&mut self.phase) else { return None };
        let version = new.version();
        if new.is_package() {
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(engine.install(new));
                ctx.request_repaint();
            });
            self.phase = Phase::Installing(version, rx);
            return None;
        }
        self.finished(dir, version, engine.install(new))
    }

    /// Izid namestitve: kaj pokaže okno in kaj pove novi program ob zagonu.
    fn finished(&mut self, dir: &Path, version: Version, result: Result<Installed, Fault>) -> Option<Installed> {
        match result {
            Ok(done) => {
                match &done {
                    Installed::Saved(path) => self.phase = Phase::Saved(path.clone()),
                    Installed::SavedPackage(path, why) => {
                        safety::log_error(dir, &format!("Posodobitev: paket ni nameščen ({why:?})"));
                        self.phase = Phase::SavedPackage(path.clone(), *why);
                    }
                    Installed::Replaced(_) => {
                        let notes = self.offer.as_ref().map(|o| o.notes.as_str()).unwrap_or_default();
                        replace::remember_news(dir, version, notes);
                    }
                }
                Some(done)
            }
            Err(fault) => {
                safety::log_error(dir, &format!("Posodobitev: {fault:?}"));
                self.phase = Phase::Failed(fault);
                None
            }
        }
    }

    fn start_download(&mut self, ctx: &egui::Context) {
        let (Some(engine), Some(offer)) = (self.engine.clone(), self.offer.clone()) else { return };
        let (tx, result) = channel();
        let (cancel, done) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU64::new(0)));
        self.go = true;
        self.phase = Phase::Loading(Download { result, cancel: cancel.clone(), done: done.clone(), total: offer.download_size().max(1) });
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(engine.download(&offer, &cancel, &|bytes, _| done.store(bytes, Ordering::Relaxed)));
            ctx.request_repaint();
        });
    }

    /// Okno z novo različico. `false`, ko se zapre.
    pub fn window(&mut self, ctx: &egui::Context) -> bool {
        let mut stays = true;
        let mut act = None;
        let closed = theme::modal(ctx, "nova-razlicica", "Nova različica", WIDTH, |ui| {
            let mut buttons: Vec<(&str, Act)> = Vec::new();
            match (&self.phase, &self.offer) {
                (Phase::Loading(d), _) => {
                    let done = d.done.load(Ordering::Relaxed);
                    let part = (done as f32 / d.total as f32).clamp(0.0, 1.0);
                    say(ui, "Prenašam novo različico. Program se bo nato znova zagnal.");
                    ui.add_space(8.0);
                    ui.visuals_mut().extreme_bg_color = theme::Token::Border.get();
                    ui.add(egui::ProgressBar::new(part).fill(theme::Token::Primary.get()).desired_height(18.0).corner_radius(theme::RADIUS_SMALL));
                    ui.label(theme::muted(format!("{} od {} MB", done / 1_000_000, d.total.div_ceil(1_000_000))));
                    ctx.request_repaint_after(REDRAW);
                    buttons.push(("Prekliči", Act::Cancel));
                }
                (Phase::Ready(new), _) => {
                    say(ui, "Nova različica je prenesena. Program se mora še znova zagnati.");
                    if new.is_package() {
                        say(ui, PASSWORD);
                    }
                    buttons.extend([("Znova zaženi", Act::Restart), ("Pozneje", Act::Close)]);
                }
                (Phase::Saved(path), _) => {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    say(ui, &format!("Nova različica je shranjena v mapi Prenosi: zapri ta program in zaženi datoteko »{name}«."));
                    buttons.extend([("Zapri", Act::Close), ("Odpri mapo", Act::Folder)]);
                }
                (Phase::Installing(..), _) => {
                    say(ui, "Nameščam novo različico. Ko te sistem vpraša, vpiši geslo. Program se bo nato znova zagnal.");
                    ui.add_space(8.0);
                    ui.spinner();
                }
                (Phase::SavedPackage(path, why), _) => {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    theme::notice(ui, Tone::Info, why.text());
                    say(ui, &format!("Nova različica je shranjena v mapi Prenosi. Namestiš jo tako, da dvoklikneš datoteko »{name}«, ali v terminalu v tej mapi z ukazom:"));
                    ui.add(egui::Label::new(RichText::new(deb::by_hand(&name)).monospace()).selectable(true).wrap());
                    buttons.extend([("Zapri", Act::Close), ("Odpri mapo", Act::Folder), ("Poskusi še enkrat", Act::Download)]);
                }
                (Phase::Failed(fault), _) => {
                    theme::notice(ui, Tone::Error, fault.text());
                    if *fault == Fault::Unsafe {
                        say(ui, "Program, ki ga imaš, deluje naprej.");
                        buttons.push(("Zapri", Act::Close));
                    } else {
                        buttons.extend([("Poskusi še enkrat", Act::Download), ("Zapri", Act::Close)]);
                    }
                }
                (Phase::Idle, Some(offer)) => {
                    let engine = self.engine.as_deref();
                    let mine = engine.map(|e| e.current.to_string()).unwrap_or_default();
                    say(ui, &format!("Na voljo je različica {}. Zdaj imaš različico {mine}.", offer.version));
                    news(ui, &offer.notes);
                    ui.add_space(8.0);
                    if engine.is_some_and(|e| e.can_install(offer)) {
                        say(ui, "Po prenosu se bo program znova zagnal. Tvoje nalepke in nastavitve ostanejo.");
                        if offer.package.is_some() {
                            say(ui, PASSWORD);
                        }
                        buttons.push(("Posodobi in znova zaženi", Act::Download));
                    } else {
                        say(ui, Fault::Unsigned.text());
                        if let Some(e) = &self.link_failed {
                            theme::notice(ui, Tone::Error, e);
                            ui.add(egui::Label::new(RELEASES_URL).selectable(true).wrap());
                        }
                        buttons.push(("Odpri spletno stran", Act::Page));
                    }
                    buttons.push(("Pozneje", Act::Close));
                }
                (Phase::Idle, None) => match self.outcome {
                    Some(Outcome::Failed(fault)) => {
                        theme::notice(ui, Tone::Error, fault.text());
                        buttons.extend([("Poskusi še enkrat", Act::Check), ("Zapri", Act::Close)]);
                    }
                    Some(_) => {
                        theme::notice(ui, Tone::Good, LATEST);
                        buttons.push(("Zapri", Act::Close));
                    }
                    None => {
                        waiting(ui);
                        buttons.push(("Zapri", Act::Close));
                    }
                },
            }
            ui.add_space(8.0);
            theme::actions(ui, |ui| {
                for (i, (text, this)) in buttons.into_iter().enumerate() {
                    let button = if i == 0 && this != Act::Cancel { theme::primary_button(text) } else { theme::button(text) };
                    if ui.add(button).clicked() {
                        act = Some(this);
                    }
                }
            });
        });
        match act {
            Some(Act::Close) => stays = false,
            Some(Act::Download) => self.start_download(ctx),
            Some(Act::Restart) => self.go = true,
            Some(Act::Check) => self.ask(ctx),
            Some(Act::Page) => self.link_failed = safety::open_link(RELEASES_URL).err(),
            Some(Act::Cancel) => {
                if let Phase::Loading(d) = &self.phase {
                    d.cancel.store(true, Ordering::Relaxed);
                }
                self.go = false;
                // nit se ustavi ob naslednjem koščku in pobriše svojo datoteko
                self.phase = Phase::Idle;
            }
            Some(Act::Folder) => {
                if let Phase::Saved(path) | Phase::SavedPackage(path, _) = &self.phase {
                    // pot je že napisana v oknu
                    let _ = path.parent().map(safety::open_folder);
                }
            }
            // med prenosom klik ob oknu ne sme skriti okna: program bi se znova zagnal brez opozorila
            None if closed && !matches!(self.phase, Phase::Loading(_) | Phase::Installing(..)) => stays = false,
            None => {}
        }
        stays
    }

    /// Razdelek v oknu »O programu«.
    pub fn section(&mut self, ui: &mut egui::Ui, cfg: &mut Config) {
        if self.engine.is_none() {
            if msstore::STORE {
                ui.add_space(6.0);
                say(ui, msstore::UPDATES_NOTE);
            }
            return;
        }
        theme::section_header(ui, "Nove različice");
        ui.checkbox(&mut cfg.updates.auto, "Samodejno preveri nove različice")
            .on_hover_text("Program ob zagonu, največ enkrat na dan, vpraša GitHub, ali je izšla nova različica. O tebi in nalepkah ne pošlje ničesar.");
        ui.add_space(2.0);
        let busy = self.checking.is_some() && self.asked;
        if ui.add_enabled(!busy, theme::button("Preveri zdaj")).clicked() {
            let ctx = ui.ctx().clone();
            self.ask(&ctx);
        }
        if busy {
            waiting(ui);
        }
        match self.outcome {
            Some(Outcome::Latest) => {
                theme::notice(ui, Tone::Good, LATEST);
            }
            Some(Outcome::Failed(fault)) => {
                theme::notice(ui, Tone::Error, fault.text());
            }
            Some(Outcome::Newer(version)) => {
                theme::notice(ui, Tone::Info, &format!("Na voljo je različica {version}."));
                self.show |= ui.add(theme::button("Kaj je novega?")).clicked();
            }
            None => {}
        }
    }
}

const LATEST: &str = "Imaš najnovejšo različico.";
const PASSWORD: &str = "Za namestitev bo sistem vprašal za geslo.";

/// Gumbi v oknu z novo različico.
#[derive(Clone, Copy, PartialEq)]
enum Act {
    Close,
    Check,
    Download,
    Cancel,
    Restart,
    Page,
    Folder,
}

fn say(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(text).wrap());
}

fn waiting(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label("Preverjam ...");
    });
}

/// Opis novosti: nezaupljivo golo besedilo, zato samo napis (brez povezav in oznak).
fn news(ui: &mut egui::Ui, notes: &str) {
    if notes.is_empty() {
        return;
    }
    theme::field_label(ui, "Kaj je novega");
    let height = (ui.ctx().screen_rect().height() - 420.0).clamp(120.0, 360.0);
    theme::dialog_scroll(ui, height, |ui| {
        ui.add(egui::Label::new(RichText::new(notes)).wrap());
    });
}

/// Enkratno obvestilo po posodobitvi. `false`, ko se zapre.
pub fn updated(ctx: &egui::Context, notes: &str) -> bool {
    let mut ok = false;
    let closed = theme::modal(ctx, "posodobljeno", "Program je posodobljen", WIDTH, |ui| {
        say(ui, &format!("Program je posodobljen na različico {}.", env!("CARGO_PKG_VERSION")));
        news(ui, notes);
        ui.add_space(8.0);
        theme::actions(ui, |ui| ok = ui.add(theme::primary_button("V redu")).clicked());
    });
    !(ok || closed)
}
