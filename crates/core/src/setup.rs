//! What the doctor finds in the setup (DESIGN.md "The doctor (Valentino)"), typed, never a sentence: the doctor
//! (`sidestick-doctor`) decides it, the GUI and the CLI word it. Here in core so a notification can carry it
//! ([`crate::notice::Notice::Setup`]): the doctor depends on core, not the other way.

use crate::input::{Axis, DeviceId};
use crate::output::VJoyId;

/// What was found, with what the GUI needs to word it. The variant is the fix key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    VjoyMissing,
    VjoyDisabled,
    /// vJoy's DLL and its driver aren't the same version (a half-done install or update): nothing reaches vJoy
    /// reliably. Versions as vJoy reports them (`0x219` = 2.1.9).
    VjoyMismatch {
        dll: u16,
        driver: u16,
    },
    /// The old abandoned vJoy (2.1.9 or older) rather than the maintained fork.
    VjoyLegacy {
        driver: u16,
    },
    /// Our vJoy control is adding or changing vJoy devices: its driver restarts. Until it ends.
    VjoyChanging,
    /// vJoy didn't answer within the launch's wait (its DLL or driver hanging): red, nothing can reach it (a probe that
    /// times out lands as a problem, the doctor opens on it).
    VjoyNoAnswer,
    /// "Joystick Gremlin is using vJoy 2. Close it to use this profile." `used`: the profile drives it (red), else yellow.
    ///
    VjoyHeld {
        device: VJoyId,
        holder: Holder,
        used: bool,
    },
    /// A vJoy device the profile writes to isn't configured at all.
    VjoyDeviceMissing {
        device: VJoyId,
    },
    /// A vJoy device lacks what the profile writes to it: the axes missing, the buttons and hats it needs
    /// (only when it has fewer).
    VjoyTooSmall {
        device: VJoyId,
        axes: Vec<Axis>,
        buttons: Option<u16>,
        hats: Option<u8>,
    },
    HidHideMissing,
    /// Installed, its driver not running: it hides nothing.
    HidHideStopped,
    /// Our exe isn't on HidHide's whitelist. `blocking`: HidHide hides a device the profile uses (red),
    /// else it bites as soon as one is (orange).
    NotWhitelisted {
        blocking: bool,
    },
    /// HidHide's window is open and its last reading said we're not on its whitelist: maybe fixed by now, we can't
    /// read it until the window closes ("HidHide is still open", not a stale "not whitelisted").
    /// At [`Problem::NotWhitelisted`]'s level, so it still holds first run.
    HidHideStillOpen,
    /// Windows lists the device as plugged in but DirectInput can't see it: HidHide hides it from us (found
    /// without reading HidHide's settings).
    HiddenFromUs {
        device: DeviceId,
    },
    /// Games see this device as well as vJoy.
    NotHidden {
        device: DeviceId,
    },
    /// HidHide's switch is off: these many devices the profile uses are visible to games (one card for all).
    HidHideOff {
        devices: usize,
    },
    /// These many devices are plugged in but hidden from us by HidHide (we're off its whitelist): orange under Devices,
    /// pointing at HidHide's red, no notification of its own.
    DevicesOutOfSight {
        devices: usize,
    },
    /// HidHide's settings couldn't be read: "check by hand".
    HidHideUnreadable,
    /// HidHide didn't answer within the launch's wait: orange, the devices still work, only their hiding is unknown.
    HidHideNoAnswer,
    /// `bindings.toml` (`file`) doesn't load, a hand-edit mistake most often: the devices stay as last read (`kept`: nothing stops
    /// working, so it never blocks Switch on), or none is known (it never loaded). `error` in the CLI's English.
    BindingsUnreadable {
        file: String,
        kept: bool,
        error: String,
    },
    /// Windows didn't list the devices within the launch's wait (DirectInput hanging, a game holding it): red.
    DevicesUnlisted,
    /// The devices' details (Windows' plugged-in list, HidHide's settings, their LEDs) not read within the time limit,
    /// the listing in: orange, the devices work.
    DevicesNoAnswer,
    /// HidHide's own window is open, so its driver refused our read: what was read last stands.
    HidHideBusy,
    /// Game controllers Windows lists that our list doesn't have yet, right after HidHide stopped hiding them from us:
    /// a quiet gray line that holds first run's Continue until they show (else the doctor is green for a few seconds
    /// before the devices come).
    DevicesArriving,
    /// `doubt`: one like it is plugged in, for the user to say on its card ("Which device is this?"), so "plugged in?" isn't the
    /// question.
    DeviceOffline {
        device: DeviceId,
        required: bool,
        doubt: bool,
    },
    /// Plugged in, but another program holds it and only one can (a Loupedeck's port, Logitech's software: EDGE_CASES
    /// D36). At [`Problem::DeviceOffline`]'s level: what it drives does nothing either.
    DeviceBusy {
        device: DeviceId,
        required: bool,
        by: HeldBy,
    },
    /// It dropped out this many times this session (3 or more): a port or power to look at. Until "Got it" (live health
    /// takes it over later).
    Dropouts {
        device: DeviceId,
        times: u32,
    },
    /// A wait that keeps coming this session ([`Wait::TIMES`] times or [`Wait::SECS`] seconds in all), as the dropouts do:
    /// something to look at, not a moment's hiccup (DESIGN.md "The doctor", "A wait that keeps coming becomes a finding").
    /// Orange, until "Got it", which clears it until it comes again.
    WaitsKeepComing {
        wait: Wait,
        times: u32,
        /// Its time in all this session, ended waits only.
        secs: u32,
    },
    /// Identical devices with no serial: which is which isn't known. `leds`: a brand whose LEDs we drive, none on them
    /// until they're told apart (DESIGN.md "The missing helpers' planning pass", identical devices).
    IdenticalDevices {
        product: String,
        count: usize,
        leds: bool,
        /// One of them bound (the first in the listing): "Tell them apart" opens on its twins. None: no button.
        twin: Option<DeviceId>,
    },
    /// Devices plugged in whose axes aren't all calibrated (one never set up, an axis skipped or not measured):
    /// "Axes to calibrate: [devices]", one card for them all, each device's calibration in turn (DESIGN.md "The doctor"
    /// point 9, step 4, the onboarding; two setups, never chained).
    AxesToCalibrate {
        devices: Vec<DeviceId>,
    },
    /// Devices plugged in with LEDs not set up yet: "LEDs to set up: [devices]", after the axes' card.
    LedsToSetUp {
        devices: Vec<DeviceId>,
    },
    /// Not in our library but standard (LampArray): it works.
    LedStandard {
        product: String,
    },
    /// Not in our library. `ask`: "help us add it?" not asked yet (asked once). `usb`: its USB vendor and product
    /// IDs, the model the share is about and "No thanks" is kept by (DESIGN.md "LED control", unknown devices).
    LedUnknown {
        product: String,
        usb: (u16, u16),
        ask: bool,
    },
    /// A vendor tool that may fight us over the LEDs (G2).
    LedVendorTool {
        program: String,
    },
    /// A game telemetry add-on the profile uses (IDEAS.md "Step 1, PR 3", point 6): its row says where it stands.
    /// `game`: its game's name, from its list file.
    Addon {
        device: DeviceId,
        game: String,
        what: AddonProblem,
    },
    /// A folder of the add-ons folder SideStick won't run: orange, with "Delete it".
    AddonFolder {
        folder: String,
        why: crate::game::addon::Refusal,
    },
    /// SideStick itself runs as administrator: never needed, and it breaks the single copy (K1).
    AppElevated,
    /// The game in front runs as administrator (or may: `sure` false), so Windows keeps our keys and mouse
    /// buttons from it; vJoy still reaches it (K1).
    GameElevated {
        game: String,
        sure: bool,
    },
    /// The last session ended badly (DESIGN.md "The doctor" point 9, step 5): the "What happened" block while not
    /// seen, a gray note on the Last session line once its "Got it" is clicked (and for a session that just ended
    /// badly), "Send a report…" on it.
    LastSession(LastSession),
    CheckupNotRun,
    /// The checkup was put off ("Later").
    CheckupLater,
    /// A device reports this slowly (its calibration measured it): "try another USB port" (yellow).
    SlowReports {
        device: DeviceId,
        hz: u32,
    },
    /// A device sends its data without signaling it (D14): the engine reads it every millisecond instead (a note).
    NotSignaling {
        device: DeviceId,
    },
    /// The checkup wrote to this vJoy device and never read it back: games won't see it either (orange).
    VjoyNoReadBack {
        device: VJoyId,
    },
    /// The checkup read this vJoy device back off the values written (rescaled, maybe turned round): a calibration in
    /// Windows (`joy.cpl`) changes what games get (orange).
    VjoyCalibrated {
        device: VJoyId,
    },
    /// An axis shakes `tenths` / 10 times more at rest than at its calibration (the checkup's hands off): yellow.
    Noisier {
        device: DeviceId,
        axis: Axis,
        tenths: u32,
    },
    /// Windows' game controller list or a device's open took this long (a ghost device, a driver): a note.
    SlowDeviceList {
        ms: u32,
    },
}

