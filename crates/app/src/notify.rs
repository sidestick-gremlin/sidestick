//! Notifications in the CLI (DESIGN.md "Notifications, as built"): the engine's typed notices worded in English
//! on the console and in the session log, repeats merged ("×3", N4), and red flags' sounds in game.
//!
//! - Sounds are Windows' own (its sound scheme: the user can change them there), played by a worker thread of
//!   their own: the main loop only drops a cue in a channel, it never waits for a sound.
//! - `settings.toml` (`%APPDATA%\SideStick\settings.toml`) turns sounds off, all of them or per kind.

use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use sidestick_core::config::{Settings, parse_settings};
use sidestick_core::input::DeviceId;
use sidestick_core::notice::{
    Cue, Helper, Notice, NoticeKind, RepeatHow, Repeats, Router, StopCause, Unreached,
};
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_NODEFAULT, SND_SYNC};

use crate::profiles::app_dir;
use crate::session_log;

pub fn settings_path() -> PathBuf {
    app_dir().join("settings.toml")
}

/// The settings: the defaults without a file; a file with a mistake stops the start (not the game).
pub fn load_settings() -> Result<Settings, String> {
    let path = settings_path();
    match fs::read_to_string(&path) {
        Ok(text) => parse_settings(&text).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// The notices of one update, worded, merged and routed when [`Notifier::flush`] runs (once the update knows
/// whether the game is in front: a profile switch comes with its game).
pub struct Notifier {
    pending: Vec<Notice>,
    repeats: Repeats,
    router: Router,
    sounds: Sounds,
}

impl Notifier {
    pub fn new(settings: &Settings) -> Self {
        Self {
            pending: Vec::new(),
            repeats: Repeats::default(),
            router: Router::new(settings.notifications.clone()),
            sounds: Sounds::start(
                settings
                    .notifications
                    .cue_for(NoticeKind::AppCrashed)
                    .is_some(),
            ),
        }
    }

    /// `run` wrote to this LED interface: the notifier hands it back after a crash (G1).
    pub fn leds_touched(&mut self, path: String) {
        self.sounds.send(Message::Leds(path));
    }

    pub fn push(&mut self, notice: Notice) {
        self.pending.push(notice);
    }

    /// A plain line was printed: the next notice starts a line of its own.
    pub fn interrupted(&mut self) {
        self.repeats.interrupted();
    }

    /// Prints and logs the pending notices, and plays their cues (`in_game`: the active profile's game is in
    /// front, or the profile is linked to none; `now`: time since the start).
    pub fn flush(&mut self, in_game: bool, now: Duration, label: impl Fn(DeviceId) -> String) {
        self.sounds.in_game(in_game);
        for notice in std::mem::take(&mut self.pending) {
            let text = words(&notice, &label);
            session_log::note(&text);
            // A stop's typed line beside its English: the next start reads the cause from it, never the sentence
            // (DESIGN.md "The doctor" point 9, step 5). The engine's own stops and the window's, said while On.
            // The window's give-ups end the app: its last step writes theirs, once, On or Off.
            if let Notice::RunStopped { cause, .. } = &notice
                && !matches!(cause, StopCause::WindowCrashes | StopCause::WindowWontOpen)
            {
                session_log::stopped(*cause);
            }
            let n = self.repeats.count(&notice, now);
            if n > 1 {
                // Over the previous line, which is this notice's.
                crate::console::print(format!("\r\x1b[K\x1b[1A\r\x1b[K{text} (×{n})\n"));
            } else {
                crate::console::print(format!("\r\x1b[K{text}\n"));
            }
            if let Some(cue) = self.router.cue(&notice, in_game, now) {
                session_log::quiet(&format!("sound: {}", cue_name(cue)));
                self.sounds.play(cue);
            }
        }
    }
}

/// The notice in English, for the console and the log.
pub fn words(notice: &Notice, label: impl Fn(DeviceId) -> String) -> String {
    match notice {
        Notice::DeviceOffline { device, grace } => format!(
            "offline: {} (its outputs are neutral; toggles and modes kept for {} s)",
            label(*device),
            grace.as_secs()
        ),
        Notice::DeviceOnline { device, away } => {
            let away = away
                .map(|t| format!(" (back after {:.1} s)", t.as_secs_f64()))
                .unwrap_or_default();
            format!("online: {}{away}", label(*device))
        }
        Notice::AddonLost { game, why, again } => {
            let flag = if *again { "" } else { "RED FLAG: " };
            format!("{flag}{game} telemetry lost ({why:?})")
        }
        Notice::AddonTrouble {
            game,
            what,
            required,
            ..
        } => {
            let flag = if notice.level() == sidestick_core::level::Level::Red && *required {
                "RED FLAG: "
            } else {
                ""
            };
            format!("{flag}{game} telemetry: {what:?}")
        }
        Notice::DeviceGone {
            device,
            grace,
            optional,
        } => format!(
            "{}{} offline for {} s, counted as gone: its toggles are off and the modes it held have ended{}",
            if *optional { "" } else { "RED FLAG: " },
            label(*device),
            grace.as_secs(),
            if *optional {
                " (optional: the profile goes on without it)"
            } else {
                ""
            }
        ),
        Notice::StuckInMode { mode, device } => format!(
            "RED FLAG: stuck in mode \"{mode}\": only {} could switch out of it",
            label(*device)
        ),
        Notice::ProfileSwitched { profile, exe } => format!("profile: \"{profile}\" ({exe})"),
        Notice::HelperCrashed { helper, why } => {
            format!("RED FLAG: {} {why}, restarted", helper_name(*helper))
        }
        Notice::DeviceReady {
            device,
            waited,
            only_zeros,
        } => {
            if *only_zeros {
                format!(
                    "ready: {} (nothing but zeros for {} s: read as it is)",
                    label(*device),
                    waited.as_secs()
                )
            } else {
                format!(
                    "ready: {} (first report after {} ms)",
                    label(*device),
                    waited.as_millis()
                )
            }
        }
        Notice::PollingFallback { devices } => {
            let names: Vec<String> = devices.iter().map(|&d| label(d)).collect();
            format!(
                "{}: data arrives without the device signaling it, so every device is read every 1 ms from \
                 now on (as with --poll-ms 1).",
                names.join(", ")
            )
        }
        Notice::Dropouts { device, times } => format!(
            "{} dropped out {times} times this session: try another USB port or a powered hub.",
            label(*device)
        ),
        Notice::Spikes {
            device,
            axis,
            count,
        } => format!(
            "{}: {axis:?} sent {count} spikes this session (one reading far off, then straight back): its file \
             proposes \"Filter spikes\", once Off.",
            label(*device)
        ),
        Notice::GameInFront { game } => format!("focus: {game} in front"),
        Notice::GameLostFocus {
            game,
            macros_stopped,
        } => {
            let stopped = if *macros_stopped {
                ": every macro stopped"
            } else {
                ""
            };
            format!("focus: {game} lost the focus{stopped}")
        }
        Notice::ModesChanged { modes, game_state } => match game_state {
            Some(config) => format!("mode: {} (game state: {config})", modes.join(" + ")),
            None => format!("mode: {}", modes.join(" + ")),
        },
        Notice::MacroRepeating { name, how } => {
            let how = match how {
                RepeatHow::UntilPressedAgain => "until its button is pressed again".to_string(),
                RepeatHow::WhileHeld => "while its button is held".to_string(),
                RepeatHow::Times(n) => format!("{n} times"),
            };
            format!("macro \"{name}\": repeating {how}")
        }
        Notice::MacroStoppedRepeating { name } => format!("macro \"{name}\": stopped repeating"),
        Notice::WindowCrashed { file } => match file {
            Some(file) => format!(
                "the window crashed: a new one opened, the app stays as it was (crash file {})",
                crate::crash::shown(std::path::Path::new(file))
            ),
            None => "the window crashed: a new one opened, the app stays as it was".to_string(),
        },
        Notice::Setup {
            problem,
            level,
            change,
            ..
        } => {
            let said = crate::doctor::english(problem, &label);
            match (change, level) {
                (sidestick_core::setup::Change::Fixed, _) => format!("doctor: fixed: {said}"),
                (_, sidestick_core::level::Level::Red) => format!("RED FLAG: doctor: {said}"),
                _ => format!("doctor: {said}"),
            }
        }
        Notice::HoldKeyReady { key } => format!("hold inputs: {key}"),
        Notice::HoldKeyTaken { key, why } => match why {
            Some(why) => format!("hold inputs: {key} not set: {why}"),
            None => format!(
                "hold inputs: {key} is taken by another app (pick another in settings.toml, [gui] hold_key)"
            ),
        },
        Notice::LiveEditRefused { vjoy } => {
            let list: Vec<String> = vjoy.iter().map(u8::to_string).collect();
            format!(
                "edit not applied live: it drives vJoy {}, not taken when switching on (switch off and on)",
                list.join(", ")
            )
        }
        Notice::EditRefused { why } => format!("edit not made: {why}"),
        Notice::NotCopied => "not copied: another program holds the clipboard".to_string(),
        Notice::HidHideDidntOpen => "HidHide didn't open".to_string(),
        Notice::GuideDidntOpen => "the guide didn't open".to_string(),
        Notice::SetupOpen => {
            "not switched on: a device's setup is open (close it first)".to_string()
        }
        Notice::OnWithWarnings { count } => format!(
            "switched on with {count} warning(s) on the profile (open the window to see them)"
        ),
        Notice::ProfileExported { name, file } => {
            format!("profile \"{name}\" exported into {file}")
        }
        Notice::DeviceForgotten { name, copy } => {
            format!("device \"{name}\" removed for good, its safety copy in {copy}")
        }
        Notice::ProfileDeleted { name, exported } => {
            if let Some(zip) = exported {
                format!("profile \"{name}\" exported into {zip}, then deleted")
            } else {
                format!("profile \"{name}\" deleted")
            }
        }
        Notice::ProfileImported { name, missing } => match missing.is_empty() {
            true => format!("profile \"{name}\" imported"),
            false => format!(
                "profile \"{name}\" imported; not here: {}",
                missing.join(", ")
            ),
        },
        Notice::SetupBackedUp { file } => format!("the whole setup zipped into {file}"),
        Notice::SetupRestored { backup, left_out } => {
            let said = match backup {
                Some(b) => format!("setup restored; the one before is in {b}"),
                None => "setup restored".to_string(),
            };
            match left_out.is_empty() {
                true => said,
                false => format!("{said}; left out, not SideStick's: {}", left_out.join(", ")),
            }
        }
        Notice::RestoreFailed { why } => format!("not restored: {why}"),
        Notice::AppUpdated { version } => format!("SideStick updated to {version}"),
        Notice::AppNotUpdated { version, why } => format!("not updated to {version}: {why:?}"),
        Notice::AddonPlaced {
            name, version, how, ..
        } => {
            use sidestick_core::game::install::How;
            let done = match how {
                None => "added",
                Some(How::Update) => "updated",
                Some(How::Same) => "replaced",
                Some(How::Back) => "put back to an older one",
            };
            let version = version.as_deref().unwrap_or("(no version)");
            format!("add-on {name} {version} {done}")
        }
        Notice::AddonRemoved { name } => format!("add-on {name} moved to the Recycle Bin"),
        Notice::AddonNotRemoved {
            name,
            gone,
            left,
            why,
        } => format!(
            "add-on {name} not removed ({gone} folders in the Recycle Bin, {left} left): {why}"
        ),
        Notice::AddonNotPlaced { why } => format!("add-on not put in place: {why}"),
        Notice::ConditionsBroken { names } => {
            let list: Vec<String> = names.iter().map(|n| format!("\"{n}\"")).collect();
            format!(
                "conditions broken: {} gone, they read as off until fixed",
                list.join(", ")
            )
        }
        Notice::ZonesDropped { zones } => {
            let list: Vec<String> = (zones.iter())
                .map(|z| {
                    let on = match &z.on {
                        sidestick_core::notice::ZoneOn::Device(d) => label(*d),
                        sidestick_core::notice::ZoneOn::Made(m) => m.clone(),
                    };
                    format!("\"{}\" from {on}", z.name)
                })
                .collect();
            format!(
                "zone {} removed: nothing reads it any more (Ctrl+Z to undo)",
                list.join(", ")
            )
        }
        Notice::DeviceLayoutChanged { what, .. } => format!("changed: {what}"),
        Notice::DeviceReopened { device } => {
            format!("{}: new layout, reopening it", label(*device))
        }
        Notice::DeviceUsbIdChanged {
            device,
            old_pid,
            new_pid,
        } => format!(
            "{}: new USB product ID ({old_pid:04X} → {new_pid:04X}), same serial: still this device",
            label(*device)
        ),
        Notice::DeviceUnit {
            device,
            took_place,
            restored,
        } => match (took_place, restored) {
            (true, false) => format!(
                "another unit took over the place of {}: same mappings and LEDs, its axes to calibrate",
                label(*device)
            ),
            (true, true) => format!(
                "a unit used here before took over the place of {}: same mappings and LEDs, its calibration restored",
                label(*device)
            ),
            (false, _) => format!("{}: setup from before restored", label(*device)),
        },
        Notice::DeviceOtherPort { device } => format!(
            "{} is on another USB port: no serial number, but the only one of its model, so taken as the same",
            label(*device)
        ),
        Notice::DeviceToConfirm { device, candidates } => format!(
            "one like {} is plugged in ({}): it stays offline until you say which one it is, on its card or with `sidestick bind` (`sidestick list` first).",
            label(*device),
            candidates.join(", ")
        ),
        Notice::BindingsUnreadable { error, .. } => format!("bindings.toml doesn't load: {error}"),
        Notice::BindingsReadAgain => "bindings.toml loads again".to_string(),
        Notice::BindingsNotSaved { error } => format!("can't save the bindings: {error}"),
        Notice::TwinsNotMoved { file, error } => {
            format!(
                "twins named, but {file} not updated (what it keeps stayed where it was): {error}"
            )
        }
        Notice::SettingsUnreadable { error } => {
            format!("settings.toml doesn't read, the defaults meanwhile: {error}")
        }
        Notice::LedsUnreachable {
            device,
            why: Unreached::NotFound,
        } => format!(
            "can't reach the LEDs of {} now (unplugged, hidden by HidHide, or not a Virpil device): they \
             follow when it's back",
            label(*device)
        ),
        Notice::LedsUnreachable {
            device,
            why: Unreached::Ambiguous,
        } => format!(
            "LEDs of {} not driven: another device plugged in has the same USB IDs and neither has a serial, \
             so which is which isn't known (see `sidestick led list`)",
            label(*device)
        ),
        Notice::RunStopped { detail, .. } => format!("RED FLAG: run stopped: {detail}"),
    }
}

/// A helper's name in the CLI's English: "device listing".
pub(crate) fn helper_name(helper: Helper) -> &'static str {
    match helper {
        Helper::FocusWatcher => "the focus watcher",
        Helper::DeviceListing => "device listing",
        Helper::Leds => "the LED thread",
        Helper::Controller => "the window's helper",
    }
}

/// The Windows sound for a cue: the name of its event in Windows' sound scheme.
fn alias(cue: Cue) -> &'static str {
    match cue {
        Cue::Lost => "DeviceDisconnect",
        Cue::Back => "DeviceConnect",
        Cue::Alert => "SystemHand",
        Cue::Profile => "Notification.Default",
        Cue::Warning => "SystemExclamation",
    }
}

