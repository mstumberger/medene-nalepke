//! Začetni zaslon: galerija dizajnov in čarovnik "Nov dizajn".
use super::session::Session;
use super::profiles::{self, Pick};
use super::theme::{self, Icon};
use super::thumbs::{Shown, Thumbs};
use crate::config::{read_limited, write_atomic, TemplateEntry};
use crate::data::package;
use crate::sheet::{LabelShape, SheetDef};
use crate::template::{self, blank, blank_overprint, Shape, Template, Theme, JAR_SIZES};
use std::collections::HashSet;
use eframe::egui::{self, RichText};

/// Najmanjša širina kartice; kartice se raztegnejo čez vso vrstico.
const CARD_W: f32 = 236.0;
/// Višina kartice brez napisov (slika, gumba in robovi).
const CARD_H: f32 = 266.0;
const CARD_GAP: f32 = 16.0;
const THUMB_H: f32 = 182.0;
/// Rob okoli sličice v njenem polju (obe strani skupaj).
const THUMB_EDGE: f32 = 16.0;
/// Največja širina sličice, za katero se riše: kartice so v širokem oknu do četrtine širše od `CARD_W`.
const THUMB_W: f32 = CARD_W * 1.25 - 20.0 - THUMB_EDGE;
/// Koliko višin okna nad vidnim delom in pod njim se sličice narišejo vnaprej.
const AHEAD: f32 = 1.5;
/// Širina stolpca s skupinami dizajnov.
const GROUPS_W: f32 = 232.0;
/// Širina zaslona, pod katero stolpec s skupinami zamenja spustni seznam: poleg njega morata ostati dve kartici.
const GROUPS_MIN_W: f32 = GROUPS_W + 2.0 * (CARD_W + CARD_GAP) + 40.0;
/// Višina vrstice v stolpcu s skupinami.
const GROUP_ROW_H: f32 = 36.0;
/// Preliv nalepke, narejene z novim dizajnom (mm).
const NEW_BLEED: f64 = 2.0;

/// Kar mora narediti program (z varovanjem neshranjenih sprememb).
pub enum Request {
    /// izbrana nalepka: v preprostem načinu na vpis podatkov, sicer v urejevalnik
    Open(String),
    Edit(String),
    Print(String),
}

/// Milimetri z decimalno vejico, brez odvečnih ničel.
fn mm(v: f64) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").unwrap_or(&s).replace('.', ",")
}

/// Dodatne besede, po katerih se najdejo dizajni in pole za kozarec.
const JAR_WORDS: &str = "kozarec slovenski med czs jar";

/// "Okrogla Ø60 mm", "Pravokotna 63,5 x 38,1 mm", "Amfora 78 mm", "Kozarec 92 x 66 mm" (z izboklino).
pub fn shape_text(shape: &Shape) -> String {
    match shape.sanitized() {
        Shape::Round { diameter, .. } => format!("Okrogla Ø{} mm", mm(diameter)),
        Shape::Rect { width, height, .. } => format!("Pravokotna {} x {} mm", mm(width), mm(height)),
        Shape::Ellipse { width, height, .. } => format!("Ovalna {} x {} mm", mm(width), mm(height)),
        Shape::Amphora { width, .. } => format!("Amfora {} mm", mm(width)),
        Shape::Jar { .. } => {
            let (w, h) = LabelShape::of(shape).size();
            format!("Kozarec {} x {} mm", mm(w.round()), mm(h.round()))
        }
    }
}

/// Ali se vsaka beseda iskanja začne v imenu, opisu ali obliki dizajna. Končni samoglasnik iskane besede ne
/// šteje, da »čebela« najde tudi »s čebelo« in »čebele«.
fn described(d: &TemplateEntry, query: &str) -> bool {
    let jar = if matches!(d.template.shape, Shape::Jar { .. }) { JAR_WORDS } else { "" };
    let all = fold(&format!("{} {} {} {jar}", d.name, d.template.description, shape_text(&d.template.shape)));
    let words: Vec<&str> = all.split(|c: char| !c.is_alphanumeric() && c != '.').filter(|w| !w.is_empty()).collect();
    query.split_whitespace().all(|part| {
        let stem = part.strip_suffix(['a', 'e', 'i', 'o', 'u']).filter(|s| s.chars().count() >= 3).unwrap_or(part);
        words.iter().any(|w| w.starts_with(stem))
    })
}

/// Male črke brez šumnikov, decimalna vejica kot pika.
pub(crate) fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'č' | 'ć' => 'c',
            'š' => 's',
            'ž' => 'z',
            'đ' => 'd',
            ',' => '.',
            other => other,
        })
        .collect()
}

/// Pole, ki ustrezajo iskanju: vsaka beseda mora biti v proizvajalcu, kodi, imenu, obliki ali merah.
pub fn filter_sheets(sheets: &[SheetDef], query: &str) -> Vec<usize> {
    let query = fold(query);
    let words: Vec<&str> = query.split_whitespace().collect();
    sheets
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            let (w, h) = s.label.size();
            let (w, h) = (mm(w), mm(h));
            let shape = match s.label {
                LabelShape::Round { .. } => format!("okrogla round ø{w} {w}"),
                LabelShape::Rect { .. } => format!("pravokotna rect {w}x{h} {w} {h}"),
                LabelShape::Ellipse { .. } => format!("ovalna ellipse oval {w}x{h} {w} {h}"),
                LabelShape::Amphora { .. } => "amfora amphora".to_string(),
                LabelShape::Jar { .. } => format!("{JAR_WORDS} {w}x{h} {w} {h}"),
            };
            let all = fold(&format!("{} {} {} {} {shape}", s.vendor, s.code, s.id, s.name));
            words.iter().all(|word| all.contains(word))
        })
        .map(|(i, _)| i)
        .collect()
}

/// Vgrajeni dizajni za praznike in priložnosti (ploščica »Praznične«); velja tudi za njihove različice
/// brez prevoda (`-sl`).
pub const FESTIVE: &[&str] = &[
    "darilo-okrogla", "praznicna-80", "porocna-80", "bozic-zvezda-80", "bozic-venec-76", "bozic-vas-99x68", "bozic-pentlja-90x135",
    "praznicni-trak-145x17", "novo-leto-80", "miklavz-99x93", "velika-noc-macice-99x68", "velika-noc-pirhi-88", "valentinova-80",
    "za-mamo-92x76", "rojstni-dan-95", "rojstvo-80", "poroka-evkaliptus-64x72", "jubilej-80", "hvala-99x57", "poslovno-darilo-192x62",
    "dan-cebel-57",
];

/// Najnovejši vgrajeni dizajni (ploščica »Nove«): za kozarec »Slovenski med« in za pole, ki prej niso imele
/// nobenega dizajna; v istem vrstnem redu kot na koncu `BUILTIN`.
pub const NEWEST: &[&str] = &[
    "akacijev-grozd-kozarec-92", "soncni-cvet-kozarec-92", "lipov-pas-kozarec-92", "kostanjev-list-kozarec-92",
    "smrekov-rob-kozarec-92", "gozdno-satje-kozarec-92", "hojeva-noc-kozarec-92", "ajdova-noc-kozarec-92",
    "pisani-travnik-kozarec-92", "akacijeva-cebela-kozarec-92", "kostanjeva-skorja-kozarec-92", "lipov-cvet-kozarec-92",
    "gozdna-jasa-kozarec-92", "smrekova-silhueta-kozarec-92", "ajdova-pesem-kozarec-92", "hojev-storz-kozarec-92",
    "akacijeva-crta-kozarec-79", "kostanjeva-vinjeta-kozarec-79", "gozdni-krog-kozarec-79", "ajdovo-cvetje-kozarec-79",
    "cvetni-venec-kozarec-69", "lipov-listic-kozarec-69", "smrekov-vrh-kozarec-69", "hojeva-proga-kozarec-69",
    "drobna-crta-64x38", "zlat-kot-64x38", "vrvica-kraft-64x47", "modri-rob-64x34", "gozdni-greben-99x38",
    "sivkina-vejica-99x38", "crno-bela-vrstica-99x34", "babicin-karo-70x37", "poletno-sonce-70x42", "planinski-105x37",
    "nocni-salon-105x42", "ljudski-ptici-60", "okence-51", "dan-cebel-57", "siroka-medena-95x34",
];

