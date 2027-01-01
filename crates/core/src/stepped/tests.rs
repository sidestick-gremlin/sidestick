use super::*;
use crate::config::{parse_profile, write_profile};
use crate::merge_edit::MergeSpec;
use crate::profile::{MergeHow, zone_of};

fn button(device: u128, n: u16) -> InputRef {
    InputRef {
        device: DeviceId(uuid::Uuid::from_u128(device)),
        control: Control::Button(n),
    }
}

fn spec(name: &str) -> SteppedSpec {
    SteppedSpec {
        name: name.into(),
        up: button(1, 28),
        down: button(1, 27),
        reset: Some(button(1, 21)),
        clicks: 100,
    }
}

/// Button 28 with a stack of its own, a Ground mode, a stick.
fn profile() -> Profile {
    parse_profile(
        r#"
format = 1
[profile]
name = "t"

[[mode]]
id = "m1"
name = "Ground"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 28 }
[[stack.action]]
to = { vjoy = 1, button = 28 }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000002", axis = "y" }
[[stack.action]]
to = { vjoy = 1, axis = "y" }
"#,
    )
    .unwrap()
}

#[test]
fn the_clicks_land_on_the_same_places_from_anywhere() {
    // Up to the end and back: the exact middle again, for every step the user can pick.
    for clicks in CLICKS {
        let mut v = 0.0;
        for _ in 0..clicks {
            v = step(v, clicks, 1);
        }
        assert_eq!(v, 1.0, "{clicks}: stops at the end");
        for _ in 0..clicks.div_ceil(2) {
            v = step(v, clicks, -1);
        }
        assert_eq!(v, 0.0, "{clicks}: back to the middle");
        for _ in 0..clicks {
            v = step(v, clicks, -1);
        }
        assert_eq!(v, -1.0, "{clicks}: the other end");
    }
    // A step changed from 2 % to 20 %: 36 % stays until a click, then goes to the next place that way.
    assert_eq!(step(0.36, 10, 0), 0.36);
    assert!((step(0.36, 10, 1) - 0.4).abs() < 1e-9);
    assert!((step(0.36, 10, -1) - 0.2).abs() < 1e-9);
    // Several at once, and past the end.
    assert!((step(0.0, 100, 5) - 0.1).abs() < 1e-9);
    assert_eq!(step(0.9, 100, 60), 1.0);
}

#[test]
fn its_ids_are_nobody_elses() {
    for i in [0, 1, 65_535] {
        let input = stepped_input(i);
        assert_eq!(stepped_of(input), Some(i));
        assert_eq!((merge_of(input), zone_of(input)), (None, None));
        assert!(input.device.is_virtual() && !input.device.is_game());
        assert_eq!(stepped_of(merge_input(i)), None);
    }
    assert_eq!(stepped_index(DeviceId::ZONES), None);
}

#[test]
fn a_new_one_is_on_everywhere_with_an_empty_stack() {
    let mut p = profile();
    let i = p.create_stepped(spec("Pitch trim")).unwrap();
    let stack = p.stacks.last().unwrap();
    assert_eq!(
        (stack.input, stack.mode),
        (stepped_input(i), ModeId::DEFAULT)
    );
    assert!(stack.actions.is_empty());
    for mode in [ModeId::DEFAULT, ModeId(1)] {
        for b in [28, 27, 21] {
            assert_eq!(p.shown_input(button(1, b), mode), stepped_input(i));
        }
        // The button's own stack is kept, and doesn't run.
        assert_eq!(p.overridden(mode), [0]);
    }
    // Its device drives what it drives.
    assert_eq!(p.sources(stepped_input(i)).len(), 3);
    assert!(p.devices().contains(&button(1, 1).device));
    assert_eq!(p.validate(), []);
}

