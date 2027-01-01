//! Sličice dizajnov. Rišejo se v ozadju, zato okno med drsenjem nikoli ne čaka nanje; vsaka vsebina
//! se izriše enkrat, najdlje neuporabljene se zavržejo.
use crate::model::Fields;
use crate::output;
use crate::render::Rendered;
use crate::template::Template;
use eframe::egui;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};

const CAPACITY: usize = 1024;
/// Največ pomnilnika za teksture ene zaloge (bajti RGBA).
const BUDGET: usize = 128 << 20;
/// Daljša stranica sličice v pikah.
const THUMB_PX: f64 = 360.0;
/// Sekunde, v katerih se pravkar narisana sličica pojavi.
const FADE: f64 = 0.12;
/// Največ niti za risanje; ena nit procesorja vedno ostane oknu.
const WORKERS: usize = 4;
/// Zapomnjeni ključi vsebin; več kot toliko mest pomeni, da so stara že odveč.
const KEYS: usize = 4096;

/// Izris dizajna, ki sme teči v drugi niti.
pub type Work = Box<dyn FnOnce() -> Rendered + Send>;

/// Narisana sličica in njena prekrivnost (manj kot 1, dokler se pojavlja).
pub struct Shown {
    pub texture: egui::TextureHandle,
    pub opacity: f32,
}

impl Shown {
    pub fn tint(&self) -> egui::Color32 {
        egui::Color32::WHITE.gamma_multiply(self.opacity)
    }
}

struct Flags {
    /// sličica je na zaslonu; take so na vrsti pred tistimi tik ob njem
    urgent: AtomicBool,
    /// nihče je več ne čaka
    dropped: AtomicBool,
}

/// (ključ, rod zaloge, slika)
type Done = (String, u64, egui::ColorImage);

struct Job {
    key: String,
    epoch: u64,
    seq: u64,
    flags: Arc<Flags>,
    size: (f64, f64),
    work: Work,
    done: Sender<Done>,
    ctx: egui::Context,
}

/// Naročila vseh zalog; rišejo jih iste niti.
struct Pool {
    queue: Mutex<Vec<Job>>,
    wake: Condvar,
}

static POOL: Pool = Pool { queue: Mutex::new(Vec::new()), wake: Condvar::new() };

/// Število niti, ki rišejo; zaženejo se ob prvem naročilu. 0: sistem ni dal nobene.
fn workers() -> usize {
    static STARTED: OnceLock<usize> = OnceLock::new();
    *STARTED.get_or_init(|| {
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
        let wanted = cores.saturating_sub(1).clamp(1, WORKERS);
        (0..wanted).filter(|_| std::thread::Builder::new().name("slicice".into()).spawn(draw_jobs).is_ok()).count()
    })
}

fn draw_jobs() {
    loop {
        let job = {
            let mut queue = POOL.queue.lock().unwrap_or_else(PoisonError::into_inner);
            loop {
                queue.retain(|j| !j.flags.dropped.load(Ordering::Relaxed));
                // najprej vidne, med njimi nazadnje naročene: po hitrem drsenju so te pod miško
                let next = queue.iter().enumerate().max_by_key(|(_, j)| (j.flags.urgent.load(Ordering::Relaxed), j.seq)).map(|(i, _)| i);
                match next {
                    Some(i) => break queue.swap_remove(i),
                    None => queue = POOL.wake.wait(queue).unwrap_or_else(PoisonError::into_inner),
                }
            }
        };
        let Job { key, epoch, size, work, done, ctx, .. } = job;
        // napaka v enem dizajnu ne sme ustaviti niti: sličica ostane prazna
        let image = catch_unwind(AssertUnwindSafe(|| draw(&work(), size))).unwrap_or_else(|_| blank());
        if done.send((key, epoch, image)).is_ok() {
            ctx.request_repaint();
        }
    }
}

fn blank() -> egui::ColorImage {
    egui::ColorImage::new([1, 1], egui::Color32::TRANSPARENT)
}

/// Dizajn, obrezan po liniji reza, v okvirju `size` pik. Če izris ne uspe, je sličica prazna.
fn draw(r: &Rendered, size: (f64, f64)) -> egui::ColorImage {
    let per_mm = (size.0 / r.w.max(1.0)).min(size.1 / r.h.max(1.0));
    match output::rasterize(&r.preview_svg(true), per_mm, false) {
        Ok(pm) => egui::ColorImage::from_rgba_premultiplied([pm.width() as usize, pm.height() as usize], pm.data()),
        Err(_) => blank(),
    }
}

