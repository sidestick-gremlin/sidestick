//! The light check's result: every check's outcome, the window's lines, the icon's summary, the cards, Switch
//! on's verdict and what changed since the last run (DESIGN.md "The doctor (Valentino)", points 3, 5-7).

use std::collections::BTreeMap;

use crate::check::{Check, Group};
use crate::facts::{Facts, VjoyNeeds};
use crate::problem::{Finding, Helper, Level, Problem, Subject};
use crate::rules;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Ran; nothing found when empty.
    Checked(Vec<Finding>),
    /// Didn't run: the check it depends on fails.
    Waits(Check),
}

impl Outcome {
    fn findings(&self) -> &[Finding] {
        match self {
            Outcome::Checked(f) => f,
            Outcome::Waits(_) => &[],
        }
    }

    /// The worst thing found: `None` when nothing was, or it waits.
    pub fn worst(&self) -> Option<Level> {
        self.findings().iter().map(|f| f.level).max()
    }

    /// Something to fix (orange or red): the checks depending on it wait. Not on `bindings.toml` once read: its devices are known.
    pub fn fails(&self) -> bool {
        (self.findings().iter()).any(|f| f.level >= Level::Orange && !still_works(&f.problem))
    }
}

/// A red that stops nothing: `bindings.toml` broken after a good read, the devices as last read.
fn still_works(problem: &Problem) -> bool {
    matches!(problem, Problem::BindingsUnreadable { kept: true, .. })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckResult {
    pub check: Check,
    pub outcome: Outcome,
}

/// A line's status icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    /// Notes only: green, with its notes counted.
    Note,
    /// Yellow at worst: "you can fix this" (a device not set up), never blocking.
    Yellow,
    Orange,
    Red,
    /// The whole group waits for this check (a gray dashed icon, "waits for vJoy", no button).
    Waits(Check),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// Red.
    Fix,
    /// Orange.
    Review,
    /// Notes only.
    See,
    /// The checkup's line.
    Run,
}

/// One line of the doctor's window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub group: Group,
    pub status: Status,
    /// Orange and red findings.
    pub problems: usize,
    pub notes: usize,
    pub button: Option<Button>,
}

/// The summary line: "2 things to fix · 2 notes", "All good · 2 notes".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    /// The stethoscope's level: the worst thing to fix, green when there's none (notes only: green, counted).
    pub level: Level,
    pub to_fix: usize,
    pub notes: usize,
}

/// One card of a group's layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card<'a> {
    pub check: Check,
    pub finding: &'a Finding,
    pub helpers: Vec<Helper>,
}

/// Switch on's verdict: go / no-go reads the doctor (point 7). The reasons are the red findings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchOn {
    /// Allowed; the orange findings are its warnings.
    Go,
    /// Refused. `anyway`: the user may still switch on, a conscious choice (only when every red is a required
    /// device offline and another one the profile uses is online).
    Refused { anyway: bool },
}

/// What changed since the last run, each a notification; a check that keeps passing never is. A finding is known
/// by its check and what it's about ([`crate::problem::Subject`]), not by its level: one that only calms down
/// (orange → note) is none of these, its card just updates (more would be noise).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Changes {
    /// New since the last run.
    pub appeared: Vec<(Check, Finding)>,
    /// Worse than at the last run (orange → red): the finding as it is now.
    pub worse: Vec<(Check, Finding)>,
    /// Better than at the last run, still to fix (red → orange; down to a note says nothing): the finding as it is now.
    pub better: Vec<(Check, Finding)>,
    /// Gone since the last run: the finding as it was.
    pub fixed: Vec<(Check, Finding)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// Every check, in [`Check::ALL`]'s order.
    pub results: Vec<CheckResult>,
    /// The profile uses devices and none of them is reachable: nothing would work.
    pub no_device_reachable: bool,
    /// What the probes found: the window's lines say it when all is well ("3 vJoy devices", "3 online").
    pub facts: Facts,
    /// The last findings of each check that waits now, from the runs before ([`Report::carry_from`]): not shown
    /// (the check waits), but neither fixed nor new when it runs again.
    pub carried: BTreeMap<Check, Vec<Finding>>,
}

impl Report {
    /// Runs every check on these facts, in order; one whose dependency fails waits.
    pub fn evaluate(facts: &Facts, needs: &VjoyNeeds) -> Self {
        let mut results: Vec<CheckResult> = Vec::with_capacity(Check::ALL.len());
        for check in Check::ALL {
            let failing_dep = check.depends_on().iter().copied().find(|dep| {
                results.iter().any(|r| {
                    r.check == *dep && (r.outcome.fails() || matches!(r.outcome, Outcome::Waits(_)))
                })
            });
            let outcome = match failing_dep {
                Some(dep) => Outcome::Waits(dep),
                None => Outcome::Checked(rules::run(check, facts, needs)),
            };
            results.push(CheckResult { check, outcome });
        }
        let used = &facts.devices.used;
        Self {
            results,
            no_device_reachable: !used.is_empty() && used.iter().all(|d| !d.online),
            facts: facts.clone(),
            carried: BTreeMap::new(),
        }
    }

