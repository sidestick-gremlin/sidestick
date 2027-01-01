use super::*;
use crate::axis::{Curve, Deadzone, Limit};
use crate::config::{parse_profile, write_profile};
use crate::input::{Axis, DeviceId};
use crate::output::{VJoyAxis, VJoyId};
use crate::preset_store::Store;
use crate::profile::ModeId;
use crate::stack_edit::{NewAction, StackAt, StackEdit, StackEditError};
use crate::stepped::stepped_input;

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} is not {b}");
}

type Case = (AxisSetup, Option<(Travel, Travel)>, Rest);

/// Every kind of setup, each with its part and where it rests.
fn setups() -> Vec<Case> {
    let centered = AxisSetup {
        deadzone: Deadzone::new(0.1, 0.05, 0.2).unwrap(),
        curve: Curve::expo(0.35).unwrap(),
        curve_low: Some(Curve::expo(0.8).unwrap()),
        limit: Limit::new(0.7, 0.9).unwrap(),
        ..AxisSetup::default()
    };
    let one_sided = AxisSetup {
        range: AxisRange::OneSided,
        deadzone: Deadzone::new(0.1, 0.0, 0.05).unwrap(),
        curve: Curve::expo(0.5).unwrap(),
        limit: Limit::new(1.0, 0.8).unwrap(),
        ..AxisSetup::default()
    };
    // A curve that gives something at rest.
    let raised = AxisSetup {
        curve: Curve::points(&[(-1.0, -0.8), (0.0, 0.3), (1.0, 0.9)]).unwrap(),
        ..AxisSetup::default()
    };
    let invert = |s: &AxisSetup| AxisSetup {
        invert: true,
        ..s.clone()
    };
    let part = Some((Travel(20.0), Travel(60.0)));
    vec![
        (AxisSetup::default(), None, Rest::Center),
        (centered.clone(), None, Rest::Center),
        (invert(&centered), None, Rest::Center),
        (raised.clone(), None, Rest::Center),
        (one_sided.clone(), None, Rest::Low),
        (invert(&one_sided), None, Rest::High),
        (AxisSetup::default(), part, Rest::Low),
        (invert(&AxisSetup::default()), part, Rest::High),
        // Straight, on a game's throttle.
        (centered.clone(), None, Rest::Low),
        (invert(&centered), None, Rest::High),
    ]
}

fn plain(setup: &AxisSetup, part: Option<(Travel, Travel)>, v: f64) -> f64 {
    match part {
        Some(p) => setup.apply_travel(part_travel(v, p)),
        None => setup.apply(v),
    }
}

/// The raw values where each setup is still.
fn at_rest(part: Option<(Travel, Travel)>, rest: Rest) -> f64 {
    let (low, high) = part.map_or((-1.0, 1.0), |(l, h)| (l.raw(), h.raw()));
    match rest {
        Rest::Center => 0.0,
        Rest::Low => low,
        Rest::High => high,
    }
}

#[test]
fn in_its_middle_the_axis_is_as_its_curve_and_rest_never_moves() {
    for (setup, part, rest) in setups() {
        for i in -100..=100 {
            let v = f64::from(i) / 100.0;
            near(apply(&setup, part, rest, v, 0.0), plain(&setup, part, v));
            // No jump as the knob leaves its middle, either way.
            for k in [1e-9, -1e-9] {
                let d = apply(&setup, part, rest, v, k) - plain(&setup, part, v);
                assert!(d.abs() < 1e-6, "{setup:?} at {v}: {d}");
            }
        }
        let still = at_rest(part, rest);
        for k in -75..=75 {
            let out = apply(&setup, part, rest, still, f64::from(k) / 100.0);
            near(out, plain(&setup, part, still));
        }
    }
}

