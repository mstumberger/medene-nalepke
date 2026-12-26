// v izdaji za Windows se ob oknu ne sme odpreti še konzola
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use medene_nalepke::{app, config::Store, data::safety, model::Fields, output, render, sheet, template, update};

use std::ffi::OsString;

/// Ukazna vrstica za preverjanje izrisa:
///   medene-nalepke izrisi <predloga> <izhod.svg|png|pdf> [--pola] [--rez]
///   medene-nalepke mesano <id pole> <izhod.svg|png|pdf> <predloga | -> ... [--robovi]   (- = prazno mesto)
///   medene-nalepke test <izhod.svg|png|pdf> [id pole]
/// <predloga> je oznaka vgrajene predloge ali pot do datoteke .toml (slike so v mapi ob njej
/// oziroma v mapi iz `--slike <mapa>`).
/// Brez argumentov se odpre okno. Okno sprejme še `--mapa <mapa z nastavitvami>` in, za preverjanje
/// videza, `--zaslon <nov | tisk | vodnik | cebelarji | pomoc | pravila | kopije | videz | o-programu | uredi:<oznaka dizajna> |
/// podatki:<oznaka dizajna>>`. Po posodobitvi se program zažene s stikalom `--po-posodobitvi`.
fn cli(args: &[String]) -> Result<(), String> {
    let mut args = args.to_vec();
    let mut images = None;
    if let Some(i) = args.iter().position(|a| a == "--slike") {
        let dir = args.get(i + 1).ok_or("Za --slike manjka mapa.")?;
        images = Some(std::path::PathBuf::from(dir));
        args.drain(i..i + 2);
    }
    // robovi vseh mest na strani (kot v predogledu)
    let guides = args.iter().any(|a| a == "--robovi");
    args.retain(|a| a != "--robovi");
    let first = args.first().cloned().unwrap_or_default();
    let load = |name: &str| -> Result<(template::Template, render::Options), String> {
        let mut options = render::Options { assets_dir: images.clone(), ..Default::default() };
        if name.ends_with(".toml") {
            let path = std::path::Path::new(name);
            if options.assets_dir.is_none() {
                options.assets_dir = path.parent().map(|p| p.to_path_buf());
            }
            let text = std::fs::read_to_string(path).map_err(|e| format!("{name}: {e}"))?;
            return Ok((template::Template::from_toml(&text)?, options));
        }
        let t = template::builtin(name).ok_or_else(|| {
            format!("Neznana predloga. Na voljo: {}", template::all_builtin().map(|b| b.0).collect::<Vec<_>>().join(", "))
        })?;
        Ok((t, options))
    };
    let report = |r: &render::Rendered| {
        for w in &r.warnings {
            eprintln!("  ! pomanjšano {:.3} (najmanj {:.2} mm): {}", w.scale, w.min_size, w.text);
        }
        for p in &r.problems {
            eprintln!("  ! {p}");
        }
    };
    let write = |path: &str, svg: &str| -> Result<(), String> {
        let data = if path.ends_with(".png") {
            output::png(svg, 600.0, false)?
        } else if path.ends_with(".pdf") {
            output::pdf(svg)?
        } else {
            svg.as_bytes().to_vec()
        };
        std::fs::write(path, data).map_err(|e| e.to_string())
    };
    let sheets = sheet::builtin_sheets();
    let find = |id: &str| sheets.iter().find(|s| s.id == id).ok_or_else(|| format!("Neznana pola {id}."));
    let sh = &sheets[0];
    match first.as_str() {
        "izrisi" if args.len() >= 3 => {
            let (t, options) = load(&args[1])?;
            let r = render::render(&t, &Fields::reference().values(), &options);
            report(&r);
            let svg = if args.iter().any(|a| a == "--pola") {
                sheet::sheet_svg(&t, &r, sh, &sh.default_calibration(), 0, usize::MAX, false)
            } else {
                r.svg(args.iter().any(|a| a == "--rez"))
            };
            write(&args[2], &svg)
        }
        "mesano" if args.len() >= 4 => {
            let sh = find(&args[1])?;
            let mut rendered: Vec<Option<(usize, render::Rendered)>> = Vec::new();
            for (i, name) in args[3..].iter().enumerate() {
                if name == "-" {
                    rendered.push(None);
                    continue;
                }
                let (t, mut options) = load(name)?;
                options.id_prefix = format!("n{i}_");
                let r = render::render(&t, &Fields::reference().values(), &options);
                report(&r);
                rendered.push(Some((i, r)));
            }
            let slots: Vec<Option<sheet::RenderedSlot>> =
                rendered.iter().map(|s| s.as_ref().map(|(key, rendered)| sheet::RenderedSlot { key: *key, rendered })).collect();
            write(&args[2], &sheet::compose_svg(&slots, sh, &sh.default_calibration(), guides))
        }
        "test" if args.len() >= 2 => {
            let sh = args.get(2).map_or(Ok(sh), |id| find(id))?;
            write(&args[1], &sheet::test_page_svg(sh, &sh.default_calibration()))
        }
        _ => Err("Uporaba: medene-nalepke [--mapa <mapa>] [--zaslon <nov | tisk | uredi:<dizajn>>] | izrisi <predloga> <izhod.svg|png|pdf> [--pola] [--rez] | mesano <pola> <izhod> <predloga | -> ... | test <izhod> [pola]".into()),
    }
}

