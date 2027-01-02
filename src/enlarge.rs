//! Povečanje številk neto količine na predpisano višino, ne da bi se količina dotaknila sosedov.
//!
//! Prekrivanje se preverja na narisanih plasteh (točke, ne okvirji besedila), zato velja tudi za
//! besedilo v loku, slike in okvirje. Če za večje številke ni prostora, se vrstica s količino malo
//! premakne, sosednji vrstici nad njo in pod njo pa odmakneta; če tudi to ne zadošča, dizajn ostane,
//! kakršen je.
use crate::config::TemplateEntry;
use crate::model::Fields;
use crate::output::rasterize;
use crate::render::{render, text_fit, Geom, Options, Rendered};
use crate::rules::{check_label, grams, min_digit_height, Finding, Level, Topic};
use crate::template::{Element, Place, Shape, Template, TextEl};
use std::path::Path;

/// Točk na milimeter pri preverjanju prekrivanja.
const PX_PER_MM: f64 = 8.0;
/// Najmanjši razmik med količino in sosedi (točke, to je približno 0,4 mm).
const GAP_PX: usize = 3;
/// Na predtiskani nalepki so lege izmerjene in že same tesne, zato se besedila le ne smejo dotikati.
const PREPRINTED_GAP_PX: usize = 1;
/// Najvišje predpisane številke, za katere so predtiskane nalepke narejene (do 1 kg).
const PREPRINTED_DIGITS_MM: f64 = 4.0;
/// Razmik med odmaknjenim sosedom in tistim za njim (0,5 mm).
const NEIGHBOUR_GAP_PX: usize = 4;
/// Največji premik vrstice in korak premikanja (mm).
const MAX_ROW_MM: f64 = 1.5;
const MAX_NEIGHBOUR_MM: f64 = 1.0;
const STEP_MM: f64 = 0.25;
/// Kako se vrstica s količino zoži, če pri polni širini ni prostora.
const NARROWER: [f64; 4] = [1.0, 0.95, 0.9, 0.85];
/// Točka šteje za narisano od te prekrivnosti naprej.
const INK: u8 = 48;

/// Narisane točke plasti, po 64 v eni besedi; vrstica ima `row` besed.
#[derive(Clone)]
struct Mask {
    row: usize,
    bits: Vec<u64>,
}

impl Mask {
    /// Samo plast `keep` dizajna; druge ostanejo skrite, da vezave med plastmi (sidro čebelic) veljajo.
    fn layer(t: &Template, f: &Fields, assets: Option<&Path>, keep: usize) -> Option<Mask> {
        if !t.elements[keep].visible || t.elements[keep].opacity <= 0.0 {
            return None;
        }
        let mut one = t.clone();
        for (i, l) in one.elements.iter_mut().enumerate() {
            l.visible = i == keep;
        }
        Mask::of(&draw(&one, f, assets).svg(false))
    }

    /// Rob nalepke: črta po liniji reza.
    fn edge(r: &Rendered) -> Option<Mask> {
        Mask::of(&format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{0}mm" height="{1}mm" viewBox="0 0 {0} {1}"><path d="{2}" fill="none" stroke="#000" stroke-width="1"/></svg>"##,
            r.w, r.h, r.cut
        ))
    }

    fn of(svg: &str) -> Option<Mask> {
        let pm = rasterize(svg, PX_PER_MM, false).ok()?;
        let (w, row) = (pm.width() as usize, (pm.width() as usize).div_ceil(64));
        let mut bits = Vec::with_capacity(row * pm.height() as usize);
        for line in pm.data().chunks_exact(4 * w) {
            bits.extend(line.chunks(4 * 64).map(|part| part.chunks_exact(4).enumerate().fold(0u64, |word, (i, p)| word | u64::from(p[3] >= INK) << i)));
        }
        bits.iter().any(|b| *b != 0).then_some(Mask { row, bits })
    }

    /// Ista slika, razširjena za `px` točk.
    fn grown(&self, px: usize) -> Mask {
        let mut bits = self.bits.clone();
        for _ in 0..px {
            let old = bits.clone();
            for (i, b) in bits.iter_mut().enumerate() {
                let at = |j: Option<usize>| j.and_then(|j| old.get(j)).copied().unwrap_or(0);
                let left = if i % self.row > 0 { old[i - 1] >> 63 } else { 0 };
                let right = if i % self.row + 1 < self.row { old[i + 1] << 63 } else { 0 };
                *b |= old[i] << 1 | old[i] >> 1 | left | right | at(i.checked_sub(self.row)) | at(Some(i + self.row));
            }
        }
        Mask { row: self.row, bits }
    }

    fn touches(&self, other: &Mask) -> bool {
        self.bits.iter().zip(&other.bits).any(|(a, b)| a & b != 0)
    }

    /// (levo, desno, sredina po višini) v točkah
    fn span(&self) -> (usize, usize, f64) {
        let (mut x0, mut x1, mut y0, mut y1) = (usize::MAX, 0, usize::MAX, 0);
        for (i, b) in self.bits.iter().enumerate().filter(|(_, b)| **b != 0) {
            let (x, y) = (i % self.row * 64, i / self.row);
            (x0, x1) = (x0.min(x + b.trailing_zeros() as usize), x1.max(x + 63 - b.leading_zeros() as usize));
            (y0, y1) = (y0.min(y), y1.max(y));
        }
        (x0, x1, (y0 + y1) as f64 / 2.0)
    }
}

