//! Skupno stanje vseh zaslonov: nastavitve, dizajni, pole in odprt dizajn. Brez okna.
use crate::config::{Config, Record, Store, TemplateEntry};
use crate::data::safety::{self, Draft};
use crate::model::{english_for, Fields};
use crate::clipart;
use crate::render::{self, Options, Rendered, PROFILE_LOGO};
use crate::sheet::{Job, SheetDef};
use crate::template::{preview_kind, Shape, Template};
use std::path::PathBuf;
use std::sync::Arc;

/// Pola, ki je izbrana, dokler uporabnik ne izbere druge.
const DEFAULT_SHEET: &str = "L7104REV";

/// Dizajn, odprt v urejevalniku.
pub struct OpenDesign {
    pub id: String,
    pub builtin: bool,
    pub template: Template,
    /// ima spremembe, ki še niso shranjene
    pub dirty: bool,
}

/// Kam želi zaslon.
#[derive(Clone, Debug, PartialEq)]
pub enum Nav {
    Start,
    Edit(String),
    /// izbrana nalepka, kot s klikom v galeriji
    Open(String),
    /// vpis podatkov v preprostem načinu
    Fill,
    Print,
}

/// Okna, ki jih lahko odpre vsak zaslon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Window {
    Profiles,
    /// obrazec za novega čebelarja
    NewProfile,
    Help,
    Rules,
    Backups,
    /// začetni vodnik
    Setup,
    /// svetel ali temen videz
    Appearance,
    /// »O programu«
    About,
    /// nova različica programa
    Update,
}

/// Zadnji izbris, dokler ga je še mogoče razveljaviti.
#[derive(Clone, Debug)]
pub enum Undo {
    Design { id: String, template: Box<Template>, recent: Vec<String>, profile: Option<String>, offset: Option<[f64; 2]> },
    Record { at: usize, record: Record },
    Sheet(SheetDef),
    Profile { before: Box<Config>, after: Box<Config> },
    /// vsebina pole in število kopij, preden jo je zamenjala izbrana nalepka
    Job { job: Box<Job>, copies: u32 },
}

pub struct Session {
    pub store: Store,
    pub cfg: Config,
    /// V skupni lasti, da ga zaslon s karticami ne kopira ob vsakem izrisu okna.
    pub designs: Arc<Vec<TemplateEntry>>,
    pub sheets: Vec<SheetDef>,
    pub current: Option<OpenDesign>,
    /// zaslon lahko zahteva shranjevanje nastavitev; spremembe `cfg` se opazijo tudi brez tega
    pub cfg_dirty: bool,
    /// kratko obvestilo, ki samo izgine
    pub toast: Option<String>,
    /// izbris, ki ga ponuja gumb »Razveljavi« v obvestilu
    pub undo: Option<Undo>,
    /// okno, ki naj se odpre
    pub window: Option<Window>,
    /// odprto okno za uvoz risbe
    pub(crate) import: Option<Box<super::import_dialog::ImportDialog>>,
    /// napaka, ki ostane, dokler je uporabnik ne zapre
    pub error: Option<String>,
    /// števec obnov iz varnostne kopije; zaslon za tisk ob spremembi pozabi zgodovino
    pub restores: u32,
    /// nastavitve so bile ob zagonu pokvarjene
    pub config_lost: bool,
    /// zadnji zapisani osnutek odprtega dizajna
    draft: Option<Draft>,
    /// kar je zapisano na disku
    saved: Config,
}

impl Session {
    pub fn new(store: Store) -> Session {
        let (cfg, broken) = store.load_report();
        let config_lost = broken.is_some();
        let mut messages: Vec<String> = broken.into_iter().collect();
        messages.extend(store.quarantine());
        messages.extend(store.template_errors());
        messages.extend(store.sheet_errors());
        messages.extend(store.load_fonts());
        let designs = Arc::new(store.templates());
        let sheets = store.sheets();
        let saved = cfg.clone();
        let mut s = Session {
            store,
            cfg,
            designs,
            sheets,
            current: None,
            cfg_dirty: false,
            toast: None,
            undo: None,
            window: None,
            import: None,
            error: (!messages.is_empty()).then(|| messages.join("\n")),
            restores: 0,
            config_lost,
            draft: None,
            saved,
        };
        s.fix_selection();
        s
    }

