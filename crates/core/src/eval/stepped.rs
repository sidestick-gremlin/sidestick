//! Stepped axes (DESIGN.md "Encoder to axis"): what each holds, moved by its buttons, added to the inputs before a step
//! as the merges are. The value is SideStick's own: a mode where it's off or a short dropout doesn't move it (EDGE_CASES
//! T6), a new profile and its device gone put it back in the middle.

use std::time::Duration;

use super::{Evaluator, InputState};
use crate::input::{Control, DeviceId, InputRef, InputValue};
use crate::modes::ModeState;
use crate::profile::Profile;
use crate::set_axis::SetAxis;
use crate::stepped::{step, stepped_input, stepped_of};
use crate::times::{TimeOf, Times};

/// One axis: where it is, and its buttons. The engine's own, and what the window's "Try it" bar moves: one feel.
#[derive(Debug, Clone, Default)]
pub struct Stepped {
    value: f64,
    up: Stepper,
    down: Stepper,
    reset: Stepper,
}

/// One of its buttons, between steps.
#[derive(Debug, Clone, Copy, Default)]
struct Stepper {
    /// Which button: another one starts afresh.
    input: Option<InputRef>,
    /// Down at the last step. None: not read (a start, its device away), so one found down is no press (X8, D16).
    was: Option<bool>,
    /// Held: when it steps again.
    next: Option<Duration>,
    /// Its clicks counted so far, for one its device counts. None: not read, so the first count read is where it starts,
    /// never a difference.
    count: Option<u32>,
    /// The last click counted while its axis was on: its press, and those before it, aren't for the button's own stack,
    /// even played once a mode turned the axis off.
    taken: Option<u32>,
}

impl Stepper {
    /// How many steps it asks for now: its clicks since the last step, else its press, then more while held if it
    /// `repeats` (as a game "Step").
    fn steps(
        &mut self,
        Read { button, clicks }: Read,
        on: bool,
        repeats: bool,
        now: Duration,
        times: &Times,
    ) -> u32 {
        let was = std::mem::replace(&mut self.was, button);
        if let Some(total) = clicks {
            let before = self.count.replace(total);
            if before.is_none() {
                self.taken = None;
            }
            self.next = None;
            if !on {
                return 0;
            }
            self.taken = Some(total);
            // Fewer than before: counted from the start again, by a thread started anew.
            return before.map_or(0, |b| total.saturating_sub(b));
        }
        self.count = None;
        if button != Some(true) || !on {
            // Let go, or its axis turned off under it: a new press only from there.
            self.next = None;
            return 0;
        }
        if was == Some(false) {
            self.next = repeats.then_some(now + times.get(TimeOf::StepPause));
            return 1;
        }
        // A late wake steps once, never a burst.
        if self.next.is_some_and(|t| now >= t) {
            self.next = Some(now + times.get(TimeOf::StepEvery));
            return 1;
        }
        0
    }
}

/// What a button of a stepped axis reads now.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Read {
    /// Down or not. None: not read (its device away).
    pub button: Option<bool>,
    /// Its clicks so far, if its device counts them.
    pub clicks: Option<u32>,
}

impl Stepped {
    /// Moves it by what its buttons (up, down, reset) did since the last time, `clicks` from end to end. `on`: a mode
    /// doesn't turn it off.
    pub fn feed(
        &mut self,
        buttons: [Option<InputRef>; 3],
        clicks: u16,
        read: impl Fn(InputRef) -> Read,
        on: bool,
        now: Duration,
        times: &Times,
    ) {
        let steppers = [&mut self.up, &mut self.down, &mut self.reset];
        let mut asked = [0; 3];
        for (n, (input, stepper)) in buttons.into_iter().zip(steppers).enumerate() {
            if stepper.input != input {
                *stepper = Stepper {
                    input,
                    ..Stepper::default()
                };
            }
            if let Some(input) = input {
                // The reset never repeats.
                asked[n] = stepper.steps(read(input), on, n < 2, now, times);
            }
        }
        let [up, down, reset] = asked;
        self.value = match reset {
            0 => {
                let most = i64::from(clicks);
                let by = (i64::from(up) - i64::from(down)).clamp(-most, most);
                step(self.value, clicks, by as i32)
            }
            _ => 0.0,
        };
    }

    /// Puts it at a place, -1 … 1 (DESIGN.md "Set an axis"). Whether it moved.
    pub fn put(&mut self, value: f64) -> bool {
        std::mem::replace(&mut self.value, value) != value
    }

    /// Where it is, -1 … 1.
    pub fn value(&self) -> f64 {
        self.value
    }

    /// When a button held down steps it again.
    pub fn next(&self) -> Option<Duration> {
        self.up.next.into_iter().chain(self.down.next).min()
    }

