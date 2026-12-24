//! Seznam plasti (vrhnja prva), meni "Dodaj" in ukazi za izbrane plasti.
use super::add::{self, Decor, NewLayer};
use super::icons::{self, Icon};
use super::ops::{self, ZMove};
use super::{Editing, Rename, Tool};
use crate::app::session::Session;
use crate::app::theme;
use crate::render::{image_aspect, Values, PROFILE_LOGO};
use crate::template::{Element, Layer, OrnamentKind};
use eframe::egui::{self, pos2, vec2, Key, Rect, RichText, Sense, Stroke};

const ROW: f32 = 32.0;

/// Vsebina menija "Dodaj".
pub fn add_menu(ui: &mut egui::Ui, s: &mut Session, ed: &mut Editing) {
    ui.set_min_width(220.0);
    let Some(t) = ed.template(s) else { return };
    let mut new = None;
    let mut item = |ui: &mut egui::Ui, text: &str, layer: NewLayer| {
        if ui.button(text).clicked() {
            new = Some(layer);
            ui.close_menu();
        }
    };
    item(ui, "Besedilo", NewLayer::Text);
    item(ui, "Besedilo v krogu (zgoraj)", NewLayer::TextTop);
    item(ui, "Besedilo v krogu (spodaj)", NewLayer::TextBottom);
    ui.menu_button("Polje s podatkom", |ui| {
        for (i, (name, _)) in add::FIELDS.iter().enumerate() {
            item(ui, name, NewLayer::Field(i));
        }
    });
    let mut image = None;
    let mut pen = false;
    if t.overprint.is_some() {
        ui.add(egui::Label::new(theme::muted("Na predtiskano nalepko se natisne samo besedilo.")).wrap());
    } else {
        ui.separator();
        ui.menu_button("Slika ali logotip", |ui| image = image_menu(ui, s));
        if ui.button("Slika iz galerije...").on_hover_text("Čebele, panji, rože, okvirji in druge risbe, ki so priložene programu.").clicked() {
            ed.gallery.show_window();
            ui.close_menu();
        }
        ui.separator();
        item(ui, "Pravokotnik", NewLayer::Rect);
        item(ui, "Elipsa", NewLayer::Ellipse);
        item(ui, "Črta", NewLayer::Line);
        ui.menu_button("Lik", |ui| {
            for (name, preset) in add::SHAPES {
                item(ui, name, NewLayer::Path(*preset));
            }
        });
        pen = ui.button("Nariši s peresom (P)").on_hover_text("Nariši svojo obliko točko za točko.").clicked();
        ui.menu_button("Črtna koda ali QR", |ui| {
            for (name, symbology) in add::CODES {
                item(ui, name, NewLayer::Barcode(*symbology));
            }
        });
        ui.menu_button("Okraski", |ui| {
            for (kind, name, ..) in OrnamentKind::ALL {
                item(ui, name, NewLayer::Decor(Decor::Ornament(kind)));
            }
            ui.separator();
            for (d, name) in add::decorations(&t.shape) {
                item(ui, name, NewLayer::Decor(d));
            }
        });
    }
    if pen {
        ed.start_pen();
        ui.close_menu();
    }
    if let Some(file) = image {
        let aspect = image_aspect(&s.image_path(&file)).unwrap_or(1.0);
        new = Some(NewLayer::Image { file, aspect });
    }
    if let Some(new) = new {
        let mut t = t;
        let at = add::add_layer(&mut t, &new);
        ed.commit(s, t, "Dodana plast", None);
        ed.selected = vec![at];
        ed.focus_text = matches!(new, NewLayer::Text | NewLayer::TextTop | NewLayer::TextBottom);
    }
    ui.separator();
    if ui
        .button("Predloga za poravnavo...")
        .on_hover_text("Sken pole ali stare nalepke za pomoč pri postavljanju. Vidi se samo na zaslonu, nikoli se ne natisne.")
        .clicked()
    {
        ui.close_menu();
        super::reference::add_from_file(s, ed);
    }
    if ui.button("Uvozi SVG, AI ali PDF...").on_hover_text("Iz risbe (SVG, AI ali PDF) naredi nov dizajn, ki ga lahko urejaš.").clicked() {
        ui.close_menu();
        crate::app::import_dialog::pick(s);
    }
}

