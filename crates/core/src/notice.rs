//! Notifications (DESIGN.md "Notifications"): what the engine tells the user, as typed notices, never as
//! sentences. The CLI words them in English; the GUI and the overlay will word them from their translation
//! files.
//!
//! - Each notice has a [`Level`] (DESIGN.md GUI "Levels"): its color, shape, toast and stickiness.
//! - Each kind has a default route: red flags (what the controls do changed *right now*: a device lost or back,
//!   another profile, a crash) get a sound [`Cue`] in game, the rest only the console and the log. The user
//!   changes it per kind in `settings.toml` ([`NotificationSettings`]).
//! - [`Router`] decides, for one notice, whether a cue plays; [`Repeats`] merges the same notice repeated in a
//!   short time into one line ("×3", EDGE_CASES N4).

use std::collections::BTreeMap;
use std::time::Duration;

use serde::Deserialize;

use crate::check::Check;
use crate::input::DeviceId;
use crate::level::Level;
use crate::setup::{AddonProblem, Change, Problem, Subject};

/// Which part of the app a [`Notice::HelperCrashed`] is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Helper {
    FocusWatcher,
    DeviceListing,
    Leds,
    /// The window's helper thread (the GUI's controller): restarted after a crash, the engine switched off first.
    Controller,
}

impl Helper {
    /// Every helper, for the tests.
    pub const ALL: [Helper; 4] = [
        Helper::FocusWatcher,
        Helper::DeviceListing,
        Helper::Leds,
        Helper::Controller,
    ];
}

/// Why `run` stopped by itself, for [`Notice::RunStopped`] (DESIGN.md "The doctor" point 9, step 5): typed, so the
/// GUI words it from its translation files and the next start reads it back from the session log ([`Self::token`]),
/// never from an English sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopCause {
    // A new cause: its token, and a place in [`Self::ALL`] (the token tests only see what's listed there).
    /// A helper crashed again within a minute of its restart.
    HelperTwice(Helper),
    /// Writing to vJoy failed (vJoy stopped answering).
    VJoyWrite,
    /// The window crashed too many times in a short while: the app stops, to be safe.
    WindowCrashes,
    /// A new window couldn't open, after every wait: the app stops, to be safe.
    WindowWontOpen,
}

impl StopCause {
    /// What starts the session log's line for a stop: `stopped: <token>`.
    pub const LOG_PREFIX: &'static str = "stopped: ";

    /// Every cause, for the tests and the GUI's wording check.
    pub const ALL: [StopCause; 7] = [
        StopCause::HelperTwice(Helper::FocusWatcher),
        StopCause::HelperTwice(Helper::DeviceListing),
        StopCause::HelperTwice(Helper::Leds),
        StopCause::HelperTwice(Helper::Controller),
        StopCause::VJoyWrite,
        StopCause::WindowCrashes,
        StopCause::WindowWontOpen,
    ];

    /// The cause's name in the session log, stable across versions: an old log must read the same. Never changed
    /// once released, only added to.
    pub fn token(self) -> &'static str {
        match self {
            Self::HelperTwice(Helper::FocusWatcher) => "focus_watcher_twice",
            Self::HelperTwice(Helper::DeviceListing) => "device_listing_twice",
            Self::HelperTwice(Helper::Leds) => "leds_twice",
            Self::HelperTwice(Helper::Controller) => "controller_twice",
            Self::VJoyWrite => "vjoy_write",
            Self::WindowCrashes => "window_crashes",
            Self::WindowWontOpen => "window_wont_open",
        }
    }

    /// The cause a token names. `None` for a token we don't know (a log from a newer version): the reader says
    /// "something went wrong", never an error.
    pub fn from_token(token: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.token() == token)
    }

    /// The session log's line for this stop (without its time).
    pub fn log_line(self) -> String {
        format!("{}{}", Self::LOG_PREFIX, self.token())
    }

    /// A session log line's text (its time taken off) read back: `None` when it isn't a stop line, `Some(None)` for
    /// a stop whose cause this version doesn't know.
    pub fn from_log_line(text: &str) -> Option<Option<Self>> {
        let token = text.strip_prefix(Self::LOG_PREFIX)?;
        Some(Self::from_token(token.trim()))
    }
}

/// Why a device's LEDs aren't driven, for [`Notice::LedsUnreachable`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unreached {
    /// Unplugged, hidden by HidHide, not bound, or not a device whose LEDs we know.
    NotFound,
    /// Several plugged-in devices have its USB IDs and none has a serial: which one is it isn't known.
    Ambiguous,
}

/// How a repeating macro stops (EDGE_CASES Q6), for [`Notice::MacroRepeating`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatHow {
    UntilPressedAgain,
    WhileHeld,
    Times(u32),
}

