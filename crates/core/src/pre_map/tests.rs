use std::time::Duration;

use super::*;
use crate::config::{parse_profile, write_profile};
use crate::input::InputRef;
use crate::macros::Macro;
use crate::profile::{Action, ModeId, Stack};

fn dev(n: u128) -> DeviceId {
    DeviceId(uuid::Uuid::from_u128(n))
}

fn layout(axes: usize, buttons: u16, hats: u8) -> Layout {
    Layout {
        axes: Axis::ALL[..axes].to_vec(),
        buttons,
        hats,
    }
}

/// `n` full-size vJoy devices (8 axes, 128 buttons, 4 hats).
fn vjoys(n: u8) -> BTreeMap<VJoyId, Layout> {
    (1..=n).map(|i| (VJoyId(i), layout(8, 128, 4))).collect()
}

fn stack(device: DeviceId, control: Control, out: Output) -> Stack {
    stack_in(ModeId::DEFAULT, device, control, out)
}

fn stack_in(mode: ModeId, device: DeviceId, control: Control, out: Output) -> Stack {
    let kind = match out {
        Output::VJoyAxis(target) => ActionKind::Axis {
            setup: Default::default(),
            target: target.into(),
        },
        Output::VJoyButton(target) => ActionKind::Button {
            setup: Default::default(),
            target,
        },
        Output::VJoyHat(target) => ActionKind::Hat { target },
    };
    Stack {
        input: InputRef { device, control },
        mode,
        actions: vec![Action::new(kind)],
        when: Default::default(),
    }
}

fn axis(v: u8, axis: Axis) -> Output {
    Output::VJoyAxis(VJoyAxis {
        device: VJoyId(v),
        axis,
    })
}

fn button(v: u8, button: u16) -> Output {
    Output::VJoyButton(VJoyButton {
        device: VJoyId(v),
        button,
    })
}

/// Every output of `device`'s stacks, in order.
fn outputs(p: &Profile, device: DeviceId) -> Vec<Output> {
    (p.stacks.iter())
        .filter(|s| s.input.device == device)
        .flat_map(|s| &s.actions)
        .filter_map(|a| output_of(&a.kind))
        .collect()
}

#[test]
fn a_device_is_new_with_nothing_mapped_and_sits_where_most_of_its_outputs_go() {
    let (stick, rudder, brakes) = (dev(1), dev(2), dev(3));
    let mut p = Profile::default();
    p.stacks
        .push(stack(stick, Control::Button(1), button(2, 1)));
    p.stacks
        .push(stack(stick, Control::Button(2), button(1, 2)));
    p.stacks
        .push(stack(stick, Control::Button(3), button(1, 3)));
    let devices = [
        (stick, layout(3, 10, 1)),
        (rudder, layout(3, 0, 0)),
        (brakes, layout(2, 0, 0)),
    ];
    p.device_list.push(ProfileDevice {
        id: brakes,
        optional: false,
        mapped_by_hand: true,
    });
    let l = lines(&p, &devices);
    assert_eq!(l[0].from, Some(VJoyId(1)), "two of three on vJoy 1");
    assert!(!l[0].new);
    assert!(l[1].new && l[1].from.is_none());
    assert!(!l[2].new && l[2].by_hand, "ignored: not new any more");
    assert!(wanted(&l));
    assert!(!wanted(&l[..1]));
}

#[test]
fn a_vjoy_device_made_smaller_under_its_mappings_is_over() {
    // Mapped on a full-size vJoy 1, which vJoyConf then cut to 4 axes and 2 buttons.
    let stick = dev(1);
    let mut p = Profile::default();
    for (i, a) in Axis::ALL.into_iter().enumerate() {
        p.stacks
            .push(stack(stick, Control::Axis(a), axis(1, Axis::ALL[i])));
    }
    for b in 1..=3 {
        p.stacks
            .push(stack(stick, Control::Button(b), button(1, b)));
    }
    let l = lines(&p, &[(stick, layout(8, 3, 0))]);
    let c = vec![Some(VJoyId(1))];
    let small: BTreeMap<VJoyId, Layout> = [(VJoyId(1), layout(4, 2, 4))].into();
    // 4 axes and 1 button past its size; nothing moves, so nothing is short.
    assert_eq!(over_count(&p, &small), [(VJoyId(1), 5)].into());
    let done = apply(&p, &l, &c, &small);
    assert!(done.short.is_empty());
    assert_eq!(done.over, [VJoyId(1)]);
    // Full size again: fits.
    assert!(over_count(&p, &vjoys(1)).is_empty());
    assert!(apply(&p, &l, &c, &vjoys(1)).over.is_empty());
}