/// Izbira slike: iz datoteke ali med že uvoženimi. Vrne ime v mapi s slikami.
pub fn image_menu(ui: &mut egui::Ui, s: &mut Session) -> Option<String> {
    ui.set_min_width(200.0);
    let mut chosen = None;
    if ui.button("Logotip čebelarja").on_hover_text("Pokaže logotip čebelarja, ki je izbran za nalepko. Brez logotipa ostane prostor prazen.").clicked() {
        ui.close_menu();
        chosen = Some(PROFILE_LOGO.to_string());
    }
    if ui.button("Iz datoteke...").on_hover_text("Doda sliko z računalnika.").clicked() {
        ui.close_menu();
        let dialog = rfd::FileDialog::new().set_title("Izberi sliko ali logotip").add_filter("Slike", &["svg", "png", "jpg", "jpeg"]);
        if let Some(path) = dialog.pick_file() {
            match s.store.import_logo(&path) {
                Ok(saved) => chosen = saved.file_name().map(|n| n.to_string_lossy().into_owned()),
                Err(e) => s.error = Some(e),
            }
        }
    }
    let assets = s.store.assets();
    if !assets.is_empty() {
        ui.separator();
        ui.label(theme::muted("Že uvožene"));
        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            for a in assets {
                if ui.button(&a.name).clicked() {
                    chosen = Some(a.name);
                    ui.close_menu();
                }
            }
        });
    }
    chosen
}

/// Ukazi za izbrane plasti (desni klik na platnu ali v seznamu).
pub fn layer_menu(ui: &mut egui::Ui, s: &mut Session, ed: &mut Editing) {
    ui.set_min_width(230.0);
    let Some(t) = ed.template(s) else { return };
    let chosen: Vec<&Layer> = ed.selected.iter().filter_map(|&i| t.elements.get(i)).collect();
    let (n, any) = (chosen.len(), !chosen.is_empty());
    let text = chosen.iter().any(|l| matches!(l.el, Element::Text(_)));
    let grouped = chosen.iter().any(|l| l.group != 0);
    let locked = any && chosen.iter().all(|l| l.locked);
    let hidden = any && chosen.iter().all(|l| !l.visible);
    let path = match (ed.selected.as_slice(), chosen.first()) {
        ([i], Some(l)) if matches!(l.el, Element::Path { .. }) && !l.locked => Some(*i),
        _ => None,
    };
    let item = |ui: &mut egui::Ui, text: &str, enabled: bool| {
        let clicked = ui.add_enabled(enabled, egui::Button::new(text)).clicked();
        if clicked {
            ui.close_menu();
        }
        clicked
    };
    if item(ui, "Kopiraj (Ctrl+C)", any) {
        ed.copy(ui.ctx(), s);
    }
    if item(ui, "Izreži (Ctrl+X)", any) {
        ed.cut(ui.ctx(), s);
    }
    if item(ui, "Prilepi (Ctrl+V)", !ed.clip.is_empty()) {
        ed.paste(s, "");
    }
    if item(ui, "Podvoji (Ctrl+D)", any) {
        ed.duplicate(s);
    }
    if item(ui, "Izbriši (Delete)", any) {
        ed.delete(s);
    }
    if item(ui, "Preimenuj", n == 1) {
        start_rename(s, ed, ed.selected[0]);
    }
    ui.separator();
    if item(ui, "Združi v skupino (Ctrl+G)", n > 1) {
        ed.group(s);
    }
    if item(ui, "Razveži skupino (Ctrl+Shift+G)", grouped) {
        ed.ungroup(s);
    }
    if item(ui, if locked { "Odkleni" } else { "Zakleni" }, any) {
        ed.toggle_locked(s);
    }
    if item(ui, if hidden { "Pokaži" } else { "Skrij" }, any) {
        ed.toggle_hidden(s);
    }
    if let Some(i) = path {
        if item(ui, "Uredi točke", true) {
            ed.tool = Tool::Nodes { idx: i, node: None };
        }
    }
    if text {
        if item(ui, "Kopiraj slog (Ctrl+Alt+C)", true) {
            ed.copy_style(ui.ctx(), s);
        }
        if item(ui, "Prilepi slog (Ctrl+Alt+V)", ed.style.is_some()) {
            ed.paste_style(s);
        }
    }
    ui.separator();
    ui.add_enabled_ui(any, |ui| {
        ui.menu_button("Vrstni red", |ui| {
            for (text, to) in [
                ("Čisto na vrh (Ctrl+Shift+])", ZMove::Front),
                ("Eno višje (Ctrl+])", ZMove::Forward),
                ("Eno nižje (Ctrl+[)", ZMove::Backward),
                ("Čisto na dno (Ctrl+Shift+[)", ZMove::Back),
            ] {
                if item(ui, text, true) {
                    ed.z_order(s, to);
                }
            }
        });
    });
    ui.separator();
    if item(ui, "Izberi vse (Ctrl+A)", true) {
        ed.select_all(s);
    }
}

