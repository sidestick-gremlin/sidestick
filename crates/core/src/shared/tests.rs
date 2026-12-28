//! A preset's condition, shared in a profile: the file, the edits, A7 and the evaluator.

use std::time::Duration;

use super::*;
use crate::condition::{Condition, Reads, Test};
use crate::config::{parse_profile, write_profile};
use crate::eval::{Evaluator, InputState};
use crate::input::{Axis, Control, InputRef, InputValue};
use crate::output::{VJoyAxis, VJoyId};
use crate::profile::ModeId;
use crate::stack_edit::{StackAt, StackEdit, StackEditError};

const DEV: &str = "6f0c2b1e-3c55-4d7e-9a43-1a2b3c4d5e6f";

/// X and Y of one stick, each a normal curve then the "Precision" preset linked to `c5`, live while button 1 or 2
/// is held; Z with the normal curve only.
fn linked() -> Profile {
    let axis = |a: &str, linked: bool| {
        let mut s = format!(
            "\n[[stack]]\nfrom = {{ device = \"{DEV}\", axis = \"{a}\" }}\n\n\
             [[stack.action]]\nto = {{ vjoy = 1, axis = \"{a}\" }}\n"
        );
        if linked {
            s += &format!(
                "\n[[stack.action]]\nto = {{ vjoy = 1, axis = \"{a}\" }}\npreset = \"Precision\"\n\
                 shared_condition = \"c5\"\n"
            );
        }
        s
    };
    let text = format!(
        "format = 1\n[profile]\nname = \"t\"\nnext_id = 6\n\n\
         [[shared_condition]]\nid = \"c5\"\npreset = \"Precision\"\n\
         when_any = [\n  {{ device = \"{DEV}\", button = 1 }},\n  {{ device = \"{DEV}\", button = 2 }},\n]\n{}{}{}",
        axis("x", true),
        axis("y", true),
        axis("z", false)
    );
    parse_profile(&text).unwrap()
}

fn input(control: Control) -> InputRef {
    InputRef {
        device: crate::input::DeviceId(DEV.parse().unwrap()),
        control,
    }
}

fn at(control: Control) -> StackAt {
    StackAt {
        mode: ModeId::DEFAULT,
        input: input(control),
        block: 0,
    }
}

fn x() -> StackAt {
    at(Control::Axis(Axis::X))
}

fn y() -> StackAt {
    at(Control::Axis(Axis::Y))
}

fn z() -> StackAt {
    at(Control::Axis(Axis::Z))
}

fn held(n: u16) -> Condition {
    Condition {
        input: Reads::Input(input(Control::Button(n))),
        test: Test::Held,
        not: false,
    }
}

fn any(list: Vec<Condition>) -> Conditions {
    Conditions {
        any: true,
        list,
        ..Default::default()
    }
}

/// Every edit leaves a profile that writes and reads back the same (so it saves).
fn round_trip(p: &Profile) {
    let text = write_profile(p);
    assert_eq!(&parse_profile(&text).unwrap(), p, "{text}");
}

/// A precision curve with the preset, its setup as the editor leaves it.
fn precision(target: Axis) -> Action {
    let mut a = Action::new(ActionKind::Axis {
        setup: Default::default(),
        target: VJoyAxis {
            device: VJoyId(1),
            axis: target,
        }
        .into(),
    });
    a.preset = Some(crate::preset_store::PresetLink::by_name("Precision"));
    a
}

