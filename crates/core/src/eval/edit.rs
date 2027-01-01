//! Live edit: the profile changes under a running evaluator, and what's on stays on. A curve tweak mustn't turn the
//! toggles off or send the modes back to the start mode, as a profile switch ([`Evaluator::new_profile`]) does.
//!
//! Stacks and actions are matched by who they are, not where they sit: a stack by its input and mode (zones, merges
//! and modes by their hidden IDs: a rename changes nothing, DESIGN.md "Identity and names"), an action
//! in it by its kind and target (and its button setup). Inserting or dragging an action shifts every position
//! below it; the state follows the action. What's unmatched (new, or its target, kind or setup changed) starts
//! fresh, and its old output goes back to neutral as a deleted action's does.

use std::collections::HashMap;

use super::{Evaluator, NOBODY, Place};
use crate::condition::{Condition, Reads};
use crate::game::GameInput;
use crate::game::value::Act;
use crate::input::{DeviceId, InputRef};
use crate::profile::{
    Action, ActionKind, ItemId, ModeId, Profile, Stack, Switch, merge_index, merge_input,
    zone_input, zone_of,
};
use crate::screen::Shows;
use crate::stepped::{stepped_input, stepped_of};

/// A stack's input whatever the profile's numbering: zones, merges and stepped axes by their hidden IDs (DESIGN.md "Identity and
/// names"), so a rename changes nothing.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Source {
    Real(InputRef),
    Zone(Option<ItemId>),
    Merge(Option<ItemId>),
    Stepped(Option<ItemId>),
    /// A game input, by its name (its number is the profile's own order: an edit can renumber it).
    Game(DeviceId, GameKey),
}

/// A game input's name, owned.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum GameKey {
    Value(String),
    State(String, String),
    Number(String),
}

fn source(p: &Profile, input: InputRef) -> Source {
    if let Some(z) = zone_of(input) {
        Source::Zone(p.zones.get(z).map(|z| z.id))
    } else if let Some(m) = merge_index(input.device) {
        Source::Merge(p.merges.get(m).map(|m| m.id))
    } else if let Some(i) = stepped_of(input) {
        Source::Stepped(p.stepped.get(i).map(|a| a.id))
    } else if let Some((_, name)) = p.game_name(input) {
        let key = match name {
            GameInput::Value(v) => GameKey::Value(v.to_string()),
            GameInput::Number(n) => GameKey::Number(n.to_string()),
            GameInput::State { state, is } => GameKey::State(state.to_string(), is.to_string()),
        };
        Source::Game(input.device, key)
    } else {
        Source::Real(input)
    }
}

fn stack_key(p: &Profile, s: &Stack) -> (Source, ItemId) {
    (source(p, s.input), p.mode_id(s.mode))
}

