//! "Which device is this?" (DESIGN.md "Device identity"; EDGE_CASES D1 to D3): a plugged-in device that may be one we know,
//! for the user to say. The window's rules, without the window: what is asked, what differs from each known device, what a
//! pick does and how it's taken back.
//!
//! **What is asked** ([`doubts`]): each plugged-in device some known device may be (`Match::Ask`), with those known ones.
//! Two identical ones plugged in at once, their twins bound, stay with "Tell them apart": it reads both and names both.
//! A device the user ignores (H14) asks nothing by itself; it's in the list when another one asks.
//!
//! **A pick keeps what the device had** ([`Bindings::confirm`]): the user says it's the same piece of hardware, so its
//! calibration stays, whatever its serial or vendor ID says now ([`Bindings::rebind`] would take it for another unit). What
//! it was before is kept with it ([`Pick`], in `bindings.toml`), so the pick can be taken back after a restart too.

use std::collections::BTreeSet;

use crate::bindings::{Bindings, Fingerprint, Match, match_devices};
use crate::input::{Axis, DeviceId};
use crate::profile::Profile;
use crate::tell_apart::{same_model, twins_of};

/// How a binding came from the window: what taking the pick back needs.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    /// "It's this one": a known device, and what we knew of it before the pick.
    Known(Box<Fingerprint>),
    /// "A new device": bound by the pick.
    New,
}

/// One plugged-in device to ask about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    /// Its index in the listing.
    pub listed: usize,
    /// The known devices it may be, in the bindings' order.
    pub known: Vec<DeviceId>,
}

/// What the listing leaves in doubt.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Doubts {
    /// For "Which device is this?", in the listing's order.
    pub asks: Vec<Ask>,
    /// The known devices "Tell them apart" is for: their twins plugged in, not bound for sure.
    pub twins: BTreeSet<DeviceId>,
}

impl Doubts {
    /// The devices asked about that may be `id`.
    pub fn about(&self, id: DeviceId) -> impl Iterator<Item = &Ask> {
        self.asks.iter().filter(move |a| a.known.contains(&id))
    }

    /// Whether `id` waits for the user, in either window.
    pub fn any(&self, id: DeviceId) -> bool {
        self.twins.contains(&id) || self.about(id).next().is_some()
    }
}

/// What the devices plugged in now leave in doubt.
pub fn doubts(bindings: &Bindings, connected: &[Fingerprint]) -> Doubts {
    let mut out = Doubts::default();
    let mut known: Vec<Vec<DeviceId>> = vec![Vec::new(); connected.len()];
    let matches = match_devices(bindings, connected);
    for b in &bindings.devices {
        let Some(Match::Ask(candidates)) = matches.get(&b.id) else {
            continue;
        };
        let alike = |i: &usize| same_model(&b.fingerprint, &connected[*i]);
        let plugged = (0..connected.len()).filter(alike).count();
        if plugged > 1 && candidates.iter().any(alike) && twins_of(bindings, b.id).len() > 1 {
            out.twins.insert(b.id);
            continue;
        }
        for &i in candidates {
            known[i].push(b.id);
        }
    }
    let ignored = |id: &DeviceId| bindings.get(*id).is_some_and(|b| b.not_used);
    out.asks = (known.into_iter().enumerate())
        .filter(|(_, known)| !known.iter().all(ignored))
        .map(|(listed, known)| Ask { listed, known })
        .collect();
    out
}

/// What the serial number says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SerialSays {
    Same,
    /// Neither reports one.
    None,
    /// The device reports one now, the one we know didn't.
    Added,
    /// The one we know had one, the device reports none now.
    Lost,
}

/// One line of what the plugged-in device says next to the one we know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Differs {
    Name {
        was: String,
    },
    UsbId {
        was: (u16, u16),
        is: (u16, u16),
    },
    Axes {
        was: Vec<Axis>,
        is: Vec<Axis>,
    },
    Buttons {
        was: u16,
        is: u16,
    },
    Hats {
        was: u8,
        is: u8,
    },
    Port,
    /// Always there: it says how sure the rest is.
    Serial(SerialSays),
}

/// What differs from the one we know, the serial number last. The USB port only where it means something: its path holds the
/// USB IDs and the interface too, and with the same serial it doesn't matter.
pub fn differs(known: &Fingerprint, plugged: &Fingerprint) -> Vec<Differs> {
    let mut out = Vec::new();
    if known.name != plugged.name {
        out.push(Differs::Name {
            was: known.name.clone(),
        });
    }
    let ids = |f: &Fingerprint| (f.vid, f.pid);
    if ids(known) != ids(plugged) {
        out.push(Differs::UsbId {
            was: ids(known),
            is: ids(plugged),
        });
    }
    if known.axes != plugged.axes {
        out.push(Differs::Axes {
            was: known.axes.clone(),
            is: plugged.axes.clone(),
        });
    }
    if known.buttons != plugged.buttons {
        out.push(Differs::Buttons {
            was: known.buttons,
            is: plugged.buttons,
        });
    }
    if known.hats != plugged.hats {
        out.push(Differs::Hats {
            was: known.hats,
            is: plugged.hats,
        });
    }
    let serial = match (&known.serial, &plugged.serial) {
        (Some(_), Some(_)) => SerialSays::Same,
        (None, None) => SerialSays::None,
        (None, Some(_)) => SerialSays::Added,
        (Some(_), None) => SerialSays::Lost,
    };
    let same_place = ids(known) == ids(plugged) && known.interface == plugged.interface;
    if serial != SerialSays::Same && same_place && known.path != plugged.path {
        out.push(Differs::Port);
    }
    out.push(Differs::Serial(serial));
    out
}