/// What the engine tells the user. Devices by ID: the one who words it looks up the device's label.
#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    /// A device stopped answering: its outputs are neutral, its state kept for `grace` (D15). Said at once: the
    /// user must know right away.
    DeviceOffline {
        device: DeviceId,
        grace: Duration,
    },
    /// A device answers again, after being away for `away` (`None`: first time online in this run).
    DeviceOnline {
        device: DeviceId,
        away: Option<Duration>,
    },
    /// Offline past the grace period: counted as gone, its toggles off and its modes ended (D15).
    DeviceGone {
        device: DeviceId,
        grace: Duration,
        /// The profile marks it optional: orange, not red (as go / no-go reads it).
        optional: bool,
    },
    /// A required add-on lost mid-game (IDEAS.md "Step 1, PR 3", point 5: required = loud): once per outage. `game`: its
    /// game's name, from its list file. An optional one says it on its card only. `again`: the same outage's next turn
    /// (it stopped after its restarts), the same toast with no second sound (in game the
    /// sound is the only channel and it played already).
    AddonLost {
        game: String,
        why: AddonLostWhy,
        again: bool,
    },
    /// An add-on with a problem found as it starts or connects, while On (IDEAS.md "The cost with an add-on, and the
    /// doctor kept for Off": live add-on events go to the notifications, the doctor keeps what it says Off): it speaks
    /// another version, the profile reads names it doesn't have, or it can't start (another signature than its file's).
    /// Once per problem ([`crate::game::addon::Told`]). Its level is the doctor's rule ([`AddonProblem::level`]), a
    /// turn of the add-on's own toast ([`Story::Addon`]). Its card says the same.
    AddonTrouble {
        device: DeviceId,
        game: String,
        what: AddonProblem,
        required: bool,
    },
    /// The only device that could switch out of `mode` is gone (M12).
    StuckInMode {
        mode: String,
        device: DeviceId,
    },
    /// Another profile is active, for the program `exe` in front.
    ProfileSwitched {
        profile: String,
        exe: String,
    },
    /// A helper thread crashed and was restarted (`why`: how it ended).
    HelperCrashed {
        helper: Helper,
        why: String,
    },
    /// A device's first values arrived after `waited`, or (`only_zeros`) it sent nothing but zeros that long:
    /// read as it is (D10).
    DeviceReady {
        device: DeviceId,
        waited: Duration,
        only_zeros: bool,
    },
    /// These devices send data without signaling it: every device is read every millisecond from now (D14).
    PollingFallback {
        devices: Vec<DeviceId>,
    },
    /// A device dropped out this many times this session: said once Off (DESIGN.md "The doctor", point 3:
    /// try another USB port or a powered hub), again only when the count grew.
    Dropouts {
        device: DeviceId,
        times: u32,
    },
    /// Live health (DESIGN.md "Live health, its first case", point 3): an axis of a watched device sent this many spikes
    /// this session, its issue untreated: said once per axis and session, while On, at the doctor's bar (3). Orange: the
    /// window opens behind the game; the device's file proposes "Filter spikes", set while Off.
    Spikes {
        device: DeviceId,
        axis: crate::input::Axis,
        count: u32,
    },
    /// The game is in front, or (`macros_stopped` says if any macro was cut) lost the focus (Q11).
    GameInFront {
        game: String,
    },
    GameLostFocus {
        game: String,
        macros_stopped: bool,
    },
    /// The active modes changed (their names, base layer first), or the game state's config in charge (its name;
    /// IDEAS.md "The game state layer").
    ModesChanged {
        modes: Vec<String>,
        game_state: Option<String>,
    },
    MacroRepeating {
        name: String,
        how: RepeatHow,
    },
    MacroStoppedRepeating {
        name: String,
    },
    /// A device's layout changed (`what`: what changed, worded by the device code).
    DeviceLayoutChanged {
        device: DeviceId,
        what: String,
    },
    /// A device changed under the same handle: reopened.
    DeviceReopened {
        device: DeviceId,
    },
    /// A device came back with a new USB product ID, its serial and vendor ID the same (a VPC save or a firmware
    /// update): still this device, bound to it (DESIGN.md "Device identity").
    DeviceUsbIdChanged {
        device: DeviceId,
        old_pid: u16,
        new_pid: u16,
    },
    /// Another unit of a device's model took its place (`took_place`), or a unit used here before is back
    /// (`restored`: its own calibration with it). A quiet note (EDGE_CASES H4).
    DeviceUnit {
        device: DeviceId,
        took_place: bool,
        restored: bool,
    },
    /// A device without a serial, on another USB port, taken as the same one: the only one of its model. A quiet note
    /// (EDGE_CASES D39).
    DeviceOtherPort {
        device: DeviceId,
    },
    /// A device looks changed and stays offline until the user confirms it (`candidates`: the devices seen).
    DeviceToConfirm {
        device: DeviceId,
        candidates: Vec<String>,
    },
    /// The doctor's light check found something, or it got worse, or it was fixed (DESIGN.md "The doctor", point 8):
    /// what the engine said itself before (a needed device missing at the start, hidden by HidHide, the game or the
    /// app run as admin, the LED software running) comes this way now, with the rest of its checks. `level`: the
    /// finding's, as it is now (as it was, once fixed).
    Setup {
        /// The check that found it: a finding's story is its check's (the doctor pairs a finding with the last one by
        /// check and subject, `Report::changes`), so "HidHide not answering" turning into "HidHide stopped" is one toast.
        check: Check,
        problem: Problem,
        level: Level,
        change: Change,
    },
    /// settings.toml doesn't read (a hand-edit mistake), said at the launch: the defaults
    /// meanwhile, nothing saved into it, no vJoy device proposed by the pre-map. `error` in the CLI's English.
    SettingsUnreadable {
        error: String,
    },
    /// `bindings.toml` (`file`) doesn't load, a hand-edit mistake most often: the devices stay as last read (`kept`), or none is known
    /// (it never loaded); nothing saved into it meanwhile. `error` in the CLI's English.
    BindingsUnreadable {
        file: String,
        kept: bool,
        error: String,
    },
    /// It loads again.
    BindingsReadAgain,
    /// The bindings file couldn't be saved.
    BindingsNotSaved {
        error: String,
    },
    /// Twins named ("Tell them apart"), `bindings.toml` saved, but `file` (`checkup.toml` or `health.toml`) not updated: what it
    /// keeps about each twin stayed where it was (never silent). `error` in the CLI's English.
    TwinsNotMoved {
        file: String,
        error: String,
    },
    /// `run` stops by itself (`cause`: a helper crashed twice, vJoy failing…): nothing is remapped any more.
    /// `detail`: what the engine knew (the vJoy error, how the thread ended), in the CLI's English, for the console,
    /// the log and a report only: the GUI words the cause.
    RunStopped {
        cause: StopCause,
        detail: String,
    },
    /// A device's LEDs can't be reached now (unplugged, hidden by HidHide, not bound, or not a device whose
    /// LEDs we know): they follow when it's back (G4). Or more than one plugged-in device could be it (same
    /// USB IDs, no serial): none is driven, rather than the wrong one. Not a red
    /// flag: the controls work.
    LedsUnreachable {
        device: DeviceId,
        why: Unreached,
    },
    /// Hold inputs' key combination (`[gui] hold_key`, shown with the user's own letter) couldn't be registered
    /// while On: another app has it, or the setting is wrong (`why`, in the CLI's English, then). No Hold inputs
    /// until it's changed (DESIGN.md "Hold inputs").
    HoldKeyTaken {
        key: String,
        why: Option<String>,
    },
    /// Hold inputs' key combination is ready, at each switch-on: the user's own letter.
    HoldKeyReady {
        key: String,
    },
    /// A live edit wasn't applied: it drives these vJoy devices, not taken when the engine switched on (the
    /// running profile stays as it was; switching off and on takes them).
    LiveEditRefused {
        vjoy: Vec<u8>,
    },
    /// An edit from the GUI wasn't made (the profile refused it, or it couldn't be saved): `why`, worded with where
    /// it was ("RIGHT VPC Stick WarBRD › Button 4 › vJoy 1 button 1: …"). Nothing changed.
    EditRefused {
        why: String,
    },
    /// Switch on refused: a device's setup is open (H15: blocked every way in, the tray, a hotkey,
    /// `--on`; the capture would die and the results lose their choices). Close it first.
    SetupOpen,
    /// Switched on with the profile's own orange warnings (nothing pre-mapped, a preset missing…): said as a
    /// notification too, so a start in the tray shows them behind the game
    /// (anything serious is seen straight away). The doctor's findings say themselves.
    OnWithWarnings {
        count: usize,
    },
    /// A Live edit broke conditions (C13): what they read is gone (zone or merge `names`), so they read as off.
    /// The edit ran, as if "Switch on anyway" was pushed; go / no-go lists them until they're fixed.
    ConditionsBroken {
        names: Vec<String>,
    },
    /// Conditions set in the conditions editor no longer read these zones, which had nothing else: they went with
    /// them ("an empty zone is a dead zone"; Ctrl+Z brings them back).
    ZonesDropped {
        zones: Vec<DroppedZone>,
    },
    /// A profile zipped into the backups folder: `name`, the zip (its full path).
    ProfileExported {
        name: String,
        file: String,
    },
    /// The window crashed (a panic in the GUI): the app stays as it was, On or Off, and a new window opened
    /// (DESIGN.md "Views and navigation" point 4, "The app lives in the tray"). Said by that new window, with
    /// its crash file (the full path), when it was written.
    WindowCrashed {
        file: Option<String>,
    },
    /// A device removed for good ("Remove this device…", H26): its name, and its safety copy's folder (the full path).
    DeviceForgotten {
        name: String,
        copy: String,
    },
    /// A profile deleted from the app, zipped first (the zip's full path) or not.
    ProfileDeleted {
        name: String,
        exported: Option<String>,
    },
    /// A profile imported (DESIGN.md "Files, storage and import / export"): its name here; the devices it needs that
    /// aren't here, by their label in the file (their cards say missing).
    ProfileImported {
        name: String,
        missing: Vec<String>,
    },
    /// The whole setup zipped (Settings' "Back up everything"): the zip's full path.
    SetupBackedUp {
        file: String,
    },
    /// A backup put back (Settings' "Restore…"), said by the window opened after it: the backup of before (full path); none: there was no setup before (a new PC).
    SetupRestored {
        backup: Option<String>,
        /// The zip's files that aren't SideStick's, left out.
        left_out: Vec<String>,
    },
    /// The restore didn't happen, the setup as it was: why, in the CLI's English.
    RestoreFailed {
        why: String,
    },
    /// SideStick replaced itself with a newer version, said by the new one.
    AppUpdated {
        version: String,
    },
    /// The update to `version` didn't happen, said by the SideStick that's still there.
    AppNotUpdated {
        version: String,
        why: crate::app_update::Trouble,
    },
    /// "Add or update an add-on…" done: the add-on's short name and version, and what it did (None: a first one).
    AddonPlaced {
        signature: String,
        name: String,
        version: Option<String>,
        how: Option<crate::game::install::How>,
    },
    /// "Remove" on an add-on: its folders are in the Recycle Bin. Its short name.
    AddonRemoved {
        name: String,
    },
    /// "Remove" didn't take it all: how many of its folders are in the Recycle Bin, how many stay, and why, in the CLI's
    /// English.
    AddonNotRemoved {
        name: String,
        gone: usize,
        left: usize,
        why: String,
    },
    /// It didn't happen, the add-ons folder as it was: why, in the CLI's English.
    AddonNotPlaced {
        why: String,
    },
    /// A copy to Windows' clipboard asked from the app (the doctor's "Copy path and open HidHide") didn't get there:
    /// another program held it. Typed, the GUI words it (a toast).
    NotCopied,
    /// The doctor's "Open HidHide": HidHide's window didn't open (not found, or Windows couldn't start it; the reason
    /// in the session log).
    HidHideDidntOpen,
    /// The doctor's "Open the guide" or About's: the browser didn't open it (the reason in the session log).
    GuideDidntOpen,
}

