//! Saturation (DESIGN.md "Saturation"): an axis's second modifier beside its curve. Another axis, a knob say, makes it
//! stronger or softer while flying. Up, full comes earlier in the stroke; down, the full stroke gives less; in its middle,
//! the axis is as its curve makes it. Counted from the axis's rest, which stays where it is.
//!
//! An action of its own under an output, acting on whichever curve drives it there. Here: the action, its math, its preset
//! (what every kind shares is in [`crate::preset_store`]) and its edits. When it applies: [`crate::eval`].
//!
//! **What moves it, once per preset in a profile**: each linked action holds it (`by`), kept the
//! same on all of them by the edits here. No list of its own in the profile, so a parked stack brings its knob back.

use std::ops::RangeInclusive;

use crate::axis::{AxisRange, AxisSetup};
use crate::input::{Control, DeviceId, InputRef};
use crate::preset::Presets;
use crate::preset_store::{self, PresetError, PresetId, PresetKind, PresetLink};
use crate::profile::{Action, ActionKind, AxisTarget, Profile, ProfileDevice, part_travel};
use crate::stepped::stepped_of;
use crate::travel::Travel;

/// The maximum, in % of the stroke, both ways.
pub const MAX: RangeInclusive<u8> = 5..=75;
/// A new one's.
pub const MAX_DEFAULT: u8 = 30;

/// The least stroke left between the rest and full, however strong.
const SLIVER: f64 = 0.02;

/// One output's saturation in a stack.
#[derive(Debug, Clone, PartialEq)]
pub struct Saturation {
    /// The output it acts on, driven by the stack's axis actions.
    pub target: AxisTarget,
    /// At the knob's end, full comes this much earlier or gives this much less, in % ([`MAX`]).
    pub max: u8,
    /// The axis that moves it: a device's or one moved by steps, read raw, its middle changing nothing. None: nothing yet.
    pub by: Option<InputRef>,
    /// Linked to a preset, by its ID: `max` is the preset's, mounted at load.
    pub preset: Option<PresetLink>,
    /// Its own copy of a deleted preset, by that preset's name.
    pub was_preset: Option<String>,
}

impl Saturation {
    pub fn new(target: AxisTarget) -> Self {
        Self {
            target,
            max: MAX_DEFAULT,
            by: None,
            preset: None,
            was_preset: None,
        }
    }

    /// How strong with what moves it at `knob` (-1 … 1): 0 as the curve is, above stronger, below softer.
    pub fn strength(&self, knob: f64) -> f64 {
        knob.clamp(-1.0, 1.0) * f64::from(self.max) / 100.0
    }

    /// An action's, if it is one.
    pub fn of(action: &Action) -> Option<&Self> {
        match &action.kind {
            ActionKind::Saturation(s) => Some(s),
            _ => None,
        }
    }

    fn of_mut(action: &mut Action) -> Option<&mut Self> {
        match &mut action.kind {
            ActionKind::Saturation(s) => Some(s),
            _ => None,
        }
    }
}

/// Whether an axis can move a saturation: a device's, or one moved by steps.
pub fn can_move(input: InputRef) -> bool {
    matches!(input.control, Control::Axis(_))
        && (input.device.is_physical() || stepped_of(input).is_some())
}

/// Where an axis rests in its stroke: what its strength is counted from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Rest {
    #[default]
    Center,
    /// At its low stop; a part at its low end (T7).
    Low,
    /// At its high stop (inverted, O4).
    High,
}

/// The output for a raw value (-1 … 1), as [`AxisSetup::apply`] gives it, at this strength ([`Saturation::strength`]).
pub fn apply(
    setup: &AxisSetup,
    part: Option<(Travel, Travel)>,
    rest: Rest,
    value: f64,
    strength: f64,
) -> f64 {
    // The stroke from 0 for a one-sided axis or a part, from -1 for a centered one: its low stop.
    let one_sided = part.is_some() || setup.range == AxisRange::OneSided;
    let low = if one_sided { 0.0 } else { -1.0 };
    let value = value.clamp(-1.0, 1.0);
    let at = match part {
        Some(part) => part_travel(value, part),
        None if one_sided => (value + 1.0) / 2.0,
        None => value,
    };
    let shape = |x: f64| match one_sided {
        true => setup.apply_travel(x),
        false => setup.apply(x),
    };
    if strength > 0.0 {
        return shape(sooner(setup, rest, low, at, strength));
    }
    // Toward what it gives at rest, so rest stays rest whatever the curve.
    let still = shape(match rest {
        Rest::Center => setup.deadzone.center_band().1,
        Rest::Low => low,
        Rest::High => 1.0,
    });
    still + (shape(at) - still) * (1.0 + strength.max(-1.0))
}

