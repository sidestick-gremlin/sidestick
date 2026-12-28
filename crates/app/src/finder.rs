//! Press to find while Off (DESIGN.md "GUI", views and navigation, point 7): the engine isn't running, so the
//! controller reads the bound devices itself, on a thread of its own, only while the GUI asks (the device view in
//! front, our window focused). A press, a hat pushed or an axis moved a real distance is sent to the GUI
//! ([`EngineSide::touched`]), which lights the input (and jumps to it with Ctrl).
//!
//! Read-only DirectInput, non-exclusive (as `monitor`): vJoy, HidHide and Joystick Gremlin aren't touched.
//! Not on the hot path: it never runs while the engine does (while On, the engine reports touches itself with
//! the same [`Watch`]: `run.rs`, `find_touches`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use sidestick_core::input::{Control, DeviceId, HatValue, InputRef, InputValue};
use sidestick_core::screen::ScreenId;
use sidestick_gui::model::EngineSide;
use sidestick_input::devices::{Device, Devices};
use sidestick_input::directinput::Signals;
use sidestick_input::{DeviceInfo, InputBackend, InputDevice};

/// How often the devices are read (a touch shows within this, well under what the eye sees).
const POLL_EVERY: Duration = Duration::from_millis(20);
/// How often a bound device that isn't open is looked for again in the device map (no listing: the map's backdoor lists).
const LIST_EVERY: Duration = Duration::from_secs(5);
/// Right after opening, values can be zero until the first report (EDGE_CASES D10: up to ~350 ms on the WarBRD;
/// 1 s, as `run` waits): only the reference then. Shorter, a switch held on read as a fresh press each time the
/// window got the focus back, and the list jumped to it.
const SETTLE: Duration = Duration::from_secs(1);
/// How far an axis must move to count as touched: 15 % of its travel (-1 … 1), so noise never lights it (10 % was
/// a bit too sensitive).
pub const AXIS_MOVE: f64 = 0.3;
/// How often the captured device is read during a device's setup: its readings are what the calibration measures
/// (settling, ends held a few readings, a jump crossed), so closer together than press to find needs.
const CAPTURE_EVERY: Duration = Duration::from_millis(4);
/// How often the bindings file's date is looked at (one file stat, Off only).
const RELOAD_EVERY: Duration = Duration::from_millis(500);
/// How often the live views get the axes while Off: ~60 a second, as the engine's while On. Just under 16 ms, so every
/// second read of POLL_VIEWS makes it (a sleep runs a little long).
const SHOW_EVERY: Duration = Duration::from_millis(15);
/// How often the devices are read while the device view shows (its live views): twice a hand-over.
const POLL_VIEWS: Duration = Duration::from_millis(8);

/// The finder thread, started and stopped as the GUI asks.
#[derive(Debug)]
pub struct Finder {
    bindings: PathBuf,
    engine: EngineSide,
    /// The thread: its stop flag, its pause flag (our window away: devices kept open, nothing read), its handle.
    running: Option<(Arc<AtomicBool>, Arc<AtomicBool>, JoinHandle<()>)>,
}

impl Finder {
    pub fn new(bindings: &Path, engine: &EngineSide) -> Self {
        Self {
            bindings: bindings.to_path_buf(),
            engine: engine.clone(),
            running: None,
        }
    }