/// Širina (pt), od katere gredo ploščice s filtri in preklop razvrščanja v isto vrsto.
const CHIPS_AND_SORT_W: f32 = 1385.0;

/// Desno poravnan preklop razvrščanja.
fn sort_switch(ui: &mut egui::Ui, s: &mut Session) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.add_space(14.0);
        theme::segmented(ui, &mut s.cfg.sort_recent, &[(false, "po imenu"), (true, "po zadnji uporabi")]);
        if ui.available_width() > 90.0 {
            ui.label(theme::muted("Razvrsti:"));
        }
    });
}

/// Filter začetnega zaslona po obliki, priložnosti, novosti ali prevodu.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum ShapeFilter {
    #[default]
    All,
    Round,
    Rect,
    Ellipse,
    Amphora,
    Jar,
    /// samo vgrajeni dizajni za praznike, ne glede na obliko
    Festive,
    /// samo najnovejši vgrajeni dizajni, ne glede na obliko
    Newest,
    /// dizajni z angleškim prevodom, tudi uporabnikovi
    English,
}

impl ShapeFilter {
    pub const ALL: [ShapeFilter; 9] =
        [ShapeFilter::All, ShapeFilter::Round, ShapeFilter::Rect, ShapeFilter::Ellipse, ShapeFilter::Amphora, ShapeFilter::Jar, ShapeFilter::Festive, ShapeFilter::Newest, ShapeFilter::English];

    pub fn label(self) -> &'static str {
        match self {
            ShapeFilter::All => "Vse oblike",
            ShapeFilter::Round => "Okrogle",
            ShapeFilter::Rect => "Pravokotne",
            ShapeFilter::Ellipse => "Ovalne",
            ShapeFilter::Amphora => "Amfore",
            ShapeFilter::Jar => "Kozarci",
            ShapeFilter::Festive => "Praznične",
            ShapeFilter::Newest => "Nove",
            ShapeFilter::English => "Z angleščino",
        }
    }

    fn icon(self) -> Option<Icon> {
        Some(match self {
            ShapeFilter::All => Icon::Decor,
            ShapeFilter::Round => Icon::Circle,
            ShapeFilter::Rect => Icon::Rect,
            ShapeFilter::Ellipse => Icon::Ellipse,
            ShapeFilter::Amphora => Icon::Amphora,
            ShapeFilter::Jar => Icon::Jar,
            ShapeFilter::Festive | ShapeFilter::Newest | ShapeFilter::English => return None,
        })
    }

    pub fn matches_design(self, d: &TemplateEntry) -> bool {
        match self {
            ShapeFilter::Festive => d.builtin && FESTIVE.contains(&d.id.strip_suffix("-sl").unwrap_or(&d.id)),
            ShapeFilter::Newest => d.builtin && NEWEST.contains(&d.id.as_str()),
            ShapeFilter::English => d.template.has_english(),
            _ => self.matches(&d.template.shape),
        }
    }

    pub fn matches(self, shape: &Shape) -> bool {
        match self {
            ShapeFilter::All => true,
            ShapeFilter::Round => matches!(shape, Shape::Round { .. }),
            ShapeFilter::Rect => matches!(shape, Shape::Rect { .. }),
            ShapeFilter::Ellipse => matches!(shape, Shape::Ellipse { .. }),
            ShapeFilter::Amphora => matches!(shape, Shape::Amphora { .. }),
            ShapeFilter::Jar => matches!(shape, Shape::Jar { .. }),
            // priložnost, novost in prevod niso lastnosti oblike
            ShapeFilter::Festive | ShapeFilter::Newest | ShapeFilter::English => false,
        }
    }
}

/// Naslov razdelka z nazadnje uporabljenimi dizajni; ti kažejo uporabnikove podatke.
const RECENT_TITLE: &str = "Nazadnje";
const OWN_TITLE: &str = "Moji dizajni";

/// Skupina dizajnov, ki jo kaže začetni zaslon.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum DesignGroup {
    /// pregled: nazadnje uporabljeni in po ena vrsta iz vsake skupine
    #[default]
    All,
    Own,
    Theme(Theme),
    Preprinted,
}

impl DesignGroup {
    pub fn label(self) -> &'static str {
        match self {
            DesignGroup::All => "Vse",
            DesignGroup::Own => OWN_TITLE,
            DesignGroup::Theme(t) => t.label(),
            DesignGroup::Preprinted => PREPRINTED_TITLE,
        }
    }
}

/// Dizajni, ki ustrezajo iskanju in obliki, razdeljeni v skupine.
pub struct Groups<'a> {
    /// nazadnje uporabljeni, najnovejši prvi
    pub recent: Vec<&'a TemplateEntry>,
    pub own: Vec<&'a TemplateEntry>,
    /// vse skupine v vrstnem redu `Theme::ALL`, tudi prazne
    pub themes: Vec<(Theme, Vec<&'a TemplateEntry>)>,
    pub preprinted: Vec<&'a TemplateEntry>,
}

impl<'a> Groups<'a> {
    /// `ordered`: izid [`gallery_order`] nad `designs`. Vgrajeni dizajni po imenu ohranijo vrstni red
    /// kataloga, po zadnji uporabi (`by_recent`) pa vrstni red iz `ordered`.
    pub fn new(designs: &'a [TemplateEntry], ordered: &[&'a TemplateEntry], recent: &[String], by_recent: bool) -> Groups<'a> {
        let builtin: Vec<&TemplateEntry> = if by_recent {
            ordered.iter().copied().filter(|d| d.builtin).collect()
        } else {
            let found: HashSet<*const TemplateEntry> = ordered.iter().map(|d| std::ptr::from_ref(*d)).collect();
            designs.iter().filter(|d| d.builtin && found.contains(&std::ptr::from_ref(*d))).collect()
        };
        let mut groups = Groups {
            recent: recent.iter().filter_map(|id| ordered.iter().find(|d| &d.id == id).copied()).collect(),
            own: ordered.iter().copied().filter(|d| !d.builtin).collect(),
            themes: Theme::ALL.into_iter().map(|t| (t, Vec::new())).collect(),
            preprinted: Vec::new(),
        };
        for d in builtin {
            if d.template.overprint.is_some() {
                groups.preprinted.push(d);
                continue;
            }
            // vgrajen dizajn brez skupine (napaka v katalogu) ostane viden med klasičnimi
            let theme = template::theme(&d.id).unwrap_or(Theme::Classic);
            if let Some((_, list)) = groups.themes.iter_mut().find(|(t, _)| *t == theme) {
                list.push(d);
            }
        }
        groups
    }

    pub fn list(&self, view: DesignGroup) -> &[&'a TemplateEntry] {
        match view {
            DesignGroup::All => &[],
            DesignGroup::Own => &self.own,
            DesignGroup::Theme(theme) => self.themes.iter().find(|(t, _)| *t == theme).map_or(&[], |(_, list)| list),
            DesignGroup::Preprinted => &self.preprinted,
        }
    }

    /// Število dizajnov v skupini; za pregled vseh skupaj.
    pub fn count(&self, view: DesignGroup) -> usize {
        match view {
            DesignGroup::All => self.own.len() + self.preprinted.len() + self.themes.iter().map(|(_, list)| list.len()).sum::<usize>(),
            other => self.list(other).len(),
        }
    }
}