/// Who an action is: its kind and target; for the button kinds, their setup too (a held button turned into a
/// toggle starts fresh). An axis action keeps its key through any setup change: a curve tweak is the case.
fn action_key(p: &Profile, a: &Action) -> String {
    let mode = |m: &ModeId| p.mode_id(*m).0;
    let kind = match &a.kind {
        ActionKind::Axis { target, .. } => format!("axis {target:?} {:?}", a.part),
        // Its maximum and its knob left out: a new maximum never eases, another knob does ([`AxisOut::modified`]).
        ActionKind::Saturation(s) => format!("saturation {:?}", s.target),
        ActionKind::Trim(t) => format!("trim {:?}", t.target),
        ActionKind::Button { setup, target } => format!("button {target:?} {setup:?}"),
        ActionKind::Hat { target } => format!("hat {target:?}"),
        ActionKind::Switch(Switch::Hard(m)) => format!("hard {}", mode(m)),
        ActionKind::Switch(Switch::Temporary(m)) => format!("temporary {}", mode(m)),
        ActionKind::Switch(Switch::Toggle(m)) => format!("toggle {}", mode(m)),
        ActionKind::Switch(Switch::Parent) => "parent".into(),
        ActionKind::Key { setup, keys } => format!("key {keys:?} {setup:?}"),
        ActionKind::Mouse { setup, button } => format!("mouse {button:?} {setup:?}"),
        ActionKind::Game {
            setup,
            command,
            act,
        } => {
            // Its number left out: 60 % made 80 % under a held button changes the number, never lets go.
            let act = match act {
                Act::Send(send) => format!("{send:?}"),
                Act::Set { on_release, .. } => format!("set {on_release}"),
                Act::Hold(_) => "hold".into(),
                Act::Step { .. } => "step".into(),
            };
            format!("game {command:?} {act} {setup:?}")
        }
        ActionKind::Macro {
            steps,
            repeat,
            preset,
            ..
        } => format!("macro {preset:?} {:?} {repeat:?}", steps.steps()),
        ActionKind::Zone(z) => format!("zone {:?}", p.zones.get(z.zone).map(|z| z.id)),
        ActionKind::Led { setup, lines, .. } => format!("led {lines:?} {setup:?}"),
        // A row changed, added or taken away: back to row 1. An axis a row sets by its ID: another one deleted renumbers it.
        ActionKind::Cycle { rows } => {
            let axes: Vec<Option<Source>> = (a.kind.axes_set())
                .map(|s| s.axis.map(|axis| source(p, axis)))
                .collect();
            let rows: Vec<(Option<f64>, Option<&crate::macros::Macro>, Option<InputRef>)> = (rows
                .iter())
            .map(|r| (r.set_axis().map(|s| s.to), r.steps(), r.sets))
            .collect();
            format!("cycle {rows:?} {axes:?}")
        }
        ActionKind::Brightness { turn } => format!("brightness {}", turn.word()),
        // Its place left out: a new one counts from the next press.
        ActionKind::SetAxis(s) => format!("set {:?}", s.axis.map(|axis| source(p, axis))),
        // Its number is kept by its last digit; its name and colors say nothing of it.
        ActionKind::Screen(s) => match &s.shows {
            Shows::Text(_) | Shows::Icon { .. } | Shows::Picture { .. } => {
                format!("screen {:?} text", s.on)
            }
            Shows::Value { raw, decimals, .. } => format!("screen {:?} {raw} {decimals}", s.on),
        },
    };
    format!("{kind} {:?}", a.press)
}

/// The old profile's places as the new one has them.
struct Matches {
    /// New stack → old stack.
    stack: Vec<Option<usize>>,
    /// New action slot (`first[s] + a`) → old slot.
    slot: Vec<Option<usize>>,
    /// Old (stack, action) → new.
    action: HashMap<(usize, usize), (usize, usize)>,
    /// Old stack → new.
    old_stack: HashMap<usize, usize>,
}

fn matches(old: &Profile, new: &Profile) -> Matches {
    // The n-th stack of a key matches the n-th one.
    let mut by_key: HashMap<(Source, ItemId), Vec<usize>> = HashMap::new();
    for (i, s) in old.stacks.iter().enumerate().rev() {
        by_key.entry(stack_key(old, s)).or_default().push(i);
    }
    let old_first: Vec<usize> = old
        .stacks
        .iter()
        .scan(0, |n, s| {
            let f = *n;
            *n += s.actions.len();
            Some(f)
        })
        .collect();
    let mut m = Matches {
        stack: Vec::new(),
        slot: Vec::new(),
        action: HashMap::new(),
        old_stack: HashMap::new(),
    };
    for (ns, stack) in new.stacks.iter().enumerate() {
        let os = by_key.get_mut(&stack_key(new, stack)).and_then(Vec::pop);
        m.stack.push(os);
        let Some(os) = os else {
            m.slot
                .extend(std::iter::repeat_n(None, stack.actions.len()));
            continue;
        };
        m.old_stack.insert(os, ns);
        let old_keys: Vec<String> = old.stacks[os]
            .actions
            .iter()
            .map(|a| action_key(old, a))
            .collect();
        let mut taken = vec![false; old_keys.len()];
        for (na, action) in stack.actions.iter().enumerate() {
            let key = action_key(new, action);
            let oa = (0..old_keys.len()).find(|&i| !taken[i] && old_keys[i] == key);
            if let Some(oa) = oa {
                taken[oa] = true;
                m.action.insert((os, oa), (ns, na));
            }
            m.slot.push(oa.map(|oa| old_first[os] + oa));
        }
    }
    m
}

