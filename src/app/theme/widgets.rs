//! Skupni gradniki: gumbi, kartice, obvestila, koraki in okna.
use super::art;
use super::icons::{self, Icon};
use super::palette::*;
use super::{bold, display, lift_shadow, BODY, DIALOG_TITLE, HINT, HIT, LABEL, RADIUS, RADIUS_LARGE, RADIUS_SMALL, SECTION};
use eframe::egui::{
    self, lerp, pos2, vec2, Align, Color32, CornerRadius, FontId, Label, Layout, Margin, Rect, Response, RichText, Sense, Stroke, StrokeKind, TextStyle, Ui, Vec2, Widget,
    WidgetInfo, WidgetType,
};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Primary,
    Secondary,
    Quiet,
    Danger,
    Header,
}

/// Višina spodnjega roba glavnega gumba; ob pritisku se gumb za toliko ugrezne.
const LIP: f32 = 3.0;

/// Velik gumb. `min_size` in `ui.add_enabled` delujeta kot pri `egui::Button`.
pub struct Btn {
    text: String,
    kind: Kind,
    min: Vec2,
    icon: Option<Icon>,
    font: Option<FontId>,
    /// napis na levi in puščica na desni: gumb odpre izbiro
    drop: bool,
}

impl Btn {
    fn new(text: impl Into<String>, kind: Kind, min: Vec2) -> Btn {
        Btn { text: text.into(), kind, min, icon: None, font: None, drop: false }
    }

    pub fn min_size(mut self, min: Vec2) -> Btn {
        self.min = min;
        self
    }

    /// Ikona pred napisom.
    pub fn icon(mut self, icon: Icon) -> Btn {
        self.icon = Some(icon);
        self
    }

    /// Videz izbirnika (za izbiro, ki se odpre v oknu).
    pub fn picker(mut self) -> Btn {
        self.drop = true;
        self
    }

    pub fn font(mut self, font: FontId) -> Btn {
        self.font = Some(font);
        self
    }
}

/// Barva med `a` in `b`.
fn mix(a: Token, b: Token, t: f32) -> Color32 {
    a.get().lerp_to_gamma(b.get(), t)
}

/// Obroč okoli gradnika, na katerem je tipkovnica.
fn focus_ring(ui: &Ui, resp: &Response, rect: Rect, radius: f32) {
    if resp.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), radius + 2.0, Stroke::new(2.0_f32, ACCENT), StrokeKind::Outside);
    }
}