#[test]
fn biggest_first_never_split_a_small_one_beside_a_bigger_one() {
    let (rudder, stick, throttle) = (dev(1), dev(2), dev(3));
    let p = Profile::default();
    // Added in this order: the rudder first, yet it lands beside the stick.
    let devices = [
        (rudder, layout(3, 0, 0)),
        (stick, layout(5, 30, 2)),
        (throttle, layout(8, 60, 4)),
    ];
    let l = lines(&p, &devices);
    let c = propose(&p, &l, &vjoys(2));
    assert_eq!(c, [Some(VJoyId(2)), Some(VJoyId(2)), Some(VJoyId(1))]);
    let done = apply(&p, &l, &c, &vjoys(2));
    assert!(done.short.is_empty(), "{:?}", done.short);
    assert_eq!(
        done.room[&VJoyId(2)].axes,
        (8, 8),
        "the rudder's X Y Z on F G H"
    );
    assert_eq!(done.room[&VJoyId(2)].buttons, (30, 128));
    // One vJoy device only: the throttle there, the others where there's the most room (red).
    let c = propose(&p, &l, &vjoys(1));
    assert_eq!(c, [Some(VJoyId(1)); 3]);
    let done = apply(&p, &l, &c, &vjoys(1));
    let short: Vec<Option<DeviceId>> = done.short.iter().map(|s| s.device).collect();
    assert_eq!(short, [Some(stick), Some(rudder)], "biggest first");
    // None at all: nowhere to go.
    assert_eq!(propose(&p, &l, &BTreeMap::new()), [None; 3]);
}

#[test]
fn do_it_maps_only_whats_free_and_ignore_is_remembered() {
    let (stick, rudder) = (dev(1), dev(2));
    let mut p = Profile::default();
    p.stacks
        .push(stack(stick, Control::Axis(Axis::X), axis(1, Axis::X)));
    let devices = [(stick, layout(2, 2, 0)), (rudder, layout(1, 1, 0))];
    let l = lines(&p, &devices);
    // The stick stays (its new inputs are mapped by hand: point 6); the rudder's X lands on Y, its button on 1.
    let done = apply(&p, &l, &[Some(VJoyId(1)), Some(VJoyId(1))], &vjoys(1));
    assert_eq!(outputs(&done.profile, stick), [axis(1, Axis::X)]);
    assert_eq!(
        outputs(&done.profile, rudder),
        [axis(1, Axis::Y), button(1, 1)]
    );
    assert!(done.moved.is_empty());
    // Ignore: nothing mapped, the mark kept through the file.
    let done = apply(&p, &l, &[Some(VJoyId(1)), None], &vjoys(1));
    assert!(outputs(&done.profile, rudder).is_empty());
    let back = parse_profile(&write_profile(&done.profile)).unwrap();
    let l = lines(&back, &devices);
    assert!(l[1].by_hand && !l[1].new);
    // Given a vJoy device next time: mapped, the mark gone.
    let done = apply(&back, &l, &[Some(VJoyId(1)), Some(VJoyId(1))], &vjoys(1));
    assert_eq!(outputs(&done.profile, rudder).len(), 2);
    assert!(!lines(&done.profile, &devices)[1].by_hand);
}

