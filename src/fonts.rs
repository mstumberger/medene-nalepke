//! Pisave: vgrajene (seznam in viri: `font_list`) in uvožene med delovanjem.
use crate::font_list::{Family, File, GROUPS};
use rustybuzz::ttf_parser;
use std::collections::HashMap;
use std::io::Read;
use std::ops::Range;
use std::sync::{LazyLock, OnceLock, PoisonError, RwLock, RwLockReadGuard};

pub struct Font {
    pub family: &'static str,
    pub weight: u16,
    pub italic: bool,
    pub face: rustybuzz::Face<'static>,
}

/// Datoteka pisave; stisnjena se razširi šele, ko jo kdo prvič potrebuje, in ostane v pomnilniku.
struct Source {
    file: &'static File,
    data: OnceLock<&'static [u8]>,
}

impl Source {
    fn data(&self) -> &'static [u8] {
        self.data.get_or_init(|| if self.file.packed { Box::leak(unpack(self.file).into_boxed_slice()) } else { self.file.data })
    }
}

fn unpack(file: &File) -> Vec<u8> {
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(file.data).read_to_end(&mut out).expect("veljavna stisnjena pisava");
    out
}

/// En rez vgrajene pisave.
struct Slot {
    family: &'static str,
    weight: u16,
    italic: bool,
    source: usize,
    font: OnceLock<Font>,
}

struct Built {
    sources: Vec<Source>,
    slots: Vec<Slot>,
    /// družina -> njeni rezi v `slots`
    index: HashMap<&'static str, Range<usize>>,
}

impl Built {
    fn font(&self, slot: &'static Slot) -> &'static Font {
        slot.font.get_or_init(|| {
            let mut face = rustybuzz::Face::from_slice(self.sources[slot.source].data(), 0).expect("veljavna pisava");
            if face.is_variable() {
                let tag = ttf_parser::Tag::from_bytes(b"wght");
                face.set_variations(&[rustybuzz::Variation { tag, value: f32::from(slot.weight) }]);
            }
            Font { family: slot.family, weight: slot.weight, italic: slot.italic, face }
        })
    }

    fn family(&'static self, name: &str) -> &'static [Slot] {
        self.index.get(name).map_or(&[], |r| &self.slots[r.clone()])
    }
}

fn listed() -> impl Iterator<Item = &'static Family> {
    GROUPS.iter().flat_map(|g| g.1)
}

fn built() -> &'static Built {
    static BUILT: OnceLock<Built> = OnceLock::new();
    BUILT.get_or_init(|| {
        let mut b = Built { sources: Vec::new(), slots: Vec::new(), index: HashMap::new() };
        for f in listed() {
            let start = b.slots.len();
            for file in f.files {
                let source = b.sources.len();
                b.sources.push(Source { file, data: OnceLock::new() });
                b.slots.extend(file.weights.iter().map(|&weight| Slot { family: f.name, weight, italic: file.italic, source, font: OnceLock::new() }));
            }
            b.index.insert(f.name, start..b.slots.len());
        }
        b
    })
}

/// Skupine pisav za izbirnik in imena družin v njih.
pub static CATEGORIES: LazyLock<Vec<(&'static str, Vec<&'static str>)>> =
    LazyLock::new(|| GROUPS.iter().map(|(group, families)| (*group, families.iter().map(|f| f.name).collect())).collect());

/// Ali je družina vgrajena v program.
pub fn is_built_in(family: &str) -> bool {
    built().index.contains_key(family)
}

/// Ime vgrajene družine za prikaz, npr. "IBM Plex Sans"; `None`, če ni vgrajena.
pub fn label(family: &str) -> Option<&'static str> {
    static LABELS: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| listed().map(|f| (f.name, f.label)).collect());
    LABELS.get(family).copied()
}

/// Surovi podatki pisave (za vmesnik).
pub fn raw(family: &str, weight: u16) -> &'static [u8] {
    let slot = built().family(family).iter().find(|s| s.weight == weight).expect("vgrajena pisava");
    built().sources[slot.source].data()
}

/// Uvoz SVG zna iz spremenljive pisave vzeti le privzeti rez (lahko je najtanjši): teh mu ne damo.
fn fixed(data: &[u8]) -> bool {
    ttf_parser::Face::parse(data, 0).is_ok_and(|f| !f.is_variable())
}

/// Podatki nestisnjenih vgrajenih in vseh uvoženih pisav (za uvoz SVG).
pub(crate) fn all_data() -> Vec<&'static [u8]> {
    let plain = listed().flat_map(|f| f.files).filter(|f| !f.packed).map(|f| f.data).filter(|d| fixed(d));
    plain.chain(user().iter().map(|u| u.data)).collect()
}

/// Podatki stisnjenih vgrajenih pisav, ki jih besedilo (SVG) omenja po imenu.
pub(crate) fn packed_data_named_in(text: &str) -> Vec<Vec<u8>> {
    let named = listed().filter(|f| text.contains(f.label));
    named.flat_map(|f| f.files).filter(|f| f.packed).map(unpack).filter(|d| fixed(d)).collect()
}

/// Podatki o eni pisavi.
#[derive(Clone, Debug, PartialEq)]
pub struct FontInfo {
    /// ime družine, kot se zapiše v predlogo (`RunDef::font`)
    pub family: String,
    pub weight: u16,
    pub italic: bool,
}

/// Družina pisav z vsemi razpoložljivimi rezi (debelina, ležeče).
#[derive(Clone, Debug, PartialEq)]
pub struct FamilyInfo {
    pub name: String,
    pub faces: Vec<(u16, bool)>,
}

