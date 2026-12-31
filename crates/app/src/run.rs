//! `run`: the remapper. Reads the devices a profile uses, runs the profile, writes to vJoy, until Ctrl+C.
//!
//! - Devices are found through this PC's bindings. One that's missing, unplugged or restarting is offline:
//!   its outputs are neutral (D4), and the app keeps watching for it and picks it up again when it comes
//!   back, re-reading its layout (D12, D11). Nothing it does stops the other devices.
//!   Listing the devices (slow: ~100 ms) happens on a thread of its own, so the outputs never wait for it.
//! - A device that just came online drives nothing until its first real report (D10).
//! - A brief dropout keeps the device's toggles and modes; offline for 9 s, it's gone and they reset, with a
//!   red flag (D15, M12; the evaluator decides, `run` says it).
//! - A vJoy device nothing changed on for 200 ms gets one value written again (V4).
//! - On exit (Ctrl+C, or an error), every vJoy output goes back to neutral and the vJoy devices are released.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use sidestick_core::bindings::{Match, match_devices};
use sidestick_core::calibration::Calibrator;
use sidestick_core::eval::{Evaluator, GRACE, InputState, Outputs, StepGate};
use sidestick_core::input::{Control, DeviceId, HatValue, InputRef, InputValue};
use sidestick_core::last_session::EndHow;
use sidestick_core::macros::RepeatStop;
use sidestick_core::notice::{Helper, Notice, RepeatHow, StopCause};
use sidestick_core::output::VJoyId;
use sidestick_core::passthrough::control_name;
use sidestick_core::profile::{ActionKind, ModeId, Profile};
use sidestick_core::setup::{Change, Problem};
use sidestick_core::times::TimeOf;
use sidestick_game_detect::exe;
use sidestick_game_detect::switching::Switcher;
use sidestick_gui::default_times;
use sidestick_input::devices::{Device, Devices};
use sidestick_input::directinput::{Signals, Woke, wait_any};
use sidestick_input::{DeviceInfo, InputBackend, InputDevice, Snapshot};
use sidestick_output::keyboard::{self, KeyboardOutput};
use sidestick_output::vjoy::{VJoy, VJoyOutput};
use sidestick_output::{OutputBackend, OutputError};
use windows_sys::Win32::Media::{timeBeginPeriod, timeEndPeriod};

use crate::bindings::{controls_changed, load};
use crate::devices::{catch_ctrl_c, stopped};
use crate::led_thread::{FromLeds, LedThread};
use crate::notify::{Notifier, load_settings};
use crate::one_engine;
use crate::profiles::{self, Loaded};
use crate::vjoy::{check_targets, program};
use crate::{crash, session_log, stats};
use sidestick_game_detect::Program;
use sidestick_game_detect::windows::Watcher;
use sidestick_gui::model::{DeviceLine, EngineSide, EngineState, EngineView};

/// How long a device that just came online may report nothing but zeros before we believe it (D10). A
/// WarBRD took ~350 ms after a replug: with 100 ms, a switch read as off meanwhile, and its return looked like a fresh
/// flip.
/// A device coming back while On is held neutral this long whatever it sends (D18: the ACE-Torq reports full rudder for
/// half a second as it powers up).
const SETTLE: Duration = Duration::from_secs(1);
/// How often a needed device that dropped out is tried again, straight from its instance ID.
const RETRY_EVERY: Duration = Duration::from_secs(1);
/// How often open devices are checked for a new layout under the same handle (D12).
const LAYOUT_EVERY: Duration = Duration::from_secs(3);
/// How often the status goes into the session log.
const LOG_STATUS_EVERY: Duration = Duration::from_secs(60);
/// A vJoy device nothing was written to for this long gets one value written again, so a program that starts
/// reading vJoy later sees the real values (V4, `VJoyOutput::keep_alive`).
const KEEP_ALIVE: Duration = Duration::from_millis(200);
/// How often the live output window and the live views get what's new while they show (~60 times a second);
/// nothing handed over when nothing shown changed.
const LIVE_EVERY: Duration = Duration::from_millis(16);
/// Waiting for device data, the loop still wakes this often: keep-alive, device watching, status line.
const WAKE_EVERY: Duration = Duration::from_millis(20);
/// A device must change this many times without signaling, within SILENT_WINDOW, before `run` falls back to
/// polling (D14): once is a fluke.
const SILENT_LIMIT: u32 = 5;
const SILENT_WINDOW: Duration = Duration::from_secs(10);
/// A needed device still not online this long after the first device listing is a red flag (opening and waking
/// up take well under a second; the listing itself can take seconds while a game loads).
const MISSING_AFTER: Duration = Duration::from_secs(3);
/// How often the main loop looks at the doctor's light check (whether to run it, whether it ended).
const DOCTOR_LOOK: Duration = Duration::from_millis(100);
/// And without any listing this long after the start (DirectInput stuck), said anyway.
const MISSING_ANYWAY: Duration = Duration::from_secs(20);

struct Live {
    device: Device,
    opened: Instant,
    /// Its first values arrived (or [`SETTLE`] of zeros passed): said once, for the session log (D10).
    reported: bool,
    /// Opened after the start's first look (a replug, a dropout, a reopen): held neutral for [`SETTLE`] whatever it
    /// sends (D18: the ACE-Torq reports full rudder for half a second as it powers up).
    returning: bool,
    ready: bool,
    /// What it read last time, to catch a device whose values change without it signaling (D14).
    last: Option<Snapshot>,
    /// Its axes' calibration (DESIGN.md "The doctor" point 9, step 4), every reading through it on its way in; built
    /// afresh when it opens, so its noise filters start afresh. Setup is Off only (H13): it never changes while On.
    calibrator: Calibrator,
}

/// The outputs while `run` runs: keys and mouse buttons up first, then vJoy back to rest (fields drop in order).
struct Held {
    keyboard: KeyboardOutput,
    output: VJoyOutput,
}

struct Engine {
    backend: Devices,
    /// The add-ons folder, read once a run before the profiles (or home's reading): its lists number game inputs.
    addons_found: crate::addons::Found,
    /// The device map's last snapshot seen (DESIGN.md "The device map"): a new one is matched again.
    map_seen: u64,
    /// The device map's first look was matched: a device opened after it is coming back or plugged in late (D18).
    first_look_done: bool,
    /// The device map's backdoor, to see it crash.
    scanner_restarts: Restarts,
    /// Fingerprints refreshed in the bindings file, off this thread (a reconnect never stalls the input).
    fingerprints: crate::bindings::FingerprintWriter,
    bindings: sidestick_core::bindings::Bindings,
    /// The bindings file this run reads (`--bindings` or the default): the add-ons read their picks there.
    bindings_path: std::path::PathBuf,
    /// The devices the profile uses.
    needed: BTreeSet<DeviceId>,
    online: BTreeMap<DeviceId, Live>,
    /// Needed devices that dropped out, as they were: tried again directly (D12).
    lost: BTreeMap<DeviceId, DeviceInfo>,
    /// The devices online at least once this session: one never online is "offline" on its card, not "gone".
    ever_online: BTreeSet<DeviceId>,
    /// When each device went offline, to say how long it was away (D15's grace period, tested against it).
    offline_since: BTreeMap<DeviceId, Instant>,
    /// Devices we already told the user about (to confirm, D3, or hidden by HidHide, D5), so we say it once.
    told: BTreeSet<DeviceId>,
    /// The inputs the profile uses, to tell about new ones a device comes back with.
    used: BTreeSet<InputRef>,
    /// The devices the active profile drives LEDs on (its members).
    led_members: BTreeSet<DeviceId>,
    profile_path: std::path::PathBuf,
    /// The active profile's name, shown in the status line when there are several.
    profile_name: Option<String>,
    /// The active modes (`Combat + Missile`), shown when the active profile has modes.
    modes_text: Option<String>,
    /// `--stats`: thinking time, update → vJoy and CPU on the status line.
    show_stats: bool,
    /// Notices for the console, the log and the sounds, sent at the end of each update.
    notifier: Notifier,
    /// "In game" at the last update (for notifications).
    in_game: bool,
    /// When `run` started, for the notices' times.
    started: Instant,
    /// The GUI, when `run` runs for it (`sidestick gui`): views and notices handed over, never waited for.
    gui: Option<EngineSide>,
    /// The vJoy devices taken, for the GUI.
    vjoy: Vec<u8>,
    /// The LED thread (DESIGN.md "LED control"), when there are LEDs to show.
    leds: Option<LedThread>,
    /// The devices' screens (DESIGN.md "The Screen action"). Dropped with the engine: every key its number.
    screens: crate::screens::Screens,
    /// The cockpit's brightness the LEDs were last told.
    bright: sidestick_core::brightness::Level,
    leds_restarts: Restarts,
    /// A profile drives LEDs: the LED thread runs even without a baseline (to start it again after a crash).
    profiles_use_leds: bool,
    /// The LED canvas's last cover handed to the LED thread (its number; 0: none yet).
    cover_seen: u64,
    /// The last edit of the device's own colors taken (its number): the ones before Switch on are in the bindings read.
    baseline_seen: u64,
    /// The app signals (DESIGN.md "The LED canvas", point 17): read at the start, then the GUI's edits (their number).
    signals: sidestick_core::signal::Signals,
    signals_seen: u64,
    /// "Inputs held" playing on the LEDs.
    signal_on: bool,
    /// Live health's spike watch (DESIGN.md "Live health, its first case"), per calibrated device: kept across its
    /// dropouts (the session's counts), reset when it comes back.
    spikes: BTreeMap<DeviceId, sidestick_core::health::SpikeWatch>,
    /// The spikes said in the session log, per device and axis (caught), and how many lines so far.
    spikes_said: BTreeMap<(DeviceId, sidestick_core::input::Axis), u32>,
    spikes_total: BTreeMap<DeviceId, u32>,
    spike_lines: u32,
    /// Axes whose issue has a switch in `health.toml` (ignored or treated): the doctor proposes nothing for them (point 3).
    spikes_switched: BTreeSet<(DeviceId, sidestick_core::input::Axis)>,
    /// Axes the doctor proposed this session: said once each.
    spikes_proposed: BTreeSet<(DeviceId, sidestick_core::input::Axis)>,
}

/// The longest the GUI shows "Switching on…" while devices wake up (the D10 wait is 1 s).
const GUI_ON_AFTER: Duration = Duration::from_secs(3);

/// How soon a second crash of the same helper thread stops `run`.
const RESTART_WINDOW: Duration = Duration::from_secs(60);

/// A helper thread that holds no state and touches no output (the device scanner, the foreground watcher):
/// restarted once after a crash; a second crash within [`RESTART_WINDOW`] stops `run` (never go on half-working). Any
/// end while `run` still runs is a crash, a panic or not (DirectInput refusing to start).
#[derive(Debug)]
pub(crate) struct Restarts {
    /// Which helper: its cause when it stops `run`, and its name in the CLI's English.
    helper: Helper,
    last_crash: Option<Instant>,
}

impl Restarts {
    pub(crate) fn new(helper: Helper) -> Self {
        Self {
            helper,
            last_crash: None,
        }
    }

    /// After a crash (`why`: "crashed", or how it ended without a panic): Ok to restart the thread (said in its
    /// crash file, if it wrote one), Err to stop `run`.
    pub(crate) fn crashed(&mut self, why: &str) -> Result<(), Stopped> {
        self.crashed_at(why, Instant::now())
    }

    fn crashed_at(&mut self, why: &str, now: Instant) -> Result<(), Stopped> {
        if self
            .last_crash
            .is_some_and(|t| now.duration_since(t) < RESTART_WINDOW)
        {
            return Err(Stopped {
                cause: StopCause::HelperTwice(self.helper),
                detail: format!(
                    "{} {why} twice within {} s: stopped, to be safe",
                    crate::notify::helper_name(self.helper),
                    RESTART_WINDOW.as_secs()
                ),
            });
        }
        self.last_crash = Some(now);
        crash::mark_restarted();
        Ok(())
    }
}

/// Why `run` stopped by itself: the typed cause (the GUI words it, the session log keeps its token for the next
/// start), and what the engine knew, in the CLI's English (the console, the log, a report).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Stopped {
    pub(crate) cause: StopCause,
    pub(crate) detail: String,
}

impl Stopped {
    fn vjoy_write(e: impl std::fmt::Display) -> Self {
        Self {
            cause: StopCause::VJoyWrite,
            detail: format!("writing to vJoy failed: {e}"),
        }
    }
}

/// The profiles `run` uses, and which one is active.
struct ProfileSet {
    profiles: Vec<Loaded>,
    active: usize,
    /// When to switch, from what's in front. None: one profile, no switching.
    switcher: Option<Switcher>,
}

impl ProfileSet {
    fn active(&self) -> &Loaded {
        &self.profiles[self.active]
    }
}

/// `run <file>`: that profile only. `run`: every profile in the profiles folder, switching between them by the
/// game in front (DESIGN.md "Switching, as built"), starting with the one used last.
fn load_set(
    profile_path: Option<&Path>,
    seeds: &[sidestick_core::game::GameInputs],
) -> Result<ProfileSet, String> {
    if let Some(path) = profile_path {
        return Ok(ProfileSet {
            profiles: vec![profiles::load_seeded(path, seeds)?],
            active: 0,
            switcher: None,
        });
    }
    let dir = profiles::profiles_dir();
    let (loaded, left_out) = profiles::load_folder_seeded(&dir, seeds);
    for p in left_out.lines() {
        say(&format!("Left out: {p}"));
    }
    if loaded.is_empty() {
        return Err(format!(
            "no profile in {}: put your profiles there (e.g. `sidestick passthrough -o {}`), or run one \
             with `sidestick run <file>`",
            dir.display(),
            dir.join("my-profile.toml").display()
        ));
    }
    let active = profiles::last_used(&loaded).unwrap_or(0);
    let patterns = loaded
        .iter()
        .map(|l| l.profile.executables.clone())
        .collect();
    Ok(ProfileSet {
        profiles: loaded,
        active,
        switcher: Some(Switcher::new(patterns, active)),
    })
}

