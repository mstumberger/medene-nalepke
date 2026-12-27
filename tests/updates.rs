//! Posodabljanje: različice, preverjanje izdaje, podpis, prenos in zamenjava datoteke.
//! Vse proti omrežju v pomnilniku in v začasnih mapah; ključi nastanejo ob zagonu preizkusa.
mod common;

use base64::Engine as _;
use common::Temp;
use ed25519_dalek::{Signer, SigningKey};
use medene_nalepke::config::{Config, UpdateSettings};
use medene_nalepke::update::check::{self, due, plain_notes, MAX_PROGRAM, SIGNATURE, SUMS};
use medene_nalepke::update::net::{https_host, Net, Reply};
use medene_nalepke::update::sign::{read_sums, PublicKey, KEY_FILE, NO_KEY};
use medene_nalepke::update::{replace, Engine, Fault, Installed, Offer, Version};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const LATEST: &str = "https://api.github.com/repos/mstumberger/medene-nalepke/releases/latest";
const FILES: &str = "https://github.com/mstumberger/medene-nalepke/releases/download";
const CDN: &str = "https://release-assets.githubusercontent.com/x";
const ASSET: &str = "medene-nalepke-linux-x86_64";
const PROGRAM: &[u8] = b"#!/bin/sh\nexit 0\n";
const NOW: Version = Version(1, 0, 2);

// ---------- omrežje v pomnilniku ----------

#[derive(Clone)]
struct Answer {
    status: u16,
    location: Option<String>,
    body: Vec<u8>,
    /// po toliko bajtih se povezava prekine
    breaks: Option<usize>,
}

#[derive(Clone, Default)]
struct Fake {
    answers: Arc<Mutex<HashMap<String, Answer>>>,
    asked: Arc<Mutex<Vec<String>>>,
    /// prebrani bajti zadnjega odgovora
    read: Arc<AtomicU64>,
}

struct Body {
    data: io::Cursor<Vec<u8>>,
    breaks: Option<usize>,
    /// koliko bajtov je program dejansko prebral
    read: Arc<AtomicU64>,
}

impl Read for Body {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let at = self.data.position() as usize;
        let limit = match self.breaks {
            Some(b) if at >= b => return Err(io::ErrorKind::ConnectionReset.into()),
            Some(b) => out.len().min(b - at),
            None => out.len(),
        };
        let n = self.data.read(&mut out[..limit])?;
        self.read.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

impl Net for Fake {
    fn get(&self, url: &str, _: Duration) -> Result<Reply, ()> {
        self.asked.lock().unwrap().push(url.to_string());
        let a = self.answers.lock().unwrap().get(url).cloned().ok_or(())?;
        let read = self.read.clone();
        read.store(0, Ordering::Relaxed);
        Ok(Reply { status: a.status, location: a.location, body: Box::new(Body { data: io::Cursor::new(a.body), breaks: a.breaks, read }) })
    }
}

impl Fake {
    fn put(&self, url: &str, body: &[u8]) {
        let answer = Answer { status: 200, location: None, body: body.to_vec(), breaks: None };
        self.answers.lock().unwrap().insert(url.into(), answer);
    }

    fn put_status(&self, url: &str, status: u16, location: Option<&str>) {
        let answer = Answer { status, location: location.map(str::to_string), body: Vec::new(), breaks: None };
        self.answers.lock().unwrap().insert(url.into(), answer);
    }

    fn breaks(&self, url: &str, at: usize) {
        self.answers.lock().unwrap().get_mut(url).unwrap().breaks = Some(at);
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }

