//! Razveljavi in ponovi: posnetki predloge pred vsako spremembo.
use crate::template::Template;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const MAX_STEPS: usize = 200;
/// Spremembe istega polja v tem času so en korak.
pub const MERGE_TIME: Duration = Duration::from_millis(800);

struct Step {
    template: Template,
    label: String,
}

#[derive(Default)]
pub struct History {
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    /// ključ in čas zadnje spremembe, s katero se naslednja lahko združi
    last: Option<(u64, Instant)>,
    /// gumb miške je pritisnjen: vlečenje je en korak ne glede na trajanje
    held: bool,
}

impl History {
    pub fn new() -> History {
        History::default()
    }

    /// Zapiše stanje `t` PRED spremembo. Zaporedne spremembe z istim ključem med enim vlečenjem ali
    /// v 800 ms se združijo v en korak; `None` je vedno svoj korak.
    pub fn record(&mut self, t: &Template, label: &str, coalesce_key: Option<u64>) {
        self.record_at(t, label, coalesce_key, Instant::now());
    }

    pub fn record_at(&mut self, t: &Template, label: &str, coalesce_key: Option<u64>, now: Instant) {
        self.redo.clear();
        let merge = match (self.last, coalesce_key) {
            (Some((key, at)), Some(new)) => key == new && !self.undo.is_empty() && (self.held || now.saturating_duration_since(at) < MERGE_TIME),
            _ => false,
        };
        self.last = coalesce_key.map(|k| (k, now));
        if merge {
            return;
        }
        if self.undo.len() >= MAX_STEPS {
            self.undo.pop_front();
        }
        self.undo.push_back(Step { template: t.clone(), label: label.to_string() });
    }

    /// Stanje gumba miške na koncu slike. Ko ga uporabnik spusti, je korak končan.
    pub fn set_held(&mut self, held: bool) {
        if self.held && !held {
            self.last = None;
        }
        self.held = held;
    }

    pub fn undo(&mut self, current: &Template) -> Option<Template> {
        let step = self.undo.pop_back()?;
        self.last = None;
        self.redo.push(Step { template: current.clone(), label: step.label });
        Some(step.template)
    }

    /// Zavrže zadnji korak (preklican predogled) in vrne stanje pred njim; ponoviti ga ni mogoče.
    pub fn discard(&mut self) -> Option<Template> {
        self.last = None;
        self.undo.pop_back().map(|s| s.template)
    }

    /// Stanje pred zadnjim korakom.
    pub fn previous(&self) -> Option<&Template> {
        self.undo.back().map(|s| &s.template)
    }

    pub fn redo(&mut self, current: &Template) -> Option<Template> {
        let step = self.redo.pop()?;
        self.last = None;
        self.undo.push_back(Step { template: current.clone(), label: step.label });
        Some(step.template)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    /// Kaj bi se razveljavilo oziroma ponovilo.
    pub fn undo_label(&self) -> Option<&str> {
        self.undo.back().map(|s| s.label.as_str())
    }
    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|s| s.label.as_str())
    }
}
