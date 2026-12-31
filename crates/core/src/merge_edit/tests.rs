use super::*;
use crate::condition::{Gone, Reads};
use crate::config::{parse_profile, write_profile};
use crate::input::{Axis, DeviceId};
use crate::profile::zone_of;

const LEFT: &str = "00000000-0000-0000-0000-000000000002";
const RIGHT: &str = "00000000-0000-0000-0000-000000000003";

fn axis(dev: &str, a: Axis) -> InputRef {
    InputRef {
        device: DeviceId(dev.parse().unwrap()),
        control: Control::Axis(a),
    }
}

fn left() -> InputRef {
    axis(LEFT, Axis::Z)
}

fn right() -> InputRef {
    axis(RIGHT, Axis::Z)
}

/// Two toe brakes, each one-sided on vJoy 1 Rz (the right one wins, C10), the right one with a zone; a Ground
/// mode under Default.
fn profile() -> Profile {
    let text = format!(
        r#"
format = 1
[profile]
name = "t"

[[mode]]
id = "m1"
name = "Ground"

[[stack]]
from = {{ device = "{LEFT}", axis = "z" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "rz" }}
range = "one-sided"

[[stack]]
from = {{ device = "{RIGHT}", axis = "z" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "rz" }}
range = "one-sided"
[[stack.action]]
zone = {{ id = "z2", name = "Hard", in = [90, 100] }}
"#
    );
    parse_profile(&text).unwrap()
}

fn spec(how: MergeHow) -> MergeSpec {
    MergeSpec {
        name: "Brakes".into(),
        from: [left(), right()],
        how,
    }
}

/// The stacks of `input`, in profile order.
fn of(p: &Profile, input: InputRef) -> Vec<&Stack> {
    p.stacks.iter().filter(|s| s.input == input).collect()
}

#[test]
fn a_new_merge_copies_the_stack_that_drives_and_keeps_both() {
    let mut p = profile();
    let before = p.clone();
    let i = p.create_merge(spec(MergeHow::Max), Some(right())).unwrap();
    assert_eq!(i, 0);
    // The axes keep their own stacks; the merge has a copy of the right one's, right after it.
    assert_eq!(of(&p, left()), of(&before, left()));
    assert_eq!(of(&p, right()), of(&before, right()));
    assert_eq!(p.stacks[2].input, merge_input(0));
    assert_eq!(p.stacks[2].actions[0], p.stacks[1].actions[0]);
    // Its zone is its own copy, with no stack (the original has none either).
    assert_eq!(p.zone_names(), ["Hard", "Hard (Brakes)"]);
    assert_ne!(
        p.zones[0].id, p.zones[1].id,
        "a merge's copy is a new zone, with an ID of its own (Z11 b)"
    );
    assert!(matches!(p.stacks[2].actions[1].kind, ActionKind::Zone(z) if z.zone == 1));
    assert!(p.merges[0].one_sided);
    // Both brakes stay in the profile: the merge shows on them.
    assert!(p.members().contains(&left().device) && p.members().contains(&right().device));
    // The axes' own stacks are overridden.
    assert_eq!(p.overridden(ModeId::DEFAULT), vec![0, 1]);
    assert!(p.validate().is_empty());
    let again = parse_profile(&write_profile(&p)).unwrap();
    assert_eq!(again.merges, p.merges);
    assert_eq!(again.stacks.len(), 3);
}

/// Started from an axis with no stack, the other one with actions: the user's choice, after the GUI's question:
/// one empty stack, overriding both. With no choice, the stack of the one that has some.
#[test]
fn the_kept_axis_without_a_stack_starts_empty_and_no_choice_takes_the_others() {
    let mut p = profile();
    p.stacks.retain(|s| s.input != right());
    let mut chosen = p.clone();
    chosen
        .create_merge(spec(MergeHow::Max), Some(right()))
        .unwrap();
    let merge = of(&chosen, merge_input(0));
    assert_eq!(merge.len(), 1);
    assert!(merge[0].actions.is_empty() && merge[0].mode == ModeId::DEFAULT);
    assert_eq!(chosen.overridden(ModeId::DEFAULT), vec![0]);
    assert!(chosen.validate().is_empty());
    let again = parse_profile(&write_profile(&chosen)).unwrap();
    assert_eq!((again.stacks, again.merges), (chosen.stacks, chosen.merges));
    p.create_merge(spec(MergeHow::Max), None).unwrap();
    let merge = of(&p, merge_input(0));
    assert_eq!(merge.len(), 1);
    assert_eq!(merge[0].actions, p.stacks[0].actions);
    assert_eq!(p.overridden(ModeId::DEFAULT), vec![0]);
}

