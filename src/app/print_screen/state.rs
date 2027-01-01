//! Logika zaslona za tisk brez okna: pola, mesta, izbira, kalibracija in izhod.
//!
//! Tisk je `cfg.job`: oznaka pole in za vsako mesto nič ali vsebina (dizajn, podatki,
//! svetlost). "Trenutna vsebina" (`cfg.template_id`, `cfg.fields`, ...) je tisto, s čimer se polnijo mesta.
use super::super::session::{Session, Undo};
use super::history::{History, Snapshot};
use crate::app::{filter_sheets, shape_text};
use crate::config::{Config, Record, Store, TemplateEntry};
use crate::data::{log, series};
use crate::print;
use crate::reference;
use crate::model::{english_for, Date, Fields, Product, FRESH, HONEY_TYPES};
use crate::render::{self, Options, Rendered};
use crate::rules::{self, Level};
use crate::shop;
use crate::sheet::PageStyle;
use crate::sheet::{self, builtin_sheets, Calibration, LabelShape, RenderedSlot, SheetDef, SlotContent, MAX_PAGES};
use crate::template::{Shape, Template};
use std::cell::{Cell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

const MAX_FILE_NAME_CHARS: usize = 120;
const MAX_COPIES: u32 = 99;
const MAX_BRIGHTNESS: f64 = 0.30;
/// Največji dodatni zamik v eno smer (mm).
pub const MAX_OFFSET_MM: f64 = 50.0;
/// Oznaka navideznega lista A4 z izrezom po črti.
pub const AUTO_SHEET: &str = "auto";
/// Koliko izrisov, ki jih trenutni tisk ne potrebuje, še obdržimo.
const SPARE_RENDERS: usize = 16;

/// Ključ izrisa: enak, dokler se ne spremeni dizajn, vsebina ali svetlost.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RenderKey(u64);

/// Besedilno polje, ki v seriji narašča.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum SeriesField {
    #[default]
    Lot,
    Quantity,
    Kind,
    Subtitle,
    Country,
    Note,
}

impl SeriesField {
    pub const ALL: [SeriesField; 6] =
        [SeriesField::Lot, SeriesField::Quantity, SeriesField::Kind, SeriesField::Subtitle, SeriesField::Country, SeriesField::Note];

    pub fn label(self) -> &'static str {
        match self {
            SeriesField::Lot => "Lot",
            SeriesField::Quantity => "Neto količina",
            SeriesField::Kind => "Vrsta medu",
            SeriesField::Subtitle => "Angleški podnaslov",
            SeriesField::Country => "Država porekla",
            SeriesField::Note => "Navodilo",
        }
    }

    pub fn get(self, f: &mut Fields) -> &mut String {
        match self {
            SeriesField::Lot => &mut f.lot,
            SeriesField::Quantity => &mut f.quantity,
            SeriesField::Kind => &mut f.kind,
            SeriesField::Subtitle => &mut f.subtitle,
            SeriesField::Country => &mut f.country,
            SeriesField::Note => &mut f.note,
        }
    }
}

/// Serija: `count` nalepk od mesta `start` naprej (šteto po vseh straneh).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Series {
    pub field: SeriesField,
    pub start: usize,
    pub count: usize,
    pub step: u32,
    /// ista vrednost po celi strani, naslednja stran naslednja vrednost
    pub per_page: bool,
}

/// Eno mesto, ki preprečuje tisk, in razlog.
#[derive(Clone, Debug, PartialEq)]
pub struct Blocker {
    pub slot: usize,
    pub reason: String,
}

pub struct AppState {
    pub store: Store,
    pub cfg: Config,
    pub templates: Vec<TemplateEntry>,
    pub sheets: Vec<SheetDef>,
    /// sporočila ob zagonu (pokvarjene nastavitve, predloge ali pole)
    pub startup_messages: Vec<String>,
    /// prikazana stran (od 0); oznake mest so skupne vsem stranem (`stran * mest + mesto`)
    pub page: usize,
    pub(super) history: History,
    /// števec obnov seje, pri katerem je nastala zgodovina
    restores_seen: u32,
    /// izbrana mesta
    pub selected: BTreeSet<usize>,
    /// mesto, katerega vsebino kaže desna plošča in iz katerega se kopira
    pub primary: Option<usize>,
    /// izhod v datoteko uporabi kalibracijo tiskalnika (`false` = mere proizvajalca)
    pub apply_offsets: bool,
    /// ločljivost PNG
    pub png_dpi: u32,
    /// seznam pol se je spremenil in ga mora dobiti tudi seja
    sheets_changed: bool,
    /// zadnji izbris za gumb »Razveljavi«
    deleted: Option<Undo>,
    /// kar je zapisano na disku
    saved: Config,
    /// vrsta medu, za katero je podnaslov popravljen ročno
    subtitle_edited_for: Option<String>,
    /// začetek obsega pri Shift-kliku
    anchor: Option<usize>,
    /// dizajn, za katerega je bila nazadnje izbrana pola
    last_design: String,
    /// dizajn zadnje zapolnitve v preprostem načinu
    simple_design: String,
    /// polo je nazadnje urejal napredni način
    from_advanced: bool,
    cache: RefCell<HashMap<RenderKey, Rc<Rendered>>>,
    revisions: RefCell<HashMap<String, u64>>,
    renders: Cell<usize>,
}

fn norm(s: &str) -> String {
    s.trim().to_lowercase()
}

fn edited_marker(f: &Fields) -> Option<String> {
    let auto = english_for(&f.kind).unwrap_or("");
    let s = f.subtitle.trim();
    (!s.is_empty() && s != auto).then(|| norm(&f.kind))
}

/// Vrsta medu s pripadajočim podnaslovom; ročno popravljen podnaslov (`keep`) ostane.
fn apply_kind(f: &mut Fields, kind: &str, keep: bool) -> bool {
    f.kind = kind.to_string();
    if keep {
        return false;
    }
    if let Some(en) = english_for(kind) {
        f.subtitle = en.to_string();
        return true;
    }
    if HONEY_TYPES.iter().any(|(_, en)| *en == f.subtitle.trim()) {
        // samodejni podnaslov druge vrste medu ne sme ostati na nalepki
        f.subtitle.clear();
    }
    false
}

/// Sprememba vrste medu na enem mestu.
pub fn set_kind(f: &mut Fields, kind: &str) {
    if !f.product.is_honey() {
        // svež cvetni prah sodi v hladilnik, zato se navodilo doda samo
        f.cold = f.product == Product::Pollen && norm(kind) == FRESH;
        f.kind = kind.to_string();
        return;
    }
    let hand_edited = edited_marker(f).is_some_and(|k| k == norm(kind));
    apply_kind(f, kind, hand_edited);
}

fn packer(f: &Fields) -> [&str; 4] {
    [&f.packer_label, &f.packer_name, &f.packer_address, &f.packer_phone]
}

fn set_packer(to: &mut Fields, from: &Fields) {
    to.packer_label.clone_from(&from.packer_label);
    to.packer_name.clone_from(&from.packer_name);
    to.packer_address.clone_from(&from.packer_address);
    to.packer_phone.clone_from(&from.packer_phone);
    to.packer_number.clone_from(&from.packer_number);
    to.packer_logo.clone_from(&from.packer_logo);
    to.profile.clone_from(&from.profile);
}

/// Vsebina iz knjižnice na obstoječih podatkih: pride z lotom, ki je shranjen v njej; prazen lot ali
/// prazen polnilec v knjižnici ne izbriše sedanjega.
fn merged(current: &Fields, record: &Fields) -> Fields {
    let mut f = record.clone();
    if f.lot.trim().is_empty() {
        f.lot.clone_from(&current.lot);
    }
    if f.packer_name.trim().is_empty() {
        set_packer(&mut f, current);
    }
    f
}

/// "1, 2, 3 in 4"
fn list_numbers(slots: &[usize]) -> String {
    let n: Vec<String> = slots.iter().map(|i| (i + 1).to_string()).collect();
    match n.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} in {last}", rest.join(", ")),
        _ => n.join(""),
    }
}

impl AppState {
    pub fn new(store: Store) -> AppState {
        let (cfg, broken) = store.load_report();
        let mut startup_messages: Vec<String> = broken.into_iter().collect();
        startup_messages.extend(store.template_errors());
        startup_messages.extend(store.sheet_errors());
        startup_messages.extend(store.load_fonts());
        let templates = store.templates();
        let sheets = store.sheets();
        let mut state = AppState::build(store, cfg, templates, sheets);
        state.startup_messages = startup_messages;
        state.sync();
        state.saved = state.cfg.clone();
        state.commit();
        state
    }

