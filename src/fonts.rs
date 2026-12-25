//! Pisave: vgrajene (OFL, prevedene v binarko z `include_bytes!`) in uvožene med delovanjem.
use rustybuzz::ttf_parser;
use std::sync::{OnceLock, PoisonError, RwLock, RwLockReadGuard};

pub struct Font {
    pub family: &'static str,
    pub weight: u16,
    pub italic: bool,
    pub face: rustybuzz::Face<'static>,
}

macro_rules! font {
    ($fam:literal, $w:literal, $it:literal, $path:literal) => {
        ($fam, $w, $it, include_bytes!(concat!("../fonts/", $path)) as &'static [u8])
    };
}

const RAW: &[(&str, u16, bool, &[u8])] = &[
    font!("barlow", 500, false, "barlow/barlow-500-normal.ttf"),
    font!("barlow", 600, false, "barlow/barlow-600-normal.ttf"),
    font!("barlow", 700, false, "barlow/barlow-700-normal.ttf"),
    font!("barlow", 800, false, "barlow/barlow-800-normal.ttf"),
    font!("barlow", 800, true, "barlow/barlow-800-italic.ttf"),
    font!("barlow", 900, true, "barlow/barlow-900-italic.ttf"),
    font!("barlow-condensed", 500, false, "barlow-condensed/barlow-condensed-500-normal.ttf"),
    font!("barlow-condensed", 600, false, "barlow-condensed/barlow-condensed-600-normal.ttf"),
    font!("nunito", 600, false, "nunito/nunito-600-normal.ttf"),
    font!("nunito", 700, false, "nunito/nunito-700-normal.ttf"),
    font!("nunito", 800, false, "nunito/nunito-800-normal.ttf"),
    font!("nunito", 900, false, "nunito/nunito-900-normal.ttf"),
    font!("rokkitt", 800, false, "rokkitt/rokkitt-800-normal.ttf"),
    font!("rokkitt", 900, false, "rokkitt/rokkitt-900-normal.ttf"),
    font!("jetbrains-mono", 500, false, "jetbrains-mono/jetbrains-mono-500-normal.ttf"),
    font!("jetbrains-mono", 700, false, "jetbrains-mono/jetbrains-mono-700-normal.ttf"),
    // dodane pisave; vir in licence: fonts/seznam-pisav/LICENSE
    // datoteka »-wght« je spremenljiva pisava: ena datoteka, več debelin
    font!("playfair-display", 400, false, "playfair-display/playfair-display-wght.ttf"),
    font!("playfair-display", 700, false, "playfair-display/playfair-display-wght.ttf"),
    font!("playfair-display", 900, false, "playfair-display/playfair-display-wght.ttf"),
    font!("cormorant-garamond", 500, false, "cormorant-garamond/cormorant-garamond-wght.ttf"),
    font!("cormorant-garamond", 700, false, "cormorant-garamond/cormorant-garamond-wght.ttf"),
    font!("eb-garamond", 400, false, "eb-garamond/eb-garamond-wght.ttf"),
    font!("eb-garamond", 700, false, "eb-garamond/eb-garamond-wght.ttf"),
    font!("lora", 400, false, "lora/lora-wght.ttf"),
    font!("lora", 700, false, "lora/lora-wght.ttf"),
    font!("libre-baskerville", 400, false, "libre-baskerville/libre-baskerville-wght.ttf"),
    font!("libre-baskerville", 700, false, "libre-baskerville/libre-baskerville-wght.ttf"),
    font!("zilla-slab", 400, false, "zilla-slab/zilla-slab-400-normal.ttf"),
    font!("zilla-slab", 700, false, "zilla-slab/zilla-slab-700-normal.ttf"),
    font!("bitter", 400, false, "bitter/bitter-wght.ttf"),
    font!("bitter", 700, false, "bitter/bitter-wght.ttf"),
    font!("bitter", 900, false, "bitter/bitter-wght.ttf"),
    font!("arvo", 400, false, "arvo/arvo-400-normal.ttf"),
    font!("arvo", 700, false, "arvo/arvo-700-normal.ttf"),
    font!("montserrat", 400, false, "montserrat/montserrat-wght.ttf"),
    font!("montserrat", 700, false, "montserrat/montserrat-wght.ttf"),
    font!("montserrat", 800, false, "montserrat/montserrat-wght.ttf"),
    font!("poppins", 400, false, "poppins/poppins-400-normal.ttf"),
    font!("poppins", 700, false, "poppins/poppins-700-normal.ttf"),
    font!("raleway", 400, false, "raleway/raleway-wght.ttf"),
    font!("raleway", 700, false, "raleway/raleway-wght.ttf"),
    font!("raleway", 800, false, "raleway/raleway-wght.ttf"),
    font!("work-sans", 400, false, "work-sans/work-sans-wght.ttf"),
    font!("work-sans", 700, false, "work-sans/work-sans-wght.ttf"),
    font!("source-sans-3", 400, false, "source-sans-3/source-sans-3-wght.ttf"),
    font!("source-sans-3", 700, false, "source-sans-3/source-sans-3-wght.ttf"),
    font!("oswald", 400, false, "oswald/oswald-wght.ttf"),
    font!("oswald", 700, false, "oswald/oswald-wght.ttf"),
    font!("roboto-condensed", 400, false, "roboto-condensed/roboto-condensed-wght.ttf"),
    font!("roboto-condensed", 700, false, "roboto-condensed/roboto-condensed-wght.ttf"),
    font!("archivo-narrow", 400, false, "archivo-narrow/archivo-narrow-wght.ttf"),
    font!("archivo-narrow", 700, false, "archivo-narrow/archivo-narrow-wght.ttf"),
    font!("abril-fatface", 400, false, "abril-fatface/abril-fatface-400-normal.ttf"),
    font!("bebas-neue", 400, false, "bebas-neue/bebas-neue-400-normal.ttf"),
    font!("alfa-slab-one", 400, false, "alfa-slab-one/alfa-slab-one-400-normal.ttf"),
    font!("lobster", 400, false, "lobster/lobster-400-normal.ttf"),
    font!("righteous", 400, false, "righteous/righteous-400-normal.ttf"),
    font!("dancing-script", 400, false, "dancing-script/dancing-script-wght.ttf"),
    font!("dancing-script", 700, false, "dancing-script/dancing-script-wght.ttf"),
    font!("great-vibes", 400, false, "great-vibes/great-vibes-400-normal.ttf"),
    font!("pacifico", 400, false, "pacifico/pacifico-400-normal.ttf"),
    font!("sacramento", 400, false, "sacramento/sacramento-400-normal.ttf"),
    font!("caveat", 400, false, "caveat/caveat-wght.ttf"),
    font!("caveat", 700, false, "caveat/caveat-wght.ttf"),
    font!("kalam", 400, false, "kalam/kalam-400-normal.ttf"),
    font!("kalam", 700, false, "kalam/kalam-700-normal.ttf"),
    font!("amatic-sc", 400, false, "amatic-sc/amatic-sc-400-normal.ttf"),
    font!("amatic-sc", 700, false, "amatic-sc/amatic-sc-700-normal.ttf"),
    font!("special-elite", 400, false, "special-elite/special-elite-400-normal.ttf"),
    font!("courier-prime", 400, false, "courier-prime/courier-prime-400-normal.ttf"),
    font!("courier-prime", 700, false, "courier-prime/courier-prime-700-normal.ttf"),
    font!("im-fell-english", 400, false, "im-fell-english/im-fell-english-400-normal.ttf"),
    font!("quicksand", 400, false, "quicksand/quicksand-wght.ttf"),
    font!("quicksand", 700, false, "quicksand/quicksand-wght.ttf"),
    font!("fredoka", 400, false, "fredoka/fredoka-wght.ttf"),
    font!("fredoka", 700, false, "fredoka/fredoka-wght.ttf"),
];

/// Skupine pisav za izbirnik, v tem vrstnem redu. Uvožene pisave imajo svojo skupino.
pub const CATEGORIES: &[(&str, &[&str])] = &[
    ("Serifne", &["rokkitt", "playfair-display", "cormorant-garamond", "eb-garamond", "lora", "libre-baskerville", "zilla-slab", "bitter", "arvo"]),
    ("Brez serifov", &["barlow", "montserrat", "poppins", "raleway", "work-sans", "source-sans-3", "jetbrains-mono"]),
    ("Ozke", &["barlow-condensed", "oswald", "roboto-condensed", "archivo-narrow"]),
    ("Naslovne", &["abril-fatface", "bebas-neue", "alfa-slab-one", "lobster", "righteous"]),
    ("Pisane", &["dancing-script", "great-vibes", "pacifico", "sacramento"]),
    ("Ročne", &["caveat", "kalam", "amatic-sc"]),
    ("Starinske", &["special-elite", "courier-prime", "im-fell-english"]),
    ("Zaobljene", &["nunito", "quicksand", "fredoka"]),
];

/// Surovi podatki pisave (za vmesnik).
pub fn raw(family: &str, weight: u16) -> &'static [u8] {
    RAW.iter()
        .find(|f| f.0 == family && f.1 == weight)
        .map(|f| f.3)
        .expect("vgrajena pisava")
}

