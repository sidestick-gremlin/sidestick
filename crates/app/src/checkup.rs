//! The doctor's checkup and each unit's baseline (DESIGN.md "The missing helpers' planning pass", "The checkup is the
//! deep probes"; the pure part is `sidestick_doctor::checkup`). Split with the calibration:
//! - **the calibration measures each unit**: while a device's setup captures it, the finder reads it every millisecond
//!   into a `Recorder` ([`measured`]); its calibration saved, the measure becomes the unit's baseline ([`calibrated`]).
//! - **the checkup** ([`run`]): DirectInput's timing, each bound device's open and poll, and with the user's OK vJoy's
//!   write and read-back, through `VJoyOutput` (its drop puts the device back to neutral, the fail-safe covers a panic).
//!
//! Kept in `%APPDATA%\SideStick\checkup.toml`: the last results and the baselines, by unit (`Bindings::unit_of`), else
//! by place.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sidestick_core::bindings::Bindings;
use sidestick_core::eval::Outputs;
use sidestick_core::input::DeviceId;
use sidestick_core::output::VJoyAxis;
use sidestick_doctor::Finding;
use sidestick_doctor::checkup::{
    BaselineKey, DeviceResult, Kept, Measured, READ_BACK_CLOSE, READ_BACK_MOST_MS, ReadBack,
    Reading, Results, VjoyResult, reading,
};
use sidestick_input::devices::Devices;
use sidestick_input::directinput::Signals;
use sidestick_input::{InputBackend, InputDevice};
use sidestick_output::vjoy::{VJoy, VJoyOutput};
use sidestick_output::{OutputBackend, OutputError, VJoyStatus};

use crate::profiles::app_dir;

pub fn path() -> PathBuf {
    app_dir().join("checkup.toml")
}

/// The file, read once per launch (the light check asks at each run, the doctor's view at each home build), then
/// kept as written ([`save`]). This process writes it alone, but the CLI's `checkup` (read at its own start).
static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

/// The file as it is (nothing yet: empty; not parsed: empty, said in the session log, the file kept aside as
/// `checkup.toml.bad` so the next save doesn't lose its baselines for good; not readable now (locked, no rights):
/// empty this time, not kept, read again next time).
pub fn load() -> Kept {
    let Ok(mut kept) = KEPT.lock() else {
        return read().unwrap_or_default();
    };
    if let Some(k) = kept.as_ref() {
        return k.clone();
    }
    match read() {
        Ok(k) => kept.insert(k).clone(),
        Err(_) => Kept::default(),
    }
}

/// Unreadable for now (not missing, not garbled): the file is still there, and writing over it would wipe every other
/// baseline.
#[derive(Debug)]
struct Unreadable;

fn read() -> Result<Kept, Unreadable> {
    read_at(&path())
}

fn read_at(path: &std::path::Path) -> Result<Kept, Unreadable> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Kept::default()),
        Err(e) => {
            crate::session_log::quiet(&format!(
                "checkup: checkup.toml not readable now ({e}): not written over"
            ));
            return Err(Unreadable);
        }
    };
    Ok(
        sidestick_doctor::checkup_file::parse(&text).unwrap_or_else(|e| {
            let aside = path.with_extension("toml.bad");
            let _ = std::fs::rename(path, &aside);
            crate::session_log::quiet(&format!(
                "checkup: checkup.toml not read ({e}): kept as {}, starting afresh",
                aside.display()
            ));
            Kept::default()
        }),
    )
}

/// Changes the file: read again from disk, changed and written under one lock, so two changes in this process (a
/// calibration, a checkup) don't write over each other from an old copy. The CLI's run in another process isn't under
/// that lock: reading the disk first only narrows its window to the write itself. Unreadable now: nothing written, said
/// in the session log.
fn update(change: impl FnOnce(&mut Kept)) {
    let mut cache = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(kept) = update_at(&path(), change) {
        *cache = Some(kept);
    }
}

/// As [`update`], saying when it failed (the file unreadable now, or not saved): the copy kept in memory is changed only
/// once it's saved. "Tell them apart" says a failure in a notice, never silent.
pub fn try_update(change: impl FnOnce(&mut Kept)) -> Result<(), String> {
    let mut cache = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    *cache = Some(try_update_at(&path(), change)?);
    Ok(())
}

