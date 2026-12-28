//! Obris nalepke za kozarec, ki se navzdol širi: trapez z zaobljenimi vogali, katerega zgornji in
//! spodnji rob sta loka s sredino nižje od koncev, po želji z okroglo izboklino zgoraj na sredini.
use crate::template::{num, Shape, MAX_LABEL_MM};
use std::f64::consts::PI;
use std::fmt::Write;

/// Nagib vsake stranice od navpičnice (stopinje); zgoraj je nalepka ožja.
pub const JAR_SIDE_DEG: f64 = 3.16;
/// Središče izbokline je za ta del njenega polmera pod vrhom okvirja brez izbokline.
const BUMP_DEPTH: f64 = 0.34;
/// Plitvejši lok od tega (mm) je ravna črta, manjše izbokline ni.
const FLAT_MM: f64 = 0.005;
/// Točke mnogokotnika po odsekih obrisa: vogal, rob, izboklina, rob, vogal, stranica, vogal, rob,
/// vogal, stranica. Število je vedno enako, zato se točke dveh zamaknjenih obrisov ujemajo.
const STEPS: [usize; 10] = [16, 32, 64, 32, 16, 1, 16, 64, 16, 1];

type Point = (f64, f64);

/// Odmiki navznoter: (zgoraj, spodaj, stranici).
type Inset = (f64, f64, f64);

/// Zgornji ali spodnji rob: lok s središčem na osi nad robom ali vodoravna črta.
#[derive(Clone, Copy, Debug)]
struct Edge {
    /// višina na osi (najnižja točka)
    mid: f64,
    /// polmer; `None` = ravna črta
    r: Option<f64>,
}

impl Edge {
    fn new(mid: f64, chord: f64, sag: f64) -> Edge {
        Edge { mid, r: (sag >= FLAT_MM).then(|| (chord * chord / 4.0 + sag * sag) / (2.0 * sag)) }
    }
    /// Vzporednica, `d` mm nižje.
    fn down(self, d: f64) -> Edge {
        Edge { mid: self.mid + d, r: self.r.map(|r| r + d) }
    }
    /// Smer od središča loka proti točki (navzdol, če je rob raven).
    fn away(self, p: Point) -> Point {
        let Some(r) = self.r else { return (0.0, 1.0) };
        let (x, y) = (p.0, p.1 - self.mid + r);
        let len = x.hypot(y).max(1e-9);
        (x / len, y / len)
    }
}

/// Odsek obrisa; lok ima središče, polmer, začetni kot in zasuk (+ = v smeri urinega kazalca).
#[derive(Clone, Copy, Debug)]
struct Segment {
    from: Point,
    to: Point,
    arc: Option<(Point, f64, f64, f64)>,
}

impl Segment {
    fn line(from: Point, to: Point) -> Segment {
        Segment { from, to, arc: None }
    }
    fn arc(from: Point, to: Point, c: Point, r: f64, clockwise: bool) -> Segment {
        // prazen odsek; točka morda sploh ne leži na tem krogu
        if from == to {
            return Segment::line(from, to);
        }
        let angle = |p: Point| (p.1 - c.1).atan2(p.0 - c.0);
        let turn = if clockwise { angle(to) - angle(from) } else { angle(from) - angle(to) }.rem_euclid(2.0 * PI);
        // skoraj cel krog je zaokrožitvena napaka praznega loka
        let turn = if turn > 2.0 * PI - 1e-6 { 0.0 } else { turn };
        Segment { from, to, arc: Some((c, r, angle(from), if clockwise { turn } else { -turn })) }
    }
    fn on_edge(e: Edge, from: Point, to: Point, clockwise: bool) -> Segment {
        match e.r {
            Some(r) if r > 0.0 => Segment::arc(from, to, (0.0, e.mid - r), r, clockwise),
            _ => Segment::line(from, to),
        }
    }
    fn at(&self, u: f64) -> Point {
        match self.arc {
            _ if u <= 0.0 => self.from,
            Some((c, r, a, turn)) => {
                let t = a + turn * u;
                (c.0 + r * t.cos(), c.1 + r * t.sin())
            }
            None => (self.from.0 + (self.to.0 - self.from.0) * u, self.from.1 + (self.to.1 - self.from.1) * u),
        }
    }
}

