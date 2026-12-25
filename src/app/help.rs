//! Okna, dosegljiva z vsakega zaslona: pomoč, pravila za nalepko in samodejne kopije.
use super::session::{Session, Window};
use super::theme;
use crate::data::safety::{self, Backup};
use crate::rules::SOURCES;
use eframe::egui::{self, RichText};

fn text(ui: &mut egui::Ui, s: &str) {
    ui.add(egui::Label::new(s).wrap());
}

/// Naslov vprašanja in odgovor.
fn answer(ui: &mut egui::Ui, question: &str, reply: &str) {
    theme::question(ui, question, |ui| text(ui, reply));
}

/// Okno s premikajočo se vsebino in gumbom »Zapri«. `false`, ko ga uporabnik zapre.
fn page(ctx: &egui::Context, id: &str, title: &str, body: impl FnOnce(&mut egui::Ui)) -> bool {
    let mut close = false;
    let closed = theme::modal(ctx, id, title, 760.0, |ui| {
        let height = (ctx.screen_rect().height() - 224.0).max(200.0);
        theme::dialog_scroll(ui, height, body);
        ui.add_space(8.0);
        theme::actions(ui, |ui| close = ui.add(theme::button("Zapri")).clicked());
    });
    !(close || closed)
}

const STEPS: [(&str, &str); 3] = [
    ("1. Izberi nalepko", "Na začetnem zaslonu klikni nalepko prave oblike za tvoj kozarec."),
    ("2. Vpiši podatke", "Izberi vrsto medu, količino in rok uporabe. Slika na desni sproti kaže, kako bo nalepka videti. Če kaj manjka, piše z rdečo in program pove, kako to popraviš."),
    ("3. Natisni", "Izberi polo in tiskalnik, povej, koliko nalepk potrebuješ, in klikni »Natisni«."),
];

pub fn help(ctx: &egui::Context, s: &mut Session) -> bool {
    let mut stays = true;
    let open = page(ctx, "pomoc", "Pomoč", |ui| {
        theme::section_header(ui, "Do nalepke v treh korakih");
        for (number, (title, body)) in STEPS.iter().enumerate() {
            theme::card(ui, |ui| {
                ui.horizontal_top(|ui| {
                    // ista celica kot v vrstici s koraki; številka je že v naslovu
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::hover());
                    let icon = [theme::Icon::Search, theme::Icon::Pencil, theme::Icon::Printer][number];
                    ui.painter().add(egui::Shape::convex_polygon(theme::art::hexagon(rect.center(), 21.0), theme::ACCENT_SOFT.get(), egui::Stroke::NONE));
                    theme::icons::paint(ui.painter(), rect.shrink(12.0), icon, theme::ACCENT);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(*title).font(theme::bold(theme::LABEL)));
                        text(ui, body);
                    });
                });
            });
        }
        theme::section_header(ui, "Če gre kaj narobe");
        text(ui, "Klikni vprašanje, da se pokaže odgovor.");
        answer(ui, "Imaš že potiskane nalepke (pole ČZS)", "Na začetnem zaslonu izberi nalepko v skupini »Predtiskane nalepke ČZS«. Program natisne samo besedilo: količino, rok, lot, ime in naslov. Vse drugo je na kupljeni poli že natisnjeno, zato v tiskalnik vstavi polo za pravi izdelek. Mere so iz spletnega orodja in na pravih polah še niso preverjene. Pred prvim tiskom zato na zaslonu »Natisni« klikni »Zamik besedila...«, natisni stran z okvirji na navaden papir in jo proti svetlobi primerjaj s polo.");
        answer(ui, "Nalepke so natisnjene zamaknjeno", "Na zaslonu »Natisni« klikni »Nastavi položaj...« in nato »Preizkusna stran...«; natisni jo na navaden papir. Papir položi na polo z nalepkami in ju poglej proti svetlobi. Na lestvicah odčitaj, pri kateri številki je pravi rob nalepke, in jo prepiši v polje: modro nad stolpcem (1, 2, 3), rdeče ob vrstici (A, B, C). Tudi minus prepiši. Klikni »Uporabi«; program premakne tisk na pravo mesto. Še ena preizkusna stran pokaže, ali je dobro; nova branja se prištejejo. Nastavitev se shrani za ta tiskalnik in to polo.");
        answer(ui, "Natisnjeno je manjše ali večje, kot bi moralo biti", "Tiskalnik je stran pomanjšal ali povečal. V oknu tiskalnika izberi »Dejanska velikost« ali »100 %«, ne »Prilagodi strani«. Če tiskaš iz PDF, velja enako.");
        answer(ui, "Tiskalnik ne natisne ničesar", "Preveri, ali je prižgan, ali ima papir in ali ne kaže napake. Nato na zaslonu »Natisni« klikni »Osveži« in ga izberi na seznamu. Če ga na seznamu ni, klikni »Shrani PDF« in datoteko natisni z drugim računalnikom.");
        answer(ui, "Gumb »Natisni« je siv", "Na nalepki manjka obvezen podatek ali tiskalnik ni izbran. Razlog piše z rdečo na dnu zaslona, skupaj z navodilom.");
        answer(ui, "Nekaj nalepk na poli je že porabljenih", "Na zaslonu »Natisni« nastavi »Preskoči prvih ... mest« ali klikni na sliki pole prvo nalepko, ki je še prazna. Tiskanje se začne tam.");
        answer(ui, "Izbrisano ali pokvarjeno je nekaj, kar še potrebuješ", "Takoj po izbrisu klikni »Razveljavi«. Pozneje odpri »Več« - »Varnostne kopije...« in izberi dan, ko je bilo še vse v redu.");
        answer(ui, "Kako dodam sličico čebele?", "Sličice se dodajajo v oblikovanju. Pri vpisu podatkov klikni »Uredi oblikovanje«, nato »+ Dodaj« in »Slika iz galerije...«. V iskalno polje vpiši »čebela« in klikni sličico. Priloženih je več kot 200 risb; izbereš jih lahko tudi po skupinah in po slogu (barvne, črtne, gravure, silhuete), enobarvne pa lahko pred vstavljanjem pobarvaš. Doda se na sredino nalepke; z miško jo povleci na pravo mesto, z ročaji ji spremeni velikost. Če ti ni všeč, pritisni Ctrl+Z. Na koncu klikni »Shrani«.");
        answer(ui, "Kako dodam svojo sliko v galerijo?", "V oblikovanju klikni »+ Dodaj«, »Slika iz galerije...« in nato »+ Dodaj svojo sliko...«. Izberi eno ali več slik vrste SVG, PNG ali JPG (vsaka največ 10 MB). Program jih skopira k sebi, zato smeš izvirnik premakniti ali izbrisati. Najdeš jih v skupini »Moje slike«, kjer jih lahko preimenuješ ali odstraniš; nalepke, ki sliko že uporabljajo, jo obdržijo.");
        answer(ui, "Program se je sam zaprl", "Zaženi ga še enkrat: delo je shranjeno in se odpre tam, kjer si končal. Če se to ponavlja, klikni »Odpri mapo z dnevnikom« in datoteko »dnevnik-napak.txt« pošlji tistemu, ki ti pomaga.");
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            for (label, window) in [("Kaj mora biti na nalepki", Window::Rules), ("Varnostne kopije...", Window::Backups), ("Začetni vodnik", Window::Setup)] {
                if ui.add(theme::button(label)).clicked() {
                    s.window = Some(window);
                    stays = false;
                }
            }
            if ui.add(theme::button("Odpri mapo z dnevnikom")).on_hover_text("V njej je datoteka dnevnik-napak.txt s podrobnostmi o napakah.").clicked() {
                open_data_folder(s);
            }
        });
    });
    open && stays
}