/// The program holding a vJoy device, as much as we could learn of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holder {
    pub pid: Option<u32>,
    /// Its exe file name (`joystick_gremlin.exe`), when we may read it.
    pub program: Option<String>,
}

/// What a finding is about: with its check, it says which finding it is from one run to the next, whatever its
/// severity (DESIGN.md "The doctor", point 8: a change is a notification).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Subject {
    /// The setup as a whole (vJoy, HidHide, the last session, the checkup).
    Setup,
    Vjoy(VJoyId),
    Device(DeviceId),
    /// A product, a program or a game, by name.
    Named(String),
    /// A wait that keeps coming: one card per wait.
    Wait(Wait),
}

/// The other program that holds a device ([`Problem::DeviceBusy`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldBy {
    /// Logitech's software, which keeps a Loupedeck with its window closed: quit from its icon near the clock, it lets go.
    Logitech,
    /// One we can't name.
    Other,
}

/// A wait the doctor counts (DESIGN.md "The doctor", "A wait that keeps coming becomes a finding"): vJoy, HidHide or the
/// devices not answering, Windows not listing the devices. Not "vJoy is being changed" (the user's own doing), nor a
/// device offline (the dropouts').
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Wait {
    VjoyNoAnswer,
    HidHideNoAnswer,
    DevicesUnlisted,
    DevicesNoAnswer,
}

