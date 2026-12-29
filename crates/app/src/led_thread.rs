//! The LED thread of `run` (DESIGN.md "LED control"): the engine hands it the latest LED outputs and never
//! waits; it works out what changed ([`LedPlanner`]), sends one report per board, times the blinks, and hands
//! the LEDs back to the device's own colors when `run` stops (G1). A write takes ~3 ms: never on the input
//! thread.
//!
//! - Every bound device whose LEDs we can set is opened at the start, in one listing (a listing takes seconds with a
//!   game polling the devices). One it can't reach (unplugged, hidden by HidHide) is looked for again when `run` sees
//!   it come back or Windows says a device arrived, every [`LOOK_AGAIN`] at most; then it gets all its LEDs again (G4).
//! - It tells `run` how long each write took (`run --stats`), and which device interfaces it wrote to, so the
//!   notifier can hand them back after a crash (G1).
//! - It notes those interfaces in [`marker_path`] too: when everything was killed at once, the notifier with
//!   `run` (a terminal ending its whole job, "end process tree"), the next `run` hands them back first
//!   ([`hand_back_leftovers`]). A clean stop and the notifier clear it.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use sidestick_core::bindings::Bindings;
use sidestick_core::input::DeviceId;
use sidestick_core::led::{Color, DeviceLed, LedState};
use sidestick_core::notice::Unreached;
use sidestick_output::brand::LedBrand;
use sidestick_output::led::{LedBackend, LedPlanner};

use crate::leds::{find_interface, interfaces, open_leds};

/// How often to look again for a device whose LEDs we couldn't reach, at most.
const LOOK_AGAIN: Duration = Duration::from_secs(10);
/// The longest sleep with nothing to do: a stop is seen at once anyway (the channel closes).
const IDLE: Duration = Duration::from_secs(1);

pub type LedOutputs = BTreeMap<DeviceLed, Option<LedState>>;

/// When an action's look started, per LED it sets (`Outputs::led_since`, G14), on the engine's clock.
pub type LedStarts = Vec<(DeviceLed, Duration)>;

/// What's under an LED whose blink has no second-half color (`Outputs::led_under`, DESIGN.md "The LED canvas", point 16).
pub type LedUnders = Vec<(DeviceLed, Color)>;

/// What the LED canvas shows over everything (a click's blink, Find my LEDs; DESIGN.md "The LED canvas", point 9).
pub type Cover = BTreeMap<DeviceLed, LedState>;

/// An app signal worked out per LED (`sidestick_core::signal::plan`): each LED's look and when it starts after the signal's
/// own start. Drawn over everything, the cover too (DESIGN.md "The LED canvas", point 17; G18).
pub type Signal = Vec<(DeviceLed, Duration, LedState)>;

enum ToLeds {
    /// The engine's outputs, with when each action's look started (G14).
    Show(
        LedOutputs,
        BTreeMap<DeviceLed, Instant>,
        BTreeMap<DeviceLed, Color>,
    ),
    /// The canvas's cover, replacing the last one (empty: nothing covered).
    Cover(Cover),
    /// `run` saw the device come back: look for it now.
    Back(DeviceId),
    /// The device's own colors edited while On: the new baseline.
    Baseline(BTreeMap<DeviceLed, Color>),
    /// An app signal starts (or another replaces it), or ends (None).
    Signal(Option<Signal>),
    /// The cockpit's brightness moved: read as the LEDs are sent.
    Brightness,
    /// Devices out of the active profile now: handed back to their own colors, left alone.
    Release(Vec<DeviceId>),
}

/// What the LED thread tells `run`.
#[derive(Debug)]
pub enum FromLeds {
    /// One write (one board) took this long.
    Wrote(Duration),
    /// The first write to this device interface: the notifier hands it back after a crash.
    Touched(String),
    /// The device's LEDs can't be reached now, or it's not known which device is it (said once until they are).
    Unreachable(DeviceId, Unreached),
}

#[derive(Debug)]
pub struct LedThread {
    tx: Option<Sender<ToLeds>>,
    from: Receiver<FromLeds>,
    thread: Option<JoinHandle<()>>,
    /// The last outputs handed over: only a change is sent.
    shown: Option<(LedOutputs, LedStarts, LedUnders)>,
    /// The devices the active profile drives (its members): an LED of another device is left out (a
    /// device out of the profile keeps its LED setup, it's just not driven). None: all (the canvas while Off).
    members: Option<BTreeSet<DeviceId>>,
}

