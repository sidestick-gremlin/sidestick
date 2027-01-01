use super::*;
use crate::config::{parse_profile, write_profile};
use crate::input::DeviceId;
use crate::keys::MouseButton;
use crate::profile::Switch;
use crate::travel::Travel;

const DEV: &str = "6f0c2b1e-3c55-4d7e-9a43-1a2b3c4d5e6f";
const OTHER: &str = "0b5b3a7e-1d2c-4e5f-8a9b-0c1d2e3f4a5b";

/// Default → Combat. The stick drives vJoy 2: button 1 → vJoy 2 button 1 (then a mode switch), X → vJoy 2 X
/// with a zone; another device drives vJoy 1.
fn profile() -> Profile {
    let text = format!(
        "format = 1\n[profile]\nname = \"t\"\n\n[[mode]]\nid = \"m1\"\nname = \"Combat\"\n\n\
         [[stack]]\nfrom = {{ device = \"{DEV}\", button = 1 }}\n\n\
         [[stack.action]]\nto = {{ vjoy = 2, button = 1 }}\n\n\
         [[stack.action]]\nswitch = {{ temporary = \"m1\" }}\n\n\
         [[stack]]\nfrom = {{ device = \"{DEV}\", axis = \"x\" }}\n\n\
         [[stack.action]]\nto = {{ vjoy = 2, axis = \"x\" }}\n\n\
         [[stack.action]]\nzone = {{ id = \"z2\", name = \"High\", in = [95, 100] }}\n\n\
         [[stack]]\nfrom = {{ zone = \"z2\" }}\n\n\
         [[stack.action]]\nto = {{ vjoy = 2, button = 9 }}\n\n\
         [[stack]]\nfrom = {{ device = \"{OTHER}\", button = 1 }}\n\n\
         [[stack.action]]\nto = {{ vjoy = 1, button = 1 }}\n"
    );
    parse_profile(&text).unwrap()
}

fn dev(p: &Profile) -> DeviceId {
    p.stacks[0].input.device
}

fn at(p: &Profile, mode: usize, control: Control) -> StackAt {
    StackAt {
        mode: ModeId(mode),
        input: InputRef {
            device: dev(p),
            control,
        },
        block: 0,
    }
}

fn kinds(p: &Profile, stack: usize) -> Vec<ActionKind> {
    p.stacks[stack]
        .actions
        .iter()
        .map(|a| a.kind.clone())
        .collect()
}

/// Every edit leaves a profile that writes and reads back the same (so it saves).
fn round_trip(p: &Profile) {
    let text = write_profile(p);
    assert_eq!(&parse_profile(&text).unwrap(), p, "{text}");
}

#[test]
fn a_new_button_takes_its_own_number_on_the_devices_vjoy_before_the_mode_switch() {
    let mut p = profile();
    let b1 = at(&p, 0, Control::Button(1));
    // Button 1: vJoy 2 button 1 is taken (by itself), so the lowest free one: 2.
    p.edit_stack(b1, StackEdit::Add(NewAction::VJoyButton))
        .unwrap();
    let k = kinds(&p, 0);
    assert_eq!(k.len(), 3);
    assert!(
        matches!(k[1], ActionKind::Button { target, .. } if target == VJoyButton { device: VJoyId(2), button: 2 })
    );
    assert!(
        matches!(k[2], ActionKind::Switch(_)),
        "the switch stays at the bottom"
    );
    round_trip(&p);
}

#[test]
fn an_input_without_a_stack_gets_one_and_its_own_number() {
    let mut p = profile();
    let b7 = at(&p, 0, Control::Button(7));
    p.edit_stack(b7, StackEdit::Add(NewAction::VJoyButton))
        .unwrap();
    let s = p.stacks.last().unwrap();
    assert_eq!(s.input, b7.input);
    assert!(
        matches!(s.actions[0].kind, ActionKind::Button { target, .. } if target == VJoyButton { device: VJoyId(2), button: 7 })
    );
    round_trip(&p);
}

/// The last entry removed, the stack dies: the input back to no stack in Default; in a child
/// mode, inheriting again. Removing an entry that isn't the last keeps the stack.
#[test]
fn removing_the_last_entry_removes_the_stack() {
    let mut p = profile();
    let before = p.clone();
    let b7 = at(&p, 0, Control::Button(7));
    p.edit_stack(b7, StackEdit::Add(NewAction::VJoyButton))
        .unwrap();
    p.edit_stack(b7, StackEdit::Remove(0)).unwrap();
    assert_eq!(p, before);
    // A child mode's copy, emptied: Combat inherits Default's again.
    let b1 = at(&p, 1, Control::Button(1));
    p.copy_inherited(b1.input, ModeId(1)).unwrap();
    p.edit_stack(b1, StackEdit::Remove(0)).unwrap();
    assert_eq!(p.stacks.iter().filter(|s| s.mode == ModeId(1)).count(), 1);
    p.edit_stack(b1, StackEdit::Remove(0)).unwrap();
    assert_eq!(p, before);
    assert_eq!(
        p.inherited_from(b1.input, ModeId(1)).map(|(m, _)| m),
        Some(ModeId::DEFAULT)
    );
    // "Remove output" taking the last entries too.
    let x = at(&p, 0, Control::Axis(crate::input::Axis::X));
    p.edit_stack(x, StackEdit::Remove(1)).unwrap();
    p.edit_stack(x, StackEdit::RemoveOutput(0)).unwrap();
    assert!(p.stacks.iter().all(|s| s.input != x.input));
    assert!(p.validate().is_empty());
    round_trip(&p);
}

/// An empty zone is a dead zone: its stack's last entry removed, the zone goes from the axis's stack, with its name; read
/// by a condition, it stays (a trigger, in use).
#[test]
fn an_empty_zone_dies_unless_a_condition_reads_it() {
    let mut p = profile();
    let high = StackAt {
        mode: ModeId::DEFAULT,
        input: crate::profile::zone_input(0),
        block: 0,
    };
    let mut read = p.clone();
    p.edit_stack(high, StackEdit::Remove(0)).unwrap();
    assert!(p.zones.is_empty());
    let x = at(&p, 0, Control::Axis(crate::input::Axis::X));
    let s = p.stacks.iter().find(|s| s.input == x.input).unwrap();
    assert_eq!(s.actions.len(), 1, "the axis output stays");
    assert!(p.validate().is_empty());
    round_trip(&p);
    // Read by a condition: the zone stays, with no stack.
    read.stacks[0].when.list.push(crate::condition::Condition {
        input: crate::condition::Reads::Input(crate::profile::zone_input(0)),
        test: crate::condition::Test::Held,
        not: false,
    });
    read.edit_stack(high, StackEdit::Remove(0)).unwrap();
    assert_eq!(read.zone_names(), ["High"]);
    assert!(
        read.stacks
            .iter()
            .all(|s| s.input != crate::profile::zone_input(0))
    );
    // A zone alone in its axis's stack: the stack dies with it.
    let mut alone = profile();
    let at_x = at(&alone, 0, Control::Axis(crate::input::Axis::X));
    alone.edit_stack(at_x, StackEdit::Remove(0)).unwrap();
    alone.edit_stack(high, StackEdit::Remove(0)).unwrap();
    assert!(alone.stacks.iter().all(|s| s.input != at_x.input));
    assert!(alone.zones.is_empty());
    round_trip(&alone);
}

#[test]
fn a_new_device_takes_a_vjoy_device_nobody_drives() {
    let mut p = profile();
    let third = InputRef {
        device: DeviceId(uuid::Uuid::from_u128(
            0x1111_2222_4333_8444_5555_5555_5555_5555,
        )),
        control: Control::Axis(Axis::Y),
    };
    let here = StackAt {
        mode: ModeId(0),
        input: third,
        block: 0,
    };
    p.edit_stack(here, StackEdit::Add(NewAction::AxisOutput))
        .unwrap();
    assert!(
        matches!(p.stacks.last().unwrap().actions[0].kind, ActionKind::Axis { ref target, .. } if target.vjoy() == Some(VJoyAxis { device: VJoyId(3), axis: Axis::Y }))
    );
}

/// The vJoy axis a "+ Add" of an axis output lands on.
fn added_axis(p: &mut Profile, input: InputRef) -> Option<VJoyAxis> {
    let here = StackAt {
        mode: ModeId(0),
        input,
        block: 0,
    };
    p.edit_stack(here, StackEdit::Add(NewAction::AxisOutput))
        .unwrap();
    round_trip(p);
    let s = &p.stacks[p.stack_index(here).unwrap()];
    s.actions.iter().rev().find_map(whole_or_part)
}

/// An axis made from a device's buttons, or merged from its axes, goes on that device's vJoy (a throttle's encoder never
/// gets a vJoy device of its own), its zone's button too.
#[test]
fn an_axis_from_buttons_and_a_merge_go_on_their_devices_vjoy() {
    let mut p = profile();
    let button = |n| at(&p, 0, Control::Button(n)).input;
    let spec = crate::stepped::SteppedSpec {
        name: "Zoom".into(),
        up: button(20),
        down: button(21),
        reset: None,
        clicks: 100,
    };
    p.create_stepped(spec).unwrap();
    let zoom = crate::stepped::stepped_input(0);
    // The stick drives vJoy 2 (X there taken), another device vJoy 1.
    assert_eq!(added_axis(&mut p, zoom), Some(axis_out(2, Axis::Y)));
    let here = StackAt {
        mode: ModeId(0),
        input: zoom,
        block: 0,
    };
    p.edit_stack(
        here,
        StackEdit::Add(NewAction::Zone(NewZoneAction::VJoyButton)),
    )
    .unwrap();
    let last = p.stacks.last().unwrap();
    assert!(zone_of(last.input).is_some());
    assert!(
        matches!(last.actions[0].kind, ActionKind::Button { target, .. } if target.device == VJoyId(2))
    );
    // A merge of two of its axes.
    let axis = |a| at(&p, 0, Control::Axis(a)).input;
    let spec = crate::merge_edit::MergeSpec {
        name: "Rudder".into(),
        from: [axis(Axis::Rx), axis(Axis::Ry)],
        how: crate::profile::MergeHow::Max,
    };
    p.create_merge(spec, None).unwrap();
    let merged = crate::profile::merge_input(0);
    assert_eq!(added_axis(&mut p, merged).unwrap().device, VJoyId(2));
}