impl Widget for Btn {
    fn ui(self, ui: &mut Ui) -> Response {
        let Btn { text, kind, min, icon, font, drop } = self;
        let strong = matches!(kind, Kind::Primary | Kind::Danger);
        let font = font.unwrap_or_else(|| if strong { bold(LABEL) } else { TextStyle::Button.resolve(ui.style()) });
        let on = ui.is_enabled();
        let color: Color32 = match kind {
            _ if !on => MUTED,
            Kind::Primary => ON_PRIMARY,
            Kind::Danger => Token::OnDanger,
            Kind::Quiet => ACCENT,
            Kind::Header => Token::OnHeader,
            Kind::Secondary => TEXT,
        }
        .into();
        let pad = if strong { ui.spacing().button_padding.max(vec2(18.0, 8.0)) } else { ui.spacing().button_padding };
        let side = (font.size * 0.95).round();
        let extra = icon.map_or(0.0, |_| side + 8.0);
        // puščica: 15 px, 14 px od desnega roba, spredaj 8 px razmika
        let arrow = if drop { (15.0 + 14.0 + 8.0 - pad.x).max(0.0) } else { 0.0 };
        // v navpični postavitvi gre dolg napis v novo vrstico
        let room = if ui.layout().is_vertical() { (ui.available_width() - 2.0 * pad.x - extra - arrow).max(40.0) } else { f32::INFINITY };
        let galley = ui.painter().layout(text.clone(), font, color, room);
        let content = vec2(galley.size().x + extra + arrow, galley.size().y);
        let (rect, resp) = ui.allocate_exact_size((content + 2.0 * pad).max(min), Sense::click());
        resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, on, &text));
        if !ui.is_rect_visible(rect) {
            return resp;
        }
        let over = ui.ctx().animate_bool_with_easing(resp.id.with("nad"), resp.hovered() || resp.has_focus(), egui::emath::easing::cubic_out);
        let down = resp.is_pointer_button_down_on();
        let radius = CornerRadius::same(RADIUS_SMALL);
        let p = ui.painter();
        let mut face = rect;
        match kind {
            Kind::Primary | Kind::Danger if on => {
                let (fill, hover, lip) = if kind == Kind::Primary { (PRIMARY, Token::PrimaryHover, Token::PrimaryDeep) } else { (Token::Danger, Token::Danger, Token::Header) };
                let sink = if down { LIP - 1.0 } else { 0.0 };
                p.rect_filled(Rect::from_min_max(pos2(rect.left(), rect.top() + LIP), rect.max), radius, lip);
                face = Rect::from_min_max(pos2(rect.left(), rect.top() + sink), pos2(rect.right(), rect.bottom() - LIP + sink));
                p.rect_filled(face, radius, mix(fill, hover, over));
            }
            Kind::Primary | Kind::Danger => {
                p.rect(rect, radius, SUNK, Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
            }
            Kind::Secondary => {
                let fill = if on { mix(CARD_BG, ACCENT_SOFT, if down { 1.0 } else { over * 0.75 }) } else { SUNK.get() };
                let edge = if on { mix(EDGE, Token::PrimaryDeep, over) } else { BORDER.get() };
                p.rect(rect, radius, fill, Stroke::new(1.0_f32, edge), StrokeKind::Inside);
            }
            Kind::Quiet => {
                p.rect_filled(rect, radius, ACCENT_SOFT.get().gamma_multiply(over));
            }
            Kind::Header => {
                p.rect(rect, radius, mix(Token::Header, Token::HeaderRaised, lerp(0.7..=1.0, over)), Stroke::new(1.0_f32, mix(Token::HeaderLine, PRIMARY, over)), StrokeKind::Inside);
            }
        }
        let mut start = face.center() - content / 2.0;
        if drop {
            start.x = face.left() + pad.x;
            let at = pos2(face.right() - 14.0 - 7.5, face.center().y);
            icons::paint(p, Rect::from_center_size(at, Vec2::splat(15.0)), Icon::Down, color);
        }
        if let Some(icon) = icon {
            icons::paint(p, Rect::from_center_size(pos2(start.x + side / 2.0, face.center().y), Vec2::splat(side)), icon, color);
        }
        p.galley(pos2(start.x + extra, start.y), galley, color);
        focus_ring(ui, &resp, rect, f32::from(RADIUS_SMALL));
        resp
    }
}

/// Glavni gumb zaslona: medena barva, samo za naslednji korak.
pub fn primary_button(text: impl Into<String>) -> Btn {
    Btn::new(text, Kind::Primary, vec2(130.0, HIT + LIP))
}

/// Navaden velik gumb.
pub fn button(text: impl Into<String>) -> Btn {
    Btn::new(text, Kind::Secondary, vec2(110.0, HIT))
}

/// Tih gumb brez roba za stranske poti.
pub fn quiet_button(text: impl Into<String>) -> Btn {
    Btn::new(text, Kind::Quiet, vec2(60.0, HIT))
}

/// Potrditev izbrisa.
pub fn danger_button(text: impl Into<String>) -> Btn {
    Btn::new(text, Kind::Danger, vec2(130.0, HIT + LIP))
}

/// Gumb na temnem vrhu okna.
pub fn header_button(text: impl Into<String>) -> Btn {
    Btn::new(text, Kind::Header, vec2(80.0, HIT))
}

