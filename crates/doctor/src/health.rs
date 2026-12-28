//! Live health's first case, the device's file (DESIGN.md "Live health, its first case", points 3, 5, 8 to 10): what
//! `health.toml` keeps per unit (each issue's switch, "Ignore its health", the spike counts of the last
//! [`SESSIONS`] On sessions), the issues it reads from them and the device's stethoscope.
//!
//! The watch itself is the engine's (`sidestick_core::health`); this is what it leaves behind, read Off.

use std::collections::BTreeMap;

use sidestick_core::health::SpikeCounts;
use sidestick_core::input::Axis;

pub use crate::checkup::BaselineKey as HealthKey;

/// The file's history: the last this many On sessions (point 8).
pub const SESSIONS: usize = 10;
/// The doctor proposes at this many spikes on one axis in a session (point 3: the dropouts' bar).
pub const PROPOSE_AT: u32 = 3;

/// An issue's three-way switch, off its default (point 5): nothing is no entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    /// "Ignore this issue": no longer counted.
    Ignore,
    /// Its treatment: "Filter spikes".
    Treat,
}

/// One On session's spikes, per watched axis (an axis with none isn't listed).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Session {
    /// When it ended, local time ("2026-11-27 18:40").
    pub at: String,
    pub spikes: BTreeMap<Axis, SpikeCounts>,
}

/// One unit's health, as kept.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UnitHealth {
    /// "Ignore its health": nothing is checked on it (point 5).
    pub ignored: bool,
    pub switches: BTreeMap<Axis, Switch>,
    /// When each switch was moved there, local time ("2026-11-27 20:11"; a date alone read too): "Filter spikes, on
    /// since …" says its date.
    pub since: BTreeMap<Axis, String>,
    /// Newest first, [`SESSIONS`] at most.
    pub sessions: Vec<Session>,
}

/// Where an issue stands (point 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueState {
    /// Nothing chosen yet: yellow, the doctor proposes.
    Open,
    /// "Ignore this issue": its card dimmed, counted resolved.
    Ignored,
    /// "Filter spikes" on: its outline green, counted resolved.
    Treated,
    /// "Filter spikes" on, but spikes got through in the last session (point 10): yellow again, the switch on.
    ReadsThrough,
}

/// One axis's spikes, an issue of the device's file.
#[derive(Debug, Clone, PartialEq)]
pub struct Issue {
    pub axis: Axis,
    /// The last session's counts on that axis (none: zeros).
    pub last: SpikeCounts,
    /// The most in one of the kept sessions.
    pub most: u32,
    pub state: IssueState,
}

impl IssueState {
    /// Whether it still needs a look (the stethoscope's yellow).
    pub fn is_open(self) -> bool {
        matches!(self, Self::Open | Self::ReadsThrough)
    }
}

/// The device's stethoscope (point 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stethoscope {
    /// Not calibrated: nothing to compare with, not watched.
    NoBaseline,
    /// "Ignore its health": crossed out.
    Ignored,
    /// Healthy, every issue treated or ignored.
    Healthy,
    /// An issue to look at.
    Look,
}

impl UnitHealth {
    /// The axes the engine filters ("Filter spikes" on).
    pub fn filtered(&self) -> impl Iterator<Item = Axis> + '_ {
        (self.switches.iter())
            .filter(|&(_, &s)| s == Switch::Treat)
            .map(|(&a, _)| a)
    }

    /// An issue's switch moved (`None`: back to the middle), `at` that local time ("2026-11-27 20:11").
    pub fn set_switch(&mut self, axis: Axis, switch: Option<Switch>, at: &str) {
        match switch {
            Some(s) => {
                self.switches.insert(axis, s);
                self.since.insert(axis, at.to_string());
            }
            None => {
                self.switches.remove(&axis);
                self.since.remove(&axis);
            }
        }
    }

    /// An On session ended (switch-off): its spikes, the history kept to [`SESSIONS`].
    pub fn session_ended(&mut self, session: Session) {
        self.sessions.insert(0, session);
        self.sessions.truncate(SESSIONS);
    }

    /// Its issues: each axis that sent [`PROPOSE_AT`] spikes or more in one of the kept sessions, or whose switch
    /// was moved (a treated issue stays listed, so its switch can be moved back).
    pub fn issues(&self) -> Vec<Issue> {
        let mut axes: Vec<Axis> = self.switches.keys().copied().collect();
        for s in &self.sessions {
            for (&a, c) in &s.spikes {
                if c.caught >= PROPOSE_AT && !axes.contains(&a) {
                    axes.push(a);
                }
            }
        }
        axes.sort();
        axes.into_iter()
            .map(|axis| {
                let last = (self.sessions.first())
                    .and_then(|s| s.spikes.get(&axis).copied())
                    .unwrap_or_default();
                let most = (self.sessions.iter())
                    .filter_map(|s| s.spikes.get(&axis).map(|c| c.caught))
                    .max()
                    .unwrap_or(0);
                let state = match self.switches.get(&axis) {
                    Some(Switch::Ignore) => IssueState::Ignored,
                    Some(Switch::Treat) if last.got_through > 0 => IssueState::ReadsThrough,
                    Some(Switch::Treat) => IssueState::Treated,
                    None => IssueState::Open,
                };
                Issue {
                    axis,
                    last,
                    most,
                    state,
                }
            })
            .collect()
    }

    /// The stethoscope of a device with this health; `calibrated`: it has a baseline.
    pub fn stethoscope(&self, calibrated: bool) -> Stethoscope {
        if self.ignored {
            Stethoscope::Ignored
        } else if !calibrated {
            Stethoscope::NoBaseline
        } else if self.issues().iter().any(|i| i.state.is_open()) {
            Stethoscope::Look
        } else {
            Stethoscope::Healthy
        }
    }

    /// How many sessions in a row, newest first, had no spike on any axis (the history's "6 sessions with no issue").
    pub fn clean_sessions(&self) -> usize {
        (self.sessions.iter())
            .take_while(|s| s.spikes.values().all(|c| c.caught == 0))
            .count()
    }
}

