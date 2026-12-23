# Medene nalepke - navodila za uporabo

S tem programom narediš in natisneš nalepke za kozarce medu. Internet ni potreben.

**Kazalo:** [Zagon](#zagon) - [Prvi zagon](#prvi-zagon) - [Natisni nalepke](#natisni-nalepke-v-treh-korakih) -
[Že potiskane nalepke](#že-potiskane-nalepke-pole-čzs) - [Uvoz risbe](#uvoz-risbe-svg-ai-ali-pdf) -
[Za tiskarno](#za-tiskarno) - [Čebelarji](#čebelarji) - [Kalibracija](#če-se-natisne-zamaknjeno-kalibracija) -
[Kaj mora biti na nalepki](#kaj-mora-biti-na-nalepki) - [Varnostne kopije](#varnostne-kopije) -
[Pomoč](#pomoč-in-težave) - [Za napredne](#za-napredne-spreminjanje-oblikovanja)

## Zagon

1. Prenesi program s strani [Releases](https://github.com/mstumberger/medene-nalepke/releases/latest).
2. Na Windows je to ena datoteka `medene-nalepke.exe`. Shrani jo na namizje in dvakrat klikni.
3. Če Windows napiše »Windows je zaščitil vaš računalnik«, klikni **Več informacij** in nato
   **Vseeno zaženi**. To se zgodi, ker program nima plačljivega digitalnega podpisa.

Programa ni treba namestiti.

## Prvi zagon

Ob prvem zagonu se odpre **začetni vodnik**. Klikni **Začni**.

1. **Podatki o čebelarju**: ime in poln naslov (obvezno), telefon, država porekla in po želji
   logotip. Klikni **Naprej**.
2. **Tiskalnik in pola z nalepkami**: izberi svoj tiskalnik (ali **Brez tiskalnika**) in polo, ki
   jo imaš. Oznaka je napisana na škatli, na primer L7104REV.
3. Klikni **Izberi nalepko**.

Vodnik lahko preskočiš (**Preskoči**). Pozneje ga znova odpreš z **Več > Začetni vodnik...**.

## Natisni nalepke v treh korakih

Program se odpre v **preprostem načinu**: pokaže samo to, kar potrebuješ za tisk. Koraki so
napisani na vrhu okna.

1. **Izberi.** Na kartici nalepke klikni **Izberi** (ali klikni na sliko).
2. **Vpiši podatke**: čebelarja, vrsto medu, neto količino, rok uporabe, lot in državo porekla.
   Slika na desni sproti kaže nalepko. Kar manjka, piše z rdečo. Ko je vse v redu, klikni
   **Naprej na tisk**.
3. **Natisni.** Preveri sliko pole in klikni **Natisni**.

Dolgo ime medu program zoži, višina črk ostane enaka. Pisavo pomanjša šele, ko to ni dovolj.

Pred prvim tiskanjem na nalepke vedno natisni **preizkusno stran na navaden papir**
(**Preizkusna stran...**). Drži jo skupaj s polo nalepk proti oknu in poglej, ali se robovi
ujemajo.

Pri tiskanju iz drugega programa (na primer iz datoteke PDF) izberi **dejansko velikost
(100 %)**, nikoli »prilagodi strani«.

### Koliko nalepk in katera pola

- **Koliko nalepk?** Izberi **Vsa prazna mesta na poli** ali **Število:**. Za večje število program
  doda strani.
- **Skupaj kilogramov:** vpiši, koliko medu imaš, in program izračuna, koliko nalepk potrebuješ.
  Šteje samo polne kozarce in pove, koliko ostane.
- Če je pola že načeta, nastavi **Preskoči prvih ... mest** ali na sliki pole klikni prvo prazno
  mesto. Tiskanje se začne tam.
- **Pola z nalepkami:** klikni na ime pole, da izbereš drugo.
- Brez tiskalnika klikni **Shrani PDF**.

### Napredni način

Če na vrhu obkljukaš **Napredno**, lahko urejaš obliko nalepk in sestaviš mešano polo:

- **Zapolni vse** napolni celo polo, **Zapolni prazne** samo prazna mesta. Lahko klikneš tudi
  posamezno mesto in mu spremeniš podatke, zato so na eni poli lahko različne vrste medu.
- Stran dodaš z **Dodaj**. V meniju **Polnjenje...** so **Zapolni število...**, **Serija...** in
  **Uvoz CSV...**.

### Datum polnjenja

Pri podatkih lahko vpišeš **Datum polnjenja** in izbereš, koliko časa je izdelek uporaben
(**Uporabno še**). Program iz tega izračuna rok uporabe. Datum polnjenja se ne natisne. Če rok
popraviš ročno, velja tvoj.

### Pokrajina

K državi porekla lahko dodaš pokrajino, na primer gorenjski. Ni obvezna in države ne nadomesti.

### Lot (serija)

Zaporedni lot ima obliko `L/številka/leto`. Po uspešnem tisku nalepk se številka sama poveča (po preizkusni
strani in po shranjevanju datoteke ne). Če želiš ponoviti isto serijo, preveri lot pred tiskom.

Namesto tega lahko izbereš **Iz datuma**: za polnjenje 1. 8. 2026 je lot `L 0182026`. Tak lot po
tisku ostane enak.

### Kdaj tiskanje ni mogoče

Program ne tiska, če manjka kateri od obveznih podatkov, če je obvezno besedilo premajhno ali če
dizajn ne sodi na izbrano polo. Razlog in navodilo, kaj popraviti, pišeta z rdečo. Če so premajhne
številke količine, pri podatkih pomaga gumb **Povečaj številke**. Kar piše z oranžno (**Preveri
še**), je samo nasvet.

### Nastavitve tiskalnika

- **Windows:** pred prvim tiskom klikni **Nastavitve tiskalnika...** (v naprednem načinu
  **Nastavitve...**) in izberi najboljšo kakovost in pravo vrsto papirja. Ne vklopi tiska brez
  robov, ker tiskalnik takrat sliko sam poveča.
- **Linux in macOS:** tiskalnik nastaviš v sistemu.

### Preliv pri tisku

Preliv je barva čez rob reza. Če tvoja pola nima prostora med nalepkami ali tiskalnik barvo razmaže
na sosednjo nalepko, ga pri tisku zmanjšaj z izbirnikom **Preliv pri tisku**. Dizajn se s tem ne
spremeni; program si nastavitev zapomni za vsak tiskalnik in polo.

## Uvoz risbe (SVG, AI ali PDF)

Če imaš nalepko že narisano (na primer v programu Illustrator ali Inkscape):

1. Na začetnem zaslonu klikni **Uvozi SVG, AI ali PDF...** in izberi datoteko.
2. Preveri obliko in velikost nalepke ter vpiši ime.
3. Izberi **Razstavi na plasti** (like in barve lahko urejaš) ali **Ena slika** (videti natanko tako
   kot v datoteki) in klikni **Uvozi**.

Kar pri tem velja:

- Besedilo iz datoteke postane risba in ga ni mogoče popravljati kot besedilo.
- Sence, maske, vzorci in mešanje barv postanejo slike. Program pove, koliko jih je.
- Pred tiskom dodaj polja s podatki (**+ Dodaj > Polje s podatkom**): rok, lot, količino in drugo.
  Brez njih program ne tiska.
- Pri datoteki z več stranmi se uvozi prva.
- Če datoteke AI ali PDF ne zna prebrati, jo v programu Illustrator ali Inkscape shrani kot SVG.
- Zunanje slike, na katere se datoteka samo sklicuje, se ne uvozijo.

### Predloga za poravnavo

V urejevalniku izberi **+ Dodaj > Predloga za poravnavo...** in izberi sliko stare nalepke
(na primer skeniran posnetek). Vidiš jo prosojno čez dizajn in po njej poravnaš besedila. Nastaviš
ji vidnost, širino in lego, lahko jo zakleneš ali odstraniš. **Nikoli se ne natisne.**

## Za tiskarno

Če nalepke tiska tiskarna, vklopi **Napredno**, na zaslonu za tisk klikni **Za tiskarno...** in
izberi **Ena nalepka** ali **Cela pola**. Program shrani dve datoteki:

- `ime.pdf`: nalepka s prelivom in obreznimi oznakami,
- `ime-rez.pdf`: samo linija reza v posebni barvi `CutContour`, za rezalni stroj.

Tiskarni pošlji obe. Pred večjim naročilom jo prosi za poskusni odtis.

## Že potiskane nalepke (pole ČZS)

Če imaš kupljene pole, na katerih je nalepka že natisnjena, program dotisne samo besedilo.

1. Na začetnem zaslonu v skupini **Predtiskane nalepke ČZS** izberi svojo: velika, srednja, mala,
   likerji ali cvetni prah. Siva slika z napisom »predtiskano« se ne natisne.
2. Vpiši podatke. Pri likerju, medici in žganju vpišeš količino v ml in alkohol, pri cvetnem prahu
   vrsto; za svežega program doda navodilo za hrambo v hladilniku.
3. Na zaslonu za tisk klikni **Zamik besedila...** in natisni **stran z okvirji** na navaden papir.
   Položi jo na potiskano polo in ju poglej proti svetlobi:
   - če vogali niso na vogalih nalepk, klikni **Nastavi položaj cele pole...**,
   - če so vogali na mestu, okvir pa pokriva sliko ali natisnjene besede, premakni besedilo z
     gumbi **Levo**, **Desno**, **Gor** in **Dol**.
4. V tiskalnik vstavi polo za pravi izdelek in klikni **Natisni**.

**Mere so iz spletnega orodja in na pravih polah še niso preverjene.** Zato 3. korak vedno
naredi pred prvim tiskom.

Besedilo lahko v urejevalniku premakneš, povečaš ali mu spremeniš barvo. Za druge potiskane pole
klikni **+ Nov dizajn** in obkljukaj **Nalepke so že potiskane**.

Program ni povezan s Čebelarsko zvezo Slovenije in ne vsebuje njenih slik. Znake zveze, evropski
znak zaščitene geografske označbe in prelepke za pokrov dobiš samo pri zvezi.

## Čebelarji

**Čebelar** so shranjeni podatki pridelovalca: ime, naslov, telefon, država porekla in po želji
logotip.

- Vpišeš jih enkrat. Vse nalepke jih vzamejo od tam.
- Urejaš jih v **Več > Čebelarji...** (ali z **Uredi čebelarje...** pri podatkih). Novega dodaš z
  **+ Dodaj čebelarja**.
- Pri podatkih za nalepko izbereš, čigavi podatki bodo na njej.
- Lahko imaš več čebelarjev. Na eni nalepki so vedno podatki samo enega.
- Ko pri čebelarju nekaj popraviš (na primer telefon), se popravi na vseh njegovih nalepkah.

## Če se natisne zamaknjeno: kalibracija

Vsak tiskalnik vleče papir malo drugače. To urediš enkrat za vsak tiskalnik in vsako polo.

1. Na zaslonu za tisk klikni **Nastavi položaj...** (v naprednem načinu **Kalibracija...**) in nato
   **Natisni preizkusno stran** (na navaden papir).
2. Z ravnilom izmeri črto na vrhu lista. Meriti mora točno 100 mm. Če ne, tiskalnik pomanjšuje:
   v nastavitvah tiskalnika izklopi prilagajanje strani.
3. Znova odpri isto okno, klikni **Čarovnik...** in vpiši, kar si izmeril: kje sta središči prve in zadnje nalepke ali
   za koliko so zamaknjeni štirje vogali.
4. Poglej vrednosti prej in potem in klikni **Uporabi**.
5. Še enkrat natisni preizkusno stran in preveri.

Ročno: **Dodatni zamik X** premakne vse desno (z minusom levo), **Dodatni zamik Y** pa dol
(z minusom gor). **Vrednosti proizvajalca** povrne prvotne mere pole.

## Kaj mora biti na nalepki

V programu odpri **Več > Kaj mora biti na nalepki...** (ali gumb pri vpisu podatkov). Tam so pravila razložena s preprostimi
besedami, s povezavami do virov. Na kratko:

- ime živila (na primer »cvetlični med« ali »gozdni med«),
- neto količina v gramih, na primer »900 g«,
- »Uporabno najmanj do ...« z datumom (brez dneva: »Uporabno najmanj do konca ...«),
- lot (serija) s črko L (obvezen, kadar v roku uporabe ni dneva),
- ime in naslov pridelovalca oziroma polnilca,
- država porekla. Pri mešanici medu iz več držav vse države z odstotki, na sprednji nalepki.

Program pomaga, ni pa pravni nasvet in ne preveri vsega. **Za nalepko odgovarjaš ti.** Če
nisi prepričan, vprašaj pri čebelarski zvezi ali pristojnem uradu.

## Varnostne kopije

- Program **sam** shranjuje vpisane podatke in nastavitve. Če se nenadoma zapre, ob naslednjem
  zagonu obnovi tudi neshranjene spremembe dizajna. Ko ga zapreš sam, te vpraša, ali jih shraniš.
- Vsak dan naredi **samodejno varnostno kopijo** in obdrži zadnjih 10. Na prejšnje stanje se vrneš
  z **Več > Varnostne kopije...** in gumbom **Obnovi...**.
- Za selitev na drug računalnik na začetnem zaslonu izberi **Datoteke... > Varnostna kopija...**, ki
  shrani vse v eno datoteko. Shrani jo na USB ključek. Na drugem računalniku izberi **Datoteke... >
  Obnovi iz kopije...**. Pri tem se nastavitve, vsebine in dnevnik zamenjajo, dizajni z enakim
  imenom se prepišejo.
- En sam dizajn preneseš z **Več... > Izvozi dizajn...** na kartici in **Datoteke... > Uvozi
  dizajn...** (datoteka `.nalepka`).

## Pomoč in težave

Gumb **Pomoč** odpre kratka navodila po korakih in seznam težav.

| Težava | Kaj naredi |
|---|---|
| Nalepke so natisnjene zamaknjeno | Zaženi čarovnika za kalibracijo. |
| Vse je malo premajhno | V nastavitvah tiskalnika izklopi prilagajanje strani (100 %). |
| Nič se ne natisne | Preveri, ali je tiskalnik vklopljen, ima papir in je izbran v programu. |
| Gumb Natisni je siv | Preberi sporočilo: manjka podatek ali tiskalnik ni pripravljen. |
| Program sporoči napako | Klikni **Odpri mapo z dnevnikom** in datoteko pošlji tistemu, ki ti pomaga. |

## Za napredne: spreminjanje oblikovanja

Urejevalnik odpreš z gumbom **Uredi oblikovanje** pri vpisu podatkov. S kljukico **Napredno** na vrhu
se ob izbiri dizajna odpre takoj.

### Dizajni

- Vgrajeni so: Klasična okrogla 60 mm, Klasična amfora, Klasična pravokotna, Klasična ovalna,
  Okrogla rumena, Okrogla oranžna, Podjetniško darilo, Dvojezična in Z vpisom količine (vse 60 mm).
  Ne moreš jih pokvariti: spremenjen dizajn se shrani kot nov.
- **Podjetniško darilo** ima prostor za logotip. Vanj pride logotip izbranega čebelarja
  (**Čebelarji**); brez njega se na tem mestu ne natisne nič.
- **Dvojezična** ima napise v slovenščini in angleščini. Angleško ime medu se pri znanih vrstah
  izpolni samo, lahko ga popraviš pri **Dodatno: angleško ime in navodilo**.
- Pri **Z vpisom količine** ostane okvir prazen in količino vpišeš s pisalom. Številke naj bodo
  visoke vsaj 4 mm (nad 1 kg vsaj 6 mm). Program te na to opozori.
- Obrobo okoli imena medu vklopiš pri vpisu podatkov z **Obroba okoli imena**.
- **+ Nov dizajn** vpraša za velikost nalepke, začetek (prazen ali kopija), ime in čebelarja.
- V meniju **Več...** na kartici so **Natisni**, **Uredi oblikovanje** (v preprostem načinu),
  **Podvoji...**, **Izvozi dizajn...**, pri svojih tudi **Preimenuj...** in **Izbriši**.

### Urejevalnik

- Na sredini je nalepka z linijo reza, prelivom in varnim robom (3,5 mm). Levo so plasti,
  desno lastnosti izbrane plasti.
- V meniju **+ Dodaj** so besedilo (tudi v krogu), polje s podatkom, slika ali logotip, liki,
  pero, črtna koda ali koda QR in okraski. Med **Okraski** so satovje, travnik, venec s čebelami,
  sončni žarki, lipovi listi, dvojni okvir in kaplje medu; barve jim nastaviš v lastnostih plasti.
- Kolesce miške povečuje in pomanjšuje. Plast premakneš z vlečenjem, velikost spremeniš z ročaji.
- Več izbranih plasti lahko poravnaš, razporediš in združiš v skupino.
- Lastno pisavo dodaš z **Uvozi pisavo...** (TTF ali OTF). Slike in pisave pregledaš v
  **Pogled > Slike in pisave...**.
- **Format nalepke...** dizajn pretvori v drugo obliko ali velikost.
- Kodo po tisku vedno preizkusi s telefonom ali čitalnikom.

### Podatki v besedilu

| Zapis | Pomen |
|---|---|
| `{vrsta}`, `{VRSTA}` | vrsta medu |
| `{podnaslov}` | angleško ime |
| `{kolicina}` | neto količina |
| `{rok}`, `{rok_kratko}` | rok uporabe |
| `{lot}` | lot |
| `{drzava}`, `{DRZAVA}` | država porekla (s pokrajino, če je vpisana) |
| `{drzava_en}` | država porekla po angleško (za znane države) |
| `{vrsta_kratko}` | vrsta brez besede »med«, npr. cvetlični |
| `{lot_stevilka}` | lot brez črke L |
| `{poreklo}` | samo pokrajina |
| `{alkohol}` | delež alkohola |
| `{ulica}`, `{posta}` | naslov v dveh delih |
| `{hladilnik_1}`, `{hladilnik_2}` | hramba svežega cvetnega prahu |
| `{oznaka}` | »Polnil« ali »Pridelal in polnil« |
| `{polnilec}` | ime, naslov in telefon |
| `{ime}`, `{naslov}`, `{telefon}`, `{naslov_tel}` | posamezni podatki |
| `{stevilka}` | registrska številka čebelarja |
| `{navodilo}`, `{navodilo_1}`, `{navodilo_2}` | navodilo o kristalizaciji |

### Bližnjice v urejevalniku

| Tipke | Dejanje |
|---|---|
| Ctrl+Z, Ctrl+Y | razveljavi, ponovi |
| Ctrl+S | shrani |
| Ctrl+D | podvoji |
| Ctrl+A | izberi vse |
| Ctrl+C, Ctrl+X, Ctrl+V | kopiraj, izreži, prilepi |
| Ctrl+Alt+C, Ctrl+Alt+V | kopiraj in prilepi slog besedila |
| Ctrl+G, Ctrl+Shift+G | združi, razveži |
| Ctrl+], Ctrl+[ | plast višje, nižje |
| P, O | pero, predogled po izrezu |
| puščice | premik za 0,1 mm (s Shift 1 mm) |
| Ctrl+0, Ctrl+1 | cela nalepka, prava velikost |
| F1 | seznam bližnjic |

Na macOS velja namesto Ctrl tipka Cmd.

### Več pri tiskanju

- **Serija...** na zaporednih mestih povečuje številko, na primer lot.
- **Uvoz CSV...**: ena vrstica datoteke je ena nalepka (največ 1 MB, 2000 vrstic, 5000 nalepk).
- **Shrani PDF**, **Shrani PNG** in **Shrani SVG** shranijo cele strani.
- **Dnevnik tiska...** pokaže, kaj in kdaj je bilo natisnjeno, in zna izvoziti CSV.
- Za navaden papir lahko vklopiš **Črte za rez** in **Obrezne oznake**.

### Pole

Vgrajenih je 91 razporedov praznih nalepk na A4 (30 okroglih, 49 pravokotnih in 12 ovalnih) in 5 že
potiskanih. Večina mer je iz
podatkov prodajalca združljivih pol (odstopanje do 1 mm), ne od proizvajalca. Pred prvo uporabo
nove pole vedno natisni testno stran. Svojo polo vpišeš s **Pola po meri...**.

### Kje so shranjeni podatki

- Windows: `%APPDATA%\medene-nalepke\config\`
- Linux: `~/.config/medene-nalepke/`
- macOS: `~/Library/Application Support/medene-nalepke/`
