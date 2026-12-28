//! "Tell them apart" (DESIGN.md "Identical devices", point 1; EDGE_CASES D19 to D21): which of two (or more) identical
//! devices without a serial is which. The window's rules, without the window: what each card is, what a pick does and
//! what Done changes.
//!
//! **Cards and labels.** A card is a piece of **hardware**: a twin plugged in now, known by the binding that reads it
//! (its ID). A label is a **role**: a twin binding, with its mappings, label, color and LEDs. Naming twins moves roles
//! between pieces of hardware, nothing else: `role` says which binding each piece of hardware ends up reading for.
//!
//! **The swap rule**: what's the role's stays with the binding (mappings, label, color, LED colors and layout); what's
//! the hardware's moves with the fingerprint (the calibration, here; the checkup baseline and health under `Place`, in
//! `sidestick_doctor`, by [`Plan::takes`]).
//!
//! **A twin on a new port** (D1) isn't bound: a "maybe" of the twins not plugged in. It gets a card, paired with the first
//! such twin in the bindings' order, as confirming that "maybe" would bind it (its calibration staying on the place: a
//! device without a serial keeps it there, `Bindings::rebind`). Two twins, one moved: the pairing is the only one there
//! is, so its hardware is known by elimination. **More than one unknown** (both moved): no guess, the naming is the
//! answer, and each role keeps its own hardware data (calibration, baseline, health): only the fingerprints change.

use std::collections::BTreeMap;

use crate::bindings::{Bindings, Fingerprint};
use crate::input::DeviceId;

/// Two fingerprints of the same model with no serial to tell them apart: the doctor's twins (same USB IDs and interface,
/// as `doctor::identical` groups them).
pub fn same_model(a: &Fingerprint, b: &Fingerprint) -> bool {
    a.serial.is_none()
        && b.serial.is_none()
        && a.vid == b.vid
        && a.pid == b.pid
        && a.interface == b.interface
}

/// The twin bindings of `id`: itself and every binding of its model with no serial, "Ignore this device" left out (H14:
/// never read), in the bindings' order. Just itself when it has no twin (or isn't bound: empty).
pub fn twins_of(bindings: &Bindings, id: DeviceId) -> Vec<DeviceId> {
    let Some(me) = bindings.get(id) else {
        return Vec::new();
    };
    (bindings.devices.iter())
        .filter(|b| b.id == id || (!b.not_used && same_model(&me.fingerprint, &b.fingerprint)))
        .map(|b| b.id)
        .collect()
}

/// One card of the window: a piece of hardware plugged in now.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    /// The binding reading it now (for a twin on a new port, the twin it's paired with): the finder reports its touches
    /// under this ID, and its calibration and baseline are kept under it.
    pub hardware: DeviceId,
    /// As listed now (its USB path the one Done writes).
    pub fingerprint: Fingerprint,
    /// Bound to its twin now (its hardware known); false: a "maybe", paired for the window only.
    pub bound: bool,
}

/// The cards, in the listing's order (never a claim about the desk). `listed`: the devices of the twins' model plugged
/// in now, each with the twin binding it's bound to (`None`: not bound, a "maybe"). A "maybe" is paired with the first
/// twin not plugged in; one with none left gets no card (a new device: the new-device setup binds it).
pub fn cards(twins: &[DeviceId], listed: &[(Option<DeviceId>, Fingerprint)]) -> Vec<Card> {
    let plugged: Vec<DeviceId> = listed.iter().filter_map(|(id, _)| *id).collect();
    let mut away = (twins.iter()).filter(|t| !plugged.contains(t)).copied();
    (listed.iter())
        .filter_map(|(id, f)| {
            let hardware = match id {
                Some(id) => twins.contains(id).then_some(*id)?,
                None => away.next()?,
            };
            Some(Card {
                hardware,
                fingerprint: f.clone(),
                bound: id.is_some(),
            })
        })
        .collect()
}

/// The window's state: the picks made so far. Cancel drops it; Done turns it into a [`Plan`].
#[derive(Debug, Clone, PartialEq)]
pub struct Naming {
    /// Every twin binding with its label and its stored fingerprint when the window opened, the bindings' order.
    twins: Vec<(DeviceId, String, Fingerprint)>,
    cards: Vec<Card>,
    /// Which role each piece of hardware reads for now (every twin, plugged in or not; at the start, its own).
    role: BTreeMap<DeviceId, DeviceId>,
    /// Each card said by the user (or the last one left, which follows).
    named: Vec<bool>,
    /// The name fields' text, by card (D20's name field case).
    names: Vec<String>,
    /// Which hardware each card is, known: every card bound, or one "maybe" with one twin away (by elimination). Else
    /// (both moved) no guess: each role keeps its own hardware data, only the fingerprints change.
    hardware_known: bool,
    /// The dropdown case (D20): the twins' labels all differ. Else a name field per card.
    pub dropdown: bool,
}