/// Kvadraten gumb za eno manj ali več.
pub fn step_button(icon: Icon) -> IconBtn {
    IconBtn { icon, name: "" }
}

pub struct IconBtn {
    icon: Icon,
    name: &'static str,
}

impl IconBtn {
    pub fn named(mut self, name: &'static str) -> IconBtn {
        self.name = name;
        self
    }
}

impl Widget for IconBtn {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(HIT), Sense::click());
        resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), self.name));
        let on = ui.is_enabled();
        let over = ui.ctx().animate_bool(resp.id.with("nad"), resp.hovered());
        let (fill, edge) = if on { (mix(CARD_BG, ACCENT_SOFT, over), mix(EDGE, Token::PrimaryDeep, over)) } else { (SUNK.get(), BORDER.get()) };
        ui.painter().rect(rect, f32::from(RADIUS_SMALL), fill, Stroke::new(1.0_f32, edge), StrokeKind::Inside);
        icons::paint(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(16.0)), self.icon, if on { TEXT } else { FAINT });
        focus_ring(ui, &resp, rect, f32::from(RADIUS_SMALL));
        resp
    }
}

/// Izbira v obliki ploščice; izbrana je medena.
pub fn chip(ui: &mut Ui, selected: bool, text: impl Into<String>) -> Response {
    icon_chip(ui, selected, None, text)
}

pub fn icon_chip(ui: &mut Ui, selected: bool, icon: Option<Icon>, text: impl Into<String>) -> Response {
    let text = text.into();
    let on = ui.is_enabled();
    let color: Color32 = if !on { MUTED } else if selected { ACCENT } else { TEXT }.into();
    // velikost za obe debelini, da se ploščice ob izbiri ne premaknejo
    let size = TextStyle::Button.resolve(ui.style()).size.min(BODY);
    let wide = ui.painter().layout_no_wrap(text.clone(), bold(size), color);
    let galley = if selected { wide.clone() } else { ui.painter().layout_no_wrap(text.clone(), FontId::proportional(size), color) };
    let extra = icon.map_or(0.0, |_| 25.0);
    let height = ui.spacing().interact_size.y.max(32.0);
    // v gostih ploščah urejevalnika je ploščica ožja
    let pad = if ui.spacing().interact_size.y < 30.0 { 19.0 } else { 26.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(wide.size().x + extra + pad, height), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, on, selected, &text));
    if ui.is_rect_visible(rect) {
        let over = ui.ctx().animate_bool(resp.id.with("nad"), resp.hovered());
        let (fill, edge) = if selected {
            (ACCENT_SOFT.get(), Stroke::new(1.5_f32, Token::PrimaryDeep))
        } else {
            (mix(CARD_BG, ACCENT_SOFT, over * 0.6), Stroke::new(1.0_f32, mix(EDGE, Token::PrimaryDeep, over)))
        };
        let radius = height / 2.0;
        ui.painter().rect(rect, radius, fill, edge, StrokeKind::Inside);
        if let Some(icon) = icon {
            icons::paint(ui.painter(), Rect::from_center_size(pos2(rect.left() + 21.0, rect.center().y), Vec2::splat(17.0)), icon, color);
        }
        let middle = pos2(rect.center().x + extra / 2.0, rect.center().y);
        ui.painter().galley(middle - galley.size() / 2.0, galley, color);
        focus_ring(ui, &resp, rect, radius);
    }
    resp
}

/// Ploščica, ki nastavi vrednost.
pub fn choice<T: PartialEq>(ui: &mut Ui, value: &mut T, this: T, text: impl Into<String>) -> Response {
    let mut resp = chip(ui, *value == this, text);
    if resp.clicked() && *value != this {
        *value = this;
        resp.mark_changed();
    }
    resp
}