    fn build(store: Store, cfg: Config, templates: Vec<TemplateEntry>, sheets: Vec<SheetDef>) -> AppState {
        AppState {
            store,
            subtitle_edited_for: edited_marker(&cfg.fields),
            saved: cfg.clone(),
            cfg,
            templates,
            sheets,
            startup_messages: Vec::new(),
            page: 0,
            history: History::default(),
            restores_seen: 0,
            selected: BTreeSet::new(),
            primary: None,
            apply_offsets: true,
            png_dpi: 300,
            sheets_changed: false,
            deleted: None,
            anchor: None,
            last_design: String::new(),
            simple_design: String::new(),
            from_advanced: false,
            cache: RefCell::new(HashMap::new()),
            revisions: RefCell::new(HashMap::new()),
            renders: Cell::new(0),
        }
    }

    /// Stanje za zaslon tiska: brez ponovnega branja z diska.
    pub(super) fn for_session(s: &Session) -> AppState {
        AppState::build(s.store.clone(), s.cfg.clone(), s.designs.to_vec(), s.sheets.clone())
    }

    /// Na začetku slike: nastavitve si izposodi iz seje; odprt dizajn velja z neshranjenimi
    /// spremembami.
    pub(super) fn borrow_session(&mut self, s: &mut Session) {
        std::mem::swap(&mut self.cfg, &mut s.cfg);
        if self.restores_seen != s.restores {
            // po obnovi iz kopije stara zgodovina ne sme vrniti prejšnjih mest
            self.restores_seen = s.restores;
            self.history = History::default();
            self.simple_design.clear();
            self.page = 0;
            self.selected.clear();
        }
        let open = s.current.as_ref();
        let wanted = |d: &TemplateEntry| match open {
            Some(c) if c.id == d.id => c.template.clone(),
            _ => d.template.clone(),
        };
        let same = self.templates.len() == s.designs.len()
            && self.templates.iter().zip(s.designs.iter()).all(|(mine, d)| {
                let template: &Template = match open {
                    Some(c) if c.id == d.id => &c.template,
                    _ => &d.template,
                };
                mine.id == d.id && mine.name == d.name && mine.template == *template
            });
        if !same {
            self.set_templates(s.designs.iter().map(|d| TemplateEntry { template: wanted(d), ..d.clone() }).collect());
        }
        if self.sheets != s.sheets {
            self.sheets.clone_from(&s.sheets);
        }
        self.sync();
    }

    /// Na koncu slike: nastavitve vrne seji.
    pub(super) fn return_session(&mut self, s: &mut Session) {
        std::mem::swap(&mut self.cfg, &mut s.cfg);
        if std::mem::take(&mut self.sheets_changed) {
            s.sheets.clone_from(&self.sheets);
        }
        if let Some(undo) = self.deleted.take() {
            s.toast = Some(match &undo {
                Undo::Sheet(sheet) => format!("Pola »{}« je izbrisana.", sheet.name),
                Undo::Record { record, .. } => format!("Vsebina »{}« je izbrisana.", record.name),
                Undo::Job { .. } => "Na poli je zdaj izbrana nalepka.".into(),
                _ => "Izbrisano.".into(),
            });
            s.undo = Some(undo);
        }
    }

    fn set_templates(&mut self, templates: Vec<TemplateEntry>) {
        self.templates = templates;
        self.revisions.borrow_mut().clear();
    }

    pub fn reload_templates(&mut self) {
        let templates = self.store.templates();
        self.set_templates(templates);
        self.sync();
    }

    /// Uskladi izbrani dizajn, polo in število mest (tudi po nesmiselnih shranjenih vrednostih).
    pub fn sync(&mut self) {
        self.cfg.sync_profiles();
        if !self.templates.iter().any(|t| t.id == self.cfg.template_id) {
            if let Some(t) = self.templates.first() {
                self.cfg.template_id = t.id.clone();
            }
        }
        if self.cfg.job.sheet_id.is_empty() {
            self.cfg.job.sheet_id = self.cfg.sheet_id.clone();
        }
        let known = self.cfg.job.sheet_id == AUTO_SHEET || self.sheets.iter().any(|s| s.id == self.cfg.job.sheet_id);
        if !known {
            self.cfg.job.sheet_id = self.best_sheet_id();
        }
        if self.filled_count() == 0 && self.last_design != self.cfg.template_id {
            if self.wrong_sheet(&self.template().template) {
                self.cfg.job.sheet_id = self.best_sheet_id();
            }
        }
        self.last_design = self.cfg.template_id.clone();
        self.refit();
        self.cfg.sheet_id = self.cfg.job.sheet_id.clone();
    }

    /// Ali naj ob izbiri dizajna program zamenja polo: dizajn nanjo ne gre ali pa je narejen za drugo
    /// znano polo enake velikosti. Uporabnikova pola prave velikosti ostane.
    fn wrong_sheet(&self, t: &Template) -> bool {
        let sheet = self.sheet();
        let better = || !sheet.made_for(t) && !self.is_user_sheet(&sheet.id) && self.sheets.iter().any(|s| s.made_for(t));
        !sheet.accepts(t) || better()
    }

    /// Pola, na katero gre največ zapolnjenih mest (ob praznem tisku: trenutni dizajn).
    fn best_sheet_id(&self) -> String {
        let mut designs: Vec<&Template> = self
            .cfg
            .job
            .slots
            .iter()
            .flatten()
            .filter_map(|c| self.design(&c.design_id))
            .map(|d| &d.template)
            .collect();
        if designs.is_empty() {
            designs.push(&self.template().template);
        }
        let score = |s: &SheetDef| designs.iter().filter(|t| s.accepts(t)).count().min(s.capacity());
        let own = self.sheets.iter().filter(|s| designs.iter().any(|t| s.made_for(t)));
        let preferred = self.sheets.iter().filter(|s| s.id == self.cfg.sheet_id);
        let mut best: Option<(&SheetDef, usize)> = None;
        for s in own.chain(preferred).chain(&self.sheets) {
            let n = score(s);
            if n > 0 && best.map_or(true, |(_, b)| n > b) {
                best = Some((s, n));
            }
        }
        best.map_or_else(|| AUTO_SHEET.to_string(), |(s, _)| s.id.clone())
    }

    /// Število mest naj ustreza poli; strani ostanejo. Vsebine z mest, ki jih ni več, gredo na
    /// prazna mesta; vrne, koliko jih ni šlo nikamor.
    fn refit(&mut self) -> usize {
        let capacity = self.capacity();
        let job = &mut self.cfg.job;
        let old = match job.per_page {
            0 => job.slots.len().max(1),
            n => n,
        };
        let pages = job.slots.len().div_ceil(old).clamp(1, MAX_PAGES);
        let mut slots = vec![None; pages * capacity];
        let mut extra = Vec::new();
        for (i, content) in std::mem::take(&mut job.slots).into_iter().enumerate() {
            let (page, at) = (i / old, i % old);
            if page < pages && at < capacity {
                slots[page * capacity + at] = content;
            } else {
                extra.extend(content);
            }
        }
        let mut extra = extra.into_iter();
        for slot in slots.iter_mut().filter(|s| s.is_none()) {
            *slot = extra.next();
        }
        job.slots = slots;
        job.per_page = capacity;
        let total = pages * capacity;
        self.page = self.page.min(pages - 1);
        self.selected.retain(|i| *i < total);
        self.primary = self.primary.filter(|i| *i < total);
        self.anchor = self.anchor.filter(|i| *i < total);
        extra.count()
    }

    // ---------- strani ----------

    pub fn pages(&self) -> usize {
        (self.cfg.job.slots.len() / self.capacity()).max(1)
    }

    /// Mesta prikazane strani.
    pub fn page_range(&self) -> std::ops::Range<usize> {
        self.range_of(self.page)
    }

    fn range_of(&self, page: usize) -> std::ops::Range<usize> {
        let capacity = self.capacity();
        let len = self.cfg.job.slots.len();
        (page * capacity).min(len)..((page + 1) * capacity).min(len)
    }

    pub fn set_page(&mut self, page: usize) {
        let page = page.min(self.pages() - 1);
        if page != self.page {
            self.page = page;
            self.select_none();
        }
    }

    /// Nova prazna stran na koncu, ki postane prikazana. `false`, če je strani že preveč.
    pub fn add_page(&mut self) -> bool {
        self.refit();
        if self.pages() >= MAX_PAGES {
            return false;
        }
        let len = self.cfg.job.slots.len() + self.capacity();
        self.cfg.job.slots.resize(len, None);
        self.set_page(self.pages() - 1);
        true
    }

    /// Kopija prikazane strani takoj za njo.
    pub fn duplicate_page(&mut self) -> bool {
        self.refit();
        if self.pages() >= MAX_PAGES {
            return false;
        }
        let range = self.page_range();
        let copy = self.cfg.job.slots[range.clone()].to_vec();
        self.cfg.job.slots.splice(range.end..range.end, copy);
        self.set_page(self.page + 1);
        true
    }

