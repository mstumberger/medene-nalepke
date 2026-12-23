//! Črtne kode: EAN-13 in EAN-8 (lastna izvedba) ter QR (knjižnica `qrcode`).
//! Vrnejo le moduli; risanje je v `render`.

/// Lihi (L) zapisi števk 0..9, 7 modulov; sodi (G) in desni (R) se iz njih izpeljejo.
const L: [u8; 10] = [0x0D, 0x19, 0x13, 0x3D, 0x23, 0x31, 0x2F, 0x3B, 0x37, 0x0B];
/// EAN-13: katere od šestih levih števk so zapisane kot G (1), glede na prvo števko.
const PARITY: [u8; 10] = [0x00, 0x0B, 0x0D, 0x0E, 0x13, 0x19, 0x1C, 0x15, 0x16, 0x1A];

/// Kontrolna števka EAN za niz števk brez nje.
pub fn check_digit(digits: &[u8]) -> u8 {
    let sum: u32 = digits.iter().rev().enumerate().map(|(i, &d)| d as u32 * if i % 2 == 0 { 3 } else { 1 }).sum();
    ((10 - sum % 10) % 10) as u8
}

/// Zakodirana koda EAN.
#[derive(Clone, Debug, PartialEq)]
pub struct Ean {
    /// vse števke skupaj s kontrolno
    pub digits: Vec<u8>,
    /// moduli brez mirnega roba; `true` = črta
    pub modules: Vec<bool>,
}

/// Mirni rob (moduli) levo in desno.
pub fn ean_quiet(len: usize) -> (usize, usize) {
    if len == 13 { (11, 7) } else { (7, 7) }
}

/// Zakodira EAN z `len` števkami (13 ali 8). Sprejme zapis brez kontrolne števke (jo izračuna)
/// ali z njo (jo preveri). Presledki in vezaji se ne upoštevajo.
pub fn ean(data: &str, len: usize) -> Result<Ean, String> {
    let name = if len == 13 { "EAN-13" } else { "EAN-8" };
    let mut digits = Vec::new();
    for c in data.chars().filter(|c| !matches!(c, ' ' | '-')) {
        let d = c.to_digit(10).ok_or_else(|| format!("{name} sme vsebovati samo števke."))?;
        digits.push(d as u8);
        if digits.len() > len {
            break;
        }
    }
    if digits.len() + 1 == len {
        digits.push(check_digit(&digits));
    } else if digits.len() != len {
        return Err(format!("{name} potrebuje {} ali {len} števk.", len - 1));
    } else if check_digit(&digits[..len - 1]) != digits[len - 1] {
        return Err(format!("{name}: kontrolna števka ni pravilna (pričakovana {}).", check_digit(&digits[..len - 1])));
    }
    let mut modules = Vec::new();
    let mut put = |bits: u8, n: u32| (0..n).rev().for_each(|i| modules.push(bits >> i & 1 == 1));
    let half = if len == 13 { 6 } else { 4 };
    let (parity, left) = if len == 13 { (PARITY[digits[0] as usize], &digits[1..7]) } else { (0, &digits[0..4]) };
    put(0b101, 3);
    for (i, &d) in left.iter().enumerate() {
        let l = L[d as usize];
        // G = desni zapis, prebran nazaj
        let g = (0..7).fold(0u8, |acc, b| acc | (((!l & 0x7F) >> b & 1) << (6 - b)));
        put(if parity >> (half - 1 - i) & 1 == 1 { g } else { l }, 7);
    }
    put(0b01010, 5);
    for &d in &digits[len - half..] {
        put(!L[d as usize] & 0x7F, 7);
    }
    put(0b101, 3);
    Ok(Ean { digits, modules })
}

/// Matrika QR: stranica v modulih in moduli po vrsticah (brez mirnega roba).
pub fn qr(data: &str) -> Result<(usize, Vec<bool>), String> {
    if data.is_empty() {
        return Err("Koda QR nima vsebine.".into());
    }
    let code = qrcode::QrCode::with_error_correction_level(data.as_bytes(), qrcode::EcLevel::M).map_err(|_| "Vsebina je za kodo QR predolga.".to_string())?;
    Ok((code.width(), code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect()))
}
