//! Serije: naraščajoča številka v besedilu (lot, količina ...).

/// Obseg številke v besedilu. Pri lotu oblike "L/<številka>/<leto>" je to številka, ne leto,
/// sicer zadnja skupina števk.
fn number_range(text: &str) -> Option<(usize, usize)> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let mut parts = text.split('/');
    if let (Some(prefix), Some(n), Some(year), None) = (parts.next(), parts.next(), parts.next(), parts.next()) {
        if digits(n) && digits(year) && year.len() == 4 {
            let start = prefix.len() + 1;
            return Some((start, start + n.len()));
        }
    }
    let end = text.rfind(|c: char| c.is_ascii_digit())? + 1;
    let start = text[..end].rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + text[i..].chars().next().map_or(1, char::len_utf8));
    Some((start, end))
}

/// Številko v besedilu poveča za `delta`; vodilne ničle ostanejo. `None`, če številke ni ali je prevelika.
pub fn increment(text: &str, delta: u64) -> Option<String> {
    let (start, end) = number_range(text)?;
    let old = &text[start..end];
    let n = old.parse::<u64>().ok()?.checked_add(delta)?;
    Some(format!("{}{n:0width$}{}", &text[..start], &text[end..], width = old.len()))
}
