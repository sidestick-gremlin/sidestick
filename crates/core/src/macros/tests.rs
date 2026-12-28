use super::*;
use crate::keys::KeyCombo;

const MS: Duration = Duration::from_millis(1);

fn key(name: &str) -> Target {
    Target::Key(KeyCombo::parse(name).unwrap())
}

fn tap(name: &str) -> Step {
    Step::tap(key(name))
}

fn held(name: &str, steps: Vec<Step>) -> Step {
    Step::Hold {
        target: key(name),
        steps,
    }
}

#[test]
fn taps_follow_each_other_with_a_release_between() {
    let m = Macro::new(vec![tap("A"), tap("A"), Step::wait(100 * MS), tap("B")]);
    assert_eq!(m.length(), 640 * MS); // 180 + 180 + 100 + 180
    assert_eq!(m.at(None, Duration::ZERO).0, [key("A")]);
    assert!(m.at(None, 100 * MS).0.is_empty(), "the gap: A is released");
    assert_eq!(m.at(None, 180 * MS).0, [key("A")], "the second press");
    assert!(m.at(None, 400 * MS).0.is_empty(), "the wait");
    assert_eq!(m.at(None, 460 * MS).0, [key("B")]);
    assert!(m.at(None, 640 * MS).0.is_empty(), "the end");
    assert_eq!(m.next_change(Duration::ZERO), Some(90 * MS));
    assert_eq!(m.next_change(100 * MS), Some(180 * MS));
    assert_eq!(m.next_change(640 * MS), None);
}

#[test]
fn a_tap_with_its_own_time_holds_that_long() {
    let m = Macro::new(vec![Step::Tap {
        target: key("A"),
        hold: Some(150 * MS),
    }]);
    assert_eq!(m.length(), 240 * MS);
    assert_eq!(m.at(None, 140 * MS).0, [key("A")]);
    assert!(m.at(None, 150 * MS).0.is_empty());
}

#[test]
fn a_group_holds_its_target_while_its_steps_run() {
    let m = Macro::new(vec![held("LShift", vec![tap("1"), tap("2")]), tap("3")]);
    assert_eq!(m.at(None, Duration::ZERO).0, [key("LShift"), key("1")]);
    assert_eq!(m.at(None, 200 * MS).0, [key("LShift"), key("2")]);
    assert_eq!(m.at(None, 380 * MS).0, [key("3")], "Shift let go");
    assert_eq!(
        m.flat(),
        [
            Flat::Down(key("LShift")),
            Flat::Tap {
                target: key("1"),
                hold: None
            },
            Flat::Tap {
                target: key("2"),
                hold: None
            },
            Flat::Up(key("LShift")),
            Flat::Tap {
                target: key("3"),
                hold: None
            },
        ]
    );
}

#[test]
fn groups_nest_and_hold_a_wait() {
    let m = Macro::new(vec![held(
        "LCtrl",
        vec![held("LShift", vec![Step::wait(500 * MS), tap("A")])],
    )]);
    assert_eq!(m.at(None, 100 * MS).0, [key("LCtrl"), key("LShift")]);
    assert_eq!(
        m.at(None, 500 * MS).0,
        [key("LCtrl"), key("LShift"), key("A")]
    );
    assert!(m.at(None, m.length()).0.is_empty());
}

#[test]
fn a_flat_list_that_nests_reads_as_groups_and_writes_back_the_same() {
    let flat = vec![
        Flat::Down(key("LShift")),
        Flat::Tap {
            target: key("A"),
            hold: Some(150 * MS),
        },
        Flat::Down(key("LCtrl")),
        Flat::Wait(Wait::typed(200 * MS)),
        Flat::Up(key("LCtrl")),
        Flat::Up(key("LShift")),
        Flat::Wait(Wait::typed(100 * MS)),
    ];
    let m = Macro::from_flat(flat.clone()).unwrap();
    assert_eq!(
        m.steps(),
        [
            held(
                "LShift",
                vec![
                    Step::Tap {
                        target: key("A"),
                        hold: Some(150 * MS)
                    },
                    held("LCtrl", vec![Step::wait(200 * MS)]),
                ]
            ),
            Step::wait(100 * MS),
        ]
    );
    assert_eq!(m.flat(), flat);
}

#[test]
fn a_down_never_let_go_holds_to_the_end() {
    let m = Macro::from_flat(vec![
        Flat::Down(key("LShift")),
        Flat::Tap {
            target: key("1"),
            hold: None,
        },
    ])
    .unwrap();
    assert_eq!(m.steps(), [held("LShift", vec![tap("1")])]);
    assert!(m.at(None, 500 * MS).0.is_empty(), "the end lets go");
}

#[test]
fn downs_and_ups_that_dont_nest_are_refused() {
    let crossed = Macro::from_flat(vec![
        Flat::Down(key("A")),
        Flat::Down(key("B")),
        Flat::Up(key("A")),
        Flat::Up(key("B")),
    ]);
    assert_eq!(
        crossed,
        Err(NestError::Crossed {
            up: Box::new(key("A")),
            inner: Box::new(key("B"))
        })
    );
    assert!(
        crossed.unwrap_err().to_string().contains("must nest"),
        "the message says what to do"
    );
    assert_eq!(
        Macro::from_flat(vec![Flat::Up(key("A"))]),
        Err(NestError::NotDown(key("A")))
    );
    assert_eq!(
        Macro::from_flat(vec![Flat::Down(key("A")), Flat::Down(key("A"))]),
        Err(NestError::AlreadyDown(key("A")))
    );
}

#[test]
fn a_target_edit_works_the_timeline_out_again() {
    let mut m = Macro::new(vec![held("LShift", vec![tap("A")])]);
    m.edit_targets(|t| {
        if *t == key("A") {
            *t = key("B");
        }
    });
    assert_eq!(m, Macro::new(vec![held("LShift", vec![tap("B")])]));
    assert!(m.targets().any(|t| *t == key("B")));
}

#[test]
fn a_wheel_tap_is_one_step_when_it_starts() {
    let up = Step::tap(Target::Mouse(MouseButton::WheelUp));
    let m = Macro::new(vec![up.clone(), up]);
    assert_eq!(m.at(None, Duration::ZERO), (vec![], 1));
    assert_eq!(
        m.at(Some(Duration::ZERO), 50 * MS),
        (vec![], 0),
        "already counted"
    );
    assert_eq!(m.at(Some(50 * MS), 200 * MS), (vec![], 1), "the second one");
}

#[test]
fn default_timings_clear_own_holds_and_recorded_waits_only() {
    let own = |name: &str, ms: u64| Step::Tap {
        target: key(name),
        hold: Some(Duration::from_millis(ms)),
    };
    let rec = |ms: u64| Step::Wait(Wait::recorded(Duration::from_millis(ms)));
    let steps = vec![
        own("G", 80),
        rec(340),
        Step::wait(200 * MS),
        held("LShift", vec![rec(30), own("A", 110)]),
        held("LCtrl", vec![rec(500)]),
    ];
    assert!(has_own_timings(&steps));
    let clean = default_timings(&steps);
    assert_eq!(
        clean,
        [
            tap("G"),
            Step::wait(200 * MS),
            held("LShift", vec![tap("A")]),
            tap("LCtrl"),
        ],
        "a typed wait stays; a group left empty is a tap"
    );
    assert!(!has_own_timings(&clean));
    assert!(
        !has_own_timings(&[Step::wait(MS)]),
        "a typed wait is the user's"
    );
}
