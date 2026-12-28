//! What the devices' screens show while On (DESIGN.md "The Screen action"): the engine's outputs handed to each device's own thread,
//! which draws them. Never waits. Only a Loupedeck has screens today.
//!
//! No thread of its own, unlike the LEDs: telling a device what to show is a lock and a wake, and its thread keeps it through a
//! cable pulled and back. Dropped (Off, a crash of the engine), every key shows its number again.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use sidestick_core::bindings::Bindings;
use sidestick_core::input::DeviceId;
use sidestick_core::screen::{DeviceScreen, ScreenShow};
use sidestick_input::loupedeck::hub;
use sidestick_input::loupedeck::keys::Panel;

type Shown = BTreeMap<DeviceScreen, Option<ScreenShow>>;

/// The devices that hum on each key ("Buzz on each key", in their cog), and how many times that changed.
static BUZZ: Mutex<BTreeSet<DeviceId>> = Mutex::new(BTreeSet::new());
static BUZZ_CHANGES: AtomicU64 = AtomicU64::new(0);

/// The bindings read or edited: a tick in a device's cog counts at once, On too.
pub fn set_buzz(bindings: &Bindings) {
    let on = (bindings.devices.iter())
        .filter(|b| b.buzz && !b.not_used)
        .map(|b| b.id)
        .collect();
    let mut now = BUZZ.lock().unwrap_or_else(PoisonError::into_inner);
    if *now != on {
        *now = on;
        BUZZ_CHANGES.fetch_add(1, Ordering::Relaxed);
    }
}

/// The screens of one Switch on.
#[derive(Debug, Default)]
pub struct Screens {
    /// What was handed over last, and what it was worked out from: only a change is sent.
    shown: Shown,
    members: BTreeSet<DeviceId>,
    seen: Option<(u64, u64)>,
    /// Where each device told something is (its instance), and what it was told.
    told: BTreeMap<DeviceId, (String, Panel)>,
}

impl Screens {
    /// The engine's screens of this update, on the active profile's devices (`members`) only. Cheap when nothing changed.
    pub fn show(&mut self, shown: &Shown, members: &BTreeSet<DeviceId>) {
        let map = crate::device_map::current();
        let seen = (map.generation, BUZZ_CHANGES.load(Ordering::Relaxed));
        if self.seen == Some(seen) && self.shown == *shown && self.members == *members {
            return;
        }
        let moved = self.seen.replace(seen) != Some(seen);
        self.shown.clone_from(shown);
        self.members.clone_from(members);
        let buzz = BUZZ.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let all = panels(shown, members, &buzz, self.told.keys());
        let at = |id| map.present(id).map(|i| i.instance.clone());
        for (at, panel) in tell(&mut self.told, all, at, moved) {
            hub::show(&at, panel);
        }
    }
}

/// What to tell which place (an instance), in order: every place a device left first, so one that took another's (two of them
/// swapping ports) isn't cleared after it was told. `at`: where a device is now; `moved`: the devices' places may have changed.
fn tell(
    told: &mut BTreeMap<DeviceId, (String, Panel)>,
    all: BTreeMap<DeviceId, Panel>,
    at: impl Fn(DeviceId) -> Option<String>,
    moved: bool,
) -> Vec<(String, Panel)> {
    let (mut left, mut now) = (Vec::new(), Vec::new());
    for (id, panel) in all {
        // Away: what it shows is kept where it was last.
        let last = told.get(&id);
        let Some(at) = at(id).or(last.map(|l| l.0.clone())) else {
            continue;
        };
        if let Some((old, _)) = last.filter(|l| l.0 != at) {
            left.push((old.clone(), Panel::default()));
        }
        // A device just plugged in or moved: told again.
        if moved || last != Some(&(at.clone(), panel.clone())) {
            now.push((at.clone(), panel.clone()));
        }
        told.insert(id, (at, panel));
    }
    left.extend(now);
    left
}

