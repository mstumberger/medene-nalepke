//! Vnosna polja, ki so odvisna od izdelka (med, liker/medica/žganje, cvetni prah).
//! Uporabljajo jih preprosti obrazec, trenutna vsebina in hitri popravek mesta.
use super::print_screen::{field_with_choices, text_field};
use super::theme;
use crate::model::{Fields, Group, Product, REGIONS};
use crate::template::{Fixed, Template};
use eframe::egui;

/// Kaj dizajn natisne, da obrazec ne sprašuje po podatkih, ki jih ni na njem.
pub struct Needs {
    pub group: Group,
    pub date: bool,
    pub country: bool,
    /// prostor za angleško ime ali navodilo
    pub extras: bool,
    region: bool,
    cold: bool,
    /// država, ki je že na kupljeni nalepki
    printed_country: String,
    name_printed: bool,
}

impl Needs {
    pub fn of(t: &Template) -> Needs {
        let text = t.all_text();
        let has = |keys: &[&str]| keys.iter().any(|k| text.contains(k));
        let group = t.group();
        // navadni dizajni imajo vedno ista polja, tudi če katero na njih manjka: na to opozorijo pravila
        let over = t.overprint.as_ref();
        let country = has(&["{drzava}", "{DRZAVA}"]);
        Needs {
            group,
            date: group != Group::Spirits || has(&["{rok}", "{rok_kratko}"]),
            country: over.is_none() || country,
            extras: over.is_none() || has(&["{podnaslov}", "{navodilo}", "{navodilo_1}", "{navodilo_2}"]),
            region: group != Group::Spirits && (over.is_none() || country || has(&["{poreklo}"])),
            cold: has(&["{hladilnik_1}", "{hladilnik_2}"]),
            printed_country: over.map(|o| o.country.clone()).unwrap_or_default(),
            name_printed: over.is_some_and(|o| o.has(Fixed::Ime)),
        }
    }
}

fn hint(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(theme::muted(text)).wrap());
}

/// Naslov polja za vrsto izdelka.
pub fn kind_title(group: Group) -> &'static str {
    match group {
        Group::Honey => "Vrsta medu",
        Group::Spirits => "Izdelek in vrsta",
        Group::Pollen => "Vrsta cvetnega prahu",
    }
}

/// Izdelek (samo pri pijačah) in vrsta. Vrne odziv polja za vrsto.
pub fn kind(ui: &mut egui::Ui, id: &str, f: &mut Fields, needs: &Needs) -> egui::Response {
    if f.product.group() == Group::Spirits {
        ui.horizontal_wrapped(|ui| {
            for p in [Product::Liqueur, Product::Mead, Product::Spirit] {
                if theme::chip(ui, f.product == p, p.label()).clicked() {
                    f.set_product(p);
                }
            }
        });
    }
    let mut kind = f.kind.clone();
    let response = field_with_choices(ui, id, &mut kind, &f.product.kinds()).on_hover_text("Vpiši ime ali ga izberi s puščico na desni.");
    if kind != f.kind {
        super::print_screen::set_kind(f, &kind);
    }
    if needs.name_printed {
        let what = match f.product.group() {
            Group::Honey => "to vrsto medu",
            _ => "ta izdelek",
        };
        hint(ui, &format!("Ime je na kupljeni nalepki že natisnjeno: v tiskalnik vstavi polo za {what}."));
    }
    response
}

pub fn alcohol(ui: &mut egui::Ui, f: &mut Fields) {
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut f.alcohol).hint_text(theme::placeholder("npr. 18")).desired_width(90.0).margin(egui::vec2(10.0, 8.0)));
        ui.label("% vol");
    });
}

/// Hramba svežega cvetnega prahu.
pub fn cold(ui: &mut egui::Ui, f: &mut Fields, needs: &Needs) {
    if f.product == Product::Pollen && needs.cold {
        ui.checkbox(&mut f.cold, "Natisni: hranite v hladilniku").on_hover_text("Na nalepko se natisne »Svež cvetni prah hranite v hladilniku.«");
    }
}

/// Država porekla in neobvezna pokrajina.
pub fn origin(ui: &mut egui::Ui, id: &str, f: &mut Fields, needs: &Needs) {
    let printed = &needs.printed_country;
    if needs.country || (!printed.is_empty() && !f.country.trim().eq_ignore_ascii_case(printed)) {
        text_field(ui, &mut f.country, "npr. Slovenija").on_hover_text("Več držav: Slovenija 70 %, Hrvaška 30 %.");
    }
    if !printed.is_empty() {
        hint(ui, &format!("Na kupljeni nalepki je že natisnjeno: {printed}."));
    }
    if !needs.region {
        return;
    }
    ui.label("Pokrajina (ni obvezno)");
    let home = f.is_home();
    ui.add_enabled_ui(home, |ui| {
        field_with_choices(ui, id, &mut f.region, REGIONS).on_hover_text("Npr. gorenjski. Doda se k državi porekla, ki mora vedno ostati.");
    });
    if !home {
        hint(ui, "Pokrajino lahko dodaš samo, če je država porekla Slovenija.");
    }
}

/// Gumbi z običajnimi količinami in polje za poljubno.
pub fn quantity(ui: &mut egui::Ui, f: &mut Fields) -> egui::Response {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for q in f.product.quantities() {
            theme::choice(ui, &mut f.quantity, q.to_string(), *q);
        }
    });
    let example = if f.product.group() == Group::Spirits { "npr. 375 ml" } else { "npr. 720 g" };
    text_field(ui, &mut f.quantity, example)
}

/// Naslov polja s količino.
pub fn quantity_title(group: Group) -> &'static str {
    if group == Group::Spirits { "Količina" } else { "Neto količina" }
}
