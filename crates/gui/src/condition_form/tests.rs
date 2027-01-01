use super::*;
use crate::model::ZoneRef;
use sidestick_core::input::DeviceId;
use sidestick_core::profile::{ItemId, ModeId};

fn dev() -> DeviceId {
    DeviceId(uuid::Uuid::from_u128(1))
}

fn button(n: u16) -> InputRef {
    InputRef {
        device: dev(),
        control: Control::Button(n),
    }
}

fn hat(n: u8) -> InputRef {
    InputRef {
        device: dev(),
        control: Control::Hat(n),
    }
}

fn x() -> InputRef {
    InputRef {
        device: dev(),
        control: Control::Axis(sidestick_core::input::Axis::X),
    }
}

fn form(when: Conditions) -> ConditionForm {
    let at = StackAt {
        mode: ModeId::DEFAULT,
        input: button(1),
        block: 0,
    };
    ConditionForm::new(at, Some(0), "t".into(), when)
}

/// Zone 0 "Hard" on X, 80 … 100 % of its travel (raw 0.6 … 1).
fn zones() -> Vec<ZoneRef> {
    vec![ZoneRef {
        id: ItemId(1),
        name: "Hard".into(),
        axis: Some(x()),
        range: (0.6, 1.0),
        enabled: true,
    }]
}

fn held(input: InputRef, not: bool) -> Condition {
    Condition {
        input: Reads::Input(input),
        test: Test::Held,
        not,
    }
}

#[test]
fn a_press_adds_a_row_once_and_an_axis_offers_its_zones() {
    let mut f = form(Conditions::default());
    let live = LiveInputs::default();
    assert_eq!(f.picked(button(5), &live), Picked::Added);
    assert_eq!(f.picked(button(5), &live), Picked::Already);
    assert_eq!(f.picked(x(), &live), Picked::Axis);
    assert_eq!(f.axis, Some(x()));
    assert_eq!(f.draft.list.len(), 1);
    // A hat reads the way it's pushed now: down.
    let mut live = LiveInputs::default();
    live.hats.insert(hat(1), HatValue::Direction(18000));
    assert_eq!(f.picked(hat(1), &live), Picked::Added);
    assert_eq!(f.draft.list[1].test, Test::Toward(HatDirection::Down));
    assert_eq!(f.axis, None, "a row added closes the axis's zones");
}

#[test]
fn done_sends_only_a_change_and_drops_any_of_one() {
    let mut f = form(Conditions::default());
    assert_eq!(f.done(), None);
    f.add(button(5), Test::Held);
    f.draft.any = true;
    let Some(StackEdit::When { action, when }) = f.done() else {
        panic!()
    };
    assert_eq!(action, Some(0));
    assert!(!when.any, "ANY of one is ALL of one");
    // Tried, then put back: nothing to send (zone B tried, back to A, nothing lost).
    f.remove(0);
    f.draft.any = false;
    assert_eq!(f.done(), None);
}

#[test]
fn rows_read_live_and_what_cant_be_read_is_off_then_not() {
    let mut live = LiveInputs::default();
    live.buttons.insert(button(5));
    live.axes.insert(x(), 0.9);
    let z = DeviceView {
        zones: zones(),
        ..DeviceView::default()
    };
    assert!(row_holds(&held(button(5), false), &live, &z));
    assert!(row_holds(&held(button(6), true), &live, &z));
    // Off: the zone read on its axis, with the engine's test.
    assert!(row_holds(&held(zone_input(0), false), &live, &z));
    live.axes.insert(x(), 0.2);
    assert!(!row_holds(&held(zone_input(0), false), &live, &z));
    // On: the engine's word, whatever the axis says.
    live.zones_on = Some([0].into());
    assert!(row_holds(&held(zone_input(0), false), &live, &z));
    // A broken condition reads as off, then its `not` (C13).
    let gone = Condition {
        input: Reads::Gone(sidestick_core::condition::Gone {
            id: sidestick_core::profile::ItemId(9),
            name: "Soft".into(),
        }),
        test: Test::Held,
        not: true,
    };
    assert!(row_holds(&gone, &live, &z));
    // ALL / ANY.
    let mut when = Conditions {
        light: Vec::new(),
        light_preset: None,
        light_was_preset: None,
        any: false,
        list: vec![held(button(5), false), held(button(6), false)],
    };
    assert!(!holds(&when, &live, &z));
    when.any = true;
    assert!(holds(&when, &live, &z));
    assert!(holds(&Conditions::default(), &live, &z), "none: always");
}

#[test]
fn a_hat_diagonal_reads_its_first_way_clockwise() {
    assert_eq!(direction(HatValue::Direction(4500)), Some(HatDirection::Up));
    assert_eq!(
        direction(HatValue::Direction(27000)),
        Some(HatDirection::Left)
    );
    assert_eq!(direction(HatValue::Centered), None);
}

