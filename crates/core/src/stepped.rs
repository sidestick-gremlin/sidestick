//! An axis SideStick keeps itself, moved by steps (DESIGN.md "Encoder to axis"): a knob's clicks or two buttons move it up
//! and down, a third one puts it back in the middle. Shown on its buttons like a merge on its axes: its stack replaces
//! theirs where it's on, theirs kept. Here: the axis, its step, and its edits from the GUI, each one change to the
//! profile (checked, saved, Ctrl+Z like any other edit). What it holds while the engine runs: [`crate::eval`].

use std::fmt;
use std::ops::RangeInclusive;

use crate::axis::{AxisRange, AxisSetup};
use crate::input::{Axis, Control, DeviceId, InputRef};
use crate::profile::{
    ActionKind, AxisTarget, ItemId, Merge, ModeId, Profile, ProfileDevice, Stack, merge_input,
    merge_of,
};

/// How many clicks from end to end: "Coarse" to "Fine".
pub const CLICKS: RangeInclusive<u16> = 10..=400;
/// A new one's: 2 % a click, 10 seconds from end to end held.
pub const CLICKS_DEFAULT: u16 = 100;

/// An axis moved by steps, its buttons the user's to pick (nothing guessed).
#[derive(Debug, Clone, PartialEq)]
pub struct SteppedAxis {
    pub id: ItemId,
    pub name: String,
    /// Two different buttons, on one device or two.
    pub up: InputRef,
    pub down: InputRef,
    /// Back to the middle.
    pub reset: Option<InputRef>,
    /// Its step, as the clicks from one end to the other ([`CLICKS`]). It sets the held speed too.
    pub clicks: u16,
    /// Its switch, per mode, as a merge's ([`Merge::modes`]): only the modes that say otherwise than their parent.
    pub modes: Vec<(ModeId, bool)>,
}

/// The decimals a number in % needs for each click of `step` % to show: none when they're whole.
fn decimals_for(step: f64) -> u8 {
    match step {
        _ if (step - step.round()).abs() < 1e-6 => 0,
        0.1.. => 1,
        _ => 2,
    }
}

/// The decimals of what `clicks` from end to end add as a trim, up to `max` % (DESIGN.md "Trim", point 8).
pub fn trim_decimals(max: u8, clicks: u16) -> u8 {
    decimals_for(2.0 * f64::from(max) / f64::from(clicks.max(1)))
}

/// The same where such an axis is, or what a straight output of it gives: from 0 to 100 % `one_sided`, else from -100.
pub fn place_decimals(one_sided: bool, clicks: u16) -> u8 {
    let span = if one_sided { 100.0 } else { 200.0 };
    decimals_for(span / f64::from(clicks.max(1)))
}

/// The same on an output of such an axis. Curved, its clicks are no longer all one size.
pub fn output_decimals(setup: &AxisSetup, part: bool, clicks: u16) -> u8 {
    let one_sided = part || setup.range == AxisRange::OneSided;
    let straight = place_decimals(one_sided, clicks);
    if setup.is_plain() {
        straight
    } else {
        straight.max(1)
    }
}

impl SteppedAxis {
    /// Its buttons: up, down, then reset if it has one.
    pub fn buttons(&self) -> impl Iterator<Item = InputRef> + use<> {
        [Some(self.up), Some(self.down), self.reset]
            .into_iter()
            .flatten()
    }
}

/// How stepped axis `i` is read by stacks and merges: an axis of a virtual device of its own, below the merges'.
pub fn stepped_input(i: usize) -> InputRef {
    InputRef {
        device: DeviceId(uuid::Uuid::from_u128(DeviceId::STEPPED - i as u128)),
        control: Control::Axis(Axis::X),
    }
}

/// Which stepped axis a device is, if it is one.
pub fn stepped_index(device: DeviceId) -> Option<usize> {
    let i = DeviceId::STEPPED.checked_sub(device.0.as_u128())?;
    (i < 1 << 16).then_some(i as usize)
}

/// Which stepped axis an input is, if it is one.
pub fn stepped_of(input: InputRef) -> Option<usize> {
    stepped_index(input.device)
}

/// Where the axis goes from `value` (-1 … 1) after `by` clicks up (down when negative), `clicks` from end to end. It
/// stops at the ends. Every click lands on one of the same places, the exact middle among them, so counting back always
/// finds it: from between two places (a step just changed, an end the steps don't fall on), the next one that way.
pub fn step(value: f64, clicks: u16, by: i32) -> f64 {
    /// A place reached by adding up steps is that place.
    const NEAR: f64 = 1e-6;
    let size = 2.0 / f64::from(clicks.max(1));
    let at = value / size;
    let from = match by {
        0 => return value,
        1.. => (at + NEAR).floor(),
        _ => (at - NEAR).ceil(),
    };
    ((from + f64::from(by)) * size).clamp(-1.0, 1.0)
}

/// A stepped axis as the GUI's dialog sets it.
#[derive(Debug, Clone, PartialEq)]
pub struct SteppedSpec {
    pub name: String,
    pub up: InputRef,
    pub down: InputRef,
    pub reset: Option<InputRef>,
    pub clicks: u16,
}

