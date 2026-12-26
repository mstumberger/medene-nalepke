//! Paket dizajna (`.nalepka`) in varnostna kopija: ena datoteka TOML z vdelanimi slikami in
//! pisavami (base64). Uvoz je nezaupljiv vhod: omejene velikosti, predloga gre skozi
//! `sanitized`, nobena pot iz datoteke se ne uporabi.
use crate::config::{parse_config, read_limited, safe_id, write_atomic, Config, Store};
use crate::data::log;
use crate::fonts;
use crate::my_pictures;
use crate::clipart;
use crate::render::PROFILE_LOGO;
use crate::sheet::parse_sheets;
use crate::template::{Element, Template};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const DESIGN_EXT: &str = "nalepka";
pub const BACKUP_EXT: &str = "nalepke-kopija";
pub const MAX_PACKAGE_BYTES: u64 = 40 * 1024 * 1024;
pub const MAX_BACKUP_BYTES: u64 = 200 * 1024 * 1024;
const MAX_TEMPLATE_BYTES: usize = 4 * 1024 * 1024;
const MAX_ELEMENTS: usize = 500;
const MAX_FILES: usize = 200;
const MAX_OWN: usize = 2000;
const MAX_DESIGNS: usize = 500;
const DESIGN_FORMAT: &str = "medene-nalepka";
const BACKUP_FORMAT: &str = "medene-kopija";
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Default)]
struct Blob {
    name: String,
    data: String,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Design {
    id: String,
    toml: String,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Package {
    format: String,
    version: u32,
    settings: String,
    sheets: String,
    log: String,
    old_log: String,
    design: Vec<Design>,
    image: Vec<Blob>,
    font: Vec<Blob>,
    /// knjižnica »Moje slike« (samo v varnostni kopiji)
    own: Vec<Own>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Own {
    name: String,
    data: String,
}

fn blob(name: &str, path: &Path) -> Result<Blob, String> {
    let bytes = read_limited(path, 20 * 1024 * 1024).map_err(|_| format!("Datoteke »{name}« ni mogoče prebrati."))?;
    Ok(Blob { name: name.to_string(), data: BASE64.encode(bytes) })
}

/// Imena slik, ki jih predloga uporablja; vsaki sliki da ime brez poti in jo doda v paket.
fn embed_images(store: &Store, t: &mut Template, names: &mut BTreeMap<String, String>, out: &mut Vec<Blob>) {
    let pictures = t.elements.iter_mut().filter_map(|l| match &mut l.el {
        Element::Image { file, .. } => Some(file),
        _ => None,
    });
    for file in pictures.chain(t.references.iter_mut().map(|r| &mut r.file)) {
        // logotip čebelarja ni del dizajna; slika iz knjižnice je že v programu
        if file == PROFILE_LOGO || clipart::is_named(file) {
            continue;
        }
        if let Some(name) = names.get(file.as_str()) {
            *file = name.clone();
            continue;
        }
        let path = Path::new(file.as_str());
        let path = if path.is_absolute() { path.to_path_buf() } else { store.assets_dir().join(path) };
        let Some(base) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
        if crate::render::image_aspect(&path).is_none() {
            continue;
        }
        let mut name = base.clone();
        let mut n = 2;
        while out.iter().any(|b| b.name == name) {
            name = format!("{n}-{base}");
            n += 1;
        }
        let Ok(b) = blob(&name, &path) else { continue };
        out.push(b);
        names.insert(file.clone(), name.clone());
        *file = name;
    }
}

/// Uvožene pisave, ki jih predloge uporabljajo (`None` = vse).
fn embed_fonts(store: &Store, families: Option<&BTreeSet<String>>) -> Vec<Blob> {
    store
        .font_files()
        .into_iter()
        .filter(|(_, path)| {
            let Some(wanted) = families else { return true };
            read_limited(path, 20 * 1024 * 1024)
                .ok()
                .and_then(|b| fonts::register(b).ok())
                .is_some_and(|i| wanted.contains(&i.family))
        })
        .filter_map(|(name, path)| blob(&name, &path).ok())
        .collect()
}

fn write_package(p: &Package) -> Result<String, String> {
    toml::to_string(p).map_err(|_| "Datoteke ni bilo mogoče sestaviti.".into())
}

pub fn export_design(store: &Store, t: &Template) -> Result<String, String> {
    let mut t = t.clone();
    let mut images = Vec::new();
    embed_images(store, &mut t, &mut BTreeMap::new(), &mut images);
    let families: BTreeSet<String> = t
        .elements
        .iter()
        .filter_map(|l| match &l.el {
            Element::Text(text) => Some(text.runs.iter().map(|r| r.font.clone())),
            _ => None,
        })
        .flatten()
        .collect();
    let text = write_package(&Package {
        format: DESIGN_FORMAT.into(),
        version: VERSION,
        design: vec![Design { id: String::new(), toml: t.to_toml() }],
        image: images,
        font: embed_fonts(store, Some(&families)),
        ..Default::default()
    })?;
    if text.len() as u64 > MAX_PACKAGE_BYTES {
        return Err("Dizajn s slikami je prevelik za eno datoteko (največ 40 MB).".into());
    }
    Ok(text)
}

fn open(bytes: &[u8], format: &str, max: u64) -> Result<Package, String> {
    if bytes.len() as u64 > max {
        return Err(format!("Datoteka je prevelika (največ {} MB).", max / 1024 / 1024));
    }
    let bad = || "Datoteka ni veljavna ali je pokvarjena.".to_string();
    let p: Package = toml::from_str(std::str::from_utf8(bytes).map_err(|_| bad())?).map_err(|_| bad())?;
    if p.format != format {
        return Err(bad());
    }
    if p.version != VERSION {
        return Err("Datoteko je naredila druga različica programa.".into());
    }
    if p.design.len() > MAX_DESIGNS || p.image.len() > MAX_FILES || p.font.len() > MAX_FILES || p.own.len() > MAX_OWN {
        return Err("V datoteki je preveč dizajnov ali datotek.".into());
    }
    Ok(p)
}

fn read_template(toml: &str) -> Result<Template, String> {
    if toml.len() > MAX_TEMPLATE_BYTES {
        return Err("Predloga v datoteki je prevelika.".into());
    }
    let t = Template::from_toml(toml).map_err(|_| "Predloga v datoteki ni veljavna.".to_string())?;
    if t.elements.len() > MAX_ELEMENTS {
        return Err("Predloga v datoteki ima preveč elementov.".into());
    }
    Ok(t.sanitized())
}

fn decode(b: &Blob) -> Result<Vec<u8>, String> {
    BASE64.decode(b.data.as_bytes()).map_err(|_| "Datoteka ni veljavna ali je pokvarjena.".into())
}

/// Shrani slike in pisave iz paketa. Vrne preslikavo imen slik.
fn store_files(store: &Store, p: &Package) -> Result<BTreeMap<String, String>, String> {
    let mut names = BTreeMap::new();
    for b in &p.image {
        names.insert(b.name.clone(), store.add_image(&b.name, &decode(b)?)?);
    }
    for b in &p.font {
        store.add_font(&b.name, &decode(b)?)?;
    }
    Ok(names)
}

/// Slike v predlogi smejo kazati samo na slike iz paketa; drugi slikovni elementi odpadejo.
fn retarget(t: &mut Template, names: &BTreeMap<String, String>) {
    t.references.retain_mut(|r| clipart::is_named(&r.file) || names.get(&r.file).map(|name| r.file = name.clone()).is_some());
    t.elements.retain_mut(|layer| match &mut layer.el {
        Element::Image { file, .. } if file == PROFILE_LOGO || clipart::is_named(file) => true,
        Element::Image { file, .. } => match names.get(file.as_str()) {
            Some(name) => {
                *file = name.clone();
                true
            }
            None => false,
        },
        _ => true,
    });
}

/// Uvozi dizajn kot nov uporabnikov dizajn. Vrne njegovo oznako.
pub fn import_design(store: &Store, bytes: &[u8]) -> Result<String, String> {
    let p = open(bytes, DESIGN_FORMAT, MAX_PACKAGE_BYTES)?;
    let [design] = p.design.as_slice() else { return Err("Datoteka ne vsebuje natanko enega dizajna.".into()) };
    let mut t = read_template(&design.toml)?;
    let names = store_files(store, &p)?;
    retarget(&mut t, &names);
    let name: String = t.name.chars().filter(|c| !c.is_control()).take(80).collect();
    let name = if name.trim().is_empty() { "Uvožen dizajn" } else { name.trim() };
    store.save_template(name, &t)
}

/// Varnostna kopija vseh uporabnikovih dizajnov, slik, pisav, nastavitev, pol in dnevnika.
pub fn export_backup(store: &Store, cfg: &Config) -> Result<String, String> {
    let mut images = Vec::new();
    let mut names = BTreeMap::new();
    let mut designs = Vec::new();
    for entry in store.templates().into_iter().filter(|t| !t.builtin) {
        let mut t = entry.template;
        embed_images(store, &mut t, &mut names, &mut images);
        designs.push(Design { id: entry.id, toml: t.to_toml() });
    }
    // tudi slike, ki jih noben dizajn ne uporablja
    for a in store.assets() {
        if !images.iter().any(|b| b.name == a.name) {
            if let Ok(b) = blob(&a.name, &a.path) {
                images.push(b);
            }
        }
    }
    let own = my_pictures::list(store)
        .into_iter()
        .filter_map(|p| Some(Own { data: blob(&p.file, &my_pictures::dir(store).join(&p.file)).ok()?.data, name: p.name }))
        .collect();
    let text_file = |name: &str| {
        read_limited(&store.dir().join(name), 8 * 1024 * 1024).ok().and_then(|b| String::from_utf8(b).ok()).unwrap_or_default()
    };
    let text = write_package(&Package {
        format: BACKUP_FORMAT.into(),
        version: VERSION,
        settings: toml::to_string(cfg).map_err(|_| "Nastavitev ni bilo mogoče zapisati.")?,
        sheets: text_file("pole.toml"),
        log: text_file(log::LOG_FILE),
        old_log: text_file(log::OLD_FILE),
        design: designs,
        image: images,
        font: embed_fonts(store, None),
        own,
    })?;
    if text.len() as u64 > MAX_BACKUP_BYTES {
        return Err("Varnostna kopija bi bila prevelika (največ 200 MB).".into());
    }
    Ok(text)
}

/// Obnovi varnostno kopijo: nastavitve se zamenjajo (stare ostanejo v
/// `nastavitve.toml.pred-obnovo`), dizajni z isto oznako se prepišejo, drugi ostanejo.
/// Najprej se preveri vse, šele nato zapiše. Vrne nove nastavitve.
pub fn import_backup(store: &Store, bytes: &[u8]) -> Result<Config, String> {
    let p = open(bytes, BACKUP_FORMAT, MAX_BACKUP_BYTES)?;
    let mut cfg = parse_config(p.settings.as_bytes()).ok_or("Nastavitve v kopiji niso veljavne.")?;
    let mut designs = Vec::new();
    for d in &p.design {
        if !safe_id(&d.id) {
            return Err("Oznaka dizajna v kopiji ni dovoljena.".into());
        }
        designs.push((d.id.clone(), read_template(&d.toml)?));
    }
    if !p.sheets.is_empty() && parse_sheets(&p.sheets).is_err() {
        return Err("Pole v kopiji niso veljavne.".into());
    }
    let names = store_files(store, &p)?;
    for (id, mut t) in designs {
        retarget(&mut t, &names);
        store.restore_template(&id, &t)?;
    }
    for o in &p.own {
        let data = BASE64.decode(o.data.as_bytes()).map_err(|_| "Datoteka ni veljavna ali je pokvarjena.")?;
        my_pictures::restore(store, &o.name, &data)?;
    }
    // slika je ob obnovi lahko dobila drugo ime; logotipa, ki ga v kopiji ni, ni več
    for profile in &mut cfg.profiles {
        profile.logo = names.get(&profile.logo).cloned().unwrap_or_default();
    }
    cfg.sync_profiles();
    const FAIL: &str = "Kopije ni bilo mogoče obnoviti. Preveri prostor na disku.";
    for (name, text) in [("pole.toml", &p.sheets), (log::LOG_FILE, &p.log), (log::OLD_FILE, &p.old_log)] {
        if !text.is_empty() {
            write_atomic(&store.dir().join(name), text.as_bytes()).map_err(|_| FAIL)?;
        }
    }
    if let Ok(old) = std::fs::read(store.dir().join("nastavitve.toml")) {
        write_atomic(&store.dir().join("nastavitve.toml.pred-obnovo"), &old).map_err(|_| FAIL)?;
    }
    store.save(&cfg)?;
    Ok(cfg)
}
