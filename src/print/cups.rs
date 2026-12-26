//! Linux in macOS: CUPS prek ukazov `lpstat` in `lp`.
use super::options::{self, safe_token};
use super::{is_a4_size, media_name, unsupported_paper, PrintJob, NEDOSEGLJIV};
use crate::output;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Imena iz `lpstat -e`: eno na vrstico.
pub fn parse_lpstat_e(out: &str) -> Vec<String> {
    out.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect()
}

/// Ime iz `lpstat -d`, npr. »system default destination: HP«. Izpis je lahko preveden, zato
/// velja le dvopičje (tudi široko, U+FF1A); vrstica brez njega pomeni, da privzetega ni.
pub fn parse_lpstat_d(out: &str) -> Option<String> {
    out.lines().find_map(|l| {
        let (_, ime) = l.split_once([':', '\u{FF1A}'])?;
        ime.split_whitespace().last().map(str::to_string)
    })
}

/// VARNOST: imenu tiskalnika ne zaupamo; ne sme postati stikalo ukaza `lp`.
pub fn check_printer(name: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("Tiskalnik ni izbran. Izberi ga na seznamu.".into());
    }
    if name.starts_with('-') || name.chars().any(char::is_control) {
        return Err("Ime tiskalnika ni veljavno. Izberi tiskalnik na seznamu.".into());
    }
    Ok(())
}

/// Argumenti za `lp`. VARNOST: vsak je ločen (brez lupine), datoteka je zadnja, za `--`.
pub fn lp_args(printer: &str, title: &str, copies: u32, file: &str) -> Vec<String> {
    lp_args_media(printer, title, copies, "A4", file)
}

/// Kot `lp_args`, z velikostjo papirja (`media_name`).
pub fn lp_args_media(printer: &str, title: &str, copies: u32, media: &str, file: &str) -> Vec<String> {
    // kontrolni znaki (tudi NUL, ki ga sistem zavrne) v naslovu nimajo pomena
    let title: String = title.chars().filter(|c| !c.is_control()).collect();
    let copies = copies.to_string();
    let media = format!("media={media}");
    [
        "-d", printer, "-n", &copies, "-t", &title,
        "-o", &media,
        "-o", "print-quality=5",
        "-o", "fit-to-page=false",
        "-o", "print-scaling=none",
        "--", file,
    ]
    .map(str::to_string)
    .to_vec()
}

/// Vsi argumenti za opravilo; pri več straneh in kompletih se zloži komplet za kompletom.
pub fn job_args(job: &PrintJob, file: &str) -> Vec<String> {
    let mut args = lp_args_media(job.printer, job.title, job.copies, &media_name(job.paper), file);
    if job.pages.len() > 1 && job.copies > 1 {
        let at = args.len() - 2;
        args.splice(at..at, ["-o".to_string(), "collate=true".to_string()]);
    }
    args
}

/// Doda izbrane nastavitve kot `-o ključ=vrednost` pred `--`. VARNOST: kar ni varen ključ in vrednost
/// (ali bi spremenilo velikost ali postavitev), se ne pošlje. Ob izbrani kakovosti odpade naša.
pub fn with_options(mut args: Vec<String>, chosen: &[(String, String)]) -> Vec<String> {
    let chosen: Vec<&(String, String)> =
        chosen.iter().filter(|(k, v)| safe_token(k) && safe_token(v) && !options::blocked(k)).collect();
    if chosen.iter().any(|(k, _)| options::sets_quality(k)) {
        if let Some(at) = args.iter().position(|a| a == "print-quality=5") {
            args.drain(at - 1..=at);
        }
    }
    let at = args.iter().position(|a| a == "--").unwrap_or(args.len());
    args.splice(at..at, chosen.iter().flat_map(|(k, v)| ["-o".to_string(), format!("{k}={v}")]));
    args
}

/// Iz izpisa `lpoptions -p <tiskalnik> -l`: ali tiskalnik sprejme velikost. `None`, če tega ne pove.
pub fn paper_supported(lpoptions: &str, paper: (f64, f64)) -> Option<bool> {
    let line = lpoptions.lines().find(|l| l.starts_with("PageSize/") || l.starts_with("PageSize:"))?;
    let sizes: Vec<&str> = line.split_once(": ")?.1.split_whitespace().map(|s| s.trim_start_matches('*')).collect();
    if is_a4_size(paper) || sizes.iter().any(|s| s.starts_with("Custom.")) {
        return Some(true);
    }
    let named = [("A5", 148.0, 210.0), ("A6", 105.0, 148.0), ("Letter", 215.9, 279.4)];
    let (w, h) = paper;
    Some(named.iter().any(|&(name, nw, nh)| (w - nw).abs() <= 0.5 && (h - nh).abs() <= 0.5 && sizes.contains(&name)))
}

