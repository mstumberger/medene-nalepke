//! Pomočniki za eno polnjenje: iz datuma polnjenja rok uporabe in lot, iz kilogramov število nalepk.
use crate::config::Config;
use crate::model::{Date, Group};
use crate::rules::{grams, millilitres};

/// Čas uporabnosti medu v mesecih.
const HONEY_LIFE: &[(u32, &str)] = &[
    (12, "1 leto"),
    (15, "leto in 3 mesece"),
    (18, "leto in pol"),
    (21, "leto in 9 mesecev"),
    (24, "2 leti"),
    (27, "2 leti in 3 mesece"),
    (30, "2 leti in pol"),
    (36, "3 leta"),
];
const POLLEN_LIFE: &[(u32, &str)] = &[(1, "1 mesec"), (6, "pol leta"), (12, "1 leto"), (18, "leto in pol")];

/// Ponujeni časi uporabnosti (meseci, z besedo). Za pijače ni nobenega, ker na njih ni roka.
pub fn shelf_lives(group: Group) -> &'static [(u32, &'static str)] {
    match group {
        Group::Honey => HONEY_LIFE,
        Group::Pollen => POLLEN_LIFE,
        Group::Spirits => &[],
    }
}

/// Podatka, ki se ne natisneta in ne shranita: iz njiju se samo izračunata rok in lot.
#[derive(Clone, Debug, PartialEq)]
pub struct Batch {
    pub filled: Date,
    /// čas uporabnosti v mesecih; 0 = rok je vpisan ročno
    pub months: u32,
}

impl Default for Batch {
    fn default() -> Self {
        Batch { filled: Date::today(), months: 0 }
    }
}

/// Lot iz datuma polnjenja: dan z dvema števkama, mesec brez ničle in leto, npr. "L 0182026".
/// Brez pik, ker lot ne sme biti zapisan kot datum.
pub fn date_lot(d: Date) -> String {
    format!("L {:02}{}{}", d.day, d.month, d.year)
}

/// Ali je lot take oblike, kot jo naredi `date_lot`.
pub fn is_date_lot(lot: &str) -> bool {
    let Some(digits) = lot.trim().strip_prefix("L ").filter(|d| matches!(d.len(), 7 | 8) && d.bytes().all(|b| b.is_ascii_digit())) else {
        return false;
    };
    let part = |r: std::ops::Range<usize>| digits[r].parse::<u32>().unwrap_or(0);
    let end = digits.len() - 4;
    let d = Date { day: part(0..2), month: part(2..end), year: part(end..digits.len()) as i32 };
    d.day > 0 && d.is_valid() && date_lot(d) == lot.trim()
}

/// Predlog v oknu »Nov lot...«: pri obliki "L/<številka>/<leto>" naslednja številka istega leta,
/// sicer nič (uporabnikove sheme program ne ugiba).
pub fn suggest_lot(current: &str) -> String {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let parts = current.trim().strip_prefix("L/").and_then(|rest| rest.split_once('/'));
    parts
        .filter(|(n, year)| digits(n) && digits(year) && year.len() == 4)
        .and_then(|(n, year)| Some(format!("L/{}/{year}", n.parse::<u32>().ok()?.checked_add(1)?)))
        .unwrap_or_default()
}

impl Config {
    /// Nov datum polnjenja. Rok in lot mu sledita samo, če sta bila iz njega izračunana.
    pub fn set_filled(&mut self, filled: Date) {
        let follows = self.fields.lot == date_lot(self.batch.filled);
        self.batch.filled = filled;
        if filled.day == 0 || !filled.is_valid() {
            return;
        }
        if follows {
            self.fields.lot = date_lot(filled);
        }
        self.apply_shelf_life();
    }

    /// Čas uporabnosti: rok je datum polnjenja in toliko mesecev. 0 rok pusti, kot je.
    pub fn set_shelf_life(&mut self, months: u32) {
        self.batch.months = months;
        self.apply_shelf_life();
    }

    fn apply_shelf_life(&mut self) {
        let filled = self.batch.filled;
        if self.batch.months > 0 && filled.day > 0 && filled.is_valid() {
            self.fields.best_before = filled.add_months(self.batch.months);
        }
    }

    /// Ali trenutni rok izhaja iz izbranega časa uporabnosti (ročna sprememba ga prekine).
    pub fn shelf_life(&self) -> u32 {
        let Batch { filled, months } = self.batch;
        if months > 0 && filled.is_valid() && self.fields.best_before == filled.add_months(months) { months } else { 0 }
    }

    pub fn lot_from_filling(&mut self) {
        if self.batch.filled.day > 0 && self.batch.filled.is_valid() {
            self.fields.lot = date_lot(self.batch.filled);
        }
    }
}

/// Količina v enem kozarcu, kg ali l.
fn unit(quantity: &str) -> Option<(f64, &'static str)> {
    grams(quantity).map(|g| (g / 1000.0, "kg")).or_else(|| millilitres(quantity).map(|ml| (ml / 1000.0, "l")))
}

/// Skupna količina za toliko nalepk, v kg ali l.
pub fn total(labels: usize, quantity: &str) -> Option<(f64, &'static str)> {
    unit(quantity).map(|(one, name)| (one * labels as f64, name))
}

/// Koliko polnih kozarcev in s tem nalepk je iz skupne količine ter koliko ostane.
/// Vedno navzdol: za nepoln kozarec nalepka z neto količino ne bi bila resnična.
pub fn labels_for(amount: f64, quantity: &str) -> Option<(usize, f64)> {
    let (one, _) = unit(quantity)?;
    if !amount.is_finite() || !(0.0..=1.0e6).contains(&amount) {
        return None;
    }
    // 3,6 kg po 900 g so štirje kozarci, tudi če zaokroževanje da 3,9999
    let count = (amount / one + 1.0e-6).floor();
    Some((count as usize, (amount - count * one).max(0.0)))
}
