//! Vgrajena knjižnica slik (»Slike«): 302 risb SVG pod CC0, vse vdelane v program.
//! Izvor in avtorji: `assets/slike/LICENCES.md`. Seznam je sestavljen iz tega zapisa.
use crate::app::fold;
use crate::render::clean_svg;

/// Skupina slik v galeriji.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Cebele,
    Satje,
    Panji,
    Cebelarstvo,
    Med,
    Rastline,
    Drevesa,
    Venci,
    Okvirji,
    Trakovi,
    Locila,
    Bozic,
    VelikaNoc,
    Slavje,
    Narava,
}

impl Category {
    #[rustfmt::skip]
    pub const ALL: [Category; 15] = [
        Category::Cebele, Category::Satje, Category::Panji, Category::Cebelarstvo, Category::Med, Category::Rastline, Category::Drevesa, Category::Venci,
        Category::Okvirji, Category::Trakovi, Category::Locila, Category::Bozic, Category::VelikaNoc, Category::Slavje, Category::Narava,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Cebele => "Čebele",
            Category::Satje => "Satje",
            Category::Panji => "Panji",
            Category::Cebelarstvo => "Čebelarstvo",
            Category::Med => "Med in posoda",
            Category::Rastline => "Rastline",
            Category::Drevesa => "Drevesa",
            Category::Venci => "Venci",
            Category::Okvirji => "Okvirji",
            Category::Trakovi => "Trakovi in značke",
            Category::Locila => "Ločila in vogali",
            Category::Bozic => "Božič in novo leto",
            Category::VelikaNoc => "Velika noč",
            Category::Slavje => "Praznovanja",
            Category::Narava => "Podeželje",
        }
    }
}

/// Slog risbe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Barvna,
    Crtna,
    Gravura,
    Silhueta,
}

impl Look {
    pub const ALL: [Look; 4] = [Look::Barvna, Look::Crtna, Look::Gravura, Look::Silhueta];

    pub fn label(self) -> &'static str {
        match self {
            Look::Barvna => "Barvne",
            Look::Crtna => "Črtne",
            Look::Gravura => "Gravure",
            Look::Silhueta => "Silhuete",
        }
    }
}

/// Ena slika iz knjižnice.
pub struct Clip {
    /// ime datoteke brez končnice
    pub slug: &'static str,
    pub name: &'static str,
    pub category: Category,
    pub look: Look,
    /// iskalne besede (šumniki in velike črke pri iskanju niso pomembni)
    pub keywords: &'static str,
    pub svg: &'static [u8],
}

/// Barve, v katere se da prebarvati enobarvna risba.
pub const COLOURS: [(&str, &str); 7] = [
    ("Črna", "#000000"),
    ("Rjava", "#5b3a1a"),
    ("Zlata", "#b8860b"),
    ("Rdeča", "#a11f1f"),
    ("Zelena", "#2e6b2e"),
    ("Modra", "#1f4e8c"),
    ("Bela", "#ffffff"),
];

/// Enobarvna risba v barvi `colour` (»#rrggbb«). `None`, če ima risba več barv, prelive,
/// slike ali je bela (potem bela ploskev nekaj zakriva in je prebarvanje ne bi ohranilo).
pub fn recolour(svg: &[u8], colour: &str) -> Option<Vec<u8>> {
    let (clean, _, _) = clean_svg(svg)?;
    let text = String::from_utf8(clean).ok()?;
    if ["url(#", "<image", "stop-color"].iter().any(|m| text.contains(m)) {
        return None;
    }
    let mut used = None;
    for attribute in [" fill=\"", " stroke=\""] {
        for value in text.split(attribute).skip(1).filter_map(|rest| rest.split('"').next()) {
            if value != "none" {
                if used.is_some_and(|u| u != value) {
                    return None;
                }
                used = Some(value);
            }
        }
    }
    let old = used.filter(|c| c.starts_with('#') && *c != "#ffffff")?;
    let out = [" fill", " stroke"].iter().fold(text.clone(), |t, a| t.replace(&format!("{a}=\"{old}\""), &format!("{a}=\"{colour}\"")));
    Some(out.into_bytes())
}

/// Začetek imena slike iz knjižnice v predlogi: `slika:<oznaka>` ali `slika:<oznaka>#rrggbb`.
pub const PREFIX: &str = "slika:";

/// Ali ime v predlogi pomeni sliko iz knjižnice (tudi napačno zapisano). Takega imena ne beremo z diska.
pub fn is_named(file: &str) -> bool {
    file.starts_with(PREFIX)
}

/// Slika in barva iz imena `slika:...`. Ime je iz datoteke predloge, zato mora biti oznaka natanko
/// s seznama, barva pa `#` in šest šestnajstiških števk.
pub fn named(file: &str) -> Option<(&'static Clip, Option<&str>)> {
    let name = file.strip_prefix(PREFIX)?;
    let (slug, colour) = match name.find('#') {
        Some(i) => (&name[..i], Some(&name[i..])),
        None => (name, None),
    };
    if colour.is_some_and(|c| c.len() != 7 || !c[1..].bytes().all(|b| b.is_ascii_hexdigit())) {
        return None;
    }
    CLIPS.iter().find(|c| c.slug == slug).map(|c| (c, colour))
}

/// Risba za ime `slika:...`, v želeni barvi; risba, ki je ni mogoče prebarvati, ostane taka, kot je.
pub fn named_svg(file: &str) -> Option<Vec<u8>> {
    let (clip, colour) = named(file)?;
    Some(colour.and_then(|c| recolour(clip.svg, c)).unwrap_or_else(|| clip.svg.to_vec()))
}

macro_rules! clip {
    ($slug:literal, $name:literal, $category:ident, $look:ident, $keywords:literal) => {
        Clip { slug: $slug, name: $name, category: Category::$category, look: Look::$look, keywords: $keywords, svg: include_bytes!(concat!("../assets/slike/", $slug, ".svg")) }
    };
}