/// Vrstica v stolpcu s skupinami: ime levo, število dizajnov desno.
fn group_row(ui: &mut egui::Ui, selected: bool, label: &str, count: usize) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), GROUP_ROW_H), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label));
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if selected || response.hovered() || response.has_focus() {
            let fill = if selected { theme::ACCENT_SOFT } else { theme::SUNK };
            p.rect_filled(rect, f32::from(theme::RADIUS_SMALL), fill);
        }
        // skupina brez zadetkov je bleda, a še vedno izbirna
        let ink = if selected { theme::ACCENT } else if count == 0 { theme::MUTED } else { theme::TEXT };
        let font = if selected { theme::bold(theme::BODY) } else { egui::FontId::proportional(theme::BODY) };
        let number = p.text(egui::pos2(rect.right() - 10.0, rect.center().y), egui::Align2::RIGHT_CENTER, count, egui::FontId::proportional(theme::HINT), theme::MUTED.get());
        let name = p.layout(label.to_string(), font, ink.get(), f32::INFINITY);
        // predolgo ime se odreže pred številom
        let room = egui::Rect::from_min_max(rect.min, egui::pos2(number.left() - 6.0, rect.max.y));
        p.with_clip_rect(room).galley(egui::pos2(rect.left() + 10.0, rect.center().y - name.size().y / 2.0), name, ink.get());
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
/// Naslov razdelka z vgrajenimi dizajni za predtiskane pole.
pub const PREPRINTED_TITLE: &str = "Predtiskane nalepke ČZS";

/// Podnapis kartice: oblika in ali se natisne samo besedilo.
pub fn design_text(t: &Template) -> String {
    let shape = shape_text(&t.shape);
    if t.overprint.is_some() { format!("Predtiskana: {}", shape.to_lowercase()) } else { shape }
}

/// Napis na kartici: dolgo ime gre v drugo vrstico, šele nato se skrajša.
fn lines(ui: &egui::Ui, text: &str, font: egui::FontId, color: theme::Token, width: f32, rows: usize) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_string(), font, color.get(), width);
    job.wrap.max_rows = rows;
    ui.fonts(|f| f.layout_job(job))
}

/// Največ vrstic imena na kartici. Imena vgrajenih dizajnov (z mero in »brez prevoda«) morajo biti
/// vidna v celoti; vrsta kartic se zviša po najdaljšem.
const NAME_ROWS: usize = 4;

/// Ime dizajna in njegova oblika.
fn captions(ui: &egui::Ui, d: &TemplateEntry, width: f32) -> [std::sync::Arc<egui::Galley>; 2] {
    [
        lines(ui, &d.name, theme::bold(theme::LABEL), theme::TEXT, width, NAME_ROWS),
        lines(ui, &design_text(&d.template), egui::FontId::proportional(theme::HINT), theme::MUTED, width, 2),
    ]
}

/// Dizajni, ki ustrezajo iskanju in obliki, po imenu ali (`by_recent`) po zadnji uporabi;
/// neuporabljeni ostanejo na koncu po imenu.
pub fn gallery_order<'a>(
    designs: &'a [TemplateEntry],
    recent: &[String],
    query: &str,
    filter: ShapeFilter,
    by_recent: bool,
) -> Vec<&'a TemplateEntry> {
    let query = fold(query.trim());
    let mut list: Vec<&TemplateEntry> = designs
        .iter()
        .filter(|d| {
            let kind = if d.template.overprint.is_some() { " predtiskane nalepke" } else { "" };
            let named = query.is_empty() || fold(&format!("{}{kind}", d.name)).contains(&query);
            (named || described(d, &query)) && filter.matches_design(d)
        })
        .collect();
    list.sort_by_cached_key(|d| {
        let used = if by_recent { recent.iter().position(|r| *r == d.id).unwrap_or(recent.len()) } else { 0 };
        // č za c, š za s, ž za z
        let name = d.name.to_lowercase().replace('č', "c~").replace('š', "s~").replace('ž', "z~");
        // zadetki v imenu so pred zadetki v opisu
        let by_name = query.is_empty() || fold(&d.name).contains(&query);
        (!by_name, used, name, d.id.clone())
    });
    list
}

#[derive(Clone, Copy, PartialEq)]
enum CustomKind {
    Round,
    Rect,
    Ellipse,
    Amphora,
    Jar,
}

struct Custom {
    kind: CustomKind,
    diameter: f64,
    width: f64,
    height: f64,
    corner_r: f64,
    amphora: f64,
    /// mesto v `JAR_SIZES` in ali ima nalepka za kozarec izboklino
    jar: usize,
    bump: bool,
    bleed: f64,
}

impl Default for Custom {
    fn default() -> Self {
        Custom { kind: CustomKind::Round, diameter: 60.0, width: 70.0, height: 40.0, corner_r: 3.0, amphora: 78.0, jar: 0, bump: true, bleed: NEW_BLEED }
    }
}

impl Custom {
    fn shape(&self) -> Shape {
        let bleed = self.bleed;
        match self.kind {
            CustomKind::Round => Shape::Round { diameter: self.diameter, bleed, inner_r: 0.0, open_deg: 0.0, low_r: 0.0 },
            CustomKind::Rect => Shape::Rect { width: self.width, height: self.height, corner_r: self.corner_r, bleed },
            CustomKind::Ellipse => Shape::Ellipse { width: self.width, height: self.height, bleed },
            CustomKind::Amphora => Shape::Amphora { width: self.amphora, margin: 1.0 },
            CustomKind::Jar => {
                let mut shape = JAR_SIZES[self.jar.min(JAR_SIZES.len() - 1)].1.clone();
                if let Shape::Jar { bump_r, bleed: edge, .. } = &mut shape {
                    *edge = bleed;
                    if !self.bump {
                        *bump_r = 0.0;
                    }
                }
                shape
            }
        }
        .sanitized()
    }
}

/// Oblika dizajna za nalepke na poli.
fn sheet_shape(label: LabelShape) -> Shape {
    let bleed = NEW_BLEED;
    match label {
        LabelShape::Round { diameter } => Shape::Round { diameter, bleed, inner_r: 0.0, open_deg: 0.0, low_r: 0.0 },
        LabelShape::Rect { width, height, corner_r } => Shape::Rect { width, height, corner_r, bleed },
        LabelShape::Ellipse { width, height } => Shape::Ellipse { width, height, bleed },
        LabelShape::Amphora { width } => Shape::Amphora { width, margin: 1.0 },
        LabelShape::Jar { width, height, top_sag, bottom_sag, corner_r, bump_r } => Shape::Jar { width, height, top_sag, bottom_sag, corner_r, bump_r, bleed },
    }
}

#[derive(Default, PartialEq, Clone, Copy)]
enum Step {
    #[default]
    Format,
    Source,
    Name,
}

#[derive(Default)]
struct Wizard {
    step: Step,
    query: String,
    /// oznaka izbrane pole; `None` z `custom_on` pomeni lastne mere
    sheet: Option<String>,
    custom_on: bool,
    custom: Custom,
    /// nalepke so že potiskane: nov dizajn natisne samo besedilo
    overprint: bool,
    /// dizajn, ki ga kopiramo; `None` = prazen
    copy: Option<String>,
    name: String,
    /// čebelar, za katerega je dizajn; `None` = trenutni
    profile: Option<String>,
    error: Option<String>,
    /// polje za ime naj ob naslednjem risanju dobi fokus
    focus_name: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum NameAction {
    Duplicate,
    Rename,
}

enum Dialog {
    Name { action: NameAction, id: String, name: String, error: Option<String> },
    Delete { id: String, name: String },
    New(Box<Wizard>),
    Restore(std::path::PathBuf),
}

#[derive(Default)]
pub struct StartScreen {
    search: String,
    filter: ShapeFilter,
    thumbs: Thumbs,
    dialog: Option<Dialog>,
    /// izbrana skupina dizajnov
    view: DesignGroup,
    /// skupina je pravkar izbrana: njen seznam se začne na vrhu
    to_top: bool,
}

fn number(ui: &mut egui::Ui, label: &str, value: &mut f64, min: f64, max: f64) {
    ui.label(label);
    ui.add_sized(
        [110.0, 32.0],
        egui::DragValue::new(value)
            .range(min..=max)
            .speed(0.1)
            .custom_formatter(|n, _| mm(n))
            .custom_parser(|s| s.trim().replace(',', ".").parse().ok())
            .suffix(" mm"),
    );
    ui.end_row();
}

impl StartScreen {
    /// Odpre čarovnik "Nov dizajn".
    pub fn new_design(&mut self) {
        self.dialog = Some(Dialog::New(Box::default()));
    }

