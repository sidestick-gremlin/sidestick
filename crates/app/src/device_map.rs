//! The device map, in the app (DESIGN.md "The device map"): one full look at the start, then every place reads the
//! map instead of asking Windows.
//!
//! One thread, the **backdoor**, is the only one listing devices in the whole app (home's lister and `run`'s scanner
//! both listed, and DirectInput took 0.5-10 s answering several at once). It makes the start's look (the devices, then
//! their LED interfaces), then listens to Windows' device notifications (the doorbell) and lists anyway every
//! [`SAFETY_SCAN_EVERY`]. Each time something changed it swaps the shared snapshot ([`current`]): an `Arc` the readers
//! keep as long as they like, never locked while they read it. Home, `run`, press to find and the LED thread read it;
//! none of them lists.
//!
//! The map's rules (who joins, who moves, who keeps an entry while unplugged) are in `sidestick_core::device_map`,
//! tested there.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

use sidestick_core::bindings::Bindings;
use sidestick_core::device_map::{Change, DeviceMap};
use sidestick_core::input::DeviceId;
use sidestick_input::changes::DeviceChanges;
use sidestick_input::devices::Devices;
use sidestick_input::loupedeck::hub as loupedeck;
use sidestick_input::{DeviceInfo, InputBackend};
use sidestick_output::brand::LedInterface;

use crate::leds::interfaces;

use crate::session_log;

/// How often the backdoor lists the devices when Windows doesn't tell us (registering for its device notifications
/// failed).
const SCAN_EVERY: Duration = Duration::from_secs(1);
/// With Windows' notifications: the safety net, listing anyway this often (not trusting Windows alone). Only the
/// instance IDs are asked; the full listing only when they changed.
const SAFETY_SCAN_EVERY: Duration = Duration::from_secs(10);
/// After a notification, a second listing this much later, in case DirectInput didn't list the device yet.
const FOLLOW_UP: Duration = Duration::from_secs(1);
/// How long [`start`] waits for the start's look (DirectInput took 4 s with a game running; the launch's waiter
/// shows meanwhile). After it, the app goes on with an empty map, filled in when the look lands.
pub const START_WAIT: Duration = Duration::from_secs(15);

/// The map with the app's addresses: DirectInput's device (its instance) to read it, its LED interface (any brand).
pub type Map = DeviceMap<DeviceInfo, LedInterface>;

/// What the backdoor last found.
#[derive(Debug, Default)]
pub struct Snapshot {
    pub map: Map,
    /// The latest listing (vJoy's left out): what's plugged in now, bound or not.
    pub listed: Vec<DeviceInfo>,
    /// Counts the snapshots: a reader compares it with the one it last saw. 0: the start's look isn't done yet.
    pub generation: u64,
    /// Why there's no listing (DirectInput didn't start, the bindings file unreadable), for home.
    pub problem: Option<String>,
}

impl Snapshot {
    /// A bound device that's plugged in now: its entry, when the latest listing has it at its address.
    pub fn present(&self, id: DeviceId) -> Option<&DeviceInfo> {
        let entry = self.map.get(id)?;
        self.listed
            .iter()
            .any(|d| d.instance == entry.reading.instance)
            .then_some(&entry.reading)
    }

    /// Where to read a bound device, plugged in or not (its last address).
    pub fn reading(&self, id: DeviceId) -> Option<&DeviceInfo> {
        self.map.get(id).map(|e| &e.reading)
    }

    /// Its LED interface, plugged in or not (its last address).
    pub fn leds(&self, id: DeviceId) -> Option<&LedInterface> {
        self.map.get(id).and_then(|e| e.leds.as_ref())
    }
}

struct Shared {
    bindings: PathBuf,
    now: Mutex<Arc<Snapshot>>,
    landed: Condvar,
    /// Someone asked for a listing now (a device that stopped answering, a bind).
    again: AtomicBool,
    backdoor: Mutex<Option<JoinHandle<()>>>,
}

static SHARED: OnceLock<Shared> = OnceLock::new();

/// The start's full look, once per process: starts the backdoor, which looks, and waits for it (at most
/// [`START_WAIT`]). Called again (the window's engine after the window's own start, `run` after it): the map in use.
/// `bindings`: the bindings file the map is matched against (the first call's).
pub fn start(bindings: &Path) -> Arc<Snapshot> {
    begin(bindings);
    wait_first(START_WAIT);
    current()
}