#[test]
fn unmerge_gives_both_axes_their_own_stacks_back() {
    let mut p = profile();
    let before = p.clone();
    p.create_merge(spec(MergeHow::CenterSplit), Some(left()))
        .unwrap();
    // An edit on the merge's stack goes with it.
    let m = p
        .stacks
        .iter()
        .position(|s| s.input == merge_input(0))
        .unwrap();
    p.stacks[m].actions.clear();
    p.unmerge(0).unwrap();
    assert_eq!(p.stacks, before.stacks);
    assert_eq!(p.zones, before.zones);
    assert!(p.merges.is_empty());
}

#[test]
fn unmerge_drops_the_merges_own_zones_and_renumbers_the_next_merge() {
    let mut p = profile();
    p.create_merge(spec(MergeHow::Max), Some(right())).unwrap();
    // A zone of the merge's own, with its stack.
    let m = p
        .stacks
        .iter()
        .position(|s| s.input == merge_input(0))
        .unwrap();
    let mut zone = p.stacks[m].actions[1].clone();
    let ActionKind::Zone(z) = &mut zone.kind else {
        panic!()
    };
    z.zone = 2;
    let id = p.new_id();
    p.zones.push(crate::profile::ZoneName {
        id,
        name: "Merged".into(),
        unit: None,
    });
    p.stacks[m].actions.push(zone);
    p.stacks.push(Stack {
        input: crate::profile::zone_input(2),
        mode: ModeId::DEFAULT,
        actions: Vec::new(),
        when: Default::default(),
    });
    let mut s = spec(MergeHow::Max);
    s.name = "Sticks".into();
    s.from = [axis(LEFT, Axis::X), axis(RIGHT, Axis::X)];
    // Neither axis has a stack: it starts with an empty one.
    p.create_merge(s, None).unwrap();
    assert!(p.validate().is_empty());
    p.unmerge(0).unwrap();
    assert_eq!(
        p.zone_names(),
        ["Hard"],
        "the merge's zones go, the axis's own stays"
    );
    assert!(
        p.stacks
            .iter()
            .all(|s| s.input != crate::profile::zone_input(1))
    );
    assert_eq!(p.merges[0].name, "Sticks");
    assert_eq!(of(&p, merge_input(0)).len(), 1);
    assert!(p.validate().is_empty());
}

#[test]
fn edit_merge_keeps_every_axis_stack() {
    let mut p = profile();
    let throttle = axis(LEFT, Axis::Y);
    p.stacks.push(Stack {
        input: throttle,
        mode: ModeId::DEFAULT,
        actions: p.stacks[0].actions.clone(),
        when: Default::default(),
    });
    p.create_merge(spec(MergeHow::Max), Some(right())).unwrap();
    let mut s = spec(MergeHow::Max);
    s.from[0] = throttle;
    p.edit_merge(0, s).unwrap();
    assert_eq!(of(&p, throttle).len(), 1);
    assert_eq!(p.merges[0].from[0], throttle);
    assert_eq!(p.merges[0].how, MergeHow::Max);
    // The throttle's own stack is overridden now, the left brake's runs again.
    let t = p.stacks.iter().position(|s| s.input == throttle).unwrap();
    assert!(p.overridden(ModeId::DEFAULT).contains(&t));
    assert!(!p.overridden(ModeId::DEFAULT).contains(&0));
}