    pub fn ui(&mut self, ctx: &egui::Context, s: &mut Session) -> Option<Request> {
        let mut request = None;
        let frame = egui::Frame::new().fill(theme::PAGE_BG.get()).inner_margin(egui::Margin { left: 24, right: 10, top: 16, bottom: 0 });
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            self.gallery_head(ui, s);
            ui.add_space(4.0);
            // zaradi izposoje: kartice lahko med risanjem odprejo okna (seznam je v skupni lasti, kopije ni)
            let designs = s.designs.clone();
            let ordered = gallery_order(&designs, &s.cfg.recent, &self.search, self.filter, s.cfg.sort_recent);
            let groups = Groups::new(&designs, &ordered, &s.cfg.recent, s.cfg.sort_recent);
            if ui.available_width() >= GROUPS_MIN_W {
                let panel = egui::SidePanel::left("skupine-dizajnov").frame(egui::Frame::new()).exact_width(GROUPS_W).resizable(false).show_separator_line(false);
                panel.show_inside(ui, |ui| self.group_list(ui, &groups));
            } else {
                self.group_combo(ui, &groups);
            }
            egui::CentralPanel::default().frame(egui::Frame::new()).show_inside(ui, |ui| {
                let mut list = egui::ScrollArea::vertical().auto_shrink([false, false]);
                if std::mem::take(&mut self.to_top) {
                    list = list.vertical_scroll_offset(0.0);
                }
                list.show(ui, |ui| self.gallery(ui, s, &groups, &mut request));
            });
        });
        self.dialogs(ctx, s, &mut request);
        request
    }

    /// Naslov, iskanje, gumbi in ploščice z oblikami.
    fn gallery_head(&mut self, ui: &mut egui::Ui, s: &mut Session) {
        ui.horizontal(|ui| {
            theme::title(ui, if s.cfg.advanced { "Izberi dizajn" } else { "Izberi nalepko" });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(14.0);
                // v preprostem načinu je naslednji korak klik na kartico, zato ta gumb ni glavni
                let new = if s.cfg.advanced { theme::primary_button("+ Nov dizajn") } else { theme::button("+ Nov dizajn") };
                if ui.add(new).on_hover_text("Naredi svojo nalepko od začetka ali iz kopije.").clicked() {
                    self.new_design();
                }
                if s.cfg.advanced {
                    import_drawing_button(ui, s, false);
                }
                // menijski gumb enako visok kot veliki gumbi ob njem
                let normal = ui.spacing().interact_size.y;
                ui.spacing_mut().interact_size.y = theme::HIT;
                ui.menu_button("Datoteke...", |ui| self.files_menu(ui, s));
                ui.spacing_mut().interact_size.y = normal;
                let room = ui.available_width() - 20.0;
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add_space(14.0);
                    theme::search(ui, &mut self.search, "Išči, npr. čebela", room.min(300.0));
                });
            });
        });
        ui.add_space(4.0);
        // v ozkem oknu razvrščanje ne gre ob vse ploščice, zato dobi svojo vrsto
        let one_row = ui.available_width() >= CHIPS_AND_SORT_W;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for f in ShapeFilter::ALL {
                if theme::icon_chip(ui, self.filter == f, f.icon(), f.label()).clicked() {
                    self.filter = f;
                }
            }
            if one_row {
                sort_switch(ui, s);
            }
        });
        if !one_row {
            ui.horizontal(|ui| sort_switch(ui, s));
        }
    }

    fn files_menu(&mut self, ui: &mut egui::Ui, s: &mut Session) {
        ui.set_min_width(210.0);
        if ui.button("Uvozi dizajn...").on_hover_text("Doda dizajn iz datoteke.").clicked() {
            ui.close_menu();
            import_design(s);
        }
        if !s.cfg.advanced {
            import_drawing_button(ui, s, true);
        }
        ui.separator();
        if ui.button("Varnostna kopija...").on_hover_text("Vse podatke shrani v eno datoteko, npr. na ključek USB.").clicked() {
            ui.close_menu();
            export_backup(s);
        }
        if ui.button("Obnovi iz kopije...").on_hover_text("Vrne podatke iz datoteke s kopijo.").clicked() {
            ui.close_menu();
            if let Some(path) = rfd::FileDialog::new()
                .set_title("Izberi varnostno kopijo")
                .add_filter("Varnostna kopija", &[package::BACKUP_EXT])
                .pick_file()
            {
                self.dialog = Some(Dialog::Restore(path));
            }
        }
    }

    /// Izbere skupino; njen seznam se pokaže od vrha.
    fn show_group(&mut self, view: DesignGroup) {
        if self.view != view {
            self.view = view;
            self.to_top = true;
        }
    }

    fn views() -> impl Iterator<Item = DesignGroup> {
        [DesignGroup::All, DesignGroup::Own].into_iter().chain(Theme::ALL.into_iter().map(DesignGroup::Theme)).chain([DesignGroup::Preprinted])
    }

    /// Stolpec s skupinami na levi.
    fn group_list(&mut self, ui: &mut egui::Ui, groups: &Groups) {
        // v nizkem oknu stolpec drsi; drsnik se pokaže šele pod miško, da ob karticah ni sive črte
        ui.spacing_mut().scroll = egui::style::ScrollStyle::floating();
        let out = egui::ScrollArea::vertical().id_salt("skupine").auto_shrink([false, false]).show(ui, |ui| {
            // prostor med stolpcem in karticami
            ui.set_max_width(ui.available_width() - 18.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add_space(8.0);
            for view in StartScreen::views() {
                if view == DesignGroup::Theme(Theme::ALL[0]) {
                    ui.add_space(10.0);
                    ui.label(theme::muted("Predloge po slogu").size(theme::HINT));
                    ui.add_space(2.0);
                }
                if view == DesignGroup::Preprinted {
                    ui.add_space(10.0);
                }
                let label = if view == DesignGroup::Preprinted { "Predtiskane ČZS" } else { view.label() };
                if group_row(ui, self.view == view, label, groups.count(view)).on_hover_text(view.label()).clicked() {
                    self.show_group(view);
                }
            }
            ui.add_space(12.0);
        });
        theme::scroll_fade(ui, &out, theme::PAGE_BG);
    }

    /// V ozkem oknu: skupine v spustnem seznamu nad karticami.
    fn group_combo(&mut self, ui: &mut egui::Ui, groups: &Groups) {
        let mut picked = self.view;
        ui.horizontal(|ui| {
            ui.label("Skupina:");
            let text = |view: DesignGroup| format!("{} ({})", view.label(), groups.count(view));
            egui::ComboBox::from_id_salt("skupina-dizajnov").selected_text(text(picked)).width(260.0).height(520.0).show_ui(ui, |ui| {
                for view in StartScreen::views() {
                    ui.selectable_value(&mut picked, view, text(view));
                }
            });
        });
        self.show_group(picked);
    }

    fn gallery(&mut self, ui: &mut egui::Ui, s: &mut Session, groups: &Groups, request: &mut Option<Request>) {
        let searching = !self.search.trim().is_empty();
        let filtering = searching || self.filter != ShapeFilter::All;
        // sličice v pikah zaslona: ostre, a nič večje, kot jih kartica pokaže
        let dots = f64::from(ui.ctx().pixels_per_point());
        self.thumbs.fit(f64::from(THUMB_W) * dots, f64::from(THUMB_H - THUMB_EDGE) * dots);
        // prostor za drsnik na desni
        let room = ui.available_width() - 14.0;
        let columns = (((room + CARD_GAP) / (CARD_W + CARD_GAP)).floor() as usize).max(1);
        let width = (room + CARD_GAP) / columns as f32 - CARD_GAP;
        let view = self.view;
        let empty_own = "Nimaš še svojih dizajnov. Klikni »+ Nov dizajn« ali na kartici predloge izberi »Več - Podvoji...«.";
        // (naslov, dizajni, besedilo praznega razdelka, skupina za »Pokaži vse«)
        let mut sections: Vec<(&str, &[&TemplateEntry], Option<&str>, Option<DesignGroup>)> = Vec::new();
        if view == DesignGroup::All {
            if groups.count(DesignGroup::All) == 0 && filtering {
                ui.add_space(20.0);
                ui.set_max_width(room.min(640.0));
                theme::empty_state(ui, "Noben dizajn se ne ujema z iskanjem in izbrano obliko.");
                return;
            }
            sections.push((RECENT_TITLE, &groups.recent[..groups.recent.len().min(columns)], None, None));
            sections.push((OWN_TITLE, &groups.own, Some(empty_own), Some(DesignGroup::Own)));
            sections.extend(groups.themes.iter().map(|(t, list)| (t.label(), list.as_slice(), None, Some(DesignGroup::Theme(*t)))));
            sections.push((PREPRINTED_TITLE, &groups.preprinted, None, Some(DesignGroup::Preprinted)));
            // brez svojih dizajnov gredo predloge pred prazen razdelek, da jih najmanjše okno pokaže
            if groups.own.is_empty() {
                let empty = sections.remove(1);
                sections.push(empty);
            }
        } else {
            let list = groups.list(view);
            if list.is_empty() && (filtering || view != DesignGroup::Own) {
                theme::section_header(ui, view.label());
                ui.set_max_width(room.min(640.0));
                let text = if filtering { "V tej skupini se noben dizajn ne ujema z iskanjem in izbrano obliko." } else { "V tej skupini ni dizajnov." };
                theme::empty_state(ui, text);
                if filtering && groups.count(DesignGroup::All) > 0 && ui.add(theme::button(format!("Pokaži zadetke v vseh skupinah ({})", groups.count(DesignGroup::All)))).clicked() {
                    self.show_group(DesignGroup::All);
                }
                return;
            }
            sections.push((view.label(), list, Some(empty_own).filter(|_| view == DesignGroup::Own), None));
        }
        for (title, list, empty, more) in sections {
            if list.is_empty() && (empty.is_none() || filtering) {
                continue;
            }
            // v pregledu ima vsaka skupina eno vrsto; iskanje pokaže vse zadetke
            let shown = if more.is_some() && !searching { &list[..list.len().min(columns)] } else { list };
            theme::section_header_with(ui, title, |ui| {
                ui.add_space(14.0);
                let Some(group) = more.filter(|_| shown.len() < list.len()) else { return };
                let link = egui::Button::new(RichText::new(format!("Pokaži vse ({})", list.len())).color(theme::ACCENT).size(theme::BODY)).frame(false);
                if ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("Vsi dizajni v skupini »{title}«.")).clicked() {
                    self.show_group(group);
                }
            });
            if title == PREPRINTED_TITLE {
                let text = "Za pole, ki jih kupiš pri Čebelarski zvezi Slovenije in so že potiskane. Program nanje natisne samo črno besedilo: rok, lot, količino in tvoje podatke.";
                ui.add(egui::Label::new(theme::muted(text)).wrap());
                ui.add_space(4.0);
            }
            if let (true, Some(text)) = (list.is_empty(), empty) {
                ui.scope(|ui| {
                    ui.set_max_width(room.min(760.0));
                    theme::empty_state(ui, text);
                });
            }
            for row in shown.chunks(columns) {
                // vrsta je visoka toliko, kot potrebuje najdaljše ime v njej
                let text = |d: &&TemplateEntry| captions(ui, d, width - 20.0).iter().map(|g| g.size().y).sum::<f32>();
                let card = egui::vec2(width, CARD_H + row.iter().map(text).fold(0.0, f32::max));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = CARD_GAP;
                    for d in row {
                        ui.push_id((title, &d.id), |ui| self.card(ui, card, s, d, title == RECENT_TITLE, request));
                    }
                });
                ui.add_space(CARD_GAP - ui.spacing().item_spacing.y);
            }
        }
        ui.add_space(12.0);
    }

    /// Sličica dizajna za kartico, če je že narisana; sicer se naroči. `visible`: kartica je na zaslonu.
    fn picture(&mut self, ctx: &egui::Context, s: &Session, d: &TemplateEntry, own_data: bool, visible: bool) -> Option<Shown> {
        let fields = if own_data { s.card_fields(d) } else { s.catalogue_fields(d) };
        let place = format!("{}{}", if own_data { "moje/" } else { "katalog/" }, d.id);
        let key = self.thumbs.key_at(&place, &d.template, &fields);
        self.thumbs.ask(ctx, &key, visible, || s.design_work(&d.template, &fields))
    }

    /// `own_data`: na sličici so uporabnikovi podatki, sicer vzorčna vrsta medu iz kataloga.
    fn card(&mut self, ui: &mut egui::Ui, size: egui::Vec2, s: &mut Session, d: &TemplateEntry, own_data: bool, request: &mut Option<Request>) {
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        if !ui.is_rect_visible(rect) {
            // kartice tik nad oknom in pod njim se narišejo vnaprej, da so ob drsenju že pripravljene
            let clip = ui.clip_rect();
            if clip.expand2(egui::vec2(0.0, clip.height() * AHEAD)).intersects(rect) {
                self.picture(ui.ctx(), s, d, own_data, false);
            }
            return;
        }
        // kartica se ob miški nekoliko dvigne, gumb na njej pa postane glavni
        let hovered = ui.rect_contains_pointer(rect);
        let lift = ui.ctx().animate_bool_with_easing(response.id.with("dvig"), hovered, egui::emath::easing::cubic_out);
        let rect = rect.translate(egui::vec2(0.0, -3.0 * lift));
        let radius = f32::from(theme::RADIUS);
        ui.painter().add(theme::lift_shadow(lift).as_shape(rect, theme::RADIUS));
        let stroke = if hovered { egui::Stroke::new(2.0_f32, theme::PRIMARY) } else { egui::Stroke::new(1.0_f32, theme::BORDER) };
        ui.painter().rect(rect, radius, theme::CARD_BG, stroke, egui::StrokeKind::Inside);
        if response.clicked() {
            *request = Some(Request::Open(d.id.clone()));
        }
        // desni klik na kartico: isti meni kot »Več...«
        response.context_menu(|ui| self.card_menu(ui, s, d, request));
        response.on_hover_cursor(egui::CursorIcon::PointingHand);

        let inner = rect.shrink(10.0);
        let picture = egui::Rect::from_min_size(inner.min, egui::vec2(inner.width(), THUMB_H));
        ui.painter().rect_filled(picture, f32::from(theme::RADIUS_SMALL), theme::CANVAS_BG);
        // dokler sličica ni narisana, je na njenem mestu samo podlaga
        if let Some(shown) = self.picture(ui.ctx(), s, d, own_data, true) {
            let size = shown.texture.size_vec2();
            let space = picture.size() - egui::vec2(THUMB_EDGE, THUMB_EDGE);
            let image = egui::Rect::from_center_size(picture.center(), size * (space.x / size.x).min(space.y / size.y));
            egui::Image::new(egui::load::SizedTexture::new(shown.texture.id(), image.size())).tint(shown.tint()).paint_at(ui, image);
        }

        let text = egui::Rect::from_min_max(egui::pos2(inner.left(), picture.bottom() + 8.0), inner.max - egui::vec2(0.0, 2.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(text).layout(egui::Layout::top_down(egui::Align::Min)));
        let ui = &mut child;
        ui.spacing_mut().item_spacing.y = 4.0;
        let [name, shape] = captions(ui, d, inner.width());
        ui.add(egui::Label::new(name).selectable(false)).on_hover_text(&d.name);
        ui.add(egui::Label::new(shape).selectable(false));
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            let row = egui::vec2(ui.available_width(), theme::HIT);
            ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.spacing_mut().interact_size.y = theme::HIT;
                ui.menu_button(RichText::new("Več...").size(theme::BODY), |ui| self.card_menu(ui, s, d, request));
                let text = if s.cfg.advanced { "Odpri" } else { "Izberi" };
                let button = if hovered { theme::primary_button(text) } else { theme::button(text) };
                let wide = egui::vec2(ui.available_width(), theme::HIT);
                if ui.add(button.min_size(wide).font(theme::bold(theme::BODY))).on_hover_text("Uporabi to nalepko.").clicked() {
                    *request = Some(Request::Open(d.id.clone()));
                }
            });
        });
    }

    fn card_menu(&mut self, ui: &mut egui::Ui, s: &mut Session, d: &TemplateEntry, request: &mut Option<Request>) {
        ui.set_min_width(150.0);
        if ui.button("Natisni").on_hover_text("Takoj na tiskanje te nalepke.").clicked() {
            *request = Some(Request::Print(d.id.clone()));
            ui.close_menu();
        }
        if !s.cfg.advanced && ui.button("Uredi oblikovanje").on_hover_text("Barve, pisave, slike in postavitev.").clicked() {
            *request = Some(Request::Edit(d.id.clone()));
            ui.close_menu();
        }
        if ui.button("Podvoji...").on_hover_text("Naredi kopijo, ki jo lahko spreminjaš.").clicked() {
            let name = format!("{} - kopija", d.name);
            self.dialog = Some(Dialog::Name { action: NameAction::Duplicate, id: d.id.clone(), name, error: None });
            ui.close_menu();
        }
        if ui.button("Izvozi dizajn...").on_hover_text("Shrani dizajn v datoteko za drug računalnik.").clicked() {
            ui.close_menu();
            export_design(s, d);
        }
        if d.builtin {
            return;
        }
        if ui.button("Preimenuj...").on_hover_text("Spremeni ime dizajna.").clicked() {
            let name = d.name.clone();
            self.dialog = Some(Dialog::Name { action: NameAction::Rename, id: d.id.clone(), name, error: None });
            ui.close_menu();
        }
        if ui.button(RichText::new("Izbriši").color(theme::RED)).on_hover_text("Prej vpraša; izbris lahko takoj razveljaviš.").clicked() {
            self.dialog = Some(Dialog::Delete { id: d.id.clone(), name: d.name.clone() });
            ui.close_menu();
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context, s: &mut Session, request: &mut Option<Request>) {
        let Some(dialog) = self.dialog.take() else { return };
        // `Some`: okno ostane odprto
        self.dialog = match dialog {
            Dialog::Name { action, id, name, error } => name_dialog(ctx, s, action, id, name, error),
            Dialog::Delete { id, name } => delete_dialog(ctx, s, id, name),
            Dialog::New(wizard) => self.wizard(ctx, s, wizard, request),
            Dialog::Restore(path) => restore_dialog(ctx, s, path),
        };
    }

    fn wizard(&mut self, ctx: &egui::Context, s: &mut Session, mut w: Box<Wizard>, request: &mut Option<Request>) -> Option<Dialog> {
        let title = match w.step {
            Step::Format => "Nov dizajn - 1. Velikost nalepke",
            Step::Source => "Nov dizajn - 2. Kako želiš začeti?",
            Step::Name => "Nov dizajn - 3. Ime in čebelar",
        };
        let sheet = w.sheet.as_ref().filter(|_| !w.custom_on).and_then(|id| s.sheets.iter().find(|x| &x.id == id)).cloned();
        let shape = match &sheet {
            Some(x) => sheet_shape(x.label),
            None => w.custom.shape(),
        };
        // na potiskano polo gre samo besedilo
        let forced = sheet.as_ref().is_some_and(|x| x.preprinted);
        let overprint = forced || w.overprint;
        let chosen = w.custom_on || sheet.is_some();
        // pola, na kateri preverimo, kateri dizajni so prave oblike
        let target = sheet.clone().unwrap_or_else(|| SheetDef::auto_for(&shape));
        let (mut next, mut back, mut cancel, mut create) = (false, false, false, false);
        cancel |= theme::modal(ctx, "nov-dizajn", title, 640.0, |ui| {
            // višina se prilagodi oknu, da gumbi ostanejo vidni
            let height = (ui.ctx().screen_rect().height() - 330.0).clamp(160.0, 440.0);
            match w.step {
                Step::Format => {
                    format_step(ui, s, &mut w, height - 34.0);
                    ui.add_space(12.0);
                    let mut on = overprint;
                    if ui.add_enabled(!forced, egui::Checkbox::new(&mut on, "Nalepke so že potiskane (natisni samo besedilo)")).changed() {
                        w.overprint = on;
                    }
                }
                Step::Source => {
                    ui.label(shape_text(&shape));
                    let empty = if overprint { "Prazen (samo običajni podatki kot besedilo)" } else { "Prazen (belo ozadje in eno besedilo)" };
                    theme::dialog_scroll(ui, height - 30.0, |ui| {
                        if source_row(ui, Tile::Blank, empty, w.copy.is_none()).clicked() {
                            w.copy = None;
                        }
                        ui.add_space(4.0);
                        ui.label("Kopija dizajna enake oblike:");
                        let mut none = true;
                        for d in s.designs.iter().filter(|d| target.fits(&d.template.shape) && d.template.overprint.is_some() == overprint) {
                            none = false;
                            let fields = s.card_fields(d);
                            let key = self.thumbs.key_at(&format!("moje/{}", d.id), &d.template, &fields);
                            let picture = self.thumbs.ask(ui.ctx(), &key, true, || s.design_work(&d.template, &fields));
                            if source_row(ui, picture.as_ref().map_or(Tile::Waiting, Tile::Picture), &d.name, w.copy.as_ref() == Some(&d.id)).clicked() {
                                w.copy = Some(d.id.clone());
                            }
                        }
                        if none {
                            ui.label(theme::muted("Ni dizajna te oblike."));
                        }
                    });
                }
                Step::Name => {
                    ui.label(shape_text(&shape));
                    ui.label("Ime dizajna");
                    let field = ui.add(theme::input(&mut w.name, ""));
                    if std::mem::take(&mut w.focus_name) {
                        field.request_focus();
                    }
                    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    create = enter && !w.name.trim().is_empty();
                    ui.add_space(6.0);
                    ui.label("Čebelar, čigar podatki bodo na nalepki");
                    let current = w.profile.clone().unwrap_or_else(|| s.cfg.fields.profile.clone());
                    match profiles::picker(ui, "cebelar-novega", &s.cfg, &current) {
                        Some(Pick::Use(id)) => w.profile = Some(id),
                        Some(Pick::Open(window)) => s.window = Some(window),
                        None => {}
                    }
                }
            }
            if let Some(e) = &w.error {
                theme::notice(ui, theme::Tone::Error, e);
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                cancel = ui.add(theme::quiet_button("Prekliči")).clicked();
                if w.step != Step::Format {
                    back = ui.add(theme::button("Nazaj")).clicked();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match w.step {
                    Step::Name => create |= ui.add_enabled(!w.name.trim().is_empty(), theme::primary_button("Ustvari")).clicked(),
                    _ => {
                        const WHY: &str = "Najprej izberi polo na seznamu.";
                        next = ui.add_enabled(chosen, theme::primary_button("Naprej")).on_disabled_hover_text(WHY).clicked();
                        if !chosen {
                            ui.label(theme::muted(WHY));
                        }
                    }
                });
            });
        });
        if cancel {
            return None;
        }
        if next {
            if w.step == Step::Format {
                // prej izbrana kopija morda ni več prave oblike
                w.copy = None;
                w.step = Step::Source;
            } else {
                w.step = Step::Name;
                w.focus_name = true;
            }
        }
        if back {
            w.step = if w.step == Step::Name { Step::Source } else { Step::Format };
            w.error = None;
        }
        if create {
            let template = match w.copy.as_ref().and_then(|id| s.design(id)) {
                Some(d) => d.template.clone(),
                None if overprint => blank_overprint(shape, w.name.trim(), sheet.as_ref().map_or("", |x| x.id.as_str())),
                None => blank(shape, w.name.trim()),
            };
            match s.store.save_template(&w.name, &template) {
                Ok(id) => {
                    if let Some(x) = sheet {
                        s.cfg.sheet_id = x.id;
                    }
                    s.reload_designs();
                    let profile = w.profile.take().unwrap_or_else(|| s.cfg.fields.profile.clone());
                    s.cfg.assign_profile(&id, &profile);
                    *request = Some(Request::Edit(id));
                    return None;
                }
                Err(e) => w.error = Some(e),
            }
        }
        Some(Dialog::New(w))
    }
}

