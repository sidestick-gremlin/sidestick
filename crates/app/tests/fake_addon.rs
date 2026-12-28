//! The fake telemetry add-on, started for real (`sidestick fake-addon`): it speaks the wire the core's link takes,
//! and it ends when its stdin closes, as `run` stopping (or dying) closes it.

#![cfg(windows)]

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use sidestick_core::eval::InputState;
use sidestick_core::game::GameInputs;
use sidestick_core::game::link::{Feed, GameLink};

#[test]
fn the_fake_add_on_speaks_and_ends_with_its_stdin() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_SideStick"))
        .arg("fake-addon")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("started");
    let start = Instant::now();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut link = GameLink::default();
    let mut game = GameInputs::new("fake");
    game.value("hull");
    game.state("gear", "retracted");
    let mut out = InputState::new();
    while out.len() < 2 {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "the hull and the gear within 5 s"
        );
        let line = lines.next().expect("a line").expect("read");
        link.line(&line, start.elapsed())
            .unwrap_or_else(|e| panic!("{line}: {e:?}"));
        out.clear();
        assert_eq!(
            link.feed(&game, game.controls(), start.elapsed(), &mut out),
            Feed::Live
        );
    }
    // `run` stops: the add-on's stdin closes, and it ends by itself.
    drop(child.stdin.take());
    let closed = Instant::now();
    while child.try_wait().expect("status").is_none() {
        if closed.elapsed() > Duration::from_secs(2) {
            let _ = child.kill();
            panic!("still running 2 s after its stdin closed");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn the_fake_add_on_crashes_on_cue() {
    // `--die-after 0`: gone at once without a word. Its stdin stays open meanwhile, or closing it would end it too.
    let mut child = Command::new(env!("CARGO_BIN_EXE_SideStick"))
        .args(["fake-addon", "--die-after", "0"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("started");
    let stdin = child.stdin.take();
    let status = child.wait().expect("ended");
    drop(stdin);
    assert!(
        !status.success(),
        "a crash, not the end its stdin closing gives"
    );
}

/// "Type a name": the fake add-on, started for real, asked for names on its stdin as the supervisor asks (the link's
/// lines): its lever and an unknown name answered through the link.
#[test]
fn the_fake_add_on_reads_names_asked_on_its_stdin() {
    use sidestick_core::game::typed::{TypedKind, TypedName};
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_SideStick"))
        .arg("fake-addon")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("started");
    let mut link = GameLink::default();
    let names = [
        TypedName::new("L:FAKE_LEVER", None, TypedKind::Plain),
        TypedName::new("L:NOPE", None, TypedKind::Plain),
    ];
    let mut stdin = child.stdin.take().unwrap();
    for line in link.sync(&names) {
        writeln!(stdin, "{line}").unwrap();
    }
    stdin.flush().unwrap();
    let start = Instant::now();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut game = GameInputs::new("fake");
    game.add_typed(&names[0], true);
    loop {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "the lever and the unknown name within 5 s"
        );
        let line = lines.next().expect("a line").expect("read");
        link.line(&line, start.elapsed())
            .unwrap_or_else(|e| panic!("{line}: {e:?}"));
        let mut out = InputState::new();
        link.feed(&game, game.controls(), start.elapsed(), &mut out);
        let lever = game.input_of(&sidestick_core::game::GameInput::Number("L:FAKE_LEVER"));
        if lever.is_some_and(|l| out.contains_key(&l)) && link.unknown() == ["L:NOPE"] {
            break;
        }
    }
    drop(stdin);
    let _ = child.wait();
}

/// Output to the game: a `send lights_toggle` on its stdin turns the fake game's lights on, said back as its state; its
/// game says at connect it doesn't know `missing` (the run loop then drops a press of it, counted).
#[test]
fn the_fake_add_on_takes_a_command() {
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_SideStick"))
        .arg("fake-addon")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("started");
    let mut stdin = child.stdin.take().unwrap();
    let command = sidestick_core::game::command::GameCommand::new("fake", "lights_toggle").unwrap();
    writeln!(stdin, "{}", command.send_line()).unwrap();
    stdin.flush().unwrap();
    let mut link = GameLink::default();
    let start = Instant::now();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut game = GameInputs::new("fake");
    game.state("lights", "on");
    let on = game
        .input_of(&sidestick_core::game::GameInput::State {
            state: "lights",
            is: "on",
        })
        .unwrap();
    loop {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "the lights on within 5 s"
        );
        let line = lines.next().expect("a line").expect("read");
        link.line(&line, start.elapsed())
            .unwrap_or_else(|e| panic!("{line}: {e:?}"));
        let mut out = InputState::new();
        link.feed(&game, game.controls(), start.elapsed(), &mut out);
        if out.get(&on) == Some(&sidestick_core::input::InputValue::Button(true)) {
            break;
        }
    }
    assert_eq!(link.unknown_commands(), ["missing"]);
    assert!(link.takes_commands(start.elapsed()));
    drop(stdin);
    let _ = child.wait();
}

/// A command of the user's: SideStick maps the fake's own name (`map`) and sends it by its key; the lights go on, as with
/// the listed one. Another name is unknown to the fake game, said back once.
#[test]
fn the_fake_add_on_takes_a_command_of_the_users() {
    use sidestick_core::game::typed::{TypedKind, TypedName};
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_SideStick"))
        .arg("fake-addon")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("started");
    let mut stdin = child.stdin.take().unwrap();
    let mut link = GameLink::default();
    let names = [
        TypedName::new(
            "fake_lights_toggle",
            None,
            TypedKind::Command(sidestick_core::game::addon::Mark::OneShot),
        ),
        TypedName::new(
            "NOPE_EVENT",
            None,
            TypedKind::Command(sidestick_core::game::addon::Mark::OneShot),
        ),
    ];
    for line in link.sync_commands(&names) {
        writeln!(stdin, "{line}").unwrap();
    }
    let (key, _) = link.command_key("fake_lights_toggle").unwrap();
    writeln!(stdin, "send {key}").unwrap();
    stdin.flush().unwrap();
    let start = Instant::now();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut game = GameInputs::new("fake");
    game.state("lights", "on");
    let on = game
        .input_of(&sidestick_core::game::GameInput::State {
            state: "lights",
            is: "on",
        })
        .unwrap();
    loop {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "the lights on within 5 s"
        );
        let line = lines.next().expect("a line").expect("read");
        link.line(&line, start.elapsed())
            .unwrap_or_else(|e| panic!("{line}: {e:?}"));
        let mut out = InputState::new();
        link.feed(&game, game.controls(), start.elapsed(), &mut out);
        if out.get(&on) == Some(&sidestick_core::input::InputValue::Button(true))
            && link
                .command_key("NOPE_EVENT")
                .is_some_and(|(_, unknown)| unknown)
        {
            break;
        }
    }
    assert_eq!(
        link.command_key("fake_lights_toggle").map(|(_, u)| u),
        Some(false)
    );
    drop(stdin);
    let _ = child.wait();
}

/// Output to the game, its axes: an `axis throttle 0.5` on its stdin sets the fake game's throttle, said back as its
/// `throttle-now` value (75).
#[test]
fn the_fake_add_on_takes_an_axis() {
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_SideStick"))
        .arg("fake-addon")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("started");
    let mut stdin = child.stdin.take().unwrap();
    let axis = sidestick_core::game::command::GameAxis::new("fake", "throttle").unwrap();
    writeln!(stdin, "{}", axis.axis_line(0.5)).unwrap();
    stdin.flush().unwrap();
    let start = Instant::now();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    loop {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "the throttle at 75 within 5 s"
        );
        let line = lines.next().expect("a line").expect("read");
        if line == "set throttle-now 75.0" {
            break;
        }
    }
    drop(stdin);
    let _ = child.wait();
}