#[test]
fn the_switch_unmerges_a_mode_and_its_children_follow() {
    let mut p = profile();
    let id = p.new_id();
    p.modes.push(crate::profile::Mode {
        id,
        name: "Taxi".into(),
        parent: ModeId(1),
        color: None,
    });
    p.create_merge(spec(MergeHow::Max), Some(right())).unwrap();
    let (ground, taxi) = (ModeId(1), ModeId(2));
    let state = |p: &Profile, mode| p.merge_state(0, &p.lens(mode));
    assert_eq!(state(&p, taxi), MergeState::Merged, "merged everywhere");
    p.set_merged(0, ground, false).unwrap();
    assert_eq!(p.merges[0].modes, vec![(ground, false)]);
    assert_eq!(state(&p, ground), MergeState::Unmerged);
    assert_eq!(state(&p, taxi), MergeState::Unmerged, "inherited");
    assert_eq!(state(&p, ModeId::DEFAULT), MergeState::Merged);
    // In Ground the merge's stack (from Default) doesn't run; in Default the axes' own don't.
    let merge_stack = p
        .stacks
        .iter()
        .position(|s| s.input == merge_input(0))
        .unwrap();
    assert_eq!(p.overridden(ground), vec![merge_stack]);
    assert_eq!(p.overridden(ModeId::DEFAULT), vec![0, 1]);
    // Merged again in the grandchild, written and read back by mode name.
    p.set_merged(0, taxi, true).unwrap();
    assert_eq!(state(&p, taxi), MergeState::Merged);
    let text = write_profile(&p);
    assert!(text.contains("modes = { m1 = false, m3 = true }"), "{text}");
    assert_eq!(parse_profile(&text).unwrap().merges, p.merges);
    // Back to what the parent says: the entry goes; the child keeps what it said.
    p.set_merged(0, ground, true).unwrap();
    assert_eq!(p.merges[0].modes, vec![(taxi, true)]);
    p.set_merged(0, taxi, true).unwrap();
    assert!(p.merges[0].modes.is_empty());
    assert_eq!(
        p.set_merged(0, ModeId(9), false),
        Err(MergeError::NoSuchMode)
    );
    assert!(p.validate().is_empty());
}

#[test]
fn a_switch_on_an_unknown_mode_is_a_load_error() {
    let text = write_profile(&{
        let mut p = profile();
        p.create_merge(spec(MergeHow::Max), None).unwrap();
        p.set_merged(0, ModeId(1), false).unwrap();
        p
    });
    let bad = text.replace("m1 = false", "m9 = false");
    assert!(parse_profile(&bad).is_err());
}

/// One copy, in Default: the kept axis's stack in a child mode isn't copied; once merged, that mode shows the merge's
/// inherited stack, the axis's own kept and overridden.
#[test]
fn a_new_merge_copies_the_default_stack_only() {
    let mut p = profile();
    let ground = ModeId(1);
    p.copy_inherited(right(), ground).unwrap();
    p.create_merge(spec(MergeHow::Max), Some(right())).unwrap();
    let merge = of(&p, merge_input(0));
    assert_eq!(merge.len(), 1);
    assert_eq!(merge[0].mode, ModeId::DEFAULT);
    let own_ground = p
        .stacks
        .iter()
        .position(|s| s.input == right() && s.mode == ground)
        .unwrap();
    assert!(p.overridden(ground).contains(&own_ground));
    // Both axes without a stack in Default: the merge starts empty there.
    let mut empty = profile();
    empty.stacks.clear();
    empty.create_merge(spec(MergeHow::Max), None).unwrap();
    assert_eq!(of(&empty, merge_input(0)).len(), 1);
}

/// "New stack" and "Copy" on a merged axis go to the merge, no question (T9); switched off
/// there, they go to the axis.
#[test]
fn new_stack_on_a_merged_axis_goes_to_the_merge() {
    let mut p = profile();
    p.create_merge(spec(MergeHow::Max), Some(right())).unwrap();
    let ground = ModeId(1);
    let here = |p: &Profile, input| {
        p.stacks
            .iter()
            .filter(|s| s.input == input && s.mode == ground)
            .count()
    };
    p.new_stack_here(left(), ground).unwrap();
    assert_eq!((here(&p, merge_input(0)), here(&p, left())), (1, 0));
    assert_eq!(p.merge_state(0, &p.lens(ground)), MergeState::Merged);
    let mut off = profile();
    off.create_merge(spec(MergeHow::Max), Some(right()))
        .unwrap();
    off.set_merged(0, ground, false).unwrap();
    off.copy_inherited(left(), ground).unwrap();
    assert_eq!((here(&off, merge_input(0)), here(&off, left())), (0, 1));
}

