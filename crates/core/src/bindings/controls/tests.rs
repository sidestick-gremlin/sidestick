use super::*;
use crate::config::{parse_bindings, write_bindings};

fn file() -> AddonFile {
    AddonFile::parse(
        r#"
format = 9
signature = "fake"
game = "Fake"
reads = "1"
exe = "f.exe"
typed_names = true
typed_commands = true
command_ways = ["one-shot", "while-held"]
value_names = { starts = ["AXIS"], parts = ["SET"] }
control_category = [
  { key = "lights", name = "Lights", words = ["LIGHT"] },
  { key = "gear", name = "Gear", words = ["GEAR"] },
]
command = [
  { key = "brakes", name = "Brakes", category = "Gear", mark = "holdable" },
  { key = "gear_toggle", name = "Toggle the gear", event = "GEAR_TOGGLE", category = "Gear" },
]
axis = [{ key = "throttle", name = "Throttle", event = "AXIS_THROTTLE_SET" }]
"#,
    )
    .unwrap()
}

fn list() -> Catalogue {
    Catalogue::parse(
        "format = 1\nsims = [\"1\"]\ndocs = \"d\"\n\n[[command_category]]\nname = \"Page\"\npage = \"p\"\n\
         sends = [{ name = \"Brakes\" }, { name = \"GEAR_TOGGLE\" }, { name = \"GEAR_UP\" }, { name = \"NAV_LIGHTS_ON\" }, { name = \"MIX\", value = true }]\n",
    )
    .unwrap()
}