    fn check(&self) -> Result<Option<Offer>, Fault> {
        check::check(self, NOW, ASSET)
    }
}

/// Odgovor o izdaji; oblika po dokumentaciji GitHub REST, ne posnet odgovor.
fn release(tag: &str, assets: &[(&str, usize)]) -> serde_json::Value {
    let assets: Vec<_> = assets
        .iter()
        .map(|(name, size)| serde_json::json!({ "name": name, "size": size, "state": "uploaded", "browser_download_url": format!("https://github.com/{name}") }))
        .collect();
    serde_json::json!({ "tag_name": tag, "draft": false, "prerelease": false, "body": "* Nove nalepke", "assets": assets })
}

fn full(tag: &str) -> serde_json::Value {
    release(tag, &[(ASSET, PROGRAM.len()), (SUMS, 200), (SIGNATURE, 64)])
}

// ---------- ključ in podpisana izdaja ----------

/// Ključ samo za ta zagon preizkusa.
fn key() -> SigningKey {
    static N: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    SigningKey::from_bytes(&Sha256::digest(format!("{t}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))).into())
}

fn pem(raw: &[u8; 32]) -> String {
    let mut der = vec![0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00];
    der.extend(raw);
    format!("-----BEGIN PUBLIC KEY-----\n{}\n-----END PUBLIC KEY-----\n", base64::engine::general_purpose::STANDARD.encode(der))
}

fn public(key: &SigningKey) -> PublicKey {
    PublicKey::from_pem(&pem(key.verifying_key().as_bytes())).unwrap()
}

fn hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

fn sums(tag: &str, program: &[u8]) -> String {
    format!("# medene-nalepke {tag}\n{}  medene-nalepke.exe\n{}  {ASSET}\n{}  LICENSE.txt\n", hex(b"exe"), hex(program), hex(b"l"))
}

struct Bench {
    dir: Temp,
    net: Fake,
    key: SigningKey,
    engine: Engine,
}

impl Bench {
    /// Program v `<mapa>/program/nalepke`, mapa Prenosi in pravilno podpisana izdaja v1.0.3.
    fn new() -> Bench {
        let dir = Temp::new();
        let exe = dir.write("program/nalepke", b"stari program");
        fs::create_dir_all(dir.0.join("Prenosi")).unwrap();
        let (net, key) = (Fake::default(), key());
        let engine = Engine {
            net: Box::new(net.clone()),
            key: Some(public(&key)),
            current: NOW,
            asset: ASSET,
            exe: Some(exe),
            downloads: Some(dir.0.join("Prenosi")),
            packages: None,
            loading: Mutex::default(),
        };
        let bench = Bench { dir, net, key, engine };
        bench.publish("v1.0.3", &sums("v1.0.3", PROGRAM));
        bench
    }

    /// Izdaja `tag` s podpisanim seznamom `text`; program pride prek preusmeritve kot v resnici.
    fn publish(&self, tag: &str, text: &str) {
        self.net.put(LATEST, full(tag).to_string().as_bytes());
        self.net.put(&format!("{FILES}/{tag}/{SUMS}"), text.as_bytes());
        self.net.put(&format!("{FILES}/{tag}/{SIGNATURE}"), &self.key.sign(text.as_bytes()).to_bytes());
        self.net.put_status(&format!("{FILES}/{tag}/{ASSET}"), 302, Some(CDN));
        self.net.put(CDN, PROGRAM);
    }

    fn offer(&self) -> Offer {
        self.engine.check().unwrap().unwrap()
    }

    fn download(&self) -> Result<medene_nalepke::update::Verified, Fault> {
        self.engine.download(&self.offer(), &AtomicBool::new(false), &|_, _| {})
    }

    /// Napaka prenosa; za njo ne ostane nobena nova datoteka in program je nedotaknjen.
    fn refused(&self) -> Fault {
        let fault = self.download().err().expect("prenos bi moral biti zavrnjen");
        self.untouched();
        fault
    }

    fn untouched(&self) {
        assert_eq!(self.files("program"), ["nalepke"]);
        assert!(self.files("Prenosi").is_empty());
        assert_eq!(fs::read(self.exe()).unwrap(), b"stari program");
    }

    fn files(&self, dir: &str) -> Vec<String> {
        let mut names: Vec<String> =
            fs::read_dir(self.dir.0.join(dir)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    fn exe(&self) -> PathBuf {
        self.dir.0.join("program/nalepke")
    }

    fn program_asked(&self) -> bool {
        self.net.asked().iter().any(|u| u.ends_with(ASSET))
    }
}

// ---------- različice ----------

#[test]
fn package_version_is_a_plain_version() {
    // delovni tok izdaje primerja vnos »v...« s to različico
    assert!(Version::current().is_some(), "{}", env!("CARGO_PKG_VERSION"));
}

#[test]
fn versions_are_parsed_strictly() {
    assert_eq!(Version::parse_tag("v1.0.2"), Some(Version(1, 0, 2)));
    assert_eq!(Version::parse_tag("v10.20.300"), Some(Version(10, 20, 300)));
    let long = format!("v{}.0.0", "9".repeat(400));
    for bad in [
        "", "v", "1.0.2", "V1.0.2", "v1.0", "v1.0.2.3", "v1.0.2-rc1", "v1.0.2+x", "v01.0.2", "v1.00.2", "v1..2", "v1.0.", "v.1.0", "v-1.0.2", "v+1.0.2",
        "v1.0.2 ", " v1.0.2", "v1.0.2\n", "v1.0.2/../../x", "v1.0.\u{0662}", "v1.0.2\0", "vv1.0.2", "v4294967296.0.0", "v99999999999999999999.0.0", &long,
    ] {
        assert_eq!(Version::parse_tag(bad), None, "{bad:?}");
    }
}

#[test]
fn versions_are_compared_as_numbers() {
    let v = |s| Version::parse(s).unwrap();
    assert!(v("1.0.10") > v("1.0.9") && v("1.10.0") > v("1.9.9") && v("2.0.0") > v("1.99.99"));
    assert_eq!(v("1.0.3").to_string(), "1.0.3");
}

// ---------- preverjanje izdaje ----------

#[test]
fn only_a_newer_release_is_offered() {
    let net = Fake::default();
    net.put(LATEST, full("v1.0.3").to_string().as_bytes());
    let offer = net.check().unwrap().unwrap();
    assert_eq!((offer.version, offer.signed, offer.notes.as_str()), (Version(1, 0, 3), true, "- Nove nalepke"));
    for tag in ["v1.0.2", "v1.0.1", "v0.9.9", "v1.0.3-rc1", "1.0.3", "zadnja", "v9.9.9.9", ""] {
        net.put(LATEST, full(tag).to_string().as_bytes());
        assert_eq!(net.check(), Ok(None), "{tag}");
    }
}

#[test]
fn drafts_and_prereleases_are_not_offered() {
    let net = Fake::default();
    for flag in ["draft", "prerelease"] {
        let mut json = full("v1.0.3");
        json[flag] = true.into();
        net.put(LATEST, json.to_string().as_bytes());
        assert_eq!(net.check(), Ok(None), "{flag}");
        json.as_object_mut().unwrap().remove(flag);
        net.put(LATEST, json.to_string().as_bytes());
        assert_eq!(net.check(), Err(Fault::Answer), "brez {flag}");
    }
}

#[test]
fn strange_answers_are_errors() {
    let net = Fake::default();
    let whole = full("v1.0.3").to_string();
    for body in ["", "null", "[]", "{}", "<html></html>", &whole[..whole.len() - 5], "{\"tag_name\": 5}"] {
        net.put(LATEST, body.as_bytes());
        assert_eq!(net.check(), Err(Fault::Answer), "{body}");
    }
    for (status, fault) in [(403, Fault::Busy), (429, Fault::Busy), (404, Fault::Answer), (410, Fault::Answer), (500, Fault::Answer), (204, Fault::Answer)] {
        net.put_status(LATEST, status, None);
        assert_eq!(net.check(), Err(fault), "{status}");
    }
    assert_eq!(Fake::default().check(), Err(Fault::Offline));
}

#[test]
fn oversized_answer_is_refused() {
    let net = Fake::default();
    let mut json = full("v1.0.3");
    json["body"] = "a".repeat(1024 * 1024).into();
    net.put(LATEST, json.to_string().as_bytes());
    assert_eq!(net.check(), Err(Fault::Answer));
    assert_eq!(net.read.load(Ordering::Relaxed), 1024 * 1024 + 1);
}

#[test]
fn release_without_our_file_is_not_offered() {
    let net = Fake::default();
    net.put(LATEST, release("v1.0.3", &[("medene-nalepke.exe", 5), (SUMS, 5), (SIGNATURE, 64), ("../medene-nalepke-linux-x86_64", 5)]).to_string().as_bytes());
    assert_eq!(net.check(), Ok(None));
    // še se nalaga
    let mut json = full("v1.0.3");
    json["assets"][0]["state"] = "open".into();
    net.put(LATEST, json.to_string().as_bytes());
    assert_eq!(net.check(), Ok(None));
    // brez podpisa je novost znana, program pa je ne namesti
    for missing in [SUMS, SIGNATURE] {
        let assets: Vec<_> = [(ASSET, 5), (SUMS, 5), (SIGNATURE, 64)].into_iter().filter(|a| a.0 != missing).collect();
        net.put(LATEST, release("v1.0.3", &assets).to_string().as_bytes());
        assert!(!net.check().unwrap().unwrap().signed);
    }
    for size in [0, MAX_PROGRAM as usize + 1] {
        net.put(LATEST, release("v1.0.3", &[(ASSET, size)]).to_string().as_bytes());
        assert_eq!(net.check(), Err(Fault::Answer), "{size}");
    }
}

/// Resničen odgovor strežnika, posnet 26. 12. 2026 (izdaja v1.0.1, še brez podpisa).
#[test]
fn recorded_answer_is_understood() {
    let net = Fake::default();
    net.put(LATEST, include_bytes!("fixtures/posodobitve/latest-recorded-2026-12-26.json"));
    let offer = check::check(&net, Version(1, 0, 0), ASSET).unwrap().unwrap();
    assert_eq!((offer.version, offer.size, offer.signed), (Version(1, 0, 1), 39_536_864, false));
    assert!(offer.notes.contains("- Illustrated user guide\n"), "{}", offer.notes);
    assert!(!offer.notes.contains("://") && !offer.notes.contains('@') && !offer.notes.contains('#'));
    assert_eq!(check::check(&net, Version(1, 0, 1), ASSET), Ok(None));
}

#[test]
fn addresses_are_read_strictly() {
    assert_eq!(https_host("https://github.com/a?b=1"), Some("github.com"));
    for bad in [
        "http://github.com/a", "HTTPS://github.com/a", "https://github.com", "https://github.com:444/a", "https://github.com@zlo.invalid/a", "https://zlo.invalid\\@github.com/a",
        "https://GitHub.com/a", "https:///a", "https://github.com/a b", "https://github.com/\n", "https://github.com?/a", "https://github.com#/a", "//github.com/a", "/a", "",
        "https://g\u{0456}thub.com/a", "file:///etc/passwd",
    ] {
        assert_eq!(https_host(bad), None, "{bad:?}");
    }
    assert_eq!(https_host(&format!("https://github.com/{}", "a".repeat(5000))), None);
}

#[test]
fn check_stays_on_the_api_server() {
    let net = Fake::default();
    let moved = "https://api.github.com/repositories/1/releases/latest";
    net.put(moved, full("v1.0.3").to_string().as_bytes());
    net.put_status(LATEST, 301, Some(moved));
    assert!(net.check().unwrap().is_some());
    for foreign in ["https://zlo.invalid/x", "http://api.github.com/x", "https://github.com/x", "https://api.github.com.zlo.invalid/x", "/relativno"] {
        net.put(foreign, full("v1.0.3").to_string().as_bytes());
        net.put_status(LATEST, 302, Some(foreign));
        assert_eq!(net.check(), Err(Fault::Answer), "{foreign}");
        assert!(!net.asked().iter().any(|u| u == foreign), "{foreign}");
    }
    net.put_status(LATEST, 302, None);
    assert_eq!(net.check(), Err(Fault::Answer));
    // krog preusmeritev
    let before = net.asked().len();
    net.put_status(LATEST, 302, Some(LATEST));
    assert_eq!(net.check(), Err(Fault::Answer));
    assert_eq!(net.asked().len() - before, 4);
}

#[test]
fn notes_are_plain_and_short() {
    let notes = plain_notes("## Novo\r\n\r\n* **Krepko** by @nekdo in https://x.invalid/1\n- Klikni https://zlo.invalid zdaj\n\u{202e}obrnjeno\u{1b}[31m\0\n**Full Changelog**: https://x.invalid\n");
    assert_eq!(notes, "Novo\n- Krepko\n- Klikni zdaj\nobrnjeno[31m");
    assert_eq!(plain_notes(&notes), notes);
    assert!(plain_notes(&"č".repeat(100_000)).chars().count() <= 2003);
    assert!(plain_notes(&"a\n".repeat(100_000)).lines().count() <= 41);
    assert_eq!(plain_notes(""), "");
}

#[test]
fn automatic_check_runs_once_a_day() {
    let now = 1_798_286_824;
    assert!(due(0, now));
    assert!(!due(now, now) && !due(now - 86_399, now));
    assert!(due(now - 86_400, now));
    // ura je bila prestavljena
    assert!(due(now + 1000, now) && due(i64::MAX, now) && due(i64::MIN, now));
}

#[test]
fn settings_keep_the_switch_and_old_files_load() {
    let dir = Temp::new();
    let store = dir.store();
    dir.write("nastavitve/nastavitve.toml", b"copies = 3\nsetup_done = true\n");
    let (mut cfg, broken) = store.load_report();
    assert!(broken.is_none() && cfg.copies == 3);
    assert_eq!(cfg.updates, UpdateSettings { auto: true, checked: 0, known: String::new() });
    cfg.updates = UpdateSettings { auto: false, checked: 5, known: "1.0.3".into() };
    store.save(&cfg).unwrap();
    assert_eq!(store.load_report().0.updates, cfg.updates);
    assert_eq!(Config::default().updates, UpdateSettings::default());
}

// ---------- podpis ----------

/// RFC 8032, razdelek 7.1, preizkus 3: ključ, sporočilo in podpis so iz standarda, ne iz tega programa.
#[test]
fn standard_test_vector_is_accepted() {
    let bytes = |s: &str| -> Vec<u8> { (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect() };
    let raw: [u8; 32] = bytes("fc51cd8e6218a1a38da47ed00230f0580816ed13ba3303ac5deb911548908025").try_into().unwrap();
    let signature = bytes("6291d657deec24024827e69c3abe01a30ce548a284743a445e3680d7db5ac3ac18ff9b538d16f290ae67f760984dc6594a7c15e9716ed28dc027beceea1ec40a");
    let key = PublicKey::from_pem(&pem(&raw)).unwrap();
    assert!(key.verify(&[0xaf, 0x82], &signature));
    assert!(!key.verify(&[0xaf, 0x83], &signature));
}

#[test]
fn only_a_whole_public_key_is_a_key() {
    let good = pem(key().verifying_key().as_bytes());
    // na Windows git datoteki lahko spremeni konce vrstic
    assert!(PublicKey::from_pem(&good).is_some() && PublicKey::from_pem(&good.replace('\n', "\r\n")).is_some());
    assert!(PublicKey::from_pem(NO_KEY).is_none());
    let mut identity = [0; 32];
    identity[0] = 1;
    for bad in ["", "-----BEGIN PUBLIC KEY-----\n-----END PUBLIC KEY-----", &good.replace("PUBLIC", "PRIVATE"), &format!("{good}{good}"), &good[..60], &pem(&identity), &pem(&[0; 32])] {
        assert!(PublicKey::from_pem(bad).is_none(), "{bad}");
    }
}

/// V repozitoriju je oznaka »brez ključa« ali pravi ključ, nikoli kaj pokvarjenega.
#[test]
fn key_file_is_empty_or_valid() {
    assert!(KEY_FILE.trim() == NO_KEY || PublicKey::from_pem(KEY_FILE).is_some());
}

#[test]
fn signed_list_is_read_strictly() {
    let good = sums("v1.0.3", PROGRAM);
    let (version, sum) = read_sums(good.as_bytes(), ASSET).unwrap();
    assert_eq!((version, sum), (Version(1, 0, 3), Sha256::digest(PROGRAM).into()));
    let line = format!("{}  {ASSET}\n", hex(PROGRAM));
    for bad in [
        String::new(),
        good.trim_end().to_string(),
        good.replace(ASSET, "drugo"),
        good.replace("# medene-nalepke v1.0.3\n", ""),
        good.replace("# medene-nalepke", "# drug-program"),
        good.replace("v1.0.3", "v1.0.3-rc1"),
        good.replace('\n', "\r\n"),
        good.replace("  ", " *"),
        good.to_uppercase(),
        format!("{good}{line}"),
        format!("{good}\n"),
        format!("{good}# medene-nalepke v9.9.9\n"),
        format!("{good}{}  ../x\n", hex(b"x")),
        format!("{good}abc  x\n"),
    ] {
        assert!(read_sums(bad.as_bytes(), ASSET).is_none(), "{bad}");
    }
    assert!(read_sums(&[0xff, b'\n'], ASSET).is_none());
}

// ---------- prenos ----------

#[test]
fn signed_release_is_downloaded_and_checked() {
    let b = Bench::new();
    let new = b.download().unwrap();
    assert!(new.in_place() && new.version() == Version(1, 0, 3));
    assert_eq!(b.files("program"), ["nalepke", "nalepke.novo"]);
    assert_eq!(fs::read(b.dir.0.join("program/nalepke.novo")).unwrap(), PROGRAM);
    // zahteve gredo samo na naslove iz stalnic in na dovoljen strežnik datotek
    assert_eq!(b.net.asked(), [LATEST.to_string(), format!("{FILES}/v1.0.3/{SUMS}"), format!("{FILES}/v1.0.3/{SIGNATURE}"), format!("{FILES}/v1.0.3/{ASSET}"), CDN.to_string()]);
    // česar nihče ne namesti, se pobriše
    drop(new);
    b.untouched();
}

#[test]
fn address_from_the_answer_is_never_used() {
    let b = Bench::new();
    let mut json = full("v1.0.3");
    for asset in json["assets"].as_array_mut().unwrap() {
        asset["browser_download_url"] = "https://zlo.invalid/program".into();
    }
    b.net.put(LATEST, json.to_string().as_bytes());
    assert!(b.download().is_ok());
    assert!(!b.net.asked().iter().any(|u| u.contains("zlo")));
}

#[test]
fn wrong_signature_stops_before_the_program_is_downloaded() {
    let good = sums("v1.0.3", PROGRAM);
    let foreign = key().sign(good.as_bytes()).to_bytes();
    let b = Bench::new();
    let right = b.key.sign(good.as_bytes()).to_bytes();
    let mut flipped = right;
    flipped[10] ^= 1;
    let other = b.key.sign(sums("v1.0.3", b"drugo").as_bytes()).to_bytes();
    let long = [&right[..], &[0]].concat();
    // isti podpis z neokrajšanim s (s + L) bi bil druga oblika istega podpisa
    let huge = [&right[..32], &[0xff; 32]].concat();
    for (name, signature) in [("tuj ključ", &foreign[..]), ("pokvarjen", &flipped), ("za drugo vsebino", &other), ("skrajšan", &right[..63]), ("predolg", &long), ("prazen", &[]), ("neokrajšan", &huge)] {
        b.net.put(&format!("{FILES}/v1.0.3/{SIGNATURE}"), signature);
        assert_eq!(b.refused(), Fault::Unsafe, "{name}");
        assert!(!b.program_asked(), "{name}");
    }
}

#[test]
fn changed_list_is_refused() {
    let b = Bench::new();
    b.net.put(&format!("{FILES}/v1.0.3/{SUMS}"), sums("v1.0.3", b"podtaknjen program").as_bytes());
    assert_eq!(b.refused(), Fault::Unsafe);
    b.net.put(&format!("{FILES}/v1.0.3/{SUMS}"), &[b'a'; 9000]);
    assert_eq!(b.refused(), Fault::Answer);
    assert!(!b.program_asked());
}

/// Stara izdaja s pravim podpisom, ponujena kot nova.
#[test]
fn replayed_old_release_is_refused() {
    let b = Bench::new();
    for old in ["v1.0.1", "v1.0.2"] {
        b.publish("v1.0.9", &sums(old, PROGRAM));
        assert_eq!(b.refused(), Fault::Unsafe, "{old}");
    }
    // tudi novejša podpisana različica mora biti natanko tista, ki je ponujena
    b.publish("v1.0.9", &sums("v1.0.3", PROGRAM));
    assert_eq!(b.refused(), Fault::Unsafe);
    assert!(!b.program_asked());
}

#[test]
fn list_without_our_file_is_refused() {
    let b = Bench::new();
    b.publish("v1.0.3", &format!("# medene-nalepke v1.0.3\n{}  medene-nalepke.exe\n", hex(b"exe")));
    assert_eq!(b.refused(), Fault::Unsafe);
}

#[test]
fn wrong_program_is_refused() {
    let b = Bench::new();
    let mut other = PROGRAM.to_vec();
    other[3] ^= 1;
    b.net.put(CDN, &other);
    assert_eq!(b.refused(), Fault::Unsafe);
}

#[test]
fn interrupted_download_leaves_nothing() {
    let b = Bench::new();
    b.net.breaks(CDN, 5);
    assert_eq!(b.refused(), Fault::Broken);
    // strežnik konča prezgodaj, brez napake
    b.net.put(CDN, &PROGRAM[..5]);
    assert_eq!(b.refused(), Fault::Broken);
}

#[test]
fn longer_download_stops_at_the_announced_size() {
    let b = Bench::new();
    b.net.put(CDN, &vec![7; 5 * 1024 * 1024]);
    assert_eq!(b.refused(), Fault::Unsafe);
    // omejitev velja že med prenosom, ne šele na koncu
    assert!(b.net.read.load(Ordering::Relaxed) <= 64 * 1024);
}

#[test]
fn download_goes_only_to_known_servers() {
    let b = Bench::new();
    let program = format!("{FILES}/v1.0.3/{ASSET}");
    for foreign in ["https://zlo.invalid/x", "http://github.com/x", "https://githubusercontent.com/x", "https://release-assets.githubusercontent.com.zlo.invalid/x", "https://api.github.com/x"] {
        b.net.put(foreign, PROGRAM);
        b.net.put_status(&program, 302, Some(foreign));
        assert_eq!(b.refused(), Fault::Answer, "{foreign}");
        assert!(!b.net.asked().iter().any(|u| u == foreign));
    }
}

#[test]
fn nothing_is_installed_without_a_key() {
    let mut b = Bench::new();
    b.engine.key = PublicKey::from_pem(NO_KEY);
    let offer = b.offer();
    assert!(offer.signed && !b.engine.can_install(&offer));
    assert_eq!(b.refused(), Fault::Unsigned);
    // brez ključa se datoteke izdaje sploh ne prenašajo
    assert!(b.net.asked().iter().all(|u| u == LATEST));
}

#[test]
fn unsigned_release_is_not_installed() {
    let b = Bench::new();
    b.net.put(LATEST, release("v1.0.3", &[(ASSET, PROGRAM.len()), (SUMS, 200)]).to_string().as_bytes());
    assert!(!b.engine.can_install(&b.offer()));
    assert_eq!(b.refused(), Fault::Unsigned);
}

#[test]
fn cancelled_download_leaves_nothing() {
    let b = Bench::new();
    let offer = b.offer();
    let cancel = AtomicBool::new(false);
    let result = b.engine.download(&offer, &cancel, &|_, _| cancel.store(true, Ordering::Relaxed));
    assert_eq!(result.err(), Some(Fault::Cancelled));
    b.untouched();
}

#[test]
fn leftover_or_planted_file_is_not_followed() {
    let b = Bench::new();
    let target = b.dir.write("tuja", b"tuja vsebina");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, b.dir.0.join("program/nalepke.novo")).unwrap();
    let new = b.download().unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"tuja vsebina");
    assert!(fs::symlink_metadata(b.dir.0.join("program/nalepke.novo")).unwrap().is_file());
    drop(new);
}

// ---------- zamenjava datoteke ----------

#[test]
fn program_is_replaced_and_the_old_one_kept_until_the_next_start() {
    let b = Bench::new();
    let Installed::Replaced(_) = b.engine.install(b.download().unwrap()).unwrap() else { panic!() };
    assert_eq!(fs::read(b.exe()).unwrap(), PROGRAM);
    assert_eq!(b.files("program"), ["nalepke", "nalepke.staro"]);
    assert_eq!(fs::read(b.dir.0.join("program/nalepke.staro")).unwrap(), b"stari program");
    assert!(replace::clean_old(&b.exe()));
    assert_eq!(b.files("program"), ["nalepke"]);
}

#[test]
fn file_changed_after_the_check_is_not_installed() {
    let b = Bench::new();
    let new = b.download().unwrap();
    fs::write(b.dir.0.join("program/nalepke.novo"), b"podtaknjen program").unwrap();
    assert_eq!(b.engine.install(new).err(), Some(Fault::Unsafe));
    b.untouched();
}

#[test]
fn failed_swap_puts_the_old_program_back() {
    let b = Bench::new();
    // druge datoteke ni, zato drugo preimenovanje ne uspe
    assert!(replace::swap(&b.exe(), &b.dir.0.join("program/ni-je")).is_err());
    b.untouched();
    // prvo preimenovanje ne uspe
    assert!(replace::swap(&b.dir.0.join("program/ni-je"), &b.exe()).is_err());
    b.untouched();
}

#[test]
fn failed_swap_saves_the_new_program_to_downloads() {
    let b = Bench::new();
    let new = b.download().unwrap();
    // na mestu stare datoteke je mapa, zato prvo preimenovanje ne uspe
    b.dir.write("program/nalepke.staro/x", b"");
    let Installed::Saved(path) = b.engine.install(new).unwrap() else { panic!() };
    assert_eq!(path, b.dir.0.join("Prenosi").join(replace::DOWNLOADED));
    assert_eq!(fs::read(&path).unwrap(), PROGRAM);
    assert_eq!(fs::read(b.exe()).unwrap(), b"stari program");
    assert_eq!(b.files("program"), ["nalepke", "nalepke.staro"]);
}

#[test]
fn leftovers_are_cleaned_but_the_last_program_is_not() {
    let b = Bench::new();
    b.dir.write("program/nalepke.novo", b"pol");
    b.dir.write("program/moja.novo", b"tuja");
    b.dir.write(&format!("Prenosi/{}.novo", replace::DOWNLOADED), b"pol");
    b.dir.write("program/nalepke.staro", b"prej");
    replace::clean_partial(b.engine.exe.as_deref(), b.engine.downloads.as_deref());
    assert!(replace::clean_old(&b.exe()));
    assert_eq!(b.files("program"), ["moja.novo", "nalepke"]);
    assert!(b.files("Prenosi").is_empty());
    // programa ni na mestu: `.staro` je edini, ki deluje
    fs::rename(b.exe(), b.dir.0.join("program/nalepke.staro")).unwrap();
    replace::clean_old(&b.exe());
    assert_eq!(b.files("program"), ["moja.novo", "nalepke.staro"]);
}

#[test]
fn news_is_shown_once_and_only_for_this_version() {
    let dir = Temp::new();
    replace::remember_news(&dir.0, Version(1, 0, 3), "- Novo");
    assert_eq!(replace::take_news(&dir.0, Version(1, 0, 3)).as_deref(), Some("- Novo"));
    assert_eq!(replace::take_news(&dir.0, Version(1, 0, 3)), None);
    // posodobitev je bila razveljavljena
    replace::remember_news(&dir.0, Version(1, 0, 3), "- Novo");
    assert_eq!(replace::take_news(&dir.0, NOW), None);
    assert_eq!(replace::take_news(&dir.0, Version(1, 0, 3)), None);
    dir.write("posodobitev.toml", b"pokvarjeno");
    assert_eq!(replace::take_news(&dir.0, NOW), None);
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn mode(path: &std::path::Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn only_a_verified_file_becomes_executable() {
        let b = Bench::new();
        let novo = b.dir.0.join("program/nalepke.novo");
        let offer = b.offer();
        let seen = Mutex::new(Vec::new());
        let new = b.engine.download(&offer, &AtomicBool::new(false), &|_, _| seen.lock().unwrap().push(mode(&novo))).unwrap();
        let seen = seen.into_inner().unwrap();
        assert!(!seen.is_empty() && seen.iter().all(|m| *m == 0o600), "{seen:?}");
        assert_eq!(mode(&novo), 0o755);
        drop(new);
    }

    #[test]
    fn read_only_folder_falls_back_to_downloads() {
        let b = Bench::new();
        let folder = b.dir.0.join("program");
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
        let new = b.download();
        let result = new.map(|new| (new.in_place(), b.engine.install(new)));
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        let Ok((false, Ok(Installed::Saved(path)))) = result else { panic!() };
        assert_eq!(path, b.dir.0.join("Prenosi").join(replace::DOWNLOADED));
        assert_eq!((fs::read(&path).unwrap().as_slice(), mode(&path)), (PROGRAM, 0o755));
        assert_eq!(b.files("Prenosi"), [replace::DOWNLOADED]);
        assert_eq!(b.files("program"), ["nalepke"]);
    }

    #[test]
    fn without_any_folder_nothing_happens() {
        let mut b = Bench::new();
        b.engine.exe = None;
        b.engine.downloads = None;
        assert_eq!(b.refused(), Fault::Disk);
    }

    /// Zamenja program, ki v tem času teče.
    #[test]
    fn running_program_can_be_replaced() {
        let b = Bench::new();
        // Lupina teče pod katerim koli imenom in brez drugih programov čaka na vhod. `/bin/sleep` ni
        // primeren: kjer so osnovni ukazi en sam program, se kopija z drugim imenom takoj konča.
        fs::copy("/bin/sh", b.exe()).unwrap();
        // drug preizkus lahko ravno zaganja proces in za hip drži to datoteko
        let mut child = (0..50)
            .find_map(|_| {
                std::thread::sleep(Duration::from_millis(20));
                std::process::Command::new(b.exe()).args(["-c", "read vrstica"]).stdin(std::process::Stdio::piped()).spawn().ok()
            })
            .unwrap();
        // da zamenjava zares zadene program, ki teče, in ne takega, ki se je že končal
        std::thread::sleep(Duration::from_millis(200));
        assert!(child.try_wait().unwrap().is_none());
        let done = b.engine.install(b.download().unwrap());
        let alive = child.try_wait().unwrap().is_none();
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(alive);
        let Ok(Installed::Replaced(restart)) = done else { panic!() };
        assert_eq!(restart.start(&[]), Ok(()));
        assert_eq!(fs::read(b.exe()).unwrap(), PROGRAM);
    }

    fn start(program: &[u8], args: &[std::ffi::OsString]) -> (Bench, Result<(), String>) {
        let b = Bench::new();
        let new = b.dir.write("program/nov", program);
        fs::set_permissions(&new, fs::Permissions::from_mode(0o755)).unwrap();
        // prava pot do zagona je `install`, zato izdajo podpišemo s to vsebino
        let mut json = full("v1.0.3");
        json["assets"][0]["size"] = program.len().into();
        b.publish("v1.0.3", &sums("v1.0.3", program));
        b.net.put(LATEST, json.to_string().as_bytes());
        b.net.put(CDN, program);
        fs::remove_file(new).unwrap();
        let Installed::Replaced(restart) = b.engine.install(b.download().unwrap()).unwrap() else { panic!() };
        let result = restart.start(args);
        (b, result)
    }

    #[test]
    fn new_program_gets_the_same_folder_and_the_flag() {
        let script = b"#!/bin/sh\necho \"$@\" > \"$0.args\"\n";
        let (b, result) = start(script, &["--mapa".into(), "/x y".into()]);
        assert_eq!(result, Ok(()));
        assert_eq!(fs::read_to_string(b.dir.0.join("program/nalepke.args")).unwrap(), "--mapa /x y --po-posodobitvi\n");
    }

    #[test]
    fn program_that_does_not_start_is_rolled_back() {
        for broken in [&b"#!/bin/sh\nexit 3\n"[..], b"\x7fELF to ni program", b"#!/ni/tega/programa\n"] {
            let (b, result) = start(broken, &[]);
            assert!(result.unwrap_err().contains("ostala prejšnja"));
            b.untouched();
        }
    }
}

// ---------- paket Debian ----------

#[cfg(target_os = "linux")]
mod package {
    use super::*;
    use medene_nalepke::update::deb::{self, Refusal, System, SCRIPT};
    use std::os::unix::fs::{symlink, PermissionsExt};
    use std::path::Path;
    use std::process::{Command, Stdio};

    pub const DEB: &str = "medene-nalepke_1.0.3_amd64.deb";
    pub const PACKAGE: &[u8] = b"!<arch>\npaket";
    const FOLDER: &str = "predpomnilnik/medene-nalepke-posodobitev";

    pub fn deb_sums(tag: &str, package: &[u8]) -> String {
        format!("{}{}  {DEB}\n", sums(tag, PROGRAM), hex(package))
    }

    /// Program iz paketa in izdaja v1.0.3, ki ima tudi paket. Lažni orodji berejo odgovore iz datotek
    /// ob sebi in tja zapišejo, kako sta bili klicani (glej `tests/fixtures/fake-deb`).
    pub fn bench() -> Bench {
        let mut b = Bench::new();
        let tools = b.dir.0.join("orodja");
        fs::create_dir_all(&tools).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-deb");
        for name in ["pkexec", "dpkg-query"] {
            symlink(fixtures.join(name), tools.join(name)).unwrap();
        }
        let system =
            System { program: b.exe(), dpkg_query: tools.join("dpkg-query"), pkexec: tools.join("pkexec"), cache: b.dir.0.join("predpomnilnik") };
        b.dir.write("orodja/stanje", b"installed");
        b.dir.write("orodja/lastnik", format!("medene-nalepke: {}\n", b.exe().display()).as_bytes());
        b.engine.packages = Some(system);
        b.publish("v1.0.3", &deb_sums("v1.0.3", PACKAGE));
        b.net.put(LATEST, release("v1.0.3", &[(ASSET, PROGRAM.len()), (DEB, PACKAGE.len()), (SUMS, 200), (SIGNATURE, 64)]).to_string().as_bytes());
        b.net.put(&format!("{FILES}/v1.0.3/{DEB}"), PACKAGE);
        b
    }

    fn tool(b: &Bench, name: &str) -> PathBuf {
        b.dir.0.join("orodja").join(name)
    }

    fn detected(b: &Bench) -> bool {
        b.offer().package.is_some()
    }

    fn asked_for_password(b: &Bench) -> bool {
        tool(b, "argumenti").exists()
    }

    fn mode(path: &Path) -> u32 {
        fs::symlink_metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn package_is_recognised_by_path_and_owner() {
        let b = bench();
        assert_eq!(b.offer().package, Some(PACKAGE.len() as u64));
        let asked = fs::read_to_string(tool(&b, "vprasanja")).unwrap();
        assert_eq!(asked, format!("-W -f=${{db:Status-Status}} medene-nalepke\n-S {}\n", b.exe().display()));
    }

    #[test]
    fn other_path_is_not_a_package() {
        let mut b = bench();
        // enaka vsebina na drugem mestu, druga oblika iste poti, povezava na programovem mestu
        let copy = b.dir.write("drugje/nalepke", b"stari program");
        for exe in [Some(copy.clone()), Some(b.dir.0.join("program/./nalepke")), Some(b.dir.0.join("program/ni-je")), None] {
            b.engine.exe = exe;
            assert!(!detected(&b), "{:?}", b.engine.exe);
        }
        b.engine.exe = Some(b.exe());
        fs::remove_file(b.exe()).unwrap();
        symlink(copy, b.exe()).unwrap();
        assert!(!detected(&b));
        assert!(!tool(&b, "vprasanja").exists());
    }

    #[test]
    fn odd_answers_are_not_a_package() {
        let b = bench();
        let owner = fs::read_to_string(tool(&b, "lastnik")).unwrap();
        for state in ["", "not-installed", "config-files", "half-installed", "unpacked", "installed\n", "installedinstalled"] {
            b.dir.write("orodja/stanje", state.as_bytes());
            assert!(!detected(&b), "{state:?}");
        }
        b.dir.write("orodja/stanje", b"installed");
        let divert = format!("diversion by drugo from: {}\n{owner}", b.exe().display());
        for odd in ["", "drug-paket: /usr/bin/medene-nalepke\n", owner.trim_end(), &owner.repeat(2), &divert, &owner.repeat(500), &format!("medene-nalepke, drugo: {}\n", b.exe().display())] {
            b.dir.write("orodja/lastnik", odd.as_bytes());
            assert!(!detected(&b), "{odd:?}");
        }
        b.dir.write("orodja/lastnik", owner.as_bytes());
        assert!(detected(&b));
        // napaka kljub pravemu odgovoru
        b.dir.write("orodja/napaka", b"1");
        assert!(!detected(&b));
    }

    #[test]
    fn missing_or_hanging_system_is_not_a_package() {
        let mut b = bench();
        b.dir.write("orodja/visi", b"");
        let start = std::time::Instant::now();
        assert!(!detected(&b));
        assert!(start.elapsed() < Duration::from_secs(20));
        b.engine.packages.as_mut().unwrap().dpkg_query = b.dir.0.join("ni-je");
        assert!(!detected(&b));
    }

    #[test]
    fn package_is_downloaded_into_a_private_folder() {
        let b = bench();
        let folder = b.dir.0.join(FOLDER);
        // ostanek prejšnjega prenosa z ohlapnimi pravicami
        b.dir.write(&format!("{FOLDER}/ostanek"), b"x");
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o777)).unwrap();
        let seen = Mutex::new(Vec::new());
        let new = b.engine.download(&b.offer(), &AtomicBool::new(false), &|_, _| seen.lock().unwrap().push((mode(&folder), mode(&folder.join(DEB))))).unwrap();
        assert!(new.is_package() && !new.in_place() && new.version() == Version(1, 0, 3));
        let seen = seen.into_inner().unwrap();
        assert!(!seen.is_empty() && seen.iter().all(|m| *m == (0o700, 0o600)), "{seen:?}");
        assert_eq!(b.files(FOLDER), [DEB]);
        assert_eq!((mode(&folder), mode(&folder.join(DEB))), (0o700, 0o400));
        // ime je iz podpisane različice, enodelni program se ne prenaša
        assert_eq!(b.net.asked().last().unwrap(), &format!("{FILES}/v1.0.3/{DEB}"));
        assert!(!b.program_asked() && !asked_for_password(&b));
        drop(new);
        assert!(!folder.exists());
        b.untouched();
    }

    #[test]
    fn planted_folder_is_not_used() {
        let b = bench();
        let foreign = b.dir.write("tuja/datoteka", b"tuja vsebina");
        fs::create_dir_all(b.dir.0.join("predpomnilnik")).unwrap();
        symlink(foreign.parent().unwrap(), b.dir.0.join(FOLDER)).unwrap();
        assert_eq!(b.refused(), Fault::Disk);
        replace::clean_up(&b.engine);
        assert_eq!(b.files("tuja"), ["datoteka"]);
        assert!(!asked_for_password(&b));
    }

    #[test]
    fn wrong_package_never_reaches_the_system() {
        let b = bench();
        let url = format!("{FILES}/v1.0.3/{DEB}");
        let mut other = PACKAGE.to_vec();
        other[3] ^= 1;
        for (body, fault) in [(&other[..], Fault::Unsafe), (&[PACKAGE, b"x"].concat(), Fault::Unsafe), (&PACKAGE[..4], Fault::Broken)] {
            b.net.put(&url, body);
            assert_eq!(b.refused(), fault);
        }
        // tuj podpis in stara podpisana izdaja
        b.net.put(&url, PACKAGE);
        b.net.put(&format!("{FILES}/v1.0.3/{SUMS}"), deb_sums("v1.0.3", b"podtaknjen").as_bytes());
        assert_eq!(b.refused(), Fault::Unsafe);
        let old = deb_sums("v1.0.2", PACKAGE);
        b.net.put(&format!("{FILES}/v1.0.3/{SUMS}"), old.as_bytes());
        b.net.put(&format!("{FILES}/v1.0.3/{SIGNATURE}"), &b.key.sign(old.as_bytes()).to_bytes());
        assert_eq!(b.refused(), Fault::Unsafe);
        assert!(!asked_for_password(&b) && !b.dir.0.join(FOLDER).exists());
    }

    #[test]
    fn package_changed_after_the_check_is_not_installed() {
        let b = bench();
        let new = b.download().unwrap();
        let file = b.dir.0.join(FOLDER).join(DEB);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        fs::write(&file, b"podtaknjen paket").unwrap();
        assert_eq!(b.engine.install(new).err(), Some(Fault::Unsafe));
        assert!(!asked_for_password(&b));
        b.untouched();
    }

    #[test]
    fn oversized_package_is_an_error() {
        let b = bench();
        for size in [0, MAX_PROGRAM as usize + 1] {
            b.net.put(LATEST, release("v1.0.3", &[(ASSET, 5), (DEB, size)]).to_string().as_bytes());
            assert_eq!(b.engine.check(), Err(Fault::Answer), "{size}");
        }
    }

    /// Starejša izdaja: paketa ni v podpisanem seznamu ali sploh ne v izdaji.
    #[test]
    fn release_without_a_package_falls_back_to_the_single_file() {
        let unlisted = bench();
        let text = sums("v1.0.3", PROGRAM);
        unlisted.net.put(&format!("{FILES}/v1.0.3/{SUMS}"), text.as_bytes());
        unlisted.net.put(&format!("{FILES}/v1.0.3/{SIGNATURE}"), &unlisted.key.sign(text.as_bytes()).to_bytes());
        let absent = bench();
        absent.publish("v1.0.3", &text);
        // paket z drugo različico v imenu ni paket te izdaje
        let other = bench();
        other.net.put(LATEST, release("v1.0.3", &[(ASSET, PROGRAM.len()), ("medene-nalepke_1.0.4_amd64.deb", 5), (SUMS, 200), (SIGNATURE, 64)]).to_string().as_bytes());
        for b in [unlisted, absent, other] {
            // kot v `/usr/bin`: mapa programa ni zapisljiva
            let program = b.dir.0.join("program");
            fs::set_permissions(&program, fs::Permissions::from_mode(0o555)).unwrap();
            let result = b.download().map(|new| b.engine.install(new));
            fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
            let Ok(Ok(Installed::Saved(path))) = result else { panic!() };
            assert_eq!((path.file_name().unwrap().to_str().unwrap(), fs::read(&path).unwrap().as_slice()), (replace::DOWNLOADED, PROGRAM));
            assert!(!asked_for_password(&b));
        }
    }

    #[test]
    fn system_gets_one_fixed_command_and_the_verified_package() {
        let b = bench();
        // zagon po namestitvi: paket je zamenjal program
        fs::remove_file(b.exe()).unwrap();
        symlink("/bin/true", b.exe()).unwrap();
        let mut json: serde_json::Value = serde_json::from_slice(&b.net.answers.lock().unwrap()[LATEST].body).unwrap();
        json["body"] = "$(reboot); --option".into();
        b.net.put(LATEST, json.to_string().as_bytes());
        // povezava ni program iz paketa, zato ponudbo sestavimo sami
        let offer = Offer { package: Some(PACKAGE.len() as u64), ..b.offer() };
        let new = b.engine.download(&offer, &AtomicBool::new(false), &|_, _| {}).unwrap();
        let Installed::Replaced(restart) = b.engine.install(new).unwrap() else { panic!() };
        let args = fs::read_to_string(tool(&b, "argumenti")).unwrap();
        let args: Vec<&str> = args.lines().collect();
        assert_eq!(args, ["--disable-internal-agent", "/bin/sh", "-c", SCRIPT, "medene-nalepke", &hex(PACKAGE)]);
        assert_eq!(fs::read(tool(&b, "vhod")).unwrap(), PACKAGE);
        assert_eq!(restart.start(&[]), Ok(()));
        assert!(b.files("Prenosi").is_empty() && !b.dir.0.join(FOLDER).exists());
    }

    #[test]
    fn refused_installation_keeps_the_package_in_downloads() {
        for (code, why) in [("126", Refusal::Cancelled), ("127", Refusal::Cancelled), ("64", Refusal::Failed), ("65", Refusal::Failed), ("66", Refusal::Failed), ("1", Refusal::Failed)] {
            let b = bench();
            b.dir.write("orodja/izid", code.as_bytes());
            let Installed::SavedPackage(path, reason) = b.engine.install(b.download().unwrap()).unwrap() else { panic!() };
            assert_eq!(reason, why, "{code}");
            assert_eq!(path, b.dir.0.join("Prenosi").join(DEB));
            assert_eq!((fs::read(&path).unwrap().as_slice(), mode(&path)), (PACKAGE, 0o644));
            assert_eq!(b.files("Prenosi"), [DEB]);
            assert_eq!(b.files("program"), ["nalepke"]);
            assert_eq!(fs::read(b.exe()).unwrap(), b"stari program");
            assert!(!b.dir.0.join(FOLDER).exists());
        }
    }

    #[test]
    fn without_pkexec_the_package_is_kept_in_downloads() {
        let b = bench();
        fs::remove_file(tool(&b, "pkexec")).unwrap();
        let Installed::SavedPackage(_, Refusal::NoPrompt) = b.engine.install(b.download().unwrap()).unwrap() else { panic!() };
        assert_eq!(b.files("Prenosi"), [DEB]);
    }

    #[test]
    fn installed_version_that_does_not_start_is_not_called_the_old_one() {
        let b = bench();
        fs::remove_file(b.exe()).unwrap();
        symlink("/bin/false", b.exe()).unwrap();
        let offer = Offer { package: Some(PACKAGE.len() as u64), ..b.offer() };
        let new = b.engine.download(&offer, &AtomicBool::new(false), &|_, _| {}).unwrap();
        let Installed::Replaced(restart) = b.engine.install(new).unwrap() else { panic!() };
        let error = restart.start(&[]).unwrap_err();
        assert!(error.contains("nameščena") && !error.contains("prejšnj"), "{error}");
    }

    /// Stalni ukaz brez pravic skrbnika in z lažnim `apt-get`: vrne kodo in zapisane argumente.
    fn run_script(b: &Bench, input: &[u8], sum: &str) -> (Option<i32>, Option<String>) {
        let input = b.dir.write("vhod-ukaza", input);
        let fakes = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-deb");
        let log = tool(b, "apt");
        let _ = fs::remove_file(&log);
        assert_eq!(SCRIPT.matches("PATH=/usr/sbin:").count(), 1);
        let script = SCRIPT.replace("PATH=/usr/sbin:", &format!("PATH={}:/usr/sbin:", fakes.display()));
        let status = Command::new("/bin/sh")
            .args(["-c", &script, "medene-nalepke", sum])
            .env("MEDENE_APT_LOG", &log)
            .stdin(Stdio::from(fs::File::open(input).unwrap()))
            .status()
            .unwrap();
        (status.code(), fs::read_to_string(log).ok())
    }

    #[test]
    fn root_checks_its_own_copy_before_installing() {
        let b = bench();
        assert!(SCRIPT.contains(&format!("head -c {MAX_PROGRAM} ")));
        for (input, sum) in [(&b"podtaknjen"[..], hex(PACKAGE)), (PACKAGE, hex(b"drugo")), (PACKAGE, String::new()), (PACKAGE, "$(touch /ni/dovoljeno)".into())] {
            assert_eq!(run_script(&b, input, &sum), (Some(65), None), "{sum}");
        }
        let (code, log) = run_script(&b, PACKAGE, &hex(PACKAGE));
        let log = log.unwrap();
        let lines: Vec<&str> = log.lines().collect();
        let file = lines[11];
        assert!(file.starts_with("/var/tmp/medene-nalepke.") && file.ends_with("/paket.deb"), "{file}");
        assert_eq!(code, Some(0));
        assert_eq!(
            lines[..11],
            ["noninteractive", "700", "0022", &hex(PACKAGE), "-q", "-y", "--no-remove", "--no-install-recommends", "-o", "DPkg::Lock::Timeout=60", "install"]
        );
        assert_eq!(lines.len(), 12);
        // za ukazom ne ostane nič
        assert!(!Path::new(file).parent().unwrap().exists());
    }

    #[test]
    fn failed_installation_has_its_own_code() {
        let b = bench();
        for code in ["1", "100", "126", "127"] {
            b.dir.write("orodja/apt.izid", code.as_bytes());
            assert_eq!(run_script(&b, PACKAGE, &hex(PACKAGE)).0, Some(66), "{code}");
        }
    }

    #[test]
    fn texts_are_fixed() {
        assert_eq!(deb::file_name(Version(1, 0, 3)), DEB);
        assert_eq!(deb::by_hand(DEB), "sudo apt install ./medene-nalepke_1.0.3_amd64.deb");
        let all = [Refusal::Cancelled, Refusal::NoPrompt, Refusal::Failed].map(Refusal::text);
        assert!(all.iter().all(|t| t.ends_with('.')));
    }
}

// ---------- okna ----------

#[cfg(target_os = "linux")]
mod window {
    use super::*;
    use eframe::egui::{self, vec2, Event, Pos2, Rect, Shape, ViewportCommand};
    use medene_nalepke::app::{App, Session};
    use medene_nalepke::data::safety;
    use medene_nalepke::update::Restart;
    use std::sync::Once;

    /// Brez programov in namizja: klik na povezavo ne more zagnati brskalnika.
    fn no_programs() {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            std::env::set_var("PATH", "/nonexistent");
            std::env::set_var("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent");
            std::env::remove_var("DISPLAY");
            std::env::remove_var("WAYLAND_DISPLAY");
        });
    }

    const CLOCK: i64 = 1_798_286_824;

    struct Ui {
        ctx: egui::Context,
        app: App,
        time: f64,
        texts: Vec<(String, Rect)>,
        commands: Vec<ViewportCommand>,
        restart: Arc<Mutex<Option<Restart>>>,
        net: Fake,
        bench: Temp,
    }

    fn collect(shape: &Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
        match shape {
            Shape::Vec(list) => list.iter().for_each(|s| collect(s, clip, out)),
            Shape::Text(t) => {
                let rect = t.galley.mesh_bounds.translate(t.pos.to_vec2());
                if clip.intersects(rect) {
                    out.push((t.galley.text().to_string(), rect));
                }
            }
            _ => {}
        }
    }

    impl Ui {
        fn new(bench: Bench, updates: UpdateSettings) -> Ui {
            Ui::open(bench, updates, None)
        }

        fn open(bench: Bench, updates: UpdateSettings, news: Option<Version>) -> Ui {
            no_programs();
            let Bench { dir, net, engine, .. } = bench;
            let cfg = Config { setup_done: true, updates, ..Config::default() };
            dir.write("nastavitve/nastavitve.toml", toml::to_string(&cfg).unwrap().as_bytes());
            let store = dir.store();
            if let Some(version) = news {
                replace::remember_news(store.dir(), version, "- Nekaj novega");
            }
            let ctx = egui::Context::default();
            let app = App::new(&ctx, Session::new(store.clone()), None).with_updates(&ctx, engine, || CLOCK, true);
            // dnevna kopija nastane v ozadju; mapa se sme izbrisati šele po njej
            for _ in 0..200 {
                if !safety::backups(&store).is_empty() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            let restart = app.restart_slot();
            let mut ui = Ui { ctx, app, time: 0.0, texts: Vec::new(), commands: Vec::new(), restart, net, bench: dir };
            ui.settle();
            ui
        }

        fn step(&mut self, events: Vec<Event>) {
            self.time += 0.05;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360.0, 1400.0))),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let app = &mut self.app;
            let out = self.ctx.run(input, |ctx| app.frame(ctx));
            self.texts.clear();
            for clipped in &out.shapes {
                collect(&clipped.shape, clipped.clip_rect, &mut self.texts);
            }
            self.commands.extend(out.viewport_output.into_values().flat_map(|v| v.commands));
        }

        /// Nekaj slik; vmes pridejo tudi odgovori iz ozadja.
        fn settle(&mut self) {
            for _ in 0..8 {
                std::thread::sleep(Duration::from_millis(15));
                self.step(Vec::new());
            }
        }

        fn sees(&self, part: &str) -> bool {
            self.texts.iter().any(|(t, _)| t.contains(part))
        }

        /// Počaka na besedilo, ki pride po odgovoru iz ozadja.
        fn wait(&mut self, part: &str) {
            for _ in 0..200 {
                if self.sees(part) {
                    return;
                }
                self.settle();
            }
            panic!("ni besedila »{part}«: {:?}", self.texts);
        }

        fn click(&mut self, text: &str) {
            let pos = self.texts.iter().rev().find(|(t, _)| t == text).unwrap_or_else(|| panic!("ni besedila »{text}«: {:?}", self.texts)).1.center();
            let button = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            self.step(vec![Event::PointerMoved(pos)]);
            self.step(vec![button(true)]);
            self.step(vec![button(false)]);
            self.settle();
        }

        /// Klik na križec okna.
        fn ask_to_close(&mut self) {
            let mut input = egui::RawInput { time: Some(self.time + 0.05), ..Default::default() };
            input.viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
            let app = &mut self.app;
            let out = self.ctx.run(input, |ctx| app.frame(ctx));
            self.commands.extend(out.viewport_output.into_values().flat_map(|v| v.commands));
            self.settle();
        }

        fn closes(&self) -> bool {
            self.commands.contains(&ViewportCommand::Close)
        }

        fn about(&mut self) {
            self.click("Več");
            self.click("O programu...");
        }

        fn updates(&self) -> &UpdateSettings {
            &self.app.session().cfg.updates
        }
    }

    const PILL: &str = "Nova različica";

    fn checked_today() -> UpdateSettings {
        UpdateSettings { auto: true, checked: CLOCK - 60, known: String::new() }
    }

    #[test]
    fn pill_appears_after_the_daily_check() {
        let mut ui = Ui::new(Bench::new(), UpdateSettings::default());
        ui.wait(PILL);
        assert_eq!(ui.updates(), &UpdateSettings { auto: true, checked: CLOCK, known: "1.0.3".into() });
        assert_eq!(ui.net.asked(), [LATEST]);
        // nobenega okna, dokler uporabnik ne klikne
        assert!(!ui.sees("Kaj je novega"));
        ui.click(PILL);
        assert!(ui.sees("Na voljo je različica 1.0.3. Zdaj imaš različico 1.0.2.") && ui.sees("- Nove nalepke"));
        ui.click("Pozneje");
        assert!(!ui.sees("Kaj je novega") && ui.sees(PILL));
        assert_eq!(ui.net.asked(), [LATEST]);
    }

    #[test]
    fn no_pill_and_no_message_without_news() {
        let same = Bench::new();
        same.publish("v1.0.2", &sums("v1.0.2", PROGRAM));
        let offline = Bench::new();
        offline.net.answers.lock().unwrap().clear();
        let strange = Bench::new();
        strange.net.put(LATEST, b"<html>");
        for (bench, checked) in [(same, CLOCK), (offline, 0), (strange, CLOCK)] {
            let mut ui = Ui::new(bench, UpdateSettings::default());
            ui.settle();
            assert!(!ui.sees(PILL) && !ui.sees("povezave") && ui.app.session().error.is_none());
            // brez povezave se ob naslednjem zagonu poskusi znova
            assert_eq!(ui.updates().checked, checked);
        }
    }

    #[test]
    fn check_is_skipped_today_or_when_switched_off() {
        let ui = Ui::new(Bench::new(), checked_today());
        assert!(ui.net.asked().is_empty() && !ui.sees(PILL));
        let ui = Ui::new(Bench::new(), UpdateSettings { auto: false, ..Default::default() });
        assert!(ui.net.asked().is_empty() && !ui.sees(PILL));
    }

    #[test]
    fn known_version_keeps_the_pill_and_is_read_again_on_click() {
        let mut ui = Ui::new(Bench::new(), UpdateSettings { known: "1.0.3".into(), ..checked_today() });
        assert!(ui.sees(PILL) && ui.net.asked().is_empty());
        ui.click(PILL);
        ui.wait("- Nove nalepke");
        for known in ["1.0.2", "1.0.1", "zlo", "v9.9.9", "9.9.9.9"] {
            let ui = Ui::new(Bench::new(), UpdateSettings { known: known.into(), ..checked_today() });
            assert!(!ui.sees(PILL), "{known}");
        }
    }

    #[test]
    fn check_now_shows_every_outcome() {
        let mut ui = Ui::new(Bench::new(), checked_today());
        ui.about();
        ui.net.put(LATEST, full("v1.0.2").to_string().as_bytes());
        ui.click("Preveri zdaj");
        ui.wait("Imaš najnovejšo različico.");
        ui.net.put_status(LATEST, 429, None);
        ui.click("Preveri zdaj");
        ui.wait("Strežnik je trenutno zaseden.");
        ui.net.put(LATEST, b"{}");
        ui.click("Preveri zdaj");
        ui.wait("Podatkov o novi različici ni mogoče prebrati.");
        ui.net.answers.lock().unwrap().clear();
        ui.click("Preveri zdaj");
        ui.wait("Ni povezave z internetom.");
        assert!(!ui.sees("Imaš najnovejšo"));
        ui.net.put(LATEST, full("v1.0.3").to_string().as_bytes());
        ui.click("Preveri zdaj");
        ui.wait("Na voljo je različica 1.0.3.");
        ui.click("Kaj je novega?");
        assert!(ui.sees("- Nove nalepke") && !ui.sees("Preveri zdaj"));
    }

    #[test]
    fn switch_is_saved() {
        let mut ui = Ui::new(Bench::new(), checked_today());
        ui.about();
        ui.click("Samodejno preveri nove različice");
        assert!(!ui.updates().auto);
        std::thread::sleep(Duration::from_millis(1100));
        ui.settle();
        assert!(!ui.bench.store().load_report().0.updates.auto);
    }

    #[test]
    fn update_replaces_the_program_and_closes_the_window() {
        let mut ui = Ui::new(Bench::new(), UpdateSettings::default());
        ui.wait(PILL);
        ui.click(PILL);
        assert!(!ui.closes());
        ui.click("Posodobi in znova zaženi");
        for _ in 0..200 {
            if ui.closes() {
                break;
            }
            ui.settle();
        }
        assert!(ui.closes());
        assert!(ui.restart.lock().unwrap().is_some());
        assert_eq!(fs::read(ui.bench.0.join("program/nalepke")).unwrap(), PROGRAM);
        assert_eq!(replace::take_news(ui.app.session().store.dir(), Version(1, 0, 3)).as_deref(), Some("- Nove nalepke"));
    }

    #[test]
    fn unsafe_update_is_explained_and_changes_nothing() {
        let bench = Bench::new();
        bench.net.put(&format!("{FILES}/v1.0.3/{SIGNATURE}"), &[1; 64]);
        let mut ui = Ui::new(bench, UpdateSettings::default());
        ui.wait(PILL);
        ui.click(PILL);
        ui.click("Posodobi in znova zaženi");
        ui.wait("Posodobitev ni varna, zato je nisem namestil.");
        assert!(!ui.closes() && !ui.sees("Poskusi še enkrat"));
        assert_eq!(fs::read(ui.bench.0.join("program/nalepke")).unwrap(), b"stari program");
        ui.click("Zapri");
        assert!(ui.sees(PILL));
    }

    #[test]
    fn broken_download_can_be_repeated() {
        let bench = Bench::new();
        bench.net.breaks(CDN, 4);
        let mut ui = Ui::new(bench, UpdateSettings::default());
        ui.wait(PILL);
        ui.click(PILL);
        ui.click("Posodobi in znova zaženi");
        ui.wait("Prenos se je prekinil.");
        ui.net.put(CDN, PROGRAM);
        ui.click("Poskusi še enkrat");
        for _ in 0..200 {
            if ui.closes() {
                return;
            }
            ui.settle();
        }
        panic!("okno se ni zaprlo");
    }

    #[test]
    fn without_a_key_only_the_page_is_offered() {
        let mut bench = Bench::new();
        bench.engine.key = PublicKey::from_pem(NO_KEY);
        let mut ui = Ui::new(bench, UpdateSettings::default());
        ui.wait(PILL);
        ui.click(PILL);
        assert!(!ui.sees("Posodobi in znova zaženi"));
        // brskalnika v preizkusu ni, zato okno pokaže naslov
        ui.click("Odpri spletno stran");
        assert!(ui.sees(check::RELEASES_URL));
        assert_eq!(ui.net.asked(), [LATEST]);
    }

    #[test]
    fn unwritable_folder_points_to_downloads() {
        let mut bench = Bench::new();
        bench.engine.exe = None;
        let mut ui = Ui::new(bench, UpdateSettings::default());
        ui.wait(PILL);
        ui.click(PILL);
        ui.click("Posodobi in znova zaženi");
        ui.wait("Nova različica je shranjena v mapi Prenosi");
        assert!(ui.sees(replace::DOWNLOADED) && !ui.closes());
    }

    const PASSWORD: &str = "Za namestitev bo sistem vprašal za geslo.";

    fn password_asked(ui: &Ui) -> bool {
        ui.bench.0.join("orodja/argumenti").exists()
    }

    #[test]
    fn package_is_installed_only_after_the_button() {
        let bench = package::bench();
        // lažni sistem čaka, da preizkus vidi okno med namestitvijo
        bench.dir.write("orodja/pocakaj", b"");
        let mut ui = Ui::new(bench, UpdateSettings::default());
        ui.wait(PILL);
        ui.click(PILL);
        assert!(ui.sees(PASSWORD) && !password_asked(&ui) && ui.net.asked() == [LATEST]);
        ui.click("Posodobi in znova zaženi");
        ui.wait("Ko te sistem vpraša, vpiši geslo.");
        // okna med namestitvijo ni mogoče zapreti
        assert!(!ui.sees("Zapri") && !ui.sees("Prekliči") && !ui.closes());
        ui.step(vec![Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        ui.settle();
        assert!(ui.sees("Ko te sistem vpraša, vpiši geslo."));
        ui.ask_to_close();
        assert!(ui.commands.contains(&ViewportCommand::CancelClose));
        fs::remove_file(ui.bench.0.join("orodja/pocakaj")).unwrap();
        for _ in 0..200 {
            if ui.closes() {
                break;
            }
            ui.settle();
        }
        assert!(ui.closes() && password_asked(&ui) && ui.restart.lock().unwrap().is_some());
        // program je zamenjal sistem, ne mi
        assert_eq!(fs::read(ui.bench.0.join("program/nalepke")).unwrap(), b"stari program");
        assert_eq!(replace::take_news(ui.app.session().store.dir(), Version(1, 0, 3)).as_deref(), Some("- Nove nalepke"));
    }

    #[test]
    fn refused_package_is_explained() {
        for (code, text) in [("126", "Namestitev ni bila potrjena z geslom"), ("66", "Sistemu nove različice ni uspelo namestiti.")] {
            let bench = package::bench();
            bench.dir.write("orodja/izid", code.as_bytes());
            let mut ui = Ui::new(bench, UpdateSettings::default());
            ui.wait(PILL);
            ui.click(PILL);
            ui.click("Posodobi in znova zaženi");
            ui.wait(text);
            assert!(ui.sees("Nova različica je shranjena v mapi Prenosi.") && ui.sees("sudo apt install ./medene-nalepke_1.0.3_amd64.deb"));
            // izpis sistema ne pride v okno
            assert!(!ui.sees("izpis sistema") && !ui.closes() && ui.restart.lock().unwrap().is_none());
            assert_eq!(fs::read(ui.bench.0.join("Prenosi").join(package::DEB)).unwrap(), package::PACKAGE);
            assert_eq!(replace::take_news(ui.app.session().store.dir(), Version(1, 0, 3)), None);
            fs::write(ui.bench.0.join("orodja/izid"), "0").unwrap();
            ui.click("Poskusi še enkrat");
            for _ in 0..200 {
                if ui.closes() {
                    break;
                }
                ui.settle();
            }
            assert!(ui.closes(), "{code}");
        }
    }

    #[test]
    fn single_file_install_does_not_mention_a_password() {
        let mut ui = Ui::new(Bench::new(), UpdateSettings::default());
        ui.wait(PILL);
        ui.click(PILL);
        assert!(ui.sees("Posodobi in znova zaženi") && !ui.sees(PASSWORD));
    }

    #[test]
    fn unsaved_design_is_asked_about_before_the_restart() {
        let bench = Bench::new();
        // odprt dizajn z neshranjenimi spremembami, obnovljen iz osnutka
        let (id, _) = medene_nalepke::template::BUILTIN[0];
        let mut template = medene_nalepke::template::builtin(id).unwrap();
        template.name = "Spremenjen".into();
        safety::save_draft(&bench.dir.store(), &safety::Draft { id: id.into(), builtin: true, template }).unwrap();
        let mut ui = Ui::new(bench, UpdateSettings::default());
        ui.click("V redu");
        ui.wait(PILL);
        ui.click(PILL);
        ui.click("Posodobi in znova zaženi");
        ui.wait("Neshranjene spremembe");
        assert!(!ui.closes() && !ui.sees("Kaj je novega"));
        assert_eq!(fs::read(ui.bench.0.join("program/nalepke")).unwrap(), b"stari program");
        ui.click("Prekliči");
        assert!(!ui.closes());
        // prenesena različica počaka
        ui.click(PILL);
        assert!(ui.sees("Program se mora še znova zagnati."));
        ui.click("Znova zaženi");
        ui.wait("Neshranjene spremembe");
        ui.click("Zavrzi");
        assert!(ui.closes());
        assert_eq!(fs::read(ui.bench.0.join("program/nalepke")).unwrap(), PROGRAM);
    }

    #[test]
    fn news_is_shown_once_after_the_update() {
        let mut bench = Bench::new();
        bench.engine.current = Version::current().unwrap();
        let mut ui = Ui::open(bench, checked_today(), Version::current());
        assert!(ui.sees(&format!("Program je posodobljen na različico {}.", env!("CARGO_PKG_VERSION"))) && ui.sees("- Nekaj novega"));
        ui.click("V redu");
        assert!(!ui.sees("- Nekaj novega"));
        assert_eq!(replace::take_news(ui.app.session().store.dir(), Version::current().unwrap()), None);
    }

    /// Program brez vklopljenega posodabljanja (kot v vseh drugih preizkusih) ne pokaže in ne naredi ničesar.
    #[test]
    fn without_updates_there_is_no_section() {
        no_programs();
        let dir = Temp::new();
        let cfg = Config { setup_done: true, updates: UpdateSettings { known: "9.0.0".into(), ..Default::default() }, ..Config::default() };
        dir.write("nastavitve/nastavitve.toml", toml::to_string(&cfg).unwrap().as_bytes());
        let ctx = egui::Context::default();
        let app = App::new(&ctx, Session::new(dir.store()), Some("o-programu"));
        let restart = app.restart_slot();
        let mut ui = Ui { ctx, app, time: 0.0, texts: Vec::new(), commands: Vec::new(), restart, net: Fake::default(), bench: dir };
        for _ in 0..200 {
            if !safety::backups(&ui.app.session().store).is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        ui.settle();
        assert!(ui.sees("O programu") && !ui.sees("Preveri zdaj") && !ui.sees(PILL));
    }
}
