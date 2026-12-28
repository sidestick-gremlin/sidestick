use super::*;
use crate::bindings::Fingerprint;
use crate::calibration::AxisSetupState;
use crate::game::typed::{KeptTyped, TypedKind, TypedName};
use crate::input::Axis;

fn name(n: &str) -> TypedName {
    TypedName {
        name: n.into(),
        unit: None,
        kind: TypedKind::Plain,
    }
}

fn names(b: &Bindings) -> Vec<String> {
    (b.addon_typed.get("msfs").into_iter().flatten())
        .map(|n| n.name.clone())
        .collect()
}

fn with_device() -> Bindings {
    let mut b = Bindings::default();
    b.add(
        "Stick".into(),
        Fingerprint {
            vid: 1,
            pid: 2,
            name: "Stick".into(),
            serial: None,
            interface: None,
            path: None,
            axes: vec![Axis::X],
            buttons: 10,
            hats: 0,
        },
    );
    b.addon_typed
        .insert("msfs".into(), vec![name("L:A"), name("L:Z")]);
    b
}

/// A rename L:A → L:B, then a calibration and a name added on another profile, then the rename's Ctrl+Z: L:A back in its
/// place, the calibration and L:C kept. Ctrl+Y: L:B again.
#[test]
fn a_steps_undo_puts_back_only_what_it_changed() {
    let before = with_device();
    let mut after = before.clone();
    after.addon_typed.get_mut("msfs").unwrap()[0] = name("L:B");
    let mut now = after.clone();
    now.devices[0]
        .calibration
        .insert(Axis::X, AxisSetupState::Skipped);
    now.addon_typed.get_mut("msfs").unwrap().push(name("L:C"));
    now.addon_labels.insert("msfs".into(), "Sim".into());

    let undone = now.with_step(&after, &before);
    assert_eq!(names(&undone), ["L:A", "L:Z", "L:C"]);
    assert_eq!(
        undone.devices[0].calibration.get(&Axis::X),
        Some(&AxisSetupState::Skipped),
        "the calibration since kept"
    );
    assert_eq!(
        undone.addon_labels.get("msfs").map(String::as_str),
        Some("Sim")
    );

    let redone = undone.with_step(&before, &after);
    assert_eq!(names(&redone), ["L:B", "L:Z", "L:C"]);
}

/// A name the step added goes on its Ctrl+Z (the add-on's list emptied: no empty table left), one it removed comes
/// back at its place; a kept table it removed comes back by its place too.
#[test]
fn an_added_name_goes_a_removed_one_comes_back() {
    let before = with_device();
    let mut after = before.clone();
    after.addon_typed.get_mut("msfs").unwrap().remove(0);
    let kept = KeptTyped {
        at: 1,
        text: "name = 3\n".into(),
        why: "x".into(),
    };
    let mut before_kept = before.clone();
    before_kept
        .addon_typed_kept
        .insert("msfs".into(), vec![kept.clone()]);
    let undone = after.with_step(&after, &before);
    assert_eq!(names(&undone), ["L:A", "L:Z"]);
    let back = after.with_step(&after, &before_kept);
    assert_eq!(back.addon_typed_kept.get("msfs"), Some(&vec![kept]));

    let empty = Bindings {
        devices: before.devices.clone(),
        ..Bindings::default()
    };
    let mut one = empty.clone();
    one.addon_typed.insert("dcs".into(), vec![name("X")]);
    let undone = one.with_step(&one, &empty);
    assert!(!undone.addon_typed.contains_key("dcs"));
}

/// An LED group's delete undone: its groups back, the device's calibration since kept (the same path).
#[test]
fn a_devices_field_the_step_changed_alone_goes_back() {
    let before = with_device();
    let mut after = before.clone();
    after.devices[0].next_group = 7;
    after.devices[0].no_leds = true;
    let mut now = after.clone();
    now.devices[0]
        .calibration
        .insert(Axis::X, AxisSetupState::Ignored);
    let undone = now.with_step(&after, &before);
    assert_eq!(undone.devices[0].next_group, before.devices[0].next_group);
    assert!(!undone.devices[0].no_leds);
    assert_eq!(
        undone.devices[0].calibration.get(&Axis::X),
        Some(&AxisSetupState::Ignored)
    );
}

/// A rename L:A → L:B, then a new L:A (another unit) made on another profile, then the rename's Ctrl+Z: refused, naming
/// L:A, rather than the new L:A replaced. With no new L:A: no clash.
#[test]
fn a_step_over_a_name_made_since_is_refused() {
    let before = with_device();
    let mut after = before.clone();
    after.addon_typed.get_mut("msfs").unwrap()[0] = name("L:B");
    assert_eq!(after.step_clash(&after, &before), None);
    let mut now = after.clone();
    let mut again = name("L:A");
    again.unit = Some("feet".into());
    now.addon_typed.get_mut("msfs").unwrap().push(again);
    assert_eq!(now.step_clash(&after, &before), Some("L:A".into()));
    // Ctrl+Y over a name made since under the new name: the same.
    let undone = after.with_step(&after, &before);
    let mut now = undone.clone();
    let mut again = name("L:B");
    again.unit = Some("knots".into());
    now.addon_typed.get_mut("msfs").unwrap().push(again);
    assert_eq!(now.step_clash(&before, &after), Some("L:B".into()));
}

/// The mirror: the rename's Ctrl+Z would take L:B away, L:B changed since (another unit): refused, naming L:B; L:B as the
/// rename left it: no clash.
#[test]
fn a_step_removing_a_name_changed_since_is_refused() {
    let before = with_device();
    let mut after = before.clone();
    after.addon_typed.get_mut("msfs").unwrap()[0] = name("L:B");
    assert_eq!(after.step_clash(&after, &before), None);
    let mut now = after.clone();
    now.addon_typed.get_mut("msfs").unwrap()[0].unit = Some("feet".into());
    assert_eq!(now.step_clash(&after, &before), Some("L:B".into()));
}