impl LedThread {
    /// Starts the thread if there's anything to show: a baseline, or a profile driving LEDs. None otherwise.
    /// `members`: the devices the active profile drives ([`LedThread::set_members`] on a switch).
    pub fn start(
        bindings: &Bindings,
        members: &BTreeSet<DeviceId>,
        profiles_use_leds: bool,
    ) -> Option<Self> {
        let baseline = Self::baseline(bindings, Some(members));
        if baseline.is_empty() && !profiles_use_leds {
            return None;
        }
        let mut thread = Self::spawn(bindings, baseline)?;
        thread.members = Some(members.clone());
        Some(thread)
    }

    /// For the LED canvas while Off (point 9): no baseline (Off, the devices show their own colors, G1), only
    /// what the canvas covers.
    pub fn start_bare(bindings: &Bindings) -> Option<Self> {
        Self::spawn(bindings, BTreeMap::new())
    }

    fn spawn(bindings: &Bindings, baseline: BTreeMap<DeviceLed, Color>) -> Option<Self> {
        let (tx, rx) = mpsc::channel();
        let (to_run, from) = mpsc::channel();
        let bindings = bindings.clone();
        let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
        let thread = thread::Builder::new()
            .name("leds".into())
            .spawn(move || worker(&bindings, baseline, &rx, &to_run, generation))
            .ok()?;
        Some(Self {
            tx: Some(tx),
            from,
            thread: Some(thread),
            shown: None,
            members: None,
        })
    }

    /// The engine's LED outputs of this update, with when each action's look started on the engine's clock (`since`,
    /// from `clock`). Never waits; only a change goes to the thread.
    /// `under`: what a blink's second half shows.
    pub fn show(
        &mut self,
        leds: &LedOutputs,
        since: &LedStarts,
        under: &LedUnders,
        clock: Instant,
    ) {
        if self
            .shown
            .as_ref()
            .is_some_and(|(l, s, u)| l == leds && s == since && u == under)
        {
            return;
        }
        self.shown = Some((leds.clone(), since.clone(), under.clone()));
        let ours = |l: &DeviceLed| self.members.as_ref().is_none_or(|m| m.contains(&l.device));
        let at = (since.iter())
            .filter(|(l, _)| ours(l))
            .map(|(l, d)| (*l, clock + *d))
            .collect();
        let leds = (leds.iter())
            .filter(|(l, _)| ours(l))
            .map(|(l, s)| (*l, s.clone()))
            .collect();
        let under = under.iter().filter(|(l, _)| ours(l)).copied().collect();
        self.send(ToLeds::Show(leds, at, under));
    }

    /// The LED canvas's cover, over the engine's outputs until the next one (G10). Never waits.
    pub fn cover(&self, cover: Cover) {
        self.send(ToLeds::Cover(cover));
    }

    /// An app signal starts, from now, over everything (or ends: None). Never waits.
    pub fn signal(&self, signal: Option<Signal>) {
        self.send(ToLeds::Signal(signal));
    }

    /// The cockpit's brightness moved ([`crate::brightness`]): the LEDs that follow it are sent again now. Never waits.
    pub fn brightness_moved(&self) {
        self.send(ToLeds::Brightness);
    }

    pub fn device_back(&self, id: DeviceId) {
        self.send(ToLeds::Back(id));
    }

    /// Another profile active: its devices only from now (their own colors and its outputs). Never waits.
    pub fn set_members(&mut self, bindings: &Bindings, members: &BTreeSet<DeviceId>) {
        if self.members.as_ref() == Some(members) {
            return;
        }
        let gone: Vec<DeviceId> = (self.members.iter().flatten())
            .filter(|d| !members.contains(d))
            .copied()
            .collect();
        if !gone.is_empty() {
            self.send(ToLeds::Release(gone));
        }
        self.members = Some(members.clone());
        // The outputs are sent again, filtered the new way.
        self.shown = None;
        self.set_baseline(Self::baseline(bindings, Some(members)));
    }

    /// A new baseline (the device's own colors edited while On), shown at once. Never waits.
    pub fn set_baseline(&self, baseline: BTreeMap<DeviceLed, Color>) {
        self.send(ToLeds::Baseline(baseline));
    }

