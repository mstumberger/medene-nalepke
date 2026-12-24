//! Pomočniki v obrazcih: datum polnjenja s časom uporabnosti, lot iz datuma in računanje iz kilogramov.
use super::print_screen::{full_date_row, number_combo_ids, roomy};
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

/// Izbira lota: zaporedna številka ali iz datuma polnjenja.
pub fn lot_options(ui: &mut egui::Ui, cfg: &mut Config) {
    let (series, dated) = (cfg.lot_string(), batch::date_lot(cfg.batch.filled));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        if theme::chip(ui, cfg.fields.lot == series, format!("Zaporedni: {series}")).on_hover_text("Po tisku se številka sama poveča.").clicked() {
            cfg.fields.lot = series.clone();
        }
        let from_date = theme::chip(ui, cfg.fields.lot == dated, format!("Iz datuma: {dated}"));
        if from_date.on_hover_text("Dan, mesec in leto polnjenja skupaj, brez pik.").clicked() {
            cfg.lot_from_filling();
        }
    });
    let note = if batch::is_date_lot(&cfg.fields.lot) {
        "Po tisku lot ostane enak. Za novo polnjenje spremeni datum polnjenja."
    } else {
        "Po tisku program sam nastavi naslednjo številko."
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