/// The place in the stroke whose output `at` gets: full where the end deadzone starts, `strength` of the way nearer the rest.
/// The rest's own deadzone keeps its size.
fn sooner(setup: &AxisSetup, rest: Rest, low: f64, at: f64, strength: f64) -> f64 {
    let dz = &setup.deadzone;
    let (low_end, high_end) = (dz.low_end(), dz.high_end());
    // One side, going up from `origin`: still until `from`, full at `end`.
    let side = |x: f64, origin: f64, from: f64, end: f64| {
        if x <= from {
            return x;
        }
        let near = (origin + (end - origin) * (1.0 - strength)).max((from + SLIVER).min(end));
        (from + (x - from) * (end - from) / (near - from)).min(end)
    };
    match rest {
        Rest::Low => side(at, low, low + low_end, 1.0 - high_end),
        // Seen from the high stop.
        Rest::High => {
            let turned = 1.0 + low;
            turned - side(turned - at, low, low + high_end, 1.0 - low_end)
        }
        Rest::Center => {
            let (band_low, band_high) = dz.center_band();
            if at < band_low {
                -side(-at, 0.0, -band_low, 1.0 - low_end)
            } else {
                side(at, 0.0, band_high, 1.0 - high_end)
            }
        }
    }
}

/// Where full comes in the stroke, from the rest (1: its end), at this strength: the end that comes last when the two ends of
/// a centered axis differ. Softer never moves it.
pub fn full_at(setup: &AxisSetup, rest: Rest, strength: f64) -> f64 {
    let dz = &setup.deadzone;
    let near =
        |edge: f64, end: f64| (end * (1.0 - strength.max(0.0))).max((edge + SLIVER).min(end));
    let (low, high) = (1.0 - dz.low_end(), 1.0 - dz.high_end());
    match rest {
        Rest::Low => near(dz.low_end(), high),
        Rest::High => near(dz.high_end(), low),
        Rest::Center => {
            let (band_low, band_high) = dz.center_band();
            near(band_high, high).max(near(-band_low, low))
        }
    }
}

/// A named saturation: its maximum. What moves it is each profile's.
#[derive(Debug, Clone, PartialEq)]
pub struct SaturationPreset {
    /// Fixed for life ([`PresetId`]); the nil one only between reading a file with none and the store's load.
    pub id: PresetId,
    /// Unique on this PC, case aside.
    pub name: String,
    pub max: u8,
}

fn at(profile: &mut Profile, s: usize, a: usize) -> Option<&mut Saturation> {
    Saturation::of_mut(profile.stacks.get_mut(s)?.actions.get_mut(a)?)
}

impl PresetKind for SaturationPreset {
    const WHAT: &'static str = "saturation preset";
    const KIND: &'static str = "saturations";
    fn id(&self) -> PresetId {
        self.id
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn set_id(&mut self, id: PresetId) {
        self.id = id;
    }
    fn set_name(&mut self, name: String) {
        self.name = name;
    }
    fn link(action: &Action) -> Option<&PresetLink> {
        Saturation::of(action)?.preset.as_ref()
    }
    fn slots(action: &mut Action) -> Option<(&mut Option<PresetLink>, &mut Option<String>)> {
        Saturation::of_mut(action).map(|s| (&mut s.preset, &mut s.was_preset))
    }
    fn put(&self, profile: &mut Profile, s: usize, a: usize) {
        if let Some(x) = at(profile, s, a) {
            x.max = self.max;
        }
    }
    fn from_action(
        profile: &Profile,
        s: usize,
        a: usize,
        id: PresetId,
        name: &str,
    ) -> Result<Self, PresetError> {
        let action = profile.stacks.get(s).and_then(|x| x.actions.get(a));
        let own = action
            .and_then(Saturation::of)
            .ok_or(PresetError::WrongAction)?;
        Ok(Self {
            id,
            name: name.to_string(),
            max: own.max,
        })
    }
    /// Missing: the axis is as its curve makes it.
    fn when_missing(action: &mut Action) {
        if let Some(s) = Saturation::of_mut(action) {
            s.max = 0;
        }
    }
}

/// Mounts the saturation presets a profile uses ([`preset_store::mount`]). Returns what's missing, with where (those axes are
/// as their curves are).
pub fn mount(profile: &mut Profile, presets: &Presets) -> Vec<String> {
    let problems = preset_store::mount(profile, &presets.saturations);
    // A file edited by hand, a parked stack brought back: the first in the profile's order says it for its preset.
    let mut said: Vec<(PresetLink, InputRef)> = Vec::new();
    for s in profile.saturations() {
        if let (Some(link), Some(by)) = (&s.preset, s.by)
            && !said.iter().any(|(l, _)| l == link)
        {
            said.push((link.clone(), by));
        }
    }
    for (link, by) in said {
        profile.move_linked(&link, Some(by));
    }
    problems
}

impl Profile {
    /// Every saturation, in the profile's order.
    pub fn saturations(&self) -> impl Iterator<Item = &Saturation> {
        (self.stacks.iter().flat_map(|s| &s.actions)).filter_map(Saturation::of)
    }

    /// Where an axis action's stroke rests: the center, or its low stop when it's one-sided or a part, its high one inverted
    /// (O4, T7). On a game axis resting at its low end (a throttle), from there too, as a merge counts its levers (T12).
    pub fn rest_of(
        &self,
        setup: &AxisSetup,
        part: Option<(Travel, Travel)>,
        target: &AxisTarget,
    ) -> Rest {
        let low = match target {
            AxisTarget::Game(g) => {
                (self.games.iter()).any(|x| x.signature == g.game && x.rests_low(&x.one_axis(g)))
            }
            AxisTarget::VJoy(_) => false,
        };
        if part.is_none() && setup.range == AxisRange::Centered && !low {
            Rest::Center
        } else if setup.invert {
            Rest::High
        } else {
            Rest::Low
        }
    }