/// The vJoy devices `set_up` on this PC, with the axes each has, and those left alone.
fn here(set_up: &[(u8, &[Axis])], left_alone: &[u8]) -> ThisPc {
    ThisPc {
        set_up: (set_up.iter())
            .map(|(d, axes)| (VJoyId(*d), axes.to_vec()))
            .collect(),
        left_alone: left_alone.iter().map(|d| VJoyId(*d)).collect(),
        rests: Default::default(),
    }
}

/// The same, every axis on each.
fn whole(set_up: &[u8], left_alone: &[u8]) -> ThisPc {
    let all: Vec<(u8, &[Axis])> = set_up.iter().map(|d| (*d, &Axis::ALL[..])).collect();
    here(&all, left_alone)
}

/// Nothing known of this PC's vJoy devices.
fn unknown() -> ThisPc {
    ThisPc::default()
}

/// Where a new axis output on `at` goes.
fn new_axis_goes(p: &Profile, at: StackAt, here: &ThisPc) -> VJoyAxis {
    let mut p = p.clone();
    p.edit_stack_here(at, StackEdit::Add(NewAction::AxisOutput), here)
        .unwrap();
    let s = p.stack_index(at).unwrap();
    p.stacks[s].actions.last().and_then(whole_or_part).unwrap()
}

/// Where the axis made from the stick's buttons 20 and 21 goes.
fn zoom_goes(p: &Profile, set_up: &[(u8, &[Axis])], left_alone: &[u8]) -> VJoyAxis {
    let at = StackAt {
        mode: ModeId(0),
        input: crate::stepped::stepped_input(0),
        block: 0,
    };
    new_axis_goes(p, at, &here(set_up, left_alone))
}

/// An input of a device the profile doesn't drive yet.
fn new_device(control: Control) -> StackAt {
    StackAt {
        mode: ModeId(0),
        input: InputRef {
            device: DeviceId(uuid::Uuid::from_u128(
                0x2222_1111_4333_8444_5555_5555_5555_5555,
            )),
            control,
        },
        block: 0,
    }
}

/// The vJoy device a new device's first button, cycle and axis go to (the profile drives vJoy 1 and 2).
fn first_goes(p: &Profile, here: &ThisPc) -> u8 {
    let device = |new| {
        let (mut p, at) = (p.clone(), new_device(Control::Button(5)));
        p.edit_stack_here(at, StackEdit::Add(new), here).unwrap();
        let s = p.stack_index(at).unwrap();
        match &p.stacks[s].actions[0].kind {
            ActionKind::Button { target, .. } => target.device,
            kind => match kind
                .step_lists()
                .flat_map(crate::macros::Macro::targets)
                .next()
            {
                Some(crate::macros::Target::VJoy(b)) => b.device,
                other => panic!("{other:?}"),
            },
        }
    };
    let axis = new_axis_goes(p, new_device(Control::Axis(Axis::X)), here).device;
    assert_eq!(device(NewAction::VJoyButton), axis, "a button as an axis");
    assert_eq!(device(NewAction::Cycle), axis, "a cycle as an axis");
    axis.0
}

/// A device new to the profile gets a vJoy device of its own: one that's here first, never one left alone.
#[test]
fn a_new_device_gets_a_vjoy_that_is_here_and_not_left_alone() {
    let p = profile();
    assert_eq!(first_goes(&p, &whole(&[1, 2, 3, 5], &[])), 3);
    assert_eq!(first_goes(&p, &whole(&[1, 2, 3, 5], &[3])), 5);
    // Not vJoy 3, which isn't here.
    assert_eq!(first_goes(&p, &whole(&[1, 2, 5], &[])), 5);
    // None of those here is free: a new one, never a number left alone.
    assert_eq!(first_goes(&p, &whole(&[1, 2], &[])), 3);
    assert_eq!(first_goes(&p, &whole(&[1, 2], &[3])), 4);
    assert_eq!(first_goes(&p, &whole(&[1, 2, 5], &[3, 5])), 4);
    // Nothing known of this PC but those left alone.
    assert_eq!(first_goes(&p, &unknown()), 3);
    assert_eq!(first_goes(&p, &whole(&[], &[3])), 4);
}

/// Picked by hand on one left alone, a device goes on there: its own.
#[test]
fn a_device_already_on_a_vjoy_left_alone_stays_there() {
    let p = profile();
    let here = whole(&[1, 2, 3], &[2]);
    let y = at(&p, 0, Control::Axis(Axis::Y));
    assert_eq!(new_axis_goes(&p, y, &here), axis_out(2, Axis::Y));
    assert_eq!(p.pick_vjoy(y.input, &here), VJoyId(2));
}

/// The order: the vJoy devices its device drives already, then a free axis on another one that exists,
/// then a new vJoy device; a taken axis only when all are full.
#[test]
fn a_new_axis_goes_on_its_devices_vjoys_then_another_then_a_new_one() {
    const ALL: &[Axis] = &Axis::ALL;
    let mut p = profile();
    let button = |n| at(&p, 0, Control::Button(n)).input;
    let spec = crate::stepped::SteppedSpec {
        name: "Zoom".into(),
        up: button(20),
        down: button(21),
        reset: None,
        clicks: 100,
    };
    p.create_stepped(spec).unwrap();
    let fill = |p: &mut Profile, control: Control, device: u8| {
        let input = at(p, 0, control).input;
        let mut stack = Stack {
            input,
            mode: ModeId(0),
            actions: vec![],
            when: Default::default(),
        };
        for axis in Axis::ALL {
            stack.actions.push(Action::new(ActionKind::Axis {
                setup: AxisSetup::default(),
                target: axis_out(device, axis).into(),
            }));
        }
        p.stacks.push(stack);
    };
    let three: &[(u8, &[Axis])] = &[(1, ALL), (2, ALL), (3, ALL)];
    // The stick drives vJoy 2 the most, one button on vJoy 3; another device drives vJoy 1.
    let b7 = at(&p, 0, Control::Button(7)).input;
    let mut more = p.stacks[0].clone();
    more.input = b7;
    more.actions.truncate(1);
    if let ActionKind::Button { target, .. } = &mut more.actions[0].kind {
        target.device = VJoyId(3);
    }
    p.stacks.push(more);
    assert_eq!(zoom_goes(&p, three, &[]), axis_out(2, Axis::Y));
    // An axis that vJoy device doesn't have isn't offered.
    let few: &[(u8, &[Axis])] = &[(1, ALL), (2, &[Axis::X, Axis::Rz]), (3, ALL)];
    assert_eq!(zoom_goes(&p, few, &[]), axis_out(2, Axis::Rz));
    // vJoy 2 full: the stick's other one, before vJoy 1.
    fill(&mut p, Control::Axis(Axis::Y), 2);
    assert_eq!(zoom_goes(&p, three, &[]), axis_out(3, Axis::X));
    // Both full: another one that exists, driven already or not, not one left alone.
    fill(&mut p, Control::Axis(Axis::Z), 3);
    let five: &[(u8, &[Axis])] = &[(1, ALL), (2, ALL), (3, ALL), (5, ALL)];
    assert_eq!(zoom_goes(&p, five, &[]), axis_out(1, Axis::X));
    assert_eq!(zoom_goes(&p, five, &[1]), axis_out(5, Axis::X));
    // All those that exist full: a new one, not a number left alone.
    fill(&mut p, Control::Axis(Axis::Rx), 1);
    assert_eq!(zoom_goes(&p, three, &[]), axis_out(4, Axis::X));
    assert_eq!(zoom_goes(&p, three, &[4]), axis_out(5, Axis::X));
    // Every one full: it shares.
    for device in 4..=16 {
        fill(&mut p, Control::Axis(Axis::Ry), device);
    }
    assert_eq!(zoom_goes(&p, three, &[]), axis_out(2, Axis::X));
}

/// Its device drives no vJoy yet (a Loupedeck that only sends keys): an existing one all the same, not a new one.
#[test]
fn an_axis_from_a_device_with_no_vjoy_goes_on_an_existing_one() {
    let mut p = profile();
    let deck = |n| InputRef {
        device: DeviceId(uuid::Uuid::from_u128(
            0x1111_2222_4333_8444_5555_5555_5555_5555,
        )),
        control: Control::Button(n),
    };
    let spec = crate::stepped::SteppedSpec {
        name: "Zoom".into(),
        up: deck(1),
        down: deck(2),
        reset: None,
        clicks: 100,
    };
    p.create_stepped(spec).unwrap();
    let all: &[Axis] = &Axis::ALL;
    assert_eq!(
        zoom_goes(&p, &[(1, all), (2, all)], &[]),
        axis_out(1, Axis::X)
    );
}

