//! Modes: the active ones, the switches, and which stack is in charge of each input.

use crate::merge_edit::MergeState;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use super::Evaluator;
use super::prepare::Inputs;
use crate::input::{InputRef, InputValue};
use crate::led::{DeviceLed, LedState};
use crate::modes::{ModeState, OverlayKind};
use crate::profile::{ModeId, Profile, Switch};

impl Evaluator {
    /// The active modes, base first, then overlays bottom to top.
    pub fn active_modes(&self) -> Vec<ModeId> {
        self.modes.as_ref().map_or_else(Vec::new, ModeState::active)
    }

    /// The game state's config in charge, if one is (IDEAS.md "The game state layer").
    pub fn game_state(&self) -> Option<ModeId> {
        self.modes.as_ref().and_then(ModeState::game_state)
    }

    /// The modes a stack is looked for in now, first match wins (the live views follow it: DESIGN.md "Which mode the
    /// editing view shows"). The default mode alone before the first step.
    pub fn search_order(&self, profile: &Profile) -> Vec<ModeId> {
        self.modes
            .as_ref()
            .map_or_else(|| vec![ModeId::DEFAULT], |m| m.search_order(profile))
    }

    /// The real devices driving each vJoy device in the active modes (DESIGN.md "Live output display", point 3).
    /// Worked out afresh: ask it when the modes change, not on every update.
    pub fn vjoy_drivers(
        &self,
        profile: &Profile,
    ) -> BTreeMap<crate::output::VJoyId, std::collections::BTreeSet<crate::input::DeviceId>> {
        profile.vjoy_drivers(&effective_stacks(profile, self.modes.as_ref()))
    }

    /// Per vJoy output, where it's driven from in the active modes: the stack's mode and its real input (Ctrl + click
    /// on the live output). Worked out afresh: ask it when the modes change, not on every update.
    pub fn vjoy_output_places(
        &self,
        profile: &Profile,
    ) -> BTreeMap<crate::output::Output, (ModeId, InputRef)> {
        profile.vjoy_output_places(&effective_stacks(profile, self.modes.as_ref()))
    }

    /// Whether the active modes changed since the last time this was asked.
    pub fn take_modes_changed(&mut self) -> bool {
        std::mem::take(&mut self.modes_changed)
    }

    /// The mode bookkeeping before a step: start mode on the first step; the inputs that started overlays
    /// end them on release (temporary) or on their next press (toggle), whatever stack they belong to by now
    /// (X2). Returns the inputs whose press was used up that way.
    pub(super) fn before_step(
        &mut self,
        profile: &Profile,
        inputs: Inputs,
        now: Duration,
    ) -> HashSet<InputRef> {
        if self.modes.is_none() {
            self.modes = Some(ModeState::new(profile.start_mode));
            self.effective = None;
            self.modes_changed = true;
        }
        let held: HashSet<InputRef> = inputs
            .iter()
            .filter(|(_, v)| matches!(v, InputValue::Button(true)))
            .map(|(k, _)| *k)
            .collect();
        // A device briefly offline keeps its overlays, and its held buttons, so the same buttons held on its
        // return are no new press (D15, D16).
        let frozen: Vec<InputRef> = self
            .was_held
            .iter()
            .filter(|&&i| self.frozen(i))
            .copied()
            .collect();
        let released: Vec<InputRef> = self
            .modes
            .as_ref()
            .map(|s| s.held_by())
            .unwrap_or_default()
            .into_iter()
            .filter(|i| !held.contains(i) && !self.frozen(*i))
            .collect();
        let Some(state) = self.modes.as_mut() else {
            return HashSet::new();
        };
        let before = state.active();
        // The game state's config: the first with a row all on now (a game briefly gone keeps its own, D15), picked
        // afresh each step (IDEAS.md "The game state layer": inside the step, as a switch) and taken
        // once the pick has held a moment (M17), at once when a game closed.
        let config = profile.pick_game_state(|i| held.contains(&i) || frozen.contains(&i));
        let at_once = std::mem::take(&mut self.game_closed_now);
        let config_changed = state.pick_game_state(config, now, at_once);
        for input in released {
            state.released(profile, input);
        }
        let mut used_up = HashSet::new();
        for &input in held.difference(&self.was_held) {
            if state.pressed_again(profile, input) {
                used_up.insert(input);
            }
        }
        if state.active() != before || config_changed {
            self.effective = None;
            self.modes_changed = true;
        }
        self.was_held = held;
        self.was_held.extend(frozen);
        used_up
    }