/// Sličica v vrstici izbire.
enum Tile<'a> {
    /// prazen dizajn: bel list
    Blank,
    /// sličica se še riše: samo podlaga
    Waiting,
    Picture(&'a Shown),
}

/// Vrstica izbire, iz česa nastane nov dizajn: izbirnik, sličica in ime.
fn source_row(ui: &mut egui::Ui, picture: Tile, name: &str, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 56.0), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, selected, name));
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if selected || response.hovered() || response.has_focus() {
            let fill = if selected { theme::ACCENT_SOFT } else { theme::SUNK };
            p.rect_filled(rect, f32::from(theme::RADIUS_SMALL), fill);
        }
        let dot = egui::pos2(rect.left() + 18.0, rect.center().y);
        p.circle(dot, 9.0, theme::CARD_BG, egui::Stroke::new(1.5_f32, if selected { theme::ACCENT } else { theme::EDGE }));
        if selected {
            p.circle_filled(dot, 5.0, theme::ACCENT);
        }
        let tile = egui::Rect::from_min_size(egui::pos2(rect.left() + 38.0, rect.center().y - 22.0), egui::vec2(44.0, 44.0));
        p.rect_filled(tile, 6.0, theme::CANVAS_BG);
        match picture {
            Tile::Picture(shown) => {
                let size = shown.texture.size_vec2();
                let image = egui::Rect::from_center_size(tile.center(), size * (38.0 / size.x.max(size.y)));
                egui::Image::new(egui::load::SizedTexture::new(shown.texture.id(), image.size())).tint(shown.tint()).paint_at(ui, image);
            }
            Tile::Waiting => {}
            Tile::Blank => {
                p.rect(tile.shrink(7.0), 2.0, egui::Color32::WHITE, egui::Stroke::new(1.0_f32, theme::EDGE), egui::StrokeKind::Inside);
            }
        }
        let font = if selected { theme::bold(theme::BODY) } else { egui::FontId::proportional(theme::BODY) };
        ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())).text(egui::pos2(tile.right() + 12.0, rect.center().y), egui::Align2::LEFT_CENTER, name, font, theme::TEXT.get());
    }
    response
}

