//! Modes.

use super::*;

/// The Star Citizen example: the trigger (button 1) fires guns (vJoy button 1), or missiles (vJoy button 2)
/// in Missile mode; button 5 toggles Missile, button 6 holds it, button 7 goes to the parent.
const MODES: &str = r#"
format = 1

[profile]
name = "Modes"
start_mode = "m1"

[[mode]]
id = "m1"
name = "Combat"

[[mode]]
id = "m2"
name = "Missile"
parent = "m1"

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 1 }

[[stack.action]]
to = { vjoy = 1, button = 1 }

[[stack]]
mode = "m2"
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 1 }

[[stack.action]]
to = { vjoy = 1, button = 2 }

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 5 }

[[stack.action]]
switch = { toggle = "m2" }

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 6 }

[[stack.action]]
switch = { temporary = "m2" }

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 7 }

[[stack.action]]
switch = "parent"
"#;

fn buttons(held: &[u16]) -> InputState {
    // The device of the profile above.
    let device = DeviceId(Uuid::parse_str("0b1c2d3e-0000-4000-8000-000000000001").unwrap());
    (1..=7)
        .map(|n| {
            let input = InputRef {
                device,
                control: Control::Button(n),
            };
            (input, InputValue::Button(held.contains(&n)))
        })
        .collect()
}

/// One step with these buttons held; returns (guns, missiles).
fn fire(e: &mut Evaluator, p: &Profile, held: &[u16], t: u64) -> (bool, bool) {
    let out = e.step(p, &buttons(held), ms(t));
    (out.buttons[&vbutton(1, 1)], out.buttons[&vbutton(1, 2)])
}

#[test]
fn the_trigger_follows_the_mode() {
    let p = crate::config::parse_profile(MODES).unwrap();
    let mut e = Evaluator::default();
    // Starts in Combat (its start mode): the default mode's stack fires guns.
    assert_eq!(fire(&mut e, &p, &[1], 0), (true, false));
    assert_eq!(e.active_modes(), [ModeId(1)]);
    fire(&mut e, &p, &[], 1);
    // Toggle Missile on: the trigger fires missiles.
    fire(&mut e, &p, &[5], 2);
    fire(&mut e, &p, &[], 3);
    assert_eq!(e.active_modes(), [ModeId(1), ModeId(2)]);
    assert_eq!(fire(&mut e, &p, &[1], 4), (false, true));
    // Missile toggled off while the trigger is held: the missiles keep the press until release (C1).
    assert_eq!(fire(&mut e, &p, &[1, 5], 5), (false, true));
    assert_eq!(e.active_modes(), [ModeId(1)]);
    assert_eq!(fire(&mut e, &p, &[], 6), (false, false));
    assert_eq!(fire(&mut e, &p, &[1], 7), (true, false));
}

#[test]
fn a_temporary_mode_while_held_and_go_to_parent() {
    let p = crate::config::parse_profile(MODES).unwrap();
    let mut e = Evaluator::default();
    fire(&mut e, &p, &[6], 0);
    assert_eq!(fire(&mut e, &p, &[6, 1], 1), (false, true));
    fire(&mut e, &p, &[], 2);
    assert_eq!(e.active_modes(), [ModeId(1)], "released: back to Combat");
    // Go to parent from a toggled Missile: back to Combat.
    fire(&mut e, &p, &[5], 3);
    fire(&mut e, &p, &[], 4);
    fire(&mut e, &p, &[7], 5);
    assert_eq!(e.active_modes(), [ModeId(1)]);
    // A new profile starts again in its start mode.
    fire(&mut e, &p, &[5], 6);
    e.new_profile();
    fire(&mut e, &p, &[], 7);
    assert_eq!(e.active_modes(), [ModeId(1)]);
}

#[test]
fn the_modes_changed_flag() {
    let p = crate::config::parse_profile(MODES).unwrap();
    let mut e = Evaluator::default();
    fire(&mut e, &p, &[], 0);
    assert!(e.take_modes_changed(), "the start mode counts as a change");
    assert!(!e.take_modes_changed());
    fire(&mut e, &p, &[5], 1);
    assert!(e.take_modes_changed());
}

#[test]
fn a_mode_active_condition() {
    // In the model only for now (C7): button 2 → vJoy button 3, only while Missile is active.
    let mut p = crate::config::parse_profile(MODES).unwrap();
    let device = DeviceId(Uuid::parse_str("0b1c2d3e-0000-4000-8000-000000000001").unwrap());
    let mut action = Action::new(ActionKind::Button {
        setup: Default::default(),
        target: vbutton(1, 3),
    });
    action.when = all(vec![Condition {
        input: crate::condition::Reads::Input(input(1, Control::Button(1))),
        test: Test::ModeActive(ModeId(2)),
        not: false,
    }]);
    p.stacks.push(Stack {
        input: InputRef {
            device,
            control: Control::Button(2),
        },
        mode: ModeId::DEFAULT,
        actions: vec![action],
        when: Default::default(),
    });
    let mut e = Evaluator::default();
    assert!(!e.step(&p, &buttons(&[2]), ms(0)).buttons[&vbutton(1, 3)]);
    e.step(&p, &buttons(&[]), ms(1));
    e.step(&p, &buttons(&[5]), ms(2));
    e.step(&p, &buttons(&[]), ms(3));
    assert!(e.step(&p, &buttons(&[2]), ms(4)).buttons[&vbutton(1, 3)]);
}