struct Ready {
    texture: egui::TextureHandle,
    /// zadnja uporaba
    used: u64,
    /// prehod izrisa okna ob zadnji uporabi
    seen: u64,
    /// čas, ko je bila narisana
    since: f64,
    bytes: usize,
}

enum Slot {
    /// naročena; `seen` je prehod okna, v katerem jo je zadnjič kdo hotel
    Wanted { flags: Arc<Flags>, seen: u64 },
    Ready(Ready),
}

pub struct Thumbs {
    map: HashMap<String, Slot>,
    /// mesto na zaslonu -> vsebina in njen ključ, da se ključ ne računa ob vsakem prehodu
    keys: HashMap<String, (Template, Fields, String)>,
    tick: u64,
    /// zadnji prehod izrisa okna in čas v njem
    pass: u64,
    now: f64,
    /// ob spremembi velikosti se poveča; slike starega rodu se zavržejo
    epoch: u64,
    ready: usize,
    bytes: usize,
    capacity: usize,
    size: (f64, f64),
    done: (Sender<Done>, Receiver<Done>),
}

impl Default for Thumbs {
    fn default() -> Self {
        Thumbs::new()
    }
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        self.forget();
    }
}

impl Thumbs {
    pub fn new() -> Thumbs {
        Thumbs::with_size(CAPACITY, THUMB_PX)
    }

    /// Običajno največ `capacity` tekstur z daljšo stranico `px` pik.
    pub fn with_size(capacity: usize, px: f64) -> Thumbs {
        Thumbs {
            map: HashMap::new(),
            keys: HashMap::new(),
            tick: 0,
            pass: 0,
            now: 0.0,
            epoch: 0,
            ready: 0,
            bytes: 0,
            capacity: capacity.max(1),
            size: (px, px),
            done: channel(),
        }
    }

    /// Okvir sličic v pikah zaslona. Ob spremembi se vse narišejo znova, zato naj bo odvisen le od
    /// povečave zaslona, ne od velikosti okna.
    pub fn fit(&mut self, width: f64, height: f64) {
        let size = (width.round().max(1.0), height.round().max(1.0));
        if size != self.size {
            self.size = size;
            self.forget();
        }
    }

    /// Zavrže vse sličice in prekliče naročene.
    fn forget(&mut self) {
        for slot in self.map.values() {
            if let Slot::Wanted { flags, .. } = slot {
                flags.dropped.store(true, Ordering::Relaxed);
            }
        }
        self.map.clear();
        (self.ready, self.bytes) = (0, 0);
        self.epoch += 1;
    }

    /// Ključ vsebine: enak, dokler se ne spremeni dizajn ali vsebina.
    pub fn key(t: &Template, fields: &Fields) -> String {
        let mut h = DefaultHasher::new();
        t.to_toml().hash(&mut h);
        format!("{fields:?}").hash(&mut h);
        format!("{:016x}", h.finish())
    }

    /// Kot [`Thumbs::key`], a se za isto mesto (`place`) izračuna le, ko se dizajn ali vsebina
    /// spremenita. Primerjava je veliko cenejša od zapisa dizajna, ki ga ključ potrebuje.
    pub fn key_at(&mut self, place: &str, t: &Template, fields: &Fields) -> String {
        if let Some((_, _, key)) = self.keys.get(place).filter(|(old_t, old_f, _)| old_t == t && old_f == fields) {
            return key.clone();
        }
        if self.keys.len() >= KEYS {
            self.keys.clear();
        }
        let key = Thumbs::key(t, fields);
        self.keys.insert(place.to_string(), (t.clone(), fields.clone(), key.clone()));
        key
    }

    /// Koliko naročenih sličic še ni narisanih.
    pub fn pending(&self) -> usize {
        self.map.len() - self.ready
    }

    /// Začetek dela v prehodu okna: sprejme narisane slike in prekliče tiste, ki jih nihče več ne čaka.
    fn begin(&mut self, ctx: &egui::Context) {
        self.tick += 1;
        self.now = ctx.input(|i| i.time);
        let drawn: Vec<Done> = self.done.1.try_iter().collect();
        for (key, epoch, image) in drawn {
            if epoch != self.epoch {
                continue;
            }
            // preklicana, a vseeno narisana: delo je opravljeno, zato ostane v zalogi
            let seen = match self.map.get(&key) {
                Some(Slot::Wanted { seen, .. }) => *seen,
                Some(Slot::Ready(_)) => continue,
                None => 0,
            };
            let _ = self.store(ctx, key, image, seen, self.now);
        }
        let pass = ctx.cumulative_pass_nr();
        if pass != self.pass {
            self.pass = pass;
            // kar je med drsenjem že odšlo z zaslona, ne sme zadrževati tistega, kar je na njem
            self.map.retain(|_, slot| match slot {
                Slot::Wanted { flags, seen } if *seen + 1 < pass => {
                    flags.dropped.store(true, Ordering::Relaxed);
                    false
                }
                _ => true,
            });
        }
    }