/// Prvi korak čarovnika: seznam pol z iskanjem ali lastne mere.
fn format_step(ui: &mut egui::Ui, s: &Session, w: &mut Wizard, height: f32) {
    ui.horizontal(|ui| {
        theme::segmented(ui, &mut w.custom_on, &[(false, "Pole z nalepkami"), (true, "Po meri")]);
    });
    if w.custom_on {
        // enaka višina kot seznam pol, da gumbi pri preklopu ne skačejo
        let top = ui.cursor().top();
        let c = &mut w.custom;
        ui.horizontal(|ui| {
            theme::choice(ui, &mut c.kind, CustomKind::Round, "Okrogla");
            theme::choice(ui, &mut c.kind, CustomKind::Rect, "Pravokotna");
            theme::choice(ui, &mut c.kind, CustomKind::Ellipse, "Ovalna");
            theme::choice(ui, &mut c.kind, CustomKind::Amphora, "Amfora");
            theme::choice(ui, &mut c.kind, CustomKind::Jar, "Kozarec");
        });
        egui::Grid::new("mere-nalepke").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| match c.kind {
            CustomKind::Round => {
                number(ui, "Premer", &mut c.diameter, 10.0, 200.0);
                number(ui, "Preliv", &mut c.bleed, 0.0, 10.0);
            }
            CustomKind::Rect | CustomKind::Ellipse => {
                number(ui, "Širina", &mut c.width, 10.0, 200.0);
                number(ui, "Višina", &mut c.height, 10.0, 287.0);
                if c.kind == CustomKind::Rect {
                    number(ui, "Zaobljenost vogalov", &mut c.corner_r, 0.0, 50.0);
                }
                number(ui, "Preliv", &mut c.bleed, 0.0, 10.0);
            }
            CustomKind::Amphora => number(ui, "Širina med zgornjima vogaloma", &mut c.amphora, 30.0, 120.0),
            CustomKind::Jar => {
                ui.label("Velikost kozarca");
                theme::combo("velikost-kozarca").width(240.0).selected_text(JAR_SIZES[c.jar.min(JAR_SIZES.len() - 1)].0).show_ui(ui, |ui| {
                    for (i, (name, _)) in JAR_SIZES.iter().enumerate() {
                        ui.selectable_value(&mut c.jar, i, *name);
                    }
                });
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut c.bump, "Z izboklino zgoraj");
                ui.end_row();
                number(ui, "Preliv", &mut c.bleed, 0.0, 10.0);
            }
        });
        ui.add_space((height - (ui.cursor().top() - top)).max(0.0));
        return;
    }
    theme::search(ui, &mut w.query, "Išči po kodi, proizvajalcu ali velikosti, npr. L7160 ali 60", f32::INFINITY);
    let found = filter_sheets(&s.sheets, &w.query);
    let frame = egui::Frame::new().stroke(egui::Stroke::new(1.0_f32, theme::BORDER)).corner_radius(theme::RADIUS_SMALL).inner_margin(6.0);
    frame.show(ui, |ui| sheet_list(ui, s, w, &found, height - 104.0));
}