/// `health.toml`, as read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Health {
    pub units: BTreeMap<HealthKey, UnitHealth>,
}

impl Health {
    /// Twins told apart: each role takes the health (and "Filter spikes") its hardware had under `Place` (the swap rule;
    /// [`crate::checkup::permute_places`]).
    pub fn permute_places(
        &mut self,
        takes: &BTreeMap<sidestick_core::input::DeviceId, sidestick_core::input::DeviceId>,
    ) {
        crate::checkup::permute_places(&mut self.units, takes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spikes(axis: Axis, caught: u32, got_through: u32) -> Session {
        Session {
            at: "2026-11-27 18:00".into(),
            spikes: [(
                axis,
                SpikeCounts {
                    caught,
                    got_through,
                    dropped: caught - got_through,
                    at_end: caught,
                },
            )]
            .into(),
        }
    }

    #[test]
    fn three_spikes_make_an_issue_two_dont() {
        let mut h = UnitHealth::default();
        h.session_ended(spikes(Axis::Ry, 2, 0));
        assert!(h.issues().is_empty());
        assert_eq!(h.stethoscope(true), Stethoscope::Healthy);
        h.session_ended(spikes(Axis::Ry, 3, 0));
        let issues = h.issues();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].state, IssueState::Open);
        assert_eq!(issues[0].last.caught, 3);
        assert_eq!(h.stethoscope(true), Stethoscope::Look);
    }

    #[test]
    fn a_switch_resolves_it_and_spikes_through_reopen_it() {
        let mut h = UnitHealth::default();
        h.session_ended(spikes(Axis::Ry, 14, 0));
        h.switches.insert(Axis::Ry, Switch::Treat);
        assert_eq!(h.issues()[0].state, IssueState::Treated);
        assert_eq!(h.stethoscope(true), Stethoscope::Healthy);
        assert_eq!(h.filtered().collect::<Vec<_>>(), [Axis::Ry]);
        h.session_ended(spikes(Axis::Ry, 12, 3));
        assert_eq!(h.issues()[0].state, IssueState::ReadsThrough);
        assert_eq!(h.stethoscope(true), Stethoscope::Look);
        h.switches.insert(Axis::Ry, Switch::Ignore);
        assert_eq!(h.issues()[0].state, IssueState::Ignored);
        assert_eq!(h.stethoscope(true), Stethoscope::Healthy);
        assert_eq!(h.filtered().count(), 0);
    }

    #[test]
    fn the_stethoscope_without_a_baseline_or_ignored() {
        let mut h = UnitHealth::default();
        assert_eq!(h.stethoscope(false), Stethoscope::NoBaseline);
        h.ignored = true;
        assert_eq!(h.stethoscope(false), Stethoscope::Ignored);
        h.session_ended(spikes(Axis::Ry, 9, 0));
        assert_eq!(h.stethoscope(true), Stethoscope::Ignored);
    }

    /// Twins told apart: a hardware's health and its "Filter spikes" go with it to its new role; the other ends with none.
    #[test]
    fn twins_told_apart_move_their_health_with_the_hardware() {
        use sidestick_core::input::DeviceId;
        let dev = |n| DeviceId(uuid::Uuid::from_u128(n));
        let mut h = Health::default();
        let mut filtered = UnitHealth::default();
        filtered.switches.insert(Axis::Ry, Switch::Treat);
        h.units.insert(HealthKey::Place(dev(1)), filtered.clone());
        h.permute_places(&[(dev(2), dev(1)), (dev(1), dev(2))].into());
        assert_eq!(h.units.get(&HealthKey::Place(dev(2))), Some(&filtered));
        assert!(!h.units.contains_key(&HealthKey::Place(dev(1))));
    }

    #[test]
    fn the_history_keeps_ten_sessions_newest_first() {
        let mut h = UnitHealth::default();
        h.session_ended(spikes(Axis::Ry, 5, 0));
        for _ in 0..12 {
            h.session_ended(Session::default());
        }
        assert_eq!(h.sessions.len(), SESSIONS);
        assert_eq!(h.clean_sessions(), SESSIONS);
        assert!(h.issues().is_empty(), "the spiky session left the history");
    }
}