/// Mapa s podatki in dnevnikom napak.
pub fn open_data_folder(s: &mut Session) {
    let dir = s.store.dir().to_path_buf();
    let result = std::fs::create_dir_all(&dir).map_err(|_| format!("Mape {} ni mogoče odpreti.", dir.display())).and_then(|_| safety::open_folder(&dir));
    if let Err(e) = result {
        s.error = Some(e);
    }
}

const MANDATORY: [(&str, &str); 6] = [
    ("Ime", "Npr. Cvetlični med, Gozdni med ali Lipov med. Pri pekovskem medu mora ob imenu pisati še »samo za kuhanje in peko«."),
    ("Neto količina", "Število, presledek in g ali kg, npr. 450 g. Številke morajo biti visoke vsaj 2 mm (do 50 g), 3 mm (do 200 g), 4 mm (do 1000 g) ali 6 mm (več kot 1000 g)."),
    ("Rok uporabe", "Z dnem: Uporabno najmanj do 31. 12. 2028. Brez dneva: Uporabno najmanj do konca decembra 2028. Samo leto (konca 2028) zadošča, če je med uporaben več kot 18 mesecev."),
    ("Lot (serija)", "Črka L in številka, npr. L/4/2026. Po njem prepoznaš, iz katerega točenja je med. Obvezen je, kadar v roku uporabe ni dneva. Program ga ne spremeni sam: ostane, dokler ga ne popraviš v polju ali ne klikneš »Nov lot...« (tam so tudi zadnji loti)."),
    ("Ime in poln naslov čebelarja", "Ime ali naziv, ulica s hišno številko, pošta in kraj. Telefon ni obvezen."),
    ("Država porekla", "Npr. Država porekla: Slovenija. Če je med iz več držav, naštej vse, od največjega deleža do najmanjšega: Slovenija 70 %, Hrvaška 30 %."),
];

const FORBIDDEN: [&str; 4] = [
    "»domači med« in »naravni med«",
    "»Slovenski med«, »Kočevski gozdni med«, »Kraški med« in »Istrski med« brez potrdila (certifikata)",
    "»mešanica medu iz EU« in podobni stari zapisi brez držav in deležev",
    "trditve, da med zdravi ali krepi zdravje",
];