#[test]
fn the_engine_skips_the_overridden_stacks() {
    use crate::eval::{InputState, evaluate};
    use crate::input::InputValue;
    use crate::output::{VJoyAxis, VJoyId};
    let mut p = profile();
    // The left brake on vJoy 1 X now, the right one on Rz; merged, the merge's copy of the left one's drives X.
    let ActionKind::Axis {
        target: crate::profile::AxisTarget::VJoy(target),
        ..
    } = &mut p.stacks[0].actions[0].kind
    else {
        panic!()
    };
    target.axis = Axis::X;
    p.create_merge(spec(MergeHow::Max), Some(left())).unwrap();
    let inputs: InputState = [
        (left(), InputValue::Axis(-1.0)),
        (right(), InputValue::Axis(1.0)),
    ]
    .into_iter()
    .collect();
    let out = evaluate(&p, &inputs);
    let vaxis = |axis| VJoyAxis {
        device: VJoyId(1),
        axis,
    };
    // The right brake's own stack doesn't run: Rz rests (one-sided, -1) although the brake is fully pushed;
    // X gets the merge: the right brake fully pushed.
    assert_eq!(out.axes[&vaxis(Axis::Rz)], -1.0);
    assert_eq!(out.axes[&vaxis(Axis::X)], 1.0);
    // Unmerged: both run again.
    p.unmerge(0).unwrap();
    let out = evaluate(&p, &inputs);
    assert_eq!(out.axes[&vaxis(Axis::Rz)], 1.0);
    assert_eq!(out.axes[&vaxis(Axis::X)], -1.0);
}

#[test]
fn one_each_way_reads_centered() {
    let mut p = profile();
    p.create_merge(spec(MergeHow::CenterSplit), Some(left()))
        .unwrap();
    let s = p.stacks.iter().find(|s| s.input == merge_input(0)).unwrap();
    let ActionKind::Axis { setup, .. } = &s.actions[0].kind else {
        panic!()
    };
    assert_eq!(setup.range, AxisRange::Centered);
    // Back to "the one pushed furthest": one-sided again.
    p.edit_merge(0, spec(MergeHow::Max)).unwrap();
    let s = p.stacks.iter().find(|s| s.input == merge_input(0)).unwrap();
    let ActionKind::Axis { setup, .. } = &s.actions[0].kind else {
        panic!()
    };
    assert_eq!(setup.range, AxisRange::OneSided);
}

#[test]
fn bad_merges_are_refused() {
    let mut p = profile();
    let mut s = spec(MergeHow::Max);
    s.name = " ".into();
    assert_eq!(p.create_merge(s, None), Err(MergeError::BadName));
    let mut s = spec(MergeHow::Max);
    s.from = [left(), left()];
    assert_eq!(p.create_merge(s, None), Err(MergeError::SameAxis));
    let mut s = spec(MergeHow::Max);
    s.from[1] = InputRef {
        device: right().device,
        control: Control::Button(1),
    };
    assert_eq!(p.create_merge(s, None), Err(MergeError::NotAnAxis));
    p.create_merge(spec(MergeHow::Max), None).unwrap();
    let mut s = spec(MergeHow::Max);
    s.name = "Other".into();
    s.from[1] = axis(RIGHT, Axis::X);
    assert_eq!(
        p.create_merge(s.clone(), None),
        Err(MergeError::InAnotherMerge)
    );
    s.from[0] = axis(LEFT, Axis::X);
    s.name = "brakes".into();
    assert_eq!(p.create_merge(s, None), Err(MergeError::BadName));
}