/// Največ predlaganih dizajnov.
const SUGGESTED: usize = 3;

/// Oznake dizajnov, na katerih je za številke te količine prostor (takoj ali po povečanju), najprej
/// dizajni enake oblike kot `current`. Predtiskanih ne predlaga: zanje je treba kupiti drugo polo.
pub fn designs_with_room(designs: &[TemplateEntry], current: &str, f: &Fields, assets: Option<&Path>) -> Vec<String> {
    let shape = designs.iter().find(|d| d.id == current).map(|d| std::mem::discriminant(&d.template.shape));
    let mut list: Vec<&TemplateEntry> = designs
        .iter()
        .filter(|d| d.id != current && d.template.overprint.is_none() && !d.template.quantity_by_hand() && d.template.group() == f.product.group())
        .collect();
    list.sort_by_key(|d| Some(std::mem::discriminant(&d.template.shape)) != shape);
    let has_room = |d: &&TemplateEntry| {
        let found = check_label(&d.template, f, &draw(&d.template, f, assets));
        let small = found.iter().any(|x| x.topic == Topic::Size && x.level == Level::Block);
        if small { enlarge_quantity(&mut d.template.clone(), f, assets) } else { !quantity_overlaps(&d.template, f, assets) }
    };
    list.into_iter().filter(has_room).take(SUGGESTED).map(|d| d.id.clone()).collect()
}

fn draw(t: &Template, f: &Fields, assets: Option<&Path>) -> Rendered {
    render(t, &f.values_for(t), &Options { assets_dir: assets.map(Path::to_path_buf), ..Default::default() })
}

fn gap(t: &Template) -> usize {
    if t.overprint.is_some() { PREPRINTED_GAP_PX } else { GAP_PX }
}

fn text(t: &Template, i: usize) -> Option<&TextEl> {
    match &t.elements[i].el {
        Element::Text(te) => Some(te),
        _ => None,
    }
}

fn is_quantity(t: &Template, i: usize) -> bool {
    text(t, i).is_some_and(|te| te.runs.iter().any(|r| r.text.contains("{kolicina}")))
}

/// Ali se količina dotika sosednjega besedila (vključno z najmanjšim razmikom)?
pub fn quantity_overlaps(t: &Template, f: &Fields, assets: Option<&Path>) -> bool {
    let masks = |quantity: bool| -> Vec<Mask> {
        (0..t.elements.len()).filter(|i| text(t, *i).is_some() && is_quantity(t, *i) == quantity).filter_map(|i| Mask::layer(t, f, assets, i)).collect()
    };
    let others = masks(false);
    masks(true).iter().map(|m| m.grown(gap(t))).any(|q| others.iter().any(|o| q.touches(o)))
}

/// Vrstico premakne za `dy` mm navzdol. `false`, če se tega besedila ne da premakniti naravnost.
fn shift(t: &mut Template, i: usize, dy: f64) -> bool {
    let amphora = matches!(t.shape, Shape::Amphora { .. });
    let Element::Text(te) = &mut t.elements[i].el else { return false };
    if dy == 0.0 {
        return true;
    }
    let tidy = |v: f64| (v * 1000.0).round() / 1000.0;
    match te.place {
        Place::Line | Place::Arc if amphora => te.d = tidy(if te.from_bottom { te.d - dy } else { te.d + dy }),
        Place::Line | Place::Arc if te.rotation == 0.0 => {
            te.y = tidy(te.y + dy);
            if te.fit_r > 0.0 {
                te.fit_y = tidy(te.fit_y + dy);
            }
        }
        _ => return false,
    }
    true
}

fn blocks(t: &Template, f: &Fields, r: &Rendered) -> Vec<Finding> {
    check_label(t, f, r).into_iter().filter(|x| x.level == Level::Block && x.topic != Topic::Size).collect()
}

