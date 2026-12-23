//! Pero in urejanje točk lika. Točke so tu v mm na strani nalepke; v element se zapišejo
//! v merah njegovega okvirja.
use super::*;
use crate::template::{node_segments, normalize_nodes, MAX_NODES};

/// Lik med risanjem ali urejanjem.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PathEdit {
    pub nodes: Vec<Node>,
    pub closed: bool,
}

/// Ročica točke: pred njo ali za njo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    In,
    Out,
}

type P = (f64, f64);

fn arr(p: P) -> [f64; 2] {
    [p.0, p.1]
}

fn mix(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

impl PathEdit {
    /// Nova točka na koncu. Vrne njeno mesto (ob polnem liku zadnje).
    pub fn add(&mut self, p: P) -> usize {
        if self.nodes.len() < MAX_NODES && finite(&[p.0, p.1]) {
            self.nodes.push(Node::new(p.0, p.1));
        }
        self.nodes.len().saturating_sub(1)
    }

    /// Vlečenje ob postavljanju točke: simetrični ročici.
    pub fn drag_out(&mut self, i: usize, to: P) {
        let Some(n) = self.nodes.get_mut(i) else { return };
        if !finite(&[to.0, to.1]) {
            return;
        }
        n.hout = Some(arr(to));
        n.hin = Some([2.0 * n.x - to.0, 2.0 * n.y - to.1]);
    }

    /// Premik točke z ročicama vred.
    pub fn move_node(&mut self, i: usize, to: P) {
        let Some(n) = self.nodes.get_mut(i) else { return };
        if !finite(&[to.0, to.1]) {
            return;
        }
        let (dx, dy) = (to.0 - n.x, to.1 - n.y);
        for h in [&mut n.hin, &mut n.hout].into_iter().flatten() {
            *h = [h[0] + dx, h[1] + dy];
        }
        (n.x, n.y) = to;
    }

    /// Premik ročice. `smooth`: nasprotna ostane v isti smeri z enako dolžino, kot jo ima.
    pub fn move_handle(&mut self, i: usize, side: Side, to: P, smooth: bool) {
        let Some(n) = self.nodes.get_mut(i) else { return };
        if !finite(&[to.0, to.1]) {
            return;
        }
        let (x, y) = (n.x, n.y);
        let (this, other) = match side {
            Side::In => (&mut n.hin, &mut n.hout),
            Side::Out => (&mut n.hout, &mut n.hin),
        };
        *this = Some(arr(to));
        let len = (to.0 - x).hypot(to.1 - y);
        if let (true, Some(o)) = (smooth && len > 1e-9, other) {
            let k = (o[0] - x).hypot(o[1] - y) / len;
            *o = [x - (to.0 - x) * k, y - (to.1 - y) * k];
        }
    }

    /// Odstrani točko; dve morata ostati.
    pub fn remove(&mut self, i: usize) -> bool {
        if self.nodes.len() <= 2 || i >= self.nodes.len() {
            return false;
        }
        let removed = self.nodes.remove(i);
        // začetek obrisa preide na naslednjo točko
        if let Some(next) = self.nodes.get_mut(i).filter(|_| removed.start) {
            next.start = true;
        }
        true
    }

    /// Ostra točka dobi ročici vzdolž sosedov, gladka ju izgubi.
    pub fn toggle_smooth(&mut self, i: usize) {
        let n = self.nodes.len();
        if i >= n {
            return;
        }
        if self.nodes[i].hin.is_some() || self.nodes[i].hout.is_some() {
            (self.nodes[i].hin, self.nodes[i].hout) = (None, None);
            return;
        }
        let (a, z, c) = (self.nodes[(i + n - 1) % n], self.nodes[(i + 1) % n], self.nodes[i]);
        let (dx, dy) = ((z.x - a.x) / 6.0, (z.y - a.y) / 6.0);
        self.nodes[i].hin = Some([c.x - dx, c.y - dy]);
        self.nodes[i].hout = Some([c.x + dx, c.y + dy]);
    }

    /// Kontrolne točke odseka od točke `i` do točke `j`.
    fn cubic(&self, (i, j): (usize, usize)) -> [[f64; 2]; 4] {
        let (a, z) = (self.nodes[i], self.nodes[j]);
        [[a.x, a.y], a.hout.unwrap_or([a.x, a.y]), z.hin.unwrap_or([z.x, z.y]), [z.x, z.y]]
    }

    fn point(c: &[[f64; 2]; 4], t: f64) -> [f64; 2] {
        let u = 1.0 - t;
        let f = |k: usize| u * u * u * c[0][k] + 3.0 * u * u * t * c[1][k] + 3.0 * u * t * t * c[2][k] + t * t * t * c[3][k];
        [f(0), f(1)]
    }

    /// Lomljena črta vzdolž lika (za risanje na platnu).
    pub fn flatten(&self) -> Vec<P> {
        let mut out: Vec<P> = self.nodes.first().map(|n| (n.x, n.y)).into_iter().collect();
        for segment in node_segments(&self.nodes, self.closed) {
            let c = self.cubic(segment);
            out.extend((1..=24).map(|k| {
                let p = Self::point(&c, k as f64 / 24.0);
                (p[0], p[1])
            }));
        }
        out
    }

    /// Doda točko na odsek, ki je od `p` oddaljen največ `tolerance`; oblika se ne spremeni.
    pub fn insert_at(&mut self, p: P, tolerance: f64) -> Option<usize> {
        const STEPS: usize = 100;
        if self.nodes.len() >= MAX_NODES {
            return None;
        }
        let mut best: Option<((usize, usize), f64, f64)> = None;
        for segment in node_segments(&self.nodes, self.closed) {
            let c = self.cubic(segment);
            let line = c[1] == c[0] && c[2] == c[3];
            for k in 1..STEPS {
                let t = k as f64 / STEPS as f64;
                // raven odsek enakomerno po dolžini
                let q = if line { mix(c[0], c[3], t) } else { Self::point(&c, t) };
                let d = (q[0] - p.0).hypot(q[1] - p.1);
                if d <= tolerance && best.map_or(true, |b| d < b.2) {
                    best = Some((segment, t, d));
                }
            }
        }
        let ((i, next), t, _) = best?;
        let c = self.cubic((i, next));
        let straight = self.nodes[i].hout.is_none() && self.nodes[next].hin.is_none();
        let new = if straight {
            let q = mix(c[0], c[3], t);
            Node::new(q[0], q[1])
        } else {
            // de Casteljau
            let (a, b, d) = (mix(c[0], c[1], t), mix(c[1], c[2], t), mix(c[2], c[3], t));
            let (e, f) = (mix(a, b, t), mix(b, d, t));
            let q = mix(e, f, t);
            self.nodes[i].hout = Some(a);
            self.nodes[next].hin = Some(d);
            Node { x: q[0], y: q[1], hin: Some(e), hout: Some(f), start: false }
        };
        self.nodes.insert(i + 1, new);
        Some(i + 1)
    }
}

/// Kot loka amfore na tej točki (drugod 0): toliko izris zasuka prosti element.
fn curve_deg(frame: &Frame, p: P) -> f64 {
    match frame {
        Frame::Amphora(g) => (p.0 - g.cx).atan2(g.cy - p.1).to_degrees(),
        Frame::Centred { .. } => 0.0,
    }
}

/// Točke obstoječega lika na strani.
pub fn path_of(t: &Template, idx: usize, g: &Geom) -> Option<PathEdit> {
    let Element::Path { points, closed, .. } = &t.elements.get(idx)?.el else { return None };
    let Geom::Box { cx, cy, w, h, rot_deg } = *g else { return None };
    let (s, c) = rot_deg.to_radians().sin_cos();
    let page = |q: [f64; 2]| {
        let (x, y) = (q[0] * w, q[1] * h);
        [cx + x * c - y * s, cy + x * s + y * c]
    };
    let nodes = points
        .iter()
        .map(|n| {
            let [x, y] = page([n.x, n.y]);
            Node { x, y, hin: n.hin.map(page), hout: n.hout.map(page), start: n.start }
        })
        .collect();
    Some(PathEdit { nodes, closed: *closed })
}

/// Okvir in točke v merah elementa iz točk na strani pri danem zasuku.
fn boxed(frame: &Frame, path: &PathEdit, about: P, rot_deg: f64) -> Option<(P, f64, f64, f64, Vec<Node>)> {
    let (s, c) = rot_deg.to_radians().sin_cos();
    let local = |q: [f64; 2]| {
        let (x, y) = (q[0] - about.0, q[1] - about.1);
        [x * c + y * s, y * c - x * s]
    };
    let nodes: Vec<Node> = path
        .nodes
        .iter()
        .map(|n| {
            let [x, y] = local([n.x, n.y]);
            Node { x, y, hin: n.hin.map(local), hout: n.hout.map(local), start: n.start }
        })
        .collect();
    let ((lx, ly), w, h, points) = normalize_nodes(&nodes, path.closed)?;
    let centre = (about.0 + lx * c - ly * s, about.1 + lx * s + ly * c);
    let v = frame.from_page(centre.0, centre.1);
    let rotation = r3(normal_deg(rot_deg - curve_deg(frame, centre)));
    Some(((r3(v.0), r3(v.1)), r3(w), r3(h), rotation, points))
}

/// Zapiše urejene točke nazaj v lik; `g` je lega lika pred urejanjem.
pub fn write_path(t: &mut Template, idx: usize, g: &Geom, path: &PathEdit) -> bool {
    let frame = Frame::new(&t.shape);
    let Geom::Box { cx, cy, rot_deg, .. } = *g else { return false };
    let Some(l) = t.elements.get_mut(idx) else { return false };
    let Element::Path { x, y, w, h, rotation, closed, points, .. } = &mut l.el else { return false };
    let Some((centre, nw, nh, rot, new)) = boxed(&frame, path, (cx, cy), rot_deg) else { return false };
    ((*x, *y), *w, *h, *rotation, *closed, *points) = (centre, nw, nh, rot, path.closed, new);
    finish(l);
    true
}

/// Iz narisanih točk naredi nov lik na vrhu. Vrne njegovo mesto; `None`, če sta točki manj kot dve.
pub fn new_path(t: &mut Template, path: &PathEdit, ink: &str) -> Option<usize> {
    let frame = Frame::new(&t.shape);
    let about = path.nodes.first().map(|n| (n.x, n.y))?;
    // na amfori okvir teče z lokom; narisane točke ostanejo, kjer so
    let ((x, y), w, h, rotation, points) = boxed(&frame, path, about, 0.0)?;
    let closed = path.closed && points.len() > 2;
    let el = Element::Path {
        x,
        y,
        w,
        h,
        rotation,
        closed,
        fill: closed.then(|| "#F2B233".to_string()),
        stroke: (!closed).then(|| ink.to_string()),
        stroke_width: if closed { 0.0 } else { 0.4 },
        points,
    };
    t.elements.push(Layer::from(el.sanitized()));
    Some(t.elements.len() - 1)
}