/// Held commands (format 8): `start boost` turns the fake's Boost on until `stop boost`; `start trim_up` makes its trim
/// climb (one step each 100 ms) until `stop trim_up`.
#[test]
fn the_fake_add_on_holds_what_it_is_started() {
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_SideStick"))
        .arg("fake-addon")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("started");
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let start = Instant::now();
    let mut wait_for = |wanted: &str| loop {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{wanted} within 10 s"
        );
        let line = lines.next().expect("a line").expect("read");
        if line == wanted
            || (wanted.ends_with('*') && line.starts_with(wanted.trim_end_matches('*')))
        {
            return line;
        }
    };
    wait_for("set boost off");
    writeln!(stdin, "start boost").unwrap();
    stdin.flush().unwrap();
    wait_for("set boost on");
    writeln!(stdin, "stop boost").unwrap();
    stdin.flush().unwrap();
    wait_for("set boost off");
    writeln!(stdin, "start trim_up").unwrap();
    stdin.flush().unwrap();
    let climbed = wait_for("set trim-now *");
    assert_ne!(climbed, "set trim-now 0.0", "{climbed}");
    writeln!(stdin, "stop trim_up").unwrap();
    // By its event, as SideStick sends it now (told twice at a start: the same).
    let trim = "map typed-1 FAKE_TRIM_UP\nmark typed-1 while-held";
    writeln!(stdin, "{trim}\n{trim}\nstart typed-1").unwrap();
    stdin.flush().unwrap();
    let before = wait_for("set trim-now *");
    let after = wait_for("set trim-now *");
    assert_ne!(before, after, "it climbs again");
    writeln!(stdin, "stop typed-1").unwrap();
    stdin.flush().unwrap();
    drop(stdin);
    let _ = child.wait();
}

