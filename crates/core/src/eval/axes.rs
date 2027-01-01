//! Axis outputs, vJoy's and the games' (output to the game, its axes): the last live action wins (C10), with an ease
//! when the driver changes (C2).

use std::collections::BTreeMap;
use std::time::Duration;

use super::{AxisKey, AxisOut, Drive, Evaluator, Modified, NOBODY, Outputs};
use crate::game::command::GameAxis;
use crate::output::VJoyAxis;
use crate::times::TimeOf;

impl Evaluator {
    /// Every axis output goes to the value of its driver in `drivers` (the last live action per output), or to
    /// its rest when nothing drives it; a change of driver eases from where the output is now (C2).
    ///
    /// Left by a mode change (`left`: whether a stack is out of charge now), it keeps its value instead, whatever the axis and the
    /// mode (M20), until something drives it again, its stack is in charge again (its condition decides) or its
    /// input is gone (`gone`, by the stack too).
    ///
    /// A game axis nothing has driven yet isn't sent; its first driver starts at its lever, not from the rest it never had.
    ///
    /// An axis an earlier profile drove and this one doesn't (a profile switch, a live edit) eases back to its rest
    /// too, as that profile had it, and stays there. A game axis rests where its add-on says (K11, as vJoy's).
    pub(super) fn drive_axes(
        &mut self,
        drivers: &BTreeMap<AxisKey, Drive>,
        now: Duration,
        out: &mut Outputs,
        left: impl Fn(usize) -> bool,
        gone: impl Fn(usize) -> bool,
    ) {
        // Each at its rest until a driver or an ease says otherwise: one numbered but never driven (added and undone in one
        // pass) goes out at its rest, never at 0 (half throttle).
        out.game_axes.clear();
        out.game_axes.extend_from_slice(&self.game_rests);
        self.take_over(drivers);
        let handover = self.times.get(TimeOf::Handover);
        for (&target, axis) in &self.driven_axes {
            let rest = rest_of(&self.game_rests, target, axis.rest);
            let drives = drivers.get(&target);
            let start = drives.map_or(rest, |d| d.value);
            let state = self.axes.entry(target).or_insert(AxisOut {
                driver: drives.map(|d| d.key),
                modified: drives.map_or([None; 2], |d| d.modified),
                much: [0.0; 2],
                kept: None,
                aim: start,
                driven: false,
                value: start,
                from: start,
                since: None,
                rest: axis.rest,
                yields: false,
            });
            state.rest = axis.rest;
            let (driver, wanted) = match drives {
                Some(&Drive {
                    key,
                    value: v,
                    modified,
                    much,
                }) => {
                    if !state.driven && matches!(target, AxisKey::Game(_)) {
                        (state.driver, state.value, state.since) = (Some(key), v, None);
                        state.modified = modified;
                    }
                    (state.driven, state.kept, state.aim) = (true, None, v);
                    state.much = much;
                    (Some((key, modified)), v)
                }
                None if state.keeps(&left, &gone) => (None, state.aim),
                None => {
                    state.much = [0.0; 2];
                    (None, rest)
                }
            };
            put(out, target, ease(state, driver, wanted, now, handover));
        }
        for (&target, state) in &mut self.axes {
            if !self.driven_axes.contains_key(&target) {
                state.let_go();
                let wanted = rest_of(&self.game_rests, target, state.rest);
                put(out, target, ease(state, None, wanted, now, handover));
            }
        }
        self.give_way(drivers, out);
    }

    /// A game axis driven from this step on starts where the thing it moves is now: at the value of the axis that moved it
    /// (the general throttle at 80 %, an engine's own lever taking over in another mode), not at its own rest (K16).
    fn take_over(&mut self, drivers: &BTreeMap<AxisKey, Drive>) {
        for at in 0..self.game_shared.len() {
            let (i, other) = self.game_shared[at];
            let key = AxisKey::Game(i);
            let Some(from) = (self.axes.get(&AxisKey::Game(other)).copied()).filter(|f| f.driven)
            else {
                continue;
            };
            if let Some(state) = self.axes.get_mut(&key)
                && state.yields
                && !from.yields
                && drivers.contains_key(&key)
            {
                state.value = from.value;
                state.yields = false;
                // Not from its own lever at once: the engines are somewhere already.
                state.driven = true;
            }
        }
    }