fn start_rename(s: &Session, ed: &mut Editing, idx: usize) {
    if let Some(l) = ed.template(s).and_then(|t| t.elements.get(idx).cloned()) {
        ed.rename = Some(Rename { idx, text: l.display_name(), focus: true });
    }
}

pub fn panel(ui: &mut egui::Ui, s: &mut Session, ed: &mut Editing) {
    let width = ui.available_width();
    ui.scope(|ui| {
        // meni kot velik gumb; barva naslednjega koraka ostane za »Naprej na tisk«
        let v = &mut ui.visuals_mut().widgets;
        for w in [&mut v.inactive, &mut v.hovered, &mut v.active, &mut v.open] {
            w.weak_bg_fill = theme::ACCENT_SOFT.get();
            w.bg_stroke = Stroke::new(1.0_f32, theme::PRIMARY);
        }
        ui.spacing_mut().button_padding = vec2(width / 2.0 - 34.0, 8.0);
        let text = RichText::new("+ Dodaj").font(theme::bold(theme::BODY)).color(theme::ACCENT);
        ui.menu_button(text, |ui| add_menu(ui, s, ed));
    });
    ui.add_space(4.0);
    let Some(t) = ed.template(s) else { return };
    ui.horizontal(|ui| {
        ui.label(RichText::new("Plasti").font(theme::display(theme::BODY + 2.0)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let any = !ed.selected.is_empty();
            if icons::button(ui, Icon::Close, "Izbriši (Delete)", any).clicked() {
                ed.delete(s);
            }
            if icons::button(ui, Icon::Copy, "Podvoji (Ctrl+D)", any).clicked() {
                ed.duplicate(s);
            }
            if icons::button(ui, Icon::Down, "Eno nižje", any).clicked() {
                ed.z_order(s, ZMove::Backward);
            }
            if icons::button(ui, Icon::Up, "Eno višje", any).clicked() {
                ed.z_order(s, ZMove::Forward);
            }
        });
    });
    if t.elements.is_empty() {
        theme::notice(ui, theme::Tone::Info, "Dizajn nima nobene plasti. Klikni »+ Dodaj«.");
    }
    egui::ScrollArea::vertical().auto_shrink([false, false]).drag_to_scroll(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let mut rows: Vec<Rect> = Vec::new();
        let values = ed.fields(s).values();
        for idx in (0..t.elements.len()).rev() {
            rows.push(ui.push_id(("plast", idx), |ui| row(ui, s, ed, idx, &values)).inner);
        }
        drag_rows(ui, s, ed, &rows, &values);
        // klik v prazno pod seznamom počisti izbiro
        let rest = ui.available_size();
        if rest.y > 4.0 && ui.allocate_response(rest, Sense::click()).clicked() {
            ed.selected.clear();
        }
    });
}

/// Ime v seznamu: besedilo brez svojega imena je prikazano tako, kot piše na nalepki.
fn row_name(l: &Layer, values: &Values) -> String {
    if let (Element::Text(te), true) = (&l.el, l.name.trim().is_empty()) {
        let all: String = te.runs.iter().map(|r| ops::fill(&r.text, values)).collect();
        if !all.trim().is_empty() {
            return all.trim().chars().take(60).collect();
        }
    }
    l.display_name()
}