#[test]
fn a_file_link_loads_the_shared_list_on_each_action_and_writes_back_once() {
    let p = linked();
    assert_eq!(p.shared.len(), 1);
    let id = p.shared[0].id;
    assert_eq!(id, ItemId(5));
    assert_eq!(p.linked_to(id), vec![(0, 1), (1, 1)]);
    for s in 0..2 {
        // The copy the evaluator reads, the same as the shared one.
        assert_eq!(p.stacks[s].actions[1].when, p.shared[0].when);
        assert!(p.stacks[s].actions[1].when.any);
    }
    let text = write_profile(&p);
    assert_eq!(text.matches("[[shared_condition]]").count(), 1, "{text}");
    assert_eq!(
        text.matches("shared_condition = \"c5\"").count(),
        2,
        "{text}"
    );
    // The list once, in the shared block: never on an action.
    assert_eq!(text.matches("when_any").count(), 1, "{text}");
    round_trip(&p);
    assert!(p.alone_linked().is_empty());
}

#[test]
fn a_file_with_a_link_and_its_own_conditions_or_a_link_to_nothing_is_refused() {
    let base = |action: &str| {
        format!(
            "format = 1\n[profile]\nname = \"t\"\n\n\
             [[shared_condition]]\nid = \"c5\"\npreset = \"P\"\nwhen = [{{ device = \"{DEV}\", button = 1 }}]\n\n\
             [[stack]]\nfrom = {{ device = \"{DEV}\", axis = \"x\" }}\n\n[[stack.action]]\n{action}\n"
        )
    };
    let err = |action: &str| parse_profile(&base(action)).unwrap_err().to_string();
    let both = err(&format!(
        "to = {{ vjoy = 1, axis = \"x\" }}\nshared_condition = \"c5\"\nwhen = [{{ device = \"{DEV}\", button = 2 }}]"
    ));
    assert!(both.contains("never both"), "{both}");
    let nothing = err("to = { vjoy = 1, axis = \"x\" }\nshared_condition = \"c9\"");
    assert!(nothing.contains("no shared condition \"c9\""), "{nothing}");
    let kind = err("to = { vjoy = 1, axis = \"x\" }\nshared_condition = \"z5\"");
    assert!(kind.contains("isn't a shared condition ID"), "{kind}");
    // A shared condition sharing a number with a zone: one number, one thing (Z11 a).
    let text = base("zone = { id = \"z5\", name = \"High\", in = [90, 100] }");
    let twice = parse_profile(&text).unwrap_err().to_string();
    assert!(twice.contains("has the number 5"), "{twice}");
    // One no action links goes at load.
    let p = parse_profile(&base("to = { vjoy = 1, axis = \"x\" }")).unwrap();
    assert!(p.shared.is_empty());
}

#[test]
fn a_link_on_a_button_action_is_refused() {
    let text = format!(
        "format = 1\n[profile]\nname = \"t\"\n\n\
         [[shared_condition]]\nid = \"c5\"\nwhen = [{{ device = \"{DEV}\", button = 1 }}]\n\n\
         [[stack]]\nfrom = {{ device = \"{DEV}\", button = 3 }}\n\n[[stack.action]]\n\
         to = {{ vjoy = 1, button = 3 }}\nshared_condition = \"c5\"\n"
    );
    let err = parse_profile(&text).unwrap_err().to_string();
    assert!(err.contains("only goes on an axis action"), "{err}");
}

#[test]
fn the_first_condition_on_a_preset_becomes_its_shared_condition() {
    let mut p = linked();
    // Z gets the precision curve after its normal one: no shared condition for "Precision"? There is one: drop
    // it first, to start from a profile without one.
    p.shared.clear();
    p.sync_shared();
    assert!(p.stacks[0].actions[1].shared.is_none());
    p.edit_stack(
        x(),
        StackEdit::When {
            action: Some(1),
            when: Conditions::default(),
        },
    )
    .unwrap();
    p.edit_stack(
        y(),
        StackEdit::When {
            action: Some(1),
            when: Conditions::default(),
        },
    )
    .unwrap();

    let when = any(vec![held(1), held(2)]);
    p.edit_stack(
        x(),
        StackEdit::When {
            action: Some(1),
            when: when.clone(),
        },
    )
    .unwrap();
    assert_eq!(p.shared.len(), 1);
    let s = p.shared[0].clone();
    assert_eq!(
        s.preset.as_ref().map(|l| l.name.as_str()),
        Some("Precision")
    );
    assert_eq!(s.when, when);
    assert_eq!(p.stacks[0].actions[1].shared, Some(s.id));
    assert_eq!(p.stacks[0].actions[1].when, when);
    // Its ID from the counter, never given again.
    assert!(p.next_id > s.id.0);
    // The second axis isn't linked by a condition given by hand: its own (the GUI offers "Same as…").
    p.edit_stack(
        y(),
        StackEdit::When {
            action: Some(1),
            when: any(vec![held(3)]),
        },
    )
    .unwrap();
    assert_eq!(p.stacks[1].actions[1].shared, None);
    assert_eq!(p.shared.len(), 1);
    round_trip(&p);
}

