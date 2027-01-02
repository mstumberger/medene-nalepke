//! Različica za Microsoft Store: brez posodabljanja in mape, kot jih vidi paket. Teče z `--features store`
//! in brez nje.
use medene_nalepke::app::engine_for_build;
use medene_nalepke::msstore::{fallback_dir, folder_to_open, redirected, shown_dir, STORE};
use medene_nalepke::update::net::{Net, Reply};
use medene_nalepke::update::{Engine, Version};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// Omrežje, ki ga preizkus ne sme nikoli uporabiti.
struct Forbidden;

impl Net for Forbidden {
    fn get(&self, url: &str, _: Duration) -> Result<Reply, ()> {
        panic!("zahteva po omrežju: {url}")
    }
}

fn engine() -> Engine {
    Engine {
        net: Box::new(Forbidden),
        key: None,
        current: Version::current().unwrap(),
        asset: "medene-nalepke.exe",
        exe: None,
        downloads: None,
        packages: None,
        loading: Mutex::default(),
    }
}

/// Brez posodabljanja program ne načrtuje nobenega preverjanja (`App::with_updates` se ne pokliče).
#[test]
fn only_the_build_outside_the_store_updates_itself() {
    assert_eq!(engine_for_build(Some(engine())).is_some(), !STORE);
    assert!(engine_for_build(None).is_none());
}

#[cfg(feature = "store")]
#[test]
fn store_build_has_no_real_engine() {
    assert!(Engine::real().is_none());
}

fn private(rest: &Path) -> PathBuf {
    Path::new("Local").join("Packages").join("Ime_abc").join("LocalCache").join("Roaming").join(rest)
}

#[test]
fn folder_under_appdata_has_a_redirected_twin() {
    let rest = Path::new("medene-nalepke").join("config");
    let dir = Path::new("Roaming").join(&rest);
    let found = redirected(&dir, Path::new("Roaming"), Path::new("Local"), "Ime_abc");
    assert_eq!(found, Some(private(&rest)));
    assert_eq!(redirected(Path::new("Dokumenti"), Path::new("Roaming"), Path::new("Local"), "Ime_abc"), None);
}

#[test]
fn redirected_folder_is_shown_only_when_it_exists() {
    let rest = Path::new("medene-nalepke").join("config");
    let dir = Path::new("Roaming").join(&rest);
    let (appdata, local) = (Some(Path::new("Roaming")), Some(Path::new("Local")));
    let twin = private(&rest);
    assert_eq!(shown_dir(&dir, appdata, local, Some("Ime_abc"), |p| p == twin), twin);
    assert_eq!(shown_dir(&dir, appdata, local, Some("Ime_abc"), |_| false), dir);
    // zunaj paketa ali brez spremenljivk okolja ostane navadna pot
    assert_eq!(shown_dir(&dir, appdata, local, None, |_| true), dir);
    assert_eq!(shown_dir(&dir, None, local, Some("Ime_abc"), |_| true), dir);
    assert_eq!(shown_dir(&dir, appdata, None, Some("Ime_abc"), |_| true), dir);
}

/// Na računalniku, kjer teče preizkus, program ni v paketu.
#[test]
fn outside_a_package_the_folder_stays() {
    let dir = std::env::temp_dir().join("medene-nalepke-mapa");
    assert_eq!(folder_to_open(&dir), dir);
}

#[test]
fn store_build_never_falls_back_to_the_working_directory() {
    let local = PathBuf::from("Local");
    assert_eq!(fallback_dir(true, Some(local.clone())), local.join("medene-nalepke"));
    assert_eq!(fallback_dir(false, Some(local)), PathBuf::from("medene-nalepke-nastavitve"));
    assert_eq!(fallback_dir(true, None), PathBuf::from("medene-nalepke-nastavitve"));
}