/// Ime plasti za naslov plošče in vrstico stanja: enako kot v seznamu, pri besedilu brez imena z »Besedilo: «.
pub(super) fn title_name(l: &Layer, values: &Values) -> String {
    let name = row_name(l, values);
    if matches!(l.el, Element::Text(_)) && l.name.trim().is_empty() && name != l.display_name() {
        format!("Besedilo: {name}")
    } else {
        name
    }
}

fn row(ui: &mut egui::Ui, s: &mut Session, ed: &mut Editing, idx: usize, values: &Values) -> Rect {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click_and_drag());
    let Some(layer) = s.current.as_ref().and_then(|c| c.template.elements.get(idx)).cloned() else { return rect };
    let selected = ed.selected.contains(&idx);
    if selected || resp.hovered() {
        let fill = if selected { theme::ACCENT_SOFT } else { theme::CARD_BG };
        ui.painter().rect_filled(rect, f32::from(theme::RADIUS_SMALL), fill);
    }
    let ink = if layer.visible { theme::TEXT.get() } else { theme::FAINT.get() };
    icons::paint(ui.painter(), Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), vec2(17.0, 17.0)), icons::of(&layer.el), ink);

    // desni gumbi: zaklep in vidnost
    let square = |k: f32| Rect::from_center_size(pos2(rect.right() - 16.0 - k * 28.0, rect.center().y), vec2(28.0, 28.0));
    let toggle = |k: f32, on: Icon, off: Icon, is_on: bool, quiet: bool, hint: &str| {
        let r = ui.interact(square(k), ui.id().with(("gumb", k as i32)), Sense::click()).on_hover_text(hint);
        let color = if r.hovered() { theme::ACCENT } else if quiet { theme::FAINT } else { theme::TEXT };
        icons::paint(ui.painter(), Rect::from_center_size(square(k).center(), vec2(16.0, 16.0)), if is_on { on } else { off }, color);
        r.clicked()
    };
    let eye = toggle(0.0, Icon::Eye, Icon::EyeOff, layer.visible, false, if layer.visible { "Skrij" } else { "Pokaži" });
    let lock = toggle(1.0, Icon::Lock, Icon::Unlock, layer.locked, !layer.locked, if layer.locked { "Odkleni" } else { "Zakleni (ni ga mogoče premakniti ali izbrisati)" });
    if eye || lock {
        ed.edit(s, if eye { "Vidnost plasti" } else { "Zaklep plasti" }, |t| {
            if let Some(l) = t.elements.get_mut(idx) {
                if eye {
                    l.visible = !l.visible;
                } else {
                    l.locked = !l.locked;
                }
            }
        });
    }

    // članom skupine črta ob levem robu
    if layer.group != 0 {
        let mark = Rect::from_min_max(pos2(rect.left(), rect.top() + 2.0), pos2(rect.left() + 3.0, rect.bottom() - 2.0));
        ui.painter().rect_filled(mark, 1.0, theme::ACCENT);
    }

    let text = Rect::from_min_max(pos2(rect.left() + 32.0, rect.top()), pos2(rect.right() - 60.0, rect.bottom()));
    if ed.rename.as_ref().is_some_and(|r| r.idx == idx) {
        rename_field(ui, s, ed, text);
    } else {
        let name = row_name(&layer, values);
        let mut job = egui::text::LayoutJob::single_section(name, egui::TextFormat::simple(egui::FontId::proportional(15.0), ink));
        job.wrap = egui::text::TextWrapping::truncate_at_width(text.width());
        let galley = ui.fonts(|f| f.layout_job(job));
        ui.painter().galley(pos2(text.left(), text.center().y - galley.size().y / 2.0), galley, ink);
        if resp.double_clicked() {
            start_rename(s, ed, idx);
        } else if resp.clicked() {
            let m = ui.input(|i| i.modifiers);
            if m.command {
                ed.toggle(idx);
            } else if m.shift && !ed.selected.is_empty() {
                // od najbližje izbrane do te
                let from = ed.selected.iter().copied().min_by_key(|i| i.abs_diff(idx)).unwrap_or(idx);
                ed.selected.extend(from.min(idx)..=from.max(idx));
                ed.selected = ops::clean_selection(&ed.selected, usize::MAX);
            } else if let Some(t) = ed.template(s) {
                ed.select(&t, idx);
            }
        }
        if resp.secondary_clicked() && !selected {
            if let Some(t) = ed.template(s) {
                ed.select(&t, idx);
            }
        }
        if resp.drag_started_by(egui::PointerButton::Primary) {
            ed.dragged_row = Some(idx);
        }
        resp.context_menu(|ui| layer_menu(ui, s, ed));
    }
    rect
}