impl Naming {
    /// The window opening on `cards` (from [`cards`]), the twins as `bindings` has them. D20: the dropdown only when the
    /// twins' labels all differ; else a name field per card, prefilled with the label and a number ("VPC WarBRD 1").
    pub fn new(bindings: &Bindings, twins: &[DeviceId], cards: Vec<Card>) -> Self {
        let twins: Vec<(DeviceId, String, Fingerprint)> = (twins.iter())
            .filter_map(|&id| bindings.get(id))
            .map(|b| (b.id, b.label.clone(), b.fingerprint.clone()))
            .collect();
        // Lowercased, as the twins card (`doctor::identical`) and `clashes` compare: "Left" and "left" are one label.
        let mut labels: Vec<String> = twins.iter().map(|t| t.1.trim().to_lowercase()).collect();
        labels.sort_unstable();
        labels.dedup();
        let dropdown = labels.len() == twins.len();
        let names = (cards.iter().enumerate())
            .map(|(i, c)| match dropdown {
                true => String::new(),
                false => {
                    let label = twins
                        .iter()
                        .find(|t| t.0 == c.hardware)
                        .map_or("", |t| &t.1);
                    format!("{} {}", label.trim(), i + 1)
                }
            })
            .collect();
        let unknown = cards.iter().filter(|c| !c.bound).count();
        let away = twins.len() - (cards.len() - unknown);
        let hardware_known = unknown == 0 || (unknown == 1 && away == 1);
        Self {
            role: twins.iter().map(|t| (t.0, t.0)).collect(),
            hardware_known,
            named: vec![false; cards.len()],
            names,
            twins,
            cards,
            dropdown,
        }
    }

    pub fn cards(&self) -> &[Card] {
        &self.cards
    }

    /// The labels the dropdown lists: every twin's, plugged in or not, the bindings' order.
    pub fn labels(&self) -> impl Iterator<Item = (DeviceId, &str)> {
        self.twins.iter().map(|t| (t.0, t.1.as_str()))
    }

    /// The role card `k` reads for now: its color, and its label in the dropdown case.
    pub fn role_of(&self, k: usize) -> Option<DeviceId> {
        let hardware = self.cards.get(k)?.hardware;
        self.role.get(&hardware).copied()
    }

    /// What card `k` says: the label of its role (dropdown) or its name field's text.
    pub fn label_of(&self, k: usize) -> &str {
        if !self.dropdown {
            return self.names.get(k).map_or("", String::as_str);
        }
        let role = self.role_of(k);
        (self.twins.iter())
            .find(|t| Some(t.0) == role)
            .map_or("", |t| t.1.as_str())
    }

    pub fn named(&self, k: usize) -> bool {
        self.named.get(k).copied().unwrap_or(false)
    }

    /// The dropdown's pick on card `k`: it reads for `label` (a twin's ID) now. A swap with the label's holder: the
    /// card that had it (or the twin not plugged in) takes card `k`'s old role. The holder's card, if it was named, is
    /// to name again (its label changed); the last card left follows by itself once every label sits on a card (two
    /// twins: one pick names both, the sketch).
    pub fn pick(&mut self, k: usize, label: DeviceId) {
        let Some(hardware) = self.cards.get(k).map(|c| c.hardware) else {
            return;
        };
        let (Some(&was), Some(holder)) = (
            self.role.get(&hardware),
            (self.role.iter())
                .find(|(_, r)| **r == label)
                .map(|(h, _)| *h),
        ) else {
            return;
        };
        self.role.insert(hardware, label);
        self.role.insert(holder, was);
        self.named[k] = true;
        if holder != hardware
            && let Some(j) = self.cards.iter().position(|c| c.hardware == holder)
        {
            self.named[j] = false;
        }
        self.follow();
    }

    /// The name field of card `k` typed in (D20's name field case: no swap, the name goes to its own binding).
    pub fn name(&mut self, k: usize, text: &str) {
        if let Some(n) = self.names.get_mut(k) {
            *n = text.to_string();
            self.named[k] = !text.trim().is_empty();
        }
    }

    /// The last card left unnamed follows once the others are said and every label sits on a card (dropdown only).
    fn follow(&mut self) {
        let left: Vec<usize> = (0..self.cards.len()).filter(|&k| !self.named[k]).collect();
        if self.dropdown && left.len() == 1 && self.cards.len() == self.twins.len() {
            self.named[left[0]] = true;
        }
    }

