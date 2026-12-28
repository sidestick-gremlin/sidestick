use super::*;
use crate::calibration::{AxisSetupState, DeviceCalibration};
use crate::config::{parse_bindings, parse_profile, write_bindings};

fn throttle() -> Fingerprint {
    Fingerprint {
        vid: 0x3344,
        pid: 0x0196,
        name: "VPC VMAX Prime Throttle".into(),
        serial: Some("02345A00".into()),
        interface: Some(0),
        path: Some("vmax".into()),
        axes: vec![Axis::X, Axis::Y],
        buttons: 55,
        hats: 0,
    }
}

/// The throttle renamed in its software, seven buttons fewer.
fn renamed() -> Fingerprint {
    Fingerprint {
        name: "VMAX Throttle".into(),
        buttons: 48,
        ..throttle()
    }
}

fn pad(port: &str) -> Fingerprint {
    Fingerprint {
        vid: 0x054C,
        pid: 0x0CE6,
        name: "DualSense Wireless Controller".into(),
        serial: None,
        interface: Some(3),
        path: Some(port.into()),
        axes: vec![Axis::X, Axis::Y],
        buttons: 15,
        hats: 1,
    }
}

fn skipped(axis: Axis) -> DeviceCalibration {
    [(axis, AxisSetupState::Skipped)].into()
}

/// Bindings with each device calibrated, so a test sees whether a pick keeps it.
fn bindings(devices: &[(&str, Fingerprint)]) -> (Bindings, Vec<DeviceId>) {
    let mut b = Bindings::default();
    let ids = (devices.iter())
        .map(|(l, f)| b.add((*l).into(), f.clone()))
        .collect();
    for d in &mut b.devices {
        d.calibration = skipped(Axis::X);
    }
    (b, ids)
}

/// What each device was matched to, ignoring the ones in doubt.
fn bound(b: &Bindings, connected: &[Fingerprint]) -> Vec<(DeviceId, usize)> {
    (match_devices(b, connected).into_iter())
        .filter_map(|(id, m)| match m {
            Match::Bound(i) => Some((id, i)),
            _ => None,
        })
        .collect()
}

fn ask(listed: usize, known: &[DeviceId]) -> Ask {
    Ask {
        listed,
        known: known.to_vec(),
    }
}

/// D3: renamed in its software. Picked, it's found and keeps everything; taken back, it's asked about again.
#[test]
fn a_changed_device_is_asked_picked_and_taken_back() {
    let (mut b, ids) = bindings(&[("Throttle", throttle())]);
    let now = [renamed()];
    assert_eq!(doubts(&b, &now).asks, [ask(0, &ids)]);
    assert!(!b.can_take_back(ids[0], &now), "nothing picked yet");

    assert!(b.confirm(ids[0], renamed()));
    assert_eq!(doubts(&b, &now), Doubts::default());
    assert_eq!(bound(&b, &now), [(ids[0], 0)]);
    assert_eq!(b.devices[0].calibration, skipped(Axis::X));
    assert_eq!(b.devices[0].label, "Throttle");

    // Set up since: it stays with the known one.
    b.devices[0].calibration = skipped(Axis::Y);
    assert!(b.can_take_back(ids[0], &now));
    assert!(!b.can_take_back(ids[0], &[]), "unplugged: nothing to ask");
    assert!(b.take_back(ids[0]));
    assert_eq!(b.devices[0].fingerprint, throttle());
    assert_eq!(b.devices[0].calibration, skipped(Axis::Y));
    assert_eq!(b.devices[0].pick, None);
    assert_eq!(doubts(&b, &now).asks, [ask(0, &ids)]);
    assert!(!b.take_back(ids[0]), "once");
}

/// "A new device": bound on its own, the known one offline, neither asked about any more. Taken back: gone, asked again.
#[test]
fn a_new_device_gets_a_binding_of_its_own() {
    let (mut b, ids) = bindings(&[("Throttle", throttle())]);
    let now = [renamed()];
    let new = b.add_picked("VMAX Throttle".into(), renamed());
    assert_eq!(doubts(&b, &now), Doubts::default());
    assert_eq!(bound(&b, &now), [(new, 0)]);
    assert!(b.get(new).unwrap().untouched(false));
    assert!(b.can_take_back(new, &now));
    assert!(!b.can_take_back(ids[0], &now));
    assert!(b.take_back(new));
    assert_eq!(b.get(new), None);
    assert_eq!(doubts(&b, &now).asks, [ask(0, &ids)]);
}

/// Taken back with nothing left it could be (the known one removed meanwhile): it would come straight back as a new device.
#[test]
fn a_new_device_with_no_known_one_left_isnt_taken_back() {
    let (mut b, ids) = bindings(&[("Throttle", throttle())]);
    let new = b.add_picked("VMAX Throttle".into(), renamed());
    b.remove(ids[0]);
    assert!(!b.can_take_back(new, &[renamed()]));
}

