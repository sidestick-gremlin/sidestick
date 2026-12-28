use super::*;
use crate::calibration::{AxisSetupState, DeviceCalibration};
use crate::input::Axis;

fn warbrd(path: &str) -> Fingerprint {
    Fingerprint {
        vid: 0x3344,
        pid: 0x40D7,
        name: "VPC WarBRD".into(),
        serial: None,
        interface: Some(0),
        path: Some(path.into()),
        axes: vec![Axis::X, Axis::Y],
        buttons: 30,
        hats: 0,
    }
}

fn skipped(axis: Axis) -> DeviceCalibration {
    [(axis, AxisSetupState::Skipped)].into()
}

/// Twins at `ports`, labeled as given, each calibrated on an axis of its own (port 1: X, the others Y), so a test sees
/// where each piece of hardware's calibration went.
fn twins(labels: &[&str]) -> (Bindings, Vec<DeviceId>) {
    let mut b = Bindings::default();
    let axes = [Axis::X, Axis::Y, Axis::Z];
    let ids: Vec<DeviceId> = (labels.iter().enumerate())
        .map(|(i, l)| {
            let id = b.add((*l).into(), warbrd(&format!("port{}", i + 1)));
            b.devices[i].calibration = skipped(axes[i]);
            id
        })
        .collect();
    (b, ids)
}

fn plugged(b: &Bindings, ids: &[DeviceId]) -> Vec<(Option<DeviceId>, Fingerprint)> {
    (ids.iter())
        .map(|id| (Some(*id), b.get(*id).unwrap().fingerprint.clone()))
        .collect()
}

fn path(b: &Bindings, id: DeviceId) -> &str {
    b.get(id).unwrap().fingerprint.path.as_deref().unwrap()
}

#[test]
fn twins_are_the_model_without_a_serial_ignored_ones_left_out() {
    let (mut b, ids) = twins(&["Left", "Right", "Spare"]);
    let mut other = warbrd("port9");
    other.pid = 0x0196;
    b.add("Throttle".into(), other);
    let mut serial = warbrd("port8");
    serial.serial = Some("A1".into());
    b.add("With a serial".into(), serial);
    b.devices[2].not_used = true;
    assert_eq!(twins_of(&b, ids[0]), ids[..2]);
    assert_eq!(twins_of(&b, ids[2]), ids, "an ignored one asked for itself");
}

/// Two twins with labels of their own: one pick names both, the other card takes the other label, and the swap moves
/// the hardware's data, not the role's (the swap rule).
#[test]
fn two_bound_twins_swap_with_one_pick() {
    let (mut b, ids) = twins(&["Left", "Right"]);
    b.devices[0].color = Some(crate::led::Color::rgb(1, 2, 3));
    let cards = cards(&ids, &plugged(&b, &ids));
    let mut n = Naming::new(&b, &ids, cards);
    assert!(n.dropdown);
    assert!(!n.ready());
    // The user moves the first card: it's "Right".
    n.pick(0, ids[1]);
    assert!(n.named(0) && n.named(1), "the other follows");
    assert_eq!((n.label_of(0), n.label_of(1)), ("Right", "Left"));
    assert_eq!(n.role_of(0), Some(ids[1]), "its color: Right's");
    assert!(n.ready());
    let plan = n.plan();
    assert_eq!(plan.takes(), [(ids[1], ids[0]), (ids[0], ids[1])].into());
    plan.apply(&mut b).unwrap();
    // "Right" reads port 1 now, with port 1's calibration; labels and colors stayed with their bindings.
    assert_eq!(path(&b, ids[1]), "port1");
    assert_eq!(b.get(ids[1]).unwrap().calibration, skipped(Axis::X));
    assert_eq!(path(&b, ids[0]), "port2");
    assert_eq!(b.get(ids[0]).unwrap().calibration, skipped(Axis::Y));
    assert_eq!(b.get(ids[0]).unwrap().label, "Left");
    assert_eq!(
        b.get(ids[0]).unwrap().color,
        Some(crate::led::Color::rgb(1, 2, 3))
    );
}

#[test]
fn picking_what_it_already_is_changes_nothing() {
    let (b, ids) = twins(&["Left", "Right"]);
    let mut n = Naming::new(&b, &ids, cards(&ids, &plugged(&b, &ids)));
    n.pick(1, ids[1]);
    assert!(n.ready());
    let plan = n.plan();
    assert!(plan.takes().is_empty());
    assert!(plan.is_empty(&b));
}