    /// Izbriše prikazano stran; edina stran se samo izprazni.
    pub fn delete_page(&mut self) {
        self.refit();
        if self.pages() > 1 {
            let range = self.page_range();
            self.cfg.job.slots.drain(range);
            self.page = self.page.min(self.pages() - 1);
        } else {
            self.cfg.job.slots.iter_mut().for_each(|s| *s = None);
        }
        self.select_none();
    }

    /// Doda strani, da obstaja mesto `slot`. `false`, če je čez največje število strani.
    fn grow_to(&mut self, slot: usize) -> bool {
        let capacity = self.capacity();
        let pages = slot / capacity + 1;
        if pages > MAX_PAGES {
            return false;
        }
        if self.cfg.job.slots.len() < pages * capacity {
            self.cfg.job.slots.resize(pages * capacity, None);
        }
        true
    }

    /// Da vsebine na prazna mesta od prikazane strani naprej; ko strani zmanjka, doda nove.
    /// Vsaka vsebina gre na toliko mest, kot pove število. Vrne (postavljenih, zahtevanih).
    pub fn place(&mut self, items: &[(SlotContent, usize)]) -> (usize, usize) {
        self.place_after(0, items)
    }

    /// Kot `place`, a prvih `skip` mest prikazane strani pusti takih, kot so (že porabljene nalepke).
    pub fn place_after(&mut self, skip: usize, items: &[(SlotContent, usize)]) -> (usize, usize) {
        self.refit();
        let wanted = items.iter().map(|(_, n)| n).sum();
        let mut at = self.page_range().start + skip.min(self.capacity() - 1);
        let mut placed = 0;
        for (content, n) in items {
            for _ in 0..*n {
                while self.cfg.job.slots.get(at).is_some_and(Option::is_some) {
                    at += 1;
                }
                if !self.grow_to(at) {
                    return (placed, wanted);
                }
                self.cfg.job.slots[at] = Some(content.clone());
                placed += 1;
            }
        }
        (placed, wanted)
    }

    /// Zapolni serijo; vrne, koliko nalepk je postavljenih. Obstoječa vsebina na teh mestih se zamenja.
    pub fn fill_series(&mut self, content: SlotContent, series: Series) -> Result<usize, String> {
        self.refit();
        let mut base = content.clone();
        let text = series.field.get(&mut base.fields).clone();
        if series::increment(&text, 0).is_none() {
            return Err(format!("V polju »{}« ni številke, ki bi lahko naraščala.", series.field.label()));
        }
        let capacity = self.capacity();
        let mut placed = 0;
        for k in 0..series.count.min(capacity * MAX_PAGES) {
            let slot = series.start.saturating_add(k);
            if !self.grow_to(slot) {
                break;
            }
            let n = if series.per_page { slot / capacity - series.start / capacity } else { k };
            let mut c = content.clone();
            let delta = (n as u64).saturating_mul(u64::from(series.step));
            *series.field.get(&mut c.fields) = series::increment(&text, delta).ok_or("Številka v seriji je prevelika.")?;
            self.cfg.job.slots[slot] = Some(c);
            placed += 1;
        }
        Ok(placed)
    }

    // ---------- preprosti način ----------

    /// Ali so na poli različne vsebine.
    pub fn is_mixed(&self) -> bool {
        let mut filled = self.cfg.job.slots.iter().flatten();
        filled.next().is_some_and(|first| filled.any(|c| c != first))
    }

    /// Zaslon je v naprednem načinu: kar je na poli, je sestavil uporabnik.
    pub fn in_advanced(&mut self) {
        self.from_advanced = true;
    }

    /// Enkrat na sliko v preprostem načinu: na poli je vedno izbrana nalepka. `true`, če so na njej
    /// različne nalepke od prej: takrat pola ostane in odloči uporabnik (`replace_leftover`).
    #[must_use]
    pub fn simple_step(&mut self) -> bool {
        // izbiranje mest je samo v naprednem načinu
        self.select_none();
        if self.is_mixed() {
            return true;
        }
        self.fill_chosen();
        false
    }

    /// Polo z različnimi nalepkami zamenja z izbrano; zamenjavo je mogoče razveljaviti.
    pub fn replace_leftover(&mut self) {
        self.commit();
        self.from_advanced = true;
        self.fill_chosen();
        self.commit();
    }

    fn fill_chosen(&mut self) {
        let before = std::mem::take(&mut self.from_advanced).then(|| (self.cfg.job.clone(), self.cfg.copies));
        if before.is_some() && !self.sheet().accepts(&self.template().template) {
            // pola je ostala od dizajna iz naprednega načina
            self.simple_design.clear();
        }
        self.fill_simple();
        if let Some((job, copies)) = before.filter(|(job, _)| job.slots.iter().any(Option::is_some) && job.slots != self.cfg.job.slots) {
            self.deleted = Some(Undo::Job { job: Box::new(job), copies });
        }
    }

    /// Največ nalepk, ki jih je mogoče zahtevati naenkrat.
    pub fn max_labels(&self) -> usize {
        self.capacity() * MAX_PAGES - self.cfg.start_slot.min(self.capacity() - 1)
    }

    /// Polo zapolni s trenutno vsebino od mesta `cfg.start_slot` naprej: `cfg.count` nalepk ali
    /// (0) do konca pole. Ob novem dizajnu izbere polo, na katero sodi.
    pub fn fill_simple(&mut self) {
        let content = self.current_content();
        let changed = self.simple_design != content.design_id;
        let auto = self.cfg.job.sheet_id == AUTO_SHEET;
        if (changed && self.wrong_sheet(&self.template().template)) || (auto && self.cfg.job.slots.iter().flatten().next() != Some(&content)) {
            // mreža navadnega lista je odvisna od vsebine, zato najprej samo ena nalepka
            self.cfg.job.slots = vec![Some(content.clone())];
            self.cfg.job.per_page = 0;
            if self.wrong_sheet(&self.template().template) {
                self.cfg.job.sheet_id = self.best_sheet_id();
            }
        }
        self.simple_design = content.design_id.clone();
        let capacity = self.capacity();
        let start = self.cfg.start_slot.min(capacity - 1);
        let count = match self.cfg.count {
            0 => capacity - start,
            n => n.min(self.max_labels()),
        };
        let mut slots = vec![None; (start + count).div_ceil(capacity) * capacity];
        slots[start..start + count].fill(Some(content));
        if slots != self.cfg.job.slots {
            self.cfg.job.slots = slots;
        }
        self.cfg.job.per_page = capacity;
        self.cfg.sheet_id = self.cfg.job.sheet_id.clone();
        self.cfg.copies = 1;
        self.page = self.page.min(self.pages() - 1);
        self.select_none();
    }

    /// Ali na izbrani tiskalnik še ni bila poslana nobena stran.
    pub fn first_print(&self) -> bool {
        !self.cfg.printers.get(&self.cfg.printer).is_some_and(|p| p.tested)
    }

    pub fn mark_printed(&mut self, printer: &str) {
        self.cfg.printers.entry(printer.to_string()).or_default().tested = true;
    }

    // ---------- razveljavitev ----------

    fn snapshot(&self) -> Snapshot {
        Snapshot::take(&self.cfg, self.page)
    }

    /// Zapomni si stanje, če se je od zadnjič spremenilo (vsebina mest, pola, kalibracija).
    pub fn commit(&mut self) {
        let now = self.snapshot();
        self.history.record(now);
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo(&self.snapshot())
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo(&self.snapshot())
    }

    pub fn undo(&mut self) {
        self.commit();
        if let Some(s) = self.history.undo() {
            self.restore(s);
        }
    }

    pub fn redo(&mut self) {
        self.commit();
        if let Some(s) = self.history.redo() {
            self.restore(s);
        }
    }

    fn restore(&mut self, s: Snapshot) {
        self.page = s.page;
        s.restore(&mut self.cfg);
        // zgodovina ne sme vrniti starih podatkov čebelarja
        self.cfg.sync_profiles();
        self.selected.clear();
        self.primary = None;
        self.anchor = None;
        self.refit();
    }

    // ---------- dizajni in pole ----------

    pub fn design(&self, id: &str) -> Option<&TemplateEntry> {
        self.templates.iter().find(|t| t.id == id)
    }

    /// Trenutni dizajn.
    pub fn template(&self) -> &TemplateEntry {
        // vgrajene predloge so vedno na seznamu
        self.design(&self.cfg.template_id).unwrap_or(&self.templates[0])
    }

    /// Pola tiska.
    pub fn sheet(&self) -> SheetDef {
        if self.cfg.job.sheet_id == AUTO_SHEET {
            return self.auto_sheet();
        }
        // vgrajene pole so vedno na seznamu
        self.sheets.iter().find(|s| s.id == self.cfg.job.sheet_id).unwrap_or(&self.sheets[0]).clone()
    }