/// `run`'s options (the command line's).
#[derive(Debug, Default)]
pub struct Options {
    /// Read the devices every N ms instead of waiting for their data.
    pub poll_ms: Option<u64>,
    /// Stop by itself after this many seconds.
    pub seconds: Option<f64>,
    /// For testing the crash file: crash on purpose after this many seconds.
    pub panic_after: Option<f64>,
    /// Thinking time, update → vJoy and CPU on the status line too (the session log always has them).
    pub stats: bool,
    /// The GUI the engine shows its state to (`sidestick gui`).
    pub gui: Option<EngineSide>,
    /// The add-ons folder as home read it (the window's Switch on): the engine numbers game inputs by the same lists
    /// (one numbering). None: read now (`run` in a terminal).
    pub addons: Option<crate::addons::Found>,
}

/// `run`, with its session log.
pub fn run(
    bindings_path: &Path,
    profile_path: Option<&Path>,
    options: &Options,
) -> Result<(), String> {
    session_log::start();
    // One engine per PC (EDGE_CASES E4): the window's or `run`'s, never both (every key would go out twice).
    let who = if options.gui.is_some() {
        one_engine::Who::Window
    } else {
        one_engine::Who::Terminal
    };
    let result = match one_engine::take(who) {
        Ok(_held) => guarded(|| session(bindings_path, profile_path, options)),
        // A second copy refused: its log says nothing of the session it met (the reader takes the one before).
        Err(e) => {
            session_log::quiet(&format!("run failed: {e}"));
            if options.gui.is_none() {
                session_log::ended(EndHow::SecondCopy);
            }
            return Err(e);
        }
    };
    if let Err(e) = &result {
        session_log::quiet(&format!("run failed: {e}"));
    }
    result
}

/// A panic in `session` outside its loop (the setup once vJoy is taken, after the loop): its crash file waits while
/// the unwinding lets the outputs go (`session` arms it once vJoy is open, its loop's own catch does the rest), then
/// it is written here.
fn guarded<T>(f: impl FnOnce() -> T) -> T {
    let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    crash::release_first(false);
    match ran {
        Ok(v) => v,
        Err(panic) => {
            crash::write_pending();
            std::panic::resume_unwind(panic)
        }
    }
}

fn session(
    bindings_path: &Path,
    profile_path: Option<&Path>,
    options: &Options,
) -> Result<(), String> {
    // How long switching on takes, up to the main loop.
    let begun = Instant::now();
    if let Some(crashed) = crash::unseen() {
        let how = if crashed.restarted {
            "Last session: a part of the app crashed and was restarted"
        } else {
            "Last session ended badly"
        };
        say(&format!(
            "{how}: what happened is in {}",
            crash::shown(&crashed.file)
        ));
    }
    let settings = load_settings()?;
    // Read again at each Switch on, as Hold inputs' keys: a change made by hand in the file counts from there.
    default_times::set(settings.times);
    // The add-ons folder, read once a run, before the profiles: each add-on's list numbers its game inputs, as home's
    // copies do (one numbering: the GUI's numbers are the engine's).
    // This PC's names of the user's ("Type a name") numbered after each add-on's own, as home's are.
    let mine = load(bindings_path).unwrap_or_default();
    let addons_found = options.addons.clone().unwrap_or_else(crate::addons::found);
    let seeds: Vec<sidestick_core::game::GameInputs> = (addons_found.addons.iter())
        .map(|a| crate::addons::seed(&a.file, &mine))
        .collect();
    let mut set = load_set(profile_path, &seeds)?;
    let several = set.profiles.len() > 1;

    let vjoy = VJoy::load().map_err(|e| e.to_string())?;
    let vjoy_devices = vjoy.devices();
    let mut targets = BTreeSet::new();
    for loaded in &set.profiles {
        let profile = &loaded.profile;
        targets.extend(vjoy_targets(profile));
        let prefix = if several {
            format!("{}: ", profile.name)
        } else {
            String::new()
        };
        for warning in profile
            .warnings()
            .into_iter()
            .chain(check_targets(profile, &vjoy_devices))
        {
            say(&format!("Warning: {prefix}{warning}"));
        }
    }
    // Every profile's vJoy devices are taken at once, so a switch is instant and can't fail.
    let targets: Vec<VJoyId> = targets.into_iter().collect();
    let output = VJoyOutput::open(vjoy, &targets).map_err(|e| match e {
        OutputError::Busy {
            id,
            owner: Some(pid),
        } => format!(
            "vJoy device {} is in use by {}: close it first (one program per vJoy device).",
            id.0,
            program(pid)
        ),
        e => e.to_string(),
    })?;
    // vJoy taken: from now a crash lets the outputs go before its crash file is written (the fail-safe's guarantee).
    crash::release_first(true);

    // Keys and mouse buttons (DESIGN.md "Keyboard and mouse, as built"): every key the profiles use, found on
    // this keyboard layout now, so a missing one stops the start, not the game.
    let combos: Vec<_> = set
        .profiles
        .iter()
        .flat_map(|l| l.profile.key_combos())
        .collect();
    let keyboard = KeyboardOutput::new(keyboard::resolve(&combos)?);

    let active = &set.active().profile;
    // The device map (the window made it at its start; `run` alone makes it here): no listing of our own.
    crate::device_map::start(bindings_path);
    let mut engine = Engine {
        backend: Devices::new().map_err(|e| e.to_string())?,
        addons_found,
        map_seen: 0,
        first_look_done: false,
        scanner_restarts: Restarts::new(Helper::DeviceListing),
        fingerprints: crate::bindings::FingerprintWriter::new(bindings_path),
        bindings: load(bindings_path)?,
        bindings_path: bindings_path.to_path_buf(),
        // Every profile's devices stay open, so a switch doesn't wait for any.
        needed: set
            .profiles
            .iter()
            .flat_map(|l| l.profile.devices())
            .collect(),
        online: BTreeMap::new(),
        lost: BTreeMap::new(),
        ever_online: BTreeSet::new(),
        offline_since: BTreeMap::new(),
        told: BTreeSet::new(),
        used: active.stacks.iter().map(|s| s.input).collect(),
        led_members: active.members(),
        profile_path: set.active().file.clone(),
        profile_name: several.then(|| active.name.clone()),
        modes_text: None,
        show_stats: options.stats,
        notifier: Notifier::new(&settings),
        in_game: false,
        gui: options.gui.clone(),
        vjoy: targets.iter().map(|v| v.0).collect(),
        started: Instant::now(),
        leds: None,
        screens: Default::default(),
        bright: crate::brightness::get(),
        leds_restarts: Restarts::new(Helper::Leds),
        profiles_use_leds: false,
        cover_seen: 0,
        baseline_seen: (options.gui.as_ref())
            .and_then(|g| g.led_baseline_after(u64::MAX))
            .map_or(0, |b| b.0),
        signals: Default::default(),
        signals_seen: (options.gui.as_ref())
            .and_then(|g| g.led_signals_after(u64::MAX))
            .map_or(0, |s| s.0),
        signal_on: false,
        spikes: BTreeMap::new(),
        spikes_said: BTreeMap::new(),
        spikes_total: BTreeMap::new(),
        spike_lines: 0,
        spikes_switched: BTreeSet::new(),
        spikes_proposed: BTreeSet::new(),
    };
    // Declared after the engine, so a crash unwinding from here lets keys go up and vJoy back to rest before the
    // engine (its LEDs, the notifier) ends.
    let mut held = Held { keyboard, output };
    // The devices' LED groups, in each profile that has no copy of its own (DESIGN.md "The LED canvas", 13), and where
    // the axes rest, by their calibration.
    for l in &mut set.profiles {
        sidestick_core::axis_rest::mount(&mut l.profile, &engine.bindings);
    }
    // "Ignore this device" (H14): left out completely, never opened or read, even when a profile names it.
    let left_out: Vec<DeviceId> = (engine.needed.iter().copied())
        .filter(|&id| engine.bindings.get(id).is_some_and(|b| b.not_used))
        .collect();
    for id in &left_out {
        engine.needed.remove(id);
        say(&format!(
            "Note: device {id} is marked \"not used with SideStick\": left out (never opened)."
        ));
    }
    for id in &engine.needed {
        if engine.bindings.get(*id).is_none() {
            say(&format!(
                "Warning: device {id} (in a profile) isn't bound on this PC (`sidestick bind`): it stays \
                 offline."
            ));
        }
    }

    // LEDs (DESIGN.md "LED control"): the baselines and what the profiles drive, on a thread of their own.
    for loaded in &set.profiles {
        let prefix = if several {
            format!("{}: ", loaded.profile.name)
        } else {
            String::new()
        };
        for warning in loaded.profile.led_warnings(&engine.bindings) {
            say(&format!("Warning: {prefix}{warning}"));
        }
    }
    // A session killed outright (the notifier with it) left LEDs in our colors: theirs back first (G1).
    let left = crate::led_thread::hand_back_leftovers();
    if left > 0 {
        say(&format!(
            "The last session didn't end cleanly: LEDs of {left} device(s) back to their own colors."
        ));
    }
    // The app signals (point 17): a file the user edited, else the default (a broken file: its default, said).
    let (signals, problems) = crate::presets::load_signals();
    for problem in problems {
        say(&format!("Warning: {problem}"));
    }
    engine.signals = signals;
    engine.profiles_use_leds = set.profiles.iter().any(|l| !l.profile.leds().is_empty());
    crate::screens::set_buzz(&engine.bindings);
    engine.leds = LedThread::start(
        &engine.bindings,
        &engine.led_members,
        engine.profiles_use_leds,
    );

    catch_ctrl_c();
    // Windows sleeps in steps of ~16 ms by default; ask for 1 ms while we run.
    unsafe { timeBeginPeriod(1) };
    let vjoy_list: Vec<String> = targets.iter().map(|v| v.0.to_string()).collect();
    // Where outputs go: "vJoy 1, 2", or "no vJoy device" for a profile that only sends keys.
    let on = if vjoy_list.is_empty() {
        "no vJoy device".to_string()
    } else {
        format!("vJoy {}", vjoy_list.join(", "))
    };
    if set.switcher.is_some() {
        let names: Vec<String> = set
            .profiles
            .iter()
            .map(|l| format!("\"{}\"", l.profile.name))
            .collect();
        say(&format!(
            "Running on {on}, switching by the game in front between {}. Starting with \"{}\". \
             Ctrl+C to stop.",
            names.join(", "),
            set.active().profile.name
        ));
    } else {
        say(&format!(
            "Running \"{}\" on {on}. Ctrl+C to stop.",
            set.active().profile.name
        ));
    }
    say(&format!(
        "Switched on in {} ms (profiles, devices, vJoy, LEDs).",
        begun.elapsed().as_millis()
    ));
    // Back On after a stop by itself: dealt with.
    crate::session_log::resumed();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        engine.main_loop(
            &mut set,
            &mut held.output,
            &mut held.keyboard,
            options.poll_ms.map(Duration::from_millis),
            options.seconds.map(Duration::from_secs_f64),
            options.panic_after.map(Duration::from_secs_f64),
        )
    }));
    let result = match result {
        Ok(result) => result,
        // A crash: keys up, vJoy back to rest and the LEDs back first, then the crash file, then the rest unwinds
        // (the notifier told): nothing is held while the slower parts end.
        Err(panic) => {
            drop(held);
            unsafe { timeEndPeriod(1) };
            // The LEDs back to the devices' own (its thread hands them back as it ends), then the crash file.
            drop(engine.leds.take());
            crate::crash::write_pending();
            // The session's spike counts, last: after the fail-safe and the crash file, its own failure dropped, so it
            // never replaces the first panic.
            let _ =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| engine.spikes_ended()));
            std::panic::resume_unwind(panic);
        }
    };
    // Stopping by itself: nothing is remapped any more, a red flag. Its sound plays before the notifier is
    // told `bye` (when `engine` goes).
    if let Err(stopped) = &result {
        engine.notify(Notice::RunStopped {
            cause: stopped.cause,
            detail: stopped.detail.clone(),
        });
        engine.flush_notices(engine.in_game, engine.started.elapsed());
    }
    // The GUI's last words: the app stopping after too many window crashes (its sound before `bye` too).
    engine.said_by_gui();
    engine.flush_notices(engine.in_game, engine.started.elapsed());
    unsafe { timeEndPeriod(1) };
    drop(held);
    // The session's spike counts, at a clean Off and at a stop by itself (a `?` out of the loop, which skipped the
    // keys up and the axes' glide) alike: once vJoy and the keys are let go, never while they're held.
    engine.spikes_ended();
    // The LED thread hands the LEDs back to the devices' own colors as it ends (G1).
    let had_leds = engine.leds.take().is_some();
    crate::console::print("\n".to_string());
    say("Stopped: vJoy outputs back to neutral and released.");
    if had_leds {
        say("LEDs back to the devices' own colors.");
    }
    // A terminal's `run` ends its log here: a console window closing ends the process once it's cleaned up.
    if options.gui.is_none() {
        session_log::ended(EndHow::RunEnded);
    }
    // A console window closing waits for this (devices.rs).
    crate::devices::cleaned_up();
    result.map_err(|stopped| stopped.detail)
}