/// Three or more: each pick a swap with the label's holder, its card to name again; the last one follows.
#[test]
fn three_twins_each_named_in_turn() {
    let (mut b, ids) = twins(&["A", "B", "C"]);
    let mut n = Naming::new(&b, &ids, cards(&ids, &plugged(&b, &ids)));
    n.pick(0, ids[1]); // card 0 is B: card 1 holds A now, unnamed
    assert!(n.named(0) && !n.named(1) && !n.named(2));
    assert_eq!(n.label_of(1), "A");
    n.pick(1, ids[2]); // card 1 is C: card 2 holds A; the last left follows
    assert!(n.named(1) && n.named(2), "the last one follows");
    assert_eq!(
        (n.label_of(0), n.label_of(1), n.label_of(2)),
        ("B", "C", "A")
    );
    // Named again, its label taken from card 0: card 0 is the only one left, so it follows with the label left.
    n.pick(2, ids[1]);
    assert!(n.named(2) && n.named(0));
    assert!(n.ready());
    assert_eq!(
        (n.label_of(0), n.label_of(1), n.label_of(2)),
        ("A", "C", "B")
    );
    n.plan().apply(&mut b).unwrap();
    assert_eq!(path(&b, ids[0]), "port1");
    assert_eq!(path(&b, ids[2]), "port2");
    assert_eq!(b.get(ids[2]).unwrap().calibration, skipped(Axis::Y));
    assert_eq!(path(&b, ids[1]), "port3");
    assert_eq!(b.get(ids[1]).unwrap().calibration, skipped(Axis::Z));
}

/// D20: twins bound on sight share the device's name: a name field per card, the name to its own binding, no swap.
#[test]
fn twins_with_one_label_get_name_fields() {
    let (mut b, ids) = twins(&["VPC WarBRD", "VPC WarBRD"]);
    let mut n = Naming::new(&b, &ids, cards(&ids, &plugged(&b, &ids)));
    assert!(!n.dropdown);
    assert_eq!(n.label_of(0), "VPC WarBRD 1", "prefilled, a number added");
    assert_eq!(n.label_of(1), "VPC WarBRD 2");
    assert!(!n.ready(), "prefilled isn't said");
    n.name(1, "Left");
    n.name(0, " left ");
    assert!(n.clashes(0) && n.clashes(1), "the same name twice");
    assert!(!n.ready());
    n.name(0, "Right");
    assert!(n.ready());
    assert!(n.plan().takes().is_empty(), "no swap");
    n.plan().apply(&mut b).unwrap();
    assert_eq!(b.get(ids[0]).unwrap().label, "Right");
    assert_eq!(b.get(ids[1]).unwrap().label, "Left");
    assert_eq!(path(&b, ids[0]), "port1", "each device as it is");
    n.name(0, "  ");
    assert!(!n.ready(), "an empty name");
}

/// Labels differing only in case ("Left", "left": a hand edit) are one label, as the twins card sees them: name fields,
/// so Done can't keep both and leave the card up.
#[test]
fn labels_differing_only_in_case_get_name_fields() {
    let (b, ids) = twins(&["Left", " left"]);
    let n = Naming::new(&b, &ids, cards(&ids, &plugged(&b, &ids)));
    assert!(!n.dropdown);
    assert_eq!(n.label_of(0), "Left 1");
    assert_eq!(n.label_of(1), "left 2");
}

/// A twin on a new port (D1) isn't bound: its card is paired with the twin not plugged in, and naming it writes its new
/// port. Picking the other label swaps, as with two bound.
#[test]
fn a_twin_on_a_new_port_pairs_with_the_one_away() {
    let (mut b, ids) = twins(&["Left", "Right"]);
    let listed = vec![
        (None, warbrd("port7")),
        (Some(ids[0]), b.get(ids[0]).unwrap().fingerprint.clone()),
    ];
    let cards = cards(&ids, &listed);
    assert_eq!(
        cards.iter().map(|c| c.hardware).collect::<Vec<_>>(),
        [ids[1], ids[0]],
        "the listing's order; the new port paired with Right, the one away"
    );
    let start = b.clone();
    let mut n = Naming::new(&b, &ids, cards.clone());
    assert_eq!(n.label_of(0), "Right");
    n.pick(0, ids[1]);
    n.plan().apply(&mut b).unwrap();
    assert_eq!(path(&b, ids[1]), "port7", "Right on its new port");
    assert_eq!(
        b.get(ids[1]).unwrap().calibration,
        skipped(Axis::Y),
        "kept on its place"
    );
    assert_eq!(path(&b, ids[0]), "port1");
    // Again from the same start, the other way: the new port is Left.
    let mut b = start;
    let mut n = Naming::new(&b, &ids, cards);
    n.pick(0, ids[0]);
    n.plan().apply(&mut b).unwrap();
    assert_eq!(path(&b, ids[0]), "port7");
    assert_eq!(path(&b, ids[1]), "port1");
    assert_eq!(
        b.get(ids[1]).unwrap().calibration,
        skipped(Axis::X),
        "port 1's"
    );
}