/// Stolpci seznama pol (odmik in širina) z naslovi.
const SHEET_COLUMNS: [(f32, f32, &str); 4] = [(8.0, 160.0, "Koda"), (176.0, 150.0, "Velikost"), (334.0, 100.0, "Na listu"), (442.0, 170.0, "Proizvajalec")];

fn sheet_list(ui: &mut egui::Ui, s: &Session, w: &mut Wizard, found: &[usize], height: f32) {
    let (head, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 20.0), egui::Sense::hover());
    for (left, _, title) in SHEET_COLUMNS {
        let at = egui::pos2(head.left() + left, head.center().y);
        ui.painter().text(at, egui::Align2::LEFT_CENTER, title, theme::bold(theme::HINT), theme::MUTED.get());
    }
    egui::ScrollArea::vertical().min_scrolled_height(height).max_height(height).auto_shrink([false, false]).show(ui, |ui| {
        if found.is_empty() {
            ui.label("Nobena pola se ne ujema. Izberi »Po meri«.");
        }
        let kind = |l: &LabelShape| match l {
            LabelShape::Round { .. } => 0,
            LabelShape::Rect { .. } => 1,
            LabelShape::Ellipse { .. } => 2,
            LabelShape::Amphora { .. } => 3,
            LabelShape::Jar { .. } => 4,
        };
        for (group, title) in ["Okrogle", "Pravokotne", "Ovalne", "Amfora", "Kozarci"].iter().enumerate() {
            let rows: Vec<&SheetDef> = found.iter().map(|i| &s.sheets[*i]).filter(|x| kind(&x.label) == group).collect();
            if rows.is_empty() {
                continue;
            }
            ui.label(RichText::new(*title).font(theme::bold(theme::BODY)));
            for x in rows {
                if sheet_row(ui, x, w.sheet.as_deref() == Some(x.id.as_str())).clicked() {
                    w.sheet = Some(x.id.clone());
                }
            }
        }
    });
}

