use sidestick_core::game::addon::AddonFile;
use sidestick_core::game::command::SendOn;

use super::*;

/// MSFS's own values, as shipped in its `addon.toml`.
fn values() -> Vec<ValueCommand> {
    let text = include_str!("../../../../crates/core/fixtures/msfs/addon.toml");
    AddonFile::parse(text).unwrap().value_commands
}

fn value(event: &str) -> ValueCommand {
    (values().into_iter())
        .find(|v| v.event == event)
        .unwrap_or_else(|| panic!("{event}"))
}

fn a(x: f64) -> Amount {
    Amount::new(x).unwrap()
}

fn set(to: f64) -> Act {
    Act::Set {
        to: a(to),
        on_release: false,
    }
}

fn step(by: f64, wrap: bool) -> Act {
    Act::Step { by: a(by), wrap }
}

#[test]
fn only_the_choices_a_value_offers() {
    use Choice::{Hold, Set, Step};
    for (event, button, row) in [
        ("FLAPS_SET", &[Set][..], &[Set][..]),
        ("AXIS_LEFT_BRAKE_SET", &[Hold, Set], &[Set]),
        ("SPOILERS_SET", &[Hold, Set, Step], &[Set, Step]),
        ("HEADING_BUG_SET", &[Step, Set], &[Step, Set]),
        ("LANDING_LIGHTS_SET", &[Set], &[Set]),
        ("AXIS_AILERONS_SET", &[], &[]),
    ] {
        let v = value(event);
        assert_eq!(choices(&v, Place::Button), button, "{event}");
        assert_eq!(choices(&v, Place::Step), row, "{event}");
        // The first one picked, with a number it plays, in both.
        let first = v.first();
        assert_eq!(first.and_then(Choice::of), button.first().copied());
        assert!(first.is_none_or(|x| problem(Some(&v), x).is_none()));
        let first = v.first_step().map(Act::from);
        assert_eq!(first.and_then(Choice::of), row.first().copied());
    }
}

#[test]
fn a_choice_keeps_its_number_while_another_is_looked_at() {
    let brake = value("AXIS_LEFT_BRAKE_SET");
    let mut kept = Kept::default();
    let first = kept.pick(&brake, Act::Hold(a(60.0).into()), Choice::Set);
    assert_eq!(first, set(100.0), "the add-on's first number");
    let back = kept.pick(&brake, set(40.0), Choice::Hold);
    assert_eq!(back, Act::Hold(a(60.0).into()));
    assert_eq!(kept.pick(&brake, back, Choice::Set), set(40.0));
    // Another value: nothing kept. A value with no number yet: the first.
    let trim = value("ELEVATOR_TRIM_SET");
    let none = Act::Send(SendOn::On);
    assert_eq!(kept.pick(&trim, none, Choice::Set), set(0.0));
    assert_eq!(kept.pick(&trim, none, Choice::Step), step(0.2, false));
}

#[test]
fn a_number_typed_is_one_the_value_takes() {
    let heading = value("HEADING_BUG_SET");
    assert_eq!(with_amount(&heading, set(0.0), a(360.0)), set(0.0), "round");
    let flaps = value("FLAPS_SET");
    assert_eq!(with_amount(&flaps, set(0.0), a(130.0)), set(100.0));
    assert_eq!(with_amount(&flaps, set(0.0), a(33.3)), set(33.3));
    let trim = value("ELEVATOR_TRIM_SET");
    assert_eq!(with_amount(&trim, set(0.0), a(-12.5)), set(-12.5));
    // A step: never 0, its way kept, a sign typed ignored.
    let down = step(-0.2, false);
    assert_eq!(with_amount(&trim, down, a(0.0)), step(-0.1, false));
    assert_eq!(with_amount(&trim, down, a(1.0)), step(-1.0, false));
    assert_eq!(
        with_amount(&trim, step(0.2, false), a(-900.0)),
        step(200.0, false)
    );
    assert_eq!(turned(down, true), step(0.2, false));
    assert_eq!(turned(turned(down, true), false), down);
    assert_eq!((goes_up(down), goes_up(set(1.0))), (Some(false), None));
    assert_eq!(amount(down), Some(a(0.2)));
    assert_eq!(
        (typed("0.5"), typed("0,5"), typed("")),
        (Some(0.5), None, None)
    );
    assert_eq!((drag_places(&trim), drag_places(&heading)), (1, 0));
}