    /// The saturations `input` moves, (stack, action) in the profile's order: "Saturation of", on the knob's card.
    pub fn saturated_by(&self, input: InputRef) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        for (s, stack) in self.stacks.iter().enumerate() {
            for (a, action) in stack.actions.iter().enumerate() {
                if Saturation::of(action).is_some_and(|x| x.by == Some(input)) {
                    found.push((s, a));
                }
            }
        }
        found
    }

    /// Every saturation linked to that preset is moved by `by`.
    fn move_linked(&mut self, link: &PresetLink, by: Option<InputRef>) {
        for s in
            (self.stacks.iter_mut().flat_map(|s| &mut s.actions)).filter_map(Saturation::of_mut)
        {
            if s.preset.as_ref() == Some(link) {
                s.by = by;
            }
        }
    }

    /// The `a`-th action of the `s`-th stack just changed from `old`. What moves a linked one is its preset's here: changed
    /// on one, changed on all; just linked, it takes the others'.
    pub(crate) fn follow_linked(&mut self, s: usize, a: usize, old: &Action) {
        let Some(new) = Saturation::of(&self.stacks[s].actions[a]) else {
            return;
        };
        let (by, link) = (new.by, new.preset.clone());
        let old = Saturation::of(old);
        if let Some(link) = link {
            let was_linked = old.is_some_and(|o| o.preset.as_ref() == Some(&link));
            if was_linked {
                self.move_linked(&link, by);
            } else {
                let others = (self.stacks.iter().enumerate())
                    .flat_map(|(i, x)| x.actions.iter().enumerate().map(move |(j, y)| ((i, j), y)))
                    .filter(|&(place, _)| place != (s, a))
                    .filter_map(|(_, y)| Saturation::of(y));
                let theirs = (others.filter(|o| o.preset.as_ref() == Some(&link)))
                    .map(|o| o.by)
                    .next();
                if let (Some(theirs), Some(x)) = (theirs, at(self, s, a)) {
                    x.by = theirs;
                }
            }
        }
        let by = Saturation::of(&self.stacks[s].actions[a]).and_then(|x| x.by);
        if let Some(by) = by
            && old.and_then(|o| o.by) != Some(by)
        {
            self.keep_mover_listed(by.device);
        }
    }

    /// The device just picked to move a saturation stays in the profile once its own stacks went, as a merge's do. Only then:
    /// one removed from the profile never comes back by another edit.
    fn keep_mover_listed(&mut self, id: DeviceId) {
        if id.is_physical() && !self.members().contains(&id) {
            self.device_list.push(ProfileDevice {
                id,
                optional: false,
                mapped_by_hand: false,
            });
        }
    }

    /// The `s`-th stack's saturations left with no curve on their output go with the last one.
    pub(crate) fn drop_lone_saturations(&mut self, s: usize) {
        let games = &self.games;
        let actions = &mut self.stacks[s].actions;
        let driven: Vec<AxisTarget> = actions
            .iter()
            .filter_map(|a| axis_target(a, games))
            .collect();
        actions.retain(|a| Saturation::of(a).is_none_or(|x| driven.contains(&x.target.one(games))));
    }

    /// An axis action of the `s`-th stack went from `from` to `to`: with none left on `from`, its saturation follows, unless
    /// `to` has one.
    pub(crate) fn follow_output(&mut self, s: usize, from: &AxisTarget, to: &AxisTarget) {
        let games = &self.games;
        let (from, to) = (from.one(games), to.one(games));
        let actions = &mut self.stacks[s].actions;
        let left = (actions.iter()).any(|a| axis_target(a, games).as_ref() == Some(&from));
        let on = |a: &Action, t: &AxisTarget| {
            Saturation::of(a).is_some_and(|x| x.target.one(games) == *t)
        };
        if from != to && !left && !actions.iter().any(|a| on(a, &to)) {
            for a in actions.iter_mut().filter(|a| on(a, &from)) {
                if let Some(x) = Saturation::of_mut(a) {
                    x.target = to.clone();
                }
            }
        }
        self.drop_lone_saturations(s);
    }

    /// A stepped axis was deleted: what it moved is moved by nothing; `shift` renumbers those after it.
    pub(crate) fn renumber_movers(&mut self, gone: InputRef, shift: impl Fn(&mut InputRef)) {
        for s in
            (self.stacks.iter_mut().flat_map(|s| &mut s.actions)).filter_map(Saturation::of_mut)
        {
            if s.by == Some(gone) {
                s.by = None;
            }
            if let Some(by) = &mut s.by {
                shift(by);
            }
        }
    }
}

fn axis_target(a: &Action, games: &[crate::game::GameInputs]) -> Option<AxisTarget> {
    match &a.kind {
        ActionKind::Axis { target, .. } => Some(target.one(games)),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
