//! What the probes found (the facts) and what the active profile needs. Plain data: the Windows probes fill it,
//! the tests make it up.

use std::collections::{BTreeMap, BTreeSet};

use sidestick_core::input::{Axis, DeviceId};
use sidestick_core::output::{Output, VJoyId};
use sidestick_core::setup::HeldBy;
pub use sidestick_core::setup::Holder;

/// Everything the light check looks at, gathered once per run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub vjoy: VjoyFacts,
    /// Our vJoy control is changing vJoy (known by the app, not probed).
    pub vjoy_changing: bool,
    /// `bindings.toml` doesn't load (told by the app): [`Problem::BindingsUnreadable`](crate::problem::Problem).
    pub bindings: Option<crate::problem::Problem>,
    pub hidhide: HidHideFacts,
    /// HidHide's own window is open, so its driver refused our read: `hidhide` is what was read last
    /// ("busy", not "unreadable").
    pub hidhide_busy: bool,
    pub devices: DeviceFacts,
    pub leds: LedFacts,
    pub admin: AdminFacts,
    /// What the last session left, when it didn't end normally (DESIGN.md "The doctor" point 9, step 5).
    pub last_session: Option<sidestick_core::setup::LastSession>,
    pub checkup: CheckupState,
    /// What the checkup and the calibrations measured, worth saying (DESIGN.md, "The checkup is the deep probes"): the
    /// app makes it from `checkup.toml` (`checkup::Results::findings`, `checkup::Baseline::findings`).
    pub checkup_found: Vec<crate::problem::Finding>,
    /// The waits that kept coming this session (the app counts them from the doctor's own findings, not probed): the
    /// wait, how many times, its seconds in all. Those past [`sidestick_core::setup::Wait::TIMES`] or
    /// [`sidestick_core::setup::Wait::SECS`], not "Got it" since.
    pub waits_kept: Vec<(sidestick_core::setup::Wait, u32, u32)>,
    /// The add-ons (told by the app).
    pub addons: AddonFacts,
}

/// The game telemetry's add-ons, as the app knows them (told, not probed: the engine while On, home while Off; IDEAS.md
/// "Step 1, PR 3", point 6).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AddonFacts {
    /// The add-ons the profile uses, in the add-ons folder's order.
    pub used: Vec<AddonFact>,
    /// The add-ons folder's folders SideStick won't run: the folder's name and why.
    pub refused: Vec<(String, sidestick_core::game::addon::Refusal)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddonFact {
    pub device: sidestick_core::input::DeviceId,
    /// Its game's name, from its list file.
    pub game: String,
    /// Not optional in the profile.
    pub required: bool,
    pub state: sidestick_core::game::addon::AddonState,
    /// The names the profile reads that it doesn't have.
    pub missing: Vec<String>,
    /// The file it needs, as its card says it ("SimConnect"), if its list file has `[needs]`.
    pub needs: Option<String>,
}

/// The newest driver of the old abandoned vJoy (2.1.9, as vJoy reports it); the maintained fork is 2.2 and up.
pub const LAST_LEGACY_VJOY: u16 = 0x219;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VjoyFacts {
    /// `vJoyInterface.dll` isn't there.
    NotInstalled,
    /// Installed, its driver disabled.
    Disabled,
    /// Its DLL and its driver aren't the same version (a half-done install or update).
    Mismatch { dll: u16, driver: u16 },
    /// Didn't answer within the launch's wait (`landing`'s time limits).
    NoAnswer,
    Ready {
        /// The driver's version: [`LAST_LEGACY_VJOY`] or older is the old abandoned vJoy.
        driver: u16,
        /// The vJoy devices configured, by number.
        devices: BTreeMap<VJoyId, VjoyDevice>,
    },
}

/// Who runs as administrator (K1).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AdminFacts {
    /// SideStick itself.
    pub app: bool,
    /// The game in front, when the active profile sends keys or mouse buttons (else it doesn't matter).
    pub game: Option<GameFacts>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameFacts {
    /// Its exe name.
    pub name: String,
    /// Runs as administrator. `None`: Windows won't say (it may).
    pub elevated: Option<bool>,
}