#[test]
fn a_merge_zone_read_by_a_condition_goes_and_comes_back_by_name() {
    // C13: Delete merge is never refused; a condition reading one of the merge's zones keeps its name, and a merge
    // bringing a zone of that name back reads it again. (A merge itself is read through its zones only.)
    let mut p = profile();
    p.create_merge(spec(MergeHow::Max), Some(right())).unwrap();
    let m = p
        .stacks
        .iter()
        .position(|s| s.input == merge_input(0))
        .unwrap();
    let z = p.stacks[m]
        .actions
        .iter()
        .find_map(|a| match &a.kind {
            ActionKind::Zone(z) => Some(z.zone),
            _ => None,
        })
        .unwrap();
    let (id, name) = (p.zones[z].id, p.zones[z].name.clone());
    p.stacks[0].when.list.push(crate::condition::Condition {
        input: Reads::Input(crate::profile::zone_input(z)),
        test: crate::condition::Test::Held,
        not: false,
    });
    p.unmerge(0).unwrap();
    assert!(p.merges.is_empty());
    let gone = Reads::Gone(Gone {
        id,
        name: name.clone(),
    });
    assert_eq!(p.stacks[0].when.list[0].input, gone);
    assert_eq!(p.broken_conditions().len(), 1);
    // Saved and read back: still broken, by name.
    let back = parse_profile(&write_profile(&p)).unwrap();
    assert_eq!(back.stacks[0].when.list[0].input, gone);
    p.create_merge(spec(MergeHow::Max), Some(right())).unwrap();
    let again = p.zone_named(&name).unwrap();
    assert_eq!(
        p.stacks[0].when.list[0].input,
        Reads::Input(crate::profile::zone_input(again))
    );
    assert!(p.broken_conditions().is_empty());
}

#[test]
fn two_axes_of_one_device_merge() {
    let mut p = profile();
    let mut s = spec(MergeHow::Max);
    s.from = [axis(LEFT, Axis::X), axis(LEFT, Axis::Y)];
    p.stacks.retain(|s| s.input != left());
    p.create_merge(s, Some(axis(LEFT, Axis::X))).unwrap();
    assert_eq!(p.device_list.len(), 1, "the device listed once");
    assert!(p.validate().is_empty());
}

