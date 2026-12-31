//! The engine's hand-overs to the live views and the live output window (DESIGN.md "Live output display", "GUI"
//! point 8): each one wakes the GUI, so the engine skips it when nothing shown would change (for a true 60 fps). Hands
//! off, both windows barely draw. A deadband on what's drawn, never on what's sent (vJoy gets every value). Pure, tested
//! anywhere.

use std::collections::HashMap;

use sidestick_core::input::{Axis, InputRef};

use crate::model::{LiveInputs, LiveOutput};

/// An axis must move at least this far (in -1 … 1) from the value last handed over to count as a change: 0.1 % of
/// its travel, under a pixel of any bar we draw and finer than the whole % shown. An axis the checkup measured as
/// noisier gets a step of its own ([`Steps`]).
pub const SHOWN_STEP: f64 = 0.002;

/// An axis's step from its noise at rest (the checkup's, half its spread): two readings at rest can sit a full spread
/// apart (2×), the views show calibrated values (a little gain), so 3×.
pub const NOISE_MARGIN: f64 = 3.0;

/// Each axis's step (its own: one step for all kept drawing, hands off): from the noise the checkup and the calibration
/// measured, [`SHOWN_STEP`] at least, [`SHOWN_STEP`] for an axis never measured.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Steps {
    inputs: HashMap<InputRef, f64>,
    /// Per vJoy device and axis: the step of the input driving it.
    outputs: HashMap<(u8, Axis), f64>,
}

impl Steps {
    /// From each input's noise (several for one input: the largest counts).
    pub fn from_noise(noise: impl IntoIterator<Item = (InputRef, f64)>) -> Self {
        let mut inputs: HashMap<InputRef, f64> = HashMap::new();
        for (input, n) in noise {
            let step = (n * NOISE_MARGIN).max(SHOWN_STEP);
            let at = inputs.entry(input).or_insert(step);
            *at = at.max(step);
        }
        Self {
            inputs,
            outputs: HashMap::new(),
        }
    }

    /// The vJoy axes' sources now (the live mix's places: at a mode switch, when the window opens): each gets its
    /// source's step, the largest when several.
    pub fn set_outputs(&mut self, sources: impl IntoIterator<Item = (u8, Axis, InputRef)>) {
        self.outputs.clear();
        for (vjoy, axis, input) in sources {
            let step = self.input(&input);
            let at = self.outputs.entry((vjoy, axis)).or_insert(step);
            *at = at.max(step);
        }
    }

    pub fn input(&self, input: &InputRef) -> f64 {
        self.inputs.get(input).copied().unwrap_or(SHOWN_STEP)
    }

    pub fn output(&self, vjoy: u8, axis: Axis) -> f64 {
        self.outputs
            .get(&(vjoy, axis))
            .copied()
            .unwrap_or(SHOWN_STEP)
    }
}

/// How a new hand-over differs from the last one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Exactly the same.
    None,
    /// Only axes moved, each by less than its step: nothing a bar shows.
    Within,
    /// Something shown changed (an axis by its step or more, a button, a hat, a key, a zone, a winner, the layout).
    Shown,
}

/// No shown change for this long after one: the move stopped, its exact hand-over goes ([`decide`]).
pub const SETTLE_AFTER: std::time::Duration = std::time::Duration::from_millis(100);

/// The second settle, this long after the same shown change ([`decide`]): a very slow move the first one caught
/// mid-move.
pub const SETTLE_AGAIN: std::time::Duration = std::time::Duration::from_secs(1);

/// The settle waiting after a shown change: when it was sent, and whether the first settle is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Armed {
    pub since: std::time::Instant,
    pub second: bool,
}