fn try_update_at(path: &std::path::Path, change: impl FnOnce(&mut Kept)) -> Result<Kept, String> {
    let mut kept = read_at(path).map_err(|_| "checkup.toml not readable now".to_string())?;
    change(&mut kept);
    crate::safe_write::write(path, sidestick_doctor::checkup_file::write(&kept))
        .map_err(|e| e.to_string())?;
    Ok(kept)
}

fn update_at(path: &std::path::Path, change: impl FnOnce(&mut Kept)) -> Option<Kept> {
    let mut kept = read_at(path).ok()?;
    change(&mut kept);
    let text = sidestick_doctor::checkup_file::write(&kept);
    if let Err(e) = crate::safe_write::write(path, text) {
        crate::session_log::quiet(&format!("checkup: checkup.toml not saved: {e}"));
    }
    Some(kept)
}

/// Each axis's step for the live views and the live output (`sidestick_gui::handover::Steps`): from its noise at rest,
/// the last checkup's and its unit's baseline's (the calibration's), the larger.
pub fn steps(bindings: &Bindings) -> sidestick_gui::handover::Steps {
    use sidestick_core::input::{Control, InputRef};
    let kept = load();
    let axis = |device, axis| InputRef {
        device,
        control: Control::Axis(axis),
    };
    let mut noise = Vec::new();
    for d in kept.last.iter().flat_map(|l| &l.devices) {
        noise.extend(d.noise.iter().map(|(a, n)| (axis(d.id, *a), *n)));
    }
    for b in &bindings.devices {
        if let Some(base) = key_of(bindings, b.id).and_then(|k| kept.baselines.get(&k)) {
            noise.extend(base.noise.iter().map(|(a, n)| (axis(b.id, *a), *n)));
        }
    }
    sidestick_gui::handover::Steps::from_noise(noise)
}

/// Where a device's baseline is kept: its unit (as its calibration), else its place. `None`: not bound.
pub fn key_of(bindings: &Bindings, id: DeviceId) -> Option<BaselineKey> {
    let b = bindings.get(id)?;
    Some(match bindings.unit_of(b) {
        Some(u) => BaselineKey::Unit(u),
        None => BaselineKey::Place(id),
    })
}

/// What the Checkup line says (the light check's [`sidestick_doctor::Told::checkup_found`]): the last checkup's findings
/// and each bound device's baseline's.
pub fn found(bindings: &Bindings) -> Vec<Finding> {
    let kept = load();
    let mut out: Vec<Finding> = kept.last.iter().flat_map(|r| r.findings()).collect();
    // The hands off against each device's calibration.
    if let Some(r) = &kept.last {
        for d in &r.devices {
            if let Some(base) = key_of(bindings, d.id).and_then(|k| kept.baselines.get(&k)) {
                out.extend(d.drift(&r.at, base));
            }
        }
    }
    for b in &bindings.devices {
        if let Some(base) = key_of(bindings, b.id).and_then(|k| kept.baselines.get(&k)) {
            out.extend(base.findings(b.id));
        }
    }
    // An ignored axis gets no health check (H25): its drift says nothing.
    out.retain(|f| match &f.problem {
        sidestick_doctor::problem::Problem::Noisier { device, axis, .. } => (bindings.get(*device))
            .is_none_or(|b| {
                b.calibration.get(axis)
                    != Some(&sidestick_core::calibration::AxisSetupState::Ignored)
            }),
        _ => true,
    });
    out
}

/// Local time, "2026-11-25 22:10".
pub fn now() -> String {
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    format!(
        "{}-{:02}-{:02} {:02}:{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute
    )
}

/// The finder's measure of a capture, waiting for its calibration to be saved.
static MEASURED: Mutex<BTreeMap<DeviceId, Measured>> = Mutex::new(BTreeMap::new());

/// A device's capture ended (the finder): its measure, kept until its calibration is saved (or the next capture).
pub fn measured(device: DeviceId, m: Measured) {
    if let Ok(mut all) = MEASURED.lock() {
        all.insert(device, m);
    }
}