fn rename_field(ui: &mut egui::Ui, s: &mut Session, ed: &mut Editing, rect: Rect) {
    let Some(r) = ed.rename.as_mut() else { return };
    let field = ui.put(rect.shrink2(vec2(0.0, 2.0)), egui::TextEdit::singleline(&mut r.text).char_limit(80));
    if std::mem::take(&mut r.focus) {
        field.request_focus();
        return;
    }
    if field.has_focus() {
        return;
    }
    let cancelled = ui.input(|i| i.key_pressed(Key::Escape));
    if let Some(Rename { idx, text, .. }) = ed.rename.take() {
        if !cancelled {
            ed.edit(s, "Ime plasti", |t| {
                if let Some(l) = t.elements.get_mut(idx) {
                    // nespremenjeno samodejno ime ostane samodejno
                    if text.trim() != l.display_name() {
                        l.name = text.trim().to_string();
                    }
                }
            });
        }
    }
}

/// Vlečenje vrstice na novo mesto; `rows` so vrstice od vrhnje plasti navzdol.
fn drag_rows(ui: &egui::Ui, s: &mut Session, ed: &mut Editing, rows: &[Rect], values: &Values) {
    let Some(from) = ed.dragged_row else { return };
    let n = rows.len();
    let Some(at) = ui.input(|i| i.pointer.latest_pos()).filter(|_| from < n) else {
        ed.dragged_row = None;
        return;
    };
    // pred katero vrstico bi pristala
    let gap = rows.iter().take_while(|r| at.y > r.center().y).count();
    // vlečena vrstica med izbranimi povleče s seboj vse izbrane
    let moved = if ed.selected.contains(&from) { ed.selected.clone() } else { vec![from] };
    // mesto v seznamu plasti, šteto pred premikom
    let insert = n - gap;
    let same = s.current.as_ref().is_some_and(|c| {
        let mut t = c.template.clone();
        ops::reorder_set(&mut t, &moved, insert);
        t == c.template
    });
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    let y = if gap < n { rows[gap].top() - 1.0 } else { rows[n - 1].bottom() + 1.0 };
    if !same {
        ui.painter().hline(rows[0].x_range(), y, Stroke::new(3.0_f32, theme::ACCENT));
    }
    if let Some(name) = s.current.as_ref().and_then(|c| c.template.elements.get(from)).map(|l| row_name(l, values)) {
        let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("vlecena-plast")));
        let text = p.layout_no_wrap(name.chars().take(28).collect(), egui::FontId::proportional(15.0), theme::TEXT.get());
        let place = Rect::from_min_size(at + vec2(16.0, 10.0), text.size() + vec2(16.0, 8.0));
        p.rect(place, f32::from(theme::RADIUS_SMALL), theme::CARD_BG, Stroke::new(1.0_f32, theme::ACCENT), egui::StrokeKind::Inside);
        p.galley(place.min + vec2(8.0, 4.0), text, theme::TEXT.get());
    }
    if !ui.input(|i| i.pointer.any_down()) {
        ed.dragged_row = None;
        if !same {
            let mut new = Vec::new();
            ed.edit(s, "Vrstni red plasti", |t| new = ops::reorder_set(t, &moved, insert));
            ed.selected = new;
        }
    }
}

/// Zamenja sliko; višina okvirja se prilagodi razmerju nove.
pub fn replace_image(s: &Session, el: &mut Element, name: String) {
    if let Element::Image { file, w, h, .. } = el {
        if let Some(a) = image_aspect(&s.image_path(&name)) {
            *h = (*w / a).clamp(ops::MIN_SIDE_MM, 1000.0);
        }
        *file = name;
    }
}