/// The cue as the user reads it (`sidestick sounds`, the session log).
pub fn cue_name(cue: Cue) -> &'static str {
    match cue {
        Cue::Lost => "a device dropped out (Windows' \"Device Disconnect\")",
        Cue::Back => "a device is back (\"Device Connect\")",
        Cue::Alert => "something is wrong (\"Critical Stop\")",
        Cue::Profile => "another profile (\"Notification\")",
        Cue::Warning => "the window crashed, the app runs on (\"Exclamation\")",
    }
}

/// Plays a cue and waits for its end. Nothing when Windows' scheme has no sound for it.
pub fn play_now(cue: Cue) {
    let name: Vec<u16> = alias(cue).encode_utf16().chain([0]).collect();
    // Safety: a valid, NUL-terminated wide string, read during the call only.
    unsafe {
        PlaySoundW(
            name.as_ptr(),
            std::ptr::null_mut(),
            SND_ALIAS | SND_SYNC | SND_NODEFAULT,
        )
    };
}

/// What `run` tells the notifier, one line each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Message {
    /// Play this cue.
    Cue(Cue),
    /// Whether the game is in front: the crash alert only plays in game, like every red flag.
    InGame(bool),
    /// Whether the crash alert is on (`settings.toml`: `sounds.app_crashed`).
    CrashAlert(bool),
    /// `run` wrote to this LED interface (its path): after a crash, the notifier gives it its own colors
    /// back (G1).
    Leds(String),
    /// This Loupedeck is held below full brightness: after a crash, its screen back to full ([`crate::dim_guard`]).
    Dim(String),
    /// `run` stops normally: no crash alert.
    Bye,
}