#[test]
fn an_inherited_stack_is_not_edited_here() {
    let mut p = profile();
    let before = p.clone();
    let in_combat = at(&p, 1, Control::Button(1));
    assert_eq!(
        p.edit_stack(in_combat, StackEdit::Add(NewAction::VJoyButton)),
        Err(StackEditError::Inherited)
    );
    assert_eq!(
        p.edit_stack(in_combat, StackEdit::Remove(0)),
        Err(StackEditError::NoSuchStack)
    );
    assert_eq!(p, before);
}

#[test]
fn what_doesnt_fit_is_refused() {
    let mut p = profile();
    let before = p.clone();
    let b1 = at(&p, 0, Control::Button(1));
    let x = at(&p, 0, Control::Axis(Axis::X));
    assert_eq!(
        p.edit_stack(b1, StackEdit::Add(NewAction::AxisOutput)),
        Err(StackEditError::DoesNotFit)
    );
    assert_eq!(
        p.edit_stack(x, StackEdit::Add(NewAction::VJoyButton)),
        Err(StackEditError::DoesNotFit)
    );
    assert_eq!(
        p.edit_stack(
            b1,
            StackEdit::Add(NewAction::Zone(NewZoneAction::VJoyButton))
        ),
        Err(StackEditError::DoesNotFit)
    );
    assert_eq!(p, before);
}

#[test]
fn a_new_zone_lands_with_its_range_name_and_stack() {
    let mut p = profile();
    let x = at(&p, 0, Control::Axis(Axis::X));
    p.edit_stack(
        x,
        StackEdit::Add(NewAction::Zone(NewZoneAction::VJoyButton)),
    )
    .unwrap();
    assert_eq!(p.zone_names(), ["High", "1"]);
    // X is centered (nothing says one-sided): shown 80-100 %, the last 10 % of the travel.
    assert!(matches!(
        p.stacks[1].actions[2].kind,
        ActionKind::Zone(Zone {
            zone: 1,
            low: Travel(90.0),
            high: Travel(100.0),
            one_sided: false,
            number: None
        })
    ));
    let s = &p.stacks[2];
    assert_eq!(s.input, zone_input(1));
    // The stick's vJoy (2), the lowest free button (1 and 9 are taken).
    assert!(
        matches!(s.actions[0].kind, ActionKind::Button { target, .. } if target == VJoyButton { device: VJoyId(2), button: 2 })
    );
    round_trip(&p);
}

#[test]
fn a_zone_on_a_one_sided_axis_takes_the_top_ten_percent() {
    let mut p = profile();
    let ActionKind::Axis { setup, .. } = &mut p.stacks[1].actions[0].kind else {
        panic!()
    };
    setup.range = AxisRange::OneSided;
    let x = at(&p, 0, Control::Axis(Axis::X));
    p.edit_stack(
        x,
        StackEdit::Add(NewAction::Zone(NewZoneAction::VJoyButton)),
    )
    .unwrap();
    assert!(matches!(
        p.stacks[1].actions[2].kind,
        ActionKind::Zone(Zone {
            low: Travel(90.0),
            high: Travel(100.0),
            one_sided: true,
            ..
        })
    ));
    // Resting at the high stop (inverted): its top 10 % is near the low stop.
    let ActionKind::Axis { setup, .. } = &mut p.stacks[1].actions[0].kind else {
        panic!()
    };
    setup.invert = true;
    p.edit_stack(
        x,
        StackEdit::Add(NewAction::Zone(NewZoneAction::VJoyButton)),
    )
    .unwrap();
    assert!(matches!(
        p.stacks[1].actions[3].kind,
        ActionKind::Zone(Zone {
            low: Travel(0.0),
            high: Travel(10.0),
            ..
        })
    ));
}

#[test]
fn removing_a_zone_takes_its_stack_and_name_and_renumbers() {
    let mut p = profile();
    let x = at(&p, 0, Control::Axis(Axis::X));
    p.edit_stack(
        x,
        StackEdit::Add(NewAction::Zone(NewZoneAction::VJoyButton)),
    )
    .unwrap();
    // "High" (zone 0) goes; "1" becomes zone 0, its stack too.
    p.edit_stack(x, StackEdit::Remove(1)).unwrap();
    assert_eq!(p.zone_names(), ["1"]);
    assert!(matches!(
        p.stacks[1].actions[1].kind,
        ActionKind::Zone(Zone { zone: 0, .. })
    ));
    assert!(
        p.stacks
            .iter()
            .filter(|s| zone_of(s.input).is_some())
            .count()
            == 1
    );
    assert_eq!(p.stacks[2].input, zone_input(0));
    round_trip(&p);
}

#[test]
fn a_zone_read_by_a_condition_goes_whole_with_its_definition() {
    let mut p = profile();
    let read = crate::condition::Condition {
        input: crate::condition::Reads::Input(zone_input(0)),
        test: crate::condition::Test::Held,
        not: false,
    };
    p.stacks[0].actions[0].when.list.push(read);
    let x = at(&p, 0, Control::Axis(Axis::X));
    // C13: the zone action removed, the zone goes whole, its stack too; the condition keeps
    // the name, broken, and reads it again once a zone has that name.
    let id = p.zones[0].id;
    p.edit_stack(x, StackEdit::Remove(1)).unwrap();
    assert!(p.zones.is_empty());
    assert!(p.stacks.iter().all(|s| s.input != zone_input(0)));
    let broken = crate::condition::Reads::Gone(crate::condition::Gone {
        id,
        name: "High".into(),
    });
    assert_eq!(p.stacks[0].actions[0].when.list[0].input, broken);
    assert!(p.validate().is_empty());
    round_trip(&p);
}

#[test]
fn another_action_joins_its_output_group() {
    let mut p = profile();
    let x = at(&p, 0, Control::Axis(Axis::X));
    p.edit_stack(x, StackEdit::Add(NewAction::Another(0)))
        .unwrap();
    let k = kinds(&p, 1);
    assert!(
        matches!(&k[1], ActionKind::Axis { target, .. } if target.vjoy().unwrap().axis == Axis::X)
    );
    assert!(matches!(k[2], ActionKind::Zone(_)));
}

#[test]
fn moves_stay_within_an_output() {
    let mut p = profile();
    let x = at(&p, 0, Control::Axis(Axis::X));
    p.edit_stack(x, StackEdit::Add(NewAction::Another(0)))
        .unwrap();
    p.edit_stack(x, StackEdit::Enable(1, false)).unwrap();
    p.edit_stack(x, StackEdit::Move { from: 1, to: 0 }).unwrap();
    assert!(!p.stacks[1].actions[0].enabled, "the disabled one moved up");
    assert_eq!(
        p.edit_stack(x, StackEdit::Move { from: 0, to: 2 }),
        Err(StackEditError::OtherOutput)
    );
    round_trip(&p);
}

#[test]
fn zone_ranges_are_inside_the_travel() {
    let mut p = profile();
    let x = at(&p, 0, Control::Axis(Axis::X));
    let range = |low, high| StackEdit::ZoneRange {
        action: 1,
        low: Travel(low),
        high: Travel(high),
    };
    // In device space, as the GUI converted it (a centered -40 … 61 % shown).
    p.edit_stack(x, range(30.0, 80.5)).unwrap();
    assert!(matches!(
        p.stacks[1].actions[1].kind,
        ActionKind::Zone(Zone {
            low: Travel(30.0),
            high: Travel(80.5),
            ..
        })
    ));
    for bad in [
        range(50.0, 50.0),
        range(-1.0, 10.0),
        range(10.0, 5.0),
        range(90.0, 101.0),
    ] {
        assert_eq!(p.edit_stack(x, bad), Err(StackEditError::BadRange));
    }
    assert_eq!(
        p.edit_stack(
            x,
            StackEdit::ZoneRange {
                action: 0,
                low: Travel(0.0),
                high: Travel(1.0)
            }
        ),
        Err(StackEditError::NotAZone)
    );
}

#[test]
fn replace_checks_the_fit_and_unknown_actions_are_refused() {
    let mut p = profile();
    let b1 = at(&p, 0, Control::Button(1));
    let mut a = p.stacks[0].actions[0].clone();
    a.enabled = false;
    p.edit_stack(b1, StackEdit::Replace(0, Box::new(a)))
        .unwrap();
    assert!(!p.stacks[0].actions[0].enabled);
    let axis = p.stacks[1].actions[0].clone();
    assert_eq!(
        p.edit_stack(b1, StackEdit::Replace(0, Box::new(axis))),
        Err(StackEditError::DoesNotFit)
    );
    assert_eq!(
        p.edit_stack(b1, StackEdit::Remove(9)),
        Err(StackEditError::NoSuchAction)
    );
}

#[test]
fn a_zone_is_renamed_to_a_name_of_its_own() {
    let mut p = profile();
    let x = at(&p, 0, Control::Axis(Axis::X));
    p.edit_stack(
        x,
        StackEdit::Add(NewAction::Zone(NewZoneAction::VJoyButton)),
    )
    .unwrap();
    let name = |n: &str| StackEdit::ZoneName {
        action: 2,
        name: n.into(),
    };
    p.edit_stack(x, name("  Afterburner ")).unwrap();
    assert_eq!(p.zone_names(), ["High", "Afterburner"]);
    // Another zone's name, case aside too: the next load would read "high" and "High" as one zone.
    for bad in ["High", "high", " HIGH ", "", "   "] {
        assert_eq!(p.edit_stack(x, name(bad)), Err(StackEditError::BadName));
    }
    // Its own name again is fine, in another case too.
    p.edit_stack(x, name("Afterburner")).unwrap();
    p.edit_stack(x, name("afterburner")).unwrap();
    assert_eq!(p.zone_names(), ["High", "afterburner"]);
    round_trip(&p);
}