    /// Navaden list za obliko prvega zapolnjenega mesta, sicer trenutnega dizajna.
    pub fn auto_sheet(&self) -> SheetDef {
        let design = self.cfg.job.slots.iter().flatten().find_map(|c| self.design(&c.design_id));
        SheetDef::auto_for(&design.unwrap_or_else(|| self.template()).template.shape)
    }

    /// Izbere polo. Vrne, koliko nalepk ni šlo nanjo.
    pub fn set_sheet(&mut self, id: &str) -> usize {
        if id != AUTO_SHEET && !self.sheets.iter().any(|s| s.id == id) {
            return 0;
        }
        self.cfg.job.sheet_id = id.to_string();
        self.cfg.sheet_id = id.to_string();
        self.refit()
    }

    /// Za izbirnik pole: (pole za trenutni dizajn, vse pole), obe po iskalnem nizu.
    pub fn sheet_choices(&self, query: &str) -> (Vec<SheetDef>, Vec<SheetDef>) {
        let all: Vec<SheetDef> = filter_sheets(&self.sheets, query).into_iter().map(|i| self.sheets[i].clone()).collect();
        let t = &self.template().template;
        let mut fitting: Vec<SheetDef> = all.iter().filter(|s| s.accepts(t)).cloned().collect();
        fitting.sort_by_key(|s| !s.made_for(t));
        (fitting, all)
    }

    pub fn is_user_sheet(&self, id: &str) -> bool {
        id != AUTO_SHEET && !builtin_sheets().iter().any(|s| s.id.eq_ignore_ascii_case(id))
    }

    /// Shrani polo po meri pod novo oznako in jo izbere. Vrne oznako.
    pub fn save_custom_sheet(&mut self, mut sheet: SheetDef) -> Result<String, String> {
        sheet.name = sheet.name.trim().to_string();
        if sheet.name.is_empty() {
            return Err("Vpiši ime pole.".into());
        }
        if sheet.name.chars().count() > 80 {
            return Err("Ime pole je predolgo. Vpiši krajše ime.".into());
        }
        check_grid(&sheet)?;
        let mut n = 1u32;
        while self.sheets.iter().any(|s| s.id == format!("po-meri-{n}")) {
            n += 1;
        }
        sheet.id = format!("po-meri-{n}");
        self.store.save_sheet(&sheet)?;
        self.sheets = self.store.sheets();
        self.sheets_changed = true;
        self.set_sheet(&sheet.id);
        Ok(sheet.id)
    }

    pub fn delete_custom_sheet(&mut self, id: &str) -> Result<(), String> {
        let sheet = self.sheets.iter().find(|s| s.id == id).cloned();
        self.store.delete_sheet(id)?;
        self.deleted = sheet.map(Undo::Sheet);
        self.sheets = self.store.sheets();
        self.sheets_changed = true;
        self.sync();
        Ok(())
    }

    /// Zakaj dizajn ne gre na izbrano polo; `None`, če gre.
    pub fn misfit(&self, design_id: &str) -> Option<String> {
        let Some(design) = self.design(design_id) else {
            return Some("Dizajna ni več.".into());
        };
        let sheet = self.sheet();
        if sheet.accepts(&design.template) {
            return None;
        }
        if sheet.preprinted && design.template.overprint.is_none() {
            return Some("Nalepke na tej poli so že potiskane. Izberi dizajn iz skupine »Predtiskane nalepke« ali drugo polo.".into());
        }
        if design.template.overprint.is_some() && !(sheet.die_cut || sheet.preprinted) {
            return Some("Ta dizajn natisne samo besedilo na kupljeno potiskano polo, navaden list zanj ni primeren. Klikni »Zamenjaj polo...« in jo izberi ali vpiši njene mere (»Pola po meri...«).".into());
        }
        let label = match sheet.label {
            LabelShape::Round { diameter } => Shape::Round { diameter, bleed: 0.0, inner_r: 0.0, open_deg: 0.0, low_r: 0.0 },
            LabelShape::Rect { width, height, corner_r } => Shape::Rect { width, height, corner_r, bleed: 0.0 },
            LabelShape::Ellipse { width, height } => Shape::Ellipse { width, height, bleed: 0.0 },
            LabelShape::Amphora { width } => Shape::Amphora { width, margin: 0.0 },
            LabelShape::Jar { width, height, top_sag, bottom_sag, corner_r, bump_r } => Shape::Jar { width, height, top_sag, bottom_sag, corner_r, bump_r, bleed: 0.0 },
        };
        Some(format!(
            "Dizajn ({}) ne gre na to polo ({}).",
            shape_text(&design.template.shape),
            shape_text(&label)
        ))
    }

    /// Dizajni za knjižnico: najprej tisti, ki grejo na polo, z razlogom pri ostalih.
    pub fn design_list(&self) -> Vec<(String, Option<String>)> {
        let mut list: Vec<(String, Option<String>)> =
            self.templates.iter().map(|t| (t.id.clone(), self.misfit(&t.id))).collect();
        list.sort_by_key(|(_, reason)| reason.is_some());
        list
    }

    // ---------- mesta ----------

    pub fn capacity(&self) -> usize {
        self.sheet().capacity().max(1)
    }

    pub fn slot(&self, i: usize) -> Option<&SlotContent> {
        self.cfg.job.slots.get(i)?.as_ref()
    }

    pub fn filled_slots(&self) -> Vec<usize> {
        (0..self.cfg.job.slots.len()).filter(|i| self.cfg.job.slots[*i].is_some()).collect()
    }

    pub fn filled_count(&self) -> usize {
        self.cfg.job.slots.iter().flatten().count()
    }

    pub fn selected_slots(&self) -> Vec<usize> {
        self.selected.iter().copied().collect()
    }

    fn selected_filled(&self) -> Vec<usize> {
        self.selected.iter().copied().filter(|i| self.slot(*i).is_some()).collect()
    }

    /// Trenutna vsebina: izbrani dizajn in podatki.
    pub fn current_content(&self) -> SlotContent {
        SlotContent {
            design_id: self.cfg.template_id.clone(),
            fields: self.cfg.fields.clone(),
            brightness: self.cfg.brightness,
        }
    }

    /// Zapolni vsa mesta prikazane strani.
    pub fn fill_all(&mut self, content: SlotContent) {
        if self.cfg.job.sheet_id == AUTO_SHEET && self.pages() == 1 {
            // mreža navadnega lista je odvisna od dizajna, zato ga najprej določi nova vsebina
            self.cfg.job.slots = vec![Some(content.clone())];
            self.cfg.job.per_page = 0;
        }
        self.refit();
        for i in self.page_range() {
            self.cfg.job.slots[i] = Some(content.clone());
        }
        self.refit();
    }

    pub fn fill_empty(&mut self, content: SlotContent) {
        self.refit();
        let range = self.page_range();
        for slot in self.cfg.job.slots[range].iter_mut().filter(|s| s.is_none()) {
            *slot = Some(content.clone());
        }
    }

    pub fn set(&mut self, slot: usize, content: SlotContent) {
        if let Some(s) = self.cfg.job.slots.get_mut(slot) {
            *s = Some(content);
            self.refit();
        }
    }

    pub fn clear(&mut self, slots: &[usize]) {
        for &i in slots {
            if let Some(s) = self.cfg.job.slots.get_mut(i) {
                *s = None;
            }
        }
        self.refit();
    }

    pub fn clear_all(&mut self) {
        self.cfg.job.slots.iter_mut().for_each(|s| *s = None);
        self.refit();
    }

    /// Vsebino mesta `from` kopira na mesta `to`. Prazno mesto se ne kopira.
    pub fn copy(&mut self, from: usize, to: &[usize]) {
        let Some(content) = self.slot(from).cloned() else { return };
        for &i in to {
            self.set(i, content.clone());
        }
    }

    /// Od kod kopira "Kopiraj v izbrane": glavno mesto, če je zapolnjeno, sicer prvo zapolnjeno izbrano.
    pub fn copy_source(&self) -> Option<usize> {
        self.primary.filter(|i| self.slot(*i).is_some()).or_else(|| self.selected_filled().first().copied())
    }

    pub fn copy_to_selected(&mut self) {
        if let Some(from) = self.copy_source() {
            let to = self.selected_slots();
            self.copy(from, &to);
        }
    }