#[test]
fn the_preset_added_after_another_action_is_linked_and_added_first_is_not() {
    let mut p = linked();
    let id = p.shared[0].id;
    // Z: a second curve after the normal one, then the preset loaded in its editor.
    p.stacks[2].actions.push(Action::new(ActionKind::Axis {
        setup: Default::default(),
        target: VJoyAxis {
            device: VJoyId(1),
            axis: Axis::Z,
        }
        .into(),
    }));
    p.edit_stack(z(), StackEdit::Replace(1, Box::new(precision(Axis::Z))))
        .unwrap();
    assert_eq!(p.stacks[2].actions[1].shared, Some(id));
    assert_eq!(p.stacks[2].actions[1].when, p.shared[0].when);
    assert_eq!(p.linked_to(id).len(), 3);
    round_trip(&p);

    // The normal curve itself given the preset (first in its stack): unconditional. The second curve goes first: the
    // same preset twice on one output is refused.
    p.edit_stack(z(), StackEdit::Remove(1)).unwrap();
    p.edit_stack(z(), StackEdit::Replace(0, Box::new(precision(Axis::Z))))
        .unwrap();
    assert_eq!(p.stacks[2].actions[0].shared, None);
    assert!(p.stacks[2].actions[0].when.is_empty());
    // "Same as the other 3 axes": one click.
    p.edit_stack(
        z(),
        StackEdit::Shared {
            action: 0,
            edit: SharedEdit::Link,
        },
    )
    .unwrap();
    assert_eq!(p.stacks[2].actions[0].shared, Some(id));
    // Linked twice: nothing to do.
    let again = p.edit_stack(
        z(),
        StackEdit::Shared {
            action: 0,
            edit: SharedEdit::Link,
        },
    );
    assert_eq!(again, Err(StackEditError::NoSharedCondition));
}

#[test]
fn an_editor_copy_without_the_link_keeps_it_and_cancel_restores_it() {
    let mut p = linked();
    let id = p.shared[0].id;
    // A live edit from an editor that opened before the link was made: the link stays.
    let mut stale = p.stacks[0].actions[1].clone();
    stale.shared = None;
    stale.when = Conditions::default();
    p.edit_stack(x(), StackEdit::Replace(1, Box::new(stale)))
        .unwrap();
    assert_eq!(p.stacks[0].actions[1].shared, Some(id));
    assert_eq!(p.stacks[0].actions[1].when, p.shared[0].when);
    // Detached in its editor (no preset any more): the link stays (it's to the condition, not the preset).
    let mut detached = p.stacks[0].actions[1].clone();
    detached.preset = None;
    p.edit_stack(x(), StackEdit::Replace(1, Box::new(detached)))
        .unwrap();
    assert_eq!(p.stacks[0].actions[1].shared, Some(id));

    // Cancel on an editor opened before the preset was loaded: back to no preset and no link.
    let mut p = linked();
    p.stacks[2].actions.push(Action::new(ActionKind::Axis {
        setup: Default::default(),
        target: VJoyAxis {
            device: VJoyId(1),
            axis: Axis::Z,
        }
        .into(),
    }));
    let original = p.stacks[2].actions[1].clone();
    p.edit_stack(z(), StackEdit::Replace(1, Box::new(precision(Axis::Z))))
        .unwrap();
    assert!(p.stacks[2].actions[1].shared.is_some());
    p.edit_stack(z(), StackEdit::Restore(1, Box::new(original.clone())))
        .unwrap();
    assert_eq!(p.stacks[2].actions[1], original);
}