    /// A game axis nothing drives gives way to one driven on the same thing, until it's driven again.
    fn give_way(&mut self, drivers: &BTreeMap<AxisKey, Drive>, out: &mut Outputs) {
        out.game_yields.clear();
        for &(i, other) in &self.game_shared {
            let Some(state) = self.axes.get_mut(&AxisKey::Game(i)) else {
                continue;
            };
            if drivers.contains_key(&AxisKey::Game(i)) {
                state.yields = false;
            } else if drivers.contains_key(&AxisKey::Game(other)) {
                state.yields = true;
            }
        }
        for i in 0..self.game_axes.len() as u32 {
            let state = self.axes.get(&AxisKey::Game(i));
            if state.is_none_or(|s| s.yields || !s.driven) {
                out.game_yields.push(i);
            }
        }
    }

    /// Another profile, or an edit: a game axis the one before no longer drove, at its rest since, is the game's again, as if never
    /// driven: mapped again in a mode not entered, it isn't sent.
    pub(super) fn forget_left_axes(&mut self) {
        for (target, state) in &mut self.axes {
            let settled = state.driver.is_none() && state.since.is_none();
            if settled && !self.driven_axes.contains_key(target) {
                state.driven = false;
            }
        }
    }

    /// Where each vJoy axis output rests now (-1.0 the low end, 0.0 the middle), by its levers' calibration, else by its
    /// mappings' Range ([`crate::axis_rest`]): the profile's, and the axes an earlier profile drove. For Off and the fail-safe.
    pub fn axis_rests(&self) -> BTreeMap<VJoyAxis, f64> {
        let mut rests: BTreeMap<VJoyAxis, f64> = (self.axes.iter())
            .filter_map(|(&a, s)| match a {
                AxisKey::VJoy(a) => Some((a, s.rest)),
                AxisKey::Game(_) => None,
            })
            .collect();
        for (&a, axis) in &self.driven_axes {
            if let AxisKey::VJoy(a) = a {
                rests.insert(a, axis.rest);
            }
        }
        rests
    }

    /// Each game axis's rest now, by its place in [`Self::game_axes`]: what the app sends at Off (K11).
    pub fn game_rests(&self) -> &[f64] {
        &self.game_rests
    }

    /// Whether the profile now drives each of [`Self::game_axes`]: an earlier profile's only goes to its rest and stays there.
    pub fn game_axes_driven(&self) -> Vec<bool> {
        (0..self.game_axes.len() as u32)
            .map(|i| self.driven_axes.contains_key(&AxisKey::Game(i)))
            .collect()
    }

    /// The game axes any profile so far drove, each once: what [`Outputs::game_axes`] is indexed by. It only grows (a
    /// new profile or edit may add one at the end), so a place never changes meaning.
    pub fn game_axes(&self) -> &[GameAxis] {
        &self.game_axes
    }

    /// Each game axis's rest as its add-on declares it (`rest` in its `[[axis]]`, K11), for the axes driven from now
    /// on and those already known; for one not said, the user's own value's (its profile says it), else 0, the middle. Called when the add-ons are read (Switch on).
    pub fn set_game_rests(&mut self, rests: BTreeMap<GameAxis, f64>) {
        // Not a step: the step gate steps again (an axis at rest moves to its new rest).
        self.touched += 1;
        for (axis, rest) in self.game_axes.iter().zip(&mut self.game_rests) {
            *rest = (rests.get(axis).or(self.own_rests.get(axis)))
                .copied()
                .unwrap_or(0.0);
        }
        self.declared_rests = rests;
    }

    /// The game axes that move the same thing, by pairs, as their add-ons say it (`covers`: the general throttle and each
    /// engine's): one nothing drives gives way to the other (K16). Called with [`Self::set_game_rests`].
    pub fn set_game_shared(&mut self, shared: Vec<(GameAxis, GameAxis)>) {
        self.touched += 1;
        self.declared_shared = shared;
        self.pair_game_axes();
    }

    /// The pairs by place, worked out as a game axis gets its place or the add-ons say theirs.
    pub(super) fn pair_game_axes(&mut self) {
        let place = |g: &GameAxis| self.game_axes.iter().position(|x| x == g).map(|i| i as u32);
        let mut pairs: Vec<(u32, u32)> = (self.declared_shared.iter())
            .filter_map(|(a, b)| Some((place(a)?, place(b)?)))
            .flat_map(|(a, b)| [(a, b), (b, a)])
            .collect();
        pairs.sort_unstable();
        self.game_shared = pairs;
    }

