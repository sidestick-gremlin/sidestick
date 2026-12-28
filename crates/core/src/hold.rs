//! Hold inputs: tuning by feel (DESIGN.md "Hold inputs"). Every axis of the real devices is held where it is, between the
//! readings and the stacks: the stacks get the held values as if the hand were there, so zones, curves and conditions
//! behave exactly as they would. The buttons and hats stay live. Letting go eases back to the real axes with the axis
//! handover's ease, never a jump.
//!
//! Performance: nothing while nothing is held (the readings go through as they are); while held or
//! easing, the readings copied once per update (a map of the inputs: fine for an editing tool, the benchmark
//! shows nothing).

use std::borrow::Cow;
use std::collections::HashMap;
use std::time::Duration;

use crate::eval::InputState;
use crate::input::{InputRef, InputValue};

/// How often to step while letting go eases an axis with no new input (as smoothing does).
const EASE_STEP: Duration = Duration::from_millis(5);

#[derive(Debug, Default)]
pub struct Hold {
    /// Held or letting go, apart from the map: with no real axis to hold (a buttons-only profile, every device
    /// offline) it's still held, and a device coming online meanwhile reads live.
    on: bool,
    /// Each real axis's value when held (device space).
    held: HashMap<InputRef, f64>,
    /// Letting go: since when, and how long it takes. None while held, or when nothing is held.
    since: Option<(Duration, Duration)>,
}

impl Hold {
    /// Holds every axis of the real devices where it is now (axes from a device offline right now aren't held:
    /// back, they read live). Holding again while letting go holds where the axes are on their way back.
    pub fn hold(&mut self, inputs: &InputState, now: Duration) {
        let shown = self.feed(inputs, now).into_owned();
        self.held = axes(&shown).collect();
        self.on = true;
        self.since = None;
    }

    /// Lets go: the axes ease back to the real ones over `handover`, this PC's ([`crate::times::TimeOf::Handover`]).
    pub fn let_go(&mut self, now: Duration, handover: Duration) {
        if self.is_held() {
            self.since = Some((now, handover));
        }
    }

    /// Held, not letting go: what the GUI shows as "Inputs held".
    pub fn is_held(&self) -> bool {
        self.on && self.since.is_none()
    }

    /// What the stacks get: the readings, with every held axis at its held value, or on its way back.
    pub fn feed<'a>(&mut self, inputs: &'a InputState, now: Duration) -> Cow<'a, InputState> {
        if !self.on {
            return Cow::Borrowed(inputs);
        }
        let k = match self.since {
            None => 0.0,
            Some((since, handover)) => {
                let t = (now.saturating_sub(since).as_secs_f64() / handover.as_secs_f64()).min(1.0);
                if t >= 1.0 {
                    // Back on the real axes: nothing held any more.
                    self.held.clear();
                    self.on = false;
                    self.since = None;
                    return Cow::Borrowed(inputs);
                }
                // The axis handover's own ease (eval: smoothstep).
                t * t * (3.0 - 2.0 * t)
            }
        };
        let mut fed = inputs.clone();
        for (input, &held) in &self.held {
            // An axis whose device went offline meanwhile stays absent: offline is offline.
            if let Some(InputValue::Axis(real)) = fed.get_mut(input) {
                *real = held + (*real - held) * k;
            }
        }
        Cow::Owned(fed)
    }

    /// While letting go: step again soon, so the axes ease back even with no new input.
    pub fn next_change(&self, now: Duration) -> Option<Duration> {
        self.since.map(|_| now + EASE_STEP)
    }
}

/// The real devices' axes (not zones, not merges: the evaluator works them out from these). Not a game's values: the
/// game's truth, never frozen (E6).
fn axes(inputs: &InputState) -> impl Iterator<Item = (InputRef, f64)> + '_ {
    inputs.iter().filter_map(|(&input, value)| match value {
        InputValue::Axis(v) if input.device.is_physical() => Some((input, *v)),
        _ => None,
    })
}

#[cfg(test)]
mod tests;