/// As [`start`], without waiting: the window's controller waits itself, the launch's waiter shown meanwhile
/// ([`wait_first`]).
pub fn begin(bindings: &Path) {
    // The look's lines go to the session log: the window's, opened here when it isn't yet (`run` opened its own).
    session_log::ensure();
    let shared = SHARED.get_or_init(|| Shared {
        bindings: bindings.to_path_buf(),
        now: Mutex::new(Arc::new(Snapshot::default())),
        landed: Condvar::new(),
        again: AtomicBool::new(false),
        backdoor: Mutex::new(None),
    });
    // Started here when it isn't running (the first start, or a Switch on after it ended).
    {
        let mut handle = lock(&shared.backdoor);
        if handle.is_none() {
            *handle = spawn(shared);
        }
    }
}

/// Waits `at_most` for the start's look (none once it's in): whether it is.
pub fn wait_first(at_most: Duration) -> bool {
    let Some(shared) = SHARED.get() else {
        return false;
    };
    let t = Instant::now();
    let mut now = lock(&shared.now);
    while now.generation == 0 && t.elapsed() < at_most {
        now = match shared.landed.wait_timeout(now, at_most - t.elapsed()) {
            Ok((guard, _)) => guard,
            Err(poisoned) => poisoned.into_inner().0,
        };
    }
    now.generation > 0
}

/// The latest snapshot; an empty one before [`start`].
pub fn current() -> Arc<Snapshot> {
    SHARED.get().map_or_else(
        || Arc::new(Snapshot::default()),
        |s| Arc::clone(&lock(&s.now)),
    )
}

/// Asks the backdoor for a listing now (one quiet listing: a device that stopped answering may be on another port).
pub fn look_again() {
    if let Some(s) = SHARED.get() {
        s.again.store(true, Ordering::Relaxed);
    }
}

/// Whether the backdoor ended (a panic, or DirectInput refusing to start): why ("crashed" or "stopped"), once, for
/// the caller to tell; it's started again only when `restart` says so (`run`'s restart rule, the GUI's: never after
/// a plain stop). None while it runs, or once ended and not restarted.
pub fn ensure_backdoor(restart: impl FnOnce(&str) -> bool) -> Option<String> {
    let shared = SHARED.get()?;
    let mut handle = lock(&shared.backdoor);
    match handle.take() {
        Some(h) if h.is_finished() => {
            let why = match h.join() {
                Err(_) => "crashed",
                Ok(()) => "stopped",
            };
            if restart(why) {
                *handle = spawn(shared);
            }
            Some(why.to_string())
        }
        Some(h) => {
            *handle = Some(h);
            None
        }
        None => None,
    }
}

/// The backdoor ended for good (not restarted): every place keeps the map as it is, the problem said beside it.
pub fn gave_up(why: &str) {
    let Some(shared) = SHARED.get() else { return };
    let before = current();
    publish(
        shared,
        Snapshot {
            map: before.map.clone(),
            listed: before.listed.clone(),
            problem: Some(why.to_string()),
            generation: before.generation + 1,
        },
    );
}

