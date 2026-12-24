//! Vgrajena knjižnica slik (»Slike«): 73 risb SVG pod CC0, vse vdelane v program.
//! Izvor in avtorji: `assets/slike/LICENCES.md`. Seznam je sestavljen iz tega zapisa.
use crate::app::fold;

/// Skupina slik v galeriji.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Cebele,
    Satje,
    Panji,
    Med,
    Rastline,
    Okraski,
}

impl Category {
    pub const ALL: [Category; 6] = [Category::Cebele, Category::Satje, Category::Panji, Category::Med, Category::Rastline, Category::Okraski];

    pub fn label(self) -> &'static str {
        match self {
            Category::Cebele => "Čebele",
            Category::Satje => "Satje",
            Category::Panji => "Panji",
            Category::Med => "Med in posoda",
            Category::Rastline => "Rastline",
            Category::Okraski => "Okraski in okvirji",
        }
    }
}

/// Ena slika iz knjižnice.
pub struct Clip {
    /// ime datoteke brez končnice
    pub slug: &'static str,
    pub name: &'static str,
    pub category: Category,
    /// iskalne besede, s šumniki in brez njih
    pub keywords: &'static str,
    pub svg: &'static [u8],
}

macro_rules! clip {
    ($slug:literal, $name:literal, $category:ident, $keywords:literal) => {
        Clip { slug: $slug, name: $name, category: Category::$category, keywords: $keywords, svg: include_bytes!(concat!("../assets/slike/", $slug, ".svg")) }
    };
}