#[test]
fn up_full_comes_earlier_on_both_sides() {
    let straight = AxisSetup::default();
    let at = |v, k| apply(&straight, None, Rest::Center, v, k);
    near(at(0.8, 0.2), 1.0);
    near(at(-0.8, 0.2), -1.0);
    near(at(0.4, 0.2), 0.5);
    near(at(1.0, 0.2), 1.0);
    // The end deadzone's edge moves with it, the center one keeps its size.
    let setup = AxisSetup {
        deadzone: Deadzone::new(0.0, 0.1, 0.1).unwrap(),
        ..AxisSetup::default()
    };
    let at = |v, k| apply(&setup, None, Rest::Center, v, k);
    near(at(0.1, 0.5), 0.0);
    assert!(at(0.11, 0.5) > 0.0);
    near(at(0.45, 0.5), 1.0);
    assert!(at(0.44, 0.5) < 1.0);
    // From its rest, one-sided: the lever at 70 %, and one resting at the high stop.
    let lever = |invert| AxisSetup {
        range: AxisRange::OneSided,
        invert,
        ..AxisSetup::default()
    };
    near(apply(&lever(false), None, Rest::Low, 0.4, 0.3), 1.0);
    near(apply(&lever(false), None, Rest::Low, -0.3, 0.3), 0.0);
    near(apply(&lever(true), None, Rest::High, -0.4, 0.3), 1.0);
    near(apply(&lever(true), None, Rest::High, 0.3, 0.3), 0.0);
    // Straight on a game's throttle: from its idle too.
    near(apply(&straight, None, Rest::Low, 0.4, 0.3), 1.0);
    near(apply(&straight, None, Rest::Low, -1.0, 0.3), -1.0);
}

#[test]
fn down_the_full_stroke_gives_less() {
    let straight = AxisSetup::default();
    let at = |v, k| apply(&straight, None, Rest::Center, v, k);
    near(at(1.0, -0.3), 0.7);
    near(at(-1.0, -0.3), -0.7);
    near(at(0.5, -0.3), 0.35);
    // One-sided: 70 % of the output's travel, idle at idle; straight on a throttle alike.
    let lever = AxisSetup {
        range: AxisRange::OneSided,
        ..AxisSetup::default()
    };
    for setup in [&lever, &straight] {
        near(apply(setup, None, Rest::Low, 1.0, -0.3), 0.4);
        near(apply(setup, None, Rest::Low, -1.0, -0.3), -1.0);
    }
}

/// Never over the output limit, never backward, never past an end, however strong.
#[test]
fn it_stays_within_what_the_curve_gives() {
    for (setup, part, rest) in setups() {
        let all: Vec<f64> = (-100..=100)
            .map(|i| plain(&setup, part, f64::from(i) / 100.0))
            .collect();
        let (low, high) = (all.iter()).fold((1.0f64, -1.0f64), |(l, h), &v| (l.min(v), h.max(v)));
        let up = all[200] >= all[0];
        for k in [-0.75, -0.3, 0.05, 0.3, 0.75, 1.0] {
            let mut before = None;
            for i in -120..=120 {
                let out = apply(&setup, part, rest, f64::from(i) / 100.0, k);
                assert!(
                    (low - 1e-9..=high + 1e-9).contains(&out),
                    "{setup:?}, {k}: {out} outside {low} … {high}"
                );
                if let Some(b) = before.replace(out) {
                    let step: f64 = if up { out - b } else { b - out };
                    assert!(step >= -1e-9, "{setup:?}, {k}: backward at {i}");
                }
            }
        }
    }
}

const DEVICE: &str = "00000000-0000-0000-0000-00000000000";

/// The stick's X (two curves) and Y, each with a saturation moved by the knob on another device; X's own maximum, Y's a
/// preset's.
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
up = {{ device = "{DEVICE}3", button = 1 }}
down = {{ device = "{DEVICE}3", button = 2 }}
clicks = 20

[[stepped_axis]]
id = "sa2"
name = "Strength"
up = {{ device = "{DEVICE}3", button = 3 }}
down = {{ device = "{DEVICE}3", button = 4 }}
clicks = 20

[[stack]]
from = {{ device = "{DEVICE}1", axis = "x" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "x" }}
[[stack.action]]
saturation = {{ vjoy = 1, axis = "x" }}
max = 40
by = {{ stepped_axis = "sa2" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "x" }}
curve = {{ expo = 0.5 }}

[[stack]]
from = {{ device = "{DEVICE}1", axis = "y" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "y" }}
[[stack.action]]
saturation = {{ vjoy = 1, axis = "y" }}
saturation_preset = "Strong"
by = {{ device = "{DEVICE}2", axis = "z" }}

