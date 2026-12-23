//! Testi tiskanja. Nikoli ne kličejo `print()`, `lp` ali `lpstat`: pravi tiskalnik ostane pri miru.
use medene_nalepke::print::{band_rects, bgr_row, dest_px, devmode_len_ok, paper_is_a4};

#[cfg(not(windows))]
mod cups {
    use medene_nalepke::print::cups::{check_printer, lp_args, parse_lpstat_d, parse_lpstat_e, TempPdf};
    use medene_nalepke::print::{print, printer_properties, PrintJob, HAS_DRIVER_DIALOG};

    #[test]
    fn seznam_tiskalnikov() {
        assert_eq!(parse_lpstat_e("HP_LaserJet_Pro_M404\nEpson_ET-8550_Series\n\n"), ["HP_LaserJet_Pro_M404", "Epson_ET-8550_Series"]);
        assert!(parse_lpstat_e("").is_empty());
        assert!(parse_lpstat_e("\n").is_empty());
    }

    #[test]
    fn privzeti_tiskalnik() {
        let d = |s: &str| parse_lpstat_d(s);
        assert_eq!(d("system default destination: Epson_ET-8550_Series\n").as_deref(), Some("Epson_ET-8550_Series"));
        assert_eq!(d("Systemstandardziel: HP_LaserJet\n").as_deref(), Some("HP_LaserJet"));
        assert_eq!(d("destination système par défaut : HP_LaserJet\n").as_deref(), Some("HP_LaserJet"));
        assert_eq!(d("システムのデフォルトの宛先：HP_LaserJet\n").as_deref(), Some("HP_LaserJet"));
        assert_eq!(d("system default destination: HP:1\n").as_deref(), Some("HP:1"));
        assert_eq!(d("no system default destination\n"), None);
        assert_eq!(d("system default destination: \n"), None);
        assert_eq!(d(""), None);
    }

    #[test]
    fn argumenti_lp() {
        let a = lp_args("HP_LaserJet", "Medene nalepke", 3, "/tmp/x.pdf");
        assert_eq!(
            a,
            [
                "-d", "HP_LaserJet", "-n", "3", "-t", "Medene nalepke", "-o", "media=A4", "-o", "print-quality=5", "-o",
                "fit-to-page=false", "-o", "print-scaling=none", "--", "/tmp/x.pdf"
            ]
        );
        let vse = a.join(" ");
        assert!(!vse.contains("fit-to-page=true"));
        assert!(!vse.contains("scaling=100"));
    }

    #[test]
    fn sovrazen_naslov_ostane_en_argument() {
        let zlo = "x; rm -rf ~";
        let a = lp_args("HP", zlo, 1, "/tmp/x.pdf");
        assert_eq!(a.len(), 16);
        assert_eq!(a[5], zlo);
        assert_eq!(a.iter().filter(|x| x.contains("rm")).count(), 1);
        // NUL in nova vrstica se izločita, število argumentov ostane enako
        let b = lp_args("HP", "a\0b\n-o c", 1, "/tmp/x.pdf");
        assert_eq!((b.len(), b[5].as_str()), (16, "ab-o c"));
    }

    #[test]
    fn neveljavna_imena_tiskalnika() {
        for ime in ["", "  ", "-oraw", "HP\n-oraw", "HP\0"] {
            assert!(check_printer(ime).is_err(), "{ime:?}");
        }
        assert!(check_printer("Epson_ET-8550_Series").is_ok());
    }

    #[test]
    fn zacasna_datoteka_je_zasebna_in_se_izbrise() {
        let (a, b) = (TempPdf::new(b"%PDF-a").unwrap(), TempPdf::new(b"%PDF-b").unwrap());
        let (pa, pb) = (a.path().to_path_buf(), b.path().to_path_buf());
        assert_ne!(pa, pb);
        assert_eq!(std::fs::read(&pa).unwrap(), b"%PDF-a");
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&pa).unwrap().permissions()) & 0o777, 0o600);
        drop((a, b));
        assert!(!pa.exists() && !pb.exists());
    }

    #[test]
    fn brez_gonilnikovega_okna() {
        // tip podpisa print() se preveri ob prevajanju, funkcija se NE kliče
        let _: fn(&PrintJob) -> Result<(), String> = print;
        assert!(!HAS_DRIVER_DIALOG);
        assert!(printer_properties("HP", None).unwrap_err().contains("Windows"));
    }
}

