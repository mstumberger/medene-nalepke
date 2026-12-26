//! Nastavitve tiskalnika CUPS: branje izpisa, argumenti za `lp` in shranjevanje. Pravi tiskalnik ostane
//! pri miru. Vsi izpisi `lpoptions -l` tukaj so sestavljeni po dokumentaciji, niso posneti.
use medene_nalepke::config::{Config, PrinterSettings};
use medene_nalepke::print::options::{accepted, offered, parse, split, value_label, PrinterOption, Role};
use std::collections::BTreeMap;

/// laserski tiskalnik (iz dokumentacije, ni posnet)
const LASER: &str = "\
PageSize/Media Size: *A4 Letter Legal Custom.WIDTHxHEIGHT
InputSlot/Paper Source: *Auto Tray1 Manual
MediaType/Media Type: *Plain Labels Cardstock
Resolution/Resolution: *600dpi 1200dpi
Duplex/2-Sided Printing: *None DuplexNoTumble DuplexTumble
Collate/Collate: True *False
TonerSave/Toner Save: True *False
";

/// brizgalni tiskalnik, izbire kot pari ključ/ime (iz dokumentacije, ni posnet)
const INKJET: &str = "\
PageSize/Media Size: *A4 A4.Borderless
MediaType/Media Type: *Plain/PlainPaper PhotoGlossy/Photo:Glossy
ColorModel/Color Mode: Gray/Grayscale *RGB/Color
cupsPrintQuality/Quality: Draft *Normal High
StpShrinkOutput/Shrink Page: *Shrink Crop Expand
StpFullBleed/Borderless: True *False
StpColorCorrection/Barvna poprava: svetlosti: *Default Accurate
";

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn keys(options: &[PrinterOption]) -> Vec<&str> {
    options.iter().map(|o| o.key.as_str()).collect()
}

fn roles(options: &[PrinterOption]) -> Vec<(Role, &str)> {
    split(options).0.into_iter().map(|(r, o)| (r, o.key.as_str())).collect()
}

#[test]
fn laser_output_is_read_and_page_options_are_not_offered() {
    let all = parse(LASER);
    assert_eq!(all.len(), 7);
    assert_eq!(all[0].choices, ["A4", "Letter", "Legal"], "vzorec Custom ni izbira");
    assert_eq!((all[1].label.as_str(), all[1].default.as_deref()), ("Paper Source", Some("Auto")));
    let offered = offered(all);
    assert_eq!(keys(&offered), ["InputSlot", "MediaType", "Resolution", "TonerSave"]);
    assert_eq!(roles(&offered), [(Role::Media, "MediaType"), (Role::Source, "InputSlot"), (Role::Quality, "Resolution")]);
    assert_eq!(split(&offered).1.iter().map(|o| o.key.as_str()).collect::<Vec<_>>(), ["TonerSave"]);
}

#[test]
fn inkjet_output_with_pairs_and_colons() {
    let offered = offered(parse(INKJET));
    assert_eq!(keys(&offered), ["MediaType", "ColorModel", "cupsPrintQuality", "StpFullBleed", "StpColorCorrection"]);
    assert_eq!(offered[1].choices, ["Gray", "RGB"]);
    assert_eq!(offered[1].default.as_deref(), Some("RGB"));
    assert_eq!(offered[4].label, "Barvna poprava: svetlosti");
    assert_eq!(
        roles(&offered),
        [(Role::Media, "MediaType"), (Role::Quality, "cupsPrintQuality"), (Role::Color, "ColorModel"), (Role::Borderless, "StpFullBleed")]
    );
    assert_eq!((value_label("Gray"), value_label("Labels"), value_label("Xy9")), ("sivine".into(), "nalepke".into(), "Xy9".into()));
}

#[test]
fn every_page_changing_option_is_blocked() {
    let out: String = [
        "PageSize", "PageRegion", "media", "media-size", "media-col", "print-scaling", "scaling", "fit-to-page", "fitplot",
        "number-up", "number-up-layout", "orientation-requested", "landscape", "mirror", "MirrorPrint", "Duplex", "sides",
        "StpiShrinkOutput", "Booklet", "copies", "print-quality",
    ]
    .iter()
    .map(|k| format!("{k}/x: *a b\n"))
    .collect();
    assert_eq!(keys(&offered(parse(&out))), Vec::<&str>::new());
    assert_eq!(keys(&offered(parse("StpGrayscale/Gray: *a b\n"))), ["StpGrayscale"]);
}

#[test]
fn empty_and_garbage_output_gives_nothing() {
    for out in [
        "",
        "\n\n",
        "lpoptions: Unknown printer or class.\n",
        "lpoptions: Datoteke PPD ni mogoče dobiti: napaka\n",
        "Ni nastavitev",
        "<html><body>500: error</body></html>\n",
        "-o/x: *a b\n",
        "A B/x: *a b\n",
    ] {
        assert!(offered(parse(out)).is_empty(), "{out:?}");
    }
    // ena sama izbira ni nastavitev
    assert!(offered(parse("MediaType/Media Type: *Plain\n")).is_empty());
}

#[test]
fn hostile_keys_and_values_are_never_offered_or_accepted() {
    let out = "MediaType/Media Type: *Plain -o a;b raw=1 x,y $(id) Labels\n-oraw/x: *a b\nKey=1/x: *a b\n";
    let offered = offered(parse(out));
    assert_eq!(keys(&offered), ["MediaType"]);
    assert_eq!(offered[0].choices, ["Plain", "Labels"]);
    for bad in ["-o", "a b", "a;b", "a\nb", "raw=1", ""] {
        assert!(accepted(&offered, &map(&[("MediaType", bad)])).is_empty(), "{bad:?}");
        assert!(accepted(&offered, &map(&[(bad, "Plain")])).is_empty(), "{bad:?}");
    }
    let long = "a".repeat(200);
    assert_eq!(parse(&format!("K/x: *{long} b\n"))[0].choices, ["b"]);
}