#[test]
fn off_in_a_mode_its_buttons_are_plain_again() {
    let mut p = profile();
    let i = p.create_stepped(spec("Pitch trim")).unwrap();
    p.set_stepped(i, ModeId(1), false).unwrap();
    assert_eq!(p.stepped[i].modes, [(ModeId(1), false)]);
    assert_eq!(p.shown_input(button(1, 28), ModeId(1)), button(1, 28));
    assert_eq!(p.overridden(ModeId(1)), [2], "its own stack");
    // As its parent says: nothing kept.
    p.set_stepped(i, ModeId(1), true).unwrap();
    assert!(p.stepped[i].modes.is_empty());
    assert_eq!(
        p.set_stepped(i, ModeId(9), true),
        Err(SteppedError::NoSuchMode)
    );
    // The mode deleted: its switch goes with it.
    p.set_stepped(i, ModeId(1), false).unwrap();
    p.delete_mode(ModeId(1)).unwrap();
    assert!(p.stepped[i].modes.is_empty());
}

/// EDGE_CASES T21: what set it stays and sets nothing; what sets one after it still does.
#[test]
fn deleted_the_buttons_that_set_it_stay() {
    use crate::set_axis::SetAxis;
    let mut p = profile();
    let first = p.create_stepped(spec("First")).unwrap();
    let mut second = spec("Second");
    (second.up, second.down, second.reset) = (button(1, 31), button(1, 32), None);
    let second = p.create_stepped(second).unwrap();
    let set = |i| SetAxis {
        axis: Some(stepped_input(i)),
        to: 21.0,
    };
    let rows = vec![set(first).into(), set(second).into()];
    let actions = [
        ActionKind::Cycle { rows },
        ActionKind::SetAxis(set(first)),
        ActionKind::SetAxis(set(second)),
    ];
    p.stacks.push(Stack {
        input: button(1, 9),
        mode: ModeId::DEFAULT,
        actions: actions.map(crate::profile::Action::new).into(),
        when: Default::default(),
    });
    p.delete_stepped(first).unwrap();
    let left: Vec<_> = (p.stacks.last().unwrap().actions.iter())
        .flat_map(|a| a.kind.axes_set().map(|s| s.axis))
        .collect();
    let second = Some(stepped_input(0));
    assert_eq!(left, [None, second, None, second]);
    assert_eq!(p.validate(), []);
}

#[test]
fn what_it_cant_be() {
    let mut p = profile();
    let mut refused = |change: &dyn Fn(&mut SteppedSpec), why| {
        let mut s = spec("Trim");
        change(&mut s);
        let before = p.clone();
        assert_eq!(p.create_stepped(s), Err(why));
        assert_eq!(p, before);
    };
    refused(&|s| s.name = "  ".into(), SteppedError::BadName);
    refused(&|s| s.down = s.up, SteppedError::SameButton);
    refused(&|s| s.reset = Some(s.down), SteppedError::SameButton);
    refused(&|s| s.clicks = 9, SteppedError::BadStep);
    refused(&|s| s.clicks = 401, SteppedError::BadStep);
    refused(
        &|s| s.up.control = Control::Axis(Axis::X),
        SteppedError::NotAButton,
    );
    refused(
        &|s| s.up = crate::profile::zone_input(0),
        SteppedError::NotAButton,
    );
    let i = p.create_stepped(spec("Trim")).unwrap();
    let mut other = spec("trim");
    assert_eq!(p.create_stepped(other.clone()), Err(SteppedError::BadName));
    other.name = "Heading".into();
    assert_eq!(
        p.create_stepped(other.clone()),
        Err(SteppedError::InAnother)
    );
    // Editing it, its own name and buttons are its own.
    other.clicks = 40;
    p.edit_stepped(i, other).unwrap();
    assert_eq!(
        (p.stepped[i].name.as_str(), p.stepped[i].clicks),
        ("Heading", 40)
    );
    assert_eq!(p.edit_stepped(7, spec("x")), Err(SteppedError::NoSuchAxis));
}