    /// Keeps, for each check that waits now, what it found the last time it ran (in `before`, or carried there
    /// already). vJoy 2 held, then vJoy disabled: "vJoy 2 held" isn't fixed, it waits.
    pub fn carry_from(mut self, before: &Report) -> Self {
        for r in &self.results {
            if !matches!(r.outcome, Outcome::Waits(_)) {
                continue;
            }
            let last = match before.outcome(r.check) {
                Outcome::Checked(found) => found.clone(),
                Outcome::Waits(_) => before.carried.get(&r.check).cloned().unwrap_or_default(),
            };
            if !last.is_empty() {
                self.carried.insert(r.check, last);
            }
        }
        self
    }

    /// The pretend switch's report, safe by construction: `faked` (the faults laid over the facts) and
    /// `real` (the same facts without them), each check keeping the worse of the two. A
    /// fault can't hide a real problem whatever it changes: a real "runs as admin", a real red turned orange, a
    /// required device made optional all still show. Ties go to `faked` (its card is the one being walked);
    /// a real problem beats `faked` waiting on a fault (it shows beside the fault's card). The lines' counts are
    /// `faked`'s facts.
    pub fn worse_of(real: Report, faked: Report) -> Report {
        let rank = |o: &Outcome| match o {
            Outcome::Checked(_) => o.worst(),
            Outcome::Waits(_) => None,
        };
        let results = (real.results.into_iter().zip(faked.results))
            .map(|(r, f)| {
                debug_assert_eq!(r.check, f.check);
                let real_wins = match (&r.outcome, &f.outcome) {
                    (Outcome::Waits(_), Outcome::Checked(_)) => true,
                    (Outcome::Checked(_), Outcome::Waits(_)) => {
                        r.outcome.worst() >= Some(Level::Yellow)
                    }
                    _ => rank(&r.outcome) > rank(&f.outcome),
                };
                if real_wins { r } else { f }
            })
            .collect();
        Report {
            results,
            no_device_reachable: real.no_device_reachable || faked.no_device_reachable,
            facts: faked.facts,
            carried: faked.carried,
        }
    }

    pub fn outcome(&self, check: Check) -> &Outcome {
        &self
            .results
            .iter()
            .find(|r| r.check == check)
            .expect("every check has a result")
            .outcome
    }

    /// Every finding, with its check, in check order (a waiting check has none).
    pub fn findings(&self) -> impl Iterator<Item = (Check, &Finding)> {
        self.results
            .iter()
            .flat_map(|r| r.outcome.findings().iter().map(move |f| (r.check, f)))
    }

    /// What there is to fix (red, orange, yellow), worst first, in check order within a level: the status bar says the
    /// first.
    pub fn to_fix(&self) -> Vec<(Check, &Finding)> {
        let mut found: Vec<_> = self.findings().filter(|(_, f)| f.level.to_fix()).collect();
        found.sort_by_key(|(_, f)| std::cmp::Reverse(f.level));
        found
    }

    fn count(&self, pick: impl Fn(Level) -> bool) -> usize {
        self.findings().filter(|(_, f)| pick(f.level)).count()
    }

    /// This used device is plugged in but hidden from us by HidHide: home's card says so in orange, not "offline".
    pub fn hidden_from_us(&self, device: sidestick_core::input::DeviceId) -> bool {
        (self.facts.devices.used.iter())
            .any(|d| d.id == device && rules::hidden_from_us(&self.facts, d))
    }

    /// This used device isn't hidden from games: its finding's level (red, orange on an unsure reading), for home's card.
    pub fn not_hidden(&self, device: sidestick_core::input::DeviceId) -> Option<Level> {
        self.findings().find_map(|(_, f)| match f.problem {
            Problem::NotHidden { device: d } if d == device => Some(f.level),
            _ => None,
        })
    }

    pub fn summary(&self) -> Summary {
        let to_fix = self.findings().map(|(_, f)| f.level).filter(|l| l.to_fix());
        Summary {
            level: Level::worst(to_fix),
            to_fix: self.count(Level::to_fix),
            notes: self.count(Level::is_note),
        }
    }

    /// The window's lines, in their fixed order: all of them but the add-ons', shown only when the profile uses one or
    /// the add-ons folder holds one SideStick won't run (most users have none), and `bindings.toml`'s, only while it doesn't load.
    pub fn lines(&self) -> Vec<Line> {
        let addons = &self.facts.addons;
        let shown = |g: &Group| match g {
            Group::Addons => !addons.used.is_empty() || !addons.refused.is_empty(),
            Group::Bindings => self.facts.bindings.is_some(),
            _ => true,
        };
        (Group::ALL.into_iter())
            .filter(shown)
            .map(|g| self.line(g))
            .collect()
    }

