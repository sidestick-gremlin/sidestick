//! Which real devices drive each vJoy device in the active modes (the live output's colored line).

use std::collections::BTreeSet;

use super::*;

const D: &str = "00000000-0000-0000-0000-00000000000";

/// Stick 1, throttle 2, pedals 3 and 4 (merged), a zone on 5. Combat at start; Missile held over it by stick
/// button 1.
fn profile() -> Profile {
    let text = format!(
        r#"format = 1
[profile]
name = "Drivers"
start_mode = "m1"

[[mode]]
id = "m1"
name = "Combat"

[[mode]]
id = "m2"
name = "Flight"

[[mode]]
id = "m3"
name = "Missile"
parent = "m1"

[[macro]]
name = "Fire"
steps = [{{ vjoy = 3, button = 2 }}]

[[merge]]
id = "mg4"
name = "Rudder"
from = [{{ device = "{D}3", axis = "z" }}, {{ device = "{D}4", axis = "z" }}]
how = "max"

[[stack]]
from = {{ device = "{D}1", button = 1 }}
[[stack.action]]
switch = {{ temporary = "m3" }}

[[stack]]
from = {{ device = "{D}1", axis = "x" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "x" }}

[[stack]]
from = {{ device = "{D}2", axis = "x" }}
mode = "m1"
[[stack.action]]
to = {{ vjoy = 1, axis = "y" }}

[[stack]]
from = {{ merge = "mg4" }}
[[stack.action]]
to = {{ vjoy = 2, axis = "z" }}

[[stack]]
from = {{ device = "{D}5", axis = "x" }}
[[stack.action]]
zone = {{ id = "z5", name = "Far", in = [90, 100] }}

[[stack]]
from = {{ zone = "z5" }}
[[stack.action]]
to = {{ vjoy = 3, button = 1 }}

[[stack]]
from = {{ device = "{D}1", button = 2 }}
mode = "m3"
[[stack.action]]
to = {{ macro = "Fire" }}

[[stack]]
from = {{ device = "{D}2", button = 3 }}
[[stack.action]]
to = {{ vjoy = 4, button = 1 }}
enabled = false
"#
    );
    crate::config::parse_profile(&text).unwrap()
}

fn set(devices: &[u128]) -> BTreeSet<DeviceId> {
    devices.iter().map(|&n| device(n)).collect()
}

#[test]
fn each_vjoy_device_gets_the_real_devices_in_charge() {
    let p = profile();
    let mut e = Evaluator::default();
    e.step(&p, &state(&[b(1, false)]), ms(0));
    let drivers = e.vjoy_drivers(&p);
    // Combat: the throttle's own stack counts; the merge shows its pedals, the zone its axis's device; the
    // disabled action drives nothing (no vJoy 4).
    assert_eq!(
        drivers.keys().copied().collect::<Vec<_>>(),
        vec![VJoyId(1), VJoyId(2), VJoyId(3)]
    );
    assert_eq!(drivers[&VJoyId(1)], set(&[1, 2]));
    assert_eq!(drivers[&VJoyId(2)], set(&[3, 4]));
    assert_eq!(drivers[&VJoyId(3)], set(&[5]));

    // Missile held: its macro brings the stick onto vJoy 3; Combat's stacks still count under it.
    e.step(&p, &state(&[b(1, true)]), ms(10));
    assert!(e.take_modes_changed());
    let drivers = e.vjoy_drivers(&p);
    assert_eq!(drivers[&VJoyId(1)], set(&[1, 2]));
    assert_eq!(drivers[&VJoyId(3)], set(&[1, 5]));
}

#[test]
fn a_mode_without_the_stack_leaves_its_device_out() {
    let mut p = profile();
    p.start_mode = ModeId(2);
    let mut e = Evaluator::default();
    e.step(&p, &state(&[b(1, false)]), ms(0));
    // Flight: the throttle's stack is Combat's only.
    assert_eq!(e.vjoy_drivers(&p)[&VJoyId(1)], set(&[1]));
}

#[test]
fn a_zone_whose_axis_isnt_in_charge_drives_nothing() {
    let mut p = profile();
    // The zone's axis stack moved to Flight: in Combat the zone doesn't run (C14).
    p.stacks[4].mode = ModeId(2);
    let mut e = Evaluator::default();
    e.step(&p, &state(&[b(1, false)]), ms(0));
    assert!(!e.vjoy_drivers(&p).contains_key(&VJoyId(3)));
}

#[test]
fn each_vjoy_output_has_where_its_driven_from() {
    use crate::output::{Output, VJoyHat};
    let p = profile();
    let mut e = Evaluator::default();
    e.step(&p, &state(&[b(1, false)]), ms(0));
    let places = e.vjoy_output_places(&p);
    let axis = |dev, a| input(dev, Control::Axis(a));
    // Combat: the stick on X (a Default stack), the throttle on Y (Combat's), the merge at its first pedal, the
    // zone's button at the axis defining it; the disabled one nowhere.
    assert_eq!(
        places[&Output::VJoyAxis(vaxis(1, Axis::X))],
        (ModeId::DEFAULT, axis(1, Axis::X))
    );
    assert_eq!(
        places[&Output::VJoyAxis(vaxis(1, Axis::Y))],
        (ModeId(1), axis(2, Axis::X))
    );
    assert_eq!(
        places[&Output::VJoyAxis(vaxis(2, Axis::Z))],
        (ModeId::DEFAULT, axis(3, Axis::Z))
    );
    assert_eq!(
        places[&Output::VJoyButton(vbutton(3, 1))],
        (ModeId::DEFAULT, axis(5, Axis::X))
    );
    assert!(!places.contains_key(&Output::VJoyButton(vbutton(4, 1))));
    assert!(!places.contains_key(&Output::VJoyHat(VJoyHat {
        device: VJoyId(1),
        hat: 1
    })));

    // Missile held: its macro's button, at the stick's button 2 in Missile.
    e.step(&p, &state(&[b(1, true)]), ms(10));
    let places = e.vjoy_output_places(&p);
    assert_eq!(
        places[&Output::VJoyButton(vbutton(3, 2))],
        (ModeId(3), input(1, Control::Button(2)))
    );
}