#[test]
fn keys_mouse_and_switches_start_harmless() {
    let mut p = profile();
    let b3 = at(&p, 0, Control::Button(3));
    for new in [NewAction::Key, NewAction::Mouse, NewAction::Switch] {
        p.edit_stack(b3, StackEdit::Add(new)).unwrap();
    }
    // An earlier switch stays the last line: what's added later goes above it.
    p.edit_stack(b3, StackEdit::Add(NewAction::VJoyButton))
        .unwrap();
    let k = kinds(&p, p.stacks.len() - 1);
    assert!(matches!(&k[0], ActionKind::Key { keys, .. } if keys.to_string() == "F13"));
    assert!(matches!(
        k[1],
        ActionKind::Mouse {
            button: MouseButton::Middle,
            ..
        }
    ));
    assert!(matches!(k[2], ActionKind::Button { .. }));
    // Default's first child: Combat.
    assert!(matches!(
        k[3],
        ActionKind::Switch(Switch::Temporary(ModeId(1)))
    ));
    // Under a mode with no child: back to the parent.
    let in_combat = StackAt {
        mode: ModeId(1),
        ..at(&p, 0, Control::Button(4))
    };
    p.edit_stack(in_combat, StackEdit::Add(NewAction::Switch))
        .unwrap();
    assert!(matches!(
        p.stacks.last().unwrap().actions[0].kind,
        ActionKind::Switch(Switch::Parent)
    ));
    // Not on an axis.
    let x = at(&p, 0, Control::Axis(Axis::X));
    assert_eq!(
        p.edit_stack(x, StackEdit::Add(NewAction::Key)),
        Err(StackEditError::DoesNotFit)
    );
    round_trip(&p);
}

#[test]
fn a_default_style_shapes_a_new_action_and_reads_back() {
    let mut p = profile();
    let b3 = at(&p, 0, Control::Button(3));
    let toggle = NewStyle {
        how: StyleHow::Toggle,
        inverted: true,
        presses: Presses::Long,
    };
    p.edit_stack(b3, StackEdit::AddStyled(NewAction::Key, toggle))
        .unwrap();
    let a = &p.stacks.last().unwrap().actions[0];
    assert!(matches!(a.kind, ActionKind::Key { setup, .. } if setup.toggle && setup.invert));
    assert_eq!(NewStyle::of(a), Some(toggle));
    // A switch keeps the mode picked for it; "for good" from the style.
    let hard = NewStyle {
        how: StyleHow::Hard,
        inverted: false,
        presses: Presses::Any,
    };
    p.edit_stack(b3, StackEdit::AddStyled(NewAction::Switch, hard))
        .unwrap();
    let s = p.stacks.last().unwrap().actions.last().unwrap();
    assert!(matches!(
        s.kind,
        ActionKind::Switch(Switch::Hard(ModeId(1)))
    ));
    assert_eq!(NewStyle::of(s), Some(hard));
    round_trip(&p);
}

#[test]
fn a_short_press_default_never_makes_a_pulse() {
    let mut p = profile();
    let b3 = at(&p, 0, Control::Button(3));
    let style = NewStyle {
        how: StyleHow::ClickPress,
        inverted: false,
        presses: Presses::Short,
    };
    p.edit_stack(b3, StackEdit::AddStyled(NewAction::Mouse, style))
        .unwrap();
    let a = &p.stacks.last().unwrap().actions[0];
    assert!(matches!(a.kind, ActionKind::Mouse { setup, .. } if setup.pulse.is_none()));
    // It still writes and reads back: the profile's rule holds.
    round_trip(&p);
}

/// The axis action of X, with its range and invert changed, as the axis editor sends it.
fn x_read_as(p: &Profile, range: AxisRange, invert: bool) -> StackEdit {
    let mut a = p.stacks[1].actions[0].clone();
    let ActionKind::Axis { setup, .. } = &mut a.kind else {
        panic!()
    };
    setup.range = range;
    setup.invert = invert;
    StackEdit::Replace(0, Box::new(a))
}
fn zone_range(p: &Profile) -> (Travel, Travel) {
    match p.stacks[1].actions[1].kind {
        ActionKind::Zone(z) => (z.low, z.high),
        ref other => panic!("{other:?}"),
    }
}

#[test]
fn nothing_moves_when_the_axis_changes_reading() {
    // Z10, settled by device space (Z2): X's zone is the last 5 % of the travel, and stays it, whatever X reads;
    // only how it's shown changes.
    let mut p = profile();
    let dev = dev(&p);
    let x_axis = InputRef {
        device: dev,
        control: Control::Axis(Axis::X),
    };
    let before = zone_range(&p);
    let x = at(&p, 0, Control::Axis(Axis::X));
    for (range, invert, shown) in [
        (AxisRange::OneSided, false, (95.0, 100.0)),
        (AxisRange::OneSided, true, (0.0, 5.0)),
        (AxisRange::Centered, false, (90.0, 100.0)),
    ] {
        p.edit_stack(x, x_read_as(&p, range, invert)).unwrap();
        assert_eq!(zone_range(&p), before);
        let reading = p.reading(x_axis);
        assert_eq!(
            crate::travel::shown_range(zone_range(&p), reading),
            shown,
            "{range:?} {invert}"
        );
        round_trip(&p);
    }
}

#[test]
fn a_zones_own_one_sided_only_counts_without_axis_actions() {
    // A zone made while X was one-sided keeps its flag; once X's action is centered, X reads centered.
    let mut p = profile();
    let x = at(&p, 0, Control::Axis(Axis::X));
    let ActionKind::Zone(z) = &mut p.stacks[1].actions[1].kind else {
        panic!()
    };
    z.one_sided = true;
    assert_eq!(p.reading(x.input), None);
    // With no axis action left, the zone's own flag says how the axis reads.
    p.edit_stack(x, StackEdit::Remove(0)).unwrap();
    assert_eq!(p.reading(x.input), Some(false));
}

/// The output line's menu: every action on that output moves, the others stay.
#[test]
fn an_axis_output_moves_with_every_action_on_it() {
    let mut p = profile();
    let x = at(&p, 0, Control::Axis(Axis::X));
    // A second curve on vJoy 2 X, and one on Y.
    p.edit_stack(x, StackEdit::Add(NewAction::Another(0)))
        .unwrap();
    p.edit_stack(x, StackEdit::Add(NewAction::AxisOutput))
        .unwrap();
    let targets = |p: &Profile| -> Vec<VJoyAxis> {
        p.stacks[1]
            .actions
            .iter()
            .filter_map(|a| match &a.kind {
                ActionKind::Axis { target, .. } => target.vjoy(),
                _ => None,
            })
            .collect()
    };
    let before = targets(&p);
    assert_eq!(before[0], before[1]);
    let to = VJoyAxis {
        device: VJoyId(3),
        axis: Axis::Rz,
    };
    p.edit_stack(x, StackEdit::AxisOutput { action: 0, to })
        .unwrap();
    let after = targets(&p);
    assert_eq!((after[0], after[1]), (to, to));
    assert_eq!(after[2], before[2], "another output stays");
    round_trip(&p);
    // Not on a zone.
    assert_eq!(
        p.edit_stack(x, StackEdit::AxisOutput { action: 2, to }),
        Err(StackEditError::DoesNotFit)
    );
}

/// "Split" (T7) of an axis with no output: two parts on two free vJoy axes, each resting at the split point.
#[test]
fn a_split_makes_two_parts_resting_at_the_split_point() {
    let mut p = profile();
    let y = at(&p, 0, Control::Axis(Axis::Y));
    let t = Travel;
    let start = p.split_start(y, &unknown());
    assert_eq!(start.takes, None);
    let to = start.to;
    assert_ne!(to[0], to[1], "two free outputs");
    let split = StackEdit::Split {
        low: (t(12.0), t(45.0)),
        high: (t(49.0), t(90.0)),
        to,
    };
    p.edit_stack(y, split.clone()).unwrap();
    let s = p.stacks.iter().find(|s| s.input == y.input).unwrap();
    type Part = (Option<(Travel, Travel)>, bool, VJoyAxis);
    let parts: Vec<Part> = s
        .actions
        .iter()
        .map(|a| match a.kind {
            ActionKind::Axis {
                ref setup,
                ref target,
            } => (a.part, setup.invert, target.vjoy().unwrap()),
            _ => panic!(),
        })
        .collect();
    assert_eq!(parts.len(), 2);
    assert_eq!((parts[0].0, parts[0].1), (Some((t(12.0), t(45.0))), true));
    assert_eq!((parts[1].0, parts[1].1), (Some((t(49.0), t(90.0))), false));
    assert_eq!([parts[0].2, parts[1].2], to);
    round_trip(&p);
    // The low part rests at 45 and the high part at 49: both at rest when the axis sits between them.
    let out = crate::eval::evaluate(
        &p,
        &[(y.input, crate::input::InputValue::Axis(2.0 * 0.47 - 1.0))]
            .into_iter()
            .collect(),
    );
    assert_eq!(out.axes[&parts[0].2], -1.0);
    assert_eq!(out.axes[&parts[1].2], -1.0);
    // Parts overlapping, upside down or outside the travel: refused.
    for (low, high) in [
        ((40.0, 60.0), (50.0, 90.0)),
        ((45.0, 12.0), (49.0, 90.0)),
        ((0.0, 50.0), (50.0, 101.0)),
    ] {
        let bad = StackEdit::Split {
            low: (t(low.0), t(low.1)),
            high: (t(high.0), t(high.1)),
            to,
        };
        assert_eq!(p.edit_stack(y, bad), Err(StackEditError::BadRange));
    }
}

