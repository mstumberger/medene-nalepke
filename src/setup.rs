//! Začetni vodnik ob prvem zagonu: čebelar, tiskalnik in pola. Brez okna.
use crate::config::Config;
use crate::profile::Profile;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Welcome,
    Beekeeper,
    Printer,
    Done,
}

impl Step {
    pub const ALL: [Step; 4] = [Step::Welcome, Step::Beekeeper, Step::Printer, Step::Done];

    fn at(self) -> usize {
        Step::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
}

pub struct Setup {
    pub step: Step,
    pub profile: Profile,
    /// "" = brez tiskalnika
    pub printer: String,
    /// uporabnik je sam izbral »Brez tiskalnika«
    pub no_printer: bool,
    pub sheet: String,
    pub error: Option<String>,
}

impl Setup {
    /// Vodnik se odpre sam, dokler ni končan ali preskočen; kdor ima podatke iz starejše različice, ga ne potrebuje.
    pub fn needed(cfg: &Config) -> bool {
        !cfg.setup_done && cfg.profiles.is_empty()
    }

    /// Ob ponovnem odprtju iz menija pokaže že vpisane podatke.
    pub fn new(cfg: &Config) -> Setup {
        Setup {
            step: Step::Welcome,
            profile: cfg.current_profile().or(cfg.profiles.first()).cloned().unwrap_or_default(),
            printer: cfg.printer.clone(),
            no_printer: cfg.no_printer,
            sheet: cfg.sheet_id.clone(),
            error: None,
        }
    }

    /// Potrdi korak in zapiše njegove podatke. `true`, ko je vodnik končan.
    pub fn next(&mut self, cfg: &mut Config) -> bool {
        self.error = None;
        match self.step {
            Step::Welcome => {}
            Step::Beekeeper => {
                if let Err(e) = self.save_profile(cfg) {
                    self.error = Some(e);
                    return false;
                }
            }
            Step::Printer => {
                cfg.printer.clone_from(&self.printer);
                cfg.no_printer = self.no_printer;
                cfg.sheet_id.clone_from(&self.sheet);
                // sestavljene pole vodnik ne spreminja
                if cfg.job.slots.iter().all(Option::is_none) {
                    cfg.job.sheet_id.clone_from(&self.sheet);
                }
            }
            Step::Done => {
                cfg.setup_done = true;
                return true;
            }
        }
        self.step = Step::ALL[self.step.at() + 1];
        false
    }

    /// Podatki se zapišejo takoj, zato ostanejo, tudi če se program tu konča; »Nazaj« jih popravlja.
    fn save_profile(&mut self, cfg: &mut Config) -> Result<(), String> {
        if self.profile.id.is_empty() {
            let id = cfg.add_profile(self.profile.clone())?;
            cfg.use_profile(&id);
            self.profile = cfg.profile(&id).cloned().unwrap_or_default();
        } else {
            cfg.update_profile(self.profile.clone())?;
        }
        Ok(())
    }

    pub fn back(&mut self) {
        self.error = None;
        self.step = Step::ALL[self.step.at().saturating_sub(1)];
    }

    /// Preskoči vodnik; znova ga je mogoče odpreti iz menija.
    pub fn skip(&self, cfg: &mut Config) {
        cfg.setup_done = true;
    }
}
