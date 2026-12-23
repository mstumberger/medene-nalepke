//! Pregled datoteke SVG, preden jo dobi razčlenjevalnik: entitete, gnezdenje, število elementov
//! po razvitju sklicev (`use`, maske, vzorci, oznake) in vrednosti filtrov, ki bi izris ustavile.
use roxmltree::{Document, Node, ParsingOptions};
use std::collections::HashMap;

const MAX_DEPTH: usize = 64;
const MAX_ELEMENTS: usize = 100_000;
/// Največ elementov po razvitju vseh sklicev.
const MAX_EXPANDED: u64 = 200_000;
const SMALL_DEF: u64 = 20;
const MAX_ENTITIES: usize = 64;
const MAX_ENTITY_CHARS: usize = 200;
const MAX_ENTITY_BYTES: usize = 5 * 1024 * 1024;

const BAD: &str = "Datoteke SVG ni mogoče prebrati.";
const HOSTILE: &str = "Datoteka SVG je preveč zapletena ali sumljiva, zato je nismo uvozili.";

pub struct Checked<'a> {
    pub text: &'a str,
    pub has_text: bool,
}

pub fn check(bytes: &[u8]) -> Result<Checked<'_>, String> {
    if bytes.len() as u64 > super::MAX_IMPORT_BYTES {
        return Err("Datoteka je prevelika (največ 10 MB).".into());
    }
    // stisnjen .svgz se lahko razpihne v gigabajte
    if bytes.starts_with(&[0x1f, 0x8b]) {
        return Err("Stisnjenih datotek .svgz ne beremo. Shrani kot navaden SVG.".into());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| BAD)?;
    entities(text)?;
    depth(text)?;
    let options = ParsingOptions { allow_dtd: true, nodes_limit: 1_000_000 };
    let doc = Document::parse_with_options(text, options).map_err(|_| BAD)?;
    if doc.root_element().tag_name().name() != "svg" {
        return Err(BAD.into());
    }
    let mut elements = 0usize;
    let mut has_text = false;
    for n in doc.descendants().filter(Node::is_element) {
        elements += 1;
        has_text |= n.tag_name().name() == "text";
        filter_values(n)?;
    }
    if elements > MAX_ELEMENTS || expanded(&doc) > MAX_EXPANDED {
        return Err(HOSTILE.into());
    }
    Ok(Checked { text, has_text })
}

/// Entitete smejo biti le kratki nizi brez znakov `<` in `&` (tako jih piše Illustrator).
fn entities(text: &str) -> Result<(), String> {
    let mut rest = text;
    let mut declared: Vec<(&str, usize)> = Vec::new();
    while let Some(at) = rest.find("<!ENTITY") {
        rest = &rest[at + "<!ENTITY".len()..];
        let body = rest.trim_start();
        let name = body.split(char::is_whitespace).next().unwrap_or("");
        let value = body[name.len()..].trim_start();
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
        let quote = quote.ok_or(HOSTILE)?;
        let value = value[1..].split_once(quote).ok_or(HOSTILE)?.0;
        if name == "%" || value.len() > MAX_ENTITY_CHARS || value.contains(['<', '&', '%']) || declared.len() >= MAX_ENTITIES {
            return Err(HOSTILE.into());
        }
        declared.push((name, value.len()));
    }
    let grown: usize = declared.iter().map(|(name, len)| text.matches(&format!("&{name};")).count().saturating_mul(*len)).sum();
    if grown > MAX_ENTITY_BYTES {
        return Err(HOSTILE.into());
    }
    Ok(())
}

/// Globina oznak, brez razčlenjevalnika (ta in usvg se v globino spuščata rekurzivno).
fn depth(text: &str) -> Result<(), String> {
    let b = text.as_bytes();
    let (mut i, mut deep) = (0, 0usize);
    let skip = |from: usize, end: &str| text[from..].find(end).map(|p| from + p + end.len()).ok_or(BAD);
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        if b[i..].starts_with(b"<!--") {
            i = skip(i + 4, "-->")?;
        } else if b[i..].starts_with(b"<![CDATA[") {
            i = skip(i + 9, "]]>")?;
        } else if b[i..].starts_with(b"<?") {
            i = skip(i + 2, "?>")?;
        } else if b[i..].starts_with(b"<!") {
            // DOCTYPE z notranjim delom: preskoči do "]>" ali do prvega ">"
            let open = text[i..].find(['[', '>']).map(|p| i + p).ok_or(BAD)?;
            i = if b[open] == b'[' { skip(skip(open, "]")?, ">")? } else { open + 1 };
        } else {
            let closing = b.get(i + 1) == Some(&b'/');
            // konec oznake, pri čemer `>` v narekovajih ne šteje
            let (mut j, mut quote) = (i + 1, 0u8);
            while j < b.len() && (quote != 0 || b[j] != b'>') {
                match b[j] {
                    c @ (b'"' | b'\'') if quote == 0 => quote = c,
                    c if c == quote => quote = 0,
                    _ => {}
                }
                j += 1;
            }
            if closing {
                deep = deep.saturating_sub(1);
            } else if b[j - 1] != b'/' {
                deep += 1;
                if deep > MAX_DEPTH {
                    return Err(HOSTILE.into());
                }
            }
            i = j + 1;
        }
    }
    Ok(())
}