[[stack]]
from = {{ device = "{DEVICE}1", axis = "z" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "z" }}
"#
    ))
    .unwrap()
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

fn vjoy(axis: Axis) -> AxisTarget {
    VJoyAxis {
        device: VJoyId(1),
        axis,
    }
    .into()
}

/// A stack's saturations: output, maximum, what moves it.
fn on(p: &Profile, input: InputRef) -> Vec<(AxisTarget, u8, Option<InputRef>)> {
    let s = p.stack_index(stack(input)).unwrap();
    (p.stacks[s].actions.iter().filter_map(Saturation::of))
        .map(|x| (x.target.clone(), x.max, x.by))
        .collect()
}

fn strong() -> SaturationPreset {
    SaturationPreset {
        id: preset_store::new_id(),
        name: "Strong".into(),
        max: 60,
    }
}

fn presets(list: Vec<SaturationPreset>) -> Presets {
    Presets {
        saturations: Store::new(list),
        ..Presets::default()
    }
}

#[test]
fn a_file_says_it_and_takes_it_back() {
    let p = profile();
    let again = parse_profile(&write_profile(&p)).unwrap();
    assert_eq!(again, p);
    assert_eq!(
        on(&p, axis(1, Axis::X)),
        [(vjoy(Axis::X), 40, Some(stepped_input(1)))]
    );
    // What moves it counts as the profile's.
    assert!(p.devices().contains(&axis(2, Axis::Z).device));
    let text = write_profile(&p);
    let refused = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        let e = parse_profile(&text.replace(from, to)).unwrap_err();
        e.to_string()
    };
    assert!(refused("max = 40", "max = 80").contains("5 to 75"));
    assert!(refused("max = 40", "max = 40\ninvert = true").contains("nothing else"));
    let own = format!("by = {{ device = \"{DEVICE}1\", axis = \"x\" }}");
    assert!(refused("by = { stepped_axis = \"sa2\" }", &own).contains("another axis"));
    let button = format!("by = {{ device = \"{DEVICE}2\", button = 1 }}");
    assert!(refused("by = { stepped_axis = \"sa2\" }", &button).contains("`by` is"));
    assert!(refused("saturation = { vjoy = 1, axis = \"x\" }\n", "").contains("go with"));
    // Its knob's axis not there any more (a stack brought back): moved by nothing, never refused.
    let gone = text.replace(
        "by = { stepped_axis = \"sa2\" }",
        "by = { stepped_axis = \"sa8\" }",
    );
    assert_eq!(
        on(&parse_profile(&gone).unwrap(), axis(1, Axis::X))[0].2,
        None
    );
    // A preset's file.
    let preset = strong();
    let text = crate::config::write_saturation_preset(&preset);
    assert_eq!(
        crate::config::parse_saturation_preset(&text).unwrap(),
        preset
    );
}