/// A notice's kind, without its values: what `settings.toml` names (`device_offline = false`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeKind {
    DeviceOffline,
    DeviceOnline,
    DeviceGone,
    AddonLost,
    AddonTrouble,
    StuckInMode,
    ProfileSwitched,
    HelperCrashed,
    DeviceReady,
    PollingFallback,
    Dropouts,
    Spikes,
    GameInFront,
    GameLostFocus,
    ModesChanged,
    MacroRepeating,
    MacroStoppedRepeating,
    DeviceLayoutChanged,
    DeviceReopened,
    DeviceUsbIdChanged,
    DeviceUnit,
    DeviceOtherPort,
    DeviceToConfirm,
    /// The doctor's findings. The engine's own kinds it took over are still read from a settings.toml written
    /// before, as this one.
    #[serde(
        alias = "device_missing",
        alias = "hidden_by_hidhide",
        alias = "keys_blocked"
    )]
    #[serde(alias = "runs_as_admin", alias = "led_software_running")]
    Setup,
    SettingsUnreadable,
    BindingsUnreadable,
    BindingsReadAgain,
    BindingsNotSaved,
    TwinsNotMoved,
    RunStopped,
    LedsUnreachable,
    HoldKeyTaken,
    HoldKeyReady,
    LiveEditRefused,
    EditRefused,
    SetupOpen,
    OnWithWarnings,
    ConditionsBroken,
    ZonesDropped,
    // Its older name ("Archive" became "Export…"): a `sounds.profile_archived` line still reads.
    #[serde(alias = "profile_archived")]
    ProfileExported,
    DeviceForgotten,
    ProfileDeleted,
    ProfileImported,
    SetupBackedUp,
    SetupRestored,
    RestoreFailed,
    AppUpdated,
    AppNotUpdated,
    AddonPlaced,
    AddonRemoved,
    AddonNotRemoved,
    AddonNotPlaced,
    NotCopied,
    #[serde(rename = "hidhide_didnt_open")]
    HidHideDidntOpen,
    GuideDidntOpen,
    WindowCrashed,
    /// The app died (a crash, killed): said by the notifier, which outlives it. No [`Notice`] of
    /// its own: a dead process says nothing.
    AppCrashed,
}

/// The sound for a notice, by meaning; the app picks the actual sound (Windows' own, for now).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cue {
    /// A device dropped out.
    Lost,
    /// A device is back.
    Back,
    /// Something is wrong: a device gone, stuck in a mode, a crash, vJoy failing.
    Alert,
    /// Another profile.
    Profile,
    /// Worth knowing, nothing broken for the controls: the window crashed, the app runs on.
    Warning,
}

impl Notice {
    pub fn kind(&self) -> NoticeKind {
        match self {
            Self::DeviceOffline { .. } => NoticeKind::DeviceOffline,
            Self::DeviceOnline { .. } => NoticeKind::DeviceOnline,
            Self::DeviceGone { .. } => NoticeKind::DeviceGone,
            Self::AddonLost { .. } => NoticeKind::AddonLost,
            Self::AddonTrouble { .. } => NoticeKind::AddonTrouble,
            Self::StuckInMode { .. } => NoticeKind::StuckInMode,
            Self::ProfileSwitched { .. } => NoticeKind::ProfileSwitched,
            Self::HelperCrashed { .. } => NoticeKind::HelperCrashed,
            Self::DeviceReady { .. } => NoticeKind::DeviceReady,
            Self::PollingFallback { .. } => NoticeKind::PollingFallback,
            Self::Dropouts { .. } => NoticeKind::Dropouts,
            Self::Spikes { .. } => NoticeKind::Spikes,
            Self::GameInFront { .. } => NoticeKind::GameInFront,
            Self::GameLostFocus { .. } => NoticeKind::GameLostFocus,
            Self::ModesChanged { .. } => NoticeKind::ModesChanged,
            Self::MacroRepeating { .. } => NoticeKind::MacroRepeating,
            Self::MacroStoppedRepeating { .. } => NoticeKind::MacroStoppedRepeating,
            Self::DeviceLayoutChanged { .. } => NoticeKind::DeviceLayoutChanged,
            Self::DeviceReopened { .. } => NoticeKind::DeviceReopened,
            Self::DeviceUsbIdChanged { .. } => NoticeKind::DeviceUsbIdChanged,
            Self::DeviceUnit { .. } => NoticeKind::DeviceUnit,
            Self::DeviceOtherPort { .. } => NoticeKind::DeviceOtherPort,
            Self::DeviceToConfirm { .. } => NoticeKind::DeviceToConfirm,
            Self::Setup { .. } => NoticeKind::Setup,
            Self::SettingsUnreadable { .. } => NoticeKind::SettingsUnreadable,
            Self::BindingsUnreadable { .. } => NoticeKind::BindingsUnreadable,
            Self::BindingsReadAgain => NoticeKind::BindingsReadAgain,
            Self::BindingsNotSaved { .. } => NoticeKind::BindingsNotSaved,
            Self::TwinsNotMoved { .. } => NoticeKind::TwinsNotMoved,
            Self::RunStopped { .. } => NoticeKind::RunStopped,
            Self::LedsUnreachable { .. } => NoticeKind::LedsUnreachable,
            Self::HoldKeyTaken { .. } => NoticeKind::HoldKeyTaken,
            Self::HoldKeyReady { .. } => NoticeKind::HoldKeyReady,
            Self::LiveEditRefused { .. } => NoticeKind::LiveEditRefused,
            Self::EditRefused { .. } => NoticeKind::EditRefused,
            Self::SetupOpen => NoticeKind::SetupOpen,
            Self::OnWithWarnings { .. } => NoticeKind::OnWithWarnings,
            Self::ConditionsBroken { .. } => NoticeKind::ConditionsBroken,
            Self::ZonesDropped { .. } => NoticeKind::ZonesDropped,
            Self::ProfileExported { .. } => NoticeKind::ProfileExported,
            Self::DeviceForgotten { .. } => NoticeKind::DeviceForgotten,
            Self::ProfileDeleted { .. } => NoticeKind::ProfileDeleted,
            Self::ProfileImported { .. } => NoticeKind::ProfileImported,
            Self::SetupBackedUp { .. } => NoticeKind::SetupBackedUp,
            Self::SetupRestored { .. } => NoticeKind::SetupRestored,
            Self::RestoreFailed { .. } => NoticeKind::RestoreFailed,
            Self::AppUpdated { .. } => NoticeKind::AppUpdated,
            Self::AppNotUpdated { .. } => NoticeKind::AppNotUpdated,
            Self::AddonPlaced { .. } => NoticeKind::AddonPlaced,
            Self::AddonRemoved { .. } => NoticeKind::AddonRemoved,
            Self::AddonNotRemoved { .. } => NoticeKind::AddonNotRemoved,
            Self::AddonNotPlaced { .. } => NoticeKind::AddonNotPlaced,
            Self::NotCopied => NoticeKind::NotCopied,
            Self::HidHideDidntOpen => NoticeKind::HidHideDidntOpen,
            Self::GuideDidntOpen => NoticeKind::GuideDidntOpen,
            Self::WindowCrashed { .. } => NoticeKind::WindowCrashed,
        }
    }