impl Wait {
    pub const ALL: [Wait; 4] = [
        Wait::VjoyNoAnswer,
        Wait::HidHideNoAnswer,
        Wait::DevicesUnlisted,
        Wait::DevicesNoAnswer,
    ];
    /// This many times in a session makes it a finding.
    pub const TIMES: u32 = 3;
    /// Or this long in all, its ended waits added up.
    pub const SECS: u32 = 9;

    /// The wait a finding is, if it's one the doctor counts.
    pub fn of(problem: &Problem) -> Option<Wait> {
        match problem {
            Problem::VjoyNoAnswer => Some(Wait::VjoyNoAnswer),
            Problem::HidHideNoAnswer => Some(Wait::HidHideNoAnswer),
            Problem::DevicesUnlisted => Some(Wait::DevicesUnlisted),
            Problem::DevicesNoAnswer => Some(Wait::DevicesNoAnswer),
            _ => None,
        }
    }

    /// The finding it is.
    pub fn problem(self) -> Problem {
        match self {
            Wait::VjoyNoAnswer => Problem::VjoyNoAnswer,
            Wait::HidHideNoAnswer => Problem::HidHideNoAnswer,
            Wait::DevicesUnlisted => Problem::DevicesUnlisted,
            Wait::DevicesNoAnswer => Problem::DevicesNoAnswer,
        }
    }
}

