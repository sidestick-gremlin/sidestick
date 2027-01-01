use uuid::Uuid;

use super::*;
use crate::axis::{AxisSetup, Curve};
use crate::input::{Axis, Control, DeviceId};
use crate::macros::RepeatStop;
use crate::output::VJoyId;
use crate::profile::{Action, ModeId, Stack};

/// The app's own default times, as an evaluator nobody gave any has.
const HANDOVER: Duration = TimeOf::Handover.built_in();
const STEP_PAUSE: Duration = TimeOf::StepPause.built_in();
const STEP_EVERY: Duration = TimeOf::StepEvery.built_in();
const BRIGHTNESS_EVERY: Duration = TimeOf::BrightnessEvery.built_in();
const PULSE: Duration = TimeOf::ButtonPress.built_in();

fn device(n: u128) -> DeviceId {
    DeviceId(Uuid::from_u128(n))
}

fn input(dev: u128, control: Control) -> InputRef {
    InputRef {
        device: device(dev),
        control,
    }
}

fn vaxis(device: u8, axis: Axis) -> VJoyAxis {
    VJoyAxis {
        device: VJoyId(device),
        axis,
    }
}

fn vbutton(device: u8, button: u16) -> VJoyButton {
    VJoyButton {
        device: VJoyId(device),
        button,
    }
}

fn axis_stack(dev: u128, axis: Axis, setup: AxisSetup, target: VJoyAxis) -> Stack {
    Stack {
        when: Default::default(),
        mode: Default::default(),
        input: input(dev, Control::Axis(axis)),
        actions: vec![Action::new(ActionKind::Axis {
            setup,
            target: target.into(),
        })],
    }
}

fn button_stack(dev: u128, button: u16, target: VJoyButton) -> Stack {
    Stack {
        when: Default::default(),
        mode: Default::default(),
        input: input(dev, Control::Button(button)),
        actions: vec![Action::new(ActionKind::Button {
            setup: Default::default(),
            target,
        })],
    }
}

fn profile(stacks: Vec<Stack>) -> Profile {
    Profile {
        name: "test".into(),
        executables: vec![],
        stacks,
        ..Profile::default()
    }
}

#[test]
fn maps_any_device_to_any_vjoy_device() {
    let setup = AxisSetup {
        invert: true,
        ..AxisSetup::default()
    };
    let p = profile(vec![
        axis_stack(1, Axis::X, setup, vaxis(2, Axis::Rz)),
        button_stack(1, 3, vbutton(2, 10)),
        Stack {
            when: Default::default(),
            mode: Default::default(),
            input: input(2, Control::Hat(1)),
            actions: vec![Action::new(ActionKind::Hat {
                target: VJoyHat {
                    device: VJoyId(3),
                    hat: 2,
                },
            })],
        },
    ]);
    let inputs = InputState::from([
        (input(1, Control::Axis(Axis::X)), InputValue::Axis(0.4)),
        (input(1, Control::Button(3)), InputValue::Button(true)),
        (
            input(2, Control::Hat(1)),
            InputValue::Hat(HatValue::Direction(9000)),
        ),
    ]);
    let out = evaluate(&p, &inputs);
    assert_eq!(out.axes[&vaxis(2, Axis::Rz)], -0.4);
    assert!(out.buttons[&vbutton(2, 10)]);
    assert_eq!(
        out.hats[&VJoyHat {
            device: VJoyId(3),
            hat: 2
        }],
        HatValue::Direction(9000)
    );
}

#[test]
fn missing_inputs_give_neutral_outputs() {
    let p = profile(vec![
        axis_stack(1, Axis::Y, AxisSetup::default(), vaxis(1, Axis::Y)),
        button_stack(1, 1, vbutton(1, 1)),
    ]);
    let out = evaluate(&p, &InputState::new());
    assert_eq!(out.axes[&vaxis(1, Axis::Y)], 0.0);
    assert!(!out.buttons[&vbutton(1, 1)]);
}

#[test]
fn disabled_actions_release_their_output() {
    let mut stack = button_stack(1, 1, vbutton(1, 1));
    stack.actions[0].enabled = false;
    let p = profile(vec![stack]);
    let inputs = InputState::from([(input(1, Control::Button(1)), InputValue::Button(true))]);
    assert!(!evaluate(&p, &inputs).buttons[&vbutton(1, 1)]);
}

#[test]
fn a_button_is_pressed_if_any_of_its_inputs_is() {
    let p = profile(vec![
        button_stack(1, 1, vbutton(1, 5)),
        button_stack(2, 1, vbutton(1, 5)),
    ]);
    let pressed_second = InputState::from([
        (input(1, Control::Button(1)), InputValue::Button(false)),
        (input(2, Control::Button(1)), InputValue::Button(true)),
    ]);
    assert!(evaluate(&p, &pressed_second).buttons[&vbutton(1, 5)]);
    let none = InputState::from([(input(1, Control::Button(1)), InputValue::Button(false))]);
    assert!(!evaluate(&p, &none).buttons[&vbutton(1, 5)]);
}

