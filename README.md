<div align="center">

<img src="assets/ikone/icon-256.png" alt="Medene nalepke icon" width="128" height="128">

# Medene nalepke

**Design and print honey jar labels on ordinary label sheets. One file, no installer, no internet.**

[![Latest release](https://img.shields.io/github/v/release/mstumberger/medene-nalepke)](https://github.com/mstumberger/medene-nalepke/releases/latest)
[![Licence: Medene nalepke 1.0](https://img.shields.io/badge/licence-Medene%20nalepke%201.0-blue)](LICENSE)

[Download](https://github.com/mstumberger/medene-nalepke/releases/latest) -
[User guide (Slovenian)](docs/NAVODILA.md) -
[Slovensko](#slovensko)

</div>

A desktop program for beekeepers, written in Rust. The user interface is in **Slovenian**.

## Screenshots

| Gallery | First start |
|---|---|
| <img src="docs/img/zacetek.png" alt="Gallery of label designs" width="420"> | <img src="docs/img/carovnik.png" alt="First start wizard asking for the beekeeper's data" width="420"> |
| **Editor** | **Print sheet** |
| <img src="docs/img/oblikovanje.png" alt="Editor with a round label" width="420"> | <img src="docs/img/tisk.png" alt="Print screen with a filled sheet" width="420"> |
| **Calibration** | **Label rules** |
| <img src="docs/img/kalibracija.png" alt="Calibration with a field for every column and row" width="420"> | <img src="docs/img/pravila.png" alt="Screen explaining what must be on a label" width="420"> |
| **Pre-printed sheet, text only** | **Import a drawing** |
| <img src="docs/img/predtiskane.png" alt="Data form and preview of a label for a pre-printed sheet, with a neutral placeholder instead of the artwork" width="420"> | <img src="docs/img/uvoz.png" alt="Dialog that imports an SVG drawing as a label design" width="420"> |
| **Dark theme** | |
| <img src="docs/img/temno.png" alt="Data entry in the dark theme" width="420"> | |

New in 1.0.2: the lot stays as you set it (with a "Nov lot..." dialog and the last five lots), 74
built-in designs for blank labels (plus 5 for pre-printed sheets) with "Praznične" (holiday) and "Nove"
(new) filters, 231 public domain (CC0) clip-art pictures and your own pictures in the gallery, 37 font
families with a font picker, free resizing of text with the frame handles, printer settings on Linux
and macOS, and an "O programu" (about) window.

## Features

**Design**
- Round, rectangular, oval, amphora and jar (Slovenski med jar) labels, with a generic starting design for each
- Labels for the flaring Slovenian "Slovenski med" jar: 24 designs of our own for different honey kinds, in
  three sizes (720, 370 and 212 ml), with or without the round bump at the top. The "Kozarci" filter shows them
- Text (also on a circle and in several lines), shapes, a pen tool, gradients, honeycomb and bee decorations
- 319 built-in font families, all with č, š, ž, ć and đ, and your own fonts (TTF, OTF; several at once).
  The font picker ("Pisava") has search, groups, your own sample text, favourites, recently used fonts and ready pairs ("Dobri pari")
- Resize text with the handles of its frame: a corner keeps the proportions (Shift frees them), a side
  changes the letter width, the top or bottom the letter height. Under "Velikost besedila" you type the
  exact width and height in mm
- Your own logo (SVG, PNG, JPG)
- Built-in clip-art library ("Slike"): 302 drawings of bees, honeycomb, hives, beekeeping tools, jars, forage plants,
  trees, wreaths, frames, ribbons, dividers, holidays and countryside, with search, categories, a style
  filter (colour, line art, engraving, silhouette) and a colour choice for single-colour drawings,
  in the editor under "+ Dodaj"
- Your own pictures in that gallery ("Moje slike"): add SVG, PNG or JPG files from your computer
  (up to 10 MB each, 60 MB together), rename or remove them. They are copied into the program's data
  folder and included in backups; designs that use one keep it after you remove it
- EAN-13, EAN-8 and QR codes
- 39 ornaments ("Okraski") that follow the outline of any label shape, each in your colours: honeycomb,
  meadows, blossoms per honey type, fir, folk border, gold frame, winter, a friendly bee and more
- 321 ready designs for blank labels (254 designs, 67 of them also in a version without the English
  honey name, shown right after the original): from plain line art for laser printers to botanical,
  kraft paper, black and gold, poster, wedding and holiday labels. The "Praznične" filter shows 21
  designs for holidays and occasions, each also without English where it had any, "Nove" the 39
  newest ones (24 for the Slovenski med jar and 15 for common sheets that had no design before, such as
  Avery L7160, L7163 and 3474) and "Z angleščino" the designs with an
  English honey name. The pictures in the gallery show different honey types; your label always
  carries your own
- Search in the gallery looks at the name, the description and the shape: "čebela", "kraft" or "sivka" find
  every design that shows it
- Built-in designs also include yellow and orange colour variants, a company gift label with a logo
  slot, a Slovenian and English label, and a label with an empty box where you write the quantity by hand
- Outline around the honey name with one checkbox
- Import of SVG, AI and PDF drawings: as one picture, or taken apart into editable layers
  (text arrives as outlines; effects become pictures, and the program says which)
- A reference picture to align a design to an old label; it is shown on screen only, never printed
- Groups, alignment, smart guides, undo and redo, keyboard shortcuts
- Simple mode by default: pick a design, type the data, print. The "Napredno" (advanced) switch
  adds the editor shortcuts, mixed sheets, series and CSV import
- A long honey name is made narrower and keeps its letter height

**Data and rules**
- Beekeeper profiles ("Čebelarji"): enter name and address once, use them on every label
- First start wizard for the beekeeper, printer and sheet
- Content library (honey type, quantity, best before, lot, origin). The lot stays exactly as typed until you change it;
  "Nov lot..." starts a new one and keeps the last five at hand
- Series and CSV import (one row, one label)
- Check of mandatory data before printing and a plain language rules screen
- Daily automatic backups (the last 10 are kept), crash recovery, export and import of designs
- Updates: at most once a day the program asks GitHub for the newest release (this can be switched off). It
  installs one only after a click, and only if its signature and checksum are right
- An "O programu" (about) window under "Več": version, links to the source code and the issue tracker, licences

**Print**
- Real size (100 %), text converted to curves, so the printer cannot swap the font
- Direct printing on Windows (GDI) and through CUPS on Linux
- Printer settings on Linux and macOS (media type, tray, quality, colour and more), read from CUPS and
  saved per printer; on Windows the printer driver's own dialog opens
- The bleed can be limited per printer and sheet at print time
- For a print shop: a PDF with full bleed and crop marks, and a second PDF with only the cut line in a
  spot colour named `CutContour`
- Multi page jobs, PDF, PNG (300 or 600 dpi) and SVG export, print log with CSV export

**Pre-printed sheets (overprint)**
- Print only black text (or another colour) onto label sheets that are already printed, for example
  the sheets Slovenian beekeepers buy from their association (ČZS): large, medium, small,
  liqueur and pollen. Nothing else is printed: no background, no cut line
- The text can be moved and resized, and you can make your own layout for other pre-printed sheets
- Two calibrations: the position of the whole sheet, and an extra text offset per design, with a
  test page that shows only label corners and a frame around the text
- Liqueur, mead, spirit (ml, % vol) and pollen content, each with its own checks
- The program contains no artwork, emblem or seal of the association and is not affiliated with it

**Batch helpers**
- Filling date plus shelf life gives the best before date and, if you want, the lot
- Number of labels from kilograms and back; skip the first positions of a partly used sheet

**Sheets and calibration**
- 91 built-in blank A4 layouts (30 round, 49 rectangular, 12 oval), 5 pre-printed ones, custom sheets, plain paper with cut lines
- Default sheet: Avery Zweckform L7104REV / L3416 (60 mm round, 12 per sheet)
- Calibration per printer and per sheet, with an offset for every row and column: print the test page
  on plain paper, lay it on the label sheet, and type the numbers the scales show into the same
  picture on the screen. A second test page refines the first
- A wizard that computes the left margin, top margin and both pitches from ruler measurements

## Download

- **Windows:** a Microsoft Store version is on its way; the Store signs the package and brings later
  versions. Until it is listed, use the download below.

Other downloads are on the [Releases page](https://github.com/mstumberger/medene-nalepke/releases/latest).

- **Windows without the Store:** `medene-nalepke.exe` is a single file. There is no installer: copy it anywhere
  and double click it. The file is not code signed, so Windows SmartScreen may show
  "Windows protected your PC". Click **More info**, then **Run anyway**. Do this only for a
  file downloaded from this repository; you can compare its checksum with `SHA256SUMS.txt`.
  On computers with Smart App Control switched on (new Windows 11) the file is blocked and cannot be
  run anyway: the Store version is the way there once it is listed. Later versions are offered by the program itself.
- **Linux:** `medene-nalepke-linux-x86_64`. Run `chmod +x medene-nalepke-linux-x86_64`, then start it.
  Printing needs CUPS.

### Debian or Ubuntu package

Build a `.deb` from a Linux binary you already have (the one from the Releases page, or
`target/release/medene-nalepke`), then install it:

```
packaging/deb/build-deb.sh medene-nalepke-linux-x86_64
cd dist
sudo apt install ./medene-nalepke_<version>_amd64.deb
```

The installation asks two questions, both "yes" by default: add the program to the application menu,
and put a shortcut on your desktop. To change the answers later, run
`sudo dpkg-reconfigure medene-nalepke`.

A program installed from the package updates itself too: it downloads the new package, checks its
signature, and the system asks for your password before installing it.

## Quick start

1. Start the program and answer the first start wizard: your data, your printer, your sheet.
2. Pick a design in the gallery.
3. Type the honey type, quantity, best before date and lot. One lot stands for one harvest or one
   filling from the same container: it does not change by itself, you start a new one with "Nov lot...".
4. Print the test page on plain paper, hold it with the label sheet against a window, then print.

## Build from source

You need stable [Rust](https://rustup.rs).

```
cargo build --release
```

The result is one executable: `target/release/medene-nalepke` (`medene-nalepke.exe` on Windows).
Fonts, designs, the sheet list and the icon are embedded. On Debian or Ubuntu you may first need:

```
sudo apt install pkg-config libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libwayland-dev
```

Cross build for Windows from Linux (needs `mingw-w64`):

```
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

Tests: `cargo test`. See [CONTRIBUTING.md](CONTRIBUTING.md).

## Label rules, and who is responsible

The program's rules follow what EU and Slovenian sources said on 23 December 2026 about honey
labels: the name of the food, net quantity, best before date, lot (required when the best
before date has no day), name and address of the producer or packer, and country of origin (for blends, every country with its percentage).
It checks for missing data and explains the rules on the screen "Kaj mora biti na nalepki".

**This is a help, not legal advice.** The program does not check everything, and rules change.
The producer is responsible for every label. Check the current rules with the competent
authority or your beekeepers' association before you sell.

## Status: what is not yet verified

Automated tests run against generated files and stand-ins for the printer. Not yet verified:

- Printing on real paper, including alignment on real label sheets
- Running on Windows: during development the program was only cross compiled and checked by the compiler
- Updating: tested against a stand-in for GitHub and on Linux; replacing the running program on Windows, what
  SmartScreen or an antivirus program says about it, and an update from a real release were not tried
- macOS (not built or tried)
- Reading printed EAN and QR codes with a scanner
- Paper sizes other than A4
- File open and save dialogs
- The print shop files have not been tried by a print shop or on a cutting machine
- Import: drawings from Illustrator and PDF files vary a lot; tested with synthetic files and a few
  one page Illustrator files. Check every imported design before printing
- Fonts from other makers than the built-in ones
- Jar labels: the outline was measured from pictures (+/- 0.5 mm) and never compared with a real label or jar
- Pre-printed sheets: the positions come from the public web tool of the association and the label outline is an
  estimate. They were never compared with a real sheet
- Liqueur, mead, spirit and pollen: only basic checks, their labelling rules were not researched
- Sheet dimensions: most come from a reseller's data about compatible sheets (tolerance
  +/- 1 mm), not from the manufacturer. Always print a test page first.

## Privacy and usage numbers

The program collects no data: no tracker, no identifier, no usage reports. On its own it makes one kind of request:
at most once a day it asks GitHub for the newest release (this can be switched off). GitHub then sees the IP address
and the program version. It downloads a new version from GitHub only after a click.
The Microsoft Store version makes no request. The [privacy statement](docs/zasebnost.html) says the same.

The only usage numbers are the download counts that GitHub keeps for the files of every release.
`bash scripts/stevilo-uporabnikov.sh` (needs [`gh`](https://cli.github.com)) prints them, with an estimate of how
many installations picked up each update. They count downloads, not people.

## Publishing (maintainer)

- Release: **Actions - Release - Run workflow**, enter a version such as `v1.0.0`.
  Nothing is built on push or pull request.
- Microsoft Store: set the repository variables `STORE_IDENTITY_NAME`, `STORE_PUBLISHER` and
  `STORE_PUBLISHER_DISPLAY` (Partner Center, Product identity). The release then also builds the artifact
  `medene-nalepke-<version>.msix`; upload it in Partner Center. See
  [docs/specs/microsoft-store.md](docs/specs/microsoft-store.md).
- The version input must equal `v` plus the version in `Cargo.toml` (also in `Cargo.lock`), otherwise the
  release stops. Raise it in a pull request first. Use plain `v1.2.3`: anything else is never offered as an update.
- Releases are signed (Ed25519 over `SHA256SUMS.txt`, whose first line names the version). Once, before the first
  signed release: make a key with
  `openssl genpkey -algorithm ed25519 -out key.pem` outside the repository, write the output of
  `openssl pkey -in key.pem -pubout` into `src/update/javni-kljuc.txt` in place of `NI KLJUCA` and commit it, and store
  `key.pem` as the repository secret `RELEASE_SIGNING_KEY`. Without the secret or the public key the workflow stops.
- Keep a copy of the private key in a safe place. Programs that are already installed accept only this key: if it is
  lost, they need one manual download; if it leaks, make a new pair and ask users to download by hand.
- A program built without a public key only shows that a new version exists; it never installs one.
- Check a release by hand: `openssl pkeyutl -verify -rawin -pubin -inkey src/update/javni-kljuc.txt -sigfile SHA256SUMS.txt.sig -in SHA256SUMS.txt`,
  then `sha256sum -c SHA256SUMS.txt`.
- Website: **Settings - Pages - Deploy from a branch - `main` / `/docs`**.

## Licence

From version 1.0.5 on the program is source available under its own licence,
[Licenca Medene nalepke 1.0](LICENSE) (Slovenian, with an English translation). In short; the licence text applies:

- **Free** to use, copy, modify and share for small beekeepers and private users, also for labels on honey you sell.
- **Ask first** if you have more than 40 bee hives in use, or use the program in a company or another business:
  [open an issue](https://github.com/mstumberger/medene-nalepke/issues). Issues are public, so leave personal data out.
- **Not allowed** without written permission: selling the program or a fork, putting it into a paid product or
  service, and passing on a modified version without its complete source code under the same licence.

Versions 1.0.0 to 1.0.4 were published under [GPL-3.0-or-later](LICENSE-GPL-3.0.txt) and stay under it.

The program carries 319 font families, sorted in the font picker into groups: serif, sans serif,
condensed, display, script, handwritten, vintage and rounded. All of them have the Slovenian
letters. They are under the SIL Open Font License 1.1, except Just Another Hand, Luckiest Guy,
Redressed, Roboto Slab, Smokum, Special Elite, Syncopate, Ultra, Yellowtail (Apache License 2.0) and
Ubuntu, Ubuntu Condensed (Ubuntu Font Licence 1.0). Each family has its own `LICENSE` file in
[`fonts/`](fonts), and [`fonts/seznam-pisav/LICENSE`](fonts/seznam-pisav/LICENSE) lists the added
fonts with version, source address and SHA-256. The added files are unchanged copies from [Google
Fonts](https://github.com/google/fonts); those ending in `.gz` are only compressed. Releases carry
the licences as `licence-pisav.zip`; keep them with the program when you pass it on.

The built-in clip art comes from [Openclipart](https://openclipart.org/share) and is released under
[CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) (public domain dedication). The source
and author of every file are listed in [`assets/slike/LICENCES.md`](assets/slike/LICENCES.md).

## Slovensko

**Medene nalepke** so program za oblikovanje in tiskanje nalepk za kozarce medu. Izbereš
dizajn, vpišeš vrsto medu, količino, rok in lot ter natisneš na pole nalepk. Program je ena
sama datoteka, ne potrebuje namestitve in ne interneta. Uvoziti zna risbe SVG, AI in PDF ter
pripraviti datoteke za tiskarno. Besedilo zna dotisniti tudi na že
potiskane pole, kot so pole ČZS (mere na pravih polah še niso preverjene).

En lot pomeni eno točenje ali eno polnjenje iz iste posode. Program ga ne spreminja sam: ostane
tak, kot si ga vpisal, dokler ga ne zamenjaš. Nov lot začneš z gumbom »Nov lot...«, kjer so tudi
zadnji loti.

- [Prenesi zadnjo različico](https://github.com/mstumberger/medene-nalepke/releases/latest)
- [Navodila za uporabo s slikami](docs/NAVODILA.md)

Za male čebelarje je program brezplačen, tudi če svoj med prodajajo. Kdor ima več kot 40 panjev, ga uporablja
v podjetju ali bi ga rad prodajal, prej [vpraša avtorja](https://github.com/mstumberger/medene-nalepke/issues).
Izvorna koda je prosto dostopna, pogoji so v [licenci](LICENSE). Program o tebi ne zbira podatkov.

Program pomaga pri obveznih podatkih na nalepki, za pravilnost nalepke pa odgovarja
pridelovalec oziroma polnilec.