#[test]
fn editing_it_from_any_linked_action_changes_all_and_emptied_it_goes() {
    let mut p = linked();
    let when = any(vec![held(4)]);
    p.edit_stack(
        y(),
        StackEdit::When {
            action: Some(1),
            when: when.clone(),
        },
    )
    .unwrap();
    assert_eq!(p.shared[0].when, when);
    assert_eq!(p.stacks[0].actions[1].when, when);
    assert_eq!(p.stacks[1].actions[1].when, when);
    round_trip(&p);

    p.edit_stack(
        x(),
        StackEdit::When {
            action: Some(1),
            when: Conditions::default(),
        },
    )
    .unwrap();
    assert!(p.shared.is_empty());
    for stack in &p.stacks[..2] {
        assert_eq!(stack.actions[1].shared, None);
        assert!(stack.actions[1].when.is_empty());
    }
    round_trip(&p);
}

#[test]
fn reordering_or_deleting_never_changes_the_link_and_a_7_says_so() {
    let mut p = linked();
    let id = p.shared[0].id;
    // The precision curve moved before the normal one: still linked, now alone (A7).
    p.edit_stack(x(), StackEdit::Move { from: 1, to: 0 })
        .unwrap();
    assert_eq!(p.stacks[0].actions[0].shared, Some(id));
    assert_eq!(p.alone_linked(), vec![(0, 0)]);
    // Y's normal curve deleted: still linked, alone too.
    p.edit_stack(y(), StackEdit::Remove(0)).unwrap();
    assert_eq!(p.stacks[1].actions[0].shared, Some(id));
    assert_eq!(p.alone_linked(), vec![(0, 0), (1, 0)]);
    round_trip(&p);
    // A disabled normal curve before it drives nothing: alone as well.
    let mut q = linked();
    q.edit_stack(x(), StackEdit::Enable(0, false)).unwrap();
    assert_eq!(q.alone_linked(), vec![(0, 1)]);

    // "Use no condition" on X: unconditional, Y still linked.
    p.edit_stack(
        x(),
        StackEdit::Shared {
            action: 0,
            edit: SharedEdit::Unlink,
        },
    )
    .unwrap();
    assert_eq!(p.stacks[0].actions[0].shared, None);
    assert!(p.stacks[0].actions[0].when.is_empty());
    assert_eq!(p.alone_linked(), vec![(1, 0)]);
    assert_eq!(p.shared.len(), 1);
    // The last link removed with its action: the shared condition goes.
    p.edit_stack(y(), StackEdit::Remove(0)).unwrap();
    assert!(p.shared.is_empty());
    round_trip(&p);
}

#[test]
fn its_own_condition_is_a_copy_that_edits_of_the_shared_one_leave_alone() {
    let mut p = linked();
    let shared = p.shared[0].when.clone();
    p.edit_stack(
        x(),
        StackEdit::Shared {
            action: 1,
            edit: SharedEdit::OwnCopy,
        },
    )
    .unwrap();
    assert_eq!(p.stacks[0].actions[1].shared, None);
    assert_eq!(p.stacks[0].actions[1].when, shared);
    p.edit_stack(
        y(),
        StackEdit::When {
            action: Some(1),
            when: any(vec![held(7)]),
        },
    )
    .unwrap();
    assert_eq!(p.stacks[0].actions[1].when, shared);
    assert_eq!(p.stacks[1].actions[1].when, any(vec![held(7)]));
    round_trip(&p);
    // Not linked any more: nothing to copy.
    let again = p.edit_stack(
        x(),
        StackEdit::Shared {
            action: 1,
            edit: SharedEdit::OwnCopy,
        },
    );
    assert_eq!(again, Err(StackEditError::NoSharedCondition));
}