#[test]
fn a_preset_holds_the_maximum_and_the_profile_what_moves_it_once() {
    let (x, y, z) = (axis(1, Axis::X), axis(1, Axis::Y), axis(1, Axis::Z));
    let mut p = profile();
    let preset = strong();
    assert_eq!(
        mount(&mut p, &presets(vec![preset.clone()])),
        Vec::<String>::new()
    );
    let knob = axis(2, Axis::Z);
    assert_eq!(on(&p, y), [(vjoy(Axis::Y), 60, Some(knob))]);
    // Z gets one, then the preset: its knob comes with it.
    p.edit_stack(stack(z), StackEdit::Add(NewAction::Saturation(0)))
        .unwrap();
    assert_eq!(on(&p, z), [(vjoy(Axis::Z), MAX_DEFAULT, None)]);
    let edit = |p: &mut Profile, input, change: &dyn Fn(&mut Saturation)| {
        let s = p.stack_index(stack(input)).unwrap();
        let n = (p.stacks[s].actions.iter()).position(|a| Saturation::of(a).is_some());
        let mut action = p.stacks[s].actions[n.unwrap()].clone();
        change(Saturation::of_mut(&mut action).unwrap());
        p.edit_stack(
            stack(input),
            StackEdit::Replace(n.unwrap(), Box::new(action)),
        )
    };
    let load = |s: &mut Saturation| {
        s.preset = Some(PresetLink::of(&preset));
        s.max = preset.max;
    };
    edit(&mut p, z, &load).unwrap();
    assert_eq!(on(&p, z), [(vjoy(Axis::Z), 60, Some(knob))]);
    // Moved by another one from any of them: on all; X's own is left alone.
    let other = stepped_input(0);
    edit(&mut p, z, &|s| s.by = Some(other)).unwrap();
    assert_eq!(on(&p, y)[0].2, Some(other));
    assert_eq!(on(&p, x)[0].2, Some(stepped_input(1)));
    assert_eq!(p.moved_by(other).len(), 2);
    // Cleared: on all.
    edit(&mut p, y, &|s| s.by = None).unwrap();
    assert_eq!(on(&p, z)[0].2, None);
    // Detached, it keeps both as its own.
    edit(&mut p, y, &|s| s.by = Some(other)).unwrap();
    edit(&mut p, y, &|s| s.preset = None).unwrap();
    edit(&mut p, y, &|s| s.by = Some(knob)).unwrap();
    assert_eq!(on(&p, y), [(vjoy(Axis::Y), 60, Some(knob))]);
    assert_eq!(on(&p, z)[0].2, Some(other));
    // Never moved by itself, nor by a button.
    assert_eq!(
        edit(&mut p, y, &|s| s.by = Some(y)),
        Err(StackEditError::DoesNotFit)
    );
    // The preset edited, then deleted: its content follows, then stays.
    preset_store::update(
        &mut p,
        &SaturationPreset {
            max: 20,
            ..preset.clone()
        },
    );
    assert_eq!(on(&p, z)[0].1, 20);
    assert_eq!(preset_store::delete(&mut p, &preset), 1);
    assert_eq!(on(&p, z), [(vjoy(Axis::Z), 20, Some(other))]);
}

/// Missing on this PC, or with nothing that moves it: the axis is as its curve is.
#[test]
fn a_missing_preset_leaves_the_axis_to_its_curve() {
    let mut p = profile();
    assert_eq!(mount(&mut p, &Presets::default()).len(), 1);
    let s = p.saturations().find(|s| s.preset.is_some()).unwrap();
    near(s.strength(1.0), 0.0);
    assert_eq!(
        crate::go::missing_saturation_presets(&p, &Presets::default()).len(),
        1
    );
    // Its link is still in the file, with its knob.
    let text = write_profile(&p);
    assert!(text.contains("saturation_preset = \"Strong\""), "{text}");
    assert_eq!(parse_profile(&text).unwrap().saturations().count(), 2);
}

/// Two linked ones in a file edited by hand, each with its knob: the first says it.
#[test]
fn a_file_with_two_knobs_for_one_preset_keeps_the_first() {
    let text = write_profile(&profile()).replace("max = 40", "saturation_preset = \"Strong\"");
    let mut p = parse_profile(&text).unwrap();
    mount(&mut p, &presets(vec![strong()]));
    let by: Vec<_> = p.saturations().map(|s| s.by).collect();
    assert_eq!(by, [Some(stepped_input(1)); 2]);
}

#[test]
fn it_goes_with_the_last_curve_of_its_output_and_follows_it() {
    let x = axis(1, Axis::X);
    let mut p = profile();
    // A second one on the same output, or on no axis output: not from here.
    let again = p.edit_stack(stack(x), StackEdit::Add(NewAction::Saturation(0)));
    assert_eq!(again, Err(StackEditError::DoesNotFit));
    // One curve left: it stays.
    p.edit_stack(stack(x), StackEdit::Remove(2)).unwrap();
    assert_eq!(on(&p, x).len(), 1);
    // The output changed: it follows.
    let to = VJoyAxis {
        device: VJoyId(1),
        axis: Axis::Rx,
    };
    p.edit_stack(stack(x), StackEdit::AxisOutput { action: 0, to })
        .unwrap();
    assert_eq!(on(&p, x)[0].0, vjoy(Axis::Rx));
    p.swap_vjoy(VJoyId(1), VJoyId(2));
    assert_eq!(on(&p, x)[0].0.vjoy_device(), Some(VJoyId(2)));
    // The last curve deleted: the stack with it, no saturation left alone.
    p.edit_stack(stack(x), StackEdit::Remove(0)).unwrap();
    assert_eq!(p.stack_index(stack(x)), None);
    // The whole output at once.
    let mut p = profile();
    p.edit_stack(stack(x), StackEdit::RemoveOutput(1)).unwrap();
    assert_eq!(p.stack_index(stack(x)), None);
}