impl Problem {
    /// What a finding is about.
    pub fn subject(&self) -> Subject {
        match self {
            Problem::Addon { device, .. } => Subject::Device(*device),
            Problem::AddonFolder { folder, .. } => Subject::Named(folder.clone()),
            Problem::VjoyHeld { device, .. }
            | Problem::VjoyDeviceMissing { device }
            | Problem::VjoyTooSmall { device, .. }
            | Problem::VjoyNoReadBack { device }
            | Problem::VjoyCalibrated { device } => Subject::Vjoy(*device),
            Problem::HiddenFromUs { device }
            | Problem::NotHidden { device }
            | Problem::DeviceOffline { device, .. }
            | Problem::DeviceBusy { device, .. }
            | Problem::Dropouts { device, .. }
            | Problem::SlowReports { device, .. }
            | Problem::NotSignaling { device }
            | Problem::Noisier { device, .. } => Subject::Device(*device),
            Problem::IdenticalDevices { product, .. }
            | Problem::LedStandard { product }
            | Problem::LedUnknown { product, .. } => Subject::Named(product.clone()),
            Problem::LedVendorTool { program } => Subject::Named(program.clone()),
            Problem::WaitsKeepComing { wait, .. } => Subject::Wait(*wait),
            Problem::GameElevated { game, .. } => Subject::Named(game.clone()),
            Problem::VjoyMissing
            | Problem::VjoyNoAnswer
            | Problem::HidHideNoAnswer
            | Problem::DevicesUnlisted
            | Problem::DevicesNoAnswer
            | Problem::VjoyDisabled
            | Problem::VjoyMismatch { .. }
            | Problem::VjoyLegacy { .. }
            | Problem::VjoyChanging
            | Problem::HidHideMissing
            | Problem::HidHideStopped
            | Problem::NotWhitelisted { .. }
            | Problem::HidHideStillOpen
            | Problem::HidHideUnreadable
            | Problem::HidHideBusy
            | Problem::DevicesArriving
            | Problem::HidHideOff { .. }
            | Problem::DevicesOutOfSight { .. }
            | Problem::AppElevated
            | Problem::LastSession(_)
            | Problem::BindingsUnreadable { .. }
            | Problem::CheckupNotRun
            | Problem::CheckupLater
            | Problem::SlowDeviceList { .. }
            | Problem::AxesToCalibrate { .. }
            | Problem::LedsToSetUp { .. } => Subject::Setup,
        }
    }
}

/// What an add-on's row says ([`Problem::Addon`]), its level set by the rule: red for failures, orange when it doesn't
/// block, gray for information.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddonProblem {
    /// Its game closed (or not started yet): the usual case before a flight. Gray.
    Waits,
    /// Crashed, started again after its wait. Orange.
    Restarting,
    /// Kept crashing: "Start it again". Red.
    Stopped,
    /// SideStick runs as administrator: no add-on starts. Red.
    NotWhileAdmin,
    /// Its exe gone, or it said another signature than its file's. Red.
    CantStart,
    /// It speaks another version of the wire (`theirs`): too old, or it needs a newer SideStick. Red.
    OtherVersion { theirs: u32 },
    /// Its game's server sends nothing. Red when required, orange otherwise.
    NoData,
    /// The profile reads names it doesn't have ("gear is extended"). Orange, required or not.
    Missing(Vec<String>),
    /// It can't use the file it needs, by the name its card says (`file`): "Can't find SimConnect" or "Can't load
    /// SimConnect", "Find it…". Red.
    NeedsFile {
        file: String,
        trouble: crate::game::addon::FileTrouble,
    },
    /// Before its real try: the file the user pointed at is gone, or its last try failed ("Couldn't find SimConnect last
    /// time"), "Find it…". Orange.
    FileWarning {
        file: String,
        warning: crate::game::addon::FileWarning,
    },
}