/// A device's calibration saved: its capture's measure is now its unit's baseline. A calibration saved without a
/// capture (an edit) changes nothing. `no_noise`: the axes still touched at hands off's last try (H22), their noise
/// left out ("not measured yet" for the checkup), whatever the measure read.
pub fn calibrated(device: DeviceId, bindings: &Bindings, no_noise: &[sidestick_core::input::Axis]) {
    let Some(key) = key_of(bindings, device) else {
        return;
    };
    // An ignored axis has no noise to watch (H25): out of the baseline, with or without a new capture, so the
    // checkup's drift (its line and its dialog) never turns it yellow.
    let ignored: Vec<_> = (bindings.get(device).into_iter())
        .flat_map(|b| &b.calibration)
        .filter(|(_, s)| **s == sidestick_core::calibration::AxisSetupState::Ignored)
        .map(|(&a, _)| a)
        .collect();
    let Some(mut m) = MEASURED.lock().ok().and_then(|mut all| all.remove(&device)) else {
        if !ignored.is_empty() {
            update(|kept| {
                if let Some(b) = kept.baselines.get_mut(&key) {
                    b.noise.retain(|a, _| !ignored.contains(a));
                }
            });
        }
        return;
    };
    m.noise
        .retain(|a, _| !no_noise.contains(a) && !ignored.contains(a));
    crate::session_log::quiet(&format!(
        "checkup: baseline from the calibration: {} Hz, signals {:?}, noise {:?}",
        m.rate.map_or("?".into(), |r| r.to_string()),
        m.signals,
        m.noise
    ));
    let at = now();
    update(|kept| kept.calibrated(key, &at, &m));
}

/// A checkup stopped by its `stop` flag: nothing saved.
pub const STOPPED: &str = "stopped";

/// How many polls time a device's poll.
const POLLS: u32 = 200;
pub use sidestick_doctor::checkup::HANDS_OFF;
/// Read every this long during the hands off.
const HANDS_OFF_EVERY: Duration = Duration::from_millis(1);