#[test]
fn rows_and_the_result_are_worded() {
    let w = Words::english();
    let view = DeviceView {
        devices: vec![crate::model::DeviceTab {
            id: dev(),
            label: "Stick".into(),
            color: sidestick_core::profile::MODE_PALETTE[2],
            used: true,
            buttons: 32,
            hats: 1,
            stacked: vec![Control::Button(5)],
            addon: None,
            signature: None,
            short: String::new(),
        }],
        zones: zones(),
        ..DeviceView::default()
    };
    let row = |input, test, not| Condition {
        input: Reads::Input(input),
        test,
        not,
    };
    let b = row_words(&w, &row(button(5), Test::Held, false), &view);
    assert_eq!(
        (b.place.as_str(), b.color, b.test.as_str()),
        (
            "Stick · Button 5",
            Some(sidestick_core::profile::MODE_PALETTE[2]),
            "held"
        )
    );
    let h = row_words(
        &w,
        &row(hat(1), Test::Toward(HatDirection::Down), true),
        &view,
    );
    assert_eq!(
        (h.place.as_str(), h.test.as_str()),
        ("Stick · Hat 1 ↓", "not held")
    );
    let z = row_words(&w, &row(zone_input(0), Test::Held, false), &view);
    assert_eq!(
        (z.place.as_str(), z.test.as_str()),
        ("Stick · zone Hard", "on")
    );
    let live = LiveInputs::default();
    let when = Conditions {
        light: Vec::new(),
        light_preset: None,
        light_was_preset: None,
        any: false,
        list: vec![held(button(5), false), held(button(6), false)],
    };
    assert_eq!(
        result(&w, &when, &live, &DeviceView::default()),
        (
            "Now: ".into(),
            "false".into(),
            " (all must be true)".into(),
            false
        )
    );
    assert_eq!(
        result(&w, &Conditions::default(), &live, &DeviceView::default()),
        (
            "Now: ".into(),
            "true".into(),
            " (no conditions: always)".into(),
            true
        )
    );
    assert_eq!(zones_of(&view, x()), [0]);
}

/// A stepped axis: where the engine has it while On; in the middle, where it will start, while Off. A merge reading it alike.
#[test]
fn a_stepped_axis_waits_in_the_middle_while_off() {
    let stick = InputRef {
        device: DeviceId(uuid::Uuid::from_u128(1)),
        control: Control::Axis(sidestick_core::input::Axis::Y),
    };
    let trim = sidestick_core::stepped::stepped_input(0);
    let view = DeviceView {
        merges: vec![crate::model::MergeLine {
            name: "Trimmed".into(),
            how: sidestick_core::profile::MergeHow::Max,
            from: [stick, trim],
            breaks: Vec::new(),
            rest: None,
            readings: [None, None],
        }],
        ..DeviceView::default()
    };
    let merge = sidestick_core::profile::merge_input(0);
    let mut live = LiveInputs::default();
    live.axes.insert(stick, 0.5);
    assert_eq!(axis_value(trim, &live, &view), Some(0.0));
    assert_eq!(axis_value(merge, &live, &view), Some(0.5));
    live.zones_on = Some(Default::default());
    assert_eq!(axis_value(trim, &live, &view), None, "its device gone");
    live.axes.insert(trim, 0.75);
    assert_eq!(axis_value(trim, &live, &view), Some(0.75));
    assert_eq!(axis_value(merge, &live, &view), Some(0.75));
}

#[test]
fn a_merges_zone_reads_live_from_its_sources() {
    // The live dot on the "Brakes" merge's zone. Two one-sided brakes, merged by max; the
    // zone over the top 40 % of the merge (raw 0.2 … 1).
    let brake = |n: u8| InputRef {
        device: DeviceId(uuid::Uuid::from_u128(u128::from(n))),
        control: Control::Axis(sidestick_core::input::Axis::X),
    };
    let merge = sidestick_core::profile::merge_input(0);
    let view = DeviceView {
        merges: vec![crate::model::MergeLine {
            name: "Brakes".into(),
            how: sidestick_core::profile::MergeHow::Max,
            from: [brake(1), brake(2)],
            breaks: Vec::new(),
            rest: Some(false),
            readings: [None, None],
        }],
        zones: vec![ZoneRef {
            id: ItemId(1),
            name: "Brakes pressed".into(),
            axis: Some(merge),
            range: (0.2, 1.0),
            enabled: true,
        }],
        ..DeviceView::default()
    };
    let mut live = LiveInputs::default();
    live.axes.insert(brake(1), -1.0);
    live.axes.insert(brake(2), 0.8);
    let v = axis_value(merge, &live, &view).unwrap();
    assert!((v - 0.8).abs() < 1e-9, "the harder brake wins, got {v}");
    assert!(row_holds(&held(zone_input(0), false), &live, &view));
    live.axes.insert(brake(2), -0.5);
    assert!(!row_holds(&held(zone_input(0), false), &live, &view));
    assert_eq!(
        axis_value(merge, &LiveInputs::default(), &view),
        None,
        "both offline"
    );
}