/// X split in the middle, on the outputs the creator starts with or `retarget`.
fn split_x(p: &mut Profile, retarget: Option<[VJoyAxis; 2]>) -> SplitStart {
    let x = at(p, 0, Control::Axis(Axis::X));
    let start = p.split_start(x, &unknown());
    let t = Travel;
    let split = StackEdit::Split {
        low: (t(0.0), t(48.0)),
        high: (t(52.0), t(100.0)),
        to: retarget.unwrap_or(start.to),
    };
    p.edit_stack(x, split).unwrap();
    round_trip(p);
    start
}

fn axis_out(device: u8, axis: Axis) -> VJoyAxis {
    VJoyAxis {
        device: VJoyId(device),
        axis,
    }
}

/// The game value of `out` with X at `travel` % (0 … 100 of its travel).
fn sent(p: &Profile, travel: f64, out: VJoyAxis) -> f64 {
    let x = at(p, 0, Control::Axis(Axis::X)).input;
    let value = crate::input::InputValue::Axis(travel / 50.0 - 1.0);
    crate::eval::evaluate(p, &[(x, value)].into_iter().collect()).axes[&out]
}

/// T15: the high part keeps the axis's output, the low one gets a free axis.
#[test]
fn a_split_keeps_the_axis_output_on_its_high_part() {
    let mut p = profile();
    let start = split_x(&mut p, None);
    let old = axis_out(2, Axis::X);
    let takes = SplitTakes {
        from: old,
        curves: 1,
        shaped: false,
        low: false,
    };
    assert_eq!(start.takes, Some(takes));
    assert_eq!(start.to[1], old);
    assert_ne!(start.to[0], old);
    assert_eq!(start.to[0].device, old.device, "on the same vJoy device");
    // The whole-axis output is gone: two parts, then the zone, which stays.
    let k = &p.stacks[1].actions;
    assert_eq!(k.len(), 3);
    assert!(k[0].part.is_some() && k[1].part.is_some());
    assert!(matches!(k[2].kind, ActionKind::Zone(_)));
    // Forward at the top, reverse at the bottom, both at rest at the cut.
    assert_eq!((sent(&p, 100.0, old), sent(&p, 50.0, old)), (1.0, -1.0));
    assert_eq!(sent(&p, 0.0, start.to[0]), 1.0);
    // Split again: nothing sends the whole axis any more.
    let x = at(&p, 0, Control::Axis(Axis::X));
    assert_eq!(p.split_start(x, &unknown()).takes, None);
}

/// The free part stays on the output's vJoy device, wherever its device is the most, on an axis that's there; that device
/// full, on another one.
#[test]
fn a_splits_free_part_stays_on_the_outputs_vjoy() {
    let mut p = profile();
    let old = axis_out(3, Axis::Y);
    if let ActionKind::Axis { target, .. } = &mut p.stacks[1].actions[0].kind {
        *target = old.into();
    }
    let x = at(&p, 0, Control::Axis(Axis::X));
    assert_eq!(p.pick_vjoy(x.input, &unknown()), VJoyId(2), "mostly there");
    let goes = |p: &Profile, here: &ThisPc| {
        let to = p.split_start(x, here).to;
        assert_eq!(to[1], old);
        to[0]
    };
    assert_eq!(goes(&p, &unknown()), axis_out(3, Axis::X));
    assert_eq!(goes(&p, &whole(&[1, 2, 3], &[])), axis_out(3, Axis::X));
    // Left alone, but this axis is there already.
    assert_eq!(goes(&p, &whole(&[1, 2, 3], &[3])), axis_out(3, Axis::X));
    let all: &[Axis] = &Axis::ALL;
    let few = here(&[(1, all), (2, all), (3, &[Axis::Y, Axis::Rz])], &[]);
    assert_eq!(goes(&p, &few), axis_out(3, Axis::Rz));
    let only = here(&[(1, all), (2, all), (3, &[Axis::Y])], &[]);
    assert_eq!(goes(&p, &only), axis_out(2, Axis::X));
}

/// T15: an inverted output's full is at the axis's low end, so the low part keeps it.
#[test]
fn a_split_of_an_inverted_output_keeps_it_on_the_low_part() {
    let mut p = profile();
    let ActionKind::Axis { setup, .. } = &mut p.stacks[1].actions[0].kind else {
        panic!();
    };
    setup.invert = true;
    let old = axis_out(2, Axis::X);
    assert_eq!(sent(&p, 0.0, old), 1.0, "full at the low end before");
    let start = split_x(&mut p, None);
    let takes = start.takes.unwrap();
    assert!(takes.low && !takes.shaped, "inverted only: nothing lost");
    assert_eq!(start.to[0], old);
    assert_eq!((sent(&p, 0.0, old), sent(&p, 100.0, old)), (1.0, -1.0));
    assert_eq!(sent(&p, 100.0, start.to[1]), 1.0);
    // Last in the stack, as the high part is: a Screen reads the last output.
    assert_eq!(whole_or_part(&p.stacks[1].actions[1]), Some(old));
}

fn whole_or_part(a: &Action) -> Option<VJoyAxis> {
    match &a.kind {
        ActionKind::Axis { target, .. } => target.vjoy(),
        _ => None,
    }
}

/// T15: every curve on the output goes (a precision one would override the part), other outputs stay, one that's off too; the
/// parts take the main curve's conditions.
#[test]
fn a_split_takes_every_curve_of_the_output_and_nothing_else() {
    let held = |p: &Profile| crate::condition::Conditions {
        list: vec![crate::condition::Condition {
            input: crate::condition::Reads::Input(at(p, 0, Control::Button(1)).input),
            test: crate::condition::Test::Held,
            not: false,
        }],
        ..Default::default()
    };
    let old = axis_out(2, Axis::X);
    let curve = |to: VJoyAxis| {
        Action::new(ActionKind::Axis {
            setup: AxisSetup::default(),
            target: to.into(),
        })
    };
    let (second, off) = (axis_out(3, Axis::Y), axis_out(3, Axis::Z));
    let build = |main: bool| {
        let mut p = profile();
        let when = held(&p);
        let actions = &mut p.stacks[1].actions;
        actions[0].when = if main {
            when.clone()
        } else {
            Default::default()
        };
        let precision = Action { when, ..curve(old) };
        let disabled = Action {
            enabled: false,
            ..curve(off)
        };
        actions.splice(0..0, [disabled]);
        actions.splice(2..2, [precision, curve(second)]);
        p
    };
    // The main curve always live: the parts are too, whatever the precision one's condition.
    let mut p = build(false);
    let start = split_x(&mut p, None);
    assert_eq!(start.takes.map(|t| (t.from, t.curves)), Some((old, 2)));
    let a = &p.stacks[1].actions;
    let outs: Vec<_> = a.iter().map(whole_or_part).collect();
    let low = start.to[0];
    assert_eq!(outs, [Some(off), Some(low), Some(old), Some(second), None]);
    assert!(!a[0].enabled && a[1].when.is_empty() && a[2].when.is_empty());
    // Every curve with a condition: both parts have the first one's.
    let mut p = build(true);
    let when = held(&p);
    split_x(&mut p, None);
    let a = &p.stacks[1].actions;
    assert_eq!((&a[1].when, &a[2].when), (&when, &when));
}

/// T15: only the stack edited changes, and another output picked in the creator still replaces the old one.
#[test]
fn a_split_leaves_a_child_modes_stack_and_follows_another_pick() {
    let mut p = profile();
    let mut child = p.stacks[1].clone();
    child.mode = ModeId(1);
    child.actions.truncate(1);
    p.stacks.push(child.clone());
    let to = [axis_out(2, Axis::Rx), axis_out(2, Axis::Ry)];
    split_x(&mut p, Some(to));
    let outs: Vec<_> = p.stacks[1].actions.iter().map(whole_or_part).collect();
    assert_eq!(outs, [Some(to[0]), Some(to[1]), None]);
    assert_eq!(p.stacks.last(), Some(&child));
}

/// Its saturation stays on the output it was on, wherever its part goes.
#[test]
fn a_splits_saturation_follows_the_output() {
    let mut p = profile();
    let x = at(&p, 0, Control::Axis(Axis::X));
    p.edit_stack(x, StackEdit::Add(NewAction::Saturation(0)))
        .unwrap();
    let on = |p: &Profile| {
        let mut found = (p.stacks[1].actions.iter()).filter_map(Saturation::of);
        let one = found.next().map(|s| s.target.vjoy());
        assert!(found.next().is_none());
        one.flatten()
    };
    // A curve of its own is said to go.
    assert!(!p.split_start(x, &unknown()).takes.unwrap().shaped);
    if let ActionKind::Axis { setup, .. } = &mut p.stacks[1].actions[0].kind {
        setup.smoothing = crate::axis::Smoothing::Default;
    }
    assert!(p.split_start(x, &unknown()).takes.unwrap().shaped);
    let mut kept = p.clone();
    split_x(&mut kept, None);
    assert_eq!(on(&kept), Some(axis_out(2, Axis::X)));
    let to = [axis_out(2, Axis::Rx), axis_out(2, Axis::Ry)];
    split_x(&mut p, Some(to));
    assert_eq!(on(&p), Some(to[1]));
}