    /// The switch actions pressed during a step change the modes.
    pub(super) fn apply_switches(&mut self, profile: &Profile, switches: &[(Switch, InputRef)]) {
        let Some(state) = self.modes.as_mut() else {
            return;
        };
        let before = state.active();
        for &(switch, input) in switches {
            match switch {
                Switch::Hard(m) => state.hard(m),
                Switch::Temporary(m) => {
                    state.start_overlay(profile, m, OverlayKind::Temporary, input)
                }
                Switch::Toggle(m) => state.toggle(profile, m, input),
                Switch::Parent => state.parent(profile),
            }
        }
        if state.active() != before {
            self.effective = None;
            self.modes_changed = true;
        }
    }
}

/// Per stack: whether its mode is the one in charge of its input: the first mode, in the active modes'
/// search order, that has a stack for that input (DESIGN.md "Modes, as built"). Without modes, every stack is.
/// A merge and its axes: its switch decides ([`Profile::merge_state`]): merged, the axes' own don't run; unmerged, the
/// merge's doesn't. A stepped axis and its buttons alike ([`Profile::stepped_on`]). Worked out when the modes change, not
/// on every update.
pub(crate) fn effective_stacks(profile: &Profile, modes: Option<&ModeState>) -> Vec<bool> {
    let order = match modes {
        Some(m) => m.search_order(profile),
        None => vec![profile.start_mode],
    };
    let mut present: HashMap<InputRef, HashSet<ModeId>> = HashMap::new();
    for stack in &profile.stacks {
        present.entry(stack.input).or_default().insert(stack.mode);
    }
    let mut charge: Vec<bool> = profile
        .stacks
        .iter()
        .map(|stack| {
            let chosen = order
                .iter()
                .find(|m| present.get(&stack.input).is_some_and(|set| set.contains(m)));
            chosen == Some(&stack.mode)
        })
        .collect();
    for (m, merge) in profile.merges.iter().enumerate() {
        let input = crate::profile::merge_input(m);
        let state = profile.merge_state(m, &order);
        let skip = |s: &crate::profile::Stack| match state {
            MergeState::Merged => merge.from.contains(&s.input),
            MergeState::Unmerged => s.input == input,
        };
        for (s, c) in profile.stacks.iter().zip(charge.iter_mut()) {
            if skip(s) {
                *c = false;
            }
        }
    }
    for (i, axis) in profile.stepped.iter().enumerate() {
        let input = crate::stepped::stepped_input(i);
        let on = profile.stepped_on(i, &order);
        for (s, c) in profile.stacks.iter().zip(charge.iter_mut()) {
            let out = match on {
                true => axis.buttons().any(|b| b == s.input),
                false => s.input == input,
            };
            *c &= !out;
        }
    }
    charge
}

/// The LED colors the active modes paint (DESIGN.md "LED control", step 3): per LED, the first mode in the
/// stacks' search order that lists it (top overlay, base, its parents, the default mode = the profile's).
/// Worked out when the modes change, not on every update.
pub(super) fn led_paint(
    profile: &Profile,
    modes: Option<&ModeState>,
    times: &crate::times::Times,
) -> Vec<(DeviceLed, LedState)> {
    if profile.mode_leds.is_empty() {
        return Vec::new();
    }
    let order = match modes {
        Some(m) => m.search_order(profile),
        None => vec![profile.start_mode, ModeId::DEFAULT],
    };
    // The one rule, shared with the LED layer.
    profile
        .mode_colors(&order, None)
        .into_iter()
        .map(|(led, p)| (led, p.show.timed(times)))
        .collect()
}