#[test]
fn a_swap_moves_everything_aimed_at_each_vjoy_device() {
    let (a, b) = (dev(1), dev(2));
    let mut p = Profile::default();
    p.stacks.push(stack(a, Control::Button(1), button(1, 1)));
    // A's button sent to B's vJoy device follows B.
    p.stacks.push(stack(a, Control::Button(2), button(2, 7)));
    p.stacks.push(stack(b, Control::Button(1), button(2, 1)));
    // A macro on a third device presses vJoy 1 button 9.
    p.stacks.push(crate::profile::Stack {
        when: Default::default(),
        mode: ModeId::DEFAULT,
        input: crate::input::InputRef {
            device: dev(9),
            control: Control::Button(1),
        },
        actions: vec![crate::profile::Action::new(ActionKind::Macro {
            steps: Macro::new(vec![crate::macros::Step::Tap {
                target: Target::VJoy(VJoyButton {
                    device: VJoyId(1),
                    button: 9,
                }),
                hold: Some(Duration::from_millis(50)),
            }]),
            repeat: None,
            preset: None,
            was_preset: None,
        })],
    });
    let devices = [(a, layout(0, 2, 0)), (b, layout(0, 1, 0))];
    let l = lines(&p, &devices);
    let done = apply(&p, &l, &[Some(VJoyId(2)), Some(VJoyId(1))], &vjoys(2));
    assert_eq!(outputs(&done.profile, a), [button(2, 1), button(1, 7)]);
    assert_eq!(outputs(&done.profile, b), [button(1, 1)]);
    assert_eq!(
        done.profile.macro_vjoy_buttons().collect::<Vec<_>>(),
        [VJoyButton {
            device: VJoyId(2),
            button: 9
        }]
    );
    assert_eq!(done.moved, [a, b]);
    // A clean swap: the game sees each one on the other's vJoy device, every number kept.
    assert_eq!(
        done.swaps,
        BTreeMap::from([(VJoyId(1), VJoyId(2)), (VJoyId(2), VJoyId(1))])
    );
}

#[test]
fn one_device_leaving_a_shared_vjoy_takes_only_its_own_outputs() {
    let (stick, rudder, other) = (dev(1), dev(2), dev(3));
    let mut p = Profile::default();
    p.stacks
        .push(stack(stick, Control::Axis(Axis::X), axis(1, Axis::X)));
    p.stacks
        .push(stack(rudder, Control::Axis(Axis::X), axis(1, Axis::Y)));
    // Another device's output aimed at vJoy 1 stays: we can't tell which device it meant.
    p.stacks
        .push(stack(other, Control::Button(1), button(1, 5)));
    p.stacks
        .push(stack(other, Control::Button(2), button(3, 1)));
    // vJoy 2 already has its Y and button 1 taken: the rudder's Y moves to the next free axis.
    p.stacks
        .push(stack(other, Control::Axis(Axis::Y), axis(2, Axis::Y)));
    let devices = [
        (stick, layout(1, 0, 0)),
        (rudder, layout(1, 0, 0)),
        (other, layout(1, 2, 0)),
    ];
    let l = lines(&p, &devices);
    assert_eq!(l[2].from, Some(VJoyId(1)), "a tie: the lowest");
    let c = [Some(VJoyId(1)), Some(VJoyId(2)), Some(VJoyId(1))];
    let done = apply(&p, &l, &c, &vjoys(3));
    assert_eq!(outputs(&done.profile, stick), [axis(1, Axis::X)]);
    assert_eq!(outputs(&done.profile, rudder), [axis(2, Axis::X)]);
    assert_eq!(
        outputs(&done.profile, other),
        [button(1, 5), button(3, 1), axis(2, Axis::Y)]
    );
    assert_eq!(done.moved, [rudder]);
}

#[test]
fn one_output_in_two_modes_lands_in_one_place_and_what_doesnt_fit_stays() {
    let (stick, pedals) = (dev(1), dev(2));
    let mut p = Profile::default();
    // The same vJoy X in two modes, moving onto a vJoy device whose X is taken: both on the same next axis.
    p.stacks
        .push(stack(stick, Control::Axis(Axis::X), axis(1, Axis::X)));
    p.stacks.push(stack_in(
        ModeId(1),
        stick,
        Control::Axis(Axis::X),
        axis(1, Axis::X),
    ));
    p.stacks
        .push(stack(stick, Control::Button(3), button(1, 3)));
    p.stacks
        .push(stack(pedals, Control::Axis(Axis::X), axis(2, Axis::X)));
    let devices = [(stick, layout(1, 3, 0)), (pedals, layout(1, 0, 0))];
    let l = lines(&p, &devices);
    let mut vjoy = vjoys(2);
    vjoy.insert(VJoyId(2), layout(2, 0, 0));
    let done = apply(&p, &l, &[Some(VJoyId(2)), Some(VJoyId(2))], &vjoy);
    assert_eq!(
        outputs(&done.profile, stick),
        [axis(2, Axis::Y), axis(2, Axis::Y), button(1, 3)],
        "no buttons on that vJoy device: button 3 stays"
    );
    assert_eq!(
        done.short,
        [Short {
            device: Some(stick),
            vjoy: VJoyId(2),
            axes: 0,
            buttons: 1,
            hats: 0,
        }]
    );
    assert_eq!(done.room[&VJoyId(2)].axes, (2, 2));
}