/// The lines every known device shares: what the window shows before a pick, true whichever it is.
pub fn shared(all: &[Vec<Differs>]) -> Vec<Differs> {
    let Some((first, rest)) = all.split_first() else {
        return Vec::new();
    };
    (first.iter())
        .filter(|d| rest.iter().all(|o| o.contains(d)))
        .cloned()
        .collect()
}

/// How many of the profile's mappings on `id` use an input it would lose as `plugged` (D11: they stay, marked "gone"). One
/// gone already isn't counted: the pick doesn't change it.
pub fn mappings_lost(
    profile: &Profile,
    id: DeviceId,
    known: &Fingerprint,
    plugged: &Fingerprint,
) -> usize {
    let (had, has) = (known.controls(), plugged.controls());
    (profile.stacks.iter())
        .filter(|s| s.input.device == id)
        .filter(|s| had.contains(&s.input.control) && !has.contains(&s.input.control))
        .count()
}

impl Bindings {
    /// "It's this one": `id` is the device plugged in now. Everything it had stays, its calibration too (one with none
    /// gets what this serial had here before). What it was goes in its [`Pick`]. False: no such ID.
    pub fn confirm(&mut self, id: DeviceId, plugged: Fingerprint) -> bool {
        let Some(i) = self.devices.iter().position(|b| b.id == id) else {
            return false;
        };
        let b = &mut self.devices[i];
        if b.calibration.is_empty()
            && let Some(c) = plugged.unit().and_then(|u| self.units.remove(&u))
        {
            b.calibration = c;
        }
        let was = std::mem::replace(&mut b.fingerprint, plugged);
        b.pick = Some(Pick::Known(Box::new(was)));
        true
    }

    /// "A new device": bound with nothing set up, marked so the pick can be taken back.
    pub fn add_picked(&mut self, label: String, plugged: Fingerprint) -> DeviceId {
        let id = self.add(label, plugged);
        if let Some(b) = self.devices.iter_mut().find(|b| b.id == id) {
            b.pick = Some(Pick::New);
        }
        id
    }

    /// The pick on `id` taken back: a known one is what it was before (what was set up on it since stays with it), a new
    /// one is gone. False: there's no pick on it.
    pub fn take_back(&mut self, id: DeviceId) -> bool {
        let Some(b) = self.devices.iter_mut().find(|b| b.id == id) else {
            return false;
        };
        match b.pick.take() {
            Some(Pick::Known(was)) => {
                b.fingerprint = *was;
                true
            }
            Some(Pick::New) => self.remove(id),
            None => false,
        }
    }

    /// Whether taking the pick on `id` back would change anything the user sees: the device is plugged in, and asked about
    /// again (or, for a new one, taken for the one it has to be: D39). Otherwise the cog doesn't offer it: a known one put
    /// back would be found again by itself, or its twins are "Tell them apart"'s now.
    pub fn can_take_back(&self, id: DeviceId, connected: &[Fingerprint]) -> bool {
        let Some(b) = self.get(id) else {
            return false;
        };
        let Some(i) = connected.iter().position(|c| *c == b.fingerprint) else {
            return false;
        };
        let new = match b.pick {
            Some(Pick::New) => true,
            Some(Pick::Known(_)) => false,
            None => return false,
        };
        let mut before = self.clone();
        before.take_back(id);
        let asked = (doubts(&before, connected).asks.iter())
            .any(|a| a.listed == i && (new || a.known.contains(&id)));
        asked
            || (new
                && match_devices(&before, connected)
                    .values()
                    .any(|m| *m == Match::Bound(i)))
    }
}

impl crate::bindings::Binding {
    /// Nothing the user set up on it here: no calibration, no LEDs, no name of its own, not ignored. `placed`: its LEDs'
    /// layout is the model's own, given by us ("Placed already"). What the profiles map on it is the caller's to look at.
    pub fn untouched(&self, placed: bool) -> bool {
        self.calibration.is_empty()
            && self.leds.is_empty()
            && (self.led_layout.is_empty() || placed)
            && self.led_groups.is_empty()
            && !self.no_leds
            && !self.not_used
            && !self.renamed()
    }
}

#[cfg(test)]
mod tests;