#[test]
fn deleting_or_renaming_the_preset_keeps_the_links() {
    let mut p = linked();
    let id = p.shared[0].id;
    let preset = crate::preset::Preset::new("Precision", Default::default());
    let presets = |p: &crate::preset::Preset| crate::preset::Presets {
        curves: crate::preset_store::Store::new(vec![p.clone()]),
        ..Default::default()
    };
    assert!(crate::preset::mount(&mut p, &presets(&preset)).is_empty());
    assert_eq!(
        p.shared[0].preset.as_ref().and_then(|l| l.id),
        Some(preset.id),
        "by ID once mounted"
    );
    // A rename touches no profile: the shared condition still finds its preset, by its ID.
    let fine = presets(&preset).curves.rename(preset.id, "Fine").unwrap();
    let before = p.clone();
    assert!(crate::preset::mount(&mut p, &presets(&fine)).is_empty());
    assert_eq!(p, before);
    assert_eq!(
        p.shared_of_preset(&PresetLink::of(&fine)).map(|s| s.id),
        Some(id)
    );
    crate::preset::delete(&mut p, &fine);
    assert_eq!(p.shared[0].preset, None);
    assert_eq!(p.linked_to(id).len(), 2);
    assert_eq!(p.stacks[0].actions[1].was_preset.as_deref(), Some("Fine"));
    round_trip(&p);
}

#[test]
fn a_zone_the_shared_condition_reads_stays_and_follows_a_renumbering() {
    // The shared condition reads zone z3 of the throttle; an earlier zone z2 goes: z3 is renumbered in the shared
    // condition and in its actions' copies alike.
    let text = format!(
        "format = 1\n[profile]\nname = \"t\"\nnext_id = 6\n\n\
         [[shared_condition]]\nid = \"c5\"\npreset = \"Precision\"\nwhen = [{{ zone = \"z3\" }}]\n\n\
         [[stack]]\nfrom = {{ device = \"{DEV}\", axis = \"z\" }}\n\n\
         [[stack.action]]\nzone = {{ id = \"z2\", name = \"Low\", in = [0, 10] }}\n\n\
         [[stack.action]]\nzone = {{ id = \"z3\", name = \"High\", in = [90, 100] }}\n\n\
         [[stack]]\nfrom = {{ device = \"{DEV}\", axis = \"x\" }}\n\n\
         [[stack.action]]\nto = {{ vjoy = 1, axis = \"x\" }}\n\n\
         [[stack.action]]\nto = {{ vjoy = 1, axis = \"x\" }}\npreset = \"Precision\"\nshared_condition = \"c5\"\n"
    );
    let mut p = parse_profile(&text).unwrap();
    p.edit_stack(z(), StackEdit::Remove(0)).unwrap();
    assert_eq!(p.zones.len(), 1);
    let high = Reads::Input(crate::profile::zone_input(0));
    assert_eq!(p.shared[0].when.list[0].input, high);
    assert_eq!(p.stacks[1].actions[1].when.list[0].input, high);
    // Read by the shared condition: the zone stays when its own stack action goes? It's a trigger in use.
    assert!(p.read_by_condition(crate::profile::zone_input(0)));
    round_trip(&p);
}