    /// Grows each time a profile (or an edit of one) is prepared: [`Self::axis_rests`] may have changed.
    pub fn profile_changes(&self) -> u64 {
        self.prepared
    }

    /// An axis output still easing (a handover, or back to rest after a switch): the next step comes soon.
    pub(super) fn axes_easing(&self) -> bool {
        self.axes.values().any(|a| a.since.is_some())
    }
}

impl AxisOut {
    /// Nothing drives it: whether it keeps its value (M20). Its driver's stack out of charge is a mode change; in charge, a
    /// condition turned false or its device is gone.
    fn keeps(&mut self, left: impl Fn(usize) -> bool, gone: impl Fn(usize) -> bool) -> bool {
        if let Some((stack, _)) = self.driver
            && left(stack)
        {
            // An ease under way goes on to where that driver wanted it.
            (self.kept, self.driver) = (Some(stack), None);
        }
        // Its stack in charge again, and nothing drives it: its condition turned false while its mode was away.
        if self.kept.is_some_and(|s| gone(s) || !left(s)) {
            self.let_go();
        }
        self.kept.is_some()
    }

    /// No longer kept: it eases to its rest.
    fn let_go(&mut self) {
        if self.kept.take().is_some() {
            self.driver = NOBODY;
        }
    }
}

/// Where an axis output rests: a game axis where its add-on says, a vJoy axis at its own.
fn rest_of(game_rests: &[f64], target: AxisKey, rest: f64) -> f64 {
    match target {
        AxisKey::VJoy(_) => rest,
        AxisKey::Game(i) => game_rests.get(i as usize).copied().unwrap_or(0.0),
    }
}

/// An axis output's value into this step's outputs.
fn put(out: &mut Outputs, target: AxisKey, value: f64) {
    match target {
        AxisKey::VJoy(a) => {
            out.axes.insert(a, value);
        }
        AxisKey::Game(i) => out.game_axes[i as usize] = value,
    }
}

/// The output's value now, towards `wanted`: a new driver, or another saturation or trim on it, starts an ease from where it is (C2).
fn ease(
    state: &mut AxisOut,
    driver: Option<((usize, usize), Modified)>,
    wanted: f64,
    now: Duration,
    handover: Duration,
) -> f64 {
    let modified = driver.map_or([None; 2], |d| d.1);
    let driver = driver.map(|d| d.0);
    // Nothing drives it: a modifier going with its driver is no change of its own.
    if state.driver != driver || (driver.is_some() && state.modified != modified) {
        state.driver = driver;
        state.modified = modified;
        state.from = state.value;
        state.since = Some(now);
    }
    state.value = match state.since {
        Some(since) => {
            let t = (now.saturating_sub(since).as_secs_f64() / handover.as_secs_f64()).min(1.0);
            if t >= 1.0 {
                // Exactly there, not a rounding off (`from + (wanted - from)` can miss by one): the next step,
                // or the step skip keeping this one, gives the same.
                state.since = None;
                wanted
            } else {
                let eased = t * t * (3.0 - 2.0 * t);
                state.from + (wanted - state.from) * eased
            }
        }
        None => wanted,
    };
    state.value
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A handover's last step gives the value exactly: `0.3 + (-0.9 - 0.3)` is -0.8999999999999999, and the next
    /// step's -0.9 made the step skip keep a value one rounding off (its long walks found it).
    #[test]
    fn a_handover_ends_exactly_on_its_value() {
        let mut state = AxisOut {
            driver: Some((0, 0)),
            modified: [None; 2],
            much: [0.0; 2],
            kept: None,
            aim: 0.3,
            driven: true,
            value: 0.3,
            from: 0.3,
            since: None,
            rest: 0.0,
            yields: false,
        };
        const HANDOVER: Duration = TimeOf::Handover.built_in();
        let start = Duration::from_secs(1);
        ease(&mut state, Some(((1, 0), [None; 2])), -0.9, start, HANDOVER);
        assert!(state.since.is_some(), "a new driver eases");
        let end = ease(
            &mut state,
            Some(((1, 0), [None; 2])),
            -0.9,
            start + HANDOVER,
            HANDOVER,
        );
        assert_eq!(end.to_bits(), (-0.9f64).to_bits());
        assert_eq!(state.since, None);
    }
}