/// Geometrija nalepke za kozarec. Notranje mere so od izhodišča elementov (sredina okvirja BREZ
/// izbokline, y navzdol), obrisi pa v koordinatah strani: izhodišče je tam v (`cx`, `cy`).
#[derive(Clone, Copy, Debug)]
pub struct Jar {
    /// izhodišče elementov na strani s prelivom; izboklina stran podaljša samo navzgor
    pub cx: f64,
    pub cy: f64,
    pub page_w: f64,
    pub page_h: f64,
    pub width: f64,
    pub height: f64,
    pub corner_r: f64,
    /// 0 = brez izbokline
    pub bump_r: f64,
    top: Edge,
    bottom: Edge,
    /// polovična širina pri spodnjih vogalih, njihova višina in nagib stranice
    half: f64,
    low: f64,
    tan: f64,
}

impl Jar {
    /// Mere iz datoteke so nezaupljive. Kjer se ne izidejo (zelo ozka in visoka nalepka, izboklina, ki
    /// se roba ne dotika), se zmanjša nagib, vogal ali izboklina.
    pub fn new(width: f64, height: f64, top_sag: f64, bottom_sag: f64, corner_r: f64, bump_r: f64, bleed: f64) -> Jar {
        let (w, h) = (num(width, 1.0, MAX_LABEL_MM, 60.0), num(height, 1.0, MAX_LABEL_MM, 60.0));
        let sag = |v: f64| Some(num(v, 0.0, h / 4.0, 0.0)).filter(|s| *s >= FLAT_MM).unwrap_or(0.0);
        let bleed = num(bleed, 0.0, 50.0, 0.0);
        let (hw, hh) = (w / 2.0, h / 2.0);
        let bottom_sag = sag(bottom_sag).min(hw / 2.0);
        let low = hh - bottom_sag;
        // zgornji rob ostane širok vsaj 60 % spodnjega
        let tan = JAR_SIDE_DEG.to_radians().tan().min(0.4 * hw / (low + hh));
        let top_half = hw - (low + hh) * tan;
        let top_sag = sag(top_sag).min(top_half / 2.0);
        let mut g = Jar {
            cx: hw + bleed,
            cy: hh + bleed,
            page_w: 2.0 * (hw + bleed),
            page_h: 2.0 * (hh + bleed),
            width: w,
            height: h,
            corner_r: num(corner_r, 0.0, w.min(h) / 4.0, 0.0),
            bump_r: 0.0,
            top: Edge::new(top_sag - hh, 2.0 * top_half, top_sag),
            bottom: Edge::new(hh, 2.0 * hw, bottom_sag),
            half: hw,
            low,
            tan,
        };
        for _ in 0..60 {
            if g.fits(0.0) {
                break;
            }
            g.corner_r *= 0.9;
        }
        if !g.fits(0.0) {
            g.corner_r = 0.0;
        }
        let mut bump = num(bump_r, 0.0, w / 3.0, 0.0);
        while bump >= FLAT_MM {
            g.bump_r = bump;
            if g.bump((0.0, 0.0, 0.0)).is_some() {
                break;
            }
            g.bump_r = 0.0;
            // preširoka izboklina se zmanjša, tista, ki se roba ne dotika, odpade
            if bump * (1.0 + BUMP_DEPTH) <= top_sag {
                break;
            }
            bump *= 0.95;
        }
        g.cy += g.bump_above();
        g.page_h += g.bump_above();
        g
    }

    /// Geometrija oblike nalepke; `None` za druge oblike.
    pub fn of(shape: &Shape) -> Option<Jar> {
        match *shape {
            Shape::Jar { width, height, top_sag, bottom_sag, corner_r, bump_r, bleed } => {
                Some(Jar::new(width, height, top_sag, bottom_sag, corner_r, bump_r, bleed))
            }
            _ => None,
        }
    }

