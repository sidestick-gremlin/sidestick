use super::*;

const HANDOVER: Duration = crate::times::TimeOf::Handover.built_in();
use crate::input::{Axis, Control, DeviceId};

fn at(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

fn x() -> InputRef {
    InputRef {
        device: DeviceId(uuid::Uuid::from_u128(1)),
        control: Control::Axis(Axis::X),
    }
}

fn trigger() -> InputRef {
    InputRef {
        device: DeviceId(uuid::Uuid::from_u128(1)),
        control: Control::Button(1),
    }
}

fn state(x_value: f64, pressed: bool) -> InputState {
    InputState::from([
        (x(), InputValue::Axis(x_value)),
        (trigger(), InputValue::Button(pressed)),
    ])
}

fn x_of(inputs: &InputState) -> f64 {
    match inputs[&x()] {
        InputValue::Axis(v) => v,
        _ => unreachable!(),
    }
}

#[test]
fn nothing_held_lets_the_readings_through_as_they_are() {
    let mut hold = Hold::default();
    let real = state(0.3, false);
    assert!(matches!(hold.feed(&real, at(0)), Cow::Borrowed(_)));
    assert!(!hold.is_held());
    assert_eq!(hold.next_change(at(0)), None);
}

#[test]
fn a_held_axis_stays_while_the_buttons_stay_live() {
    let mut hold = Hold::default();
    hold.hold(&state(0.6, false), at(0));
    assert!(hold.is_held());
    // The hand lets go of the stick (it springs back to 0) and presses the trigger.
    let fed = hold.feed(&state(0.0, true), at(500)).into_owned();
    assert_eq!(x_of(&fed), 0.6);
    assert_eq!(fed[&trigger()], InputValue::Button(true), "buttons live");
    assert_eq!(
        hold.next_change(at(500)),
        None,
        "nothing to ease while held"
    );
}

#[test]
fn letting_go_eases_back_with_the_handover() {
    let mut hold = Hold::default();
    hold.hold(&state(0.6, false), at(0));
    hold.let_go(at(1000), HANDOVER);
    assert!(!hold.is_held(), "the orange line goes at once");
    let real = state(0.0, false);
    let start = x_of(&hold.feed(&real, at(1000)));
    let half = x_of(&hold.feed(&real, at(1000) + HANDOVER / 2));
    assert_eq!(start, 0.6, "no jump");
    assert!(
        (half - 0.3).abs() < 1e-9,
        "smoothstep is half way at half time: {half}"
    );
    assert_eq!(
        hold.next_change(at(1000) + HANDOVER / 2),
        Some(at(1000) + HANDOVER / 2 + EASE_STEP),
        "stepped again soon while easing"
    );
    let end = hold.feed(&real, at(1000) + HANDOVER);
    assert!(matches!(end, Cow::Borrowed(_)), "back on the real axes");
    assert_eq!(hold.next_change(at(2000)), None);
}

#[test]
fn holding_again_while_letting_go_holds_where_it_is_on_its_way() {
    let mut hold = Hold::default();
    hold.hold(&state(0.6, false), at(0));
    hold.let_go(at(1000), HANDOVER);
    let real = state(0.0, false);
    hold.hold(&real, at(1000) + HANDOVER / 2);
    assert!(hold.is_held());
    assert!((x_of(&hold.feed(&real, at(3000))) - 0.3).abs() < 1e-9);
}

#[test]
fn zones_and_offline_devices_are_not_held() {
    let zone = crate::profile::zone_input(0);
    let mut real = state(0.6, false);
    real.insert(zone, InputValue::Axis(0.9));
    let mut hold = Hold::default();
    hold.hold(&real, at(0));
    real.insert(zone, InputValue::Axis(-0.9));
    assert_eq!(
        hold.feed(&real, at(10))[&zone],
        InputValue::Axis(-0.9),
        "the evaluator works a zone out from the held axis, it isn't held itself"
    );
    // The device goes offline: its axis is absent, not held on.
    let gone = InputState::new();
    assert!(hold.feed(&gone, at(20)).is_empty());
}

#[test]
fn letting_go_with_nothing_held_does_nothing() {
    let mut hold = Hold::default();
    hold.let_go(at(0), HANDOVER);
    assert_eq!(hold.next_change(at(0)), None);
}

#[test]
fn holding_with_no_real_axis_is_still_held_and_a_device_back_reads_live() {
    // A buttons-only profile, or every device offline.
    let mut hold = Hold::default();
    let buttons = InputState::from([(trigger(), InputValue::Button(false))]);
    hold.hold(&buttons, at(0));
    assert!(hold.is_held(), "the orange line and the engine agree");
    // A device coming online while held: its axis reads live, not frozen at its first reading.
    assert_eq!(x_of(&hold.feed(&state(0.2, false), at(10))), 0.2);
    assert_eq!(x_of(&hold.feed(&state(0.7, false), at(20))), 0.7);
    hold.let_go(at(30), HANDOVER);
    assert!(!hold.is_held());
    hold.feed(&buttons, at(30 + HANDOVER.as_millis() as u64));
    assert!(matches!(hold.feed(&buttons, at(400)), Cow::Borrowed(_)));
}

/// A game's value reads as an axis, but Hold inputs leaves it live: the game's truth (EDGE_CASES E6).
/// Its states, buttons, too.
#[test]
fn a_game_value_stays_live_while_held() {
    let mut sc = crate::game::GameInputs::new("star-citizen");
    let hull = sc.value("hull");
    let gear = sc.state("gear", "deployed");
    let game = |h: f64, down: bool| {
        let mut s = state(0.0, false);
        s.insert(hull, InputValue::Axis(h));
        s.insert(gear, InputValue::Button(down));
        s
    };
    let mut hold = Hold::default();
    hold.hold(&game(0.8, false), at(0));
    let mut now = game(-0.5, true);
    now.insert(x(), InputValue::Axis(0.9));
    let fed = hold.feed(&now, at(500)).into_owned();
    assert_eq!(fed[&hull], InputValue::Axis(-0.5), "the hull live");
    assert_eq!(x_of(&fed), 0.0, "the stick's axis held");
    assert_eq!(fed[&gear], InputValue::Button(true), "a state live");
}
