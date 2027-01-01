//! `sidestick gui`: the window ([`sidestick_gui`]) and, on a thread of its own, the controller that starts and
//! stops the engine (`run`'s session) when the GUI asks. The engine runs on a third thread: the GUI never makes
//! it wait (DESIGN.md "GUI": no locks, a snapshot and a channel).

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use sidestick_core::app_update::Outcome;
use sidestick_core::last_session::EndHow;
use sidestick_core::led_preset::LedPreset;
use sidestick_core::macro_preset::MacroPreset;
use sidestick_core::notice::Notice;
use sidestick_core::preset::Preset;
use sidestick_core::saturation::SaturationPreset;
use sidestick_gui::model::{
    Command, EngineSide, EngineState, Look, PreMapCommand, ShareOf, ShareOutcome, link,
};

use crate::devices::{clear_stop, request_stop};
use crate::home::{Home, LedEdited};
use crate::notify::{load_settings, settings_path};
use crate::run;
use crate::update_store::{For, Next};

/// How often the controller looks whether the engine stopped by itself.
const LOOK_EVERY: Duration = Duration::from_millis(100);
/// How long a Switch on waits for the doctor's first verdict before going without it: well past the first light
/// check's own wait ([`crate::doctor::FIRST_WAIT`]), short enough that a probe hanging for good doesn't keep the app Off.
const ON_WAITS: Duration = Duration::from_secs(10);
/// How long home keeps its last vJoy check after a vJoy change ended (the driver's devices settling).
const VJOY_SETTLES: Duration = Duration::from_secs(5);

type EngineThread = JoinHandle<Result<(), String>>;

/// The engine's thread while On, owned by the controller. Dropped (the controller's loop ending, or a panic unwinding
/// through it) it switches the engine off and waits for it: the fail-safe (vJoy neutral, keys up, the LEDs back)
/// always runs, never a detached engine killed at the app's exit.
struct Running(Option<EngineThread>);

impl std::ops::Deref for Running {
    type Target = Option<EngineThread>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for Running {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(thread) = self.0.take() {
            request_stop();
            let _ = thread.join();
            clear_stop();
        }
    }
}

type CheckupResult = Result<sidestick_doctor::checkup::Results, String>;

/// The checkup's thread while it runs. Dropped (the window closing, or a panic unwinding through the controller) it
/// stops the checkup and waits for it: its vJoy read-back lets each device go, never an axis left at ±0.6 by a thread
/// killed at the app's exit.
struct CheckupJob {
    thread: Option<JoinHandle<CheckupResult>>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl CheckupJob {
    fn start(bindings: sidestick_core::bindings::Bindings, vjoy: bool, home: &Home) -> Self {
        let progress = home.checkup_progress.clone();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = stop.clone();
        let thread = std::thread::spawn(move || {
            crate::checkup::run(&bindings, vjoy, &|s| progress.set(s), &flag)
        });
        Self {
            thread: Some(thread),
            stop,
        }
    }

    /// Its end, once it has ended (the thread joined).
    fn ended(&mut self) -> Option<std::thread::Result<CheckupResult>> {
        self.thread
            .take_if(|t| t.is_finished())
            .map(JoinHandle::join)
    }
}

impl Drop for CheckupJob {
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            let _ = thread.join();
            crate::session_log::quiet("checkup: stopped at quit, vJoy let go");
        }
    }
}

/// Why Switch on or a vJoy change is refused while the checkup runs (its vJoy test writes to vJoy).
const CHECKUP_RUNS: &str = "the checkup is running: wait until it's done";

/// The controller crashing twice within this: it isn't restarted again.
const CONTROLLER_RESTART_WINDOW: Duration = Duration::from_secs(60);

/// The controller's restart rule: restarted after a crash, unless the one before was within
/// [`CONTROLLER_RESTART_WINDOW`].
#[derive(Debug, Default)]
struct RestartOnce {
    last_crash: Option<Instant>,
}

impl RestartOnce {
    /// A crash at `now`: `true` to restart, `false` to stay Off.
    fn crashed(&mut self, now: Instant) -> bool {
        let again = self
            .last_crash
            .is_some_and(|t| now.saturating_duration_since(t) < CONTROLLER_RESTART_WINDOW);
        self.last_crash = Some(now);
        !again
    }
}

/// The controller's thread: [`control`], restarted once after a panic (its `Running` has switched the engine off
/// meanwhile), with a notice; a second panic within [`CONTROLLER_RESTART_WINDOW`] leaves the window Off with the
/// reason.
fn controller(bindings: &Path, engine: &EngineSide, commands: &Receiver<Command>, waiter: bool) {
    let mut restarts = RestartOnce::default();
    // The launch's waiter at the first start only, never after a restart.
    let mut waiter = waiter;
    // Its crash switches the engine off (`Running`) before its crash file is written.
    crate::crash::release_first(true);
    loop {
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            control(bindings, engine, commands, waiter);
        }));
        waiter = false;
        if ran.is_ok() {
            return;
        }
        crate::crash::write_pending();
        engine.let_go();
        engine.show_inputs(sidestick_gui::model::LiveInputs::default());
        if !restarts.crashed(Instant::now()) {
            let why = format!(
                "the window's helper crashed twice within {} s: switched off, restart the app (see the crash files)",
                CONTROLLER_RESTART_WINDOW.as_secs()
            );
            crate::session_log::note(&format!("gui: {why}"));
            engine.set_state(EngineState::Off, Some(why));
            return;
        }
        crate::session_log::note("gui: the window's helper crashed: switched off, restarted");
        engine.set_state(
            EngineState::Off,
            Some("the window's helper crashed (see the crash file)".to_string()),
        );
        engine.notice(Notice::HelperCrashed {
            helper: sidestick_core::notice::Helper::Controller,
            why: "crashed (switched off first)".to_string(),
        });
    }
}

/// The language at launch (DESIGN.md "Settings", Language): the one picked (`[gui] language`), else Windows' own (a
/// new install, or a code we don't speak).
fn language_at_launch() -> sidestick_gui::i18n::Language {
    use sidestick_gui::i18n::Language;
    let picked = load_settings()
        .ok()
        .and_then(|s| s.gui.language)
        .and_then(|code| Language::from_code(&code));
    picked.unwrap_or_else(|| {
        // SAFETY: reads the user's UI language, no arguments.
        let langid = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        Language::from_windows(langid)
    })
}

/// `start_in_tray`: as `[gui] start_in_tray` (either one): no window, switched on by itself.
pub fn gui(bindings: &Path, on: bool, start_in_tray: bool) -> Result<(), String> {
    // The language first, every word follows it (the admin message below too).
    sidestick_gui::i18n::set_language(language_at_launch());
    // SideStick is replacing itself (E7): it opens by itself in a moment. This one would hold the exe it replaces.
    if sidestick_gui::single::updating() {
        println!("SideStick is updating itself: it opens in a moment.");
        return Ok(());
    }
    // One app per PC (EDGE_CASES E4): a second launch brings the first one's window up and ends.
    match sidestick_gui::single::first() {
        sidestick_gui::single::Launch::First => {}
        sidestick_gui::single::Launch::Woken => {
            println!("SideStick is already running: its window comes to the front.");
            return Ok(());
        }
        // The first one runs as admin: Windows won't let us ask for its window.
        sidestick_gui::single::Launch::AdminRuns => {
            println!(
                "SideStick is already running as administrator: its window can't be brought forward."
            );
            sidestick_gui::single::say_admin_runs(&sidestick_gui::i18n::current());
            return Ok(());
        }
    }
    // The engine's console lines never waited for from now on, no status line.
    crate::console::through_printer();
    // Each launch's steps, timed, in the logs folder's `launches.log` too.
    let log = crate::session_log::dir();
    let _ = std::fs::create_dir_all(&log);
    sidestick_gui::launch::start(Some((log.join("launches.log"), crate::crash::stamp())));
    // A mistake in settings.toml stops `run` with its message; the window opens anyway, at the default scale.
    let settings = load_settings();
    let mut gui_settings = settings.as_ref().map(|s| s.gui.clone()).unwrap_or_default();
    if let Ok(s) = &settings {
        sidestick_gui::default_times::set(s.times);
    }
    // A place on a monitor unplugged since: the default instead, not a window nobody can see.
    if let Some(place) = gui_settings.live_window
        && !on_a_monitor(place, gui_settings.scale_factor())
    {
        gui_settings.live_window = None;
    }
    if let Some(place) = gui_settings.main_window
        && !on_a_monitor(place, gui_settings.scale_factor())
    {
        gui_settings.main_window = None;
    }
    sidestick_gui::launch::mark("settings read");
    // The GUI's own lines (the tray dot's at the session's end) into the session log too.
    sidestick_gui::set_log(crate::session_log::note);
    // Windows ending the session: the end line at once, before the switch off (the app may not get to its last step).
    sidestick_gui::set_session_ending(|| crate::session_log::ended(EndHow::SessionEnd));
    // Testing the restarts (COMMANDS.md): `SIDESTICK_PANIC_THREAD=controller` (or `backdoor`, `leds`) crashes that
    // thread, as `run --panic-thread` does.
    if let Ok(thread) = std::env::var("SIDESTICK_PANIC_THREAD") {
        crate::crash::set_test_panic(&thread);
    }
    // The keyboard layout, read once: the key editor's labels and the engine's scan codes come from the same one.
    sidestick_gui::key_layout::read_at_start(sidestick_output::keyboard::start_layout().0 as isize);
    sidestick_gui::launch::mark("keyboard layout read");
    // First run (DESIGN.md "The doctor", point 9, step 3): the window and the doctor first, Off, whatever the startup
    // choices say (the command line's `--on` and `--start-in-tray` still count).
    let first_run = !crate::doctor::kept().first_run_done;
    // The pretend switch (dev builds only): before the first light check.
    if let Err(e) = crate::pretend::start() {
        eprintln!("SIDESTICK_DOCTOR_FAKE doesn't read: {e}");
    }
    // Just updated, or the update failed: the window, Off, whatever was asked. A new version never takes the controls by itself.
    let updated = crate::app_update::said();
    if let Some(outcome) = &updated {
        // The last session is read before this one's log opens.
        let _ = crate::last_session::get();
        crate::session_log::ensure();
        crate::session_log::note(&format!("update: {outcome:?}"));
        // What's new was read before updating: not again as the opening words, the toast has it. The very first launch's still
        // come.
        if matches!(outcome, Outcome::Updated { .. })
            && let Some(seen) = &mut gui_settings.last_version_seen
        {
            *seen = sidestick_gui::opening::version();
            save_version_seen(seen);
        }
    }
    let (on, start_in_tray) = opens(
        (on, start_in_tray),
        (gui_settings.start_on, gui_settings.start_in_tray),
        first_run,
        updated.is_some(),
    );
    gui_settings.start_in_tray = start_in_tray;
    let (engine, gui, commands) = link();
    match updated {
        Some(Outcome::Updated { to, .. }) => engine.notice(Notice::AppUpdated { version: to }),
        Some(Outcome::Failed { to, why }) => {
            engine.notice(Notice::AppNotUpdated { version: to, why });
        }
        // `said` settles a cut one.
        Some(Outcome::Started { .. }) | None => {}
    }
    // Said at the launch, not only at Switch on: the zoom, the tips and the windows' places aren't saved meanwhile, and
    // the pre-map proposes nothing.
    if let Err(error) = settings {
        crate::session_log::note(&format!("gui: settings.toml doesn't read: {error}"));
        engine.notice(Notice::SettingsUnreadable { error });
    }
    if on || start_in_tray {
        gui.send(Command::SwitchOn);
    }
    let bindings = bindings.to_path_buf();
    // The launch's waiter (DESIGN.md "GUI", "Loading at launch"): not for the tray start (no window) nor `--on` (the
    // engine On meanwhile).
    let waiter = !(on || start_in_tray);
    let controller = thread::Builder::new()
        .name("controller".into())
        .spawn(move || controller(&bindings, &engine, &commands, waiter))
        .map_err(|e| e.to_string())?;
    // Closing the window drops the GUI's side: the controller switches the engine off and ends. A panic on this
    // thread (the tray's wait, the window's own) drops it too: the app waits for that switch off before it ends,
    // never left by the panic with the engine still running.
    // A crash here waits for its file until that switch off (a window's crash, with the engine running on, writes it
    // as it reopens).
    crate::crash::release_first(true);
    let shown = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        sidestick_gui::open(gui, gui_settings, start_in_tray, || {
            crate::crash::write_pending();
            crate::crash::mark_restarted().map(|f| f.display().to_string())
        })
    }));
    // The Loupedecks' screens at once: the controller may take a second to end.
    sidestick_input::loupedeck::hub::go_dark();
    let _ = controller.join();
    crate::crash::write_pending();
    let shown = match shown {
        Ok(shown) => shown,
        // A panic: no end line, its crash file says what happened.
        Err(panic) => std::panic::resume_unwind(panic),
    };
    // The app's last step: its end line (DESIGN.md "The doctor" point 9, step 5). A give-up's stop line here too, On or
    // Off: nothing else writes it (the notifier leaves the window's to this step).
    match shown {
        Ok(sidestick_gui::Ended::Quit) => crate::session_log::ended(EndHow::Quit),
        Ok(sidestick_gui::Ended::Closed) => crate::session_log::ended(EndHow::WindowClosed),
        Ok(sidestick_gui::Ended::GaveUp { cause, why }) => {
            crate::session_log::stopped(cause);
            crate::session_log::ended(EndHow::GaveUp);
            return Err(why);
        }
        // The first window couldn't open: nothing shown either.
        Err(e) => {
            crate::session_log::ended(EndHow::GaveUp);
            return Err(e);
        }
    }
    Ok(())
}

/// How often home is built again: while Off it lists the devices only every 5 s (home.rs); while On, it
/// follows the engine's view.
const HOME_EVERY: Duration = Duration::from_secs(1);