/// What to do with a hand-over, from its change and the settle waiting (`armed`): a shown change is sent and arms it;
/// [`SETTLE_AFTER`] after it with no shown change since, the exact value (a bar that stopped shows where it stopped,
/// 100 %, not 99 %); [`SETTLE_AGAIN`] after the same shown change, the exact value again (a move too slow for the first
/// to catch at its end); then quiet. Nothing to send at the first (exactly as sent) moves on to the second, never
/// disarms. Only a shown change arms it, so noise never wakes the GUI, at most twice after a stop; a slow move's
/// changes within a step don't spend it mid-move.
///
/// **Not exact always**: a move slower than about a step a second (on a noisy axis, step 0.02: about 1 % of the travel a
/// second; probed: 0.0005 a tick, ~1.5 %, stops exact, 0.0002 a tick, ~0.6 %, doesn't) can still stop up to a step off
/// on the bar, until the next shown change. vJoy always gets the exact value: only what's drawn waits. Returns (send,
/// armed after).
pub fn decide(
    change: Change,
    armed: Option<Armed>,
    now: std::time::Instant,
) -> (bool, Option<Armed>) {
    let waited = |a: &Armed| now.saturating_duration_since(a.since);
    match (change, armed) {
        (Change::Shown, _) => (
            true,
            Some(Armed {
                since: now,
                second: false,
            }),
        ),
        (_, Some(a)) if !a.second && waited(&a) >= SETTLE_AFTER => {
            (change == Change::Within, Some(Armed { second: true, ..a }))
        }
        (_, Some(a)) if a.second && waited(&a) >= SETTLE_AGAIN => (change == Change::Within, None),
        (_, armed) => (false, armed),
    }
}

/// The add-ons' values within a shown step, their states the same (3b, PR 3): a value that never sits still doesn't wake
/// the window on every update.
fn same_games(old: &LiveInputs, new: &LiveInputs) -> bool {
    old.games.len() == new.games.len()
        && (old.games.iter().zip(&new.games)).all(|((da, a), (db, b))| {
            da == db
                && a.states == b.states
                // "Type a name": the form's answer and the orange of a name the game doesn't know, shown at once.
                && a.trial == b.trial
                && a.unknown == b.unknown
                && a.values.len() == b.values.len()
                && (a.values.iter().zip(&b.values))
                    .all(|((na, va), (nb, vb))| na == nb && near(*va, *vb, SHOWN_STEP))
        })
}

fn near(a: f64, b: f64, step: f64) -> bool {
    (a - b).abs() < step
}

/// The live output window's hand-over against the last one.
pub fn outputs(old: &LiveOutput, new: &LiveOutput, steps: &Steps) -> Change {
    if old == new {
        return Change::None;
    }
    let same_but_axes = old.keys == new.keys
        && old.devices.len() == new.devices.len()
        && old.devices.iter().zip(&new.devices).all(|(o, n)| {
            o.vjoy == n.vjoy
                && o.buttons == n.buttons
                && o.hats == n.hats
                && o.axes.len() == n.axes.len()
                && o.axes.iter().zip(&n.axes).all(|(a, b)| {
                    a.axis == b.axis
                        && a.one_sided == b.one_sided
                        && a.rest == b.rest
                        && near(a.value, b.value, steps.output(n.vjoy, b.axis))
                })
        });
    if same_but_axes {
        Change::Within
    } else {
        Change::Shown
    }
}

/// The live views' hand-over against the last one.
pub fn inputs(old: &LiveInputs, new: &LiveInputs, steps: &Steps) -> Change {
    if old == new {
        return Change::None;
    }
    let same_but_axes = old.zones_on == new.zones_on
        && old.buttons == new.buttons
        && old.clicks == new.clicks
        && old.hats == new.hats
        && old.winners == new.winners
        && same_games(old, new)
        && old.axes.len() == new.axes.len()
        && old
            .axes
            .iter()
            .zip(&new.axes)
            .all(|((ia, a), (ib, b))| ia == ib && near(*a, *b, steps.input(ib)));
    if same_but_axes {
        Change::Within
    } else {
        Change::Shown
    }
}

/// For the frame trace: what made a hand-over shown, in a few words (the first axis past its step, by how much,
/// else "not an axis").
pub fn why_inputs(old: &LiveInputs, new: &LiveInputs, steps: &Steps) -> String {
    for (input, b) in &new.axes {
        if let Some(a) = old.axes.get(input) {
            let step = steps.input(input);
            if !near(*a, *b, step) {
                return format!("{input:?} moved {:.4} (step {step:.4})", (b - a).abs());
            }
        }
    }
    "not an axis".to_string()
}