    /// Če izbranega dizajna ali pole ni več, vzame privzeto.
    fn fix_selection(&mut self) {
        if self.design(&self.cfg.template_id).is_none() {
            if let Some(d) = self.designs.first() {
                self.cfg.template_id = d.id.clone();
            }
        }
        if !self.sheets.iter().any(|s| s.id == self.cfg.sheet_id) {
            let fallback = self.sheets.iter().find(|s| s.id == DEFAULT_SHEET).or(self.sheets.first());
            if let Some(s) = fallback {
                self.cfg.sheet_id = s.id.clone();
            }
        }
    }

    pub fn reload_designs(&mut self) {
        self.designs = Arc::new(self.store.templates());
        self.fix_selection();
    }

    pub fn design(&self, id: &str) -> Option<&TemplateEntry> {
        self.designs.iter().find(|d| d.id == id)
    }

    /// Izbere dizajn; trenutna vsebina se prilagodi njegovemu izdelku.
    pub fn select_design(&mut self, id: &str) {
        let find = |id: &str| {
            let open = self.current.as_ref().filter(|c| c.id == id).map(|c| &c.template);
            open.or_else(|| self.designs.iter().find(|d| d.id == id).map(|d| &d.template))
        };
        if let Some(t) = find(id) {
            self.cfg.use_design(id, t, find(&self.cfg.template_id));
        }
    }

    /// Odpre dizajn (neshranjene spremembe prej odprtega se zavržejo) in ga doda med nazadnje uporabljene.
    pub fn open_design(&mut self, id: &str) -> Result<(), String> {
        let d = self.design(id).ok_or("Tega dizajna ni več mogoče najti.")?;
        self.current = Some(OpenDesign { id: d.id.clone(), builtin: d.builtin, template: d.template.clone(), dirty: false });
        self.select_design(id);
        self.cfg.touch_recent(id);
        Ok(())
    }

    /// Shrani odprt uporabnikov dizajn na isto mesto.
    pub fn save_current(&mut self) -> Result<(), String> {
        let c = self.current.as_mut().ok_or("Noben dizajn ni odprt.")?;
        if c.builtin {
            return Err("Vgrajene predloge ni mogoče spremeniti. Uporabi »Shrani kot...«.".into());
        }
        self.store.update_template(&c.id, &c.template)?;
        c.dirty = false;
        self.reload_designs();
        Ok(())
    }

    /// Shrani odprt dizajn kot nov uporabnikov dizajn, ki postane odprt. Vrne njegovo oznako.
    pub fn save_current_as(&mut self, name: &str) -> Result<String, String> {
        let c = self.current.as_mut().ok_or("Noben dizajn ni odprt.")?;
        let id = self.store.save_template(name, &c.template)?;
        if let Some(o) = self.cfg.text_offsets.get(&c.id).copied() {
            self.cfg.text_offsets.insert(id.clone(), o);
        }
        c.template.name = name.trim().to_string();
        c.id = id.clone();
        c.builtin = false;
        c.dirty = false;
        self.reload_designs();
        // nov dizajn je za čebelarja, ki je zdaj na nalepki
        let profile = self.cfg.fields.profile.clone();
        if !profile.is_empty() {
            self.cfg.design_profiles.insert(id.clone(), profile);
        }
        self.cfg.template_id = id.clone();
        self.select_design(&id);
        self.cfg.touch_recent(&id);
        Ok(id)
    }

    /// Shranjena kopija dizajna pod novim imenom. Vrne njeno oznako.
    pub fn duplicate_design(&mut self, id: &str, name: &str) -> Result<String, String> {
        let t = &self.design(id).ok_or("Tega dizajna ni več mogoče najti.")?.template;
        let new = self.store.save_template(name, t)?;
        if let Some(p) = self.cfg.design_profiles.get(id).cloned() {
            self.cfg.design_profiles.insert(new.clone(), p);
        }
        if let Some(o) = self.cfg.text_offsets.get(id).copied() {
            self.cfg.text_offsets.insert(new.clone(), o);
        }
        self.reload_designs();
        Ok(new)
    }

    /// Preimenuje uporabnikov dizajn; odprt dizajn obdrži neshranjene spremembe.
    pub fn rename_design(&mut self, id: &str, name: &str) -> Result<String, String> {
        let new = self.store.rename_template(id, name)?;
        self.cfg.rename_template_id(id, &new);
        if let Some(c) = self.current.as_mut().filter(|c| c.id == id) {
            c.id = new.clone();
            c.template.name = name.trim().to_string();
        }
        self.reload_designs();
        Ok(new)
    }