/// Deleting the knob's axis: what it moved stays, moved by nothing; the others are renumbered.
#[test]
fn deleting_the_knobs_axis_leaves_it_moved_by_nothing() {
    let x = axis(1, Axis::X);
    let mut p = profile();
    p.delete_stepped(0).unwrap();
    assert_eq!(on(&p, x)[0].2, Some(stepped_input(0)));
    p.delete_stepped(0).unwrap();
    assert_eq!(on(&p, x), [(vjoy(Axis::X), 40, None)]);
    let again = parse_profile(&write_profile(&p)).unwrap();
    assert_eq!(on(&again, x)[0].2, None);
}

/// A device removed and brought back: its saturations with their knobs, linked ones as the profile says now.
#[test]
fn a_parked_stack_brings_its_knob_back() {
    let mut p = profile();
    let store = presets(vec![strong()]);
    mount(&mut p, &store);
    let device = axis(1, Axis::X).device;
    let (rest, parked) = crate::park::park(&p, device, "2026-12-25");
    assert_eq!(rest.saturations().count(), 0);
    assert_eq!(crate::park::read_elsewhere(&p, axis(2, Axis::Z).device), 1);
    let mut back = crate::park::bring_back(&rest, &parked, &[]).unwrap();
    mount(&mut back, &store);
    assert_eq!(on(&back, axis(1, Axis::X)), on(&p, axis(1, Axis::X)));
    assert_eq!(on(&back, axis(1, Axis::Y)), on(&p, axis(1, Axis::Y)));
}

/// A device removed from the profile stays out when another saturation is edited, even one with a new knob; picked again, it's
/// back.
#[test]
fn a_removed_knobs_device_comes_back_only_when_picked() {
    let (x, y, knob) = (axis(1, Axis::X), axis(1, Axis::Y), axis(2, Axis::Z));
    let p = profile();
    let set = |p: &mut Profile, input, change: &dyn Fn(&mut Saturation)| {
        let s = p.stack_index(stack(input)).unwrap();
        let n = (p.stacks[s].actions.iter()).position(|a| Saturation::of(a).is_some());
        let mut action = p.stacks[s].actions[n.unwrap()].clone();
        change(Saturation::of_mut(&mut action).unwrap());
        let edit = StackEdit::Replace(n.unwrap(), Box::new(action));
        p.edit_stack(stack(input), edit).unwrap();
    };
    let (mut p, _) = crate::park::park(&p, knob.device, "2026-12-25");
    assert!(!p.members().contains(&knob.device));
    // Another one's maximum, then its knob; its own maximum.
    set(&mut p, x, &|s| s.max = 50);
    set(&mut p, x, &|s| s.by = Some(stepped_input(0)));
    set(&mut p, y, &|s| s.max = 50);
    assert!(
        !p.members().contains(&knob.device),
        "it came back by itself"
    );
    assert_eq!(
        on(&p, y)[0].2,
        Some(knob),
        "still moved by it, once it's back"
    );
    // Picked: in the profile, wanted at Switch on.
    set(&mut p, x, &|s| s.by = Some(knob));
    let listed = p.device_list.iter().find(|d| d.id == knob.device);
    assert!(listed.is_some_and(|d| !d.optional));
}

