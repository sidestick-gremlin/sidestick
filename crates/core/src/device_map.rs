//! The device map (DESIGN.md "The device map"): where each bound device is, from one full look at the start, then
//! kept as it is while the app runs.
//!
//! Asking Windows which devices are there takes 0.5-10 s with a game running, and a device's addresses don't change
//! while the app runs. So the start lists the devices once and makes this map: each bound device's reading address
//! (DirectInput's instance, in the app) and its LED address (the HID path of its lights). Every place reads the map; a
//! device that drops and comes back is dialled straight at its addresses. Only the backdoor (Windows' device
//! notifications and a safety listing, on a thread of their own) lists again and hands [`DeviceMap::update`] what it
//! found: a device plugged in late joins the map, one found at another address moves, and the rest stays.
//!
//! In memory only, made again at each start: nothing new in `bindings.toml`. The app keeps it as an `Arc` snapshot
//! that only the start and the backdoor swap, and only when [`Update::map`] says something changed.
//!
//! Generic over the addresses: `R` is how the app reads a device (DirectInput's device info), `L` its LED address
//! (a HID path); both live in crates that depend on this one.

use std::collections::{BTreeMap, BTreeSet};

use crate::bindings::{Bindings, Fingerprint, Match, match_devices};
use crate::input::DeviceId;

/// One bound device's addresses, as last found.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry<R, L> {
    /// How to read it (the app opens it from this).
    pub reading: R,
    /// What it looked like when found: the bindings are refreshed from it (a new USB path, D11's controls).
    pub fingerprint: Fingerprint,
    /// Its LED interface, when it has one we can drive.
    pub leds: Option<L>,
}

/// What a listing changed in the map, for the app to act on and tell the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// In the map now, it wasn't before: found at the start, or plugged in late (it stays silent until it's
    /// ready).
    Arrived(DeviceId),
    /// Found at another address, or the same address describing it differently (a VPC save that changed its
    /// buttons, D11): dial the new entry. Its old handle, if any, is stale.
    Moved(DeviceId),
    /// Its USB product ID changed, its serial and vendor ID the same (a VPC save or a firmware update): still this
    /// device, bound (DESIGN.md "Device identity"), with an orange notice. Comes with [`Change::Moved`] or
    /// [`Change::Arrived`].
    UsbIdChanged {
        device: DeviceId,
        old_pid: u16,
        new_pid: u16,
    },
    /// Could be one of these listed devices (their index), none for sure: the user confirms (D2, D9). Said once,
    /// until it's found or the candidates change.
    ToConfirm {
        device: DeviceId,
        candidates: Vec<usize>,
    },
}

/// Every bound device's addresses. A device unplugged keeps its entry: it's where to dial it when it's back.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceMap<R, L> {
    entries: BTreeMap<DeviceId, Entry<R, L>>,
    /// The devices said to need a confirmation, with their candidates then: said again only when these change.
    asked: BTreeMap<DeviceId, Vec<usize>>,
}

impl<R, L> Default for DeviceMap<R, L> {
    fn default() -> Self {
        Self {
            entries: BTreeMap::new(),
            asked: BTreeMap::new(),
        }
    }
}

/// What [`DeviceMap::update`] found: the new map when anything changed (else keep the one in use, no swap), and
/// what changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Update<R, L> {
    pub map: Option<DeviceMap<R, L>>,
    pub changes: Vec<Change>,
}

impl<R: Clone + PartialEq, L: Clone + PartialEq> DeviceMap<R, L> {
    /// The start's full look: an empty map updated with the first listing (every device found [`Change::Arrived`]).
    pub fn build(
        bindings: &Bindings,
        listed: &[(R, Fingerprint)],
        leds: impl Fn(&Fingerprint) -> Option<L>,
    ) -> (Self, Vec<Change>) {
        let update = Self::default().update(bindings, listed, leds);
        (update.map.unwrap_or_default(), update.changes)
    }

    pub fn get(&self, id: DeviceId) -> Option<&Entry<R, L>> {
        self.entries.get(&id)
    }