/// `waiter`: the launch's waiter shows (not for the tray start nor `--on`, nor after a restart).
fn control(bindings: &Path, engine: &EngineSide, commands: &Receiver<Command>, waiter: bool) {
    // The engine, switched off whatever ends this loop: a return, or a panic unwinding.
    let mut running = Running(None);
    // The start's full look (DESIGN.md "The device map") begins: the launch's waiter shows meanwhile (waited for
    // below); every place reads the map after it, none lists.
    crate::device_map::begin(bindings);
    let mut home = Home::new(bindings);
    sidestick_gui::launch::mark("controller started");
    let mut history = crate::edits::History::default();
    // Where the device view looks (the GUI's navigation).
    let mut look = Look::default();
    // The mode the delete question is open on (the mode tree editor): its report comes with the view.
    let mut asking = None;
    // The pre-map dialog while it's open (DESIGN.md "Pre-map"): its view comes with home's.
    let mut pre_map: Option<crate::pre_map::Open> = None;
    // A vJoy change left running when the pre-map closed: vJoy is read again once it ends.
    let mut vjoy_job: Option<JoinHandle<sidestick_gui::model::VJoyOutcome>> = None;
    // The doctor's "Turn vJoy on" while it runs (its own slot: its end goes to the doctor's card, not the pre-map).
    let mut turn_on_job: Option<JoinHandle<crate::vjoy_config::TurnedOn>> = None;
    let mut checkup_job: Option<CheckupJob> = None;
    // The Games dialog while it's open: its view comes with home's.
    let mut games: Option<crate::games::Open> = None;
    // "Tell them apart" while it's open (DESIGN.md "Identical devices", point 1): its view as it opened, sent with home's;
    // the picks are the window's own. Counted, so the window starts afresh on each opening.
    let mut tell_apart: Option<Arc<sidestick_gui::model::TellApartView>> = None;
    let mut tell_apart_opened = 0u32;
    // "Which device is this?" while it's open, as it opened (DESIGN.md "Device identity").
    let mut which_device: Option<Arc<sidestick_gui::model::WhichDeviceView>> = None;
    let mut which_opened = 0u32;
    let mut forget: Option<Arc<sidestick_gui::model::ForgetView>> = None;
    // Export / import and the whole setup (DESIGN.md "Files, storage and import / export"): Windows' Open or Save
    // dialog while it's open (on a thread of its own) and what it's for; an import waiting for its ties' answers; the
    // restore's question while asked.
    let mut picking: Option<(Picking, JoinHandle<Option<std::path::PathBuf>>)> = None;
    let mut import: Option<crate::transfer::Pending> = None;
    let mut import_ties: Option<Arc<sidestick_gui::model::ImportTiesView>> = None;
    let mut import_opened = 0u32;
    let mut restore_ask: Option<std::path::PathBuf> = None;
    // "Add or update an add-on…": the zip read and checked, while its question is asked.
    let mut addon_ask: Option<crate::addon_zip::Picked> = None;
    // Settings › Add-ons' list and its one download.
    let mut addon_store = crate::addon_store::Store::default();
    addon_store.look(&crate::addons::folder());
    let mut restarting = false;
    // A restore done (or not) before this launch: said once (`restore-after`'s note).
    if let Some(notice) = crate::transfer::restore_said() {
        engine.notice(notice);
    }
    // Hold inputs' key combination while On: `Some` once tried (`Some(None)`: not registered, said once).
    let mut hold_key: Option<Option<crate::hold_key::Registered>> = None;
    // The doctor's launch light check (DESIGN.md "GUI", "Loading at launch"), before home is built: go / no-go reads it
    // from the start (`--on`, the tray's start). Its probes that don't need the device map start now, beside
    // DirectInput's listing; the devices' once the start's look is in (every device would read offline before). The
    // last session's crash file is looked at first, before `run` tells it at Switch on.
    let mut doctor = crate::doctor::Watch::default();
    let _ = crate::last_session::get();
    home.read_files();
    let mut launch =
        crate::doctor::Launch::begin(home.doctor_told(), home.launch_devices(), waiter, engine);
    // The whole report before home: every probe answers or lands as "didn't answer" past its limit (the listing 15 s,
    // the probes 10 s each), so this always ends.
    let t = Instant::now();
    while !launch.done() {
        let listed = crate::device_map::wait_first(Duration::from_millis(25));
        if launch.is_listed() {
            std::thread::sleep(Duration::from_millis(10));
        } else if listed {
            let (key, ask) = home.doctor_ask(false);
            launch.listed(key, ask, home.launch_devices(), engine);
        } else if t.elapsed() >= crate::device_map::START_WAIT {
            launch.unlisted(home.doctor_ask(false).0, engine);
        }
        for notice in launch.pump(engine) {
            engine.notice(notice);
        }
    }
    sidestick_gui::launch::mark("doctor: first light check done");
    // The first scan, shown at once: the waiter's profile row lands with it (DESIGN.md "GUI", loading).
    let first = home.refresh(engine, false, true);
    sidestick_gui::launch::mark("first scan done (home built)");
    let first_selected = first.selected;
    let mut verdict = first.verdict.clone();
    home.read_vjoys();
    engine.show_device(home.device_view(first.selected, look, asking, &[]));
    engine.show_home(first);
    sidestick_gui::launch::mark("device view built, home handed over");
    launch.profile_in(engine);
    // An update's old files, once this version has opened.
    crate::app_update::clear_later();
    let (at_start, skip) = load_settings()
        .map(|s| (s.gui.check_at_start, s.gui.skip_update))
        .unwrap_or_default();
    let mut updates = crate::update_store::Updates::new(at_start, skip);
    if updates.started() {
        addon_store.check();
    }
    // A probe timed out: the doctor asks again after the calm (it answers then, or the card stays).
    doctor.launched(launch.key().unwrap_or_default(), launch.timed_out());
    let mut last_home = Instant::now();
    // The device listing's restarts while Off: `run`'s rule (once, a second crash within 60 s stops it).
    let mut listing_restarts =
        crate::run::Restarts::new(sidestick_core::notice::Helper::DeviceListing);
    // The last profile selected and the engine's mode order the device view was built on: while On and
    // following, a mode switch rebuilds the view at once, not at home's next scan.
    let mut selected = first_selected;
    let mut built_on: Vec<sidestick_core::profile::ItemId> = Vec::new();
    // Press to find while Off: reads the devices only while the GUI asks.
    let mut finder = crate::finder::Finder::new(bindings, engine);
    // The finder reads for press to find, or for a device's setup capturing its axes: either one wants it.
    let (mut find_on, mut capture_on) = (false, false);
    // A calibration applied while the setup still captures: the finder restarts once the capture ends.
    let mut calibration_stale = false;
    // The LED canvas: open or not, what it covers on the devices, and while Off the LED thread showing
    // it (the engine's own while On: one LED writer, DESIGN.md "The LED canvas", point 9).
    let mut canvas_open = false;
    let mut cover = sidestick_gui::model::LedCover::default();
    let mut canvas_leds: Option<crate::led_thread::LedThread> = None;
    let mut bright = crate::brightness::get();
    // The canvas's own Ctrl+Z while it's open: its edits, the device's or the profile's, in order.
    let mut canvas_undo: Vec<CanvasStep> = Vec::new();
    let mut canvas_redo: Vec<CanvasStep> = Vec::new();
    // The watchers while Off: their minute line in the session log (`run` writes its own while On).
    let started = Instant::now();
    let mut off_watch = crate::off_watch::OffWatch::new();
    // The bound devices here at the last look while Off, and since when each one away is away: one back within the
    // engine's grace dropped out (a flaky port); a longer absence is the user unplugging it.
    let mut off_online: Option<std::collections::BTreeSet<sidestick_core::input::DeviceId>> = None;
    let mut off_away: std::collections::BTreeMap<sidestick_core::input::DeviceId, Instant> =
        std::collections::BTreeMap::new();
    // Switch on before the doctor's first verdict (its first light check past its wait, or the start's look not in yet:
    // `--on`, the tray's start, a quick click): it waits for it, [`ON_WAITS`] at most, then goes as before the doctor,
    // said in the session log. `on_gave_up`: that wait is over for this launch.
    let mut on_waits: Option<(bool, Instant)> = None;
    let mut on_gave_up = false;
    loop {
        crate::crash::test_panic("controller", started);
        let mut got = commands.recv_timeout(LOOK_EVERY);
        off_watch.look(engine, running.is_some());
        // The doctor's light check while Off (DESIGN.md "The doctor", point 9, step 1): from the start's look (the
        // loading screen) on, whenever the device map, the profile or a vJoy change changed and settled. The engine
        // runs its own while On.
        if running.is_none() && crate::device_map::current().generation > 0 {
            let vjoy_changing = vjoy_busy(
                pre_map.as_ref(),
                vjoy_job.is_some() || turn_on_job.is_some(),
            );
            let (mut key, mut ask) = home.doctor_ask(vjoy_changing);
            let here: std::collections::BTreeSet<_> = key.online.iter().copied().collect();
            if let Some(before) = off_online.replace(here.clone()) {
                for &id in before.difference(&here) {
                    off_away.insert(id, Instant::now());
                }
                for id in here.difference(&before) {
                    if let Some(left) =
                        (off_away.remove(id)).filter(|t| t.elapsed() <= sidestick_core::eval::GRACE)
                    {
                        let vid = home.bindings().get(*id).map(|b| b.fingerprint.vid);
                        crate::doctor::dropped(*id, vid, left);
                    }
                }
            }
            // Away for less than the grace: orange first, red past it, as while On. Its key changes as
            // the grace ends, so the check runs again then.
            ask.recent = (off_away.iter())
                .filter(|(_, t)| t.elapsed() < sidestick_core::eval::GRACE)
                .map(|(&id, _)| id)
                .collect();
            key.recent = ask.recent.iter().copied().collect();
            for notice in doctor.look(key, || ask) {
                engine.notice(notice);
            }
            // A device that dropped several times while On: said once Off.
            for notice in crate::doctor::dropouts() {
                engine.notice(notice);
            }
            for notice in crate::doctor::waits_said() {
                engine.notice(notice);
            }
        } else {
            // While On the engine counts them.
            off_online = None;
            off_away.clear();
        }
        // A light check ended: home is built again now, so the doctor's window and go / no-go show it at once.
        let doctor_ended = doctor.take_ended();
        // A Switch on waiting for the doctor: once its verdict is in home's (built again where a check ended: the
        // next turn), or past the wait.
        if got.is_err()
            && !doctor_ended
            && let Some((anyway, since)) = on_waits
            && (crate::doctor::checked() || since.elapsed() >= ON_WAITS)
        {
            on_waits = None;
            if !crate::doctor::checked() {
                on_gave_up = true;
                crate::session_log::note(&format!(
                    "doctor: no verdict after {} s, Switch on goes without it",
                    ON_WAITS.as_secs()
                ));
            }
            got = Ok(match anyway {
                true => Command::SwitchOnAnyway,
                false => Command::SwitchOn,
            });
        }
        let commanded = got.is_ok();
        let mut rescan = false;
        if running.as_ref().is_some_and(JoinHandle::is_finished) {
            // Stopped by itself: an error (vJoy busy, a device listing crashing twice…) or a crash.
            let why = match running.take().map(JoinHandle::join) {
                Some(Ok(Err(why))) => Some(why),
                Some(Err(_)) => Some("crashed (see the crash file)".to_string()),
                _ => None,
            };
            clear_stop();
            engine.want_find(false);
            engine.let_go();
            engine.set_state(EngineState::Off, why);
            // The live views: the engine's last axes and zones go (the finder hands its own once it runs).
            engine.show_inputs(sidestick_gui::model::LiveInputs::default());
            rescan = true;
        }
        // The add-ons list: a download stops at Switch on; one that ended is put in place, as a zip picked by hand.
        if running.is_some() {
            addon_store.switched_on();
            updates.cancel();
        }
        match updates.poll() {
            Next::Nothing => {}
            Next::Show => rescan = true,
            Next::Page => open_releases(),
            Next::Go(ready) => {
                rescan = true;
                // Switched on in between: never under the controls.
                if running.is_none() {
                    match ready.go() {
                        Ok(()) => {
                            crate::session_log::note("update: the new version takes over");
                            restarting = true;
                        }
                        Err(why) => updates.failed(why),
                    }
                }
            }
        }
        let (ready, addons_shown) = addon_store.poll();
        rescan |= addons_shown;
        if let Some(ready) = ready {
            let published = ready.published;
            let folder = crate::addons::folder();
            let picked = crate::addon_zip::read_from(
                std::io::Cursor::new(ready.zip),
                String::new(),
                &folder,
                &crate::addons::known(),
            );
            // Signed by us, yet not what the list says: never put in place.
            match picked.is(&published) {
                true => {
                    if put_addon(&picked, running.is_some(), &mut home, &mut doctor, engine) {
                        addon_store.changed(&folder);
                    }
                }
                false => {
                    crate::session_log::note(&format!(
                        "add-ons: the zip isn't {} {}",
                        published.signature, published.version
                    ));
                    addon_store.refused(&published.signature);
                }
            }
        }
        // A file picked (or the picker cancelled): its job.
        if picking.as_ref().is_some_and(|(_, j)| j.is_finished()) {
            let (what, job) = picking.take().expect("checked above");
            if let Some(path) = job.join().ok().flatten() {
                rescan = true;
                match what {
                    Picking::Export(index) => {
                        match home.export_profile(index, &crate::transfer::export_file(path)) {
                            Ok((name, file)) => {
                                home.succeeded();
                                engine.notice(Notice::ProfileExported { name, file });
                            }
                            Err(e) => home.failed(e),
                        }
                    }
                    // Switched on while the dialog was open: nothing written (an import is made while Off).
                    Picking::Import if running.is_some() => engine.notice(Notice::EditRefused {
                        why: "switched on meanwhile: import it again once Off".to_string(),
                    }),
                    Picking::Import => match home.import_read(&path) {
                        Ok(pending) => {
                            import_opened += 1;
                            import_ties =
                                home.import_ties_view(&pending, import_opened).map(Arc::new);
                            if import_ties.is_some() {
                                import = Some(pending);
                            } else {
                                import_now(
                                    &pending,
                                    &Default::default(),
                                    bindings,
                                    &mut home,
                                    engine,
                                );
                            }
                        }
                        Err(e) => engine.notice(Notice::EditRefused { why: e }),
                    },
                    Picking::Restore => match crate::transfer::read_backup(&path) {
                        Ok(_) => restore_ask = Some(path),
                        Err(e) => engine.notice(Notice::RestoreFailed { why: e }),
                    },
                    Picking::Picture => {
                        let list = sidestick_draw::pictures::list();
                        let added = crate::pictures::add(&path, &crate::pictures::folder(), &list);
                        sidestick_draw::pictures::changed();
                        home.picture_added.count += 1;
                        home.picture_added.last = Some(added);
                    }
                    // Read whole and checked; nothing is touched before the answer.
                    Picking::Addon => match crate::addon_zip::read(
                        &path,
                        &crate::addons::folder(),
                        &crate::addons::known(),
                    ) {
                        Ok(picked) => addon_ask = Some(picked),
                        Err(why) => engine.notice(Notice::AddonNotPlaced { why }),
                    },
                    // The add-on's file, by its name (the filter can be typed past): kept, then it starts again.
                    Picking::Needs(device, file) => {
                        let named = (path.file_name())
                            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(&file));
                        let done = match named && path.is_absolute() {
                            false => Err(format!("that isn't {file}: pick {file} itself")),
                            true => home
                                .edit_addon(device, |b, s| {
                                    let kept = path.to_string_lossy().into_owned();
                                    b.set_addon_needs(s, &kept);
                                    Ok(())
                                })
                                .unwrap_or_else(|| Err("this add-on isn't there any more".into())),
                        };
                        match done {
                            Ok(()) => {
                                crate::session_log::note(&format!(
                                    "add-ons: {file} picked for {device}: {}",
                                    path.display()
                                ));
                                home.succeeded();
                                home.addon_picked(device);
                                // Off, the next Switch on starts it with the pick anyway.
                                if running.is_some() {
                                    engine.ask_start_again(device);
                                }
                            }
                            Err(why) => engine.notice(Notice::EditRefused { why }),
                        }
                    }
                }
            }
        }

        let mut done = false;
        match got {
            // Go / no-go (DESIGN.md "GUI", use case 1): refused unless it allows it; "anyway" only where the
            // rule lets the user choose.
            // A device's setup open (H15): never, whoever asks (the window, the tray, a hotkey,
            // `--on`), like a dialog that must close first.
            Ok(Command::SwitchOn | Command::SwitchOnAnyway)
                if running.is_none() && engine.setup_open() =>
            {
                engine.notice(Notice::SetupOpen);
            }
            // The checkup running: its vJoy test writes to vJoy, whoever asks (the tray, a hotkey grays nothing).
            Ok(Command::SwitchOn | Command::SwitchOnAnyway)
                if running.is_none() && checkup_job.is_some() =>
            {
                engine.notice(Notice::EditRefused {
                    why: CHECKUP_RUNS.into(),
                });
            }
            Ok(command @ (Command::SwitchOn | Command::SwitchOnAnyway))
                if running.is_none() && !on_gave_up && !crate::doctor::checked() =>
            {
                if on_waits.is_none() {
                    crate::session_log::quiet("doctor: Switch on waits for the first light check");
                }
                on_waits = Some((
                    command == Command::SwitchOnAnyway,
                    on_waits.map_or_else(Instant::now, |(_, t)| t),
                ));
            }
            Ok(command @ (Command::SwitchOn | Command::SwitchOnAnyway)) if running.is_none() => {
                let anyway = command == Command::SwitchOnAnyway;
                // Never while a vJoy change runs (its driver restart lets go of the devices we'd take). Go / no-go says
                // so too, a beat later (home's next look).
                let vjoy_changing = vjoy_busy(
                    pre_map.as_ref(),
                    vjoy_job.is_some() || turn_on_job.is_some(),
                );
                if !vjoy_changing && verdict.as_ref().is_none_or(|v| v.allows(anyway)) {
                    // The engine reads the devices now (press to find while On: the engine's own readings).
                    finder.stop();
                    clear_stop();
                    engine.set_state(EngineState::Starting, None);
                    // One LED writer (DESIGN.md "The LED canvas", point 9): the engine's takes the cover over.
                    canvas_leds = None;
                    // The add-ons folder read again (an add-on dropped in since the last scan): the engine takes home's
                    // reading, so both number game inputs by the same lists.
                    home.addons_changed();
                    *running = start(bindings, engine, home.addons_found().clone());
                    if running.is_none() {
                        engine.set_state(
                            EngineState::Off,
                            Some("couldn't start its thread".to_string()),
                        );
                    } else if let Some(count) = verdict.as_ref().map(profile_warnings)
                        && count > 0
                    {
                        // Seen straight away, even started in the tray.
                        engine.notice(Notice::OnWithWarnings { count });
                    }
                }
            }
            // A program started while the window was away (the LED tools): the doctor looks again (Off; the engine
            // watches the program in front itself while On).
            Ok(Command::FocusBack) => {
                crate::pretend::focus_back();
                doctor.again();
                // A folder changed by hand meanwhile, while Settings shows them.
                addon_store.look(&crate::addons::folder());
            }
            // The pretend switch (dev builds): a pretend card's helper clicked, or fixed at once.
            Ok(Command::PretendHelper(check)) => crate::pretend::helper_clicked(check),
            Ok(Command::PretendFixed(check)) => {
                crate::pretend::fixed(check);
                doctor.again();
            }
            // The doctor's window opened, or "Check again" (DESIGN.md "The doctor", points 3 and 4): a light check now
            // (after the calm, as for any change).
            Ok(Command::DoctorLook) => {
                doctor.again();
            }
            Ok(Command::DoctorGotIt(device)) => {
                crate::doctor::got_it(device);
                doctor.again();
            }
            Ok(Command::DoctorGotItWait(wait)) => {
                crate::doctor::got_it_wait(wait);
                doctor.again();
            }
            // The doctor's "Turn vJoy on": guarded as any vJoy change (DESIGN.md "The missing helpers' planning pass"):
            // Off only, never while a linked game runs, one vJoy change at a time (its button grays while it runs).
            Ok(Command::TurnVjoyOn) => {
                let busy = vjoy_busy(
                    pre_map.as_ref(),
                    vjoy_job.is_some() || turn_on_job.is_some(),
                );
                let job = match (running.is_some(), busy) {
                    (true, _) => Err("switch off first: turning vJoy on restarts it".to_string()),
                    (false, _) if checkup_job.is_some() => Err(CHECKUP_RUNS.to_string()),
                    (false, true) => Err("vJoy is being changed: wait until it's done".to_string()),
                    (false, false) => home.turn_vjoy_on_job(),
                };
                match job {
                    Ok(job) => {
                        turn_on_job = Some(std::thread::spawn(job));
                        home.turn_vjoy_on = Some(sidestick_gui::model::TurnVjoyOn::Running);
                    }
                    Err(why) => engine.notice(Notice::EditRefused { why }),
                }
            }
            // The checkup (DESIGN.md "The checkup is the deep probes"): Off only, one at a time, never while a linked game
            // runs or a vJoy change runs (its vJoy test writes to vJoy), refused with why (the dialog grays Run first).
            Ok(Command::RunCheckup) => {
                // The pretend switch never touches vJoy (COMMANDS.md): its test said "not tested".
                let vjoy = !crate::pretend::on();
                let busy = vjoy_busy(
                    pre_map.as_ref(),
                    vjoy_job.is_some() || turn_on_job.is_some(),
                );
                let refused = match () {
                    _ if running.is_some() => {
                        Some("the checkup runs while Off only: switch off first")
                    }
                    _ if checkup_job.is_some() => Some("the checkup is running already"),
                    _ if busy => Some("vJoy is being changed: wait until it's done"),
                    _ if home.linked_game_running().is_some() => {
                        Some("a linked game runs: close it first, the checkup moves vJoy's outputs")
                    }
                    _ => None,
                };
                match refused {
                    Some(why) => engine.notice(Notice::EditRefused { why: why.into() }),
                    None => {
                        checkup_job = Some(CheckupJob::start(home.bindings().clone(), vjoy, &home));
                        home.checkup_running = true;
                        rescan = true;
                    }
                }
            }
            Ok(Command::CheckupDialog(open)) => {
                home.checkup_open = open;
                rescan = true;
            }
            Ok(Command::LastSessionSeen { live }) => {
                crate::last_session::seen(live);
                // This session's stop dealt with.
                if live {
                    crate::session_log::resumed();
                }
                doctor.again();
            }
            // The doctor's Startup line (DESIGN.md "The doctor", point 9, step 3): saved for the next launch.
            Ok(Command::Startup(s)) => {
                crate::doctor::keep(|k| {
                    k.start_on = s.start_on;
                    k.start_in_tray = s.start_in_tray;
                    k.tray = s.tray;
                });
                if let Err(e) = edit_settings(|doc| set_startup(doc, s)) {
                    crate::session_log::quiet(&format!("gui: startup choices not saved: {e}"));
                }
                rescan = true;
            }
            // The Settings overlay's choices (DESIGN.md "Settings"): drawing and the GPU priority from the next launch,
            // Hold inputs' combination registered again now if On.
            Ok(Command::GuiChoice(choice)) => {
                use sidestick_gui::model::GuiChoice;
                if matches!(choice, GuiChoice::HoldKey(_)) {
                    hold_key = None;
                }
                match &choice {
                    GuiChoice::CheckAtStart(on) => updates.set_at_start(*on),
                    GuiChoice::SkipUpdate(version) => updates.skip(version.clone()),
                    _ => {}
                }
                rescan = true;
                let saved = edit_settings(|doc| set_gui_choice(doc, &choice));
                if let Err(e) = saved {
                    crate::session_log::quiet(&format!("gui: {choice:?} not saved: {e}"));
                }
            }
            Ok(Command::DefaultTimes(changed)) => {
                if let Err(e) = edit_settings(|doc| set_times(doc, &changed)) {
                    crate::session_log::quiet(&format!("gui: default times not saved: {e}"));
                }
                rescan = true;
            }
            // First run over: the doctor no longer opens by itself; "Later" leaves its note on the Checkup line.
            Ok(Command::FirstRunDone { later }) => {
                // A checkup run during first run stays done: "Later" only puts off one not run.
                let later = later
                    && crate::doctor::kept().checkup
                        != sidestick_core::config::CheckupSetting::Done;
                let checkup = sidestick_core::config::CheckupSetting::Later;
                crate::doctor::keep(|k| {
                    k.first_run_done = true;
                    if later {
                        k.checkup = checkup;
                    }
                });
                if let Err(e) = edit_settings(|doc| set_first_run_done(doc, later)) {
                    crate::session_log::quiet(&format!("gui: first run not saved: {e}"));
                }
                crate::session_log::note("doctor: first run over");
                doctor.again();
                rescan = true;
            }
            // The opening words read: shown again only on a new version.
            Ok(Command::OpeningSeen(version)) => save_version_seen(&version),
            // A language picked: saved for the next launch; the lines worded here (the device view's) follow at the next
            // look. The window shows it already.
            Ok(Command::Language(language)) => {
                if let Err(e) = edit_settings(|doc| {
                    if let Some(gui) = section(doc, "gui") {
                        gui.insert("language", toml_edit::value(language.code()));
                    }
                }) {
                    crate::session_log::quiet(&format!("gui: language not saved: {e}"));
                }
                crate::session_log::quiet(&format!("gui: language {}", language.code()));
                rescan = true;
            }
            // "Open HidHide": its own window; the user sets it up there (we never drive HidHide).
            Ok(Command::CopyText(text)) => {
                if let Err(e) = crate::clipboard::copy(&text) {
                    crate::session_log::note(&format!("gui: not copied: {e}"));
                    engine.notice(Notice::NotCopied);
                }
            }
            Ok(Command::OpenAddonsFolder) => {
                // Created first: the user places an add-on there before SideStick ever wrote it (point 2).
                let folder = crate::addons::folder();
                let _ = std::fs::create_dir_all(&folder);
                let _ = std::process::Command::new("explorer.exe")
                    .arg(&folder)
                    .spawn();
            }
            Ok(Command::AddonsOpen(open)) => {
                addon_store.open(open, &crate::addons::folder());
                // A folder added or removed by hand shows on home too.
                if open {
                    home.addons_changed();
                    updates.settings_opened();
                }
            }
            Ok(Command::UpdatesCheck) => {
                updates.check(For::Settings);
                addon_store.check();
                rescan = true;
            }
            Ok(Command::UpdateGo) => {
                if running.is_none() {
                    updates.go();
                    rescan = true;
                }
            }
            Ok(Command::UpdateCancel) => {
                updates.cancel();
                rescan = true;
            }
            Ok(Command::GetApp) => match updates.get_app() {
                Next::Page => open_releases(),
                _ => rescan = true,
            },
            Ok(Command::OpenRelease(version)) => {
                open_page(&format!(
                    "{}/tag/v{version}",
                    sidestick_gui::addon_words::RELEASES
                ));
            }
            Ok(Command::AddonsGet(signature)) => {
                if running.is_none() {
                    addon_store.get(signature);
                }
            }
            Ok(Command::AddonsCancel) => addon_store.cancel(),
            Ok(Command::AddonRemove(signature)) => {
                let name = addon_store.short(&signature);
                let folders = addon_store.folders(&signature);
                let (mut gone, mut why) = (0, None);
                match running.is_some() {
                    true => why = Some("switch off first".to_string()),
                    // Each one tried: what stays is said, never that nothing changed when something did.
                    false => {
                        for folder in &folders {
                            match crate::addons::recycle_folder(folder) {
                                Ok(()) => gone += 1,
                                Err(e) => why = Some(e),
                            }
                        }
                    }
                }
                engine.notice(match why {
                    None => Notice::AddonRemoved { name },
                    Some(why) => Notice::AddonNotRemoved {
                        name,
                        gone,
                        left: folders.len() - gone,
                        why,
                    },
                });
                addon_store.changed(&crate::addons::folder());
                home.addons_changed();
                doctor.again();
                rescan = true;
            }
            // Never while On: an add-on may be running (its button is grayed; a hotkey can have switched on meanwhile).
            Ok(Command::PickAddon) => {
                if running.is_some() {
                    engine.notice(Notice::AddonNotPlaced {
                        why: "switch off first".to_string(),
                    });
                } else if picking.is_none() {
                    picking = crate::transfer::Pick::addon()
                        .spawn()
                        .map(|j| (Picking::Addon, j));
                }
            }
            Ok(Command::AddonAnswer(yes)) => {
                rescan = true;
                if let (true, Some(picked)) = (yes, addon_ask.take())
                    && put_addon(&picked, running.is_some(), &mut home, &mut doctor, engine)
                {
                    addon_store.changed(&crate::addons::folder());
                }
            }
            // To the Recycle Bin, so a slip can be undone; home reads the folder again, the doctor checks again.
            Ok(Command::DeleteAddonFolder(name)) => match crate::addons::recycle_folder(&name) {
                Ok(()) => {
                    crate::session_log::note(&format!(
                        "add-ons: \"{name}\" moved to the Recycle Bin"
                    ));
                    addon_store.changed(&crate::addons::folder());
                    home.addons_changed();
                }
                Err(why) => engine.notice(Notice::EditRefused { why }),
            },
            // Taken by the running engine at its next update; Off, nothing runs to start again.
            Ok(Command::AddonStartAgain(device)) => engine.ask_start_again(device),
            // "Type a name" (IDEAS.md points 7 and 8). The form's name asked of the running add-on (taken at its next
            // update, the supervisor writes it); Off, nothing runs to ask.
            Ok(Command::TypedTry { device, def }) => {
                if running.is_some() {
                    engine.ask_try(device, def);
                }
            }
            Ok(Command::OwnTry { device, name, to }) => {
                if running.is_some() {
                    engine.ask_own_try(device, &name, to);
                }
            }
            // Add (or "Add it") and Save, On or Off: the outcome goes back with its ask number, the form closes or says why.
            Ok(Command::TypedPut {
                device,
                ask,
                old,
                def,
                words,
            }) => {
                let done = match old {
                    None => home.add_typed(device, def, &mut history, engine),
                    // A Save rewrites profiles: as any profile edit, not while switching on or off.
                    Some(_) if !editable(running.is_some(), engine) => {
                        Err(sidestick_gui::model::TypedRefusal::Switching)
                    }
                    Some(old) => match home.addon_signature(device) {
                        Some(signature) => home
                            .rename_typed(&signature, &old, def, &words, &mut history, engine)
                            .map(|_| ())
                            .map_err(Into::into),
                        None => Err(sidestick_gui::model::TypedRefusal::AddonGone),
                    },
                };
                if let Err(why) = &done {
                    crate::session_log::quiet(&format!(
                        "gui: a name of the user's refused: {why:?}"
                    ));
                }
                home.typed_outcome = Some(sidestick_gui::model::TypedOutcome {
                    ask,
                    refused: done.err(),
                });
                rescan = true;
            }
            Ok(Command::TypedRemove { device, name }) => {
                if let Err(why) = home.remove_typed(device, &name, &mut history, engine) {
                    engine.notice(Notice::EditRefused { why });
                }
                rescan = true;
            }
            Ok(Command::TypedRemoveKept { device, at }) => {
                if let Err(why) = home.remove_kept_typed(device, at, &mut history, engine) {
                    engine.notice(Notice::EditRefused { why });
                }
                rescan = true;
            }
            // The controls catalogue's window: each click saved at once, On or Off; its answer goes back with its number.
            Ok(Command::Catalogue { device, ask, edit }) => {
                let settled = editable(running.is_some(), engine);
                let said = home.catalogue_edit(device, edit, settled, &mut history, engine);
                if let sidestick_gui::catalogue::Said::Refused(why) = &said {
                    crate::session_log::quiet(&format!("gui: the catalogue refused: {why:?}"));
                    // "Add to my catalogue" from an editor: no window to say it.
                    if ask == 0 {
                        let why = "this control can't be added to the catalogue".into();
                        engine.notice(Notice::EditRefused { why });
                    }
                }
                home.catalogue_answered(sidestick_gui::catalogue::Answer { device, ask, said });
                rescan = true;
            }
            // "Find it…" (On or Off): the picker on the add-on's file; its path kept, then it starts again (Off: at the
            // next Switch on, which reads it).
            Ok(Command::AddonFindFile(device)) => {
                if picking.is_none()
                    && let Some((file, signature)) = home.addon_needs(device)
                {
                    let last = (crate::bindings::load(bindings).ok())
                        .and_then(|b| b.addon_needs.get(&signature).map(std::path::PathBuf::from));
                    picking = crate::transfer::Pick::needs(&file, last.as_deref())
                        .spawn()
                        .map(|j| (Picking::Needs(device, file), j));
                }
            }
            Ok(Command::OpenReleases) => open_releases(),
            Ok(Command::OpenAddonsPage) => {
                if let Err(why) = crate::doctor::open_link(sidestick_gui::addon_words::ADDONS_PAGE)
                {
                    crate::session_log::note(&format!("gui: the add-ons page didn't open: {why}"));
                }
            }
            Ok(Command::OpenCataloguePage(url)) => {
                if !url.starts_with("https://") {
                    crate::session_log::note(&format!(
                        "gui: a catalogue page not opened, not https: {url}"
                    ));
                } else if let Err(why) = crate::doctor::open_link(&url) {
                    crate::session_log::note(&format!(
                        "gui: the catalogue's page didn't open: {why}"
                    ));
                }
            }
            Ok(Command::OpenHidHide) => {
                if let Err(e) = crate::doctor::open_hidhide() {
                    crate::session_log::note(&format!("doctor: HidHide didn't open: {e}"));
                    engine.notice(Notice::HidHideDidntOpen);
                }
            }
            Ok(Command::OpenGameControllers) => {
                if let Err(e) = crate::doctor::open_game_controllers() {
                    crate::session_log::note(&format!("doctor: joy.cpl didn't open: {e}"));
                }
            }
            Ok(Command::OpenGuide(check)) => {
                if let Err(e) = crate::guide::open(check) {
                    crate::session_log::note(&format!("doctor: the guide didn't open: {e}"));
                    engine.notice(Notice::GuideDidntOpen);
                }
            }
            Ok(Command::SwitchOff) => {
                switch_off(&mut running, engine);
                rescan = true;
            }
            Ok(Command::SaveScale(percent)) => {
                if let Err(e) = save_scale(percent) {
                    crate::session_log::quiet(&format!("gui: scale not saved: {e}"));
                }
            }
            Ok(Command::SaveNewStyle(kind, style)) => {
                if let Err(e) = edit_settings(|doc| set_new_style(doc, &kind, style)) {
                    crate::session_log::quiet(&format!("gui: default not saved: {e}"));
                }
            }
            // The unknown LED model's share (DESIGN.md "LED control", unknown devices): asked, never again on this PC.
            Ok(Command::LedAsked(vid, pid)) => {
                led_asked(vid, pid);
                doctor.again();
            }
            // The share's "Copy" and "Send by email": the text to the clipboard first; the email only once it's there,
            // addressed to us. How each went goes back typed to the share's dialog, which words it; copied, the model
            // is asked.
            Ok(Command::ShareCopy { what, click, text }) => {
                let copied = share_copy(&text);
                crate::doctor::keep_share_outcome(
                    what,
                    false,
                    ShareOutcome {
                        click,
                        copied,
                        mail: None,
                        issue: None,
                    },
                );
                if copied && let ShareOf::Led(vid, pid) = what {
                    led_asked(vid, pid);
                    doctor.again();
                }
            }
            Ok(Command::SendEmail {
                what,
                click,
                subject,
                text,
            }) => {
                let copied = share_copy(&text);
                let mail = copied.then(|| {
                    let (outcome, why) = crate::doctor::open_mail(&subject);
                    if let Some(why) = why {
                        crate::session_log::note(&format!("gui: no mail app opened: {why}"));
                    }
                    outcome
                });
                crate::doctor::keep_share_outcome(
                    what,
                    true,
                    ShareOutcome {
                        click,
                        copied,
                        mail,
                        issue: None,
                    },
                );
                if copied && let ShareOf::Led(vid, pid) = what {
                    led_asked(vid, pid);
                    doctor.again();
                }
            }
            // "Open a GitHub issue": the text to the clipboard first, the form in the browser only once it's there;
            // its outcome in the email's place (one note for the last send). Never posted by the app.
            Ok(Command::OpenIssue {
                what,
                click,
                url,
                text,
            }) => {
                let copied = share_copy(&text);
                let opened = copied
                    && match crate::doctor::open_link(&url) {
                        Ok(()) => true,
                        Err(why) => {
                            crate::session_log::note(&format!("gui: no issue page opened: {why}"));
                            false
                        }
                    };
                crate::doctor::keep_share_outcome(
                    what,
                    true,
                    ShareOutcome {
                        click,
                        copied,
                        mail: None,
                        issue: Some(opened),
                    },
                );
                if copied && let ShareOf::Led(vid, pid) = what {
                    led_asked(vid, pid);
                    doctor.again();
                }
            }
            // The report's dialog opened (DESIGN.md "The missing helpers' planning pass", "Send a report… in the doctor"):
            // its snapshot gathered now, the doctor's findings as they are, home shows it at once.
            Ok(Command::ReportOpen { opened, crash }) => {
                let report = crate::doctor::last();
                let bindings = home.bindings();
                let label = |id| crate::run::label_in(bindings, id);
                crate::report::open(opened, crash, report.as_ref(), &label);
            }
            Ok(Command::TipSeen(tip)) => {
                if let Err(e) = edit_settings(|doc| add_tip(doc, &tip)) {
                    crate::session_log::quiet(&format!("gui: tip not saved: {e}"));
                }
            }
            Ok(Command::ResetTips) => {
                if let Err(e) = edit_settings(|doc| {
                    if let Some(gui) = section(doc, "gui") {
                        gui.insert("tips_seen", toml_edit::value(toml_edit::Array::new()));
                    }
                }) {
                    crate::session_log::quiet(&format!("gui: tips not reset: {e}"));
                }
            }
            // The live output window (DESIGN.md "Live output display"): the engine hands over what vJoy holds only
            // while it's open.
            Ok(Command::LiveOutput(open)) => engine.want_live(open),
            Ok(Command::LetGo) => engine.let_go(),
            Ok(Command::LiveWindow(place)) => {
                if let Err(e) = edit_settings(|doc| set_window(doc, "live_window", place)) {
                    crate::session_log::quiet(&format!(
                        "gui: live output window's place not saved: {e}"
                    ));
                }
            }
            Ok(Command::MainWindow(place)) => {
                if let Err(e) = edit_settings(|doc| set_window(doc, "main_window", place)) {
                    crate::session_log::quiet(&format!("gui: the window's place not saved: {e}"));
                }
            }
            Ok(Command::LiveViews(open)) => engine.want_views(open),
            Ok(Command::Look(at)) => {
                look = at;
                home.read_vjoys();
            }
            Ok(Command::DeleteQuestion(on)) => asking = on,
            // The pre-map dialog (DESIGN.md "Pre-map"): Off only, like every profile edit from home.
            Ok(Command::PreMap(ask)) => match ask {
                PreMapCommand::Open if running.is_none() => pre_map = home.pre_map_open(),
                PreMapCommand::Open => {}
                PreMapCommand::Choose(device, to) => {
                    if let Some(open) = &mut pre_map {
                        open.choose(device, Some(to));
                    }
                }
                PreMapCommand::Ignore(device, on) => {
                    if let Some(open) = &mut pre_map {
                        home.pre_map_ignore(open, device, on);
                    }
                }
                PreMapCommand::ProposeAgain => {
                    if let Some(open) = &mut pre_map {
                        home.pre_map_propose_again(open);
                    }
                }
                PreMapCommand::Close => {
                    // A vJoy change still running goes on alone; vJoy is read again once it ends.
                    if let Some(job) = pre_map.take().and_then(crate::pre_map::Open::into_job) {
                        vjoy_job = Some(job);
                    }
                }
                // DESIGN.md "vJoy control": Off only (the dialog closes while On), one job at a time.
                PreMapCommand::VJoySettings | PreMapCommand::VJoyAdd if checkup_job.is_some() => {
                    engine.notice(Notice::EditRefused {
                        why: CHECKUP_RUNS.into(),
                    });
                }
                // "Turn vJoy on" runs: said, not dropped without a word.
                PreMapCommand::VJoySettings | PreMapCommand::VJoyAdd if turn_on_job.is_some() => {
                    engine.notice(Notice::EditRefused {
                        why: "vJoy is being changed: wait until it's done".into(),
                    });
                }
                PreMapCommand::VJoySettings => {
                    if let Some(open) = &mut pre_map
                        && !open.busy()
                        && turn_on_job.is_none()
                        && let Err(e) = home.pre_map_vjoy_settings(open)
                    {
                        engine.notice(Notice::EditRefused { why: e });
                    }
                }
                PreMapCommand::VJoyAdd if running.is_none() => {
                    if let Some(open) = &mut pre_map
                        && !open.busy()
                        && turn_on_job.is_none()
                        && let Err(e) = home.pre_map_add_vjoy(open)
                    {
                        engine.notice(Notice::EditRefused { why: e });
                    }
                }
                PreMapCommand::VJoyAdd => {}
                // Saved for this PC first: every profile's pre-map leaves it alone.
                PreMapCommand::LeaveAlone(id, on) => {
                    match edit_settings(|doc| set_leave_alone(doc, id, on)) {
                        Ok(()) => {
                            home.read_vjoys();
                            if let Some(open) = &mut pre_map {
                                home.pre_map_leave_alone(open);
                            }
                        }
                        Err(e) => engine.notice(Notice::EditRefused {
                            why: format!("settings.toml not saved: {e}"),
                        }),
                    }
                }
            },
            Ok(Command::PreMapDo) if running.is_none() => {
                if let Some(open) = pre_map.take() {
                    match home.pre_map_do(&open, &mut history, engine) {
                        Ok(()) => home.succeeded(),
                        Err(e) => {
                            engine.notice(Notice::EditRefused { why: e });
                            pre_map = Some(open);
                        }
                    }
                }
            }
            // The Games dialog (DESIGN.md "The Games dialog"): Off or On; its links are edits (Ctrl+Z).
            Ok(Command::Games(ask)) => {
                use sidestick_gui::model::GamesCommand;
                let can_edit = editable(running.is_some(), engine);
                let done = match (ask, &mut games) {
                    (GamesCommand::Open, _) => {
                        games = Some(crate::games::Open::new());
                        Ok(())
                    }
                    (GamesCommand::Close, _) => {
                        if let Some(open) = games.take() {
                            open.close();
                        }
                        Ok(())
                    }
                    (GamesCommand::Watch(on), Some(open)) => {
                        open.watch(on);
                        Ok(())
                    }
                    (GamesCommand::Browse, Some(open)) => {
                        open.browse();
                        Ok(())
                    }
                    (GamesCommand::Link(pid), Some(open)) if can_edit => {
                        open.link_pid(pid, &mut home, &mut history, engine)
                    }
                    (GamesCommand::Unlink(i), Some(open)) if can_edit => {
                        open.unlink(i, &mut home, &mut history, engine)
                    }
                    (GamesCommand::Generalize(answer), Some(open)) if can_edit => {
                        open.answer(answer, &mut home, &mut history, engine)
                    }
                    (command, _) if Command::Games(command.clone()).is_edit() => {
                        Err("the engine is switching, try again in a moment".to_string())
                    }
                    _ => Ok(()),
                };
                match done {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::SelectProfile(index)) if running.is_none() => home.select(index),
            Ok(Command::NewProfile(name)) => match home.new_profile(&name) {
                Ok(()) => home.succeeded(),
                Err(e) => home.failed(e),
            },
            // Export / import (DESIGN.md "Files, storage and import / export"): while Off, a notification says it's done.
            Ok(Command::ExportProfile(index)) if running.is_none() => {
                if picking.is_none()
                    && let Some(name) = home.profile_name(index)
                {
                    picking = crate::transfer::Pick::export(&name)
                        .spawn()
                        .map(|j| (Picking::Export(index), j));
                }
            }
            Ok(Command::ImportProfile) if running.is_none() => {
                if picking.is_none() {
                    picking = crate::transfer::Pick::import()
                        .spawn()
                        .map(|j| (Picking::Import, j));
                }
            }
            // On too: an edit counts at once.
            Ok(Command::AddPicture) => {
                if picking.is_none() {
                    picking = crate::transfer::Pick::picture()
                        .spawn()
                        .map(|j| (Picking::Picture, j));
                }
            }
            Ok(Command::RemovePicture(picture)) => {
                match crate::pictures::remove(&picture, &crate::pictures::folder()) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e.to_string() }),
                }
                sidestick_draw::pictures::changed();
                rescan = true;
            }
            Ok(Command::ImportTies(answer)) => {
                import_ties = None;
                if let (Some(picks), Some(pending)) = (answer, import.take())
                    && running.is_none()
                {
                    import_now(&pending, &picks, bindings, &mut home, engine);
                }
                import = None;
                rescan = true;
            }
            Ok(Command::BackupSetup) => match crate::backup::backup_setup(None) {
                Ok(zip) => engine.notice(Notice::SetupBackedUp {
                    file: zip.display().to_string(),
                }),
                Err(e) => engine.notice(Notice::EditRefused { why: e }),
            },
            Ok(Command::RestoreSetup) => {
                if running.is_some() {
                    engine.notice(Notice::RestoreFailed {
                        why: "switch off first".to_string(),
                    });
                } else if picking.is_none() {
                    picking = crate::transfer::Pick::backup()
                        .spawn()
                        .map(|j| (Picking::Restore, j));
                }
            }
            Ok(Command::RestoreAnswer(yes)) => {
                let zip = restore_ask.take();
                rescan = true;
                if let (true, Some(zip), true) = (yes, zip, running.is_none()) {
                    // `restore-after` waits for this process to end, then puts the backup back and opens the window
                    // again: nothing here writes over what comes back.
                    // Out of any job this process is in (`cargo run`'s kills its children when it ends), when the job
                    // lets it; else as it is.
                    use std::os::windows::process::CommandExt;
                    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
                    let helper = |flags: u32| {
                        std::env::current_exe().and_then(|exe| {
                            std::process::Command::new(exe)
                                .arg("restore-after")
                                .arg(&zip)
                                .arg("--pid")
                                .arg(std::process::id().to_string())
                                .creation_flags(flags)
                                .spawn()
                        })
                    };
                    let spawned = helper(CREATE_BREAKAWAY_FROM_JOB).or_else(|_| helper(0));
                    match spawned {
                        Ok(_) => {
                            crate::session_log::note(&format!(
                                "restore: {} after this launch",
                                zip.display()
                            ));
                            restarting = true;
                        }
                        Err(e) => engine.notice(Notice::RestoreFailed { why: e.to_string() }),
                    }
                }
            }
            Ok(Command::DeleteProfile { index, export }) if running.is_none() => {
                match home.delete_profile(index, export) {
                    Ok((name, exported)) => {
                        home.succeeded();
                        engine.notice(Notice::ProfileDeleted { name, exported });
                    }
                    Err(e) => home.failed(e),
                }
                rescan = true;
            }
            Ok(Command::ShowFile(file)) => {
                // `/select,` opens the folder with the file selected. Explorer's exit code means nothing.
                // Raw: Explorer wants the quotes after the comma, not around the whole argument.
                use std::os::windows::process::CommandExt;
                let _ = std::process::Command::new("explorer.exe")
                    .raw_arg(format!("/select,\"{file}\""))
                    .spawn();
            }
            Ok(Command::AddDevices(ids)) => {
                match home.add_devices(&ids) {
                    Ok(()) => home.succeeded(),
                    Err(e) => home.failed(e),
                }
                rescan = true;
            }
            Ok(Command::AddAfresh(device)) if running.is_none() => {
                match home.add_afresh(device, &mut history, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => home.failed(e),
                }
                rescan = true;
            }
            Ok(Command::BringBack {
                device,
                take_parked,
            }) => {
                match home.bring_back(device, &take_parked) {
                    Ok(()) => home.succeeded(),
                    Err(e) => home.failed(e),
                }
                rescan = true;
            }
            // The card's "Optional" tick: an edit like any other (Ctrl+Z), while Off.
            Ok(Command::SetNeeded { device, needed }) if running.is_none() => {
                match home.set_needed(device, needed, &mut history, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => home.failed(e),
                }
                rescan = true;
            }
            Ok(Command::RemoveDevice(id)) => {
                if let Err(e) = home.remove_device(id) {
                    home.failed(e);
                }
                rescan = true;
            }
            // Edits: while Off, or while On (then handed to the engine at once).
            Ok(Command::Edit { file, profile }) if editable(running.is_some(), engine) => {
                match home.edit(&file, &profile, &mut history, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => home.failed(e),
                }
            }
            // Copy / New on an inherited stack, an edit like any other, Off or On (into the mode shown).
            Ok(Command::CopyStack { mode, input }) if editable(running.is_some(), engine) => {
                match home.stack_here(mode, input, true, &mut history, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::NewStack { mode, input }) if editable(running.is_some(), engine) => {
                match home.stack_here(mode, input, false, &mut history, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            // "Use {parent}'s stack": an edit like any other, Off or On.
            Ok(Command::UseParentStack { mode, input }) if editable(running.is_some(), engine) => {
                match home.use_parent_stack(mode, input, &mut history, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            // "Remove" on an input gone from its device (D11): its stacks, every mode, one Ctrl+Z.
            Ok(Command::RemoveInput(input)) if editable(running.is_some(), engine) => {
                match home.remove_input(input, &mut history, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            // The conditions editor closed: the zones it made and left unread go.
            Ok(Command::DropDeadZones(names)) if editable(running.is_some(), engine) => {
                match home.drop_dead_zones(&names, &mut history, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            // "Add a zone here?" (the conditions editor), an edit like any other (Off or On).
            Ok(Command::NewZoneHere {
                mode,
                axis,
                name,
                low,
                high,
            }) if editable(running.is_some(), engine) => {
                match home.new_zone_here((mode, axis), &name, (low, high), &mut history, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            // C16: "Read Hard instead", an edit like any other (Off or On).
            Ok(Command::ReadInstead { gone, zone }) if editable(running.is_some(), engine) => {
                match home.read_instead(&gone, &zone, &mut history, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            // One stack edit, saved like any edit (Off or On). Refused: an orange notification, not a line over the
            // columns.
            Ok(Command::StackEdit { at, edit }) if editable(running.is_some(), engine) => {
                match home.stack_edit(at, edit, &mut history, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::Merge(command)) if editable(running.is_some(), engine) => {
                match home.merge_edit(command, &mut history, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::Stepped(command)) if editable(running.is_some(), engine) => {
                match home.stepped_edit(command, &mut history, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::Led(command)) if editable(running.is_some(), engine) => {
                match home.led_edit(command, &mut history, engine) {
                    Ok(edited) => {
                        home.succeeded();
                        let step = match edited {
                            LedEdited::Device {
                                before,
                                files,
                                written,
                            } => Some(CanvasStep::Device {
                                bindings: before,
                                files,
                                written,
                            }),
                            LedEdited::Profile => Some(CanvasStep::Profile),
                            LedEdited::Nothing => None,
                        };
                        if let Some(step) = step {
                            canvas_undo.push(step);
                            canvas_redo.clear();
                        }
                    }
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            // Ctrl+Z / Ctrl+Y while the canvas is open: its own edits first, the device's and the profile's in the
            // order they were made (a device edit isn't in the profile's history).
            Ok(command @ (Command::Undo | Command::Redo))
                if canvas_open
                    && editable(running.is_some(), engine)
                    && !(if command == Command::Redo {
                        &canvas_redo
                    } else {
                        &canvas_undo
                    })
                    .is_empty() =>
            {
                let redo = command == Command::Redo;
                let (from, to) = if redo {
                    (&mut canvas_redo, &mut canvas_undo)
                } else {
                    (&mut canvas_undo, &mut canvas_redo)
                };
                let done = match from.pop() {
                    Some(CanvasStep::Device {
                        bindings,
                        files,
                        written,
                    }) => {
                        // The bindings back, and each profile edited with them (a device group deleted); the LED
                        // presets and app signals first, as a profile is read back with the presets on disk (G17).
                        let now = home.bindings().clone();
                        let done = home
                            .bindings_unchanged()
                            .and_then(|()| home.group_files_back(&written, redo, engine))
                            .and_then(|()| home.set_bindings(*bindings, engine))
                            .and_then(|()| {
                                files
                                    .iter()
                                    .try_for_each(|f| home.undo_file(f, redo, &mut history, engine))
                            });
                        to.push(CanvasStep::Device {
                            bindings: Box::new(now),
                            files,
                            written,
                        });
                        done
                    }
                    Some(CanvasStep::Profile) => home
                        .undo(redo, &mut history, engine)
                        .map(|()| to.push(CanvasStep::Profile)),
                    None => Ok(()),
                };
                match done {
                    Ok(()) => home.succeeded(),
                    Err(e) => home.failed(e),
                }
            }
            Ok(Command::LedCanvas(open)) => {
                canvas_open = open;
                canvas_undo.clear();
                canvas_redo.clear();
                if !open {
                    cover = sidestick_gui::model::LedCover::default();
                    engine.cover_leds(cover.clone());
                    // Off: the devices' own colors back (G1); On: the engine's (G10).
                    canvas_leds = None;
                }
            }
            Ok(Command::Brightness(level)) => crate::brightness::set(level),
            Ok(Command::LedCover(new)) => {
                cover = new;
                engine.cover_leds(cover.clone());
                if let Some(leds) = &canvas_leds {
                    leds.cover(cover.leds.clone());
                }
            }
            Ok(Command::Mode(command)) if editable(running.is_some(), engine) => {
                match home.mode_edit(command, &mut history, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::SavePreset { id, name, setup }) if editable(running.is_some(), engine) => {
                match home.save_preset(id, &name, setup, &mut history, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::DeletePreset(id)) if editable(running.is_some(), engine) => {
                match home.delete_preset::<Preset>(id, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::EditPreset { id, setup }) if editable(running.is_some(), engine) => {
                match home.edit_preset(id, setup, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::RenamePreset { id, new }) if editable(running.is_some(), engine) => {
                match home.rename_preset::<Preset>(id, &new) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            // The app signals (point 17): the PC's, no profile's, so Off or On alike.
            Ok(Command::SetSignal { signal, lines }) => {
                match home.set_signal(signal, lines, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            // The LED presets (point 16), as the curve presets.
            Ok(Command::SaveLedPreset {
                at,
                index,
                id,
                name,
            }) if editable(running.is_some(), engine) => {
                match home.save_as_preset::<LedPreset>(at, index, id, &name, &mut history, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::SaveLightPreset { id, name, lines })
                if editable(running.is_some(), engine) =>
            {
                match home.save_light_preset(id, &name, &lines) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::EditLedPreset { preset }) if editable(running.is_some(), engine) => {
                match home.edit_led_preset(preset, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::RenameLedPreset { id, new }) if editable(running.is_some(), engine) => {
                match home.rename_preset::<LedPreset>(id, &new) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::DeleteLedPreset(id)) if editable(running.is_some(), engine) => {
                match home.delete_preset::<LedPreset>(id, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            // The macro presets (point 9), as the LED ones.
            Ok(Command::SaveMacroPreset {
                at,
                index,
                id,
                name,
            }) if editable(running.is_some(), engine) => {
                match home.save_as_preset::<MacroPreset>(at, index, id, &name, &mut history, engine)
                {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::EditMacroPreset { id, steps }) if editable(running.is_some(), engine) => {
                match home.edit_macro_preset(id, steps, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::RenameMacroPreset { id, new }) if editable(running.is_some(), engine) => {
                match home.rename_preset::<MacroPreset>(id, &new) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::DeleteMacroPreset(id)) if editable(running.is_some(), engine) => {
                match home.delete_preset::<MacroPreset>(id, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            // The saturation presets, as the macro ones.
            Ok(Command::SaveSaturationPreset {
                at,
                index,
                id,
                name,
            }) if editable(running.is_some(), engine) => {
                match home.save_as_preset::<SaturationPreset>(
                    at,
                    index,
                    id,
                    &name,
                    &mut history,
                    engine,
                ) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::EditSaturationPreset { id, max })
                if editable(running.is_some(), engine) =>
            {
                match home.edit_saturation_preset(id, max, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::RenameSaturationPreset { id, new })
                if editable(running.is_some(), engine) =>
            {
                match home.rename_preset::<SaturationPreset>(id, &new) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::DeleteSaturationPreset(id)) if editable(running.is_some(), engine) => {
                match home.delete_preset::<SaturationPreset>(id, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            // A device's setup (DESIGN.md "The doctor" point 9, step 4): Off only (H13), its readings raw from the finder.
            Ok(Command::Capture(device)) => {
                let device = device.filter(|_| running.is_none());
                capture_on = device.is_some();
                engine.want_capture(device);
                // A calibration applied during the capture: the live views take it now the setup is done.
                if !capture_on && std::mem::take(&mut calibration_stale) {
                    finder.stop();
                }
                finder.want((find_on || capture_on) && running.is_none());
            }
            Ok(Command::SetCalibration {
                device,
                calibration,
                no_noise,
            }) if running.is_none() => match home.set_calibration(device, calibration) {
                Ok(()) => {
                    // Its capture's measure, if any, is now the unit's baseline.
                    crate::checkup::calibrated(device, home.bindings(), &no_noise);
                    home.succeeded();
                    // Its live views read the new calibration: the finder starts afresh with the file as it is, once
                    // the capture is over (its readings are raw: a restart per Apply would be for
                    // nothing).
                    if capture_on {
                        calibration_stale = true;
                    } else {
                        finder.stop();
                        finder.want(find_on && running.is_none());
                    }
                }
                Err(e) => engine.notice(Notice::EditRefused { why: e }),
            },
            // "Ignore this device" (H14), Off only: the finder starts afresh without it (or with it again).
            Ok(Command::SetNotUsed { device, not_used }) if running.is_none() => {
                match home.set_not_used(device, not_used) {
                    Ok(()) => {
                        home.succeeded();
                        finder.stop();
                        finder.want((find_on || capture_on) && running.is_none());
                    }
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::SetNotUsed { .. }) if engine.state() == EngineState::On => {
                engine.notice(Notice::EditRefused {
                    why: "\"Ignore this device\" changes while Off only: switch off first".into(),
                });
            }
            // "Buzz on each key": On or Off, the engine told beside the file.
            Ok(Command::SetBuzz { device, on }) => match home.set_buzz(device, on) {
                Ok(()) => home.succeeded(),
                Err(e) => engine.notice(Notice::EditRefused { why: e }),
            },
            // A device's color: On or Off, only the GUI reads it (the engine reads `bindings.toml` at Switch on, and
            // its own writes keep what the file holds).
            // An add-on's: by its signature, as a device's by its ID.
            Ok(Command::SetDeviceColor { device, color })
                if let Some(done) = home.edit_addon(device, |b, s| {
                    b.addons.insert(s.to_string(), color);
                    Ok(())
                }) =>
            {
                match done {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::RenameDevice { device, name })
                if let Some(done) = home.edit_addon(device, |b, s| {
                    b.rename_addon(s, &name).map_err(|e| match e {
                        sidestick_core::bindings::RenameError::Taken(other) => {
                            format!("another device is already called \"{other}\"")
                        }
                        sidestick_core::bindings::RenameError::TooLong => format!(
                            "a name is {} letters at most",
                            sidestick_core::bindings::MAX_LABEL
                        ),
                        sidestick_core::bindings::RenameError::Gone => {
                            "this add-on isn't in the add-ons folder any more".to_string()
                        }
                    })
                }) =>
            {
                match done {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::SetDeviceColor { device, color }) => {
                match home.edit_binding(device, |b| b.color = Some(color)) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            // "Rename…" (DESIGN.md "Device identity", Label), On or Off: only names change, everything points at the ID.
            Ok(Command::RenameDevice { device, name }) => match home.rename_device(device, &name) {
                Ok(()) => home.succeeded(),
                Err(e) => engine.notice(Notice::EditRefused { why: e }),
            },
            // "Tell them apart" (DESIGN.md "Identical devices", point 1), Off only (D19: grayed while On); Cancel writes
            // nothing (D21: running it again is the fix). The finder reads the twins on a new port too while it's open.
            Ok(Command::TellApart(Some(device))) if running.is_none() => {
                tell_apart_opened += 1;
                match home.tell_apart_view(device, tell_apart_opened) {
                    Some((view, extra)) => {
                        tell_apart = Some(Arc::new(view));
                        crate::finder::also_open(extra);
                    }
                    None => engine.notice(Notice::EditRefused {
                        why: "these twins aren't plugged in now".into(),
                    }),
                }
            }
            // "Remove this device…" (H26), Off only: the dialog shows what goes, worked out from the files now.
            Ok(Command::ForgetAsk(Some(device))) if running.is_none() => {
                match home.forget_plan(device) {
                    Ok(plan) => forget = Some(Arc::new(plan.view().clone())),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::ForgetAsk(_)) => forget = None,
            // Its Delete: done if nothing changed since the dialog opened, else shown again with the new numbers.
            Ok(Command::Forget(shown)) if running.is_none() => {
                match home.forget(&shown, &mut history) {
                    Ok(crate::home::Forgot::Done(copy)) => {
                        forget = None;
                        engine.notice(Notice::DeviceForgotten {
                            name: shown.name.clone(),
                            copy: copy.display().to_string(),
                        });
                        home.succeeded();
                        finder.stop();
                        finder.want((find_on || capture_on) && running.is_none());
                        rescan = true;
                    }
                    Ok(crate::home::Forgot::Changed(changed)) => forget = Some(Arc::new(changed)),
                    Err(e) => {
                        forget = None;
                        engine.notice(Notice::EditRefused {
                            why: format!("the device wasn't removed: {e}"),
                        });
                    }
                }
            }
            Ok(Command::TellApart(_)) => {
                tell_apart = None;
                crate::finder::also_open(Vec::new());
            }
            Ok(Command::TellApartDone(plan)) if running.is_none() => {
                tell_apart = None;
                crate::finder::also_open(Vec::new());
                match home.tell_apart_done(&plan, engine) {
                    Ok(()) => {
                        home.succeeded();
                        // Each binding reads another device now: opened afresh where each is.
                        finder.stop();
                        finder.want((find_on || capture_on) && running.is_none());
                    }
                    Err(e) => engine.notice(Notice::EditRefused {
                        why: format!("the devices weren't named: {e}"),
                    }),
                }
            }
            // "Which device is this?" (DESIGN.md "Device identity"), Off only: the finder reads the plugged-in devices it asks
            // about while it's open; Cancel writes nothing, asked again later.
            Ok(Command::WhichDevice(Some(device))) if running.is_none() => {
                which_opened += 1;
                match home.which_device_view(&crate::device_map::current(), device, which_opened) {
                    Some((view, read)) => {
                        which_device = Some(Arc::new(view));
                        crate::finder::also_open(read);
                    }
                    None => engine.notice(Notice::EditRefused {
                        why: "nothing like this device is plugged in now".into(),
                    }),
                }
            }
            Ok(Command::WhichDevice(_)) => {
                which_device = None;
                crate::finder::also_open(Vec::new());
            }
            Ok(Command::WhichDeviceDone { plugged, known }) if running.is_none() => {
                which_device = None;
                crate::finder::also_open(Vec::new());
                match home.which_device_done(&crate::device_map::current(), &plugged, known, engine)
                {
                    Ok(()) => {
                        home.succeeded();
                        // Bound now: opened afresh under its own ID.
                        finder.stop();
                        finder.want((find_on || capture_on) && running.is_none());
                        rescan = true;
                    }
                    Err(e) => engine.notice(Notice::EditRefused {
                        why: format!("the pick wasn't saved: {e}"),
                    }),
                }
            }
            Ok(Command::TakeBackPick(device)) if running.is_none() => {
                which_opened += 1;
                match home.take_back_pick(
                    &crate::device_map::current(),
                    device,
                    which_opened,
                    engine,
                ) {
                    Ok(open) => {
                        home.succeeded();
                        let (view, read) = open.unzip();
                        which_device = view.map(Arc::new);
                        crate::finder::also_open(read.unwrap_or_default());
                        finder.stop();
                        finder.want((find_on || capture_on) && running.is_none());
                        rescan = true;
                    }
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            // The device's file (live health, point 5), Off only (grayed while On).
            Ok(Command::SetHealthSwitch {
                device,
                axis,
                switch,
            }) if running.is_none() => {
                match home.set_health(device, |u, at| u.set_switch(axis, switch, at)) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::SetHealthIgnored { device, ignored }) if running.is_none() => {
                match home.set_health(device, |u, _| u.ignored = ignored) {
                    Ok(()) => home.succeeded(),
                    Err(e) => engine.notice(Notice::EditRefused { why: e }),
                }
            }
            Ok(Command::SetHealthSwitch { .. } | Command::SetHealthIgnored { .. })
                if engine.state() == EngineState::On =>
            {
                engine.notice(Notice::EditRefused {
                    why: "a device's health changes while Off only: switch off first".into(),
                });
            }
            // Setup is Off only (H13): said as such, not "switching on".
            Ok(Command::SetCalibration { .. }) if engine.state() == EngineState::On => {
                engine.notice(Notice::EditRefused {
                    why: "a device's setup works while Off only: switch off, then apply".into(),
                });
            }
            // Off: the finder thread reads the devices; On: the engine reports from its own readings, never both.
            Ok(Command::Find(on)) => {
                find_on = on;
                finder.want((find_on || capture_on) && running.is_none());
                engine.want_find(on && running.is_some());
            }
            Ok(command @ (Command::Undo | Command::Redo))
                if editable(running.is_some(), engine) =>
            {
                let redo = command == Command::Redo;
                match home.undo(redo, &mut history, engine) {
                    Ok(()) => home.succeeded(),
                    Err(e) => home.failed(e),
                }
            }
            // The conditions editor's work as one Ctrl+Z.
            Ok(Command::EditGroup(open)) => match home.selected_file() {
                Some(file) if open => history.begin(&file),
                _ => history.end(),
            },
            // Every edit above waits for Off or On: one sent while switching is refused with a word, not dropped.
            Ok(command) if command.is_edit() => {
                let why = match engine.state() {
                    EngineState::Stopping => "the engine is switching off, try again in a moment",
                    _ => "the engine is switching on, try again in a moment",
                };
                engine.notice(Notice::EditRefused { why: why.into() });
            }
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                finder.stop();
                switch_off(&mut running, engine);
                done = true;
            }
        }
        if done {
            return;
        }
        // The canvas's LED writer while Off: started at its first cover, and again once the engine stopped.
        if running.is_none() && canvas_open && canvas_leds.is_none() && !cover.leds.is_empty() {
            canvas_leds = crate::led_thread::LedThread::start_bare(home.bindings());
            if let Some(leds) = &canvas_leds {
                leds.cover(cover.leds.clone());
            }
        }
        if let Some(leds) = &canvas_leds {
            // Nothing to say while Off (a device it can't reach simply doesn't blink).
            leds.news().for_each(drop);
        }
        // The brightness, moved by the slider or an action: the window shows it, the canvas's LEDs follow.
        let level = crate::brightness::get();
        engine.show_brightness(crate::brightness::offered(home.bindings()).then_some(level));
        if std::mem::replace(&mut bright, level) != level
            && let Some(leds) = &canvas_leds
        {
            leds.brightness_moved();
        }
        // While a vJoy job runs, and a moment after: no "vJoy is down" for the restart it asked for.
        if vjoy_busy(
            pre_map.as_ref(),
            vjoy_job.is_some() || turn_on_job.is_some(),
        ) {
            home.hold_vjoy(VJOY_SETTLES);
        }
        // A vJoy job ended (DESIGN.md "vJoy control"): the driver restarted, so vJoy is read again.
        if let Some(open) = &mut pre_map
            && open.job_ended()
        {
            home.pre_map_reload(open);
            rescan = true;
            doctor.again();
        }
        if vjoy_job.as_ref().is_some_and(JoinHandle::is_finished) {
            vjoy_job = None;
            rescan = true;
            doctor.again();
        }
        // The checkup ended: kept as done (its note goes), the doctor checks again (its findings on the Checkup line).
        if let Some(ended) = checkup_job.as_mut().and_then(CheckupJob::ended) {
            checkup_job = None;
            match ended {
                Ok(Ok(_)) => {
                    let done = sidestick_core::config::CheckupSetting::Done;
                    crate::doctor::keep(|k| k.checkup = done);
                    if let Err(e) = edit_settings(set_checkup_done) {
                        crate::session_log::quiet(&format!("gui: checkup done, not saved: {e}"));
                    }
                }
                Ok(Err(e)) => {
                    crate::session_log::note(&format!("checkup: failed: {e}"));
                    engine.notice(Notice::EditRefused {
                        why: format!("the checkup failed: {e}"),
                    });
                }
                Err(_) => crate::session_log::note("checkup: its thread crashed"),
            }
            home.checkup_running = false;
            rescan = true;
            doctor.again();
        }
        // "Turn vJoy on" ended: the doctor checks again, its card goes or says why vJoy is still off.
        if let Some(job) = turn_on_job.take_if(|j| j.is_finished()) {
            let ended = job.join().unwrap_or_else(|_| {
                crate::vjoy_config::TurnedOn::Failed("Turn vJoy on's thread crashed".into())
            });
            if ended != crate::vjoy_config::TurnedOn::On {
                crate::session_log::note(&format!("vjoy: Turn vJoy on: {ended:?}"));
            }
            home.turn_vjoy_on = ended.card();
            rescan = true;
            doctor.again();
        }
        // Hold inputs' key combination (DESIGN.md "Hold inputs"): registered once On, given back once Off (so it
        // takes the combination from other apps only then). Read from settings.toml at each switch-on.
        let on = running.is_some() && engine.state() == EngineState::On;
        if on && hold_key.is_none() {
            let settings = load_settings().unwrap_or_default();
            let sound = settings.notifications.sound;
            hold_key = Some(crate::hold_key::register(
                &settings.gui.hold_key,
                engine,
                sound,
            ));
        } else if !on {
            hold_key = None;
        }
        // The Games dialog: the programs read again, a watch or the file picker ended (its exe linked now).
        if let Some(open) = &mut games
            && let Some(program) = open.tick()
        {
            let done = if editable(running.is_some(), engine) {
                open.link(program, &mut home, &mut history, engine)
            } else {
                Err("the engine is switching, try again in a moment".to_string())
            };
            match done {
                Ok(()) => home.succeeded(),
                Err(e) => engine.notice(Notice::EditRefused { why: e }),
            }
        }
        // Off, the device map's backdoor is home's to restart (On, `run` does, with its own rule): a panic there
        // would freeze home's device list without a word. Restarted after a crash by `run`'s rule, never after a plain
        // stop (DirectInput refusing: its snapshot says so).
        if running.is_none() {
            let mut second = None;
            let ended = crate::device_map::ensure_backdoor(|why| {
                if why != "crashed" {
                    return false;
                }
                match listing_restarts.crashed(why) {
                    Ok(()) => true,
                    Err(e) => {
                        second = Some(e);
                        false
                    }
                }
            });
            match (ended, second) {
                // A second crash: the map kept, the reason beside it.
                (Some(_), Some(e)) => crate::device_map::gave_up(&e.detail),
                (Some(why), None) if why == "crashed" => engine.notice(Notice::HelperCrashed {
                    helper: sidestick_core::notice::Helper::DeviceListing,
                    why,
                }),
                _ => {}
            }
        }
        if rescan || commanded || doctor_ended || last_home.elapsed() >= HOME_EVERY {
            // Home follows the engine once it says On; switching on, it keeps its last scan (no flash).
            let on = running.is_some() && matches!(engine.state(), EngineState::On);
            let mut view = home.refresh(engine, on, rescan);
            if running.is_some()
                && let Some(job) = pre_map.take().and_then(crate::pre_map::Open::into_job)
            {
                vjoy_job = Some(job);
            }
            view.pre_map = pre_map.as_ref().and_then(|open| home.pre_map_view(open));
            view.games = games.as_ref().and_then(|open| open.view(&home));
            view.tell_apart = tell_apart.clone();
            // What it asks about unplugged meanwhile: nothing left to ask.
            if let Some(open) = &which_device {
                let map = crate::device_map::current();
                let here = |f: &sidestick_core::bindings::Fingerprint| {
                    map.listed.iter().any(|d| d.fingerprint() == *f)
                };
                if !open.devices.iter().any(|d| here(&d.fingerprint)) {
                    which_device = None;
                    crate::finder::also_open(Vec::new());
                }
            }
            view.which_device = which_device.clone();
            // Its dialog follows the plug: unplugged, its Delete wakes up.
            if let Some(open) = &forget
                && home.plugged(open.device) != open.plugged
                && let Ok(plan) = home.forget_plan(open.device)
            {
                forget = Some(Arc::new(plan.view().clone()));
            }
            view.forget = forget.clone();
            view.import_ties = import_ties.clone();
            view.restore_ask = (restore_ask.as_ref())
                .and_then(|z| z.file_name())
                .map(|n| n.to_string_lossy().into_owned());
            view.addons_list = Arc::new(addon_store.view(|s| home.addon_used(s)));
            view.app_update = Arc::new(updates.view());
            view.addon_ask = addon_ask.as_ref().map(|p| Arc::new(p.ask.clone()));
            view.restarting = restarting;
            if let Some(file) = home.selected_file() {
                view.can_undo = history.can_undo(&file);
                view.can_redo = history.can_redo(&file);
            }
            verdict = view.verdict.clone();
            // The device view follows the same profile: rebuilt with home, and at once on a Look.
            // While On and following the devices, on the engine's modes.
            let same = view.selected == selected;
            built_on = modes_for(look, running.is_some(), same, &engine.mix().order, built_on);
            selected = view.selected;
            engine.show_device(home.device_view(view.selected, look, asking, &built_on));
            engine.show_home(view);
            last_home = Instant::now();
        } else if running.is_some() && look.live && !look.held {
            let mix = engine.mix();
            if mix.order != built_on {
                built_on.clone_from(&mix.order);
                engine.show_device(home.device_view(selected, look, asking, &built_on));
            }
        }
    }
}

/// The engine's modes the device view is built on: `now` while On and following them; `last`, the ones it was built on before, while it's
/// held (a Screen's window open, EDGE_CASES G34), switched off meanwhile or not. `same`: still the same profile.
fn modes_for(
    look: Look,
    on: bool,
    same: bool,
    now: &[sidestick_core::profile::ItemId],
    last: Vec<sidestick_core::profile::ItemId>,
) -> Vec<sidestick_core::profile::ItemId> {
    match look.live {
        true if look.held && same => last,
        true if on => now.to_vec(),
        _ => Vec::new(),
    }
}

/// The profile's own warnings of orange or worse at a Switch on (the doctor's findings say themselves).
/// A vJoy change runs (the pre-map's, one it left running, or the doctor's "Turn vJoy on"): Switch on waits, the doctor
/// says "vJoy is being changed", no second change starts.
fn vjoy_busy(pre_map: Option<&crate::pre_map::Open>, jobs: bool) -> bool {
    pre_map.is_some_and(crate::pre_map::Open::busy) || jobs
}

fn profile_warnings(verdict: &sidestick_core::go::Verdict) -> usize {
    (verdict.reasons().iter())
        .filter(|r| {
            !matches!(r, sidestick_core::go::Reason::Setup(_))
                && r.level() >= sidestick_core::level::Level::Orange
        })
        .count()
}

/// `addons`: the add-ons folder as home read it, so the engine's game inputs are numbered as home's (one numbering).
fn start(
    bindings: &Path,
    engine: &EngineSide,
    addons: crate::addons::Found,
) -> Option<EngineThread> {
    let bindings = bindings.to_path_buf();
    let options = run::Options {
        gui: Some(engine.clone()),
        addons: Some(addons),
        ..run::Options::default()
    };
    thread::Builder::new()
        .name("engine".into())
        .spawn(move || run::run(&bindings, None, &options))
        .ok()
}

/// As Ctrl+C does for `run`: it puts vJoy back to neutral, hands the LEDs back, then ends.
fn switch_off(running: &mut Option<EngineThread>, engine: &EngineSide) {
    let Some(thread) = running.take() else { return };
    engine.want_find(false);
    // Switching off lets go by itself (DESIGN.md "Hold inputs" (2)).
    engine.let_go();
    engine.set_state(EngineState::Stopping, None);
    request_stop();
    let why = match thread.join() {
        Ok(Err(why)) => Some(why),
        Err(_) => Some("crashed (see the crash file)".to_string()),
        Ok(Ok(())) => None,
    };
    clear_stop();
    engine.set_state(EngineState::Off, why);
    // The live views: the engine's last axes and zones go (the finder hands its own once it runs).
    engine.show_inputs(sidestick_gui::model::LiveInputs::default());
}

/// `[gui] scale` in `settings.toml`.
fn save_scale(percent: u16) -> Result<(), String> {
    edit_settings(|doc| set_scale(doc, percent))
}

/// Changes `settings.toml`, the rest of the file as the user wrote it (comments kept).
pub(crate) fn edit_settings(
    change: impl FnOnce(&mut toml_edit::DocumentMut),
) -> Result<(), String> {
    // One edit at a time: the brightness is saved from another thread, an edit between a read and its write would be lost.
    static EDITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _editing = EDITING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let path = settings_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "format = 1\n".to_string(),
        Err(e) => return Err(e.to_string()),
    };
    // Only a file the app reads is changed: its sections are then tables (or missing), which the edits below index
    // into; a hand-edit mistake (`gui = 1`) is said, never a crash.
    sidestick_core::config::parse_settings(&text)
        .map_err(|e| format!("{}: {e} (fix it by hand first)", path.display()))?;
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e| format!("{e}"))?;
    change(&mut doc);
    let text = doc.to_string();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    crate::safe_write::write(&path, text).map_err(|e| e.to_string())
}

/// A section of `settings.toml` to write into, made when missing; None when the file has something else there (a
/// hand edit: `gui = []`), which is then left alone, never indexed into (toml_edit panics on that).
fn section<'a>(
    doc: &'a mut toml_edit::DocumentMut,
    name: &str,
) -> Option<&'a mut dyn toml_edit::TableLike> {
    // Made implicit: no empty `[gui]` header when only its subtables are written.
    let mut new = toml_edit::Table::new();
    new.set_implicit(true);
    doc.as_table_mut()
        .entry(name)
        .or_insert(toml_edit::Item::Table(new))
        .as_table_like_mut()
}

fn set_scale(doc: &mut toml_edit::DocumentMut, percent: u16) {
    if let Some(gui) = section(doc, "gui") {
        gui.insert("scale", toml_edit::value(i64::from(percent)));
    }
}

/// `[lights] brightness` in `settings.toml`.
pub(crate) fn set_brightness(
    doc: &mut toml_edit::DocumentMut,
    level: sidestick_core::brightness::Level,
) {
    if let Some(lights) = section(doc, "lights") {
        lights.insert("brightness", toml_edit::value(i64::from(level.get())));
    }
}

/// "Set as default" in a new action's editor: `[gui.new_actions.<kind>]`, replacing what was there.
fn set_new_style(
    doc: &mut toml_edit::DocumentMut,
    kind: &str,
    style: sidestick_core::stack_edit::NewStyle,
) {
    let mut t = toml_edit::Table::new();
    t["how"] = toml_edit::value(style.how.name());
    t["inverted"] = toml_edit::value(style.inverted);
    t["presses"] = toml_edit::value(style.presses.name());
    let Some(gui) = section(doc, "gui") else {
        return;
    };
    let all = gui.entry("new_actions").or_insert(toml_edit::table());
    if let Some(all) = all.as_table_mut() {
        all.set_implicit(true);
        all.insert(kind, toml_edit::Item::Table(t));
    }
}

/// Whether a window there could be dragged back: a point of its title bar, at its left, its middle or its right
/// (40 points in), is on a monitor. Not just one pixel of the window (its title bar could be off the screen, no way to
/// grab it). Its place is in the GUI's points: the system's DPI and the UI scale make them pixels (near enough: a
/// monitor with a DPI of its own shifts it a little).
fn on_a_monitor(p: sidestick_core::config::WindowPlace, zoom: f32) -> bool {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint};
    use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
    // SAFETY: no arguments; it only reads the system's DPI.
    let dpi = unsafe { GetDpiForSystem() };
    let k = zoom * dpi as f32 / 96.0;
    let px = |v: f32| (v * k).round() as i32;
    let (x, width) = (p.x as f32, p.width as f32);
    // The title bar's middle, about 15 points under the window's top (the native one is about 30).
    let y = px(p.y as f32 + 15.0);
    let inset = 40.0_f32.min(width / 2.0);
    [x + inset, x + width / 2.0, x + width - inset]
        .into_iter()
        .any(|at| {
            let point = POINT { x: px(at), y };
            // SAFETY: a point by value; a null result means no monitor.
            !unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONULL) }.is_null()
        })
}

/// `[gui] live_window` or `main_window` `= { x, y, width, height }` (`maximized = true` when it was), replacing what
/// was there.
fn set_window(doc: &mut toml_edit::DocumentMut, key: &str, p: sidestick_core::config::WindowPlace) {
    let mut t = toml_edit::InlineTable::new();
    t.insert("x", i64::from(p.x).into());
    t.insert("y", i64::from(p.y).into());
    t.insert("width", i64::from(p.width).into());
    t.insert("height", i64::from(p.height).into());
    if p.maximized {
        t.insert("maximized", true.into());
    }
    if let Some(gui) = section(doc, "gui") {
        gui.insert(key, toml_edit::value(t));
    }
}

/// A choice of the big overlay's Settings or App signals tab, in `[gui]` (an inline table as the app writes it, or not).
fn set_gui_choice(doc: &mut toml_edit::DocumentMut, choice: &sidestick_gui::model::GuiChoice) {
    use sidestick_core::config::Drawing;
    use sidestick_gui::model::GuiChoice;
    let Some(gui) = section(doc, "gui") else {
        return;
    };
    match choice {
        GuiChoice::Drawing(d) => {
            let name = match d {
                Drawing::Gpu => "gpu",
                Drawing::Dx12 => "dx12",
                Drawing::Cpu => "cpu",
            };
            gui.insert("drawing", toml_edit::value(name));
        }
        GuiChoice::GpuPriority(on) => {
            gui.insert("gpu_priority", toml_edit::value(*on));
        }
        GuiChoice::HoldKey(key) => {
            gui.insert("hold_key", toml_edit::value(key.as_str()));
        }
        GuiChoice::CheckAtStart(on) => {
            gui.insert("check_at_start", toml_edit::value(*on));
        }
        GuiChoice::SkipUpdate(version) => {
            gui.insert("skip_update", toml_edit::value(version.as_str()));
        }
    }
}

/// Whether SideStick opens On and in the tray: `asked` on the command line, or `saved` in the settings (not during first run).
/// Never right after an update, done or failed: the window, Off.
fn opens(asked: (bool, bool), saved: (bool, bool), first_run: bool, updated: bool) -> (bool, bool) {
    match updated {
        true => (false, false),
        false => (
            asked.0 || (saved.0 && !first_run),
            asked.1 || (saved.1 && !first_run),
        ),
    }
}

/// The opening words of this version don't show again.
fn save_version_seen(version: &str) {
    if let Err(e) = edit_settings(|doc| {
        if let Some(gui) = section(doc, "gui") {
            gui.insert("last_version_seen", toml_edit::value(version));
        }
    }) {
        crate::session_log::quiet(&format!("gui: version seen not saved: {e}"));
    }
}

/// Our releases page.
fn open_releases() {
    open_page(sidestick_gui::addon_words::RELEASES);
}

fn open_page(address: &str) {
    if let Err(why) = crate::doctor::open_link(address) {
        crate::session_log::note(&format!("gui: {address} didn't open: {why}"));
    }
}

/// The default times changed (the big overlay's Settings): `[times]`, each that isn't the app's own; one back to it goes, its
/// line too, unless the file already says that number. The others' lines aren't looked at: one may be newer than what the app
/// read.
fn set_times(
    doc: &mut toml_edit::DocumentMut,
    changed: &[(sidestick_core::times::TimeOf, Duration)],
) {
    let Some(table) = section(doc, "times") else {
        return;
    };
    for &(of, time) in changed {
        let ms = i64::try_from(time.as_millis()).unwrap_or(i64::MAX);
        let said = table.get(of.key()).and_then(toml_edit::Item::as_integer);
        if said == Some(ms) {
            continue;
        }
        if time == of.built_in() {
            table.remove(of.key());
        } else {
            table.insert(of.key(), toml_edit::value(ms));
        }
    }
}

/// The startup choices (the big overlay's Settings, Startup; the tray's menu): `[gui] start_on`, `start_in_tray` and
/// `tray`.
fn set_startup(doc: &mut toml_edit::DocumentMut, s: sidestick_gui::model::Startup) {
    if let Some(gui) = section(doc, "gui") {
        gui.insert("start_on", toml_edit::value(s.start_on));
        gui.insert("start_in_tray", toml_edit::value(s.start_in_tray));
        gui.insert("tray", toml_edit::value(s.tray));
    }
}

/// First run over: `[doctor] first_run_done = true`; `later`: `checkup = "later"` too.
fn set_first_run_done(doc: &mut toml_edit::DocumentMut, later: bool) {
    if let Some(doctor) = section(doc, "doctor") {
        doctor.insert("first_run_done", toml_edit::value(true));
        if later {
            // Its old name goes: both keys would be a duplicate field.
            doctor.remove("full_check");
            doctor.insert("checkup", toml_edit::value("later"));
        }
    }
}

/// The checkup ran: `[doctor] checkup = "done"`, its old key `full_check` dropped (both at once don't read).
fn set_checkup_done(doc: &mut toml_edit::DocumentMut) {
    if let Some(doctor) = section(doc, "doctor") {
        doctor.remove("full_check");
        doctor.insert("checkup", toml_edit::value("done"));
    }
}

/// An LED model asked: added to `[doctor] led_asked`, once.
/// An unknown LED model asked, answered either way: kept for this launch and in `settings.toml [doctor] led_asked`.
fn led_asked(vid: u16, pid: u16) {
    crate::doctor::keep_led_asked(vid, pid);
    if let Err(e) = edit_settings(|doc| add_led_asked(doc, vid, pid)) {
        crate::session_log::quiet(&format!("gui: LED model asked, not saved: {e}"));
    }
}

/// The share's text to the clipboard: whether it got there (why not, in the session log).
fn share_copy(text: &str) -> bool {
    match crate::clipboard::copy(text) {
        Ok(()) => true,
        Err(e) => {
            crate::session_log::note(&format!("gui: share not copied: {e}"));
            false
        }
    }
}

fn add_led_asked(doc: &mut toml_edit::DocumentMut, vid: u16, pid: u16) {
    let Some(doctor) = section(doc, "doctor") else {
        return;
    };
    let model = sidestick_core::config::led_model(vid, pid);
    let item = doctor
        .entry("led_asked")
        .or_insert(toml_edit::value(toml_edit::Array::new()));
    if let Some(list) = item.as_array_mut()
        && !list.iter().any(|v| v.as_str() == Some(model.as_str()))
    {
        list.push(model);
    }
}

/// A tip seen: added to `[gui] tips_seen`, once.
fn add_tip(doc: &mut toml_edit::DocumentMut, tip: &str) {
    let Some(gui) = section(doc, "gui") else {
        return;
    };
    let seen = gui
        .entry("tips_seen")
        .or_insert(toml_edit::value(toml_edit::Array::new()));
    if let Some(list) = seen.as_array_mut()
        && !list.iter().any(|v| v.as_str() == Some(tip))
    {
        list.push(tip);
    }
}

/// A vJoy device left alone or not: `[vjoy] leave_alone`, in number order, once (DESIGN.md "vJoy control", 7).
fn set_leave_alone(doc: &mut toml_edit::DocumentMut, id: u8, on: bool) {
    let Some(vjoy) = section(doc, "vjoy") else {
        return;
    };
    let item = vjoy
        .entry("leave_alone")
        .or_insert(toml_edit::value(toml_edit::Array::new()));
    let Some(list) = item.as_array_mut() else {
        return;
    };
    let mut ids: Vec<i64> = list
        .iter()
        .filter_map(toml_edit::Value::as_integer)
        .collect();
    ids.retain(|&n| n != i64::from(id));
    if on {
        ids.push(i64::from(id));
    }
    ids.sort_unstable();
    *list = ids.into_iter().collect();
}

/// One of the LED canvas's edits, for its Ctrl+Z: the device's (the bindings to go back to, and the profiles
/// edited with them) or the profile's (its own history holds it).
enum CanvasStep {
    Device {
        bindings: Box<sidestick_core::bindings::Bindings>,
        files: Vec<std::path::PathBuf>,
        /// The LED presets' and app signals' files the edit rewrote (G17): Ctrl+Z puts them back, Ctrl+Y again.
        written: crate::file_undo::FilesStep,
    },
    Profile,
}

#[cfg(test)]
fn with(text: &str, change: impl FnOnce(&mut toml_edit::DocumentMut)) -> String {
    let mut doc: toml_edit::DocumentMut = text.parse().unwrap();
    change(&mut doc);
    doc.to_string()
}

/// Profiles change while Off or On (On is live editing), not while switching.
fn editable(running: bool, engine: &EngineSide) -> bool {
    !running || engine.state() == EngineState::On
}

/// An add-on's zip, checked, put in place and said (its question answered, or its download done). True: it's in place.
fn put_addon(
    picked: &crate::addon_zip::Picked,
    on: bool,
    home: &mut Home,
    doctor: &mut crate::doctor::Watch,
    engine: &EngineSide,
) -> bool {
    let done = match on {
        true => Err("switched on meanwhile: switch off first".to_string()),
        false => crate::addon_zip::put(picked, &crate::addons::folder(), crate::addons::recycle),
    };
    match done {
        Ok(left) => {
            for old in left {
                crate::session_log::note(&format!(
                    "add-ons: the old one didn't go to the Recycle Bin, it's in {}",
                    old.display()
                ));
            }
            home.addons_changed();
            doctor.again();
            use sidestick_core::game::install::Plan;
            engine.notice(Notice::AddonPlaced {
                signature: picked.signature.clone(),
                name: picked.ask.name.clone(),
                version: picked.ask.version.clone(),
                how: match picked.ask.plan {
                    Plan::Change { how, .. } => Some(how),
                    _ => None,
                },
            });
            true
        }
        Err(why) => {
            engine.notice(Notice::AddonNotPlaced { why });
            false
        }
    }
}

/// What Windows' Open or Save dialog is open for (DESIGN.md "Files, storage and import / export").
enum Picking {
    /// "Export…" on this profile (its place in the list).
    Export(usize),
    /// "+ New" › "Import…".
    Import,
    /// Settings' "Restore…".
    Restore,
    /// Settings' "Add or update an add-on…".
    Addon,
    /// "Find it…" on this add-on: the file it needs (its name: the picked one must be it).
    Needs(sidestick_core::input::DeviceId, String),
    /// "A picture of yours…" in a Screen's window.
    Picture,
}

/// The import, its ties answered: written, then said (the devices missing here named); the new profile is selected.
fn import_now(
    pending: &crate::transfer::Pending,
    picks: &std::collections::BTreeMap<
        sidestick_core::input::DeviceId,
        Option<sidestick_core::input::DeviceId>,
    >,
    bindings: &Path,
    home: &mut Home,
    engine: &EngineSide,
) {
    match crate::transfer::apply_import(pending, picks, bindings) {
        Ok(done) => {
            home.succeeded();
            crate::session_log::note(&format!(
                "import: \"{}\" into {} ({} found, {} missing, {} presets reused, {} renamed, game links left out: {:?})",
                done.name,
                done.file.display(),
                done.found.len(),
                done.missing.len(),
                done.reused,
                done.renamed.len(),
                done.unlinked
            ));
            engine.notice(Notice::ProfileImported {
                name: done.name,
                missing: done.missing,
            });
        }
        Err(e) => engine.notice(Notice::EditRefused { why: e }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mode switch with a Screen's window open: the view keeps the modes it was built on, a stack of the new mode's never under it.
    #[test]
    fn a_held_view_keeps_the_modes_it_was_built_on() {
        use sidestick_core::profile::ItemId;
        let (default, combat) = (vec![ItemId(0)], vec![ItemId(1), ItemId(0)]);
        let live = Look {
            live: true,
            ..Look::default()
        };
        let held = Look { held: true, ..live };
        let picked = Look::default();
        let at = |look, on, same| modes_for(look, on, same, &combat, default.clone());
        assert_eq!(at(live, true, true), combat);
        assert_eq!(at(held, true, true), default);
        assert_eq!(at(held, false, true), default, "switched off meanwhile");
        assert_eq!(at(held, true, false), combat, "another profile");
        assert_eq!(at(live, false, true), []);
        assert_eq!(at(picked, true, true), []);
    }

    /// Whatever the settings and the command line ask: a new version never takes the controls by itself.
    #[test]
    fn right_after_an_update_it_opens_off_in_its_window() {
        let all = (true, true);
        let none = (false, false);
        for first_run in [false, true] {
            assert_eq!(opens(all, all, first_run, true), none);
        }
        assert_eq!(opens(none, all, false, false), all);
        assert_eq!(opens(none, all, true, false), none, "first run: the doctor");
        assert_eq!(opens(all, none, true, false), all, "asked by hand");
        assert_eq!(opens(none, none, false, false), none);
    }

    #[test]
    fn the_updates_choices_are_saved() {
        use sidestick_gui::model::GuiChoice;
        let out = with("format = 1\n", |d| {
            set_gui_choice(d, &GuiChoice::CheckAtStart(true));
            set_gui_choice(d, &GuiChoice::SkipUpdate("0.9.2".into()));
        });
        let gui = sidestick_core::config::parse_settings(&out).unwrap().gui;
        assert!(gui.check_at_start, "{out}");
        assert_eq!(gui.skip_update.as_deref(), Some("0.9.2"));
    }

    /// A section of the wrong type (a hand edit) is left as it is, never a panic.
    #[test]
    fn a_section_of_the_wrong_type_is_left_alone() {
        let text = "format = 1
gui = 1
vjoy = []
";
        let out = with(text, |d| {
            set_scale(d, 125);
            add_tip(d, "tip");
            set_leave_alone(d, 2, true);
            set_new_style(
                d,
                "button",
                sidestick_core::stack_edit::NewStyle {
                    how: sidestick_core::stack_edit::StyleHow::Toggle,
                    inverted: false,
                    presses: sidestick_core::stack_edit::Presses::Short,
                },
            );
        });
        assert_eq!(out, text);
        // A missing section is made.
        let out = with(
            "format = 1
",
            |d| set_leave_alone(d, 2, true),
        );
        let settings = sidestick_core::config::parse_settings(&out).unwrap();
        assert!(settings.vjoy.leave_alone.contains(&2), "{out}");
    }

    #[test]
    fn the_brightness_is_saved_beside_the_rest() {
        use sidestick_core::brightness::Level;
        let out = with("format = 1\n\n[gui]\nscale = 120 # mine\n", |d| {
            set_brightness(d, Level::from(3));
        });
        assert!(out.contains("scale = 120 # mine"), "{out}");
        let read = |t: &str| sidestick_core::config::parse_settings(t).unwrap().lights;
        assert_eq!(read(&out).brightness.get(), 3);
        let out = with(&out, |d| set_brightness(d, Level::FULL));
        assert_eq!(read(&out).brightness, Level::FULL);
    }

    #[test]
    fn the_controller_is_restarted_unless_it_crashed_within_the_last_minute() {
        let t0 = Instant::now();
        let s = Duration::from_secs;
        let mut r = RestartOnce::default();
        assert!(r.crashed(t0));
        // A second within 60 s: Off.
        assert!(!r.crashed(t0 + s(59)));
        // Spread out, each is restarted (the minute counts from the last one).
        let mut r = RestartOnce::default();
        assert!(r.crashed(t0));
        assert!(r.crashed(t0 + s(60)));
        assert!(r.crashed(t0 + s(125)));
    }

    #[test]
    fn the_default_times_land_in_their_section_and_go_with_the_apps_own() {
        use sidestick_core::times::{TimeOf, Times};
        use std::time::Duration;
        let read = |t: &str| sidestick_core::config::parse_settings(t).unwrap().times;
        let mut times = Times::default();
        times.set(TimeOf::LongPress, Duration::from_millis(450));
        times.set(TimeOf::StepEvery, Duration::from_millis(60));
        // The user's own line kept, with its words; a time of the file only too.
        let text = "format = 1\n\n[times]\nmacro_wait_ms = 200 # as the app\nstep_every_ms = 60\n";
        let from = |before: &Times, after: &Times| after.changed_from(before);
        let out = with(text, |d| set_times(d, &from(&Times::default(), &times)));
        assert_eq!(read(&out), times, "{out}");
        assert!(out.contains("macro_wait_ms = 200 # as the app"), "{out}");
        assert!(!out.contains("strip_ms"), "only what's changed: {out}");
        let back = with(&out, |d| set_times(d, &from(&times, &Times::default())));
        assert_eq!(read(&back), Times::default(), "{back}");
        assert!(!back.contains("long_press_ms"), "{back}");
        let none = with("format = 1\n", |d| set_times(d, &[]));
        assert_eq!(none, "format = 1\n", "nothing to say, nothing written");
    }

    /// Typed in the file with the app open, so not read yet.
    #[test]
    fn a_time_edited_by_hand_outlives_a_change_in_the_window() {
        use sidestick_core::times::TimeOf;
        let text = "format = 1\n\n[times]\naxis_handover_ms = 300 # softer\n";
        let long = (TimeOf::LongPress, Duration::from_millis(450));
        let out = with(text, |d| set_times(d, &[long]));
        assert!(out.contains("axis_handover_ms = 300 # softer"), "{out}");
        assert!(out.contains("long_press_ms = 450"), "{out}");
    }

    #[test]
    fn the_settings_overlays_choices_land_in_an_inline_gui_table() {
        use sidestick_core::config::Drawing;
        use sidestick_gui::model::GuiChoice;
        let text = "format = 1\ngui = { scale = 125, language = \"fr\" }\n";
        let out = with(text, |d| {
            set_gui_choice(d, &GuiChoice::Drawing(Drawing::Dx12))
        });
        let out = with(&out, |d| set_gui_choice(d, &GuiChoice::GpuPriority(false)));
        let out = with(&out, |d| {
            set_gui_choice(d, &GuiChoice::HoldKey("Ctrl+Alt+H".into()))
        });
        let settings = sidestick_core::config::parse_settings(&out).unwrap();
        assert_eq!(settings.gui.drawing, Drawing::Dx12, "{out}");
        assert!(!settings.gui.gpu_priority, "{out}");
        assert_eq!(settings.gui.hold_key, "Ctrl+Alt+H", "{out}");
        assert_eq!(settings.gui.scale, 125, "{out}");
        assert_eq!(settings.gui.language.as_deref(), Some("fr"), "{out}");
        // Saved again: changed, not added twice.
        let again = with(&out, |d| {
            set_gui_choice(d, &GuiChoice::Drawing(Drawing::Cpu))
        });
        assert_eq!(again.matches("drawing").count(), 1, "{again}");
    }

    #[test]
    fn the_scale_is_saved_and_the_rest_kept() {
        let text = "format = 1\n# my comment\n[notifications]\nsound = false\n";
        let out = with(text, |d| set_scale(d, 125));
        assert!(
            out.contains("# my comment") && out.contains("sound = false"),
            "{out}"
        );
        let settings = sidestick_core::config::parse_settings(&out).unwrap();
        assert_eq!(settings.gui.scale, 125);
        // Saved again: changed, not added twice.
        let again = with(&out, |d| set_scale(d, 150));
        assert_eq!(again.matches("scale").count(), 1, "{again}");
    }

    #[test]
    fn the_live_windows_place_is_written_then_replaced() {
        use sidestick_core::config::WindowPlace;
        let first = WindowPlace {
            x: -1800,
            y: 40,
            width: 460,
            height: 520,
            maximized: false,
        };
        let moved = WindowPlace {
            x: 200,
            y: 90,
            width: 500,
            height: 600,
            maximized: false,
        };
        let out = with("format = 1\n# mine\n[gui]\nscale = 125\n", |d| {
            set_window(d, "live_window", first)
        });
        let out = with(&out, |d| set_window(d, "live_window", moved));
        let settings = sidestick_core::config::parse_settings(&out).unwrap();
        assert_eq!(settings.gui.live_window, Some(moved), "{out}");
        assert_eq!(settings.gui.scale, 125);
        assert!(out.contains("# mine"), "the user's comments stay: {out}");
        assert_eq!(out.matches("live_window").count(), 1, "{out}");
    }

    #[test]
    fn the_main_windows_place_is_written_maximized_too() {
        use sidestick_core::config::WindowPlace;
        let place = WindowPlace {
            x: 300,
            y: 120,
            width: 1200,
            height: 760,
            maximized: true,
        };
        let out = with("format = 1\n[gui]\nscale = 100\n", |d| {
            set_window(d, "main_window", place)
        });
        let settings = sidestick_core::config::parse_settings(&out).unwrap();
        assert_eq!(settings.gui.main_window, Some(place), "{out}");
        assert_eq!(settings.gui.live_window, None, "{out}");
    }

    #[test]
    fn a_vjoy_device_left_alone_is_saved_once_in_order() {
        let out = with("format = 1\n", |doc| {
            set_leave_alone(doc, 3, true);
            set_leave_alone(doc, 1, true);
            set_leave_alone(doc, 3, true);
        });
        let settings = sidestick_core::config::parse_settings(&out).unwrap();
        assert_eq!(settings.vjoy.leave_alone, [1, 3], "{out}");
        let out = with(&out, |doc| set_leave_alone(doc, 1, false));
        let settings = sidestick_core::config::parse_settings(&out).unwrap();
        assert_eq!(settings.vjoy.leave_alone, [3], "{out}");
    }

    #[test]
    fn tips_seen_are_added_once() {
        let out = with(
            "format = 1
",
            |d| add_tip(d, "switch"),
        );
        let out = with(&out, |d| add_tip(d, "cards"));
        let out = with(&out, |d| add_tip(d, "switch"));
        let settings = sidestick_core::config::parse_settings(&out).unwrap();
        assert_eq!(settings.gui.tips_seen, ["switch", "cards"], "{out}");
    }

    #[test]
    fn a_default_style_is_saved_and_reads_back() {
        use sidestick_core::stack_edit::{NewStyle, Presses, StyleHow};
        let toggle = NewStyle {
            how: StyleHow::Toggle,
            inverted: true,
            presses: Presses::Short,
        };
        let out = with(
            "format = 1
[gui]
scale = 120
",
            |d| set_new_style(d, "key", toggle),
        );
        let out = with(&out, |d| add_tip(d, "zone"));
        let settings = sidestick_core::config::parse_settings(&out).unwrap();
        assert_eq!(settings.gui.new_actions["key"], toggle, "{out}");
        assert_eq!(settings.gui.scale, 120);
    }
}