    fn store(&mut self, ctx: &egui::Context, key: String, image: egui::ColorImage, seen: u64, since: f64) -> egui::TextureHandle {
        let bytes = image.pixels.len() * 4;
        let texture = ctx.load_texture(format!("slicica-{key}"), image, egui::TextureOptions::LINEAR);
        // Kar je na zaslonu zdaj ali je bilo v prejšnjem prehodu, ostane: seznam, daljši od zaloge,
        // bi sicer vsakič znova izrisal vse sličice.
        while self.ready >= self.capacity || self.bytes + bytes > BUDGET {
            let old = self.map.iter().filter_map(|(k, slot)| match slot {
                Slot::Ready(r) if r.seen + 1 < self.pass => Some((k, r.used)),
                _ => None,
            });
            let Some(oldest) = old.min_by_key(|(_, used)| *used).map(|(k, _)| k.clone()) else { break };
            self.remove(&oldest);
        }
        self.remove(&key);
        self.map.insert(key, Slot::Ready(Ready { texture: texture.clone(), used: self.tick, seen, since, bytes }));
        self.ready += 1;
        self.bytes += bytes;
        texture
    }

    fn remove(&mut self, key: &str) {
        match self.map.remove(key) {
            Some(Slot::Ready(r)) => {
                self.ready -= 1;
                self.bytes -= r.bytes;
            }
            Some(Slot::Wanted { flags, .. }) => flags.dropped.store(true, Ordering::Relaxed),
            None => {}
        }
    }

    /// Že narisana sličica za ključ.
    fn ready(&mut self, key: &str) -> Option<Shown> {
        let Some(Slot::Ready(r)) = self.map.get_mut(key) else { return None };
        (r.used, r.seen) = (self.tick, self.pass);
        let opacity = ((self.now - r.since) / FADE).clamp(0.0, 1.0) as f32;
        Some(Shown { texture: r.texture.clone(), opacity })
    }

    /// Tekstura za ključ, narisana takoj, v niti okna: samo za eno veliko sliko, nikoli za seznam.
    /// `render` se pokliče le, če je še ni. Sličica je obrezana po liniji reza.
    pub fn get(&mut self, ctx: &egui::Context, key: &str, render: impl FnOnce() -> Rendered) -> egui::TextureHandle {
        self.begin(ctx);
        if let Some(shown) = self.ready(key) {
            return shown.texture;
        }
        let image = draw(&render(), self.size);
        // takoj narisana se ne pojavlja postopoma
        self.store(ctx, key.to_string(), image, self.pass, self.now - FADE)
    }

    /// Sličica za ključ, če je že narisana; sicer se naroči v ozadju in okno se ob njej izriše znova.
    /// `work` se pokliče le ob naročilu. `visible`: kartica je na zaslonu (in ne le tik ob njem), zato
    /// je na vrsti prva.
    pub fn ask(&mut self, ctx: &egui::Context, key: &str, visible: bool, work: impl FnOnce() -> Work) -> Option<Shown> {
        self.begin(ctx);
        if let Some(shown) = self.ready(key) {
            if visible && shown.opacity < 1.0 {
                ctx.request_repaint();
            }
            return Some(shown);
        }
        if let Some(Slot::Wanted { flags, seen }) = self.map.get_mut(key) {
            *seen = self.pass;
            flags.urgent.store(visible, Ordering::Relaxed);
            return None;
        }
        if workers() == 0 {
            // brez niti v ozadju ostane stari način: počasneje, a sličica je
            let image = draw(&work()(), self.size);
            let texture = self.store(ctx, key.to_string(), image, self.pass, self.now - FADE);
            return Some(Shown { texture, opacity: 1.0 });
        }
        let flags = Arc::new(Flags { urgent: AtomicBool::new(visible), dropped: AtomicBool::new(false) });
        let job = Job {
            key: key.to_string(),
            epoch: self.epoch,
            seq: self.tick,
            flags: flags.clone(),
            size: self.size,
            work: work(),
            done: self.done.0.clone(),
            ctx: ctx.clone(),
        };
        POOL.queue.lock().unwrap_or_else(PoisonError::into_inner).push(job);
        POOL.wake.notify_one();
        self.map.insert(key.to_string(), Slot::Wanted { flags, seen: self.pass });
        None
    }
}