/// The checkup: DirectInput's timing, each bound device's open and poll, the hands off (each device's noise at rest,
/// compared with its calibration's), then vJoy's write and read-back when `vjoy` (the user's tick). Off only, no linked
/// game running, no vJoy change running: the caller's guards. `step`: where it is (the dialog's ring, the CLI's line).
/// Saved, and its timing on each unit's baseline. `stop` set (the window closing): it ends at once, vJoy let go, nothing
/// saved ([`STOPPED`]).
pub fn run(
    bindings: &Bindings,
    vjoy: bool,
    step: &dyn Fn(sidestick_gui::model::CheckupStep),
    stop: &AtomicBool,
) -> Result<Results, String> {
    use sidestick_doctor::checkup::{Recorder, Step};
    use sidestick_gui::model::CheckupStep;
    step(CheckupStep::Timing);
    let t = Instant::now();
    let mut di = Devices::new().map_err(|e| format!("DirectInput didn't start: {e}"))?;
    let start_ms = ms(t);
    let t = Instant::now();
    let mut list = di
        .devices()
        .map_err(|e| format!("the device list failed: {e}"))?;
    // Dev builds: `-Fake twins` lists two devices as twins, here too.
    crate::fake_twins::apply(&mut list);
    let list_ms = ms(t);
    // Matched here, read-only (the CLI has no device map): only the devices bound for sure.
    let prints: Vec<_> = list.iter().map(|d| d.fingerprint()).collect();
    let matched = sidestick_core::bindings::match_devices(bindings, &prints);
    let mut open = Vec::new();
    // A Loupedeck has none of this to tell (its thread reads it, nothing shakes at rest).
    let timed = |b: &&sidestick_core::bindings::Binding| {
        !b.not_used && !sidestick_core::brand::is_panel(b.fingerprint.vid)
    };
    for b in bindings.devices.iter().filter(timed) {
        let Some(sidestick_core::bindings::Match::Bound(i)) = matched.get(&b.id) else {
            continue; // away: nothing to time
        };
        let info = &list[*i];
        let t = Instant::now();
        let Ok(mut d) = di.open(info) else {
            continue;
        };
        let open_ms = ms(t);
        let opened = Instant::now();
        let _ = d.poll(); // acquired by the first
        let t = Instant::now();
        let mut polled = 0u32;
        for _ in 0..POLLS {
            polled += u32::from(d.poll().is_ok());
        }
        if polled == 0 {
            continue;
        }
        let result = DeviceResult {
            id: b.id,
            name: b.label.clone(),
            open_ms,
            poll_us: hundredths(t.elapsed().as_secs_f64() * 1e6 / f64::from(polled)),
            noise: BTreeMap::new(),
        };
        open.push((result, d, opened, Recorder::default(), None));
    }
    // Hands off: the first readings after an open are dropped (D10), so it starts once those are past.
    let settle = sidestick_doctor::checkup::SETTLE;
    let begin = Instant::now();
    loop {
        let gone = begin.elapsed();
        if gone >= settle + HANDS_OFF {
            break;
        }
        if stop.load(Ordering::Relaxed) {
            return Err(STOPPED.into());
        }
        let left = (settle + HANDS_OFF).saturating_sub(gone).min(HANDS_OFF);
        step(CheckupStep::HandsOff(left.as_millis() as u32));
        sidestick_input::directinput::sleep_pumping(HANDS_OFF_EVERY);
        for (_, d, opened, rec, last) in &mut open {
            let signaled = d.signaled();
            let Ok(now) = d.poll() else {
                continue;
            };
            let changed = last
                .as_ref()
                .is_some_and(|l: &sidestick_input::Snapshot| *l != now);
            rec.feed(
                Step::HandsOff,
                opened.elapsed(),
                &now.axes,
                changed,
                signaled,
            );
            *last = Some(now);
        }
    }
    let devices: Vec<DeviceResult> = (open.into_iter())
        .map(|(mut result, _, _, rec, _)| {
            result.noise = rec.finish().noise;
            result
        })
        .collect();
    step(CheckupStep::Vjoy);
    let vjoy = read_back(&mut di, &list, vjoy, stop);
    // Stopped during the read-back: each device let go already (its output dropped), its results half done.
    if stop.load(Ordering::Relaxed) {
        return Err(STOPPED.into());
    }
    let results = Results {
        at: now(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        start_ms,
        list_ms,
        devices,
        vjoy,
    };
    crate::session_log::quiet(&format!(
        "checkup: DirectInput {start_ms:.1} ms, list {list_ms:.1} ms, {} devices timed, noise at rest {:?}, vJoy {:?}",
        results.devices.len(),
        (results.devices.iter())
            .map(|d| (&d.name, &d.noise))
            .collect::<Vec<_>>(),
        results.vjoy
    ));
    update(|kept| kept.record(results.clone(), |id| key_of(bindings, id)));
    Ok(results)
}

/// Milliseconds since `t`, to a hundredth (the file stays readable).
fn ms(t: Instant) -> f64 {
    hundredths(t.elapsed().as_secs_f64() * 1e3)
}

fn hundredths(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// The two values written in turn, each read back: far from rest, far from each other.
const TARGETS: [f64; 2] = [0.6, -0.6];
/// Once a reader has moved off target, how long it may still take to land on it (ms): DirectInput may show a value
/// on its way.
const SETTLE_MS: f64 = 30.0;

/// Each vJoy device configured: its first axis written, read back through DirectInput as a game would. `asked` false:
/// each says "not asked".
fn read_back(
    di: &mut Devices,
    list: &[sidestick_input::DeviceInfo],
    asked: bool,
    stop: &AtomicBool,
) -> Vec<VjoyResult> {
    let Ok(vjoy) = VJoy::load() else {
        return Vec::new();
    };
    if !vjoy.enabled() {
        return Vec::new();
    }
    let configured = vjoy.devices();
    if !asked {
        return (configured.iter())
            .map(|d| VjoyResult {
                device: d.id,
                read_back: ReadBack::NotAsked,
                values: None,
            })
            .collect();
    }
    // Each vJoy device DirectInput lists, opened as a game would; its name beside its values in the report, an open
    // that fails said in the session log (a report then tells "never opened" from "opened, didn't move").
    let mut readers = Vec::new();
    let mut names = Vec::new();
    // Its failed opens too, in the values the report shows: a checkup usually runs long before a report, out of the
    // session log's last minutes.
    let mut unopened = Vec::new();
    for info in list.iter().filter(|i| i.is_vjoy()) {
        match di.open(info) {
            Ok(r) => {
                readers.push(r);
                names.push(info.name.clone());
            }
            Err(e) => {
                crate::session_log::quiet(&format!(
                    "checkup: vJoy reader \"{}\" didn't open: {e}",
                    info.name
                ));
                unopened.push(format!("\"{}\" ({e})", info.name));
            }
        }
    }
    for r in &mut readers {
        let _ = r.poll();
    }
    let mut out = Vec::new();
    for d in &configured {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let (read_back, values) = match (d.status, d.axes.first()) {
            (VJoyStatus::Missing, _) => continue,
            (VJoyStatus::Busy { .. }, _) => (ReadBack::Held, None),
            (_, None) => continue, // no axis to write
            (_, Some(&axis)) => match VJoyOutput::open(vjoy.clone(), &[d.id]) {
                Err(OutputError::Busy { .. }) => (ReadBack::Held, None),
                Err(_) => (ReadBack::NotSeen, None),
                Ok(mut output) => {
                    let target = VJoyAxis { device: d.id, axis };
                    // Every reader's values before: the one that moves is this device, put back as it was after.
                    let was: Vec<Option<sidestick_input::Snapshot>> =
                        readers.iter_mut().map(|r| r.poll().ok()).collect();
                    let mut took = Vec::new();
                    // Every target read on target, not only moved (a rescaled axis works in games).
                    let mut on_target = true;
                    // What each reader read, before and after each target: for the report when it doesn't pass.
                    let mut values = Vec::new();
                    let mut this = None;
                    for v in TARGETS {
                        let before: Vec<Option<f64>> =
                            readers.iter_mut().map(|r| value(r, axis)).collect();
                        let mut outputs = Outputs::default();
                        outputs.axes.insert(target, v);
                        if output.write(&outputs).is_err() {
                            break;
                        }
                        let t = Instant::now();
                        // When a reader first moved off target, waiting a little for it to land.
                        let mut moved_at: Option<f64> = None;
                        let seen = loop {
                            let mut found = None;
                            for (i, (r, b)) in readers.iter_mut().zip(&before).enumerate() {
                                // Both targets read by the same reader: another vJoy moving can't pass this one.
                                if this.is_some_and(|j| j != i) {
                                    continue;
                                }
                                let Some(now) = value(r, axis) else { continue };
                                // No value before: nothing to measure a move from, only on target counts.
                                let r = match b {
                                    Some(b) => reading(*b, now, v),
                                    None if (now - v).abs() < READ_BACK_CLOSE => Reading::OnTarget,
                                    None => Reading::Still,
                                };
                                match r {
                                    Reading::OnTarget => {
                                        found = Some((i, true));
                                        break;
                                    }
                                    Reading::Moved if found.is_none() => found = Some((i, false)),
                                    _ => {}
                                }
                            }
                            match found {
                                Some((i, true)) => {
                                    this = Some(i);
                                    break Some((ms(t), true));
                                }
                                Some((i, false)) => {
                                    this = Some(i);
                                    let at = *moved_at.get_or_insert(ms(t));
                                    if ms(t) - at >= SETTLE_MS {
                                        break Some((at, false));
                                    }
                                }
                                None => {}
                            }
                            if ms(t) >= READ_BACK_MOST_MS || stop.load(Ordering::Relaxed) {
                                break moved_at.map(|at| (at, false));
                            }
                            std::thread::sleep(Duration::from_micros(200));
                        };
                        let after: Vec<Option<f64>> =
                            readers.iter_mut().map(|r| value(r, axis)).collect();
                        values.push(format!(
                            "{v:+.2}: before {}, after {}",
                            shown(&before),
                            shown(&after)
                        ));
                        match seen {
                            Some((ms, on)) => {
                                took.push(ms);
                                on_target &= on;
                            }
                            // Not moved by this one: the next is tried all the same (a calibration can pin an axis at
                            // one end: a vJoy device read -1.00 for +0.60 and -0.60 alike).
                            None => on_target = false,
                        }
                    }
                    // Dropped: its axes back where they were (its rest, then the device let go). Not read back: the
                    // middle, as vJoy's neutral.
                    if let Some(Some(s)) = this.and_then(|i| was.get(i)) {
                        let rest = (s.axes.iter())
                            .map(|&(a, v)| {
                                (
                                    VJoyAxis {
                                        device: d.id,
                                        axis: a,
                                    },
                                    v,
                                )
                            })
                            .collect();
                        output.set_rest(rest);
                    }
                    drop(output);
                    let mean = took.iter().sum::<f64>() / took.len().max(1) as f64;
                    let mut values = format!("readers {:?}: {}", names, values.join("; "));
                    if !unopened.is_empty() {
                        values += &format!("; not opened: {}", unopened.join(", "));
                    }
                    // Every value on target: seen. It reacted to one at least, off target: a calibration in Windows.
                    // Never moved: not seen.
                    match (took.is_empty(), on_target && took.len() == TARGETS.len()) {
                        (false, true) => (ReadBack::Seen(mean), None),
                        (false, false) => (ReadBack::Rescaled(mean), Some(values)),
                        (true, _) => (ReadBack::NotSeen, Some(values)),
                    }
                }
            },
        };
        out.push(VjoyResult {
            device: d.id,
            read_back,
            values,
        });
    }
    out
}

/// Each reader's value, for the report: [0.600, -].
fn shown(values: &[Option<f64>]) -> String {
    let each: Vec<String> = (values.iter())
        .map(|v| v.map_or("-".to_string(), |v| format!("{v:.3}")))
        .collect();
    format!("[{}]", each.join(", "))
}

fn value(
    r: &mut sidestick_input::devices::Device,
    axis: sidestick_core::input::Axis,
) -> Option<f64> {
    let s = r.poll().ok()?;
    s.axes.iter().find(|(a, _)| *a == axis).map(|(_, v)| *v)
}

/// The last checkup and every bound device's baseline, in English (the CLI's `checkup` and the report's "The last
/// checkup").
pub fn english(kept: &Kept, bindings: &Bindings) -> String {
    let mut out = String::new();
    match &kept.last {
        None => out.push_str("The checkup hasn't run yet.\n"),
        Some(r) => {
            out += &format!(
                "Checkup of {} (version {}): DirectInput started in {:.1} ms, listed the devices in {:.1} ms.\n",
                r.at, r.version, r.start_ms, r.list_ms
            );
            for d in &r.devices {
                let noise: Vec<String> = (d.noise.iter())
                    .map(|(a, n)| {
                        format!(
                            "{} ±{:.2} %",
                            sidestick_core::config::axis_name(*a),
                            n * 50.0
                        )
                    })
                    .collect();
                // A device without axes has no noise to measure: not "moved?".
                let axes = bindings
                    .get(d.id)
                    .is_none_or(|b| !b.fingerprint.axes.is_empty());
                let noise = match (noise.is_empty(), axes) {
                    (true, false) => "none (no axes)".to_string(),
                    (true, true) => "not measured (moved?)".to_string(),
                    (false, _) => noise.join(", "),
                };
                out += &format!(
                    "  {}: opened in {:.1} ms, one poll {:.2} µs, noise at rest now {noise}\n",
                    d.name, d.open_ms, d.poll_us
                );
            }
            for v in &r.vjoy {
                let said = match v.read_back {
                    ReadBack::Seen(ms) => format!("read back in {ms:.1} ms"),
                    ReadBack::Rescaled(ms) => {
                        format!(
                            "read back moving in {ms:.1} ms, off the values written: a calibration in Windows"
                        )
                    }
                    ReadBack::NotSeen => "written, never read back".to_string(),
                    ReadBack::Held => "held by another program: skipped".to_string(),
                    ReadBack::NotAsked => "not tested".to_string(),
                };
                out += &format!("  vJoy {}: {said}\n", v.device.0);
                if let Some(values) = &v.values {
                    out += &format!("    values read: {values}\n");
                }
            }
        }
    }
    out.push_str("Each device's baseline (from its calibration):\n");
    for b in &bindings.devices {
        let base = key_of(bindings, b.id).and_then(|k| kept.baselines.get(&k));
        let Some(base) = base.filter(|x| x.calibrated.is_some()) else {
            out += &format!("  {}: not measured yet (calibrate it)\n", b.both_names());
            continue;
        };
        let rate = match (base.rate, base.rate_at_least) {
            (Some(r), true) => format!("at least {r} Hz"),
            (Some(r), false) => format!("{r} Hz"),
            (None, _) => "rate not measured".to_string(),
        };
        let signals = match base.signals {
            Some(true) => "signals its data",
            Some(false) => "doesn't signal its data (read every ms)",
            None => "signals not measured",
        };
        let noise: Vec<String> = (base.noise.iter())
            .map(|(a, n)| {
                format!(
                    "{} ±{:.2} %",
                    sidestick_core::config::axis_name(*a),
                    n * 50.0
                )
            })
            .collect();
        out += &format!(
            "  {}: {rate}, {signals}, noise at rest {} ({})\n",
            b.both_names(),
            if noise.is_empty() {
                "not measured".to_string()
            } else {
                noise.join(", ")
            },
            base.calibrated.as_deref().unwrap_or("")
        );
    }
    for f in found(bindings) {
        out += &format!(
            "Found: {}\n",
            crate::doctor::english(&f.problem, &|id| {
                bindings
                    .get(id)
                    .map_or("a device".to_string(), |b| b.label.clone())
            })
        );
    }
    out
}

/// `sidestick checkup`.
pub fn print(bindings_path: &std::path::Path, vjoy: bool) -> Result<(), String> {
    let bindings = crate::bindings::load(bindings_path)?;
    // The pretend switch never touches vJoy, as in the window (COMMANDS.md). Dev builds only: a release never reads the
    // variable.
    #[cfg(debug_assertions)]
    let vjoy = match vjoy && std::env::var_os("SIDESTICK_DOCTOR_FAKE").is_some() {
        true => {
            println!(
                "SIDESTICK_DOCTOR_FAKE is set: vJoy isn't tested (the pretend switch never touches it)."
            );
            false
        }
        false => vjoy,
    };
    if vjoy {
        println!(
            "Writing to each free vJoy device and reading it back: its outputs move for a second."
        );
    }
    println!("Hands off your devices for {} s…", HANDS_OFF.as_secs());
    run(&bindings, vjoy, &|_| {}, &AtomicBool::new(false))?;
    print!("{}", english(&load(), &bindings));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sidestick-checkup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn an_unreadable_file_is_never_written_over() {
        let dir = temp("unreadable");
        // A folder where the file should be: read_to_string fails, and not with NotFound.
        let path = dir.join("checkup.toml");
        std::fs::create_dir_all(&path).unwrap();
        assert!(read_at(&path).is_err());
        let mut changed = false;
        assert!(update_at(&path, |_| changed = true).is_none());
        assert!(!changed, "nothing changed from an empty copy");
        assert!(path.is_dir(), "left as it was");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_file_starts_empty_and_each_change_reads_the_disk_again() {
        let dir = temp("update");
        let path = dir.join("checkup.toml");
        assert_eq!(read_at(&path).unwrap(), Kept::default());
        let m = Measured {
            rate: Some(1000),
            rate_at_least: false,
            signals: Some(true),
            noise: BTreeMap::new(),
        };
        let a = BaselineKey::Place(DeviceId(uuid::Uuid::from_u128(1)));
        let b = BaselineKey::Place(DeviceId(uuid::Uuid::from_u128(2)));
        update_at(&path, |k| k.calibrated(a.clone(), "2026-11-27 10:00", &m)).unwrap();
        // Another writer (the CLI) adds its own from the disk: the first one's baseline stays.
        update_at(&path, |k| k.calibrated(b.clone(), "2026-11-27 10:01", &m)).unwrap();
        let kept = read_at(&path).unwrap();
        assert!(
            kept.baselines.contains_key(&a) && kept.baselines.contains_key(&b),
            "{kept:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
