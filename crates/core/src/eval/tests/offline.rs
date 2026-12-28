//! Offline devices: a brief dropout keeps the state (D15, D16, D17), a gone device resets it (D15, M12).

use super::*;

/// A stick (device 1) and a throttle (device 2). On the stick: the trigger (button 1) fires vJoy button 1, or
/// 2 in Missile; button 3 toggles vJoy button 3; button 4 clicks vJoy button 4 both ways; button 5 toggles
/// Missile, button 6 holds it; button 8 is a hard switch Combat ⇄ Flight. The throttle's button 1 holds vJoy
/// button 11.
const PROFILE: &str = r#"
format = 1

[profile]
name = "Offline"
start_mode = "m1"

[[mode]]
id = "m1"
name = "Combat"

[[mode]]
id = "m2"
name = "Missile"
parent = "m1"

[[mode]]
id = "m3"
name = "Flight"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { vjoy = 1, button = 1 }

[[stack]]
mode = "m2"
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { vjoy = 1, button = 2 }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 3 }
[[stack.action]]
to = { vjoy = 1, button = 3 }
toggle = true

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 4 }
[[stack.action]]
to = { vjoy = 1, button = 4 }
pulse = "both"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 5 }
[[stack.action]]
switch = { toggle = "m2" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 6 }
[[stack.action]]
switch = { temporary = "m2" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 8 }
[[stack.action]]
switch = { hard = "m3" }