    pub fn delete_design(&mut self, id: &str) -> Result<(), String> {
        let template = self.design(id).map(|d| Box::new(d.template.clone()));
        self.store.delete_template(id)?;
        let recent = self.cfg.recent.clone();
        self.cfg.recent.retain(|r| r != id);
        let profile = self.cfg.design_profiles.remove(id);
        let offset = self.cfg.text_offsets.remove(id);
        self.cfg.design_quantity.remove(id);
        if let Some(template) = template {
            self.toast = Some(format!("Dizajn »{}« je izbrisan.", template.name));
            self.undo = Some(Undo::Design { id: id.to_string(), template, recent, profile, offset });
        }
        if self.current.as_ref().is_some_and(|c| c.id == id) {
            self.current = None;
        }
        self.reload_designs();
        Ok(())
    }

    /// Odstrani čebelarja; izbris je mogoče razveljaviti.
    pub fn delete_profile(&mut self, id: &str) -> Result<(), String> {
        let before = Box::new(self.cfg.clone());
        self.cfg.delete_profile(id)?;
        let name = before.profile(id).map(|p| p.name.clone()).unwrap_or_default();
        self.toast = Some(format!("Čebelar »{name}« je odstranjen."));
        self.undo = Some(Undo::Profile { before, after: Box::new(self.cfg.clone()) });
        Ok(())
    }

    /// Vrne zadnji izbris.
    pub fn undo_delete(&mut self) -> Result<(), String> {
        match self.undo.take() {
            None => return Ok(()),
            Some(Undo::Job { job, copies }) => {
                self.cfg.sheet_id.clone_from(&job.sheet_id);
                self.cfg.job = *job;
                self.cfg.copies = copies;
                // čebelar se je medtem lahko spremenil
                self.cfg.sync_profiles();
                self.toast = Some("Prejšnja pola je vrnjena.".into());
                return Ok(());
            }
            Some(Undo::Design { id, template, recent, profile, offset }) => {
                if self.design(&id).is_some() {
                    return Err("Dizajn s tem imenom medtem že obstaja.".into());
                }
                self.store.restore_template(&id, &template)?;
                self.cfg.recent = recent;
                self.cfg.text_offsets.extend(offset.map(|o| (id.clone(), o)));
                self.cfg.design_profiles.extend(profile.map(|p| (id, p)));
                self.reload_designs();
            }
            Some(Undo::Record { at, record }) => {
                let at = at.min(self.cfg.records.len());
                self.cfg.records.insert(at, record);
            }
            Some(Undo::Sheet(sheet)) => {
                self.store.save_sheet(&sheet)?;
                self.sheets = self.store.sheets();
            }
            Some(Undo::Profile { before, after }) => {
                let c = &mut self.cfg;
                for (i, p) in before.profiles.iter().enumerate() {
                    if c.profile(&p.id).is_none() {
                        c.profiles.insert(i.min(c.profiles.len()), p.clone());
                    }
                }
                for (design, p) in before.design_profiles {
                    c.design_profiles.entry(design).or_insert(p);
                }
                // kar se je medtem spremenilo, ostane
                if c.fields == after.fields {
                    c.fields = before.fields;
                }
                if c.job == after.job {
                    c.job = before.job;
                }
                if c.records == after.records {
                    c.records = before.records;
                }
                if c.presets == after.presets {
                    c.presets = before.presets;
                }
                c.sync_profiles();
            }
        }
        self.toast = Some("Izbris je razveljavljen.".into());
        Ok(())
    }

    /// Pot do slike; za rezervirano ime logotip trenutnega čebelarja.
    pub fn image_path(&self, name: &str) -> PathBuf {
        let name = if name == PROFILE_LOGO { self.cfg.fields.packer_logo.as_str() } else { name };
        self.store.assets_dir().join(name)
    }

    /// Razmerje širina : višina slike s tem imenom (datoteka, logotip ali slika iz knjižnice).
    pub fn image_aspect(&self, name: &str) -> Option<f64> {
        if clipart::is_named(name) {
            render::clip_aspect(name)
        } else {
            render::image_aspect(&self.image_path(name))
        }
    }

    /// Vsebina, s katero so narisani predogledi.
    pub fn sample_fields(&self) -> Fields {
        self.cfg.fields.clone()
    }

    /// Vsebina za sličico dizajna v seznamu: prilagojena njegovemu izdelku.
    pub fn card_fields(&self, d: &TemplateEntry) -> Fields {
        self.cfg.preview_fields(&d.id, &d.template)
    }