pub fn rules(ctx: &egui::Context) -> bool {
    page(ctx, "pravila", "Kaj mora biti na nalepki", |ui| {
        text(ui, "Program te podatke preveri sam. Kar je obvezno, mora biti urejeno pred tiskom; pri nasvetih se odločiš sam.");
        theme::section_header(ui, "Obvezno");
        theme::card(ui, |ui| {
            for (title, body) in MANDATORY {
                ui.label(RichText::new(title).font(theme::bold(theme::LABEL)));
                text(ui, body);
                ui.add_space(4.0);
            }
        });
        theme::section_header(ui, "Velikost črk");
        text(ui, "Male črke obveznih podatkov morajo biti visoke vsaj 1,2 mm (kot črka x). Če je največja površina manjša od 80 cm², zadošča 0,9 mm. Program za to površino vzame površino nalepke, ker predpisi, ki smo jih prebrali, ne povedo, kako se meri.");
        theme::section_header(ui, "Tega ne piši");
        theme::notice_box(ui, theme::Tone::Error, |ui| {
            for line in FORBIDDEN {
                text(ui, &format!("•  {line}"));
            }
        });
        theme::section_header(ui, "Že potiskane nalepke");
        text(ui, "Na kupljenih polah je del podatkov že natisnjen, npr. ime, država porekla in besede »neto količina«. Program dotisne ostalo in preveri, ali kaj manjka. Vrsta medu na poli se mora ujemati z medom v kozarcu; tega program ne vidi.");
        text(ui, "Znake in emblem Čebelarske zveze Slovenije, evropski znak zaščitene geografske označbe in prelepke za pokrov dobiš samo pri zvezi in samo, če izpolnjuješ njene pogoje. Program jih ne riše in jih ne smeš dodati sam.");
        text(ui, "Za liker, medico, žganje in cvetni prah program preveri samo osnovne podatke. Zanje lahko veljajo še druga pravila; vprašaj svoje društvo.");
        theme::section_header(ui, "Dobro je vedeti");
        text(ui, "Navodilo o kristalizaciji ni obvezno. Kozarec naj bo zaprt s prelepko čez pokrov, ki se ob odprtju pretrga; to je posebna nalepka.");
        text(ui, "Program preverja celotno nalepko tudi, če med prodajaš neposredno doma. Predpise smo prebrali decembra 2026; če nisi prepričan, vprašaj svoje čebelarsko društvo.");
        theme::section_header(ui, "Viri");
        for (name, url) in SOURCES {
            ui.hyperlink_to(*name, *url).on_hover_text("Odpre se v spletnem brskalniku.");
        }
    })
}

/// Okno »Varnostne kopije«.
pub struct BackupsWindow {
    list: Vec<Backup>,
    chosen: Option<Backup>,
}

impl BackupsWindow {
    pub fn new(s: &Session) -> BackupsWindow {
        BackupsWindow { list: safety::backups(&s.store), chosen: None }
    }

    pub fn ui(&mut self, ctx: &egui::Context, s: &mut Session) -> bool {
        if let Some(b) = self.chosen.clone() {
            let (mut ok, mut cancel) = (false, false);
            cancel |= theme::modal(ctx, "obnovi-samodejno", "Obnovi podatke", 520.0, |ui| {
                text(ui, &format!("Vrnem vse podatke na stanje {}?", b.label));
                text(ui, "Zamenjajo se čebelarji, vsebine, nastavitve in dizajni z enakim imenom. Zdajšnje stanje se prej shrani kot nova kopija, zato se lahko premisliš.");
                ui.add_space(10.0);
                theme::actions(ui, |ui| {
                    ok = ui.add(theme::primary_button("Obnovi")).clicked();
                    cancel = ui.add(theme::button("Prekliči")).clicked();
                });
            });
            if ok {
                if let Err(e) = s.restore_backup(&b.path) {
                    s.error = Some(e);
                }
                return false;
            }
            if cancel {
                self.chosen = None;
            }
            return true;
        }
        page(ctx, "kopije", "Varnostne kopije", |ui| {
            text(ui, "Program vsak dan sam shrani kopijo vseh podatkov in obdrži zadnjih 10. Izberi dan, na katerega se želiš vrniti.");
            ui.add_space(6.0);
            if self.list.is_empty() {
                theme::empty_state(ui, "Ni še nobene kopije. Prva nastane ob naslednjem zagonu.");
            }
            for b in &self.list {
                theme::card_frame(false).show(ui, |ui| {
                    let row = egui::vec2(ui.available_width(), theme::HIT);
                    ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(theme::button("Obnovi...")).on_hover_text("Vrne podatke na to stanje.").clicked() {
                            self.chosen = Some(b.clone());
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.label(RichText::new(&b.label).font(theme::bold(theme::LABEL)));
                        });
                    });
                });
            }
            ui.add_space(6.0);
            ui.label(theme::muted("Kopijo na ključek USB narediš na začetnem zaslonu: »Datoteke...« - »Varnostna kopija...«."));
        })
    }
}