[[stack]]
mode = "m3"
from = { device = "00000000-0000-0000-0000-000000000001", button = 8 }
[[stack.action]]
switch = { hard = "m1" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000002", button = 1 }
[[stack.action]]
to = { vjoy = 1, button = 11 }
"#;

const COMBAT: ModeId = ModeId(1);
const MISSILE: ModeId = ModeId(2);
const FLIGHT: ModeId = ModeId(3);

/// The throttle, always there, with nothing held; plus the stick with these buttons held, or offline (None).
fn devices(stick: Option<&[u16]>) -> InputState {
    let mut s = state(&[(input(2, Control::Button(1)), InputValue::Button(false))]);
    if let Some(held) = stick {
        for n in 1..=8 {
            s.insert(
                input(1, Control::Button(n)),
                InputValue::Button(held.contains(&n)),
            );
        }
    }
    s
}

fn go(e: &mut Evaluator, p: &Profile, t: u64, stick: Option<&[u16]>) -> Outputs {
    e.step(p, &devices(stick), ms(t))
}

fn on(out: &Outputs, button: u16) -> bool {
    out.buttons[&vbutton(1, button)]
}

#[test]
fn a_brief_dropout_keeps_toggles_and_modes_and_an_unchanged_switch_does_nothing_on_return() {
    let p = crate::config::parse_profile(PROFILE).unwrap();
    let mut e = Evaluator::default();
    go(&mut e, &p, 0, Some(&[]));
    // Toggle vJoy button 3 on; a 2-position switch on button 5 turns Missile on and stays up.
    go(&mut e, &p, 10, Some(&[3, 5]));
    assert!(on(&go(&mut e, &p, 20, Some(&[5])), 3));
    assert_eq!(e.active_modes(), [COMBAT, MISSILE]);
    // A VPC save: the stick drops out for 2 s.
    assert!(!on(&go(&mut e, &p, 30, None), 3), "offline: released (D4)");
    go(&mut e, &p, 2000, None);
    assert_eq!(e.active_modes(), [COMBAT, MISSILE], "modes kept (D15)");
    // Back with the switch still up: no new press, so Missile isn't toggled off (D16).
    let out = go(&mut e, &p, 2030, Some(&[5]));
    assert!(on(&out, 3), "the toggle is still on");
    assert_eq!(e.active_modes(), [COMBAT, MISSILE]);
    assert!(e.take_gone().is_empty());
}

#[test]
fn a_temporary_mode_held_through_a_brief_dropout_ends_on_the_release_after() {
    let p = crate::config::parse_profile(PROFILE).unwrap();
    let mut e = Evaluator::default();
    go(&mut e, &p, 0, Some(&[]));
    go(&mut e, &p, 10, Some(&[6]));
    go(&mut e, &p, 20, None);
    assert_eq!(e.active_modes(), [COMBAT, MISSILE], "kept while away");
    go(&mut e, &p, 30, Some(&[6]));
    assert_eq!(e.active_modes(), [COMBAT, MISSILE]);
    go(&mut e, &p, 40, Some(&[]));
    assert_eq!(e.active_modes(), [COMBAT]);
}

#[test]
fn what_changed_during_a_dropout_follows_but_clicks_nothing() {
    let p = crate::config::parse_profile(PROFILE).unwrap();
    let mut e = Evaluator::default();
    go(&mut e, &p, 0, Some(&[]));
    go(&mut e, &p, 10, None);
    // Back with the trigger and the click switch (button 4) moved meanwhile.
    let out = go(&mut e, &p, 20, Some(&[1, 4]));
    assert!(on(&out, 1), "a plain button follows");
    assert!(!on(&out, 4), "no click on a return (D17)");
    // And the click switch moved back: no click on that either.
    go(&mut e, &p, 30, None);
    assert!(!on(&go(&mut e, &p, 40, Some(&[1])), 4));
    // A real move after that clicks as usual.
    assert!(on(&go(&mut e, &p, 50, Some(&[1, 4])), 4));
}

#[test]
fn a_device_gone_past_the_grace_period_resets_its_state() {
    let p = crate::config::parse_profile(PROFILE).unwrap();
    let mut e = Evaluator::default();
    go(&mut e, &p, 0, Some(&[]));
    go(&mut e, &p, 10, Some(&[3, 5]));
    go(&mut e, &p, 20, Some(&[]));
    assert_eq!(e.active_modes(), [COMBAT, MISSILE]);
    go(&mut e, &p, 100, None);
    assert_eq!(
        e.next_change(ms(200)),
        Some(ms(100) + GRACE),
        "wakes to see it gone"
    );
    go(&mut e, &p, 9099, None);
    assert!(e.take_gone().is_empty(), "still within the grace period");
    go(&mut e, &p, 9100, None);
    // Gone: its toggled mode ends; it alone could leave Combat (hard switch on button 8): a red flag (M12).
    assert_eq!(e.active_modes(), [COMBAT]);
    assert!(e.take_modes_changed());
    assert_eq!(
        e.take_gone(),
        [Gone {
            device: device(1),
            stuck_in: Some(COMBAT)
        }]
    );
    assert!(e.take_gone().is_empty(), "said once");
    // Back: the toggle starts off, and a switch held now counts as pressed, like at the start (M11).
    let out = go(&mut e, &p, 12000, Some(&[5]));
    assert!(!on(&out, 3));
    assert_eq!(e.active_modes(), [COMBAT, MISSILE]);
}

#[test]
fn a_stuck_base_mode_stays_put_unless_another_device_can_leave_it() {
    let p = crate::config::parse_profile(PROFILE).unwrap();
    let mut e = Evaluator::default();
    go(&mut e, &p, 0, Some(&[]));
    go(&mut e, &p, 10, Some(&[8]));
    go(&mut e, &p, 20, Some(&[]));
    assert_eq!(e.active_modes(), [FLIGHT]);
    go(&mut e, &p, 30, None);
    go(&mut e, &p, 9030, None);
    assert_eq!(e.active_modes(), [FLIGHT], "stays put (M12)");
    assert_eq!(e.take_gone()[0].stuck_in, Some(FLIGHT));

    // With a way out of Flight on the throttle too, nothing is stuck.
    let extra = r#"
[[stack]]
mode = "m3"
from = { device = "00000000-0000-0000-0000-000000000002", button = 2 }
[[stack.action]]
switch = { hard = "m1" }
"#;
    let p = crate::config::parse_profile(&format!("{PROFILE}{extra}")).unwrap();
    let mut e = Evaluator::default();
    go(&mut e, &p, 0, Some(&[]));
    go(&mut e, &p, 10, Some(&[8]));
    go(&mut e, &p, 20, Some(&[]));
    go(&mut e, &p, 30, None);
    go(&mut e, &p, 9030, None);
    assert_eq!(
        e.take_gone(),
        [Gone {
            device: device(1),
            stuck_in: None
        }]
    );
}

#[test]
fn a_dropout_carries_over_a_profile_switch() {
    let p = crate::config::parse_profile(PROFILE).unwrap();
    let mut e = Evaluator::default();
    go(&mut e, &p, 0, Some(&[]));
    go(&mut e, &p, 10, None);
    e.new_profile();
    go(&mut e, &p, 20, None);
    go(&mut e, &p, 9010, None);
    assert_eq!(
        e.take_gone().len(),
        1,
        "gone 9 s after it left, not after the switch"
    );
}

/// The throttle's button 1 fires vJoy button 21 while the stick's button 2 is held, and vJoy button 22 while it
/// isn't (`not`).
const GATED: &str = r#"
format = 1

[profile]
name = "Gated"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000002", button = 1 }
[[stack.action]]
to = { vjoy = 1, button = 21 }
when = [{ device = "00000000-0000-0000-0000-000000000001", button = 2 }]
[[stack.action]]
to = { vjoy = 1, button = 22 }
when = [{ device = "00000000-0000-0000-0000-000000000001", button = 2, not = true }]
"#;

#[test]
fn a_condition_keeps_its_value_through_a_dropout_then_reads_at_rest() {
    // C5: briefly away, its last value; gone, released, then its `not`.
    let p = crate::config::parse_profile(GATED).unwrap();
    let mut e = Evaluator::default();
    // The throttle's button released, then pressed again: a press goes where the conditions say at the press.
    let step = |e: &mut Evaluator, t: u64, stick: Option<bool>| {
        let at = |pressed| {
            let mut s = state(&[(input(2, Control::Button(1)), InputValue::Button(pressed))]);
            if let Some(held) = stick {
                s.insert(input(1, Control::Button(2)), InputValue::Button(held));
            }
            s
        };
        e.step(&p, &at(false), ms(t));
        let out = e.step(&p, &at(true), ms(t + 1));
        (on(&out, 21), on(&out, 22))
    };
    assert_eq!(step(&mut e, 0, Some(true)), (true, false));
    assert_eq!(step(&mut e, 100, None), (true, false), "a dropout: kept");
    assert_eq!(step(&mut e, 100 + 8000, None), (true, false));
    assert_eq!(
        step(&mut e, 101 + GRACE.as_millis() as u64, None),
        (false, true),
        "gone: released, so its `not` holds"
    );
    assert_eq!(step(&mut e, 20_000, Some(true)), (true, false), "back");
    // Never there at all: at rest from the start.
    let mut fresh = Evaluator::default();
    assert_eq!(step(&mut fresh, 0, None), (false, true));
}

#[test]
fn a_rotary_of_hard_switches_still_switches_after_a_brief_dropout() {
    // A throttle's rotary, one button per position, each a hard switch to a base mode.
    // Unplugged and plugged back within the grace period: the rotary must still switch the modes.
    let p = crate::config::parse_profile(
        r#"format = 1
[profile]
name = "Rotary"
start_mode = "m1"

[[mode]]
id = "m1"
name = "Landed"

[[mode]]
id = "m2"
name = "Flight"

[[mode]]
id = "m3"
name = "Combat"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
switch = { hard = "m1" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
[[stack.action]]
switch = { hard = "m2" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 3 }
[[stack.action]]
switch = { hard = "m3" }
"#,
    )
    .unwrap();
    let (landed, flight, combat) = (ModeId(1), ModeId(2), ModeId(3));
    let mut e = Evaluator::default();
    go(&mut e, &p, 0, Some(&[1]));
    assert_eq!(e.active_modes(), [landed]);
    go(&mut e, &p, 100, Some(&[2]));
    assert_eq!(e.active_modes(), [flight]);
    // Out for 6 s, back on the same position.
    go(&mut e, &p, 200, None);
    go(&mut e, &p, 6200, None);
    go(&mut e, &p, 6300, Some(&[2]));
    assert_eq!(e.active_modes(), [flight], "kept through the dropout");
    go(&mut e, &p, 6400, Some(&[3]));
    assert_eq!(e.active_modes(), [combat], "the rotary switches again");
    go(&mut e, &p, 6500, Some(&[1]));
    assert_eq!(e.active_modes(), [landed]);
}