/// Why an edit couldn't be made. On an error, the profile is as it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteppedError {
    NoSuchAxis,
    NoSuchMode,
    /// A name empty, or another stepped axis's.
    BadName,
    /// A source that isn't a device's button.
    NotAButton,
    /// One button twice.
    SameButton,
    /// A button already moving another axis.
    InAnother,
    /// Outside [`CLICKS`].
    BadStep,
}

impl fmt::Display for SteppedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoSuchAxis => "that axis isn't in the profile any more",
            Self::NoSuchMode => "that mode isn't in the profile any more",
            Self::BadName => "an axis moved by buttons needs a name of its own",
            Self::NotAButton => "an axis is moved by a device's buttons",
            Self::SameButton => "up, down and reset are different buttons",
            Self::InAnother => "that button moves another axis already",
            Self::BadStep => "an axis takes 10 to 400 clicks from end to end",
        })
    }
}

impl std::error::Error for SteppedError {}

/// A switch per mode (a merge's, a stepped axis's) looking through `order` (modes, nearest first): the first mode that
/// says, on when none does.
pub(crate) fn switched(switches: &[(ModeId, bool)], order: &[ModeId]) -> bool {
    order
        .iter()
        .find_map(|mode| switches.iter().find(|(at, _)| at == mode))
        .is_none_or(|&(_, on)| on)
}

/// Such a switch set in `mode`, whose parent says `parent`: only a difference is stored.
pub(crate) fn set_switch(switches: &mut Vec<(ModeId, bool)>, mode: ModeId, parent: bool, on: bool) {
    switches.retain(|(m, _)| *m != mode);
    if on != parent {
        switches.push((mode, on));
        switches.sort_by_key(|(m, _)| m.0);
    }
}

impl Profile {
    /// The decimals an axis output is shown with, so each click of what moves it shows: an axis moved by steps sent there, or trimming it
    /// there. None on any other.
    pub fn axis_decimals(&self, target: &AxisTarget) -> u8 {
        let clicks = |input: InputRef| Some(self.stepped.get(stepped_of(input)?)?.clicks);
        (self.stacks.iter())
            .flat_map(|s| s.actions.iter().map(move |a| (s.input, a)))
            .filter_map(|(input, a)| match &a.kind {
                ActionKind::Axis { setup, target: to } if to == target => {
                    Some(output_decimals(setup, a.part.is_some(), clicks(input)?))
                }
                ActionKind::Trim(t) if t.target == *target => {
                    Some(trim_decimals(t.max, clicks(t.by?)?))
                }
                _ => None,
            })
            .max()
            .unwrap_or(0)
    }

    /// The stepped axis a button moves or resets, if any.
    pub fn stepped_by(&self, input: InputRef) -> Option<usize> {
        self.stepped
            .iter()
            .position(|a| a.buttons().any(|b| b == input))
    }

    /// Whether stepped axis `i` is on looking through `order` (modes, nearest first): its buttons step it and its stack
    /// runs; off, they're plain buttons with their own stacks and the value waits. The one rule the engine and the device
    /// view use, as [`Profile::merge_state`].
    pub fn stepped_on(&self, i: usize, order: &[ModeId]) -> bool {
        switched(&self.stepped[i].modes, order)
    }

    /// A new one (the last), on in every mode, with one empty stack, in Default: what a button does says nothing of an
    /// axis. Its buttons keep their own stacks.
    pub fn create_stepped(&mut self, spec: SteppedSpec) -> Result<usize, SteppedError> {
        self.check_stepped(&spec, None)?;
        let i = self.stepped.len();
        let id = self.new_id();
        self.stacks.push(Stack {
            input: stepped_input(i),
            mode: ModeId::DEFAULT,
            actions: Vec::new(),
            when: Default::default(),
        });
        self.stepped.push(SteppedAxis {
            id,
            name: spec.name,
            up: spec.up,
            down: spec.down,
            reset: spec.reset,
            clicks: spec.clicks,
            modes: Vec::new(),
        });
        self.keep_buttons_listed(i);
        Ok(i)
    }

    /// "Edit…": a new name, buttons or step. Its stack stays, its switches too.
    pub fn edit_stepped(&mut self, i: usize, spec: SteppedSpec) -> Result<(), SteppedError> {
        if i >= self.stepped.len() {
            return Err(SteppedError::NoSuchAxis);
        }
        self.check_stepped(&spec, Some(i))?;
        let old = &mut self.stepped[i];
        *old = SteppedAxis {
            id: old.id,
            name: spec.name,
            up: spec.up,
            down: spec.down,
            reset: spec.reset,
            clicks: spec.clicks,
            modes: std::mem::take(&mut old.modes),
        };
        self.keep_buttons_listed(i);
        Ok(())
    }