impl Engine {
    fn main_loop(
        &mut self,
        set: &mut ProfileSet,
        output: &mut VJoyOutput,
        keyboard: &mut KeyboardOutput,
        mut poll: Option<Duration>,
        stop_after: Option<Duration>,
        panic_after: Option<Duration>,
    ) -> Result<(), Stopped> {
        let start = Instant::now();
        let mut state = InputState::new();
        // The game telemetry's add-ons (IDEAS.md "Game readers: the shape", step 1): the folder's, started as the
        // loaded profiles use them (and the fake one with SIDESTICK_FAKE_GAME, in a dev build).
        // The folder read once a run: its refused folders for the doctor too (they don't start: no supervisor needed).
        let addons_found = self.addons_found.clone();
        let addons = crate::addons::Addons::start(start, &addons_found, &self.bindings_path);
        // Game commands with no add-on at all here: counted and said once (output to the game).
        let no_addon_sends = std::sync::Mutex::new(crate::addons::SendLog::default());
        // The game inputs the active profile reads: only those are fed (its games number each add-on's whole list).
        let mut game_reads = set.profiles[set.active].profile.game_reads();
        if let Some(addons) = &addons {
            addons.set_wanted(wanted_addons(set));
        }
        // One red flag per outage of a required add-on.
        let mut outages = sidestick_core::game::addon::Outages::default();
        // The doctor keeps what it says Off (IDEAS.md "The cost with an add-on, and the doctor kept for Off"): each
        // add-on's state as at Switch on (as admin, can't start), told to its light check as is; what happens while On
        // goes to the notifications (`told`), once each.
        let addons_off: Vec<(DeviceId, String, sidestick_core::game::addon::AddonState)> =
            (addons_found.addons.iter())
                .map(|a| {
                    let state = crate::addons::off_state(a, crate::addons::admin());
                    (a.device, a.file.game.clone(), state)
                })
                .collect();
        let mut told = sidestick_core::game::addon::Told::default();
        // The profile the add-ons' missing names were last worked out for: a switch tells them.
        let mut addons_active = set.active;
        for (device, _, state) in &addons_off {
            if *state == sidestick_core::game::addon::AddonState::Broken {
                told.already(*device, sidestick_core::setup::AddonProblem::CantStart);
            }
        }
        // The longest wait from a game's news to the step that read it, this minute.
        let mut game_lag = Duration::ZERO;
        // Keeps what conditions need between updates (release follows press, handover eases, hysteresis).
        let mut evaluator = Evaluator::default();
        // This PC's default times, followed as the settings change them.
        let mut times_seen = default_times::changes();
        evaluator.set_times(default_times::now(), &set.profiles[set.active].profile);
        // The game axes' rests, as their add-ons declare them (K11).
        if let Some(addons) = &addons {
            evaluator.set_game_rests(addons.declared_rests());
            evaluator.set_game_shared(addons.declared_shared());
        }
        // Hold inputs (DESIGN.md "Hold inputs"): every axis held while the GUI asks, between the readings and the
        // stacks.
        let mut hold = sidestick_core::hold::Hold::default();
        let mut last_retry = Instant::now();
        let mut last_layout = Instant::now();
        let mut last_status = Instant::now();
        let mut loops = 0u32;
        // The GUI says "On" once the devices have woken up (their first values, D10), so its cards don't flash
        // offline meanwhile; at most [`GUI_ON_AFTER`].
        let mut told_on = false;
        let mut last_loop = Instant::now();
        let mut longest = Duration::ZERO;
        // The longest gap of the whole run, startup (opening the devices) left out.
        let mut worst = Duration::ZERO;
        // For the session log: the status once a minute (the update rate over it, its longest gap, startup left
        // out like `worst`).
        let mut minute_start = Instant::now();
        // `axis` lines written in the last minute (output to the game, its axes), taken from the writers twice a second.
        let mut minute_axis_values: u64 = 0;
        let mut minute_loops = 0u64;
        let mut minute_longest = Duration::ZERO;
        // Thinking time, update → vJoy, CPU (stats.rs): for the minute line of the session log, and for the
        // status line with `--stats`.
        let mut minute_stats = stats::Period::new();
        // The watchers: the GPU's use, and the window's redraw delay counted afresh from now (what it drew while Off
        // isn't this session's).
        let gpu = crate::gpu_watch::GpuWatch::start();
        if let Some(gui) = &self.gui {
            let _ = gui.watch().take();
            if let Some(news) = gui.watch().news(true) {
                session_log::quiet(&format!("gui: {news}"));
            }
        }
        let mut screen_stats = stats::Period::new();
        // And for the GUI's numbers (footer, tray hover), sampled once a second.
        let mut gui_stats = stats::Period::new();
        let mut gui_numbers: Option<sidestick_gui::model::Numbers> = None;
        // Press to find while On: each device's last counted values, while the GUI asks.
        let mut find_watch: BTreeMap<DeviceId, crate::finder::Watch> = BTreeMap::new();
        // The live output window and the live views: their one tick, and whether each was handed over since it opened
        // (cleared when it closes).
        let mut last_live = Instant::now();
        let mut outputs_shown = false;
        // Each axis's step for them, from its measured noise (`sidestick_gui::handover`); the vJoy axes' at each mix.
        let mut steps = crate::checkup::steps(&self.bindings);
        let mut views_shown = false;
        // "Now active": the winners last mapped to their places.
        let mut winners = Winners::default();
        // Whether the window has the mix of the modes as they are (handed over again at a switch).
        let mut mix_shown = false;
        let mut last_numbers = Instant::now();
        // Whether the last wait ended on device data (always true when polling), and whether it was a full
        // WAKE_EVERY wait: a shorter one, asked for by the evaluator (a pulse, a long press, smoothing), races
        // with the devices' signals and says nothing about them (D14).
        let mut woke = true;
        let mut full_wait = false;
        let mut silent_counts: BTreeMap<DeviceId, u32> = BTreeMap::new();
        // Dev builds only: a fake spike every few seconds (SIDESTICK_FAKE_SPIKES), to test live health without a spiky device.
        let mut fake_spikes = crate::fake_spikes::FakeSpikes::from_env();
        let mut silent_since = Instant::now();
        // What's in front: for switching profiles (with several), for keys and mouse buttons, which a profile
        // linked to a game only sends while that game is in front, and for macros, which stop when it loses the
        // focus (Q11).
        // And for notifications: red flags' sounds are for when the game is in front.
        let follows_focus = set
            .profiles
            .iter()
            .any(|l| !l.profile.executables.is_empty());
        let mut watcher = (set.switcher.is_some() || follows_focus).then(Watcher::start);
        let mut watcher_restarts = Restarts::new(Helper::FocusWatcher);
        let mut front: Option<Program> = None;
        // The active profile's game, if it was in front at the last update.
        let mut game_in_front: Option<String> = None;
        // The doctor's light check while On, and when it was last looked at.
        let mut doctor_watch = crate::doctor::Watch::default();
        // The doctor's turn is the engine's until this ends: a light check of the controller's still running drops.
        let _doctor_turn = crate::doctor::EngineTurn::begin();
        // The game the doctor's admin check follows: the last one in front.
        let mut doctor_game: Option<(u32, String)> = None;
        let mut doctor_look = Instant::now();
        // The macros repeating at the last update, to say when one starts or stops (a repeat is a warning, Q6).
        let mut repeating: Vec<((usize, usize), RepeatStop)> = Vec::new();
        // After a switch: neutral values for the buttons and hats the old profile drove and the new one doesn't (its axes:
        // the evaluator eases them back to rest).
        let mut leftover = Outputs::default();
        // The step skip: the last step's inputs and outputs, and whether that step was fed held values and which
        // profile it ran.
        let mut gate = StepGate::default();
        let mut held_at_last = false;
        let mut active_at_last = set.active;
        let mut stepped_at = Duration::ZERO;
        // The evaluator's profile changes the axes' rest was last read at (none yet).
        let mut rests_seen = u64::MAX;
        // Whether the devices missing after the start were said (then only as the game comes to the front).
        let mut missing_said = false;
        // When the first device listing came in: "missing" counts from there, not from the start (seen once: all
        // four devices said missing at Switch on, then back after 11 s; a listing slowed down by the game loading).
        let mut listed: Option<Instant> = None;

        while !stopped() && stop_after.is_none_or(|s| start.elapsed() < s) {
            // Unwinding drops the outputs: vJoy back to neutral and released, keys up (DESIGN.md "Fail safe").
            if panic_after.is_some_and(|p| start.elapsed() >= p) {
                panic!("test crash (`run --panic-after`)");
            }
            // Update → vJoy is timed from here, when the wait ended on new data (always, when polling).
            let update_start = Instant::now();
            let had_data = woke;
            if let Some(watcher) = &mut watcher {
                for program in watcher.changes.try_iter() {
                    // Nothing in front (lock screen, UAC prompt): not the game. The switcher's grace keeps the
                    // profile through a short gap.
                    if let Some(switcher) = &mut set.switcher {
                        match &program {
                            Some(p) => {
                                switcher.foreground(p.path.as_deref(), &p.name, start.elapsed())
                            }
                            None => switcher.foreground(None, "", start.elapsed()),
                        }
                    }
                    front = program;
                    if let Some(p) = &front
                        && (p.fullscreen || is_linked(&set.profiles[set.active].profile, p))
                    {
                        gpu.set_game(p.pid);
                    }
                }
                // Crashed: nothing in front for this update (macros stop, keys go nowhere), restarted once.
                if watcher.crashed() {
                    watcher_restarts.crashed("crashed")?;
                    if let Some(switcher) = &mut set.switcher {
                        switcher.foreground(None, "", start.elapsed());
                    }
                    front = None;
                    *watcher = Watcher::start();
                    self.notify(Notice::HelperCrashed {
                        helper: Helper::FocusWatcher,
                        why: "crashed".into(),
                    });
                }
            }
            if let Some(switcher) = &mut set.switcher
                && let Some(next) = switcher.due(start.elapsed())
            {
                leftover = neutral_for(&set.profiles[set.active].profile);
                set.active = next;
                let loaded = &set.profiles[next];
                game_reads = loaded.profile.game_reads();
                evaluator.new_profile();
                mix_shown = false;
                winners.forget();
                // A profile switch lets go by itself (never forgotten, DESIGN.md "Hold inputs" (2)).
                hold.let_go(start.elapsed(), default_times::of(TimeOf::Handover));
                if let Some(gui) = &self.gui {
                    gui.let_go();
                }
                self.used = loaded.profile.stacks.iter().map(|s| s.input).collect();
                self.led_members = loaded.profile.members();
                if let Some(leds) = &mut self.leds {
                    leds.set_members(&self.bindings, &self.led_members);
                }
                // A signal playing follows the profile: its devices only.
                if self.signal_on {
                    self.show_signal();
                }
                self.profile_path = loaded.file.clone();
                self.profile_name = Some(loaded.profile.name.clone());
                profiles::remember(loaded);
                let exe = front.as_ref().map(short_path).unwrap_or_default();
                self.notify(Notice::ProfileSwitched {
                    profile: loaded.profile.name.clone(),
                    exe,
                });
            }
            // Live editing (On): an edited profile from the GUI, taken between two updates. What's on stays on
            // (`edit_profile`); refused if it drives a vJoy device not taken at the start (a write to it would stop
            // `run`).
            // One per profile: the Games dialog moving a game edits two.
            // "Start it again" from the doctor or the card.
            if let (Some(gui), Some(addons)) = (&self.gui, &addons) {
                for device in gui.take_start_again() {
                    addons.start_again(device);
                    // The user acted: a pick that didn't work says so again.
                    told.forget(device);
                }
                // The "+ Add…" form's name, asked or forgotten: the supervisor writes it at its next look.
                for (device, def) in gui.take_tries() {
                    addons.try_name(device, def.as_ref());
                }
                for (device, name, to) in gui.take_own_tries() {
                    addons.try_own(device, &name, to);
                }
            }
            let edits = (self.gui.as_ref()).map_or_else(Vec::new, EngineSide::take_edits);
            for edit in edits {
                let Some(i) = set.profiles.iter().position(|l| l.file == edit.file) else {
                    continue;
                };
                let missing: Vec<u8> = vjoy_targets(&edit.profile)
                    .into_iter()
                    .filter(|t| !output.devices().any(|d| d.id == *t))
                    .map(|t| t.0)
                    .collect();
                // Keys it brings are found on this layout first (else they'd be dropped silently).
                let keys = keyboard.learn(edit.profile.key_combos().iter());
                if let Err(e) = keys {
                    self.notify(Notice::EditRefused { why: e });
                } else if missing.is_empty() {
                    let old = std::mem::replace(&mut set.profiles[i].profile, edit.profile.clone());
                    // Its links too (the Games dialog, Ctrl+Z): the next program in front is matched with them.
                    if let Some(switcher) = &mut set.switcher {
                        switcher.set_patterns(i, edit.profile.executables.clone());
                    }
                    if i == set.active {
                        let new = &set.profiles[i].profile;
                        // What the old one drove and the new one doesn't goes back to neutral.
                        leftover = neutral_for(&old);
                        evaluator.edit_profile(&old, new);
                        game_reads = new.game_reads();
                        mix_shown = false;
                        winners.forget();
                        self.used = new.stacks.iter().map(|s| s.input).collect();
                        let members = new.members();
                        let moved = members != self.led_members;
                        self.led_members = members;
                        if let Some(leds) = &mut self.leds {
                            leds.set_members(&self.bindings, &self.led_members);
                        }
                        // A signal playing follows the profile: its devices only. Only when they
                        // changed: planned again, its blink would start over at every edit.
                        if self.signal_on && moved {
                            self.show_signal();
                        }
                        self.profile_name = Some(new.name.clone());
                    }
                    session_log::quiet(&format!("live edit: \"{}\"", edit.profile.name));
                    if let Some(addons) = &addons {
                        addons.set_wanted(wanted_addons(set));
                    }
                    // Its warnings as they are now: a load warning fixed by an edit said so (else "Missiles
                    // is never active", logged at the start, stays the last word after a switch to it is added).
                    let now = &set.profiles[i].profile;
                    for line in warning_changes(&old.warnings(), &now.warnings()) {
                        session_log::quiet(&line);
                    }
                } else {
                    self.notify(Notice::LiveEditRefused { vjoy: missing });
                }
            }
            let profile = &set.profiles[set.active].profile;
            // Said each time, so a test shows what we take to be in front. The game lost the focus: every macro
            // stops and lets go, a repeat included (Q11).
            let in_game = front
                .as_ref()
                .filter(|f| is_linked(profile, f))
                .map(|f| f.name.clone());
            if in_game != game_in_front {
                match (&game_in_front, &in_game) {
                    (_, Some(game)) => self.notify(Notice::GameInFront { game: game.clone() }),
                    (Some(game), None) => {
                        let macros_stopped = evaluator.stop_macros();
                        self.notify(Notice::GameLostFocus {
                            game: game.clone(),
                            macros_stopped,
                        });
                    }
                    (None, None) => {}
                }
                game_in_front = in_game;
            }
            // While the game is away, a press starts no macro (Q11).
            evaluator.set_away(!profile.executables.is_empty() && game_in_front.is_none());
            // "In game" for notifications (N1, P4): the profile's game in front, or a profile linked to none.
            let in_game = profile.executables.is_empty() || game_in_front.is_some();
            // A needed device not online: said once a while after the start, and again each time the game
            // comes to the front (the start is usually before the game: its sound would be missed).
            let entered = in_game && !self.in_game;
            self.in_game = in_game;
            let missing_due = listed.is_some_and(|t| t.elapsed() >= MISSING_AFTER)
                || start.elapsed() >= MISSING_ANYWAY;
            // The doctor says it (its light check, below); said again here as the game comes to the front.
            if missing_said && entered {
                for notice in crate::doctor::still_offline() {
                    // Not one waiting for the user to confirm which it is: DeviceToConfirm said it.
                    if let Notice::Setup {
                        problem: Problem::DeviceOffline { device, .. },
                        ..
                    } = &notice
                        && (self.told.contains(device) || self.online.contains_key(device))
                    {
                        continue;
                    }
                    self.notify(notice);
                }
            }
            if missing_due && !missing_said {
                let missing: Vec<DeviceId> = self
                    .needed
                    .iter()
                    .filter(|id| !self.online.contains_key(id))
                    .copied()
                    .collect();
                if !missing.is_empty() {
                    // For the next false alarm, if any: how long the first listing took.
                    session_log::quiet(&format!(
                        "missing: said {:.1} s after the start, the first device listing at {}",
                        start.elapsed().as_secs_f64(),
                        listed.map_or("none yet".to_string(), |t| format!(
                            "{:.1} s",
                            t.duration_since(self.started).as_secs_f64()
                        ))
                    ));
                }
                for device in missing {
                    // Away since the start: its arrival is "back", the good news after this red flag.
                    self.offline_since.entry(device).or_insert(self.started);
                }
                missing_said = true;
            }
            state.clear();
            let mut dropped = Vec::new();
            let mut silent = Vec::new();
            let mut woke_up: Vec<(DeviceId, Duration)> = Vec::new();
            // Press to find while On (App states, part 5): only while the GUI asks, from these readings.
            let finding = self.gui.as_ref().filter(|g| g.finding());
            if finding.is_none() {
                find_watch.clear();
            }
            let mut find_time = Duration::ZERO;
            let read_at = start.elapsed();
            let fake = fake_spikes.as_mut().is_some_and(|f| f.due(read_at));
            for (&id, live) in &mut self.online {
                match live.device.poll() {
                    Ok(mut snapshot) => {
                        if fake
                            && let Some(f) = &fake_spikes
                            && self.spikes.contains_key(&id)
                        {
                            f.lay(&mut snapshot.axes);
                        }
                        let changed = live.last.as_ref() != Some(&snapshot);
                        // A new report for live health's watch (and its filter), once it counts (D10, D18).
                        let new_report = changed && live.ready;
                        if let Some(gui) = finding
                            && live.ready
                        {
                            let t = Instant::now();
                            find_touches(&mut find_watch, gui, id, &snapshot, changed);
                            find_time += t.elapsed();
                        }
                        if changed {
                            // New values after a wait that no device ended: unless this device did signal
                            // just now, it doesn't signal at all (D14).
                            if poll.is_none()
                                && !woke
                                && full_wait
                                && live.last.is_some()
                                && !live.device.signaled()
                            {
                                silent.push(id);
                            }
                            live.last = Some(snapshot.clone());
                        }
                        let waited = live.opened.elapsed();
                        if !live.reported && (!blank(&snapshot) || waited >= SETTLE) {
                            live.reported = true;
                            // How long devices take to wake up, for the session log (D10).
                            woke_up.push((id, waited));
                        }
                        // At the start, from its first values (D10); coming back, after SETTLE whatever it sends (D18).
                        if !live.ready {
                            live.ready = live.reported && (!live.returning || waited >= SETTLE);
                        }
                        // Live health's watch, before this device's axes go into `state`: its new report, then the
                        // deadline, so a held jump the device then holds passes in this wake (it waited for the next
                        // wake, up to WAKE_EVERY later).
                        if let Some(watch) = self.spikes.get_mut(&id) {
                            watch.at_wake(read_at, new_report.then_some(&snapshot.axes[..]));
                        }
                        if live.ready {
                            for (control, value) in snapshot.values() {
                                let value = match (control, value) {
                                    (Control::Axis(a), InputValue::Axis(v)) => {
                                        let v = self.spikes.get(&id).map_or(v, |w| w.pass(a, v));
                                        InputValue::Axis(live.calibrator.apply(a, v))
                                    }
                                    _ => value,
                                };
                                state.insert(
                                    InputRef {
                                        device: id,
                                        control,
                                    },
                                    value,
                                );
                            }
                            // A knob's clicks, for the axes moved by steps.
                            for (control, value) in snapshot.counts() {
                                let input = InputRef {
                                    device: id,
                                    control,
                                };
                                state.insert(input, value);
                            }
                        }
                    }
                    Err(_) => dropped.push(id),
                }
            }
            // A net for the watches whose device wasn't read this wake (a reopen that failed keeps its watch as it
            // was): a held jump past its deadline would otherwise ask for a wake at once, every wake.
            for watch in self.spikes.values_mut() {
                watch.at_wake(read_at, None);
            }
            // Its cost while on, in `run --stats` and the session log.
            if finding.is_some() {
                minute_stats.finding.add(find_time);
                screen_stats.finding.add(find_time);
            }
            self.say_spikes();
            for (device, waited) in woke_up {
                let only_zeros = waited >= SETTLE;
                self.notify(Notice::DeviceReady {
                    device,
                    waited: if only_zeros { SETTLE } else { waited },
                    only_zeros,
                });
            }
            // One silent change can be a fluke (seen once, as a game came to the front): only repeated ones mean the
            // device doesn't signal (D14).
            if silent_since.elapsed() >= SILENT_WINDOW {
                silent_counts.clear();
                silent_since = Instant::now();
            }
            for id in silent {
                *silent_counts.entry(id).or_insert(0) += 1;
            }
            let repeated: Vec<DeviceId> = silent_counts
                .iter()
                .filter(|&(_, &n)| n >= SILENT_LIMIT)
                .map(|(&id, _)| id)
                .collect();
            if poll.is_none() && !repeated.is_empty() {
                self.notify(Notice::PollingFallback { devices: repeated });
                poll = Some(Duration::from_millis(1));
            }
            for id in dropped {
                // Counted for the doctor's dropout notification, once Off (DESIGN.md "The doctor", point 3).
                let vid = self.bindings.get(id).map(|b| b.fingerprint.vid);
                crate::doctor::dropped(id, vid, Instant::now());
                // One quiet listing: a device without a serial may be back on another port (DESIGN.md "The device map", 3).
                crate::device_map::look_again();
                // Press to find forgets it: back with an axis moved meanwhile, it would light that input once.
                find_watch.remove(&id);
                if let Some(watch) = self.spikes.get_mut(&id) {
                    watch.reset();
                }
                if let Some(live) = self.online.remove(&id) {
                    self.lost.insert(id, live.device.info().clone());
                    self.offline_since.insert(id, Instant::now());
                }
                self.notify(Notice::DeviceOffline {
                    device: id,
                    grace: GRACE,
                });
            }

            // A default time changed in the settings: every action at its default follows from here.
            if default_times::changes() != times_seen {
                times_seen = default_times::changes();
                let profile = &set.profiles[set.active].profile;
                evaluator.set_times(default_times::now(), profile);
                if self.signal_on {
                    self.show_signal();
                }
            }
            let now = start.elapsed();
            if let Some(gui) = &self.gui {
                let wanted = gui.hold_wanted();
                if wanted && !hold.is_held() {
                    hold.hold(&state, now);
                } else if !wanted && hold.is_held() {
                    hold.let_go(now, default_times::of(TimeOf::Handover));
                }
            }
            // The app signals edited (point 17): the new lines, at once while one plays.
            if let Some(s) =
                (self.gui.as_ref()).and_then(|g| g.led_signals_after(self.signals_seen))
            {
                self.signals_seen = s.0;
                if let Some(new) = &s.1 {
                    self.signals.clone_from(new);
                    if self.signal_on {
                        self.show_signal();
                    }
                }
            }
            // "Inputs held" on the LEDs (point 17): told to the LED thread at a start and an end, nothing per update.
            if hold.is_held() != self.signal_on {
                self.signal_on = hold.is_held();
                self.show_signal();
            }
            let thinking_start = Instant::now();
            // The game's inputs the profile reads, beside the devices' (a game device: M15). Closed: gone at once, its
            // inputs fed again only after a new hello; silent: nothing fed, a dropout (D15).
            if let Some(addons) = &addons {
                for device in addons.take_closed() {
                    evaluator.game_closed(device);
                }
                addons.feed(profile, &game_reads, now, &mut state);
                if let Some(at) = addons.take_news_at() {
                    let lag = now.saturating_sub(at);
                    game_lag = game_lag.max(lag);
                    screen_stats.game.add(lag);
                }
                let mut flags = Vec::new();
                for (device, missing) in addons.take_connected(profile) {
                    let game = addons.game_name(device).unwrap_or_default();
                    // What the engine holds there told again (a game or its add-on started again: held commands).
                    addons.retell_held(device, now);
                    if missing.is_empty() {
                        session_log::quiet(&format!("game: {game} connected"));
                    } else {
                        session_log::quiet(&format!(
                            "game: {game} connected, without what the profile reads: {}",
                            missing.join(", ")
                        ));
                    }
                    // Names it doesn't have: told as it connects (point 8), once for the same names.
                    if let Some(what) = told.missing(&profile.name, device, missing) {
                        flags.push(Notice::AddonTrouble {
                            device,
                            game: game.to_string(),
                            what,
                            required: required_addon(profile, device),
                        });
                    }
                }
                // Its red flags (stopped, its server sending nothing), the end of an outage, and another version or
                // a start refused as it connects (told once each).
                addons.each_state(now, |device, file, st| {
                    use sidestick_core::game::addon::AddonState;
                    use sidestick_core::game::link::Quiet;
                    use sidestick_core::notice::AddonLostWhy;
                    // The active profile's add-ons only: one another profile uses is told once that one is active.
                    if uses_addon(profile, device)
                        && let Some(what) =
                            told.state(device, st, file.needs.as_ref().map(|n| n.name.as_str()))
                    {
                        flags.push(Notice::AddonTrouble {
                            device,
                            game: file.game.clone(),
                            what,
                            required: required_addon(profile, device),
                        });
                    }
                    let why = match st {
                        AddonState::Connected {
                            quiet: Some(Quiet::NoData),
                        } => AddonLostWhy::NoData,
                        AddonState::Connected { .. } => return outages.back(device, now),
                        AddonState::Stopped => AddonLostWhy::Stopped,
                        _ => return,
                    };
                    flags.extend(outages.lost(
                        device,
                        &file.game,
                        why,
                        required_addon(profile, device),
                    ));
                });
                for flag in flags {
                    self.notify(flag);
                }
            }
            // What the stacks get: the readings, or the held axes (nothing copied while nothing is held).
            let fed = hold.feed(&state, now);
            // The step skip (DESIGN.md, the calibration's "Applied first"): no step when nothing changed since the
            // last one (the gate checks the inputs, the evaluator's own deadlines and changes). Always a step while
            // Hold inputs feeds eased values or just stopped, after a profile switch, and once the last step is
            // WAKE_EVERY old (a net, at most 50 steps a second: the evaluator's deadlines are tested, this is in case;
            // by time, as a chattering device leaves no wait full).
            let held = matches!(fed, Cow::Owned(_));
            let may_skip = !held
                && !held_at_last
                && set.active == active_at_last
                && now.saturating_sub(stepped_at) < WAKE_EVERY;
            held_at_last = held;
            active_at_last = set.active;
            let mut held_inputs;
            let inputs = match fed {
                Cow::Owned(h) => {
                    held_inputs = h;
                    &mut held_inputs
                }
                Cow::Borrowed(_) => &mut state,
            };
            let stepped = gate.step(&mut evaluator, profile, inputs, now, may_skip);
            if stepped {
                stepped_at = now;
            }
            minute_stats.step(stepped);
            screen_stats.step(stepped);
            let (fed, out) = gate.parts().expect("the gate stepped at least once");
            // Where each axis rests, for Off and the fail-safe: read again after a switch or an edit only.
            if rests_seen != evaluator.profile_changes() {
                rests_seen = evaluator.profile_changes();
                output.set_rest(evaluator.axis_rests());
                // What can't play (a value with no number, a choice not offered): said here until the window shows it.
                for (stack, action, why) in profile.value_problems() {
                    session_log::quiet(&format!(
                        "game: \"{}\", stack {}, action {} sends nothing: {}",
                        profile.name,
                        stack + 1,
                        action + 1,
                        why.why()
                    ));
                }
                // And the names each connected add-on doesn't have, for its card (a switch, an edit); told on a switch
                // only (the game in front brings its profile after the add-on connected), once per profile.
                if let Some(addons) = &addons {
                    // What it sends, named to the add-ons before this step's sends below.
                    addons.name_commands(profile, evaluator.commands());
                    // The game axes' rests too, where the add-ons put them at Off (K11).
                    addons.route_axes(
                        evaluator.game_axes(),
                        evaluator.game_rests(),
                        &evaluator.game_axes_driven(),
                    );
                    let switched = addons_active != set.active;
                    addons_active = set.active;
                    for (device, missing) in addons.profile_changed(profile) {
                        if switched
                            && uses_addon(profile, device)
                            && let Some(what) = told.missing(&profile.name, device, missing)
                        {
                            self.notify(Notice::AddonTrouble {
                                device,
                                game: addons.game_name(device).unwrap_or_default().to_string(),
                                what,
                                required: required_addon(profile, device),
                            });
                        }
                    }
                }
            }
            let thinking = thinking_start.elapsed();
            minute_stats.thinking.add(thinking);
            screen_stats.thinking.add(thinking);
            // Only with the GUI: it takes them once a second (`run` alone never would).
            if self.gui.is_some() {
                gui_stats.thinking.add(thinking);
            }
            // A game gone (its add-on silent past the grace, or the game closed): said in the session log, and by
            // its red flag when a required add-on fell silent.
            for gone in evaluator.take_game_gone() {
                let name = (profile.games.iter().find(|g| g.device == gone.device))
                    .map_or_else(|| gone.device.to_string(), |g| g.signature.clone());
                session_log::quiet(&format!("game: {name} gone ({:?})", gone.why));
                if gone.why == sidestick_core::eval::GameGoneWhy::Silent
                    && let Some(addons) = &addons
                    && let Some(flag) = outages.lost(
                        gone.device,
                        addons.game_name(gone.device).unwrap_or(&name),
                        sidestick_core::notice::AddonLostWhy::Silent,
                        required_addon(profile, gone.device),
                    )
                {
                    self.notify(flag);
                }
            }
            // Offline past the grace period: gone, its state reset (D15). Red flags (notifications later).
            for gone in evaluator.take_gone() {
                self.notify(Notice::DeviceGone {
                    device: gone.device,
                    grace: GRACE,
                    optional: profile.is_optional(gone.device),
                });
                if let Some(mode) = gone.stuck_in {
                    self.notify(Notice::StuckInMode {
                        mode: profile.mode_name(mode).to_string(),
                        device: gone.device,
                    });
                }
            }
            // The macros standing at a wait on the game, the most at once (`run --stats`, the session log).
            let waiting = evaluator.waiting_macros(now);
            minute_stats.waiting = minute_stats.waiting.max(waiting);
            screen_stats.waiting = screen_stats.waiting.max(waiting);
            let now_repeating = evaluator.repeating_macros();
            if now_repeating != repeating {
                for &(at, stop) in now_repeating.iter().filter(|r| !repeating.contains(r)) {
                    let name = macro_name(profile, at);
                    let how = match stop {
                        RepeatStop::Toggle => RepeatHow::UntilPressedAgain,
                        RepeatStop::Held => RepeatHow::WhileHeld,
                        RepeatStop::Runs(n) => RepeatHow::Times(n),
                    };
                    self.notify(Notice::MacroRepeating {
                        name: name.clone(),
                        how,
                    });
                }
                for &(at, _) in repeating.iter().filter(|r| !now_repeating.contains(r)) {
                    let name = macro_name(profile, at);
                    self.notify(Notice::MacroStoppedRepeating { name });
                }
                repeating = now_repeating;
            }
            let modes_changed = evaluator.take_modes_changed();
            if modes_changed {
                if profile.modes.is_empty() && profile.game_states.is_empty() {
                    self.modes_text = None;
                } else {
                    let modes: Vec<String> = evaluator
                        .active_modes()
                        .iter()
                        .map(|&m| profile.mode_name(m).to_string())
                        .collect();
                    self.modes_text = Some(modes.join(" + "));
                    // The game state's config in charge: in the log, its place in the GUI comes with its tab.
                    let game_state =
                        (evaluator.game_state()).map(|m| profile.mode_name(m).to_string());
                    self.notify(Notice::ModesChanged { modes, game_state });
                }
            }
            // Into the step skip's kept outputs: a skipped update writes them again, harmless (an entry only fills what the
            // profile doesn't drive, the same at every update until the next switch, which steps).
            for (&k, &v) in &leftover.buttons {
                out.buttons.entry(k).or_insert(v);
            }
            for (&k, &v) in &leftover.hats {
                out.hats.entry(k).or_insert(v);
            }
            // A failure stops `run`: a red flag (`session`).
            output.write(out).map_err(Stopped::vjoy_write)?;
            if had_data {
                let update_to_vjoy = update_start.elapsed();
                minute_stats.update_to_vjoy.add(update_to_vjoy);
                screen_stats.update_to_vjoy.add(update_to_vjoy);
            }
            output.keep_alive(KEEP_ALIVE).map_err(Stopped::vjoy_write)?;
            // A vJoy device lost and taken again (vJoy restarted while On).
            for event in output.take_events() {
                session_log::note(&event.to_string());
            }
            // Keys and mouse: a profile linked to a game sends them only while it's in front (no typing into
            // another window by accident); a profile linked to nothing sends them anywhere.
            let in_front = front.as_ref().filter(|f| is_linked(profile, f));
            let allowed = profile.executables.is_empty() || in_front.is_some();
            keyboard.write(out, allowed);
            // Game axes (output to the game): their values into the add-ons' slots, the writers sending only a change.
            if stepped
                && !out.game_axes.is_empty()
                && let Some(addons) = &addons
            {
                addons.set_axes(&out.game_axes, &out.game_yields);
            }
            // Game commands (output to the game): a stepped update's only (a skipped one keeps outputs that hold none).
            if stepped && !out.game.is_empty() {
                match &addons {
                    Some(addons) => {
                        let (sent, dropped) = addons.send(&out.game, evaluator.commands(), now);
                        screen_stats.commands.0 += sent;
                        screen_stats.commands.1 += dropped;
                    }
                    // No add-on at all on this PC: dropped, said once per command (never silent).
                    None => {
                        for s in &out.game {
                            if let Some(c) = evaluator.commands().get(s.command as usize) {
                                no_addon_sends
                                    .lock()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                                    .note(c, Err(sidestick_core::game::command::Dropped::NoAddon));
                                screen_stats.commands.1 += 1;
                            }
                        }
                        crate::addons::SendLog::say(&no_addon_sends);
                    }
                }
            }
            // Held commands (holdable, "while held"): a level, a `start` or a `stop` at each change (a stepped update's only: a
            // skipped one holds the same).
            if stepped && let Some(addons) = &addons {
                let (sent, dropped) = addons.hold(
                    &out.game_held,
                    evaluator.commands(),
                    evaluator.profile_changes(),
                    now,
                );
                screen_stats.commands.0 += sent;
                screen_stats.commands.1 += dropped;
            }
            // The live output window (DESIGN.md "Live output display"): what vJoy holds and the keys held, ~60
            // times a second, only while it's open; its cost in `run --stats` and the session log.
            // Its mode layers and each card's driving devices: only at a mode switch and when it opens (a profile
            // switch or a live edit counts), never per update.
            // Also while the device view shows: its mode tree lights the active modes and follows them.
            let live_wanted = self
                .gui
                .as_ref()
                .is_some_and(|g| g.live_wanted() || g.views_wanted());
            if !live_wanted {
                mix_shown = false;
            } else if let Some(gui) = self.gui.as_ref()
                && (modes_changed || !mix_shown)
            {
                let mix = live_mix(profile, &evaluator, &self.bindings);
                steps.set_outputs(mix.places.iter().filter_map(|(out, (_, input))| match out {
                    sidestick_core::output::Output::VJoyAxis(v) => {
                        Some((v.device.0, v.axis, *input))
                    }
                    _ => None,
                }));
                gui.show_mix(mix);
                mix_shown = true;
            }
            // One tick for both, so the two hand-overs wake the GUI together: one frame draws both windows (the live
            // output is drawn inside the main window's). Each is handed over only when it shows a change
            // (`sidestick_gui::handover`: hands off, nothing to draw); the first after the window or the view opens
            // always is. The cost counted is the building and the compare, sent or not.
            let tick = live_wanted && last_live.elapsed() >= LIVE_EVERY;
            if tick {
                last_live = Instant::now();
            }
            if let Some(gui) = self.gui.as_ref() {
                if !gui.live_wanted() {
                    outputs_shown = false;
                } else if tick {
                    let t = Instant::now();
                    let now = live_output(profile, output, out, allowed);
                    if outputs_shown {
                        gui.offer_outputs(now, &steps);
                    } else {
                        gui.show_outputs(now);
                        outputs_shown = true;
                    }
                    minute_stats.live.add(t.elapsed());
                    screen_stats.live.add(t.elapsed());
                }
            }
            // The live views (DESIGN.md "GUI", point 8): the axes and the zones on, on the same tick while the device
            // view is in front (never on home); its cost in `run --stats` and the session log.
            if let Some(gui) = self.gui.as_ref() {
                if gui.views_wanted() {
                    if tick {
                        let t = Instant::now();
                        let mut now = live_inputs(profile, fed, &evaluator, &mut winners);
                        if let Some(addons) = &addons {
                            now.games = addons.live(start.elapsed());
                        }
                        if views_shown {
                            gui.offer_inputs(now, &steps);
                        } else {
                            gui.show_inputs(now);
                            views_shown = true;
                        }
                        minute_stats.views.add(t.elapsed());
                        screen_stats.views.add(t.elapsed());
                    }
                } else if views_shown {
                    gui.show_inputs(sidestick_gui::model::LiveInputs::default());
                    views_shown = false;
                }
            }
            // The LED canvas's cover (a blink, Find my LEDs; G10): over the engine's colors, on the one LED writer.
            // A pointer load per update; a thread started for it when the profile drives no LED.
            if let Some(c) = self
                .gui
                .as_ref()
                .and_then(|g| g.led_cover_after(self.cover_seen))
            {
                self.cover_seen = c.0;
                if self.leds.is_none() && !c.1.leds.is_empty() {
                    self.leds = LedThread::start_bare(&self.bindings);
                }
                if let Some(leds) = &self.leds {
                    leds.cover(c.1.leds.clone());
                }
            }
            // the device's own colors edited: the new baseline at once, a thread started for it if none runs.
            if let Some(b) =
                (self.gui.as_ref()).and_then(|g| g.led_baseline_after(self.baseline_seen))
            {
                self.baseline_seen = b.0;
                if let Some(new) = &b.1 {
                    for mine in &mut self.bindings.devices {
                        if let Some(n) = new.get(mine.id) {
                            mine.leds.clone_from(&n.leds);
                            mine.led_groups.clone_from(&n.led_groups);
                            mine.group_colors.clone_from(&n.group_colors);
                            mine.led_layout.clone_from(&n.led_layout);
                            mine.no_leds = n.no_leds;
                        }
                    }
                    let baseline = LedThread::baseline(&self.bindings, Some(&self.led_members));
                    match &self.leds {
                        Some(leds) => leds.set_baseline(baseline),
                        None if !baseline.is_empty() => {
                            self.leds = LedThread::start(
                                &self.bindings,
                                &self.led_members,
                                self.profiles_use_leds,
                            );
                        }
                        None => {}
                    }
                }
            }
            // The cockpit's brightness (DESIGN.md "Brightness"): the steps its actions ask for, once (a skipped step keeps its
            // outputs, never one with steps in it). The LEDs told when it moved, by them or the title bar's slider.
            if stepped && out.brightness != 0 {
                crate::brightness::step(out.brightness);
            }
            let level = crate::brightness::get();
            if std::mem::replace(&mut self.bright, level) != level
                && let Some(leds) = &self.leds
            {
                leds.brightness_moved();
            }
            self.screens.show(&out.screens, &self.led_members);
            // LEDs: handed over, never waited for (only a change is sent).
            if let Some(leds) = &mut self.leds {
                leds.show(&out.leds, &out.led_since, &out.led_under, start);
            }
            let news: Vec<FromLeds> = self
                .leds
                .as_ref()
                .map(|l| l.news().collect())
                .unwrap_or_default();
            for news in news {
                match news {
                    FromLeds::Wrote(took) => {
                        minute_stats.led_writes.add(took);
                        screen_stats.led_writes.add(took);
                    }
                    FromLeds::Touched(path) => self.notifier.leds_touched(path),
                    FromLeds::Unreachable(device, why) => {
                        self.notify(Notice::LedsUnreachable { device, why });
                    }
                }
            }
            // Its LEDs are handed back already; a new one sends the baseline and the current outputs again
            // (at the next update), so it holds nothing to lose. Restarted once, like the scanner.
            if let Some(why) = self.leds.as_mut().and_then(LedThread::ended)
                && !stopped()
            {
                self.leds = None;
                self.leds_restarts.crashed(&why)?;
                self.leds =
                    LedThread::start(&self.bindings, &self.led_members, self.profiles_use_leds);
                // The cover again too (the new thread starts without it).
                self.cover_seen = 0;
                // And a signal playing.
                if self.signal_on {
                    self.show_signal();
                }
                self.notify(Notice::HelperCrashed {
                    helper: Helper::Leds,
                    why,
                });
            }
            // The doctor's light check (DESIGN.md "The doctor", point 9): once the devices had their time at the start,
            // then whenever what it reads changed and settled (who's online, the device map, the profile, the game in
            // front), on a thread of its own. Looked at every 100 ms, never waited for. It says what the engine said
            // itself before: a device missing, hidden by HidHide, the LED software, the game or the app as admin (K1).
            if missing_due && doctor_look.elapsed() >= DOCTOR_LOOK {
                doctor_look = Instant::now();
                // The game last in front, kept while it's away: its admin check follows the game, not the focus
                // (an alt-tab said "fixed", coming back "found"). The probe drops it once the game no longer runs.
                if let Some(g) = in_front {
                    doctor_game = Some((g.pid, g.name.clone()));
                }
                let game = doctor_game.clone().filter(|_| uses_keyboard(profile));
                let mut online: BTreeSet<DeviceId> = self.online.keys().copied().collect();
                // A device that dropped while On is the engine's to tell (offline, gone, back), not the doctor's; one
                // waiting for the user to confirm which it is too (DeviceToConfirm said it).
                online.extend(self.lost.keys().copied());
                online.extend(self.told.iter().copied());
                // The add-ons as at Switch on: the doctor keeps what it says Off; what happens On is notified.
                let addon_facts = crate::addons::doctor_facts(
                    Some(profile),
                    (addons_off.iter()).map(|(d, g, s)| (*d, g.clone(), *s, Vec::new(), None)),
                    &addons_found.refused,
                );
                let map = crate::device_map::current();
                let key = crate::doctor::Key {
                    map: map.generation,
                    profile: Some(profile.name.clone()),
                    needed: crate::doctor::needed(profile),
                    online: online.iter().copied().collect(),
                    // While On a device taken is one that went: the engine says it.
                    held: Vec::new(),
                    // Any program in front, not only a game: a tool started (the LED software) is seen as it comes up.
                    front: front.as_ref().map(|f| f.pid),
                    vjoy_changing: false,
                    bindings: crate::doctor::bindings_unread(),
                    // While On the engine says a device away itself (offline, then gone).
                    recent: Vec::new(),
                    need_setup: crate::doctor::need_setup(&self.bindings, &online),
                    // The bindings don't change while On (naming twins is Off only, D19).
                    bound: Vec::new(),
                    addons: addon_facts.clone(),
                };
                let bindings = &self.bindings;
                let said = doctor_watch.look(key, || {
                    let mut ask = crate::doctor::Ask::new(Some(profile), bindings, &map, online);
                    ask.game = game;
                    ask.told.addons = addon_facts;
                    ask
                });
                for notice in said {
                    // A device back is the engine's own news (DeviceOnline, "back"): not the doctor's "fixed" too.
                    if let Notice::Setup {
                        problem: Problem::DeviceOffline { .. },
                        change: Change::Fixed,
                        ..
                    } = &notice
                    {
                        continue;
                    }
                    self.notify(notice);
                }
            }

            // A new snapshot of the device map (a device plugged in late, at a new address): matched again. No listing.
            let map = crate::device_map::current();
            if map.generation != self.map_seen {
                self.map_seen = map.generation;
                self.connect(&map.listed);
                self.first_look_done = true;
                listed.get_or_insert_with(Instant::now);
            }
            let mut stop = None;
            if let Some(why) = crate::device_map::ensure_backdoor(|why| {
                let again = self.scanner_restarts.crashed(why);
                let restart = again.is_ok();
                stop = again.err();
                restart
            }) {
                if let Some(stop) = stop {
                    // Every place keeps the map, the reason beside it.
                    crate::device_map::gave_up(&stop.detail);
                    return Err(stop);
                }
                self.notify(Notice::HelperCrashed {
                    helper: Helper::DeviceListing,
                    why,
                });
            }
            if last_retry.elapsed() >= RETRY_EVERY {
                last_retry = Instant::now();
                self.retry_lost();
            }
            if last_layout.elapsed() >= LAYOUT_EVERY {
                last_layout = Instant::now();
                self.reopen_changed();
            }
            self.said_by_gui();
            self.flush_notices(in_game, start.elapsed());

            loops += 1;
            let gap = last_loop.elapsed();
            longest = longest.max(gap);
            if start.elapsed() > Duration::from_secs(2) {
                worst = worst.max(gap);
                minute_longest = minute_longest.max(gap);
            }
            last_loop = Instant::now();
            if last_status.elapsed() >= Duration::from_millis(500) {
                if let Some(addons) = &addons {
                    let n = addons.take_axis_sends();
                    screen_stats.axis_values += n;
                    minute_axis_values += n;
                }
                let rate = f64::from(loops) / last_status.elapsed().as_secs_f64();
                // With `--stats`, a short form: the line must fit the window, or `\r` can't redraw it.
                let line = if self.show_stats {
                    format!(
                        "{} | {}",
                        self.status_text_short(rate, longest),
                        screen_stats.take_short_text()
                    )
                } else {
                    self.status_text(rate, longest)
                };
                self.status(&line);
                // How the window draws and its GPU priority, as it follows the focus.
                if let Some(change) = self.gui.as_ref().and_then(|g| g.watch().news(false)) {
                    session_log::quiet(&format!("gui: {change}"));
                }
                // Once a second, off the hot path (the status line's own turn, twice a second).
                if self.gui.is_some() && last_numbers.elapsed() >= Duration::from_secs(1) {
                    let (thinking_ms, cpu) = gui_stats.take_numbers();
                    gui_numbers = Some(sidestick_gui::model::Numbers {
                        thinking_ms,
                        cpu,
                        memory_mb: stats::memory_mb(),
                    });
                    last_numbers = Instant::now();
                }
                let addon_lines = (addons.as_ref())
                    .map(|a| a.lines(start.elapsed()))
                    .unwrap_or_default();
                self.publish(set, rate, gui_numbers, addon_lines);
                // The frame trace (SIDESTICK_FRAME_TRACE, the starving's tests): its lines since the last look.
                if let Some(gui) = &self.gui {
                    for line in gui.watch().trace.take() {
                        session_log::quiet(&format!("gui: {line}"));
                    }
                }
                if !told_on
                    && let Some(gui) = &self.gui
                    && (start.elapsed() >= GUI_ON_AFTER
                        || (!self.online.is_empty() && self.online.values().all(|l| l.ready)))
                {
                    gui.set_state(EngineState::On, None);
                    told_on = true;
                }
                minute_loops += u64::from(loops);
                if minute_start.elapsed() >= LOG_STATUS_EVERY {
                    let rate = minute_loops as f64 / minute_start.elapsed().as_secs_f64();
                    session_log::quiet(&format!(
                        "status (last minute): {}, {}",
                        self.status_text(rate, minute_longest),
                        minute_stats.take_text()
                    ));
                    // The window and the GPU, on a line of their own (only what was measured).
                    let window = (self.gui.as_ref())
                        .and_then(|g| g.watch().take())
                        .map(|r| format!("window {}", r.text()));
                    let watched: Vec<String> = window.into_iter().chain(gpu.take_text()).collect();
                    if !watched.is_empty() {
                        session_log::quiet(&format!("watch (last minute): {}", watched.join(", ")));
                    }
                    if let Some((read, drawn)) = sidestick_input::loupedeck::hub::take_counts() {
                        session_log::quiet(&format!(
                            "loupedeck (last minute): {read} messages read, {drawn} pictures drawn"
                        ));
                    }
                    if let Some(addons) = &addons {
                        let (lines, refused) = addons.take_counts();
                        let (sent, dropped) = addons.take_sends();
                        let axis_lines = std::mem::take(&mut minute_axis_values);
                        let secs = minute_start.elapsed().as_secs_f64();
                        session_log::quiet(&format!(
                            "game (last minute): {:.0} lines/s, {refused} refused, news to step {:.1} ms at worst, {sent} commands sent, {dropped} dropped, {axis_lines} axis values sent",
                            lines as f64 / secs,
                            game_lag.as_secs_f64() * 1000.0
                        ));
                        game_lag = Duration::ZERO;
                    }
                    minute_start = Instant::now();
                    minute_loops = 0;
                    minute_longest = Duration::ZERO;
                }
                loops = 0;
                longest = Duration::ZERO;
                last_status = Instant::now();
            }
            match poll {
                // Answering the thread's messages meanwhile (DirectInput's hidden window lives here).
                Some(interval) => sidestick_input::directinput::sleep_pumping(interval),
                // Until a device sends data; at the latest after WAKE_EVERY, for the keep-alive and the rest,
                // or sooner when the evaluator asks (a pulse, a long press, smoothing).
                None => {
                    let now = start.elapsed();
                    let wait = (evaluator.next_change(now).into_iter())
                        .chain(hold.next_change(now))
                        .chain(self.spikes.values().filter_map(|w| w.deadline()))
                        .min()
                        .map_or(WAKE_EVERY, |at| at.saturating_sub(now).min(WAKE_EVERY));
                    // The game's news wakes the wait too, but says nothing of the devices (D14): not `woke`.
                    let wake = addons.as_ref().map(|a| a.wake());
                    let ended = wait_any(self.online.values().map(|l| &l.device), wake, wait);
                    woke = ended == Woke::Device;
                    // A wait the game ended early wasn't full: no device's silence to judge (D14).
                    full_wait = wait >= WAKE_EVERY && ended == Woke::Timeout;
                }
            }
        }
        // A clean Off: keys up, then the axes glide to their rest; a crash skips this, its drop writes rest at once.
        keyboard.release_all();
        output.ease_to_rest(default_times::of(TimeOf::Handover));
        self.event(&format!(
            "\nLongest gap between two updates: {:.1} ms",
            worst.as_secs_f64() * 1000.0
        ));
        Ok(())
    }