#[test]
fn the_file_reads_back_the_same() {
    let mut p = profile();
    let i = p.create_stepped(spec("Pitch trim")).unwrap();
    p.set_stepped(i, ModeId(1), false).unwrap();
    // The stick, trimmed: a merge reading it.
    let stick = p.stacks[1].input;
    let merge = MergeSpec {
        name: "Trimmed".into(),
        from: [stick, stepped_input(i)],
        how: MergeHow::Max,
    };
    p.create_merge(merge, Some(stick)).unwrap();
    let text = write_profile(&p);
    assert!(text.contains("[[stepped_axis]]"), "{text}");
    assert_eq!(parse_profile(&text).unwrap(), p, "{text}");
    // Its buttons show the merge's stack then.
    assert_eq!(
        p.shown_input(button(1, 28), ModeId::DEFAULT),
        merge_input(0)
    );
    // The merge is the stick's and the knob's.
    assert_eq!(p.sources(merge_input(0)).len(), 4);
    let vjoy = p.vjoy_of(button(1, 1).device);
    assert!(vjoy.contains(&crate::output::VJoyId(1)));
}

#[test]
fn a_file_with_a_wrong_one_is_refused() {
    let base = write_profile(&profile());
    let axis = |up: &str, down: &str, more: &str| {
        format!(
            "{base}\n[[stepped_axis]]\nid = \"sa7\"\nname = \"Trim\"\nup = {{ {up} }}\ndown = {{ {down} }}\n{more}"
        )
    };
    const B: &str = "device = \"00000000-0000-0000-0000-000000000001\", button = 1";
    const C: &str = "device = \"00000000-0000-0000-0000-000000000001\", button = 2";
    const X: &str = "device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\"";
    assert!(parse_profile(&axis(B, C, "clicks = 100\n")).is_ok());
    for (text, says) in [
        (axis(B, C, "clicks = 5\n"), "10 to 400"),
        (axis(B, B, "clicks = 100\n"), "different buttons"),
        (axis(B, X, "clicks = 100\n"), "needs a button"),
        (
            axis(B, "zone = \"z1\"", "clicks = 100\n"),
            "device's button only",
        ),
        (axis(B, C, "clicks = 100\nmodes = { m9 = false }\n"), "m9"),
        (
            axis(
                B,
                C,
                "clicks = 100\n\n[[stack]]\nfrom = { stepped_axis = \"sa8\" }\n",
            ),
            "no stepped axis",
        ),
        (
            axis(
                B,
                C,
                "clicks = 100\n\n[[stack]]\nfrom = { stepped_axis = \"sa7\", button = 1 }\n",
            ),
            "by its ID only",
        ),
    ] {
        let e = parse_profile(&text).unwrap_err().to_string();
        assert!(e.contains(says), "{says}: {e}");
    }
}

#[test]
fn deleting_one_gives_its_buttons_back_and_renumbers_the_others() {
    let mut p = profile();
    p.create_stepped(spec("One")).unwrap();
    let mut two = spec("Two");
    (two.up, two.down, two.reset) = (button(1, 30), button(1, 29), None);
    p.create_stepped(two).unwrap();
    let stick = p.stacks[1].input;
    let merge = |name: &str, i| MergeSpec {
        name: name.into(),
        from: [stick, stepped_input(i)],
        how: MergeHow::Max,
    };
    // A merge on the second: it follows it.
    p.create_merge(merge("Trimmed", 1), Some(stick)).unwrap();
    p.delete_stepped(0).unwrap();
    assert_eq!(p.merges[0].from, [stick, stepped_input(0)]);
    assert_eq!(p.stepped[0].name, "Two");
    assert_eq!(p.shown_input(button(1, 28), ModeId::DEFAULT), button(1, 28));
    assert_eq!(p.validate(), []);
    // The one merged: its merge goes too, the stick on its own stack again.
    p.delete_stepped(0).unwrap();
    assert!(p.merges.is_empty() && p.stepped.is_empty());
    assert_eq!(p.stacks, profile().stacks);
}
