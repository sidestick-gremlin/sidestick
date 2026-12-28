//! The waits on the game, as the evaluator plays them (IDEAS.md "The waits on the game"): a wait linked to an add-on's
//! input passes when the game answers, freezes while it talks without answering or is quiet (paused, a menu, loading, no
//! data), and runs its time, the fallback, only while the game is lost or gone (the second review's point 5). A level,
//! not an edge: an answer already there at the wait passes it at once (the first review's point 3).

use std::time::Duration;

use super::prepare::Inputs;
use crate::condition::{Condition, Test};
use crate::input::{DeviceId, InputRef};
use crate::macros::Until;
use crate::profile::Profile;

/// A wait's link as this profile reads it, worked out at prepare.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct WaitCheck {
    /// What it reads; None: nothing in this profile (its time runs).
    input: Option<InputRef>,
    not: bool,
    /// The game whose news freeze it; None: no game under it, a plain wait.
    game: Option<DeviceId>,
}

/// What a wait does at a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WaitNow {
    /// The game answered: the wait is over.
    Answered,
    /// The game talks (or is quiet) and hasn't answered: frozen, its time doesn't run.
    Frozen,
    /// The game is lost or gone (or never there, or doesn't have what's read): its time runs.
    Runs,
}

impl WaitCheck {
    pub(super) fn new(profile: &Profile, until: &Until) -> Self {
        Self {
            input: profile.until_input(until),
            not: until.not,
            game: profile.until_game(until),
        }
    }

    /// What the wait does with these inputs.
    pub(super) fn now(&self, inputs: Inputs) -> WaitNow {
        let Some(game) = self.game else {
            return WaitNow::Runs;
        };
        let at = |control| InputRef {
            device: game,
            control,
        };
        // Its heartbeat: fed while its add-on talks (an add-on away, P22, is never fed).
        if !inputs.real.contains_key(&at(crate::game::ALIVE)) {
            return WaitNow::Runs;
        }
        // Quiet freezes it whatever the values say (they hold their last ones: a paused sim isn't going on either).
        if inputs.real.contains_key(&at(crate::game::QUIET)) {
            return WaitNow::Frozen;
        }
        // Read only while the game talks: never "off, then `not`", or "Until Gear is not down" would pass at
        // once with the game gone. A name the game doesn't have (or hasn't said yet) runs its time.
        let value = self.input.and_then(|i| inputs.get(&i));
        match value.and_then(|v| Condition::test_on(Test::Held, v)) {
            Some(held) if held != self.not => WaitNow::Answered,
            Some(_) => WaitNow::Frozen,
            None => WaitNow::Runs,
        }
    }
}

/// Where a run (a macro's, an LED list's) is in one wait linked to the game: how much of its fallback has run, and since
/// when it runs now. Small and `Copy`: an LED list's look carries it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct WaitClock {
    /// Its time run so far, before `since`.
    pub ran: Duration,
    /// Running since then (the game away); None: frozen.
    pub since: Option<Duration>,
    /// Looked at once already: a later "runs" counts from then, not from the wait's start.
    pub looked: bool,
}

impl WaitClock {
    /// Its time run by `now`.
    pub fn ran_by(self, now: Duration) -> Duration {
        self.ran + self.since.map_or(Duration::ZERO, |s| now.saturating_sub(s))
    }

    /// Steps the clock with what the wait does now (`from`: since when its time runs if it wasn't running: the wait's start at its first look, a step late maybe; else now). Returns
    /// when it's over: the answer now, the fallback's end (maybe before now, a late step), or None still waiting.
    pub fn step(
        &mut self,
        what: WaitNow,
        fallback: Duration,
        from: Duration,
        now: Duration,
    ) -> Option<Duration> {
        self.looked = true;
        match what {
            WaitNow::Answered => Some(now),
            WaitNow::Frozen => {
                self.ran = self.ran_by(now);
                self.since = None;
                (self.ran >= fallback).then_some(now)
            }
            WaitNow::Runs => {
                let since = *self.since.get_or_insert(from);
                let end = since + fallback.saturating_sub(self.ran);
                (end <= now).then_some(end)
            }
        }
    }

    /// When its fallback runs out, if it runs.
    pub fn end(self, fallback: Duration) -> Option<Duration> {
        self.since.map(|s| s + fallback.saturating_sub(self.ran))
    }
}
