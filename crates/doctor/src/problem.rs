//! What a check found, typed (never a sentence: the GUI translates, the CLI prints English), with its level
//! (red, orange or gray so far: DESIGN.md GUI "Levels") and the one-click helpers that go with its fix (DESIGN.md
//! "The doctor (Valentino)", points 4 and 7). [`Problem`] itself lives in core (`sidestick_core::setup`), so a
//! notification can carry it.

use sidestick_core::input::DeviceId;
pub use sidestick_core::level::Level;
pub use sidestick_core::setup::{
    AddonProblem, Holder, LastEnd, LastSession, Problem, Subject, Wait,
};

use crate::check::{Check, Group};

/// One thing a check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub level: Level,
    pub problem: Problem,
}

/// A one-click helper on a finding's card. None changes anything itself (the doctor guides, the user changes), but
/// "Turn vJoy on": the user's click and Windows' admin prompt are the user's action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Helper {
    /// Our vJoy control (the pre-map's second part), not vJoy's own configuration tool.
    OpenVjoyControl,
    /// "Turn vJoy on": our vJoy control runs vJoy's `vJoyConfig enable on`, as admin (the "vJoy disabled" card).
    TurnVjoyOn,
    OpenHidHide,
    /// Windows' Game Controllers panel (`joy.cpl`), where a calibration on a vJoy device is reset: the user resets it.
    OpenGameControllers,
    /// Copies our exe's path, then opens HidHide (two helpers merged: one follows the other).
    CopyPathAndOpenHidHide,
    /// The guide, at this check's section.
    OpenGuide(Check),
    /// "Calibrate": each of these devices' axes in turn (the onboarding's "Axes to calibrate" card).
    CalibrateAxes(Vec<DeviceId>),
    /// "Set up": each of these devices' LEDs in turn (the "LEDs to set up" card).
    SetUpLeds(Vec<DeviceId>),
    /// "Tell them apart…": the window naming these twins (DESIGN.md "Identical devices", point 1), opened on this one's.
    TellApart(DeviceId),
    /// "Help us add it…": the anonymous share of this model's LED details (USB vendor and product IDs).
    ShareLed(u16, u16),
    /// "No thanks" to the share: this model is never asked again on this PC (`settings.toml [doctor] led_asked`).
    NoThanksLed(u16, u16),
    /// The crash file, shown in its folder.
    ShowCrashFile,
    /// This file, shown in its folder.
    ShowFile(String),
    /// "Got it" on the "What happened" block (DESIGN.md "The doctor" point 9, step 5): the crash files counted as seen
    /// (Switch on keeps its own mark), the line a gray note until the next session.
    LastSessionSeen,
    SendReport,
    RunCheckup,
    /// "Got it": the dropouts said, the finding cleared until the device drops again.
    GotIt(DeviceId),
    /// "Got it" on a wait that keeps coming: cleared until it comes again.
    GotItWait(sidestick_core::setup::Wait),
    /// "Make it optional…": home, the device card's "Optional" tick pointed out (it changes nothing
    /// itself).
    NotNeeded(DeviceId),
    /// "Start it again": an add-on stopped after its restarts (IDEAS.md "Step 1, PR 3", point 7).
    AddonStartAgain(DeviceId),
    /// "Find it…": a file picker for the file an add-on needs (`[needs]`: "Can't find SimConnect"), then it starts again.
    /// Reached from the warnings before its real try (Off); the red states come only while On, where the doctor
    /// keeps what it said Off: their card and notification carry it.
    AddonFindFile(DeviceId),
    /// The add-ons folder, in the Explorer.
    OpenAddonsFolder,
    /// Our releases page, "check the web page for updates".
    OpenReleases,
    /// "Delete it": a folder SideStick won't run, to the Recycle Bin (it most likely got there
    /// without the user wanting it).
    DeleteAddonFolder(String),
}