impl Message {
    pub(crate) fn line(&self) -> String {
        match self {
            Self::Cue(cue) => format!("cue {}", cue_word(*cue)),
            Self::InGame(on) => format!("in_game {}", u8::from(*on)),
            Self::CrashAlert(on) => format!("crash_alert {}", u8::from(*on)),
            Self::Leds(path) => format!("leds {path}"),
            Self::Dim(path) => format!("dim {path}"),
            Self::Bye => "bye".into(),
        }
    }

    fn parse(line: &str) -> Option<Self> {
        let (word, value) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        match (word, value) {
            ("cue", v) => [Cue::Lost, Cue::Back, Cue::Alert, Cue::Profile, Cue::Warning]
                .into_iter()
                .find(|&c| cue_word(c) == v)
                .map(Self::Cue),
            ("in_game", v) => Some(Self::InGame(v == "1")),
            ("crash_alert", v) => Some(Self::CrashAlert(v == "1")),
            ("leds", path) if !path.is_empty() => Some(Self::Leds(path.to_string())),
            ("dim", path) if !path.is_empty() => Some(Self::Dim(path.to_string())),
            ("bye", "") => Some(Self::Bye),
            _ => None,
        }
    }
}

fn cue_word(cue: Cue) -> &'static str {
    match cue {
        Cue::Lost => "lost",
        Cue::Back => "back",
        Cue::Alert => "alert",
        Cue::Profile => "profile",
        Cue::Warning => "warning",
    }
}