/// Podatki vseh vgrajenih in uvoženih pisav (za uvoz SVG).
pub(crate) fn all_data() -> Vec<&'static [u8]> {
    let mut built: Vec<&'static [u8]> = RAW.iter().map(|f| f.3).collect();
    // spremenljiva pisava je v seznamu večkrat, podatki pa so eni
    built.dedup_by_key(|d| d.as_ptr());
    built.into_iter().chain(user().iter().map(|u| u.data)).collect()
}

fn all() -> &'static Vec<Font> {
    static FONTS: OnceLock<Vec<Font>> = OnceLock::new();
    FONTS.get_or_init(|| {
        RAW.iter()
            .map(|&(family, weight, italic, data)| {
                let mut face = rustybuzz::Face::from_slice(data, 0).expect("veljavna pisava");
                if face.is_variable() {
                    let tag = ttf_parser::Tag::from_bytes(b"wght");
                    face.set_variations(&[rustybuzz::Variation { tag, value: f32::from(weight) }]);
                }
                Font { family, weight, italic, face }
            })
            .collect()
    })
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
        let name = if RAW.iter().any(|f| f.0 == name) { format!("{name} (uvožena)") } else { name };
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
    fn add(out: &mut Vec<FamilyInfo>, f: &Font) {
        match out.iter_mut().find(|x| x.name == f.family) {
            Some(x) => x.faces.push((f.weight, f.italic)),
            None => out.push(FamilyInfo { name: f.family.to_string(), faces: vec![(f.weight, f.italic)] }),
        }
    }
    let (mut out, mut imported) = (Vec::new(), Vec::new());
    all().iter().for_each(|f| add(&mut out, f));
    user().iter().for_each(|u| add(&mut imported, u.font));
    imported.sort_by_cached_key(|f| f.name.to_lowercase());
    out.extend(imported);
    out.iter_mut().for_each(|f| f.faces.sort());
    out
}

/// Najbližja pisava: ista družina, če je mogoče isti nagib, najbližja debelina.
/// Neznana družina pade na Barlow.
pub fn find(family: &str, weight: u16, italic: bool) -> &'static Font {
    fn best(fonts: impl Iterator<Item = &'static Font>, family: &str, weight: u16, italic: bool) -> Option<&'static Font> {
        fonts.filter(|f| f.family == family).min_by_key(|f| {
            let style = if f.italic == italic { 0 } else { 10_000 };
            style + (f.weight as i32 - weight as i32).abs()
        })
    }
    best(all().iter(), family, weight, italic)
        .or_else(|| best(user().iter().map(|u| u.font), family, weight, italic))
        .or_else(|| best(all().iter(), "barlow", weight, italic))
        .expect("vsaj ena pisava v družini")
}