/// Koliko vrstic je pomanjšanih, ker ne gredo v svojo širino.
fn squeezed(r: &Rendered) -> usize {
    r.warnings.iter().filter(|w| w.scale < 0.999).count()
}

/// Samo večje številke, brez premikanja. `None`, če ne gredo v svojo širino.
fn larger_digits(t: &Template, f: &Fields, assets: Option<&Path>, min: f64) -> Option<Template> {
    let mut new = t.clone();
    for _ in 0..4 {
        let r = draw(&new, f, assets);
        let p = r.prints.iter().filter(|p| p.quantity_height.is_some()).max_by(|a, b| a.quantity_height.unwrap_or(0.0).total_cmp(&b.quantity_height.unwrap_or(0.0)))?;
        let h = p.quantity_height.filter(|h| *h > 0.0)?;
        if r.warnings.iter().any(|w| w.scale < 0.999 && p.text.trim().starts_with(w.text.trim())) {
            return None;
        }
        if h >= min {
            return Some(new);
        }
        for layer in &mut new.elements {
            let Element::Text(te) = &mut layer.el else { continue };
            for run in te.runs.iter_mut().filter(|r| r.text.contains("{kolicina}")) {
                // na desetinko navzgor, kot v urejevalniku
                run.size = (run.size * min / h * 10.0).ceil() / 10.0;
            }
        }
    }
    None
}

fn steps(max: f64) -> Vec<f64> {
    (0..=(max / STEP_MM).round() as usize).map(|i| i as f64 * STEP_MM).collect()
}

/// Poveča številke neto količine na predpisano višino. `false`, če zanje na dizajnu ni prostora: takrat
/// dizajn ostane, kakršen je.
pub fn enlarge_quantity(t: &mut Template, f: &Fields, assets: Option<&Path>) -> bool {
    let Some(min) = grams(&f.quantity).map(min_digit_height) else { return false };
    if t.overprint.is_some() && min > PREPRINTED_DIGITS_MM {
        // med natisnjenimi besedami, ki jih program ne pozna, je prostor samo za običajne številke
        return false;
    }
    let Some(large) = larger_digits(t, f, assets, min) else { return false };
    if large == *t {
        return true;
    }
    match arrange(t, large, f, assets) {
        Some(new) => {
            *t = new;
            true
        }
        None => false,
    }
}

/// Najde najmanjši premik vrstic, pri katerem se količina ne dotika ničesar.
fn arrange(old: &Template, large: Template, f: &Fields, assets: Option<&Path>) -> Option<Template> {
    let n = old.elements.len();
    let rows: Vec<usize> = (0..n).filter(|i| is_quantity(old, *i)).collect();
    let layers: Vec<Option<Mask>> = (0..n).map(|i| Mask::layer(old, f, assets, i)).collect();
    let r = draw(old, f, assets);
    let edge = Mask::edge(&r);
    // česar se plast dotika že zdaj (ozadje, okvir okrog nje), ni ovira; besedilo je vedno
    let obstacles = |own: usize| -> Vec<(Option<usize>, &Mask)> {
        let Some(mine) = layers[own].as_ref().map(|m| m.grown(gap(old))) else { return Vec::new() };
        let around = layers.iter().enumerate().filter_map(|(i, m)| Some((Some(i), m.as_ref()?)));
        around
            .chain(edge.iter().map(|m| (None, m)))
            .filter(|(i, m)| i.map_or(true, |i| i != own && !rows.contains(&i)) && (i.is_some_and(|i| text(old, i).is_some()) || !mine.touches(m)))
            .collect()
    };
    // premakne se samo, če je količina na enem mestu
    let row = match rows[..] {
        [one] if old.overprint.is_none() && layers[one].is_some() => Some(one),
        _ => None,
    };
    // najbližji vrstici nad in pod količino
    let near = |below: bool| -> Option<usize> {
        let (x0, x1, y) = layers[row?].as_ref()?.span();
        let mut found: Vec<(f64, usize)> = (0..n)
            .filter(|i| Some(*i) != row && text(old, *i).is_some())
            .filter_map(|i| {
                let (a, b, c) = layers[i].as_ref()?.span();
                (a <= x1 && b >= x0 && (c > y) == below).then_some(((c - y).abs(), i))
            })
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        Some(found.first()?.1)
    };
    let (above, below) = (near(false), near(true));
    // premik soseda in njegova slika; brez premika ga ni treba preverjati
    let moved = |i: Option<usize>, sign: f64| -> Vec<(f64, Option<Mask>)> {
        let Some(i) = i else { return vec![(0.0, None)] };
        let fixed = obstacles(i);
        steps(MAX_NEIGHBOUR_MM)
            .into_iter()
            .map_while(|d| {
                let mut t = large.clone();
                if !shift(&mut t, i, sign * d) {
                    return None;
                }
                let mask = Mask::layer(&t, f, assets, i)?;
                let grown = mask.grown(NEIGHBOUR_GAP_PX);
                let free = d == 0.0 || !fixed.iter().any(|(_, m)| grown.touches(m));
                free.then_some((sign * d, Some(mask)))
            })
            .collect()
    };
    let (ups, downs) = (moved(above, -1.0), moved(below, 1.0));
    let (known, tight) = (blocks(old, f, &r), squeezed(&r));
    // česar se dotika količina, razen sosedov, ki se lahko odmakneta
    let others: Vec<(usize, Vec<&Mask>)> = rows
        .iter()
        .map(|q| (*q, obstacles(*q).into_iter().filter(|(i, _)| i.is_none() || (*i != above && *i != below)).map(|(_, m)| m).collect()))
        .collect();
    NARROWER.iter().find_map(|k| {
        let mut large = large.clone();
        let narrowed = row.is_some_and(|i| narrow(&mut large, i, *k, f, assets));
        if *k < 1.0 && !narrowed {
            return None;
        }
        let moves = free_moves(&large, f, assets, row, &others, &ups, &downs);
        moves.into_iter().find_map(|[dy, up, down]| {
            let mut t = large.clone();
            for (i, d) in [(row, dy), (above, up), (below, down)] {
                i.map(|i| shift(&mut t, i, d));
            }
            let r = draw(&t, f, assets);
            (squeezed(&r) <= tight && check_label(&t, f, &r).iter().all(|x| x.level != Level::Block || known.contains(x))).then_some(t)
        })
    })
}

