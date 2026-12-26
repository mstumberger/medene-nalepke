//! Pomočniki v obrazcih: datum polnjenja s časom uporabnosti, lot iz datuma in računanje iz kilogramov.
use super::print_screen::{full_date_row, number_combo_ids, roomy, text_field};
use super::theme;
use crate::batch;
use crate::config::Config;
use crate::model::{Date, Group};
use eframe::egui::{self, RichText};

/// Datum polnjenja in čas uporabnosti; izračunata rok uporabe.
pub fn filling(ui: &mut egui::Ui, form: &str, cfg: &mut Config) {
    let mut filled = cfg.batch.filled;
    ui.horizontal(|ui| {
        ui.set_min_height(40.0);
        let roomy = roomy(ui);
        full_date_row(ui, &number_combo_ids(&format!("polnjenje-{form}")), &mut filled);
        let today = if roomy { ui.add(theme::button("Danes").min_size(egui::vec2(80.0, theme::HIT))) } else { ui.button("Danes") };
        if today.on_hover_text("Nastavi današnji datum.").clicked() {
            filled = Date::today();
        }
    });
    if filled != cfg.batch.filled {
        cfg.set_filled(filled);
    }
    if !filled.is_valid() {
        theme::notice(ui, theme::Tone::Error, "Ta datum ne obstaja. Popravi dan ali mesec.");
    }
    let lives = batch::shelf_lives(cfg.fields.product.group());
    let gives = if lives.is_empty() { "lot" } else { "rok uporabe in lot" };
    ui.add(egui::Label::new(theme::muted(format!("Ne natisne se. Program iz njega lahko izračuna {gives}."))).wrap());
    if lives.is_empty() {
        return;
    }
    let now = cfg.shelf_life();
    let mut months = now;
    ui.horizontal(|ui| {
        ui.label("Rok uporabe od polnjenja");
        let text = lives.iter().find(|(m, _)| *m == now).map_or("izberi", |(_, t)| *t);
        theme::combo(format!("uporabnost-{form}")).width(170.0).selected_text(text).show_ui(ui, |ui| {
            for (m, name) in lives {
                ui.selectable_value(&mut months, *m, *name);
            }
        });
    });
    if months != now {
        cfg.set_shelf_life(months);
    }
}

/// Polje za lot z gumbom »Nov lot...«; `new` dobi vsebino okna, ko ga uporabnik odpre.
pub fn lot_field(ui: &mut egui::Ui, cfg: &mut Config, hint: &str, new: &mut Option<String>) -> egui::Response {
    const HINT: &str = "Začni nov lot ali se vrni na enega zadnjih.";
    let open = |cfg: &Config| Some(batch::suggest_lot(&cfg.fields.lot));
    if !roomy(ui) {
        // v ozki plošči je gumb pod poljem, da ne uide čez rob
        let field = text_field(ui, &mut cfg.fields.lot, hint);
        if ui.button("Nov lot...").on_hover_text(HINT).clicked() {
            *new = open(cfg);
        }
        return field;
    }
    let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.add(theme::button("Nov lot...")).on_hover_text(HINT).clicked() {
            *new = open(cfg);
        }
        text_field(ui, &mut cfg.fields.lot, hint)
    })
    .inner
}

/// Okno »Nov lot«, dokler je `new` poln. Lot se spremeni samo z »Uporabi« ali s klikom na zadnjega.
pub fn new_lot_dialog(ctx: &egui::Context, cfg: &mut Config, new: &mut Option<String>) {
    let Some(lot) = new else { return };
    let recent: Vec<String> = cfg.recent_lots.iter().filter(|l| l.as_str() != cfg.fields.lot.trim()).cloned().collect();
    let (mut picked, mut cancel) = (None, false);
    let closed = theme::modal(ctx, "nov-lot", "Nov lot", 460.0, |ui| {
        ui.add(egui::Label::new("Lot označuje eno točenje ali eno polnjenje iz iste posode. Spremeni ga, ko začneš novo.").wrap());
        ui.add_space(8.0);
        let field = text_field(ui, lot, "npr. L/1/2026");
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if ui.memory(|m| m.focused().is_none()) && !entered {
            field.request_focus();
        }
        if !recent.is_empty() {
            theme::field_label(ui, "Zadnji loti");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                for old in &recent {
                    if theme::chip(ui, false, old.as_str()).on_hover_text("Takoj preklopi na ta lot.").clicked() {
                        picked = Some(old.clone());
                    }
                }
            });
        }
        ui.add_space(8.0);
        let filled = !lot.trim().is_empty();
        theme::actions(ui, |ui| {
            let apply = ui.add_enabled(filled, theme::primary_button("Uporabi")).clicked();
            cancel = ui.add(theme::button("Prekliči")).clicked();
            if apply || (entered && filled) {
                picked = Some(lot.clone());
            }
        });
    });
    if let Some(lot) = &picked {
        cfg.start_lot(lot);
    }
    if picked.is_some() || cancel || closed {
        *new = None;
    }
}