/// "axes 9/8": what doesn't fit counts once per output on the vJoy device it's for, not on the one it leaves.
#[test]
fn a_vjoy_device_too_full_counts_each_output_once() {
    let (stick, throttle, rudder, copilot) = (dev(1), dev(2), dev(3), dev(4));
    let mut p = Profile::default();
    for a in Axis::ALL {
        p.stacks.push(stack(throttle, Control::Axis(a), axis(2, a)));
    }
    // One axis, five mentions: two curves, a saturation, a trim and its own stack in another mode.
    let mut x = stack(stick, Control::Axis(Axis::X), axis(1, Axis::X));
    let to: AxisTarget = VJoyAxis {
        device: VJoyId(1),
        axis: Axis::X,
    }
    .into();
    x.actions.push(x.actions[0].clone());
    x.actions
        .push(Action::new(ActionKind::Saturation(Saturation::new(
            to.clone(),
        ))));
    x.actions.push(Action::new(ActionKind::Trim(Trim::new(to))));
    p.stacks.push(x);
    p.stacks.push(stack_in(
        ModeId(1),
        stick,
        Control::Axis(Axis::X),
        axis(1, Axis::X),
    ));
    let devices = [
        (stick, layout(1, 0, 0)),
        (throttle, layout(8, 0, 0)),
        (rudder, layout(8, 0, 0)),
    ];
    let l = lines(&p, &devices);
    let v = |n| Some(VJoyId(n));
    let axes = |done: &PreMapped, n: u8| done.room[&VJoyId(n)].axes;

    let done = apply(&p, &l, &[v(2), v(2), None], &vjoys(2));
    assert_eq!(done.short.len(), 1);
    assert_eq!((done.short[0].device, done.short[0].axes), (Some(stick), 1));
    assert_eq!((axes(&done, 1), axes(&done, 2)), ((0, 8), (9, 8)));
    // A new device too: what it lacks. And the place left on vJoy 1 is free for it.
    let done = apply(&p, &l, &[v(2), v(2), v(2)], &vjoys(2));
    assert_eq!((axes(&done, 1), axes(&done, 2)), ((0, 8), (17, 8)));
    let done = apply(&p, &l, &[v(2), v(2), v(1)], &vjoys(2));
    assert_eq!((axes(&done, 1), axes(&done, 2)), ((8, 8), (9, 8)));
    assert!(done.short.iter().all(|s| s.device == Some(stick)));

    // Two devices on that one axis, both leaving: both lines are red, the card still says one too many.
    p.stacks
        .push(stack(copilot, Control::Axis(Axis::X), axis(1, Axis::X)));
    let devices = [
        (stick, layout(1, 0, 0)),
        (throttle, layout(8, 0, 0)),
        (copilot, layout(1, 0, 0)),
    ];
    let l = lines(&p, &devices);
    let done = apply(&p, &l, &[v(2), v(2), v(2)], &vjoys(2));
    assert_eq!(done.short.len(), 2);
    assert_eq!((axes(&done, 1), axes(&done, 2)), ((0, 8), (9, 8)));
    // Only one of them leaves: the axis is still used where the other stays.
    let done = apply(&p, &l, &[v(2), v(2), v(1)], &vjoys(2));
    assert_eq!(done.short.len(), 1);
    assert_eq!((axes(&done, 1), axes(&done, 2)), ((1, 8), (9, 8)));
}

/// What leaves a vJoy device made smaller isn't over there any more, even when it doesn't fit where it goes.
#[test]
fn what_leaves_a_smaller_vjoy_device_is_not_over_there() {
    let (stick, throttle) = (dev(1), dev(2));
    let mut p = Profile::default();
    p.stacks
        .push(stack(stick, Control::Axis(Axis::X), axis(1, Axis::Rx)));
    for a in Axis::ALL {
        p.stacks.push(stack(throttle, Control::Axis(a), axis(2, a)));
    }
    let mut vjoy = vjoys(2);
    vjoy.insert(VJoyId(1), layout(3, 0, 0));
    let l = lines(&p, &[(stick, layout(1, 0, 0)), (throttle, layout(8, 0, 0))]);
    let v = |n| Some(VJoyId(n));
    // Staying: Rx on a vJoy device with X, Y and Z only. Over, its count isn't.
    let done = apply(&p, &l, &[v(1), v(2)], &vjoy);
    assert_eq!(done.over, [VJoyId(1)]);
    assert_eq!(done.room[&VJoyId(1)].axes, (1, 3));
    let done = apply(&p, &l, &[v(2), v(2)], &vjoy);
    assert!(done.over.is_empty());
    assert_eq!(done.room[&VJoyId(1)].axes, (0, 3));
    assert_eq!(done.room[&VJoyId(2)].axes, (9, 8));
}

