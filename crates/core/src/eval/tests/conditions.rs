//! Conditions (milestone 2).

use super::*;

/// X goes to vJoy X linearly, and with a strong expo while button 1 is held (the conditional mapping
/// placed after the default one, C10).
fn precision_profile() -> Profile {
    let mut expo = Action::new(ActionKind::Axis {
        setup: AxisSetup {
            curve: Curve::expo(1.0).unwrap(),
            ..AxisSetup::default()
        },
        target: vaxis(1, Axis::X).into(),
    });
    expo.when = all(vec![held(1, 1)]);
    profile(vec![Stack {
        when: Default::default(),
        mode: Default::default(),
        input: input(1, Control::Axis(Axis::X)),
        actions: vec![
            Action::new(ActionKind::Axis {
                setup: AxisSetup::default(),
                target: vaxis(1, Axis::X).into(),
            }),
            expo,
        ],
    }])
}
#[test]
fn a_conditional_axis_mapping_takes_over_with_an_ease() {
    let p = precision_profile();
    let target = vaxis(1, Axis::X);
    let mut e = Evaluator::default();

    assert_eq!(
        e.step(&p, &state(&[x(0.5), b(1, false)]), ms(0)).axes[&target],
        0.5
    );
    // Button held: the expo (0.125 at 0.5) takes over, eased over HANDOVER.
    assert_eq!(
        e.step(&p, &state(&[x(0.5), b(1, true)]), ms(10)).axes[&target],
        0.5
    );
    let half = e.step(&p, &state(&[x(0.5), b(1, true)]), ms(85)).axes[&target];
    assert!((half - 0.3125).abs() < 1e-9, "{half}");
    assert_eq!(
        e.step(&p, &state(&[x(0.5), b(1, true)]), ms(160)).axes[&target],
        0.125
    );
    // Movement afterwards isn't eased.
    assert_eq!(
        e.step(&p, &state(&[x(1.0), b(1, true)]), ms(170)).axes[&target],
        1.0
    );
    // Released: back to linear, eased again, starting from where it was.
    let back = e.step(&p, &state(&[x(0.5), b(1, false)]), ms(180)).axes[&target];
    assert_eq!(back, 1.0);
    assert_eq!(
        e.step(&p, &state(&[x(0.5), b(1, false)]), ms(330)).axes[&target],
        0.5
    );
}

#[test]
fn nothing_driving_an_axis_eases_it_to_neutral() {
    // C9: only a conditional mapping; when it turns off, the output glides to center.
    let mut p = precision_profile();
    p.stacks[0].actions.remove(0);
    let target = vaxis(1, Axis::X);
    let mut e = Evaluator::default();
    assert_eq!(
        e.step(&p, &state(&[x(1.0), b(1, true)]), ms(0)).axes[&target],
        1.0
    );
    let start = e.step(&p, &state(&[x(1.0), b(1, false)]), ms(10)).axes[&target];
    assert_eq!(start, 1.0, "the ease starts where the output is");
    assert_eq!(
        e.step(&p, &state(&[x(1.0), b(1, false)]), ms(200)).axes[&target],
        0.0
    );

    // A one-sided axis rests at its low end.
    if let ActionKind::Axis { setup, .. } = &mut p.stacks[0].actions[0].kind {
        setup.range = AxisRange::OneSided;
    }
    let mut e = Evaluator::default();
    assert_eq!(
        e.step(&p, &state(&[b(1, false)]), ms(0)).axes[&target],
        -1.0
    );
}

#[test]
fn a_release_goes_to_the_action_that_got_the_press() {
    // C1: "while A (button 1) is held, B (button 2) → vJoy button 1".
    let mut stack = button_stack(1, 2, vbutton(1, 1));
    stack.actions[0].when = all(vec![held(1, 1)]);
    let p = profile(vec![stack]);
    let ab = |a, bb| state(&[b(1, a), b(2, bb)]);
    let out = vbutton(1, 1);
    let mut e = Evaluator::default();
    assert!(!e.step(&p, &ab(true, false), ms(0)).buttons[&out]);
    assert!(e.step(&p, &ab(true, true), ms(1)).buttons[&out]);
    // A released while B is still held: B keeps its press.
    assert!(e.step(&p, &ab(false, true), ms(2)).buttons[&out]);
    assert!(!e.step(&p, &ab(false, false), ms(3)).buttons[&out]);
    // B pressed without A, then A: the press went nowhere, it stays released.
    assert!(!e.step(&p, &ab(false, true), ms(4)).buttons[&out]);
    assert!(!e.step(&p, &ab(true, true), ms(5)).buttons[&out]);
}