    /// Matches the connected devices (from the scanner) against the bindings, and opens the needed ones not
    /// open yet.
    fn connect(&mut self, devices: &[DeviceInfo]) {
        let fingerprints: Vec<_> = devices.iter().map(DeviceInfo::fingerprint).collect();
        for (id, m) in match_devices(&self.bindings, &fingerprints) {
            if !self.needed.contains(&id) || self.online.contains_key(&id) {
                continue;
            }
            match m {
                Match::Bound(i) => {
                    if let Ok(device) = self.backend.open(&devices[i]) {
                        self.went_online(id, device);
                    }
                }
                Match::Ask(candidates) => {
                    if self.told.insert(id) {
                        let names: Vec<&str> = candidates
                            .iter()
                            .map(|&i| devices[i].name.as_str())
                            .collect();
                        self.notify(Notice::DeviceToConfirm {
                            device: id,
                            candidates: names.into_iter().map(String::from).collect(),
                        });
                    }
                }
                Match::Offline => {}
            }
        }
        // A needed device HidHide hides from us (D5): the doctor says it (its light check).
    }

    /// A device is open: refresh its fingerprint if it changed (D11), and start reading it.
    fn went_online(&mut self, id: DeviceId, device: Device) {
        // Dev builds: `-Fake twins` (two devices listed as twins) seen here too, or the engine would refresh them back.
        let mut info = device.info().clone();
        crate::fake_twins::apply(std::slice::from_mut(&mut info));
        let new = info.fingerprint();
        if let Some(old) = self.bindings.get(id).map(|b| b.fingerprint.clone())
            && old != new
        {
            // The same serial and vendor ID with a new product ID: still this device (DESIGN.md "Device identity").
            if old.pid != new.pid {
                self.notify(Notice::DeviceUsbIdChanged {
                    device: id,
                    old_pid: old.pid,
                    new_pid: new.pid,
                });
            }
            if old.on_another_port(&new) {
                self.notify(Notice::DeviceOtherPort { device: id });
            }
            if let Some(notice) = controls_changed(&device.info().name, &old, &new) {
                self.notify(Notice::DeviceLayoutChanged {
                    device: id,
                    what: notice,
                });
                self.tell_unused(id, &device);
            }
            self.bindings.rebind(id, new.clone());
            // Only this device's fingerprint, in the file as it is now: never the engine's whole copy.
            self.fingerprints.refresh(id, new);
        }
        self.online.insert(
            id,
            Live {
                device,
                opened: Instant::now(),
                reported: false,
                returning: self.first_look_done,
                ready: false,
                last: None,
                calibrator: (self.bindings.get(id))
                    .map(|b| Calibrator::new(&b.calibration))
                    .unwrap_or_default(),
            },
        );
        self.watch_spikes(id);
        self.ever_online.insert(id);
        self.lost.remove(&id);
        self.told.remove(&id);
        // Its LEDs get their state again (G4).
        if let Some(leds) = &self.leds {
            leds.device_back(id);
        }
        let away = self.offline_since.remove(&id).map(|t| t.elapsed());
        self.notify(Notice::DeviceOnline { device: id, away });
    }