    /// Klik na mesto: navaden izbere (prazno mesto še zapolni), Ctrl doda ali odvzame,
    /// Shift izbere obseg od zadnjega klika.
    pub fn click(&mut self, slot: usize, ctrl: bool, shift: bool) {
        if slot >= self.cfg.job.slots.len() {
            return;
        }
        if shift {
            let a = self.anchor.unwrap_or(slot);
            if !ctrl {
                self.selected.clear();
            }
            self.selected.extend(a.min(slot)..=a.max(slot));
            if self.primary.map_or(true, |p| !self.selected.contains(&p)) {
                self.primary = Some(a);
            }
            return;
        }
        self.anchor = Some(slot);
        if ctrl {
            if !self.selected.remove(&slot) {
                self.selected.insert(slot);
                if self.primary.map_or(true, |p| self.slot(p).is_none()) {
                    self.primary = Some(slot);
                }
            } else if self.primary == Some(slot) {
                self.primary = self.selected.iter().next().copied();
            }
            return;
        }
        self.selected = BTreeSet::from([slot]);
        self.primary = Some(slot);
        if self.slot(slot).is_none() && self.misfit(&self.cfg.template_id).is_none() {
            let content = self.current_content();
            self.set(slot, content);
        }
    }

    /// Izbere vsa mesta prikazane strani.
    pub fn select_all(&mut self) {
        let range = self.page_range();
        self.selected = range.clone().collect();
        if self.primary.map_or(true, |p| !range.contains(&p)) {
            self.primary = self.filled_slots().into_iter().find(|i| range.contains(i)).or(Some(range.start));
        }
    }

    pub fn select_none(&mut self) {
        self.selected.clear();
        self.primary = None;
        self.anchor = None;
    }

    pub fn clear_selected(&mut self) {
        let slots = self.selected_slots();
        self.clear(&slots);
    }

    /// Spremeni vsebino na vseh danih zapolnjenih mestih.
    pub fn edit_slots(&mut self, slots: &[usize], change: impl Fn(&mut SlotContent)) {
        for &i in slots {
            if let Some(Some(c)) = self.cfg.job.slots.get_mut(i) {
                change(c);
            }
        }
        self.refit();
    }

    /// Zapolnjenim mestom zamenja dizajn; podatki ostanejo.
    pub fn apply_design_to(&mut self, slots: &[usize], design_id: &str) {
        let Some(t) = self.design(design_id).map(|d| d.template.clone()) else { return };
        let known = self.cfg.clone();
        self.edit_slots(slots, |c| {
            // drug izdelek ima svoje podatke; pri istem ostanejo vsi
            c.fields = known.fields_for(&c.fields, &t);
            c.design_id = design_id.to_string();
        });
    }

    /// Vsebino iz knjižnice da na mesta. Zapolnjena obdržijo dizajn, prazna dobijo trenutni dizajn.
    /// `false`, če vsebine ni.
    pub fn apply_record_to(&mut self, slots: &[usize], name: &str) -> bool {
        let Some(record) = self.cfg.records.iter().find(|r| r.name == name).map(|r| r.fields.clone()) else {
            return false;
        };
        for &i in slots {
            let mut content = self.slot(i).cloned().unwrap_or_else(|| self.current_content());
            content.fields = merged(&content.fields, &record);
            self.set(i, content);
        }
        true
    }

    // ---------- trenutna vsebina in knjižnica ----------

    pub fn set_honey_kind(&mut self, kind: &str) {
        if !self.cfg.fields.product.is_honey() {
            return set_kind(&mut self.cfg.fields, kind);
        }
        let keep = self.subtitle_edited_for.as_deref() == Some(norm(kind).as_str());
        if apply_kind(&mut self.cfg.fields, kind, keep) {
            self.subtitle_edited_for = None;
        }
    }

    /// Ročni popravek angleškega podnaslova.
    pub fn set_subtitle(&mut self, subtitle: &str) {
        self.cfg.fields.subtitle = subtitle.to_string();
        self.subtitle_edited_for = edited_marker(&self.cfg.fields);
    }

    /// Izbere dizajn za nova mesta; z njim pride čebelar, za katerega je narejen.
    pub fn choose_design(&mut self, id: &str) {
        let find = |id: &str| self.templates.iter().find(|t| t.id == id).map(|t| &t.template);
        if let Some(t) = find(id) {
            self.cfg.use_design(id, t, find(&self.cfg.template_id));
        }
    }

    /// Izbere čebelarja za trenutni dizajn in nova mesta. Že zapolnjena mesta obdržijo svojega.
    pub fn choose_profile(&mut self, id: &str) {
        let design = self.cfg.template_id.clone();
        self.cfg.assign_profile(&design, id);
    }

    /// Zapolnjenim mestom zamenja čebelarja v celoti.
    pub fn apply_profile_to(&mut self, slots: &[usize], id: &str) {
        if let Some(p) = self.cfg.profile(id).cloned() {
            self.edit_slots(slots, |c| p.apply(&mut c.fields));
        }
    }

    /// Spremeni trenutno vsebino. Podatki o polnilcu, ki niso od čebelarja s seznama, so skupni:
    /// spremenijo se tudi na mestih, ki so imela prejšnjega polnilca ali nobenega.
    pub fn set_current_fields(&mut self, fields: Fields) {
        let old = std::mem::replace(&mut self.cfg.fields, fields);
        let new = self.cfg.fields.clone();
        if packer(&old) == packer(&new) || !new.profile.is_empty() {
            return;
        }
        for c in self.cfg.job.slots.iter_mut().flatten() {
            if packer(&c.fields) == packer(&old) || c.fields.packer_name.trim().is_empty() {
                set_packer(&mut c.fields, &new);
            }
        }
    }

    /// Gumb "31. 12. čez dve leti".
    pub fn best_before_in_two_years(&mut self) {
        self.cfg.fields.best_before = Date { day: 31, month: 12, year: Date::today().year + 2 };
    }

    /// Vsebino iz knjižnice naredi za trenutno (z njenim lotom). `false`, če je ni.
    pub fn apply_record(&mut self, name: &str) -> bool {
        let Some(record) = self.cfg.records.iter().find(|r| r.name == name) else { return false };
        let fields = merged(&self.cfg.fields, &record.fields);
        self.set_current_fields(fields);
        self.subtitle_edited_for = edited_marker(&self.cfg.fields);
        true
    }