    /// On: the thread reads (started if it isn't); off: paused, its devices kept open (listing and opening them again
    /// took 3-4 s with a game running, at each return to our window).
    pub fn want(&mut self, on: bool) {
        if on
            && self
                .running
                .as_ref()
                .is_some_and(|(_, _, t)| t.is_finished())
        {
            self.stop(); // ended by itself (DirectInput refused): tried again
        }
        if let Some((_, paused, _)) = &self.running {
            paused.store(!on, Ordering::Relaxed);
            return;
        }
        if !on {
            return;
        }
        let (stop, paused) = (
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        let (bindings, engine, flags) = (
            self.bindings.clone(),
            self.engine.clone(),
            (Arc::clone(&stop), Arc::clone(&paused)),
        );
        match thread::Builder::new()
            .name("finder".into())
            .spawn(move || find(&bindings, &engine, &flags.0, &flags.1))
        {
            Ok(t) => self.running = Some((stop, paused, t)),
            Err(e) => crate::session_log::quiet(&format!("gui: press to find off: {e}")),
        }
    }

    /// Stopped for good (switching on: the engine reads the devices; the window closed). Not waited for: it may be
    /// in a listing, seconds with a game running; it ends after it and closes its devices.
    pub fn stop(&mut self) {
        if let Some((stop, _, _)) = self.running.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

impl Drop for Finder {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The devices a window asks the finder to read too while it's open, not bound: "Tell them apart"'s twins on a new port (D1),
/// each under its card's ID (the twin it's paired with); "Which device is this?"'s, each under an ID of its own that no
/// binding has. Counted, so the thread sees a change with one load.
static ALSO: Mutex<Vec<(DeviceId, DeviceInfo)>> = Mutex::new(Vec::new());
static ALSO_CHANGES: AtomicU64 = AtomicU64::new(0);

/// One of those windows opened (these devices too) or closed (none).
pub fn also_open(devices: Vec<(DeviceId, DeviceInfo)>) {
    *ALSO
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = devices;
    ALSO_CHANGES.fetch_add(1, Ordering::Relaxed);
}

fn also() -> HashMap<DeviceId, DeviceInfo> {
    let also = ALSO
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    also.iter().cloned().collect()
}

/// Every device to read: the bound ones and a window's own. "Ignore this device" (H14): never opened, never read.
fn wanted(
    bindings: &sidestick_core::bindings::Bindings,
    extra: &HashMap<DeviceId, DeviceInfo>,
) -> std::collections::BTreeSet<DeviceId> {
    let unbound = (extra.keys().copied()).filter(|id| bindings.get(*id).is_none());
    (bindings.devices.iter())
        .filter(|b| !b.not_used)
        .map(|b| b.id)
        .chain(unbound)
        .collect()
}

/// When the bindings file last changed (None: no file yet).
fn stamp(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// The live views show what the engine reads, the calibration applied (DESIGN.md "The doctor" point 9, step 4);
/// the capture gets the raw readings.
fn calibrators_of(
    bindings: &sidestick_core::bindings::Bindings,
) -> HashMap<DeviceId, sidestick_core::calibration::Calibrator> {
    (bindings.devices.iter())
        .map(|b| {
            (
                b.id,
                sidestick_core::calibration::Calibrator::new(&b.calibration),
            )
        })
        .collect()
}

/// "Filter spikes" while Off (H20; DESIGN.md "Live health, its first case", point 4): each device's treated axes,
/// chosen as the engine's ([`crate::health::spike_plan`]). Filter only: only the treated axes are watched and the counts
/// are never read (Off spikes aren't counted). A device with none treated has no watch and costs nothing. Which axes
/// are filtered goes in the session log when it changes (`said`: the last line), so a test can tell "not on" from
/// "got through".
fn spike_watches(
    bindings: &sidestick_core::bindings::Bindings,
    said: &mut String,
) -> HashMap<DeviceId, sidestick_core::health::SpikeWatch> {
    let mut names = Vec::new();
    let watches = (bindings.devices.iter())
        .filter(|b| !b.not_used)
        .filter_map(|b| {
            let plan = crate::health::spike_plan(bindings, b.id)?;
            let treated: Vec<_> = plan.axes.into_iter().filter(|&(_, f)| f).collect();
            for &(a, _) in &treated {
                names.push(format!("{} {}", b.id, sidestick_core::config::axis_name(a)));
            }
            (!treated.is_empty()).then(|| {
                (
                    b.id,
                    sidestick_core::health::SpikeWatch::new(treated, plan.tick),
                )
            })
        })
        .collect();
    names.sort();
    let line = if names.is_empty() {
        "none".to_string()
    } else {
        names.join(", ")
    };
    if *said != line {
        crate::session_log::quiet(&format!("health: filtering spikes while Off: {line}"));
        *said = line;
    }
    watches
}

/// The thread: the bound devices opened, read until told to stop.
fn find(path: &Path, engine: &EngineSide, stop: &AtomicBool, paused: &AtomicBool) {
    let mut stamped = stamp(path);
    let Ok(mut bindings) = crate::bindings::load(path) else {
        return;
    };
    let Ok(mut backend) = Devices::new() else {
        return;
    };
    let mut open: HashMap<DeviceId, (Device, Watch, Instant)> = HashMap::new();
    // Where each open device was opened (its instance): one read elsewhere now is opened again there.
    let mut at: HashMap<DeviceId, String> = HashMap::new();
    let mut stale_seen = 0;
    // "Tell them apart"'s twins on a new port, by their card's ID ([`also_open`]).
    let mut extra = also();
    let mut also_seen = ALSO_CHANGES.load(Ordering::Relaxed);
    let mut calibrators = calibrators_of(&bindings);
    // The bindings read again when their file changes: a device bound on sight after this thread started (a new
    // user's first run, HidHide's whitelist fixed meanwhile) would never be opened otherwise, its setup waiting for
    // readings forever.
    let mut looked = Instant::now();
    let clock = Instant::now();
    // The capture's readings, kept in a file to check and tune the analysis on: one per capture in `captures`,
    // `ms,move,axis,value`. Only the four moves (1 to 4): the results' readings (5) are the live dots, and a setup
    // reopened on its results makes no file. Made at the first move's reading: (the device, the file once tried, None
    // inside if it couldn't be made, and its name). At the results, the device's older captures are pruned to the first
    // and the last two full ones, and the last two partial ones newer than those (`sidestick_core::capture_keep`),
    // once.
    type Record = Option<(std::io::BufWriter<std::fs::File>, String)>;
    let mut record: Option<(DeviceId, Option<Record>)> = None;
    // Hands off's try last written to the record (a retry after a touch is marked in it).
    let mut record_round = 0u32;
    // A missing device is opened from the device map (DESIGN.md "The device map"), never listed here: when the
    // map's backdoor swapped its snapshot (a device plugged in), or LIST_EVERY anyway.
    let mut listed: Option<Instant> = None;
    let mut seen = 0;
    let mut was_paused = false;
    // The live views (DESIGN.md "GUI", point 8): the axes, handed over when they move.
    let mut shown = sidestick_gui::model::LiveInputs::default();
    let mut last_shown = Instant::now();
    // Each axis's step (`sidestick_gui::handover`), from its measured noise: again after a pause (a checkup or a
    // calibration happens meanwhile).
    let mut steps = crate::checkup::steps(&bindings);
    let mut measure = Measure::default();
    // "Filter spikes" while Off too (H20): rebuilt, so started afresh, after a pause, a reload of the bindings and a
    // switch moved in `health.toml`; a device opened again starts its own afresh.
    let mut spikes_said = String::new();
    let mut spikes = spike_watches(&bindings, &mut spikes_said);
    let mut health_seen = crate::health::changes();
    while !stop.load(Ordering::Relaxed) {
        if paused.load(Ordering::Relaxed) {
            if !was_paused {
                // No dot stays where the stick was while we're away.
                engine.show_inputs(sidestick_gui::model::LiveInputs::default());
                shown = Default::default();
            }
            measure.end();
            was_paused = true;
            sidestick_input::directinput::sleep_pumping(POLL_EVERY);
            continue;
        }
        if was_paused {
            // Back: what changed meanwhile is the new reference, not a touch (a switch flipped while away).
            was_paused = false;
            steps = crate::checkup::steps(&bindings);
            spikes = spike_watches(&bindings, &mut spikes_said);
            for (_, _, opened) in open.values_mut() {
                *opened = Instant::now();
            }
        }
        if looked.elapsed() >= RELOAD_EVERY {
            looked = Instant::now();
            let now = stamp(path);
            if now != stamped
                && let Ok(b) = crate::bindings::load(path)
            {
                stamped = now;
                bindings = b;
                calibrators = calibrators_of(&bindings);
                steps = crate::checkup::steps(&bindings);
                spikes = spike_watches(&bindings, &mut spikes_said);
                // Unbound or marked "Not used" meanwhile: closed.
                let wanted = wanted(&bindings, &extra);
                open.retain(|id, _| wanted.contains(id));
                listed = None; // the new ones opened now
            }
        }
        if crate::health::changes() != health_seen {
            health_seen = crate::health::changes();
            spikes = spike_watches(&bindings, &mut spikes_said);
        }
        let mut axes = std::collections::BTreeMap::new();
        let mut buttons = std::collections::BTreeSet::new();
        let mut hats = std::collections::BTreeMap::new();
        let mut clicks = std::collections::BTreeMap::new();
        let map = crate::device_map::current();
        // "Tell them apart" opened or closed: its twins on a new port read too, or no more.
        if ALSO_CHANGES.load(Ordering::Relaxed) != also_seen {
            also_seen = ALSO_CHANGES.load(Ordering::Relaxed);
            extra = also();
            listed = None;
        }
        // A device read at another address now (twins told apart swap theirs, a replug elsewhere): its handle is stale,
        // closed and opened again where it is, so the swap is read at once.
        if map.generation != stale_seen || listed.is_none() {
            stale_seen = map.generation;
            let now = |id: &DeviceId| {
                (extra.get(id))
                    .or_else(|| map.present(*id))
                    .map(|d| d.instance.clone())
            };
            let before = open.len();
            open.retain(|id, _| now(id).is_some_and(|i| at.get(id) == Some(&i)));
            at.retain(|id, _| open.contains_key(id));
            if open.len() != before {
                listed = None;
            }
        }
        let missing = (wanted(&bindings, &extra).iter()).any(|id| !open.contains_key(id));
        let due = map.generation != seen || listed.is_none_or(|t| t.elapsed() >= LIST_EVERY);
        if missing && due {
            listed = Some(Instant::now());
            seen = map.generation;
            let wanted = wanted(&bindings, &extra);
            for id in wanted
                .into_iter()
                .filter(|id| !open.contains_key(id))
                .collect::<Vec<_>>()
            {
                if let Some(info) = extra.get(&id).or_else(|| map.present(id))
                    && let Ok(device) = backend.open(info)
                {
                    if let Some(w) = spikes.get_mut(&id) {
                        w.reset();
                    }
                    at.insert(id, info.instance.clone());
                    open.insert(id, (device, Watch::default(), Instant::now()));
                }
            }
        }
        let capturing = engine.capturing();
        if record.as_ref().map(|r| r.0) != capturing {
            record = capturing.map(|id| (id, None));
            record_round = 0;
        }
        let mut gone = Vec::new();
        for (&id, (device, watch, opened)) in &mut open {
            let Ok(snapshot) = device.poll() else {
                gone.push(id); // unplugged: opened again at the next listing
                continue;
            };
            if capturing == Some(id) && opened.elapsed() >= SETTLE {
                let at = clock.elapsed();
                engine.captured(snapshot.axes.iter().map(|&(axis, v)| (at, axis, v)));
                let phase = engine.capture_phase();
                if let Some((_, file)) = &mut record
                    && phase > 4
                    && let Some((mut writer, name)) = file.take().flatten()
                {
                    // Reached its results: marked finished and closed before the prune reads it. Its moves started
                    // again from the results make a file of their own.
                    use std::io::Write;
                    let _ = writeln!(writer, "{}", sidestick_core::capture_keep::RESULTS);
                    let _ = writer.flush();
                    drop(writer);
                    let dir = crate::profiles::app_dir().join("captures");
                    std::thread::spawn(move || {
                        for line in prune_captures(&dir, &id.to_string(), &name) {
                            crate::session_log::quiet(&line);
                        }
                    });
                }
                if let Some((_, file)) = &mut record
                    && (1..=4).contains(&phase)
                    && let Some((file, _)) =
                        file.get_or_insert_with(|| open_record(id, &engine.capture_only()))
                {
                    use std::io::Write;
                    // Hands off started again after a touch: marked, so a reader keeps its last try only.
                    let round = engine.capture_round();
                    if round != record_round {
                        record_round = round;
                        if phase == 1 && round > 0 {
                            let _ = writeln!(file, "# hands off again: try {}", round + 1);
                        }
                    }
                    for &(axis, v) in &snapshot.axes {
                        let _ = writeln!(file, "{},{phase},{axis:?},{v:.5}", at.as_millis());
                    }
                }
            }
            // The capture got the raw readings (the calibration reads raw); from here on, the touch test and the live
            // views read its treated axes filtered, ahead of the calibration (H20). Each read counts as a report:
            // the spike's return is read the next time, well before the hold's deadline (the replay at 8 and 20 ms).
            let snapshot = match spikes.get_mut(&id) {
                Some(w) => {
                    w.at_wake(clock.elapsed(), Some(&snapshot.axes));
                    let mut filtered = snapshot;
                    for (a, v) in &mut filtered.axes {
                        *v = w.pass(*a, *v);
                    }
                    filtered
                }
                None => snapshot,
            };
            let values = snapshot.values();
            for (control, value) in snapshot.values() {
                let input = InputRef {
                    device: id,
                    control,
                };
                match value {
                    InputValue::Axis(v) => {
                        let v = match (control, calibrators.get_mut(&id)) {
                            (Control::Axis(a), Some(c)) => c.apply(a, v),
                            _ => v,
                        };
                        axes.insert(input, v);
                    }
                    InputValue::Button(true) => {
                        buttons.insert(input);
                    }
                    InputValue::Hat(h) if h != HatValue::Centered => {
                        hats.insert(input, h);
                    }
                    _ => {}
                }
            }
            for c in &snapshot.clicks {
                let control = Control::Button(c.button);
                clicks.insert(
                    InputRef {
                        device: id,
                        control,
                    },
                    c.total,
                );
            }
            let landing = watch.landing(snapshot.landed);
            if opened.elapsed() < SETTLE {
                watch.settle(values);
                continue;
            }
            if let Some(on) = landing {
                engine.landed(id, on);
            }
            for control in watch.changes(values) {
                engine.touched(id, control);
            }
        }
        for id in gone {
            open.remove(&id);
        }
        if !engine.views_wanted() {
            // Home: nothing for the live views (the device view only).
            axes.clear();
            buttons.clear();
            clicks.clear();
            hats.clear();
        }
        let moved = axes != shown.axes
            || buttons != shown.buttons
            || hats != shown.hats
            || clicks != shown.clicks;
        // Stopped meanwhile (Switch on: the engine shows its own readings now): nothing more from here (a
        // stop isn't waited for).
        // Handed over only when a view would show it (`sidestick_gui::handover`, as the engine's while On): `shown` is
        // what the GUI holds, so noise under a step keeps `moved` but sends nothing.
        if moved && last_shown.elapsed() >= SHOW_EVERY && !stop.load(Ordering::Relaxed) {
            let mut now = shown.clone();
            now.axes = axes;
            now.buttons = buttons;
            now.clicks = clicks;
            now.hats = hats;
            if engine.offer_inputs(now.clone(), &steps) {
                shown = now;
            }
            last_shown = Instant::now();
        }
        // The capture's wait: the device being calibrated read every millisecond meanwhile, for its baseline (its
        // report rate, whether it signals, its noise at rest). The calibration keeps its readings every CAPTURE_EVERY.
        match capturing {
            Some(id) => {
                let phase = engine.capture_phase();
                let round = engine.capture_round();
                measure.feed_capture(id, (phase, round), clock, open.get_mut(&id));
            }
            None => {
                measure.end();
                let wait = if engine.views_wanted() {
                    POLL_VIEWS
                } else {
                    POLL_EVERY
                };
                sidestick_input::directinput::sleep_pumping(wait);
            }
        }
    }
    // Stopped: nothing shown at the end either (the engine's view may be on by now). A pause already cleared it.
}

/// A new file for a capture's readings (`capture-<date>.csv`, then `-2`, `-3`... for more in the same second), None if
/// it can't be made (then nothing is kept).
/// The capture's measure for the unit's baseline (`sidestick_doctor::checkup::Recorder`): the device being calibrated
/// read every millisecond during its four moves. Handed over (`checkup::measured`) once the capture reaches its
/// results, so a capture left halfway measures nothing; a capture started again from hands off starts afresh.
#[derive(Default)]
struct Measure {
    device: Option<DeviceId>,
    recorder: sidestick_doctor::checkup::Recorder,
    last: Option<sidestick_input::Snapshot>,
    moved_on: bool,
    /// Hands off's try it measures (the setup starts hands off again after a touch: its readings start again too).
    round: u32,
    /// Its reads and since when, for the session log (the real poll rate caps the rate measured).
    polls: u32,
    since: Option<Instant>,
}

/// The capture's wait (CAPTURE_EVERY) in steps this long: half a millisecond, as Windows' sleeps run long (1 ms steps
/// read about 650 times a second).
const MEASURE_EVERY: Duration = Duration::from_micros(500);

impl Measure {
    /// `clock`: the finder's own, never reset (a device's `opened` is, after a pause or a replug: times must only grow).
    fn feed_capture(
        &mut self,
        id: DeviceId,
        (phase, round): (u8, u32),
        clock: Instant,
        open: Option<&mut (Device, Watch, Instant)>,
    ) {
        use sidestick_doctor::checkup::Step;
        if self.device != Some(id) {
            self.end();
            self.device = Some(id);
        }
        let step = match phase {
            1 => Some(Step::HandsOff),
            2..=4 => Some(Step::Move),
            _ => None,
        };
        let Some(step) = step else {
            if phase >= 5 && !self.recorder.is_empty() {
                crate::session_log::quiet(&format!(
                    "checkup: the capture's measure: {}, {} polls in {:.1} s",
                    self.recorder.summary(),
                    self.polls,
                    self.since.map_or(0.0, |s| s.elapsed().as_secs_f64())
                ));
                crate::checkup::measured(id, self.recorder.finish());
                self.restart();
            }
            sidestick_input::directinput::sleep_pumping(CAPTURE_EVERY);
            return;
        };
        // Gone (unplugged) or not settled yet (just opened again): this capture measures nothing more.
        let Some((device, _, _)) = open.filter(|(_, _, o)| o.elapsed() >= SETTLE) else {
            self.restart();
            sidestick_input::directinput::sleep_pumping(CAPTURE_EVERY);
            return;
        };
        if step == Step::HandsOff && (self.moved_on || round != self.round) {
            self.restart();
        }
        self.round = round;
        self.moved_on |= step == Step::Move;
        self.since.get_or_insert_with(Instant::now);
        let steps = (CAPTURE_EVERY.as_micros() / MEASURE_EVERY.as_micros()).max(1) as u32;
        for _ in 0..steps {
            sidestick_input::directinput::sleep_pumping(MEASURE_EVERY);
            // Its event first, then the read: a change read with the event set was signaled (D14).
            let signaled = device.signaled();
            let Ok(now) = device.poll() else {
                return;
            };
            self.polls += 1;
            let changed = self.last.as_ref().is_some_and(|l| *l != now);
            self.recorder
                .feed(step, clock.elapsed(), &now.axes, changed, signaled);
            self.last = Some(now);
        }
    }

    fn restart(&mut self) {
        self.recorder = Default::default();
        self.last = None;
        self.moved_on = false;
        self.polls = 0;
        self.since = None;
    }

    /// The capture over or stopped before its results: nothing measured.
    fn end(&mut self) {
        self.restart();
        self.device = None;
    }
}

fn open_record(
    device: DeviceId,
    only: &[sidestick_core::input::Axis],
) -> Option<(std::io::BufWriter<std::fs::File>, String)> {
    use std::io::Write;
    let dir = crate::profiles::app_dir().join("captures");
    std::fs::create_dir_all(&dir).ok()?;
    let stamp = crate::crash::stamp();
    // Never over an earlier one (two in the same second shared a name).
    let (file, name) = (1..100).find_map(|n| {
        let name = match n {
            1 => format!("capture-{stamp}.csv"),
            n => format!("capture-{stamp}-{n}.csv"),
        };
        (std::fs::OpenOptions::new().write(true).create_new(true))
            .open(dir.join(&name))
            .ok()
            .map(|f| (f, name))
    })?;
    let mut file = std::io::BufWriter::new(file);
    writeln!(
        file,
        "# device {device}\n{}",
        sidestick_core::capture_keep::MARKED
    )
    .ok()?;
    // A "Capture again" for some axes: named, so it never counts as a full one (`capture_keep::ONLY`).
    if !only.is_empty() {
        let names: Vec<String> = only.iter().map(|a| format!("{a:?}")).collect();
        writeln!(
            file,
            "{}{}",
            sidestick_core::capture_keep::ONLY,
            names.join(",")
        )
        .ok()?;
    }
    writeln!(file, "ms,move,axis,value").ok()?;
    Some((file, name))
}

/// `device`'s captures in `dir` pruned as `sidestick_core::capture_keep` says (the first and the last two full ones,
/// the last two partial ones newer than those), `current` (just finished) among them. Another device's file is read to
/// its first line only; a file that can't be read is kept. The lines for the session log.
fn prune_captures(dir: &std::path::Path, device: &str, current: &str) -> Vec<String> {
    use sidestick_core::capture_keep::{CaptureFile, to_delete};
    use std::io::BufRead;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let files: Vec<CaptureFile> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            sidestick_core::capture_keep::order(&name)?;
            let mut first = String::new();
            let file = std::fs::File::open(e.path()).ok()?;
            std::io::BufReader::new(file).read_line(&mut first).ok()?;
            if sidestick_core::capture_keep::device(first.trim_end()).as_deref() != Some(device) {
                return None;
            }
            let content = std::fs::read_to_string(e.path()).ok()?;
            Some(CaptureFile::read(&name, &content))
        })
        .collect();
    to_delete(&files, device, current)
        .into_iter()
        .map(|name| match std::fs::remove_file(dir.join(&name)) {
            Ok(()) => format!("capture pruned: {name}"),
            Err(e) => format!("capture {name} not pruned: {e}"),
        })
        .collect()
}

#[cfg(test)]
mod prune_tests {
    use super::prune_captures;
    use sidestick_core::capture_keep::{MARKED, RESULTS};

    #[test]
    fn the_folder_keeps_the_first_and_the_last_two() {
        let dir = std::env::temp_dir().join(format!("sidestick-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let done =
            |d: &str| format!("# device {d}\n{MARKED}\nms,move,axis,value\n1,4,X,0\n{RESULTS}\n");
        let files = [
            ("capture-2026-11-01_10-00-00.csv", done("dev")),
            // Before the mark: finished by its fourth move.
            (
                "capture-2026-11-02_10-00-00.csv",
                "# device dev\nms,move,axis,value\n1,4,X,0\n".into(),
            ),
            ("capture-2026-11-03_10-00-00.csv", done("dev")),
            // Stopped in its fourth move: never one of the last two.
            (
                "capture-2026-11-04_10-00-00.csv",
                format!("# device dev\n{MARKED}\nms,move,axis,value\n1,4,X,0\n"),
            ),
            ("capture-2026-11-05_10-00-00.csv", done("twin")),
            ("capture-2026-11-06_10-00-00.csv", done("dev")),
            ("notes.txt", "kept".into()),
        ];
        for (name, content) in &files {
            std::fs::write(dir.join(name), content).unwrap();
        }
        let said = prune_captures(&dir, "dev", "capture-2026-11-06_10-00-00.csv");
        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            left,
            [
                "capture-2026-11-01_10-00-00.csv",
                "capture-2026-11-03_10-00-00.csv",
                "capture-2026-11-05_10-00-00.csv",
                "capture-2026-11-06_10-00-00.csv",
                "notes.txt"
            ],
            "{said:?}"
        );
        assert_eq!(said.len(), 2, "{said:?}");
    }

    #[test]
    fn partial_files_never_push_out_a_full_one() {
        use sidestick_core::capture_keep::ONLY;
        let dir = std::env::temp_dir().join(format!("sidestick-prune-only-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let full = format!("# device dev\n{MARKED}\nms,move,axis,value\n1,4,X,0\n{RESULTS}\n");
        let some =
            format!("# device dev\n{MARKED}\n{ONLY}Rx\nms,move,axis,value\n1,4,Rx,0\n{RESULTS}\n");
        let names = [
            ("capture-2026-11-01_10-00-00.csv", &full),
            ("capture-2026-11-02_10-00-00.csv", &full),
            ("capture-2026-11-03_10-00-00.csv", &some),
            ("capture-2026-11-04_10-00-00.csv", &some),
            ("capture-2026-11-05_10-00-00.csv", &some),
        ];
        for (name, content) in names {
            std::fs::write(dir.join(name), content).unwrap();
        }
        let said = prune_captures(&dir, "dev", "capture-2026-11-05_10-00-00.csv");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(said, ["capture pruned: capture-2026-11-03_10-00-00.csv"]);
    }
}

/// What counts as touching an input, against a reference per input: a button pressed, a hat pushed (or moved
/// to another direction), an axis moved [`AXIS_MOVE`] from where it was last counted. Pure, tested.
#[derive(Debug, Default)]
pub struct Watch {
    reference: HashMap<Control, InputValue>,
    /// The last finger seen on a strip; None: not looked yet.
    landed: Option<Option<sidestick_input::Landed>>,
}

impl Watch {
    /// Just opened: the values become the reference, nothing counts.
    pub fn settle(&mut self, values: impl Iterator<Item = (Control, InputValue)>) {
        self.reference.extend(values);
    }

    /// The part of a strip a finger landed on since the last call. The first call is only the reference.
    pub fn landing(&mut self, now: Option<sidestick_input::Landed>) -> Option<ScreenId> {
        let was = self.landed.replace(now)?;
        now.filter(|_| was != now).map(|l| l.on)
    }

    /// The inputs touched since the last call.
    pub fn changes(&mut self, values: impl Iterator<Item = (Control, InputValue)>) -> Vec<Control> {
        let mut touched = Vec::new();
        for (control, value) in values {
            let Some(before) = self.reference.get(&control).copied() else {
                self.reference.insert(control, value);
                continue;
            };
            let (hit, keep) = match (before, value) {
                (InputValue::Button(was), InputValue::Button(now)) => (now && !was, true),
                (InputValue::Hat(was), InputValue::Hat(now)) => {
                    (now != was && now != HatValue::Centered, true)
                }
                (InputValue::Axis(was), InputValue::Axis(now)) => {
                    let moved = (now - was).abs() >= AXIS_MOVE;
                    (moved, moved)
                }
                _ => (false, true),
            };
            if keep {
                self.reference.insert(control, value);
            }
            if hit {
                touched.push(control);
            }
        }
        touched
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::input::Axis;

    #[test]
    fn a_finger_on_a_strip_counts_once() {
        use sidestick_core::screen::{Side, Third};
        let on = |count, third| {
            Some(sidestick_input::Landed {
                count,
                on: ScreenId::Strip(Side::Left, third),
            })
        };
        let mut w = Watch::default();
        assert_eq!(w.landing(on(3, Third::Top)), None, "before we looked");
        assert_eq!(w.landing(on(3, Third::Top)), None);
        let there = on(4, Third::Top);
        assert_eq!(w.landing(there), there.map(|l| l.on), "the same part again");
        let mut w = Watch::default();
        assert_eq!((w.landing(None), w.landing(None)), (None, None));
        assert!(w.landing(on(1, Third::Bottom)).is_some());
    }

    fn one(control: Control, value: InputValue) -> std::iter::Once<(Control, InputValue)> {
        std::iter::once((control, value))
    }

    #[test]
    fn a_press_counts_once_its_release_not() {
        let b = Control::Button(3);
        let mut w = Watch::default();
        w.settle(one(b, InputValue::Button(false)));
        assert_eq!(w.changes(one(b, InputValue::Button(true))), [b]);
        assert!(
            w.changes(one(b, InputValue::Button(true))).is_empty(),
            "held"
        );
        assert!(
            w.changes(one(b, InputValue::Button(false))).is_empty(),
            "released"
        );
        assert_eq!(w.changes(one(b, InputValue::Button(true))), [b]);
    }

    #[test]
    fn held_at_opening_doesnt_count() {
        let b = Control::Button(25);
        let mut w = Watch::default();
        w.settle(one(b, InputValue::Button(true)));
        assert!(w.changes(one(b, InputValue::Button(true))).is_empty());
    }

    #[test]
    fn an_axis_counts_after_a_real_move_only() {
        let x = Control::Axis(Axis::X);
        let mut w = Watch::default();
        w.settle(one(x, InputValue::Axis(0.0)));
        // Noise, and a slow creep under 15 %: nothing.
        for v in [0.01, -0.02, 0.05, 0.15, 0.29] {
            assert!(w.changes(one(x, InputValue::Axis(v))).is_empty(), "{v}");
        }
        assert_eq!(w.changes(one(x, InputValue::Axis(0.3))), [x]);
        // Counted again only 15 % further on, from there.
        assert!(w.changes(one(x, InputValue::Axis(0.5))).is_empty());
        assert_eq!(w.changes(one(x, InputValue::Axis(0.65))), [x]);
        assert_eq!(w.changes(one(x, InputValue::Axis(-1.0))), [x]);
    }

    #[test]
    fn a_hat_counts_when_pushed_or_turned() {
        let h = Control::Hat(1);
        let up = InputValue::Hat(HatValue::Direction(0));
        let right = InputValue::Hat(HatValue::Direction(9000));
        let center = InputValue::Hat(HatValue::Centered);
        let mut w = Watch::default();
        w.settle(one(h, center));
        assert_eq!(w.changes(one(h, up)), [h]);
        assert!(w.changes(one(h, up)).is_empty());
        assert_eq!(w.changes(one(h, right)), [h]);
        assert!(w.changes(one(h, center)).is_empty());
    }
}
