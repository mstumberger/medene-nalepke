//! Kopiranje sloga besedila in nedavno uporabljene barve.
use super::*;

/// Slog besedilne plasti brez vsebine in lege.
#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    run: RunDef,
    caps: Caps,
    stroke: Option<String>,
    stroke_width: f64,
    line_spacing: f64,
    opacity: f64,
    stretch: (Stretch, Stretch),
}

impl TextStyle {
    /// Slog prvega dela besedila; `None`, če plast ni besedilo.
    pub fn of(l: &Layer) -> Option<TextStyle> {
        let Element::Text(te) = &l.el else { return None };
        let run = RunDef { text: String::new(), ..te.runs.first()?.clone() };
        Some(TextStyle { run, caps: te.caps_of(0), stroke: te.stroke.clone(), stroke_width: te.stroke_width, line_spacing: te.line_spacing, opacity: l.opacity, stretch: (te.stretch_x, te.stretch_y) })
    }
}

/// Uveljavi slog na vseh izbranih, nezaklenjenih besedilih. Vrne njihovo število.
pub fn apply_style(t: &mut Template, idxs: &[usize], style: &TextStyle) -> usize {
    let mut n = 0;
    for i in clean_selection(idxs, t.elements.len()) {
        let l = &mut t.elements[i];
        let Element::Text(te) = &mut l.el else { continue };
        if l.locked {
            continue;
        }
        for r in &mut te.runs {
            *r = RunDef { text: std::mem::take(&mut r.text), ..style.run.clone() };
        }
        te.caps = if style.caps == Caps::Normal { Vec::new() } else { vec![style.caps; te.runs.len()] };
        (te.stroke, te.stroke_width, te.line_spacing) = (style.stroke.clone(), style.stroke_width, style.line_spacing);
        (te.stretch_x, te.stretch_y) = style.stretch;
        l.opacity = style.opacity;
        finish(l);
        n += 1;
    }
    n
}

pub const MAX_RECENT_COLORS: usize = 8;

/// Barva na začetek seznama nedavnih, brez ponovitev. Neveljavna se ne doda.
pub fn push_recent(list: &mut Vec<String>, color: &str) {
    let Some(c) = parse_hex(color).map(hex) else { return };
    list.retain(|x| *x != c);
    list.insert(0, c);
    list.truncate(MAX_RECENT_COLORS);
}
