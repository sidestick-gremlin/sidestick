//! The step skip (DESIGN.md "Device health": the calibration's "Applied first", the step skip): when no input changed
//! since the last step, nothing touched the engine and no time-driven change is due, the next step would give the same
//! outputs: the last ones are kept instead.
//!
//! A calibrated axis at rest sits in its rest band (one value), so a device's noise then costs a compare, not a
//! step. Only the step is skipped: the caller still writes the kept outputs (vJoy and the keys only send changes),
//! the keep-alive, notices and the rest run as before.

use std::time::Duration;

use super::{Evaluator, InputState, Outputs};
use crate::profile::Profile;

/// When the outputs may next change with the inputs as they are.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Steady {
    /// Something eases (smoothing, an axis handover): every step gives a new value. Or the next step has work
    /// left by this one (a mode change), or a sequence's color under a blink.
    No,
    /// Until this time (a pulse, a long press, a macro's next step, a device's grace, an LED line).
    Until(Duration),
    Always,
}

impl Evaluator {
    /// Read right after a step, with the step's `now`.
    fn steady(&self, now: Duration) -> Steady {
        let easing = self.smoothers.iter().flatten().any(|s| !s.settled()) || self.axes_easing();
        // Left for the next step: the stacks in charge after a mode change (worked out again there).
        // Or what shows under a blink comes from a sequence playing: its color is read at each step.
        let pending = self.effective.is_none() || self.zones_stale || self.leds_held.timed;
        if easing || pending {
            return Steady::No;
        }
        match self.next_change(now) {
            Some(at) => Steady::Until(at),
            None => Steady::Always,
        }
    }

    /// A wake whose step is skipped: what counts time from the last step (smoothing) moves on as a step would,
    /// from the last wake (`last`) to this one.
    fn idle(&mut self, last: Duration, now: Duration) {
        for s in self.smoothers.iter_mut().flatten() {
            s.idle(last, now);
        }
    }

    /// Grows each time something other than a step changed the engine (a profile, an edit, the game away or back,
    /// macros stopped).
    pub fn touched(&self) -> u64 {
        self.touched
    }
}

/// Steps the evaluator, or keeps its last outputs when the step would change nothing.
///
/// It owns the inputs of the last step and their outputs: two input buffers swapped on a step, never cloned.
#[derive(Debug, Default)]
pub struct StepGate {
    /// The inputs fed at the last step.
    last: InputState,
    /// The outputs of the last step; None before the first.
    kept: Option<Outputs>,
    /// The evaluator's [`Evaluator::touched`] at the last step.
    touched: u64,
    /// The last wake's time, stepped or skipped.
    wake: Duration,
    /// Read at the last step: when its outputs may change on their own.
    steady: Option<Steady>,
    /// Steps and skips since the last [`Self::take_counts`].
    stepped: u64,
    skipped: u64,
}

impl StepGate {
    /// Steps for these inputs at `now`, or keeps the last step's outputs when nothing could change them; then
    /// [`Self::parts`] holds the outputs. `may_skip` false steps whatever (the caller's own reasons: an input hold
    /// feeding eased values, a profile switch). On a step, `inputs` gets back the gate's older buffer (for the
    /// caller to clear and refill). Returns whether it stepped.
    pub fn step(
        &mut self,
        evaluator: &mut Evaluator,
        profile: &Profile,
        inputs: &mut InputState,
        now: Duration,
        may_skip: bool,
    ) -> bool {
        let stepped = if may_skip && self.can_skip(evaluator, inputs, now) {
            evaluator.idle(self.wake, now);
            self.skipped += 1;
            false
        } else {
            let out = evaluator.step(profile, inputs, now);
            // A wheel step is a click per step, a brightness step and a game command events: the next one must be stepped, not sent again
            // (the kept outputs would carry them to the skipped step).
            self.steady = Some(
                if out.wheel != 0 || out.brightness != 0 || !out.game.is_empty() {
                    Steady::No
                } else {
                    evaluator.steady(now)
                },
            );
            self.touched = evaluator.touched();
            self.kept = Some(out);
            std::mem::swap(inputs, &mut self.last);
            self.stepped += 1;
            true
        };
        self.wake = now;
        stepped
    }

    fn can_skip(&self, evaluator: &Evaluator, inputs: &InputState, now: Duration) -> bool {
        let due = match self.steady {
            None | Some(Steady::No) => return false,
            Some(Steady::Until(at)) => now >= at,
            Some(Steady::Always) => false,
        };
        // The cheap checks first; the inputs' compare last.
        !due && self.kept.is_some() && evaluator.touched() == self.touched && *inputs == self.last
    }

    /// The inputs the kept outputs were stepped from: what the engine sees now.
    pub fn inputs(&self) -> &InputState {
        &self.last
    }

    /// The kept outputs and their inputs, together (None before the first step).
    pub fn parts(&mut self) -> Option<(&InputState, &mut Outputs)> {
        let out = self.kept.as_mut()?;
        Some((&self.last, out))
    }

    /// Steps and skips since the last call: (stepped, skipped).
    pub fn take_counts(&mut self) -> (u64, u64) {
        let counts = (self.stepped, self.skipped);
        self.stepped = 0;
        self.skipped = 0;
        counts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse_profile;
    use crate::input::InputValue;

    fn profile(invert: bool) -> Profile {
        parse_profile(&format!(
            "format = 1\n\n[profile]\nname = \"Edit\"\n\n[[stack]]\n\
             from = {{ device = \"0b1c2d3e-0000-4000-8000-000000000001\", axis = \"x\" }}\n\n\
             [[stack.action]]\nto = {{ vjoy = 1, axis = \"x\" }}\ninvert = {invert}\n"
        ))
        .unwrap()
    }

    /// A live edit touches the evaluator: the same inputs step again, so the edit shows at once (no other test fails
    /// without `edit_profile`'s count).
    #[test]
    fn a_live_edit_steps_again() {
        let (old, new) = (profile(false), profile(true));
        let input = old.stacks[0].input;
        let mut evaluator = Evaluator::default();
        let mut gate = StepGate::default();
        let ms = Duration::from_millis;
        let fresh = || InputState::from([(input, InputValue::Axis(0.5))]);
        assert!(gate.step(&mut evaluator, &old, &mut fresh(), ms(1), true));
        assert!(
            !gate.step(&mut evaluator, &old, &mut fresh(), ms(2), true),
            "nothing changed: skipped"
        );
        evaluator.edit_profile(&old, &new);
        assert!(
            gate.step(&mut evaluator, &new, &mut fresh(), ms(3), true),
            "the edit steps"
        );
    }
}