/// A zone's or merge's input in the new profile (by its ID); a device's as it is. None: gone.
fn map_input(old: &Profile, new: &Profile, input: InputRef) -> Option<InputRef> {
    match source(old, input) {
        Source::Real(i) => Some(i),
        Source::Zone(id) => new
            .zones
            .iter()
            .position(|z| Some(z.id) == id)
            .map(zone_input),
        Source::Merge(id) => new
            .merges
            .iter()
            .position(|m| Some(m.id) == id)
            .map(merge_input),
        Source::Stepped(id) => (new.stepped.iter())
            .position(|a| Some(a.id) == id)
            .map(stepped_input),
        Source::Game(device, key) => {
            let name = match &key {
                GameKey::Value(v) => GameInput::Value(v),
                GameKey::Number(n) => GameInput::Number(n),
                GameKey::State(state, is) => GameInput::State { state, is },
            };
            let game = new.games.iter().find(|g| g.device == device)?;
            game.input_of(&name)
        }
    }
}

/// An old mode in the new profile, by its ID; deleted: its parent's, up to the default mode.
fn map_mode(old: &Profile, new: &Profile, mut mode: ModeId) -> ModeId {
    // A game state's config: the same config in the new profile, or none (the default mode).
    if mode.is_game_state() {
        let id = old.mode_id(mode);
        return (new.game_states.iter())
            .position(|g| g.mode.id == id)
            .map_or(ModeId::DEFAULT, ModeId::game_state);
    }
    loop {
        if mode == ModeId::DEFAULT {
            return ModeId::DEFAULT;
        }
        let id = old.mode_id(mode);
        if let Some(i) = new.modes.iter().position(|m| m.id == id) {
            return ModeId(i + 1);
        }
        mode = old
            .modes
            .get(mode.0 - 1)
            .map_or(ModeId::DEFAULT, |m| m.parent);
    }
}

/// Moves each matched entry of an old per-action (or per-stack) list into the new one, prepared fresh.
fn carry<T: Default>(new: &mut [T], mut old: Vec<T>, map: &[Option<usize>]) {
    for (slot, from) in map.iter().enumerate() {
        if let Some(o) = from
            && let Some(value) = old.get_mut(*o)
        {
            new[slot] = std::mem::take(value);
        }
    }
}

