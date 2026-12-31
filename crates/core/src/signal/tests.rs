use std::collections::BTreeMap;
use std::time::Duration;

use super::*;
use crate::bindings::{Binding, LedPlace};
use crate::config::{parse_profile, parse_signal, write_signal};
use crate::input::DeviceId;
use crate::led::LedId;
use crate::profile::{ItemId, LedGroup};

fn dev(n: u128) -> DeviceId {
    DeviceId(uuid::Uuid::from_u128(n))
}

fn led(s: &str) -> LedId {
    s.parse().unwrap()
}

fn binding(id: DeviceId, placed: &[&str], unplaced: &[&str]) -> Binding {
    let mut b = Binding {
        id,
        label: "Throttle".into(),
        fingerprint: crate::bindings::Fingerprint {
            vid: 0x3344,
            pid: 1,
            name: "Throttle".into(),
            serial: None,
            interface: None,
            path: None,
            axes: Vec::new(),
            buttons: 0,
            hats: 0,
        },
        leds: BTreeMap::new(),
        led_layout: BTreeMap::new(),
        led_groups: Vec::new(),
        group_colors: BTreeMap::new(),
        next_group: 1,
        no_leds: false,
        calibration: Default::default(),
        not_used: false,
        buzz: false,
        color: None,
        pick: None,
    };
    for (i, l) in placed.iter().enumerate() {
        b.led_layout.insert(
            led(l),
            LedPlace {
                name: None,
                at: Some((i as i32, 0)),
            },
        );
    }
    for l in unplaced {
        b.led_layout.insert(
            led(l),
            LedPlace {
                name: Some("named only".into()),
                at: None,
            },
        );
    }
    b
}

fn bindings() -> Bindings {
    let mut throttle = binding(dev(1), &["onboard:1", "onboard:2"], &["onboard:3"]);
    throttle.led_groups.push(LedGroup {
        id: ItemId(1),
        name: "Gear".into(),
        device: dev(1),
        leds: vec![led("onboard:2")],
        origin: None,
        mounted: false,
    });
    let stick = binding(dev(2), &["onboard:5"], &[]);
    let mut rudder = binding(dev(3), &["onboard:1"], &[]);
    rudder.no_leds = true;
    let not_set_up = binding(dev(4), &[], &[]);
    Bindings {
        devices: vec![throttle, stick, rudder, not_set_up],
        ..Default::default()
    }
}

#[test]
fn all_leds_is_every_placed_led_of_every_device_set_up() {
    let b = bindings();
    let all = leds_of(&b, &LedTarget::All);
    let d = |n, l| DeviceLed {
        device: dev(n),
        led: led(l),
    };
    // Not the unplaced address, not the device with no LEDs, not the one with no setup.
    assert_eq!(
        all,
        [d(1, "onboard:1"), d(1, "onboard:2"), d(2, "onboard:5")]
    );
    // A group is the device's.
    assert_eq!(
        leds_of(
            &b,
            &LedTarget::Group {
                device: dev(1),
                id: ItemId(1)
            }
        ),
        [d(1, "onboard:2")]
    );
}

#[test]
fn the_default_blinks_orange_on_every_led() {
    let b = bindings();
    let plan = plan(&b, &AppSignal::InputsHeld.default_lines());
    assert_eq!(plan.len(), 3);
    for (_, at, show) in &plan {
        assert_eq!(*at, Duration::ZERO);
        let LedState::Blink {
            between, period, ..
        } = show
        else {
            panic!("{show:?}")
        };
        assert_eq!(*between, None, "what's under");
        assert_eq!(*period, crate::times::Period::Slow);
    }
}

#[test]
fn an_leds_own_line_beats_all_leds_and_a_wait_delays_it() {
    let b = bindings();
    let one = DeviceLed {
        device: dev(2),
        led: led("onboard:5"),
    };
    let lines = vec![
        LedLine::Show {
            targets: vec![LedTarget::All],
            show: LedState::Solid(Color::rgb(255, 0, 0)),
        },
        LedLine::Wait(Some(Duration::from_secs(2))),
        LedLine::Show {
            targets: vec![LedTarget::Led(one)],
            show: LedState::Solid(Color::rgb(0, 255, 0)),
        },
    ];
    let plan = plan(&b, &lines);
    let (_, at, show) = plan.iter().find(|(l, ..)| *l == one).unwrap();
    assert_eq!(*at, Duration::from_secs(2));
    assert_eq!(*show, LedState::Solid(Color::rgb(0, 255, 0)));
    assert_eq!(plan.len(), 3);
}