/// Vrstico na ravni ali okrogli nalepki omeji na `k` njene širine: črke se zožijo, višina ostane.
fn narrow(t: &mut Template, i: usize, k: f64, f: &Fields, assets: Option<&Path>) -> bool {
    if !matches!(draw(t, f, assets).items.get(i), Some(Some(Geom::Box { .. }))) {
        return false;
    }
    let Some(w) = text_fit(t, i, &f.values_for(t)).map(|fit| fit.width) else { return false };
    if k >= 1.0 || !t.shape.is_centred() {
        return false;
    }
    let Element::Text(te) = &mut t.elements[i].el else { return false };
    te.max_width = (w * k * 100.0).floor() / 100.0;
    // ožji prostor velja tudi za besedilo, ki mu je širino nastavil uporabnik
    te.fit_width = te.fit_width.min(te.max_width);
    !te.no_condense && !te.no_fit
}

type Moved = [(f64, Option<Mask>)];

/// Premiki (količina, vrstica nad njo, vrstica pod njo), pri katerih se količina ne dotika ničesar;
/// najmanjši najprej.
fn free_moves(large: &Template, f: &Fields, assets: Option<&Path>, row: Option<usize>, others: &[(usize, Vec<&Mask>)], ups: &Moved, downs: &Moved) -> Vec<[f64; 3]> {
    let mut rests: Vec<f64> = if row.is_some() { steps(MAX_ROW_MM).into_iter().flat_map(|d| [d, -d]).collect() } else { vec![0.0] };
    rests.dedup();
    let mut free: Vec<(f64, [f64; 3])> = Vec::new();
    for dy in rests {
        // premiki so po velikosti: cenejše rešitve od najdene ni več
        if free.iter().any(|(cost, _)| *cost <= dy.abs()) {
            break;
        }
        let mut t = large.clone();
        if !row.map_or(true, |i| shift(&mut t, i, dy)) {
            continue;
        }
        let masks: Vec<Option<Mask>> = others.iter().map(|(q, _)| Mask::layer(&t, f, assets, *q).map(|m| m.grown(gap(large)))).collect();
        if others.iter().zip(&masks).any(|((_, around), mask)| mask.iter().any(|q| around.iter().any(|m| q.touches(m)))) {
            continue;
        }
        let first = |list: &Moved| list.iter().find(|(_, m)| !masks.iter().flatten().any(|q| m.iter().any(|m| q.touches(m)))).map(|(d, _)| *d);
        if let (Some(up), Some(down)) = (first(ups), first(downs)) {
            free.push((dy.abs() + 2.0 * (up.abs() + down.abs()), [dy, up, down]));
        }
    }
    free.sort_by(|a, b| a.0.total_cmp(&b.0));
    free.into_iter().map(|(_, m)| m).collect()
}