/// One configured vJoy device.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VjoyDevice {
    pub axes: BTreeSet<Axis>,
    pub buttons: u16,
    pub hats: u8,
    /// Another program feeds it (vJoy says "busy").
    pub held_by: Option<Holder>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HidHideFacts {
    NotInstalled,
    /// Installed, its driver not running: it hides nothing.
    Stopped,
    /// Installed, but its settings couldn't be read (another version, the driver refusing): the doctor never
    /// depends on reading them (DESIGN.md, probes).
    Unreadable,
    /// Didn't answer within the launch's wait.
    NoAnswer,
    Read {
        /// HidHide's "hide" switch is on.
        active: bool,
        /// Our exe is on its whitelist.
        whitelisted: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeviceFacts {
    /// The devices the active profile uses (empty with no profile).
    pub used: Vec<UsedDevice>,
    /// Devices plugged in that no part of the profile uses (or no profile), held by another program: a new user reads why theirs
    /// does nothing.
    pub held_unused: Vec<(DeviceId, HeldBy)>,
    /// Sets of identical devices with no serial to tell them apart, by product name.
    pub identical: Vec<IdenticalSet>,
    /// Devices that dropped out 3 times or more this session, with how many, not "Got it" since.
    pub dropouts: Vec<(DeviceId, u32)>,
    /// Devices plugged in with axes, not all of them calibrated (never set up, an axis skipped or not measured),
    /// whether a profile uses them or not: the onboarding sets them up before any profile (DESIGN.md "The doctor"
    /// point 9, step 4).
    pub need_axes: Vec<DeviceId>,
    /// Devices plugged in with LEDs we can set (a Virpil) not set up yet: the "LEDs to set up" card, after the axes'.
    pub need_leds: Vec<DeviceId>,
    /// Game controllers Windows lists that HidHide hides and DirectInput doesn't see, counted only while the
    /// profile uses no device (a new user's start, or no profile): with nothing used to judge by, these make "not
    /// on the whitelist" red.
    pub hidden_from_us: usize,
    /// Game controllers we see (vJoy's aside), counted only while the profile uses no device: with HidHide switched
    /// off, these are visible to games, so first run's checklist says it red before there's a profile
    /// (DESIGN.md "Onboarding made strict", EDGE_CASES D26's first half).
    pub controllers: usize,
    /// HidHide's list has an entry we can't read: a device not found on it is "not hidden" in orange, not red (red only
    /// on a sure reading, EDGE_CASES D27).
    pub hiding_unsure: bool,
    /// Game controllers Windows lists that our list doesn't have yet (or not bound yet), counted only for a few
    /// seconds after HidHide stopped hiding them from us: the devices' setup waits for them.
    pub arriving: usize,
    /// Windows didn't list the devices within the launch's wait: nothing else here is known.
    pub unlisted: bool,
    /// The devices' probe didn't answer within its time limit (the listing came): nothing else here is known.
    pub no_answer: bool,
}

/// One device the active profile uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsedDevice {
    pub id: DeviceId,
    /// Not marked optional in the profile.
    pub required: bool,
    /// DirectInput sees it.
    pub online: bool,
    /// Windows lists it as plugged in (DirectInput may still not see it: hidden from us).
    pub plugged_in: bool,
    /// Away for less than the engine's grace (9 s) while Off: it may come back, orange first, as while On.
    pub recent: bool,
    /// On HidHide's blacklist. `None`: HidHide's settings unread.
    pub hidden: Option<bool>,
    /// A control panel (a Loupedeck): no game sees it, nothing to hide.
    pub panel: bool,
    /// Another program has it, so we can't read it: said instead of "offline".
    pub busy: Option<HeldBy>,
    /// Not found, but one like it is plugged in: the user says which it is on its card ("Which device is this?").
    pub doubt: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdenticalSet {
    pub product: String,
    pub count: usize,
    /// One of them bound, the first in the listing: "Tell them apart" opens on its twins (none bound: no button).
    pub twin: Option<sidestick_core::input::DeviceId>,
    /// One of them should drive a device the profile requires: we can't tell which one does, so On waits for
    /// the blink question.
    pub drives_required: bool,
    /// A brand whose LEDs we drive, some of them with no LEDs found (the USB parent pairs twins: DESIGN.md "Paired
    /// without asking first"): no LED control on those until they're told apart (only then said).
    pub leds: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LedFacts {
    pub interfaces: Vec<LedInterface>,
    /// Vendor LED tools running (`VPC_LED_Control.exe`), by exe name.
    pub vendor_tools: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedInterface {
    pub product: String,
    /// Its USB vendor and product IDs.
    pub usb: (u16, u16),
    pub kind: LedKind,
    /// The user was already asked "help us add it?" for it (asked once only).
    pub asked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedKind {
    /// In our LED library.
    Known,
    /// Not in the library, but standard (LampArray): it works.
    Standard,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CheckupState {
    #[default]
    NeverRun,
    /// Put off ("Later").
    Later,
    Done,
}

/// What the active profile writes to vJoy: per vJoy device, the axes and the highest button and hat.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VjoyNeeds(pub BTreeMap<VJoyId, VjoyUse>);

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VjoyUse {
    pub axes: BTreeSet<Axis>,
    pub buttons: u16,
    pub hats: u8,
}

impl VjoyNeeds {
    /// From the profile's outputs (the others, keys and the like, need nothing from vJoy).
    pub fn from_outputs(outputs: impl IntoIterator<Item = Output>) -> Self {
        let mut needs = BTreeMap::<VJoyId, VjoyUse>::new();
        for output in outputs {
            match output {
                Output::VJoyAxis(a) => {
                    needs.entry(a.device).or_default().axes.insert(a.axis);
                }
                Output::VJoyButton(b) => {
                    let u = needs.entry(b.device).or_default();
                    u.buttons = u.buttons.max(b.button);
                }
                Output::VJoyHat(h) => {
                    let u = needs.entry(h.device).or_default();
                    u.hats = u.hats.max(h.hat);
                }
                _ => {}
            }
        }
        Self(needs)
    }
}