    /// "Delete…": the axis and its stacks go, its buttons run their own again. Never refused, as a merge's (C13). A merge
    /// reading it goes too, a merge of one axis being none; a saturation or a trim it moved stays, moved by
    /// nothing, and a button that set it stays, setting nothing (EDGE_CASES T21).
    pub fn delete_stepped(&mut self, i: usize) -> Result<(), SteppedError> {
        if i >= self.stepped.len() {
            return Err(SteppedError::NoSuchAxis);
        }
        let input = stepped_input(i);
        if let Some(m) = self.merged_into(input) {
            // Its place was just looked up.
            let _ = self.unmerge(m);
        }
        self.drop_stacks(|s| s.input == input);
        self.stepped.remove(i);
        let shift = |input: &mut InputRef| {
            if let Some(n) = stepped_of(*input)
                && n > i
            {
                *input = stepped_input(n - 1);
            }
        };
        for s in &mut self.stacks {
            shift(&mut s.input);
        }
        for from in self.merges.iter_mut().flat_map(|m| &mut m.from) {
            shift(from);
        }
        for set in (self.stacks.iter_mut().flat_map(|s| &mut s.actions))
            .flat_map(|a| a.kind.axes_set_mut())
        {
            if set.axis == Some(input) {
                set.axis = None;
            }
            if let Some(axis) = &mut set.axis {
                shift(axis);
            }
        }
        self.renumber_movers(input, shift);
        Ok(())
    }

    /// Its switch in `mode`, from the input's status button: as [`Profile::set_merged`].
    pub fn set_stepped(&mut self, i: usize, mode: ModeId, on: bool) -> Result<(), SteppedError> {
        if !self.mode_known(mode) {
            return Err(SteppedError::NoSuchMode);
        }
        if i >= self.stepped.len() {
            return Err(SteppedError::NoSuchAxis);
        }
        let parent = self
            .mode_parent(mode)
            .is_none_or(|p| self.stepped_on(i, &self.lens(p)));
        set_switch(&mut self.stepped[i].modes, mode, parent, on);
        Ok(())
    }

    /// The merges and the stepped axes whose switches name modes.
    pub(crate) fn mode_switches_mut(&mut self) -> impl Iterator<Item = &mut Vec<(ModeId, bool)>> {
        (self.merges.iter_mut().map(|m| &mut m.modes))
            .chain(self.stepped.iter_mut().map(|a| &mut a.modes))
    }

    /// The device inputs behind a merge's or a stepped axis's input, itself for any other: a stepped axis's buttons, a
    /// merge's axes (one may be a stepped axis).
    pub fn sources(&self, input: InputRef) -> Vec<InputRef> {
        if let Some(m) = merge_of(input) {
            let from = self.merges.get(m).map(|m: &Merge| m.from);
            return (from.into_iter().flatten())
                // Never a merge of merges, whatever a broken file says.
                .filter(|&f| merge_of(f).is_none())
                .flat_map(|f| self.sources(f))
                .collect();
        }
        match stepped_of(input) {
            Some(i) => (self.stepped.get(i).into_iter())
                .flat_map(SteppedAxis::buttons)
                .collect(),
            None => vec![input],
        }
    }

    /// The virtual axes a device is behind: the stepped axes its buttons move, the merges of its axes or of those.
    pub(crate) fn made_from(&self, device: DeviceId) -> Vec<InputRef> {
        let stepped = (0..self.stepped.len()).map(stepped_input);
        let merges = (0..self.merges.len()).map(merge_input);
        stepped
            .chain(merges)
            .filter(|&v| self.sources(v).iter().any(|s| s.device == device))
            .collect()
    }

    fn check_stepped(
        &self,
        spec: &SteppedSpec,
        editing: Option<usize>,
    ) -> Result<(), SteppedError> {
        let others = (self.stepped.iter().enumerate())
            .filter(|&(j, _)| Some(j) != editing)
            .map(|(_, a)| a.name.as_str());
        if !crate::name_free(&spec.name, others) {
            return Err(SteppedError::BadName);
        }
        if !CLICKS.contains(&spec.clicks) {
            return Err(SteppedError::BadStep);
        }
        let buttons = [Some(spec.up), Some(spec.down), spec.reset];
        for (n, input) in buttons.into_iter().flatten().enumerate() {
            if !steps(input) {
                return Err(SteppedError::NotAButton);
            }
            if self.stepped_by(input).is_some_and(|j| Some(j) != editing) {
                return Err(SteppedError::InAnother);
            }
            if buttons.into_iter().flatten().take(n).any(|b| b == input) {
                return Err(SteppedError::SameButton);
            }
        }
        Ok(())
    }

    /// Its buttons' devices stay in the profile once their own stacks went, as a merge's do.
    fn keep_buttons_listed(&mut self, i: usize) {
        let members = self.members();
        for input in self.stepped[i].buttons() {
            if !members.contains(&input.device)
                && !self.device_list.iter().any(|d| d.id == input.device)
            {
                self.device_list.push(ProfileDevice {
                    id: input.device,
                    optional: false,
                    mapped_by_hand: false,
                });
            }
        }
    }
}

/// What can step an axis: a device's button.
pub(crate) fn steps(input: InputRef) -> bool {
    input.device.is_physical() && matches!(input.control, Control::Button(_))
}

#[cfg(test)]
mod tests;