#[test]
fn whats_missing_is_counted_in_full_size_vjoy_devices() {
    use crate::vjoy_setup::{HatKind, VJoySetup, parse_report};
    let setups = |report: &str| -> BTreeMap<VJoyId, VJoySetup> {
        parse_report(report).unwrap().into_iter().collect()
    };
    // A PC with three vJoy devices, no hats. Four new devices, one stick with a hat.
    let pc = setups(
        "vJoyConfig 1 -a X Y Z Rx Ry Rz Sl0 Sl1 -b 125\n\
         vJoyConfig 2 -a X Y Z Rx Ry Rz Sl0 Sl1 -b 126\n\
         vJoyConfig 3 -a X Y Z Rx Ry Rz Sl0 Sl1 -b 127",
    );
    let p = Profile::default();
    let devices = [
        (dev(1), layout(6, 35, 1)),
        (dev(2), layout(7, 55, 0)),
        (dev(3), layout(5, 30, 0)),
        (dev(4), layout(1, 1, 0)),
    ];
    let l = lines(&p, &devices);
    let n = needed(&p, &l, &pc, &BTreeSet::new());
    // The hat fits on no vJoy device there. vJoy 1 made full size helps nothing: the throttle takes it (biggest
    // first), its axes full. So only vJoy 2 grows, its 4 hats continuous, its buttons up to the most nobody else has
    // (128). Nothing added.
    assert_eq!(n.add.len(), 0);
    let grown: Vec<(u8, u16, u8)> = (n.grow.iter())
        .map(|(id, s)| (id.0, s.buttons, s.hats))
        .collect();
    assert_eq!(grown, [(2, 128, 4)]);
    let (id, setup) = &n.grow[0];
    assert_eq!(setup.hat_kind, HatKind::Continuous);
    assert!(n.too_big.is_empty());
    // With it, everything fits.
    let mut more = pc.clone();
    more.insert(*id, setup.clone());
    assert_eq!(needed(&p, &l, &more, &BTreeSet::new()), Needed::default());
    // A device bigger than any vJoy device: never split, said apart.
    let huge = [(dev(9), layout(2, 200, 0))];
    let n = needed(&p, &lines(&p, &huge), &pc, &BTreeSet::new());
    assert_eq!((n.add.len(), n.too_big), (0, vec![dev(9)]));
    // No vJoy at all: as many as it takes.
    assert_eq!(
        needed(&p, &l, &BTreeMap::new(), &BTreeSet::new()).add.len(),
        3
    );
}

#[test]
fn a_vjoy_device_left_alone_is_neither_grown_nor_used() {
    use crate::vjoy_setup::{VJoySetup, parse_report};
    // A real PC: vJoy 2.2.2.0's default device alone; four new Virpils.
    let pc: BTreeMap<VJoyId, VJoySetup> = parse_report(
        "vJoyConfig 1 -f -a X Y Z Rx Ry Rz Sl0 Sl1 Wheel Accelerator Brake Clutch Steering Aileron Rudder \
         Throttle -b 8",
    )
    .unwrap()
    .into_iter()
    .collect();
    let p = Profile::default();
    let devices = [
        (dev(1), layout(7, 55, 0)),
        (dev(2), layout(5, 30, 0)),
        (dev(3), layout(5, 30, 0)),
        (dev(4), layout(1, 1, 0)),
    ];
    let l = lines(&p, &devices);
    let ids = |list: &[(VJoyId, VJoySetup)]| list.iter().map(|(id, _)| id.0).collect::<Vec<_>>();
    // As it is: vJoy 1 made full size, two added.
    let n = needed(&p, &l, &pc, &BTreeSet::new());
    assert_eq!((ids(&n.grow), ids(&n.add)), (vec![1], vec![2, 3]));
    // Left alone: vJoy 1 untouched, three added.
    let alone = BTreeSet::from([VJoyId(1)]);
    let n = needed(&p, &l, &pc, &alone);
    assert_eq!((ids(&n.grow), ids(&n.add)), (vec![], vec![2, 3, 4]));
    // And nothing is proposed on it, even the rudder that would fit.
    let mut more = pc.clone();
    for (id, s) in &n.add {
        more.insert(*id, s.clone());
    }
    let layouts: BTreeMap<VJoyId, Layout> = more.iter().map(|(id, s)| (*id, s.layout())).collect();
    let choices = propose_avoiding(&p, &l, &layouts, &alone);
    assert!(choices.iter().all(|c| c.is_some_and(|v| v != VJoyId(1))));
}