    pub fn line(&self, group: Group) -> Line {
        let results: Vec<_> = self
            .results
            .iter()
            .filter(|r| r.check.group() == group)
            .collect();
        let findings = || results.iter().flat_map(|r| r.outcome.findings());
        let all_wait = results
            .iter()
            .map(|r| match r.outcome {
                Outcome::Waits(dep) => Some(dep),
                Outcome::Checked(_) => None,
            })
            .reduce(|a, b| a.and(b))
            .flatten();
        let status = match (findings().map(|f| f.level).max(), all_wait) {
            (Some(Level::Red), _) => Status::Red,
            (Some(Level::Yellow), _) => Status::Yellow,
            (Some(l), _) if l.to_fix() => Status::Orange,
            (Some(_), _) => Status::Note,
            (None, Some(dep)) => Status::Waits(dep),
            (None, None) => Status::Ok,
        };
        let button = match status {
            Status::Waits(_) => None,
            _ if group == Group::Checkup => Some(Button::Run),
            Status::Red => Some(Button::Fix),
            Status::Orange | Status::Yellow => Some(Button::Review),
            Status::Note => Some(Button::See),
            Status::Ok => None,
        };
        Line {
            group,
            status,
            problems: findings().filter(|f| f.level.to_fix()).count(),
            notes: findings().filter(|f| f.level.is_note()).count(),
            button,
        }
    }

    /// A group's cards, worst first (in check order within a severity).
    pub fn cards(&self, group: Group) -> Vec<Card<'_>> {
        let mut cards: Vec<_> = self
            .findings()
            .filter(|(c, _)| c.group() == group)
            .map(|(check, finding)| Card {
                check,
                finding,
                helpers: crate::problem::helpers(&finding.problem, check),
            })
            .collect();
        cards.sort_by_key(|c| std::cmp::Reverse(c.finding.level));
        cards
    }

    /// An add-on's row never blocks (IDEAS.md "Step 1, PR 3", point 8: the game starts after Switch on).
    pub fn switch_on(&self) -> SwitchOn {
        let mut reds = self
            .findings()
            .filter(|(c, f)| f.level.blocks_on() && *c != Check::Addons && !still_works(&f.problem))
            .peekable();
        if reds.peek().is_none() {
            return SwitchOn::Go;
        }
        let only_devices = reds.all(|(c, _)| c == Check::DevicesOnline);
        SwitchOn::Refused {
            anyway: only_devices && !self.no_device_reachable,
        }
    }

    /// The doctor's verdict on the setup, as go / no-go weighs it beside the profile's own checks (DESIGN.md "The
    /// doctor", point 9, step 2): what's to fix, worst first; `hard` when refused for good (anything red but a
    /// required device offline with another one reachable).
    pub fn setup(&self) -> sidestick_core::go::Setup {
        sidestick_core::go::Setup {
            found: (self.to_fix().into_iter())
                .filter(|(c, f)| *c != Check::Addons && !still_works(&f.problem))
                .map(|(_, f)| sidestick_core::go::SetupFinding {
                    level: f.level,
                    problem: f.problem.clone(),
                })
                .collect(),
            hard: self.switch_on() == SwitchOn::Refused { anyway: false },
        }
    }

    /// What appeared, got worse and was fixed since `before`.
    pub fn changes(&self, before: &Report) -> Changes {
        let old = before.by_subject();
        let new = self.by_subject();
        let mut changes = Changes::default();
        for (key, f) in &new {
            match old.get(key) {
                None => changes.appeared.push((key.0, (*f).clone())),
                Some(was) if f.level > was.level => changes.worse.push((key.0, (*f).clone())),
                Some(was) if f.level < was.level && f.level.to_fix() => {
                    changes.better.push((key.0, (*f).clone()))
                }
                Some(_) => {}
            }
        }
        for (key, f) in &old {
            if !new.contains_key(key) {
                changes.fixed.push((key.0, (*f).clone()));
            }
        }
        changes
    }

    /// The findings by check and subject, the worst kept when two share one; a waiting check's carried ones too.
    fn by_subject(&self) -> BTreeMap<(Check, Subject), &Finding> {
        let mut map = BTreeMap::new();
        let carried =
            (self.carried.iter()).flat_map(|(c, found)| found.iter().map(move |f| (*c, f)));
        for (check, f) in self.findings().chain(carried) {
            map.entry((check, f.problem.subject()))
                .and_modify(|kept: &mut &Finding| {
                    if f.level > kept.level {
                        *kept = f;
                    }
                })
                .or_insert(f);
        }
        map
    }
}