/// Največja velikost uvožene pisave.
pub const MAX_FONT_BYTES: usize = 20 * 1024 * 1024;
const MAX_FAMILY_CHARS: usize = 80;

struct UserFont {
    font: &'static Font,
    data: &'static [u8],
}

/// Pisave, uvožene med delovanjem. Podatki ostanejo v pomnilniku do konca programa.
static USER: RwLock<Vec<UserFont>> = RwLock::new(Vec::new());

fn user() -> RwLockReadGuard<'static, Vec<UserFont>> {
    // panika drugje ne sme onemogočiti pisav: seznam je vedno v celoti veljaven
    USER.read().unwrap_or_else(PoisonError::into_inner)
}

/// Ime družine iz tabele `name` (tipografska družina ima prednost pred osnovno).
fn family_name(face: &ttf_parser::Face) -> Option<String> {
    let find = |id: u16, english: bool| {
        face.names()
            .into_iter()
            .filter(|n| n.name_id == id && (!english || n.language_id == 0x0409))
            .find_map(|n| n.to_string())
            .map(|s| s.chars().filter(|c| !c.is_control()).take(MAX_FAMILY_CHARS).collect::<String>().trim().to_string())
            .filter(|s| !s.is_empty())
    };
    use ttf_parser::name_id::{FAMILY, TYPOGRAPHIC_FAMILY};
    find(TYPOGRAPHIC_FAMILY, true)
        .or_else(|| find(TYPOGRAPHIC_FAMILY, false))
        .or_else(|| find(FAMILY, true))
        .or_else(|| find(FAMILY, false))
}

/// Doda pisavo TTF ali OTF. Vsebina je nezaupljiva: kar ni berljiva pisava z obrisi, se zavrne.
/// Vgrajenih pisav ni mogoče zamenjati: družina z enakim imenom dobi pripono "(uvožena)".
pub fn register(bytes: Vec<u8>) -> Result<FontInfo, String> {
    const BAD: &str = "Datoteka ni veljavna pisava TTF ali OTF.";
    if bytes.len() > MAX_FONT_BYTES {
        return Err("Datoteka s pisavo je prevelika (največ 20 MB).".into());
    }
    let (family, weight, italic) = {
        let face = rustybuzz::Face::from_slice(&bytes, 0).ok_or(BAD)?;
        let t = face.tables();
        if face.number_of_glyphs() < 2 || (t.glyf.is_none() && t.cff.is_none() && t.cff2.is_none()) {
            return Err(BAD.into());
        }
        let name = family_name(&face).ok_or("Pisava nima zapisanega imena, zato je ni mogoče uporabiti.")?;
        let name = if is_built_in(&name) { format!("{name} (uvožena)") } else { name };
        (name, face.weight().to_number().clamp(1, 1000), face.is_italic() || face.is_oblique())
    };
    let info = FontInfo { family: family.clone(), weight, italic };
    let mut list = USER.write().unwrap_or_else(PoisonError::into_inner);
    let same = |u: &UserFont| u.font.family == family && u.font.weight == weight && u.font.italic == italic;
    let old = list.iter().position(same);
    if old.is_some_and(|i| list[i].data == bytes.as_slice()) {
        return Ok(info);
    }
    let data: &'static [u8] = Box::leak(bytes.into_boxed_slice());
    let face = rustybuzz::Face::from_slice(data, 0).ok_or(BAD)?;
    let font: &'static Font = Box::leak(Box::new(Font { family: Box::leak(family.into_boxed_str()), weight, italic, face }));
    let new = UserFont { font, data };
    match old {
        // nova različica iste pisave zamenja staro
        Some(i) => list[i] = new,
        None => list.push(new),
    }
    Ok(info)
}

/// Najprej vgrajene družine, nato uvožene po abecedi; rezi po debelini.
pub fn families() -> Vec<FamilyInfo> {
    static BUILT: LazyLock<Vec<FamilyInfo>> = LazyLock::new(|| {
        let faces = |name: &str| {
            let mut faces: Vec<_> = built().family(name).iter().map(|s| (s.weight, s.italic)).collect();
            faces.sort();
            faces
        };
        listed().map(|f| FamilyInfo { name: f.name.to_string(), faces: faces(f.name) }).collect()
    });
    let mut imported: Vec<FamilyInfo> = Vec::new();
    for f in user().iter().map(|u| u.font) {
        match imported.iter_mut().find(|x| x.name == f.family) {
            Some(x) => x.faces.push((f.weight, f.italic)),
            None => imported.push(FamilyInfo { name: f.family.to_string(), faces: vec![(f.weight, f.italic)] }),
        }
    }
    imported.sort_by_cached_key(|f| f.name.to_lowercase());
    imported.iter_mut().for_each(|f| f.faces.sort());
    let mut out = BUILT.clone();
    out.extend(imported);
    out
}

/// Najbližja pisava: ista družina, če je mogoče isti nagib, najbližja debelina.
/// Neznana družina pade na Barlow.
pub fn find(family: &str, weight: u16, italic: bool) -> &'static Font {
    let far = |w: u16, i: bool| (i != italic, w.abs_diff(weight));
    let of = |name: &str| built().family(name).iter().min_by_key(|s| far(s.weight, s.italic)).map(|s| built().font(s));
    of(family)
        .or_else(|| user().iter().map(|u| u.font).filter(|f| f.family == family).min_by_key(|f| far(f.weight, f.italic)))
        .or_else(|| of("barlow"))
        .expect("vsaj ena pisava v družini")
}
