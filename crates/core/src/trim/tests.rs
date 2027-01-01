use super::*;
use crate::axis::{AxisRange, Limit};
use crate::config::{parse_profile, write_profile};
use crate::input::{Axis, Control, DeviceId};
use crate::merge_edit::MergeSpec;
use crate::modifier::Modifier;
use crate::output::{VJoyAxis, VJoyId};
use crate::profile::{MergeHow, ModeId, merge_input};
use crate::stack_edit::{NewAction, StackAt, StackEdit, StackEditError};
use crate::stepped::stepped_input;

const DEVICE: &str = "00000000-0000-0000-0000-00000000000";

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} is not {b}");
}

/// Added whole, cut at the limit's ends, whichever side; a % of a one-sided output is half as much of the full range.
#[test]
fn it_is_added_whole_and_cut_at_the_limit() {
    let limit = Limit::new(0.7, 0.9).unwrap();
    let stick = AxisSetup {
        limit,
        ..AxisSetup::default()
    };
    let lever = AxisSetup {
        range: AxisRange::OneSided,
        ..stick.clone()
    };
    let part = Some((Travel(20.0), Travel(60.0)));
    for i in -10..=10 {
        let v = f64::from(i) / 10.0;
        for k in -75..=75 {
            let k = f64::from(k) / 100.0;
            let out = stick.apply(v);
            near(
                apply(&stick, None, out, k, false),
                (out + k).clamp(-0.7, 0.9),
            );
            // A part is one-sided, whatever its axis's Range.
            let half = stick.apply_travel((v + 1.0) / 2.0);
            let wanted = (half + 2.0 * k).clamp(-1.0, 0.8);
            near(apply(&stick, part, half, k, true), wanted);
            near(apply(&lever, None, lever.apply(v), k, true), wanted);
        }
        // The knob in its middle: the curve alone.
        near(
            apply(&stick, None, stick.apply(v), 0.0, false),
            stick.apply(v),
        );
    }
    let mut t = Trim::new(vjoy(Axis::X));
    t.max = 40;
    near(t.offset(0.5), 0.2);
    t.invert = true;
    near(t.offset(0.5), -0.2);
    near(t.offset(-3.0), 0.4);
}

fn vjoy(axis: Axis) -> AxisTarget {
    VJoyAxis {
        device: VJoyId(1),
        axis,
    }
    .into()
}

fn axis(d: u128, axis: Axis) -> InputRef {
    InputRef {
        device: DeviceId(uuid::Uuid::from_u128(d)),
        control: Control::Axis(axis),
    }
}

fn stack(input: InputRef) -> StackAt {
    StackAt {
        mode: ModeId::DEFAULT,
        input,
        block: 0,
    }
}

/// Device 1's X and Y on vJoy 1's, X trimmed by an axis moved by steps, Y by device 2's Z; device 3's X on vJoy's Z.
fn profile() -> Profile {
    parse_profile(&format!(
        r#"
format = 1
[profile]
name = "t"
next_id = 9

[[stepped_axis]]
id = "sa1"
name = "Other"
up = {{ device = "{DEVICE}4", button = 1 }}
down = {{ device = "{DEVICE}4", button = 2 }}
clicks = 20

[[stepped_axis]]
id = "sa2"
name = "Pitch trim"
up = {{ device = "{DEVICE}4", button = 3 }}
down = {{ device = "{DEVICE}4", button = 4 }}
clicks = 20

[[stack]]
from = {{ device = "{DEVICE}1", axis = "x" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "x" }}
[[stack.action]]
trim = {{ vjoy = 1, axis = "x" }}
max = 40
by = {{ stepped_axis = "sa2" }}
invert = true
[[stack.action]]
to = {{ vjoy = 1, axis = "x" }}
curve = {{ expo = 0.5 }}

[[stack]]
from = {{ device = "{DEVICE}1", axis = "y" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "y" }}
[[stack.action]]
trim = {{ vjoy = 1, axis = "y" }}
max = 20
by = {{ device = "{DEVICE}2", axis = "z" }}

[[stack]]
from = {{ device = "{DEVICE}3", axis = "x" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "z" }}
"#
    ))
    .unwrap()
}

/// What moves each trim of the profile, with its axis.
fn moved(p: &Profile) -> Vec<(InputRef, Option<InputRef>)> {
    (p.trims().map(|(s, _, t)| (p.stacks[s].input, t.by))).collect()
}

fn set(p: &mut Profile, input: InputRef, change: &dyn Fn(&mut Trim)) {
    let s = p.stack_index(stack(input)).unwrap();
    let n = (p.stacks[s].actions.iter()).position(|a| Trim::of(a).is_some());
    let mut action = p.stacks[s].actions[n.unwrap()].clone();
    if let ActionKind::Trim(t) = &mut action.kind {
        change(t);
    }
    let edit = StackEdit::Replace(n.unwrap(), Box::new(action));
    p.edit_stack(stack(input), edit).unwrap();
}