impl AddonProblem {
    /// Its level in the doctor: failures red, what doesn't block orange, information gray; what the
    /// profile can do without (an optional add-on) orange where a required one is red. Never blocks Switch on (point 8:
    /// the game starts after it).
    pub fn level(&self, required: bool) -> crate::level::Level {
        use crate::level::Level;
        match self {
            AddonProblem::Waits => Level::Gray,
            AddonProblem::Restarting => Level::Orange,
            AddonProblem::Stopped
            | AddonProblem::NotWhileAdmin
            | AddonProblem::CantStart
            | AddonProblem::OtherVersion { .. } => Level::Red,
            // Its file can't be used: red when required; an optional one's orange at most, On too (silent when optional,
            // so never more than orange).
            AddonProblem::NeedsFile { .. } => match required {
                true => Level::Red,
                false => Level::Orange,
            },
            // A name it doesn't have: orange, required or not (the add-on still runs, as a missing
            // button after a device's count changed).
            AddonProblem::Missing(_) => Level::Orange,
            // Not tried yet this session: a warning; an optional add-on's a gray note, nothing asked at
            // Switch on, as an optional device missing (DESIGN.md "Missing at Switch on: a gray
            // note, no question"). Its real try failing is still told once: red, orange for an optional one.
            AddonProblem::FileWarning { .. } => match required {
                true => Level::Orange,
                false => Level::Gray,
            },
            AddonProblem::NoData => match required {
                true => Level::Red,
                false => Level::Orange,
            },
        }
    }
}

/// How a doctor's finding changed since its last check: each change is a notification (DESIGN.md "The doctor",
/// point 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// New since the last check (at the start: there).
    Found,
    /// Worse than at the last check (orange → red).
    Worse,
    /// Better than at the last check, still to fix (red → orange: a device ticked optional while away): its
    /// toast replaces the red one.
    Better,
    /// Gone since the last check.
    Fixed,
}

/// What the last session left (DESIGN.md "The doctor" point 9, step 5), as the doctor shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastSession {
    pub end: LastEnd,
    /// "Got it" clicked this session (the crash files marked seen): a gray note until the next session.
    pub seen: bool,
}

/// How the last session ended, when it didn't end normally.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LastEnd {
    /// Case 1: a crash file not seen yet. `cause`: a stop that is a crash (a helper twice, the window's crashes)
    /// lends its words, else "Something went wrong"; `more`: older crash files not seen either ("and 2 more before
    /// it"), the report carrying the newest.
    Crashed {
        cause: Option<crate::notice::StopCause>,
        more: usize,
    },
    /// Case 2: it switched off by itself and the app ended right after (`None`: a cause this version doesn't know).
    Stopped(Option<crate::notice::StopCause>),
    /// Case 3: no end line and nothing crashed (the PC restarted, lost power, a blue screen): a gray note, no window.
    EndedBadly,
}

impl LastSession {
    /// From the reader's verdict (`more`: the older crash files not seen); `None` when there's nothing to say. A helper
    /// that crashed twice left two files: its words say "twice", so the first isn't "one more".
    pub fn of(what: crate::last_session::WhatHappened, more: usize) -> Option<Self> {
        use crate::last_session::WhatHappened as W;
        let end = match what {
            W::Nothing => return None,
            W::Crashed { cause } => LastEnd::Crashed {
                cause,
                more: match cause {
                    Some(crate::notice::StopCause::HelperTwice(_)) => more.saturating_sub(1),
                    _ => more,
                },
            },
            W::Stopped(cause) => LastEnd::Stopped(cause),
            W::EndedBadly => LastEnd::EndedBadly,
        };
        Some(Self { end, seen: false })
    }

    /// The "What happened" block shows it (the doctor's window opens with it): a crash or a stop not seen yet. A
    /// session that just ended badly is a gray note only (likely not ours: a window would be noise).
    pub fn has_block(&self) -> bool {
        !self.seen && self.end != LastEnd::EndedBadly
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::last_session::WhatHappened;
    use crate::notice::{Helper, StopCause};

    #[test]
    fn a_helper_crashing_twice_isn_t_one_more_crash() {
        let twice = Some(StopCause::HelperTwice(Helper::Leds));
        let of =
            |cause, more| LastSession::of(WhatHappened::Crashed { cause }, more).map(|s| s.end);
        assert_eq!(
            of(twice, 1),
            Some(LastEnd::Crashed {
                cause: twice,
                more: 0
            })
        );
        assert_eq!(
            of(twice, 3),
            Some(LastEnd::Crashed {
                cause: twice,
                more: 2
            })
        );
        assert_eq!(
            of(None, 2),
            Some(LastEnd::Crashed {
                cause: None,
                more: 2
            })
        );
        assert_eq!(LastSession::of(WhatHappened::Nothing, 4), None);
    }
}
