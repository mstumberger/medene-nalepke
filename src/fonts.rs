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

// spremenljive pisave: datoteka je v programu enkrat, čeprav ponuja več debelin
static PLAYFAIR_DISPLAY: &[u8] = include_bytes!("../fonts/playfair-display/playfair-display-wght.ttf");
static CORMORANT_GARAMOND: &[u8] = include_bytes!("../fonts/cormorant-garamond/cormorant-garamond-wght.ttf");
static EB_GARAMOND: &[u8] = include_bytes!("../fonts/eb-garamond/eb-garamond-wght.ttf");
static LORA: &[u8] = include_bytes!("../fonts/lora/lora-wght.ttf");
static LIBRE_BASKERVILLE: &[u8] = include_bytes!("../fonts/libre-baskerville/libre-baskerville-wght.ttf");
static BITTER: &[u8] = include_bytes!("../fonts/bitter/bitter-wght.ttf");
static MONTSERRAT: &[u8] = include_bytes!("../fonts/montserrat/montserrat-wght.ttf");
static RALEWAY: &[u8] = include_bytes!("../fonts/raleway/raleway-wght.ttf");
static WORK_SANS: &[u8] = include_bytes!("../fonts/work-sans/work-sans-wght.ttf");
static SOURCE_SANS_3: &[u8] = include_bytes!("../fonts/source-sans-3/source-sans-3-wght.ttf");
static OSWALD: &[u8] = include_bytes!("../fonts/oswald/oswald-wght.ttf");
static ROBOTO_CONDENSED: &[u8] = include_bytes!("../fonts/roboto-condensed/roboto-condensed-wght.ttf");
static ARCHIVO_NARROW: &[u8] = include_bytes!("../fonts/archivo-narrow/archivo-narrow-wght.ttf");
static DANCING_SCRIPT: &[u8] = include_bytes!("../fonts/dancing-script/dancing-script-wght.ttf");
static CAVEAT: &[u8] = include_bytes!("../fonts/caveat/caveat-wght.ttf");
static QUICKSAND: &[u8] = include_bytes!("../fonts/quicksand/quicksand-wght.ttf");
static BALOO_2: &[u8] = include_bytes!("../fonts/baloo-2/baloo-2-wght.ttf");

