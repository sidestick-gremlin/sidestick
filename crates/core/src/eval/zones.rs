//! Zones (axis zones as virtual buttons, Z8): their buttons added to the inputs before a step.

use super::prepare::Inputs;
use super::{Evaluator, HYSTERESIS, InputState};
use crate::input::{InputRef, InputValue};
use crate::profile::{ActionKind, NumberRange, Profile, zone_input};
use crate::travel::raw_range;

/// Whether an axis at `value` (device space, -1 … 1) is in a zone of `(low, high)` (device space too, Z2): with
/// hysteresis, a zone it was in lets go only [`HYSTERESIS`] beyond its range (C3, Z3). The engine's own test, also
/// the GUI's while Off (the lit zone, DESIGN.md "GUI", point 8).
pub fn in_zone(value: f64, (low, high): (f64, f64), was_in: bool) -> bool {
    let margin = if was_in { HYSTERESIS } else { 0.0 };
    value >= low - margin && value <= high + margin
}

/// Whether a game number at `value` (in its unit) is in a zone of `range`, either end open: a zone it was in lets go only
/// `margin` beyond its ends ("above 250 kt", margin 5: on at 250, off below 245).
pub fn in_number_zone(value: f64, range: NumberRange, margin: f64, was_in: bool) -> bool {
    let margin = if was_in { margin } else { 0.0 };
    range.low.is_none_or(|l| value >= l - margin) && range.high.is_none_or(|h| value <= h + margin)
}

impl Evaluator {
    /// The zones whose button is on at the last step, by their place in the profile's zones (the lit zone while On).
    /// A zone missing (offline, its stack not in charge, its gate closed) isn't on.
    pub fn zones_on(&self) -> impl Iterator<Item = usize> + '_ {
        (self.zone_buttons.iter())
            .filter(|&&(_, on)| on)
            .filter_map(|&(input, _)| crate::profile::zone_of(input))
    }

    /// Which action drives each axis output at the last step (C10: the last live one), a vJoy axis or a game axis, as
    /// (stack, action) in the profile: the live views' "now active" (DESIGN.md "GUI", point 4). An axis nothing drives
    /// isn't listed.
    pub fn axis_winners(&self) -> impl Iterator<Item = (super::AxisKey, (usize, usize))> + '_ {
        (self.axes.iter()).filter_map(|(&axis, out)| out.driver.map(|d| (axis, d)))
    }

    /// Whether a zone is there, its axis in it or not: an action that makes it is on, its stack in charge (Z6) and its gate
    /// open (Z9). Its axis offline takes nothing away: missing, not out. Anything but a zone: yes.
    pub(super) fn zone_in_play(
        &mut self,
        profile: &Profile,
        input: InputRef,
        effective: &[bool],
        inputs: Inputs<'_>,
    ) -> bool {
        let Some(zone) = crate::profile::zone_of(input) else {
            return true;
        };
        (profile.stacks.iter().enumerate())
            .filter(|&(s, _)| effective[s])
            .any(|(s, stack)| {
                (stack.actions.iter().enumerate()).any(|(a, action)| {
                    action.enabled
                        && matches!(&action.kind, ActionKind::Zone(z) if z.zone == zone)
                        && self.holds(&stack.when, (s, None), inputs)
                        && self.holds(&action.when, (s, Some(a)), inputs)
                })
            })
    }

    /// How zones and conditions read this axis (Z2): `Some(rest_high)` when it's one-sided, None when centered.
    pub(super) fn reading(&self, input: InputRef) -> Option<bool> {
        self.one_sided.as_ref().and_then(|m| m.get(&input).copied())
    }

    /// The zones' buttons, into `extra` (which holds the merges, which zones can read): each zone from the zone
    /// action of the stack in charge (its mode), pressed while its axis is in the zone, with hysteresis (C3).
    /// A zone whose axis is offline, or whose stack isn't in charge, is missing, like an offline button (Q3).
    /// So is a zone whose gate is closed (Z9): its axis stack's conditions, then the zone action's own. A gate
    /// reading a zone sees it as it was at the last step (this step's zones are what's being worked out).
    pub(super) fn add_zones(
        &mut self,
        profile: &Profile,
        real: &InputState,
        extra: &mut InputState,
    ) {
        // The same as the step works out after, unless the modes change meanwhile (then it's dropped). With the modes'
        // LED colors: worked out here alone, they stayed as they were.
        let effective = self.take_effective(profile);
        let previous = std::mem::take(&mut self.zone_buttons);
        put(extra, real, &previous);
        let mut buttons = std::mem::take(&mut self.zone_next);
        buttons.clear();
        let inputs = Inputs { real, extra };
        for (s, stack) in profile.stacks.iter().enumerate() {
            // The stack's own gate, looked at once, and only for a stack that has a zone.
            let mut stack_open: Option<bool> = None;
            for (a, action) in stack.actions.iter().enumerate() {
                let ActionKind::Zone(zone) = action.kind else {
                    continue;
                };
                let slot = self.first[s] + a;
                let value = match inputs.get(&stack.input) {
                    Some(InputValue::Axis(v) | InputValue::Number(v))
                        if effective[s] && action.enabled =>
                    {
                        *v
                    }
                    // Its axis briefly offline: the zone missing, but where it was kept (D15).
                    None if self.frozen(stack.input) => continue,
                    _ => {
                        self.zone_in[slot] = false;
                        continue;
                    }
                };
                let open = *stack_open
                    .get_or_insert_with(|| self.holds(&stack.when, (s, None), inputs))
                    && self.holds(&action.when, (s, Some(a)), inputs);
                if !open {
                    // Out, like Z6; back in only once fully inside (no hysteresis carried over).
                    self.zone_in[slot] = false;
                    continue;
                }
                let was_in = self.zone_in[slot];
                let inside = match (zone.number, inputs.get(&stack.input)) {
                    // A game number, in its unit; never on while its unit isn't the one the zone was typed in, or with
                    // no range yet (its margin None, worked out at prepare).
                    (Some(range), Some(InputValue::Number(_))) => (self.number_margins.get(slot))
                        .copied()
                        .flatten()
                        .is_some_and(|margin| in_number_zone(value, range, margin, was_in)),
                    // Device space (Z2): the same place whatever the axis's reading.
                    (None, Some(InputValue::Axis(_))) => {
                        in_zone(value, raw_range(zone.low, zone.high), was_in)
                    }
                    // A number zone on an axis or the other way round (the profile check refuses it).
                    _ => false,
                };
                self.zone_in[slot] = inside;
                buttons.push((zone_input(zone.zone), inside));
            }
        }
        // Last step's zones out again: only this step's go in.
        for &(input, _) in &previous {
            extra.remove(&input);
        }
        put(extra, real, &buttons);
        self.effective = Some(effective);
        self.zone_buttons = buttons;
        self.zone_next = previous;
    }
}

/// The zones' buttons into `extra`. Several actions on one zone: pressed if any of them is in it.
fn put(extra: &mut InputState, real: &InputState, buttons: &[(InputRef, bool)]) {
    for &(input, inside) in buttons {
        let button = extra.entry(input).or_insert_with(|| {
            real.get(&input)
                .copied()
                .unwrap_or(InputValue::Button(false))
        });
        if inside {
            *button = InputValue::Button(true);
        }
    }
}