    /// Shrani trenutno vsebino; enako ime zamenja staro.
    pub fn save_record(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Vpiši ime vsebine.".into());
        }
        let record = Record { name: name.to_string(), fields: self.cfg.fields.clone() };
        match self.cfg.records.iter_mut().find(|r| r.name == name) {
            Some(r) => *r = record,
            None => self.cfg.records.push(record),
        }
        Ok(())
    }

    pub fn rename_record(&mut self, old: &str, new: &str) -> Result<(), String> {
        let new = new.trim();
        if new.is_empty() {
            return Err("Vpiši ime vsebine.".into());
        }
        if new != old && self.cfg.records.iter().any(|r| r.name == new) {
            return Err("Vsebina s tem imenom že obstaja.".into());
        }
        let record = self.cfg.records.iter_mut().find(|r| r.name == old).ok_or("Te vsebine ni več.")?;
        record.name = new.to_string();
        Ok(())
    }

    pub fn delete_record(&mut self, name: &str) {
        if let Some(at) = self.cfg.records.iter().position(|r| r.name == name) {
            let record = self.cfg.records.remove(at);
            self.deleted = Some(Undo::Record { at, record });
        }
    }

    // ---------- lot ----------

    /// Oštevilči izbrana zapolnjena mesta (če ni izbranih, vsa zapolnjena) od trenutnega lota naprej,
    /// po vrsti mest. Trenutni lot ostane, kakršen je.
    pub fn number_lots(&mut self) {
        let mut slots = self.selected_filled();
        if slots.is_empty() {
            slots = self.filled_slots();
        }
        let first = self.cfg.fields.lot.clone();
        for (k, i) in slots.into_iter().enumerate() {
            let Some(lot) = series::increment(&first, k as u64) else { return };
            if let Some(Some(c)) = self.cfg.job.slots.get_mut(i) {
                c.fields.lot = lot;
            }
        }
    }

    /// Po uspešnem tisku ali shranjevanju nalepk: uporabljeni lot gre med zadnje in vse takoj na
    /// disk. Lot se ne spremeni. Pri seriji (različni loti na poli) velja vpisani.
    pub fn after_output(&mut self) -> Result<(), String> {
        let mut lots = self.cfg.job.slots.iter().flatten().map(|c| c.fields.lot.as_str());
        let used = match lots.next() {
            Some(first) if lots.all(|l| l == first) => first.to_string(),
            _ => self.cfg.fields.lot.clone(),
        };
        self.cfg.remember_lot(&used);
        self.save()
    }

    /// Po tisku iz preprostega načina: »Preskoči prvih« kaže na prvo prosto mesto zadnje pole
    /// (0, ko je porabljena), da naslednji tisk ne pusti praznih mest po nepotrebnem.
    /// Vrne stavek o poli za sporočilo.
    pub fn use_up_sheet(&mut self) -> Result<Option<String>, String> {
        let Some(last) = self.filled_slots().last().copied() else { return Ok(None) };
        let (capacity, before) = (self.capacity(), self.cfg.start_slot);
        self.cfg.start_slot = (last + 1) % capacity;
        self.save()?;
        Ok(match self.cfg.start_slot {
            0 => (before > 0).then(|| "Pola je porabljena. Za naslednji tisk vstavi novo.".to_string()),
            used => {
                let free = capacity - used;
                let places = match free % 100 {
                    1 => format!("je še {free} prazno mesto"),
                    2 => format!("sta še {free} prazni mesti"),
                    3 | 4 => format!("so še {free} prazna mesta"),
                    _ => format!("je še {free} praznih mest"),
                };
                Some(format!("Na tej poli {places}. Ko vstaviš novo polo, nastavi »Preskoči prvih« na 0."))
            }
        })
    }

    // ---------- izris ----------

    fn revision(&self, design: &TemplateEntry) -> u64 {
        *self.revisions.borrow_mut().entry(design.id.clone()).or_insert_with(|| {
            let mut h = DefaultHasher::new();
            design.template.to_toml().hash(&mut h);
            h.finish()
        })
    }

    fn render_key(&self, design: &TemplateEntry, c: &SlotContent) -> RenderKey {
        let mut h = DefaultHasher::new();
        design.id.hash(&mut h);
        self.revision(design).hash(&mut h);
        format!("{:?}", c.fields).hash(&mut h);
        c.brightness.to_bits().hash(&mut h);
        if design.template.overprint.is_some() {
            let (dx, dy) = self.cfg.text_offset(&design.id);
            (dx.to_bits(), dy.to_bits()).hash(&mut h);
        }
        RenderKey(h.finish())
    }

    /// Izris vsebine; iz predpomnilnika, če je že narejen. `None`, če dizajna ni več.
    pub fn rendered(&self, c: &SlotContent) -> Option<(RenderKey, Rc<Rendered>)> {
        let design = self.design(&c.design_id)?;
        let key = self.render_key(design, c);
        if let Some(r) = self.cache.borrow().get(&key) {
            return Some((key, r.clone()));
        }
        let options = Options {
            brightness: c.brightness.clamp(-MAX_BRIGHTNESS, MAX_BRIGHTNESS),
            id_prefix: format!("n{:016x}_", key.0),
            assets_dir: Some(self.store.assets_dir()),
            text_offset: self.cfg.text_offset(&design.id),
        };
        let r = Rc::new(render::render(&design.template, &c.fields.values_for(&design.template), &options));
        self.renders.set(self.renders.get() + 1);
        self.cache.borrow_mut().insert(key, r.clone());
        Some((key, r))
    }

    /// Koliko nalepk je bilo dejansko izrisanih (za teste predpomnilnika).
    pub fn render_count(&self) -> usize {
        self.renders.get()
    }

    /// Različni izrisi strani in za vsako njeno mesto, kateri je na njem. Mesta, ki ne gredo na
    /// polo, so prazna.
    fn page_parts(&self, sheet: &SheetDef, page: usize) -> (Vec<(RenderKey, Rc<Rendered>)>, Vec<Option<usize>>) {
        let mut distinct: Vec<(RenderKey, Rc<Rendered>)> = Vec::new();
        let mut index: HashMap<RenderKey, usize> = HashMap::new();
        let slots = self.cfg.job.slots[self.range_of(page)]
            .iter()
            .map(|slot| {
                let c = slot.as_ref()?;
                let design = self.design(&c.design_id)?;
                if !sheet.accepts(&design.template) {
                    return None;
                }
                let (key, r) = self.rendered(c)?;
                Some(*index.entry(key).or_insert_with(|| {
                    distinct.push((key, r));
                    distinct.len() - 1
                }))
            })
            .collect();
        // predpomnilnik obdrži izrise vseh strani: potrebujejo jih preverjanja in izvoz
        if self.cache.borrow().len() > SPARE_RENDERS {
            let wanted: HashSet<RenderKey> = self
                .cfg
                .job
                .slots
                .iter()
                .flatten()
                .filter_map(|c| Some(self.render_key(self.design(&c.design_id)?, c)))
                .collect();
            let mut cache = self.cache.borrow_mut();
            if cache.len() > wanted.len() + SPARE_RENDERS {
                cache.retain(|k, _| wanted.contains(k));
            }
        }
        (distinct, slots)
    }

    /// Videz strani z omejitvijo preliva za izbrani tiskalnik in polo.
    fn page_style(&self) -> PageStyle {
        PageStyle { bleed: self.print_bleed(), ..self.cfg.style }
    }

    /// Preliv pri tisku (mm); `None` = kot v dizajnu.
    pub fn print_bleed(&self) -> Option<f64> {
        self.cfg.print_bleed(&self.cfg.printer, &self.sheet().id)
    }

    pub fn set_print_bleed(&mut self, bleed: Option<f64>) {
        let id = self.sheet().id;
        self.cfg.set_print_bleed(&self.cfg.printer.clone(), &id, bleed);
    }

    /// Največji preliv dizajnov, ki so na polah; 0, če ni kaj omejiti (dotisk besedila).
    pub fn design_bleed(&self) -> f64 {
        let on_page = self.cfg.job.slots.iter().flatten().filter_map(|c| self.design(&c.design_id));
        std::iter::once(self.template())
            .filter(|_| self.filled_count() == 0)
            .chain(on_page)
            .filter(|d| d.template.overprint.is_none())
            .map(|d| render::bleed_of(&d.template.shape.sanitized()))
            .fold(0.0, f64::max)
    }

    /// Prikazana stran pri dani kalibraciji; `guides` samo za zaslon.
    pub fn page_svg(&self, cal: &Calibration, guides: bool) -> String {
        self.page_svg_at(self.page, cal, guides)
    }

    pub fn page_svg_at(&self, page: usize, cal: &Calibration, guides: bool) -> String {
        let sheet = self.sheet();
        let (distinct, slots) = self.page_parts(&sheet, page);
        let slots: Vec<Option<RenderedSlot>> =
            slots.into_iter().map(|s| s.map(|key| RenderedSlot { key, rendered: &distinct[key].1 })).collect();
        sheet::compose_styled(&slots, &sheet, cal, guides, &self.page_style())
    }

    /// Prikazana stran za zaslon: robovi mest in predloge za poravnavo, ki na tisk ne gredo.
    pub fn screen_page_svg(&self, cal: &Calibration) -> String {
        let svg = self.page_svg(cal, true);
        let sheet = self.sheet();
        let (w, h) = sheet.label.size();
        let assets = self.store.assets_dir();
        let places: Vec<((f64, f64), String)> = sheet
            .centres(cal)
            .into_iter()
            .zip(&self.cfg.job.slots[self.range_of(self.page)])
            .filter_map(|((cx, cy), slot)| {
                let design = self.design(&slot.as_ref()?.design_id)?;
                if design.template.references.is_empty() || !sheet.accepts(&design.template) {
                    return None;
                }
                let (_, r) = self.rendered(slot.as_ref()?)?;
                let (size, around) = if r.w > 0.0 { ((r.w, r.h), r.centred_size()) } else { ((w, h), (w, h)) };
                let refs = reference::svg(&design.template.references, around, Some(&assets));
                Some(((cx - size.0 / 2.0, cy - size.1 / 2.0), refs))
            })
            .collect();
        let places: Vec<((f64, f64), &str)> = places.iter().map(|(at, s)| (*at, s.as_str())).collect();
        reference::page_preview(svg, &places)
    }

    /// Kar se spremeni, ko je treba predogled narisati na novo.
    pub fn page_signature(&self, cal: &Calibration) -> u64 {
        let sheet = self.sheet();
        let (distinct, slots) = self.page_parts(&sheet, self.page);
        let mut h = DefaultHasher::new();
        format!("{sheet:?}{cal:?}{:?}", self.page_style()).hash(&mut h);
        for s in slots {
            s.map(|i| distinct[i].0).hash(&mut h);
        }
        h.finish()
    }

    /// Prikazana stran za tiskalnik: vedno s kalibracijo.
    pub fn print_svg(&self) -> String {
        self.page_svg(&self.calibration(), false)
    }

    /// Prikazana stran za datoteko: s kalibracijo ali po merah proizvajalca (`apply_offsets`).
    pub fn export_svg(&self) -> String {
        self.page_svg(&self.export_calibration(), false)
    }

    /// Strani, na katerih je vsaj ena nalepka (prazne se ne tiskajo).
    pub fn filled_pages(&self) -> Vec<usize> {
        (0..self.pages()).filter(|p| self.cfg.job.slots[self.range_of(*p)].iter().any(Option::is_some)).collect()
    }

    fn all_pages(&self, cal: Calibration) -> Vec<String> {
        self.filled_pages().into_iter().map(|p| self.page_svg_at(p, &cal, false)).collect()
    }

    pub fn print_pages(&self) -> Vec<String> {
        self.all_pages(self.calibration())
    }

    /// Datoteki za tiskarno: ena nalepka (prva na prikazani strani) ali cela prikazana stran.
    pub fn shop_files(&self, whole_page: bool) -> Result<shop::Shop, String> {
        let sheet = self.sheet();
        let (distinct, slots) = self.page_parts(&sheet, self.page);
        if !whole_page {
            let first = distinct.first().ok_or("Na tej strani ni nobene nalepke.")?;
            return shop::single(&first.1);
        }
        let slots: Vec<Option<RenderedSlot>> =
            slots.into_iter().map(|s| s.map(|key| RenderedSlot { key, rendered: &distinct[key].1 })).collect();
        shop::page(&slots, &sheet)
    }

    pub fn export_pages(&self) -> Vec<String> {
        self.all_pages(self.export_calibration())
    }

    // ---------- dnevnik ----------

    /// Zapis za dnevnik tiska; `copies` je število natisnjenih kompletov (pri izvozu 1).
    pub fn log_entry(&self, output: &str, target: &str, copies: u32) -> log::Entry {
        let mut rows: Vec<log::Row> = Vec::new();
        for c in self.cfg.job.slots.iter().flatten() {
            let Some(design) = self.design(&c.design_id) else { continue };
            let mut row = log::Row {
                design: design.name.clone(),
                kind: c.fields.kind.trim().to_string(),
                quantity: c.fields.quantity.trim().to_string(),
                lot: c.fields.lot.trim().to_string(),
                best_before: c.fields.best_before.long(),
                count: u64::from(copies),
            };
            let same = |r: &log::Row| {
                (&r.design, &r.kind, &r.quantity, &r.lot, &r.best_before)
                    == (&row.design, &row.kind, &row.quantity, &row.lot, &row.best_before)
            };
            match rows.iter().position(same) {
                Some(i) => rows[i].count += u64::from(copies),
                None => rows.push(std::mem::take(&mut row)),
            }
        }
        log::Entry {
            time: log::now(),
            output: output.to_string(),
            target: target.to_string(),
            sheet: self.sheet().name,
            row: rows,
        }
    }

    // ---------- kalibracija ----------

    pub fn calibration(&self) -> Calibration {
        let sheet = self.sheet();
        // navaden list se sestavi za vsako obliko posebej, zato shranjena kalibracija zanj ne velja
        if sheet.id == AUTO_SHEET {
            return sheet.nominal;
        }
        self.cfg.calibration(&self.cfg.printer, &sheet)
    }

    pub fn export_calibration(&self) -> Calibration {
        if self.apply_offsets {
            self.calibration()
        } else {
            self.sheet().nominal
        }
    }

    pub fn set_calibration(&mut self, c: Calibration) {
        let sheet = self.sheet();
        if sheet.id != AUTO_SHEET {
            self.cfg.set_calibration(&self.cfg.printer.clone(), &sheet.id, c);
        }
    }

    /// Dodatni zamik se prišteje k levemu in zgornjemu robu (shrani se med istimi štirimi številkami).
    pub fn add_offset(&mut self, dx: f64, dy: f64) {
        let clean = |v: f64| if v.is_finite() { v.clamp(-MAX_OFFSET_MM, MAX_OFFSET_MM) } else { 0.0 };
        let (dx, dy) = (clean(dx), clean(dy));
        if dx != 0.0 || dy != 0.0 {
            self.set_calibration(self.calibration().offset(dx, dy));
        }
    }

    /// Nazaj na izmerjene privzete vrednosti pole.
    pub fn reset_calibration(&mut self) {
        let id = self.sheet().id;
        self.cfg.reset_calibration(&self.cfg.printer.clone(), &id);
    }

    /// Vrednosti proizvajalca.
    pub fn nominal_calibration(&mut self) {
        let nominal = self.sheet().nominal;
        self.set_calibration(nominal);
    }

    pub fn test_page_svg(&self) -> String {
        sheet::test_page_svg(&self.sheet(), &self.calibration())
    }

    /// Dizajn, katerega besedilo se dotisne na kupljeno polo: trenutni ali prvi tak na strani.
    pub fn overprint_design(&self) -> Option<&TemplateEntry> {
        let on_page = self.cfg.job.slots.iter().flatten().filter_map(|c| self.design(&c.design_id));
        std::iter::once(self.template()).chain(on_page).find(|d| d.template.overprint.is_some())
    }

    /// Stran z vogali nalepk in okvirjem okrog besedila, za primerjavo s kupljeno polo.
    pub fn tick_page_svg(&self) -> String {
        let design = self.overprint_design();
        let content = design.and_then(|d| self.cfg.job.slots.iter().flatten().find(|c| c.design_id == d.id).cloned());
        let area = self.rendered(&content.unwrap_or_else(|| self.current_content())).and_then(|(_, r)| r.text_area());
        let offset = design.map_or((0.0, 0.0), |d| self.cfg.text_offset(&d.id));
        sheet::tick_page_svg(&self.sheet(), &self.calibration(), area, offset)
    }

    /// Mesto na poli pod točko (mm na strani).
    pub fn slot_at(&self, x: f64, y: f64) -> Option<usize> {
        let sheet = self.sheet();
        let (w, h) = sheet.label.size();
        sheet
            .centres(&self.calibration())
            .into_iter()
            .enumerate()
            .filter(|(_, (cx, cy))| (x - cx).abs() <= w / 2.0 && (y - cy).abs() <= h / 2.0)
            .map(|(i, (cx, cy))| (i, (x - cx).powi(2) + (y - cy).powi(2)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| self.page_range().start + i)
    }

    // ---------- zapore ----------

    /// Razlogi, zaradi katerih to mesto preprečuje tisk in izvoz. Prazno mesto jih nima.
    pub fn slot_problems(&self, i: usize) -> Vec<String> {
        let Some(c) = self.slot(i) else { return Vec::new() };
        let Some(design) = self.design(&c.design_id) else {
            return vec!["Dizajna ni več. Izberi drugega.".into()];
        };
        let mut out: Vec<String> = self.misfit(&c.design_id).into_iter().collect();
        if let Some((_, r)) = self.rendered(c) {
            // kar zahtevajo pravila, sme uporabnik s potrditvijo izpustiti; drugo ne
            if !self.cfg.unchecked.contains(&c.design_id) {
                out.extend(Self::rule_blocks(design, c, &r));
            }
            out.extend(r.problems.iter().cloned());
        }
        out
    }

    fn rule_blocks(design: &TemplateEntry, c: &SlotContent, r: &Rendered) -> Vec<String> {
        rules::check(&design.template, &c.fields, r).into_iter().filter(|f| f.level == Level::Block).map(|f| f.text).collect()
    }

    /// Dizajni na poli, ki jim manjkajo obvezni podatki in tiska še nimajo potrjenega, ter kaj manjka
    /// (brez ponovitev). Prazno = ni česa potrditi.
    pub fn unconfirmed(&self) -> (BTreeSet<String>, Vec<String>) {
        let (mut ids, mut reasons) = (BTreeSet::new(), Vec::new());
        let mut checked: Vec<&SlotContent> = Vec::new();
        for slot in self.filled_slots() {
            let Some(c) = self.slot(slot).filter(|c| !checked.contains(c)) else { continue };
            checked.push(c);
            if self.cfg.unchecked.contains(&c.design_id) {
                continue;
            }
            let Some((design, (_, r))) = self.design(&c.design_id).zip(self.rendered(c)) else { continue };
            for reason in Self::rule_blocks(design, c, &r) {
                ids.insert(c.design_id.clone());
                if !reasons.contains(&reason) {
                    reasons.push(reason);
                }
            }
        }
        (ids, reasons)
    }

    /// Zapore, ki jih potrditev ne odpravi: dizajna ni, ne gre na polo ali se ne izriše.
    fn hard_problems(&self, c: &SlotContent) -> Vec<String> {
        if self.design(&c.design_id).is_none() {
            return vec!["Dizajna ni več. Izberi drugega.".into()];
        }
        let mut out: Vec<String> = self.misfit(&c.design_id).into_iter().collect();
        if let Some((_, r)) = self.rendered(c) {
            out.extend(r.problems.iter().cloned());
        }
        out
    }

    /// Tisk ustavljajo samo manjkajoči obvezni podatki: uporabnik ga sme potrditi.
    pub fn confirmable(&self) -> bool {
        !self.unconfirmed().0.is_empty() && self.filled_slots().into_iter().all(|i| self.slot(i).map_or(true, |c| self.hard_problems(c).is_empty()))
    }

    /// Uporabnik je potrdil tisk teh dizajnov brez obveznih podatkov. Velja do izhoda iz programa.
    pub fn allow_unchecked(&mut self, designs: impl IntoIterator<Item = String>) {
        self.cfg.unchecked.extend(designs);
    }

    /// Opozorila, ki tiska ne preprečijo, brez ponovitev in z mesti.
    pub fn advice(&self) -> Vec<String> {
        let mut grouped: Vec<(String, Vec<usize>)> = Vec::new();
        let mut checked: Vec<(&SlotContent, Vec<String>)> = Vec::new();
        for slot in self.filled_slots() {
            // kdor je potrdil tisk brez obveznih podatkov, opozoril o njih ne potrebuje
            let Some(content) = self.slot(slot).filter(|c| !self.cfg.unchecked.contains(&c.design_id)) else { continue };
            let known = checked.iter().position(|(c, _)| *c == content).unwrap_or_else(|| {
                let texts = self.design(&content.design_id).zip(self.rendered(content)).map(|(d, (_, r))| {
                    let found = rules::check(&d.template, &content.fields, &r);
                    found.into_iter().filter(|f| f.level == Level::Warn).map(|f| f.text).collect()
                });
                checked.push((content, texts.unwrap_or_default()));
                checked.len() - 1
            });
            for text in &checked[known].1 {
                match grouped.iter_mut().find(|(t, _)| t == text) {
                    Some((_, slots)) => slots.push(slot),
                    None => grouped.push((text.clone(), vec![slot])),
                }
            }
        }
        grouped.into_iter().map(|(text, slots)| format!("{}: {text}", self.slots_phrase(&slots))).collect()
    }

    /// Vse težave po mestih.
    pub fn slot_blockers(&self) -> Vec<Blocker> {
        // enaka mesta se preverijo enkrat
        let mut checked: Vec<(&SlotContent, Vec<String>)> = Vec::new();
        let mut out = Vec::new();
        for slot in self.filled_slots() {
            let Some(content) = self.slot(slot) else { continue };
            let reasons = match checked.iter().find(|(c, _)| *c == content) {
                Some((_, r)) => r.clone(),
                None => {
                    let r = self.slot_problems(slot);
                    checked.push((content, r.clone()));
                    r
                }
            };
            out.extend(reasons.into_iter().map(|reason| Blocker { slot, reason }));
        }
        out
    }

    /// Razlogi, zaradi katerih tisk in izvoz nista dovoljena, z mesti. Prazen seznam = dovoljeno.
    pub fn blockers(&self) -> Vec<String> {
        if self.filled_count() == 0 {
            return vec!["Nobeno mesto ni zapolnjeno.".into()];
        }
        let mut grouped: Vec<(String, Vec<usize>)> = Vec::new();
        for b in self.slot_blockers() {
            match grouped.iter_mut().find(|(r, _)| *r == b.reason) {
                Some((_, slots)) => slots.push(b.slot),
                None => grouped.push((b.reason, vec![b.slot])),
            }
        }
        grouped
            .into_iter()
            .map(|(reason, slots)| format!("{}: {reason}", self.slots_phrase(&slots)))
            .collect()
    }

    /// "Mesta 1, 2 in 3", pri več straneh "Stran 1, mesti 2 in 3; stran 2, mesto 1".
    fn slots_phrase(&self, slots: &[usize]) -> String {
        let capacity = self.capacity();
        let word = |n: usize| match n {
            1 => "mesto",
            2 => "mesti",
            _ => "mesta",
        };
        let parts: Vec<String> = slots
            .chunk_by(|a, b| a / capacity == b / capacity)
            .map(|group| {
                let local: Vec<usize> = group.iter().map(|i| i % capacity).collect();
                let text = format!("{} {}", word(group.len()), list_numbers(&local));
                if self.pages() > 1 {
                    format!("stran {}, {text}", group[0] / capacity + 1)
                } else {
                    text
                }
            })
            .collect();
        let mut text = parts.join("; ");
        if let Some(first) = text.get(..1) {
            let upper = first.to_uppercase();
            text.replace_range(..1, &upper);
        }
        text
    }

    /// Ime mesta za uporabnika: "Mesto 3", pri več straneh "Stran 2, mesto 3".
    pub fn slot_name(&self, slot: usize) -> String {
        self.slots_phrase(&[slot])
    }

    /// Velikost papirja za tiskalnik (mm).
    pub fn paper(&self) -> (f64, f64) {
        self.sheet().page()
    }

    /// Opozorilo pred tiskom na papir, ki ni A4.
    pub fn paper_note(&self) -> Option<String> {
        let (w, h) = self.paper();
        (!print::is_a4_size((w, h))).then(|| {
            format!("Papir ni A4: v tiskalnik vstavi papir velikosti {} x {} mm.", print::mm_text(w), print::mm_text(h))
        })
    }

    // ---------- izhod ----------

    pub fn copies(&self) -> u32 {
        self.cfg.copies.clamp(1, MAX_COPIES)
    }

    /// Koliko nalepk gre na tiskalnik ob vseh kopijah.
    pub fn total_labels(&self) -> usize {
        self.filled_count() * self.copies() as usize
    }

    /// Ime datoteke brez končnice: ena vrsta nalepk po vsebini in dizajnu, mešana po datumu.
    fn file_stem(&self) -> String {
        let mut filled = self.cfg.job.slots.iter().flatten();
        let first = filled.next();
        let one_kind = first.is_some_and(|a| {
            filled.all(|b| {
                a.design_id == b.design_id && a.fields.kind == b.fields.kind && a.fields.quantity == b.fields.quantity
            })
        });
        let (fields, design_id) = match first {
            Some(c) if one_kind => (&c.fields, &c.design_id),
            Some(_) => return safe_stem(&format!("Nalepke - {}", Date::today().long()), "nalepke"),
            None => (&self.cfg.fields, &self.cfg.template_id),
        };
        let mut template = self.design(design_id).map_or("", |d| d.name.trim());
        // mere v imenu predloge ("... 60 mm") v imenu datoteke niso potrebne
        if let Some(rest) = template.strip_suffix(" mm") {
            template = rest.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end();
        }
        safe_stem(&format!("{} {} - {}", fields.kind.trim(), fields.quantity.trim(), template), "nalepke")
    }

    pub fn file_name(&self, extension: &str) -> String {
        format!("{}.{extension}", self.file_stem())
    }

    /// Npr. "Gozdni med 900 g - Klasična okrogla.pdf".
    pub fn pdf_file_name(&self) -> String {
        self.file_name("pdf")
    }

    pub fn has_unsaved(&self) -> bool {
        self.cfg != self.saved
    }

    pub fn save(&mut self) -> Result<(), String> {
        self.store.save(&self.cfg)?;
        self.saved = self.cfg.clone();
        Ok(())
    }
}