/// The doctor's line a finding shows on: a notification carries only its problem, and a fixed one says its group
/// ("vJoy: fixed"). Every problem named, so a new one must say.
pub fn group_of(problem: &Problem) -> Group {
    match problem {
        Problem::VjoyMissing
        | Problem::VjoyDisabled
        | Problem::VjoyMismatch { .. }
        | Problem::VjoyLegacy { .. }
        | Problem::VjoyChanging
        | Problem::VjoyNoAnswer
        | Problem::VjoyHeld { .. }
        | Problem::VjoyDeviceMissing { .. }
        | Problem::VjoyTooSmall { .. } => Group::Vjoy,
        Problem::HidHideMissing
        | Problem::HidHideStopped
        | Problem::HidHideNoAnswer
        | Problem::NotWhitelisted { .. }
        | Problem::HidHideStillOpen
        | Problem::HiddenFromUs { .. }
        | Problem::HidHideBusy
        | Problem::NotHidden { .. }
        | Problem::HidHideOff { .. }
        | Problem::HidHideUnreadable => Group::HidHide,
        Problem::DevicesUnlisted
        | Problem::DevicesNoAnswer
        | Problem::DevicesOutOfSight { .. }
        | Problem::DevicesArriving
        | Problem::DeviceOffline { .. }
        | Problem::DeviceBusy { .. }
        | Problem::Dropouts { .. }
        | Problem::IdenticalDevices { .. }
        | Problem::AxesToCalibrate { .. } => Group::Devices,
        Problem::LedsToSetUp { .. }
        | Problem::LedStandard { .. }
        | Problem::LedUnknown { .. }
        | Problem::LedVendorTool { .. } => Group::Leds,
        Problem::WaitsKeepComing { wait, .. } => match wait {
            Wait::VjoyNoAnswer => Group::Vjoy,
            Wait::HidHideNoAnswer => Group::HidHide,
            Wait::DevicesUnlisted | Wait::DevicesNoAnswer => Group::Devices,
        },
        Problem::Addon { .. } | Problem::AddonFolder { .. } => Group::Addons,
        Problem::AppElevated | Problem::GameElevated { .. } => Group::Administrator,
        Problem::LastSession(_) => Group::LastSession,
        Problem::BindingsUnreadable { .. } => Group::Bindings,
        Problem::CheckupNotRun
        | Problem::CheckupLater
        | Problem::SlowReports { .. }
        | Problem::NotSignaling { .. }
        | Problem::Noisier { .. }
        | Problem::VjoyNoReadBack { .. }
        | Problem::VjoyCalibrated { .. }
        | Problem::SlowDeviceList { .. } => Group::Checkup,
    }
}