/// `sidestick notifier` (hidden): the notifier `run` starts (DESIGN.md "Notifications, as built").
/// Plays the cues `run` sends on standard input. When the pipe closes without a `bye`, `run` died (a panic, a
/// hard crash, killed): it plays the alert if the game was in front, then ends. Nothing to clean up in `run`:
/// a process that died can't say anything, so the silence itself is the message.
pub fn notifier_main() {
    let mut in_game = false;
    let mut crash_alert = true;
    let mut leds: Vec<String> = Vec::new();
    let mut dim: Vec<String> = Vec::new();
    for line in io::stdin().lines() {
        let Ok(line) = line else { break };
        match Message::parse(&line) {
            Some(Message::Cue(cue)) => play_now(cue),
            Some(Message::InGame(on)) => in_game = on,
            Some(Message::CrashAlert(on)) => crash_alert = on,
            Some(Message::Leds(path)) => leds.push(path),
            Some(Message::Dim(path)) => dim.push(path),
            Some(Message::Bye) => return,
            None => {}
        }
    }
    crate::dim_guard::hand_back(&dim);
    // The LEDs `run` drove get their own colors back (G1): only those, found by their path. First: the alert
    // plays to its end (a second or two), the LEDs shouldn't wait for it.
    if !leds.is_empty() {
        crate::led_thread::reset_interfaces(&leds);
        crate::led_thread::clear_marker();
    }
    if in_game && crash_alert {
        play_now(Cue::Alert);
    }
}