#[test]
fn a_file_says_it_and_takes_it_back() {
    let p = profile();
    let text = write_profile(&p);
    assert_eq!(parse_profile(&text).unwrap(), p);
    let wanted = Trim {
        target: vjoy(Axis::X),
        max: 40,
        by: Some(stepped_input(1)),
        invert: true,
        screen: None,
    };
    assert_eq!(p.trims().next().unwrap().2, &wanted);
    assert!(p.devices().contains(&axis(2, Axis::Z).device));
    let refused = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        let e = parse_profile(&text.replace(from, to)).unwrap_err();
        e.to_string()
    };
    assert!(refused("max = 40", "max = 100").contains("5 to 75"));
    assert!(refused("max = 40", "max = 40\ncurve = { expo = 0.1 }").contains("nothing else"));
    let own = format!("by = {{ device = \"{DEVICE}1\", axis = \"x\" }}");
    assert!(refused("by = { stepped_axis = \"sa2\" }", &own).contains("its own trim"));
    assert!(
        refused("trim = { vjoy = 1, axis = \"x\" }", "trim = { vjoy = 1 }").contains("`trim` is")
    );
}

/// One trim and one saturation per output in a stack, whatever their conditions (T16): refused, saying which output.
#[test]
fn two_of_a_kind_on_one_output_are_refused() {
    let text = write_profile(&profile());
    let more = |kind: &str, out: &str| {
        let by = "by = { stepped_axis = \"sa2\" }\ninvert = true";
        let when = format!("when = [{{ device = \"{DEVICE}1\", button = 1 }}]");
        let two =
            format!("{by}\n\n[[stack.action]]\n{kind} = {{ vjoy = 1, axis = \"{out}\" }}\n{when}");
        assert!(text.contains(by));
        parse_profile(&text.replace(by, &two))
    };
    let e = more("trim", "x").unwrap_err().to_string();
    assert!(e.contains("stack 1: two trims on vJoy 1 axis x"), "{e}");
    more("saturation", "x").unwrap();
    more("trim", "rx").unwrap();
    // From the window: not offered.
    let mut p = profile();
    let at = stack(axis(1, Axis::X));
    let add = |p: &mut Profile, new| p.edit_stack(at, StackEdit::Add(new));
    assert_eq!(
        add(&mut p, NewAction::Trim(0)),
        Err(StackEditError::DoesNotFit)
    );
    add(&mut p, NewAction::Saturation(0)).unwrap();
    assert_eq!(
        add(&mut p, NewAction::Saturation(0)),
        Err(StackEditError::DoesNotFit)
    );
    let third = stack(axis(3, Axis::X));
    p.edit_stack(third, StackEdit::Add(NewAction::Trim(0)))
        .unwrap();
    assert_eq!(moved(&p)[2], (axis(3, Axis::X), None));
}

/// A new merge copies the axis's stack, its trim with it, and keeps the original: one axis to the user (T17). Edited to another
/// axis, the first in the profile keeps the knob; written and read, the same.
#[test]
fn a_merge_counts_as_its_axes_and_edited_away_the_first_keeps_the_knob() {
    let (x, y, z) = (axis(1, Axis::X), axis(2, Axis::Y), axis(3, Axis::X));
    let knob = Some(stepped_input(1));
    let mut p = profile();
    let spec = |from| MergeSpec {
        name: "Both".into(),
        from,
        how: MergeHow::Max,
    };
    p.create_merge(spec([x, y]), Some(x)).unwrap();
    assert_eq!(moved(&p)[..2], [(x, knob), (merge_input(0), knob)]);
    assert_eq!(parse_profile(&write_profile(&p)).unwrap(), p);
    p.edit_merge(0, spec([y, z])).unwrap();
    assert_eq!(moved(&p)[..2], [(x, knob), (merge_input(0), None)]);
    // Two axes of one merge are two.
    let mut p = profile();
    p.create_merge(spec([x, z]), Some(x)).unwrap();
    p.edit_stack(stack(z), StackEdit::Add(NewAction::Trim(0)))
        .unwrap();
    set(&mut p, z, &|t| t.by = Some(stepped_input(1)));
    assert_eq!(moved(&p)[3], (z, None));
}