/// Preklopnik med nekaj pogledi v skupnem žlebu.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) {
    const EDGE_GAP: f32 = 3.0;
    let widths: Vec<f32> = options.iter().map(|(_, text)| ui.painter().layout_no_wrap(text.to_string(), bold(BODY), Color32::BLACK).size().x + 24.0).collect();
    let height = ui.spacing().interact_size.y.max(34.0);
    let (track, _) = ui.allocate_exact_size(vec2(widths.iter().sum::<f32>() + 2.0 * EDGE_GAP, height + 2.0 * EDGE_GAP), Sense::hover());
    let radius = f32::from(RADIUS_SMALL + 1);
    ui.painter().rect(track, radius + EDGE_GAP, SUNK, Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
    let mut left = track.left() + EDGE_GAP;
    for ((this, text), width) in options.iter().zip(widths) {
        let rect = Rect::from_min_size(pos2(left, track.top() + EDGE_GAP), vec2(width, height));
        left += width;
        let resp = ui.interact(rect, ui.id().with(("preklopnik", *text)), Sense::click());
        let selected = value == this;
        resp.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, ui.is_enabled(), selected, *text));
        if selected {
            ui.painter().add(lift_shadow(0.0).as_shape(rect, RADIUS_SMALL + 1));
            ui.painter().rect_filled(rect, radius, CARD_BG);
            let mark = Rect::from_center_size(pos2(rect.center().x, rect.bottom() - 3.0), vec2(width - 24.0, 2.5));
            ui.painter().rect_filled(mark, 1.0, PRIMARY);
        } else if resp.hovered() {
            ui.painter().rect_filled(rect, radius, CARD_BG.get().gamma_multiply(0.6));
        }
        let color: Color32 = if selected { TEXT } else { MUTED }.into();
        let font = if selected { bold(BODY) } else { FontId::proportional(BODY) };
        let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
        focus_ring(ui, &resp, rect, radius);
        if resp.clicked() {
            *value = *this;
        }
    }
}

/// Stanje koraka v vrhu okna.
#[derive(Clone, Copy, PartialEq)]
pub enum StepState {
    Done,
    Current,
    Next,
}

/// Korak v vrhu okna: številka v celici satovja in ime. `text` se začne s številko;
/// stranska pot (brez številke) ima v celici ikono svinčnika.
pub fn step(ui: &mut Ui, text: &str, state: StepState, enabled: bool) -> Response {
    const CELL: f32 = 15.0;
    let current = state == StepState::Current;
    let ink: Color32 = match state {
        StepState::Current => ON_PRIMARY,
        _ if enabled => Token::OnHeader,
        _ => Token::OnHeaderMuted,
    }
    .into();
    let (number, name) = match text.split_once(' ') {
        Some((n, rest)) if n.parse::<u8>().is_ok() => (n, rest),
        _ => ("", text),
    };
    let font = bold(LABEL);
    let format = |color| egui::TextFormat::simple(font.clone(), color);
    // en sam napis »1 Izberi«, da ga bralnik zaslona prebere v celoti
    let mut job = egui::text::LayoutJob::default();
    if !number.is_empty() {
        let digit: Color32 = if state == StepState::Done && enabled { ON_PRIMARY.into() } else { ink };
        job.append(number, 0.0, format(digit));
        job.append(" ", 10.0, format(ink));
    }
    job.append(name, 0.0, format(ink));
    let galley = ui.fonts(|f| f.layout_job(job));
    let digit = if number.is_empty() { 0.0 } else { ui.painter().layout_no_wrap(number.into(), font, ink).size().x };
    // levi rob napisa, da je številka na sredini celice
    let indent = if number.is_empty() { 10.0 + 2.0 * CELL + 5.0 } else { 10.0 + CELL - digit / 2.0 };
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(indent + galley.size().x + 16.0, HIT + 4.0), sense);
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Button, enabled, current, text));
    let p = ui.painter();
    let lit = ui.ctx().animate_bool_with_easing(egui::Id::new(("korak", name)), current, egui::emath::easing::cubic_out);
    let over = ui.ctx().animate_bool(resp.id.with("nad"), enabled && resp.hovered());
    let radius = rect.height() / 2.0;
    p.rect_filled(rect, radius, Token::HeaderRaised.get().gamma_multiply(over));
    p.rect_filled(rect, radius, PRIMARY.get().gamma_multiply(lit));
    let centre = pos2(rect.left() + 10.0 + CELL, rect.center().y);
    let (fill, edge) = match state {
        StepState::Current => (Token::PrimaryHover.get(), ON_PRIMARY.get()),
        StepState::Done if enabled => (PRIMARY.get(), PRIMARY.get()),
        // opravljen, a zdaj nedosegljiv korak ni videti kot gumb
        StepState::Done => (Token::HeaderRaised.get(), Token::HeaderLine.get()),
        StepState::Next => (Token::HeaderRaised.get(), if enabled { Token::OnHeaderMuted.get() } else { Token::HeaderLine.get() }),
    };
    art::cell(p, centre, CELL, fill, Stroke::new(1.5_f32, edge));
    if number.is_empty() {
        icons::paint(p, Rect::from_center_size(centre, Vec2::splat(14.0)), Icon::Pencil, ink);
    }
    p.galley(pos2(rect.left() + indent, rect.center().y - galley.size().y / 2.0), galley, ink);
    if resp.has_focus() {
        p.rect_stroke(rect, radius, Stroke::new(2.0_f32, Token::OnHeader), StrokeKind::Outside);
    }
    resp.on_hover_cursor(if enabled { egui::CursorIcon::PointingHand } else { egui::CursorIcon::Default })
}

