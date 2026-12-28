use super::*;
use crate::bindings::Fingerprint;
use crate::calibration::{AxisSetupState, DeviceCalibration};
use crate::config::{parse_profile, write_profile};
use crate::input::Axis;
use crate::park::ParkedDevice;

const STICK: &str = "00000000-0000-0000-0000-000000000001";
const THROTTLE: &str = "00000000-0000-0000-0000-000000000002";

fn id(s: &str) -> DeviceId {
    DeviceId(uuid::Uuid::parse_str(s).unwrap())
}

/// The stick: Y with a "Forward" zone (read by a throttle stack's condition) and button 1. The throttle: Z, and a
/// button gated on the stick's button 3.
const PROFILE: &str = r#"
format = 1

[profile]
name = "Test"

[[device]]
id = "00000000-0000-0000-0000-000000000001"

[[device]]
id = "00000000-0000-0000-0000-000000000002"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "y" }

[[stack.action]]
to = { vjoy = 1, axis = "y" }

[[stack.action]]
zone = { id = "z3", name = "Forward", in = [50, 100] }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }

[[stack.action]]
to = { vjoy = 1, button = 2 }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000002", axis = "z" }

[[stack.action]]
to = { vjoy = 2, axis = "z" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000002", button = 1 }
when = [{ device = "00000000-0000-0000-0000-000000000001", button = 3 }]

[[stack.action]]
to = { vjoy = 2, button = 1 }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000002", button = 2 }
when = [{ zone = "z3" }]

[[stack.action]]
to = { vjoy = 2, button = 2 }
"#;

#[test]
fn a_profile_loses_its_stacks_and_says_what_stays() {
    let profile = parse_profile(PROFILE).unwrap();
    let cut = cut_profile(&profile, id(STICK)).unwrap();
    assert_eq!(cut.stacks, 2, "Y and button 1");
    assert!(cut.member);
    // The throttle's button 1 still reads the stick's button 3; its button 2 read the zone, broken now.
    assert_eq!(cut.stays, 1);
    assert_eq!(cut.broken, 1);
    // What's written names the stick only where the dialog says it stays.
    let text = write_profile(&cut.profile);
    assert_eq!(text.matches(STICK).count(), cut.stays, "{text}");
    assert!(parse_profile(&text).is_ok());
}

#[test]
fn a_profile_without_it_is_left_alone() {
    let profile = parse_profile(PROFILE).unwrap();
    let other = "00000000-0000-0000-0000-000000000009";
    assert_eq!(cut_profile(&profile, id(other)), None);
}

#[test]
fn a_member_with_no_stack_still_leaves() {
    let profile = parse_profile(
        r#"
format = 1
[profile]
name = "T"
[[device]]
id = "00000000-0000-0000-0000-000000000001"
"#,
    )
    .unwrap();
    let cut = cut_profile(&profile, id(STICK)).unwrap();
    assert_eq!(cut.stacks, 0);
    assert!(cut.profile.device_list.is_empty());
}

#[test]
fn its_parked_stacks_go_and_no_other() {
    let profile = parse_profile(PROFILE).unwrap();
    let mut archive = Archive::default();
    let (rest, parked) = park(&profile, id(STICK), "2026-12-10");
    archive.put(parked);
    let (_, parked): (_, ParkedDevice) = park(&rest, id(THROTTLE), "2026-12-10");
    archive.put(parked);
    assert_eq!(cut_archive(&mut archive, id(STICK)), Some(2));
    assert_eq!(archive.devices.len(), 1);
    assert_eq!(cut_archive(&mut archive, id(STICK)), None);
}

fn stick(serial: Option<&str>) -> Fingerprint {
    Fingerprint {
        vid: 0x3344,
        pid: 0x0001,
        name: "Stick".into(),
        serial: serial.map(String::from),
        interface: None,
        path: None,
        axes: vec![Axis::X, Axis::Y],
        buttons: 10,
        hats: 0,
    }
}

fn calibrated() -> DeviceCalibration {
    let mut c = DeviceCalibration::default();
    c.insert(Axis::X, AxisSetupState::Skipped);
    c
}

/// After the cut, the same unit plugged in again gets nothing back (H26: "what goes goes for real").
#[test]
fn the_bindings_forget_it_and_its_unit() {
    let mut b = Bindings::default();
    let gone = b.add("Stick".into(), stick(Some("A1")));
    b.devices[0].calibration = calibrated();
    // A unit swapped out before, kept for its next plug-in (H4): another serial, untouched.
    b.units
        .insert(stick(Some("B2")).unit().unwrap(), calibrated());
    let cut = cut_bindings(&mut b, gone).unwrap();
    assert_eq!(cut.id, gone);
    assert!(b.devices.is_empty());
    assert_eq!(b.units.len(), 1);
    let again = b.add("Stick".into(), stick(Some("A1")));
    assert!(b.get(again).unwrap().calibration.is_empty());
    assert_eq!(cut_bindings(&mut b, gone), None);
}

/// A serial two places share was never a key (H4): a unit kept under it isn't this device's.
#[test]
fn a_shared_serial_keeps_its_unit() {
    let mut b = Bindings::default();
    let one = b.add("Stick".into(), stick(Some("SAME")));
    b.add("Stick".into(), stick(Some("SAME")));
    b.units
        .insert(stick(Some("SAME")).unit().unwrap(), calibrated());
    cut_bindings(&mut b, one);
    assert_eq!(b.devices.len(), 1);
    assert_eq!(b.units.len(), 1);
}