    /// Koliko izboklina sega nad okvir brez nje (mm).
    pub fn bump_above(&self) -> f64 {
        self.bump_r * (1.0 - BUMP_DEPTH)
    }

    /// Širina in višina reza, skupaj z izboklino.
    pub fn size(&self) -> (f64, f64) {
        (self.width, self.height + self.bump_above())
    }

    /// Koliko je rez na osi nižje od vrha okvirja z izboklino.
    pub fn top_at_axis(&self) -> f64 {
        if self.bump_r > 0.0 { 0.0 } else { self.top.mid + self.height / 2.0 }
    }

    /// Linija reza (SVG pot v koordinatah strani).
    pub fn cut(&self) -> String {
        self.grown(0.0)
    }

    /// Vzporednica reza, `d` mm navzven (negativno = navznoter).
    pub fn grown(&self, d: f64) -> String {
        self.inset_path((-d, -d, -d))
    }

    /// Vzporednica kot zaprt mnogokotnik v smeri urinega kazalca od levega zgornjega vogala (prva točka
    /// ni ponovljena).
    pub fn points(&self, d: f64) -> Vec<Point> {
        self.inset_points((-d, -d, -d))
    }

    /// Ali po odmiku `d` mm navznoter od nalepke še kaj ostane.
    pub fn fits(&self, d: f64) -> bool {
        self.holds((d, d, d))
    }

    pub(crate) fn inset_path(&self, inset: Inset) -> String {
        let mut out = String::new();
        let p = |q: Point| format!("{:.3},{:.3}", self.cx + q.0, self.cy + q.1);
        for s in self.segments(inset) {
            if out.is_empty() {
                out = format!("M{}", p(s.from));
            }
            if (s.to.0 - s.from.0).hypot(s.to.1 - s.from.1) < 5e-4 {
                continue;
            }
            let _ = match s.arc {
                Some((_, r, _, turn)) if r >= 5e-4 => {
                    write!(out, " A{r:.3},{r:.3} 0 {} {} {}", u8::from(turn.abs() > PI), u8::from(turn > 0.0), p(s.to))
                }
                _ => write!(out, " L{}", p(s.to)),
            };
        }
        out.push_str(" Z");
        out
    }

    pub(crate) fn inset_points(&self, inset: Inset) -> Vec<Point> {
        let segments = self.segments(inset);
        let points = segments.iter().zip(STEPS).flat_map(|(s, n)| (0..n).map(move |i| s.at(i as f64 / n as f64)));
        points.map(|(x, y)| (self.cx + x, self.cy + y)).collect()
    }

    /// Notranja širina na višini `y` od izhodišča, brez izbokline; 0 zunaj okvirja. Ob zgornjem robu, kjer
    /// je sredina že zunaj loka, je to razdalja med vogaloma.
    pub fn width_at(&self, y: f64) -> f64 {
        let hh = self.height / 2.0;
        if !(-hh..=hh).contains(&y) {
            return 0.0;
        }
        let zero = (0.0, 0.0, 0.0);
        let r = self.corner_r;
        let round = |p: Point| p.0 + (r * r - (y - p.1).powi(2)).max(0.0).sqrt();
        let mut half = self.side_x(y, 0.0);
        if let (Some(a), Some(b)) = (self.corner(self.top, zero, r, true), self.corner(self.bottom, zero, r, false)) {
            let lift = r * self.sin_cos().0;
            if y < a.1 - lift {
                half = half.min(round(a));
            }
            if y > b.1 - lift {
                let tangent = b.1 + r * self.bottom.away(b).1;
                half = half.min(if y <= tangent { round(b) } else { self.bottom_half(y) });
            }
        }
        2.0 * half.max(0.0)
    }