/// A Screen on a trim's knob shows the knob (DESIGN.md "A built-in screen", point 8): a new one, another one, and one that was there
/// before the knob was picked. One a profile has on the trim stays on it.
#[test]
fn a_screen_on_its_knob_shows_the_knob() {
    use crate::screen::{Screen, Shows};
    let raws = |p: &Profile| -> Vec<bool> {
        (p.screens())
            .map(|(.., s)| matches!(s.shows, Shows::Value { raw: true, .. }))
            .collect()
    };
    let (x, y, knob) = (axis(1, Axis::X), axis(1, Axis::Y), axis(2, Axis::Z));
    let mut p = profile();
    p.edit_stack(stack(knob), StackEdit::Add(NewAction::Screen(None)))
        .unwrap();
    assert_eq!(raws(&p), [true], "new, on a trim's knob");
    // As an older profile has it: what the game gets. An edit of the trim leaves it.
    let ActionKind::Screen(s) = &mut p.stacks.last_mut().unwrap().actions[0].kind else {
        panic!();
    };
    *s = Screen::new(knob, None);
    set(&mut p, y, &|t| t.max = 30);
    assert_eq!(raws(&p), [false]);
    p.edit_stack(stack(knob), StackEdit::Add(NewAction::Another(0)))
        .unwrap();
    assert_eq!(raws(&p), [false, true]);
    // On an axis that moves nothing yet, then picked.
    let spare = axis(4, Axis::X);
    let mut p = profile();
    p.edit_stack(stack(spare), StackEdit::Add(NewAction::Screen(None)))
        .unwrap();
    assert_eq!(raws(&p), [false]);
    set(&mut p, x, &|t| t.by = Some(spare));
    assert_eq!(raws(&p), [true]);
    // With an output of its own, it goes on showing that.
    let other = axis(3, Axis::X);
    let mut p = profile();
    p.edit_stack(stack(other), StackEdit::Add(NewAction::Screen(None)))
        .unwrap();
    set(&mut p, x, &|t| t.by = Some(other));
    assert_eq!(raws(&p), [false]);
}

/// The same axis driving two outputs can have the knob on both, and in every mode.
#[test]
fn one_axis_can_have_its_knob_twice() {
    let text = write_profile(&profile());
    let y = format!("from = {{ device = \"{DEVICE}1\", axis = \"y\" }}");
    let again = format!("from = {{ device = \"{DEVICE}1\", axis = \"x\" }}\nmode = \"m7\"");
    let (z, sa) = (
        format!("by = {{ device = \"{DEVICE}2\", axis = \"z\" }}"),
        "by = { stepped_axis = \"sa2\" }",
    );
    let mode = "\n[[mode]]\nid = \"m7\"\nname = \"Ground\"\n";
    let p = parse_profile(&(text.replace(&y, &again).replace(&z, sa) + mode)).unwrap();
    let x = axis(1, Axis::X);
    let knob = Some(stepped_input(1));
    assert_eq!(moved(&p), [(x, knob), (x, knob)]);
}

/// A device removed, its knob used on another axis meanwhile, then brought back: never refused, its trim moved by nothing.
#[test]
fn a_device_back_finds_its_knob_taken() {
    let (x, y, z) = (axis(1, Axis::X), axis(1, Axis::Y), axis(3, Axis::X));
    let p = profile();
    let (mut rest, parked) = crate::park::park(&p, x.device, "2026-12-31");
    assert_eq!(crate::park::read_elsewhere(&p, axis(2, Axis::Z).device), 1);
    let back = |rest: &Profile| crate::park::bring_back(rest, &parked, &[]).unwrap();
    assert_eq!(moved(&back(&rest)), moved(&p), "free: its knobs with it");
    rest.edit_stack(stack(z), StackEdit::Add(NewAction::Trim(0)))
        .unwrap();
    set(&mut rest, z, &|t| t.by = Some(stepped_input(1)));
    assert_eq!(
        moved(&back(&rest)),
        [
            (z, Some(stepped_input(1))),
            (x, None),
            (y, Some(axis(2, Axis::Z)))
        ]
    );
}

/// It follows its output, goes with the last curve there and stays, moved by nothing, when its knob's axis is deleted.
#[test]
fn it_lives_as_a_saturation() {
    let x = axis(1, Axis::X);
    let target = |p: &Profile| {
        let s = p.stack_index(stack(x)).unwrap();
        (p.stacks[s].actions.iter())
            .filter_map(|a| Some(Modifier::of(a)?.target.clone()))
            .collect::<Vec<_>>()
    };
    let mut p = profile();
    p.edit_stack(stack(x), StackEdit::Add(NewAction::Saturation(0)))
        .unwrap();
    let to = VJoyAxis {
        device: VJoyId(2),
        axis: Axis::Rx,
    };
    p.edit_stack(stack(x), StackEdit::AxisOutput { action: 0, to })
        .unwrap();
    assert_eq!(target(&p), [to.into(), to.into()], "both follow");
    p.swap_vjoy(VJoyId(2), VJoyId(3));
    let moved_to = VJoyAxis {
        device: VJoyId(3),
        ..to
    };
    assert_eq!(target(&p), [moved_to.into(), moved_to.into()]);
    p.delete_stepped(0).unwrap();
    assert_eq!(moved(&p)[0], (x, Some(stepped_input(0))));
    p.delete_stepped(0).unwrap();
    assert_eq!(moved(&p)[0], (x, None));
    let s = p.stack_index(stack(x)).unwrap();
    while let Some(n) = (p.stacks.get(s).filter(|k| k.input == x)).and_then(|k| {
        k.actions
            .iter()
            .position(|a| matches!(a.kind, ActionKind::Axis { .. }))
    }) {
        p.edit_stack(stack(x), StackEdit::Remove(n)).unwrap();
    }
    assert_eq!(p.stack_index(stack(x)), None, "gone with the last curve");
}