fn filter_values(n: Node) -> Result<(), String> {
    let largest = |name: &str| {
        n.attribute(name).map_or(0.0, |v| {
            v.split([' ', ',']).filter_map(|x| x.parse::<f64>().ok()).map(f64::abs).fold(0.0, f64::max)
        })
    };
    let bad = match n.tag_name().name() {
        "feMorphology" => largest("radius") > 100.0,
        "feTurbulence" => largest("numOctaves") > 10.0,
        "feConvolveMatrix" => largest("order") > 10.0,
        "feGaussianBlur" => largest("stdDeviation") > 1000.0,
        _ => false,
    };
    if bad {
        return Err(HOSTILE.into());
    }
    Ok(())
}

/// Imena v `url(#ime)`.
fn urls(value: &str) -> impl Iterator<Item = &str> {
    value.split("url(").skip(1).filter_map(|rest| {
        let inner = rest.split(')').next()?;
        inner.trim().trim_matches(['"', '\'']).strip_prefix('#')
    })
}

/// Ocena števila elementov, ko se vsi sklici razvijejo (tako kot jih razvije usvg). Brez rekurzije,
/// ker so verige sklicev lahko poljubno dolge.
fn expanded(doc: &Document) -> u64 {
    let all: Vec<Node> = doc.descendants().filter(Node::is_element).collect();
    let ids: HashMap<&str, usize> = all.iter().enumerate().filter_map(|(i, n)| Some((n.attribute("id")?, i))).collect();
    let index: HashMap<_, usize> = all.iter().enumerate().map(|(i, n)| (n.id(), i)).collect();
    // sklici iz <style> lahko veljajo za vsak element
    let styled: Vec<usize> = all
        .iter()
        .filter(|n| n.tag_name().name() == "style")
        .flat_map(|n| n.children().filter_map(|c| c.text()).flat_map(urls))
        .filter_map(|id| ids.get(id).copied())
        .collect();
    // (cilj, kolikokrat) za vsak element
    let edges: Vec<Vec<(usize, u64)>> = all
        .iter()
        .map(|n| {
            let mut out: Vec<(usize, u64)> = n.children().filter(Node::is_element).map(|c| (index[&c.id()], 1)).collect();
            for a in n.attributes() {
                // oznake (marker) se ponovijo na vsaki točki poti
                let times = if a.name().starts_with("marker") {
                    (n.attribute("d").or(n.attribute("points")).map_or(4, |d| d.len() / 2)) as u64 + 1
                } else {
                    1
                };
                let targets = urls(a.value()).chain((a.name() == "href").then(|| a.value().strip_prefix('#')).flatten());
                out.extend(targets.filter_map(|id| ids.get(id)).map(|&t| (t, times)));
                if a.name() == "style" && a.value().contains("marker") {
                    let times = n.attribute("d").map_or(4, |d| d.len() / 2) as u64 + 1;
                    out.extend(urls(a.value()).filter_map(|id| ids.get(id)).map(|&t| (t, times)));
                }
            }
            out
        })
        .collect();
    let mut cost: Vec<Option<u64>> = vec![None; all.len()];
    let mut open = vec![false; all.len()];
    let count = |root: usize, cost: &mut Vec<Option<u64>>, open: &mut Vec<bool>| {
        let mut stack = vec![root];
        while let Some(&i) = stack.last() {
            if cost[i].is_some() {
                stack.pop();
                continue;
            }
            if !open[i] {
                open[i] = true;
                // odprti (krog sklicev) se ne obiščejo še enkrat
                stack.extend(edges[i].iter().map(|e| e.0).filter(|&t| !open[t] && cost[t].is_none()));
                continue;
            }
            let sum = edges[i].iter().fold(1u64, |s, &(t, times)| s.saturating_add(cost[t].unwrap_or(0).saturating_mul(times)));
            cost[i] = Some(sum.min(MAX_EXPANDED + 1));
            stack.pop();
        }
        cost[root].unwrap_or(0)
    };
    let total = count(0, &mut cost, &mut open);
    // majhne definicije (preliv, izrez z nekaj liki) se ne štejejo: Illustrator jih navaja v razredih
    let extra = styled.iter().fold(0u64, |s, &t| s.saturating_add(count(t, &mut cost, &mut open).saturating_sub(SMALL_DEF)));
    total.saturating_add(extra.saturating_mul(if styled.is_empty() { 0 } else { all.len() as u64 }))
}