/// Začasna datoteka, ki se izbriše sama, tudi ob napaki.
pub struct TempPdf(PathBuf);

impl TempPdf {
    pub fn new(data: &[u8]) -> Result<Self, String> {
        static STEVEC: AtomicU32 = AtomicU32::new(0);
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let n = STEVEC.fetch_add(1, Ordering::Relaxed);
        let pot = std::env::temp_dir().join(format!("medene-nalepke-{}-{nanos}-{n}.pdf", std::process::id()));
        let napaka = |e: std::io::Error| format!("Začasne datoteke za tisk ni mogoče zapisati. Preveri prostor na disku. ({e})");
        let mut opt = OpenOptions::new();
        // VARNOST: create_new ne sledi podtaknjeni povezavi in ne prepiše obstoječe datoteke
        opt.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opt, 0o600);
        let mut f = opt.open(&pot).map_err(napaka)?;
        let tmp = TempPdf(pot);
        f.write_all(data).map_err(napaka)?;
        Ok(tmp)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempPdf {
    fn drop(&mut self) {
        // brisanje je po najboljših močeh: v Drop napake ni komu vrniti
        let _ = fs::remove_file(&self.0);
    }
}

fn run(program: &str, args: &[String]) -> Result<Output, String> {
    Command::new(program).args(args).stdin(Stdio::null()).output().map_err(|e| match e.kind() {
        ErrorKind::NotFound => format!("Sistem za tiskanje (CUPS) ni nameščen: manjka program »{program}«. Lahko shraniš PDF."),
        _ => format!("Programa za tiskanje »{program}« ni mogoče zagnati. ({e})"),
    })
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).trim().to_string()
}

pub fn list_printers() -> Result<Vec<String>, String> {
    let out = run("lpstat", &["-e".to_string()])?;
    if !out.status.success() {
        return Err(format!("Seznama tiskalnikov ni mogoče prebrati. Preveri, ali storitev za tiskanje (CUPS) teče. ({})", stderr(&out)));
    }
    Ok(parse_lpstat_e(&String::from_utf8_lossy(&out.stdout)))
}

pub fn default_printer() -> Option<String> {
    let out = run("lpstat", &["-d".to_string()]).ok()?;
    parse_lpstat_d(&String::from_utf8_lossy(&out.stdout))
}

/// Izpis `lpoptions -p <tiskalnik> -l`; prazen, če ga ni mogoče dobiti. Ničesar ne spreminja.
pub fn read_options(printer: &str) -> String {
    if check_printer(printer).is_err() {
        return String::new();
    }
    run("lpoptions", &["-p".to_string(), printer.to_string(), "-l".to_string()])
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

pub fn print(job: &PrintJob) -> Result<(), String> {
    check_printer(job.printer)?;
    // izpis se prebere znova: velja, kar tiskalnik ponuja zdaj
    let listed = if is_a4_size(job.paper) && job.options.is_empty() { String::new() } else { read_options(job.printer) };
    // če `lpoptions` ne dela ali velikosti ne pove, odloči CUPS
    if !is_a4_size(job.paper) && paper_supported(&listed, job.paper) == Some(false) {
        return Err(unsupported_paper(job.paper));
    }
    let chosen = options::accepted(&options::offered(options::parse(&listed)), job.options);
    let tmp = TempPdf::new(&output::pdf_pages(job.pages)?)?;
    let pot = tmp.path().to_str().ok_or("Pot do začasne mape ni veljavna.")?;
    // `lp` se vrne, ko je datoteka že prepisana v čakalno vrsto, zato jo smemo nato izbrisati
    let out = run("lp", &with_options(job_args(job, pot), &chosen))?;
    if !out.status.success() {
        return Err(format!("{NEDOSEGLJIV} ({})", stderr(&out)));
    }
    Ok(())
}

pub fn printer_properties(_printer: &str, _current: Option<&[u8]>) -> Result<Option<Vec<u8>>, String> {
    Err("Okno z nastavitvami tiskalnika je na voljo samo v sistemu Windows. Tukaj nastavi tiskalnik v nastavitvah sistema.".into())
}