/// Ali mreža nalepk po meri res leži na strani in se nalepke ne prekrivajo.
pub fn check_grid(s: &SheetDef) -> Result<(), String> {
    let (w, h) = s.label.size();
    let c = &s.nominal;
    let numbers = [c.left, c.top, c.pitch_x, c.pitch_y, s.page_w, s.page_h];
    if numbers.iter().any(|v| !v.is_finite()) || s.cols == 0 || s.rows == 0 {
        return Err("Mere pole niso veljavne.".into());
    }
    if s.cols as u64 * s.rows as u64 > sheet::MAX_SLOTS as u64 {
        return Err("Na poli je lahko največ 500 nalepk.".into());
    }
    if (s.cols > 1 && c.pitch_x < w - 1e-9) || (s.rows > 1 && c.pitch_y < h - 1e-9) {
        return Err("Nalepke se prekrivajo: korak mora biti vsaj toliko kot mera nalepke.".into());
    }
    let right = c.left + f64::from(s.cols - 1) * c.pitch_x + w;
    let bottom = c.top + f64::from(s.rows - 1) * c.pitch_y + h;
    if c.left < 0.0 || c.top < 0.0 || right > s.page_w + 1e-9 || bottom > s.page_h + 1e-9 {
        return Err("Nalepke segajo čez rob strani. Zmanjšaj število, mere ali robove.".into());
    }
    Ok(())
}

/// Iz poljubnega besedila naredi ime datoteke (brez končnice), veljavno na vseh sistemih.
fn safe_stem(name: &str, fallback: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { '-' } else { c })
        .take(MAX_FILE_NAME_CHARS)
        .collect();
    let clean = clean.trim_matches(|c: char| c == ' ' || c == '.' || c == '-');
    if clean.is_empty() { fallback } else { clean }.to_string()
}

/// Iz poljubnega besedila naredi ime PDF datoteke, veljavno na vseh sistemih.
pub fn safe_file_name(name: &str, fallback: &str) -> String {
    format!("{}.pdf", safe_stem(name, fallback))
}

/// "1 nalepko", "2 nalepki", "3 nalepke", "5 nalepk".
pub fn labels_phrase(n: usize) -> String {
    let word = match n % 100 {
        1 => "nalepko",
        2 => "nalepki",
        3 | 4 => "nalepke",
        _ => "nalepk",
    };
    format!("{n} {word}")
}
