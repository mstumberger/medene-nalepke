//! Okno z bližnjicami (F1).
use crate::app::theme;
use eframe::egui::{self, RichText};

/// (tipke, kaj naredijo)
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Puščice", "premik za 0,1 mm (s Shift za 1 mm)"),
    ("Shift + klik", "doda plast k izbiri ali jo odvzame"),
    ("Vlečenje po praznem", "izbere vse v okvirju"),
    ("Ctrl+A", "izbere vse"),
    ("Ctrl+C / Ctrl+X / Ctrl+V", "kopiraj, izreži, prilepi"),
    ("Ctrl+Alt+C / Ctrl+Alt+V", "kopiraj in prilepi slog besedila"),
    ("Ctrl+D", "podvoji"),
    ("Delete", "izbriši"),
    ("Ctrl+G / Ctrl+Shift+G", "združi v skupino, razveži"),
    ("Ctrl+] / Ctrl+[", "eno višje, eno nižje (s Shift čisto na vrh ali dno)"),
    ("Ctrl+Z / Ctrl+Y", "razveljavi, ponovi"),
    ("Ctrl+S", "shrani"),
    ("Ctrl+0 / Ctrl+1", "cela nalepka, prava velikost"),
    ("Ctrl++ / Ctrl+-", "povečaj, pomanjšaj"),
    ("P", "pero za risanje lika"),
    ("O", "predogled po izrezu"),
    ("Alt med vlečenjem", "brez lepljenja na vodila"),
    ("Shift med vlečenjem", "samo po eni osi; zasuk po 15 stopinj"),
    ("Vlečenje belih pikic besedila", "vogal: velikost črk; stranica: samo širina ali samo višina"),
    ("Shift na vogalu", "besedilo in slika se prosto raztegneta, lik ohrani razmerje"),
    ("Esc", "počisti izbiro, konča orodje"),
    ("F1", "to okno"),
];

pub(super) fn show(ctx: &egui::Context, open: &mut bool) {
    if !*open {
        return;
    }
    let closed = theme::modal(ctx, "bliznjice", "Bližnjice na tipkovnici", 600.0, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, true]).max_height(ui.ctx().screen_rect().height() - 180.0).show(ui, |ui| {
            egui::Grid::new("bliznjice-seznam").num_columns(2).striped(true).spacing([18.0, 4.0]).show(ui, |ui| {
                for (keys, what) in SHORTCUTS {
                    ui.label(RichText::new(*keys).font(theme::bold(theme::HINT)));
                    ui.label(RichText::new(*what).size(theme::HINT));
                    ui.end_row();
                }
            });
        });
        ui.add_space(8.0);
        theme::actions(ui, |ui| {
            if ui.add(theme::button("Zapri")).clicked() {
                *open = false;
            }
        });
    });
    if closed {
        *open = false;
    }
}