#[test]
fn stale_and_blocked_saved_options_are_dropped() {
    let offered = offered(parse(LASER));
    let saved = map(&[("MediaType", "Labels"), ("InputSlot", "Tray9"), ("StpQuality", "High"), ("Duplex", "DuplexTumble")]);
    assert_eq!(accepted(&offered, &saved), [("MediaType".to_string(), "Labels".to_string())]);

    let mut cfg = Config::default();
    cfg.printers.insert("P".into(), PrinterSettings { options: saved, ..Default::default() });
    cfg.drop_stale_options("P", &offered);
    assert_eq!(cfg.printers["P"].options, map(&[("MediaType", "Labels")]));
}

#[test]
fn saved_options_survive_and_defaults_are_not_written() {
    // datoteka prejšnje različice nima ključa `options`
    let old = "printer = \"P\"\n[printers.P]\ntested = true\ndevmode = \"\"\n[printers.P.calibration]\n";
    let cfg: Config = toml::from_str(old).unwrap();
    assert!(cfg.printers["P"].tested && cfg.printers["P"].options.is_empty());
    assert!(!toml::to_string(&cfg).unwrap().contains("options"));

    let mut cfg = cfg;
    cfg.set_printer_option("P", "MediaType", Some("Labels".into()));
    let back: Config = toml::from_str(&toml::to_string(&cfg).unwrap()).unwrap();
    assert_eq!(back.printer_option("P", "MediaType").as_deref(), Some("Labels"));
    cfg.set_printer_option("P", "MediaType", None);
    assert!(!toml::to_string(&cfg).unwrap().contains("options"));
    // »privzeto« za neznan tiskalnik ne naredi vnosa
    cfg.set_printer_option("Q", "MediaType", None);
    assert!(!cfg.printers.contains_key("Q"));
}

#[cfg(not(windows))]
mod lp {
    use medene_nalepke::print::cups::{lp_args, with_options};

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn chosen_options_become_separate_arguments() {
        let base = lp_args("P", "t", 1, "f.pdf");
        assert_eq!(with_options(base.clone(), &[]), base, "privzetega ne pošljemo");
        let a = with_options(base.clone(), &pairs(&[("MediaType", "Labels"), ("InputSlot", "Manual")]));
        assert_eq!(a.len(), base.len() + 4);
        assert_eq!(a[a.len() - 6..], ["-o", "MediaType=Labels", "-o", "InputSlot=Manual", "--", "f.pdf"]);
        assert!(a.contains(&"print-quality=5".to_string()));
    }

    #[test]
    fn chosen_quality_replaces_the_programs_own() {
        let a = with_options(lp_args("P", "t", 1, "f.pdf"), &pairs(&[("cupsPrintQuality", "Draft")]));
        assert!(!a.contains(&"print-quality=5".to_string()));
        assert_eq!(a.iter().filter(|x| *x == "-o").count(), 4);
        assert!(a.contains(&"cupsPrintQuality=Draft".to_string()) && a.contains(&"media=A4".to_string()));
    }

    #[test]
    fn hostile_or_page_changing_pairs_are_never_passed() {
        let base = lp_args("P", "t", 1, "f.pdf");
        let bad = pairs(&[
            ("-o", "x"),
            ("a b", "x"),
            ("Key", "-o"),
            ("Key", "a b"),
            ("Key", "a;b"),
            ("Key", "a\nsides=two-sided"),
            ("Key", ""),
            ("media", "Letter"),
            ("number-up", "4"),
        ]);
        assert_eq!(with_options(base.clone(), &bad), base);
    }
}

/// Edini test, ki požene `print()`: lažni `lpoptions` in `lp`, okolje procesa je njegovo.
#[cfg(target_os = "linux")]
#[test]
fn chosen_options_arrive_at_the_fake_lp() {
    use medene_nalepke::print::{print, printer_options, PrintJob};
    let log = std::env::temp_dir().join(format!("medene-lp-{}.log", std::process::id()));
    let _ = std::fs::remove_file(&log);
    std::env::set_var("PATH", concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fake-cups"));
    std::env::set_var("MEDENE_LP_LOG", &log);

    assert_eq!(keys(&printer_options("Lazni")), ["MediaType", "InputSlot", "cupsPrintQuality", "ColorModel", "OutputBin"]);
    assert!(printer_options("-oraw").is_empty());

    let pages = [r#"<svg xmlns="http://www.w3.org/2000/svg" width="210mm" height="297mm" viewBox="0 0 210 297"/>"#.to_string()];
    let saved = map(&[("MediaType", "Labels"), ("InputSlot", "Gone"), ("Duplex", "DuplexNoTumble"), ("ColorModel", "Gray")]);
    let job = PrintJob { printer: "Lazni", title: "t", pages: &pages, paper: (210.0, 297.0), copies: 1, devmode: None, options: &saved };
    let printed = print(&job);
    let args: Vec<String> = std::fs::read_to_string(&log).unwrap_or_default().lines().map(String::from).collect();
    let _ = std::fs::remove_file(&log);
    printed.unwrap();
    let sent: Vec<&str> = args.windows(2).filter(|w| w[0] == "-o").map(|w| w[1].as_str()).collect();
    assert_eq!(
        sent,
        ["media=A4", "print-quality=5", "fit-to-page=false", "print-scaling=none", "ColorModel=Gray", "MediaType=Labels"]
    );
}