/// The helpers on a finding's card, in the order shown.
pub fn helpers(problem: &Problem, check: Check) -> Vec<Helper> {
    let guide = Helper::OpenGuide(check);
    match problem {
        Problem::VjoyDeviceMissing { .. } | Problem::VjoyTooSmall { .. } => {
            vec![Helper::OpenVjoyControl, guide]
        }
        // vJoy names its holder: the title says who.
        Problem::VjoyHeld { .. } => vec![],
        Problem::NotWhitelisted { .. } | Problem::HiddenFromUs { .. } => {
            vec![Helper::CopyPathAndOpenHidHide, guide]
        }
        Problem::NotHidden { .. } | Problem::HidHideOff { .. } => {
            vec![Helper::OpenHidHide, guide]
        }
        Problem::HidHideUnreadable => vec![Helper::OpenHidHide],
        Problem::HidHideBusy | Problem::DevicesArriving | Problem::HidHideStillOpen => vec![],
        // HidHide's card has the fix: this one only points at it.
        Problem::DevicesOutOfSight { .. } => vec![],
        // "Tell them apart…" is the fix; none bound yet: no button.
        Problem::IdenticalDevices { twin, .. } => {
            twin.iter().map(|t| Helper::TellApart(*t)).collect()
        }
        Problem::CheckupNotRun | Problem::CheckupLater => {
            vec![Helper::RunCheckup]
        }
        Problem::AxesToCalibrate { devices } => vec![Helper::CalibrateAxes(devices.clone())],
        Problem::LedsToSetUp { devices } => vec![Helper::SetUpLeds(devices.clone())],
        // "No thanks" always left, "Help us add it…" right; once asked, the share stays.
        Problem::LedUnknown {
            usb: (v, p),
            ask: true,
            ..
        } => vec![Helper::NoThanksLed(*v, *p), Helper::ShareLed(*v, *p)],
        Problem::LedUnknown {
            usb: (v, p),
            ask: false,
            ..
        } => vec![Helper::ShareLed(*v, *p)],
        Problem::LedStandard { .. } => vec![],
        // The checkup's results: the dialog says them; its Run is the line's.
        Problem::SlowReports { .. }
        | Problem::NotSignaling { .. }
        | Problem::Noisier { .. }
        | Problem::VjoyNoReadBack { .. }
        | Problem::SlowDeviceList { .. } => vec![],
        Problem::VjoyCalibrated { .. } => vec![Helper::OpenGameControllers],
        // The card's fixes, the same here (IDEAS.md "Step 1, PR 3", point 6).
        Problem::Addon { device, what, .. } => match what {
            AddonProblem::Stopped => vec![Helper::AddonStartAgain(*device)],
            AddonProblem::NeedsFile { .. } | AddonProblem::FileWarning { .. } => {
                vec![Helper::AddonFindFile(*device)]
            }
            AddonProblem::CantStart => vec![Helper::OpenAddonsFolder],
            AddonProblem::OtherVersion { .. } => vec![Helper::OpenReleases],
            // As admin: the administrator line has the fix. The rest ends by itself or is the profile's (the names:
            // a link to each with the editor's check).
            _ => vec![],
        },
        Problem::AddonFolder { folder, .. } => {
            vec![
                Helper::DeleteAddonFolder(folder.clone()),
                Helper::OpenAddonsFolder,
            ]
        }
        // Nothing to do but wait: it ends by itself.
        Problem::VjoyChanging => vec![],
        // The doctor asks again by itself; nothing to click.
        Problem::VjoyNoAnswer
        | Problem::HidHideNoAnswer
        | Problem::DevicesUnlisted
        | Problem::DevicesNoAnswer => vec![],
        Problem::LastSession(s) => {
            let mut helpers = Vec::new();
            if matches!(s.end, LastEnd::Crashed { .. }) {
                helpers.push(Helper::ShowCrashFile);
            }
            if s.end != LastEnd::EndedBadly {
                helpers.push(Helper::SendReport);
            }
            if s.has_block() {
                helpers.push(Helper::LastSessionSeen);
            }
            helpers
        }
        Problem::BindingsUnreadable { file, .. } => vec![Helper::ShowFile(file.clone()), guide],
        Problem::Dropouts { device, .. } => vec![Helper::GotIt(*device)],
        Problem::WaitsKeepComing { wait, .. } => vec![Helper::GotItWait(*wait), guide],
        Problem::DeviceOffline {
            device,
            required: true,
            ..
        }
        | Problem::DeviceBusy {
            device,
            required: true,
            ..
        } => vec![Helper::NotNeeded(*device), guide],
        Problem::VjoyDisabled => vec![Helper::TurnVjoyOn, guide],
        Problem::VjoyMissing
        | Problem::VjoyMismatch { .. }
        | Problem::VjoyLegacy { .. }
        | Problem::HidHideMissing
        | Problem::HidHideStopped
        | Problem::DeviceOffline { .. }
        | Problem::DeviceBusy { .. }
        | Problem::LedVendorTool { .. }
        | Problem::AppElevated
        | Problem::GameElevated { .. } => vec![guide],
    }
}