/// [`why_inputs`] for the live output.
pub fn why_outputs(old: &LiveOutput, new: &LiveOutput, steps: &Steps) -> String {
    for (o, n) in old.devices.iter().zip(&new.devices) {
        for (a, b) in o.axes.iter().zip(&n.axes) {
            let step = steps.output(n.vjoy, b.axis);
            if a.axis == b.axis && !near(a.value, b.value, step) {
                return format!(
                    "vJoy {} {:?} moved {:.4} (step {step:.4})",
                    n.vjoy,
                    b.axis,
                    (b.value - a.value).abs()
                );
            }
        }
    }
    "not an axis".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{LiveAxis, LiveDevice};
    use sidestick_core::input::Axis;

    fn out(x: f64, buttons: Vec<u16>) -> LiveOutput {
        LiveOutput {
            devices: vec![LiveDevice {
                vjoy: 1,
                axes: vec![LiveAxis {
                    axis: Axis::X,
                    value: x,
                    rest: 0.0,
                    one_sided: false,
                    decimals: 0,
                }],
                buttons,
                hats: vec![],
            }],
            keys: None,
        }
    }

    /// An add-on's value moving less than a shown step: within (3b, PR 3); past it, or a state changed: shown.
    #[test]
    fn an_add_ons_values_hand_over_as_axes() {
        use crate::model::GameNow;
        let at = |hull: f64, gear: &str| {
            let mut now = GameNow::default();
            now.values.insert("hull".into(), hull);
            now.states.insert("gear".into(), gear.into());
            let mut live = LiveInputs::default();
            live.games
                .insert(sidestick_core::input::DeviceId::game("sc"), now);
            live
        };
        let old = at(0.5, "up");
        let steps = Steps::default();
        assert_eq!(inputs(&old, &at(0.5005, "up"), &steps), Change::Within);
        assert_eq!(inputs(&old, &at(0.51, "up"), &steps), Change::Shown);
        assert_eq!(inputs(&old, &at(0.5, "down"), &steps), Change::Shown);
        // "Type a name": the form's answer alone (MSFS parked, nothing else moving) and a name the game doesn't know are
        // shown at once.
        let dev = sidestick_core::input::DeviceId::game("sc");
        let mut answered = old.clone();
        answered.games.get_mut(&dev).unwrap().trial = Some((
            "L:GEAR".into(),
            None,
            sidestick_core::game::link::TrialNow::Reading(2.0),
        ));
        assert_eq!(inputs(&old, &answered, &steps), Change::Shown);
        let mut unknown = old.clone();
        (unknown.games.get_mut(&dev).unwrap().unknown).insert("L:NOPE".into());
        assert_eq!(inputs(&old, &unknown, &steps), Change::Shown);
    }

    #[test]
    fn noise_is_within_a_step_and_a_move_is_shown() {
        let old = out(0.5, vec![]);
        assert_eq!(outputs(&old, &old.clone(), &Steps::default()), Change::None);
        assert_eq!(
            outputs(&old, &out(0.5005, vec![]), &Steps::default()),
            Change::Within
        );
        assert_eq!(
            outputs(&old, &out(0.4985, vec![]), &Steps::default()),
            Change::Within
        );
        assert_eq!(
            outputs(&old, &out(0.503, vec![]), &Steps::default()),
            Change::Shown
        );
        // A button is always shown, however still the axes.
        assert_eq!(
            outputs(&old, &out(0.5, vec![3]), &Steps::default()),
            Change::Shown
        );
    }

    #[test]
    fn a_slow_move_adds_up_against_the_last_one_sent() {
        // 0.001 a tick: within each time against the last sent, shown on the second tick.
        let sent = out(0.0, vec![]);
        assert_eq!(
            outputs(&sent, &out(0.001, vec![]), &Steps::default()),
            Change::Within
        );
        assert_eq!(
            outputs(&sent, &out(0.002, vec![]), &Steps::default()),
            Change::Shown
        );
    }

    #[test]
    fn a_move_then_one_exact_hand_over_after_a_quiet_while_then_quiet() {
        let t = std::time::Instant::now();
        let ms = |n| t + std::time::Duration::from_millis(n);
        let first = Armed {
            since: t,
            second: false,
        };
        let second = Armed {
            second: true,
            ..first
        };
        // Moving: sent, armed. Within a step before the quiet while: nothing yet, still armed.
        let (send, armed) = decide(Change::Shown, None, t);
        assert!(send && armed == Some(first));
        let (send, armed) = decide(Change::Within, armed, ms(50));
        assert!(!send && armed == Some(first));
        // The quiet while over: the exact one; the second waits for 1 s after the same shown change.
        let (send, armed) = decide(Change::Within, armed, ms(100));
        assert!(send && armed == Some(second));
        let (send, armed) = decide(Change::Within, armed, ms(900));
        assert!(!send && armed == Some(second));
        // The second: the exact one again, then quiet; noise never arms it again.
        let (send, armed) = decide(Change::Within, armed, ms(1000));
        assert!(send && armed.is_none());
        assert_eq!(decide(Change::Within, None, ms(1200)), (false, None));
        // Exactly where it was sent at the first: nothing to send, on to the second, never disarmed there.
        assert_eq!(
            decide(Change::None, Some(first), ms(150)),
            (false, Some(second))
        );
        assert_eq!(decide(Change::None, Some(second), ms(1000)), (false, None));
        // A shown change on the way starts over.
        assert_eq!(
            decide(Change::Shown, Some(second), ms(500)),
            (
                true,
                Some(Armed {
                    since: ms(500),
                    second: false
                })
            )
        );
    }

    /// A noisy axis (step 0.02) ramps `rate` a tick (16 ms) from 0.9, stops at `stop_at`, then holds 2 s with
    /// `noise` either way: the value last shown, and how many hand-overs went after the stop.
    fn ramp(rate: f64, stop_at: f64, noise: f64) -> (f64, usize) {
        let noisy = on(sidestick_core::input::Control::Axis(Axis::Rx));
        let mut steps = Steps::from_noise([(noisy, 0.02 / NOISE_MARGIN)]);
        steps.set_outputs([(1, Axis::X, noisy)]);
        let tick = std::time::Duration::from_millis(16);
        let t0 = std::time::Instant::now();
        let stop_tick = ((stop_at - 0.9) / rate).ceil() as u32;
        let mut sent = out(0.9, vec![]);
        let mut armed = None;
        let mut after_stop = 0;
        for n in 0..stop_tick + 125 {
            let held = n >= stop_tick;
            let wobble = if held && n % 2 == 0 { noise } else { -noise };
            let value = (0.9 + rate * f64::from(n)).min(stop_at) + if held { wobble } else { 0.0 };
            let now = out(value, vec![]);
            let (send, after) = decide(outputs(&sent, &now, &steps), armed, t0 + tick * n);
            armed = after;
            if send {
                sent = now;
                after_stop += usize::from(held);
            }
        }
        (sent.devices[0].axes[0].value, after_stop)
    }

    /// With the second settle, exact wherever a move of 0.005 down to 0.0005 a
    /// tick stops; 0.0002 a tick (~0.6 % of the travel a second) can stop up to a step off, the documented bound.
    #[test]
    fn a_very_slow_move_shows_where_it_stopped_down_to_the_bound() {
        for rate in [0.005, 0.002, 0.001, 0.0005] {
            for k in 0..40 {
                let stop_at = 0.93 + 0.0013 * f64::from(k);
                let (shown, _) = ramp(rate, stop_at, 0.0);
                assert!(
                    (shown - stop_at).abs() < 1e-9,
                    "{rate} a tick, stopped at {stop_at}, shown {shown}"
                );
            }
        }
        let gaps: Vec<f64> = (0..40)
            .map(|k| {
                let stop_at = 0.93 + 0.0013 * f64::from(k);
                (ramp(0.0002, stop_at, 0.0).0 - stop_at).abs()
            })
            .collect();
        assert!(gaps.iter().all(|g| *g < 0.02), "never more than a step off");
        assert!(
            gaps.iter().any(|g| *g > 1e-6),
            "the bound: some stops show a gap"
        );
    }

    /// A noisy hold after a stop (the WarBRD's Rx, ±0.0067): two hand-overs at most, then none.
    #[test]
    fn a_noisy_hold_wakes_the_gui_twice_at_most() {
        for rate in [0.005, 0.001] {
            for k in 0..20 {
                let (_, sends) = ramp(rate, 0.95 + 0.0017 * f64::from(k), 0.0067);
                assert!(
                    sends <= 2,
                    "{rate} a tick: {sends} hand-overs after the stop"
                );
            }
        }
    }

    /// A noisy axis (step 0.02) ramps 0.005 a tick from 0.9, stops, then holds.
    /// Wherever it stops, the last hand-over is where it stopped.
    #[test]
    fn a_slow_ramp_shows_where_it_stopped_wherever_it_stops() {
        let noisy = on(sidestick_core::input::Control::Axis(Axis::Rx));
        let mut steps = Steps::from_noise([(noisy, 0.02 / NOISE_MARGIN)]);
        steps.set_outputs([(1, Axis::X, noisy)]);
        let tick = std::time::Duration::from_millis(16);
        // From a step away (0.92) on: a move smaller than a step from rest never shows, by design (the deadband).
        for stop in 0..=20 {
            let t0 = std::time::Instant::now();
            let stop_at = 0.9 + 0.005 * f64::from(stop);
            let mut sent = out(0.9, vec![]);
            let mut armed = None;
            for n in 0..60u32 {
                let value = (0.9 + 0.005 * f64::from(n)).min(stop_at);
                let now = out(value, vec![]);
                let (send, after) = decide(outputs(&sent, &now, &steps), armed, t0 + tick * n);
                armed = after;
                if send {
                    sent = now;
                }
            }
            let shown = sent.devices[0].axes[0].value;
            let expected = if stop_at - 0.9 < 0.02 - 1e-9 {
                0.9
            } else {
                stop_at
            };
            assert!(
                (shown - expected).abs() < 1e-9,
                "stopped at {stop_at}, shown {shown}"
            );
        }
    }

    fn on(control: sidestick_core::input::Control) -> sidestick_core::input::InputRef {
        sidestick_core::input::InputRef {
            device: sidestick_core::input::DeviceId(uuid::Uuid::from_u128(1)),
            control,
        }
    }

    #[test]
    fn the_views_count_zones_buttons_and_new_axes_as_shown() {
        use sidestick_core::input::Control;
        let a = on(Control::Axis(Axis::X));
        let mut old = LiveInputs::default();
        old.axes.insert(a, 0.25);
        let mut new = old.clone();
        new.axes.insert(a, 0.2509);
        assert_eq!(inputs(&old, &new, &Steps::default()), Change::Within);
        let mut zone = new.clone();
        zone.zones_on = Some([0].into());
        assert_eq!(inputs(&old, &zone, &Steps::default()), Change::Shown);
        let mut more = old.clone();
        more.axes.insert(on(Control::Axis(Axis::Y)), 0.0);
        assert_eq!(inputs(&old, &more, &Steps::default()), Change::Shown);
        let mut button = old.clone();
        button.buttons.insert(on(Control::Button(1)));
        assert_eq!(inputs(&old, &button, &Steps::default()), Change::Shown);
    }

    #[test]
    fn a_noisy_axis_full_spread_apart_is_never_shown_and_a_clean_one_keeps_its_precision() {
        use sidestick_core::input::Control;
        let noisy = on(Control::Axis(Axis::Rx));
        let clean = on(Control::Axis(Axis::X));
        // The WarBRD's Rx at rest (the checkup): half its spread 0.0067.
        let steps = Steps::from_noise([(noisy, 0.0067), (clean, 0.0003)]);
        assert_eq!(steps.input(&clean), SHOWN_STEP);
        let mut old = LiveInputs::default();
        old.axes.insert(noisy, 0.0067);
        old.axes.insert(clean, 0.0);
        let mut new = old.clone();
        new.axes.insert(noisy, -0.0067);
        assert_eq!(inputs(&old, &new, &steps), Change::Within);
        // A real move on it is still shown, and the clean one's 0.1 % too.
        new.axes.insert(noisy, 0.03);
        assert_eq!(inputs(&old, &new, &steps), Change::Shown);
        let mut fine = old.clone();
        fine.axes.insert(clean, 0.0021);
        assert_eq!(inputs(&old, &fine, &steps), Change::Shown);
    }

    #[test]
    fn a_vjoy_axis_takes_the_step_of_the_input_driving_it() {
        use sidestick_core::input::Control;
        let noisy = on(Control::Axis(Axis::Rx));
        let mut steps = Steps::from_noise([(noisy, 0.0067)]);
        steps.set_outputs([(1, Axis::X, noisy)]);
        assert!((steps.output(1, Axis::X) - 0.0067 * NOISE_MARGIN).abs() < 1e-12);
        assert_eq!(steps.output(2, Axis::X), SHOWN_STEP);
        assert_eq!(
            outputs(&out(0.5, vec![]), &out(0.513, vec![]), &steps),
            Change::Within
        );
        assert!(
            why_outputs(&out(0.5, vec![]), &out(0.53, vec![]), &steps)
                .starts_with("vJoy 1 X moved 0.0300")
        );
    }
}
