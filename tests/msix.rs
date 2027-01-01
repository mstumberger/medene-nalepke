//! Datoteke paketa za Microsoft Store (`packaging/msix`). Skript za Windows tu ne teče: preverjena so
//! predloga, logotipi in to, da skript uporablja enako pravilo za različico.
use std::path::Path;

fn read(path: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap()
}

/// Vzorec iz `build-msix.ps1`; `package_version` je isto pravilo.
const SCRIPT_RULE: &str = r"'^[1-9][0-9]{0,4}\.[0-9]{1,5}\.[0-9]{1,5}$'";

/// `X.Y.Z` -> `X.Y.Z.0`; prva številka ne sme biti 0.
fn package_version(version: &str) -> Option<String> {
    let parts: Vec<&str> = version.split('.').collect();
    let number = |p: &&str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok();
    (parts.len() == 3 && parts.iter().all(number) && !parts[0].starts_with('0')).then(|| format!("{version}.0"))
}

#[test]
fn version_has_four_parts_and_no_leading_zero() {
    assert_eq!(package_version("1.0.5").as_deref(), Some("1.0.5.0"));
    assert_eq!(package_version("12.3.40").as_deref(), Some("12.3.40.0"));
    for bad in ["0.9.0", "01.0.0", "1.0", "1.0.0.0", "1.0.0-rc1", "v1.0.0", "1.0.65536"] {
        assert_eq!(package_version(bad), None, "{bad}");
    }
    assert!(package_version(env!("CARGO_PKG_VERSION")).is_some());
    let script = read("packaging/msix/build-msix.ps1");
    assert!(script.contains(SCRIPT_RULE) && script.contains("\"$Version.0\""));
}

#[test]
fn filled_manifest_is_complete() {
    let version = package_version(env!("CARGO_PKG_VERSION")).unwrap();
    let values = [
        ("@NAME@", "12345Vzorec.MedeneNalepke"),
        ("@PUBLISHER@", "CN=00000000-0000-0000-0000-000000000000"),
        ("@PUBLISHER_DISPLAY@", "Vzorec &amp; sinovi"),
        ("@VERSION@", version.as_str()),
    ];
    let script = read("packaging/msix/build-msix.ps1");
    let mut text = read("packaging/msix/AppxManifest.xml");
    for (place, value) in values {
        assert!(text.contains(place) && script.contains(place), "{place}");
        text = text.replace(place, value);
    }
    let left = text.split('@').count() - 1;
    assert_eq!(left, 0, "v predlogi je ostal znak @");

    let xml = roxmltree::Document::parse(&text).expect("manifest ni veljaven XML");
    let all = |name: &str| xml.descendants().filter(|n| n.tag_name().name() == name).collect::<Vec<_>>();
    let one = |name: &str| {
        let found = all(name);
        assert_eq!(found.len(), 1, "{name}");
        found[0]
    };
    let has = |name: &str, attribute: &str, value: &str| {
        let node = one(name);
        let found = node.attributes().find(|a| a.name() == attribute).map(|a| a.value());
        assert_eq!(found, Some(value), "{name} {attribute}");
    };
    let says = |parent: &str, name: &str, value: &str| {
        let node = one(parent).children().find(|n| n.tag_name().name() == name).unwrap_or_else(|| panic!("manjka {name}"));
        assert_eq!(node.text(), Some(value), "{name}");
    };
    has("Identity", "Name", "12345Vzorec.MedeneNalepke");
    has("Identity", "Publisher", "CN=00000000-0000-0000-0000-000000000000");
    has("Identity", "Version", &version);
    has("Identity", "ProcessorArchitecture", "x64");
    says("Properties", "DisplayName", "Medene nalepke");
    says("Properties", "PublisherDisplayName", "Vzorec & sinovi");
    says("Properties", "Logo", r"Assets\StoreLogo.png");
    has("Resource", "Language", "sl-SI");
    has("TargetDeviceFamily", "Name", "Windows.Desktop");
    has("TargetDeviceFamily", "MinVersion", "10.0.19041.0");
    assert!(one("TargetDeviceFamily").attribute("MaxVersionTested").is_some());
    has("Capability", "Name", "runFullTrust");
    assert!(one("Capability").tag_name().namespace().unwrap().ends_with("restrictedcapabilities"));
    has("Application", "Executable", "medene-nalepke.exe");
    has("Application", "RuntimeBehavior", "packagedClassicApp");
    has("Application", "TrustLevel", "mediumIL");
    assert!(one("Application").attribute("Id").is_some());
    has("VisualElements", "DisplayName", "Medene nalepke");
    has("VisualElements", "Square150x150Logo", r"Assets\Square150x150Logo.png");
    has("VisualElements", "Square44x44Logo", r"Assets\Square44x44Logo.png");
    assert!(one("VisualElements").attribute("Description").is_some());
    assert!(one("VisualElements").attribute("BackgroundColor").is_some());
}

#[test]
fn every_logo_has_its_size() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("packaging/msix/Assets");
    let mut expected: Vec<(String, u32)> = Vec::new();
    for (name, side) in [("Square44x44Logo", 44), ("Square150x150Logo", 150), ("StoreLogo", 50)] {
        expected.extend([1, 2, 4].map(|k| (format!("{name}.scale-{}.png", k * 100), side * k)));
    }
    for size in [16, 24, 32, 48, 256] {
        expected.extend(["", "_altform-unplated"].map(|form| (format!("Square44x44Logo.targetsize-{size}{form}.png"), size)));
    }
    for (name, size) in &expected {
        let image = tiny_skia::Pixmap::load_png(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!((image.width(), image.height()), (*size, *size), "{name}");
    }
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), expected.len());
}