    /// The window shows it (a notification). Not a device ready late (wording batch 3): D10 already
    /// waits for its first real values, the notification only said something normal, and a device resting at all zeros
    /// (a button box) would get it at every launch; the console and the session log keep it, our tuning data.
    pub fn shown(&self) -> bool {
        !matches!(self, Self::DeviceReady { .. })
    }

    /// Its level (DESIGN.md GUI "Levels"): its kind's, but for a device going and coming back.
    pub fn level(&self) -> Level {
        match self {
            // Back after a dropout: good news. Online for the first time (at the start): information.
            Self::DeviceOnline { away: Some(_), .. } => Level::Green,
            Self::DeviceOnline { away: None, .. } => Level::Blue,
            // An optional device gone: the profile goes on without it, a warning (go / no-go's ladder).
            Self::DeviceGone { optional: true, .. } => Level::Orange,
            // A finding fixed is good news; else the finding's own level.
            Self::Setup {
                change: Change::Fixed,
                ..
            } => Level::Green,
            Self::Setup { level, .. } => *level,
            Self::AddonTrouble { what, required, .. } => what.level(*required),
            _ => self.kind().level(),
        }
    }

    /// Its toast stays until it's clicked: its level's rule, and a settings.toml that doesn't read, said at the
    /// launch while the user looks elsewhere (easy to miss).
    pub fn sticks(&self) -> bool {
        self.level().sticky() || matches!(self, Self::SettingsUnreadable { .. })
    }

    /// A file it's about, to show in its folder (the toast links to it): a profile's backup zip.
    pub fn file(&self) -> Option<&str> {
        match self {
            Self::ProfileExported { file, .. }
            | Self::BindingsUnreadable { file, .. }
            | Self::ProfileDeleted {
                exported: Some(file),
                ..
            }
            | Self::WindowCrashed { file: Some(file) }
            | Self::DeviceForgotten { copy: file, .. }
            | Self::SetupBackedUp { file }
            | Self::SetupRestored {
                backup: Some(file), ..
            } => Some(file),
            _ => None,
        }
    }

    /// The same event again, times aside ("back after 1.2 s" and "back after 1.4 s" are one event, twice).
    pub fn same_event(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::DeviceOnline { device: a, .. }, Self::DeviceOnline { device: b, .. })
            | (Self::DeviceReady { device: a, .. }, Self::DeviceReady { device: b, .. }) => a == b,
            _ => self == other,
        }
    }

    /// The story it belongs to: the notices about one thing that follow each other, one toast for them all, each the
    /// next turn of that toast (DESIGN.md "GUI", views and navigation, point 7): a device's connection (offline, back,
    /// gone, missing), a doctor's finding (found, worse, better, fixed), Hold inputs' key (taken, ready).
    pub fn story(&self) -> Option<Story> {
        match self {
            Self::DeviceOffline { device, .. }
            | Self::DeviceOnline { device, .. }
            | Self::DeviceGone { device, .. }
            | Self::Setup {
                problem: Problem::DeviceOffline { device, .. },
                ..
            } => Some(Story::Device(*device)),
            Self::Setup { check, problem, .. } => Some(Story::Finding(*check, problem.subject())),
            Self::HoldKeyTaken { .. } | Self::HoldKeyReady { .. } => Some(Story::HoldKey),
            Self::BindingsUnreadable { .. } | Self::BindingsReadAgain => Some(Story::Bindings),
            Self::AddonLost { game, .. } | Self::AddonTrouble { game, .. } => {
                Some(Story::Addon(game.clone()))
            }
            _ => None,
        }
    }

    /// Where it goes once its toast is gone (DESIGN.md "The doctor", "Every toast has a home"): an
    /// event to the bell (its column keeps the history), the setup to the doctor (its cards and the footer show it as it
    /// is now), a device's health to its stethoscope. By what it's about, not who says it: a device's connection is the
    /// bell's even when the doctor says it while Off. Every kind is named, so a new one has to say its home.
    pub fn home(&self) -> Home {
        if let Self::Setup {
            problem: Problem::DeviceOffline { .. },
            ..
        } = self
        {
            return Home::Bell;
        }
        use NoticeKind as K;
        match self.kind() {
            K::Setup | K::Dropouts => Home::Doctor,
            // Its card is at the top of the doctor.
            K::BindingsUnreadable | K::BindingsReadAgain => Home::Doctor,
            K::Spikes => Home::Device,
            K::DeviceOffline
            | K::DeviceOnline
            | K::DeviceGone
            | K::AddonLost
            | K::AddonTrouble
            | K::StuckInMode
            | K::ProfileSwitched
            | K::HelperCrashed
            | K::DeviceReady
            | K::PollingFallback
            | K::GameInFront
            | K::GameLostFocus
            | K::ModesChanged
            | K::MacroRepeating
            | K::MacroStoppedRepeating
            | K::DeviceLayoutChanged
            | K::DeviceReopened
            | K::DeviceUsbIdChanged
            | K::DeviceUnit
            | K::DeviceOtherPort
            | K::DeviceToConfirm
            | K::SettingsUnreadable
            | K::BindingsNotSaved
            | K::TwinsNotMoved
            | K::RunStopped
            | K::LedsUnreachable
            | K::HoldKeyTaken
            | K::HoldKeyReady
            | K::LiveEditRefused
            | K::EditRefused
            | K::SetupOpen
            | K::OnWithWarnings
            | K::ConditionsBroken
            | K::ZonesDropped
            | K::ProfileExported
            | K::DeviceForgotten
            | K::ProfileDeleted
            | K::ProfileImported
            | K::SetupBackedUp
            | K::SetupRestored
            | K::RestoreFailed
            | K::AppUpdated
            | K::AppNotUpdated
            | K::AddonPlaced
            | K::AddonRemoved
            | K::AddonNotRemoved
            | K::AddonNotPlaced
            | K::NotCopied
            | K::HidHideDidntOpen
            | K::GuideDidntOpen
            | K::WindowCrashed
            | K::AppCrashed => Home::Bell,
        }
    }

    /// A wait: something that ends by itself, its toast keeping no clock until its story's next notice says how it
    /// ended (point 7): vJoy being changed, vJoy, HidHide or the devices not answering,
    /// a device offline (back or gone), said by the engine while On or by the doctor while Off.
    pub fn waits(&self) -> bool {
        match self {
            Self::DeviceOffline { .. } => true,
            Self::Setup {
                problem,
                change: Change::Found | Change::Worse | Change::Better,
                ..
            } => matches!(
                problem,
                Problem::VjoyChanging
                    | Problem::DeviceOffline { .. }
                    | Problem::VjoyNoAnswer
                    | Problem::HidHideNoAnswer
                    | Problem::DevicesUnlisted
                    | Problem::DevicesNoAnswer
            ),
            _ => false,
        }
    }
}

