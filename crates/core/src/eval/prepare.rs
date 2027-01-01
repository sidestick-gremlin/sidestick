//! What a step needs that only depends on the profile, built once per profile, and the inputs as a step reads them: the
//! devices' plus the merges' and zones' virtual inputs.

use std::collections::BTreeMap;

use super::{AxisKey, DrivenAxis, Evaluator, InputState, ModifierSlot, Outputs};
use crate::axis::AxisRange;
use crate::axis_rest::nearest_middle;
use crate::game::value::{Act, play};
use crate::input::{HatValue, InputRef, InputValue};
use crate::led::DeviceLed;
use crate::macros::{Macro, Target};
use crate::modifier::Modifier;
use crate::profile::{ActionKind, AxisTarget, Profile, zone_of};

impl Evaluator {
    /// Once per profile: the neutral outputs, how each axis output rests, and one place per stack and per
    /// action in the lists that keep their state.
    pub(super) fn prepare(&mut self, profile: &Profile) {
        let mut neutral = Outputs::default();
        let mut driven_axes: BTreeMap<AxisKey, DrivenAxis> = BTreeMap::new();
        self.first.clear();
        let mut slots = 0;
        for stack in &profile.stacks {
            self.first.push(slots);
            slots += stack.actions.len();
        }
        self.first.push(slots);
        // The add-ons sent to or read without being in the profile (P22, as a device not in it): nothing goes to them,
        // nothing comes from them. Worked out here, never per step.
        self.addons_away = profile.addons_away().into_iter().collect();
        self.merge_rests = (0..profile.merges.len())
            .map(|i| profile.merge_rest(i))
            .collect();
        let modified =
            (profile.stacks.iter().flat_map(|s| &s.actions)).any(|a| Modifier::of(a).is_some());
        self.rests.clear();
        // Neutral for every target, so whatever nothing drives is released.
        self.axis_key.clear();
        let actions = (profile.stacks.iter()).flat_map(|s| s.actions.iter().map(|a| (s.input, a)));
        for (input, action) in actions {
            let key = match &action.kind {
                // A game axis to an add-on away, or on a value that's a button's only, drives nothing.
                ActionKind::Axis {
                    target: AxisTarget::Game(g),
                    ..
                } if profile.axis_refused(g)
                    || (self.addons_away).contains(&crate::input::DeviceId::game(&g.game)) =>
                {
                    None
                }
                ActionKind::Axis { target, .. } => Some(self.axis_key_of(profile, target)),
                _ => None,
            };
            self.axis_key.push(key);
            if modified {
                let rest = match &action.kind {
                    ActionKind::Axis { setup, target } => {
                        profile.rest_of(setup, action.part, target)
                    }
                    _ => Default::default(),
                };
                self.rests.push(rest);
            }
            match &action.kind {
                // One that drives nothing (P22): no place, no rest.
                ActionKind::Axis { .. } if key.is_none() => {}
                ActionKind::Axis { setup, target } => {
                    // A part of an axis (a split, T1) is one-sided.
                    let one_sided = setup.range == AxisRange::OneSided || action.part.is_some();
                    let rest = profile.action_rest(input, action, setup);
                    (driven_axes.entry(self.axis_key_of(profile, target)))
                        .and_modify(|a| {
                            a.one_sided &= one_sided;
                            a.rest = nearest_middle(a.rest, rest);
                        })
                        .or_insert(DrivenAxis { one_sided, rest });
                }
                ActionKind::Button { target, .. } => {
                    neutral.buttons.insert(*target, false);
                }
                ActionKind::Hat { target } => {
                    neutral.hats.insert(*target, HatValue::Centered);
                }
                ActionKind::Key { keys, .. } => {
                    neutral.keys.insert(keys.clone(), false);
                }
                ActionKind::Mouse { button, .. } if !button.is_wheel() => {
                    neutral.mouse.insert(*button, false);
                }
                ActionKind::Led { .. }
                | ActionKind::Screen(_)
                | ActionKind::Saturation(_)
                | ActionKind::Trim(_) => {
                    let own = profile.this_key(input, &action.kind);
                    let targets = action.kind.led_targets().map(|t| t.on_key(own));
                    for led in profile.list_leds(targets) {
                        neutral.leds.insert(led, None);
                    }
                }
                ActionKind::Switch(_)
                | ActionKind::Zone(_)
                | ActionKind::Mouse { .. }
                | ActionKind::Game { .. }
                | ActionKind::Macro { .. }
                | ActionKind::Brightness { .. }
                | ActionKind::SetAxis(_)
                | ActionKind::Cycle { .. } => {}
            }
        }
        // The lights' LEDs (DESIGN.md "A condition's light").
        for stack in &profile.stacks {
            let own = profile.own_light(stack.input);
            for line in stack.lights().flatten() {
                for led in profile.list_leds(line.targets().iter().map(|t| t.on_key(own))) {
                    neutral.leds.insert(led, None);
                }
            }
        }
        // The LEDs the modes paint.
        for m in &profile.mode_leds {
            let Some((device, leds)) = profile.target_leds(&m.target) else {
                continue;
            };
            for &led in leds {
                neutral
                    .leds
                    .entry(DeviceLed { device, led })
                    .or_insert(None);
            }
        }
        // And everything a macro can press.
        for target in profile.macros().flat_map(Macro::targets) {
            match target {
                Target::VJoy(b) => {
                    neutral.buttons.entry(*b).or_insert(false);
                }
                Target::Key(k) => {
                    neutral.keys.entry(k.clone()).or_insert(false);
                }
                Target::Mouse(m) if !m.is_wheel() => {
                    neutral.mouse.entry(*m).or_insert(false);
                }
                Target::Mouse(_) | Target::Device(_) | Target::Game(..) => {}
            }
        }
        // The modifiers, on outputs that have a key by now: their stack's axis actions gave it.
        self.modifiers.clear();
        if modified {
            for action in profile.stacks.iter().flat_map(|s| &s.actions) {
                let slot = Modifier::of(action).map(|m| ModifierSlot {
                    key: Some(self.axis_key_of(profile, m.target))
                        .filter(|k| driven_axes.contains_key(k)),
                    held: None,
                });
                self.modifiers.push(slot);
            }
        }
        self.prepare_screens(profile, &mut neutral);
        self.neutral = neutral;
        self.driven_axes = driven_axes;
        self.prepared += 1;
        // The number zones' margins (and Z13's wrong unit): a load, a switch or an edit, never a step.
        self.number_margins = (profile.stacks.iter())
            .flat_map(|s| s.actions.iter().map(move |a| (s.input, a)))
            .map(|(input, a)| match &a.kind {
                ActionKind::Zone(zone) => profile.number_margin(input, zone),
                _ => None,
            })
            .collect();
        let stacks = profile.stacks.len();
        self.was_active.clear();
        self.was_active.resize(stacks, false);
        self.trackers.clear();
        self.trackers.resize_with(slots, || None);
        self.pulses.clear();
        self.pulses.resize_with(slots, || None);
        self.smoothers.clear();
        self.smoothers.resize_with(slots, || None);
        self.led_shown.clear();
        self.led_shown.resize_with(slots, || None);
        self.prepare_cycles(profile, slots);
        // The game commands: each once, an action pointing at its place (no name copied on a step).
        // By the control it is: an old key and its event are one, sent and held once (the profile keeps what it says).
        self.commands.clear();
        self.command_places.clear();
        let mut place = |command: &crate::game::command::GameCommand| {
            if let Some(at) = super::place_of(&self.command_places, command) {
                return at;
            }
            let one = profile.one_control(command);
            let at = match self.commands.iter().position(|c| *c == one) {
                Some(at) => at,
                None => {
                    self.commands.push(one);
                    self.commands.len() - 1
                }
            };
            self.command_places.push((command.clone(), at));
            at
        };
        self.game_command = (profile.stacks.iter().flat_map(|s| &s.actions))
            .map(|a| match &a.kind {
                // To an add-on away: sends nothing (P22).
                ActionKind::Game { command, .. }
                    if self
                        .addons_away
                        .contains(&crate::input::DeviceId::game(&command.game)) =>
                {
                    None
                }
                ActionKind::Game { command, .. } => Some(place(command) as u32),
                _ => None,
            })
            .collect();
        // The commands macros and cycles send (each once too: a step finds its place by a look through this short list).
        for target in profile.macros().flat_map(Macro::targets) {
            if let Target::Game(command, _) = target
                && !self
                    .addons_away
                    .contains(&crate::input::DeviceId::game(&command.game))
            {
                place(command);
            }
        }
        self.command_held = (self.commands.iter())
            .map(|c| profile.mark_of(c).is_held())
            .collect();
        self.command_value = (self.commands.iter())
            .map(|c| profile.value_of(c).cloned())
            .collect();
        // What each game action plays, its number fitted; one that can't (a value with no number, a choice its add-on
        // doesn't offer: [`Profile::value_problems`]) has no place, so it sends nothing.
        self.game_act.clear();
        for (slot, a) in (profile.stacks.iter().flat_map(|s| &s.actions)).enumerate() {
            let mut plays = Act::default();
            if let ActionKind::Game { act, .. } = &a.kind
                && let Some(at) = self.game_command[slot]
            {
                match play(self.command_value[at as usize].as_ref(), *act) {
                    Ok(act) => plays = act,
                    Err(_) => self.game_command[slot] = None,
                }
            }
            self.game_act.push(plays);
        }
        self.stepped.clear();
        (self.stepped).resize_with(profile.stepped.len(), Default::default);
        self.cycle_pressed.clear();
        self.cycle_pressed.resize(slots, None);
        let brightness: Vec<bool> = (profile.stacks.iter().flat_map(|s| &s.actions))
            .map(|a| matches!(a.kind, ActionKind::Brightness { .. }))
            .collect();
        self.held_slots = (self.game_command.iter().enumerate())
            .filter(|&(slot, c)| {
                brightness[slot]
                    || c.is_some_and(|c| self.command_held[c as usize])
                    || (c.is_some()
                        && matches!(self.game_act[slot], Act::Hold(_) | Act::Step { .. }))
            })
            .map(|(slot, _)| slot)
            .collect();
        self.held_since.clear();
        self.held_since.resize(slots, 0);
        self.step_next.clear();
        self.step_next.resize(slots, None);
        self.game_seen.clear();
        self.game_seen.resize(slots, false);
        self.game_was.clear();
        self.game_was.resize(slots, None);
        self.game_on.clear();
        self.game_on.resize(slots, false);
        let games = |d| profile.games.iter().any(|g| g.device == d);
        self.game_stacks = (profile.stacks.iter())
            .map(|s| match zone_of(s.input) {
                None => games(s.input.device),
                Some(zone) => (profile.stacks.iter()).any(|on| {
                    games(on.input.device)
                        && (on.actions.iter())
                            .any(|a| matches!(&a.kind, ActionKind::Zone(z) if z.zone == zone))
                }),
            })
            .collect();
        // The LED actions' lines, per LED (DESIGN.md "The LED canvas", point 16): groups resolved here too.
        // "This key" is `own`, the LED it is there.
        let timed = |lines: &[crate::profile::LedLine], own| -> Vec<crate::profile::LedLine> {
            let mut lines: Vec<_> = lines.iter().map(|l| l.timed(&self.times)).collect();
            for l in &mut lines {
                if let crate::profile::LedLine::Show { targets, .. } = l {
                    targets.iter_mut().for_each(|t| *t = t.on_key(own));
                }
            }
            lines
        };
        let actions =
            || (profile.stacks.iter()).flat_map(|s| s.actions.iter().map(|a| (s.input, a)));
        self.led_plans = actions()
            .map(|(input, a)| {
                let own = profile.this_key(input, &a.kind);
                let plan = |lines, off| {
                    super::led_plan::LedPlan::new(profile, &timed(lines, own), &timed(off, own))
                };
                match &a.kind {
                    ActionKind::Led { lines, off, .. } => Some(plan(lines, off)),
                    kind => (kind.screen())
                        .filter(|s| s.on.is_some())
                        .filter(|s| s.light.lines.len() + s.light.off.len() > 0)
                        .map(|s| plan(&s.light.lines, &s.light.off)),
                }
            })
            .collect();
        // The lights, per LED as the LED actions' lines.
        let light_plan = |lines: &[crate::profile::LedLine], input| {
            (!lines.is_empty()).then(|| {
                let own = profile.own_light(input);
                super::led_plan::plan(profile, &timed(lines, own))
            })
        };
        self.light_plans = actions()
            .map(|(input, a)| light_plan(&a.when.light, input))
            .collect();
        self.stack_light_plans = (profile.stacks.iter())
            .map(|s| light_plan(&s.when.light, s.input))
            .collect();
        self.lights.clear();
        self.lights.resize_with(slots, Default::default);
        self.stack_lights.clear();
        self.stack_lights.resize_with(stacks, Default::default);
        self.led_wake = None;
        for list in [
            &mut self.pressed,
            &mut self.toggled,
            &mut self.zone_in,
            &mut self.led_was_on,
        ] {
            list.clear();
            list.resize(slots, false);
        }
    }
}