#[test]
fn a_hat_keeps_the_action_that_got_it() {
    // C11: like a button, until the hat is back to center.
    let mut stack = Stack {
        when: Default::default(),
        mode: Default::default(),
        input: input(1, Control::Hat(1)),
        actions: vec![Action::new(ActionKind::Hat {
            target: VJoyHat {
                device: VJoyId(1),
                hat: 1,
            },
        })],
    };
    stack.actions[0].when = all(vec![held(1, 1)]);
    let p = profile(vec![stack]);
    let st = |a, hat| state(&[b(1, a), (input(1, Control::Hat(1)), InputValue::Hat(hat))]);
    let out = VJoyHat {
        device: VJoyId(1),
        hat: 1,
    };
    let mut e = Evaluator::default();
    let up = HatValue::Direction(0);
    let right = HatValue::Direction(9000);
    assert_eq!(e.step(&p, &st(true, up), ms(0)).hats[&out], up);
    assert_eq!(e.step(&p, &st(false, right), ms(1)).hats[&out], right);
    let centered = HatValue::Centered;
    assert_eq!(e.step(&p, &st(false, centered), ms(2)).hats[&out], centered);
    assert_eq!(e.step(&p, &st(false, up), ms(3)).hats[&out], centered);
}

#[test]
fn a_hat_direction_condition_reads_as_a_button() {
    // "Hat 1 ↑ held": button 1 → vJoy button 1 only while hat 1 points up; a diagonal counts for up too.
    use crate::condition::HatDirection;
    use crate::input::HatValue;
    let mut stack = button_stack(1, 1, vbutton(1, 1));
    stack.when = all(vec![Condition {
        input: crate::condition::Reads::Input(input(1, Control::Hat(1))),
        test: Test::Toward(HatDirection::Up),
        not: false,
    }]);
    let p = profile(vec![stack]);
    let mut e = Evaluator::default();
    let hat = |v| (input(1, Control::Hat(1)), InputValue::Hat(v));
    let mut check = |v, t| {
        e.step(&p, &state(&[hat(v), b(1, false)]), ms(t));
        e.step(&p, &state(&[hat(v), b(1, true)]), ms(t + 1)).buttons[&vbutton(1, 1)]
    };
    assert!(!check(HatValue::Centered, 0));
    assert!(check(HatValue::Direction(0), 10));
    assert!(
        check(HatValue::Direction(31500), 20),
        "up-left counts as up"
    );
    assert!(!check(HatValue::Direction(9000), 30), "right doesn't");
}

#[test]
fn a_false_stack_condition_wins_over_its_actions() {
    let mut stack = button_stack(1, 2, vbutton(1, 1));
    stack.when = all(vec![held(1, 1)]);
    stack.actions[0].when = all(vec![held(1, 3)]);
    let p = profile(vec![stack]);
    let st = |b1, b3| state(&[b(1, b1), b(2, true), b(3, b3)]);
    assert!(!evaluate(&p, &st(false, true)).buttons[&vbutton(1, 1)]);
    assert!(evaluate(&p, &st(true, true)).buttons[&vbutton(1, 1)]);
}

#[test]
fn any_not_and_offline_conditions() {
    let mut stack = button_stack(1, 2, vbutton(1, 1));
    let mut not_b3 = held(1, 3);
    not_b3.not = true;
    stack.actions[0].when = Conditions {
        any: true,
        list: vec![held(1, 1), not_b3, held(9, 1)],
        ..Default::default()
    };
    let p = profile(vec![stack]);
    let st = |b1, b3| state(&[b(1, b1), b(2, true), b(3, b3)]);
    // Device 9 was never there: its button reads released (C5); with ANY, the others still decide.
    assert!(
        evaluate(&p, &st(false, false)).buttons[&vbutton(1, 1)],
        "not b3"
    );
    assert!(evaluate(&p, &st(true, true)).buttons[&vbutton(1, 1)], "b1");
    assert!(!evaluate(&p, &st(false, true)).buttons[&vbutton(1, 1)]);

    // ALL with a condition on an offline device: the action doesn't run.
    let mut stack = button_stack(1, 2, vbutton(1, 1));
    stack.actions[0].when = all(vec![held(9, 1)]);
    let p = profile(vec![stack]);
    assert!(!evaluate(&p, &st(false, false)).buttons[&vbutton(1, 1)]);

    // Fire only while the safety (device 9, button 1) is NOT on. With the safety switch offline, it reads released,
    // then its `not`: firing is allowed (C5; RECIPES.md "A safety switch that fails safe" writes it
    // the positive way).
    let mut stack = button_stack(1, 2, vbutton(1, 1));
    let mut safety_off = held(9, 1);
    safety_off.not = true;
    stack.actions[0].when = all(vec![safety_off]);
    let p = profile(vec![stack]);
    assert!(evaluate(&p, &st(false, false)).buttons[&vbutton(1, 1)]);
}

#[test]
fn a_broken_condition_reads_as_off_then_its_not() {
    // C13: a zone gone; the condition keeps the name.
    let gone = || {
        crate::condition::Reads::Gone(crate::condition::Gone {
            id: crate::profile::ItemId(1),
            name: "Hard".into(),
        })
    };
    let mut stack = button_stack(1, 2, vbutton(1, 1));
    let mut broken = held(1, 1);
    broken.input = gone();
    stack.actions[0].when = all(vec![broken.clone()]);
    let mut not_broken = broken;
    not_broken.not = true;
    let mut other = button_stack(1, 2, vbutton(1, 2));
    other.actions[0].when = all(vec![not_broken]);
    let p = profile(vec![stack, other]);
    let out = evaluate(&p, &state(&[b(1, true), b(2, true)]));
    assert!(!out.buttons[&vbutton(1, 1)], "off");
    assert!(out.buttons[&vbutton(1, 2)], "its not holds");
}