    /// The baseline LED by LED, every device's (`members`: the active profile's only): each LED's own color, else its
    /// group's (G7). A device marked "Ignore this device" has none (we never write to it), nor has one out of the profile.
    pub fn baseline(
        bindings: &Bindings,
        members: Option<&BTreeSet<DeviceId>>,
    ) -> BTreeMap<DeviceLed, Color> {
        bindings
            .devices
            .iter()
            .filter(|b| !b.not_used && members.is_none_or(|m| m.contains(&b.id)))
            .flat_map(|b| {
                b.baseline()
                    .into_iter()
                    .map(|(led, c)| (DeviceLed { device: b.id, led }, c))
            })
            .collect()
    }

    /// How the thread ended, if it did while `run` still runs (said once): "crashed" (a panic) or "stopped".
    /// It only ends by itself on a crash: a stop closes its channel, in [`Drop`]. Its LEDs are already handed
    /// back (the worker resets them after a panic too), and `run` restarts it once.
    pub fn ended(&mut self) -> Option<String> {
        if !self.thread.as_ref().is_some_and(JoinHandle::is_finished) {
            return None;
        }
        Some(match self.thread.take()?.join() {
            Err(_) => "crashed".to_string(),
            Ok(()) => "stopped".to_string(),
        })
    }

    /// What the thread said since the last call.
    pub fn news(&self) -> impl Iterator<Item = FromLeds> + '_ {
        self.from.try_iter()
    }

    fn send(&self, message: ToLeds) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(message);
        }
    }
}