#[rustfmt::skip]
pub const CLIPS: &[Clip] = &[
    clip!("cebela-od-spredaj-gravura", "Čebela v letu, gravura", Cebele, "čebela bee let gravura cebela"),
    clip!("cebela-od-zgoraj-gravura", "Čebela od zgoraj, gravura", Cebele, "čebela bee gravura cebela"),
    clip!("cebela-s-strani-gravura", "Čebela s strani, gravura", Cebele, "čebela bee gravura profil cebela"),
    clip!("matica-gravura", "Matica, gravura", Cebele, "čebela bee matica queen gravura cebela"),
    clip!("cebela-od-zgoraj-preprosta", "Čebela od zgoraj, preprosta", Cebele, "čebela bee preprosta cebela"),
    clip!("cebela-razprta-krila", "Čebela z razprtimi krili", Cebele, "čebela bee krila cebela"),
    clip!("cmrlj-gravura", "Čmrlj, gravura", Cebele, "čmrlj bumblebee čebela gravura cmrlj cebela"),
    clip!("cebela-velika-gravura", "Velika čebela, gravura", Cebele, "čebela bee gravura velika cebela"),
    clip!("cebela-na-satju", "Čebela na satju", Cebele, "čebela bee satje sat celice cebela"),
    clip!("cebela-silhueta", "Čebela, silhueta", Cebele, "čebela bee silhueta črna cebela crna"),
    clip!("cebela-ikona", "Čebela, ikona", Cebele, "čebela bee ikona znak cebela"),
    clip!("cebela-v-letu-risba", "Čebela v letu, risba", Cebele, "čebela bee let risba cebela"),
    clip!("cebela-poseva-risba", "Čebela postrani, risba", Cebele, "čebela bee risba cebela"),
    clip!("cebelica-vesela", "Vesela čebelica", Cebele, "čebela bee čebelica vesela risanka cebela cebelica"),
    clip!("cebelica-prikupna", "Prikupna čebelica", Cebele, "čebela bee čebelica otroška risanka cebela cebelica otroska"),
    clip!("cebela-crtasta", "Črtasta čebela", Cebele, "čebela bee črte cebela crte"),
    clip!("cebelica-leteca", "Leteča čebelica", Cebele, "čebela bee čebelica leti let cebela cebelica"),
    clip!("matica-s-krono", "Matica s krono", Cebele, "čebela bee matica queen krona cebela"),
    clip!("satje-sedem-celic", "Satje, sedem celic", Satje, "satje sat celice šestkotnik honeycomb sestkotnik"),
    clip!("vzorec-sestkotniki", "Šestkotni vzorec", Satje, "satje vzorec ozadje šestkotnik hexagon sestkotnik"),
    clip!("satje-rumeno", "Rumeno satje", Satje, "satje sat celice honeycomb"),
    clip!("satje-z-medom", "Celice z medom", Satje, "satje sat celice med honey"),
    clip!("satje-s-kapljami", "Satje s kapljami medu", Satje, "satje sat med kaplja kaplje honey"),
    clip!("satje-svetlece", "Svetleče satje", Satje, "satje sat celice honeycomb"),
    clip!("panj-kos-s-cvetjem", "Koš s cvetjem, gravura", Panji, "panj koš slamnati cvetje rože čebelnjak hive skep kos roze cebelnjak"),
    clip!("panj-na-stojalu", "Panj na stojalu", Panji, "panj koš čebelnjak hive kos cebelnjak"),
    clip!("panj-kos-na-klopi", "Koš na klopi", Panji, "panj koš klop čebelnjak hive skep kos cebelnjak"),
    clip!("panj-kos-s-cebelami", "Koš s čebelami", Panji, "panj koš čebele čebela hive skep kos cebele cebela"),
    clip!("panj-kos-in-cebele", "Koš in čebele", Panji, "panj koš čebele čebela hive skep kos cebele cebela"),
    clip!("panj-v-okrasnem-ovalu", "Koš v okrasnem ovalu", Panji, "panj koš oval okvir hive skep kos"),
    clip!("panj-kos-rumen", "Rumen slamnati koš", Panji, "panj koš slama hive skep kos"),
    clip!("panj-nakladni", "Nakladni panj", Panji, "panj AŽ nakladni čebelnjak čebelarstvo hive AZ cebelnjak cebelarstvo"),
    clip!("med-kozarec-z-zlico", "Kozarec medu z žlico za med", Med, "med kozarec žlica honey jar zlica"),
    clip!("zlica-za-med", "Žlica za med", Med, "med žlica zajemalka dipper zlica"),
    clip!("kozarec-medu-preprost", "Kozarec medu, preprost", Med, "med kozarec steklenica honey jar"),
    clip!("kozarec-in-zlica", "Kozarec in žlica, silhueta", Med, "med kozarec žlica silhueta honey jar zlica"),
    clip!("kozarec-medu-z-nalepko", "Kozarec medu s satjem", Med, "med kozarec satje honey jar"),
    clip!("kaplja", "Kaplja", Med, "med kaplja drop"),
    clip!("kaplja-pikcasta", "Kaplja, risba", Med, "med kaplja drop risba"),
    clip!("kuhalnica", "Lesena žlica", Med, "žlica kuhalnica lesena med spoon zlica"),
    clip!("lipa-drevo", "Lipa, drevo", Rastline, "lipa lipov drevo linden"),
    clip!("lipov-list", "Lipov list", Rastline, "lipa lipov list linden"),
    clip!("kostanj-vejica", "Kostanjeva vejica", Rastline, "kostanj kostanjev chestnut list"),
    clip!("divji-kostanj-cvet", "Cvet divjega kostanja", Rastline, "divji kostanj cvet rastlina"),
    clip!("akacija", "Akacija", Rastline, "akacija robinija akacijev cvet acacia"),
    clip!("soncnica", "Sončnica", Rastline, "sončnica sončnični cvet sunflower soncnica soncnicni"),
    clip!("sivka", "Sivka", Rastline, "sivka sivkin lavender"),
    clip!("detelja", "Detelja", Rastline, "detelja deteljica clover cvet"),
    clip!("regrat", "Regrat", Rastline, "regrat regratov cvet dandelion"),
    clip!("regratova-lucka", "Regratova lučka", Rastline, "regrat lučka semena dandelion lucka"),
    clip!("ajda", "Ajda", Rastline, "ajda ajdov cvet buckwheat"),
    clip!("smreka-vejica-s-storzem", "Smrekova vejica s storžem", Rastline, "smreka hoja gozd storž iglavci spruce storz"),
    clip!("jelka-veja-s-storzi", "Iglasta veja s storži", Rastline, "jelka hoja smreka gozd storž iglavci fir storz"),
    clip!("jelka-storz", "Jelov storž", Rastline, "jelka hoja gozd storž fir cone storz"),
    clip!("rman", "Rman", Rastline, "rman zelišče yarrow zelisce"),
    clip!("arnika", "Arnika", Rastline, "arnika zelišče cvet arnica zelisce"),
    clip!("malina", "Malina", Rastline, "malina malinov sadje gozd raspberry"),
    clip!("resa", "Gorska resa", Rastline, "resa vresje spomladanska heather"),
    clip!("osat", "Osat", Rastline, "osat cvet thistle"),
    clip!("lovorov-venec", "Lovorov venec", Okraski, "venec lovor nagrada wreath"),
    clip!("lovorov-venec-gost", "Lovorov venec, gost", Okraski, "venec lovor nagrada wreath"),
    clip!("venec-vejice", "Venec iz vejic", Okraski, "venec vejice listi okvir wreath"),
    clip!("venec-listje", "Venec iz listja", Okraski, "venec listje listi okvir wreath"),
    clip!("trak-zvit", "Zvit trak", Okraski, "trak napis pasica ribbon banner"),
    clip!("trak-siv", "Siv trak", Okraski, "trak napis pasica ribbon banner"),
    clip!("locilo-okrasno", "Okrasno ločilo", Okraski, "ločilo črta okras divider locilo crta"),
    clip!("locilo-zavoji", "Ločilo z zavoji", Okraski, "ločilo črta zavoj okras divider locilo crta"),
    clip!("locilo-elegantno", "Elegantno ločilo", Okraski, "ločilo črta okras divider locilo crta"),
    clip!("locilo-tanko", "Tanko ločilo", Okraski, "ločilo črta tanko divider locilo crta"),
    clip!("locilo-brsljan", "Bršljanovo ločilo", Okraski, "ločilo bršljan listi divider locilo brsljan"),
    clip!("okvir-kvadratni", "Kvadratni okvir", Okraski, "okvir rob kvadrat frame"),
    clip!("okvir-cvetlicni", "Cvetlični okvir", Okraski, "okvir rob cvetje rože frame roze"),
    clip!("okvir-osemkotni", "Osemkotni okvir", Okraski, "okvir rob osemkotnik frame"),
];

/// Mesta slik, ki ustrezajo skupini (`None` = vse) in iskanju: vsaka beseda mora biti v imenu ali
/// iskalnih besedah. Šumniki in velike črke niso pomembni.
pub fn search(query: &str, category: Option<Category>) -> Vec<usize> {
    let query = fold(query);
    let words: Vec<&str> = query.split_whitespace().collect();
    CLIPS
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            let all = fold(&format!("{} {}", c.name, c.keywords));
            category.is_none_or(|k| k == c.category) && words.iter().all(|w| all.contains(w))
        })
        .map(|(i, _)| i)
        .collect()
}