/// Črta med korakoma; medena, ko je korak za njo dosežen.
pub fn step_line(ui: &mut Ui, reached: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(18.0, HIT), Sense::hover());
    let color = if reached { PRIMARY } else { Token::HeaderLine };
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(2.0_f32, color));
}

/// Naslov zaslona.
pub fn title(ui: &mut Ui, text: &str) -> Response {
    ui.add(Label::new(RichText::new(text).font(display(super::TITLE))).wrap())
}

/// Naslov razdelka s celico satovja.
pub fn section_header(ui: &mut Ui, title: &str) {
    section_header_with(ui, title, |_| {});
}

/// Naslov razdelka; `right` nariše, kar sodi na desni konec iste vrste (npr. povezavo »Pokaži vse«).
pub fn section_header_with(ui: &mut Ui, title: &str, right: impl FnOnce(&mut Ui)) {
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 9.0;
        let (rect, _) = ui.allocate_exact_size(vec2(14.0, 24.0), Sense::hover());
        art::cell(ui.painter(), rect.center(), 7.5, PRIMARY, Stroke::new(1.5_f32, Token::PrimaryDeep));
        ui.label(RichText::new(title).font(display(SECTION)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
    });
    ui.add_space(2.0);
}

/// Oznaka nad poljem.
pub fn field_label(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.add(Label::new(RichText::new(text).font(bold(LABEL))).wrap());
}

/// Namig v praznem polju: egui ga sicer riše preblede (v svetlem videzu 3,3 : 1).
pub fn placeholder(text: &str) -> RichText {
    RichText::new(text).color(MUTED)
}