impl Drop for LedThread {
    /// Closing the channel stops the thread, which hands the LEDs back (G1) before it ends. A crash was seen
    /// and handed back already ([`LedThread::ended`], the worker's reset after a panic).
    fn drop(&mut self) {
        self.tx = None;
        let Some(thread) = self.thread.take() else {
            return;
        };
        // A device whose firmware never answers a write (HidD_SetFeature has no time limit) would keep Off on
        // "Stopping" for good: waited for a while, then left behind, logged. A hand-back takes a few ms per device.
        let since = std::time::Instant::now();
        while !thread.is_finished() {
            if since.elapsed() >= HAND_BACK_LIMIT {
                crate::session_log::note(&format!(
                    "leds: the LED thread didn't end within {} s (a device not answering?): left behind",
                    HAND_BACK_LIMIT.as_secs()
                ));
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let _ = thread.join();
    }
}

/// How long Off waits for the LED thread's hand-back before leaving it behind.
const HAND_BACK_LIMIT: std::time::Duration = std::time::Duration::from_secs(3);

/// Counts the LED threads started: one left behind (a device not answering) that recovers after a newer one started
/// hands nothing back, or it would put the device's own colors over the new Switch on's LEDs.
/// The one write stuck in the device can't be called back: only the ones after it are skipped.
static GENERATION: AtomicU64 = AtomicU64::new(0);

fn superseded(generation: u64) -> bool {
    GENERATION.load(Ordering::SeqCst) != generation
}

/// The thread: [`drive`] until `run` stops, then every device written to gets its own colors back (G1), after
/// a panic too (the panic goes on after that, so `run` sees the crash).
fn worker(
    bindings: &Bindings,
    baseline: BTreeMap<DeviceLed, Color>,
    rx: &Receiver<ToLeds>,
    to_run: &Sender<FromLeds>,
    generation: u64,
) {
    let mut open: BTreeMap<DeviceId, Box<dyn LedBackend + Send>> = BTreeMap::new();
    let mut paths: BTreeMap<DeviceId, String> = BTreeMap::new();
    let mut touched: BTreeSet<String> = BTreeSet::new();
    let driven = panic::catch_unwind(AssertUnwindSafe(|| {
        drive(
            bindings,
            baseline,
            rx,
            to_run,
            &mut open,
            &mut paths,
            &mut touched,
        );
    }));
    // The ones written to only: every LED device is opened at the start, most may never be written.
    for (id, leds) in &mut open {
        if superseded(generation) {
            break;
        }
        if paths.get(id).is_some_and(|p| touched.contains(p)) {
            let _ = leds.reset();
        }
    }
    // Only when each one written to was handed back: a device unplugged keeps its note, for the next start.
    let handed_back: BTreeSet<&String> = open.keys().filter_map(|id| paths.get(id)).collect();
    // A newer thread's note is its own.
    if !superseded(generation) && touched.iter().all(|p| handed_back.contains(p)) {
        clear_marker();
    }
    if let Err(crash) = driven {
        panic::resume_unwind(crash);
    }
}

/// Shows what `run` hands over until it stops (the channel closes). `open`: the boards reached; `touched`:
/// every interface written to.
fn drive(
    bindings: &Bindings,
    baseline: BTreeMap<DeviceLed, Color>,
    rx: &Receiver<ToLeds>,
    to_run: &Sender<FromLeds>,
    open: &mut BTreeMap<DeviceId, Box<dyn LedBackend + Send>>,
    paths: &mut BTreeMap<DeviceId, String>,
    touched: &mut BTreeSet<String>,
) {
    let start = Instant::now();
    let mut trace = Trace::new(bindings, start);
    let mut baselined: BTreeSet<DeviceLed> = baseline.keys().copied().collect();
    let mut planner = LedPlanner::new(baseline);
    // The engine's latest outputs and the canvas's cover over them (G10); the LEDs the engine ever drove.
    let mut engine: LedOutputs = LedOutputs::new();
    let mut engine_since: BTreeMap<DeviceLed, Instant> = BTreeMap::new();
    let mut engine_under: BTreeMap<DeviceLed, Color> = BTreeMap::new();
    let mut cover: Cover = Cover::new();
    let mut engine_drove: BTreeSet<DeviceLed> = BTreeSet::new();
    // Devices to hand back to their own colors before the rest is sent again: a cover left an LED nothing
    // else drives.
    let mut to_reset: BTreeSet<DeviceId> = BTreeSet::new();
    // Devices whose last look or write failed: looked for again when Windows says a device arrived or left (or
    // `run` says it came back), every LOOK_AGAIN at most; or only every LOOK_AGAIN when Windows won't tell us.
    // Any other device with something to show is looked for at once (the canvas brings new ones at any time).
    let mut failed: BTreeSet<DeviceId> = BTreeSet::new();
    let mut told: BTreeSet<DeviceId> = BTreeSet::new();
    // Devices to look for: at the start, every bound device whose LEDs we can set, so one listing opens them all
    // (a listing takes up to 4 s with a game polling the devices; Find my LEDs walking the devices listed once per
    // device); then the ones `run` says came back, or after a device change.
    let led_devices: BTreeSet<DeviceId> = (bindings.devices.iter())
        .filter(|b| {
            sidestick_output::brand::has_leds(b.fingerprint.vid, b.fingerprint.pid)
                && !b.no_leds
                && !b.not_used
        })
        .map(|b| b.id)
        .collect();
    // A device marked Not used is never opened, whatever asks for it (a baseline, a cover, a signal).
    let not_used: BTreeSet<DeviceId> = (bindings.devices.iter())
        .filter(|b| b.not_used)
        .map(|b| b.id)
        .collect();
    let mut look_for: BTreeSet<DeviceId> = planner.devices();
    look_for.retain(|d| !not_used.contains(d));
    look_for.extend(&led_devices);
    let mut last_look: Option<Instant> = None;
    // The device map's snapshot last seen: a new one (a device plugged in or moved) is a device change.
    let mut map_seen = crate::device_map::current().generation;
    let mut why_failed: BTreeMap<DeviceId, Unreached> = BTreeMap::new();
    // Devices whose last write failed (not a look): retried every LOOK_AGAIN.
    let mut write_failed: BTreeSet<DeviceId> = BTreeSet::new();
    // An app signal over everything (point 17): since when on this clock, its LEDs; the ones it shows now (an LED
    // first named after a wait joins at its time, leaving the LED as it was until then).
    let mut signal: Option<(Duration, Signal)> = None;
    // When the canvas's cover came.
    let mut covered_at = Duration::ZERO;
    let mut signal_shown: BTreeMap<DeviceLed, (LedState, Duration)> = BTreeMap::new();
    loop {
        crate::crash::test_panic("leds", start);
        let now = start.elapsed();
        let next_signal = signal.as_ref().and_then(|(from, leds)| {
            (leds.iter())
                .map(|(_, at, _)| *from + *at)
                .filter(|t| *t > now)
                .min()
        });
        let wait = (planner.next_change(now).into_iter().chain(next_signal))
            .min()
            .map_or(IDLE, |at| at.saturating_sub(now).min(IDLE));
        let mut latest = None;
        let mut new_cover = None;
        let mut new_baseline = None;
        let mut new_signal = None;
        match rx.recv_timeout(wait) {
            Ok(m) => {
                for m in std::iter::once(m).chain(rx.try_iter()) {
                    match m {
                        // Only the newest outputs count (G3).
                        ToLeds::Show(leds, since, under) => latest = Some((leds, since, under)),
                        ToLeds::Cover(c) => new_cover = Some(c),
                        ToLeds::Baseline(b) => new_baseline = Some(b),
                        ToLeds::Signal(s) => new_signal = Some(s),
                        // Read below, as at every pass.
                        ToLeds::Brightness => {}
                        ToLeds::Release(ids) => {
                            for id in ids {
                                planner.forget_device(id);
                                engine_drove.retain(|l| l.device != id);
                                baselined.retain(|l| l.device != id);
                                engine.retain(|l, _| l.device != id);
                                if open.contains_key(&id) {
                                    to_reset.insert(id);
                                }
                            }
                        }
                        // Back from a dropout: its handle is stale. Dropped, and its path in the device map dialled at once
                        // (DESIGN.md "The device map", 2), not after LOOK_AGAIN: the stale handle kept in `open` made
                        // the look skip it (the LEDs came back 10 s after a replug).
                        ToLeds::Back(id) => {
                            open.remove(&id);
                            paths.remove(&id);
                            failed.remove(&id);
                            look_for.insert(id);
                            planner.resend(id);
                        }
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let now = start.elapsed();
        if let Some(s) = new_signal {
            if trace.on() {
                trace.line(&format!(
                    "signal: {}",
                    s.as_ref()
                        .map_or("ended".to_string(), |l| format!("{} LEDs", l.len()))
                ));
            }
            signal = s.map(|leds| (now, leds));
        }
        // What the signal shows now, each LED with its start on this clock.
        let signal_now: BTreeMap<DeviceLed, (LedState, Duration)> = (signal.iter())
            .flat_map(|(from, leds)| {
                (leds.iter())
                    .filter(move |(_, at, _)| *from + *at <= now)
                    .map(move |(led, at, show)| (*led, (show.clone(), *from + *at)))
            })
            .collect();
        let signal_changed = signal_now != signal_shown;
        let changed =
            latest.is_some() || new_cover.is_some() || new_baseline.is_some() || signal_changed;
        if let Some(b) = new_baseline {
            if trace.on() {
                trace.line(&format!("baseline: {} LEDs", b.len()));
            }
            baselined = b.keys().copied().collect();
            // An LED it no longer lists that nothing drives: its device gets its own colors back, the rest again.
            for led in planner.set_baseline(b) {
                if !cover.contains_key(&led) && !signal_now.contains_key(&led) {
                    to_reset.insert(led.device);
                }
            }
        }
        if let Some((leds, since, under)) = latest {
            trace.engine(&engine, &leds, &since, &under);
            engine_under = under;
            engine_drove.extend(leds.iter().filter(|(_, s)| s.is_some()).map(|(l, _)| *l));
            engine = leds;
            engine_since = since;
        }
        if let Some(new) = new_cover {
            if trace.on() {
                trace.line(&format!("cover: {} LEDs", new.len()));
            }
            for led in cover.keys().filter(|l| !new.contains_key(l)) {
                if !engine_drove.contains(led) && !baselined.contains(led) {
                    planner.forget(*led);
                    to_reset.insert(led.device);
                }
            }
            cover = new;
            covered_at = now;
        }
        if signal_changed {
            // An LED the signal leaves that nothing else drives: its device's own colors back (as a cover's).
            for led in signal_shown.keys().filter(|l| !signal_now.contains_key(l)) {
                if !engine_drove.contains(led)
                    && !baselined.contains(led)
                    && !cover.contains_key(led)
                {
                    planner.forget(*led);
                    to_reset.insert(led.device);
                }
            }
            signal_shown.clone_from(&signal_now);
        }
        if changed {
            let mut shown = engine.clone();
            shown.extend(cover.iter().map(|(l, s)| (*l, Some(s.clone()))));
            shown.extend(signal_now.iter().map(|(l, (s, _))| (*l, Some(s.clone()))));
            // On this thread's clock; a start before it (a restarted thread) counts from its start. Under the signal,
            // the engine's clock runs on (G9): when it ends, each LED shows what it would show now.
            let mut since: BTreeMap<DeviceLed, Duration> = (engine_since.iter())
                .filter(|(l, _)| !cover.contains_key(l))
                .map(|(l, t)| (*l, t.saturating_duration_since(start)))
                .collect();
            since.extend(signal_now.iter().map(|(l, (_, t))| (*l, *t)));
            // The cover's own blinks fall back to the device's colors; a signal's to what it covers.
            let mut under = engine_under.clone();
            under.retain(|l, _| !cover.contains_key(l) && !signal_now.contains_key(l));
            let covered = (signal_now.keys())
                .filter_map(|l| {
                    let started = engine_since
                        .get(l)
                        .map(|t| t.saturating_duration_since(start));
                    let look = match cover.get(l) {
                        Some(c) => (c.clone(), covered_at),
                        None => (engine.get(l)?.clone()?, started.unwrap_or(now)),
                    };
                    Some((*l, look))
                })
                .collect();
            planner.cover_with(covered);
            planner.update(&shown, &since, &under, now);
        }
        for id in std::mem::take(&mut to_reset) {
            if trace.on() {
                let name = trace.names.get(&id).cloned().unwrap_or_default();
                trace.line(&format!("reset {name} to its own colors"));
            }
            if let Some(leds) = open.get_mut(&id) {
                let _ = leds.reset();
                planner.resend(id);
            }
        }
        let mut wanted = planner.devices();
        wanted.retain(|d| !not_used.contains(d));
        // A device with something to show that isn't open: looked for at once. Once a look didn't find it, after a
        // device change Windows tells us of (LOOK_AGAIN at most), or every LOOK_AGAIN when it won't tell. Once a
        // write failed (a VPC save that may not re-enumerate the device), every LOOK_AGAIN whatever Windows says
        // (its LEDs stayed stale until something was plugged).
        let map = crate::device_map::current();
        let due = last_look.is_some_and(|t| t.elapsed() >= LOOK_AGAIN);
        let again = due && map.generation != map_seen;
        if again {
            map_seen = map.generation;
        }
        look_for.extend(wanted.iter().filter(|d| {
            !open.contains_key(d)
                && (again || (due && write_failed.contains(d)) || !failed.contains(d))
        }));
        // At the start, every LED device (one listing); after it, only what's wanted.
        let first = last_look.is_none();
        look_for.retain(|d| {
            (wanted.contains(d) || (first && led_devices.contains(d))) && !open.contains_key(d)
        });
        if !look_for.is_empty() {
            last_look = Some(Instant::now());
            // Their LED paths come from the device map, no listing (DESIGN.md "The device map"). Only one the map has
            // no LEDs for is looked for in a listing, once per look, for the reason (two it could be, say).
            let mut found: Option<Vec<sidestick_output::brand::LedInterface>> = None;
            for id in std::mem::take(&mut look_for) {
                let Some(binding) = bindings.get(id) else {
                    failed.insert(id);
                    why_failed.insert(id, Unreached::NotFound);
                    write_failed.remove(&id);
                    continue;
                };
                let interface = match map.leds(id) {
                    Some(i) => Ok(i.clone()),
                    // Not plugged in: never looked for by its USB IDs, which could find its twin's (G21).
                    None if map.generation > 0 && map.present(id).is_none() => {
                        Err(Unreached::NotFound)
                    }
                    None => {
                        let found = found.get_or_insert_with(|| {
                            let t = Instant::now();
                            let all = interfaces();
                            crate::session_log::slow("LED interfaces listed", t.elapsed());
                            all
                        });
                        // As last found (its path now), else as bound.
                        let f = map
                            .map
                            .get(id)
                            .map_or(&binding.fingerprint, |e| &e.fingerprint);
                        find_interface(f, found).cloned()
                    }
                };
                match interface.map(|i| (open_leds(&i), i.path.clone())) {
                    Ok((Ok(leds), path)) => {
                        open.insert(id, leds);
                        paths.insert(id, path);
                        planner.resend(id);
                        told.remove(&id);
                        failed.remove(&id);
                        why_failed.remove(&id);
                        write_failed.remove(&id);
                    }
                    other => {
                        // Offline, not a device whose LEDs we know, or two it could be: said once, until
                        // it's found.
                        let why = other.err().unwrap_or(Unreached::NotFound);
                        failed.insert(id);
                        why_failed.insert(id, why);
                        write_failed.remove(&id);
                    }
                }
            }
        }
        // A device with something to show that couldn't be reached: said once, until it's found (one opened at the
        // start for nothing yet isn't told about).
        // After a look that failed only: a write that failed (a VPC save) waits for the next look, as before.
        for (id, why) in why_failed
            .iter()
            .filter(|(d, _)| wanted.contains(d) && !open.contains_key(d))
        {
            if told.insert(*id) {
                let _ = to_run.send(FromLeds::Unreachable(*id, *why));
            }
        }
        planner.set_level(crate::brightness::get());
        for (id, changes) in planner.changes(now) {
            let Some(leds) = open.get_mut(&id) else {
                planner.resend(id);
                continue;
            };
            let t = Instant::now();
            let result = leds.set(&changes);
            trace.wrote(id, &changes, result.is_ok());
            match result {
                Ok(()) => {
                    let _ = to_run.send(FromLeds::Wrote(t.elapsed()));
                    // Written to: handed back after a crash (G1), by the notifier or the next `run`.
                    if let Some(path) = paths.get(&id)
                        && touched.insert(path.clone())
                    {
                        write_marker(touched);
                        let _ = to_run.send(FromLeds::Touched(path.clone()));
                    }
                }
                Err(_) => {
                    // Gone (unplugged, a VPC save): sent again when it's back (G4), when `run` says so or
                    // after a device change, not on every update meanwhile.
                    open.remove(&id);
                    paths.remove(&id);
                    planner.resend(id);
                    write_failed.insert(id);
                    failed.insert(id);
                    last_look = Some(Instant::now());
                }
            }
        }
    }
}

/// The note of the LED interfaces `run` wrote to, until they're handed back.
pub fn marker_path() -> PathBuf {
    crate::profiles::app_dir().join("leds-in-use.txt")
}

fn write_marker(touched: &BTreeSet<String>) {
    let text: String = touched.iter().map(|p| format!("{p}\n")).collect();
    let _ = std::fs::create_dir_all(crate::profiles::app_dir());
    let _ = std::fs::write(marker_path(), text);
}

pub fn clear_marker() {
    let _ = std::fs::remove_file(marker_path());
}

/// Hands back to their own colors the LED interfaces in `paths` that are plugged in (G1). Returns how many.
pub fn reset_interfaces(paths: &[String]) -> usize {
    interfaces()
        .iter()
        .filter(|i| paths.contains(&i.path))
        .filter(|i| match i.brand() {
            // Its port, freed by the crash.
            Some(LedBrand::Loupedeck) => sidestick_input::loupedeck::hub::hand_back(&i.path),
            _ => open_leds(i).is_ok_and(|mut leds| leds.reset().is_ok()),
        })
        .count()
}

/// At the start of `run`: LEDs a session that was killed outright left in our colors get theirs back.
/// Returns how many devices.
pub fn hand_back_leftovers() -> usize {
    let Ok(text) = std::fs::read_to_string(marker_path()) else {
        return 0;
    };
    let paths: Vec<String> = text.lines().map(str::to_string).collect();
    let n = reset_interfaces(&paths);
    clear_marker();
    n
}

/// The LED spy: with `SIDESTICK_LED_TRACE` set, every change the engine sends, the canvas's cover, a signal, a baseline
/// and every write to a device, with its time, in `logs\led-trace-<date>.log`. Off (nothing opened, nothing formatted)
/// without it.
struct Trace {
    file: Option<std::fs::File>,
    start: Instant,
    names: BTreeMap<DeviceId, String>,
}

impl Trace {
    fn new(bindings: &Bindings, start: Instant) -> Self {
        let file = std::env::var_os("SIDESTICK_LED_TRACE").and_then(|_| {
            let dir = crate::session_log::dir();
            let _ = std::fs::create_dir_all(&dir);
            let path = crate::crash::new_dated_file(&dir, "led-trace-", ".log");
            eprintln!("LED trace: {}", path.display());
            std::fs::File::create(path).ok()
        });
        let names = bindings
            .devices
            .iter()
            .map(|b| (b.id, b.label.clone()))
            .collect();
        Self { file, start, names }
    }

    fn on(&self) -> bool {
        self.file.is_some()
    }

    fn led(&self, l: &DeviceLed) -> String {
        let name = self.names.get(&l.device).map_or("?", String::as_str);
        format!("{name} {}", l.led)
    }

    fn line(&mut self, text: &str) {
        use std::io::Write;
        let ms = self.start.elapsed().as_millis();
        if let Some(f) = &mut self.file {
            let _ = writeln!(f, "{} {ms:>8} ms  {text}", crate::crash::clock());
        }
    }

    /// The engine's LEDs that changed since its last outputs (a new look, or let go).
    fn engine(
        &mut self,
        old: &LedOutputs,
        new: &LedOutputs,
        since: &BTreeMap<DeviceLed, Instant>,
        under: &BTreeMap<DeviceLed, Color>,
    ) {
        if !self.on() {
            return;
        }
        let mut lines = Vec::new();
        for (l, s) in new {
            if old.get(l) != Some(s) {
                let at = since
                    .get(l)
                    .map(|t| {
                        format!(
                            " since {} ms",
                            t.saturating_duration_since(self.start).as_millis()
                        )
                    })
                    .unwrap_or_default();
                let u = under
                    .get(l)
                    .map(|c| format!(" under {c}"))
                    .unwrap_or_default();
                let look = s
                    .as_ref()
                    .map_or("none (what's under)".to_string(), |s| format!("{s:?}"));
                lines.push(format!("engine: {} = {look}{at}{u}", self.led(l)));
            }
        }
        for l in old.keys().filter(|l| !new.contains_key(l)) {
            lines.push(format!("engine: {} dropped", self.led(l)));
        }
        for l in lines {
            self.line(&l);
        }
    }

    fn wrote(&mut self, id: DeviceId, changes: &[(sidestick_core::led::LedId, Color)], ok: bool) {
        if !self.on() {
            return;
        }
        let name = self.names.get(&id).cloned().unwrap_or_else(|| "?".into());
        let list: Vec<String> = changes.iter().map(|(l, c)| format!("{l}={c}")).collect();
        let fail = if ok { "" } else { " FAILED" };
        self.line(&format!("write {name}{fail}: {}", list.join(", ")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::bindings::Fingerprint;

    fn virpil(pid: u16) -> Fingerprint {
        Fingerprint {
            vid: sidestick_output::virpil::VIRPIL_VID,
            pid,
            name: format!("VPC {pid}"),
            serial: None,
            interface: None,
            path: None,
            axes: Vec::new(),
            buttons: 0,
            hats: 0,
        }
    }

    /// A Virpil with its own colors, later ticked Not used, doesn't get them at the next start.
    #[test]
    fn a_not_used_device_has_no_baseline() {
        let mut b = Bindings::default();
        let used = b.add("Used".into(), virpil(1));
        let unused = b.add("Unused".into(), virpil(2));
        let led = "onboard:1".parse().unwrap();
        for d in &mut b.devices {
            d.leds.insert(led, Color::rgb(255, 0, 0));
        }
        b.devices[1].not_used = true;
        let baseline = LedThread::baseline(&b, None);
        assert!(baseline.contains_key(&DeviceLed { device: used, led }));
        assert!(!baseline.keys().any(|l| l.device == unused), "{baseline:?}");
    }

    /// A device out of the profile keeps its LED setup, but the profile doesn't drive it.
    #[test]
    fn a_device_out_of_the_profile_has_no_baseline() {
        let mut b = Bindings::default();
        let inside = b.add("In".into(), virpil(1));
        let outside = b.add("Out".into(), virpil(2));
        let led = "onboard:1".parse().unwrap();
        for d in &mut b.devices {
            d.leds.insert(led, Color::rgb(255, 0, 0));
        }
        let members = BTreeSet::from([inside]);
        let baseline = LedThread::baseline(&b, Some(&members));
        assert!(baseline.contains_key(&DeviceLed {
            device: inside,
            led
        }));
        assert!(
            !baseline.keys().any(|l| l.device == outside),
            "{baseline:?}"
        );
        assert_eq!(
            LedThread::baseline(&b, None).len(),
            2,
            "the canvas while Off: every device"
        );
    }
}