/// The inputs as a step reads them: the devices' table, untouched, and the merges' and zones' virtual inputs
/// on the side (no copy of the whole table per step).
#[derive(Debug, Clone, Copy)]
pub(super) struct Inputs<'a> {
    pub real: &'a InputState,
    /// Only virtual inputs (merges, stepped axes, zones).
    pub extra: &'a InputState,
}

impl<'a> Inputs<'a> {
    pub fn get(self, input: &InputRef) -> Option<&'a InputValue> {
        if input.device.is_virtual()
            && let Some(v) = self.extra.get(input)
        {
            return Some(v);
        }
        self.real.get(input)
    }

    /// Every input, a virtual one in `extra` replacing the same one in `real`.
    pub fn iter(self) -> impl Iterator<Item = (&'a InputRef, &'a InputValue)> {
        let extra = self.extra;
        self.real
            .iter()
            .filter(move |(k, _)| !(k.device.is_virtual() && extra.contains_key(k)))
            .chain(extra.iter())
    }
}

impl Evaluator {
    /// An axis output's key: a game axis gets its place in [`Self::game_axes`] the first time any profile drives it, kept
    /// for good (an axis an earlier profile drove eases to its rest).
    pub(super) fn axis_key_of(&mut self, profile: &Profile, target: &AxisTarget) -> AxisKey {
        match target {
            AxisTarget::VJoy(a) => AxisKey::VJoy(*a),
            AxisTarget::Game(g) => {
                // By the add-on's key, whatever this profile calls it (a value's event).
                let g = &profile.one_axis(g);
                // One of the user's own rests where the user says, as set up now.
                let own =
                    (profile.axis_value(g).filter(|v| v.own.is_some())).map(|v| v.axis_rest());
                if let Some(rest) = own {
                    self.own_rests.insert(g.clone(), rest);
                }
                let at = match self.game_axes.iter().position(|x| x == g) {
                    Some(at) => {
                        if let Some(rest) = own {
                            self.game_rests[at] = rest;
                        }
                        at
                    }
                    None => {
                        self.game_axes.push(g.clone());
                        let rest = own.or(self.declared_rests.get(g).copied()).unwrap_or(0.0);
                        self.game_rests.push(rest);
                        self.pair_game_axes();
                        self.game_axes.len() - 1
                    }
                };
                AxisKey::Game(at as u32)
            }
        }
    }
}