    /// Live health's watch on a device just opened (DESIGN.md "Live health, its first case", points 2, 4, 5): its
    /// calibrated axes, "Filter spikes" from `health.toml`, its tick from its calibration's report rate. None for a
    /// device not calibrated or whose health is ignored. Back after a dropout: the same watch, started afresh, its
    /// counts kept.
    fn watch_spikes(&mut self, id: DeviceId) {
        if let Some(watch) = self.spikes.get_mut(&id) {
            watch.reset();
            return;
        }
        let health = crate::health::of(&self.bindings, id);
        if !health.ignored {
            (self.spikes_switched).extend(health.switches.keys().map(|&a| (id, a)));
        }
        let Some(plan) = crate::health::spike_plan(&self.bindings, id) else {
            return;
        };
        let filtered: Vec<_> = (plan.axes.iter())
            .filter(|(_, f)| *f)
            .map(|&(a, _)| sidestick_core::config::axis_name(a))
            .collect();
        session_log::quiet(&format!(
            "health: watching {id} for spikes: {} axes{}, tick {:?}{}",
            plan.axes.len(),
            if filtered.is_empty() {
                String::new()
            } else {
                format!(", filtering {}", filtered.join(", "))
            },
            plan.tick,
            if plan.rate_measured {
                ""
            } else {
                " (no rate measured)"
            }
        ));
        self.spikes.insert(
            id,
            sidestick_core::health::SpikeWatch::new(plan.axes, plan.tick),
        );
    }