/// Lot iz datuma polnjenja (samo s klikom) in pojasnilo.
pub fn lot_options(ui: &mut egui::Ui, cfg: &mut Config) {
    let dated = batch::date_lot(cfg.batch.filled);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        let from_date = theme::chip(ui, cfg.fields.lot == dated, format!("Iz datuma: {dated}"));
        if from_date.on_hover_text("Dan, mesec in leto polnjenja skupaj, brez pik.").clicked() {
            // prejšnji lot ostane med zadnjimi, da se da vrniti nanj
            let old = cfg.fields.lot.clone();
            cfg.remember_lot(&old);
            cfg.lot_from_filling();
        }
    });
    let note = if batch::is_date_lot(&cfg.fields.lot) {
        "Za novo polnjenje spremeni datum polnjenja."
    } else {
        "Lot ostane tak, dokler ga ne spremeniš."
    };
    ui.add(egui::Label::new(theme::muted(note)).wrap());
}

fn number(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').replace('.', ",")
}

/// Skupna količina <-> število nalepk. `entered` je nazadnje vpisana skupna količina.
/// Vrne novo število nalepk, kadar ga uporabnik izračuna iz kilogramov.
pub fn calculator(ui: &mut egui::Ui, labels: usize, quantity: &str, group: Group, most: usize, entered: &mut Option<f64>) -> Option<usize> {
    let Some((sum, unit)) = batch::total(labels, quantity) else {
        ui.add(egui::Label::new(theme::muted("Za računanje najprej vpiši pravilno neto količino.")).wrap());
        return None;
    };
    // vpisana količina velja, dokler da prav toliko nalepk
    let asked = entered.and_then(|a| Some((a, batch::labels_for(a, quantity)?)));
    let kept = asked.filter(|(_, (n, _))| (*n).clamp(1, most.max(1)) == labels);
    let mut amount = kept.map_or(sum, |(a, _)| a);
    let mut new = None;
    ui.horizontal(|ui| {
        ui.label(if group == Group::Spirits { "Ali vpiši litre:" } else { "Ali vpiši kilograme:" });
        let field = egui::DragValue::new(&mut amount)
            .range(0.0..=100_000.0)
            .speed(0.1)
            .custom_formatter(|n, _| number(n))
            .custom_parser(|s| s.trim().trim_end_matches(['k', 'g', 'l', ' ']).replace(',', ".").parse().ok())
            .suffix(format!(" {unit}"));
        if ui.add_sized([110.0, 36.0], field).on_hover_text("Klikni in vpiši, koliko imaš za polnjenje. Program izračuna število nalepk.").changed() {
            *entered = Some(amount);
            new = batch::labels_for(amount, quantity).map(|(n, _)| n.clamp(1, most.max(1)));
        }
    });
    let text = match kept {
        Some((_, (0, _))) => format!("To je premalo za en poln kozarec po {}.", quantity.trim()),
        Some((_, (n, _))) if n > most => format!("Dovolj za {n} nalepk, naenkrat pa jih gre največ {most}."),
        Some((_, (n, rest))) if rest > 0.000_5 => format!("{n} x {} in ostane {} {unit}.", quantity.trim(), number(rest)),
        _ => format!("{labels} x {} je {} {unit}.", quantity.trim(), number(sum)),
    };
    ui.add(egui::Label::new(RichText::new(text).color(theme::MUTED)).wrap());
    new
}