#[test]
fn an_unplugged_device_moves_with_its_whole_vjoy_device_and_is_said() {
    let (stick, rudder, throttle) = (dev(1), dev(2), dev(3));
    let mut p = Profile::default();
    p.stacks
        .push(stack(stick, Control::Axis(Axis::X), axis(1, Axis::X)));
    // The rudder isn't plugged in: not in the list, yet of the profile, on vJoy 1 too.
    p.stacks
        .push(stack(rudder, Control::Axis(Axis::X), axis(1, Axis::Y)));
    p.stacks
        .push(stack(throttle, Control::Axis(Axis::X), axis(3, Axis::X)));
    let devices = [(stick, layout(1, 0, 0)), (throttle, layout(1, 0, 0))];
    let l = lines(&p, &devices);
    let done = apply(&p, &l, &[Some(VJoyId(2)), Some(VJoyId(3))], &vjoys(3));
    // The user will most likely look for the rudder on the vJoy device the other device moved to.
    assert_eq!(outputs(&done.profile, rudder), [axis(2, Axis::Y)]);
    assert_eq!(done.offline, [(rudder, VJoyId(1), VJoyId(2))]);
    assert_eq!(done.moved, [stick]);
    // Nothing moving: nothing said.
    let done = apply(&p, &l, &[Some(VJoyId(1)), Some(VJoyId(3))], &vjoys(3));
    assert!(done.offline.is_empty());
}

#[test]
fn a_vjoy_device_grows_only_when_that_makes_something_fit() {
    use crate::vjoy_setup::{VJoySetup, parse_report};
    // vJoy 1 has all 8 axes, used by the stick, and only 32 buttons; the new throttle needs axes.
    let pc: BTreeMap<VJoyId, VJoySetup> =
        parse_report("vJoyConfig 1 -a X Y Z Rx Ry Rz Sl0 Sl1 -b 32")
            .unwrap()
            .into_iter()
            .collect();
    let (stick, throttle) = (dev(1), dev(2));
    let mut p = Profile::default();
    for a in Axis::ALL {
        p.stacks.push(stack(stick, Control::Axis(a), axis(1, a)));
    }
    let devices = [(stick, layout(8, 0, 0)), (throttle, layout(3, 10, 0))];
    let l = lines(&p, &devices);
    // More buttons on vJoy 1 help nothing (its axes are full): it's left as it is, one vJoy device added.
    let n = needed(&p, &l, &pc, &BTreeSet::new());
    let ids = |list: &[(VJoyId, VJoySetup)]| list.iter().map(|(id, _)| id.0).collect::<Vec<_>>();
    assert_eq!((ids(&n.grow), ids(&n.add)), (vec![], vec![2]));
}

#[test]
fn only_a_closed_ring_with_nothing_else_landing_is_a_swap() {
    let (a, b, c, d) = (dev(1), dev(2), dev(3), dev(4));
    let mut p = Profile::default();
    p.stacks
        .push(stack(a, Control::Axis(Axis::X), axis(1, Axis::X)));
    p.stacks.push(stack(a, Control::Button(3), button(1, 3)));
    p.stacks
        .push(stack(b, Control::Axis(Axis::X), axis(2, Axis::Z)));
    p.stacks.push(stack(c, Control::Button(1), button(3, 5)));
    let devices = [
        (a, layout(1, 3, 0)),
        (b, layout(1, 0, 0)),
        (c, layout(0, 1, 0)),
        (d, layout(1, 0, 0)),
    ];
    let l = lines(&p, &devices);
    let v = |n| Some(VJoyId(n));
    let ring = |c: &[Option<VJoyId>]| apply(&p, &l, c, &vjoys(5)).swaps;

    // A ring of three: 1 → 2 → 3 → 1, every number kept.
    let done = apply(&p, &l, &[v(2), v(3), v(1), None], &vjoys(5));
    assert_eq!(done.swaps.len(), 3);
    assert_eq!(outputs(&done.profile, a), [axis(2, Axis::X), button(2, 3)]);
    assert_eq!(outputs(&done.profile, b), [axis(3, Axis::Z)]);
    assert_eq!(outputs(&done.profile, c), [button(1, 5)]);
    // Half picked (B still on 2): a plain move.
    assert!(ring(&[v(2), v(2), v(3), None]).is_empty());
    // A chain ending on a free vJoy device: plain moves.
    assert!(ring(&[v(2), v(4), v(3), None]).is_empty());
    // A new device landing beside a pair keeps the pair: it maps after, on what's free.
    let pair = ring(&[v(2), v(1), v(3), v(1)]);
    assert_eq!(
        pair,
        BTreeMap::from([(VJoyId(1), VJoyId(2)), (VJoyId(2), VJoyId(1))])
    );
}