    /// Širina izbokline na višini `y`; 0, kjer je ni.
    pub(crate) fn bump_width_at(&self, y: f64) -> f64 {
        2.0 * (self.bump_r.powi(2) - (y - self.bump_y()).powi(2)).max(0.0).sqrt()
    }

    /// Prostor za ravno vrstico na višini `y`: nad zgornjim robom širina izbokline, sicer nalepke.
    pub(crate) fn text_width_at(&self, y: f64) -> f64 {
        if self.bump_r > 0.0 && y < self.top.mid { self.bump_width_at(y) } else { self.width_at(y) }
    }

    /// Levi rob reza na višini `y` od izhodišča, v koordinatah strani.
    pub(crate) fn left_at(&self, y: f64) -> f64 {
        self.cx - self.width_at(y) / 2.0
    }

    // ---------- sestava ----------

    fn bump_y(&self) -> f64 {
        BUMP_DEPTH * self.bump_r - self.height / 2.0
    }

    fn sin_cos(&self) -> (f64, f64) {
        self.tan.atan().sin_cos()
    }

    /// Desna stranica, pomaknjena za `d` navznoter.
    fn side_x(&self, y: f64, d: f64) -> f64 {
        self.half - (self.low - y) * self.tan - d / self.sin_cos().1
    }

    /// Polovica spodnjega loka na višini `y`.
    fn bottom_half(&self, y: f64) -> f64 {
        let u = y - self.bottom.mid;
        self.bottom.r.map_or(0.0, |r| (-u * (2.0 * r + u)).max(0.0).sqrt())
    }

    /// Kjer se desna stranica (pomaknjena za `d` navznoter) sreča z robom.
    fn meet(&self, e: Edge, d: f64) -> Option<Point> {
        let x0 = self.side_x(e.mid, d);
        let Some(r) = e.r else { return Some((x0, e.mid)) };
        let b = r + x0 * self.tan;
        let root = b * b - (1.0 + self.tan * self.tan) * x0 * x0;
        if r <= 0.0 || b <= 0.0 || root < 0.0 {
            return None;
        }
        // oblika brez odštevanja velikih števil (polmer plitvega loka je ogromen)
        let y = e.mid - x0 * x0 / (b + root.sqrt());
        Some((self.side_x(y, d), y))
    }

    /// Središče zaokrožitve desnega vogala s polmerom `r`: enako daleč od stranice in roba.
    fn corner(&self, e: Edge, (top, bottom, side): Inset, r: f64, upper: bool) -> Option<Point> {
        self.meet(e.down(if upper { top + r } else { -bottom - r }), side + r)
    }

    /// Polmer vogala po odmiku.
    fn rounding(&self, (top, bottom, side): Inset) -> f64 {
        (self.corner_r - top.max(bottom).max(side)).max(0.0)
    }

    fn holds(&self, inset: Inset) -> bool {
        const LEAST: f64 = 0.02;
        let r = self.rounding(inset);
        let (Some(a), Some(b)) = (self.corner(self.top, inset, r, true), self.corner(self.bottom, inset, r, false)) else { return false };
        let least = LEAST * self.width.min(self.height);
        a.0 > least && b.0 > least && a.1 < b.1 && self.top.mid + inset.0 + least < self.bottom.mid - inset.1
    }

    /// Največji del odmika, pri katerem od nalepke še kaj ostane.
    fn safe_inset(&self, inset: Inset) -> Inset {
        let f = |v: f64| num(v, -MAX_LABEL_MM, MAX_LABEL_MM, 0.0);
        let inset = (f(inset.0), f(inset.1), f(inset.2));
        let part = |k: f64| (inset.0 * k, inset.1 * k, inset.2 * k);
        if self.holds(inset) {
            return inset;
        }
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..40 {
            let k = (lo + hi) / 2.0;
            if self.holds(part(k)) { lo = k } else { hi = k }
        }
        part(lo)
    }