/// A tiny random source (xorshift), seeded: the same run every time, no dependency.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// Thousands of random merges, edits, unmerges, switches and stack edits (the most complex stack
/// management so far). After every edit that's made: the profile passes its check, writes and reads back the
/// same, and the engine runs it. A merge undone at once gives back the stacks and zones as they were.
#[test]
fn random_sequences_keep_the_profile_sound() {
    use crate::eval::{InputState, evaluate};
    use crate::input::InputValue;
    use crate::stack_edit::{NewAction, NewZoneAction, StackAt, StackEdit};
    let axes = [
        left(),
        right(),
        axis(LEFT, Axis::X),
        axis(LEFT, Axis::Y),
        axis(RIGHT, Axis::X),
    ];
    let hows = [MergeHow::CenterSplit, MergeHow::Max, MergeHow::Max];
    let modes = [ModeId::DEFAULT, ModeId(1)];
    // Steps that left a broken condition: the test must make some (C13).
    let mut broken_seen = 0;
    for seed in 1..=60u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut p = profile();
        for step in 0..60 {
            let before = p.clone();
            let pick = |rng: &mut Rng| axes[rng.below(axes.len())];
            let spec = |rng: &mut Rng, n: usize| MergeSpec {
                name: format!("M{}", n),
                from: [pick(rng), pick(rng)],
                how: hows[rng.below(3)],
            };
            let what = rng.below(9);
            let made = match what {
                0 => {
                    let n = rng.below(4);
                    let s = spec(&mut rng, n);
                    let keep = Some(s.from[rng.below(2)]);
                    let made = p.create_merge(s, keep);
                    // Undone at once: everything back.
                    if let Ok(i) = made {
                        let mut undone = p.clone();
                        undone.unmerge(i).unwrap();
                        // The broken conditions the merge's zones fixed by name are broken again, with those
                        // zones' IDs (the last they read): only the IDs differ.
                        assert_eq!(
                            without_gone_ids(undone.stacks),
                            without_gone_ids(before.stacks.clone()),
                            "seed {seed} step {step}"
                        );
                        assert_eq!(undone.zones, before.zones, "seed {seed} step {step}");
                    }
                    made.is_ok()
                }
                1 if !p.merges.is_empty() => {
                    let i = rng.below(p.merges.len());
                    let n = rng.below(4);
                    let s = spec(&mut rng, n);
                    p.edit_merge(i, s).is_ok()
                }
                2 if !p.merges.is_empty() => p.unmerge(rng.below(p.merges.len())).is_ok(),
                3 if !p.merges.is_empty() => {
                    let i = rng.below(p.merges.len());
                    // A switch said in a mode: stored only when it differs from the parent (a child keeps
                    // what it said, even once its parent says the same).
                    let mode = modes[rng.below(2)];
                    let made = p.set_merged(i, mode, rng.below(2) == 0).is_ok();
                    for &(_, on) in p.merges[i].modes.iter().filter(|(m, _)| *m == mode) {
                        let parent = p
                            .mode_parent(mode)
                            .is_none_or(|m| p.merge_state(i, &p.lens(m)) == MergeState::Merged);
                        assert_ne!(
                            on, parent,
                            "seed {seed} step {step}: a switch equal to its parent"
                        );
                    }
                    made && p != before
                }
                7 if !p.stacks.is_empty() && !p.zones.is_empty() => {
                    // A condition reading a zone, on a stack or one of its actions: what's deleted later breaks it
                    // (C13).
                    let (input, test) = (
                        zone_input(rng.below(p.zones.len())),
                        crate::condition::Test::Held,
                    );
                    let c = crate::condition::Condition {
                        input: Reads::Input(input),
                        test,
                        not: rng.below(2) == 0,
                    };
                    let s = rng.below(p.stacks.len());
                    let a = rng.below(p.stacks[s].actions.len() + 1);
                    match p.stacks[s].actions.get_mut(a) {
                        Some(action) => action.when.list.push(c),
                        None => p.stacks[s].when.list.push(c),
                    }
                    true
                }
                8 => {
                    let mut inputs: Vec<InputRef> = axes.to_vec();
                    inputs.extend((0..p.merges.len()).map(merge_input));
                    let input = inputs[rng.below(inputs.len())];
                    p.use_parent_stack(input, ModeId(1)).is_ok()
                }
                _ => {
                    // A stack edit, on an axis or a merge, in a mode.
                    let mut inputs: Vec<InputRef> = axes.to_vec();
                    inputs.extend((0..p.merges.len()).map(merge_input));
                    let at = StackAt {
                        mode: modes[rng.below(2)],
                        input: inputs[rng.below(inputs.len())],
                        block: 0,
                    };
                    let edit = match rng.below(3) {
                        0 => StackEdit::Add(NewAction::AxisOutput),
                        1 => StackEdit::Add(NewAction::Zone(NewZoneAction::VJoyButton)),
                        _ => StackEdit::Remove(rng.below(3)),
                    };
                    p.edit_stack(at, edit).is_ok()
                }
            };
            if !made {
                // A refused edit leaves the profile as it was.
                assert_eq!(
                    p, before,
                    "seed {seed} step {step}: refused edit {what} changed it"
                );
                continue;
            }
            assert!(
                p.validate().is_empty(),
                "seed {seed} step {step} (edit {what}): {:?}",
                p.validate()
            );
            let again = parse_profile(&write_profile(&p))
                .unwrap_or_else(|e| panic!("seed {seed} step {step} (edit {what}): {e:?}"));
            assert_eq!(
                again.stacks.len(),
                p.stacks.len(),
                "seed {seed} step {step}"
            );
            assert_eq!(again.merges, p.merges, "seed {seed} step {step}");
            // Conditions: read back the same (broken ones by name), every live one on a zone or merge that
            // exists, no broken one whose name exists again (C13).
            let conditions = |p: &Profile| {
                p.conditions()
                    .map(|(_, c)| {
                        let input = match &c.input {
                            Reads::Input(i) => match (zone_of(*i), merge_of(*i)) {
                                (Some(z), _) => format!("zone {}", p.zones[z]),
                                (_, Some(m)) => format!("merge {}", p.merges[m].name),
                                _ => format!("{i:?}"),
                            },
                            Reads::Gone(g) => format!("gone {g:?}"),
                        };
                        (input, c.test, c.not)
                    })
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                conditions(&again),
                conditions(&p),
                "seed {seed} step {step} (edit {what})"
            );
            broken_seen += usize::from(!p.broken_conditions().is_empty());
            for (at, c) in p.conditions() {
                match &c.input {
                    Reads::Input(i) => assert!(
                        zone_of(*i).is_none_or(|z| z < p.zones.len())
                            && merge_of(*i).is_none_or(|m| m < p.merges.len()),
                        "seed {seed} step {step} (edit {what}): {at:?} reads nothing"
                    ),
                    Reads::Gone(g) => {
                        let known = p.zones.iter().any(|z| z.name.eq_ignore_ascii_case(&g.name));
                        assert!(
                            !known,
                            "seed {seed} step {step} (edit {what}): {at:?} not relinked"
                        );
                    }
                }
            }
            let inputs: InputState = axes
                .iter()
                .map(|i| (*i, InputValue::Axis(rng.below(201) as f64 / 100.0 - 1.0)))
                .collect();
            evaluate(&p, &inputs);
            // One rule: in each mode, the stacks the engine skips for a merge are exactly `overridden`, the ones the
            // check and the device view leave out.
            for mode in modes {
                let mut state = crate::modes::ModeState::new(ModeId::DEFAULT);
                state.hard(mode);
                let runs = crate::eval::modes::effective_stacks(&p, Some(&state));
                let overridden = p.overridden(mode);
                let expected: Vec<bool> = (0..p.stacks.len())
                    .map(|s| {
                        let in_charge = p
                            .inherited_from(p.stacks[s].input, mode)
                            .is_some_and(|(_, at)| at.contains(&s));
                        in_charge && !overridden.contains(&s)
                    })
                    .collect();
                assert_eq!(
                    runs, expected,
                    "seed {seed} step {step} (edit {what}) {mode:?}"
                );
            }
        }
    }
    assert!(
        broken_seen > 50,
        "only {broken_seen} steps with a broken condition"
    );
}