    /// Each new spike, in the session log (point 2), its shape noted (point 1: at an end or not), 200 lines at most.
    fn say_spikes(&mut self) {
        const MOST: u32 = 200;
        let mut propose = Vec::new();
        for (&id, watch) in &self.spikes {
            // One compare per device and wake: its axes looked at only when a spike was caught.
            let total = self.spikes_total.entry(id).or_insert(0);
            if watch.caught() == *total {
                continue;
            }
            *total = watch.caught();
            for (axis, c) in watch.counts() {
                let said = self.spikes_said.entry((id, axis)).or_insert(0);
                if c.caught == *said {
                    continue;
                }
                *said = c.caught;
                // The doctor's bar (point 3): an axis with no switch yet, once per session.
                if c.caught >= sidestick_doctor::health::PROPOSE_AT
                    && !self.spikes_switched.contains(&(id, axis))
                    && self.spikes_proposed.insert((id, axis))
                {
                    propose.push(Notice::Spikes {
                        device: id,
                        axis,
                        count: c.caught,
                    });
                }
                self.spike_lines += 1;
                if self.spike_lines <= MOST {
                    session_log::quiet(&format!(
                        "health: spike on {id} {}: {} this session ({} dropped, {} got through, {} at an end)",
                        sidestick_core::config::axis_name(axis),
                        c.caught,
                        c.dropped,
                        c.got_through,
                        c.at_end
                    ));
                } else if self.spike_lines == MOST + 1 {
                    session_log::quiet(
                        "health: more spikes, not said one by one (the counts at switch-off)",
                    );
                }
            }
        }
        for notice in propose {
            self.notify(notice);
        }
    }