    /// Whether the press `input` plays now (its click `played`) was counted here, or is about to be.
    fn spent(&self, input: InputRef, played: u32, on: bool) -> bool {
        on || [&self.up, &self.down, &self.reset]
            .iter()
            .any(|s| s.input == Some(input) && s.taken.is_some_and(|t| played <= t))
    }
}

/// Which stepped axes are on in the active modes. Worked out when the modes change, not on every update.
pub(super) fn stepped_on(profile: &Profile, modes: Option<&ModeState>) -> Vec<bool> {
    if profile.stepped.is_empty() {
        return Vec::new();
    }
    let order = match modes {
        Some(m) => m.search_order(profile),
        None => profile.lens(profile.start_mode),
    };
    (0..profile.stepped.len())
        .map(|i| profile.stepped_on(i, &order))
        .collect()
}

impl Evaluator {
    /// The stepped axes moved by this step's clicks and presses, then their values, into `out`. One whose buttons' devices
    /// are gone or never came is missing, like an offline axis (Q3); briefly away, it's there and stays where it is (T6).
    pub(super) fn add_stepped(
        &mut self,
        profile: &Profile,
        inputs: &InputState,
        now: Duration,
        out: &mut InputState,
    ) {
        // The modes as the last step left them: worked out here when they changed, kept for the stacks.
        let effective = self.take_effective(profile);
        self.effective = Some(effective);
        for (i, axis) in profile.stepped.iter().enumerate() {
            let on = self.stepped_on[i];
            let read = |input: InputRef| Read {
                button: match inputs.get(&input) {
                    Some(InputValue::Button(b)) => Some(*b),
                    _ => None,
                },
                clicks: clicks_of(inputs, input).map(|c| c.0),
            };
            let held = &mut self.stepped[i];
            let buttons = [Some(axis.up), Some(axis.down), axis.reset];
            held.feed(buttons, axis.clicks, read, on, now, &self.times);
            for input in axis.buttons() {
                if clicks_of(inputs, input).is_some_and(|(_, played)| held.spent(input, played, on))
                {
                    self.spent.push(input);
                }
            }
            if self.is_here(axis.up.device) || self.is_here(axis.down.device) {
                out.insert(stepped_input(i), InputValue::Axis(self.stepped[i].value));
            }
        }
    }

    /// A press puts a stepped axis at a place (DESIGN.md "Set an axis"), its clicks of this step counted already (T22): what reads
    /// it sees it at the next step, asked for at once. One off in this mode is put there all the same; one whose device is gone is
    /// back in the middle and stays there.
    pub(super) fn set_stepped(&mut self, profile: &Profile, set: &SetAxis) {
        let Some(i) = set.axis.and_then(stepped_of) else {
            return;
        };
        if let Some(axis) = profile.stepped.get(i)
            && (self.is_here(axis.up.device) || self.is_here(axis.down.device))
        {
            self.stepped_set |= self.stepped[i].put(set.value());
        }
    }

    /// Whether a device is there, or only briefly away (D15).
    fn is_here(&self, device: DeviceId) -> bool {
        self.seen.contains(&device) || self.missing.contains_key(&device)
    }

    /// A device just counted as gone: the stepped axes with no button left to move them go back to the middle (T6).
    pub(super) fn center_stepped(&mut self, profile: &Profile, device: DeviceId) {
        for (i, axis) in profile.stepped.iter().enumerate() {
            let devices = [axis.up.device, axis.down.device];
            if devices.contains(&device) && !devices.iter().any(|&d| self.is_here(d)) {
                self.stepped[i] = Stepped::default();
            }
        }
    }

    /// Whether what `input` drives stays as one of its devices goes: a stepped axis, or a zone on one, while a button's
    /// device is left (T6).
    pub(super) fn stays(&self, input: InputRef) -> bool {
        self.own.contains(&input) && self.devices(&input).iter().any(|&d| self.is_here(d))
    }

    /// Where each stepped axis is at the last step, by its input, for the live views; one whose device is gone left out.
    pub fn stepped_values(&self) -> impl Iterator<Item = (InputRef, f64)> + '_ {
        (0..self.stepped.len()).filter_map(|i| {
            let input = stepped_input(i);
            match self.extra.get(&input) {
                Some(InputValue::Axis(v)) => Some((input, *v)),
                _ => None,
            }
        })
    }

    /// When a button held down steps again.
    pub(super) fn stepped_next(&self) -> Option<Duration> {
        self.stepped.iter().filter_map(Stepped::next).min()
    }
}

/// A button's clicks, all of them and the one it plays now, if its device counts them.
fn clicks_of(inputs: &InputState, input: InputRef) -> Option<(u32, u32)> {
    let Control::Button(n) = input.control else {
        return None;
    };
    let counted = InputRef {
        device: input.device,
        control: Control::Clicks(n),
    };
    match inputs.get(&counted) {
        Some(InputValue::Clicks { total, played }) => Some((*total, *played)),
        _ => None,
    }
}