/// Sends cues to the notifier from a worker thread of its own, so the main loop never waits on the
/// pipe. Without the notifier (it couldn't start, or died), the worker plays the cues itself.
/// Dropping it says `bye` (a normal stop), except while a panic unwinds: then the notifier plays the alert.
struct Sounds {
    tx: Option<Sender<Message>>,
    thread: Option<JoinHandle<()>>,
    in_game: Option<bool>,
}

impl Sounds {
    fn start(crash_alert: bool) -> Self {
        let mut child = spawn_notifier();
        if child.is_none() {
            session_log::quiet("sounds: the notifier didn't start, sounds played by run itself");
        }
        let (tx, rx) = mpsc::channel::<Message>();
        let thread = thread::Builder::new()
            .name("sounds".into())
            .spawn(move || {
                for message in rx {
                    let sent = child
                        .as_mut()
                        .and_then(|c| c.stdin.as_mut())
                        .is_some_and(|pipe| {
                            writeln!(pipe, "{}", message.line())
                                .and_then(|()| pipe.flush())
                                .is_ok()
                        });
                    if !sent {
                        if child.take().is_some() {
                            session_log::quiet(
                                "sounds: the notifier is gone, sounds played by run",
                            );
                        }
                        if let Message::Cue(cue) = &message {
                            play_now(*cue);
                        }
                    }
                }
                // Closing the pipe: after a `bye`, the notifier ends; without one, it plays the crash alert.
                drop(child);
            })
            .ok();
        let sounds = Self {
            tx: thread.is_some().then_some(tx),
            thread,
            in_game: None,
        };
        sounds.send(Message::CrashAlert(crash_alert));
        sounds
    }