/// All eight axes of the vJoy device taken: the parts still never share one.
#[test]
fn a_split_with_no_free_axis_never_puts_both_parts_on_one() {
    let mut p = profile();
    for axis in Axis::ALL {
        let y = at(&p, 0, Control::Axis(Axis::Y));
        p.edit_stack(y, StackEdit::Add(NewAction::AxisOutput))
            .unwrap();
        let s = p.stack_index(y).unwrap();
        let last = p.stacks[s].actions.last_mut().unwrap();
        if let ActionKind::Axis { target, .. } = &mut last.kind {
            *target = axis_out(2, axis).into();
        }
    }
    for axis in [Axis::X, Axis::Y, Axis::Z] {
        let to = p.split_start(at(&p, 0, Control::Axis(axis)), &unknown()).to;
        assert_ne!(to[0], to[1], "{axis:?}");
    }
}

/// The output line's Delete: every action on that output, nothing else.
#[test]
fn an_outputs_actions_go_together() {
    let mut p = profile();
    let x = at(&p, 0, Control::Axis(Axis::X));
    p.edit_stack(x, StackEdit::Add(NewAction::Another(0)))
        .unwrap();
    assert_eq!(kinds(&p, 1).len(), 3);
    p.edit_stack(x, StackEdit::RemoveOutput(0)).unwrap();
    let left = kinds(&p, 1);
    assert_eq!(left.len(), 1);
    assert!(matches!(left[0], ActionKind::Zone(_)), "the zone stays");
    round_trip(&p);
    assert_eq!(
        p.edit_stack(x, StackEdit::RemoveOutput(0)),
        Err(StackEditError::DoesNotFit)
    );
}

#[test]
fn stack_at_finds_a_stack_back_by_its_place() {
    // A second stack on the stick's button 1, Default mode: its block is 1 (the live views' "now active").
    let mut p = profile();
    p.stacks.push(p.stacks[0].clone());
    let last = p.stacks.len() - 1;
    let button = at(&p, 0, Control::Button(1));
    assert_eq!(p.stack_at(0), Some(button));
    assert_eq!(p.stack_at(last), Some(StackAt { block: 1, ..button }));
    assert_eq!(
        p.stack_at(1),
        Some(at(&p, 0, Control::Axis(crate::input::Axis::X)))
    );
    for i in 0..p.stacks.len() {
        assert_eq!(p.stack_index(p.stack_at(i).unwrap()), Some(i));
    }
    assert_eq!(p.stack_at(last + 1), None);
}

#[test]
fn an_led_action_goes_above_the_switch_once_per_stack() {
    let mut p = profile();
    let b3 = at(&p, 0, Control::Button(3));
    p.edit_stack(b3, StackEdit::Add(NewAction::Switch)).unwrap();
    let led = crate::profile::LedTarget::Led(crate::led::DeviceLed {
        device: dev(&p),
        led: "onboard:3".parse().unwrap(),
    });
    p.edit_stack(b3, StackEdit::Add(NewAction::Led(led)))
        .unwrap();
    let k = kinds(&p, p.stacks.len() - 1);
    assert!(matches!(&k[0], ActionKind::Led { lines, .. } if lines[0].targets() == [led]));
    assert!(
        matches!(k[1], ActionKind::Switch(_)),
        "the switch stays last"
    );
    assert_eq!(
        p.edit_stack(b3, StackEdit::Add(NewAction::Led(led))),
        Err(StackEditError::DoesNotFit),
        "one per stack"
    );
    let x = at(&p, 0, Control::Axis(Axis::X));
    assert_eq!(
        p.edit_stack(x, StackEdit::Add(NewAction::Led(led))),
        Err(StackEditError::DoesNotFit),
        "none on an axis"
    );
    round_trip(&p);
}

#[test]
fn a_macro_starts_as_one_tap_of_f13_on_a_button_never_an_axis() {
    let mut p = profile();
    let b3 = at(&p, 0, Control::Button(3));
    p.edit_stack(b3, StackEdit::Add(NewAction::Macro)).unwrap();
    let k = kinds(&p, p.stacks.len() - 1);
    let f13 = crate::macros::Target::Key(crate::keys::KeyCombo::parse("F13").unwrap());
    assert!(matches!(
        &k[0],
        ActionKind::Macro { steps, repeat: None, preset: None, .. }
            if steps.steps() == [crate::macros::Step::tap(f13.clone())]
    ));
    let x = at(&p, 0, Control::Axis(Axis::X));
    assert_eq!(
        p.edit_stack(x, StackEdit::Add(NewAction::Macro)),
        Err(StackEditError::DoesNotFit),
        "none on an axis"
    );
    round_trip(&p);
}

#[test]
fn a_cycle_starts_as_two_rows_of_free_vjoy_buttons_on_a_real_button_only() {
    let mut p = profile();
    let b3 = at(&p, 0, Control::Button(3));
    p.edit_stack(b3, StackEdit::Add(NewAction::Cycle)).unwrap();
    let s = p.stacks.len() - 1;
    let ActionKind::Cycle { rows } = &kinds(&p, s)[0] else {
        panic!("not a cycle");
    };
    let buttons: Vec<u16> = (rows.iter())
        .map(|r| match r.click() {
            Some((crate::macros::Target::VJoy(b), _)) => b.button,
            other => panic!("not a vJoy tap: {other:?}"),
        })
        .collect();
    assert_eq!(buttons.len(), 2);
    assert_ne!(buttons[0], buttons[1]);
    assert!(p.validate().is_empty(), "{:?}", p.validate());
    // A second one takes other buttons: its rows' are taken.
    p.edit_stack(b3, StackEdit::Add(NewAction::Cycle)).unwrap();
    let ActionKind::Cycle { rows: second } = &kinds(&p, s)[1] else {
        panic!("not a cycle");
    };
    assert!(second.iter().all(|r| !rows.contains(r)), "{second:?}");
    let x = at(&p, 0, Control::Axis(Axis::X));
    assert_eq!(
        p.edit_stack(x, StackEdit::Add(NewAction::Cycle)),
        Err(StackEditError::DoesNotFit),
        "none on an axis"
    );
    round_trip(&p);
}

#[test]
fn a_new_zone_starts_with_any_buttons_action() {
    let led = crate::profile::LedTarget::Led(crate::led::DeviceLed {
        device: dev(&profile()),
        led: "onboard:3".parse().unwrap(),
    });
    for first in [
        NewZoneAction::Key,
        NewZoneAction::Mouse,
        NewZoneAction::Switch,
        NewZoneAction::Led(led),
        NewZoneAction::Macro,
    ] {
        let mut p = profile();
        let x = at(&p, 0, Control::Axis(Axis::X));
        p.edit_stack(x, StackEdit::Add(NewAction::Zone(first)))
            .unwrap();
        assert_eq!(p.zone_names(), ["High", "1"]);
        assert!(matches!(
            p.stacks[1].actions[2].kind,
            ActionKind::Zone(Zone { zone: 1, .. })
        ));
        // Its own stack, right after the axis's, holding only the action picked.
        let s = &p.stacks[2];
        assert_eq!(s.input, zone_input(1), "{first:?}");
        assert_eq!(s.actions.len(), 1, "{first:?}");
        let ok = match first {
            NewZoneAction::Key => matches!(s.actions[0].kind, ActionKind::Key { .. }),
            NewZoneAction::Mouse => matches!(s.actions[0].kind, ActionKind::Mouse { .. }),
            // Combat is Default's child: a temporary switch to it.
            NewZoneAction::Switch => matches!(
                s.actions[0].kind,
                ActionKind::Switch(Switch::Temporary(ModeId(1)))
            ),
            NewZoneAction::Led(_) => matches!(s.actions[0].kind, ActionKind::Led { .. }),
            NewZoneAction::Macro => matches!(s.actions[0].kind, ActionKind::Macro { .. }),
            NewZoneAction::VJoyButton | NewZoneAction::Empty => unreachable!(),
        };
        assert!(ok, "{first:?}: {:?}", s.actions[0].kind);
        round_trip(&p);
    }
}

#[test]
fn a_zones_first_action_takes_its_kinds_default_style() {
    let mut p = profile();
    let x = at(&p, 0, Control::Axis(Axis::X));
    let toggle = NewStyle {
        how: StyleHow::Toggle,
        inverted: true,
        presses: Presses::Any,
    };
    let new = NewAction::Zone(NewZoneAction::Key);
    assert_eq!(new.style_key(), Some("key"));
    p.edit_stack(x, StackEdit::AddStyled(new, toggle)).unwrap();
    let a = &p.stacks[2].actions[0];
    assert!(matches!(a.kind, ActionKind::Key { setup, .. } if setup.toggle && setup.invert));
    assert_eq!(NewStyle::of(a), Some(toggle));
    // The axis's own actions are left as they were.
    assert!(matches!(
        p.stacks[1].actions[0].kind,
        ActionKind::Axis { .. }
    ));
    round_trip(&p);
}

#[test]
fn a_zone_made_with_a_key_dies_with_its_key() {
    let mut p = profile();
    let x = at(&p, 0, Control::Axis(Axis::X));
    p.edit_stack(x, StackEdit::Add(NewAction::Zone(NewZoneAction::Key)))
        .unwrap();
    let zone = StackAt {
        mode: ModeId(0),
        input: zone_input(1),
        block: 0,
    };
    p.edit_stack(zone, StackEdit::Remove(0)).unwrap();
    // An empty zone is a dead zone: gone from its axis, with its name.
    assert_eq!(p.zone_names(), ["High"]);
    assert_eq!(p.stacks[1].actions.len(), 2);
    assert!(p.stacks.iter().all(|s| s.input != zone_input(1)));
    round_trip(&p);
}

