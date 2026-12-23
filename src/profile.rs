//! Čebelarji: podatki, ki se ponavljajo na vseh nalepkah enega čebelarja.
//!
//! Vsaka vsebina (`Fields`) ima oznako enega čebelarja (`Fields::profile`); njegovi podatki so v njej
//! prepisani, da izris in tisk ostaneta neodvisna od nastavitev. `Config::sync_profiles` jih po vsaki
//! spremembi osveži v celoti, zato se podatki dveh čebelarjev na eni nalepki ne morejo pomešati.
use crate::config::Config;
use crate::model::Fields;
use serde::{Deserialize, Serialize};

const MAX_CHARS: usize = 200;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Profile {
    /// stalna oznaka; ime se sme spremeniti
    pub id: String,
    pub name: String,
    /// poln naslov: ulica s hišno številko, pošta in kraj
    pub address: String,
    pub phone: String,
    /// "Polnil" ali "Pridelal in polnil"
    pub label: String,
    /// običajna država porekla medu
    pub country: String,
    /// registrska številka (neobvezna, na nalepki samo z vezavo `{stevilka}`)
    #[serde(skip_serializing_if = "String::is_empty")]
    pub registration: String,
    /// ime slike v mapi s slikami, "" = brez logotipa
    #[serde(skip_serializing_if = "String::is_empty")]
    pub logo: String,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            id: String::new(),
            name: String::new(),
            address: String::new(),
            phone: String::new(),
            label: "Polnil".into(),
            country: "Slovenija".into(),
            registration: String::new(),
            logo: String::new(),
        }
    }
}

/// Ena vrstica brez kontrolnih znakov in odvečnih presledkov.
fn clean(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_CHARS).collect()
}

fn same(a: &str, b: &str) -> bool {
    clean(a).to_lowercase() == clean(b).to_lowercase()
}

impl Profile {
    /// Kaj še manjka, z navodilom; prazen seznam = podatke je mogoče shraniti.
    pub fn problems(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if clean(&self.name).is_empty() {
            out.push("Vpiši ime in priimek ali ime kmetije oziroma podjetja.");
        }
        let address = clean(&self.address);
        if address.is_empty() {
            out.push("Vpiši poln naslov: ulico s hišno številko, pošto in kraj.");
        }
        out
    }

    /// Nasvet, ki shranjevanja ne prepreči (zapisi naslovov so različni).
    pub fn address_hint(&self) -> Option<&'static str> {
        let known = clean(&self.address);
        (!known.is_empty() && !full_address(&known)).then_some("Naslov naj bo poln, npr. Glavna ulica 1, 1000 Ljubljana.")
    }

    fn cleaned(mut self) -> Profile {
        for s in [&mut self.name, &mut self.address, &mut self.phone, &mut self.label, &mut self.country, &mut self.registration] {
            *s = clean(s);
        }
        self
    }

    fn from_fields(f: &Fields) -> Profile {
        Profile {
            name: f.packer_name.clone(),
            address: f.packer_address.clone(),
            phone: f.packer_phone.clone(),
            label: f.packer_label.clone(),
            country: f.country.clone(),
            ..Default::default()
        }
    }

    /// Vse podatke čebelarja prepiše v vsebino.
    pub fn apply(&self, f: &mut Fields) {
        for (to, from) in [
            (&mut f.profile, &self.id),
            (&mut f.packer_name, &self.name),
            (&mut f.packer_address, &self.address),
            (&mut f.packer_phone, &self.phone),
            (&mut f.packer_label, &self.label),
            (&mut f.packer_number, &self.registration),
            (&mut f.packer_logo, &self.logo),
        ] {
            if to != from {
                to.clone_from(from);
            }
        }
    }

    fn matches(&self, f: &Fields) -> bool {
        same(&self.name, &f.packer_name) && same(&self.address, &f.packer_address) && same(&self.phone, &f.packer_phone)
    }
}

/// Ali je v naslovu hišna številka, poštna številka (4 do 6 števk) in kraj.
pub fn full_address(address: &str) -> bool {
    let words: Vec<&str> = address.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()).collect();
    let is_post = |w: &str| {
        let w = w.rsplit('-').next().unwrap_or(w);
        (4..=6).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_digit())
    };
    let Some(post) = words.iter().rposition(|w| is_post(w)) else { return false };
    let house = words[..post].iter().any(|w| w.chars().any(|c| c.is_ascii_digit()));
    let town = words[post + 1..].iter().any(|w| w.chars().filter(|c| c.is_alphabetic()).count() >= 2);
    house && town
}

/// Vse vsebine v nastavitvah razen trenutne.
fn stored(c: &mut Config) -> impl Iterator<Item = &mut Fields> {
    let slots = c.job.slots.iter_mut().flatten().map(|s| &mut s.fields);
    slots.chain(c.records.iter_mut().map(|r| &mut r.fields)).chain(c.presets.iter_mut().map(|p| &mut p.fields))
}

fn attach(f: &mut Fields, profiles: &[Profile], fallback: &str) {
    let find = |id: &str| profiles.iter().find(|p| p.id == id);
    let p = if !f.profile.is_empty() {
        find(&f.profile).or_else(|| find(fallback))
    } else if f.packer_name.trim().is_empty() {
        find(fallback)
    } else {
        // podatki od drugod (npr. CSV): izbrani čebelar, če gre za istega, sicer ostanejo svoji
        let only_name = f.packer_address.trim().is_empty() && f.packer_phone.trim().is_empty();
        profiles.iter().find(|p| p.matches(f) || (only_name && same(&p.name, &f.packer_name)))
    };
    if let Some(p) = p {
        p.apply(f);
    }
}