fn spawn(shared: &'static Shared) -> Option<thread::JoinHandle<()>> {
    thread::Builder::new()
        .name("device backdoor".into())
        .spawn(move || backdoor(shared))
        .ok()
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The backdoor's thread: the start's look (or, restarted, a look at once), then the doorbell and the safety
/// listing. Ends only by a panic, or when DirectInput won't start (said in the snapshot).
fn backdoor(shared: &'static Shared) {
    let started = Instant::now();
    let mut backend = match Devices::new() {
        Ok(b) => b,
        Err(e) => {
            // Restarted after a panic, the map and the last listing stay: every place keeps its devices, the
            // problem said beside them (as `look` does when the bindings won't load).
            let before = current();
            publish(
                shared,
                Snapshot {
                    map: before.map.clone(),
                    listed: before.listed.clone(),
                    problem: Some(format!(
                        "the device listing stopped (DirectInput didn't start: {e})"
                    )),
                    generation: before.generation + 1,
                },
            );
            return;
        }
    };
    let changes = DeviceChanges::watch();
    let every = if changes.is_some() {
        SAFETY_SCAN_EVERY
    } else {
        SCAN_EVERY
    };
    let mut links = loupedeck::changes();
    let mut clock = ScanClock::new(every, Instant::now());
    let mut seen = changes.as_ref().map_or(0, DeviceChanges::count);
    let mut last_ids: Option<Vec<String>> = None;
    // Outer `None`: not read yet. Inner `None`: no file (a brand-new user): its first write is a change too, or the
    // devices bound on sight stay unmatched.
    let mut bindings_stamp = None;
    // Listings left that go straight to the full listing, without the instance check first: the doorbell's two
    // (at once and the follow-up) and an asked one. Each DirectInput call takes 5-10 s with Star Citizen running:
    // a device plugged back waits for one, not two.
    let mut straight = 1u8; // the start's look too
    // The start's look not listed yet (`SIDESTICK_LAUNCH_SLOW=listing=…` holds it, dev builds).
    let mut first_look = true;
    loop {
        crate::crash::test_panic("backdoor", started);
        // The brightness, once the hand stopped: written here, off the engine's thread and the window's.
        crate::brightness::save(false);
        // And a Loupedeck left dim by a crash.
        crate::dim_guard::look();
        if let Some(count) = changes.as_ref().map(DeviceChanges::count)
            && count != seen
        {
            seen = count;
            clock.changed(Instant::now());
            straight = 2;
        }
        // A bindings file changed (a bind, home's edits): matched again, no listing needed.
        let stamp = modified(&shared.bindings);
        let rematch = bindings_stamp.is_some_and(|s| s != stamp);
        // A Loupedeck connected, went or was taken by another program: everybody told, no listing needed.
        let linked = std::mem::replace(&mut links, loupedeck::changes()) != links;
        if linked {
            for (name, link) in loupedeck::links() {
                session_log::quiet(&format!("{name}: {link}"));
            }
        }
        bindings_stamp = Some(stamp);
        let forced = shared.again.swap(false, Ordering::Relaxed);
        if forced {
            straight = straight.max(1);
        }
        // A listing looked (matched against the bindings too): no rematch needed after it.
        let mut looked = false;
        if clock.due(Instant::now()) || forced {
            // The safety listing asks the instance IDs first (cheaper when nothing changed); the doorbell lists.
            let ids = (straight == 0).then(|| {
                let t = Instant::now();
                let ids = backend.instance_ids().unwrap_or_default();
                session_log::slow("devices checked (instance IDs)", t.elapsed());
                sorted(ids)
            });
            straight = straight.saturating_sub(1);
            if ids.is_none() || last_ids != ids {
                if first_look {
                    first_look = false;
                    crate::doctor::test_slow("listing");
                }
                let t = Instant::now();
                let listed = backend.devices();
                session_log::slow("devices listed (DirectInput)", t.elapsed());
                if let Ok(devices) = listed {
                    // The IDs of this listing, for the next safety check (vJoy's in both).
                    last_ids = Some(sorted(devices.iter().map(|d| d.instance.clone()).collect()));
                    let mut listed: Vec<DeviceInfo> =
                        devices.into_iter().filter(|d| !d.is_vjoy()).collect();
                    // Dev builds: `-Fake twins` lists two devices as twins (on an APPDATA copy only).
                    crate::fake_twins::apply(&mut listed);
                    look(shared, listed, started, linked);
                    looked = true;
                }
            }
        }
        // Not `else`: a safety check finding the same devices in the pass the bindings changed would skip it.
        if (rematch || linked) && !looked {
            let listed = current().listed.clone();
            look(shared, listed, started, linked);
        }
        sidestick_input::directinput::sleep_pumping(Duration::from_millis(50));
    }
}

fn sorted(mut ids: Vec<String>) -> Vec<String> {
    ids.sort();
    ids
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// A listing against the map: the LED interfaces listed too when a device joined or moved (or at the start), the
/// new snapshot published when anything changed (`tell_all`: anyway).
fn look(shared: &Shared, listed: Vec<DeviceInfo>, started: Instant, tell_all: bool) {
    let before = current();
    let bindings = match crate::bindings::load(&shared.bindings) {
        Ok(b) => b,
        Err(e) => {
            if before.problem.as_ref() != Some(&e) {
                publish(
                    shared,
                    Snapshot {
                        map: before.map.clone(),
                        listed,
                        generation: before.generation + 1,
                        problem: Some(e),
                    },
                );
            }
            return;
        }
    };
    let first = before.generation == 0;
    // The LED interfaces (a HID listing, under 0.3 s): only when the reading side changed, or at the start.
    let pairs: Vec<(DeviceInfo, sidestick_core::bindings::Fingerprint)> = listed
        .iter()
        .map(|d| (d.clone(), d.fingerprint()))
        .collect();
    let readings_only = before
        .map
        .update(&bindings, &pairs, |f| led_of(&before.map, f));
    let leds = (first || readings_only.map.is_some()).then(|| {
        let t = Instant::now();
        let found = interfaces();
        session_log::slow("LED interfaces listed", t.elapsed());
        found
    });
    let update = match &leds {
        Some(found) => before.map.update(&bindings, &pairs, |f| {
            crate::leds::find_interface(f, found).ok().cloned()
        }),
        None => readings_only,
    };
    tell(&update.changes, &bindings, first.then(|| started.elapsed()));
    // The Loupedecks bound and not ignored are ours, plugged in or not (taken on sight), before anybody
    // reads the snapshot.
    let decks = (update.map.as_ref().unwrap_or(&before.map).iter())
        .filter(|(id, e)| {
            sidestick_core::brand::is_panel(e.reading.vid)
                && bindings.get(*id).is_some_and(|b| !b.not_used)
        })
        .map(|(_, e)| &e.reading);
    loupedeck::hold(decks);
    loupedeck::settle();
    if update.map.is_none()
        && listed == before.listed
        && before.problem.is_none()
        && !first
        && !tell_all
    {
        return;
    }
    publish(
        shared,
        Snapshot {
            map: update.map.unwrap_or_else(|| before.map.clone()),
            listed,
            generation: before.generation + 1,
            problem: None,
        },
    );
}

/// A device's LED interface as the map has it (no listing): kept while its fingerprint is the same. One not in the
/// map yet has none here: the LED listing that follows finds it.
fn led_of(map: &Map, f: &sidestick_core::bindings::Fingerprint) -> Option<LedInterface> {
    map.iter()
        .find(|(_, e)| e.fingerprint == *f)
        .and_then(|(_, e)| e.leds.clone())
}

fn publish(shared: &Shared, snapshot: Snapshot) {
    *lock(&shared.now) = Arc::new(snapshot);
    shared.landed.notify_all();
}

/// The session log's lines for what changed (the start's look: how many and how long, for the launch's numbers).
fn tell(changes: &[Change], bindings: &Bindings, start: Option<Duration>) {
    let label = |id: DeviceId| bindings.get(id).map_or("?", |b| b.label.as_str());
    if let Some(took) = start {
        let found = changes
            .iter()
            .filter(|c| matches!(c, Change::Arrived(_)))
            .count();
        session_log::quiet(&format!(
            "device map: the start's look found {found} of {} bound devices in {} ms",
            bindings.devices.len(),
            took.as_millis()
        ));
        sidestick_gui::launch::mark("device map: the start's look done");
    }
    for c in changes {
        let line = match c {
            Change::Arrived(id) if start.is_none() => format!("{} plugged in", label(*id)),
            Change::Arrived(_) => continue,
            Change::Moved(id) => format!("{} found at a new address", label(*id)),
            Change::UsbIdChanged {
                device,
                old_pid,
                new_pid,
            } => format!(
                "{}: new USB product ID {old_pid:04X} → {new_pid:04X}, same serial",
                label(*device)
            ),
            Change::ToConfirm { device, .. } => {
                format!("{} looks changed: to confirm", label(*device))
            }
        };
        session_log::quiet(&format!("device map: {line}"));
    }
}

/// When the backdoor lists the devices: at start, right after Windows says a device arrived or left, again
/// [`FOLLOW_UP`] later, and every `every` whatever happens.
#[derive(Debug)]
struct ScanClock {
    every: Duration,
    next: Instant,
    follow_up: Option<Instant>,
}

impl ScanClock {
    fn new(every: Duration, now: Instant) -> Self {
        Self {
            every,
            next: now,
            follow_up: None,
        }
    }

    /// Windows said a device arrived or left.
    fn changed(&mut self, now: Instant) {
        self.next = now;
        self.follow_up = Some(now + FOLLOW_UP);
    }

    /// Whether to list now; if so, the next listings are planned from here.
    fn due(&mut self, now: Instant) -> bool {
        let follow_up = self.follow_up.is_some_and(|t| now >= t);
        if now < self.next && !follow_up {
            return false;
        }
        if follow_up {
            self.follow_up = None;
        }
        self.next = now + self.every;
        true
    }
}

#[cfg(test)]
mod scan_clock_tests {
    use super::*;

    #[test]
    fn lists_at_start_then_every_period() {
        let t0 = Instant::now();
        let mut clock = ScanClock::new(SAFETY_SCAN_EVERY, t0);
        assert!(clock.due(t0));
        assert!(!clock.due(t0 + Duration::from_secs(9)));
        assert!(clock.due(t0 + SAFETY_SCAN_EVERY));
    }

    #[test]
    fn a_notification_lists_at_once_and_again_a_bit_later() {
        let t0 = Instant::now();
        let mut clock = ScanClock::new(SAFETY_SCAN_EVERY, t0);
        assert!(clock.due(t0));
        let t1 = t0 + Duration::from_secs(3);
        clock.changed(t1);
        assert!(clock.due(t1));
        assert!(!clock.due(t1 + Duration::from_millis(500)));
        // The follow-up, for a device DirectInput didn't list yet.
        assert!(clock.due(t1 + FOLLOW_UP));
        assert!(!clock.due(t1 + FOLLOW_UP + Duration::from_secs(1)));
        // Then the safety net again, counted from the last listing.
        assert!(clock.due(t1 + FOLLOW_UP + SAFETY_SCAN_EVERY));
    }
}