/// A game's value (Control::Value) takes a zone, as an axis, and nothing sent to vJoy or the keyboard; the edit
/// API agrees with the file.
#[test]
fn a_game_value_takes_a_zone_and_no_output() {
    let mut p = profile();
    let hull = crate::game::game_inputs(&mut p.games, "star-citizen").value("hull");
    let at = StackAt {
        mode: ModeId::DEFAULT,
        input: hull,
        block: 0,
    };
    for refused in [
        NewAction::AxisOutput,
        NewAction::VJoyButton,
        NewAction::Key,
        NewAction::Macro,
    ] {
        assert_eq!(
            p.clone().edit_stack(at, StackEdit::Add(refused)),
            Err(StackEditError::DoesNotFit)
        );
    }
    // A zone of a game value is the game's too: it only shows.
    assert_eq!(
        p.clone().edit_stack(
            at,
            StackEdit::Add(NewAction::Zone(NewZoneAction::VJoyButton))
        ),
        Err(StackEditError::DoesNotFit)
    );
    let led = crate::profile::LedTarget::Led(crate::led::DeviceLed {
        device: DeviceId(uuid::Uuid::from_u128(1)),
        led: "onboard:1".parse().unwrap(),
    });
    p.edit_stack(at, StackEdit::Add(NewAction::Zone(NewZoneAction::Led(led))))
        .unwrap();
    let zone = (p.stacks.iter().filter(|s| s.input == hull))
        .flat_map(|s| &s.actions)
        .find_map(|a| match &a.kind {
            ActionKind::Zone(z) => Some(zone_input(z.zone)),
            _ => None,
        })
        .unwrap();
    assert!(p.from_game(zone));
    let zone_at = StackAt { input: zone, ..at };
    for refused in [NewAction::VJoyButton, NewAction::Key, NewAction::Mouse] {
        assert_eq!(
            p.clone().edit_stack(zone_at, StackEdit::Add(refused)),
            Err(StackEditError::DoesNotFit),
            "the hull's zone sends nothing"
        );
    }
    let command = crate::game::command::GameCommand::new("star-citizen", "gear_up").unwrap();
    assert_eq!(
        p.clone()
            .edit_stack(zone_at, StackEdit::AddGame(command, Default::default())),
        Err(StackEditError::DoesNotFit),
        "nor a game command"
    );
    // A mode switch is the user's own setup, not something sent: taken, and the check agrees.
    let mut switched = p.clone();
    switched
        .edit_stack(zone_at, StackEdit::Add(NewAction::Switch))
        .unwrap();
    assert!(switched.validate().is_empty(), "{:?}", switched.validate());
    let written = write_profile(&p);
    assert!(written.contains("from = { game = \"star-citizen\", value = \"hull\" }"));
    assert_eq!(parse_profile(&written).unwrap(), p);
}

#[test]
fn a_cycle_never_replaces_a_zones_action() {
    let mut p = profile();
    let x = at(&p, 0, Control::Axis(Axis::X));
    p.edit_stack(
        x,
        StackEdit::Add(NewAction::Zone(NewZoneAction::VJoyButton)),
    )
    .unwrap();
    let zone = StackAt {
        mode: ModeId::DEFAULT,
        input: zone_input(0),
        block: 0,
    };
    let cycle = Action::new(ActionKind::Cycle {
        rows: vec![
            crate::cycle::CycleRow::tap(crate::macros::Target::Key(
                crate::keys::KeyCombo::parse("F13").unwrap(),
            )),
            crate::cycle::CycleRow::tap(crate::macros::Target::Key(
                crate::keys::KeyCombo::parse("F14").unwrap(),
            )),
        ],
    });
    assert_eq!(
        p.edit_stack(zone, StackEdit::Replace(0, Box::new(cycle))),
        Err(StackEditError::DoesNotFit)
    );
}

#[test]
fn a_new_vjoy_button_skips_those_a_cycle_or_a_macro_presses() {
    // A cycle's buttons are used, a macro's too.
    let mut p = profile();
    let b3 = at(&p, 0, Control::Button(3));
    p.edit_stack(b3, StackEdit::Add(NewAction::Cycle)).unwrap();
    p.edit_stack(b3, StackEdit::Add(NewAction::Macro)).unwrap();
    // The macro presses vJoy 1 button 9.
    let s = p.stacks.len() - 1;
    if let ActionKind::Macro { steps, .. } = &mut p.stacks[s].actions[1].kind {
        *steps = crate::macros::Macro::new(vec![crate::macros::Step::tap(
            crate::macros::Target::VJoy(VJoyButton {
                device: VJoyId(1),
                button: 9,
            }),
        )]);
    }
    let used = p.used_vjoy_buttons();
    assert!(used.contains(&VJoyButton {
        device: VJoyId(1),
        button: 9
    }));
    let b4 = at(&p, 0, Control::Button(4));
    p.edit_stack(b4, StackEdit::Add(NewAction::VJoyButton))
        .unwrap();
    let s = p.stacks.len() - 1;
    let ActionKind::Button { target, .. } = kinds(&p, s)[0] else {
        panic!("not a button");
    };
    assert!(!used.contains(&target), "{target:?} in {used:?}");
    assert!(p.used_vjoy_buttons().contains(&target));
}

/// Output to the game: "+ Add" › the add-on › a command. A button takes it, sent on press (no style: a command has no "How
/// it acts"), before the mode switch; never an axis. Written, read back the same.
#[test]
fn a_game_command_is_added_to_a_button() {
    use crate::game::command::{GameCommand, SendOn};
    use crate::game::value::Act;
    let mut p = profile();
    let b3 = at(&p, 0, Control::Button(3));
    p.edit_stack(b3, StackEdit::Add(NewAction::Switch)).unwrap();
    let gear = GameCommand::new("fake", "lights_toggle").unwrap();
    p.edit_stack(b3, StackEdit::AddGame(gear.clone(), Default::default()))
        .unwrap();
    p.edit_stack(b3, StackEdit::AddGame(gear.clone(), Default::default()))
        .unwrap();
    let k = kinds(&p, p.stacks.len() - 1);
    assert!(
        matches!(&k[0], ActionKind::Game { command, act: Act::Send(SendOn::On), setup } if *command == gear && !setup.toggle)
    );
    assert!(
        matches!(&k[1], ActionKind::Game { setup, .. } if !setup.toggle),
        "a second one: sent twice, never merged"
    );
    assert!(
        matches!(k[2], ActionKind::Switch(_)),
        "the switch stays last"
    );
    let x = at(&p, 0, Control::Axis(Axis::X));
    assert_eq!(
        p.clone()
            .edit_stack(x, StackEdit::AddGame(gear, Default::default())),
        Err(StackEditError::DoesNotFit)
    );
    let back = parse_profile(&write_profile(&p)).unwrap();
    // Sending doesn't add the add-on (P22: as a device; "+ Add" offers only the profile's): read back, it's away.
    assert!(
        back.addons_away()
            .contains(&crate::input::DeviceId::game("fake")),
        "read back, the add-on sent to but not added is away"
    );
    assert_eq!(
        back.stacks.last().unwrap().actions,
        p.stacks.last().unwrap().actions
    );
}

/// Output to the game, its axes: "+ Add" › the add-on › an axis. An axis takes it, centered as the axis reads, after its
/// vJoy action (the last live one wins: C10); never a button. Written, read back the same.
#[test]
fn a_game_axis_is_added_to_an_axis() {
    use crate::game::command::GameAxis;
    use crate::profile::AxisTarget;
    let mut p = profile();
    let x = at(&p, 0, Control::Axis(Axis::X));
    let throttle = GameAxis::new("fake", "throttle").unwrap();
    p.edit_stack(x, StackEdit::AddGameAxis(throttle.clone()))
        .unwrap();
    let s = (p.stacks.iter()).position(|s| s.input == x.input).unwrap();
    let k = kinds(&p, s);
    assert!(
        matches!(k.last().unwrap(), ActionKind::Axis { target: AxisTarget::Game(g), .. } if *g == throttle),
        "{k:?}"
    );
    let b3 = at(&p, 0, Control::Button(3));
    assert_eq!(
        p.clone().edit_stack(b3, StackEdit::AddGameAxis(throttle)),
        Err(StackEditError::DoesNotFit)
    );
    assert_eq!(parse_profile(&write_profile(&p)).unwrap().stacks, p.stacks);
}

/// "+ Add" › "Zone" › the add-on › a command: a new zone on the axis, its own stack sending the
/// command, as a button's would. Written, read back the same. Never on a game's own input: nothing made.
#[test]
fn a_zone_made_with_a_game_command() {
    use crate::game::command::{GameCommand, SendOn};
    use crate::game::value::Act;
    let mut p = profile();
    let x = at(&p, 0, Control::Axis(Axis::X));
    let zones = p.zones.len();
    let gear = GameCommand::new("msfs", "gear_toggle").unwrap();
    p.edit_stack(x, StackEdit::AddZoneGame(gear.clone(), Default::default()))
        .unwrap();
    assert_eq!(p.zones.len(), zones + 1);
    let zone = (p.stacks.iter())
        .find(|s| s.input == crate::profile::zone_input(zones))
        .expect("the zone's own stack");
    assert!(
        matches!(&zone.actions[..], [a] if matches!(&a.kind, ActionKind::Game { command, act: Act::Send(SendOn::On), .. } if *command == gear)),
        "{:?}",
        zone.actions
    );
    assert_eq!(parse_profile(&write_profile(&p)).unwrap().stacks, p.stacks);
    let b3 = at(&p, 0, Control::Button(3));
    let before = p.clone();
    assert!(
        p.edit_stack(b3, StackEdit::AddZoneGame(gear, Default::default()))
            .is_err(),
        "a button has no zone"
    );
    assert_eq!(p, before, "nothing made, no empty stack left behind");
}