/// A notice's home: where it goes once its toast is gone ([`Notice::home`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Home {
    /// The bell: a line in the notifications' column, and the bell's color. Events, what happened.
    Bell,
    /// The doctor: its cards and the footer. The setup as it is now.
    Doctor,
    /// The device's stethoscope and its file: its health.
    Device,
}

/// Why a required add-on is lost ([`Notice::AddonLost`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddonLostWhy {
    /// Its heartbeat lost past the 9 s grace (it hangs, or crashed and isn't back yet).
    Silent,
    /// It crashed after its third start: stopped until "Start it again".
    Stopped,
    /// Its game's server sends nothing (`quiet no-data`): once, until it talks again.
    NoData,
}

/// A story's thread: what makes two notices turns of the same toast ([`Notice::story`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Story {
    /// A device's connection.
    Device(DeviceId),
    /// A doctor's finding: the check that found it, about the same thing (a vJoy device, a device, a product).
    Finding(Check, Subject),
    /// Hold inputs' key combination.
    HoldKey,
    /// `bindings.toml` not loading, then loading again.
    Bindings,
    /// An add-on's outage, by its game's name.
    Addon(String),
}

impl NoticeKind {
    /// The kind's level; [`Notice::level`] tells a device back from one online at the start. Whether it plays a
    /// sound is the kind's own ([`Self::cue`]): your controls changing pings you whatever the level (a profile
    /// switched is blue, a device back green).
    pub fn level(self) -> Level {
        match self {
            // A short dropout may end by itself: orange; "gone" past the grace is red.
            Self::DeviceOffline => Level::Orange,
            // Another unit in a device's place, or one back: a quiet note (H4).
            Self::DeviceUnit => Level::Gray,
            // The same device on another port: a quiet note (D39).
            Self::DeviceOtherPort => Level::Gray,
            Self::DeviceOnline => Level::Green,
            // No problem, but look at that (DESIGN.md GUI "Levels").
            Self::ProfileSwitched => Level::Blue,
            // Done as asked: archived is good news; a deleted profile, no problem but look at that.
            Self::ProfileExported => Level::Green,
            Self::ProfileDeleted => Level::Blue,
            // Done as asked, its safety copy said (green, with the path).
            Self::DeviceForgotten | Self::BindingsReadAgain => Level::Green,
            Self::ProfileImported | Self::SetupBackedUp | Self::SetupRestored => Level::Green,
            Self::AppUpdated | Self::AddonPlaced | Self::AddonRemoved => Level::Green,
            Self::AppNotUpdated
            | Self::RestoreFailed
            | Self::AddonNotPlaced
            | Self::AddonNotRemoved => Level::Orange,
            // Done as asked, with a side effect the user may not have meant: "you can fix this" (Ctrl+Z), and a
            // toast (blue only went to the column, unseen).
            // Yellow so it toasts: what to press, said when switching on.
            // A repeating macro: a "don't forget", not a problem.
            Self::ZonesDropped | Self::HoldKeyReady | Self::MacroRepeating => Level::Yellow,
            Self::DeviceGone
            | Self::AddonLost
            // Its own level is the doctor's rule (Notice::level).
            | Self::AddonTrouble
            | Self::StuckInMode
            | Self::HelperCrashed
            | Self::RunStopped
            | Self::AppCrashed
            // A device that can't be read, and keys that can't reach the game: controls that do nothing.
            | Self::DeviceToConfirm
            // No device can be set up, and at a start with it nothing drives anything.
            | Self::BindingsUnreadable
            // Something now reads as off: it warrants a no-go, so red (DESIGN.md GUI "Levels").
            | Self::ConditionsBroken => Level::Red,
            Self::BindingsNotSaved
            | Self::TwinsNotMoved
            | Self::SettingsUnreadable
            | Self::PollingFallback
            // A port or power to look at, once Off.
            | Self::Dropouts
            // Spikes on one axis: the device's file to look at, Off (orange, its toast in game too).
            | Self::Spikes
            | Self::LedsUnreachable
            | Self::HoldKeyTaken
            | Self::LiveEditRefused
            | Self::EditRefused
            // Asked by the user, not done: they should see it at once (a toast).
            | Self::NotCopied
            | Self::HidHideDidntOpen
            | Self::GuideDidntOpen
            // Not switched on: the user asked for it and should see why.
            | Self::SetupOpen
            | Self::OnWithWarnings
            // Its own level is the finding's (Notice::level).
            | Self::Setup
            // The app runs on as it was: the user should know, not be stopped.
            | Self::WindowCrashed
            // The layout the profile was made for isn't the one plugged in (D11: orange).
            | Self::DeviceLayoutChanged
            // Its USB ID changed under our feet: bound, but worth knowing (orange).
            | Self::DeviceUsbIdChanged => Level::Orange,
            Self::DeviceReady
            | Self::GameInFront
            | Self::GameLostFocus
            | Self::ModesChanged
            | Self::MacroStoppedRepeating
            | Self::DeviceReopened => Level::Blue,
        }
    }

    /// The sound this kind plays when its sound is on: red flags have one, the others none.
    pub fn cue(self) -> Option<Cue> {
        match self {
            Self::DeviceOffline => Some(Cue::Lost),
            Self::DeviceOnline => Some(Cue::Back),
            Self::ProfileSwitched => Some(Cue::Profile),
            Self::DeviceGone
            | Self::AddonLost
            // A required one's red only (Router::cue).
            | Self::AddonTrouble
            | Self::StuckInMode
            | Self::HelperCrashed
            | Self::RunStopped
            | Self::AppCrashed
            | Self::DeviceToConfirm
            // The doctor's: only a red finding found or worse plays it (Router::cue).
            | Self::Setup
            | Self::ConditionsBroken => Some(Cue::Alert),
            // The window crashed, the app runs on: a softer sound.
            Self::WindowCrashed => Some(Cue::Warning),
            _ => None,
        }
    }
}

/// `settings.toml`'s `[notifications]`: sounds on or off, all of them or per kind. Quiet by default: only red
/// flags have a sound, and only in game.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotificationSettings {
    /// Every sound off with `false`.
    #[serde(default = "yes")]
    pub sound: bool,
    /// Per kind: `profile_switched = false` silences one, `true` on a kind with no sound of its own does nothing.
    #[serde(default)]
    pub sounds: BTreeMap<NoticeKind, bool>,
}