#[test]
fn the_evaluator_runs_a_linked_action_only_while_the_shared_condition_holds() {
    let mut p = linked();
    // The precision curve on X halves the output, to tell them apart.
    if let ActionKind::Axis { setup, .. } = &mut p.stacks[0].actions[1].kind {
        setup.limit = crate::axis::Limit::new(0.5, 0.5).unwrap();
    }
    let target = VJoyAxis {
        device: VJoyId(1),
        axis: Axis::X,
    };
    let state = |b2: bool| -> InputState {
        [
            (input(Control::Axis(Axis::X)), InputValue::Axis(1.0)),
            (input(Control::Button(1)), InputValue::Button(false)),
            (input(Control::Button(2)), InputValue::Button(b2)),
        ]
        .into_iter()
        .collect()
    };
    let mut e = Evaluator::default();
    let ms = Duration::from_millis;
    assert_eq!(e.step(&p, &state(false), ms(0)).axes[&target], 1.0);
    // Button 2 held: the precision curve takes over (an ease, then there).
    e.step(&p, &state(true), ms(10));
    let there = e.step(&p, &state(true), ms(1000)).axes[&target];
    assert!((there - 0.5).abs() < 1e-9, "{there}");
}

#[test]
fn go_no_go_lists_an_alone_linked_axis_in_yellow_once_per_stack() {
    use crate::go::{Reason, Verdict};
    use crate::level::Level;
    let mut p = linked();
    assert!(crate::go::alone_linked(&p).is_empty());
    p.edit_stack(y(), StackEdit::Remove(0)).unwrap();
    let alone = crate::go::alone_linked(&p);
    assert_eq!(alone.len(), 1);
    assert_eq!(
        alone[0].place,
        (ModeId::DEFAULT, input(Control::Axis(Axis::Y)))
    );
    assert_eq!(alone[0].when, p.shared[0].when);
    let v = Verdict::Go.with_alone_linked(&alone);
    assert_eq!(v, Verdict::GoWithWarnings(vec![Reason::AloneLinked(alone)]));
    assert_eq!(v.level(), Level::Yellow);
    assert!(v.allows(false), "a warning, never a block");
}

#[test]
fn a_shared_condition_emptied_by_a_mode_delete_goes_and_the_profile_loads_again() {
    // Its only entry "mode X active", mode X deleted: the cleanup emptied it, the sync kept the actions linked, then
    // dropped it. Saved `shared_condition = "c5"` with no `[[shared_condition]]`: the reload failed ("no shared
    // condition").
    let mut p = linked();
    let combat = p.add_mode(ModeId::DEFAULT, None, "Combat").unwrap();
    let when = Conditions {
        list: vec![Condition {
            input: Reads::Input(input(Control::Button(1))),
            test: Test::ModeActive(combat),
            not: false,
        }],
        ..Default::default()
    };
    p.edit_stack(
        x(),
        StackEdit::When {
            action: Some(1),
            when: when.clone(),
        },
    )
    .unwrap();
    assert_eq!(p.stacks[1].actions[1].when, when);

    p.delete_mode(combat).unwrap();
    assert!(p.shared.is_empty());
    for stack in &p.stacks[..2] {
        assert_eq!(stack.actions[1].shared, None);
        assert!(stack.actions[1].when.is_empty());
    }
    round_trip(&p);
}

#[test]
fn a_curve_preset_twice_on_one_output_is_refused_on_two_outputs_it_is_fine() {
    // One input can drive two vJoy axes with the same curve, but two actions with the same curve
    // on the same vJoy axis are the same action twice.
    let mut p = linked();
    // X's normal curve (action 0) given "Precision", already on action 1 for vJoy 1 X: refused.
    let mut same = p.stacks[0].actions[0].clone();
    same.preset = p.stacks[0].actions[1].preset.clone();
    assert_eq!(
        p.edit_stack(x(), StackEdit::Replace(0, Box::new(same.clone()))),
        Err(StackEditError::SamePresetTwice)
    );
    // The same, driving vJoy 1 Z instead: another output, fine.
    if let ActionKind::Axis {
        target: crate::profile::AxisTarget::VJoy(target),
        ..
    } = &mut same.kind
    {
        target.axis = Axis::Z;
    }
    p.edit_stack(x(), StackEdit::Replace(0, Box::new(same)))
        .unwrap();
}