#[test]
fn a_maybe_with_no_twin_away_gets_no_card() {
    let (b, ids) = twins(&["Left", "Right"]);
    let mut listed = plugged(&b, &ids);
    listed.push((None, warbrd("port9")));
    assert_eq!(cards(&ids, &listed).len(), 2);
}

/// Three twins, two plugged in: a label of the one away moves it onto a card, the card's old role away; the last card
/// doesn't follow by itself (a label is off the cards).
#[test]
fn a_twin_away_can_be_picked() {
    let (mut b, ids) = twins(&["A", "B", "C"]);
    let mut n = Naming::new(&b, &ids, cards(&ids, &plugged(&b, &ids[..2])));
    n.pick(0, ids[2]);
    assert!(n.named(0) && !n.named(1), "C is away: B doesn't follow");
    n.pick(1, ids[1]);
    assert!(n.ready());
    n.plan().apply(&mut b).unwrap();
    assert_eq!(path(&b, ids[2]), "port1");
    assert_eq!(b.get(ids[2]).unwrap().calibration, skipped(Axis::X));
    assert_eq!(path(&b, ids[0]), "port3", "A takes C's place, away");
    assert_eq!(b.get(ids[0]).unwrap().calibration, skipped(Axis::Z));
}

#[test]
fn done_is_refused_when_the_bindings_changed_meanwhile() {
    let (mut b, ids) = twins(&["Left", "Right"]);
    let mut n = Naming::new(&b, &ids, cards(&ids, &plugged(&b, &ids)));
    n.pick(0, ids[1]);
    let plan = n.plan();
    b.rebind(ids[1], warbrd("port5"));
    let before = b.clone();
    assert!(plan.apply(&mut b).is_err());
    assert_eq!(b, before, "nothing changed");
}

/// Both twins on new ports: which old one each is can't be known, so no guess, the naming is the answer, each name keeps
/// its own calibration and nothing moves under `Place`; only the new ports are written.
#[test]
fn both_moved_the_naming_is_the_answer() {
    let (mut b, ids) = twins(&["Left", "Right"]);
    let listed = vec![(None, warbrd("port7")), (None, warbrd("port8"))];
    let cards = cards(&ids, &listed);
    assert!(cards.iter().all(|c| !c.bound));
    let mut n = Naming::new(&b, &ids, cards);
    // The stick on port 7 is Right.
    n.pick(0, ids[1]);
    assert!(n.ready());
    let plan = n.plan();
    assert!(plan.takes().is_empty(), "no baseline or health moves");
    plan.apply(&mut b).unwrap();
    assert_eq!(path(&b, ids[1]), "port7");
    assert_eq!(path(&b, ids[0]), "port8");
    assert_eq!(
        b.get(ids[1]).unwrap().calibration,
        skipped(Axis::Y),
        "Right's own"
    );
    assert_eq!(
        b.get(ids[0]).unwrap().calibration,
        skipped(Axis::X),
        "Left's own"
    );
}

/// A twin picked in "Which device is this?" and named here since: what it was before that pick is over, its hardware is
/// another. A twin the naming doesn't move keeps its own.
#[test]
fn naming_ends_an_earlier_pick() {
    let (mut b, ids) = twins(&["Left", "Right", "Spare"]);
    for (id, port) in ids.iter().zip(["port4", "port5", "port6"]) {
        b.confirm(*id, warbrd(port));
    }
    let mut n = Naming::new(&b, &ids, cards(&ids, &plugged(&b, &ids)));
    n.pick(0, ids[1]);
    n.plan().apply(&mut b).unwrap();
    assert_eq!(path(&b, ids[0]), "port5");
    let picked: Vec<bool> = b.devices.iter().map(|d| d.pick.is_some()).collect();
    assert_eq!(picked, [false, false, true]);
}