#[test]
fn a_brightness_goes_on_a_real_button_only() {
    let mut p = profile();
    let b3 = at(&p, 0, Control::Button(3));
    p.edit_stack(b3, StackEdit::Add(NewAction::Brightness))
        .unwrap();
    let up = ActionKind::Brightness {
        turn: crate::brightness::Turn::Up,
    };
    assert_eq!(kinds(&p, p.stacks.len() - 1), vec![up.clone()]);
    assert!(p.validate().is_empty(), "{:?}", p.validate());
    let x = at(&p, 0, Control::Axis(Axis::X));
    let zone = StackAt {
        mode: ModeId::DEFAULT,
        input: zone_input(0),
        block: 0,
    };
    for place in [x, zone] {
        assert_eq!(
            p.edit_stack(place, StackEdit::Add(NewAction::Brightness)),
            Err(StackEditError::DoesNotFit)
        );
    }
    assert_eq!(
        p.edit_stack(zone, StackEdit::Replace(0, Box::new(Action::new(up)))),
        Err(StackEditError::DoesNotFit)
    );
    round_trip(&p);
}

/// Offered with an axis moved by steps only, on a real button; a stick is never one it sets, in a cycle's row either.
#[test]
fn setting_an_axis_goes_on_a_real_button_and_sets_a_knob_only() {
    use crate::set_axis::SetAxis;
    let mut p = profile();
    let b3 = at(&p, 0, Control::Button(3));
    let new = StackEdit::Add(NewAction::SetAxis);
    let refused = Err(StackEditError::DoesNotFit);
    assert_eq!(p.edit_stack(b3, new.clone()), refused, "no such axis yet");
    let knob = |n| at(&p, 0, Control::Button(n)).input;
    let spec = crate::stepped::SteppedSpec {
        name: "Knob".into(),
        up: knob(28),
        down: knob(27),
        reset: None,
        clicks: 100,
    };
    let i = p.create_stepped(spec).unwrap();
    p.edit_stack(b3, new.clone()).unwrap();
    let none = ActionKind::SetAxis(SetAxis::default());
    assert_eq!(kinds(&p, p.stacks.len() - 1), vec![none.clone()]);
    round_trip(&p);
    let x = at(&p, 0, Control::Axis(Axis::X));
    let zone = StackAt {
        mode: ModeId::DEFAULT,
        input: zone_input(0),
        block: 0,
    };
    for place in [x, zone] {
        assert_eq!(p.edit_stack(place, new.clone()), refused);
    }
    assert_eq!(
        p.edit_stack(zone, StackEdit::Replace(0, Box::new(Action::new(none)))),
        refused
    );
    let mut put = |axis, to| {
        let set = SetAxis {
            axis: Some(axis),
            to,
        };
        let row = crate::cycle::CycleRow::from(set);
        let rows = vec![row.clone(), row];
        let one = p.edit_stack(
            b3,
            StackEdit::Replace(0, Box::new(Action::new(ActionKind::SetAxis(set)))),
        );
        let cycle = p.edit_stack(
            b3,
            StackEdit::Replace(0, Box::new(Action::new(ActionKind::Cycle { rows }))),
        );
        assert_eq!(one, cycle);
        one
    };
    let axis = crate::stepped::stepped_input(i);
    assert_eq!(put(axis, 21.0), Ok(()));
    assert_eq!(put(x.input, 21.0), refused, "a stick");
    assert_eq!(put(axis, 120.0), refused);
    round_trip(&p);
}

/// One group per stack, its others by its "+"; an edit that doesn't fit is refused.
#[test]
fn a_screen_goes_on_any_input() {
    use crate::screen::{DeviceScreen, Screen, ScreenId, Shows};
    let mut p = profile();
    let key = DeviceScreen {
        device: p.stacks[0].input.device,
        screen: ScreenId::Button(1),
    };
    let b1 = at(&p, 0, Control::Button(1));
    let new = StackEdit::Add(NewAction::Screen(Some(key)));
    p.edit_stack(b1, new.clone()).unwrap();
    let kind = ActionKind::Screen(Screen::new(b1.input, Some(key)));
    assert_eq!(kinds(&p, 0)[1], kind, "above the mode switch");
    assert_eq!(p.edit_stack(b1, new), Err(StackEditError::DoesNotFit));
    p.edit_stack(b1, StackEdit::Add(NewAction::Another(1)))
        .unwrap();
    assert_eq!(kinds(&p, 0)[2], kind);
    let x = at(&p, 0, Control::Axis(Axis::X));
    p.edit_stack(x, StackEdit::Add(NewAction::Screen(None)))
        .unwrap();
    let value = p.screens().last().unwrap().2.clone();
    assert!(value.shows.is_value() && value.on.is_none());
    assert!(p.validate().is_empty(), "{:?}", p.validate());
    let on_button = StackEdit::Replace(1, Box::new(Action::new(ActionKind::Screen(value))));
    assert_eq!(p.edit_stack(b1, on_button), Err(StackEditError::DoesNotFit));
    let text = Shows::Text("Gear".into());
    let zone = StackAt {
        mode: ModeId::DEFAULT,
        input: zone_input(0),
        block: 0,
    };
    let mut there = Screen::new(zone.input, Some(key));
    (there.shows, there.again) = (text, Some("Down".into()));
    p.edit_stack(zone, StackEdit::Add(NewAction::Screen(Some(key))))
        .unwrap();
    p.edit_stack(
        zone,
        StackEdit::Replace(1, Box::new(Action::new(ActionKind::Screen(there)))),
    )
    .unwrap();
    round_trip(&p);
}

/// Where the stick's axes rest, by its calibration.
fn resting(p: &Profile, rests: &[(Axis, Rest)]) -> ThisPc {
    ThisPc {
        rests: [(dev(p), rests.iter().copied().collect())].into(),
        ..ThisPc::default()
    }
}

/// The Range and Inverted of the last axis action of `at`'s stack.
fn starts(p: &Profile, at: StackAt) -> (AxisRange, bool) {
    let s = p.stack_index(at).unwrap();
    match &p.stacks[s].actions.last().unwrap().kind {
        ActionKind::Axis { setup, .. } => (setup.range, setup.invert),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_new_axis_output_starts_where_the_axis_rests() {
    use crate::game::command::GameAxis;
    let game = StackEdit::AddGameAxis(GameAxis::new("fake", "throttle").unwrap());
    let base = profile();
    let here = resting(
        &base,
        &[
            (Axis::X, Rest::Low),
            (Axis::Y, Rest::Low),
            (Axis::Z, Rest::High),
            (Axis::Rx, Rest::Middle),
        ],
    );
    for add in [StackEdit::Add(NewAction::AxisOutput), game] {
        let start = |axis| {
            let mut p = base.clone();
            let at = at(&p, 0, Control::Axis(axis));
            p.edit_stack_here(at, add.clone(), &here).unwrap();
            starts(&p, at)
        };
        assert_eq!(start(Axis::Y), (AxisRange::OneSided, false), "a throttle");
        assert_eq!(start(Axis::Z), (AxisRange::OneSided, true), "rests high");
        assert_eq!(start(Axis::Rx), (AxisRange::Centered, false), "a stick");
        assert_eq!(
            start(Axis::Rz),
            (AxisRange::Centered, false),
            "not calibrated"
        );
        // X is mapped already, as centered: that mapping follows the calibration, the new one beside it too.
        assert_eq!(
            start(Axis::X),
            (AxisRange::OneSided, false),
            "mapped before"
        );
    }
    // A merge counts from X's Range: a new output beside its mapping reads as it does.
    let mut p = base.clone();
    let from = [Axis::X, Axis::Y].map(|a| at(&base, 0, Control::Axis(a)).input);
    p.create_merge(
        crate::merge_edit::MergeSpec {
            name: "both".into(),
            how: crate::profile::MergeHow::Max,
            from,
        },
        None,
    )
    .unwrap();
    let x = at(&p, 0, Control::Axis(Axis::X));
    p.edit_stack_here(x, StackEdit::Add(NewAction::AxisOutput), &here)
        .unwrap();
    assert_eq!(starts(&p, x), (AxisRange::Centered, false), "in a merge");
}

/// A new LED on a game's state follows it ("While held"); a button's stays until the next press ("On each press").
#[test]
fn a_new_led_on_a_games_state_starts_on_while_held() {
    let mut p = crate::config::parse_profile(
        r#"format = 1
[profile]
name = "Gear"
[[game]]
name = "fake"
[[stack]]
from = { game = "fake", state = "gear", is = "down" }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", led = "onboard:1", color = "blue" }
[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", led = "onboard:2", color = "blue" }
"#,
    )
    .unwrap();
    let led = crate::profile::LedTarget::Led(crate::led::DeviceLed {
        device: DeviceId(uuid::Uuid::from_u128(2)),
        led: "onboard:3".parse().unwrap(),
    });
    for (stack, latches) in [(0, false), (1, true)] {
        let at = p.stack_at(stack).unwrap();
        p.stacks[stack].actions.clear();
        p.edit_stack(at, StackEdit::Add(NewAction::Led(led)))
            .unwrap();
        assert!(
            matches!(p.stacks[stack].actions[0].kind, ActionKind::Led { on_press, .. } if on_press == latches)
        );
    }
}