#[test]
fn a_signal_file_reads_back_and_reset_is_no_file() {
    let mut lines = AppSignal::InputsHeld.default_lines();
    lines.push(LedLine::Wait(Some(Duration::from_millis(500))));
    lines.push(LedLine::Show {
        targets: vec![LedTarget::Group {
            device: dev(1),
            id: ItemId(1),
        }],
        show: LedState::Solid(Color::rgb(0, 0, 255)),
    });
    let text = write_signal(AppSignal::InputsHeld, &lines);
    assert!(text.contains("all = true"), "{text}");
    let (signal, back) = parse_signal(&text).unwrap();
    assert_eq!(signal, AppSignal::InputsHeld);
    assert_eq!(back, lines);

    let mut s = Signals::default();
    assert!(s.is_default(AppSignal::InputsHeld));
    s.set(AppSignal::InputsHeld, Some(back));
    assert!(!s.is_default(AppSignal::InputsHeld));
    s.set(AppSignal::InputsHeld, None);
    assert_eq!(
        s.lines(AppSignal::InputsHeld),
        AppSignal::InputsHeld.default_lines()
    );
}

#[test]
fn all_leds_is_refused_in_a_profile_and_an_unknown_signal_too() {
    let profile = format!(
        "format = {}\n[profile]\nname = \"p\"\n\n[[stack]]\nfrom = {{ device = \"{}\", button = 1 }}\n[[stack.action]]\nto = {{ targets = [{{ all = true }}], color = \"red\" }}\n",
        crate::config::PROFILE_FORMAT,
        dev(1).0
    );
    let err = parse_profile(&profile).unwrap_err().to_string();
    assert!(err.contains("app signals only"), "{err}");
    let text = write_signal(
        AppSignal::InputsHeld,
        &AppSignal::InputsHeld.default_lines(),
    )
    .replace("inputs-held", "nope");
    assert!(parse_signal(&text).is_err());
}

#[test]
fn a_group_deleted_leaves_the_signals_and_one_naming_nothing_is_the_default_again() {
    let gear = LedTarget::Group {
        device: dev(1),
        id: ItemId(1),
    };
    let mut s = Signals::default();
    s.set(
        AppSignal::InputsHeld,
        Some(vec![LedLine::Show {
            targets: vec![gear],
            show: LedState::Solid(Color::rgb(0, 0, 255)),
        }]),
    );
    let changed = s.forget_group(dev(1), ItemId(1));
    assert_eq!(changed, [(AppSignal::InputsHeld, None)]);
    assert!(s.is_default(AppSignal::InputsHeld));
}

/// A signal lights the active profile's devices only: the default's "All LEDs" on two set-up
/// devices, one of them in the profile.
#[test]
fn a_signal_lights_the_profiles_devices_only() {
    let b = bindings();
    let lines = AppSignal::InputsHeld.default_lines();
    let members: std::collections::BTreeSet<DeviceId> = [dev(2), dev(3)].into();
    let on = plan_on(&b, &lines, &members);
    assert_eq!(on.len(), 1, "{on:?}");
    assert_eq!(on[0].0.device, dev(2));
    assert!(plan_on(&b, &lines, &Default::default()).is_empty());
    assert_eq!(
        plan_on(&b, &lines, &[dev(1), dev(2)].into()),
        plan(&b, &lines)
    );
}

/// A part of a key is no signal's, by its address or on "This key".
#[test]
fn a_keys_part_is_refused() {
    for target in [
        "{ device = \"0b1c2d3e-0000-4000-8000-0000000000dd\", led = \"key:9:ring\" }",
        "{ this_key = \"ring\" }",
    ] {
        let text = crate::config::write_signal(
            AppSignal::InputsHeld,
            &AppSignal::InputsHeld.default_lines(),
        );
        let text = text.replace("{ all = true }", target);
        assert!(text.contains(target), "{text}");
        let e = crate::config::parse_signal(&text).unwrap_err().to_string();
        assert!(
            e.contains("part of a key") || e.contains("app signal's"),
            "{e}"
        );
    }
}