/// Vrstica z vprašanjem, ki se ob kliku ali s tipkovnico odpre; odgovor je v istem okvirju.
pub fn question(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    let id = ui.make_persistent_id(("vprasanje", title));
    let row = id.with("vrstica");
    let mut open = ui.data_mut(|d| d.get_temp::<bool>(id).unwrap_or(false));
    let hovered = ui.ctx().read_response(row).is_some_and(|r| r.hovered());
    let fill = if hovered { mix(CARD_BG, ACCENT_SOFT, 0.6) } else { CARD_BG.get() };
    card_frame(false).fill(fill).inner_margin(Margin::symmetric(14, 0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let galley = ui.painter().layout(title.to_string(), bold(BODY), TEXT.get(), ui.available_width() - 30.0);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), (galley.size().y + 16.0).max(44.0)), Sense::hover());
        let area = rect.expand2(vec2(14.0, 0.0));
        let resp = ui.interact(area, row, Sense::click());
        resp.widget_info(|| WidgetInfo::labeled(WidgetType::CollapsingHeader, ui.is_enabled(), title));
        if resp.clicked() {
            open = !open;
            ui.data_mut(|d| d.insert_temp(id, open));
        }
        ui.painter().galley(pos2(rect.left(), rect.center().y - galley.size().y / 2.0), galley, TEXT.get());
        let at = Rect::from_center_size(pos2(rect.right() - 7.5, rect.center().y), Vec2::splat(15.0));
        icons::paint(ui.painter(), at, if open { Icon::Up } else { Icon::Down }, ACCENT);
        if resp.has_focus() {
            ui.painter().rect_stroke(area, f32::from(RADIUS), Stroke::new(2.0_f32, ACCENT), StrokeKind::Inside);
        }
        if open {
            body(ui);
            ui.add_space(12.0);
        }
    });
}

/// Vrstica za vpis z zračnim robom.
pub fn input<'a>(text: &'a mut String, hint: &str) -> egui::TextEdit<'a> {
    egui::TextEdit::singleline(text).hint_text(placeholder(hint)).desired_width(f32::INFINITY).margin(vec2(10.0, 8.0))
}

/// Spustni seznam s puščico iz iste družine ikon.
pub fn combo(id: impl std::hash::Hash) -> egui::ComboBox {
    egui::ComboBox::from_id_salt(id).icon(|ui, rect, _, open, _| {
        let icon = if open { Icon::Up } else { Icon::Down };
        icons::paint(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(15.0)), icon, if ui.is_enabled() { TEXT } else { FAINT });
    })
}

/// Polje za iskanje z lupo.
pub fn search(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let margin = Margin { left: 38, right: 10, top: 8, bottom: 8 };
    let width = if width.is_finite() { width } else { ui.available_width() };
    let resp = ui.add(egui::TextEdit::singleline(text).hint_text(placeholder(hint)).desired_width(width - 48.0).margin(margin));
    let at = pos2(resp.rect.left() - 18.0, resp.rect.center().y);
    icons::paint(ui.painter(), Rect::from_center_size(at, Vec2::splat(17.0)), Icon::Search, MUTED);
    resp
}

/// Okvir kartice; izbrana ima poudarjen rob.
pub fn card_frame(selected: bool) -> egui::Frame {
    egui::Frame::new()
        .fill(if selected { ACCENT_SOFT.get() } else { CARD_BG.get() })
        .stroke(if selected { Stroke::new(2.0_f32, Token::PrimaryDeep) } else { Stroke::new(1.0_f32, BORDER) })
        .corner_radius(RADIUS)
        .inner_margin(12.0)
}

/// Kartica čez vso širino, za skupino polj o isti stvari.
pub fn card<R>(ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> R {
    let frame = card_frame(false).inner_margin(Margin { left: 16, right: 16, top: 8, bottom: 14 }).shadow(lift_shadow(0.0));
    let inner = frame
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui)
        })
        .inner;
    ui.add_space(6.0);
    inner
}

/// Podlaga stranske plošče s polji.
pub fn panel_frame() -> egui::Frame {
    egui::Frame::new().fill(PAGE_BG.get()).inner_margin(Margin { left: 16, right: 6, top: 12, bottom: 0 })
}

/// Spodnja vrstica z gumboma nazaj in naprej.
pub fn footer_frame() -> egui::Frame {
    egui::Frame::new().fill(CARD_BG.get()).inner_margin(Margin::symmetric(16, 12))
}

/// Pomen obvestila.
#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Error,
    Warn,
    Good,
    Info,
}

impl Tone {
    /// Barva besedila tega pomena.
    pub fn ink(self) -> Token {
        self.look().0
    }