/// The vendor ID changed with the same serial: a pick keeps the calibration, where a rebind takes it for another unit.
#[test]
fn a_pick_keeps_the_calibration_whatever_the_ids_say() {
    let (mut b, ids) = bindings(&[("Throttle", throttle())]);
    let other_vendor = Fingerprint {
        vid: 0x1234,
        ..throttle()
    };
    assert_eq!(
        doubts(&b, std::slice::from_ref(&other_vendor)).asks,
        [ask(0, &ids)]
    );
    let mut rebound = b.clone();
    rebound.rebind(ids[0], other_vendor.clone());
    assert!(rebound.devices[0].calibration.is_empty());
    b.confirm(ids[0], other_vendor);
    assert_eq!(b.devices[0].calibration, skipped(Axis::X));
    // In the file too, and back.
    let mut read = parse_bindings(&write_bindings(&b)).unwrap();
    assert_eq!(read, b);
    read.take_back(ids[0]);
    assert_eq!(read.devices[0].calibration, skipped(Axis::X));
}

/// One never calibrated here gets what its serial had before.
#[test]
fn a_pick_with_no_calibration_gets_its_units_back() {
    let (mut b, ids) = bindings(&[("Throttle", throttle())]);
    b.devices[0].calibration = DeviceCalibration::default();
    let other_vendor = Fingerprint {
        vid: 0x1234,
        ..throttle()
    };
    b.units
        .insert(other_vendor.unit().unwrap(), skipped(Axis::Y));
    b.confirm(ids[0], other_vendor);
    assert_eq!(b.devices[0].calibration, skipped(Axis::Y));
    assert!(b.units.is_empty());
}

/// Two pads bound, one plugged in on a new port: either may be it (D1).
#[test]
fn one_of_two_pads_on_a_new_port_lists_both() {
    let (mut b, ids) = bindings(&[("Mine", pad("a")), ("The kids'", pad("b"))]);
    let now = [pad("c")];
    let d = doubts(&b, &now);
    assert_eq!(d.asks, [ask(0, &ids)]);
    assert!(d.twins.is_empty());
    assert_eq!(d.about(ids[1]).count(), 1);
    b.confirm(ids[0], pad("c"));
    assert_eq!(bound(&b, &now), [(ids[0], 0)]);
    assert_eq!(doubts(&b, &now), Doubts::default(), "the kids' is offline");
    assert!(b.can_take_back(ids[0], &now));

    // The kids' removed since: put back, there's no doubt left and it would be found by itself (D39).
    b.remove(ids[1]);
    assert!(!b.can_take_back(ids[0], &now));
}

/// Two identical ones plugged in with their twins bound: "Tell them apart", whether one or both moved.
#[test]
fn two_twins_plugged_in_stay_with_tell_them_apart() {
    let (mut b, ids) = bindings(&[("Mine", pad("a")), ("The kids'", pad("b"))]);
    let one_moved = doubts(&b, &[pad("a"), pad("c")]);
    assert!(one_moved.asks.is_empty());
    assert_eq!(one_moved.twins, [ids[1]].into());
    let both_moved = doubts(&b, &[pad("c"), pad("d")]);
    assert!(both_moved.asks.is_empty());
    assert_eq!(both_moved.twins, ids.iter().copied().collect());

    // A pick, then the other one plugged in: taking it back would only lead there.
    b.confirm(ids[0], pad("c"));
    assert!(!b.can_take_back(ids[0], &[pad("c"), pad("d")]));
}

/// One bound, two like it plugged in elsewhere: no twin to tell it from, so both are asked about; the one picked, the other is
/// a new device.
#[test]
fn one_known_and_two_like_it_are_asked_about_one_by_one() {
    let (mut b, ids) = bindings(&[("Mine", pad("a"))]);
    let now = [pad("c"), pad("d")];
    assert_eq!(doubts(&b, &now).asks, [ask(0, &ids), ask(1, &ids)]);
    b.confirm(ids[0], pad("d"));
    assert_eq!(bound(&b, &now), [(ids[0], 1)]);
    assert_eq!(doubts(&b, &now), Doubts::default());

    // The other way, the first is new: both are bound now, so the second is "Tell them apart"'s.
    let (mut b, ids) = bindings(&[("Mine", pad("a"))]);
    let new = b.add_picked("Pad".into(), pad("c"));
    assert_eq!(bound(&b, &now), [(new, 0)]);
    let d = doubts(&b, &now);
    assert_eq!(
        d.twins,
        ids.iter().copied().collect(),
        "twins now: both bound"
    );
}

/// H14: an ignored device asks nothing by itself; it's in the list when another one asks.
#[test]
fn an_ignored_device_doesnt_ask() {
    let (mut b, ids) = bindings(&[("Mine", pad("a")), ("The kids'", pad("b"))]);
    b.devices[0].not_used = true;
    assert_eq!(doubts(&b, &[pad("c")]).asks, [ask(0, &ids)]);
    b.devices[1].not_used = true;
    assert_eq!(doubts(&b, &[pad("c")]), Doubts::default());
}