pub(super) fn sheet_row(ui: &mut egui::Ui, x: &SheetDef, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width() - 14.0, 34.0), egui::Sense::click());
    if selected || response.hovered() {
        let fill = if selected { theme::ACCENT_SOFT } else { theme::SUNK };
        ui.painter().rect_filled(rect, f32::from(theme::RADIUS_SMALL), fill);
    }
    let (w, h) = x.label.size();
    let size = if matches!(x.label, LabelShape::Round { .. }) { format!("Ø{} mm", mm(w)) } else { format!("{} x {} mm", mm(w), mm(h)) };
    let code = if x.code.is_empty() { &x.id } else { &x.code };
    let texts = [code.as_str(), &size, &format!("{} na list", x.capacity()), &x.vendor];
    for ((left, width, _), text) in SHEET_COLUMNS.into_iter().zip(texts) {
        let cell = egui::Rect::from_min_size(rect.min + egui::vec2(left, 0.0), egui::vec2(width, rect.height()));
        let font = if selected { theme::bold(16.0) } else { egui::FontId::proportional(16.0) };
        ui.painter().with_clip_rect(cell.intersect(ui.clip_rect())).text(
            cell.left_center(),
            egui::Align2::LEFT_CENTER,
            text,
            font,
            theme::TEXT.get(),
        );
    }
    response
}

/// Uvoz risbe: v naprednem načinu gumb na zaslonu, v preprostem v meniju »Datoteke...«.
fn import_drawing_button(ui: &mut egui::Ui, s: &mut Session, menu: bool) {
    const TEXT: &str = "Uvozi SVG, AI ali PDF...";
    let button = if menu { ui.button(TEXT) } else { ui.add(theme::button(TEXT)) };
    if button.on_hover_text("Iz risbe (SVG, AI ali PDF) naredi nov dizajn, ki ga lahko urejaš.").clicked() {
        if menu {
            ui.close_menu();
        }
        crate::app::import_dialog::pick(s);
    }
}

fn name_dialog(ctx: &egui::Context, s: &mut Session, action: NameAction, id: String, mut name: String, mut error: Option<String>) -> Option<Dialog> {
    let title = if action == NameAction::Duplicate { "Podvoji dizajn" } else { "Preimenuj dizajn" };
    let (mut save, mut cancel) = (false, false);
    cancel |= theme::modal(ctx, "ime-dizajna", title, 460.0, |ui| {
        ui.label("Ime");
        let field = ui.add(theme::input(&mut name, ""));
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if let Some(e) = &error {
            theme::notice(ui, theme::Tone::Error, e);
        }
        theme::actions(ui, |ui| {
            let filled = !name.trim().is_empty();
            save = ui.add_enabled(filled, theme::primary_button("Shrani")).clicked() || (enter && filled);
            cancel = ui.add(theme::button("Prekliči")).clicked();
        });
    });
    if cancel {
        return None;
    }
    if save {
        let result = match action {
            NameAction::Duplicate => s.duplicate_design(&id, &name),
            NameAction::Rename => s.rename_design(&id, &name),
        };
        match result {
            Ok(_) => return None,
            Err(e) => error = Some(e),
        }
    }
    Some(Dialog::Name { action, id, name, error })
}

fn delete_dialog(ctx: &egui::Context, s: &mut Session, id: String, name: String) -> Option<Dialog> {
    let (mut ok, mut cancel) = (false, false);
    cancel |= theme::modal(ctx, "izbris-dizajna", "Izbriši dizajn", 460.0, |ui| {
        ui.add(egui::Label::new(format!("Izbrišem dizajn »{name}«? Takoj po izbrisu ga lahko še vrneš z gumbom »Razveljavi«.")).wrap());
        theme::actions(ui, |ui| {
            ok = ui.add(theme::danger_button("Izbriši")).clicked();
            cancel = ui.add(theme::button("Prekliči")).clicked();
        });
    });
    if ok {
        if let Err(e) = s.delete_design(&id) {
            s.error = Some(e);
        }
        return None;
    }
    (!cancel).then_some(Dialog::Delete { id, name })
}

fn save_dialog(title: &str, kind: &str, ext: &str, name: &str) -> Option<std::path::PathBuf> {
    let mut path = rfd::FileDialog::new().set_title(title).add_filter(kind, &[ext]).set_file_name(name).save_file()?;
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)) {
        let mut full = path.into_os_string();
        full.push(format!(".{ext}"));
        path = full.into();
    }
    Some(path)
}

fn export_design(s: &mut Session, d: &TemplateEntry) {
    let name = format!("{}.{}", super::safe_file_name(&d.name, "dizajn").trim_end_matches(".pdf"), package::DESIGN_EXT);
    let Some(path) = save_dialog("Izvozi dizajn", "Dizajn nalepke", package::DESIGN_EXT, &name) else { return };
    let result = package::export_design(&s.store, &d.template)
        .and_then(|text| write_atomic(&path, text.as_bytes()).map_err(|_| "Datoteke ni mogoče zapisati.".into()));
    match result {
        Ok(()) => s.toast = Some("Dizajn je izvožen.".into()),
        Err(e) => s.error = Some(e),
    }
}

fn import_design(s: &mut Session) {
    let Some(path) = rfd::FileDialog::new()
        .set_title("Uvozi dizajn")
        .add_filter("Dizajn nalepke", &[package::DESIGN_EXT])
        .pick_file()
    else {
        return;
    };
    let result = read_limited(&path, package::MAX_PACKAGE_BYTES)
        .map_err(|_| "Datoteke ni mogoče prebrati ali je prevelika (največ 40 MB).".to_string())
        .and_then(|b| package::import_design(&s.store, &b));
    match result {
        Ok(_) => {
            s.reload_designs();
            s.toast = Some("Dizajn je uvožen med tvoje dizajne.".into());
        }
        Err(e) => s.error = Some(e),
    }
}

fn export_backup(s: &mut Session) {
    let name = format!("medene-nalepke-{}.{}", crate::model::Date::today().short(), package::BACKUP_EXT);
    let Some(path) = save_dialog("Shrani varnostno kopijo", "Varnostna kopija", package::BACKUP_EXT, &name) else { return };
    let result = package::export_backup(&s.store, &s.cfg)
        .and_then(|text| write_atomic(&path, text.as_bytes()).map_err(|_| "Datoteke ni mogoče zapisati.".into()));
    match result {
        Ok(()) => s.toast = Some("Varnostna kopija je shranjena.".into()),
        Err(e) => s.error = Some(e),
    }
}

fn restore_dialog(ctx: &egui::Context, s: &mut Session, path: std::path::PathBuf) -> Option<Dialog> {
    let (mut ok, mut cancel) = (false, false);
    cancel |= theme::modal(ctx, "obnovi", "Obnovi iz kopije", 480.0, |ui| {
        ui.add(egui::Label::new("Nastavitve, vsebine in dnevnik se zamenjajo s tistimi iz kopije, dizajni z enakim imenom se prepišejo. Odprt dizajn se zapre. Zdajšnje stanje se prej shrani med samodejne kopije.").wrap());
        theme::actions(ui, |ui| {
            ok = ui.add(theme::primary_button("Obnovi")).clicked();
            cancel = ui.add(theme::button("Prekliči")).clicked();
        });
    });
    if ok {
        if let Err(e) = s.restore_backup(&path) {
            s.error = Some(e);
        }
        return None;
    }
    (!cancel).then_some(Dialog::Restore(path))
}