fn yes() -> bool {
    true
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            sound: true,
            sounds: BTreeMap::new(),
        }
    }
}

impl NotificationSettings {
    /// The cue this kind plays, if its sound is on.
    pub fn cue_for(&self, kind: NoticeKind) -> Option<Cue> {
        let on = self.sound && self.sounds.get(&kind).copied().unwrap_or(true);
        on.then(|| kind.cue()).flatten()
    }
}

/// The same cue isn't played again within this time: a flapping device gives one "lost" and one "back", not
/// a stream of them (N4).
pub const CUE_GAP: Duration = Duration::from_secs(3);

/// Decides which notices play a sound.
#[derive(Debug, Default)]
pub struct Router {
    settings: NotificationSettings,
    /// When each cue last played.
    played: BTreeMap<Cue, Duration>,
}

impl Router {
    pub fn new(settings: NotificationSettings) -> Self {
        Self {
            settings,
            played: BTreeMap::new(),
        }
    }

    /// The cue to play for this notice now (`now`: time since the start), or none: sound off for its kind, not
    /// in game (the in-game channels are for the game; out of it, the console says it all), or the same cue
    /// just played. A device online for the first time (at start) isn't "back": no sound. "run stopped" always
    /// plays: it's the last sound `run` makes, and a helper crashing again right after its restart would
    /// otherwise leave the user with only "restarted".
    pub fn cue(&mut self, notice: &Notice, in_game: bool, now: Duration) -> Option<Cue> {
        if !in_game
            || matches!(notice, Notice::DeviceOnline { away: None, .. })
            || matches!(notice, Notice::AddonLost { again: true, .. })
            // An add-on's trouble as it connects: loud only on a required one, red (point 5: optional = silent).
            || matches!(notice, Notice::AddonTrouble { required: false, .. })
            || (matches!(notice, Notice::AddonTrouble { .. }) && notice.level() != Level::Red)
        {
            return None;
        }
        // The doctor's: only a red finding, found or worse, is a red flag; a fix or an orange one says nothing in game.
        if let Notice::Setup { level, change, .. } = notice
            && (*level != Level::Red || *change == Change::Fixed)
        {
            return None;
        }
        let cue = self.settings.cue_for(notice.kind())?;
        if !matches!(notice, Notice::RunStopped { .. })
            && let Some(&at) = self.played.get(&cue)
            && now.saturating_sub(at) < CUE_GAP
        {
            return None;
        }
        self.played.insert(cue, now);
        Some(cue)
    }
}

/// Repeats within this time are merged into one line.
pub const MERGE_WINDOW: Duration = Duration::from_secs(5);

/// Merges the same notice repeated in a short time ("×3", N4). Only the last notice counts: anything else in
/// between starts a new line.
#[derive(Debug, Default)]
pub struct Repeats {
    last: Option<(Notice, u32, Duration)>,
}

impl Repeats {
    /// How many times in a row this notice has come, this one included (1: a new line).
    pub fn count(&mut self, notice: &Notice, now: Duration) -> u32 {
        if let Some((last, n, at)) = &mut self.last
            && last.same_event(notice)
            && now.saturating_sub(*at) < MERGE_WINDOW
        {
            *n += 1;
            *at = now;
            *last = notice.clone();
            return *n;
        }
        self.last = Some((notice.clone(), 1, now));
        1
    }

    /// Something else was printed: the next notice starts a new line.
    pub fn interrupted(&mut self) {
        self.last = None;
    }
}

/// A zone gone with the conditions that read it ([`Notice::ZonesDropped`]): its name and the axis it was on, so the
/// notice can say "from VPC VMAX Prime Throttle".
#[derive(Debug, Clone, PartialEq)]
pub struct DroppedZone {
    pub name: String,
    pub on: ZoneOn,
}