impl Drop for Screens {
    fn drop(&mut self) {
        for (at, _) in self.told.values() {
            hub::show(at, Panel::default());
        }
    }
}

/// What each device is told: those in the profile with something to show or to hum, and those `told` before that have nothing any more.
fn panels<'a>(
    shown: &Shown,
    members: &BTreeSet<DeviceId>,
    buzz: &BTreeSet<DeviceId>,
    told: impl Iterator<Item = &'a DeviceId>,
) -> BTreeMap<DeviceId, Panel> {
    let mut all: BTreeMap<DeviceId, Panel> = told.map(|id| (*id, Panel::default())).collect();
    for &id in buzz.intersection(members) {
        all.entry(id).or_default().buzz = true;
    }
    for (on, show) in shown.iter().filter(|(on, _)| members.contains(&on.device)) {
        let panel = all.entry(on.device).or_default();
        if let Some(show) = show {
            panel.screens.insert(on.screen, show.clone());
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::led::Color;
    use sidestick_core::screen::{Face, ScreenId, Side, Third};

    fn id(n: u128) -> DeviceId {
        DeviceId(uuid::Uuid::from_u128(n))
    }

    #[test]
    fn two_that_swap_ports_each_keep_what_they_show() {
        let panel = |buzz| Panel {
            buzz,
            ..Panel::default()
        };
        // Told apart by one thing each: the first hums, the second has nothing.
        let all = || BTreeMap::from([(id(1), panel(true)), (id(2), panel(false))]);
        let mut told = BTreeMap::new();
        let on = |a: &'static str, b: &'static str| {
            move |d: DeviceId| Some(if d == id(1) { a } else { b }.to_string())
        };
        assert_eq!(tell(&mut told, all(), on("a", "b"), true).len(), 2);
        assert!(tell(&mut told, all(), on("a", "b"), false).is_empty());
        // The last word at each place is its new device's.
        let last: BTreeMap<String, Panel> = tell(&mut told, all(), on("b", "a"), true)
            .into_iter()
            .collect();
        assert_eq!(last["b"], panel(true));
        assert_eq!(last["a"], panel(false));
        // One that moved to a free port: its old one is cleared.
        let sent = tell(&mut told, all(), on("c", "a"), true);
        assert_eq!(sent[0], ("b".to_string(), Panel::default()));
        // Away: where it was last.
        assert!(tell(&mut told, all(), |_| None, false).is_empty());
    }

    #[test]
    fn a_device_out_of_the_profile_shows_nothing_and_never_hums() {
        let show = ScreenShow {
            face: Face::Text("Gear".into()),
            color: Color::OFF,
            background: Color::OFF,
            blink: None,
            stays: None,
        };
        let on = |device, n| DeviceScreen {
            device,
            screen: ScreenId::Button(n),
        };
        let part = ScreenId::Strip(Side::Right, Third::Top);
        let strip = DeviceScreen {
            device: id(1),
            screen: part,
        };
        let shown = Shown::from([
            (on(id(1), 9), Some(show.clone())),
            (on(id(1), 10), None),
            (strip, Some(show.clone())),
            (on(id(2), 9), Some(show.clone())),
        ]);
        let set = |ids: &[u128]| ids.iter().map(|&n| id(n)).collect::<BTreeSet<_>>();
        let all = panels(&shown, &set(&[1, 3]), &set(&[2, 3]), [].iter());
        assert_eq!(all.keys().copied().collect::<Vec<_>>(), [id(1), id(3)]);
        let shows: Vec<_> = all[&id(1)].screens.keys().copied().collect();
        assert_eq!(shows, [ScreenId::Button(9), part]);
        assert!(!all[&id(1)].buzz && all[&id(3)].buzz);
        // Another profile, without it: told to go back to its numbers.
        let gone = panels(&Shown::new(), &set(&[]), &set(&[3]), [id(1), id(3)].iter());
        assert_eq!(
            gone,
            BTreeMap::from([(id(1), Panel::default()), (id(3), Panel::default())])
        );
    }
}