/// A device whose last own mapping goes stays in the profile while a saturation, a merge or a stepped axis reads it,
/// whatever takes the mapping: its deletion, its mode's, "Use {parent}'s stack", "Remove". One nothing reads leaves, as
/// before.
#[test]
fn a_device_still_read_stays_when_its_last_mapping_goes() {
    let text = |read: &str| {
        format!(
            r#"
format = 1
[profile]
name = "t"
next_id = 9

[[mode]]
id = "m1"
name = "Trim"
{read}

[[stack]]
from = {{ device = "{DEVICE}1", axis = "x" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "x" }}
[[stack.action]]
saturation = {{ vjoy = 1, axis = "x" }}
max = 40
BY

[[stack]]
from = {{ device = "{DEVICE}2", button = 5 }}
mode = "m1"
[[stack.action]]
to = {{ vjoy = 1, button = 5 }}
"#
        )
    };
    let knob = format!("by = {{ device = \"{DEVICE}2\", axis = \"z\" }}");
    let merge = format!(
        "[[merge]]\nid = \"mg2\"\nname = \"Both\"\nfrom = [{{ device = \"{DEVICE}1\", axis = \"y\" }}, \
         {{ device = \"{DEVICE}2\", axis = \"z\" }}]\nhow = \"max\"\n"
    );
    let stepped = format!(
        "[[stepped_axis]]\nid = \"sa3\"\nname = \"S\"\nup = {{ device = \"{DEVICE}2\", button = 1 }}\n\
         down = {{ device = \"{DEVICE}2\", button = 2 }}\nclicks = 20\n"
    );
    let theirs = axis(2, Axis::Z).device;
    let button = InputRef {
        device: theirs,
        control: Control::Button(5),
    };
    let mode = ModeId(1);
    for (what, read, by, stays) in [
        ("a knob", "", knob.as_str(), true),
        ("a merge", merge.as_str(), "", true),
        ("a stepped axis", stepped.as_str(), "", true),
        ("nothing", "", "", false),
    ] {
        let p = parse_profile(&text(read).replace("BY", by))
            .unwrap_or_else(|e| panic!("{what}: {e:?}"));
        assert!(p.members().contains(&theirs), "{what}");
        let mut deleted = p.clone();
        let at = StackAt {
            mode,
            input: button,
            block: 0,
        };
        deleted.edit_stack(at, StackEdit::Remove(0)).unwrap();
        let mut without_mode = p.clone();
        without_mode.delete_mode(mode).unwrap();
        // "Use {parent}'s stack" with none up there, "Remove" on a button its device lost.
        let mut parents = p.clone();
        parents.use_parent_stack(button, mode).unwrap();
        let mut lost = p.clone();
        assert_eq!(lost.remove_input(button), 1);
        for (door, after) in [
            ("deleted", deleted),
            ("its mode", without_mode),
            ("the parent's", parents),
            ("lost", lost),
        ] {
            assert_eq!(after.members().contains(&theirs), stays, "{what}, {door}");
            let again = parse_profile(&write_profile(&after)).unwrap();
            assert_eq!(
                again.members().contains(&theirs),
                stays,
                "{what}, {door}, read again"
            );
        }
        // Removed on purpose: out, whatever reads it.
        let (out, _) = crate::park::park(&p, theirs, "2026-12-25");
        assert!(!out.members().contains(&theirs), "{what}");
    }
}

fn key(n: u16) -> crate::screen::DeviceScreen {
    crate::screen::DeviceScreen {
        device: axis(2, Axis::Z).device,
        screen: crate::screen::ScreenId::Button(n),
    }
}

/// The key each axis's saturation shows on, X's, Y's then Z's.
fn keys(p: &Profile) -> Vec<Option<u16>> {
    (p.saturations())
        .map(|s| s.screen.as_ref()?.on?.screen.number())
        .collect()
}

fn change(p: &mut Profile, input: InputRef, edit: &dyn Fn(&mut Saturation)) {
    let s = p.stack_index(stack(input)).unwrap();
    let n = (p.stacks[s].actions.iter()).position(|a| Saturation::of(a).is_some());
    let mut action = p.stacks[s].actions[n.unwrap()].clone();
    edit(Saturation::of_mut(&mut action).unwrap());
    let edit = StackEdit::Replace(n.unwrap(), Box::new(action));
    p.edit_stack(stack(input), edit).unwrap();
}

fn show(n: u16) -> impl Fn(&mut Saturation) {
    move |s| s.screen = Some(Box::new(Screen::built_in(key(n), "Strength")))
}

/// X on its own, Y and Z on "Strong".
fn two_linked() -> (Profile, SaturationPreset) {
    let mut p = profile();
    let preset = strong();
    mount(&mut p, &presets(vec![preset.clone()]));
    let z = axis(1, Axis::Z);
    p.edit_stack(stack(z), StackEdit::Add(NewAction::Saturation(0)))
        .unwrap();
    change(&mut p, z, &|s| s.load(&preset));
    (p, preset)
}