// `static`, ne `const`: sicer prevajalnik podatke pisav v program zapiše dvakrat
static RAW: &[(&str, u16, bool, &[u8])] = &[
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
    ("playfair-display", 400, false, PLAYFAIR_DISPLAY),
    ("playfair-display", 700, false, PLAYFAIR_DISPLAY),
    ("playfair-display", 900, false, PLAYFAIR_DISPLAY),
    ("cormorant-garamond", 500, false, CORMORANT_GARAMOND),
    ("cormorant-garamond", 700, false, CORMORANT_GARAMOND),
    ("eb-garamond", 400, false, EB_GARAMOND),
    ("eb-garamond", 700, false, EB_GARAMOND),
    ("lora", 400, false, LORA),
    ("lora", 700, false, LORA),
    ("libre-baskerville", 400, false, LIBRE_BASKERVILLE),
    ("libre-baskerville", 700, false, LIBRE_BASKERVILLE),
    font!("zilla-slab", 400, false, "zilla-slab/zilla-slab-400-normal.ttf"),
    font!("zilla-slab", 700, false, "zilla-slab/zilla-slab-700-normal.ttf"),
    ("bitter", 400, false, BITTER),
    ("bitter", 700, false, BITTER),
    ("bitter", 900, false, BITTER),
    ("montserrat", 400, false, MONTSERRAT),
    ("montserrat", 700, false, MONTSERRAT),
    ("montserrat", 800, false, MONTSERRAT),
    font!("poppins", 400, false, "poppins/poppins-400-normal.ttf"),
    font!("poppins", 700, false, "poppins/poppins-700-normal.ttf"),
    ("raleway", 400, false, RALEWAY),
    ("raleway", 700, false, RALEWAY),
    ("raleway", 800, false, RALEWAY),
    ("work-sans", 400, false, WORK_SANS),
    ("work-sans", 700, false, WORK_SANS),
    ("source-sans-3", 400, false, SOURCE_SANS_3),
    ("source-sans-3", 700, false, SOURCE_SANS_3),
    ("oswald", 400, false, OSWALD),
    ("oswald", 700, false, OSWALD),
    ("roboto-condensed", 400, false, ROBOTO_CONDENSED),
    ("roboto-condensed", 700, false, ROBOTO_CONDENSED),
    ("archivo-narrow", 400, false, ARCHIVO_NARROW),
    ("archivo-narrow", 700, false, ARCHIVO_NARROW),
    font!("abril-fatface", 400, false, "abril-fatface/abril-fatface-400-normal.ttf"),
    font!("bebas-neue", 400, false, "bebas-neue/bebas-neue-400-normal.ttf"),
    font!("alfa-slab-one", 400, false, "alfa-slab-one/alfa-slab-one-400-normal.ttf"),
    font!("lobster", 400, false, "lobster/lobster-400-normal.ttf"),
    font!("righteous", 400, false, "righteous/righteous-400-normal.ttf"),
    ("dancing-script", 400, false, DANCING_SCRIPT),
    ("dancing-script", 700, false, DANCING_SCRIPT),
    font!("great-vibes", 400, false, "great-vibes/great-vibes-400-normal.ttf"),
    font!("pacifico", 400, false, "pacifico/pacifico-400-normal.ttf"),
    font!("sacramento", 400, false, "sacramento/sacramento-400-normal.ttf"),
    ("caveat", 400, false, CAVEAT),
    ("caveat", 700, false, CAVEAT),
    font!("kalam", 400, false, "kalam/kalam-400-normal.ttf"),
    font!("kalam", 700, false, "kalam/kalam-700-normal.ttf"),
    font!("amatic-sc", 400, false, "amatic-sc/amatic-sc-400-normal.ttf"),
    font!("amatic-sc", 700, false, "amatic-sc/amatic-sc-700-normal.ttf"),
    font!("special-elite", 400, false, "special-elite/special-elite-400-normal.ttf"),
    font!("courier-prime", 400, false, "courier-prime/courier-prime-400-normal.ttf"),
    font!("courier-prime", 700, false, "courier-prime/courier-prime-700-normal.ttf"),
    font!("im-fell-english", 400, false, "im-fell-english/im-fell-english-400-normal.ttf"),
    ("quicksand", 400, false, QUICKSAND),
    ("quicksand", 700, false, QUICKSAND),
    ("baloo-2", 400, false, BALOO_2),
    ("baloo-2", 700, false, BALOO_2),
    ("baloo-2", 800, false, BALOO_2),
];

/// Skupine pisav za izbirnik, v tem vrstnem redu. Uvožene pisave imajo svojo skupino.
pub const CATEGORIES: &[(&str, &[&str])] = &[
    ("Serifne", &["rokkitt", "playfair-display", "cormorant-garamond", "eb-garamond", "lora", "libre-baskerville", "zilla-slab", "bitter"]),
    ("Brez serifov", &["barlow", "montserrat", "poppins", "raleway", "work-sans", "source-sans-3", "jetbrains-mono"]),
    ("Ozke", &["barlow-condensed", "oswald", "roboto-condensed", "archivo-narrow"]),
    ("Naslovne", &["abril-fatface", "bebas-neue", "alfa-slab-one", "lobster", "righteous"]),
    ("Pisane", &["dancing-script", "great-vibes", "pacifico", "sacramento"]),
    ("Ročne", &["caveat", "kalam", "amatic-sc"]),
    ("Starinske", &["special-elite", "courier-prime", "im-fell-english"]),
    ("Zaobljene", &["nunito", "quicksand", "baloo-2"]),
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
    // uvoz SVG zna iz spremenljive pisave vzeti le privzeti rez (lahko je najtanjši): teh mu ne damo
    built.retain(|d| ttf_parser::Face::parse(d, 0).is_ok_and(|f| !f.is_variable()));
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