    fn send(&self, message: Message) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(message);
        }
    }

    /// Never waits.
    fn play(&mut self, cue: Cue) {
        self.send(Message::Cue(cue));
    }

    /// Tells the notifier when it changes.
    fn in_game(&mut self, on: bool) {
        if self.in_game != Some(on) {
            self.in_game = Some(on);
            self.send(Message::InGame(on));
        }
    }
}

impl Drop for Sounds {
    fn drop(&mut self) {
        if !thread::panicking() {
            self.send(Message::Bye);
        }
        self.tx = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// This exe again, as `notifier`: no window, and in a process group of its own so Ctrl+C in `run`'s console
/// doesn't reach it (Ctrl+C is a normal stop: `run` says `bye` itself).
///
/// And out of `run`'s job, when the job allows it: a terminal that ends a whole job when its window or tab
/// closes (some do) would kill the notifier with `run`, and the LEDs
/// would stay ours (G1). If the job doesn't allow it, started as before, inside it.
pub(crate) fn spawn_notifier() -> Option<std::process::Child> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use windows_sys::Win32::System::Threading::{
        CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW,
    };
    let exe = std::env::current_exe().ok()?;
    let spawn = |flags: u32| {
        Command::new(&exe)
            .arg("notifier")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(flags)
            .spawn()
    };
    let flags = CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP;
    match spawn(flags | CREATE_BREAKAWAY_FROM_JOB) {
        Ok(child) => Some(child),
        // The job forbids it (access denied): inside the job, as before.
        Err(_) => {
            session_log::quiet("sounds: the notifier couldn't leave run's job, it ends with it");
            spawn(flags).ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_survive_the_pipe() {
        for m in [
            Message::Cue(Cue::Lost),
            Message::Cue(Cue::Back),
            Message::Cue(Cue::Alert),
            Message::Cue(Cue::Profile),
            Message::Cue(Cue::Warning),
            Message::InGame(true),
            Message::InGame(false),
            Message::CrashAlert(false),
            Message::Leds(r"\\?\hid#vid_3344&pid_0196&mi_01#8&5a6b7c8&0&0001#{4d1e55b2}".into()),
            Message::Dim(r"\\?\usb#vid_2ec2&pid_0004&mi_00#9&3a4b5c6d&0&0000#{86e0d1e0}".into()),
            Message::Bye,
        ] {
            let line = m.line();
            assert_eq!(Message::parse(&line), Some(m), "{line}");
        }
        assert_eq!(Message::parse("cue boom"), None);
        assert_eq!(Message::parse("hello"), None);
    }
}