#[test]
fn a_shared_vjoy_device_is_no_swap_when_only_one_leaves() {
    let (stick, rudder, throttle) = (dev(1), dev(2), dev(3));
    let mut p = Profile::default();
    p.stacks
        .push(stack(stick, Control::Axis(Axis::X), axis(1, Axis::X)));
    p.stacks
        .push(stack(rudder, Control::Axis(Axis::X), axis(1, Axis::Y)));
    p.stacks
        .push(stack(throttle, Control::Axis(Axis::X), axis(2, Axis::X)));
    let devices = [
        (stick, layout(1, 0, 0)),
        (rudder, layout(1, 0, 0)),
        (throttle, layout(1, 0, 0)),
    ];
    let l = lines(&p, &devices);
    let v = |n| Some(VJoyId(n));
    // The stick to 2, the throttle to 1, the rudder stays on 1: a clash renumbers, not a swap.
    assert!(
        apply(&p, &l, &[v(2), v(1), v(1)], &vjoys(2))
            .swaps
            .is_empty()
    );
    // Both of vJoy 1 to 2, the throttle to 1: a swap, the rudder's line too.
    let done = apply(&p, &l, &[v(2), v(2), v(1)], &vjoys(2));
    assert_eq!(done.swaps.len(), 2);
    assert_eq!(outputs(&done.profile, rudder), [axis(2, Axis::Y)]);
}

#[test]
fn an_unplugged_device_in_a_swap_goes_with_it() {
    let (stick, rudder, throttle) = (dev(1), dev(2), dev(3));
    let mut p = Profile::default();
    p.stacks
        .push(stack(stick, Control::Axis(Axis::X), axis(1, Axis::X)));
    p.stacks
        .push(stack(rudder, Control::Axis(Axis::X), axis(1, Axis::Y)));
    p.stacks
        .push(stack(throttle, Control::Axis(Axis::X), axis(2, Axis::X)));
    let devices = [(stick, layout(1, 0, 0)), (throttle, layout(1, 0, 0))];
    let l = lines(&p, &devices);
    let done = apply(&p, &l, &[Some(VJoyId(2)), Some(VJoyId(1))], &vjoys(2));
    assert_eq!(done.offline, [(rudder, VJoyId(1), VJoyId(2))]);
    assert!(done.swaps.contains_key(&VJoyId(1)));
    assert_eq!(outputs(&done.profile, rudder), [axis(2, Axis::Y)]);
}

#[test]
fn a_pair_is_no_swap_when_another_device_lands_or_a_number_changes() {
    let (a, b, c, d) = (dev(1), dev(2), dev(3), dev(4));
    let mut p = Profile::default();
    p.stacks.push(stack(a, Control::Button(1), button(1, 3)));
    p.stacks.push(stack(b, Control::Button(1), button(2, 1)));
    p.stacks.push(stack(c, Control::Button(1), button(3, 3)));
    p.stacks.push(stack(d, Control::Button(1), button(3, 4)));
    let devices = [
        (a, layout(0, 1, 0)),
        (b, layout(0, 1, 0)),
        (c, layout(0, 1, 0)),
        (d, layout(0, 1, 0)),
    ];
    let l = lines(&p, &devices);
    let v = |n| Some(VJoyId(n));
    // A mapped device leaving a shared vJoy 3 lands on 2 beside the pair: numbers can clash, no swap.
    let done = apply(&p, &l, &[v(2), v(1), v(2), v(3)], &vjoys(3));
    assert!(done.swaps.is_empty());
    // vJoy 2 has 2 buttons: A's button 3 lands as button 1, renumbered, no swap.
    let mut small = vjoys(3);
    small.insert(VJoyId(2), layout(8, 2, 4));
    let done = apply(&p, &l, &[v(2), v(1), v(3), v(3)], &small);
    assert_eq!(outputs(&done.profile, a), [button(2, 1)]);
    assert!(done.swaps.is_empty());
    // No room at all: short, no swap.
    small.insert(VJoyId(2), layout(8, 0, 4));
    let done = apply(&p, &l, &[v(2), v(1), v(3), v(3)], &small);
    assert!(!done.short.is_empty());
    assert!(done.swaps.is_empty());
    // The same, everything fitting: a swap.
    let done = apply(&p, &l, &[v(2), v(1), v(3), v(3)], &vjoys(3));
    assert_eq!(done.swaps.len(), 2);
}