/// The catalogue as shown: each category with its controls, `*` for one that isn't a plain press.
fn shown(b: &Bindings) -> String {
    let (f, c) = (file(), list());
    let controls = b.controls(&f, Some(&c));
    // What the file keeps reads the same, always.
    let read = parse_bindings(&write_bindings(b)).unwrap();
    assert!(read.skipped.is_empty(), "{:?}", read.skipped);
    assert_eq!(read.controls(&f, Some(&c)), controls);
    (b.control_categories(&f, &controls).iter())
        .map(|cat| {
            let inside: Vec<String> = (controls.iter().filter(|x| x.category == cat.key))
                .map(|x| match x.kind {
                    ControlKind::Button(Mark::OneShot) => x.name.clone(),
                    _ => format!("{}*", x.name),
                })
                .collect();
            format!(
                "{}: {}",
                cat.label.as_deref().unwrap_or("?"),
                inside.join(" ")
            )
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

fn ids(names: &[&str]) -> Vec<String> {
    names.iter().map(ToString::to_string).collect()
}

const START: &str = "Gear: Brakes* GEAR_TOGGLE | ?: AXIS_THROTTLE_SET*";

#[test]
fn adding_files_by_the_rule_and_one_already_there_is_refused() {
    let (f, c) = (file(), list());
    let mut b = Bindings::default();
    assert_eq!(shown(&b), START, "never empty, nothing written yet");
    b.add_control(&f, Some(&c), " nav_lights_on ").unwrap();
    b.add_control(&f, Some(&c), "MY_OWN").unwrap();
    assert_eq!(
        shown(&b),
        "Gear: Brakes* GEAR_TOGGLE | Lights: NAV_LIGHTS_ON | ?: AXIS_THROTTLE_SET* MY_OWN"
    );
    let of = |id: &str| {
        (b.controls(&f, Some(&c)).into_iter())
            .find(|x| x.id == id)
            .unwrap()
            .origin
    };
    assert_eq!(
        [of("GEAR_TOGGLE"), of("NAV_LIGHTS_ON"), of("MY_OWN")],
        [Origin::Demo, Origin::Listed, Origin::ByHand]
    );
    let before = b.clone();
    for (name, why) in [
        ("gear_toggle", TypedProblem::Taken),
        ("key:brakes", TypedProblem::Taken),
        ("axis_throttle_set", TypedProblem::Taken),
        ("my_own", TypedProblem::Taken),
        ("mix", TypedProblem::TakesValue),
        ("AXIS_OF_MINE", TypedProblem::TakesValue),
        ("", TypedProblem::NoName),
        ("A|B", TypedProblem::BadCharacter),
    ] {
        assert_eq!(b.add_control(&f, Some(&c), name), Err(vec![why]), "{name}");
    }
    assert_eq!(b, before, "a refusal changes nothing");
}

#[test]
fn removing_a_demo_lasts_and_adding_it_brings_it_back() {
    let (f, c) = (file(), list());
    let mut b = Bindings::default();
    b.add_control(&f, Some(&c), "GEAR_UP").unwrap();
    let all = ids(&[
        "GEAR_TOGGLE",
        "gear_up",
        "key:brakes",
        "AXIS_THROTTLE_SET",
        "NOPE",
    ]);
    assert!(b.remove_controls(&f, Some(&c), &all));
    assert_eq!(shown(&b), "Gear: ", "emptied, it stays until binned");
    assert!(!b.remove_controls(&f, Some(&c), &all), "once");
    assert!(!b.addon_typed.contains_key("fake"));
    for back in ["gear_toggle", "key:brakes", "AXIS_THROTTLE_SET"] {
        b.add_control(&f, Some(&c), back).unwrap();
    }
    assert_eq!(shown(&b), START);
}

#[test]
fn moving_wins_over_the_rule_and_a_rename_keeps_the_key() {
    let (f, c) = (file(), list());
    let mut b = Bindings::default();
    let mine = b
        .new_category(&f, Some(&c), "  My  A320 ", "Other")
        .unwrap();
    assert!(b.move_controls(&f, Some(&c), &ids(&["key:brakes", "GEAR_TOGGLE"]), &mine));
    assert!(
        !b.move_controls(&f, Some(&c), &ids(&["key:brakes"]), &mine),
        "there already"
    );
    assert!(!b.move_controls(&f, Some(&c), &ids(&["key:brakes"]), "nowhere"));
    assert_eq!(
        shown(&b),
        "Gear:  | My A320: Brakes* GEAR_TOGGLE | ?: AXIS_THROTTLE_SET*"
    );
    // Renamed: its label only, a new control still files there.
    assert_eq!(
        b.rename_category(&f, Some(&c), "gear", "Undercarriage", "Other"),
        Ok(true)
    );
    b.add_control(&f, Some(&c), "GEAR_UP").unwrap();
    assert_eq!(
        shown(&b),
        "My A320: Brakes* GEAR_TOGGLE | Undercarriage: GEAR_UP | ?: AXIS_THROTTLE_SET*"
    );
    for (label, why) in [
        ("my a320", CategoryProblem::Taken),
        ("OTHER", CategoryProblem::Taken),
        // Not shown yet, but a light added later would show it.
        ("Lights", CategoryProblem::Taken),
        (" ", CategoryProblem::NoName),
        (&"x".repeat(MAX_LABEL + 1), CategoryProblem::TooLong),
    ] {
        assert_eq!(
            b.rename_category(&f, Some(&c), "gear", label, "Other"),
            Err(why),
            "{label}"
        );
    }
    assert_eq!(
        b.rename_category(&f, Some(&c), OTHER, "Rest", "Other"),
        Ok(false)
    );
    // The add-on's name again: as if never renamed.
    assert_eq!(
        b.rename_category(&f, Some(&c), "gear", "Gear", "Other"),
        Ok(true)
    );
    assert_eq!(
        b.addon_controls["fake"].categories["gear"],
        UserCategory::default()
    );
}

/// A category of the add-on's binned stays gone, "New category" with its name brings it back, with those in "Other" its
/// rule files there; one in another category stays there.
#[test]
fn a_binned_category_stays_gone_until_its_name_comes_back() {
    let (f, c) = (file(), list());
    let mut b = Bindings::default();
    let mine = b.new_category(&f, Some(&c), "Mine", "Other").unwrap();
    b.move_controls(
        &f,
        Some(&c),
        &ids(&["AXIS_THROTTLE_SET", "key:brakes"]),
        &mine,
    );
    // One of the user's: what's in it goes where its name files it.
    assert!(b.bin_category(&f, Some(&c), &mine));
    assert_eq!(shown(&b), START);
    // One of the add-on's: to "Other", new ones too.
    assert!(b.bin_category(&f, Some(&c), "gear"));
    assert!(!b.bin_category(&f, Some(&c), "gear") && !b.bin_category(&f, Some(&c), OTHER));
    b.add_control(&f, Some(&c), "GEAR_UP").unwrap();
    assert_eq!(
        shown(&b),
        "?: AXIS_THROTTLE_SET* Brakes* GEAR_TOGGLE GEAR_UP"
    );
    b.move_controls(&f, Some(&c), &ids(&["GEAR_UP"]), "lights");
    assert_eq!(
        b.new_category(&f, Some(&c), "gear", "Other"),
        Ok("gear".into())
    );
    b.add_control(&f, Some(&c), "GEAR_DOWN").unwrap();
    assert_eq!(
        shown(&b),
        "Gear: Brakes* GEAR_DOWN GEAR_TOGGLE | Lights: GEAR_UP | ?: AXIS_THROTTLE_SET*"
    );
}

#[test]
fn how_a_control_acts() {
    let (f, c) = (file(), list());
    let mut b = Bindings::default();
    b.add_control(&f, Some(&c), "GEAR_UP").unwrap();
    let mut set = |id: &str, m| b.set_control_mark(&f, Some(&c), id, m);
    assert!(set("GEAR_TOGGLE", Mark::WhileHeld) && set("GEAR_UP", Mark::WhileHeld));
    assert!(!set("GEAR_UP", Mark::WhileHeld), "as it is");
    assert!(
        !set("GEAR_UP", Mark::Holdable),
        "a way the game doesn't take"
    );
    assert!(!set("key:brakes", Mark::OneShot), "nothing to pick");
    assert!(!set("AXIS_THROTTLE_SET", Mark::OneShot));
    assert_eq!(
        shown(&b),
        "Gear: Brakes* GEAR_TOGGLE* GEAR_UP* | ?: AXIS_THROTTLE_SET*"
    );
    // The add-on's own way again: no line left, its updates followed.
    assert!(b.set_control_mark(&f, Some(&c), "GEAR_TOGGLE", Mark::OneShot));
    assert_eq!(b.addon_typed["fake"].len(), 1);
    // Renamed by hand (a typo's way out): its category follows.
    let typed = TypedName::new("GEAR_UPP", None, TypedKind::Command(Mark::OneShot));
    b.put_typed(&f, typed, Some("GEAR_UP")).unwrap();
    assert_eq!(b.addon_controls["fake"].place_of("GEAR_UPP"), Some("gear"));
    assert_eq!(b.addon_controls["fake"].place_of("GEAR_UP"), None);
}

/// What the file keeps, a part of another shape costing only itself, a category it names that isn't there any more.
#[test]
fn the_file() {
    let (f, c) = (file(), list());
    let mut b = Bindings::default();
    b.remove_controls(&f, Some(&c), &ids(&["GEAR_TOGGLE"]));
    b.add_control(&f, Some(&c), "NAV_LIGHTS_ON").unwrap();
    b.rename_category(&f, Some(&c), "lights", "My \"lights\"", "Other")
        .unwrap();
    b.bin_category(&f, Some(&c), "gear");
    let text = write_bindings(&b);
    assert_eq!(parse_bindings(&text).unwrap(), b);
    for line in [
        "removed = [\"GEAR_TOGGLE\"]",
        "[addon.placed]",
        "\"NAV_LIGHTS_ON\" = \"lights\"",
        "binned = true",
    ] {
        assert!(text.contains(line), "{line} in\n{text}");
    }
    let odd = parse_bindings(&text.replace("removed = [\"GEAR_TOGGLE\"]", "removed = 3")).unwrap();
    assert_eq!(odd.skipped.len(), 1);
    assert!(odd.addon_controls["fake"].removed.is_empty());
    assert_eq!(
        odd.addon_controls["fake"].placed,
        b.addon_controls["fake"].placed
    );
    let gone = parse_bindings(&text.replace(
        "\"NAV_LIGHTS_ON\" = \"lights\"",
        "\"NAV_LIGHTS_ON\" = \"user-9\"",
    ))
    .unwrap();
    assert!(
        shown(&gone).contains("My \"lights\": NAV_LIGHTS_ON"),
        "{}",
        shown(&gone)
    );
    assert!(!write_bindings(&Bindings::default()).contains("[[addon"));
}

/// Ctrl+Z on one click takes back that click only: what another path wrote since stays.
#[test]
fn a_step_back_keeps_what_was_written_since() {
    let (f, c) = (file(), list());
    let mut before = Bindings::default();
    // Home gives an add-on its color as it finds it.
    before.addon_color("fake");
    let mut after = before.clone();
    after.add_control(&f, Some(&c), "NAV_LIGHTS_ON").unwrap();
    let mut now = after.clone();
    now.remove_controls(&f, Some(&c), &ids(&["key:brakes"]));
    assert_eq!(
        shown(&now.with_step(&after, &before)),
        "Gear: GEAR_TOGGLE | ?: AXIS_THROTTLE_SET*"
    );
    assert_eq!(
        now.with_step(&now, &after)
            .with_step(&after, &before)
            .addon_controls
            .len(),
        0
    );
    let mut fewer = after.clone();
    fewer.remove_controls(&f, Some(&c), &ids(&["GEAR_TOGGLE"]));
    assert_eq!(shown(&fewer.with_step(&fewer, &after)), shown(&after));
}

/// "Brakes" is the add-on's own; the SDK's `BRAKES` is another control, added, marked and moved apart.
#[test]
fn an_event_spelled_as_a_key_is_another_control() {
    let (f, c) = (file(), list());
    let mut b = Bindings::default();
    b.add_control(&f, Some(&c), "Brakes").unwrap();
    assert!(b.set_control_mark(&f, Some(&c), "Brakes", Mark::WhileHeld));
    assert_eq!(
        shown(&b),
        "Gear: Brakes* GEAR_TOGGLE | ?: AXIS_THROTTLE_SET* Brakes*"
    );
    assert!(b.remove_controls(&f, Some(&c), &ids(&["key:brakes"])));
    assert_eq!(
        shown(&b),
        "Gear: GEAR_TOGGLE | ?: AXIS_THROTTLE_SET* Brakes*"
    );
    let (ours, theirs) = (f.control_id("key:brakes"), f.control_id("BRAKES"));
    assert!(ours.is_command_key("brakes") && !ours.is_event("BRAKES"));
    assert!(theirs.is_event("brakes") && !theirs.is_command_key("brakes"));
}

/// The file with values (format 10): one in the starting list, one to add, a hidden command, and what used to be the
/// throttle's event now a twin.
fn with_values() -> AddonFile {
    AddonFile::parse(
        r#"
format = 10
signature = "fake"
game = "Fake"
reads = "1"
exe = "f.exe"
typed_names = true
typed_commands = true
value_names = { starts = ["AXIS"], parts = ["SET"] }
control_category = [
  { key = "engine", name = "Engine", words = ["THROTTLE"] },
  { key = "gear", name = "Gear", words = ["FLAPS"] },
]
command = [{ key = "brakes", name = "Brakes", mark = "holdable", hidden = true }]
value_command = [
  { key = "throttle", event = "THROTTLE_EX1", unit = "%", range = [0, 100], does = [{ set = 100 }], same = ["AXIS_THROTTLE_SET"], start = true },
  { key = "flaps_set", event = "FLAPS_SET", unit = "%", range = [0, 100], does = [{ set = 0 }], same = ["AXIS_FLAPS_SET"] },
]
"#,
    )
    .unwrap()
}

/// A value is added by its name or a twin's, kept by its place alone (never a plain command's line, which an older
/// SideStick would send with no number), and goes with its place.
#[test]
fn a_value_is_added_as_a_value() {
    let f = with_values();
    let mut b = Bindings::default();
    let names = |b: &Bindings| -> Vec<(String, ControlKind)> {
        let read = parse_bindings(&write_bindings(b)).unwrap();
        let shown = b.controls(&f, None);
        assert_eq!(read.controls(&f, None), shown);
        shown.into_iter().map(|c| (c.name, c.kind)).collect()
    };
    let throttle = (
        "THROTTLE_EX1".to_string(),
        ControlKind::Value("throttle".into()),
    );
    let flaps = (
        "FLAPS_SET".to_string(),
        ControlKind::Value("flaps_set".into()),
    );
    assert_eq!(
        names(&b),
        std::slice::from_ref(&throttle),
        "the brakes hidden, the flaps to add"
    );
    for (name, why) in [
        ("key:brakes", TypedProblem::Taken),
        ("throttle_ex1", TypedProblem::Taken),
        ("AXIS_THROTTLE_SET", TypedProblem::Taken),
        ("MIXTURE_SET", TypedProblem::TakesValue),
    ] {
        assert_eq!(b.add_control(&f, None, name), Err(vec![why]), "{name}");
    }
    b.add_control(&f, None, "axis_flaps_set").unwrap();
    assert_eq!(names(&b), [flaps, throttle.clone()]);
    assert!(!b.addon_typed.contains_key("fake"), "no plain command");
    assert_eq!(
        b.add_control(&f, None, "FLAPS_SET"),
        Err(vec![TypedProblem::Taken])
    );
    assert!(b.controls(&f, None).iter().all(|c| c.command(&f).is_none()));
    assert!(b.remove_controls(&f, None, &ids(&["FLAPS_SET"])));
    assert_eq!(names(&b), [throttle]);
}

/// What was removed or moved under the event the add-on used before stays so.
#[test]
fn a_changed_event_keeps_its_place() {
    let f = with_values();
    let mut b = Bindings::default();
    let mine = b.new_category(&f, None, "Mine", "Other").unwrap();
    let c = b.addon_controls.get_mut("fake").unwrap();
    c.placed.insert("AXIS_THROTTLE_SET".into(), mine.clone());
    assert_eq!(b.controls(&f, None)[0].category, mine);
    assert!(b.move_controls(&f, None, &ids(&["THROTTLE_EX1"]), "engine"));
    let placed = &b.addon_controls["fake"].placed;
    assert_eq!(
        placed.keys().collect::<Vec<_>>(),
        ["THROTTLE_EX1"],
        "one line"
    );
    let c = b.addon_controls.get_mut("fake").unwrap();
    c.removed.insert("axis_throttle_set".into());
    assert!(b.controls(&f, None).is_empty());
    b.add_control(&f, None, "THROTTLE_EX1").unwrap();
    assert_eq!(b.controls(&f, None).len(), 1);
}

/// A plain command's line for a value (typed by hand, an older SideStick's) never makes it one.
#[test]
fn a_value_is_never_a_plain_command() {
    use crate::game::command::GameCommand;
    let f = with_values();
    let line = TypedName::new("AXIS_FLAPS_SET", None, TypedKind::Command(Mark::OneShot));
    let g = f.seed_with(&[line], None);
    for name in ["FLAPS_SET", "axis_flaps_set"] {
        let c = GameCommand::typed("fake", name).unwrap();
        assert_eq!(g.value_of(&c).unwrap().key, "flaps_set");
        assert_eq!(g.command_def(&c), None, "{name}: never named to the game");
    }
}

/// An add-on that takes the user's own values (format 11), `measured`: with `MIX` and `COWL_SET` among its own.
fn takes_own(measured: bool) -> AddonFile {
    let mut text = String::from(
        "format = 11\nsignature = \"fake\"\ngame = \"Fake\"\nreads = \"1\"\nexe = \"f.exe\"\ntyped_names = true\n\
         typed_commands = true\nvalue_names = { starts = [\"AXIS\"], parts = [\"SET\"] }\ntyped_values = { variables = [\"L:\"] }\n\n\
         [[axis]]\nkey = \"axis_own\"\nname = \"An axis\"\n",
    );
    if measured {
        text += "\n[[value_command]]\nkey = \"cowl\"\nevent = \"COWL_SET\"\nunit = \"%\"\nrange = [0, 100]\ndoes = [{ set = 0 }]\n";
    }
    AddonFile::parse(&text).unwrap()
}

/// A value we haven't measured is added to set up, kept through the file whatever is still missing, and stays the user's
/// once we measure it, until they remove theirs.
#[test]
fn a_value_not_measured_is_the_users_to_set_up() {
    use crate::game::own::{NotReady, UsedFor, UserValue};
    use crate::game::value::Amount;
    let (f, c) = (takes_own(false), list());
    let mut b = Bindings::default();
    for name in ["mix", "L:DIAL", "COWL_SET"] {
        b.add_control(&f, Some(&c), name).unwrap();
        assert_eq!(
            b.add_control(&f, Some(&c), name),
            Err(vec![TypedProblem::Taken])
        );
    }
    // The add-on's own key.
    assert_eq!(
        b.add_control(&f, Some(&c), "axis_own"),
        Err(vec![TypedProblem::Taken])
    );
    let of = |b: &Bindings, f: &AddonFile, id: &str| {
        (b.controls(f, Some(&c)).into_iter())
            .find(|x| x.id == id)
            .unwrap()
    };
    let mix = of(&b, &f, "MIX");
    assert_eq!(mix.origin, Origin::Listed, "as the list spells it");
    assert_eq!(of(&b, &f, "L:DIAL").origin, Origin::ByHand);
    let ControlKind::Own(v) = mix.kind else {
        panic!("{mix:?}")
    };
    assert_eq!(v.not_ready(false), Some(NotReady::ToSetUp));
    // Set up bit by bit; each state reads back the same.
    let ends = |low: Option<f64>, high: Option<f64>| UserValue {
        used_for: Some(UsedFor::Axis),
        low: low.and_then(Amount::new),
        high: high.and_then(Amount::new),
        ..UserValue::new("COWL_SET")
    };
    for v in [
        ends(None, None),
        ends(Some(0.0), None),
        ends(None, Some(5.0)),
        ends(Some(9.0), Some(5.0)),
        ends(Some(0.0), Some(16383.0)),
    ] {
        assert!(b.set_own_value("fake", &v));
        assert!(!b.set_own_value("fake", &v), "once");
        assert_eq!(parse_bindings(&write_bindings(&b)).unwrap(), b);
    }
    assert!(!b.set_own_value("fake", &UserValue::new("NOPE")));
    // The same variable read too.
    let read = TypedName::new("L:DIAL", None, TypedKind::Plain);
    b.put_typed(&f, read, None).unwrap();
    let event = TypedName::new("cowl_set", None, TypedKind::Command(Mark::OneShot));
    assert_eq!(b.put_typed(&f, event, None), Err(vec![TypedProblem::Taken]));
    // Measured since.
    let now = takes_own(true);
    assert!(matches!(of(&b, &now, "COWL_SET").kind, ControlKind::Own(_)));
    assert!(b.remove_controls(&now, Some(&c), &ids(&["COWL_SET"])));
    assert!(
        b.controls(&now, Some(&c))
            .iter()
            .all(|x| x.id != "COWL_SET")
    );
    b.add_control(&now, Some(&c), "COWL_SET").unwrap();
    assert_eq!(
        of(&b, &now, "COWL_SET").kind,
        ControlKind::Value("cowl".into())
    );
    // 64 at most.
    let mut full = Bindings::default();
    for i in 0..64 {
        full.add_control(&f, None, &format!("V{i}_SET")).unwrap();
    }
    assert_eq!(
        full.add_control(&f, None, "ONE_MORE_SET"),
        Err(vec![TypedProblem::TooMany])
    );
}

/// A table of one that can't be read is kept as it was; a step's undo takes back its own value only.
#[test]
fn own_values_are_never_dropped_and_undone_one_by_one() {
    use crate::game::own::{UsedFor, UserValue};
    let text = "format = 1\n\n[[addon]]\nsignature = \"fake\"\ncolor = \"#010203\"\n\n[[addon.value]]\nname = \"A\"\nfor = \"lever\"\n\n\
                [[addon.value]]\nname = \"B\"\n\n[[addon.value]]\nname = \"b\"\n";
    let b = parse_bindings(text).unwrap();
    assert_eq!(b.skipped.len(), 2, "{:?}", b.skipped);
    assert_eq!(b.addon_values["fake"], [UserValue::new("B")]);
    let written = write_bindings(&b);
    assert!(
        written.contains("[[addon.value]]\nfor = \"lever\"\nname = \"A\"\n"),
        "{written}"
    );
    assert_eq!(parse_bindings(&written).unwrap(), b);

    let f = takes_own(false);
    let before = Bindings::default();
    let mut after = before.clone();
    after.add_control(&f, None, "A_SET").unwrap();
    let mut now = after.clone();
    now.add_control(&f, None, "B_SET").unwrap();
    let undone = now.with_step(&after, &before);
    assert_eq!(undone.addon_values["fake"], [UserValue::new("B_SET")]);
    assert_eq!(now.step_clash(&after, &before), None);
    let set = UserValue {
        used_for: Some(UsedFor::Button),
        ..UserValue::new("A_SET")
    };
    now.set_own_value("fake", &set);
    assert_eq!(now.step_clash(&after, &before).as_deref(), Some("A_SET"));
}