#[test]
fn what_differs() {
    assert_eq!(
        differs(&throttle(), &renamed()),
        [
            Differs::Name {
                was: "VPC VMAX Prime Throttle".into()
            },
            Differs::Buttons { was: 55, is: 48 },
            Differs::Serial(SerialSays::Same),
        ]
    );
    assert_eq!(
        differs(&pad("a"), &pad("c")),
        [Differs::Port, Differs::Serial(SerialSays::None)]
    );
    // New USB IDs: the path holds them, so it says nothing of the port.
    let new_ids = Fingerprint {
        pid: 0x0DF2,
        axes: vec![Axis::X],
        hats: 0,
        serial: Some("S".into()),
        ..pad("c")
    };
    assert_eq!(
        differs(&pad("a"), &new_ids),
        [
            Differs::UsbId {
                was: (0x054C, 0x0CE6),
                is: (0x054C, 0x0DF2)
            },
            Differs::Axes {
                was: vec![Axis::X, Axis::Y],
                is: vec![Axis::X]
            },
            Differs::Hats { was: 1, is: 0 },
            Differs::Serial(SerialSays::Added),
        ]
    );
    let lost = Fingerprint {
        serial: None,
        ..throttle()
    };
    assert_eq!(
        differs(&throttle(), &lost),
        [Differs::Serial(SerialSays::Lost)]
    );
}

#[test]
fn before_a_pick_only_what_is_true_of_all() {
    let port = vec![Differs::Port, Differs::Serial(SerialSays::None)];
    let more = vec![
        Differs::Buttons { was: 14, is: 15 },
        Differs::Port,
        Differs::Serial(SerialSays::None),
    ];
    assert_eq!(shared(&[port.clone(), more]), port);
    assert_eq!(shared(std::slice::from_ref(&port)), port);
    assert!(shared(&[]).is_empty());
}

#[test]
fn the_mappings_a_pick_loses_are_counted() {
    let id = DeviceId(uuid::Uuid::from_u128(7));
    let other = DeviceId(uuid::Uuid::from_u128(8));
    let mut text = String::from("format = 1\n[profile]\nname = \"P\"\n");
    // Button 60 was gone before the pick; 50 and 55 go with it; the other device's isn't its own.
    for (device, button) in [(id, 3), (id, 50), (id, 55), (id, 60), (other, 50)] {
        text += &format!(
            "\n[[stack]]\nfrom = {{ device = \"{device}\", button = {button} }}\n\n[[stack.action]]\nto = {{ vjoy = 1, button = {button} }}\n"
        );
    }
    let p = parse_profile(&text).unwrap();
    assert_eq!(mappings_lost(&p, id, &throttle(), &renamed()), 2);
    assert_eq!(mappings_lost(&p, id, &throttle(), &throttle()), 0);
}

/// "Not a new device…" is there only while there's nothing to lose.
#[test]
fn a_device_set_up_is_touched() {
    let (mut b, _) = bindings(&[]);
    let id = b.add_picked("DualSense Wireless Controller".into(), pad("a"));
    let fresh = b.get(id).unwrap().clone();
    assert!(fresh.untouched(false));
    let changed = |edit: &dyn Fn(&mut crate::bindings::Binding)| {
        let mut b = fresh.clone();
        edit(&mut b);
        b.untouched(true)
    };
    assert!(!changed(&|b| b.calibration = skipped(Axis::X)));
    assert!(!changed(&|b| b.label = "Mine".into()));
    assert!(!changed(&|b| b.not_used = true));
    assert!(!changed(&|b| b.no_leds = true));
    let led: crate::led::LedId = "onboard:1".parse().unwrap();
    assert!(!changed(&|b| {
        b.leds.insert(led, crate::led::Color::rgb(1, 2, 3));
    }));
    // A layout is the user's work, unless it's the model's own.
    let place = |b: &mut crate::bindings::Binding| {
        b.led_layout.insert(led, Default::default());
    };
    assert!(changed(&place));
    let mut placed = fresh.clone();
    place(&mut placed);
    assert!(!placed.untouched(false));
}

/// Kept in the file, both kinds, and only after a pick: an older build refuses a key it doesn't know.
#[test]
fn a_pick_is_kept_in_the_file() {
    let (mut b, ids) = bindings(&[("Throttle", throttle()), ("Mine", pad("a"))]);
    let before = write_bindings(&b);
    assert!(!before.contains("was") && !before.contains("picked_new"));
    b.confirm(ids[0], renamed());
    b.confirm(ids[1], pad("c"));
    b.add_picked("Another".into(), pad("d"));
    let text = write_bindings(&b);
    assert_eq!(parse_bindings(&text).unwrap(), b, "{text}");
}

/// A quiet refresh (another port, a firmware's new product ID) keeps the pick; another unit in its place ends it.
#[test]
fn a_pick_ends_with_its_hardware() {
    let (mut b, ids) = bindings(&[("Throttle", throttle())]);
    b.confirm(ids[0], renamed());
    b.rebind(
        ids[0],
        Fingerprint {
            path: Some("elsewhere".into()),
            ..renamed()
        },
    );
    assert!(b.devices[0].pick.is_some());
    b.rebind(
        ids[0],
        Fingerprint {
            serial: Some("ANOTHER".into()),
            ..renamed()
        },
    );
    assert_eq!(b.devices[0].pick, None);
}