#[test]
fn polozaj_od_fizicnega_roba() {
    assert_eq!(dest_px(0.0, 600, 0), 0);
    assert_eq!(dest_px(0.0, 300, 71), -71);
    assert_eq!(dest_px(25.4, 600, 100), 500);
    assert_eq!(dest_px(210.0, 600, 0), 4961);
    assert_eq!(dest_px(297.0, 600, 0), 7016);
    assert_eq!(dest_px(297.0, 300, 71), 3508 - 71);
    assert_eq!(dest_px(297.0, 1200, 142), 14031 - 142);
}

#[test]
fn pasovi_se_natanko_stikajo() {
    for (dpi, odmik) in [(600, 0), (300, 71), (1200, 142)] {
        let pasovi = band_rects(7016, 256, dpi, odmik);
        let (mut src, mut dst) = (0, dest_px(0.0, dpi, odmik));
        for (sy, sh, dy, dh) in pasovi {
            assert_eq!((sy, dy), (src, dst), "dpi {dpi}");
            assert!((1..=256).contains(&sh) && dh > 0);
            src += sh;
            dst += dh;
        }
        assert_eq!(src, 7016);
        assert_eq!(dst, dest_px(297.0, dpi, odmik));
    }
    // pri 600 dpi se vsaka vrstica slike preslika v natanko eno vrstico naprave
    assert!(band_rects(7016, 256, 600, 0).iter().all(|&(sy, sh, dy, dh)| sy as i32 == dy && sh as i32 == dh));
}

#[test]
fn vrstica_bgr_je_poravnana_na_4_bajte() {
    for (sirina, dolzina) in [(1usize, 4usize), (2, 8), (3, 12), (4, 12), (4961, 14884)] {
        let rgba: Vec<u8> = (0..sirina).flat_map(|i| [i as u8, 100, 200, 255]).collect();
        let mut out = Vec::new();
        bgr_row(&rgba, &mut out);
        assert_eq!(out.len(), dolzina, "širina {sirina}");
        for i in 0..sirina {
            assert_eq!(out[i * 3..i * 3 + 3], [200, 100, i as u8]);
        }
        assert!(out[sirina * 3..].iter().all(|&b| b == 0));
        // druga vrstica se doda za prvo
        bgr_row(&rgba, &mut out);
        assert_eq!(out.len(), 2 * dolzina);
        assert_eq!(out[..dolzina], out[dolzina..]);
    }
}

#[test]
fn papir_mora_biti_a4() {
    assert!(paper_is_a4(4961, 7016, 600, 600));
    assert!(paper_is_a4(2551, 3579, 300, 300), "brez roba, 216 x 303 mm");
    assert!(!paper_is_a4(5100, 6600, 600, 600), "Letter");
    assert!(!paper_is_a4(7016, 4961, 600, 600), "ležeče");
    assert!(!paper_is_a4(0, 0, 0, 0));
}

fn devmode(dolzina: usize, dm_size: u16, extra: u16) -> Vec<u8> {
    let mut b = vec![0u8; dolzina];
    b[68..70].copy_from_slice(&dm_size.to_le_bytes());
    b[70..72].copy_from_slice(&extra.to_le_bytes());
    b
}

#[test]
fn devmode_mora_imeti_vse_bajte() {
    assert!(devmode_len_ok(&devmode(220, 220, 0)));
    assert!(devmode_len_ok(&devmode(1220, 220, 1000)));
    assert!(!devmode_len_ok(&[]));
    assert!(!devmode_len_ok(&[0; 71]));
    assert!(!devmode_len_ok(&devmode(219, 219, 0)), "prekratek");
    assert!(!devmode_len_ok(&devmode(1219, 220, 1000)), "odrezan");
    assert!(!devmode_len_ok(&devmode(220, 220, u16::MAX)), "laže o dodatku");
    assert!(!devmode_len_ok(&devmode(220, u16::MAX, u16::MAX)), "laže o velikosti");
    assert!(!devmode_len_ok(&devmode(220, 0, 0)), "ničelna velikost");
    assert!(!devmode_len_ok(&devmode(220, 183, 0)), "premajhen javni del");
    assert!(devmode_len_ok(&devmode(220, 188, 0)), "starejši gonilnik");
}