/// The key is the preset's in the profile: picked, moved, lit or taken off on one axis, it is on all. An axis of its own is left alone.
#[test]
fn a_presets_key_is_the_same_on_all_its_axes() {
    let (mut p, strong) = two_linked();
    let (y, z) = (axis(1, Axis::Y), axis(1, Axis::Z));
    assert_eq!(keys(&p), [None; 3], "a new one has none");
    change(&mut p, z, &show(12));
    assert_eq!(keys(&p), [None, Some(12), Some(12)]);
    change(&mut p, y, &|s| {
        let screen = s.screen.as_mut().unwrap();
        screen.background = Some(crate::led::Color::OFF);
        screen.light.off = vec![crate::profile::LedLine::Show {
            targets: vec![crate::profile::LedTarget::THIS_KEY],
            show: crate::led::LedState::Solid(crate::led::Color::rgb(1, 2, 3)),
        }];
    });
    let all: Vec<_> = p.saturations().map(|s| s.screen.clone()).collect();
    assert_eq!(all[1], all[2]);
    let screen = all[1].as_ref().unwrap();
    assert_eq!(screen.light.off.len(), 1);
    assert_eq!(screen.background, None, "a key has its light");
    // In the file on each, and back.
    let text = write_profile(&p);
    assert_eq!(
        text.matches("name = \"Strength\", leds").count(),
        2,
        "{text}"
    );
    let mut again = parse_profile(&text).unwrap();
    mount(&mut again, &presets(vec![strong]));
    assert_eq!(again, p);
    change(&mut p, y, &|s| s.screen = None);
    assert_eq!(keys(&p), [None; 3]);
}

/// Another preset loaded: the key it had stays with the preset it leaves (or goes), that preset's comes (G36). Cancel: as it was.
#[test]
fn another_preset_brings_its_own_key() {
    let (mut p, strong) = two_linked();
    let (x, y, z) = (axis(1, Axis::X), axis(1, Axis::Y), axis(1, Axis::Z));
    change(&mut p, x, &show(14));
    let gunner = SaturationPreset {
        id: preset_store::new_id(),
        name: "Gunner".into(),
        max: 20,
    };
    // Nobody else on it here: no key.
    let original = p.stacks[0].actions[1].clone();
    change(&mut p, x, &|s| s.load(&gunner));
    assert_eq!(keys(&p), [None; 3]);
    assert_eq!(on(&p, x)[0].2, Some(stepped_input(1)), "its own knob");
    p.edit_stack(stack(x), StackEdit::Restore(1, Box::new(original)))
        .unwrap();
    assert_eq!(keys(&p), [Some(14), None, None]);
    // One with a key, then back to one without.
    change(&mut p, y, &show(12));
    change(&mut p, x, &|s| s.load(&strong));
    assert_eq!(keys(&p), [Some(12); 3]);
    change(&mut p, z, &|s| s.load(&gunner));
    assert_eq!(keys(&p), [Some(12), Some(12), None]);
    change(&mut p, z, &|s| s.load(&strong));
    assert_eq!(keys(&p), [Some(12); 3]);
}

/// Deleted, the key goes for all of them, one alone included; each keeps the maximum and the knob (G35). Detached or found in the
/// archive, the same.
#[test]
fn a_deleted_presets_key_goes_for_all() {
    let (mut p, strong) = two_linked();
    change(&mut p, axis(1, Axis::Y), &show(12));
    change(&mut p, axis(1, Axis::X), &show(14));
    let linked = p.clone();
    let knob = Some(axis(2, Axis::Z));
    let kept = |p: &Profile| {
        assert_eq!(keys(p), [Some(14), None, None]);
        for a in [Axis::Y, Axis::Z] {
            assert_eq!(on(p, axis(1, a)), [(vjoy(a), 60, knob)]);
        }
    };
    assert_eq!(preset_store::delete(&mut p, &strong), 2);
    kept(&p);
    let mut p = linked.clone();
    assert_eq!(preset_store::detach_all(&mut p, &strong), 2);
    kept(&p);
    let mut p = linked;
    let archive = Presets {
        saturations: Store::with_deleted(Vec::new(), vec![("strong".into(), strong)]),
        ..Presets::default()
    };
    assert!(mount(&mut p, &archive).is_empty());
    kept(&p);
}