fn without_gone_ids(mut stacks: Vec<Stack>) -> Vec<Stack> {
    for s in &mut stacks {
        for w in std::iter::once(&mut s.when).chain(s.actions.iter_mut().map(|a| &mut a.when)) {
            for c in &mut w.list {
                if let Reads::Gone(g) = &mut c.input {
                    g.id = crate::profile::ItemId::default();
                }
            }
        }
    }
    stacks
}

/// A merge switched off in a game state's config (a config is a mode): read through its lens and
/// the engine's order alike, written back by its ID.
#[test]
fn a_config_switches_a_merge_as_a_mode_does() {
    let mut p = profile();
    let id = p.new_id();
    p.game_states.push(crate::profile::GameState {
        mode: crate::profile::Mode {
            id,
            name: "Turret".into(),
            parent: ModeId::DEFAULT,
            color: None,
        },
        used_for: Vec::new(),
    });
    let turret = ModeId::game_state(0);
    p.create_merge(spec(MergeHow::Max), Some(right())).unwrap();
    p.set_merged(0, turret, false).unwrap();
    assert_eq!(p.merge_state(0, &p.lens(turret)), MergeState::Unmerged);
    assert_eq!(
        p.merge_state(0, &p.lens(ModeId::DEFAULT)),
        MergeState::Merged
    );
    let text = write_profile(&p);
    assert_eq!(parse_profile(&text).unwrap().merges, p.merges, "{text}");
}