    /// The session's end, whichever (Off, a stop by itself, a crash): each watched device's spikes this session, in
    /// the session log and its file's history (point 8). Once, from `session`, never from the loop.
    fn spikes_ended(&self) {
        if self.spikes.is_empty() {
            return;
        }
        let at = crate::checkup::now();
        let mut sessions = Vec::new();
        for (&id, watch) in &self.spikes {
            let spikes: BTreeMap<_, _> = watch.counts().filter(|(_, c)| c.caught > 0).collect();
            let line: Vec<_> = (spikes.iter())
                .map(|(&a, c)| {
                    format!(
                        "{} {} ({} dropped, {} got through)",
                        sidestick_core::config::axis_name(a),
                        c.caught,
                        c.dropped,
                        c.got_through
                    )
                })
                .collect();
            session_log::quiet(&format!(
                "health: {id}: {}",
                if line.is_empty() {
                    "no spike this session".to_string()
                } else {
                    line.join(", ")
                }
            ));
            if let Some(key) = crate::health::key_of(&self.bindings, id) {
                sessions.push((
                    key,
                    sidestick_doctor::health::Session {
                        at: at.clone(),
                        spikes,
                    },
                ));
            }
        }
        crate::health::update(|h| {
            for (key, session) in sessions {
                h.units.entry(key).or_default().session_ended(session);
            }
        });
    }

    /// After a layout change: says which of the device's inputs the profile doesn't use (a button added in
    /// the vendor's software, say), and how to map them.
    fn tell_unused(&mut self, id: DeviceId, device: &Device) {
        let info = device.info();
        let controls = info
            .axes
            .iter()
            .map(|&a| Control::Axis(a))
            .chain((1..=info.buttons).map(Control::Button))
            .chain((1..=info.hats).map(Control::Hat));
        let unused: Vec<String> = controls
            .filter(|&control| {
                !self.used.contains(&InputRef {
                    device: id,
                    control,
                })
            })
            .map(control_name)
            .collect();
        if !unused.is_empty() {
            self.event(&format!(
                "   not used by this profile: {}. To map them on the same vJoy device: \
                 SideStick passthrough --add-new {}",
                unused.join(", "),
                self.profile_path.display()
            ));
        }
    }

    /// Dials the devices that dropped out at their address in the device map (DESIGN.md "The device map", 2: a few
    /// ms each, no listing), else as they were: a device that restarts usually comes back under the same one (D12).
    /// One that comes back under another is found by the map's backdoor, and its new address dialled here.
    fn retry_lost(&mut self) {
        let map = crate::device_map::current();
        let lost: Vec<(DeviceId, DeviceInfo)> = (self.lost.iter())
            .map(|(&id, i)| (id, map.reading(id).unwrap_or(i).clone()))
            .collect();
        for (id, info) in lost {
            if let Ok(device) = self.backend.open(&info) {
                self.went_online(id, device);
            }
        }
    }

    /// Reopens devices whose layout changed under the same handle (D12), which re-reads it.
    fn reopen_changed(&mut self) {
        let changed: Vec<DeviceId> = self
            .online
            .iter()
            .filter(|(_, live)| self.backend.layout_changed(&live.device))
            .map(|(&id, _)| id)
            .collect();
        for id in changed {
            let Some(live) = self.online.remove(&id) else {
                continue;
            };
            let info = live.device.info().clone();
            drop(live);
            self.notify(Notice::DeviceReopened { device: id });
            match self.backend.open(&info) {
                Ok(device) => self.went_online(id, device),
                Err(_) => {
                    self.lost.insert(id, info);
                }
            }
        }
    }

    /// A line in the log above the status line (one that isn't a notice).
    fn event(&mut self, text: &str) {
        self.notifier.interrupted();
        session_log::note(text);
        crate::console::print(format!("\r\x1b[K{text}\n"));
    }

    /// "Inputs held" to the LED thread (point 17): its lines against the bindings now ("All LEDs" is every LED placed
    /// now), on the active profile's devices only (one out of it may be offline anyway), or its end. A thread started
    /// for it when none runs (no baseline, no profile driving LEDs).
    fn show_signal(&mut self) {
        use sidestick_core::signal::{AppSignal, plan_on};
        let leds = (self.signal_on)
            .then(|| {
                let times = default_times::now();
                let lines: Vec<_> = (self.signals.lines(AppSignal::InputsHeld).iter())
                    .map(|l| l.timed(&times))
                    .collect();
                plan_on(&self.bindings, &lines, &self.led_members)
            })
            .filter(|p| !p.is_empty());
        if self.leds.is_none() && leds.is_some() {
            self.leds = LedThread::start_bare(&self.bindings);
        }
        if let Some(thread) = &self.leds {
            thread.signal(leds);
        }
    }

    /// A notice, said at the end of this update (DESIGN.md "Notifications, as built").
    fn notify(&mut self, notice: Notice) {
        // The window gets what it shows; the console and the session log get everything.
        if let Some(gui) = self.gui.as_ref().filter(|_| notice.shown()) {
            gui.notice(notice.clone());
        }
        self.notifier.push(notice);
    }

    /// The notices the GUI handed over (the window crashed, the app stopping): said here, the console line and in
    /// game the sound; not handed back to the GUI, which shows its own.
    fn said_by_gui(&mut self) {
        if let Some(gui) = &self.gui {
            for notice in gui.take_said() {
                self.notifier.push(notice);
            }
        }
    }

    /// Says this update's notices; `in_game`: for their sounds.
    fn flush_notices(&mut self, in_game: bool, now: Duration) {
        for error in self.fingerprints.failed() {
            self.notify(Notice::BindingsNotSaved { error });
        }
        let bindings = &self.bindings;
        self.notifier
            .flush(in_game, now, |id| label_in(bindings, id));
    }

    /// What the GUI shows, handed over (a pointer swap: never a wait). With the status line, twice a second.
    fn publish(
        &self,
        set: &ProfileSet,
        rate: f64,
        numbers: Option<sidestick_gui::model::Numbers>,
        addons: Vec<sidestick_gui::model::AddonLine>,
    ) {
        let Some(gui) = &self.gui else { return };
        gui.show(EngineView {
            profile: Some(set.active().profile.name.clone()),
            devices: self
                .needed
                .iter()
                .map(|&id| {
                    // A brief dropout (D15) keeps the device in `online`, frozen: offline for the GUI.
                    let online = self.online.get(&id).is_some_and(|l| l.ready)
                        && !self.offline_since.contains_key(&id);
                    // Gone past the grace, or not there at all (never online since the start); one waking up
                    // (D10) isn't.
                    let gone = !online
                        && match self.offline_since.get(&id) {
                            Some(t) => t.elapsed() >= GRACE,
                            None => !self.online.contains_key(&id),
                        };
                    DeviceLine {
                        id,
                        label: label_in(&self.bindings, id),
                        online,
                        gone,
                        never_online: !online && !self.ever_online.contains(&id),
                        // Live health: the running session's spikes, for the card's file (point 3).
                        spikes: (self.spikes.get(&id))
                            .map(|w| w.counts().filter(|(_, c)| c.caught > 0).collect())
                            .unwrap_or_default(),
                        watched: self.spikes.contains_key(&id),
                    }
                })
                .collect(),
            rate,
            vjoy: self.vjoy.clone(),
            numbers,
            addons,
        });
    }

    /// The status line, redrawn in place. None with the GUI attached (the session log's minute lines
    /// keep the numbers).
    fn status(&self, line: &str) {
        if crate::console::quiet() {
            return;
        }
        print!("\r\x1b[K{line}");
        let _ = io::stdout().flush();
    }

    /// `longest`: the longest gap between two updates since the last status, what a game would feel as a stall.
    fn status_text(&self, rate: f64, longest: Duration) -> String {
        let ready = self.online.values().filter(|l| l.ready).count();
        let profile = self
            .profile_name
            .as_ref()
            .map(|n| format!("\"{n}\", "))
            .unwrap_or_default();
        let modes = self
            .modes_text
            .as_ref()
            .map(|m| format!("{m}, "))
            .unwrap_or_default();
        format!(
            "{profile}{modes}{ready}/{} devices online, {rate:.0} updates/s, longest gap {:.1} ms",
            self.needed.len(),
            longest.as_secs_f64() * 1000.0
        )
    }

    /// The status for `--stats`: `4/4 online, 700/s, gap 7.5 ms` (the profile and modes stay in front).
    fn status_text_short(&self, rate: f64, longest: Duration) -> String {
        let ready = self.online.values().filter(|l| l.ready).count();
        let profile = self
            .profile_name
            .as_ref()
            .map(|n| format!("\"{n}\", "))
            .unwrap_or_default();
        let modes = self
            .modes_text
            .as_ref()
            .map(|m| format!("{m}, "))
            .unwrap_or_default();
        format!(
            "{profile}{modes}{ready}/{} online, {rate:.0}/s, gap {:.1} ms",
            self.needed.len(),
            longest.as_secs_f64() * 1000.0
        )
    }
}

/// A device's label in the bindings, or its ID.
pub(crate) fn label_in(bindings: &sidestick_core::bindings::Bindings, id: DeviceId) -> String {
    bindings
        .get(id)
        .map_or_else(|| id.to_string(), |b| b.label.clone())
}

/// A line on screen, also written to the session log and kept for the crash file.
fn say(text: &str) {
    session_log::note(text);
    crate::console::print(format!("{text}\n"));
}

/// Every button and hat this profile drives, at neutral: what the old profile leaves behind on a switch. Its axes are
/// the evaluator's: eased back to their rest, a one-sided one to its low end.
fn neutral_for(profile: &Profile) -> Outputs {
    let mut out = Outputs::default();
    for b in profile.macro_vjoy_buttons() {
        out.buttons.insert(b, false);
    }
    for action in profile.stacks.iter().flat_map(|s| &s.actions) {
        match &action.kind {
            ActionKind::Button { target, .. } => {
                out.buttons.insert(*target, false);
            }
            ActionKind::Hat { target } => {
                out.hats.insert(*target, HatValue::Centered);
            }
            _ => {}
        }
    }
    out
}

/// The end of a program's path, enough to tell builds apart: `LIVE\Bin64\StarCitizen.exe`.
fn short_path(program: &Program) -> String {
    match &program.path {
        Some(path) => {
            let parts: Vec<&str> = path.split(['\\', '/']).collect();
            parts[parts.len().saturating_sub(3)..].join("\\")
        }
        None => program.name.clone(),
    }
}

/// Press to find while On: a device's readings, as the finder counts a touch while Off ([`crate::finder::Watch`]). Its
/// first readings since the GUI asked are only the reference; then compared only when they changed (most updates:
/// nothing to compare).
fn find_touches(
    watch: &mut BTreeMap<DeviceId, crate::finder::Watch>,
    gui: &EngineSide,
    id: DeviceId,
    snapshot: &Snapshot,
    changed: bool,
) {
    use std::collections::btree_map::Entry;
    match watch.entry(id) {
        Entry::Vacant(e) => {
            let watch = e.insert(crate::finder::Watch::default());
            watch.settle(snapshot.values());
            watch.landing(snapshot.landed);
        }
        Entry::Occupied(mut e) if changed => {
            if let Some(on) = e.get_mut().landing(snapshot.landed) {
                gui.landed(id, on);
            }
            for control in e.get_mut().changes(snapshot.values()) {
                gui.touched(id, control);
            }
        }
        Entry::Occupied(_) => {}
    }
}