/// "Save as preset": the axis's own key becomes the preset's.
#[test]
fn a_saved_presets_key_is_the_axiss() {
    let mut p = profile();
    change(&mut p, axis(1, Axis::X), &show(14));
    let id = preset_store::new_id();
    let store = Store::<SaturationPreset>::default();
    let mine = preset_store::save_as(&mut p, 0, 1, id, "Mine", &store).unwrap();
    assert_eq!(keys(&p), [Some(14), None]);
    change(&mut p, axis(1, Axis::Y), &|s| s.load(&mine));
    assert_eq!(keys(&p), [Some(14); 2]);
}

/// A device removed and brought back brings the key back to its preset; by hand, the first one says it.
#[test]
fn a_parked_stack_and_a_file_bring_the_key_back() {
    let (mut p, strong) = two_linked();
    let store = presets(vec![strong]);
    change(&mut p, axis(1, Axis::Y), &show(12));
    let (rest, parked) = crate::park::park(&p, axis(1, Axis::X).device, "2027-01-01");
    let mut back = crate::park::bring_back(&rest, &parked, &[]).unwrap();
    mount(&mut back, &store);
    assert_eq!(keys(&back), keys(&p));
    // Said once, for both.
    let text = write_profile(&p);
    let line = text.lines().find(|l| l.starts_with("screen = ")).unwrap();
    let once = text.replacen(&format!("{line}\n"), "", 1);
    let mut p = parse_profile(&once).unwrap();
    assert_eq!(keys(&p), [None, None, Some(12)]);
    mount(&mut p, &store);
    assert_eq!(keys(&p), [None, Some(12), Some(12)]);
}

/// One key in one mode: a preset's axes are one, an axis and a merge it's in too; anything else there is a second (G27).
#[test]
fn a_presets_axes_and_a_merge_are_one_on_a_key() {
    use crate::merge_edit::MergeSpec;
    let (mut p, _) = two_linked();
    let (x, y) = (axis(1, Axis::X), axis(1, Axis::Y));
    change(&mut p, y, &show(12));
    assert!(p.screen_clashes().is_empty());
    change(&mut p, x, &show(14));
    let both = MergeSpec {
        name: "Both".into(),
        from: [x, axis(3, Axis::X)],
        how: crate::profile::MergeHow::Max,
    };
    p.create_merge(both, Some(x)).unwrap();
    assert_eq!(keys(&p).iter().filter(|k| **k == Some(14)).count(), 2);
    assert!(p.screen_clashes().is_empty(), "its copy on the merge");
    change(&mut p, x, &show(12));
    let clashes = p.screen_clashes();
    assert_eq!(clashes.len(), 1);
    assert_eq!(clashes[0].inputs, [x, y], "the preset's once");
}

#[test]
fn a_files_built_in_screen_is_checked() {
    let (mut p, _) = two_linked();
    change(&mut p, axis(1, Axis::X), &show(14));
    let text = write_profile(&p);
    let refused = |from: &str, to: &str| {
        assert!(text.contains(from), "{from} in {text}");
        let e = parse_profile(&text.replace(from, to)).unwrap_err();
        e.to_string()
    };
    assert!(!text.contains("value ="), "{text}");
    let name = "name = \"Strength\" }";
    assert!(refused(name, "value = \"input\" }").contains("shows the amount"));
    assert!(refused(name, "text = \"Fire\" }").contains("shows the amount"));
    let on = format!("on = {{ device = \"{DEVICE}2\", button = 14 }}, ");
    assert!(refused(&on, "").contains("says the key"));
    let strip = format!("on = {{ device = \"{DEVICE}2\", strip = \"left\", part = \"top\" }}, ");
    let p =
        parse_profile(&text.replace(&on, &(strip + "background = \"blue\", stays_ms = 5000, ")));
    let p = p.unwrap();
    assert_eq!(parse_profile(&write_profile(&p)).unwrap(), p);
}