    /// Vsebina za sličico v katalogu: vgrajeni dizajni pokažejo vsak svojo vrsto medu s prevodom, da
    /// galerija ni videti enolična. Samo za sliko: izbrani dizajn dobi uporabnikove podatke.
    pub fn catalogue_fields(&self, d: &TemplateEntry) -> Fields {
        let mut f = self.card_fields(d);
        if let Some(kind) = preview_kind(&d.id).filter(|_| d.builtin) {
            f.kind = kind.into();
            f.subtitle = english_for(kind).unwrap_or_default().into();
        }
        f
    }

    /// Dizajn, kot je narisan v predogledih (brez popravka svetlosti).
    pub fn render_design(&self, t: &Template, fields: &Fields, prefix: &str) -> Rendered {
        let options = Options { assets_dir: Some(self.store.assets_dir()), id_prefix: prefix.to_string(), ..Default::default() };
        render::render(t, &fields.values_for(t), &options)
    }

    /// Isti izris kot [`Session::render_design`], pripravljen za nit v ozadju (sličice v seznamih).
    pub fn design_work(&self, t: &Template, fields: &Fields) -> super::thumbs::Work {
        let options = Options { assets_dir: Some(self.store.assets_dir()), ..Default::default() };
        let (t, values) = (t.clone(), fields.values_for(t));
        Box::new(move || render::render(&t, &values, &options))
    }

    /// Pole, na katere sodi ta oblika; če ni nobene, navaden list A4 z izrezom po črti.
    pub fn sheets_for(&self, shape: &Shape) -> Vec<SheetDef> {
        let fitting: Vec<SheetDef> = self.sheets.iter().filter(|s| s.fits(shape)).cloned().collect();
        if fitting.is_empty() {
            vec![SheetDef::auto_for(shape)]
        } else {
            fitting
        }
    }

    /// Neshranjene spremembe odprtega dizajna zapiše v osnutek; ko jih ni več, osnutek počisti.
    pub fn save_draft(&mut self) -> Result<(), String> {
        match self.current.as_ref().filter(|c| c.dirty) {
            Some(c) => {
                if self.draft.as_ref().is_some_and(|d| d.id == c.id && d.template == c.template) {
                    return Ok(());
                }
                let draft = Draft { id: c.id.clone(), builtin: c.builtin, template: c.template.clone() };
                safety::save_draft(&self.store, &draft)?;
                self.draft = Some(draft);
            }
            None => {
                if self.draft.take().is_some() {
                    safety::clear_draft(&self.store);
                }
            }
        }
        Ok(())
    }

    /// Po nenadnem koncu programa odpre dizajn iz osnutka. `true`, če ga je kaj obnoviti.
    pub fn recover_draft(&mut self) -> bool {
        let Some(mut draft) = safety::load_draft(&self.store) else {
            safety::clear_draft(&self.store);
            return false;
        };
        // dizajna, ki ga na seznamu ni več, ni mogoče prepisati: shrani se kot nov
        let known = self.design(&draft.id).map(|d| (d.builtin, d.template == draft.template));
        if known.is_some_and(|(_, same)| same) {
            safety::clear_draft(&self.store);
            return false;
        }
        draft.builtin = known.map_or(true, |(builtin, _)| builtin);
        self.current = Some(OpenDesign { id: draft.id.clone(), builtin: draft.builtin, template: draft.template.clone(), dirty: true });
        if known.is_some() {
            self.select_design(&draft.id);
        }
        self.draft = Some(draft);
        true
    }

    /// Vse zamenja s podatki iz kopije; zdajšnje stanje se prej shrani kot nova samodejna kopija.
    pub fn restore_backup(&mut self, path: &std::path::Path) -> Result<(), String> {
        self.cfg = safety::restore(&self.store, &self.cfg, path)?;
        self.saved = self.cfg.clone();
        self.restores += 1;
        self.sheets = self.store.sheets();
        self.current = None;
        self.undo = None;
        self.config_lost = false;
        self.reload_designs();
        self.toast = Some("Kopija je obnovljena.".into());
        Ok(())
    }

    pub fn has_unsaved(&self) -> bool {
        self.cfg_dirty || self.cfg != self.saved
    }

    /// Zapiše nastavitve na disk.
    pub fn save_config(&mut self) -> Result<(), String> {
        self.store.save(&self.cfg)?;
        self.saved = self.cfg.clone();
        self.cfg_dirty = false;
        Ok(())
    }
}