/// Program z okensko podlago nima konzole; za ukazno vrstico se priključi na starševo.
#[cfg(windows)]
fn attach_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    // SAFETY: klic nima kazalcev; neuspeh (ni starševske konzole) je neškodljiv
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

/// Argumenti za okno.
#[derive(Default)]
struct WindowArgs {
    /// mapa z nastavitvami
    store: Option<Store>,
    /// začetni zaslon
    screen: Option<String>,
    /// s čim se program znova zažene po posodobitvi
    again: Vec<OsString>,
}

/// `None`, če gre za ukazno vrstico.
fn window_args(args: &[OsString]) -> Option<WindowArgs> {
    let args: Vec<OsString> = args.iter().filter(|a| *a != update::replace::FLAG).cloned().collect();
    let mut out = WindowArgs::default();
    for pair in args.chunks(2) {
        match pair {
            [flag, dir] if flag == "--mapa" => {
                out.store = Some(Store::new(dir));
                out.again = pair.to_vec();
            }
            [flag, name] if flag == "--zaslon" => out.screen = Some(name.to_string_lossy().into_owned()),
            _ => return None,
        }
    }
    Some(out)
}

/// Pokaže napako, zaradi katere se je okno zaprlo, in ponudi mapo z dnevnikom.
fn failure(dir: &std::path::Path, message: &str) {
    const FOLDER: &str = "Odpri mapo z dnevnikom";
    safety::log_error(dir, message);
    // brez namizja okna ni kam odpreti
    if cfg!(target_os = "linux") && std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return;
    }
    let answer = rfd::MessageDialog::new()
        .set_title("Medene nalepke")
        .set_level(rfd::MessageLevel::Error)
        .set_description(message)
        .set_buttons(rfd::MessageButtons::OkCancelCustom("Zapri".into(), FOLDER.into()))
        .show();
    let folder = matches!(&answer, rfd::MessageDialogResult::Custom(s) if s == FOLDER) || answer == rfd::MessageDialogResult::Cancel;
    if folder {
        if let Err(e) = safety::open_folder(dir) {
            eprintln!("{e}");
        }
    }
}

fn main() {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let result = match window_args(&args) {
        Some(WindowArgs { store, screen, again }) => {
            let store = store.unwrap_or_else(Store::open_default);
            let dir = store.dir().to_path_buf();
            safety::install_panic_log(dir.clone());
            let result = safety::guarded(|| app::run_at(store, screen, &again));
            if let Err(e) = &result {
                failure(&dir, e);
            }
            result
        }
        None => {
            #[cfg(windows)]
            attach_console();
            let args: Vec<String> = args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
            if let Err(e) = cli(&args) {
                eprintln!("{e}");
                std::process::exit(1);
            }
            return;
        }
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