/// Value commands (format 10), through its process: set, held with a number that changes, let go to its rest, stepped.
#[test]
fn the_fake_add_on_plays_its_values() {
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_SideStick"))
        .arg("fake-addon")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("started");
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let start = Instant::now();
    for (say, wanted) in [
        ("put flaps 33", "set flaps-now 33"),
        ("start brake 60", "set brake-now 60"),
        ("start brake 100", "set brake-now 100"),
        ("stop brake", "set brake-now 0"),
        ("step heading -5 wrap", "set heading-now 355"),
        ("put beacon 1", "set beacon-now 1"),
    ] {
        writeln!(stdin, "{say}").unwrap();
        stdin.flush().unwrap();
        loop {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "{wanted} within 10 s"
            );
            if lines.next().expect("a line").expect("read") == wanted {
                break;
            }
        }
    }
    drop(stdin);
    let _ = child.wait();
}

/// The user's own values (format 11), through its process: a name set, held and let go where the hold said, driven over its
/// ends, read back under its own name; one its game doesn't have.
#[test]
fn the_fake_add_on_takes_values_of_the_users() {
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_SideStick"))
        .arg("fake-addon")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("started");
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let start = Instant::now();
    for (say, wanted) in [
        (
            "value typed-1 L:FAKE_DIAL\nput typed-1 0.5",
            "set own-now 0.5",
        ),
        ("watch typed-2 L:FAKE_DIAL|", "set typed-2 0.5"),
        ("start typed-1 9 2", "set own-now 9"),
        ("stop typed-1", "set own-now 2"),
        (
            "ends typed-1 0 200 0\naxis typed-1 0.00000",
            "set own-now 100",
        ),
        ("value typed-3 FAKE_NOPE_SET", "unknown typed-3"),
    ] {
        writeln!(stdin, "{say}").unwrap();
        stdin.flush().unwrap();
        loop {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "{wanted} within 10 s"
            );
            if lines.next().expect("a line").expect("read") == wanted {
                break;
            }
        }
    }
    drop(stdin);
    let _ = child.wait();
}
