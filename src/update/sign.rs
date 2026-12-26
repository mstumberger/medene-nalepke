//! Podpis izdaje. Podpisan je ves seznam vsot `SHA256SUMS.txt` (Ed25519, RFC 8032), njegova prva
//! vrstica pa pove različico. Tako stare, pravilno podpisane izdaje ni mogoče ponuditi kot nove.
use super::check::Version;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use ed25519_dalek::{Signature, VerifyingKey};

/// Javni ključ (PEM, kot ga zapiše `openssl pkey -pubout`). Dokler v datoteki piše »NI KLJUCA«,
/// se ne namesti nobena posodobitev.
pub const KEY_FILE: &str = include_str!("javni-kljuc.txt");
/// Vsebina datoteke brez ključa.
pub const NO_KEY: &str = "NI KLJUCA";

pub const MAX_SUMS: u64 = 8 * 1024;
/// Prva vrstica podpisanega seznama je `# medene-nalepke v1.0.3`.
const HEAD: &str = "# medene-nalepke ";
const MAX_FILES: usize = 32;
/// Začetek ključa Ed25519 v zapisu DER (RFC 8410); sledi mu 32 bajtov ključa.
const DER_HEAD: [u8; 12] = [0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00];

pub struct PublicKey(VerifyingKey);

pub fn built_in_key() -> Option<PublicKey> {
    PublicKey::from_pem(KEY_FILE)
}

impl PublicKey {
    /// Natanko en javni ključ Ed25519; vse drugo (tudi šibek ključ) je `None`.
    pub fn from_pem(text: &str) -> Option<PublicKey> {
        let body = text.trim().strip_prefix("-----BEGIN PUBLIC KEY-----")?.strip_suffix("-----END PUBLIC KEY-----")?;
        let der = BASE64.decode(body.trim()).ok()?;
        let raw: [u8; 32] = der.strip_prefix(&DER_HEAD)?.try_into().ok()?;
        let key = VerifyingKey::from_bytes(&raw).ok()?;
        (!key.is_weak()).then_some(PublicKey(key))
    }

    pub fn verify(&self, text: &[u8], signature: &[u8]) -> bool {
        Signature::from_slice(signature).is_ok_and(|s| self.0.verify_strict(text, &s).is_ok())
    }
}

/// Podpisana različica in vsota datoteke `asset`. Bere se šele po preverjenem podpisu, pa vseeno
/// strogo: vsaka nepričakovana vrstica zavrne ves seznam.
pub fn read_sums(text: &[u8], asset: &str) -> Option<(Version, [u8; 32])> {
    let text = std::str::from_utf8(text).ok()?.strip_suffix('\n')?;
    let (head, rest) = text.split_once('\n')?;
    let version = Version::parse_tag(head.strip_prefix(HEAD)?)?;
    let mut names: Vec<&str> = Vec::new();
    let mut found = None;
    for line in rest.split('\n') {
        let (sum, name) = line.split_once("  ")?;
        let plain = !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
        if !plain || names.contains(&name) || names.len() >= MAX_FILES {
            return None;
        }
        names.push(name);
        let sum = digest(sum)?;
        if name == asset {
            found = Some(sum);
        }
    }
    Some((version, found?))
}

/// 64 malih šestnajstiških znakov.
fn digest(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 || !hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }
    let mut out = [0; 32];
    for (byte, pair) in out.iter_mut().zip(hex.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}