#[test]
fn a_zone_here_runs_to_the_nearest_end_named_after_its_axis() {
    let w = Words::english();
    let mut view = DeviceView::default();
    let mut live = LiveInputs::default();
    let travel = |t: f64| sidestick_core::travel::Travel(t).raw();
    live.axes.insert(x(), travel(60.0));
    let (name, low, high) = zone_here(&w, &view, &live, x(), &[]);
    assert_eq!(
        (name.as_str(), low.0, high.0),
        ("X axis 60-100 %", 60.0, 100.0)
    );
    live.axes.insert(x(), travel(20.0));
    let (_, low, high) = zone_here(&w, &view, &live, x(), &[]);
    assert_eq!((low.0, high.0), (0.0, 20.0), "nearer the low end");
    live.axes.insert(x(), travel(99.0));
    let (_, low, _) = zone_here(&w, &view, &live, x(), &[]);
    assert_eq!(low.0, 95.0, "at least 5 % wide");
    // The name taken: a number added.
    live.axes.insert(x(), travel(60.0));
    view.zones = vec![ZoneRef {
        id: ItemId(1),
        name: "X axis 60-100 %".into(),
        axis: Some(x()),
        range: (0.2, 1.0),
        enabled: true,
    }];
    assert_eq!(zone_here(&w, &view, &live, x(), &[]).0, "X axis 60-100 % 2");
}

/// The zones it made are found by name then kept by ID, never by a place that moves.
#[test]
fn made_zones_and_rows_follow_the_zones_by_id() {
    let zone = |id: u32, name: &str| ZoneRef {
        id: ItemId(id),
        name: name.into(),
        axis: Some(x()),
        range: (0.6, 1.0),
        enabled: true,
    };
    let mut f = form(Conditions {
        light: Vec::new(),
        light_preset: None,
        light_was_preset: None,
        list: vec![held(zone_input(1), false)],
        any: false,
    });
    let mut zones = vec![zone(1, "Low"), zone(2, "Hard")];
    f.follow(&zones);
    // A double-click before the view shows the first: two names, not the same one twice.
    let view = DeviceView {
        zones: zones.clone(),
        ..DeviceView::default()
    };
    let mut live = LiveInputs::default();
    live.axes
        .insert(x(), sidestick_core::travel::Travel(60.0).raw());
    let (a, _, _) = zone_here(&Words::english(), &view, &live, x(), &f.made);
    f.making(a.clone());
    let (b, _, _) = zone_here(&Words::english(), &view, &live, x(), &f.made);
    f.making(b.clone());
    assert_ne!(a, b);
    // Both shown, then "Low" goes: every row follows its zone.
    zones.push(zone(5, &a));
    zones.push(zone(6, &b));
    f.follow(&zones);
    let rows = |f: &ConditionForm| {
        f.draft
            .list
            .iter()
            .map(|c| c.input.clone())
            .collect::<Vec<_>>()
    };
    let read = |z| Reads::Input(zone_input(z));
    assert_eq!(rows(&f), [read(1), read(2), read(3)]);
    zones.remove(0);
    f.follow(&zones);
    assert_eq!(rows(&f), [read(0), read(1), read(2)]);
    // A made zone renamed meanwhile: dropped by its name now. One that went: not named.
    zones[1].name = "Renamed".into();
    zones.remove(2);
    f.follow(&zones);
    assert_eq!(f.made_names(&zones), ["Renamed"]);
    // "Hard" gone: its row reads it as gone, with the ID it had.
    zones.remove(0);
    f.follow(&zones);
    assert_eq!(
        f.draft.list[0].input,
        Reads::Gone(sidestick_core::condition::Gone {
            id: ItemId(2),
            name: "Hard".into(),
        })
    );
}

#[test]
fn a_light_is_sent_with_the_conditions_and_goes_with_the_last_one() {
    use sidestick_core::led::{Color, LedState};
    use sidestick_core::profile::{LedLine, LedTarget};
    let light = vec![LedLine::Show {
        targets: vec![LedTarget::All],
        show: LedState::Solid(Color::rgb(0, 255, 0)),
    }];
    let mut f = form(Conditions {
        light: Vec::new(),
        light_preset: None,
        light_was_preset: None,
        any: false,
        list: vec![held(button(5), false)],
    });
    f.draft.light = light.clone();
    let Some(StackEdit::When { when, .. }) = f.done() else {
        panic!("a new light is a change");
    };
    assert_eq!(when.light, light);

    // The last row removed: the light goes with it.
    f.remove(0);
    let Some(StackEdit::When { when, .. }) = f.done() else {
        panic!("a change");
    };
    assert!(when.list.is_empty() && !when.has_light());
}