/// Two levers nothing maps yet, merged: at rest at their low end by their calibration, and so is what the merge drives.
#[test]
fn a_new_merge_of_unmapped_levers_rests_low() {
    use crate::stack_edit::{NewAction, StackAt, StackEdit};
    let here = |l, r| ThisPc {
        rests: [
            (left().device, [(Axis::Z, l)].into()),
            (right().device, [(Axis::Z, r)].into()),
        ]
        .into(),
        ..ThisPc::default()
    };
    let merged = |p: &Profile, how, here: &ThisPc| {
        let mut p = p.clone();
        let i = p.create_merge_here(spec(how), None, here).unwrap();
        let at = StackAt {
            mode: ModeId::DEFAULT,
            input: merge_input(i),
            block: 0,
        };
        if of(&p, at.input)[0].actions.is_empty() {
            p.edit_stack_here(at, StackEdit::Add(NewAction::AxisOutput), here)
                .unwrap();
        }
        match &of(&p, at.input)[0].actions[0].kind {
            ActionKind::Axis { setup, .. } => (p.merges[i].one_sided, setup.range),
            other => panic!("{other:?}"),
        }
    };
    let levers = here(Rest::Low, Rest::Low);
    let mut empty = profile();
    empty.stacks.clear();
    empty.zones.clear();
    assert_eq!(
        merged(&empty, MergeHow::Max, &levers),
        (true, AxisRange::OneSided)
    );
    assert_eq!(
        merged(&empty, MergeHow::Max, &levers),
        (true, AxisRange::OneSided)
    );
    // Two pedals, one each way: a rudder.
    let rudder = merged(&empty, MergeHow::CenterSplit, &levers);
    assert_eq!(rudder.1, AxisRange::Centered);
    // A stick's axis among them: centered, as with nothing known.
    let stick = here(Rest::Low, Rest::Middle);
    assert_eq!(
        merged(&empty, MergeHow::Max, &stick),
        (false, AxisRange::Centered)
    );
    assert!(!merged(&empty, MergeHow::Max, &ThisPc::default()).0);
    // Mapped centered before the calibration: read as it was.
    let mut before = profile();
    for a in before.stacks.iter_mut().flat_map(|s| &mut s.actions) {
        if let ActionKind::Axis { setup, .. } = &mut a.kind {
            setup.range = AxisRange::Centered;
        }
    }
    assert_eq!(
        merged(&before, MergeHow::Max, &levers),
        (false, AxisRange::Centered)
    );
}

/// "Both added" is gone (T18): a profile that has one loads without it, as after "Delete merge". Its stacks and its zones go in every
/// mode, its axes run their own again, a condition on its zone is broken (C13). The other merges stay.
#[test]
fn a_both_added_merge_is_taken_out_as_the_profile_loads() {
    let mut p = profile();
    let i = p.create_merge(spec(MergeHow::Max), Some(right())).unwrap();
    let mut other = spec(MergeHow::CenterSplit);
    other.name = "Rudder".into();
    other.from = [axis(LEFT, Axis::X), axis(RIGHT, Axis::X)];
    p.create_merge(other, None).unwrap();
    let mode = crate::profile::ModeId(1);
    p.copy_inherited(merge_input(i), mode).unwrap();
    let zone = (p.zones.iter()).position(|z| z.name != "Hard").unwrap();
    let on_zone = format!(
        "\n[[stack]]\nfrom = {{ device = \"{LEFT}\", button = 1 }}\nwhen = [{{ zone = \"z{}\" }}]\n[[stack.action]]\n\
         to = {{ vjoy = 1, button = 1 }}\n",
        p.zones[zone].id.0
    );
    let text = write_profile(&p) + &on_zone;
    let kept = parse_profile(&text).unwrap();
    assert_eq!((kept.merges.len(), kept.broken_conditions().len()), (2, 0));
    assert_eq!(text.matches("how = \"max\"").count(), 1);
    let now = parse_profile(&text.replace("how = \"max\"", "how = \"sum\"")).unwrap();
    let mut wanted = kept;
    wanted.unmerge(0).unwrap();
    assert_eq!(now, wanted);
    assert_eq!(now.merges.len(), 1);
    assert_eq!(now.merges[0].name, "Rudder");
    assert_eq!(now.broken_conditions().len(), 1);
    assert_eq!(
        now.overridden(mode),
        Vec::<usize>::new(),
        "their own stacks run"
    );
    let again = write_profile(&now);
    assert!(!again.contains("sum"), "{again}");
    assert_eq!(parse_profile(&again).unwrap(), now);
}
