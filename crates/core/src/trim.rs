//! Trim (DESIGN.md "Trim"): an axis's third modifier. Another axis, a knob say, adds to what the axis gives the game: the
//! stick let go holds the nose up. In its middle, the axis is as its curve makes it.
//!
//! An action of its own under an output, as a saturation, on whichever curve drives it there. Here: the action, its math and
//! the one axis per knob (T17). What it shares with a saturation is in [`crate::modifier`]. When it applies: [`crate::eval`].

use crate::axis::AxisSetup;
use crate::input::InputRef;
use crate::merge_edit::same_axis;
use crate::profile::{Action, ActionKind, AxisTarget, Profile};
use crate::saturation::MAX_DEFAULT;
use crate::screen::Screen;
use crate::travel::Travel;

/// One output's trim in a stack.
#[derive(Debug, Clone, PartialEq)]
pub struct Trim {
    /// The output it acts on, driven by the stack's axis actions.
    pub target: AxisTarget,
    /// What the knob's end adds or takes away, in the output's own % ([`crate::saturation::MAX`]).
    pub max: u8,
    /// The axis that moves it: a device's or one moved by steps, read raw, its middle adding nothing. None: nothing yet.
    pub by: Option<InputRef>,
    /// The knob's low end adds instead.
    pub invert: bool,
    /// The key its real amount shows on (DESIGN.md "A built-in screen"): always with one picked.
    pub screen: Option<Box<Screen>>,
}

impl Trim {
    pub fn new(target: AxisTarget) -> Self {
        Self {
            target,
            max: MAX_DEFAULT,
            by: None,
            invert: false,
            screen: None,
        }
    }

    /// What it adds with what moves it at `knob` (-1 … 1), a share of the output's own %: 0.12 is 12 %.
    pub fn offset(&self, knob: f64) -> f64 {
        let up = knob.clamp(-1.0, 1.0) * f64::from(self.max) / 100.0;
        if self.invert { -up } else { up }
    }

    /// An action's, if it is one.
    pub fn of(action: &Action) -> Option<&Self> {
        match &action.kind {
            ActionKind::Trim(t) => Some(t),
            _ => None,
        }
    }
}

/// The output (-1 … 1, as [`AxisSetup::apply`] or a saturation gives it) with the trim added whole, cut at the output's limit.
/// `one_sided`: whether the output reads from 0 to 100 %, a % then being half as much of the full range.
pub fn apply(
    setup: &AxisSetup,
    part: Option<(Travel, Travel)>,
    out: f64,
    offset: f64,
    one_sided: bool,
) -> f64 {
    let (low, high) = setup.ends(part.is_some());
    let add = if one_sided { 2.0 * offset } else { offset };
    (out + add).clamp(low, high)
}

impl Profile {
    /// The trims `input` moves, (stack, action) in the profile's order: "Trim of", on the knob's card.
    pub fn trimmed_by(&self, input: InputRef) -> Vec<(usize, usize)> {
        self.trims()
            .filter(|(.., t)| t.by == Some(input))
            .map(|(s, a, _)| (s, a))
            .collect()
    }

    /// Every trim, (stack, action), in the profile's order.
    pub fn trims(&self) -> impl Iterator<Item = (usize, usize, &Trim)> {
        (self.stacks.iter().enumerate()).flat_map(|(s, stack)| {
            (stack.actions.iter().enumerate())
                .filter_map(move |(a, action)| Some((s, a, Trim::of(action)?)))
        })
    }

    /// **A knob trims one axis, in every mode** (T17): the first trim in the profile's order keeps it, one on another axis
    /// stays, moved by nothing. An axis and a merge it's in count as one, two axes of one merge don't. At load and after each
    /// edit that can make it so: a merge edited to another axis, a removed device brought back, a file edited by hand.
    pub(crate) fn settle_trims(&mut self) {
        let mut kept: Vec<(InputRef, InputRef)> = Vec::new();
        let mut lost: Vec<(usize, usize)> = Vec::new();
        for (s, a, trim) in self.trims() {
            let Some(by) = trim.by else {
                continue;
            };
            let axis = self.stacks[s].input;
            let elsewhere =
                |&(knob, other): &(_, _)| knob == by && !same_axis(&self.merges, other, axis);
            if kept.iter().any(elsewhere) {
                lost.push((s, a));
            } else {
                kept.push((by, axis));
            }
        }
        for (s, a) in lost {
            if let ActionKind::Trim(t) = &mut self.stacks[s].actions[a].kind {
                t.by = None;
            }
        }
    }
}

#[cfg(test)]
mod tests;
