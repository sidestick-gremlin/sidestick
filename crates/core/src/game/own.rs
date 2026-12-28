//! The user's own values (IDEAS.md "The user's own values"): a control that takes a number and that we haven't measured
//! (`COWLFLAP1_SET`), or a plane's own variable (`L:INI_HEADING_DIAL`), set up by the user in the controls catalogue: for
//! a button, or for an axis with its two ends and where it rests.
//!
//! **Its numbers are the game's own, raw** ("8192"), never a percentage of ours. The day we measure the same control, "50"
//! and "8192" would be one control in two scales, so **the profile says which**: it carries a copy of the user's value
//! (`[[value]]`) and its numbers are raw; no copy, they're ours ([`super::GameInputs::own`]). This PC's settings win for
//! the ends and "At rest" only, never for the scale.
//!
//! A table apart from the names read and the commands ([`super::typed`]): a name there is one thing only, and an `L:` name
//! is often both read and sent.
//!
//! ```toml
//! [[addon.value]]                # this PC's (bindings.toml); in a profile `[[value]]` with its `game = "msfs"`
//! name = "COWLFLAP1_SET"
//! for = "axis"                   # or "button"; none: not set up yet (this PC's only)
//! range = [0, 16383]             # an axis's lowest and highest; while one is missing, `lowest` or `highest` alone
//! rest = 0                       # "At rest"; none: 0 inside the range, else the lowest
//! ```

use super::typed::{TypedKind, TypedName, TypedProblem};
use super::value::{Amount, Does, Own, Span, ValueCommand};

/// At most this many values of the user's per add-on.
pub const MAX_OWN: usize = 64;

/// "What is it for?": what decides what the user is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsedFor {
    /// Nothing to set: each button has its own number.
    Button,
    /// Two ends and "At rest". Works on a button too, always.
    Axis,
}

impl UsedFor {
    /// Its word in the files.
    pub fn word(self) -> &'static str {
        match self {
            Self::Button => "button",
            Self::Axis => "axis",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        [Self::Button, Self::Axis]
            .into_iter()
            .find(|u| u.word() == word)
    }
}

/// A value of the user's, as set up so far: every number typed is kept, whatever it's for now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserValue {
    /// The game's own name for it, tidied.
    pub name: String,
    pub used_for: Option<UsedFor>,
    pub low: Option<Amount>,
    pub high: Option<Amount>,
    /// "At rest" as typed; None: [`Self::rest`] works it out.
    pub at_rest: Option<Amount>,
}

/// Why a value of the user's can't be used yet: its row says it, no menu offers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotReady {
    /// "To set up": what it's for isn't picked.
    ToSetUp,
    /// "An end missing".
    EndMissing,
    /// The lowest isn't under the highest.
    EndsSwapped,
    /// "At rest" is outside the two ends.
    RestOutside,
    /// A number with decimals on an event, which takes whole numbers only.
    WholeOnly,
}

impl UserValue {
    /// One just added: to set up.
    pub fn new(name: &str) -> Self {
        Self {
            name: super::typed::tidy(name),
            used_for: None,
            low: None,
            high: None,
            at_rest: None,
        }
    }

    /// Where it rests: as typed, else 0 when that's inside the range, else the lowest. A button's: 0.
    pub fn rest(&self) -> Amount {
        if self.used_for != Some(UsedFor::Axis) {
            return Amount::ZERO;
        }
        self.at_rest.unwrap_or_else(|| match (self.low, self.high) {
            (Some(low), Some(high)) if low < high && !(low..=high).contains(&Amount::ZERO) => low,
            _ => Amount::ZERO,
        })
    }

    /// What's wrong with its name, if anything (what the wire carries).
    pub fn name_problems(&self) -> Vec<TypedProblem> {
        TypedName::new(
            &self.name,
            None,
            TypedKind::Command(super::addon::Mark::OneShot),
        )
        .problems()
    }

    /// Why it can't be used yet. `decimals`: its add-on takes them for this name (a variable, not an event).
    pub fn not_ready(&self, decimals: bool) -> Option<NotReady> {
        match self.used_for {
            None => return Some(NotReady::ToSetUp),
            Some(UsedFor::Button) => return None,
            Some(UsedFor::Axis) => {}
        }
        let (Some(low), Some(high)) = (self.low, self.high) else {
            return Some(NotReady::EndMissing);
        };
        if low >= high {
            return Some(NotReady::EndsSwapped);
        }
        let rest = self.rest();
        if !(low..=high).contains(&rest) {
            return Some(NotReady::RestOutside);
        }
        let whole = [low, high, rest].iter().all(|a| a.is_whole());
        (!decimals && !whole).then_some(NotReady::WholeOnly)
    }