    fn look(self) -> (Token, Token, Icon) {
        match self {
            Tone::Error => (RED, Token::ErrorSoft, Icon::Warn),
            Tone::Warn => (ORANGE, Token::WarnSoft, Icon::Warn),
            Tone::Good => (GREEN, Token::GoodSoft, Icon::Check),
            Tone::Info => (ACCENT, SUNK, Icon::Info),
        }
    }
}

/// Mirno obarvano polje z ikono; `body` nariše vsebino desno od nje.
pub fn notice_box<R>(ui: &mut Ui, tone: Tone, body: impl FnOnce(&mut Ui) -> R) -> R {
    let (ink, fill, icon) = tone.look();
    egui::Frame::new()
        .fill(fill.get())
        .corner_radius(RADIUS_SMALL + 2)
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(20.0, 22.0), Sense::hover());
                icons::paint(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(18.0)), icon, ink);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    body(ui)
                })
                .inner
            })
            .inner
        })
        .inner
}

/// Obvestilo z enim stavkom.
pub fn notice(ui: &mut Ui, tone: Tone, text: &str) -> Response {
    notice_box(ui, tone, |ui| ui.add(Label::new(RichText::new(text).color(tone.look().0)).wrap()))
}

/// Kratko stanje v vrstici (ob glavnem gumbu): ikona in besedilo.
pub fn status(ui: &mut Ui, tone: Tone, text: &str) {
    let (ink, _, icon) = tone.look();
    let paint = |ui: &mut Ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
        icons::paint(ui.painter(), rect.shrink(1.0), icon, ink);
    };
    if ui.layout().prefer_right_to_left() {
        ui.label(RichText::new(text).color(ink));
        paint(ui);
    } else {
        ui.horizontal(|ui| {
            paint(ui);
            ui.label(RichText::new(text).color(ink));
        });
    }
}

/// Prazen seznam: kozarec s prazno nalepko in kaj narediti.
pub fn empty_state(ui: &mut Ui, text: &str) {
    card_frame(false).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(70.0, 76.0), Sense::hover());
            art::jar(ui.painter(), rect, true);
            ui.add_space(6.0);
            ui.add(Label::new(RichText::new(text).color(MUTED).size(BODY)).wrap());
        });
    });
}

/// Vrstica gumbov v oknu: prvi je na desnem robu in je glavni, drugi mu sledijo proti levi
/// (enako kot v spodnji vrstici zaslonov).
pub fn actions<R>(ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(4.0);
    ui.allocate_ui_with_layout(vec2(ui.available_width(), HIT + LIP), Layout::right_to_left(Align::Center), body).inner
}

