//! Različica za Microsoft Store (cargo feature `store`): posodablja jo trgovina, program teče v paketu.
//! Poti se računajo v čistih funkcijah; sistem vpraša samo `package_family_name`.
use std::path::{Path, PathBuf};

/// Ali je to različica za Microsoft Store.
pub const STORE: bool = cfg!(feature = "store");

/// V oknu »O programu« namesto nastavitev posodabljanja.
pub const UPDATES_NOTE: &str = "Posodobitve prinaša Microsoft Store.";

/// Kam Windows v paketu preusmeri nove datoteke iz mape pod `%APPDATA%`. `None`: `dir` ni pod njo.
pub fn redirected(dir: &Path, appdata: &Path, local_appdata: &Path, family: &str) -> Option<PathBuf> {
    let rest = dir.strip_prefix(appdata).ok()?;
    Some(local_appdata.join("Packages").join(family).join("LocalCache").join("Roaming").join(rest))
}

/// Mapa, ki jo sme pokazati Raziskovalec (teče zunaj paketa in preusmeritve ne vidi): preusmerjena,
/// če obstaja, sicer `dir`.
pub fn shown_dir(
    dir: &Path,
    appdata: Option<&Path>,
    local_appdata: Option<&Path>,
    family: Option<&str>,
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    let private = match (appdata, local_appdata, family) {
        (Some(appdata), Some(local), Some(family)) => redirected(dir, appdata, local, family),
        _ => None,
    };
    private.filter(|p| exists(p)).unwrap_or_else(|| dir.to_path_buf())
}

/// Mapa, ki naj jo odpre Raziskovalec. Zunaj različice za trgovino je to vedno `dir`.
pub fn folder_to_open(dir: &Path) -> PathBuf {
    if !STORE {
        return dir.to_path_buf();
    }
    let (appdata, local) = (folder_from_env("APPDATA"), folder_from_env("LOCALAPPDATA"));
    shown_dir(dir, appdata.as_deref(), local.as_deref(), package_family_name().as_deref(), Path::is_dir)
}

/// Mapa s podatki, če sistem ne pove domače mape. V paketu delovna mapa ni mapa programa in vanjo
/// praviloma ni mogoče pisati, zato tam `%LOCALAPPDATA%`.
pub fn fallback_dir(store: bool, local_appdata: Option<PathBuf>) -> PathBuf {
    match local_appdata {
        Some(local) if store => local.join("medene-nalepke"),
        // brez domače mape (zelo redko): mapa ob programu
        _ => PathBuf::from("medene-nalepke-nastavitve"),
    }
}

/// Mapa iz spremenljivke okolja; prazna ne velja.
pub fn folder_from_env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Ime družine paketa, v katerem program teče; `None` zunaj paketa.
#[cfg(windows)]
fn package_family_name() -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName;
    // ime družine ima največ 64 znakov in končno ničlo
    let mut buffer = [0u16; 128];
    let mut length = buffer.len() as u32;
    // SAFETY: `length` pove velikost medpomnilnika, ki živi ves čas klica
    let result = unsafe { GetCurrentPackageFamilyName(&mut length, PWSTR(buffer.as_mut_ptr())) };
    if result != ERROR_SUCCESS {
        return None;
    }
    let end = buffer.iter().position(|&c| c == 0)?;
    String::from_utf16(&buffer[..end]).ok().filter(|name| !name.is_empty())
}

#[cfg(not(windows))]
fn package_family_name() -> Option<String> {
    None
}