    /// Izboklina po odmiku: polmer in desna točka, kjer se obris z nje nadaljuje; `None`, če je ni.
    /// Drugi podatek pove, ali se nadaljuje po zgornjem robu (sicer kar po zaokrožitvi vogala).
    fn bump(&self, inset: Inset) -> Option<(f64, Point, bool)> {
        let r = self.bump_r - inset.0;
        if self.bump_r <= 0.0 || r <= 0.0 {
            return None;
        }
        let (y, edge, rc) = (self.bump_y(), self.top.down(inset.0), self.rounding(inset));
        let p = self.corner(self.top, inset, rc, true)?;
        let depth = y - edge.mid;
        let alive = edge.r.is_none_or(|e| e > 0.0);
        if alive && depth.abs() < r {
            let jy = edge.mid + edge.r.map_or(0.0, |e| (depth * depth - r * r) / (2.0 * (e + depth)));
            // stik mora res obstajati in biti na spodnji polovici kroga roba
            let meets = (jy - y).abs() < r && edge.r.is_none_or(|e| edge.mid - jy < e);
            let j = ((r * r - (jy - y).powi(2)).max(0.0).sqrt(), jy);
            if meets && j.0 <= p.0 - rc * edge.away(p).0 {
                return Some((r, j, true));
            }
        }
        // pri velikem prelivu izboklina prekrije rob do vogala; navznoter tega ni
        if inset.0 >= 0.0 {
            return None;
        }
        let (dx, dy) = (p.0, p.1 - y);
        let far = dx.hypot(dy);
        if far >= r + rc || far <= (r - rc).abs() {
            return None;
        }
        let a = (r * r - rc * rc + far * far) / (2.0 * far);
        let h = (r * r - a * a).max(0.0).sqrt();
        Some((r, ((a * dx + h * dy) / far, y + (a * dy - h * dx) / far), false))
    }

    /// Deset odsekov obrisa v smeri urinega kazalca od leve stranice (glej `STEPS`); prazni imajo enaki
    /// krajišči. Mere so od izhodišča elementov.
    fn segments(&self, inset: Inset) -> [Segment; 10] {
        let inset = self.safe_inset(inset);
        let r = self.rounding(inset);
        let (top, bottom) = (self.top.down(inset.0), self.bottom.down(-inset.1));
        let a = self.corner(self.top, inset, r, true).unwrap_or_default();
        let b = self.corner(self.bottom, inset, r, false).unwrap_or_default();
        let (sin, cos) = self.sin_cos();
        let beside = |p: Point| (p.0 + r * cos, p.1 - r * sin);
        let (up, down) = (top.away(a), bottom.away(b));
        let foot = (b.0 + r * down.0, b.1 + r * down.1);
        let mut head = (a.0 - r * up.0, a.1 - r * up.1);
        let left = |p: Point| (-p.0, p.1);
        let bump = self.bump(inset);
        // točka, v kateri se konča zgornji rob ob izboklini oziroma na osi
        let mut inner = (0.0, top.mid);
        if let Some((_, j, on_edge)) = bump {
            inner = j;
            if !on_edge {
                head = j;
            }
        } else if top.r.is_some_and(|e| e <= 0.0) {
            // preliv, večji od polmera loka: vogala se srečata na osi
            inner = (0.0, a.1 - (r * r - a.0 * a.0).max(0.0).sqrt());
            head = inner;
        }
        let hill = match bump {
            Some((br, j, _)) => Segment::arc(left(j), j, (0.0, self.bump_y()), br, true),
            None => Segment::line(inner, inner),
        };
        [
            Segment::arc(left(beside(a)), left(head), left(a), r, true),
            Segment::on_edge(top, left(head), left(inner), false),
            hill,
            Segment::on_edge(top, inner, head, false),
            Segment::arc(head, beside(a), a, r, true),
            Segment::line(beside(a), beside(b)),
            Segment::arc(beside(b), foot, b, r, true),
            Segment::on_edge(bottom, foot, left(foot), true),
            Segment::arc(left(foot), left(beside(b)), left(b), r, true),
            Segment::line(left(beside(b)), left(beside(a))),
        ]
    }
}