impl Config {
    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    /// Čebelar trenutne vsebine.
    pub fn current_profile(&self) -> Option<&Profile> {
        self.profile(&self.fields.profile)
    }

    fn new_profile_id(&self) -> String {
        let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        // oznaka izbrisanega čebelarja se ne sme ponoviti: v zgodovini so lahko še njegove vsebine
        (millis..).map(|n| format!("c{n:x}")).find(|id| self.profile(id).is_none()).unwrap_or_default()
    }

    fn check_profile(&self, p: &Profile) -> Result<(), String> {
        if let Some(problem) = p.problems().first() {
            return Err((*problem).into());
        }
        if self.profiles.iter().any(|o| o.id != p.id && same(&o.name, &p.name) && same(&o.address, &p.address)) {
            return Err("Čebelar s tem imenom in naslovom je že na seznamu.".into());
        }
        Ok(())
    }

    /// Doda čebelarja in vrne njegovo oznako. Prvi postane izbrani.
    pub fn add_profile(&mut self, p: Profile) -> Result<String, String> {
        let mut p = p.cleaned();
        p.id = self.new_profile_id();
        self.check_profile(&p)?;
        let id = p.id.clone();
        self.profiles.push(p);
        if self.profiles.len() == 1 {
            self.use_profile(&id);
        }
        self.sync_profiles();
        Ok(id)
    }

    /// Spremeni podatke; popravijo se na vseh nalepkah tega čebelarja.
    pub fn update_profile(&mut self, p: Profile) -> Result<(), String> {
        let p = p.cleaned();
        self.check_profile(&p)?;
        let old = self.profiles.iter_mut().find(|o| o.id == p.id).ok_or("Tega čebelarja ni več na seznamu.")?;
        *old = p;
        self.sync_profiles();
        Ok(())
    }

    /// Odstrani čebelarja. Njegove vsebine dobijo prvega preostalega; zadnjega ni mogoče odstraniti.
    pub fn delete_profile(&mut self, id: &str) -> Result<(), String> {
        if self.profiles.len() <= 1 {
            return Err("To je edini čebelar. Namesto izbrisa popravi njegove podatke.".into());
        }
        self.profiles.retain(|p| p.id != id);
        self.design_profiles.retain(|_, p| p != id);
        if self.fields.profile == id {
            let first = self.profiles[0].id.clone();
            self.use_profile(&first);
        }
        self.sync_profiles();
        Ok(())
    }

    /// Trenutna vsebina dobi tega čebelarja in njegovo običajno državo porekla.
    pub fn use_profile(&mut self, id: &str) -> bool {
        let Some(p) = self.profile(id).cloned() else { return false };
        let before = self.current_profile().map(|p| p.country.clone());
        let country = self.fields.country.trim();
        if !p.country.is_empty() && (country.is_empty() || before.as_deref() == Some(country)) {
            self.fields.country.clone_from(&p.country);
        }
        p.apply(&mut self.fields);
        true
    }

    /// Izbere čebelarja za dizajn in ga uporabi v trenutni vsebini.
    pub fn assign_profile(&mut self, design_id: &str, profile_id: &str) {
        if self.use_profile(profile_id) {
            self.design_profiles.insert(design_id.to_string(), profile_id.to_string());
        }
    }

    /// Ob izbiri dizajna: trenutna vsebina dobi čebelarja tega dizajna.
    pub fn select_design(&mut self, design_id: &str) {
        self.template_id = design_id.to_string();
        if let Some(p) = self.design_profiles.get(design_id).cloned() {
            self.use_profile(&p);
        }
    }

    /// Koliko nalepk na poli uporablja čebelarja.
    pub fn profile_uses(&self, id: &str) -> usize {
        self.job.slots.iter().flatten().filter(|s| s.fields.profile == id).count()
    }

    /// Vsem vsebinam osveži podatke čebelarja.
    pub fn sync_profiles(&mut self) {
        let Some(first) = self.profiles.first().map(|p| p.id.clone()) else { return };
        attach(&mut self.fields, &self.profiles, &first);
        let current = if self.fields.profile.is_empty() { first } else { self.fields.profile.clone() };
        let profiles = std::mem::take(&mut self.profiles);
        stored(self).for_each(|f| attach(f, &profiles, &current));
        self.profiles = profiles;
    }

    /// Nastavitve iz starejše različice: polnilec trenutne vsebine postane prvi čebelar, drugačni
    /// polnilci s pole in iz knjižnice pa naslednji.
    pub(crate) fn migrate_profiles(&mut self) {
        let mut all = vec![self.fields.clone()];
        all.extend(stored(self).map(|f| f.clone()));
        for f in all {
            if !f.packer_name.trim().is_empty() && !self.profiles.iter().any(|p| p.matches(&f)) {
                let id = format!("c{}", self.profiles.len() + 1);
                self.profiles.push(Profile { id, ..Profile::from_fields(&f) });
            }
        }
        self.sync_profiles();
    }
}