/// Preliv na dnu drsnega območja, dokler je spodaj še vsebina: sicer je videti kot napaka v risanju.
/// Samo nariše, klikov ne jemlje. `under` je barva podlage.
pub fn scroll_fade<R>(ui: &Ui, out: &egui::scroll_area::ScrollAreaOutput<R>, under: Token) {
    let r = out.inner_rect;
    if out.content_size.y - out.state.offset.y <= r.height() + 1.0 {
        return;
    }
    // drsnik na desni ostane viden
    let (left, right, top) = (r.left(), r.right() - 12.0, r.bottom() - 28.0);
    let clear = Color32::TRANSPARENT;
    let mut mesh = egui::Mesh::default();
    for (x, y, color) in [(left, top, clear), (right, top, clear), (right, r.bottom(), under.get()), (left, r.bottom(), under.get())] {
        mesh.colored_vertex(pos2(x, y), color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
    // drsno območje reže šele nekaj pik pod robom; tudi ta pas mora biti prekrit
    let margin = ui.visuals().clip_rect_margin;
    ui.painter().rect_filled(Rect::from_min_max(pos2(left, r.bottom()), pos2(right, r.bottom() + margin)), 0.0, under);
}

/// Drsno območje v oknu: drsnik stoji v desnem robu okna, vsebina pa je široka kot okno.
pub fn dialog_scroll(ui: &mut Ui, max_height: f32, body: impl FnOnce(&mut Ui)) {
    const BAR: f32 = 14.0;
    let width = ui.available_width();
    let rect = Rect::from_min_size(ui.cursor().min, vec2(width + BAR, max_height));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(Layout::top_down(Align::Min)));
    let out = egui::ScrollArea::vertical().max_height(max_height).auto_shrink([false, true]).show(&mut child, |ui| {
        ui.set_width(width);
        body(ui);
    });
    scroll_fade(&child, &out, CARD_BG);
    // `inner_rect` je največja višina; okno naj bo visoko toliko kot vsebina
    let height = out.content_size.y.min(out.inner_rect.height());
    ui.advance_cursor_after_rect(Rect::from_min_size(rect.min, vec2(width, height)));
}

/// Okno nad zaslonom z naslovom. Vrne `true`, ko ga uporabnik zapre z Esc ali klikom ob njem.
pub fn modal(ctx: &egui::Context, id: &str, title: &str, width: f32, body: impl FnOnce(&mut Ui)) -> bool {
    let frame = egui::Frame::popup(&ctx.style()).corner_radius(RADIUS_LARGE).inner_margin(22.0).shadow(ctx.style().visuals.window_shadow);
    let backdrop = Color32::from_rgba_unmultiplied(30, 17, 8, if is_dark() { 165 } else { 125 });
    egui::Modal::new(egui::Id::new(id))
        .frame(frame)
        .backdrop_color(backdrop)
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.add(Label::new(RichText::new(title).font(display(DIALOG_TITLE))).wrap());
            ui.add_space(6.0);
            body(ui);
        })
        .should_close()
}

/// Kratko sporočilo na dnu okna; `true`, ko uporabnik klikne gumb `action`.
pub fn toast(ctx: &egui::Context, text: &str, action: Option<(&str, &str)>) -> bool {
    let mut clicked = false;
    egui::Area::new(egui::Id::new("obvestilo")).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -96.0]).order(egui::Order::Tooltip).show(ctx, |ui| {
        let frame = egui::Frame::new().fill(Token::Header.get()).stroke(Stroke::new(1.0_f32, Token::HeaderLine));
        frame.corner_radius(RADIUS).inner_margin(Margin::symmetric(18, 12)).shadow(lift_shadow(1.0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(24.0, 28.0), Sense::hover());
                art::cell(ui.painter(), rect.center(), 12.0, PRIMARY, Stroke::NONE);
                icons::paint(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(12.0)), Icon::Check, ON_PRIMARY);
                ui.label(RichText::new(text).color(Token::OnHeader));
                if let Some((label, hint)) = action {
                    ui.add_space(6.0);
                    clicked = ui.add(header_button(label)).on_hover_text(hint).clicked();
                }
            });
        });
    });
    clicked
}

/// Manj pomembno besedilo.
pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(MUTED).size(HINT)
}

/// Slog navadnih gradnikov (kljukica, meni) na temnem vrhu okna.
pub fn on_header(ui: &mut Ui) {
    let w = &mut ui.visuals_mut().widgets;
    for (look, fill, edge) in [
        (&mut w.noninteractive, Token::Header, Token::HeaderLine),
        (&mut w.inactive, Token::HeaderRaised, Token::HeaderLine),
        (&mut w.hovered, Token::HeaderRaised, PRIMARY),
        (&mut w.active, Token::HeaderRaised, PRIMARY),
        (&mut w.open, Token::HeaderRaised, PRIMARY),
    ] {
        look.bg_fill = fill.into();
        look.weak_bg_fill = fill.into();
        look.bg_stroke = Stroke::new(1.0_f32, edge);
        look.fg_stroke = Stroke::new(2.0_f32, Token::OnHeader);
        look.corner_radius = CornerRadius::same(RADIUS_SMALL);
    }
}
