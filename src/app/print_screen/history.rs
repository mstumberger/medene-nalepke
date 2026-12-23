//! Razveljavi in ponovi na zaslonu za tisk: vsebina mest, pola in kalibracija.
use crate::config::Config;
use crate::sheet::{Calibration, Job};
use std::collections::{BTreeMap, VecDeque};

const LIMIT: usize = 100;

#[derive(Clone, Debug)]
pub struct Snapshot {
    job: Job,
    /// tiskalnik -> pola -> kalibracija
    calibrations: BTreeMap<String, BTreeMap<String, Calibration>>,
    /// prikazana stran; sama sprememba strani ni korak zgodovine
    pub page: usize,
}

impl PartialEq for Snapshot {
    fn eq(&self, other: &Self) -> bool {
        self.job == other.job && self.calibrations == other.calibrations
    }
}

impl Snapshot {
    pub fn take(cfg: &Config, page: usize) -> Snapshot {
        let calibrations = cfg
            .printers
            .iter()
            .filter(|(_, p)| !p.calibration.is_empty())
            .map(|(name, p)| (name.clone(), p.calibration.clone()))
            .collect();
        Snapshot { job: cfg.job.clone(), calibrations, page }
    }

    /// Vrne shranjeno stanje v nastavitve; druge nastavitve tiskalnikov ostanejo.
    pub fn restore(self, cfg: &mut Config) {
        cfg.sheet_id = self.job.sheet_id.clone();
        cfg.job = self.job;
        for p in cfg.printers.values_mut() {
            p.calibration.clear();
        }
        for (name, calibration) in self.calibrations {
            cfg.printers.entry(name).or_default().calibration = calibration;
        }
    }
}

#[derive(Default)]
pub struct History {
    present: Option<Snapshot>,
    undo: VecDeque<Snapshot>,
    redo: Vec<Snapshot>,
}

impl History {
    pub fn record(&mut self, now: Snapshot) {
        match &mut self.present {
            Some(p) if *p == now => p.page = now.page,
            present => {
                if let Some(old) = present.replace(now) {
                    self.undo.push_back(old);
                    if self.undo.len() > LIMIT {
                        self.undo.pop_front();
                    }
                    self.redo.clear();
                }
            }
        }
    }

    fn changed(&self, now: &Snapshot) -> bool {
        self.present.as_ref().is_some_and(|p| p != now)
    }

    pub fn can_undo(&self, now: &Snapshot) -> bool {
        !self.undo.is_empty() || self.changed(now)
    }

    pub fn can_redo(&self, now: &Snapshot) -> bool {
        !self.redo.is_empty() && !self.changed(now)
    }

    /// Stanje pred zadnjo spremembo; klicatelj ga obnovi.
    pub fn undo(&mut self) -> Option<Snapshot> {
        let old = self.undo.pop_back()?;
        if let Some(present) = self.present.replace(old.clone()) {
            self.redo.push(present);
        }
        Some(old)
    }

    pub fn redo(&mut self) -> Option<Snapshot> {
        let next = self.redo.pop()?;
        if let Some(present) = self.present.replace(next.clone()) {
            self.undo.push_back(present);
        }
        Some(next)
    }
}