#[test]
fn a_vjoy_device_gone_under_its_mappings_is_over_and_added_back() {
    // A real case: vJoy updated, vJoy 2 gone, the yoke still on it, the quadrant on vJoy 1.
    use crate::vjoy_setup::parse_report;
    let (yoke, quadrant) = (dev(1), dev(2));
    let mut p = Profile::default();
    for (i, a) in Axis::ALL[..3].iter().enumerate() {
        p.stacks
            .push(stack(yoke, Control::Axis(*a), axis(2, Axis::ALL[i])));
    }
    p.stacks.push(stack(yoke, Control::Button(1), button(2, 1)));
    p.stacks
        .push(stack(quadrant, Control::Button(1), button(1, 1)));
    let only_one = vjoys(1);
    // Everything on vJoy 2 is over: 3 axes and a button.
    assert_eq!(over_count(&p, &only_one), [(VJoyId(2), 4)].into());
    let l = lines(&p, &[(yoke, layout(3, 1, 0)), (quadrant, layout(0, 1, 0))]);
    let c = vec![Some(VJoyId(2)), Some(VJoyId(1))];
    let done = apply(&p, &l, &c, &only_one);
    assert_eq!(done.over, [VJoyId(2)]);
    // "Let SideStick do it" adds vJoy 2 back, not just the next number.
    let pc: BTreeMap<_, _> = parse_report("vJoyConfig 1 -a X Y Z Rx Ry Rz Sl0 Sl1 -b 128")
        .unwrap()
        .into_iter()
        .collect();
    let n = needed(&p, &l, &pc, &BTreeSet::new());
    assert_eq!(
        n.add.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        [VJoyId(2)]
    );
    assert!(n.grow.is_empty());
    // With it back, nothing to do.
    let mut back = pc.clone();
    back.insert(n.add[0].0, n.add[0].1.clone());
    assert_eq!(needed(&p, &l, &back, &BTreeSet::new()), Needed::default());
    // Picked on vJoy 1 instead: nothing over, its outputs follow it there.
    let moved = apply(&p, &l, &[Some(VJoyId(1)), Some(VJoyId(1))], &only_one);
    assert!(moved.over.is_empty());
    assert!(
        outputs(&moved.profile, yoke)
            .iter()
            .all(|o| output_device(o) == VJoyId(1))
    );
    // Gone under its own number: vJoy 3 with only vJoy 1 set up comes back as vJoy 3, not the next free 2.
    let mut on_3 = p.clone();
    for s in on_3.stacks.iter_mut().filter(|s| s.input.device == yoke) {
        for a in &mut s.actions {
            match &mut a.kind {
                ActionKind::Axis {
                    target: crate::profile::AxisTarget::VJoy(target),
                    ..
                } => target.device = VJoyId(3),
                ActionKind::Button { target, .. } => target.device = VJoyId(3),
                _ => {}
            }
        }
    }
    let l3 = lines(
        &on_3,
        &[(yoke, layout(3, 1, 0)), (quadrant, layout(0, 1, 0))],
    );
    let n = needed(&on_3, &l3, &pc, &BTreeSet::new());
    assert_eq!(
        n.add.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        [VJoyId(3)]
    );
}

fn output_device(o: &Output) -> VJoyId {
    match o {
        Output::VJoyAxis(a) => a.device,
        Output::VJoyButton(b) => b.device,
        Output::VJoyHat(h) => h.device,
    }
}