#[test]
fn the_last_live_axis_wins_and_an_offline_one_doesnt_override() {
    let target = vaxis(1, Axis::Z);
    let p = profile(vec![
        axis_stack(1, Axis::Z, AxisSetup::default(), target),
        axis_stack(2, Axis::Z, AxisSetup::default(), target),
    ]);
    let both = InputState::from([
        (input(1, Control::Axis(Axis::Z)), InputValue::Axis(0.2)),
        (input(2, Control::Axis(Axis::Z)), InputValue::Axis(0.7)),
    ]);
    assert_eq!(evaluate(&p, &both).axes[&target], 0.7);
    let second_offline =
        InputState::from([(input(1, Control::Axis(Axis::Z)), InputValue::Axis(0.2))]);
    assert_eq!(evaluate(&p, &second_offline).axes[&target], 0.2);
}

#[test]
fn one_input_can_drive_several_outputs() {
    let setup = AxisSetup {
        curve: Curve::expo(1.0).unwrap(),
        ..AxisSetup::default()
    };
    let p = profile(vec![Stack {
        when: Default::default(),
        mode: Default::default(),
        input: input(1, Control::Axis(Axis::X)),
        actions: vec![
            Action::new(ActionKind::Axis {
                setup: AxisSetup::default(),
                target: vaxis(1, Axis::X).into(),
            }),
            Action::new(ActionKind::Axis {
                setup,
                target: vaxis(2, Axis::X).into(),
            }),
        ],
    }]);
    let inputs = InputState::from([(input(1, Control::Axis(Axis::X)), InputValue::Axis(0.5))]);
    let out = evaluate(&p, &inputs);
    assert_eq!(out.axes[&vaxis(1, Axis::X)], 0.5);
    assert_eq!(out.axes[&vaxis(2, Axis::X)], 0.125);
}

#[test]
fn wrong_kind_inputs_are_ignored() {
    let p = profile(vec![button_stack(1, 1, vbutton(1, 1))]);
    let inputs = InputState::from([(input(1, Control::Button(1)), InputValue::Axis(1.0))]);
    assert!(!evaluate(&p, &inputs).buttons[&vbutton(1, 1)]);
}

use crate::axis::AxisRange;
use crate::condition::{Condition, Conditions, Test};

fn held(dev: u128, button: u16) -> Condition {
    Condition {
        input: crate::condition::Reads::Input(input(dev, Control::Button(button))),
        test: Test::Held,
        not: false,
    }
}

fn all(list: Vec<Condition>) -> Conditions {
    Conditions {
        any: false,
        list,
        ..Default::default()
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn state(values: &[(InputRef, InputValue)]) -> InputState {
    values.iter().copied().collect()
}

fn x(v: f64) -> (InputRef, InputValue) {
    (input(1, Control::Axis(Axis::X)), InputValue::Axis(v))
}

fn b(n: u16, pressed: bool) -> (InputRef, InputValue) {
    (input(1, Control::Button(n)), InputValue::Button(pressed))
}

#[test]
fn another_profile_without_new_profile_starts_fresh_instead_of_crashing() {
    // Same number of stacks, more actions: the per-action lists must be built again. No path does it today; it must not
    // index past the lists if one ever does.
    let small = profile(vec![button_stack(1, 1, vbutton(1, 1))]);
    let mut big = profile(vec![button_stack(1, 1, vbutton(1, 1))]);
    for n in 2..=4 {
        big.stacks[0].actions.push(Action::new(ActionKind::Button {
            setup: Default::default(),
            target: vbutton(1, n),
        }));
    }
    let mut e = Evaluator::default();
    e.step(&small, &state(&[b(1, true)]), ms(0));
    let out = e.step(&big, &state(&[b(1, true)]), ms(10));
    assert!((1..=4).all(|n| out.buttons[&vbutton(1, n)]));
}

mod axes;
mod brightness;
mod built_in_screens;
mod buttons;
mod conditions;
mod cycles;
mod drivers;
mod edit;
mod game_axes;
mod game_commands;
mod game_states;
mod game_waits;
mod games;
mod held_commands;
mod kept_axes;
mod leds;
mod lights;
mod macros;
mod merges;
mod modes;
mod offline;
mod own_values;
mod saturation;
mod screens;
mod set_axis;
mod stepped;
mod times;
mod trim;
mod value_commands;
mod zones;

#[test]
fn axis_winners_names_the_action_driving_each_axis_now() {
    // Two inputs on vJoy 1 Z, the second only while button 1 of device 2 is held: "now active" (C10).
    let target = vaxis(1, Axis::Z);
    let mut second = axis_stack(2, Axis::Z, AxisSetup::default(), target);
    second.when = all(vec![held(2, 1)]);
    let p = profile(vec![
        axis_stack(1, Axis::Z, AxisSetup::default(), target),
        second,
        button_stack(1, 2, vbutton(1, 1)),
    ]);
    let mut e = Evaluator::default();
    let z = |dev, v| (input(dev, Control::Axis(Axis::Z)), InputValue::Axis(v));
    let held = |on| (input(2, Control::Button(1)), InputValue::Button(on));
    e.step(&p, &state(&[z(1, 0.2), z(2, 0.7), held(false)]), ms(0));
    assert_eq!(
        e.axis_winners().collect::<Vec<_>>(),
        [(AxisKey::VJoy(target), (0, 0))]
    );
    e.step(&p, &state(&[z(1, 0.2), z(2, 0.7), held(true)]), ms(10));
    assert_eq!(
        e.axis_winners().collect::<Vec<_>>(),
        [(AxisKey::VJoy(target), (1, 0))]
    );
    e.step(&p, &state(&[held(true)]), ms(20));
    assert_eq!(
        e.axis_winners().count(),
        0,
        "both offline: nothing drives it"
    );
}