    /// The control it is for a profile and its engine, once ready. A button does "Set to" and "Hold at", starting from 1,
    /// never "Step" (what its reading says may count another way).
    pub fn command(&self, decimals: bool) -> Option<ValueCommand> {
        if self.not_ready(decimals).is_some() {
            return None;
        }
        let axis = self.used_for == Some(UsedFor::Axis);
        let ends = self.low.zip(self.high).filter(|_| axis);
        let (low, high) = ends.unwrap_or((Amount::LOWEST, Amount::HIGHEST));
        let one = Amount::thousandths(1000);
        Some(ValueCommand {
            key: self.name.clone(),
            event: self.name.clone(),
            category: None,
            unit: String::new(),
            span: Span {
                low,
                high,
                least: if decimals {
                    Amount::thousandths(1)
                } else {
                    one
                },
                round: false,
            },
            does: vec![Does::Set(one), Does::Hold(one)],
            rest: self.rest(),
            covers: Vec::new(),
            switch: false,
            same: Vec::new(),
            start: false,
            own: Some(Own { axis, decimals }),
        })
    }

    /// As a profile carries it: a button's has no ends to say.
    pub fn carried(&self) -> Self {
        match self.used_for {
            Some(UsedFor::Axis) => self.clone(),
            _ => Self {
                used_for: self.used_for,
                ..Self::new(&self.name)
            },
        }
    }

    /// Its ends on the wire, an axis's only: `ends typed-4 0 16383 0` (the lowest, the highest, where it rests).
    pub(super) fn ends_line(&self, key: &str) -> Option<String> {
        let (low, high) = self
            .low
            .zip(self.high)
            .filter(|_| self.used_for == Some(UsedFor::Axis))?;
        Some(format!("ends {key} {low} {high} {}", self.rest()))
    }
}

/// A value of the user's among a game's ([`super::GameInputs`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnValue {
    pub def: UserValue,
    /// This PC's settings (`bindings.toml`), else only the profile's copy.
    pub here: bool,
    /// The profile carries its copy: its numbers are raw.
    pub carried: bool,
    /// The add-on measured it since and this profile, without a copy, uses it: its numbers are ours, this one is left out
    /// ([`crate::profile::Profile::settle_values`]).
    pub theirs: bool,
    /// What it plays; None: its ends don't fit what its add-on takes (decimals on an event).
    pub command: Option<ValueCommand>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: f64) -> Amount {
        Amount::new(v).unwrap()
    }

    fn axis(low: Option<f64>, high: Option<f64>, rest: Option<f64>) -> UserValue {
        UserValue {
            used_for: Some(UsedFor::Axis),
            low: low.map(a),
            high: high.map(a),
            at_rest: rest.map(a),
            ..UserValue::new(" COWLFLAP1_SET ")
        }
    }

    #[test]
    fn ready_once_its_two_ends_and_its_rest_fit() {
        let why = |v: &UserValue| v.not_ready(false);
        assert_eq!(why(&UserValue::new("A")), Some(NotReady::ToSetUp));
        assert_eq!(
            why(&axis(Some(0.0), None, None)),
            Some(NotReady::EndMissing)
        );
        assert_eq!(
            why(&axis(Some(5.0), Some(5.0), None)),
            Some(NotReady::EndsSwapped)
        );
        assert_eq!(
            why(&axis(Some(0.0), Some(10.0), Some(11.0))),
            Some(NotReady::RestOutside)
        );
        let halves = axis(Some(0.0), Some(0.5), None);
        assert_eq!(why(&halves), Some(NotReady::WholeOnly), "an event");
        assert_eq!(halves.not_ready(true), None, "a variable");
        assert_eq!(why(&axis(Some(0.0), Some(16383.0), None)), None);
        let button = UserValue {
            used_for: Some(UsedFor::Button),
            ..axis(Some(0.5), None, None)
        };
        assert_eq!(why(&button), None, "the ends typed before don't count");
        assert_eq!(button.carried().low, None);
    }

    #[test]
    fn it_rests_at_zero_when_thats_inside_else_at_its_lowest() {
        let rest = |low, high, typed| axis(Some(low), Some(high), typed).rest();
        assert_eq!(rest(0.0, 16383.0, None), a(0.0));
        assert_eq!(rest(-16383.0, 16383.0, None), a(0.0));
        assert_eq!(rest(100.0, 200.0, None), a(100.0));
        assert_eq!(rest(-200.0, -100.0, None), a(-200.0));
        assert_eq!(rest(100.0, 200.0, Some(150.0)), a(150.0));
        let line = |v: UserValue| v.ends_line("typed-4");
        assert_eq!(
            line(axis(Some(-1.0), Some(1.0), Some(0.5))).unwrap(),
            "ends typed-4 -1 1 0.5"
        );
        assert_eq!(line(UserValue::new("A")), None);
    }
}