    /// Card `k`'s name clashes with another twin's (the name field case): Done waits, the field says so.
    pub fn clashes(&self, k: usize) -> bool {
        if self.dropdown {
            return false;
        }
        let mine = self.label_of(k).trim().to_lowercase();
        if mine.is_empty() {
            return false;
        }
        let others_on_cards = (0..self.cards.len())
            .filter(|&j| j != k)
            .any(|j| self.label_of(j).trim().to_lowercase() == mine);
        let on_card = |id: DeviceId| self.cards.iter().any(|c| c.hardware == id);
        let others_away = (self.twins.iter())
            .filter(|t| !on_card(t.0))
            .any(|t| t.1.trim().to_lowercase() == mine);
        others_on_cards || others_away
    }

    /// Done can be clicked: every card said, no name empty or clashing.
    pub fn ready(&self) -> bool {
        !self.cards.is_empty() && (0..self.cards.len()).all(|k| self.named[k] && !self.clashes(k))
    }

    /// What Done changes ([`Plan::apply`] on `bindings.toml`, [`Plan::takes`] for the files under `Place`).
    pub fn plan(&self) -> Plan {
        let role = self.role.clone();
        let fingerprints = (self.cards.iter())
            .map(|c| (c.hardware, c.fingerprint.clone()))
            .collect();
        let labels = match self.dropdown {
            true => BTreeMap::new(),
            false => (self.cards.iter().enumerate())
                .map(|(k, c)| (role[&c.hardware], self.names[k].trim().to_string()))
                .collect(),
        };
        Plan {
            role,
            fingerprints,
            labels,
            before: self.twins.iter().map(|t| (t.0, t.2.clone())).collect(),
            hardware_known: self.hardware_known,
        }
    }
}

/// What Done changes, worked out from the picks.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// Which role each piece of hardware reads for: every twin, a permutation of them.
    role: BTreeMap<DeviceId, DeviceId>,
    /// Each card's hardware as listed now (a twin not plugged in keeps its stored fingerprint).
    fingerprints: BTreeMap<DeviceId, Fingerprint>,
    /// The name field case: each card's role and its new label.
    labels: BTreeMap<DeviceId, String>,
    /// The twins' stored fingerprints when the window opened: the bindings changed since (a bind, another window), Done
    /// is refused rather than guessed.
    before: BTreeMap<DeviceId, Fingerprint>,
    /// The hardware data follow the hardware (see [`Naming`]); false: each role keeps its own, no guess.
    hardware_known: bool,
}

impl Plan {
    /// Where each role's hardware data comes from: role → the hardware it reads now, the twins that changed only. The
    /// checkup baseline and health under `Place` follow it (`sidestick_doctor`'s `permute_places`). Empty: nothing moves.
    pub fn takes(&self) -> BTreeMap<DeviceId, DeviceId> {
        if !self.hardware_known {
            return BTreeMap::new();
        }
        (self.role.iter())
            .filter(|(h, r)| h != r)
            .map(|(&h, &r)| (r, h))
            .collect()
    }

    /// Nothing to write: no role moved, no fingerprint new, no label changed.
    pub fn is_empty(&self, bindings: &Bindings) -> bool {
        let mut after = bindings.clone();
        self.takes().is_empty() && self.apply(&mut after).is_ok() && after == *bindings
    }

    /// Done, on the bindings as they are now: each role takes its hardware's fingerprint and calibration; the name field
    /// case's labels. Refused (nothing changed) when a twin was unbound or rebound since the window opened.
    pub fn apply(&self, bindings: &mut Bindings) -> Result<(), String> {
        for (id, f) in &self.before {
            match bindings.get(*id) {
                Some(b) if b.fingerprint == *f => {}
                _ => return Err("the devices changed since the window opened".into()),
            }
        }
        let old: BTreeMap<DeviceId, _> = (self.role.keys())
            .filter_map(|&h| {
                bindings
                    .get(h)
                    .map(|b| (h, (b.fingerprint.clone(), b.calibration.clone())))
            })
            .collect();
        for (h, r) in &self.role {
            let (Some((fingerprint, calibration)), Some(b)) =
                (old.get(h), bindings.devices.iter_mut().find(|b| b.id == *r))
            else {
                continue;
            };
            let now = self.fingerprints.get(h).unwrap_or(fingerprint);
            // Named here: what "Which device is this?" knew of it before is over.
            if b.fingerprint != *now {
                b.pick = None;
            }
            b.fingerprint = now.clone();
            // Unknown hardware (both moved): each role keeps its own calibration, the naming being the answer.
            if self.hardware_known {
                b.calibration = calibration.clone();
            }
        }
        for (r, label) in &self.labels {
            if let Some(b) = bindings.devices.iter_mut().find(|b| b.id == *r) {
                b.label.clone_from(label);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