    /// The devices in the map, with their entries.
    pub fn iter(&self) -> impl Iterator<Item = (DeviceId, &Entry<R, L>)> {
        self.entries.iter().map(|(&id, e)| (id, e))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The backdoor's listing (`listed`: what's plugged in now; `leds`: the LED address of a device so described),
    /// against the map. A device listed and matched for sure joins or moves; one not listed keeps its entry (it's
    /// unplugged, or HidHide hides it: dialled there when it's back); one that could be several asks.
    pub fn update(
        &self,
        bindings: &Bindings,
        listed: &[(R, Fingerprint)],
        leds: impl Fn(&Fingerprint) -> Option<L>,
    ) -> Update<R, L> {
        let fingerprints: Vec<Fingerprint> = listed.iter().map(|(_, f)| f.clone()).collect();
        let mut next = self.clone();
        let mut changes = Vec::new();
        for (id, m) in match_devices(bindings, &fingerprints) {
            match m {
                Match::Bound(i) => {
                    next.asked.remove(&id);
                    let (reading, fingerprint) = &listed[i];
                    let entry = Entry {
                        reading: reading.clone(),
                        fingerprint: fingerprint.clone(),
                        leds: leds(fingerprint),
                    };
                    let known = bindings.get(id).map(|b| &b.fingerprint);
                    let before = self.entries.get(&id).map(|e| &e.fingerprint).or(known);
                    match self.entries.get(&id) {
                        Some(old) if *old == entry => continue,
                        Some(_) => changes.push(Change::Moved(id)),
                        None => changes.push(Change::Arrived(id)),
                    }
                    if let Some(before) = before
                        && before.pid != fingerprint.pid
                    {
                        changes.push(Change::UsbIdChanged {
                            device: id,
                            old_pid: before.pid,
                            new_pid: fingerprint.pid,
                        });
                    }
                    next.entries.insert(id, entry);
                }
                Match::Ask(candidates) => {
                    if next.asked.get(&id) != Some(&candidates) {
                        next.asked.insert(id, candidates.clone());
                        changes.push(Change::ToConfirm {
                            device: id,
                            candidates,
                        });
                    }
                }
                Match::Offline => {}
            }
        }
        // A binding removed meanwhile (`unbind`) leaves the map.
        let bound: BTreeSet<DeviceId> = bindings.devices.iter().map(|b| b.id).collect();
        next.entries.retain(|id, _| bound.contains(id));
        next.asked.retain(|id, _| bound.contains(id));
        let map = (next != *self).then_some(next);
        Update { map, changes }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Axis;

    fn stick(serial: Option<&str>, path: &str) -> Fingerprint {
        Fingerprint {
            vid: 0x3344,
            pid: 0x40D7,
            name: "RIGHT VPC Stick WarBRD".into(),
            serial: serial.map(Into::into),
            interface: Some(0),
            path: Some(path.into()),
            axes: vec![Axis::X, Axis::Y],
            buttons: 30,
            hats: 0,
        }
    }

    fn rudder() -> Fingerprint {
        Fingerprint {
            vid: 0x3344,
            pid: 0x01F9,
            name: "VPC ACE-Torq Rudder".into(),
            serial: Some("R1".into()),
            interface: Some(0),
            path: Some("port7".into()),
            axes: vec![Axis::Z],
            buttons: 0,
            hats: 0,
        }
    }

    /// The LED path of a Virpil, by its serial (as Windows builds it).
    fn leds(f: &Fingerprint) -> Option<String> {
        f.serial.as_ref().map(|s| format!("leds-{s}"))
    }

    type Map = DeviceMap<&'static str, String>;

    fn bound(fingerprints: &[Fingerprint]) -> (Bindings, Vec<DeviceId>) {
        let mut b = Bindings::default();
        let ids = fingerprints
            .iter()
            .map(|f| b.add(f.name.clone(), f.clone()))
            .collect();
        (b, ids)
    }

    #[test]
    fn the_start_finds_every_bound_device_listed() {
        let (b, ids) = bound(&[stick(Some("A1"), "port1"), rudder()]);
        let (map, changes) = Map::build(&b, &[("di-stick", stick(Some("A1"), "port1"))], leds);
        assert_eq!(changes, vec![Change::Arrived(ids[0])]);
        let entry = map.get(ids[0]).unwrap();
        assert_eq!(entry.reading, "di-stick");
        assert_eq!(entry.leds.as_deref(), Some("leds-A1"));
        // The rudder wasn't plugged in: not in the map, found by the backdoor when it is.
        assert!(map.get(ids[1]).is_none());
        assert_eq!(map.len(), 1);
    }

    #[test]
    fn the_same_listing_again_changes_nothing() {
        let (b, _) = bound(&[stick(Some("A1"), "port1")]);
        let listed = [("di-stick", stick(Some("A1"), "port1"))];
        let (map, _) = Map::build(&b, &listed, leds);
        let update = map.update(&b, &listed, leds);
        assert_eq!(update.map, None, "no swap");
        assert!(update.changes.is_empty());
    }

    #[test]
    fn an_unplugged_device_keeps_its_entry() {
        let (b, ids) = bound(&[stick(Some("A1"), "port1")]);
        let (map, _) = Map::build(&b, &[("di-stick", stick(Some("A1"), "port1"))], leds);
        let update = map.update(&b, &[], leds);
        assert_eq!(update.map, None);
        assert!(update.changes.is_empty());
        assert_eq!(map.get(ids[0]).unwrap().reading, "di-stick");
    }

    #[test]
    fn a_device_plugged_in_late_joins() {
        let (b, ids) = bound(&[stick(Some("A1"), "port1"), rudder()]);
        let (map, _) = Map::build(&b, &[("di-stick", stick(Some("A1"), "port1"))], leds);
        let listed = [
            ("di-stick", stick(Some("A1"), "port1")),
            ("di-rudder", rudder()),
        ];
        let update = map.update(&b, &listed, leds);
        assert_eq!(update.changes, vec![Change::Arrived(ids[1])]);
        let map = update.map.unwrap();
        assert_eq!(map.get(ids[1]).unwrap().reading, "di-rudder");
        assert_eq!(map.get(ids[0]).unwrap().reading, "di-stick");
    }

    #[test]
    fn a_device_found_at_another_address_moves() {
        // Re-enumerated under another instance, on another port: same serial, the same device.
        let (b, ids) = bound(&[stick(Some("A1"), "port1")]);
        let (map, _) = Map::build(&b, &[("di-1", stick(Some("A1"), "port1"))], leds);
        let update = map.update(&b, &[("di-2", stick(Some("A1"), "port2"))], leds);
        assert_eq!(update.changes, vec![Change::Moved(ids[0])]);
        let map = update.map.unwrap();
        let entry = map.get(ids[0]).unwrap();
        assert_eq!(entry.reading, "di-2");
        assert_eq!(entry.fingerprint.path.as_deref(), Some("port2"));
    }

    #[test]
    fn controls_changed_at_the_same_address_move_too() {
        // D11: a VPC save that changed its buttons; the app dials the new description.
        let (b, ids) = bound(&[stick(Some("A1"), "port1")]);
        let (map, _) = Map::build(&b, &[("di-1", stick(Some("A1"), "port1"))], leds);
        let mut saved = stick(Some("A1"), "port1");
        saved.buttons = 32;
        let update = map.update(&b, &[("di-1", saved)], leds);
        assert_eq!(update.changes, vec![Change::Moved(ids[0])]);
        assert_eq!(
            update.map.unwrap().get(ids[0]).unwrap().fingerprint.buttons,
            32
        );
    }

    #[test]
    fn a_new_pid_with_the_same_serial_is_said() {
        let (b, ids) = bound(&[stick(Some("A1"), "port1")]);
        let (map, _) = Map::build(&b, &[("di-1", stick(Some("A1"), "port1"))], leds);
        let mut saved = stick(Some("A1"), "port1");
        saved.pid = 0x40D8;
        let update = map.update(&b, &[("di-2", saved.clone())], leds);
        assert_eq!(
            update.changes,
            vec![
                Change::Moved(ids[0]),
                Change::UsbIdChanged {
                    device: ids[0],
                    old_pid: 0x40D7,
                    new_pid: 0x40D8,
                }
            ]
        );
        // Already found with its new PID at the start (the bindings still have the old one): said too.
        let (_, changes) = Map::build(&b, &[("di-2", saved)], leds);
        assert_eq!(
            changes,
            vec![
                Change::Arrived(ids[0]),
                Change::UsbIdChanged {
                    device: ids[0],
                    old_pid: 0x40D7,
                    new_pid: 0x40D8,
                }
            ]
        );
    }

    #[test]
    fn a_device_to_confirm_is_said_once() {
        // D3: bound without a serial, its controls changed.
        let (b, ids) = bound(&[stick(None, "port1")]);
        let changed = |port: &str| Fingerprint {
            buttons: 31,
            ..stick(None, port)
        };
        let listed = [("di-1", changed("port2"))];
        let (map, changes) = Map::build(&b, &listed, leds);
        assert_eq!(
            changes,
            vec![Change::ToConfirm {
                device: ids[0],
                candidates: vec![0],
            }]
        );
        assert!(map.get(ids[0]).is_none(), "not dialled until confirmed");
        let update = map.update(&b, &listed, leds);
        assert!(update.changes.is_empty(), "said once");
        assert_eq!(update.map, None);
        // Another candidate shows up: said again.
        let two = [listed[0].clone(), ("di-2", changed("port3"))];
        let update = map.update(&b, &two, leds);
        assert_eq!(
            update.changes,
            vec![Change::ToConfirm {
                device: ids[0],
                candidates: vec![0, 1],
            }]
        );
    }

    #[test]
    fn an_unbound_device_leaves_the_map() {
        let (mut b, ids) = bound(&[stick(Some("A1"), "port1"), rudder()]);
        let listed = [
            ("di-stick", stick(Some("A1"), "port1")),
            ("di-rudder", rudder()),
        ];
        let (map, _) = Map::build(&b, &listed, leds);
        b.remove(ids[1]);
        let update = map.update(&b, &listed, leds);
        let map = update.map.unwrap();
        assert!(map.get(ids[1]).is_none());
        assert!(map.get(ids[0]).is_some());
    }

    #[test]
    fn a_device_without_leds_has_no_led_address() {
        let (b, ids) = bound(&[stick(None, "port1")]);
        let (map, _) = Map::build(&b, &[("di-1", stick(None, "port1"))], leds);
        assert_eq!(map.get(ids[0]).unwrap().leds, None);
        assert!(!map.is_empty());
        assert_eq!(map.iter().count(), 1);
    }
}