/// What vJoy holds for the live output window: the vJoy devices the active profile drives (DESIGN.md "Live output
/// display", point 2: the others never show), from the output's own cache.
fn live_output(
    profile: &Profile,
    output: &VJoyOutput,
    out: &Outputs,
    sent: bool,
) -> sidestick_gui::model::LiveOutput {
    use sidestick_core::macros::Target;
    use sidestick_gui::model::{LiveAxis, LiveDevice, LiveKeys, LiveOutput};
    let actions = || profile.stacks.iter().flat_map(|s| &s.actions);
    // Only the axes the profile drives, in any mode (to save room; a mode switch doesn't reshape the card).
    // Each with whether it's one-sided: every axis action on it is (a one-sided range or a part of an axis, T1),
    // shown 0 … 100 % (-100 … 100 is confusing there).
    let mut driven: BTreeMap<sidestick_core::output::VJoyAxis, bool> = BTreeMap::new();
    for a in actions() {
        if let ActionKind::Axis { target, setup } = &a.kind
            && let Some(target) = target.vjoy()
        {
            let one = setup.range == sidestick_core::axis::AxisRange::OneSided || a.part.is_some();
            *driven.entry(target).or_insert(true) &= one;
        }
    }
    let devices = vjoy_targets(profile)
        .into_iter()
        .filter_map(|id| {
            let holds = output.holds(id)?;
            Some(LiveDevice {
                vjoy: id.0,
                axes: (holds.axes.into_iter())
                    .filter_map(|(axis, value, rest)| {
                        let target = sidestick_core::output::VJoyAxis { device: id, axis };
                        let one_sided = *driven.get(&target)?;
                        Some(LiveAxis {
                            axis,
                            value,
                            rest,
                            one_sided,
                            decimals: profile.axis_decimals(&target.into()),
                        })
                    })
                    .collect(),
                buttons: holds.buttons,
                hats: holds.hats,
            })
        })
        .collect();
    // The keyboard card, when the profile sends keys or mouse buttons, by an action or a macro.
    let sends_keys = actions()
        .any(|a| matches!(a.kind, ActionKind::Key { .. } | ActionKind::Mouse { .. }))
        || (profile.macros())
            .flat_map(|m| m.targets())
            .any(|t| matches!(t, Target::Key(_) | Target::Mouse(_)));
    let keys = sends_keys.then(|| LiveKeys {
        keys: (out.keys.iter())
            .filter(|&(_, &held)| held)
            .map(|(k, _)| k.clone())
            .collect(),
        mouse: (out.mouse.iter())
            .filter(|&(_, &held)| held)
            .map(|(&b, _)| b)
            .collect(),
        sent,
    });
    LiveOutput { devices, keys }
}

/// The live mix for the live output window (DESIGN.md "Live output display", points 3 and 4): the active modes, base
/// first, and per vJoy device the real devices driving it, in the bindings' order (their colors).
fn live_mix(
    profile: &Profile,
    evaluator: &Evaluator,
    bindings: &sidestick_core::bindings::Bindings,
) -> sidestick_gui::model::LiveMix {
    use sidestick_gui::model::{LiveDriver, LiveLayer, LiveMix};
    let layers = if profile.modes.is_empty() {
        Vec::new()
    } else {
        (shown_layers(evaluator.active_modes()).into_iter())
            .map(|m| LiveLayer {
                key: profile.mode_id(m),
                name: profile.mode_name(m).to_string(),
                color: profile.mode_color(m),
            })
            .collect()
    };
    let drivers = (evaluator.vjoy_drivers(profile).into_iter())
        .map(|(vjoy, devices)| {
            // In the bindings' order, one not bound last.
            let mut list: Vec<(usize, LiveDriver)> = (devices.into_iter())
                .map(|id| {
                    let at = bindings.devices.iter().position(|b| b.id == id);
                    // An add-on: its name and color as on its card (its signature until it's named).
                    let addon = (profile.games.iter())
                        .find(|g| g.device == id)
                        .map(|g| &g.signature);
                    let driver = LiveDriver {
                        label: match addon {
                            Some(sig) => (bindings.addon_labels.get(sig).cloned())
                                .unwrap_or_else(|| sig.clone()),
                            None => at.map_or_else(
                                || id.to_string(),
                                |i| bindings.devices[i].label.clone(),
                            ),
                        },
                        device: id,
                        color: addon
                            .and_then(|sig| bindings.addons.get(sig).copied())
                            .unwrap_or_else(|| crate::bindings::color(bindings, id)),
                    };
                    (at.unwrap_or(usize::MAX), driver)
                })
                .collect();
            list.sort_by_key(|(at, _)| *at);
            let list: Vec<LiveDriver> = list.into_iter().map(|(_, d)| d).collect();
            (vjoy.0, list)
        })
        .collect();
    LiveMix {
        layers,
        game_state: evaluator.game_state().map(|m| LiveLayer {
            key: profile.mode_id(m),
            name: profile.mode_name(m).to_string(),
            color: profile.mode_color(m),
        }),
        order: (evaluator.search_order(profile).into_iter())
            .map(|m| profile.mode_id(m))
            .collect(),
        drivers,
        places: evaluator.vjoy_output_places(profile),
    }
}

/// The places of the actions driving each vJoy axis ("now active"), mapped from the evaluator's winners only when
/// those change (a clear on/off state): a condition, a zone, a mode, a device flipping, never axis noise. Forgotten
/// when the profile is switched or edited live (its stack numbers mean other stacks then).
#[derive(Default)]
struct Winners {
    raw: Vec<(sidestick_core::eval::AxisKey, (usize, usize))>,
    places: std::collections::HashSet<(sidestick_core::stack_edit::StackAt, usize)>,
    known: bool,
}

impl Winners {
    /// The places for `raw` (the evaluator's winners now), `place` mapping a stack's number to its place.
    fn update(
        &mut self,
        raw: impl Iterator<Item = (sidestick_core::eval::AxisKey, (usize, usize))>,
        place: impl Fn(usize) -> Option<sidestick_core::stack_edit::StackAt>,
    ) -> &std::collections::HashSet<(sidestick_core::stack_edit::StackAt, usize)> {
        let raw: Vec<_> = raw.collect();
        if !self.known || raw != self.raw {
            self.places = (raw.iter())
                .filter_map(|&(_, (stack, action))| place(stack).map(|at| (at, action)))
                .collect();
            self.raw = raw;
            self.known = true;
        }
        &self.places
    }

    fn forget(&mut self) {
        self.known = false;
    }
}

/// The live views' axes (the real devices', device space), the zones on and the axes' winners at this step. A game
/// device's inputs stay out: what each add-on says goes by name ([`LiveInputs::games`]).
///
/// [`LiveInputs::games`]: sidestick_gui::model::LiveInputs::games
fn live_inputs(
    profile: &Profile,
    state: &InputState,
    evaluator: &Evaluator,
    winners: &mut Winners,
) -> sidestick_gui::model::LiveInputs {
    sidestick_gui::model::LiveInputs {
        clicks: (state.iter())
            .filter_map(|(&input, value)| match (input.control, value) {
                (Control::Clicks(n), InputValue::Clicks { total, .. }) => {
                    let control = Control::Button(n);
                    Some((InputRef { control, ..input }, *total))
                }
                _ => None,
            })
            .collect(),
        axes: (state.iter())
            .filter(|(input, _)| input.device.is_physical())
            .filter_map(|(&input, value)| match value {
                sidestick_core::input::InputValue::Axis(v) => Some((input, *v)),
                _ => None,
            })
            .chain(evaluator.stepped_values())
            .collect(),
        buttons: (state.iter())
            .filter(|(input, value)| {
                input.device.is_physical()
                    && matches!(value, sidestick_core::input::InputValue::Button(true))
            })
            .map(|(&input, _)| input)
            .collect(),
        hats: (state.iter())
            .filter(|(input, _)| input.device.is_physical())
            .filter_map(|(&input, value)| match value {
                sidestick_core::input::InputValue::Hat(h)
                    if *h != sidestick_core::input::HatValue::Centered =>
                {
                    Some((input, *h))
                }
                _ => None,
            })
            .collect(),
        zones_on: Some(evaluator.zones_on().collect()),
        winners: winners
            .update(evaluator.axis_winners(), |stack| profile.stack_at(stack))
            .clone(),
        games: Default::default(),
        // Put on the GUI's lines from `games` (`game_lines::live`).
        numbers: Default::default(),
    }
}

/// The modes the live mix shows: the Default mode only alone, never under another mode (it's the ground the user builds
/// on), so the mix is never empty (DESIGN.md "Live output display", point 4).
fn shown_layers(mut active: Vec<ModeId>) -> Vec<ModeId> {
    if active.len() > 1 {
        active.retain(|&m| m != ModeId::DEFAULT);
    }
    active
}

/// All zeros: what DirectInput reports before a device's first report (D10).
fn blank(s: &Snapshot) -> bool {
    s.axes.iter().all(|&(_, v)| v == 0.0)
        && s.buttons.iter().all(|&b| !b)
        && s.hats.iter().all(|&h| h == HatValue::Centered)
}

pub(crate) fn vjoy_targets(profile: &Profile) -> BTreeSet<VJoyId> {
    profile
        .stacks
        .iter()
        .flat_map(|s| &s.actions)
        .filter_map(|a| match &a.kind {
            ActionKind::Axis { target, .. } => target.vjoy_device(),
            ActionKind::Button { target, .. } => Some(target.device),
            ActionKind::Hat { target } => Some(target.device),
            _ => None,
        })
        .chain(profile.macro_vjoy_buttons().map(|b| b.device))
        .collect()
}

/// Whether a profile sends keys or mouse buttons (actions or macros).
fn uses_keyboard(profile: &Profile) -> bool {
    profile.uses_keyboard()
}

/// Whether the program in front is one of the profile's games.
/// What an edit changed in a profile's warnings, for the session log: the new ones, and the ones it fixed.
fn warning_changes(old: &[String], new: &[String]) -> Vec<String> {
    let added = (new.iter())
        .filter(|w| !old.contains(w))
        .map(|w| format!("Warning: {w}"));
    let fixed = (old.iter())
        .filter(|w| !new.contains(w))
        .map(|w| format!("fixed by the edit: {w}"));
    added.chain(fixed).collect()
}

fn is_linked(profile: &Profile, front: &Program) -> bool {
    profile.executables.iter().any(|pattern| match &front.path {
        Some(path) => exe::matches(pattern, path),
        None => exe::matches_name(pattern, &front.name),
    })
}

/// A macro as a notice names it: its preset, or its button ("button 5") when it's the button's own (O, step 2 words
/// it in the GUI).
fn macro_name(profile: &Profile, (s, a): (usize, usize)) -> String {
    let Some(stack) = profile.stacks.get(s) else {
        return "?".into();
    };
    match stack.actions.get(a).map(|a| &a.kind) {
        Some(ActionKind::Macro {
            preset: Some(l), ..
        }) => l.name.clone(),
        _ => sidestick_core::passthrough::control_name(stack.input.control),
    }
}

/// The add-ons the loaded profiles use: those are started (IDEAS.md "Step 1, PR 3").
fn wanted_addons(set: &ProfileSet) -> BTreeSet<DeviceId> {
    (set.profiles.iter())
        .flat_map(|p| p.profile.addons())
        .collect()
}

/// The add-on is in the profile (its `[[game]]` line or a stack of its own, P22: as a device; one only read or sent to
/// is away, its finding says so, never a red flag). No allocation: every step.
fn uses_addon(profile: &Profile, device: DeviceId) -> bool {
    profile.has_addon(device)
}

/// Whether the profile needs this add-on (in it, not marked optional): its loss is a red flag.
fn required_addon(profile: &Profile, device: DeviceId) -> bool {
    profile.has_addon(device) && !profile.is_optional(device)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_says_which_warnings_it_fixed_or_added() {
        let old = [
            "mode \"Missiles\": never active".to_string(),
            "zone z: unread".to_string(),
        ];
        let new = ["zone z: unread".to_string(), "zone y: unread".to_string()];
        assert_eq!(
            warning_changes(&old, &new),
            [
                "Warning: zone y: unread",
                "fixed by the edit: mode \"Missiles\": never active"
            ]
        );
        assert!(warning_changes(&new, &new).is_empty());
    }

    #[test]
    fn now_active_is_mapped_only_when_the_winners_change() {
        use sidestick_core::input::{Axis, Control};
        use sidestick_core::output::{VJoyAxis, VJoyId};
        use sidestick_core::stack_edit::StackAt;
        use std::cell::Cell;

        let x = sidestick_core::eval::AxisKey::VJoy(VJoyAxis {
            device: VJoyId(1),
            axis: Axis::X,
        });
        let calls = Cell::new(0);
        let place = |stack: usize| {
            calls.set(calls.get() + 1);
            Some(StackAt {
                mode: ModeId::DEFAULT,
                input: InputRef {
                    device: DeviceId(uuid::Uuid::nil()),
                    control: Control::Button(stack as u16 + 1),
                },
                block: 0,
            })
        };
        let mut w = Winners::default();
        assert_eq!(w.update([(x, (3, 0))].into_iter(), place).len(), 1);
        assert_eq!(calls.get(), 1);
        // The same winner again (axis noise): nothing mapped.
        w.update([(x, (3, 0))].into_iter(), place);
        assert_eq!(calls.get(), 1);
        // Another action takes over: mapped again.
        let places = w.update([(x, (3, 1))].into_iter(), place).clone();
        assert_eq!(calls.get(), 2);
        assert!(places.iter().all(|&(_, action)| action == 1));
        // The profile edited live: mapped again, whatever the winners.
        w.forget();
        w.update([(x, (3, 1))].into_iter(), place);
        assert_eq!(calls.get(), 3);
        // Nothing drives the axis any more: nothing shown.
        assert!(w.update(std::iter::empty(), place).is_empty());
    }

    #[test]
    fn the_live_mix_shows_default_only_alone() {
        let combat = ModeId(1);
        let missile = ModeId(2);
        assert_eq!(shown_layers(vec![ModeId::DEFAULT]), vec![ModeId::DEFAULT]);
        assert_eq!(shown_layers(vec![ModeId::DEFAULT, missile]), vec![missile]);
        assert_eq!(shown_layers(vec![combat, missile]), vec![combat, missile]);
    }

    #[test]
    fn a_helper_thread_is_restarted_once_a_minute_at_most() {
        let start = Instant::now();
        let mut restarts = Restarts::new(Helper::DeviceListing);
        assert!(restarts.crashed_at("crashed", start).is_ok());
        assert_eq!(
            restarts.crashed_at(
                "stopped (DirectInput didn't start: x)",
                start + Duration::from_secs(30)
            ),
            Err(Stopped {
                cause: StopCause::HelperTwice(Helper::DeviceListing),
                detail: "device listing stopped (DirectInput didn't start: x) twice within 60 s: stopped, to be safe"
                    .to_string(),
            })
        );
        assert!(
            restarts
                .crashed_at("crashed", start + RESTART_WINDOW)
                .is_ok()
        );
    }
}