#[test]
fn the_words() {
    let w = Words::english();
    let unit = |event: &str| Unit::of(&value(event));
    let card = |event: &str, act| card_words(&w, Some(&unit(event)), act).unwrap();
    assert_eq!(card("FLAPS_SET", set(33.0)), "set to 33 %, on press");
    let off = Act::Set {
        to: a(0.0),
        on_release: true,
    };
    assert_eq!(card("LANDING_LIGHTS_SET", off), "set to Off, on release");
    assert_eq!(
        card("AXIS_LEFT_BRAKE_SET", Act::Hold(a(60.0).into())),
        "hold at 60 %"
    );
    assert_eq!(
        card("HEADING_BUG_SET", step(-5.0, true)),
        "step down 5°, wraps around"
    );
    assert_eq!(card("ELEVATOR_TRIM_SET", step(0.2, false)), "step up 0.2 %");
    assert_eq!(card_words(&w, None, Act::default()), None);
    let alt = unit("AP_ALT_VAR_SET_ENGLISH");
    let row = |act| row_words(&w, Some(&alt), act);
    assert_eq!(row(StepAct::Set(a(10000.0))).unwrap(), "10,000 ft");
    assert_eq!(row(StepAct::Send), None);
    for (event, said) in [
        ("FLAPS_SET", "0 to 100 %"),
        ("ELEVATOR_TRIM_SET", "-100 to 100 %"),
        ("HEADING_BUG_SET", "0 to 359°, goes round"),
        ("LANDING_LIGHTS_SET", "On or Off"),
    ] {
        assert_eq!(takes(&w, &value(event)), said);
    }
    let brake = value("AXIS_LEFT_BRAKE_SET");
    let held = says(&w, &brake, Act::Hold(a(60.0).into()), false);
    assert!(held.contains("60 %") && held.contains("0 %"), "{held}");
    let heading = value("HEADING_BUG_SET");
    let round = says(&w, &heading, step(5.0, true), false);
    assert!(
        round.ends_with("Past 359° it starts again at 0°."),
        "{round}"
    );
}

/// Each word is there in both languages, an axis's sentence apart from the one without.
#[test]
fn every_word_is_there() {
    let v = value("SPOILERS_SET");
    for w in [Words::english(), Words::french()] {
        for act in [set(1.0), Act::Hold(a(1.0).into()), step(-1.0, true)] {
            let (alone, with) = (says(&w, &v, act, false), says(&w, &v, act, true));
            assert!(alone != with, "{with}");
            let card = card_words(&w, None, act).unwrap();
            let choice = Choice::of(act).unwrap().words(&w);
            for text in [alone, with, card, choice] {
                assert!(!text.contains("value.") && !text.contains('{'), "{text}");
            }
        }
        for why in [
            ValueProblem::NoNumber,
            ValueProblem::TakesNone,
            ValueProblem::NotOffered,
        ] {
            assert!(!problem_words(&w, why).starts_with("value."));
        }
    }
}

#[test]
fn an_axis_drives_it_too() {
    let all = values();
    let axis = |k: &str| GameAxis::new("msfs", k).unwrap();
    let is = |event: &str, axes: &[GameAxis]| driven(&all, &value(event), "msfs", axes);
    assert!(is("FLAPS_SET", &[axis("flaps_set")]));
    assert!(!is("FLAPS_SET", &[axis("throttle")]));
    // The general throttle and an engine's own, either way; not another engine's.
    assert!(is("THROTTLE_AXIS_SET_EX1", &[axis("throttle2")]));
    assert!(is("THROTTLE2_AXIS_SET_EX1", &[axis("throttle")]));
    assert!(!is("THROTTLE2_AXIS_SET_EX1", &[axis("throttle1")]));
}

#[test]
fn what_sends_nothing() {
    let brake = value("AXIS_LEFT_BRAKE_SET");
    let of = |v: Option<&ValueCommand>, act| problem(v, act);
    assert_eq!(
        of(Some(&brake), Act::default()),
        Some(ValueProblem::NoNumber)
    );
    assert_eq!(
        of(Some(&brake), step(5.0, false)),
        Some(ValueProblem::NotOffered)
    );
    assert_eq!(of(None, set(1.0)), Some(ValueProblem::TakesNone));
    assert_eq!(of(None, Act::default()), None);
    assert_eq!(of(Some(&brake), set(1.0)), None);
}