/// The axis a zone was on: a device's (its label looked up by whoever words it), or one the profile made (a merge, an axis
/// moved by steps), by name.
#[derive(Debug, Clone, PartialEq)]
pub enum ZoneOn {
    Device(DeviceId),
    Made(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn device(n: u128) -> DeviceId {
        DeviceId(Uuid::from_u128(n))
    }

    fn s(secs: f64) -> Duration {
        Duration::from_secs_f64(secs)
    }

    fn offline(n: u128) -> Notice {
        Notice::DeviceOffline {
            device: device(n),
            grace: s(9.0),
        }
    }

    fn back(n: u128, after: f64) -> Notice {
        Notice::DeviceOnline {
            device: device(n),
            away: Some(s(after)),
        }
    }

    fn finding(problem: Problem, change: Change) -> Notice {
        by(Check::VjoyInstalled, problem, change)
    }

    fn by(check: Check, problem: Problem, change: Change) -> Notice {
        Notice::Setup {
            check,
            problem,
            level: Level::Red,
            change,
        }
    }

    #[test]
    fn a_device_s_connection_is_one_story() {
        let gone = Notice::DeviceGone {
            device: device(1),
            grace: s(9.0),
            optional: false,
        };
        assert_eq!(offline(1).story(), Some(Story::Device(device(1))));
        assert_eq!(back(1, 1.2).story(), offline(1).story());
        assert_eq!(gone.story(), offline(1).story());
        assert_ne!(offline(2).story(), offline(1).story());
    }

    #[test]
    fn a_finding_s_changes_are_one_story() {
        let found = finding(Problem::VjoyChanging, Change::Found);
        let fixed = finding(Problem::VjoyChanging, Change::Fixed);
        assert_eq!(found.story(), fixed.story());
        // Keyed on the check, as the doctor pairs them: "HidHide not answering" turning
        // into "HidHide stopped" is the same finding, worse; another check is another story.
        let hidhide = |p| by(Check::HidHideInstalled, p, Change::Found);
        assert_eq!(
            hidhide(Problem::HidHideNoAnswer).story(),
            hidhide(Problem::HidHideStopped).story(),
            "another problem, the same check"
        );
        assert_ne!(
            found.story(),
            by(Check::VjoyChanging, Problem::VjoyChanging, Change::Found).story(),
            "another check"
        );
        let held = |n| {
            finding(
                Problem::VjoyDeviceMissing {
                    device: crate::output::VJoyId(n),
                },
                Change::Found,
            )
        };
        assert_ne!(held(1).story(), held(2).story(), "another vJoy device");
    }

    #[test]
    fn hold_key_taken_then_ready_is_one_story_not_a_wait() {
        let taken = Notice::HoldKeyTaken {
            key: "Ctrl+Shift+A".into(),
            why: None,
        };
        let ready = Notice::HoldKeyReady {
            key: "Ctrl+Shift+A".into(),
        };
        assert_eq!(taken.story(), Some(Story::HoldKey));
        assert_eq!(ready.story(), taken.story());
        assert!(!taken.waits());
    }

    #[test]
    fn every_toast_has_a_home() {
        // Events to the bell: a device's connection whoever says it, the doctor while Off too.
        assert_eq!(offline(1).home(), Home::Bell);
        assert_eq!(back(1, 1.2).home(), Home::Bell);
        let off = by(
            Check::DevicesOnline,
            Problem::DeviceOffline {
                device: device(1),
                required: true,
                doubt: false,
            },
            Change::Found,
        );
        assert_eq!(off.home(), Home::Bell, "the doctor's offline is an event");
        assert_eq!(
            Notice::ProfileSwitched {
                profile: "p".into(),
                exe: String::new(),
            }
            .home(),
            Home::Bell
        );
        // The setup to the doctor, a dropping device's count too.
        assert_eq!(
            finding(Problem::VjoyNoAnswer, Change::Found).home(),
            Home::Doctor
        );
        assert_eq!(
            finding(Problem::VjoyNoAnswer, Change::Fixed).home(),
            Home::Doctor
        );
        let dropouts = Notice::Dropouts {
            device: device(1),
            times: 3,
        };
        assert_eq!(dropouts.home(), Home::Doctor);
        // A device's health to its stethoscope.
        let spikes = Notice::Spikes {
            device: device(1),
            axis: crate::input::Axis::X,
            count: 3,
        };
        assert_eq!(spikes.home(), Home::Device);
    }

    #[test]
    fn the_waits_are_the_listed_ones() {
        assert!(offline(1).waits());
        assert!(!back(1, 1.2).waits(), "its end");
        for p in [
            Problem::VjoyChanging,
            Problem::VjoyNoAnswer,
            Problem::HidHideNoAnswer,
            Problem::DevicesUnlisted,
            Problem::DevicesNoAnswer,
        ] {
            assert!(finding(p.clone(), Change::Found).waits(), "{p:?}");
            assert!(!finding(p, Change::Fixed).waits(), "its end");
        }
        assert!(
            !finding(Problem::DevicesArriving, Change::Found).waits(),
            "silent"
        );
        assert!(
            !finding(Problem::VjoyMissing, Change::Found).waits(),
            "needs the user"
        );
        let missing = finding(
            Problem::DeviceOffline {
                device: device(1),
                required: true,
                doubt: false,
            },
            Change::Found,
        );
        assert!(
            missing.waits(),
            "the doctor's offline while Off waits for its back"
        );
        assert!(
            !finding(
                Problem::DeviceOffline {
                    device: device(1),
                    required: true,
                    doubt: false,
                },
                Change::Fixed,
            )
            .waits(),
            "its end"
        );
        assert_eq!(
            missing.story(),
            offline(1).story(),
            "but it's that device's story"
        );
    }

    #[test]
    fn a_broken_settings_file_sticks_other_oranges_go() {
        // Said at the launch, easy to miss in 6 s.
        let broken = Notice::SettingsUnreadable { error: "x".into() };
        assert_eq!(broken.level(), Level::Orange);
        assert!(broken.sticks());
        let setup = |level| Notice::Setup {
            check: Check::AppElevated,
            problem: Problem::AppElevated,
            level,
            change: Change::Found,
        };
        assert!(!setup(Level::Orange).sticks());
        assert!(setup(Level::Red).sticks());
    }

    /// A device ready late goes to the session log only: never a notification.
    #[test]
    fn a_device_ready_late_is_never_shown() {
        let device = DeviceId(uuid::Uuid::from_u128(7));
        for only_zeros in [false, true] {
            let n = Notice::DeviceReady {
                device,
                waited: Duration::from_millis(900),
                only_zeros,
            };
            assert!(!n.shown());
        }
        assert!(Notice::DeviceOnline { device, away: None }.shown());
    }

    #[test]
    fn a_window_crash_has_a_softer_cue_and_the_app_stopping_the_alert() {
        // The controls still work after a window crash; they don't once the app stops.
        assert_eq!(NoticeKind::WindowCrashed.cue(), Some(Cue::Warning));
        assert_eq!(NoticeKind::RunStopped.cue(), Some(Cue::Alert));
    }

    #[test]
    fn red_flags_have_a_cue_and_the_rest_none() {
        assert_eq!(NoticeKind::DeviceOffline.cue(), Some(Cue::Lost));
        assert_eq!(NoticeKind::DeviceOnline.cue(), Some(Cue::Back));
        assert_eq!(NoticeKind::DeviceGone.cue(), Some(Cue::Alert));
        assert_eq!(NoticeKind::ProfileSwitched.cue(), Some(Cue::Profile));
        assert_eq!(NoticeKind::MacroRepeating.cue(), None);
        assert_eq!(NoticeKind::ModesChanged.cue(), None);
        for kind in [
            NoticeKind::RunStopped,
            NoticeKind::AppCrashed,
            NoticeKind::DeviceToConfirm,
        ] {
            assert_eq!(kind.level(), Level::Red, "{kind:?}");
            assert_eq!(kind.cue(), Some(Cue::Alert), "{kind:?}");
        }
    }

    #[test]
    fn a_sound_follows_the_kind_not_the_level() {
        // Your controls changed: a ping in game, whatever the color.
        assert_eq!(offline(1).level(), Level::Orange);
        assert_eq!(back(1, 1.2).level(), Level::Green);
        let first = Notice::DeviceOnline {
            device: device(1),
            away: None,
        };
        assert_eq!(first.level(), Level::Blue);
        // Gone past the grace: red, but orange for an optional device (go / no-go's ladder), the same alert.
        let gone = |optional| Notice::DeviceGone {
            device: device(1),
            grace: Duration::from_secs(10),
            optional,
        };
        assert_eq!(gone(false).level(), Level::Red);
        assert_eq!(gone(true).level(), Level::Orange);
        assert_eq!(gone(true).kind().cue(), Some(Cue::Alert));
        assert_eq!(NoticeKind::ProfileSwitched.level(), Level::Blue);
        assert_eq!(NoticeKind::MacroRepeating.level(), Level::Yellow);
        for kind in [
            NoticeKind::DeviceOffline,
            NoticeKind::DeviceOnline,
            NoticeKind::ProfileSwitched,
        ] {
            assert!(
                kind.level() < Level::Red && kind.cue().is_some(),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn sounds_only_in_game() {
        let mut router = Router::default();
        assert_eq!(router.cue(&offline(1), false, s(0.0)), None);
        assert_eq!(router.cue(&offline(1), true, s(0.0)), Some(Cue::Lost));
    }

    /// An add-on's outage: one sound, its "stopped" the same toast's next turn, silent.
    #[test]
    fn an_add_ons_stopped_is_the_same_story_without_a_sound() {
        let lost = |why, again| Notice::AddonLost {
            game: "Star Citizen".into(),
            why,
            again,
        };
        let first = lost(AddonLostWhy::Silent, false);
        let stopped = lost(AddonLostWhy::Stopped, true);
        assert_eq!(first.story(), stopped.story());
        assert_eq!(first.level(), Level::Red);
        let mut router = Router::default();
        assert_eq!(router.cue(&first, true, s(0.0)), Some(Cue::Alert));
        assert_eq!(router.cue(&stopped, true, s(30.0)), None);
    }

    /// An add-on's trouble at connect: a turn of its own toast, at the doctor's level; loud only on a required one, red.
    #[test]
    fn an_add_ons_trouble_is_its_story_loud_only_when_required() {
        use crate::setup::AddonProblem as P;
        let trouble = |what, required| Notice::AddonTrouble {
            device: DeviceId::game("star-citizen"),
            game: "Star Citizen".into(),
            what,
            required,
        };
        let missing = || P::Missing(vec!["gear".into()]);
        let lost = Notice::AddonLost {
            game: "Star Citizen".into(),
            why: AddonLostWhy::Silent,
            again: false,
        };
        assert_eq!(trouble(missing(), true).story(), lost.story());
        // Missing names: orange, required or not (the add-on still runs).
        assert_eq!(trouble(missing(), true).level(), Level::Orange);
        assert_eq!(trouble(missing(), false).level(), Level::Orange);
        let other = || P::OtherVersion { theirs: 2 };
        assert_eq!(trouble(other(), true).level(), Level::Red);
        assert_eq!(trouble(P::CantStart, false).level(), Level::Red);
        assert_eq!(trouble(missing(), true).home(), Home::Bell);
        let mut router = Router::default();
        assert_eq!(
            router.cue(&trouble(P::CantStart, false), true, s(0.0)),
            None
        );
        assert_eq!(
            router.cue(&trouble(missing(), true), true, s(0.0)),
            None,
            "orange: no sound"
        );
        assert_eq!(
            router.cue(&trouble(other(), true), true, s(0.0)),
            Some(Cue::Alert)
        );
    }

    #[test]
    fn a_drop_then_back_plays_both() {
        let mut router = Router::default();
        assert_eq!(router.cue(&offline(1), true, s(0.0)), Some(Cue::Lost));
        assert_eq!(router.cue(&back(1, 0.8), true, s(0.8)), Some(Cue::Back));
    }

    #[test]
    fn online_at_start_is_silent() {
        let mut router = Router::default();
        let first = Notice::DeviceOnline {
            device: device(1),
            away: None,
        };
        assert_eq!(router.cue(&first, true, s(0.0)), None);
    }

    #[test]
    fn the_same_cue_waits_its_gap() {
        let mut router = Router::default();
        assert_eq!(router.cue(&offline(1), true, s(0.0)), Some(Cue::Lost));
        // A flapping device, or a second one dropping at once: one cue.
        assert_eq!(router.cue(&offline(2), true, s(1.0)), None);
        assert_eq!(router.cue(&offline(1), true, s(3.5)), Some(Cue::Lost));
    }

    #[test]
    fn stop_tokens_are_unique_and_read_back() {
        let mut seen = std::collections::BTreeSet::new();
        for cause in StopCause::ALL {
            assert!(seen.insert(cause.token()), "{cause:?}'s token twice");
            assert_eq!(StopCause::from_token(cause.token()), Some(cause));
            assert_eq!(
                StopCause::from_log_line(&cause.log_line()),
                Some(Some(cause))
            );
        }
        // Every helper has its "twice" cause listed.
        for helper in Helper::ALL {
            assert!(StopCause::ALL.contains(&StopCause::HelperTwice(helper)));
        }
    }

    #[test]
    fn stop_tokens_stay_as_released() {
        // Old session logs must read the same: a token is never renamed.
        let tokens: Vec<_> = StopCause::ALL.iter().map(|c| c.token()).collect();
        assert_eq!(
            tokens,
            [
                "focus_watcher_twice",
                "device_listing_twice",
                "leds_twice",
                "controller_twice",
                "vjoy_write",
                "window_crashes",
                "window_wont_open",
            ]
        );
    }

    #[test]
    fn a_stop_line_from_a_newer_version_reads_as_unknown() {
        assert_eq!(
            StopCause::from_log_line("stopped: something_new"),
            Some(None)
        );
        assert_eq!(
            StopCause::from_log_line("stopped: vjoy_write \r"),
            Some(Some(StopCause::VJoyWrite))
        );
        // Not a stop line: the English one beside it, or any other.
        assert_eq!(StopCause::from_log_line("RED FLAG: run stopped: x"), None);
        assert_eq!(StopCause::from_log_line("Switched on in 39 ms"), None);
    }

    #[test]
    fn run_stopped_skips_the_gap() {
        // A helper crashing again right after its restart: "restarted", then "run stopped" a second later.
        let mut router = Router::default();
        let crashed = Notice::HelperCrashed {
            helper: Helper::DeviceListing,
            why: "crashed".into(),
        };
        let stopped = Notice::RunStopped {
            cause: StopCause::HelperTwice(Helper::DeviceListing),
            detail: "device listing crashed twice".into(),
        };
        assert_eq!(router.cue(&crashed, true, s(0.0)), Some(Cue::Alert));
        assert_eq!(router.cue(&stopped, true, s(1.0)), Some(Cue::Alert));
    }

    #[test]
    fn settings_silence_all_or_one_kind() {
        let settings: NotificationSettings = toml::from_str(
            "[sounds]
             profile_switched = false",
        )
        .unwrap();
        assert!(settings.sound);
        assert_eq!(settings.cue_for(NoticeKind::ProfileSwitched), None);
        assert_eq!(settings.cue_for(NoticeKind::DeviceOffline), Some(Cue::Lost));
        // On for a kind with no sound of its own: still none.
        let settings: NotificationSettings = toml::from_str("sounds.modes_changed = true").unwrap();
        assert_eq!(settings.cue_for(NoticeKind::ModesChanged), None);
        let off: NotificationSettings = toml::from_str("sound = false").unwrap();
        assert_eq!(off.cue_for(NoticeKind::DeviceGone), None);
    }

    #[test]
    fn settings_reject_unknown_kinds() {
        let err = toml::from_str::<NotificationSettings>("sounds.device_lost = false").unwrap_err();
        assert!(err.to_string().contains("device_offline"), "{err}");
        assert!(toml::from_str::<NotificationSettings>("volume = 3").is_err());
    }

    #[test]
    fn repeats_merge_within_the_window() {
        let mut repeats = Repeats::default();
        assert_eq!(repeats.count(&back(1, 1.0), s(0.0)), 1);
        assert_eq!(repeats.count(&back(1, 1.3), s(2.0)), 2);
        assert_eq!(repeats.count(&back(1, 1.1), s(6.5)), 3);
        // Too late: a new line.
        assert_eq!(repeats.count(&back(1, 1.1), s(12.0)), 1);
        // Another device: a new line.
        assert_eq!(repeats.count(&back(2, 1.1), s(12.5)), 1);
    }

    #[test]
    fn a_doctor_finding_plays_the_alert_only_when_red_and_not_fixed() {
        let setup = |level, change| Notice::Setup {
            check: Check::HidHideInstalled,
            problem: Problem::HidHideMissing,
            level,
            change,
        };
        let mut router = Router::default();
        assert_eq!(
            router.cue(&setup(Level::Orange, Change::Found), true, s(0.0)),
            None
        );
        assert_eq!(
            router.cue(&setup(Level::Red, Change::Fixed), true, s(0.0)),
            None
        );
        assert_eq!(
            router.cue(&setup(Level::Red, Change::Worse), true, s(0.0)),
            Some(Cue::Alert)
        );
        assert_eq!(setup(Level::Red, Change::Fixed).level(), Level::Green);
        assert_eq!(setup(Level::Gray, Change::Found).level(), Level::Gray);
    }

    #[test]
    fn the_kinds_the_doctor_took_over_still_read_from_settings() {
        // A settings.toml written before: `hidden_by_hidhide = false` now silences the doctor's alert.
        let read: NotificationSettings =
            toml::from_str("sounds = { hidden_by_hidhide = false, setup = false }").unwrap();
        assert_eq!(read.sounds.get(&NoticeKind::Setup), Some(&false));
    }

    #[test]
    fn repeats_restart_after_something_else() {
        let mut repeats = Repeats::default();
        assert_eq!(repeats.count(&offline(1), s(0.0)), 1);
        assert_eq!(repeats.count(&back(1, 0.5), s(0.5)), 1);
        assert_eq!(repeats.count(&offline(1), s(1.0)), 1);
        repeats.interrupted();
        assert_eq!(repeats.count(&offline(1), s(1.5)), 1);
        assert_eq!(repeats.count(&offline(1), s(2.0)), 2);
    }
}