impl Evaluator {
    /// The profile was edited (Live edit): `old` is the one it ran so far, `new` the one it runs from the next
    /// step. What belongs to a stack or an action that's still there stays: toggles, presses held, clicks under
    /// way, zones in, smoothing, LEDs shown, the axis it drives (no ease), its conditions' last values, a macro
    /// running (same macro, same steps), the active modes (by ID; a deleted one falls back to its parent).
    /// A game's inputs by name: their numbers are the profile's own order, which an edit can change.
    pub fn edit_profile(&mut self, old: &Profile, new: &Profile) {
        self.touched += 1;
        self.forget_left_axes();
        // Never stepped yet: nothing to keep, the next step prepares the new profile.
        if self.one_sided.is_none() {
            return;
        }
        let m = matches(old, new);
        // Every field, by name: one added later must say here what an edit does to it (a compile error until
        // it does).
        let Evaluator {
            cond_held,
            first: _,          // prepared again
            neutral: _,        // prepared again
            game_stacks: _,    // prepared again
            driven_axes: _,    // prepared again
            merge_rests: _,    // prepared again
            number_margins: _, // prepared again
            prepared: _,       // counts on, in prepare
            pressed,
            was_active,
            axes,
            axis_key: _,        // prepared again
            game_axes: _,       // kept: every game axis any profile drove
            game_rests: _,      // the add-ons'
            declared_rests: _,  // the add-ons'
            own_rests: _,       // said again in prepare
            declared_shared: _, // the add-ons'
            game_shared: _,     // the add-ons', by place
            modes,
            effective,
            zones_stale: _, // per step
            was_held,
            modes_changed, // changed only when an active mode was deleted
            trackers,
            pulses,
            toggled,
            commands: _,      // prepared again
            game_command,     // prepared again
            command_held,     // prepared again
            command_value: _, // prepared again
            game_act: _,      // prepared again
            held_since,
            held_turn: _, // counts on
            step_next,
            command_places: _, // prepared again
            held_slots: _,     // prepared again
            game_seen: _,      // prepared again
            late_taps,
            cycle_pressed,
            addons_away: _, // prepared again
            game_was,
            game_on,
            cycles: _,        // prepared again
            cycle_leaders: _, // prepared again
            cycle_tags: _,    // prepared again
            cycle_at,
            cycle_clicks,
            zone_in,
            runs,
            away: _, // the game in front: not the profile's
            one_sided,
            smoothers,
            modifiers,
            rests: _, // prepared again
            stepped,
            stepped_on: _,  // worked out again with `effective`
            stepped_set: _, // per step
            spent: _,       // per step
            own: _,         // found again
            seen: _,        // devices: not the profile's (D15)
            present: _,     // per step
            extra: _,       // per step
            zone_buttons,
            zone_next: _,       // per step
            missing: _,         // devices
            returned: _,        // devices
            gone_news: _,       // devices
            game_news: _,       // devices
            closing: _,         // devices
            game_closed_now: _, // devices
            virtual_sources: _, // found again
            leds_held: _,       // per step
            paint: _,           // worked out again with `effective`
            led_was_on,
            led_shown,
            led_plans: _,         // worked out again by `prepare`
            led_wake: _,          // per step
            light_plans: _,       // worked out again by `prepare`
            stack_light_plans: _, // worked out again by `prepare`
            lights,
            stack_lights,
            screen_plans: _, // worked out again by `prepare`
            screen_order: _, // worked out again with `effective`
            screens,
            screen_slots: _,  // worked out again by `prepare`
            screen_claims: _, // per step
            touched: _,       // counted above
            times: _,         // this PC's, not the profile's
        } = self;
        // The per-action and per-stack lists, out before they're prepared for the new profile.
        let old_pressed = std::mem::take(pressed);
        let old_was_active = std::mem::take(was_active);
        let old_trackers = std::mem::take(trackers);
        let old_pulses = std::mem::take(pulses);
        let old_toggled = std::mem::take(toggled);
        let old_game_was = std::mem::take(game_was);
        let old_game_on = std::mem::take(game_on);
        // By their commands' places, worked out again: let go.
        late_taps.clear();
        let marked_held = |game_command: &[Option<u32>], command_held: &[bool]| -> Vec<bool> {
            (game_command.iter())
                .map(|c| c.is_some_and(|c| command_held[c as usize]))
                .collect()
        };
        let old_marks = marked_held(game_command, command_held);
        let old_held_since = std::mem::take(held_since);
        let old_step_next = std::mem::take(step_next);
        let old_stepped = std::mem::take(stepped);
        let old_cycle_at = std::mem::take(cycle_at);
        let old_cycle_clicks = std::mem::take(cycle_clicks);
        let old_cycle_pressed = std::mem::take(cycle_pressed);
        let old_zone_in = std::mem::take(zone_in);
        let old_smoothers = std::mem::take(smoothers);
        let old_modifiers = std::mem::take(modifiers);
        let old_led_was_on = std::mem::take(led_was_on);
        let old_led_shown = std::mem::take(led_shown);
        let old_lights = std::mem::take(lights);
        let old_stack_lights = std::mem::take(stack_lights);
        let old_screens = std::mem::take(screens);

        // Range conditions: kept where the place is matched and the condition is still there, found by what it
        // is (input, test, not), not where it sits: one inserted above doesn't reset the others. The n-th of identical
        // ones matches the n-th.
        let same = |o: &Condition, n: &Condition| {
            let input = match (&o.input, &n.input) {
                (Reads::Input(o), Reads::Input(n)) => map_input(old, new, *o) == Some(*n),
                // Broken ones by their name.
                (o, n) => o == n,
            };
            input && o.test == n.test && o.not == n.not
        };
        let conditions = |p: &Profile, (s, a): Place| -> Vec<Condition> {
            let stack = &p.stacks[s];
            match a {
                None => stack.when.list.clone(),
                Some(a) => stack.actions[a].when.list.clone(),
            }
        };
        // The same for the last values a device briefly away keeps (C5).
        let keep_conditions = |set: &mut std::collections::HashSet<(Place, usize)>| {
            *set = set
                .drain()
                .filter_map(|((s, a), c)| {
                    let ns = *m.old_stack.get(&s)?;
                    let na = match a {
                        None => None,
                        Some(a) => Some(m.action.get(&(s, a))?.1),
                    };
                    let o = conditions(old, (s, a));
                    let n = conditions(new, (ns, na));
                    let this = o.get(c)?;
                    let nth = o[..c].iter().filter(|x| *x == this).count();
                    let (nc, _) = n
                        .iter()
                        .enumerate()
                        .filter(|(_, x)| same(this, x))
                        .nth(nth)?;
                    Some(((ns, na), nc))
                })
                .collect();
        };
        keep_conditions(cond_held);

        // Axis outputs: the same action still drives it, no ease; another one eases (C2).
        for out in axes.values_mut() {
            // Its modifiers too, by their action and their knob; one that went, or moved by another now, eases.
            if let Some(s) = out.driver.map(|d| d.0).or(out.kept) {
                for (a, by) in out.modified.iter_mut().flatten() {
                    let place = m.action.get(&(s, *a)).map(|&(_, a)| a);
                    match map_input(old, new, *by) {
                        Some(now) => (*a, *by) = (place.unwrap_or(usize::MAX), now),
                        None => *a = usize::MAX,
                    }
                }
            }
            // Kept by a mode change (M20): as long as the stack that left it is there.
            if let Some(stack) = out.kept.and_then(|s| m.old_stack.get(&s).copied()) {
                out.kept = Some(stack);
                continue;
            }
            out.kept = None;
            out.driver = (out.driver)
                .and_then(|d| m.action.get(&d).copied())
                .or(NOBODY);
        }

        // Macros running: kept if their action is, with the same steps (whatever the times they started with).
        runs.retain_mut(|run| {
            let Some(&action) = m.action.get(&run.action) else {
                return false;
            };
            let same = (new.stacks.get(action.0))
                .and_then(|s| s.actions.get(action.1))
                .is_some_and(
                    |a| matches!(&a.kind, ActionKind::Macro { steps, .. } if steps.steps() == run.steps.steps()),
                );
            if !same {
                return false;
            }
            run.action = action;
            // Its waits linked to the game read in the edited profile (a zone renumbered, a name numbered).
            run.waits = (run.steps.game_waits().iter())
                .map(|w| super::waits::WaitCheck::new(new, &w.until))
                .collect();
            true
        });

        // Modes, by ID.
        if let Some(state) = modes.as_mut() {
            let before = state.active();
            state.remap(
                |mode| map_mode(old, new, mode),
                |input| map_input(old, new, input),
            );
            if state.active() != before {
                *modes_changed = true;
            }
        }
        *effective = None;
        // Zones and merges held at the last step: their inputs renumbered.
        *was_held = was_held
            .drain()
            .filter_map(|i| map_input(old, new, i))
            .collect();
        *zone_buttons = zone_buttons
            .drain(..)
            .filter_map(|(i, v)| Some((map_input(old, new, i)?, v)))
            .collect();

        // The new profile, prepared as a first step would, then the matched state moved across.
        *one_sided = Some(new.one_sided_axes());
        self.find_sources(new);
        self.prepare(new);
        carry(&mut self.pressed, old_pressed, &m.slot);
        carry(&mut self.was_active, old_was_active, &m.stack);
        carry(&mut self.trackers, old_trackers, &m.slot);
        carry(&mut self.pulses, old_pulses, &m.slot);
        carry(&mut self.toggled, old_toggled, &m.slot);
        // A kept game command knows its output: its next real change sends (a new one waits for one).
        carry(&mut self.game_was, old_game_was, &m.slot);
        carry(&mut self.game_on, old_game_on, &m.slot);
        // A mark changed under it (a name of the user's made "while held"): the "on" it sent as a one-shot isn't a hold, only a
        // new press starts one.
        let marks = marked_held(&self.game_command, &self.command_held);
        for (slot, from) in m.slot.iter().enumerate() {
            if from.is_some_and(|o| old_marks.get(o) != marks.get(slot)) {
                self.game_on[slot] = false;
            }
        }
        carry(&mut self.held_since, old_held_since, &m.slot);
        carry(&mut self.step_next, old_step_next, &m.slot);
        // A stepped axis stays where it is, its step or its name changed: only a click moves it. A button of another one starts
        // afresh at the next step ([`super::Stepped::feed`]).
        for (held, was) in old_stepped.into_iter().zip(&old.stepped) {
            if let Some(i) = new.stepped.iter().position(|a| a.id == was.id) {
                self.stepped[i] = held;
            }
        }
        // A cycle kept keeps its row and its clicks (its peers are kept alike: the same rows, the same key).
        carry(&mut self.cycle_at, old_cycle_at, &m.slot);
        carry(&mut self.cycle_clicks, old_cycle_clicks, &m.slot);
        carry(&mut self.cycle_pressed, old_cycle_pressed, &m.slot);
        self.follow_kept_peers(&m.slot);
        carry(&mut self.zone_in, old_zone_in, &m.slot);
        carry(&mut self.smoothers, old_smoothers, &m.slot);
        // Where a knob briefly away was, unless another one moves it now.
        let new_actions = new.stacks.iter().flat_map(|s| &s.actions);
        let old_actions: Vec<&Action> = old.stacks.iter().flat_map(|s| &s.actions).collect();
        for ((slot, action), from) in new_actions.enumerate().zip(&m.slot) {
            let by = |a: &Action| crate::modifier::Modifier::of(a).and_then(|m| m.by);
            if let Some(o) = from
                && let Some(was) = old_modifiers.get(*o).copied().flatten()
                && let Some(now) = self.modifiers.get_mut(slot).and_then(Option::as_mut)
                && by(old_actions[*o]).and_then(|i| map_input(old, new, i)) == by(action)
            {
                now.held = was.held;
            }
        }
        carry(&mut self.led_was_on, old_led_was_on, &m.slot);
        carry(&mut self.led_shown, old_led_shown, &m.slot);
        // A light still there keeps its look and its start (DESIGN.md "A condition's light").
        carry(&mut self.lights, old_lights, &m.slot);
        carry(&mut self.stack_lights, old_stack_lights, &m.stack);
        // Empty when the edit took the last one.
        if !self.screens.is_empty() {
            carry(&mut self.screens, old_screens, &m.slot);
        }
    }
}