#[rustfmt::skip]
pub static CLIPS: &[Clip] = &[
    clip!("cebela-od-spredaj-gravura", "Čebela v letu, gravura", Cebele, Gravura, "čebela bee let gravura cebela"),
    clip!("cebela-od-zgoraj-gravura", "Čebela od zgoraj, gravura", Cebele, Gravura, "čebela bee gravura cebela"),
    clip!("cebela-s-strani-gravura", "Čebela s strani, gravura", Cebele, Gravura, "čebela bee gravura profil cebela"),
    clip!("matica-gravura", "Matica, gravura", Cebele, Gravura, "čebela bee matica queen gravura cebela"),
    clip!("cebela-od-zgoraj-preprosta", "Čebela od zgoraj, preprosta", Cebele, Crtna, "čebela bee preprosta cebela"),
    clip!("cebela-razprta-krila", "Čebela z razprtimi krili", Cebele, Crtna, "čebela bee krila cebela"),
    clip!("cmrlj-gravura", "Čmrlj, gravura", Cebele, Gravura, "čmrlj bumblebee čebela gravura cmrlj cebela"),
    clip!("cebela-velika-gravura", "Velika čebela, gravura", Cebele, Gravura, "čebela bee gravura velika cebela"),
    clip!("cebela-silhueta", "Čebela, silhueta", Cebele, Silhueta, "čebela bee silhueta črna cebela crna"),
    clip!("cebela-ikona", "Čebela, ikona", Cebele, Silhueta, "čebela bee ikona znak cebela"),
    clip!("cebela-v-letu-risba", "Čebela v letu, risba", Cebele, Silhueta, "čebela bee let risba cebela"),
    clip!("cebela-poseva-risba", "Čebela postrani, risba", Cebele, Crtna, "čebela bee risba cebela"),
    clip!("cebelica-vesela", "Vesela čebelica", Cebele, Barvna, "čebela bee čebelica vesela risanka cebela cebelica"),
    clip!("cebelica-prikupna", "Prikupna čebelica", Cebele, Barvna, "čebela bee čebelica otroška risanka cebela cebelica otroska"),
    clip!("cebela-crtasta", "Črtasta čebela", Cebele, Barvna, "čebela bee črte cebela crte"),
    clip!("cebelica-leteca", "Leteča čebelica", Cebele, Barvna, "čebela bee čebelica leti let cebela cebelica"),
    clip!("matica-s-krono", "Matica s krono", Cebele, Barvna, "čebela bee matica queen krona cebela"),
    clip!("cebela-s-strani-crtna", "Čebela s strani, črtna", Cebele, Crtna, "čebela bee profil risba cebela s strani crtna"),
    clip!("cebela-s-strani-barvna", "Čebela s strani, barvna", Cebele, Barvna, "čebela bee profil cebela s strani barvna"),
    clip!("trot-crtni", "Trot, črtna risba", Cebele, Crtna, "čebela bee trot drone čebelar crtni"),
    clip!("cebela-razpeta-gravura", "Čebela z razpetimi krili, gravura", Cebele, Gravura, "čebela bee krila cebela razpeta gravura"),
    clip!("cebela-okrasna-silhueta", "Okrasna čebela", Cebele, Silhueta, "čebela bee znak krila črna cebela okrasna silhueta"),
    clip!("cebela-geometrijska", "Geometrijska čebela", Cebele, Crtna, "čebela bee moderna logotip cebela geometrijska"),
    clip!("cebela-minimalna-crna", "Minimalistična čebela", Cebele, Silhueta, "čebela bee znak moderna cebela minimalna crna"),
    clip!("cebela-cvetni-listi", "Čebela iz cvetnih listov", Cebele, Barvna, "čebela bee cvet roža cebela cvetni listi"),
    clip!("cebela-z-vedrci", "Čebelica z vedrci medu", Cebele, Barvna, "čebela bee risanka med cebela z vedrci"),
    clip!("cebelica-nasmejana", "Nasmejana čebelica", Cebele, Barvna, "čebela bee risanka vesela čebelica cebelica nasmejana"),
    clip!("cebelica-debelusna", "Debelušna čebelica", Cebele, Barvna, "čebela bee risanka otroška čebelica cebelica debelusna"),
    clip!("cebelica-z-velikimi-ocmi", "Čebelica z velikimi očmi", Cebele, Barvna, "čebela bee risanka otroška čebelica cebelica z velikimi ocmi"),
    clip!("cebelica-dojencek", "Ljubka čebelica", Cebele, Barvna, "čebela bee risanka dojenček otroška rojstvo otrok baby čebelica cebelica dojencek"),
    clip!("cebela-s-loncem", "Čebela ob loncu medu", Cebele, Barvna, "čebela bee risanka lonec cebela s loncem"),
    clip!("matica-risanka", "Matica s krono in žezlom", Cebele, Barvna, "čebela bee queen kraljica matica risanka"),
    clip!("cmrlj-risanka", "Čmrlj, risanka", Cebele, Barvna, "čebela bee bumblebee čmrlj cmrlj risanka"),
    clip!("cebela-in-tulipani", "Čebela nad tulipani", Cebele, Barvna, "čebela bee cvet roža pomlad na cvetu cebela in tulipani"),
    clip!("satje-sedem-celic", "Satje, sedem celic", Satje, Crtna, "satje sat celice šestkotnik honeycomb sestkotnik"),
    clip!("vzorec-sestkotniki", "Šestkotni vzorec", Satje, Crtna, "satje vzorec ozadje šestkotnik hexagon sestkotnik"),
    clip!("satje-rumeno", "Rumeno satje", Satje, Barvna, "satje sat celice honeycomb"),
    clip!("satje-z-medom", "Celice z medom", Satje, Barvna, "satje sat celice med honey"),
    clip!("satje-s-kapljami", "Satje s kapljami medu", Satje, Silhueta, "satje sat med kaplja kaplje honey"),
    clip!("cebele-ob-satju", "Čebele ob satju", Satje, Barvna, "satje sat celice honeycomb cebele ob satju"),
    clip!("sat-z-luknjami", "Kos satja", Satje, Barvna, "satje sat celice honeycomb voščeni z luknjami"),
    clip!("satje-crne-crte", "Šestkotne celice, debele črte", Satje, Crtna, "satje sat celice honeycomb hexagon mreža crne crte"),
    clip!("satje-zlate-celice", "Zlate celice", Satje, Barvna, "satje sat celice honeycomb ozadje zlate"),
    clip!("panj-kos-s-cvetjem", "Koš s cvetjem, gravura", Panji, Gravura, "panj koš slamnati cvetje rože čebelnjak hive skep kos roze cebelnjak"),
    clip!("panj-na-stojalu", "Panj na stojalu", Panji, Gravura, "panj koš čebelnjak hive kos cebelnjak"),
    clip!("panj-kos-na-klopi", "Koš na klopi", Panji, Gravura, "panj koš klop čebelnjak hive skep kos cebelnjak"),
    clip!("panj-kos-in-cebele", "Koš in čebele", Panji, Gravura, "panj koš čebele čebela hive skep kos cebele cebela"),
    clip!("panj-v-okrasnem-ovalu", "Koš v okrasnem ovalu", Panji, Gravura, "panj koš oval okvir hive skep kos"),
    clip!("panj-kos-rumen", "Rumen slamnati koš", Panji, Barvna, "panj koš slama hive skep kos"),
    clip!("panj-nakladni", "Nakladni panj", Panji, Barvna, "panj AŽ nakladni čebelnjak čebelarstvo hive AZ cebelnjak cebelarstvo"),
    clip!("panj-kos-s-cebelo", "Slamnati koš s čebelo", Panji, Barvna, "panj čebelnjak hive čebelarstvo skep kos s cebelo"),
    clip!("cebelnjak-gravura", "Panji med grmovjem, gravura", Panji, Gravura, "panj čebelnjak hive čebelarstvo slamnati koš cebelnjak gravura"),
    clip!("panj-na-drevesnem-storu", "Koš na štoru, gravura", Panji, Gravura, "panj čebelnjak hive čebelarstvo slamnata streha na drevesnem storu"),
    clip!("panj-kos-na-travi", "Koš s čebelami na travi", Panji, Barvna, "panj čebelnjak hive čebelarstvo skep trava kos na travi"),
    clip!("okvir-s-kosom", "Okvir s panjem, gravura", Panji, Gravura, "panj čebelnjak hive čebelarstvo frame okvir s kosom"),
    clip!("okvir-panj-gravura", "Okvir s slamnatim košem", Panji, Gravura, "panj čebelnjak hive čebelarstvo frame okvir gravura"),
    clip!("med-kozarec-z-zlico", "Kozarec medu z žlico za med", Med, Barvna, "med kozarec žlica honey jar zlica"),
    clip!("zlica-za-med", "Žlica za med", Med, Barvna, "med žlica zajemalka dipper zlica"),
    clip!("kozarec-medu-preprost", "Kozarec medu, preprost", Med, Barvna, "med kozarec steklenica honey jar"),
    clip!("kozarec-in-zlica", "Kozarec in žlica, silhueta", Med, Silhueta, "med kozarec žlica silhueta honey jar zlica"),
    clip!("kozarec-medu-z-nalepko", "Kozarec medu s satjem", Med, Barvna, "med kozarec satje honey jar"),
    clip!("kaplja", "Kaplja", Med, Silhueta, "med kaplja drop"),
    clip!("kaplja-pikcasta", "Kaplja, risba", Med, Crtna, "med kaplja drop risba"),
    clip!("kuhalnica", "Lesena žlica", Med, Barvna, "žlica kuhalnica lesena med spoon zlica"),
    clip!("lonec-medu-s-pokrovom", "Lonec medu s pokrovom", Med, Barvna, "med honey pot posoda lončen lonec medu s pokrovom"),
    clip!("kozarec-s-krpico", "Kozarec s platneno krpico", Med, Barvna, "med honey marmelada posoda jar kozarec s krpico"),
    clip!("kozarec-prazen", "Prazen kozarec", Med, Crtna, "med honey steklenica posoda jar kozarec prazen"),
    clip!("vrc-glinen", "Glinen vrč", Med, Barvna, "med honey posoda amfora lonec glinen vrc"),
    clip!("medved-z-medom", "Medved z medom", Med, Barvna, "med honey medvedek otroški medo medved z medom"),
    clip!("lipov-list", "Lipov list", Rastline, Barvna, "lipa lipov list linden cvet"),
    clip!("kostanj-vejica", "Kostanjeva vejica", Rastline, Gravura, "kostanj kostanjev chestnut list"),
    clip!("divji-kostanj-cvet", "Cvet divjega kostanja", Rastline, Gravura, "divji kostanj cvet rastlina"),
    clip!("akacija", "Akacija", Rastline, Gravura, "akacija robinija akacijev cvet acacia"),
    clip!("soncnica", "Sončnica", Rastline, Barvna, "sončnica sončnični cvet sunflower soncnica soncnicni"),
    clip!("sivka", "Sivka", Rastline, Barvna, "sivka sivkin lavender lavandula"),
    clip!("detelja", "Detelja", Rastline, Gravura, "detelja deteljica clover cvet"),
    clip!("regrat", "Regrat", Rastline, Gravura, "regrat regratov cvet dandelion"),
    clip!("regratova-lucka", "Regratova lučka", Rastline, Silhueta, "regrat lučka semena dandelion lucka"),
    clip!("ajda", "Ajda", Rastline, Gravura, "ajda ajdov cvet buckwheat med"),
    clip!("smreka-vejica-s-storzem", "Smrekova vejica s storžem", Rastline, Gravura, "smreka hoja gozd storž iglavci spruce storz"),
    clip!("jelka-veja-s-storzi", "Iglasta veja s storži", Rastline, Barvna, "jelka hoja smreka gozd storž iglavci fir storz"),
    clip!("rman", "Rman", Rastline, Gravura, "rman zelišče yarrow zelisce"),
    clip!("arnika", "Arnika", Rastline, Gravura, "arnika zelišče cvet arnica zelisce"),
    clip!("malina", "Malina", Rastline, Gravura, "malina malinov sadje gozd raspberry"),
    clip!("resa", "Gorska resa", Rastline, Gravura, "resa vresje spomladanska heather vres"),
    clip!("osat", "Osat", Rastline, Gravura, "osat cvet thistle"),
    clip!("storz-gravura", "Storž, gravura", Rastline, Gravura, "rastlina cvet paša cone smreka gozd gozdni med storž storz gravura"),
    clip!("kostanj-v-jezici", "Kostanj v ježici", Rastline, Barvna, "rastlina cvet paša chestnut plod kostanjev med kostanj v jezici"),
    clip!("kostanji-kup", "Kupček kostanjev", Rastline, Barvna, "rastlina cvet paša chestnut kostanjev med kostanji kup"),
    clip!("kostanjev-list", "List divjega kostanja", Rastline, Barvna, "rastlina cvet paša chestnut listi kostanjev med list"),
    clip!("regrat-botanicni", "Regrat s cvetom in listi", Rastline, Barvna, "rastlina cvet paša dandelion taraxacum regratov med travnik regrat botanicni"),
    clip!("regrat-risba", "Regratovi listi in cvet", Rastline, Crtna, "rastlina cvet paša dandelion regratov med travnik regrat risba"),
    clip!("regratova-semena", "Regratova semena", Rastline, Silhueta, "rastlina cvet paša lučka dandelion veter regratov med travnik regratova semena"),
    clip!("soncnica-cvet", "Cvet sončnice", Rastline, Barvna, "rastlina cvet paša sunflower sončnični med soncnica"),
    clip!("soncnica-preprosta", "Sončnica, preprosta", Rastline, Barvna, "rastlina cvet paša sunflower ikona sončnični med soncnica preprosta"),
    clip!("soncnica-na-steblu", "Sončnica na steblu", Rastline, Barvna, "rastlina cvet paša sunflower sončnični med soncnica na steblu"),
    clip!("sivka-vejica", "Vejica sivke", Rastline, Barvna, "rastlina cvet paša lavender sivkin sivka vejica"),
    clip!("vresje-gravura", "Vresje, gravura", Rastline, Gravura, "rastlina cvet paša heather resa vresje gravura"),
    clip!("detelja-stiriperesna", "Štiriperesna detelja", Rastline, Barvna, "rastlina cvet paša clover sreča deteljica detelja stiriperesna"),
    clip!("detelja-cvet", "Cvet bele detelje", Rastline, Barvna, "rastlina cvet paša clover deteljica detelja"),
    clip!("detelja-triperesna", "Triperesna detelja", Rastline, Barvna, "rastlina cvet paša clover list deteljica detelja triperesna"),
    clip!("marjetica-gravura", "Marjetica, risba", Rastline, Crtna, "rastlina cvet paša daisy kamilica travnik cvetlični med marjetica gravura"),
    clip!("marjetica-bela", "Bela marjetica", Rastline, Barvna, "rastlina cvet paša daisy travnik cvetlični med marjetica bela"),
    clip!("jablanov-cvet", "Jablanov cvet", Rastline, Barvna, "rastlina cvet paša sadno cvetje jablana apple blossom jabolko sadje jablanov"),
    clip!("sadni-cvet-roza", "Roza cvet sadnega drevja", Rastline, Barvna, "rastlina cvet paša jablana apple blossom sadje sadni roza"),
    clip!("cesnjev-cvet", "Češnjev cvet", Rastline, Barvna, "rastlina cvet paša cherry blossom sadno cvetje češnja sadje cesnjev"),
    clip!("cvetoca-veja", "Cvetoča veja", Rastline, Barvna, "rastlina cvet paša sadno cvetje pomlad blossom sadje cvetoca veja"),
    clip!("zajcji-mak", "Zajčji mak, risba", Rastline, Crtna, "rastlina cvet paša travnik cvetlični med zajcji mak"),
    clip!("mak-risba", "Mak, risba", Rastline, Crtna, "rastlina cvet paša poppy travnik cvetlični med mak risba"),
    clip!("snop-zita", "Snop žita", Rastline, Barvna, "rastlina cvet paša wheat žetev žito polje snop zita"),
    clip!("klas-silhueta", "Žitni klas", Rastline, Silhueta, "rastlina cvet paša wheat žito klas silhueta"),
    clip!("vrtnica", "Rdeča vrtnica", Rastline, Barvna, "rastlina cvet paša rose roža vrtnica"),
    clip!("lipa-drevo", "Lipa, drevo", Drevesa, Silhueta, "lipa lipov drevo linden cvet"),
    clip!("smreka-crna", "Smreka, gravura", Drevesa, Gravura, "drevo tree spruce hoja gozd iglavec smreka gozdni med crna"),
    clip!("smreka-preprosta", "Smreka, preprosta", Drevesa, Barvna, "drevo tree jelka gozd smreka spruce hoja gozdni med preprosta"),
    clip!("jelka-silhueta", "Jelka, silhueta", Drevesa, Silhueta, "drevo tree smreka gozd hoja fir drevesce jelka silhueta"),
    clip!("gozd-iglavcev", "Iglasti gozd", Drevesa, Silhueta, "drevo tree smreka hoja jelka gozdni med gozd iglavcev"),
    clip!("jablana", "Jablana", Drevesa, Barvna, "drevo tree sadno apple jabolko sadje jablana"),
    clip!("hrast-drevo", "Hrast", Drevesa, Barvna, "drevo tree oak gozd hrast"),
    clip!("drevo-zeleno", "Listnato drevo", Drevesa, Barvna, "drevo tree hrast lipa gozd zeleno"),
    clip!("drevo-golo", "Golo drevo", Drevesa, Silhueta, "drevo tree zima hrast gozd golo"),
    clip!("drevo-kosato", "Košato drevo", Drevesa, Silhueta, "drevo tree lipa hrast krošnja gozd kosato"),
    clip!("drevo-okroglo", "Okroglo drevo", Drevesa, Silhueta, "drevo tree krošnja lipa gozd okroglo"),
    clip!("lovorov-venec", "Lovorov venec", Venci, Silhueta, "venec lovor nagrada wreath"),
    clip!("lovorov-venec-gost", "Lovorov venec, gost", Venci, Silhueta, "venec lovor nagrada wreath"),
    clip!("venec-listje", "Venec iz listja", Venci, Gravura, "venec listje listi okvir wreath"),
    clip!("okvir-lipa-ptice", "Okvir z lipovimi vejami in pticami", Venci, Silhueta, "venec wreath okvir lipa linden frame ptice"),
    clip!("venec-lovorov-zelen", "Lovorov venec, zelen", Venci, Barvna, "venec wreath okvir laurel lovorov zelen"),
    clip!("venec-lovorov-divji", "Venec z ostrimi listi", Venci, Silhueta, "venec wreath okvir laurel lovorov divji"),
    clip!("venec-zlat-s-trakom", "Zlati venec s trakom", Venci, Barvna, "venec wreath okvir nagrada jubilej ribbon banner zlat s trakom"),
    clip!("venec-cvetlicni", "Cvetlični venec", Venci, Barvna, "venec wreath okvir cvetje rože cvetlicni"),
    clip!("venec-pomladni", "Pomladni venec", Venci, Barvna, "venec wreath okvir cvetje listje pomladni"),
    clip!("okvir-kvadratni", "Kvadratni okvir", Okvirji, Silhueta, "okvir rob kvadrat frame"),
    clip!("okvir-cvetlicni", "Cvetlični okvir", Okvirji, Crtna, "okvir rob cvetje rože frame roze"),
    clip!("okvir-osemkotni", "Osemkotni okvir", Okvirji, Crtna, "okvir rob osemkotnik frame"),
    clip!("okvir-kvadrat-okrasni", "Kvadratni okvir z ornamentom", Okvirji, Silhueta, "okvir rob frame kvadrat okrasni"),
    clip!("okvir-z-vogali", "Okvir z okrasnimi vogali", Okvirji, Silhueta, "okvir rob frame kot corner z vogali"),
    clip!("okvir-listni", "Okvir iz listkov", Okvirji, Silhueta, "okvir rob frame listni"),
    clip!("okvir-ovalni-okrasni", "Okrasni ovalni okvir", Okvirji, Silhueta, "okvir rob frame elipsa ovalni okrasni"),
    clip!("okvir-ovalni-listje", "Ovalni okvir z listjem", Okvirji, Silhueta, "okvir rob frame ovalni listje"),
    clip!("okvir-okrogli-cipka", "Okrogli čipkasti okvir", Okvirji, Silhueta, "okvir rob frame krog okrogli cipka"),
    clip!("okvir-okrogli-rozete", "Okrogli okvir z rozetami", Okvirji, Silhueta, "okvir rob frame okrogli rozete"),
    clip!("okvir-meander", "Okvir z meandrom", Okvirji, Silhueta, "okvir rob frame grški meander"),
    clip!("okvir-vintage-ovalni", "Starinski okvir z ovalom", Okvirji, Gravura, "okvir rob frame vintage ovalni"),
    clip!("okvir-kvadrat-cipka", "Čipkasti kvadratni okvir", Okvirji, Silhueta, "okvir rob frame kvadrat cipka"),
    clip!("okvir-zlat", "Zlati okvir", Okvirji, Barvna, "okvir rob frame zlat"),
    clip!("okvir-valovit", "Valovit okvir", Okvirji, Silhueta, "okvir rob frame etiketa valovit"),
    clip!("etiketa-okrasna", "Starinska ploščica z okvirom", Okvirji, Gravura, "okvir rob frame napis etiketa vintage label okrasna"),
    clip!("trak-zvit", "Zvit trak", Trakovi, Crtna, "trak napis pasica ribbon banner"),
    clip!("trak-siv", "Siv trak", Trakovi, Barvna, "trak napis pasica ribbon banner"),
    clip!("znacka-zobata", "Okrogla značka", Trakovi, Silhueta, "trak napis etiketa ploščica žig pečat badge seal znacka zobata"),
    clip!("znacka-nazobcana", "Nazobčan pečat", Trakovi, Crtna, "trak napis etiketa ploščica žig badge seal stamp pečat znacka nazobcana"),
    clip!("znacka-valovita", "Valovita značka", Trakovi, Silhueta, "trak napis etiketa ploščica pečat badge žig znacka valovita"),
    clip!("medalja-zvezda", "Nagradna značka", Trakovi, Barvna, "trak napis etiketa ploščica medalja badge nagrada star zvezda"),
    clip!("trak-gravura", "Starinski trak, gravura", Trakovi, Gravura, "trak napis etiketa ploščica ribbon banner vintage gravura"),
    clip!("trak-rdec", "Rdeč trak", Trakovi, Barvna, "trak napis etiketa ploščica ribbon banner rdec"),
    clip!("trak-zlat", "Zlat trak", Trakovi, Barvna, "trak napis etiketa ploščica ribbon banner zlat"),
    clip!("trak-crtni-lok", "Obokan trak, črtni", Trakovi, Crtna, "trak napis etiketa ploščica ribbon banner crtni lok"),
    clip!("trak-crtni-raven", "Raven trak, črtni", Trakovi, Crtna, "trak napis etiketa ploščica ribbon banner crtni raven"),
    clip!("trak-krem", "Krem trak", Trakovi, Barvna, "trak napis etiketa ploščica ribbon banner krem"),
    clip!("zvitek-z-vrsticami", "Zvitek papirja", Trakovi, Crtna, "trak napis etiketa ploščica scroll pergament zvitek z vrsticami"),
    clip!("locilo-okrasno", "Okrasno ločilo", Locila, Silhueta, "ločilo črta okras divider locilo crta"),
    clip!("locilo-zavoji", "Ločilo z zavoji", Locila, Silhueta, "ločilo črta zavoj okras divider locilo crta"),
    clip!("locilo-elegantno", "Elegantno ločilo", Locila, Silhueta, "ločilo črta okras divider locilo crta"),
    clip!("locilo-tanko", "Tanko ločilo", Locila, Silhueta, "ločilo črta tanko divider locilo crta"),
    clip!("locilo-brsljan", "Bršljanovo ločilo", Locila, Silhueta, "ločilo bršljan listi divider locilo brsljan"),
    clip!("vogal-listni", "Listni vogalni okras", Locila, Silhueta, "ločilo črta okras divider corner kot vogal listni"),
    clip!("vogal-vitica", "Vogalna vitica", Locila, Silhueta, "ločilo črta okras divider corner kot vogal vitica"),
    clip!("vogal-barocni", "Baročni vogal", Locila, Silhueta, "ločilo črta okras divider corner kot vogal barocni"),
    clip!("vogal-kodrast", "Kodrast vogal", Locila, Silhueta, "ločilo črta okras divider corner kot vogal kodrast"),
    clip!("vogal-secesijski", "Secesijski vogal", Locila, Silhueta, "ločilo črta okras divider corner art nouveau kot vogal secesijski"),
    clip!("vogal-spirala", "Vogal s spiralo", Locila, Silhueta, "ločilo črta okras divider corner kot vogal spirala"),
    clip!("locilo-simetricno", "Simetrično ločilo", Locila, Silhueta, "ločilo črta okras divider locilo simetricno"),
    clip!("locilo-valovito", "Valovito ločilo", Locila, Silhueta, "ločilo črta okras divider locilo valovito"),
    clip!("locilo-barocno", "Baročno ločilo", Locila, Silhueta, "ločilo črta okras divider locilo barocno"),
    clip!("locilo-brsljan-simetricno", "Bršljanovo ločilo, simetrično", Locila, Silhueta, "ločilo črta okras divider listi locilo brsljan simetricno"),
    clip!("locilo-kaligrafsko", "Kaligrafsko ločilo", Locila, Silhueta, "ločilo črta okras divider locilo kaligrafsko"),
    clip!("venec-bozikov", "Venec iz bodike", Bozic, Silhueta, "božič novo leto praznik zima christmas holly venec bozikov"),
    clip!("jelka-okrasena", "Okrašena jelka", Bozic, Barvna, "božič novo leto praznik zima christmas tree drevesce smreka hoja fir jelka okrasena"),
    clip!("jelka-crtna", "Božično drevesce, črtno", Bozic, Crtna, "božič novo leto praznik zima christmas smreka hoja fir drevesce jelka crtna"),
    clip!("jelka-crna-vitice", "Božično drevo iz vitic", Bozic, Silhueta, "božič novo leto praznik zima christmas smreka hoja fir drevesce jelka crna vitice"),
    clip!("jelka-s-svecami", "Jelka s svečkami", Bozic, Gravura, "božič novo leto praznik zima christmas starinska smreka hoja fir drevesce sveča candle jelka s svecami"),
    clip!("zvezda-repatica", "Zvezda repatica", Bozic, Barvna, "božič novo leto praznik zima christmas betlehemska star zvezda repatica"),
    clip!("zvezda-silhueta", "Zvezda", Bozic, Silhueta, "božič novo leto praznik zima christmas star zvezda silhueta"),
    clip!("snezinka-modra", "Modra snežinka", Bozic, Barvna, "božič novo leto praznik zima christmas snowflake snežinka sneg snezinka modra"),
    clip!("snezinka-ledena", "Ledena snežinka", Bozic, Barvna, "božič novo leto praznik zima christmas snežinka sneg snezinka ledena"),
    clip!("bucke-z-boziko", "Bučke z bodiko", Bozic, Barvna, "božič novo leto praznik zima christmas kroglice holly bucke z boziko"),
    clip!("bodika", "Bodika z jagodami", Bozic, Barvna, "božič novo leto praznik zima christmas holly bodika"),
    clip!("sveca-na-podstavku", "Sveča na svečniku", Bozic, Crtna, "božič novo leto praznik zima christmas candle advent sveča sveca na podstavku"),
    clip!("sveca-voscena", "Sveča iz čebeljega voska", Bozic, Barvna, "božič novo leto praznik zima christmas vosek candle svečka sveča sveca voscena"),
    clip!("sveca-s-svecnikom", "Sveča v svečniku", Bozic, Barvna, "božič novo leto praznik zima christmas candle sveča sveca s svecnikom"),
    clip!("zvoncek-zlat", "Zlat zvonček", Bozic, Barvna, "božič novo leto praznik zima christmas zvon bell zvoncek zlat"),
    clip!("snezak", "Snežak", Bozic, Barvna, "božič novo leto praznik zima christmas sneženi mož sneg snezak"),
    clip!("kozarca-penine", "Kozarca penine", Bozic, Barvna, "božič novo leto praznik zima christmas šampanjec nazdravje kozarca penine"),
    clip!("pirh-rdec-ornament", "Rdeč pirh z vzorcem", VelikaNoc, Barvna, "velika noč pirhi easter praznik jajce egg pirh rdec ornament"),
    clip!("pirh-zelen-ornament", "Zelen pirh z vzorcem", VelikaNoc, Barvna, "velika noč pirhi easter praznik jajce pirh zelen ornament"),
    clip!("pirh-moder-cipka", "Moder pirh s čipko", VelikaNoc, Barvna, "velika noč pirhi easter praznik jajce pirh moder cipka"),
    clip!("pirhi-trije", "Trije pirhi", VelikaNoc, Barvna, "velika noč pirhi easter praznik jajca trije"),
    clip!("kosara-s-pirhi", "Košara s pirhi", VelikaNoc, Barvna, "velika noč pirhi easter praznik basket kosara s"),
    clip!("zajec-z-jajcem", "Velikonočni zajček", VelikaNoc, Crtna, "velika noč pirhi easter praznik zajec bunny zajček z jajcem"),
    clip!("zajcek-s-kosaro", "Zajček s košaro", VelikaNoc, Barvna, "velika noč pirhi easter praznik zajec bunny zajcek s kosaro"),
    clip!("macice", "Vrbove mačice", VelikaNoc, Gravura, "velika noč pirhi easter praznik vrba pomlad willow cvetna nedelja macice"),
    clip!("darilo-modro", "Modro darilo", Slavje, Barvna, "praznovanje darilo slavje gift modro"),
    clip!("darilo-silhueta", "Darilo, znak", Slavje, Silhueta, "praznovanje darilo slavje gift ikona silhueta"),
    clip!("darilo-crtno", "Darilo, črtno", Slavje, Crtna, "praznovanje darilo slavje gift crtno"),
    clip!("srce-rdece", "Rdeče srce", Slavje, Barvna, "praznovanje darilo slavje heart ljubezen srce rdece"),
    clip!("srce-kaligrafsko", "Kaligrafsko srce", Slavje, Silhueta, "praznovanje darilo slavje heart ljubezen srce kaligrafsko"),
    clip!("srce-rocno", "Ročno narisano srce", Slavje, Crtna, "praznovanje darilo slavje heart ljubezen srce rocno"),
    clip!("srce-z-vrtinci", "Srce z vrtinci", Slavje, Barvna, "praznovanje darilo slavje heart ljubezen srce z vrtinci"),
    clip!("srce-iz-pik", "Srce iz pik", Slavje, Silhueta, "praznovanje darilo slavje heart okvir ljubezen srce iz pik"),
    clip!("prstana-zlata", "Poročna prstana", Slavje, Barvna, "praznovanje darilo slavje poroka wedding rings poročni prstana zlata"),
    clip!("dojencek-silhueta", "Dojenček", Slavje, Silhueta, "praznovanje darilo slavje rojstvo baby otrok dojencek silhueta"),
    clip!("storklja", "Štorklja z dojenčkom", Slavje, Silhueta, "praznovanje darilo slavje rojstvo baby otrok storklja"),
    clip!("vozicek", "Otroški voziček", Slavje, Gravura, "praznovanje darilo slavje rojstvo baby otrok vozicek"),
    clip!("baloni", "Trije baloni", Slavje, Barvna, "praznovanje darilo slavje balloon rojstni dan zabava balon baloni"),
    clip!("torta-cokoladna", "Čokoladna torta s svečkami", Slavje, Barvna, "praznovanje darilo slavje rojstni dan cake torta cokoladna"),
    clip!("torta-zelena", "Torta s cvetjem", Slavje, Barvna, "praznovanje darilo slavje cake poroka rojstni dan torta zelena"),
    clip!("torta-crtna", "Torta, znak", Slavje, Silhueta, "praznovanje darilo slavje rojstni dan cake torta crtna"),
    clip!("sopek-vrtnic", "Šopek v vazi", Slavje, Barvna, "praznovanje darilo slavje zahvala hvala šopek rože sopek vrtnic"),
    clip!("sopek-nageljnov", "Šopek nageljnov", Slavje, Barvna, "praznovanje darilo slavje nagelj slovenski zahvala šopek hvala rože sopek nageljnov"),
    clip!("pokrajina-v-ovalu", "Pokrajina v ovalu", Narava, Barvna, "podeželje narava pokrajina hiša smreka v ovalu"),
    clip!("gore-silhueta", "Gore s smrekami", Narava, Silhueta, "podeželje narava pokrajina planine alpe mountain hribi gore silhueta"),
    clip!("gora-severna-stena", "Visoka gora", Narava, Silhueta, "podeželje narava pokrajina planine triglav alpe gora severna stena"),
    clip!("gore-in-smreke", "Griči s smrekami", Narava, Barvna, "podeželje narava pokrajina hribi gozd planine alpe gore in smreke"),
    clip!("travnik-s-soncem", "Griči in sonce", Narava, Barvna, "podeželje narava pokrajina travnik sun poletje s soncem"),
    clip!("sonce-z-obrazom", "Sonce z obrazom", Narava, Barvna, "podeželje narava pokrajina sun poletje sonce z obrazom"),
    clip!("sonce-starinsko", "Starinsko sonce", Narava, Gravura, "podeželje narava pokrajina sun vintage poletje sonce starinsko"),
    clip!("koca-s-slamnato-streho", "Koča s slamnato streho", Narava, Barvna, "podeželje narava pokrajina hiša kmetija cottage domačija koca s slamnato streho"),
    clip!("kmecka-hisa", "Kmečka hiša, gravura", Narava, Gravura, "podeželje narava pokrajina domačija kmetija hiša kmecka hisa"),
    clip!("ljudski-cvetni-okras", "Ljudski cvetni okras", Narava, Silhueta, "podeželje narava pokrajina folk ornament vzorec ljudsko ljudski cvetni okras"),
    clip!("ljudski-ptici", "Ljudski okras s pticama", Narava, Barvna, "podeželje narava pokrajina folk ornament ljudsko ljudski ptici"),
    clip!("kranjska-sivka-od-zgoraj", "Kranjska sivka, delavka", Cebele, Barvna, "čebela bee cebela delavka od zgoraj carnica kranjska sivka od zgoraj"),
    clip!("kranjska-sivka-silhueta", "Kranjska sivka, delavka, silhueta", Cebele, Silhueta, "čebela bee cebela delavka od zgoraj carnica kranjska sivka silhueta"),
    clip!("kranjska-sivka-crtna", "Kranjska sivka, delavka, črtna", Cebele, Crtna, "čebela bee cebela delavka od zgoraj carnica kranjska sivka crtna"),
    clip!("kranjska-sivka-matica", "Kranjska sivka, matica", Cebele, Barvna, "čebela bee cebela matica queen od zgoraj carnica kranjska sivka matica"),
    clip!("kranjska-sivka-matica-silhueta", "Kranjska sivka, matica, silhueta", Cebele, Silhueta, "čebela bee cebela matica queen carnica kranjska sivka matica silhueta"),
    clip!("kranjska-sivka-matica-crtna", "Kranjska sivka, matica, črtna", Cebele, Crtna, "čebela bee cebela matica queen carnica kranjska sivka matica crtna"),
    clip!("kranjska-sivka-trot", "Kranjska sivka, trot", Cebele, Barvna, "čebela bee cebela trot drone od zgoraj carnica kranjska sivka trot"),
    clip!("kranjska-sivka-trot-silhueta", "Kranjska sivka, trot, silhueta", Cebele, Silhueta, "čebela bee cebela trot drone carnica kranjska sivka trot silhueta"),
    clip!("kranjska-sivka-trot-crtna", "Kranjska sivka, trot, črtna", Cebele, Crtna, "čebela bee cebela trot drone carnica kranjska sivka trot crtna"),
    clip!("kranjska-sivka-s-strani", "Kranjska sivka s strani", Cebele, Barvna, "čebela bee cebela delavka profil carnica kranjska sivka s strani"),
    clip!("kranjska-sivka-s-strani-silhueta", "Kranjska sivka s strani, silhueta", Cebele, Silhueta, "čebela bee cebela delavka profil carnica kranjska sivka s strani silhueta"),
    clip!("kranjska-sivka-v-letu", "Kranjska sivka v letu", Cebele, Barvna, "čebela bee cebela delavka let leti carnica kranjska sivka v letu"),
    clip!("kranjska-sivka-v-letu-silhueta", "Kranjska sivka v letu, silhueta", Cebele, Silhueta, "čebela bee cebela delavka let leti carnica kranjska sivka v letu silhueta"),
    clip!("kranjska-sivka-na-cvetu", "Kranjska sivka na cvetu", Cebele, Barvna, "čebela bee cebela delavka cvet paša carnica kranjska sivka na cvetu"),
    clip!("kranjska-sivka-na-satju", "Kranjska sivka na satju", Cebele, Barvna, "čebela bee cebela delavka satje sat carnica kranjska sivka na satju"),
    clip!("cebelja-druzina", "Delavka, matica in trot", Cebele, Barvna, "čebela bee cebela kranjska sivka družina carnica druzina cebelja druzina"),
    clip!("cebelja-druzina-silhueta", "Delavka, matica in trot, silhueta", Cebele, Silhueta, "čebela bee cebela kranjska sivka družina carnica druzina cebelja druzina silhueta"),
    clip!("cebele-v-letu-s-potjo", "Čebele v letu s potjo", Cebele, Silhueta, "čebela bee cebela let pot leti cebele v letu s potjo"),
    clip!("cebela-od-zgoraj-lesorez", "Čebela od zgoraj, lesorez", Cebele, Gravura, "čebela bee cebela starinska od zgoraj cebela od zgoraj lesorez"),
    clip!("cebela-s-strani-lesorez", "Čebela s strani, lesorez", Cebele, Gravura, "čebela bee cebela starinska profil cebela s strani lesorez"),
    clip!("cebela-na-satju-gravura", "Čebela na satju, gravura", Cebele, Gravura, "čebela bee cebela satje sat starinska cebela na satju gravura"),
    clip!("cmrlj-na-cvetu-gravura", "Čmrlj na cvetu, gravura", Cebele, Gravura, "čebela bee cebela čmrlj cvet paša cmrlj cmrlj na cvetu gravura"),
    clip!("cebela-na-cvetu-gravura", "Čebela na cvetu, gravura", Cebele, Gravura, "čebela bee cebela cvet paša cebela na cvetu gravura"),
    clip!("cebela-crtna-z-zilami", "Čebela z žilami na krilih", Cebele, Crtna, "čebela bee cebela krila moderna cebela crtna z zilami"),
    clip!("cebela-ornamentna", "Ornamentna čebela", Cebele, Crtna, "čebela bee cebela okrasna znak cebela ornamentna"),
    clip!("cebela-crna-znak", "Črna čebela, znak", Cebele, Silhueta, "čebela bee cebela logotip moderna cebela crna znak"),
    clip!("cebela-realisticna", "Medonosna čebela s strani", Cebele, Barvna, "čebela bee cebela delavka profil cebela realisticna"),
    clip!("stiri-cebele", "Štiri čebele", Cebele, Barvna, "čebela bee cebela roj več stiri cebele"),
    clip!("panj-az-poslikan", "AŽ panj", Panji, Barvna, "čebelarstvo cebelarstvo panj az alberti žnideršič končnica hive panj az poslikan"),
    clip!("panj-az-crtni", "AŽ panj, črtni", Panji, Crtna, "čebelarstvo cebelarstvo panj az alberti žnideršič hive panj az crtni"),
    clip!("panji-az-skladovnica", "Skladovnica AŽ panjev", Panji, Barvna, "čebelarstvo cebelarstvo panj az čebelnjak končnice apiary panji az skladovnica"),
    clip!("panji-az-skladovnica-crtna", "Skladovnica AŽ panjev, črtna", Panji, Crtna, "čebelarstvo cebelarstvo panj az čebelnjak apiary panji az skladovnica crtna"),
    clip!("cebelnjak-slovenski", "Slovenski čebelnjak", Panji, Barvna, "čebelarstvo cebelarstvo čebelnjak panj končnice apiary cebelnjak cebelnjak slovenski"),
    clip!("cebelnjak-crtni", "Čebelnjak, črtni", Panji, Crtna, "čebelarstvo cebelarstvo čebelnjak panj apiary cebelnjak cebelnjak crtni"),
    clip!("cebelnjak-silhueta", "Čebelnjak, silhueta", Panji, Silhueta, "čebelarstvo cebelarstvo čebelnjak panj apiary cebelnjak cebelnjak silhueta"),
    clip!("panjska-koncnica-okrasna", "Panjska končnica, okrasna", Panji, Barvna, "čebelarstvo cebelarstvo panj končnica okvir koncnica panjska koncnica okrasna"),
    clip!("panjska-koncnica-okvir", "Panjska končnica, okvir", Panji, Crtna, "čebelarstvo cebelarstvo panj končnica okvir koncnica panjska koncnica okvir"),
    clip!("panj-nakladni-crtni", "Nakladni panj, črtni", Panji, Crtna, "čebelarstvo cebelarstvo panj hive langstroth panj nakladni crtni"),
    clip!("panj-kos-silhueta", "Slamnati koš, silhueta", Panji, Silhueta, "čebelarstvo cebelarstvo panj koš skep hive kos panj kos silhueta"),
    clip!("panj-kos-s-cebelami-lesorez", "Koš s čebelami, lesorez", Panji, Gravura, "čebelarstvo cebelarstvo panj koš skep hive klop kos panj kos s cebelami lesorez"),
    clip!("cebelarski-dimnik", "Čebelarski dimnik", Cebelarstvo, Barvna, "čebelarstvo čebelar cebelarstvo cebelar kadilnik smoker orodje cebelarski dimnik"),
    clip!("cebelarski-dimnik-silhueta", "Čebelarski dimnik, silhueta", Cebelarstvo, Silhueta, "čebelarstvo čebelar cebelarstvo cebelar kadilnik smoker orodje cebelarski dimnik silhueta"),
    clip!("cebelarski-dimnik-crtni", "Čebelarski dimnik, črtni", Cebelarstvo, Crtna, "čebelarstvo čebelar cebelarstvo cebelar kadilnik smoker orodje cebelarski dimnik crtni"),
    clip!("cebelarsko-dleto", "Čebelarsko dleto", Cebelarstvo, Silhueta, "čebelarstvo čebelar cebelarstvo cebelar orodje strgalo cebelarsko dleto"),
    clip!("cebelarsko-omelo", "Čebelarsko omelo", Cebelarstvo, Silhueta, "čebelarstvo čebelar cebelarstvo cebelar orodje metlica ščetka cebelarsko omelo"),
    clip!("sat-v-okvirju", "Sat v okvirju", Cebelarstvo, Barvna, "čebelarstvo čebelar cebelarstvo cebelar satje okvir med frame sat v okvirju"),
    clip!("sat-v-okvirju-crtni", "Sat v okvirju, črtni", Cebelarstvo, Crtna, "čebelarstvo čebelar cebelarstvo cebelar satje okvir frame sat v okvirju crtni"),
    clip!("tocilo-za-med", "Točilo za med", Cebelarstvo, Barvna, "čebelarstvo čebelar cebelarstvo cebelar točilo ekstraktor tocilo tocilo za med"),
    clip!("tocilo-za-med-crtno", "Točilo za med, črtno", Cebelarstvo, Crtna, "čebelarstvo čebelar cebelarstvo cebelar točilo ekstraktor tocilo tocilo za med crtno"),
    clip!("cebelarski-klobuk", "Čebelarski klobuk s pajčolanom", Cebelarstvo, Barvna, "čebelarstvo čebelar cebelarstvo cebelar pajčolan zaščita čebelar pajcolan cebelarski klobuk"),
    clip!("cebelarski-klobuk-crtni", "Čebelarski klobuk, črtni", Cebelarstvo, Crtna, "čebelarstvo čebelar cebelarstvo cebelar pajčolan zaščita čebelar pajcolan cebelarski klobuk crtni"),
    clip!("roj-na-veji", "Roj na veji", Cebelarstvo, Silhueta, "čebelarstvo čebelar cebelarstvo cebelar roj swarm veja roj na veji"),
    clip!("maticnik-na-satu", "Matičnik na satu", Cebelarstvo, Barvna, "čebelarstvo čebelar cebelarstvo cebelar matica vzreja satje maticnik maticnik na satu"),
    clip!("satje-z-zalego-in-pelodom", "Satje z zalego in cvetnim prahom", Satje, Barvna, "honeycomb satje sat zalega pelod celice satje z zalego in pelodom"),
    clip!("satje-crtno", "Satje, črtno", Satje, Crtna, "honeycomb satje sat celice šestkotnik satje crtno"),
    clip!("satje-gruca-silhueta", "Gruča celic, silhueta", Satje, Silhueta, "honeycomb satje sat celice šestkotnik satje gruca silhueta"),
    clip!("satje-sijoce", "Sijoče satje", Satje, Barvna, "honeycomb satje sat celice med satje sijoce"),
    clip!("cvetni-prah-v-skodeli", "Cvetni prah v skodeli", Med, Barvna, "med pelod pollen cvetni prah v skodeli"),
    clip!("kozarec-z-zlico-znak", "Kozarec in žlica za med, znak", Med, Barvna, "med med kozarec žlica zlica kozarec z zlico znak"),
    clip!("sveca-iz-voska-stozcasta", "Stožčasta voščena sveča", Med, Barvna, "med vosek sveča sveca candle sveca iz voska stozcasta"),
    clip!("lipa-veja-s-cvetjem", "Lipova veja s cvetjem", Rastline, Barvna, "rastlina cvet lipa lipov cvet linden paša lipa veja s cvetjem"),
    clip!("regrat-rastlina-s-korenino", "Regrat s korenino, risba", Rastline, Crtna, "rastlina cvet regrat dandelion paša regrat rastlina s korenino"),
    clip!("zajbelj-crtni", "Žajbelj, črtni", Rastline, Crtna, "rastlina cvet žajbelj sage kadulja zajbelj paša zajbelj crtni"),
    clip!("zajbelj-silhueta", "Žajbelj, silhueta", Rastline, Silhueta, "rastlina cvet žajbelj sage kadulja zajbelj paša zajbelj silhueta"),
    clip!("materina-dusica", "Materina dušica", Rastline, Barvna, "rastlina cvet timijan thyme dusica paša materina dusica"),
    clip!("facelija", "Facelija", Rastline, Crtna, "rastlina cvet phacelia medovita paša facelija"),
    clip!("vrbova-veja-z-macicami", "Vrbova veja z mačicami", Rastline, Barvna, "rastlina cvet vrba mačice pelod paša macice vrbova veja z macicami"),
    clip!("storz-z-iglicami-crtni", "Storž z iglicami, črtni", Rastline, Crtna, "rastlina cvet storž smreka hoja gozdni med storz storz z iglicami crtni"),
    clip!("smreka-temnozelena", "Temnozelena smreka", Drevesa, Barvna, "drevo tree smreka spruce gozd gozdni med smreka temnozelena"),
    clip!("gozd-v-pasu", "Pas smrekovega gozda", Drevesa, Silhueta, "drevo tree gozd smreka hoja gozdni med gozd v pasu"),
    clip!("kostanj-drevo-silhueta", "Kostanjevo drevo, silhueta", Drevesa, Silhueta, "drevo tree kostanj chestnut kostanjev med kostanj drevo silhueta"),
];

/// Mesta slik, ki ustrezajo skupini in slogu (`None` = vse) ter iskanju: vsaka beseda mora biti v
/// imenu ali iskalnih besedah (kot začetek besede). Šumniki in velike črke niso pomembni.
pub fn search(query: &str, category: Option<Category>, look: Option<Look>) -> Vec<usize> {
    let query = fold(query);
    let words: Vec<&str> = query.split_whitespace().collect();
    CLIPS
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            let all = fold(&format!("{} {}", c.name, c.keywords));
            // ujemati se mora začetek besede, sicer bi »lipa« našla tudi tulipane
            let found = |w: &&str| all.split(|ch: char| !ch.is_alphanumeric()).any(|k| k.starts_with(w));
            category.is_none_or(|k| k == c.category) && look.is_none_or(|l| l == c.look) && words.iter().all(found)
        })
        .map(|(i, _)| i)
        .collect()
}
