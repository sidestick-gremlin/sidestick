//! The view-model: what the GUI shows ([`EngineView`], [`EngineState`]) and what it asks ([`Command`]), handed
//! over through a [`Link`] without locks (DESIGN.md "GUI": the GUI can never make the engine wait).
//!
//! The engine thread *stores* a new [`EngineView`] (an `ArcSwap`: a pointer swap, never a wait); the GUI
//! *loads* the latest whenever it paints. Notices go through a channel, typed (DESIGN.md "Translation-ready"):
//! the GUI words them from its translation files.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Instant, SystemTime};

use arc_swap::ArcSwap;
use sidestick_core::button::{ButtonSetup, Press};
use sidestick_core::game::value::{Act, StepAct, ValueCommand};
use sidestick_core::go::{Reason, Verdict};
use sidestick_core::input::{Control, DeviceId};
use sidestick_core::keys::MouseButton;
use sidestick_core::led::Color;
use sidestick_core::modifier::ModifierKind;
use sidestick_core::notice::Notice;
use sidestick_core::output::{VJoyAxis, VJoyButton, VJoyHat};
use sidestick_core::park::Preview;
use sidestick_core::profile::{ItemId, ModeId};
use sidestick_core::setup::HeldBy;
use sidestick_core::stack_edit::StackAt;

use sidestick_core::level::Level;

/// The engine as the user sees it (DESIGN.md "Views and navigation", point 4): Off or On, and On is
/// live editing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EngineState {
    #[default]
    Off,
    /// Switched on, not running yet (opening vJoy and the devices).
    Starting,
    /// Running; the profile's edits reach it at once.
    On,
    /// Switched off, cleaning up (vJoy back to neutral, LEDs handed back).
    Stopping,
}

/// What the running engine shows, as of its last store.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EngineView {
    /// The active profile's name.
    pub profile: Option<String>,
    /// The devices the profiles use, in the bindings' order.
    pub devices: Vec<DeviceLine>,
    /// Updates per second, over the last half second.
    pub rate: f64,
    /// The vJoy devices the profiles drive.
    pub vjoy: Vec<u8>,
    /// The geeky numbers, sampled once a second; `None` until the first second.
    pub numbers: Option<Numbers>,
    /// The game telemetry's add-ons, as the engine runs them (IDEAS.md "Step 1, PR 3", points 4 and 6).
    pub addons: Vec<AddonLine>,
}

/// One add-on as the running engine knows it: its card's and the doctor's.
#[derive(Debug, Clone, PartialEq)]
pub struct AddonLine {
    pub id: DeviceId,
    pub state: sidestick_core::game::addon::AddonState,
    /// The active profile's names it doesn't have ("gear is extended"), once connected (point 8).
    pub missing: Vec<String>,
    /// The user's own values it had no room for since Switch on.
    pub own_no_room: Vec<String>,
}

/// The app's own numbers while On (DESIGN.md GUI "Views and navigation" point 4, "The numbers"): for the footer
/// and the tray dot's hover.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Numbers {
    /// The average thinking time per update, in ms (`None`: no update in that second).
    pub thinking_ms: Option<f64>,
    /// The whole app's CPU, in % of one core.
    pub cpu: f64,
    /// The app's working set, in MB.
    pub memory_mb: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceLine {
    pub id: DeviceId,
    /// The binding's label ("WarBRD").
    pub label: String,
    pub online: bool,
    /// Not online past the grace period (D15), or not online since the start: counted as gone.
    pub gone: bool,
    /// Not online once since Switch on (unplugged before it): its card stays "offline" as while Off, never "gone"
    /// (else the card goes "online", "offline" and "gone" in turn).
    pub never_online: bool,
    /// Live health: this session's spikes per axis, for a watched device (none: not watched, or none yet).
    pub spikes: std::collections::BTreeMap<
        sidestick_core::input::Axis,
        sidestick_core::health::SpikeCounts,
    >,
    /// Live health watches it.
    pub watched: bool,
}

/// Home, the profile view (DESIGN.md "GUI", use case 3; `docs/gui/home.html`): built by the app's controller,
/// On or Off (devices are scanned while Off; while On, the engine says which are online).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HomeView {
    /// Settings › Add-ons: its list ([`crate::addon_list_words`]).
    pub addons_list: std::sync::Arc<AddonsView>,
    /// SideStick's own update: the title bar's pill, its window, Settings' "Updates".
    pub app_update: std::sync::Arc<UpdateView>,
    pub profiles: Vec<ProfileLine>,
    /// The profile shown: the one Switch on starts with (Off), the active one (On).
    pub selected: Option<usize>,
    /// One card per bound device, the profile's first.
    pub cards: Vec<DeviceCard>,
    /// Go / no-go for Switch on (None while On).
    pub verdict: Option<Verdict>,
    /// The profile's own findings (a preset missing, a broken condition, gone inputs, A7), Off and On alike: the
    /// profile's list follows edits made while On.
    pub profile_check: Vec<Reason>,
    /// The profiles that don't load (EDGE_CASES P24), in the profile list after the others.
    pub broken: Vec<BrokenProfile>,
    /// Why home couldn't be read in full (a broken preset file, DirectInput refusing), in the CLI's English.
    pub problem: Option<String>,
    /// The selected profile's edits can be undone / redone (this session's, in memory).
    pub can_undo: bool,
    pub can_redo: bool,
    /// The Pre-map button is lit: the selected profile has a new device (DESIGN.md "Pre-map", 1), and it's Off.
    pub pre_map_lit: bool,
    /// The selected profile has no device (or there is no profile): the Pre-map button is grayed, as the profile's line is red for it.
    pub no_devices: bool,
    /// The selected profile maps something (any action, keys too): with a device in it and nothing new
    /// to pre-map, the onboarding's "mapped" step is done (an unplugged profile counted as
    /// mapped).
    pub maps_anything: bool,
    /// The pre-map dialog, while it's open: what Do it would make with the choices so far.
    pub pre_map: Option<PreMapView>,
    /// The Games dialog, while it.s open.
    pub games: Option<GamesView>,
    /// The doctor's last light check.
    pub doctor: Option<std::sync::Arc<DoctorView>>,
    /// The report's snapshot, built when its dialog opened (`Command::ReportOpen`); `None` until the first.
    pub report: Option<std::sync::Arc<ReportView>>,
    /// The guide is beside the exe (the release zip's `guide\`): About's "The guide" shows.
    pub guide: bool,
    /// "Tell them apart", while it's open (`Command::TellApart`).
    pub tell_apart: Option<std::sync::Arc<TellApartView>>,
    /// "Which device is this?", while it's open (`Command::WhichDevice`).
    pub which_device: Option<std::sync::Arc<WhichDeviceView>>,
    /// "Remove this device…", while its dialog is open (`Command::ForgetAsk`).
    pub forget: Option<std::sync::Arc<ForgetView>>,
    /// An import's ties, asked (DESIGN.md "Files, storage and import / export", devices point 3).
    pub import_ties: Option<std::sync::Arc<ImportTiesView>>,
    /// The restore's question, its zip's file name, while asked.
    pub restore_ask: Option<String>,
    /// "Add or update an add-on…": the zip picked, what it is and what it would do, while asked.
    pub addon_ask: Option<std::sync::Arc<AddonAsk>>,
    /// The restore is handed to `restore-after`: the window closes, the app ends (it opens again after).
    pub restarting: bool,
    /// The controls catalogue of each add-on that takes the user's controls (IDEAS.md "The controls catalogue"): what its
    /// window shows, over home or the device view.
    pub catalogues: Vec<std::sync::Arc<crate::catalogue::CatalogueView>>,
    /// How the window's last clicks went, each by its ask number ([`crate::catalogue::ANSWERS`]).
    pub catalogue_said: Vec<crate::catalogue::Answer>,
}

/// "Tell them apart" (DESIGN.md "Identical devices", point 1; sketch `docs/gui/tell-them-apart.html`), while it's open: the
/// twins as the controller found them when it opened. The picks are the window's own, on a copy of `naming`
/// ([`sidestick_core::tell_apart::Naming`]); Done sends its plan ([`Command::TellApartDone`]).
#[derive(Debug, Clone, PartialEq)]
pub struct TellApartView {
    /// Counts the openings: the window starts afresh on a new one.
    pub opened: u32,
    /// The model's name, as the devices report it ("VPC WarBRD").
    pub product: String,
    pub naming: sidestick_core::tell_apart::Naming,
    /// Each twin's color, by its binding (the role's: a card takes its label's).
    pub colors: std::collections::BTreeMap<DeviceId, Color>,
}

/// "Which device is this?" (DESIGN.md "Device identity"; sketch `docs/gui/confirm-device.html`), while it's open: the
/// plugged-in devices that may be the one whose card was clicked, as the controller found them when it opened.
#[derive(Debug, Clone, PartialEq)]
pub struct WhichDeviceView {
    /// Counts the openings: the window starts afresh on a new one.
    pub opened: u32,
    /// Usually one; the window follows the one moved.
    pub devices: Vec<WhichDevice>,
}

/// One plugged-in device to say.
#[derive(Debug, Clone, PartialEq)]
pub struct WhichDevice {
    /// The ID its live readings come under: not a binding's, it has none.
    pub hardware: DeviceId,
    pub fingerprint: sidestick_core::bindings::Fingerprint,
    /// The devices we know that it may be.
    pub known: Vec<KnownDevice>,
    /// The color a new device gets.
    pub new_color: Color,
}

/// A device we know that a plugged-in one may be.
#[derive(Debug, Clone, PartialEq)]
pub struct KnownDevice {
    pub id: DeviceId,
    pub label: String,
    pub color: Color,
    /// What the plugged-in one says that isn't what we knew.
    pub differs: Vec<sidestick_core::which_device::Differs>,
    /// The mappings, every profile's, on inputs it would no longer have.
    pub lost: usize,
}

/// Why a device not found has a question on its card instead of "Not found".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doubt {
    /// One like it is plugged in: "Which device is this?".
    WhichDevice,
    /// Its twins are plugged in: "Tell them apart".
    Twins,
}

/// "Remove this device…" (EDGE_CASES H26), while its dialog is open: what goes, worked out from the files as they are
/// (`Command::ForgetAsk`). Delete sends it back: the controller works it out again and asks again if it changed.
#[derive(Debug, Clone, PartialEq)]
pub struct ForgetView {
    pub device: DeviceId,
    /// Its name here.
    pub name: String,
    /// The profiles that hold it, each with how many of its stacks go (none: only listed in it).
    pub profiles: Vec<ForgetLoss>,
    /// Its parked stacks that go (the profiles' archives).
    pub parked: usize,
    /// The places other devices' stacks still read it (conditions, merges, LED actions): a missing device after.
    pub stays: usize,
    /// Conditions broken by its zones going (C13).
    pub broken: usize,
    /// The presets and app signals still naming it (they stay).
    pub presets: Vec<String>,
    /// Its saved captures.
    pub captures: usize,
    /// It has a calibration (an axis set up, skipped or ignored).
    pub calibrated: bool,
    /// Plugged in now: it comes back as a new device, ignored.
    pub plugged: bool,
    /// Profiles or archives not readable now: the removal is refused until they are.
    pub unread: Vec<String>,
}

/// One profile's loss.
#[derive(Debug, Clone, PartialEq)]
pub struct ForgetLoss {
    pub profile: String,
    pub stacks: usize,
}

/// An import's ties (DESIGN.md "Files, storage and import / export", devices point 3): the Tell them apart window's look,
/// this PC's devices that fit as the cards, the profile's devices as the labels.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportTiesView {
    /// Counts the openings: the window starts afresh on a new one.
    pub opened: u32,
    /// The profile's name, as it will be here.
    pub profile: String,
    /// The profile's devices asked about: their ID in the file and their label there.
    pub ties: Vec<(DeviceId, String)>,
    pub cards: Vec<TieCard>,
}

/// One of this PC's devices that fits a tie.
#[derive(Debug, Clone, PartialEq)]
pub struct TieCard {
    /// Its card (`hardware`: its binding here, as the finder reports its touches).
    pub card: sidestick_core::tell_apart::Card,
    /// Its label here.
    pub label: String,
    pub color: Color,
    /// The ties it may be (their ID in the file).
    pub fits: Vec<DeviceId>,
}

/// What a share's "Copy" and "Send by email" are about: an unknown LED model's details, or the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareOf {
    /// The USB vendor and product IDs.
    Led(u16, u16),
    Report,
}

/// The report's snapshot (DESIGN.md "The missing helpers' planning pass", "Send a report… in the doctor"): built by
/// the controller when the dialog opens, its privacy pass done; the dialog puts the user's "What happened?" over it
/// (`report_words::compose`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportView {
    /// The dialog's opening it answers (`Command::ReportOpen`): an older one's isn't shown.
    pub opened: u32,
    /// Its email subject's start, the kind in it (`[SideStick report] crash`).
    pub subject: String,
    /// The subject's short part when "What happened?" is left empty: the crash's error, the doctor's summary.
    pub short: String,
    /// Everything gathered, in the report's own English (language-neutral, as the logs).
    pub body: String,
    /// Where the email goes, for the note when no mail app opened.
    pub to: String,
    /// The last "Copy" and "Send by email" this launch, and how each went.
    pub copy: Option<ShareOutcome>,
    pub send: Option<ShareOutcome>,
}

/// The launch's waiter (DESIGN.md "GUI", "Loading at launch"), the controller's: what the light check found so far and
/// the devices the start's look is after. Only the launch's: never built again once it's over.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LaunchView {
    /// The waiter shows at all: not for the tray start nor `--on` (no window, or the engine On meanwhile).
    pub shown: bool,
    /// The rows landed, in the order they did; the start's look in; its caps passed.
    pub progress: crate::loading::Progress,
    /// The light check so far (its landed groups' rows); `None` before its first fact.
    pub landing: Option<sidestick_doctor::Landing>,
    /// The profile's devices (every bound one without a profile): its name, and found by the start's look.
    pub devices: Vec<(DeviceId, String, bool)>,
}

/// The doctor's last light check, for its icon, its window and the status bar's words (DESIGN.md "The doctor", point 5):
/// the controller's while Off, the engine's while On. `None` until the first one ran.
#[derive(Debug, Clone, PartialEq)]
pub struct DoctorView {
    pub report: sidestick_doctor::Report,
    /// The last session's crash file, for its card's "Show in folder".
    pub crash_file: Option<String>,
    /// Our exe's path, for "Copy path and open HidHide".
    pub exe: String,
    /// The guide is beside the exe: each card's "Open the guide" shows (hidden without it).
    pub guide: bool,
    /// First run (DESIGN.md "The doctor", point 9, step 3): its checklist hasn't passed yet (`[doctor] first_run_done`).
    pub first_run: bool,
    /// The startup choices, on the doctor's Startup line.
    pub startup: Startup,
    /// The pretend switch (dev builds): the checks a fault shows on, their cards with "Pretend it's fixed".
    pub pretend: Vec<sidestick_doctor::Check>,
    /// The share of each unknown LED model the report asks about, ready for its dialog.
    pub led_shares: Vec<LedShare>,
    /// "Turn vJoy on" (the "vJoy disabled" card): running, or how its last click ended while vJoy is still off.
    pub turn_vjoy_on: Option<TurnVjoyOn>,
    /// The checkup's dialog (its row's "Run").
    pub checkup: CheckupView,
}

/// The checkup's dialog (DESIGN.md "The checkup is the deep probes"): running or not, the last results and each bound
/// device's baseline (from its calibration).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CheckupView {
    pub running: bool,
    /// A linked game runs (its exe name): the vJoy test grays (it moves vJoy's outputs).
    pub game: Option<String>,
    pub last: Option<sidestick_doctor::checkup::Results>,
    /// Each bound device (not "Not used") and its baseline, if it has one.
    pub devices: Vec<(DeviceId, Option<sidestick_doctor::checkup::Baseline>)>,
    /// Where a running checkup is, read live by the dialog (its hands-off ring).
    pub progress: CheckupProgress,
}

/// A running checkup's step, shared by its thread and the dialog (each frame reads it: no view rebuild per step).
#[derive(Debug, Clone, Default)]
pub struct CheckupProgress(
    std::sync::Arc<(std::sync::atomic::AtomicU8, std::sync::atomic::AtomicU32)>,
);

/// The checkup's steps, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckupStep {
    /// Windows' list, each device opened and timed.
    Timing,
    /// Hands off: each device's noise at rest, this much left (ms).
    HandsOff(u32),
    /// vJoy written and read back.
    Vjoy,
}

impl CheckupProgress {
    pub fn set(&self, step: CheckupStep) {
        use std::sync::atomic::Ordering::Relaxed;
        let (code, left) = match step {
            CheckupStep::Timing => (0, 0),
            CheckupStep::HandsOff(left) => (1, left),
            CheckupStep::Vjoy => (2, 0),
        };
        self.0.1.store(left, Relaxed);
        self.0.0.store(code, Relaxed);
    }

    pub fn get(&self) -> CheckupStep {
        use std::sync::atomic::Ordering::Relaxed;
        match self.0.0.load(Relaxed) {
            1 => CheckupStep::HandsOff(self.0.1.load(Relaxed)),
            2 => CheckupStep::Vjoy,
            _ => CheckupStep::Timing,
        }
    }
}

/// One progress is the same progress (the view compares what it shows, not where the thread is).
impl PartialEq for CheckupProgress {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

/// "Turn vJoy on" on the "vJoy disabled" card (DESIGN.md "The missing helpers' planning pass"): its button grayed while
/// it runs, and the card says why vJoy is still off when it didn't work, its sentence kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnVjoyOn {
    /// Windows' admin prompt, then the driver coming back.
    Running,
    /// Running past a minute (vJoyConfig hung, or slow): still waited for, its card says so.
    StillRunning,
    /// Windows' admin prompt was declined: nothing changed.
    Declined,
    /// It ran, but vJoy is still off (the reason in the session log).
    Failed,
    /// A linked game runs (its exe name): the button grays before a click, as turning vJoy on restarts its driver
    /// (refused for a reason we know, it shouldn't take a click to say so).
    GameRunning(String),
}

/// An unknown LED model's share (DESIGN.md "LED control", unknown devices): the whole text the dialog shows before it
/// goes, and its email's subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedShare {
    /// The USB vendor and product IDs.
    pub usb: (u16, u16),
    pub product: String,
    pub subject: String,
    pub text: String,
    /// Where the email goes (the project's address until the repo is public), for the note when no mail app opened.
    pub to: String,
    /// The last "Copy" for this model this launch, and how it went.
    pub copy: Option<ShareOutcome>,
    /// The last "Send by email", apart: one button's click never wipes what the other said.
    pub send: Option<ShareOutcome>,
}

/// How the share's last "Copy" or "Send by email" went: the controller says it, the dialog
/// words it (`led_share_words`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShareOutcome {
    /// The dialog's click number: the dialog shows only the outcome of its own last click.
    pub click: u32,
    /// The details reached the clipboard. Not: "Send by email" opened nothing.
    pub copied: bool,
    /// "Send by email": how the email went (`None`: "Copy", or nothing opened as the copy failed).
    pub mail: Option<MailOutcome>,
    /// "Open a GitHub issue": whether the browser took the page (`false` too when the copy failed: nothing opened);
    /// `None`: another button.
    pub issue: Option<bool>,
}

/// How "Send by email" went, once the details were on the clipboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailOutcome {
    /// A new email is open in the user's mail app.
    Opened,
    /// No mail app took the link (none set in Windows, or it refused): the details are on the clipboard all the same.
    NoMailApp,
}

/// The startup choices (DESIGN.md "Settings", startup; the doctor's Startup line): `[gui] start_on`, `start_in_tray`
/// and `tray` in `settings.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Startup {
    /// Switch on as the app starts.
    pub start_on: bool,
    /// Start in the tray, switched on.
    pub start_in_tray: bool,
    /// Hide to the tray when switching on.
    pub tray: bool,
}

/// The pre-map dialog (DESIGN.md "Pre-map", sketch `docs/gui/pre-map.html`), worked out by the app from the core's
/// proposal and Do it on a copy: exactly what Do it makes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PreMapView {
    pub lines: Vec<PreMapLine>,
    /// Every vJoy device set up on this PC, in order; empty: none (vJoy missing or no device enabled). Then the gone
    /// ones still mapped (`missing`, [`Self::gone`]): [`Self::set_up`] for the others.
    pub vjoy: Vec<VJoyRoom>,
    /// Outputs of a merge or a macro that don't fit where their vJoy device goes (rare: a whole vJoy device moved
    /// onto a fuller one), by vJoy device.
    pub others_short: Vec<u8>,
    /// vJoy devices with what's mapped on them past their size (made smaller since).
    pub over: Vec<u8>,
    /// vJoy devices gone from this PC under what's mapped on them: added back, or the devices picked elsewhere.
    pub gone: Vec<u8>,
    /// What's missing and the two ways to add it (DESIGN.md "vJoy control", 2): shown while something doesn't fit.
    pub control: Option<VJoyControl>,
    /// A vJoy change or vJoy's settings running now.
    pub busy: Option<VJoyBusy>,
    /// How the last one went, until the dialog closes.
    pub outcome: Option<VJoyOutcome>,
    /// vJoy's tools aren't there (vJoy not installed): nothing to offer but installing it.
    pub no_tools: bool,
    /// Devices of the profile not plugged in that move with their whole vJoy device (DESIGN.md "Pre-map", 5):
    /// label, vJoy device before and after, and whether that's a swap (no rebinding).
    pub offline: Vec<(String, u8, u8, bool)>,
    /// settings.toml doesn't read (its error, in the CLI's English): nothing proposed, nothing offered on the vJoy
    /// side, until it's fixed.
    pub settings_error: Option<String>,
}

/// What the pre-map is missing on the vJoy side (DESIGN.md "vJoy control", 2 and 4).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VJoyControl {
    /// The vJoy devices set up here to make full size, only up (point 4): each one's number and buttons after.
    pub grow: Vec<(u8, u16)>,
    /// The full-size vJoy devices to add (8 axes, 4 hats): each one's number and buttons.
    pub add: Vec<(u8, u16)>,
    /// Devices too big for any vJoy device (never split), by label.
    pub too_big: Vec<String>,
    /// Why "Let SideStick do it" is grayed (None: lit).
    pub refused: Option<VJoyRefused>,
    /// vJoy devices stored in an older vJoy's format: they'd vanish at the restart, so a change writes them again as
    /// they are (left alone or not).
    pub keep: Vec<u8>,
}

impl VJoyControl {
    /// Something for "Let SideStick do it" (or vJoy's settings) to set up.
    pub fn has_work(&self) -> bool {
        !self.grow.is_empty() || !self.add.is_empty()
    }
}

/// Why "Let SideStick do it" is grayed (point 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VJoyRefused {
    /// A linked game's exe runs (its exe name): the vJoy driver restarts during a change.
    Game(String),
}

/// What's running on the vJoy side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VJoyBusy {
    /// Our change: Windows' admin prompt, then the driver's restart.
    Adding,
    /// Our change runs past a minute: still waited for, never said failed while it runs.
    StillRunning,
    /// vJoy's own settings are open: the vJoy devices are read again once they close.
    Settings,
}

/// How a vJoy change or vJoy's settings went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VJoyOutcome {
    /// Added and read back as asked; `backup`: vJoy's setup before, saved.
    Added { ids: Vec<u8>, backup: String },
    /// Windows' admin prompt was declined: nothing changed.
    Declined,
    /// Not as asked, in the CLI's English; `backup` when one was saved.
    Failed { why: String, backup: Option<String> },
    /// vJoy's settings closed: the vJoy devices were read again.
    SettingsClosed,
}

/// One device in the pre-map's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreMapLine {
    pub device: DeviceId,
    pub label: String,
    pub axes: usize,
    pub buttons: u16,
    pub hats: u8,
    /// The vJoy device it's on now; None: nothing of it on vJoy (new, or ignored before).
    pub from: Option<u8>,
    /// Where it goes; None: ignored (a device not on vJoy), or nowhere to go.
    pub to: Option<u8>,
    /// New to the profile, nothing mapped: the "new" tag.
    pub new: bool,
    /// Some of it doesn't fit where it goes: its line is red, Do it grayed.
    pub short: bool,
    /// "Ignore" ticked (now or before): nothing mapped.
    pub ignored: bool,
    /// Not plugged in now: planned from its last known inputs, the "offline" tag.
    pub offline: bool,
    /// It trades places whole with another vJoy device's devices: no rebinding in game.
    pub swap: Option<PreMapSwap>,
}

/// A device trading vJoy devices whole, in a closed ring (core `PreMapped::swaps`): every number kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreMapSwap {
    /// The devices on the vJoy device it takes.
    pub with: Vec<String>,
    /// Two vJoy devices trading: "Swaps with"; three or more in a ring: "Takes the place of".
    pub pair: bool,
}

/// A vJoy device's room after Do it: used of how many, and the devices on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VJoyRoom {
    pub id: u8,
    pub who: Vec<String>,
    pub axes: (usize, usize),
    pub buttons: (usize, usize),
    pub hats: (usize, usize),
    /// "Leave alone" ticked (this PC's `[vjoy] leave_alone`): never grown, no device proposed on it.
    pub left_alone: bool,
    /// Not set up on this PC any more, yet what's mapped on it still needs it (DESIGN.md "vJoy control", 1).
    pub missing: bool,
}

impl PreMapView {
    /// The vJoy devices set up on this PC: the rooms but the missing ones.
    pub fn set_up(&self) -> impl Iterator<Item = &VJoyRoom> {
        self.vjoy.iter().filter(|r| !r.missing)
    }

    /// How many devices Do it maps or moves.
    pub fn todo(&self) -> usize {
        (self.lines.iter())
            .filter(|l| l.to.is_some() && l.to != l.from)
            .count()
    }

    /// How many new devices it leaves unmapped ("Ignore", kept so the button doesn't light again for them).
    pub fn left(&self) -> usize {
        self.lines.iter().filter(|l| l.new && l.ignored).count()
    }

    /// Do it is lit: everything fits and there's something to do.
    pub fn can_do(&self) -> bool {
        self.fits() && self.todo() + self.left() > 0
    }

    /// Everything fits: Do it can be lit.
    pub fn fits(&self) -> bool {
        // A new device with nowhere to go (no vJoy device) doesn't fit either.
        let placed = |l: &PreMapLine| l.to.is_some() || l.ignored || !l.new;
        !self.lines.iter().any(|l| l.short || !placed(l))
            && self.others_short.is_empty()
            && self.over.is_empty()
            && self.gone.is_empty()
    }
}

/// The pre-map dialog's commands (not edits; Do it is [`Command::PreMapDo`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreMapCommand {
    Open,
    /// A device's vJoy device.
    Choose(DeviceId, u8),
    /// "Ignore" ticked (true: nothing mapped, kept so it doesn't light the button again) or unticked (its proposal
    /// back).
    Ignore(DeviceId, bool),
    ProposeAgain,
    Close,
    /// "Open vJoy's settings" (vJoy's own tool): the vJoy devices are read again when it closes.
    VJoySettings,
    /// "Let SideStick do it", once its warning was read: add the missing vJoy devices (admin rights).
    VJoyAdd,
    /// "Leave alone" ticked (true) or unticked on a vJoy device's card: saved for this PC, in every profile.
    LeaveAlone(u8, bool),
}

/// How a profile is linked to its games, for its dot in the profile list (DESIGN.md "The Games dialog", 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LinkState {
    /// No game: gray.
    #[default]
    None,
    /// Green.
    Linked,
    /// Linked, but every exe its links find on this PC is taken by another profile first: orange.
    NeverUsed,
}

/// The Games dialog (DESIGN.md "The Games dialog", sketch `docs/gui/games-dialog.html`), for the selected profile.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GamesView {
    pub profile: String,
    pub links: Vec<GameLink>,
    /// The programs running with a window, the most likely game first; the ones that are never games (launchers,
    /// overlays, tools) last, with `tool`.
    pub running: Vec<RunningProgram>,
    /// The same exe in another folder (P8): the question under the list.
    pub ask: Option<GeneralizeAsk>,
    /// Watching a launch, for this many seconds.
    pub watching: Option<u64>,
    /// Windows' file picker is open.
    pub browsing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameLink {
    /// The game's name: a launcher's library, what this PC learned, else the exe name.
    pub name: String,
    /// The pattern as stored.
    pub pattern: String,
    /// Where it matches on this PC: its builds ("LIVE", "PTU") or its folder; empty while searching.
    pub found: Vec<String>,
    /// The search ended and found nothing (P12).
    pub not_found: bool,
    /// One of its exes runs now.
    pub running: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningProgram {
    pub pid: u32,
    /// The exe name.
    pub exe: String,
    /// Its folder; `None`: it can't be read (runs as admin?, P11): linked by name.
    pub folder: Option<String>,
    pub title: String,
    /// A launcher's library knows it ("Steam: Elden Ring"), or this PC picked it before.
    pub game: Option<String>,
    /// First and likely a game: "most likely".
    pub likely: bool,
    /// A launcher, an overlay or a tool: behind "Show all".
    pub tool: bool,
    /// One of this profile's links takes it already.
    pub linked_here: bool,
    /// The other profiles that take it (linking it here moves it).
    pub linked_elsewhere: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneralizeAsk {
    pub exe: String,
    /// The pattern that covers both, its differing folders as `*`.
    pub with: String,
}

/// The Games dialog's commands: links are edits (Ctrl+Z), Off or On.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GamesCommand {
    Open,
    Close,
    /// Link this running program (by its process id).
    Link(u32),
    /// ✕ on a link (by its place in [`GamesView::links`]).
    Unlink(usize),
    /// The same-exe question: `Some(true)` link every folder, `Some(false)` only this folder, `None` cancel.
    Generalize(Option<bool>),
    /// Watch the launch (true) or Stop (false).
    Watch(bool),
    /// Browse for the exe…
    Browse,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileLine {
    pub name: String,
    /// The games it's linked to (exe patterns).
    pub games: Vec<String>,
    /// Its dot in the profile list.
    pub link: LinkState,
}

/// A profile that doesn't load (EDGE_CASES P24): in the list, its window says why.
#[derive(Debug, Clone, PartialEq)]
pub struct BrokenProfile {
    /// Its own name, or its file's when that doesn't read.
    pub name: String,
    pub file: String,
    pub problems: Vec<BrokenAt>,
    /// The profile used last: home says it, another one shows in its place.
    pub last: bool,
}

/// One problem of a [`BrokenProfile`]: where, and what's wrong (in the CLI's English).
#[derive(Debug, Clone, PartialEq)]
pub struct BrokenAt {
    /// Its input as the location bar says it: "RIGHT VPC Stick WarBRD › Button 3".
    pub input: Option<String>,
    /// Its place in the file: "stack 1, action 1".
    pub place: Option<String>,
    /// A typing mistake's line in the file.
    pub line: Option<u32>,
    pub says: String,
}

impl HomeView {
    /// Whether a profile here has this name, one that doesn't load too: fixed, it's back with it.
    pub fn name_taken(&self, name: &str) -> bool {
        let loaded = self.profiles.iter().map(|p| &p.name);
        (loaded.chain(self.broken.iter().map(|b| &b.name)))
            .any(|n| sidestick_core::same_name(n.trim(), name.trim()))
    }

    /// The profile used last when it doesn't load.
    pub fn broken_last(&self) -> Option<&BrokenProfile> {
        self.broken.iter().find(|b| b.last)
    }

    /// The setup's problems as the doctor's last light check found them (DESIGN.md "The doctor", point 5): what's to
    /// fix, worst first, with their levels. Off and On alike: the engine runs the light check while On.
    pub fn setup_problems(&self) -> Vec<Level> {
        (self.doctor.iter())
            .flat_map(|d| d.report.to_fix())
            .map(|(_, f)| f.level)
            .collect()
    }
}

/// Where a device is, as its card shows it (DESIGN.md "GUI", use case 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardState {
    Online,
    /// On, in a short dropout (D15): it may come back by itself. "offline" in orange.
    Dropout,
    /// On, offline past the grace period: "gone" in red.
    Gone,
    /// Off, not plugged in.
    Missing,
    /// Plugged in, but another program holds it and only one can (a Loupedeck: EDGE_CASES D36).
    Held(HeldBy),
}

impl CardState {
    pub fn online(self) -> bool {
        self == Self::Online
    }

    /// Its level on a card the profile uses: a short dropout may end by itself (orange); gone or missing is red. An
    /// optional device never blocks: gone during a session, orange (an event); missing while Off, a
    /// gray note (nothing asks at Switch on).
    pub fn level(self, optional: bool) -> Level {
        match self {
            Self::Online => Level::Green,
            // The user's other app may well be wanted: never red.
            Self::Dropout | Self::Held(_) => Level::Orange,
            Self::Missing if optional => Level::Gray,
            Self::Gone if optional => Level::Orange,
            Self::Gone | Self::Missing => Level::Red,
        }
    }
}

/// A device card: the same data on every card, in the same order.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceCard {
    pub id: DeviceId,
    pub label: String,
    /// Windows' name, when it was given one of its own (shown under it: DESIGN.md "Device identity", Label).
    pub windows_name: Option<String>,
    /// The maker, from the USB vendor ID, when known.
    pub brand: Option<&'static str>,
    pub state: CardState,
    /// In the selected profile: listed, or with stacks of its own ([`sidestick_core::profile::Profile::members`]).
    pub used: bool,
    /// How many times the profile still reads it from elsewhere (conditions, merges, LEDs) while it's out.
    pub read_elsewhere: usize,
    /// What "Remove from profile" would break (P16): conditions reading its zones. Asked first when any.
    pub breaks: Vec<sidestick_core::go::BrokenCondition>,
    /// An add-on's: what other devices use from it, away once it's removed (P22: a command, a game axis, a condition, a
    /// game state). Asked first when any, as `breaks`.
    pub breaks_away: Vec<sidestick_core::go::AddonAway>,
    /// Its stacks parked when it was removed from the profile, to bring back.
    pub parked: Option<ParkedCard>,
    /// Out of the profile: the axes made from its buttons that wait for it there.
    pub own_axes: Option<OwnAxes>,
    pub optional: bool,
    /// The vJoy devices its stacks drive in this profile.
    pub vjoy: Vec<u8>,
    pub axes: usize,
    pub buttons: u16,
    pub hats: u8,
    /// Its LEDs can be set (a Virpil device): "Setup LEDs" on its card.
    pub leds: bool,
    /// Its LED setup is done (an LED placed or named, or "This device has no LEDs"): else a yellow "Set up its LEDs"
    /// on its card (DESIGN.md "The LED canvas", point 14; G12).
    pub led_setup: bool,
    /// Its model has LEDs we can't drive yet (the doctor's unknown LED models): "Modes, the tree"'s last tip names it
    /// (DESIGN.md "Each editor's help" point 6). A model known to have none, or ours, isn't.
    pub leds_unknown: bool,
    /// Its axes to calibrate, as the device has them (its fingerprint): the setup's axes section. None on a Loupedeck: its
    /// touch strips have nothing to calibrate.
    pub axis_list: Vec<sidestick_core::input::Axis>,
    /// Its axes' calibration (DESIGN.md "The doctor" point 9, step 4): an axis not listed isn't calibrated yet.
    pub calibration: sidestick_core::calibration::DeviceCalibration,
    /// "Ignore this device" (H14): dim, no setup lines, the doctor and the engine leave it alone.
    pub not_used: bool,
    /// "Buzz on each key"; None: it has no motor.
    pub buzz: Option<bool>,
    /// Its color, stored with its binding (stable whatever the profile; DESIGN.md "Editing across modes").
    pub color: Color,
    /// It has a twin (the same model, no serial, DESIGN.md "Identical devices"): "Tell them apart…" in its cog.
    pub twins: bool,
    /// The doctor can't tell it from its twin (not told apart): a warning on its card at this level, its line opening "Tell them
    /// apart".
    pub twin_warning: Option<sidestick_core::level::Level>,
    /// Not found, but one like it is plugged in: its line asks which it is.
    pub doubt: Option<Doubt>,
    /// Picked in "Which device is this?": its cog takes the pick back ("Not a new device…" for a new one, else "Not this
    /// device…"). None: no pick, or nothing to take back.
    pub take_back: Option<TakeBack>,
    /// Its health: the stethoscope and its file (DESIGN.md "Live health, its first case", points 5 to 10).
    pub health: CardHealth,
    /// A game telemetry add-on (IDEAS.md "Step 1, PR 3", point 4; `docs/gui/addon-card.html`): its card is a device's,
    /// each line saying its own thing. Its fingerprint's fields are empty.
    pub addon: Option<AddonCard>,
}

/// What a card's cog takes back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TakeBack {
    Known,
    New,
}

/// An add-on's own lines on its card.
#[derive(Debug, Clone, PartialEq)]
pub struct AddonCard {
    /// Its game ("Star Citizen"), from its list file.
    pub game: String,
    /// Its game's short name ("MSFS"), if its list file gives one: the card's line, where room is short.
    pub short: Option<String>,
    /// The name the user gave it (the cog's Rename…, kept in `bindings.toml` by its signature); none: its own.
    pub name: Option<String>,
    /// The game version it reads ("4.5"): "SideStick add-on for 4.5".
    pub reads: String,
    pub values: usize,
    pub states: usize,
    /// Its numbers with a unit (airspeed): the card counts them too ("58 states" left them out).
    pub numbers: usize,
    /// Idle while Off; while On, as the engine runs it.
    pub state: sidestick_core::game::addon::AddonState,
    /// The selected profile's names it doesn't have, once connected.
    pub missing: Vec<String>,
    /// The user's own values it had no room for since Switch on: "Send" says so.
    pub own_no_room: Vec<String>,
    /// The file it needs, as its card says it ("SimConnect"), if its list file has `[needs]`.
    pub needs: Option<String>,
    /// Found after Switch on (Settings › Add-ons › Refresh while On): the engine runs it from the next Switch on.
    pub next_on: bool,
}

/// What a device's file shows, as the controller knows it: `health.toml`'s unit, its baseline and last checkup, its
/// dropouts. Worded by [`crate::device_file`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CardHealth {
    /// As kept; while On, the running session in front (its `at` empty), from the engine's live counts.
    pub unit: sidestick_doctor::health::UnitHealth,
    /// Its first session is the one running.
    pub live: bool,
    /// Watched: an axis calibrated (as the engine's watch).
    pub watched: bool,
    /// Its unit's baseline (the calibration's measure, its report rate).
    pub baseline: Option<sidestick_doctor::checkup::Baseline>,
    /// The last checkup's reading of it, and that checkup's time.
    pub checked: Option<(sidestick_doctor::checkup::DeviceResult, String)>,
    /// Its dropouts since the app started.
    pub dropouts: u32,
}

impl DeviceCard {
    /// Its card has a green ⊕ that adds it at once: out of the profile, nothing of its own to ask about, not set to "Ignore this
    /// device" ("Add all" leaves an ignored one alone).
    pub fn addable(&self) -> bool {
        !self.used && !self.asks_back() && !self.not_used
    }

    /// Adding it asks first whether what it had in the profile comes back (EDGE_CASES P25).
    pub fn asks_back(&self) -> bool {
        self.parked.is_some() || self.own_axes.is_some()
    }

    /// Every axis calibrated (a skipped one doesn't count): else a yellow "Axes not calibrated" on its card.
    pub fn axes_setup_done(&self) -> bool {
        sidestick_core::calibration::fully_calibrated(&self.calibration, &self.axis_list)
    }
}

/// The axes made from a removed device's buttons, at least one, and what "Add without them" does with them: they go.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnAxes {
    pub names: Vec<String>,
    /// The saturations and the trims they move on other devices: they stay, moved by nothing.
    pub moves: Vec<MovedLine>,
    /// How many buttons of other devices set one ("Set an axis to…", a cycle's row): they stay, doing nothing.
    pub set_by: usize,
    /// The merges reading one: they go too.
    pub merges: Vec<String>,
    /// The conditions reading their zones.
    pub breaks: Vec<sidestick_core::go::BrokenCondition>,
}

/// A removed device's parked stacks, as "Add to profile" offers them back (DESIGN.md "GUI", use case 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParkedCard {
    /// When it was removed, as written ("2026-11-04").
    pub date: String,
    /// What bringing them back would do, or why it can't (in the CLI's English: a detail under a translated line).
    pub preview: Result<Preview, String>,
}

/// Where the device view looks (DESIGN.md "GUI", device view, modes and layers): the mode you look through, the
/// device, the input. The GUI's navigation, sent with [`Command::Look`]; None: the controller picks (the start
/// mode, the first device of the profile, the first input with a stack).
/// The mode by its hidden ID: an edit renumbering the modes never moves the look to
/// another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Look {
    pub mode: Option<ItemId>,
    pub device: Option<DeviceId>,
    pub input: Option<Control>,
    /// While On: following the devices (the engine's modes), `mode` aside, until the user picks a mode (live views
    /// step 5).
    pub live: bool,
    /// The modes stay as they were at the last view, whatever the devices do: a Screen's window is open (EDGE_CASES G34).
    pub held: bool,
}

/// The device view (read-only, Off): built by the controller for one [`Look`], from the profile Switch
/// on starts with (the active one while On). Reads mode › device › input › stack, left to right.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeviceView {
    /// What it was built for (the GUI compares it with what it asks now).
    pub asked: Look,
    /// What it shows, the controller's picks filled in.
    pub mode: ModeId,
    pub device: Option<DeviceId>,
    pub input: Option<Control>,
    /// The mode tree, depth first (Default first).
    pub modes: Vec<ModeLine>,
    /// The game state layer's configs (IDEAS.md "The game state layer"; the tab "Game states"), in their order: their
    /// priority, the top winning when two match.
    pub game_states: Vec<ConfigLine>,
    /// What deleting a mode takes with it, for the question asked about it ([`Command::DeleteQuestion`]): only that
    /// one, by its hidden ID (each report costs a profile copy).
    pub delete: Option<(ItemId, sidestick_core::mode_edit::DeleteReport)>,
    /// The bound devices, the profile's first (as home's cards), then the add-ons.
    pub devices: Vec<DeviceTab>,
    /// Every game input's name: the add-ons' lists' and the ones the profile reads (game telemetry 3b, PR 3).
    pub games: Vec<GameLine>,
    /// The add-ons that take commands (output to the game), what "+ Add" and the editor list: built when the add-ons are
    /// found, shared (the catalogue will be hundreds).
    pub addon_commands: std::sync::Arc<Vec<AddonCommands>>,
    /// The device's inputs in its own order (axes, buttons, hats).
    pub inputs: Vec<InputLine>,
    /// The selected input's stack through the mode lens; None: nothing anywhere up the tree.
    pub stack: Option<StackView>,
    /// The axis presets of this PC, by name (the axis editor's "Load preset").
    pub presets: Vec<PresetLine>,
    /// The LED presets of this PC, by name (the LED action editor's "Load preset", point 16).
    pub led_presets: Vec<LedPresetLine>,
    pub pictures: Pictures,
    /// The macro presets of this PC, by name (the macro editor's "Load preset", point 9).
    pub macro_presets: Vec<MacroPresetLine>,
    /// The saturation presets of this PC, by name.
    pub saturation_presets: Vec<SaturationPresetLine>,
    /// What the selected input makes stronger or softer, itself or the axis it moves by steps.
    pub moves: Vec<MovedLine>,
    /// Every trim of the profile that something moves, in its order.
    pub trims: Vec<TrimLine>,
    /// The app signals (point 17), in their list's order: edited in the LED action editor, trimmed.
    pub signals: Vec<SignalLine>,
    /// The profile's merges, by their place (the merge dialog, DESIGN.md "Merges in the GUI and in modes").
    pub merges: Vec<MergeLine>,
    /// The axes moved by steps, by their place (DESIGN.md "Encoder to axis").
    pub stepped: Vec<SteppedLine>,
    /// Every axis of the profile's devices, then the stepped ones: the merge dialog's choices.
    pub axes: Vec<AxisChoice>,
    /// What the Split creator starts with on the selected axis, one per stack it has in this mode (one with none yet).
    pub splits: Vec<sidestick_core::stack_edit::SplitStart>,
    /// How the selected input reads (an axis's: centered or one-sided), for the Split creator.
    pub reading: sidestick_core::travel::Reading,
    /// The Range the selected axis's plain mappings follow, by its calibration ([`sidestick_core::profile::Profile::range_followed`]).
    pub range_followed: Option<sidestick_core::axis::AxisRange>,
    /// The selected axis's calibration says where it rests, whatever Range its mappings have ([`sidestick_core::profile::Profile::rest_at`]).
    pub rest_calibrated: bool,
    /// The vJoy axes the profile drives, in any mode (the output picker grays them).
    pub driven: Vec<sidestick_core::output::VJoyAxis>,
    /// The game axes the profile drives, in any mode: "+ Add"'s add-on menu grays them, still free to pick (K10: two writers
    /// fight; output to the game, its axes).
    pub game_driven: Vec<sidestick_core::game::command::GameAxis>,
    /// The screens of the profile's devices and what shows on them in the mode looked through.
    pub screens: Screens,
    /// A device on this PC can follow the cockpit's brightness: "+ Add" offers its action.
    pub brightness: bool,
    /// Every vJoy button an action presses (a cycle's rows and a macro's steps too): a cycle's new row never takes one.
    pub vjoy_buttons: Vec<sidestick_core::output::VJoyButton>,
    /// The vJoy device a new action on the selected input goes to (`Profile::pick_vjoy`).
    pub vjoy_for: Option<sidestick_core::output::VJoyId>,
    /// The profile's zones, by their place: what a condition reading one shows (its name, its device) and reads Off
    /// (its axis and range).
    pub zones: Vec<ZoneRef>,
    /// The profile's devices with LEDs, each with its canvas (DESIGN.md "The LED canvas").
    pub leds: Vec<LedCanvas>,
    /// "Type a name" on the add-on looked at, when it takes names of the user's (IDEAS.md "Type a name"): its list's "Your
    /// names", the "+ Add…" form's words. None on any other device.
    pub typed: Option<TypedView>,

    /// What a wait row can be linked to (IDEAS.md "The waits on the game"): the profile's add-ons' states and zones,
    /// worked out with the view.
    pub wait_addons: Vec<crate::wait_link::WaitAddon>,
}

/// "Type a name" on an add-on's device view (IDEAS.md "Type a name", points 4, 7 and 8; `docs/gui/typed-name-form.html`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TypedView {
    /// Its game as short as its list file says it ("MSFS"): "Checked when MSFS runs".
    pub game: String,
    /// The user's names on this PC, and the profile's copies this PC lacks ("Add it"), in their file's order: the list
    /// sorts them.
    pub names: Vec<TypedLine>,
    /// Tables of `bindings.toml` SideStick can't read (typed by hand, another build's limits): a line each, the bin only
    /// (tester and dev builds; a version for everyone drops them itself, `bindings::without_unreadable` in the app).
    pub kept: Vec<KeptLine>,
    /// The form's words, from the add-on's `addon.toml` (format 4).
    pub form: sidestick_core::game::addon::TypedForm,
    /// At [`sidestick_core::game::typed::MAX_TYPED`]: "+ Add…" grayed, its hint saying why.
    pub full: bool,
    /// How the form's last Add or Save went, by its ask number: the form shows only its own.
    pub outcome: Option<TypedOutcome>,
    /// The add-on's catalogue (`catalogue.toml`): the name field's suggestions; None: a plain field.
    pub catalogue: Option<std::sync::Arc<sidestick_core::game::catalogue::Catalogue>>,
}

/// One name of the user's in the add-on's list.
#[derive(Debug, Clone, PartialEq)]
pub struct TypedLine {
    pub def: sidestick_core::game::typed::TypedName,
    /// This PC's (`bindings.toml`); false: only the profile's copy, this PC lacking it (orange, "Add it": point 5).
    pub here: bool,
    /// The profiles on this PC reading it, A to Z: the bin's question, the form's context line.
    pub read_by: Vec<String>,
}

/// A table of names that can't be read, by its place among the add-on's tables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptLine {
    pub at: usize,
    /// Its `name` when one reads in it ("Can't read L:FLAPS_LEVER"), else none.
    pub name: Option<String>,
}

/// How the form's Add or Save went ([`Command::TypedPut`]).
#[derive(Debug, Clone, PartialEq)]
pub struct TypedOutcome {
    pub ask: u32,
    /// None: done, the form closes.
    pub refused: Option<TypedRefusal>,
}

/// Why an Add or a Save was refused, nothing written (the app's `RenameRefused`, and Add's own): the form words it.
#[derive(Debug, Clone, PartialEq)]
pub enum TypedRefusal {
    Problems(Vec<sidestick_core::game::typed::TypedProblem>),
    /// A profile in the way, by its name.
    Clash {
        profile: String,
        clash: sidestick_core::game::TypedClash,
    },
    /// A Save while SideStick switches on or off: a normal moment, said in the user's words (finding 6).
    Switching,
    /// The add-on left the add-ons folder since the form opened.
    AddonGone,
    /// A file not read or not written (in the CLI's English).
    Failed(String),
}

/// One device's LED canvas: every address it may have (a Virpil device doesn't say which are real: point 2), each
/// with its place, name, groups and colors, and the device's groups.
#[derive(Debug, Clone, PartialEq)]
pub struct LedCanvas {
    pub device: DeviceId,
    pub label: String,
    /// Its color (as on its card).
    pub color: Color,
    /// In the device's own order (addon, onboard, slave, extra).
    pub spots: Vec<LedSpot>,
    /// The device's groups (the setup's, the device's own colors; a mode's layer too, unless the profile has its own copy).
    pub groups: Vec<LedGroupLine>,
    /// The selected profile's own copy of this device's groups (point 3), if it has one: a mode's layer shows it.
    pub copy: Option<Vec<LedGroupLine>>,
    /// Going back to the device's groups would lose these groups of the copy, with what uses them (asked first).
    pub copy_only: Vec<(String, sidestick_core::led_layout::GroupUses)>,
    /// "This device has no LEDs" (point 14): the canvas says so instead of its LEDs; not in a mode's layer.
    pub no_leds: bool,
    /// Its LED setup is done (point 14, G12): else a mode's layer shows it grayed with "Set up its LEDs".
    pub setup_done: bool,
    /// Its LEDs come placed and never change (a DualSense, "Placed already"): no Find my LEDs, no "This device has no LEDs".
    pub fixed: bool,
    /// In the profile looked at ([`sidestick_core::profile::Profile::members`]): only then does a profile's LED action reach
    /// it, so its picker offers no other. The canvas, its setup and an app signal's editor show all.
    pub member: bool,
}

impl LedCanvas {
    /// The layer looked at sets a color on one of its LEDs (an LED or a group): a mode's layer keeps listing a device that
    /// left the profile while it does, so those colors can be cleared.
    pub fn painted_here(&self) -> bool {
        let groups = self.groups.iter().chain(self.copy.iter().flatten());
        (self.spots.iter()).any(|s| matches!(&s.mode, Some(p) if p.from == PaintFrom::Here))
            || groups.into_iter().any(|g| g.here.is_some())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LedSpot {
    pub led: sidestick_core::led::LedId,
    pub name: Option<String>,
    /// Column and row on the grid; None: in "Not placed".
    pub at: Option<(i32, i32)>,
    /// Its group among the device's.
    pub group: Option<ItemId>,
    /// Its group in the profile's own copy, if the profile has one.
    pub copy_group: Option<ItemId>,
    /// What it shows through the view's mode (its layers, then the device's own colors), live buttons aside (point 6).
    pub mode: Option<LedPaint>,
    /// What it shows in the device's own colors (the device's baseline): its own color, else its group's.
    pub base: Option<LedPaint>,
    /// A live button in the view's mode uses it: its light wins over the mode's color (point 6).
    pub used_by: Option<LedUse>,
}

/// A color an LED shows in a layer, and where it's set.
#[derive(Debug, Clone, PartialEq)]
pub struct LedPaint {
    pub show: sidestick_core::led::LedState,
    pub from: PaintFrom,
    /// Set through this group (its name); None: on the LED itself.
    pub group: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PaintFrom {
    /// In the layer looked at.
    Here,
    /// A mode under it.
    Mode(ModeRef),
    /// The device's baseline, under every profile.
    AllProfiles,
}

/// The button whose LED action drives an LED in the view's mode (the first, if several).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LedUse {
    pub control: Control,
    /// Its action has no `off` color: it shows its LED only while held, the mode's color the rest of the time.
    pub held_only: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LedGroupLine {
    pub id: ItemId,
    pub name: String,
    /// What deleting it takes with it (G8).
    pub uses: sidestick_core::led_layout::GroupUses,
    /// The view's mode's own color on it (None: none here).
    pub here: Option<sidestick_core::led::LedState>,
    /// Its color in the device's own colors (a device group only).
    pub base: Option<sidestick_core::led::Color>,
    /// The PC's LED presets and app signals naming it (a device group only): their files change with its delete,
    /// named in the question (G17). Home fills them in.
    pub presets: Vec<String>,
    pub signals: Vec<sidestick_core::signal::AppSignal>,
}

/// Which colors the LED canvas edits: a mode's (the profile's), or the device's own colors (the device's baseline).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedLayer {
    Mode(ModeId),
    AllProfiles,
}

/// An edit on the LED canvas: an edit like any other (Off or On, Ctrl+Z).
#[derive(Debug, Clone, PartialEq)]
pub enum LedCommand {
    /// LEDs moved together (a drag, a drop from "Not placed"; None: back there).
    Place(Vec<(sidestick_core::led::DeviceLed, Option<(i32, i32)>)>),
    /// An LED's name ("": none).
    Name {
        led: sidestick_core::led::DeviceLed,
        name: String,
    },
    /// "Group": a new group of these LEDs, named `name` (or `name 2`, … if taken). `copy`: in the profile's own copy
    /// (a mode's layer), else the device's (its setup).
    Group {
        device: DeviceId,
        leds: Vec<sidestick_core::led::LedId>,
        name: String,
        copy: bool,
    },
    /// "Leave group".
    Ungroup {
        device: DeviceId,
        leds: Vec<sidestick_core::led::LedId>,
        copy: bool,
    },
    RenameGroup {
        device: DeviceId,
        id: ItemId,
        name: String,
        copy: bool,
    },
    /// "Delete group", confirmed (G8): what uses it goes too (in every profile, for a device's group).
    DeleteGroup {
        device: DeviceId,
        id: ItemId,
        copy: bool,
    },
    /// The profile's own copy of the device's groups made (`own`), or dropped for the device's (asked first when
    /// the copy has groups the device hasn't).
    OwnGroups { device: DeviceId, own: bool },
    /// "This device has no LEDs" answered (`no`) or taken back (DESIGN.md "The LED canvas", point 14; G12): the device's.
    NoLeds { device: DeviceId, no: bool },
    /// A color picked (None: "Clear", nothing set here) in a layer, on LEDs or groups of one device.
    Paint {
        layer: LedLayer,
        targets: Vec<sidestick_core::profile::LedTarget>,
        color: Option<sidestick_core::led::Color>,
    },
}

impl LedCommand {
    /// The device it's about.
    pub fn device(&self) -> DeviceId {
        match self {
            Self::Place(moves) => moves.first().map_or(DeviceId::ZONES, |(l, _)| l.device),
            Self::Name { led, .. } => led.device,
            Self::Paint { targets, .. } => targets
                .first()
                .and_then(sidestick_core::profile::LedTarget::device)
                .unwrap_or(DeviceId::ZONES),
            Self::Group { device, .. }
            | Self::Ungroup { device, .. }
            | Self::RenameGroup { device, .. }
            | Self::DeleteGroup { device, .. }
            | Self::OwnGroups { device, .. }
            | Self::NoLeds { device, .. } => *device,
        }
    }
}

/// What the canvas shows on the devices over everything else (a click's blink, Find my LEDs' colors; G10):
/// the one LED writer shows it until the canvas sends another (empty: nothing covered any more).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LedCover {
    pub leds:
        std::collections::BTreeMap<sidestick_core::led::DeviceLed, sidestick_core::led::LedState>,
}

/// A zone as a condition sees it (the conditions editor, task K).
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneRef {
    /// Its hidden ID (Z11 a): what the conditions editor keeps its rows by, the place changing under it.
    pub id: ItemId,
    pub name: String,
    /// The axis whose stack defines it (a merge's for a merge zone); None: in no stack.
    pub axis: Option<sidestick_core::input::InputRef>,
    /// Its range in device space, raw (-1 … 1), as the engine tests it.
    pub range: (f64, f64),
    pub enabled: bool,
}

/// One place a preset or a zone is used, as the location bar reads it (DESIGN.md "Tutorials", "Used by N" lists on
/// hover): one line per use, no stack detail.
#[derive(Debug, Clone, PartialEq)]
pub struct UseLine {
    /// Another profile's name (a preset is shared on the PC); None: the profile shown.
    pub profile: Option<String>,
    /// The device's name (its axis's device, for a zone).
    pub device: String,
    pub input: UseInput,
    /// Its mode's name, when it isn't the mode being edited.
    pub mode: Option<String>,
}

/// Which input a [`UseLine`] names.
#[derive(Debug, Clone, PartialEq)]
pub enum UseInput {
    Control(Control),
    /// A zone's stack: its axis, then the zone.
    Zone {
        axis: Option<Control>,
        name: String,
    },
}

/// One axis preset (DESIGN.md "Axis presets").
#[derive(Debug, Clone, PartialEq)]
pub struct PresetLine {
    pub id: sidestick_core::preset_store::PresetId,
    pub name: String,
    pub setup: sidestick_core::axis::AxisSetup,
    /// How many axis actions link it, over every profile, and in how many profiles.
    pub used_by: usize,
    pub profiles: usize,
    /// Where, one line per use (the hover list).
    pub uses: Vec<UseLine>,
}

/// One app signal (DESIGN.md "The LED canvas", point 17): its lines (the user's, else the app's default).
#[derive(Debug, Clone, PartialEq)]
pub struct SignalLine {
    pub signal: sidestick_core::signal::AppSignal,
    pub lines: Vec<sidestick_core::profile::LedLine>,
    /// No file: the app's default ("Reset to default" grayed).
    pub default: bool,
}

/// The user's own pictures on this PC (DESIGN.md "The Screen action", point 11), by their names.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pictures {
    pub lines: Vec<PictureLine>,
    pub added: PictureAdded,
}

/// One of them, and the profiles whose keys show it.
#[derive(Debug, Clone, PartialEq)]
pub struct PictureLine {
    pub picture: sidestick_core::screen::OwnPicture,
    pub used: Vec<String>,
}

/// How many files were picked so far ([`Command::AddPicture`]), and the last one: taken, or why not.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PictureAdded {
    pub count: u32,
    pub last: Option<Result<sidestick_core::screen::OwnPicture, PictureTrouble>>,
}

/// Why a file isn't taken as a picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PictureTrouble {
    TooBig,
    /// Not a PNG nor a JPG, or a damaged one.
    NotAPicture,
    /// Read or written, as Windows says it.
    Failed(String),
}

/// One LED preset (point 16): its lists as the selected profile reads its groups (a profile with its own copy of a
/// device's groups reads the copies), how many buttons link it, over every profile, and in how many profiles.
#[derive(Debug, Clone, PartialEq)]
pub struct LedPresetLine {
    pub preset: sidestick_core::led_preset::LedPreset,
    /// The buttons (LED actions) linking it.
    pub used_by: usize,
    /// The conditions' lights linking it (DESIGN.md "A condition's light"), a shared one once; their lines are in
    /// `uses` too.
    pub lights: usize,
    pub profiles: usize,
    pub uses: Vec<UseLine>,
}

/// One macro preset (point 9): its steps, how many buttons link it, over every profile, and in how many profiles.
#[derive(Debug, Clone, PartialEq)]
pub struct MacroPresetLine {
    pub preset: sidestick_core::macro_preset::MacroPreset,
    pub used_by: usize,
    pub profiles: usize,
    pub uses: Vec<UseLine>,
}

/// One saturation preset (DESIGN.md "Saturation"): its maximum, how many axes link it, over every profile, and in how many
/// profiles.
#[derive(Debug, Clone, PartialEq)]
pub struct SaturationPresetLine {
    pub preset: sidestick_core::saturation::SaturationPreset,
    /// What moves it in the profile shown, for an axis loading it: None when no axis there uses it yet.
    pub moved_by: Option<Option<sidestick_core::input::InputRef>>,
    /// The key it shows on in that profile.
    pub screen: Option<sidestick_core::screen::Screen>,
    /// It shows on one in another profile.
    pub shown_elsewhere: bool,
    pub used_by: usize,
    pub profiles: usize,
    pub uses: Vec<UseLine>,
}

/// A trim of the profile that something moves (DESIGN.md "Trim"): what its knob trims, for a Screen on that knob and for the field
/// that can't take it for another axis (EDGE_CASES T17).
#[derive(Debug, Clone, PartialEq)]
pub struct TrimLine {
    pub trim: sidestick_core::trim::Trim,
    /// Its axis and what counts as one with it: a merge it's in.
    pub axes: Vec<sidestick_core::input::InputRef>,
    pub line: MovedLine,
}

/// An axis output the selected input makes stronger or softer (DESIGN.md "Saturation", point 8) or trims ("Trim", point 7): its
/// line on the knob's card, a click goes there.
#[derive(Debug, Clone, PartialEq)]
pub struct MovedLine {
    pub kind: ModifierKind,
    pub place: UseLine,
    pub target: Target,
    /// Where the click goes.
    pub mode: ItemId,
    pub at: sidestick_core::input::InputRef,
}

/// The screens a Screen action can show on (DESIGN.md "The Screen action"), and every one that shows something.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Screens {
    /// The profile's devices that have some, with them in their rows. Empty: nothing offered.
    pub devices: Vec<ScreenDevice>,
    /// The Screen actions in charge in this mode, on or not, in the profile's order.
    pub lines: Vec<ScreenLine>,
    /// What lights their keys in this mode, a line per part, in the profile's order.
    pub lit: Vec<KeyLit>,
    /// The stacks in charge in this mode on what's on or off: where a light of theirs is, or goes. Empty with no screen, as the next two.
    pub stacks: Vec<InputStack>,
    /// The zones of the axes' stacks in charge in this mode, on what axis.
    pub zones: Vec<(sidestick_core::input::InputRef, Driver)>,
    /// The buttons that move an axis by steps in this mode: their own stacks don't run.
    pub steps: Vec<sidestick_core::input::InputRef>,
}

/// An input's stack in charge in a mode, and its LED action (one per stack: G13).
#[derive(Debug, Clone, PartialEq)]
pub struct InputStack {
    /// The one with an LED action, else the input's first.
    pub at: StackAt,
    /// The mode it's in: up the tree when it's inherited.
    pub mode: ModeRef,
    /// Its LED action, on or not, and its place.
    pub led: Option<(usize, sidestick_core::profile::Action)>,
    /// That action is all the stack has.
    pub alone: bool,
}

/// What a light on a key is part of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LitBy {
    Leds,
    Screen,
    Condition,
}

/// Something that lights a part of a screen's key: an LED action, a condition's light or a Screen.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyLit {
    pub on: sidestick_core::screen::DeviceScreen,
    pub part: sidestick_core::led::KeyPart,
    pub by: LitBy,
    /// Its last look there while its input isn't on (its "off" list), then while it is.
    pub looks: [Option<sidestick_core::led::LedState>; 2],
    /// Through this group.
    pub group: Option<String>,
    /// Linked to an LED preset.
    pub preset: bool,
    /// How strongly it lights the part at its strongest (`eval::led_rank`).
    pub rank: u8,
    pub from: Driver,
    pub at: StackAt,
    /// Its action's place; None: its stack's own conditions' light.
    pub index: Option<usize>,
    /// Where a click on it goes.
    pub place: sidestick_core::input::InputRef,
    pub mode: ItemId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScreenDevice {
    pub id: DeviceId,
    pub label: String,
    /// Row by row, [`SCREENS_PER_ROW`] each.
    pub screens: Vec<sidestick_core::screen::ScreenId>,
}

/// The Loupedeck Live's: three rows of four keys, between a part of each strip.
pub const SCREENS_PER_ROW: usize = 6;

/// What a Screen's value is, by its stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenValue {
    /// It drives an axis or trims one: what the game gets (or where it is, the user's pick).
    Output,
    /// An axis with no output: where it is. A button has none: held or not.
    Axis,
    /// A game's value or number.
    Game,
    /// None: a zone or a game's state, on or not rather than held.
    State,
    /// A saturation's or a trim's own: its real amount.
    Amount(sidestick_core::modifier::ModifierKind),
}

/// One Screen action, seen from its screen.
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenLine {
    pub screen: sidestick_core::screen::Screen,
    /// Its stack's input, and in words.
    pub input: sidestick_core::input::InputRef,
    pub from: Driver,
    /// Where it is in its stack.
    pub at: StackAt,
    pub index: usize,
    /// The other actions it is one screen with: a saturation preset's other axes ([`sidestick_core::profile::Profile::one_screen`]).
    pub one_with: Vec<(StackAt, usize)>,
    pub of: ScreenValue,
    /// Where a click on it goes: the device input its stack shows on, in this mode.
    pub place: sidestick_core::input::InputRef,
    pub mode: ItemId,
}

/// Something about an action line the user should see, in orange under it.
#[derive(Debug, Clone, PartialEq)]
pub enum LineWarning {
    /// A game command that sends nothing: its number is missing, not taken or not offered (orange; the profile runs).
    Value(sidestick_core::game::value::ValueProblem),
    /// The same in one of a macro's steps.
    ValueInSteps,
    /// Or of a cycle's rows.
    ValueInRows,
    /// Its preset was deleted: it kept a copy. Until its editor is opened.
    CopiedFromDeletedPreset(String),
    /// Its preset's file isn't in the presets folder: it runs straight until the file is back.
    PresetMissing(String),
    /// Its LED preset isn't on this PC: its LEDs stay dark (orange, not a no-go: point 16).
    LedPresetMissing(String),
    /// Its macro preset isn't on this PC: its button does nothing (orange, not a no-go: point 9).
    MacroPresetMissing(String),
    /// Its saturation preset isn't on this PC: the axis is as its curve is (orange, not a no-go).
    SaturationPresetMissing(String),
    /// An LED action on a device that isn't in the profile (by its name; None: not bound on this PC): never lit there,
    /// kept for when it's added (orange).
    LedNotInProfile(Option<String>),
    /// "Set an axis to…" with no axis, never picked or deleted since: it does nothing (EDGE_CASES T21).
    SetsNoAxis,
    /// The same on one of a cycle's rows.
    RowSetsNoAxis,
    /// A cycle with no row: it does nothing.
    NoRows,
}

/// One config of the game state layer (on screen "a game state"): a mode of its own layer, used when one of its entries
/// matches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigLine {
    pub mode: ModeRef,
    /// The inputs it has its own stacks for, and the devices they're on ("Changes 5 inputs on 2 devices").
    pub changes: (usize, usize),
    /// What it's used for: each entry the game's state values that must all be true together (the add-on's inputs).
    pub entries: Vec<Vec<sidestick_core::input::InputRef>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModeLine {
    pub mode: ModeRef,
    /// 0 for Default, 1 for its children, …
    pub depth: usize,
    pub start: bool,
    /// The mode it inherits from; None for Default.
    pub parent: Option<ModeRef>,
    /// The inputs it has its own stacks for, and the devices they're on ("Changes 5 inputs on 2 devices").
    pub changes: (usize, usize),
    /// The inputs switching to it.
    pub switched_by: usize,
}

/// A mode as the view names it: its color comes along (DESIGN.md "Editing across modes" (e)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeRef {
    pub id: ModeId,
    /// Its hidden ID: what the GUI keeps from one frame to the next (its place shifts with an edit).
    pub key: ItemId,
    pub name: String,
    pub color: Color,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceTab {
    pub id: DeviceId,
    pub label: String,
    /// Its color (as on its card).
    pub color: Color,
    pub used: bool,
    /// How many buttons and hats it has, and its buttons and hats with a stack in the profile: the conditions editor's "+
    /// Condition" menu lists only those (Ctrl + press reaches any).
    pub buttons: u16,
    pub hats: u8,
    pub stacked: Vec<sidestick_core::input::Control>,
    /// An add-on's (game telemetry 3b, PR 3), its game ("Star Citizen"): its tab and header striped
    /// ([`crate::theme::addon_stripes`]); `label` empty: its own name, worded ([`crate::describe::tab`]).
    pub addon: Option<String>,
    /// An add-on's signature ("msfs"), as a profile names it: a wait linked to the game names its add-on so.
    pub signature: Option<String>,
    /// An add-on's game in short ("MSFS"), beside its inputs' names. Empty on a device.
    pub short: String,
}

/// One input in the list, with its one-line summary (DESIGN.md "GUI", use case 2: "vJoy 1 X + curve + 2 zones").
#[derive(Debug, Clone, PartialEq)]
pub struct InputLine {
    pub control: Control,
    /// The mode its stack comes from (grayed when it isn't the one looked through); None: no stack anywhere.
    pub from: Option<ModeRef>,
    pub summary: Summary,
    /// A merged source: the merge's stack shows here (its summary is the merge's).
    pub merge: Option<MergeTag>,
    /// A button that moves an axis by steps, or resets it: that axis's stack shows here.
    pub stepped: Option<SteppedTag>,
    /// Its device doesn't have it any more (D11: a button removed in the VPC app), yet the profile has stacks for
    /// it: grayed, with "Remove?" on its stack.
    pub gone: bool,
    /// An axis its device's setup ignores (H25: a dead sensor): grayed, tagged "ignored".
    pub ignored: bool,
    /// It moves other axes' saturation or trim ([`DeviceView::moves`]): said on its line, which would look dead.
    pub moves: Vec<ModifierKind>,
}

/// What an input does, without the details: the first output, then counts of the rest.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Summary {
    pub main: Option<Target>,
    pub more: Vec<(Piece, usize)>,
    /// Its mode switch, if any (the mode it goes to; None: back to the parent).
    pub switch: Option<SwitchLine>,
}

/// A kind of thing counted in a summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    /// Axis actions shaping the main output (a curve, a preset), or several on it.
    Curves,
    Axes,
    Buttons,
    Hats,
    Keys,
    Mouse,
    Leds,
    Macros,
    Cycles,
    /// Steps of the cockpit's brightness.
    Brightness,
    /// Axes put at a place.
    AxesSet,
    /// Game commands (output to the game).
    Commands,
    /// Game axes (output to the game, its axes).
    GameAxes,
    Zones,
    Saturations,
    Trims,
    Screens,
}

/// An LED action's first target, for the GUI to put in words.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum LedCalled {
    /// An LED by its name on the canvas, or a group.
    Name(String),
    /// An LED with no name.
    Unnamed(sidestick_core::led::LedId),
    /// "This key" on an input with no light of its own.
    ThisKey,
}

/// What an action drives: the output line of a group (DESIGN.md "What it drives vs how").
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Target {
    VJoyAxis(VJoyAxis),
    VJoyButton(VJoyButton),
    VJoyHat(VJoyHat),
    /// As written in profiles ("LCtrl+F1").
    Key(String),
    Mouse(MouseButton),
    /// An LED action: its first target, and how many more its list has.
    Led {
        device: String,
        led: LedCalled,
        /// The part of a key it is, `led` being the key.
        part: sidestick_core::led::KeyPart,
        more: usize,
    },
    /// A macro: its preset's name, or none for the button's own, and its steps (all of them, a group's included).
    Macro {
        preset: Option<String>,
        steps: usize,
    },
    /// A cycle (DESIGN.md "The cycle"): its rows, on the "how" line.
    Cycle,
    /// A step of the cockpit's brightness, up or down (DESIGN.md "Brightness").
    Brightness(sidestick_core::brightness::Turn),
    /// An axis moved by steps put at a place (DESIGN.md "Set an axis").
    SetAxis(crate::set_axis_form::Said),
    /// What a device's screens show of it (DESIGN.md "The Screen action"): one group whatever they show.
    Screen,
    /// A game command (output to the game): its add-on's name ("MSFS") and its command's label ("Toggle the gear").
    Game {
        addon: String,
        command: String,
    },
    /// A game's axis (output to the game, its axes): its add-on's name ("MSFS") and the axis's ("Throttle").
    GameAxis {
        addon: String,
        axis: String,
    },
}

/// The selected input's stack, as the mode lens sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct StackView {
    pub control: Control,
    /// The mode it comes from: the layer line's color; grayed when it isn't the one looked through.
    pub from: ModeRef,
    /// Usually one: a profile may give an input several stacks in one mode (they all run).
    pub blocks: Vec<StackBlock>,
    /// The input its stacks are on: the merge's for a merged source, the stepped axis's for a button moving one, else the
    /// input itself.
    pub input: sidestick_core::input::InputRef,
    pub merge: Option<MergeTag>,
    pub stepped: Option<SteppedTag>,
    /// The input isn't on its device any more ([`InputLine::gone`]): the stack grayed, not edited, "Remove?" above.
    pub gone: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct StackBlock {
    /// Which stack it is, for edits: its mode, its input, which of that input's stacks there.
    pub at: Option<StackAt>,
    /// Stack conditions: its heading shows the conditions icon (DESIGN.md "GUI", point 6).
    pub when: sidestick_core::condition::Conditions,
    /// One group per output, in the order they're first applied (first at the top, C10).
    pub groups: Vec<Group>,
    /// Its zones, each a stack inside the axis's stack.
    pub zones: Vec<ZoneBlock>,
    /// Its LED action (point 16), at the bottom above the mode switch; several only from a hand-written profile (G13).
    pub leds: Vec<ActionLine>,
    /// At the very bottom, under a dashed line.
    pub switch: Option<SwitchLine>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub target: Target,
    pub actions: Vec<ActionLine>,
    /// How strong this output is and what's added to it, moved by other axes (DESIGN.md "Saturation", "Trim"): one of each at most.
    pub modifiers: Vec<ActionLine>,
    /// Other inputs driving the same output in this mode, named and as inputs (the yellow line under it: then the
    /// profile's order decides; "Merge them?").
    pub also: Vec<(Driver, sidestick_core::input::InputRef)>,
    /// Its last action, with no conditions, always beats the others there (C10): they never count.
    pub always_wins: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActionLine {
    /// Its place in its stack (for edits).
    pub index: usize,
    /// The action itself, for its editor.
    pub full: sidestick_core::profile::Action,
    pub how: How,
    pub enabled: bool,
    /// Filled by home, which knows the presets ([`LineWarning`]).
    pub warning: Option<LineWarning>,
    /// Another input's action always wins on this output (C10): the yellow "driven by …", its input for "Merge them?".
    pub driven_by: Option<(Driver, sidestick_core::input::InputRef)>,
    /// Its preset's shared condition (DESIGN.md "A preset's condition, shared in a profile"), when it's linked to it or
    /// could be ("Same as the other 6 axes").
    pub shared: Option<SharedLine>,
}

/// An action and its preset's shared condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SharedLine {
    /// Linked to it: "when A or B · same on 6 axes" on its card. Not linked: its preset has one, and the action has no
    /// conditions of its own (its menu offers "Same as the other 6 axes").
    pub linked: bool,
    /// How many actions are linked to it, in the profile.
    pub uses: usize,
    /// Linked and alone in its stack (A7): the yellow "centered unless A or B is held", with "Use no condition".
    pub alone: bool,
}

/// How an action drives its output, as its quieter line says it.
#[derive(Debug, Clone, PartialEq)]
pub enum How {
    Axis {
        curve: CurveKind,
        preset: Option<String>,
        invert: bool,
        /// A part of the axis (a split), as shown in the axis's reading (stored in device space).
        part: Option<(f64, f64)>,
        /// Where its stroke rests, for the saturation on it.
        rest: sidestick_core::saturation::Rest,
    },
    /// A saturation, under its output's curves: its maximum in %, what moves it (None: nothing yet), its preset, and how many
    /// axes of the profile link that preset.
    Saturation {
        max: u8,
        by: Option<Driver>,
        preset: Option<String>,
        linked: usize,
    },
    /// A trim, as a saturation.
    Trim {
        max: u8,
        by: Option<Driver>,
        invert: bool,
    },
    Button {
        setup: ButtonSetup,
        press: Press,
    },
    Hat,
    /// A game command (output to the game): when it's sent or what it does with its number, then a hand-written toggle, pulse
    /// or invert, and its presses.
    Command {
        act: Act,
        /// A value's; None: not a value, or one nobody here knows.
        unit: Option<crate::value_form::Unit>,
        setup: ButtonSetup,
        press: Press,
        /// Held (holdable, "while held"): "held", never when it's sent.
        held: bool,
    },
    Macro {
        repeat: bool,
    },
    /// A Screen action (its line's own `full` says the rest): the device it shows on, None while it isn't picked, and what its
    /// value is.
    Screen {
        device: Option<String>,
        /// On the screen of its own key: nothing to say of where.
        own: bool,
        of: ScreenValue,
    },
    /// A brightness step: which presses (held, it goes on by itself).
    Brightness {
        press: Press,
    },
    /// An axis set: which presses.
    SetAxis {
        press: Press,
    },
    /// A cycle's rows, in one line ("21 → 22 → G → Left click"), and each row's value when it follows the game (step 5:
    /// its card says "Cycle · follows Gear lever", ⚠ on a problem).
    Cycle {
        rows: Vec<crate::cycle_rows::RowWord>,
        sets: Vec<Option<sidestick_core::input::InputRef>>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CurveKind {
    Linear,
    Expo(f64),
    Points(usize),
}

/// The live views (DESIGN.md "GUI", points 4 and 8): the bound devices' axes now, ~60 times a
/// second while the device view is in front (Off: the finder's readings; On: the engine's).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LiveInputs {
    /// Each axis's value, in device space (-1 … 1). An offline device's are missing. While On, the stepped axes' too, by
    /// their own inputs: only the engine knows where they are.
    pub axes: std::collections::BTreeMap<sidestick_core::input::InputRef, f64>,
    /// The clicks so far of the buttons whose device counts them (a Loupedeck's knobs), by button: a stepped axis's "Try
    /// it" bar.
    pub clicks: std::collections::BTreeMap<sidestick_core::input::InputRef, u32>,
    /// While On, the zones whose button is on (by their place in the profile's zones); None while Off: the GUI
    /// works them out from the axes, with the engine's own test (`in_zone`).
    pub zones_on: Option<std::collections::BTreeSet<usize>>,
    /// The buttons held now and the hats pushed (centered ones left out), as the axes (the conditions editor's live
    /// states, task K).
    pub buttons: std::collections::BTreeSet<sidestick_core::input::InputRef>,
    pub hats: std::collections::BTreeMap<
        sidestick_core::input::InputRef,
        sidestick_core::input::HatValue,
    >,
    /// While On, the action driving each vJoy axis now (C10), by its stack and its place there: "now active" where an
    /// output is contested (DESIGN.md "Who wins, and the stack's order"). Empty while Off.
    pub winners: std::collections::HashSet<(sidestick_core::stack_edit::StackAt, usize)>,
    /// While On, what each add-on says now, by name, whatever the profile reads (game telemetry 3b, PR 3): the GUI
    /// puts it on its own lines ([`crate::game_lines::live`]).
    pub games: std::collections::BTreeMap<DeviceId, GameNow>,
    /// While On, each game number in its unit, on the GUI's lines ([`crate::game_lines::live`]): the input line's "232 kt".
    pub numbers: std::collections::BTreeMap<sidestick_core::input::InputRef, f64>,
}

/// What an add-on says now, by name: each value with bounds in -1 … 1, each state's value, each number in its unit.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GameNow {
    pub values: std::collections::BTreeMap<String, f64>,
    pub states: std::collections::BTreeMap<String, String>,
    pub numbers: std::collections::BTreeMap<String, f64>,
    /// The user's names the game said it doesn't know ("Type a name", point 4): orange on their lines.
    pub unknown: std::collections::BTreeSet<String>,
    /// The "+ Add…" form's name, asked before it's saved, and what the game says of it (point 8).
    /// Its unit with it: an answer in the unit before is stale.
    pub trial: Option<(String, Option<String>, sidestick_core::game::link::TrialNow)>,
}

/// A game input, by name (game telemetry 3b, PR 3): what the GUI says for it ("hull", "gear is deployed"), wherever it
/// shows (its line, its stack, a condition).
#[derive(Debug, Clone, PartialEq)]
pub struct GameLine {
    pub input: sidestick_core::input::InputRef,
    pub name: GameName,
    pub check: NameCheck,
    /// Its add-on's name for the value, state or number ("Engine count"; `addon.toml`'s `name`), shown instead of the key;
    /// None for a name its add-on's list doesn't have.
    pub label: Option<String>,
    /// A state whose values read alone in an entry, even one another state has too (`addon.toml`'s `plain`).
    pub plain: bool,
    /// One of the user's names ("Type a name"): the device view lists them apart, under the add-on's own.
    pub yours: bool,
    /// A number's unit as shown ("kt"), from its add-on's list: its live value on its line ("232 kt"). None for anything
    /// else, or with no list here (then no new zone on it: Z15).
    pub unit: Option<UnitWords>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameName {
    Value(String),
    State {
        state: String,
        is: String,
    },
    /// A number with a unit (airspeed): no live value on the lines yet (the number editor's GUI step).
    Number(String),
}

/// A game input's name against its add-on's list (`addon.toml`; C13's broken look).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameCheck {
    /// In the list.
    There,
    /// Not in it: read as off, grayed with a word why (a typo, an older add-on).
    Missing,
    /// No add-on for it on this PC: nothing to check against.
    NotChecked,
}

/// A zone: a stack inside its axis's stack (DESIGN.md "The stack heading line").
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneBlock {
    /// Its place in the profile's zones (the lit zone while On: [`LiveInputs::zones_on`]).
    pub zone: usize,
    /// The zone action's place in its axis's stack (for edits).
    pub action: usize,
    pub enabled: bool,
    pub name: String,
    /// How its axis reads: its range bar counts 0 … 100 % (one-sided) or -100 … 100 % (centered).
    pub one_sided: bool,
    /// How its axis reads, to turn a shown range back into device space for an edit (Z2).
    pub reading: sidestick_core::travel::Reading,
    /// How many conditions read it (the zone panel: "used by N").
    pub used_by: usize,
    /// Where those conditions are (the hover list).
    pub uses: Vec<UseLine>,
    /// The modes it lives in, in mode order: a rename applies in all of them (Z11 c; the zone panel says so when
    /// there are several).
    pub modes: Vec<String>,
    /// As shown, in the axis's reading (stored in device space: [`sidestick_core::travel`]).
    pub low: f64,
    pub high: f64,
    /// The zone action's own conditions: they gate the zone's button (its heading's conditions icon).
    pub when: sidestick_core::condition::Conditions,
    /// The zone's stack through the mode lens (None: nothing reads it as a button here).
    pub from: Option<ModeRef>,
    pub blocks: Vec<StackBlock>,
    /// On a game number: its range in the number's unit (sketch `docs/gui/number-zone-editor.html`); `low`, `high`,
    /// `one_sided` and `reading` unused. None on an axis or a game value.
    pub number: Option<NumberZone>,
}

/// A zone on a game number, as its panel and its stack line show it.
#[derive(Debug, Clone, PartialEq)]
pub struct NumberZone {
    /// "Above" and "Under", in the zone's unit; neither: no range yet (never on).
    pub low: Option<f64>,
    pub high: Option<f64>,
    /// Its own let-go margin; None: the add-on's (`default_margin`, 0 when unknown).
    pub margin: Option<f64>,
    pub default_margin: Option<f64>,
    /// The unit it was typed in, as shown ("kt").
    pub words: UnitWords,
    /// Whole numbers only (flaps' notches; `addon.toml`'s `whole`).
    pub whole: bool,
    pub check: UnitCheck,
}

/// A unit as shown after a number: "kt", or "notch" and "notches".
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UnitWords {
    pub one: String,
    pub many: String,
}

/// A number zone's unit against its add-on's list (Z13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitCheck {
    /// The unit the add-on says.
    There,
    /// The add-on now says another (`unit`, its key word for "Use km/h"; `words`, as shown): the zone is off, orange.
    Wrong { unit: String, words: UnitWords },
    /// No add-on's list on this PC: nothing to check against (C13's gray "not checked").
    NotChecked,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SwitchLine {
    /// Its place in its stack (for edits).
    pub action: usize,
    /// The action itself, for its editor.
    pub full: sidestick_core::profile::Action,
    pub enabled: bool,
    pub kind: SwitchKind,
    /// None for "back to the parent".
    pub mode: Option<ModeRef>,
    pub press: Press,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchKind {
    Hard,
    Temporary,
    Toggle,
    Parent,
}

/// Another input driving an output, named for the footnote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Driver {
    Input {
        device: String,
        color: Color,
        control: Control,
    },
    Zone(String),
    Merge(String),
    /// An axis moved by steps, by its name.
    Stepped(String),
}

/// The add-on's zip the user picked (IDEAS.md "Adding and updating an add-on"), as the dialog shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddonAsk {
    /// The zip's file name.
    pub file: String,
    /// The add-on's short name ("MSFS"); empty: not an add-on.
    pub name: String,
    pub version: Option<String>,
    /// Its game's short name and the version it reads ("MSFS", "2020"), when its list file reads.
    pub game: Option<(String, String)>,
    pub plan: sidestick_core::game::install::Plan,
}

/// Settings › Add-ons (IDEAS.md "The add-ons list in Settings"): what the controller knows of each add-on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AddonsView {
    pub rows: Vec<AddonRow>,
    /// Add-ons this SideStick doesn't know yet, last in the list.
    pub fresh: Vec<FreshAddon>,
    /// This build has the add-ons' list. False: no Add, Update nor "Check for updates".
    pub online: bool,
    /// No network is connected at all: what needs it is grayed.
    pub no_network: bool,
    pub checking: bool,
    /// The last check found nothing to update.
    pub said: Option<AddonsSaid>,
    /// The last check failed.
    pub trouble: Option<AddonTrouble>,
}

/// An add-on a newer SideStick runs: its name and its line, by language ("en" is there). Text from our signed list, nothing
/// to download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreshAddon {
    pub name: String,
    pub what: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddonsSaid {
    UpToDate,
    /// None installed.
    Nothing,
}

/// Why a check or a download did nothing. Nothing was changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddonTrouble {
    /// What came isn't what we published.
    NotOurs,
    /// No answer, or cut on the way.
    CantReach,
    /// The list itself is made for a newer SideStick.
    NewerApp,
    /// The list has none that this SideStick runs.
    NothingToGet,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AddonRow {
    pub signature: String,
    /// Its game's short name, from its list file ("MSFS"), else its signature.
    pub short: String,
    pub state: sidestick_core::game::addon_rows::State,
    /// The version in place.
    pub version: Option<String>,
    /// The version a click downloads.
    pub get: Option<String>,
    /// The signed list was read: no `get` then means it has none for this one.
    pub listed: bool,
    /// A newer one still, that needs a newer SideStick.
    pub newer: Option<String>,
    pub trouble: Option<AddonTrouble>,
    /// Its download, while it runs.
    pub busy: Option<std::sync::Arc<Download>>,
    /// How many profiles use it.
    pub used: usize,
    /// The change log that came with the one in place.
    pub log: Option<std::sync::Arc<str>>,
    /// What's new since the one in place, from the list.
    pub news: Option<std::sync::Arc<str>>,
}

/// SideStick's own update (DESIGN.md "Settings", Updates): what the controller knows of it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UpdateView {
    /// This build asks for SideStick's newer versions.
    pub online: bool,
    /// A development build, which never updates itself: said beside the check.
    pub dev_build: bool,
    /// "Check when SideStick starts".
    pub at_start: bool,
    pub checking: bool,
    /// The last check found nothing newer.
    pub up_to_date: bool,
    pub check_trouble: Option<UpdateTrouble>,
    /// The newer version that's out.
    pub out: Option<std::sync::Arc<NewApp>>,
    /// "Skip this version" was clicked on it: no pill.
    pub skipped: bool,
    /// Its download, then its preparation, while they run.
    pub busy: Option<std::sync::Arc<Download>>,
    /// Why the last "Update" did nothing.
    pub trouble: Option<UpdateTrouble>,
    /// Counts the times the controller opens its window ("Get SideStick…").
    pub opened: u32,
}

/// The version that's out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewApp {
    pub version: String,
    /// The one that runs.
    pub have: String,
    /// What's new since (Markdown).
    pub news: std::sync::Arc<str>,
    /// Older versions the user skipped aren't in `news`.
    pub older: bool,
    /// SideStick can write in its own folder.
    pub writable: bool,
}

/// Why a check or an update did nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateTrouble {
    /// What came isn't what we published.
    NotOurs,
    /// No answer, or cut on the way.
    CantReach,
    /// What says which version is out has a shape this SideStick doesn't read.
    NewerShape,
    Swap(sidestick_core::app_update::Trouble),
}

/// How far a download is: written by its thread, read by the window as it draws (home isn't built again for it).
#[derive(Debug)]
pub struct Download {
    since: std::time::Instant,
    size: std::sync::atomic::AtomicU64,
    read: std::sync::atomic::AtomicU64,
}

impl Default for Download {
    fn default() -> Self {
        Self {
            since: std::time::Instant::now(),
            size: Default::default(),
            read: Default::default(),
        }
    }
}

/// The same download, however far.
impl PartialEq for Download {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Download {
    /// The bar only after this long: a small zip is there before the eye sees it, a flash looks like a fault.
    pub const SHOWN_AFTER: std::time::Duration = std::time::Duration::from_millis(300);

    pub fn starts(&self, size: u64) {
        self.size.store(size, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn reads(&self, read: u64) {
        self.read.store(read, std::sync::atomic::Ordering::Relaxed);
    }

    /// 0 to 1, once it has lasted long enough to be shown.
    pub fn bar(&self) -> Option<f32> {
        use std::sync::atomic::Ordering::Relaxed;
        let size = self.size.load(Relaxed).max(1) as f32;
        let part = (self.read.load(Relaxed) as f32 / size).min(1.0);
        (self.since.elapsed() >= Self::SHOWN_AFTER).then_some(part)
    }
}

/// What the GUI asks the engine's controller.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// The window got the focus back: the doctor's light check looks again (a program started meanwhile).
    FocusBack,
    /// The doctor's window opened, or its "Check again": a light check now.
    DoctorLook,
    /// The doctor's "Open HidHide": HidHide's own window (we never drive HidHide).
    OpenHidHide,
    /// The add-ons folder, created if it isn't there yet (IDEAS.md "Step 1, PR 3", point 2).
    OpenAddonsFolder,
    /// Settings opened (the add-ons folder is read again) or closed (a download stops).
    AddonsOpen(bool),
    /// "Check for updates": SideStick's signed file and the add-ons' list asked for, nothing else.
    UpdatesCheck,
    /// The update window's "Update": downloaded, checked, then SideStick closes and the new one opens. While Off.
    UpdateGo,
    /// Its Cancel.
    UpdateCancel,
    /// "Get SideStick…": the update's window, after a check if none was made; our releases page when there's nothing newer.
    GetApp,
    /// This version's page on GitHub, to update by hand.
    OpenRelease(String),
    /// Add, Update or "Add again" on this add-on: downloaded, checked, put in place. While Off.
    AddonsGet(String),
    /// Its Cancel.
    AddonsCancel,
    /// "Remove" on this add-on, answered: to the Recycle Bin. While Off.
    AddonRemove(String),
    /// Settings › Add-ons' "Add from a zip…": Windows' Open dialog, then the question ([`HomeView::addon_ask`]).
    /// While Off.
    PickAddon,
    /// The question answered: true, put in place; false (or a refusal closed), nothing.
    AddonAnswer(bool),
    /// "Start it again": a stopped add-on starts afresh (point 6).
    AddonStartAgain(DeviceId),
    /// The "+ Add…" form's name asked of the add-on before it's saved (IDEAS.md "Type a name", point 8), None when the form
    /// closes or its name empties. Only while On: the running engine's add-on asks the game.
    TypedTry {
        device: DeviceId,
        def: Option<sidestick_core::game::typed::TypedName>,
    },
    /// "Try it" on a value of the user's own (the catalogue's window): this number to its add-on, once; nothing kept. Only
    /// while On.
    OwnTry {
        device: DeviceId,
        name: String,
        to: sidestick_core::game::value::Amount,
    },
    /// The form's Add (`old` None, also "Add it" on a profile's copy) or Save (`old`: the name before, `words`: each row's
    /// word before and now), On or Off: `bindings.toml`, and on a Save every profile reading it (one Ctrl+Z on home).
    /// Its outcome comes back as [`TypedView::outcome`] with `ask`.
    TypedPut {
        device: DeviceId,
        ask: u32,
        old: Option<String>,
        def: sidestick_core::game::typed::TypedName,
        words: Vec<(String, String)>,
    },
    /// The bin on one of the user's names (asked first when a profile reads it): gone from `bindings.toml`, the add-on
    /// told at once while On.
    TypedRemove {
        device: DeviceId,
        name: String,
    },
    /// The bin on a table that can't be read, by its place.
    TypedRemoveKept {
        device: DeviceId,
        at: usize,
    },
    /// A click in the controls catalogue's window ([`crate::catalogue`]); its answer comes back as
    /// [`HomeView::catalogue_said`] with `ask`.
    Catalogue {
        device: DeviceId,
        ask: u32,
        edit: crate::catalogue::Edit,
    },
    /// "Find it…" (the card's, the doctor's): a file picker for the file the add-on needs, kept, then it starts again.
    AddonFindFile(DeviceId),
    /// "Delete it": a folder of the add-ons folder SideStick won't run, by its name, to the Recycle Bin.
    DeleteAddonFolder(String),
    /// Our releases page: an add-on of another version ("check the web page for updates").
    OpenReleases,
    /// "Get add-ons…" (a zip refused): the add-ons' own releases, on our releases page.
    OpenAddonsPage,
    /// A page of the add-on's catalogue (its ⓘ: the game's docs for a category or a name), in the browser. Only an
    /// address the catalogue built from its own `docs`: an https page.
    OpenCataloguePage(String),
    /// The doctor's "Open Game Controllers": Windows' `joy.cpl`, to reset a calibration on a vJoy device.
    OpenGameControllers,
    /// The guide in the browser: a check's section (the doctor's "Open the guide"), or its home (About).
    OpenGuide(Option<sidestick_doctor::Check>),
    /// An unknown LED model asked "help us add it?", answered either way ("No thanks", "Copy", "Send by email"): never
    /// asked again on this PC (`settings.toml [doctor] led_asked`).
    LedAsked(u16, u16),
    /// A share's "Copy" (an LED model's or the report's): its text to the clipboard. `what` and `click` (the dialog's
    /// click number) are sent back with the outcome (`LedShare::copy`, `ReportView::copy`). An LED model copied is
    /// asked, never again on this PC.
    ShareCopy {
        what: ShareOf,
        click: u32,
        text: String,
    },
    /// A share's "Send by email": its text to the clipboard, then a new email in the user's mail app, to us, with
    /// this subject; no email when the copy failed. As `ShareCopy` otherwise.
    SendEmail {
        what: ShareOf,
        click: u32,
        subject: String,
        text: String,
    },
    /// A share's "Open a GitHub issue" (DESIGN.md "Releases and reporting", Reporting, point 7): its text to the clipboard, then
    /// `url` (the form, pre-filled with the version and the kind, never the text) in the browser; nothing opened when
    /// the copy failed. Never posted by the app. Its outcome comes back as "Send by email"'s.
    OpenIssue {
        what: ShareOf,
        click: u32,
        url: String,
        text: String,
    },
    /// The report's dialog opened (its `opened` number), from the crash's card or not: the controller builds its
    /// snapshot (`HomeView::report`).
    ReportOpen {
        opened: u32,
        crash: bool,
    },
    /// Text to Windows' clipboard (the doctor's "Copy path and open HidHide").
    CopyText(String),
    /// "Got it" on a device's dropouts card: cleared until it drops again.
    DoctorGotIt(DeviceId),
    /// "Got it" on a wait that keeps coming: cleared until it comes again.
    DoctorGotItWait(sidestick_core::setup::Wait),
    /// "Got it" on the "What happened" block: the crash files counted as seen, the line a gray note for this session.
    /// `live`: the block was this session's stop (every crash file so far counted as seen: a helper crashed twice);
    /// else the last session's (only its own crash file: one this session left since still shows at the next start).
    LastSessionSeen {
        live: bool,
    },
    /// "Turn vJoy on" on the "vJoy disabled" card: `vJoyConfig enable on` as admin, guarded as any vJoy change.
    TurnVjoyOn,
    /// The checkup (its dialog's "Run the checkup"), vJoy's test included. Off only, never while a linked game runs.
    RunCheckup,
    /// The checkup's dialog opened or closed: the programs running are looked at only while it shows (a linked game
    /// grays its Run).
    CheckupDialog(bool),
    /// The pretend switch (dev builds): a pretend card's helper clicked, its fault fixed once the focus is back.
    PretendHelper(sidestick_doctor::Check),
    /// The pretend switch: a pretend card fixed now (an in-app helper, or "Pretend it's fixed").
    PretendFixed(sidestick_doctor::Check),
    /// A startup choice changed on the doctor's Startup line: saved in `settings.toml`.
    Startup(Startup),
    /// A choice of the Settings overlay (DESIGN.md "Settings"): saved in `settings.toml`'s `[gui]`.
    GuiChoice(GuiChoice),
    /// This PC's default times changed in the Settings (DESIGN.md "Default times"): saved, and the lines the controller words
    /// follow. Only those changed, so a line edited by hand meanwhile stays. The GUI and the engine already do
    /// ([`crate::default_times::set`]).
    DefaultTimes(Vec<(sidestick_core::times::TimeOf, std::time::Duration)>),
    /// First run is over (its checklist passed, Continue clicked): `later`, the checkup put off.
    FirstRunDone {
        later: bool,
    },
    /// The opening words read ("Continue"): this version is kept as seen (`[gui] last_version_seen`), so they show
    /// again only on a new version.
    OpeningSeen(String),
    /// A language picked (the opening words, the footer; DESIGN.md "Settings", Language): saved as `[gui] language`,
    /// the lines the controller words follow. The GUI already shows it (`i18n::set_language`).
    Language(crate::i18n::Language),
    /// The device view looks there now (rebuilt by the controller at once).
    Look(Look),
    SwitchOn,
    /// Switch on although a required device is missing (go / no-go (c): a conscious choice).
    SwitchOnAnyway,
    /// The profile Switch on starts with (by its place in [`HomeView::profiles`]), while Off.
    SelectProfile(usize),
    /// A new, empty profile with this name, selected.
    NewProfile(String),
    /// "Export…": this profile (by its place in [`HomeView::profiles`]) as one file, where Windows' Save dialog says
    /// (DESIGN.md "Files, storage and import / export"). While Off.
    ExportProfile(usize),
    /// "A picture of yours…" in a Screen's window: Windows' Open dialog, then our copy. The answer: [`Pictures::added`].
    AddPicture,
    /// The × of a picture no profile shows: off the list.
    RemovePicture(sidestick_core::screen::OwnPicture),
    /// "+ New" › "Import…": Windows' Open dialog, then the import (its ties asked first). While Off.
    ImportProfile,
    /// The ties' window answered (the file's device → this PC's, or None: "None of them"), or cancelled (None).
    ImportTies(Option<std::collections::BTreeMap<DeviceId, Option<DeviceId>>>),
    /// Settings' "Back up everything": the whole setup zipped into Documents\SideStick backups.
    BackupSetup,
    /// Settings' "Restore…": Windows' Open dialog on the backups, then the question. While Off.
    RestoreSetup,
    /// The restore's question answered: true, the app quits and `restore-after` does it; false, nothing.
    RestoreAnswer(bool),
    /// A notification's "Show in folder": Explorer opens on that file's folder, the file selected.
    ShowFile(String),
    /// "Delete", confirmed: the profile goes, exported first (into Documents\SideStick backups) or not. While Off.
    DeleteProfile {
        index: usize,
        export: bool,
    },
    /// "Add to profile", or home's "Add all": the selected profile lists these devices (parked stacks, if any, stay
    /// parked). While Off.
    AddDevices(Vec<DeviceId>),
    /// "Add without them": the device alone, what it had in the profile gone, its own axes too. An edit, Ctrl+Z. While Off.
    AddAfresh(DeviceId),
    /// "Add to profile" with its parked stacks back: `take_parked[i]` decides [`Preview::clashes`]`[i]`.
    BringBack {
        device: DeviceId,
        take_parked: Vec<bool>,
    },
    /// "Remove from profile": its stacks parked in the profile's archive.
    RemoveDevice(DeviceId),
    /// The card's "Optional" tick (`needed`: unticked): an edit, Ctrl+Z. While Off.
    SetNeeded {
        device: DeviceId,
        needed: bool,
    },
    /// A profile edited: the whole profile as it is now, for the file it lives in. Checked, saved,
    /// and while On handed to the running engine. Only while Off or On.
    Edit {
        file: std::path::PathBuf,
        profile: Box<sidestick_core::profile::Profile>,
    },
    /// "Copy" on an inherited stack: `mode` gets a copy of the stacks `input` inherits.
    CopyStack {
        mode: ModeId,
        input: sidestick_core::input::InputRef,
    },
    /// "New" on an inherited stack: an empty stack for `input` in `mode` (it then does nothing
    /// there until actions are added).
    NewStack {
        mode: ModeId,
        input: sidestick_core::input::InputRef,
    },
    /// "Use {parent}'s stack" in the stack header's "···": `mode`'s own stack for `input` goes
    /// and the input inherits again (asked first; Ctrl+Z).
    UseParentStack {
        mode: ModeId,
        input: sidestick_core::input::InputRef,
    },
    /// "Remove" on an input its device doesn't have any more (D11): its stacks go, in every mode. An edit like any
    /// other (Off or On, Ctrl+Z).
    RemoveInput(sidestick_core::input::InputRef),
    /// An edit of one stack from the device view: add, remove, disable, reorder, an editor's result,
    /// a zone's range. Off or On, saved like any edit (Ctrl+Z).
    StackEdit {
        at: StackAt,
        edit: sidestick_core::stack_edit::StackEdit,
    },
    /// The device's setup is capturing this device's axes (DESIGN.md "The doctor" point 9, step 4; Off only): the
    /// controller's finder hands over its raw readings ([`GuiSide::take_captured`]). None: the capture ended.
    Capture(Option<DeviceId>),
    /// The device's setup applied: its axes' calibration now (Off only), written in `bindings.toml` as the file is.
    SetCalibration {
        device: DeviceId,
        calibration: sidestick_core::calibration::DeviceCalibration,
        /// Axes whose noise the capture didn't measure (H22, touched at rest): left out of the baseline.
        no_noise: Vec<sidestick_core::input::Axis>,
    },
    /// "Ignore this device" ticked or taken back on its card (H14), Off only: written in `bindings.toml`.
    SetNotUsed {
        device: DeviceId,
        not_used: bool,
    },
    /// "Buzz on each key" ticked or not on its card, On or Off: written in `bindings.toml`, followed at once.
    SetBuzz {
        device: DeviceId,
        on: bool,
    },
    /// A device's color picked on its card, On or Off (only the GUI reads it): written in `bindings.toml`.
    SetDeviceColor {
        device: DeviceId,
        color: Color,
    },
    /// "Rename…" on its card, On or Off (DESIGN.md "Device identity", Label): its name in SideStick, empty for Windows'
    /// name back; written in `bindings.toml`.
    RenameDevice {
        device: DeviceId,
        name: String,
    },
    /// "Tell them apart…" (a twin's cog, the doctor's twins card): the window opens on this device's twins; `None`: it closed
    /// (Cancel writes nothing). Off only (D19).
    TellApart(Option<DeviceId>),
    /// Its Done, Off only (D19): `bindings.toml` first, then `checkup.toml` and `health.toml`.
    TellApartDone(sidestick_core::tell_apart::Plan),
    /// A card's "One like it is plugged in": "Which device is this?" opens on the devices that may be this one; `None`: it
    /// closed (Cancel writes nothing). Off only.
    WhichDevice(Option<DeviceId>),
    /// Its Done, Off only: the plugged-in device shown is this known one, or (`None`) a new one.
    WhichDeviceDone {
        plugged: Box<sidestick_core::bindings::Fingerprint>,
        known: Option<DeviceId>,
    },
    /// "Not this device…" or "Not a new device…" on a card's cog, Off only: the pick undone, the window asks again.
    TakeBackPick(DeviceId),
    /// "Remove this device…" on its card (H26), Off only: its dialog opens (the controller works out what goes); `None`:
    /// it closed.
    ForgetAsk(Option<DeviceId>),
    /// Its Delete, Off only, with what the dialog showed: asked again when it changed meanwhile.
    Forget(std::sync::Arc<ForgetView>),
    /// An issue's three-way switch moved in the device's file (`None`: back to the middle), Off only: written in
    /// `health.toml` (DESIGN.md "Live health, its first case", point 5).
    SetHealthSwitch {
        device: DeviceId,
        axis: sidestick_core::input::Axis,
        switch: Option<sidestick_doctor::health::Switch>,
    },
    /// "Ignore its health" ticked or taken back at the foot of the device's file, Off only.
    SetHealthIgnored {
        device: DeviceId,
        ignored: bool,
    },
    /// Press to find: the controller reads the devices while this is on (the device view in
    /// front and the window focused).
    Find(bool),
    /// Ctrl+Z / Ctrl+Y on the selected profile.
    Undo,
    Redo,
    SwitchOff,
    /// The UI scale changed (Ctrl + / Ctrl -), in percent: saved in `settings.toml`.
    SaveScale(u16),
    /// "Set as default" in a new action's editor: new ones of that kind (`vjoy_button`, `key`, …) start like this,
    /// with no editor; saved in `settings.toml`.
    SaveNewStyle(String, sidestick_core::stack_edit::NewStyle),
    /// "Save as preset" in the axis editor: a new preset file with this setup, then every axis of the
    /// selected profile with exactly that setup linked to it (as `preset make`). Off or On; the link is
    /// an edit (Ctrl+Z unlinks), the file stays.
    SavePreset {
        /// Made by the editor ([`sidestick_core::preset_store::new_id`]), so its copy links it at once.
        id: sidestick_core::preset_store::PresetId,
        name: String,
        setup: sidestick_core::axis::AxisSetup,
    },
    /// The ✕ of a preset in the axis editor's "Load preset" list, confirmed: every axis using it, in every
    /// profile, keeps its own copy (marked), then its file moves to `presets\curves\deleted\`. Off or On.
    DeletePreset(sidestick_core::preset_store::PresetId),
    /// "Edit for every axis" in the axis editor (step J3b): the preset gets this setup, for every axis using it.
    /// Off or On; not in the profiles' Ctrl+Z (the editor keeps its own undo until it closes).
    EditPreset {
        id: sidestick_core::preset_store::PresetId,
        setup: sidestick_core::axis::AxisSetup,
    },
    /// A preset renamed in the axis editor: its file only, no profile (they link its ID: DESIGN.md
    /// "Identity and names", "Presets by ID"). Off or On; not in Ctrl+Z, as a delete.
    RenamePreset {
        id: sidestick_core::preset_store::PresetId,
        new: String,
    },
    /// A tip closed with "don't show this again": saved in `settings.toml`.
    TipSeen(String),
    /// Every tip again.
    ResetTips,
    /// A merge made, changed or undone (the merge dialog, T8, T9): an edit like any other (Off or On).
    Merge(MergeCommand),
    /// An axis moved by steps made, changed or deleted: an edit like any other (Off or On).
    Stepped(SteppedCommand),
    /// The mode tree editor: a mode added, renamed, moved, deleted, its color, the start mode. An edit
    /// like any other (Off or On, Ctrl+Z).
    Mode(ModeCommand),
    /// The mode tree editor's delete question opened on a mode (None: closed): the view brings its report.
    DeleteQuestion(Option<ItemId>),
    /// "Add a zone here?" in the conditions editor: a zone `name` over `low` … `high`
    /// (device space) of `axis`, in the stack driving it in `mode` (Z12). An edit of its own, at once (Ctrl+Z).
    NewZoneHere {
        mode: sidestick_core::profile::ModeId,
        axis: sidestick_core::input::InputRef,
        name: String,
        low: sidestick_core::travel::Travel,
        high: sidestick_core::travel::Travel,
    },
    /// The conditions editor closed: the zones it made (by name) that nothing reads go, as any dead zone.
    /// An edit only when one goes (Ctrl+Z).
    DropDeadZones(Vec<String>),
    /// The conditions editor's work as one Ctrl+Z: `true` as it makes its first zone,
    /// `false` as it closes; the selected profile's edits between the two become one. Not an edit itself.
    EditGroup(bool),
    /// The pre-map dialog opened, a choice changed, closed (DESIGN.md "Pre-map").
    PreMap(PreMapCommand),
    /// The Games dialog (DESIGN.md "The Games dialog").
    Games(GamesCommand),
    /// The pre-map's Do it: one edit, one Ctrl+Z (Off only, like every profile edit here).
    PreMapDo,
    /// "Read Hard instead" in go / no-go (C16): the selected profile's conditions reading the gone zone `gone`
    /// read the zone `zone`. An edit like any other (Off or On, Ctrl+Z).
    ReadInstead {
        gone: String,
        zone: String,
    },
    /// The live output window opened or closed (DESIGN.md "Live output display"): the engine hands over the
    /// outputs only while it's open.
    LiveOutput(bool),
    /// The live output window closed, moved or resized since its place was last saved: `[gui] live_window` in
    /// `settings.toml`.
    LiveWindow(sidestick_core::config::WindowPlace),
    /// The main window closed (to the tray or the app ending) somewhere else than where it opened: `[gui] main_window`
    /// in `settings.toml`.
    MainWindow(sidestick_core::config::WindowPlace),
    /// Hold inputs: let go (its orange line clicked); Hold inputs' key combination sets the link's flag itself (the app's `hold_key`).
    LetGo,
    /// The device view came to the front or left it (DESIGN.md "GUI", point 8): the axes for the live views are
    /// handed over only while it shows, never on home.
    LiveViews(bool),
    /// The LED canvas: an edit of the layout (Off or On, Ctrl+Z).
    Led(LedCommand),
    /// The LED canvas opened or closed: its LED writer runs while Off too (DESIGN.md "The LED canvas", point 9).
    LedCanvas(bool),
    /// What the canvas shows on the devices now (a blink, Find my LEDs).
    LedCover(LedCover),
    /// The title bar's slider: the cockpit's brightness, On or Off.
    Brightness(sidestick_core::brightness::Level),
    /// An app signal edited (point 17): its file written, played at once while it plays; None: back to the app's
    /// default, its file dropped ("Reset to default"). Outside the profiles' Ctrl+Z: the editor's Cancel.
    SetSignal {
        signal: sidestick_core::signal::AppSignal,
        lines: Option<Vec<sidestick_core::profile::LedLine>>,
    },
    /// "Save as preset" in the LED action editor (point 16): the `index`-th action of the stack `at` as a new LED preset
    /// of this PC, linked to it (an edit: Ctrl+Z unlinks it; the file stays, as a curve preset's).
    SaveLedPreset {
        at: sidestick_core::stack_edit::StackAt,
        index: usize,
        /// Made by the editor, so its copy links it at once.
        id: sidestick_core::preset_store::PresetId,
        name: String,
    },
    /// "Edit for all N buttons": the LED preset gets these lists and toggle (as the selected profile reads its groups),
    /// every button using it follows, in every profile. Outside the profiles' Ctrl+Z: the editor's own undo.
    EditLedPreset {
        preset: sidestick_core::led_preset::LedPreset,
    },
    /// An LED preset renamed: its file only (every link follows by its ID).
    RenameLedPreset {
        id: sidestick_core::preset_store::PresetId,
        new: String,
    },
    /// An LED preset's ✕, confirmed: each button using it keeps its steps as its own marked copy, in every profile;
    /// its file goes to `presets\leds\deleted\`.
    DeleteLedPreset(sidestick_core::preset_store::PresetId),
    /// "Save as preset" in a condition's light editor (DESIGN.md "A condition's light"): these lines (as the selected
    /// profile reads its groups) as a new LED preset of this PC, its "Press" list only. Only the file: the editor links
    /// its light to it, sent with the conditions at Done.
    SaveLightPreset {
        id: sidestick_core::preset_store::PresetId,
        name: String,
        lines: Vec<sidestick_core::profile::LedLine>,
    },
    /// "Save as preset" in the macro editor (point 9): the `index`-th action of the stack `at` as a new macro preset of
    /// this PC, linked to it (an edit: Ctrl+Z unlinks it; the file stays).
    SaveMacroPreset {
        at: sidestick_core::stack_edit::StackAt,
        index: usize,
        /// Made by the editor, so its copy links it at once.
        id: sidestick_core::preset_store::PresetId,
        name: String,
    },
    /// "Edit for all N buttons": the macro preset gets these steps, every button using it follows, in every profile.
    /// Outside the profiles' Ctrl+Z: the editor's own undo.
    EditMacroPreset {
        id: sidestick_core::preset_store::PresetId,
        steps: sidestick_core::macros::Macro,
    },
    /// A macro preset renamed: its file only (every link follows by its ID).
    RenameMacroPreset {
        id: sidestick_core::preset_store::PresetId,
        new: String,
    },
    /// A macro preset's ✕, confirmed: each button using it keeps its steps as its own marked copy, in every profile;
    /// its file goes to the `deleted` folder.
    DeleteMacroPreset(sidestick_core::preset_store::PresetId),
    /// "Save as preset" in a saturation's window: the `index`-th action of the stack `at` as a new saturation preset of this PC,
    /// linked to it (an edit: Ctrl+Z unlinks it; the file stays).
    SaveSaturationPreset {
        at: sidestick_core::stack_edit::StackAt,
        index: usize,
        /// Made by the editor, so its copy links it at once.
        id: sidestick_core::preset_store::PresetId,
        name: String,
    },
    /// "Edit for all N axes": the saturation preset gets this maximum, in every profile. Outside the profiles' Ctrl+Z.
    EditSaturationPreset {
        id: sidestick_core::preset_store::PresetId,
        max: u8,
    },
    /// A saturation preset renamed: its file only (every link follows by its ID).
    RenameSaturationPreset {
        id: sidestick_core::preset_store::PresetId,
        new: String,
    },
    /// A saturation preset's ✕, confirmed: each axis using it keeps its maximum as its own marked copy, in every profile.
    DeleteSaturationPreset(sidestick_core::preset_store::PresetId),
}

/// What vJoy holds, for the live output window (DESIGN.md "Live output display"): the vJoy devices the active
/// profile drives, in number order. Handed over ~60 times a second while it changes, only while the window is open.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LiveOutput {
    pub devices: Vec<LiveDevice>,
    /// The keyboard and mouse, when the active profile sends keys or mouse buttons.
    pub keys: Option<LiveKeys>,
}

/// The keyboard card: what the profile holds down now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LiveKeys {
    /// The keys and combinations held.
    pub keys: Vec<sidestick_core::keys::KeyCombo>,
    pub mouse: Vec<MouseButton>,
    /// Sent to Windows: false while the profile's game isn't in front (held, not sent).
    pub sent: bool,
}

/// One vJoy device as vJoy holds it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LiveDevice {
    pub vjoy: u8,
    /// The axes the active profile drives (only those, to save room), in vJoy's order.
    pub axes: Vec<LiveAxis>,
    /// The buttons pressed, in number order.
    pub buttons: Vec<u16>,
    /// The hats not centered, in number order.
    pub hats: Vec<(u8, sidestick_core::input::HatValue)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiveAxis {
    pub axis: sidestick_core::input::Axis,
    /// -1.0 ..= 1.0, from the raw value.
    pub value: f64,
    /// Where Off leaves it, as `value`: its calibration's, not always what `one_sided` suggests (a throttle with a curve drawn
    /// on centered).
    pub rest: f64,
    /// One-sided (every axis action on it is): shown 0 … 100 %, filled from the left.
    pub one_sided: bool,
    /// Its number's, so each click of a knob moving it shows ([`sidestick_core::profile::Profile::axis_decimals`]).
    pub decimals: u8,
}

/// The live mix (DESIGN.md "Live output display", points 3 and 4): the mode layers and, per vJoy device, the real
/// devices driving it in the active modes. Handed over only at a mode switch (and when the window opens), never
/// per update.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LiveMix {
    /// The active modes, base first, then each temporary mode over it (empty: a profile without modes).
    pub layers: Vec<LiveLayer>,
    /// The game state's config in charge, if one is (IDEAS.md "The game state layer"): the Game states tab lights it,
    /// home's status line names it.
    pub game_state: Option<LiveLayer>,
    /// The modes a stack is looked for in now, first match wins (the engine's order), by hidden ID: the device view
    /// follows it while On (live views step 5).
    pub order: Vec<ItemId>,
    /// Per vJoy device: the real devices driving it, in the bindings' order (a merge shows its real devices).
    pub drivers: std::collections::BTreeMap<u8, Vec<LiveDriver>>,
    /// Per vJoy output (axis, button, hat), where it's driven from in the active modes: the stack's mode and its real
    /// input (a merge's first source, a zone's axis). Ctrl + click on it jumps there.
    pub places: std::collections::BTreeMap<
        sidestick_core::output::Output,
        (
            sidestick_core::profile::ModeId,
            sidestick_core::input::InputRef,
        ),
    >,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveLayer {
    /// Its hidden ID (the device view's mode tree lights it).
    pub key: ItemId,
    pub name: String,
    pub color: sidestick_core::led::Color,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveDriver {
    pub label: String,
    /// The device, for its color as home has it now (picked while On: the engine's copy is from Switch on).
    pub device: DeviceId,
    /// Its device's color, as on its card.
    pub color: Color,
}

/// The mix with each driver in its device's color as home has it (`colors`), when one differs: `None` when none does.
pub fn recolored(mix: &LiveMix, colors: &[(DeviceId, Color)]) -> Option<LiveMix> {
    let now = |d: &LiveDriver| {
        colors
            .iter()
            .find(|(id, _)| *id == d.device)
            .map(|(_, c)| *c)
    };
    let stale = (mix.drivers.values().flatten()).any(|d| now(d).is_some_and(|c| c != d.color));
    stale.then(|| {
        let mut mix = mix.clone();
        for d in mix.drivers.values_mut().flatten() {
            if let Some(c) = now(d) {
                d.color = c;
            }
        }
        mix
    })
}

impl LiveDevice {
    /// As vJoy holds it once Off: every axis at its rest, nothing
    /// pressed (DESIGN.md "Live output display", point 5: Off really lets go).
    pub fn neutral(&self) -> Self {
        Self {
            vjoy: self.vjoy,
            axes: self
                .axes
                .iter()
                .map(|a| LiveAxis {
                    value: a.rest,
                    ..*a
                })
                .collect(),
            buttons: Vec::new(),
            hats: Vec::new(),
        }
    }
}

impl Command {
    /// An edit of a profile or a preset: made only while Off or On, refused with a word while switching (it fell through without one).
    pub fn is_edit(&self) -> bool {
        matches!(
            self,
            Self::Edit { .. }
                | Self::CopyStack { .. }
                | Self::NewStack { .. }
                | Self::UseParentStack { .. }
                | Self::RemoveInput(_)
                | Self::StackEdit { .. }
                | Self::Undo
                | Self::Redo
                | Self::SavePreset { .. }
                | Self::DeletePreset(_)
                | Self::EditPreset { .. }
                | Self::RenamePreset { .. }
                | Self::SaveLedPreset { .. }
                | Self::SaveLightPreset { .. }
                | Self::EditLedPreset { .. }
                | Self::RenameLedPreset { .. }
                | Self::DeleteLedPreset(_)
                | Self::SaveMacroPreset { .. }
                | Self::EditMacroPreset { .. }
                | Self::RenameMacroPreset { .. }
                | Self::DeleteMacroPreset(_)
                | Self::SaveSaturationPreset { .. }
                | Self::EditSaturationPreset { .. }
                | Self::RenameSaturationPreset { .. }
                | Self::DeleteSaturationPreset(_)
                | Self::Merge(_)
                | Self::Stepped(_)
                | Self::Led(_)
                | Self::SetCalibration { .. }
                | Self::SetNotUsed { .. }
                | Self::SetBuzz { .. }
                | Self::SetDeviceColor { .. }
                | Self::RenameDevice { .. }
                | Self::TellApartDone(_)
                | Self::WhichDeviceDone { .. }
                | Self::TakeBackPick(_)
                | Self::Forget(_)
                | Self::ReadInstead { .. }
                | Self::NewZoneHere { .. }
                | Self::DropDeadZones(_)
                | Self::PreMapDo
                | Self::Games(
                    GamesCommand::Link(_)
                        | GamesCommand::Unlink(_)
                        | GamesCommand::Generalize(Some(_))
                )
        )
    }
}

/// One raw reading of the device being captured: when (the finder's clock, only ever compared), which axis, its value
/// (-1 … 1, before any calibration).
pub type CaptureSample = (std::time::Duration, sidestick_core::input::Axis, f64);

/// A notice and when it came.
#[derive(Debug, Clone)]
pub struct Timed {
    pub at: SystemTime,
    pub notice: Notice,
}

/// What the engine side holds: it stores views and the state, sends notices. Cheap to clone (shared).
#[derive(Debug, Clone)]
pub struct EngineSide {
    shared: Arc<Shared>,
    notices: Sender<Timed>,
}

/// What the GUI side holds: it loads, receives notices, sends commands.
#[derive(Debug)]
pub struct GuiSide {
    shared: Arc<Shared>,
    pub notices: Receiver<Timed>,
    pub commands: Sender<Command>,
}

/// An input pressed or moved, for press to find: numbered, so the GUI sees each one once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Touch {
    pub n: u64,
    pub device: DeviceId,
    pub control: Control,
    pub at: Instant,
}

/// How many touches are kept for the window: two frames' worth of a click with several buttons, and room.
const TOUCHES: usize = 8;

/// A finger that landed on a strip's part, for a Screen's "Show on" alone: the strip's axis is touched once it has moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Landing {
    pub n: u64,
    pub on: sidestick_core::screen::DeviceScreen,
}

/// How the engine side wakes the GUI up (egui's `request_repaint`), set by the GUI each time a window opens: a
/// window that crashed is replaced by a new one, with its own context (DESIGN.md "Views and navigation" point 4,
/// "The app lives in the tray"). A pointer load to wake, never a wait.
#[derive(Default)]
struct Waker(arc_swap::ArcSwapOption<Box<dyn Fn() + Send + Sync>>);

impl Waker {
    fn set(&self, wake: Box<dyn Fn() + Send + Sync>) {
        self.0.store(Some(Arc::new(wake)));
    }

    fn wake(&self) {
        if let Some(wake) = self.0.load().as_ref() {
            wake();
        }
    }
}

impl std::fmt::Debug for Waker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Waker")
    }
}

#[derive(Debug, Default)]
struct Shared {
    view: ArcSwap<EngineView>,
    home: ArcSwap<HomeView>,
    /// The controller showed its first home (its first device scan): the GUI's loading screen ends.
    home_ready: std::sync::atomic::AtomicBool,
    /// The launch's waiter, until home.
    launch: ArcSwap<LaunchView>,
    device: ArcSwap<DeviceView>,
    state: ArcSwap<(EngineState, Option<String>)>,
    /// The live edits for the engine, the latest per profile file (each is a whole profile), taken at its next
    /// update. Per file: the Games dialog moving a game edits two profiles at once.
    edit: arc_swap::ArcSwapOption<Vec<Arc<LiveEdit>>>,
    /// Notices the GUI hands the running engine to say its way: the console line and, in game, the sound (the
    /// window crashed, the app stopping after too many crashes). Taken at its next update.
    said: arc_swap::ArcSwapOption<Vec<Notice>>,
    /// The add-ons the user asked to start again ("Start it again"), taken at its next update.
    start_again: arc_swap::ArcSwapOption<Vec<DeviceId>>,
    /// The "+ Add…" form's name to ask of each add-on (None: forget it), the latest per add-on, taken at its next update.
    tries: arc_swap::ArcSwapOption<
        std::collections::BTreeMap<DeviceId, Option<sidestick_core::game::typed::TypedName>>,
    >,
    /// "Try it"'s numbers to send, in order, taken at its next update.
    own_tries: arc_swap::ArcSwapOption<Vec<OwnTry>>,
    /// The last inputs touched, the latest last (press to find).
    touch: arc_swap::ArcSwap<Vec<Touch>>,
    touches: std::sync::atomic::AtomicU64,
    /// The last finger to land on a strip, numbered as the touches.
    landing: arc_swap::ArcSwapOption<Landing>,
    /// Press to find while On (App states, part 5): the running engine reports touches from its own readings.
    find: std::sync::atomic::AtomicBool,
    /// The live output window is open: the running engine hands over what vJoy holds.
    live: std::sync::atomic::AtomicBool,
    /// The device view is in front: the live views get the axes (the engine while On, the finder while Off).
    views: std::sync::atomic::AtomicBool,
    /// Hold inputs (DESIGN.md "Hold inputs"): the GUI wants every axis held; the engine lets go by itself on a
    /// profile switch, the controller on switching off, the GUI going to the tray.
    hold: std::sync::atomic::AtomicBool,
    /// Hold inputs' key combination as shown ("Ctrl+Shift+A"), set by the app when it registers it.
    hold_key: ArcSwap<String>,
    /// What the LED canvas covers on the devices, numbered: the running engine hands each new one to its LED thread
    /// (the controller's own while Off: one LED writer, DESIGN.md "The LED canvas", point 9).
    led_cover: ArcSwap<(u64, LedCover)>,
    /// The cockpit's brightness (DESIGN.md "Brightness"), 1 to 10; 0: no device on this PC can follow, nothing offered.
    brightness: std::sync::atomic::AtomicU8,
    /// The bindings after an edit of the device's own colors, numbered: the running engine takes their LED baseline.
    led_bindings: ArcSwap<(u64, Option<sidestick_core::bindings::Bindings>)>,
    /// The app signals after an edit (point 17), numbered: the running engine plays the new lines.
    led_signals: ArcSwap<(u64, Option<sidestick_core::signal::Signals>)>,
    /// What vJoy holds, as last handed over (kept once Off: the window shows it neutral).
    outputs: ArcSwap<LiveOutput>,
    /// The mode layers and each vJoy device's drivers, as last handed over (at a mode switch).
    mix: ArcSwap<LiveMix>,
    /// The live views' axes and zones, as last handed over.
    inputs: ArcSwap<LiveInputs>,
    /// The device being captured by the device's setup (the finder reads it raw), and its readings since last taken.
    capture: std::sync::Mutex<(Option<DeviceId>, Vec<CaptureSample>)>,
    /// A "Capture again" for some axes: those (empty: every axis), set before the move it goes with, for the finder's
    /// record of it (`sidestick_core::capture_keep::ONLY`).
    capture_only: std::sync::Mutex<Vec<sidestick_core::input::Axis>>,
    /// The capture's move (1 to 4; 5 the results, 0 none), for the finder's record of it (the readings' file).
    capture_phase: std::sync::atomic::AtomicU8,
    /// Hands off's try (the setup starts it again after a touch), for the finder's measure to start again with it.
    capture_round: std::sync::atomic::AtomicU32,
    /// A device's setup is open in the window (H15): the controller refuses Switch on, whoever asks.
    setup_open: std::sync::atomic::AtomicBool,
    waker: Waker,
    /// Wakes the live output window. An immediate viewport (it's drawn inside the main window's frame, DESIGN.md "Live
    /// output display"): the main window is redrawn with it, one frame for both.
    live_waker: Waker,
    /// When each's last shown change went, while its exact hand-over waits for the move to stop ([`crate::handover`]).
    outputs_settle: std::sync::Mutex<Option<crate::handover::Armed>>,
    inputs_settle: std::sync::Mutex<Option<crate::handover::Armed>>,
    /// With the frame trace on: each one's last shown hand-over ([`EngineSide::woke_at_rest`]).
    outputs_rest: std::sync::Mutex<Option<std::time::Instant>>,
    inputs_rest: std::sync::Mutex<Option<std::time::Instant>>,
    /// Called when the state becomes Off: a window in the tray draws nothing, so it can't see it by itself.
    when_off: Waker,
    /// The window's own watchers (its redraw delay, how it draws), for the session log.
    watch: Arc<crate::watch::Watch>,
}

/// The link between the engine and the GUI. Returns the engine's side, the GUI's side and the commands' receiver
/// (for the controller that starts and stops the engine).
pub fn link() -> (EngineSide, GuiSide, Receiver<Command>) {
    let shared = Arc::new(Shared::default());
    let (notices_tx, notices_rx) = mpsc::channel();
    let (commands_tx, commands_rx) = mpsc::channel();
    (
        EngineSide {
            shared: Arc::clone(&shared),
            notices: notices_tx,
        },
        GuiSide {
            shared,
            notices: notices_rx,
            commands: commands_tx,
        },
        commands_rx,
    )
}

/// A profile edited while On: the file it's saved to (which of the engine's profiles) and the profile.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveEdit {
    pub file: std::path::PathBuf,
    pub profile: sidestick_core::profile::Profile,
}

impl EngineSide {
    /// The window's own watchers: the session log takes their numbers and lines.
    pub fn watch(&self) -> &crate::watch::Watch {
        &self.shared.watch
    }

    /// The mix the engine handed over last (the controller builds the device view on its order while following).
    pub fn mix(&self) -> Arc<LiveMix> {
        self.shared.mix.load_full()
    }

    /// The controller hands an edited profile to the running engine (a pointer swap; a newer one replaces one
    /// not taken yet).
    pub fn hand_over(&self, edit: LiveEdit) {
        let edit = Arc::new(edit);
        self.shared.edit.rcu(|now| {
            let mut edits: Vec<Arc<LiveEdit>> = (now.as_deref().into_iter().flatten())
                .filter(|e| e.file != edit.file)
                .cloned()
                .collect();
            edits.push(edit.clone());
            Some(Arc::new(edits))
        });
    }

    /// The notices the GUI handed over since the last call, oldest first (a pointer swap, never a wait).
    pub fn take_said(&self) -> Vec<Notice> {
        (self.shared.said.swap(None)).map_or_else(Vec::new, |n| n.as_ref().clone())
    }

    /// The controller asks the running engine to start an add-on again (a pointer swap).
    pub fn ask_start_again(&self, device: DeviceId) {
        self.shared.start_again.rcu(|now| {
            let mut list: Vec<DeviceId> = now.as_deref().cloned().unwrap_or_default();
            list.push(device);
            Some(Arc::new(list))
        });
    }

    /// The controller asks the running engine's add-on to try the form's name (a pointer swap; the latest per add-on wins).
    pub fn ask_try(&self, device: DeviceId, def: Option<sidestick_core::game::typed::TypedName>) {
        self.shared.tries.rcu(|now| {
            let mut map = now.as_deref().cloned().unwrap_or_default();
            map.insert(device, def.clone());
            Some(Arc::new(map))
        });
    }

    /// The controller asks the running engine's add-on to send one number to a value of the user's own ("Try it").
    pub fn ask_own_try(
        &self,
        device: DeviceId,
        name: &str,
        to: sidestick_core::game::value::Amount,
    ) {
        self.shared.own_tries.rcu(|now| {
            let mut list = now.as_deref().cloned().unwrap_or_default();
            list.push((device, name.to_string(), to));
            Some(Arc::new(list))
        });
    }

    /// "Try it"'s numbers since the last call (a pointer swap, never a wait).
    pub fn take_own_tries(&self) -> Vec<OwnTry> {
        (self.shared.own_tries.swap(None)).map_or_else(Vec::new, |l| l.as_ref().clone())
    }

    /// The names to try since the last call, per add-on (a pointer swap, never a wait).
    pub fn take_tries(&self) -> Vec<(DeviceId, Option<sidestick_core::game::typed::TypedName>)> {
        (self.shared.tries.swap(None))
            .map_or_else(Vec::new, |m| m.as_ref().clone().into_iter().collect())
    }

    /// The add-ons to start again since the last call (a pointer swap, never a wait).
    pub fn take_start_again(&self) -> Vec<DeviceId> {
        (self.shared.start_again.swap(None)).map_or_else(Vec::new, |l| l.as_ref().clone())
    }

    /// The engine takes the latest edits, one per profile, if any (a pointer swap, never a wait).
    pub fn take_edits(&self) -> Vec<Arc<LiveEdit>> {
        (self.shared.edit.swap(None)).map_or_else(Vec::new, |e| e.as_ref().clone())
    }

    /// The cockpit's brightness now (the controller, each turn); None: no device can follow. Woken only when it changed.
    pub fn show_brightness(&self, level: Option<sidestick_core::brightness::Level>) {
        let n = level.map_or(0, |l| l.get());
        let old = (self.shared.brightness).swap(n, std::sync::atomic::Ordering::Relaxed);
        if old != n {
            self.shared.waker.wake();
        }
    }

    /// A new view: only a pointer swap, never a wait.
    pub fn show(&self, view: EngineView) {
        self.shared.view.store(Arc::new(view));
    }

    /// The state, and why it's Off when the engine stopped by itself (its error, in the CLI's English: the GUI
    /// shows it as a detail under a translated line).
    pub fn set_state(&self, state: EngineState, why: Option<String>) {
        self.shared.state.store(Arc::new((state, why)));
        if state == EngineState::Off {
            // An edit or a sound handed over as the engine stopped by itself, never taken: dropped, or the next
            // engine would apply that older edit over the file it reads. Off is only set once the
            // engine thread has ended, so nothing takes them meanwhile.
            self.shared.edit.store(None);
            self.shared.said.store(None);
            // A Switch on starts its add-ons afresh: the form asks again then.
            self.shared.tries.store(None);
            self.show(EngineView::default());
            self.shared.when_off.wake();
        }
    }

    /// A new home view (the controller's).
    pub fn show_home(&self, home: HomeView) {
        let colors: Vec<(DeviceId, Color)> = home.cards.iter().map(|c| (c.id, c.color)).collect();
        let restarting = home.restarting;
        self.shared.home.store(Arc::new(home));
        // A minimized window looks at nothing by itself: it has to close now.
        if restarting {
            self.shared.waker.wake();
        }
        // A device's color picked on its card while On: the live output's drivers take it at once.
        let mix = self.shared.mix.load_full();
        if let Some(mix) = recolored(&mix, &colors) {
            self.shared.mix.store(Arc::new(mix));
            self.shared.live_waker.wake();
        }
        (self.shared.home_ready).store(true, std::sync::atomic::Ordering::Release);
    }

    /// The launch's waiter, as it fills (the controller's; a pointer swap). The window draws it every frame while it
    /// shows, so no wake.
    pub fn show_launch(&self, view: LaunchView) {
        self.shared.launch.store(Arc::new(view));
    }

    /// A new device view (the controller's).
    pub fn show_device(&self, view: DeviceView) {
        self.shared.device.store(Arc::new(view));
    }

    /// Press to find while On: the controller asks the running engine to report touches
    /// from the readings it has anyway (no second reader of the devices), or to stop.
    pub fn want_find(&self, on: bool) {
        self.shared
            .find
            .store(on, std::sync::atomic::Ordering::Relaxed);
    }

    /// Whether the running engine should report touches (read once per update).
    pub fn finding(&self) -> bool {
        self.shared.find.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The live output window opened or closed (the controller's).
    pub fn want_live(&self, on: bool) {
        self.shared
            .live
            .store(on, std::sync::atomic::Ordering::Relaxed);
    }

    /// Whether the running engine should hand over the outputs (read once per update).
    pub fn live_wanted(&self) -> bool {
        self.shared.live.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The device's setup started or ended a capture (the controller's): what's still waiting is dropped.
    pub fn want_capture(&self, device: Option<DeviceId>) {
        if let Ok(mut c) = self.shared.capture.lock() {
            *c = (device, Vec::new());
        }
    }

    /// A device's setup is open in the window (H15): no Switch on, every way in (the tray, a hotkey, `--on`).
    pub fn setup_open(&self) -> bool {
        self.shared
            .setup_open
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The capture's move as the GUI shows it (1 to 4, 5 the results, 0 none).
    pub fn capture_phase(&self) -> u8 {
        self.shared
            .capture_phase
            .load(std::sync::atomic::Ordering::Acquire)
    }

    /// The axes of a "Capture again" for some (empty: every axis), as the move last read set them.
    pub fn capture_only(&self) -> Vec<sidestick_core::input::Axis> {
        (self.shared.capture_only.lock()).map_or_else(|_| Vec::new(), |o| o.clone())
    }

    /// Hands off's try, as the setup last set it.
    pub fn capture_round(&self) -> u32 {
        self.shared
            .capture_round
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The device being captured, if any (the finder reads it at each poll).
    pub fn capturing(&self) -> Option<DeviceId> {
        self.shared.capture.lock().ok().and_then(|c| c.0)
    }

    /// The captured device's raw readings, for the GUI. No wake-up: the setup redraws every 33 ms while it captures
    /// (a wake on every 4 ms poll made ~250 redraws a second).
    pub fn captured(&self, samples: impl IntoIterator<Item = CaptureSample>) {
        if let Ok(mut c) = self.shared.capture.lock()
            && c.0.is_some()
        {
            c.1.extend(samples);
        }
    }

    /// The device view opened or closed (the controller's).
    pub fn want_views(&self, on: bool) {
        self.shared
            .views
            .store(on, std::sync::atomic::Ordering::Relaxed);
    }

    /// Whether the live views want the axes: the device view is in front (read once per update).
    pub fn views_wanted(&self) -> bool {
        self.shared.views.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The LED canvas's cover, for the running engine (the controller sets it, Off or On).
    pub fn cover_leds(&self, cover: LedCover) {
        let n = self.shared.led_cover.load().0 + 1;
        self.shared.led_cover.store(Arc::new((n, cover)));
    }

    /// The cover, when it changed since `seen` (read once per update: a pointer load).
    pub fn led_cover_after(&self, seen: u64) -> Option<Arc<(u64, LedCover)>> {
        // The number compared on a guard; the Arc cloned only when it changed.
        let c = self.shared.led_cover.load();
        (c.0 != seen).then(|| arc_swap::Guard::into_inner(c))
    }

    /// The bindings changed their LED baseline (the device's own colors edited): for the running engine's LED thread.
    pub fn new_led_baseline(&self, bindings: sidestick_core::bindings::Bindings) {
        let n = self.shared.led_bindings.load().0 + 1;
        self.shared
            .led_bindings
            .store(Arc::new((n, Some(bindings))));
    }

    /// The bindings, when their LED baseline changed since `seen` (read once per update: a pointer load).
    pub fn led_baseline_after(
        &self,
        seen: u64,
    ) -> Option<Arc<(u64, Option<sidestick_core::bindings::Bindings>)>> {
        let b = self.shared.led_bindings.load();
        (b.0 != seen).then(|| arc_swap::Guard::into_inner(b))
    }

    /// The app signals edited (point 17): for the running engine, played at once while one is on.
    pub fn new_led_signals(&self, signals: sidestick_core::signal::Signals) {
        let n = self.shared.led_signals.load().0 + 1;
        self.shared.led_signals.store(Arc::new((n, Some(signals))));
    }

    /// The app signals, when they changed since `seen` (read once per update: a pointer load).
    pub fn led_signals_after(
        &self,
        seen: u64,
    ) -> Option<Arc<(u64, Option<sidestick_core::signal::Signals>)>> {
        let s = self.shared.led_signals.load();
        (s.0 != seen).then(|| arc_swap::Guard::into_inner(s))
    }

    /// Whether the GUI wants the inputs held (read once per update).
    pub fn hold_wanted(&self) -> bool {
        self.shared.hold.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Hold inputs' key combination pressed (DESIGN.md "Hold inputs"): held or let go, the windows woken up to show
    /// it. True when the inputs are held now.
    pub fn toggle_hold(&self) -> bool {
        let held = !self
            .shared
            .hold
            .fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
        for waker in [&self.shared.waker, &self.shared.live_waker] {
            waker.wake();
        }
        held
    }

    /// Hold inputs' key combination as the user sees it ("Ctrl+Shift+Q" on AZERTY), for the GUI's words.
    pub fn set_hold_key(&self, shown: String) {
        self.shared.hold_key.store(Arc::new(shown));
    }

    /// Let go by itself (a profile switch, switching off): the GUI's orange line goes.
    pub fn let_go(&self) {
        if self
            .shared
            .hold
            .swap(false, std::sync::atomic::Ordering::Relaxed)
        {
            self.shared.waker.wake();
        }
    }

    /// What vJoy holds now (a pointer swap), the GUI woken up to draw it.
    pub fn show_outputs(&self, outputs: LiveOutput) {
        self.shared.outputs.store(Arc::new(outputs));
        self.shared.live_waker.wake();
    }

    /// What vJoy holds now, handed over only when the window would show a change ([`crate::handover`]): the live
    /// output's tick, ~60 times a second. True when it was.
    pub fn offer_outputs(&self, outputs: LiveOutput, steps: &crate::handover::Steps) -> bool {
        let old = self.shared.outputs.load();
        let change = crate::handover::outputs(&old, &outputs, steps);
        if change == crate::handover::Change::Shown && self.woke_at_rest(&self.shared.outputs_rest)
        {
            crate::log(&format!(
                "hand-over from rest, live output: {}",
                crate::handover::why_outputs(&old, &outputs, steps)
            ));
        }
        let send = self.settle(&self.shared.outputs_settle, change);
        if send {
            self.show_outputs(outputs);
        }
        send
    }

    /// The live views' axes and zones, handed over only when a view would show a change ([`crate::handover`]).
    /// True when they were.
    pub fn offer_inputs(&self, inputs: LiveInputs, steps: &crate::handover::Steps) -> bool {
        let old = self.shared.inputs.load();
        let change = crate::handover::inputs(&old, &inputs, steps);
        if change == crate::handover::Change::Shown && self.woke_at_rest(&self.shared.inputs_rest) {
            crate::log(&format!(
                "hand-over from rest, live views: {}",
                crate::handover::why_inputs(&old, &inputs, steps)
            ));
        }
        let send = self.settle(&self.shared.inputs_settle, change);
        if send {
            self.show_inputs(inputs);
        }
        send
    }

    /// With the frame trace on: a shown hand-over after half a second without one (what wakes the GUI at rest, for the
    /// trace's reader). Off: false, nothing kept.
    fn woke_at_rest(&self, last: &std::sync::Mutex<Option<std::time::Instant>>) -> bool {
        if !self.shared.watch.trace.is_on() {
            return false;
        }
        let now = std::time::Instant::now();
        let Ok(mut last) = last.lock() else {
            return false;
        };
        let rest =
            last.is_none_or(|t| now.duration_since(t) >= std::time::Duration::from_millis(500));
        *last = Some(now);
        rest
    }

    fn settle(
        &self,
        armed: &std::sync::Mutex<Option<crate::handover::Armed>>,
        change: crate::handover::Change,
    ) -> bool {
        // One writer at a time (the engine On, the finder Off): a wait of a moment at most, when they swap at the
        // switch.
        let Ok(mut armed) = armed.lock() else {
            return change == crate::handover::Change::Shown;
        };
        let (send, after) = crate::handover::decide(change, *armed, std::time::Instant::now());
        *armed = after;
        send
    }

    /// The mode layers and the drivers (at a mode switch, and when the window opens): the window woken up.
    pub fn show_mix(&self, mix: LiveMix) {
        let home = self.shared.home.load_full();
        let colors: Vec<(DeviceId, Color)> = home.cards.iter().map(|c| (c.id, c.color)).collect();
        let mix = recolored(&mix, &colors).unwrap_or(mix);
        self.shared.mix.store(Arc::new(mix));
        self.shared.live_waker.wake();
    }

    /// An input pressed or moved (press to find): the GUI sees the latest, woken up at once.
    pub fn touched(&self, device: DeviceId, control: Control) {
        let n = self
            .shared
            .touches
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1;
        let mut last = self.shared.touch.load().as_ref().clone();
        if last.len() == TOUCHES {
            last.remove(0);
        }
        last.push(Touch {
            n,
            device,
            control,
            at: Instant::now(),
        });
        self.shared.touch.store(Arc::new(last));
        self.shared.waker.wake();
    }

    /// A finger landed on a strip's part.
    pub fn landed(&self, device: DeviceId, screen: sidestick_core::screen::ScreenId) {
        let touches = &self.shared.touches;
        let n = touches.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        let on = sidestick_core::screen::DeviceScreen { device, screen };
        self.shared.landing.store(Some(Arc::new(Landing { n, on })));
        self.shared.waker.wake();
    }

    /// The live views' axes and zones (a pointer swap), the GUI woken up to draw them.
    pub fn show_inputs(&self, inputs: LiveInputs) {
        self.shared.inputs.store(Arc::new(inputs));
        self.shared.waker.wake();
    }

    /// The state as the GUI sees it (for the controller).
    pub fn state(&self) -> EngineState {
        self.shared.state.load().0
    }

    /// The engine's last view (for the controller, which builds home from it while On).
    pub fn current_view(&self) -> Arc<EngineView> {
        self.shared.view.load_full()
    }

    /// A notice for the GUI (never waits; dropped if the GUI is gone).
    pub fn notice(&self, notice: Notice) {
        let _ = self.notices.send(Timed {
            at: SystemTime::now(),
            notice,
        });
    }
}

impl GuiSide {
    /// The cockpit's brightness (DESIGN.md "Brightness"); None: no device on this PC can follow, so no sun.
    pub fn brightness(&self) -> Option<sidestick_core::brightness::Level> {
        let n = (self.shared.brightness).load(std::sync::atomic::Ordering::Relaxed);
        (n > 0).then(|| n.into())
    }

    /// A device's setup open or not (the window, each frame).
    pub fn set_setup_open(&self, open: bool) {
        self.shared
            .setup_open
            .store(open, std::sync::atomic::Ordering::Relaxed);
    }

    /// The capture's move shown now (the device's setup, each frame) and, for a "Capture again" of some axes, those
    /// (empty: every axis): the finder records them with the readings. The axes first, so a finder that sees the
    /// move sees them too.
    pub fn set_capture_phase(&self, phase: u8, only: &[sidestick_core::input::Axis]) {
        if let Ok(mut o) = self.shared.capture_only.lock()
            && o.as_slice() != only
        {
            *o = only.to_vec();
        }
        self.shared
            .capture_phase
            .store(phase, std::sync::atomic::Ordering::Release);
    }

    /// Hands off started again (after a touch): its try.
    pub fn set_capture_round(&self, round: u32) {
        self.shared
            .capture_round
            .store(round, std::sync::atomic::Ordering::Relaxed);
    }

    /// The captured device's readings since last taken (the device's setup, each frame).
    pub fn take_captured(&self) -> Vec<CaptureSample> {
        self.shared
            .capture
            .lock()
            .map(|mut c| std::mem::take(&mut c.1))
            .unwrap_or_default()
    }

    /// The window's own watchers, which the window feeds.
    pub fn watch(&self) -> &crate::watch::Watch {
        &self.shared.watch
    }

    /// Hold inputs on or off (DESIGN.md "Hold inputs"): the engine follows at its next update.
    pub fn hold(&self, on: bool) {
        self.shared
            .hold
            .store(on, std::sync::atomic::Ordering::Relaxed);
    }

    /// Hold inputs' key combination as the user sees it; the default until the app says.
    pub fn hold_key(&self) -> String {
        let key = self.shared.hold_key.load();
        if key.is_empty() {
            sidestick_core::hold_key::DEFAULT.to_string()
        } else {
            key.as_ref().clone()
        }
    }

    /// The inputs are held: the orange line in the header, "Edge here" in the zone panel.
    pub fn held(&self) -> bool {
        self.shared.hold.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn view(&self) -> Arc<EngineView> {
        self.shared.view.load_full()
    }

    pub fn home(&self) -> Arc<HomeView> {
        self.shared.home.load_full()
    }

    /// Home holds the controller's first scan (until then, the loading screen).
    pub fn home_ready(&self) -> bool {
        (self.shared.home_ready).load(std::sync::atomic::Ordering::Acquire)
    }

    /// The launch's waiter as the controller last said it.
    pub fn launch(&self) -> Arc<LaunchView> {
        self.shared.launch.load_full()
    }

    pub fn device(&self) -> Arc<DeviceView> {
        self.shared.device.load_full()
    }

    pub fn state(&self) -> (EngineState, Option<String>) {
        let s = self.shared.state.load();
        (s.0, s.1.clone())
    }

    /// What vJoy holds, as last handed over (the live output window).
    pub fn outputs(&self) -> Arc<LiveOutput> {
        self.shared.outputs.load_full()
    }

    /// The live views' axes and zones, as last handed over.
    pub fn inputs(&self) -> Arc<LiveInputs> {
        self.shared.inputs.load_full()
    }

    /// The last input touched (press to find), if any.
    pub fn touch(&self) -> Option<Touch> {
        self.shared.touch.load().last().copied()
    }

    /// The last inputs touched, the latest last: an editor's Ctrl + press sees every button of one click.
    pub fn touches(&self) -> Arc<Vec<Touch>> {
        self.shared.touch.load_full()
    }

    /// The last finger to land on a strip's part, if any.
    pub fn landing(&self) -> Option<Landing> {
        self.shared.landing.load().as_deref().copied()
    }

    /// The live output window's view of the link: what vJoy holds and the state, for its own viewport (drawn
    /// apart from the main window, so it needs a handle of its own).
    pub fn live_handle(&self) -> LiveHandle {
        LiveHandle(Arc::clone(&self.shared))
    }

    /// How the engine side wakes the live output window up (set by each window).
    pub fn set_live_waker(&self, wake: impl Fn() + Send + Sync + 'static) {
        self.shared.live_waker.set(Box::new(wake));
    }

    /// How the engine side wakes the GUI up (set by each window).
    pub fn set_waker(&self, wake: impl Fn() + Send + Sync + 'static) {
        // Each wake-up stamped: the redraw delay counts from it.
        let watch = Arc::clone(&self.shared.watch);
        self.shared.waker.set(Box::new(move || {
            watch.woke();
            wake();
        }));
    }

    /// What to do each time the engine is Off (switched off, stopped by itself): the tray brings the window
    /// back (set by each window).
    pub fn when_off(&self, off: impl Fn() + Send + Sync + 'static) {
        self.shared.when_off.set(Box::new(off));
    }

    /// The window is gone (crashed, or closed to the tray): what it had open that the controller keeps going for it
    /// is closed, so the next window starts from home with nothing running for a screen that's gone (press to find,
    /// the live views and output, the LED canvas's cover on the devices, a dialog, an edit group, a delete question).
    pub fn window_gone(&self) {
        for command in [
            Command::Find(false),
            Command::LiveViews(false),
            Command::LiveOutput(false),
            Command::LedCover(LedCover::default()),
            Command::LedCanvas(false),
            Command::PreMap(PreMapCommand::Close),
            Command::Games(GamesCommand::Close),
            Command::EditGroup(false),
            Command::DeleteQuestion(None),
        ] {
            self.send(command);
        }
        // A setup open in the window that crashed: no setup is open now, Switch on works again.
        self.set_setup_open(false);
    }

    /// The window is gone (closed to the tray, or crashed): nothing wakes its context any more, and its memory
    /// goes with it.
    pub fn forget_window(&self) {
        for waker in [
            &self.shared.waker,
            &self.shared.live_waker,
            &self.shared.when_off,
        ] {
            waker.0.store(None);
        }
    }

    pub fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }

    /// A notice for the running engine to say its way: its console line and, in game, its sound. Nothing
    /// while Off (no engine, no sound; the controls are off anyway).
    pub fn say(&self, notice: Notice) {
        // Kept for a later engine, it would sound at the next switch on: dropped.
        if self.shared.state.load().0 != EngineState::On {
            return;
        }
        self.shared.said.rcu(|old| {
            let mut all = old.as_deref().cloned().unwrap_or_default();
            all.push(notice.clone());
            Some(Arc::new(all))
        });
    }

    /// The tray dot's view of the link, for its own thread (DESIGN.md "The app lives in the tray"): the engine's
    /// state, home and view, read as the window reads them. Read-only: the dot's commands (its menu, Windows'
    /// session end) go through the sender it's given at its start, dropped with the dot (`Dot`'s drop ends its thread).
    pub fn dot_handle(&self) -> DotHandle {
        DotHandle(Arc::clone(&self.shared))
    }
}

/// What the tray dot reads, from its own thread (cheap to clone).
#[derive(Debug, Clone)]
pub struct DotHandle(Arc<Shared>);

impl DotHandle {
    pub fn state(&self) -> EngineState {
        self.0.state.load().0
    }

    pub fn home(&self) -> Arc<HomeView> {
        self.0.home.load_full()
    }

    pub fn view(&self) -> Arc<EngineView> {
        self.0.view.load_full()
    }

    /// Home holds the controller's first scan: until then the dot stays gray, as the loading screen waits.
    pub fn home_ready(&self) -> bool {
        (self.0.home_ready).load(std::sync::atomic::Ordering::Acquire)
    }
}

/// What the live output window reads, from its own viewport (cheap to clone).
#[derive(Debug, Clone)]
pub struct LiveHandle(Arc<Shared>);

impl LiveHandle {
    pub fn outputs(&self) -> Arc<LiveOutput> {
        self.0.outputs.load_full()
    }

    pub fn mix(&self) -> Arc<LiveMix> {
        self.0.mix.load_full()
    }

    pub fn state(&self) -> EngineState {
        self.0.state.load().0
    }
}

/// A merge as the dialog shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct MergeLine {
    pub name: String,
    pub how: sidestick_core::profile::MergeHow,
    pub from: [sidestick_core::input::InputRef; 2],
    /// What "Delete merge" would break (C13): the dialog lists it.
    pub breaks: Vec<sidestick_core::go::BrokenCondition>,
    /// How its sources rest when they don't say ([`sidestick_core::profile::Profile::merge_rest`]) and how the profile reads each: the GUI works its value out (the live views, the conditions
    /// editor while Off) with the engine's own math ([`sidestick_core::eval::merge_value`]).
    pub rest: sidestick_core::travel::Reading,
    pub readings: [sidestick_core::travel::Reading; 2],
}

/// An axis the merge dialog offers: its device's label and color.
#[derive(Debug, Clone, PartialEq)]
pub struct AxisChoice {
    pub input: sidestick_core::input::InputRef,
    pub device: String,
    pub color: Color,
    /// It has actions, in any mode (a new merge started from an axis without asks first).
    pub has_actions: bool,
}

/// A merged source, on its input line and its stack.
#[derive(Debug, Clone, PartialEq)]
pub struct MergeTag {
    /// Its place in [`DeviceView::merges`].
    pub index: usize,
    pub name: String,
    /// False: not merged in the mode looked through (its switch).
    pub here: bool,
    /// The axis has a stack of its own, kept while merged: back on unmerge.
    pub kept: bool,
}

/// An axis moved by steps, as its dialog shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct SteppedLine {
    pub spec: sidestick_core::stepped::SteppedSpec,
    /// What deleting it would break (C13), and the merge that goes with it.
    pub breaks: Vec<sidestick_core::go::BrokenCondition>,
    pub merge: Option<String>,
    /// The axis outputs it makes stronger or softer: they stay, moved by nothing.
    pub moves: Vec<MovedLine>,
    /// How many buttons set it ("Set an axis to…", a cycle's row): they stay, doing nothing.
    pub set_by: usize,
}

impl SteppedLine {
    /// Whether a button moves or resets it.
    pub fn moved_by(&self, input: sidestick_core::input::InputRef) -> bool {
        let s = &self.spec;
        input == s.up || input == s.down || Some(input) == s.reset
    }
}

/// What a button does to an axis moved by steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteppedRole {
    Up,
    Down,
    Reset,
}

/// A button moving an axis by steps, on its input line and its stack.
#[derive(Debug, Clone, PartialEq)]
pub struct SteppedTag {
    /// Its place in [`DeviceView::stepped`].
    pub index: usize,
    pub name: String,
    pub role: SteppedRole,
    /// False: off in the mode looked through (its switch), the button's own stack shows.
    pub here: bool,
    /// The button has a stack of its own, kept meanwhile.
    pub kept: bool,
}

/// What the stepped axis's dialog and menu ask.
#[derive(Debug, Clone, PartialEq)]
pub enum SteppedCommand {
    Create(sidestick_core::stepped::SteppedSpec),
    Edit {
        index: usize,
        spec: sidestick_core::stepped::SteppedSpec,
    },
    /// It and its stacks go, in every mode; its buttons run their own again.
    Delete(usize),
    /// "Off in this mode" / "On in this mode".
    Set {
        index: usize,
        mode: ModeId,
        on: bool,
    },
}

impl DeviceView {
    /// The devices in the profile, its add-ons too (EDGE_CASES P22: a device like any other): what the actions page lists and
    /// the menus offer. The others are kept in `devices` for their names only (what a removed one left behind).
    pub fn in_profile(&self) -> impl Iterator<Item = &DeviceTab> {
        self.devices.iter().filter(|d| d.used)
    }

    /// The "Game states" tab has something to say: an add-on in the profile, or game states made already.
    pub fn game_states_shown(&self) -> bool {
        !self.game_states.is_empty() || self.in_profile().any(|d| d.addon.is_some())
    }

    /// The device input an axis made by the profile shows on: a merge's first source, a stepped axis's "up"; any other as it
    /// is.
    pub fn shown_on(
        &self,
        input: sidestick_core::input::InputRef,
    ) -> sidestick_core::input::InputRef {
        let merge = sidestick_core::profile::merge_of(input).and_then(|m| self.merges.get(m));
        let input = merge.map_or(input, |m| m.from[0]);
        sidestick_core::stepped::stepped_of(input)
            .and_then(|i| self.stepped.get(i))
            .map_or(input, |a| a.spec.up)
    }

    /// The name of an axis made by the profile: a merge's, a stepped axis's. None for a device's input.
    pub fn made_name(&self, input: sidestick_core::input::InputRef) -> Option<&str> {
        if let Some(i) = sidestick_core::stepped::stepped_of(input) {
            return self.stepped.get(i).map(|a| a.spec.name.as_str());
        }
        let m = sidestick_core::profile::merge_of(input)?;
        self.merges.get(m).map(|m| m.name.as_str())
    }
}

/// What the merge dialog asks.
#[derive(Debug, Clone, PartialEq)]
pub enum MergeCommand {
    /// A new merge, starting with a copy of `keep`'s stack (the one that drives); both axes keep their own.
    Create {
        spec: sidestick_core::merge_edit::MergeSpec,
        keep: Option<sidestick_core::input::InputRef>,
    },
    Edit {
        index: usize,
        spec: sidestick_core::merge_edit::MergeSpec,
    },
    /// "Delete merge…": the merge and its stacks go, in every mode; both axes run their own stacks again.
    Unmerge(usize),
    /// "Not merged in this mode" / "Merge in this mode" on the input's status button: the merge's switch in `mode`.
    ///
    SetMerged {
        index: usize,
        mode: ModeId,
        on: bool,
    },
}

/// An edit of the mode tree (DESIGN.md "GUI", the mode tree editor).
#[derive(Debug, Clone, PartialEq)]
pub enum ModeCommand {
    /// A new mode under `parent`, right after `after` (a sibling's "+") or after its last child; named `name`,
    /// or `name 2`, … if taken.
    Add {
        parent: ModeId,
        after: Option<ModeId>,
        name: String,
    },
    Rename {
        mode: ModeId,
        name: String,
    },
    /// Dropped onto another mode: its new parent (asked first).
    Move {
        mode: ModeId,
        parent: ModeId,
    },
    Start(ModeId),
    Color {
        mode: ModeId,
        color: Color,
    },
    /// "Delete…", confirmed: its children move up, what reads it goes (M13).
    Delete(ModeId),
    /// A new game state (a config of the game state layer), last in the list: named `name`, or `name 2`, … if taken.
    AddGameState {
        name: String,
    },
    /// A game state dragged to place `to` in the list (0: the top, the highest priority).
    MoveGameState {
        config: ModeId,
        to: usize,
    },
    /// A game state's entry, from the conditions editor's Done: `was` as it was opened (None: a new one), by its
    /// content, never its place (it may have moved meanwhile); `entry` empty removes it.
    Entry {
        config: ModeId,
        was: Option<Vec<sidestick_core::input::InputRef>>,
        entry: Vec<sidestick_core::input::InputRef>,
    },
}

/// A choice of the Settings overlay (DESIGN.md "Settings"), saved in `settings.toml`'s `[gui]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuiChoice {
    /// `drawing`: how the window draws, from the next launch.
    Drawing(sidestick_core::config::Drawing),
    /// `gpu_priority`: our GPU priority follows the focus, from the next launch.
    GpuPriority(bool),
    /// `hold_key`: Hold inputs' key combination, as `HoldKey::parse` reads it; registered again at once when On.
    HoldKey(String),
    /// `check_at_start`: "Check when SideStick starts".
    CheckAtStart(bool),
    /// `skip_update`: "Skip this version".
    SkipUpdate(String),
}

/// "Try it": the add-on, its value's name and the number to send it.
pub type OwnTry = (DeviceId, String, sidestick_core::game::value::Amount);

/// An add-on that takes commands (output to the game, IDEAS.md "Output to the game"): its game device, its signature
/// (what a profile names), its name in menus (its short name, else its game's) and the user's controls catalogue: what a
/// button sends and an axis drives, by category (IDEAS.md "The controls catalogue").
#[derive(Debug, Clone, PartialEq)]
pub struct AddonCommands {
    pub device: DeviceId,
    pub signature: String,
    pub name: String,
    /// The catalogue's buttons' controls, by category then A to Z, as the window shows them.
    pub commands: Vec<CommandEntry>,
    /// Its axes' controls, the same way.
    pub axes: Vec<AxisEntry>,
    /// Its user has a catalogue to manage (format 7): "Manage catalogue…" at the end of its menus.
    pub manages: bool,
    /// What the profile shown sends that the catalogue doesn't have (a shared profile's, one removed here): named and
    /// marked wherever it's sent, never offered. Filled by the app with each view.
    pub away: Vec<CommandEntry>,
    /// Every value the add-on has (value commands), in the user's catalogue or not: what an editor offers and how a number
    /// reads, whatever a profile calls it.
    pub values: std::sync::Arc<Vec<ValueCommand>>,
}

/// One command in the menus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandEntry {
    /// What a button picking it sends: the game's own name, or the add-on's key when it has none.
    pub command: sidestick_core::game::command::GameCommand,
    /// The add-on's old key for it, a profile's from before the catalogue: the same control.
    pub key: Option<String>,
    pub label: String,
    /// Its category's name; None: the one the GUI calls "Other".
    pub category: Option<String>,
    /// How it acts, as this PC has it: held (holdable or "while held"), its editor says "held: starts on press, stops on
    /// release" and has no "Sends".
    pub mark: sidestick_core::game::addon::Mark,
    pub held: bool,
    /// Its name was typed by hand: it can be renamed.
    pub by_hand: bool,
    /// There for old profiles only ("Brakes"): in no menu, never added to the catalogue.
    pub hidden: bool,
}

impl CommandEntry {
    /// Whether `command` (one of this add-on's) is this one, by its name (case aside) or its old key.
    pub fn is(&self, command: &sidestick_core::game::command::GameCommand) -> bool {
        match command.typed {
            true => self.command.typed && self.command.name.eq_ignore_ascii_case(&command.name),
            false => self.key.as_deref() == Some(command.name.as_str()),
        }
    }
}

/// One axis in the menus: its key, what a profile names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AxisEntry {
    pub key: String,
    pub label: String,
    pub category: Option<String>,
}

impl AddonCommands {
    /// An add-on's menus from its controls catalogue. None: it takes nothing.
    pub fn from_catalogue(view: &crate::catalogue::CatalogueView) -> Option<Self> {
        use sidestick_core::game::command::GameCommand;
        use sidestick_core::game::controls::ControlKind;
        let f = &view.file;
        let mut commands = Vec::new();
        let mut axes = Vec::new();
        // The user's own first: one we measured since stays theirs.
        let mut values = Vec::new();
        for category in &view.categories {
            for c in view.controls.iter().filter(|c| c.category == category.key) {
                let label = c.name.clone();
                let demo = f.demo(&c.id);
                match &c.kind {
                    ControlKind::Axis(key) => axes.push(AxisEntry {
                        key: key.clone(),
                        label,
                        category: category.label.clone(),
                    }),
                    // A value of the user's own, once it's ready: a button's, an axis's too when it has its ends.
                    ControlKind::Own(own) => {
                        let ready = own.command(f.is_variable(&own.name));
                        let Some(v) = ready else {
                            continue;
                        };
                        if v.takes_axis() {
                            axes.push(AxisEntry {
                                key: own.name.clone(),
                                label: label.clone(),
                                category: category.label.clone(),
                            });
                        }
                        if let Ok(command) = GameCommand::typed(&f.signature, &own.name) {
                            commands.push(CommandEntry {
                                command,
                                key: Some(own.name.clone()),
                                label,
                                category: category.label.clone(),
                                mark: Default::default(),
                                held: false,
                                by_hand: false,
                                hidden: false,
                            });
                        }
                        values.push(v);
                    }
                    // A value: an axis's (never a light's) and a button's, unless a button can do nothing with it (the
                    // ailerons).
                    ControlKind::Value(key) => {
                        let Some(v) = f.value_commands.iter().find(|v| v.key == *key) else {
                            continue;
                        };
                        if !v.switch {
                            axes.push(AxisEntry {
                                key: key.clone(),
                                label: label.clone(),
                                category: category.label.clone(),
                            });
                        }
                        if !v.does.is_empty()
                            && let Ok(command) = GameCommand::typed(&f.signature, &v.event)
                        {
                            commands.push(CommandEntry {
                                command,
                                key: Some(v.key.clone()),
                                label,
                                category: category.label.clone(),
                                mark: Default::default(),
                                held: false,
                                by_hand: false,
                                hidden: false,
                            });
                        }
                    }
                    ControlKind::Button(mark) => {
                        // A value command (a range): not yet.
                        let value = demo.is_some_and(|d| {
                            (f.commands.iter()).any(|x| x.key == d.key && x.range.is_some())
                        });
                        let Some(command) = c.command(f).filter(|_| !value) else {
                            continue;
                        };
                        commands.push(CommandEntry {
                            command,
                            key: demo.map(|d| d.key.to_string()),
                            label,
                            category: category.label.clone(),
                            mark: *mark,
                            held: mark.is_held(),
                            by_hand: c.origin == sidestick_core::game::controls::Origin::ByHand,
                            hidden: false,
                        });
                    }
                }
            }
        }
        (!commands.is_empty() || !axes.is_empty() || view.manages()).then(|| Self {
            device: view.device,
            signature: f.signature.clone(),
            name: view.game.clone(),
            commands,
            axes,
            manages: view.manages(),
            away: Vec::new(),
            values: std::sync::Arc::new(
                values
                    .into_iter()
                    .chain(f.value_commands.iter().cloned())
                    .collect(),
            ),
        })
    }

    /// Its commands as the menu shows them, by category.
    pub fn groups(&self) -> Vec<(Option<&str>, Vec<&CommandEntry>)> {
        group(&self.commands, |c| c.category.as_deref())
    }

    /// Its axes as the menu shows them, by category.
    pub fn axis_groups(&self) -> Vec<(Option<&str>, Vec<&AxisEntry>)> {
        group(&self.axes, |c| c.category.as_deref())
    }

    /// The value `command` is: by its event, a twin's or its key ([`sidestick_core::game::GameInputs::value_of`]'s rule). None: a
    /// plain command, or one nobody here knows.
    pub fn value_of(
        &self,
        command: &sidestick_core::game::command::GameCommand,
    ) -> Option<&ValueCommand> {
        (self.values.iter()).find(|v| match command.typed {
            true => v.is_named(&command.name),
            false => v.own.is_none() && v.key == command.name,
        })
    }

    /// Whether `axis`, one of this add-on's, is on a value that's a button's only: it moves nothing.
    pub fn axis_refused(&self, axis: &sidestick_core::game::command::GameAxis) -> bool {
        (self.values.iter())
            .find(|v| v.key == axis.name || v.is_named(&axis.name))
            .is_some_and(|v| !v.takes_axis())
    }

    /// What a button just given `command` does: a value its first choice, never without its number.
    pub fn first_act(&self, command: &sidestick_core::game::command::GameCommand) -> Act {
        (self.value_of(command).and_then(ValueCommand::first)).unwrap_or_default()
    }

    /// The same in a macro's step or a cycle's row.
    pub fn first_step(&self, command: &sidestick_core::game::command::GameCommand) -> StepAct {
        (self.value_of(command).and_then(ValueCommand::first_step)).unwrap_or_default()
    }

    /// Whether a macro's step or a cycle's row can send it: a value that a button can only hold can't be there.
    pub fn fits_a_step(&self, entry: &CommandEntry) -> bool {
        (self.value_of(&entry.command)).is_none_or(|v| v.first_step().is_some())
    }

    /// Why `act` on `command` sends nothing, if it does.
    pub fn problem(
        &self,
        command: &sidestick_core::game::command::GameCommand,
        act: Act,
    ) -> Option<sidestick_core::game::value::ValueProblem> {
        crate::value_form::problem(self.value_of(command), act)
    }

    /// An axis's label: a value's event, whatever the profile calls it; its key when its list doesn't have it.
    pub fn axis_label<'a>(&'a self, key: &'a str) -> &'a str {
        if let Some(v) = (self.values.iter()).find(|v| v.key == key || v.is_named(key)) {
            return &v.event;
        }
        (self.axes.iter())
            .find(|c| c.key == key)
            .map_or(key, |c| c.label.as_str())
    }

    /// What a profile's axis says for `entry`: a value's event, else the add-on's key.
    pub fn axis_target(
        &self,
        entry: &AxisEntry,
    ) -> Option<sidestick_core::game::command::GameAxis> {
        let value = self.values.iter().find(|v| v.key == entry.key);
        let name = value.map_or(&entry.key, |v| &v.event);
        sidestick_core::game::command::GameAxis::named(&self.signature, name).ok()
    }

    /// What the catalogue or the profile knows of `command`, one of this add-on's.
    pub fn entry(
        &self,
        command: &sidestick_core::game::command::GameCommand,
    ) -> Option<&CommandEntry> {
        (self.commands.iter().chain(&self.away)).find(|e| self.is(e, command))
    }

    /// Whether `entry` is `command`, by any of a value's names.
    pub fn is(
        &self,
        entry: &CommandEntry,
        command: &sidestick_core::game::command::GameCommand,
    ) -> bool {
        match self.value_of(command) {
            Some(v) => {
                entry.key.as_deref() == Some(v.key.as_str())
                    || (entry.command.typed && v.is_named(&entry.command.name))
            }
            None => entry.is(command),
        }
    }

    /// Whether the catalogue has it (else "Add to my catalogue").
    pub fn has(&self, command: &sidestick_core::game::command::GameCommand) -> bool {
        self.commands.iter().any(|e| self.is(e, command))
    }

    /// A command's label, its own name when nobody here knows it.
    pub fn label<'a>(&'a self, command: &'a sidestick_core::game::command::GameCommand) -> &'a str {
        if let Some(v) = self.value_of(command) {
            return &v.event;
        }
        self.entry(command)
            .map_or(command.name.as_str(), |e| e.label.as_str())
    }

    /// Whether `command` is held, as this PC has it (K14: read live, never stored).
    pub fn is_held(&self, command: &sidestick_core::game::command::GameCommand) -> bool {
        self.entry(command).is_some_and(|e| e.held)
    }
}

/// Entries as a menu shows them: each category in the list's order.
fn group<'a, T>(
    list: &'a [T],
    category: impl Fn(&'a T) -> Option<&'a str>,
) -> Vec<(Option<&'a str>, Vec<&'a T>)> {
    let mut groups: Vec<(Option<&'a str>, Vec<&'a T>)> = Vec::new();
    for c in list {
        let category = category(c);
        match groups.iter_mut().find(|(g, _)| *g == category) {
            Some((_, list)) => list.push(c),
            None => groups.push((category, vec![c])),
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "+ New" refuses a name in the list, a profile that doesn't load included.
    #[test]
    fn a_broken_profiles_name_is_taken() {
        let home = HomeView {
            broken: vec![BrokenProfile {
                name: "Combat".into(),
                file: "combat.toml".into(),
                problems: Vec::new(),
                last: false,
            }],
            ..HomeView::default()
        };
        assert!(home.name_taken(" combat "));
        assert!(!home.name_taken("Combat 2") && !home.name_taken(""));
    }

    /// "Add all" takes what a ⊕ would add at once: never a device set to "Ignore".
    #[test]
    fn add_all_leaves_an_ignored_device_alone() {
        let card = DeviceCard {
            id: DeviceId(uuid::Uuid::from_u128(1)),
            label: String::new(),
            windows_name: None,
            brand: None,
            state: CardState::Online,
            used: false,
            read_elsewhere: 0,
            breaks: Vec::new(),
            breaks_away: Vec::new(),
            parked: None,
            own_axes: None,
            optional: false,
            vjoy: Vec::new(),
            axes: 0,
            buttons: 0,
            hats: 0,
            leds: false,
            led_setup: true,
            leds_unknown: false,
            axis_list: Vec::new(),
            calibration: Default::default(),
            not_used: false,
            buzz: None,
            color: sidestick_core::profile::MODE_PALETTE[0],
            twins: false,
            twin_warning: None,
            doubt: None,
            take_back: None,
            health: Default::default(),
            addon: None,
        };
        assert!(card.addable());
        let with = |f: &dyn Fn(&mut DeviceCard)| {
            let mut c = card.clone();
            f(&mut c);
            c.addable()
        };
        assert!(!with(&|c| c.not_used = true));
        assert!(!with(&|c| c.used = true));
        let parked = ParkedCard {
            date: String::new(),
            preview: Err(String::new()),
        };
        assert!(!with(&|c| c.parked = Some(parked.clone())));
        let own = OwnAxes {
            names: vec!["Zoom".into()],
            moves: Vec::new(),
            set_by: 0,
            merges: Vec::new(),
            breaks: Vec::new(),
        };
        assert!(!with(&|c| c.own_axes = Some(own.clone())));
    }

    /// A device's color picked while On: the live output's drivers take home's at once.
    #[test]
    fn the_live_drivers_take_the_color_home_has() {
        let (a, b) = (
            DeviceId(uuid::Uuid::from_u128(1)),
            DeviceId(uuid::Uuid::from_u128(2)),
        );
        let p = sidestick_core::profile::MODE_PALETTE;
        let driver = |device, color| LiveDriver {
            label: String::new(),
            device,
            color,
        };
        let mix = LiveMix {
            drivers: [(1, vec![driver(a, p[0]), driver(b, p[1])])].into(),
            ..Default::default()
        };
        assert_eq!(
            recolored(&mix, &[(a, p[0]), (b, p[1])]),
            None,
            "nothing changed"
        );
        assert_eq!(recolored(&mix, &[]), None, "not on home: kept");
        let now = recolored(&mix, &[(b, p[9])]).unwrap();
        assert_eq!(now.drivers[&1][0].color, p[0]);
        assert_eq!(now.drivers[&1][1].color, p[9]);
    }

    #[test]
    fn each_setup_problem_keeps_its_own_level() {
        // A required device and an optional one offline (the doctor's): the optional one stays orange.
        let home = HomeView {
            doctor: Some(Arc::new(DoctorView {
                report: crate::doctor_words::tests::report(&[1, 3], &[1]),
                crash_file: None,
                exe: String::new(),
                guide: false,
                first_run: false,
                startup: Default::default(),
                pretend: Vec::new(),
                led_shares: Vec::new(),
                turn_vjoy_on: None,
                checkup: Default::default(),
            })),
            ..HomeView::default()
        };
        assert_eq!(HomeView::default().setup_problems(), []);
        // Device 3 is optional: missing, a gray note, not a problem to fix.
        assert_eq!(home.setup_problems(), [Level::Red]);
        assert_eq!(CardState::Dropout.level(false), Level::Orange);
        assert_eq!(CardState::Missing.level(true), Level::Gray);
        assert_eq!(CardState::Gone.level(true), Level::Orange);
        assert_eq!(CardState::Gone.level(false), Level::Red);
        assert_eq!(CardState::Online.level(false), Level::Green);
    }

    #[test]
    fn the_gui_sees_the_latest_view_and_state() {
        let (engine, gui, commands) = link();
        assert_eq!(gui.state().0, EngineState::Off);
        engine.set_state(EngineState::On, None);
        engine.show(EngineView {
            profile: Some("Star Citizen".into()),
            rate: 300.0,
            ..EngineView::default()
        });
        assert_eq!(gui.state().0, EngineState::On);
        assert_eq!(gui.view().profile.as_deref(), Some("Star Citizen"));
        // Off by itself: the reason kept, the view cleared.
        engine.set_state(EngineState::Off, Some("vJoy missing".into()));
        assert_eq!(gui.state(), (EngineState::Off, Some("vJoy missing".into())));
        assert_eq!(*gui.view(), EngineView::default());
        gui.send(Command::SwitchOn);
        assert_eq!(commands.try_recv(), Ok(Command::SwitchOn));
    }

    #[test]
    fn touches_are_numbered_and_wake_the_gui() {
        let (engine, gui, _commands) = link();
        assert_eq!(gui.touch(), None);
        let woken = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let w = Arc::clone(&woken);
        gui.set_waker(move || {
            w.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        });
        let device = DeviceId(uuid::Uuid::nil());
        engine.touched(device, Control::Button(3));
        engine.touched(device, Control::Button(4));
        let t = gui.touch().unwrap();
        assert_eq!((t.n, t.control), (2, Control::Button(4)));
        let buttons: Vec<_> = gui.touches().iter().map(|t| t.control).collect();
        assert_eq!(buttons, [Control::Button(3), Control::Button(4)]);
        assert_eq!(woken.load(std::sync::atomic::Ordering::Relaxed), 2);
        for _ in 0..20 {
            engine.touched(device, Control::Button(5));
        }
        assert_eq!(gui.touches().len(), TOUCHES);
    }

    #[test]
    fn the_engine_says_what_the_gui_hands_it_once_and_only_while_on() {
        let (engine, gui, _commands) = link();
        let crashed = || Notice::WindowCrashed { file: None };
        // Off: dropped, or it would sound at the next switch on.
        gui.say(crashed());
        engine.set_state(EngineState::On, None);
        assert!(engine.take_said().is_empty());
        gui.say(crashed());
        gui.say(Notice::RunStopped {
            cause: sidestick_core::notice::StopCause::VJoyWrite,
            detail: "x".into(),
        });
        assert_eq!(engine.take_said().len(), 2);
        assert!(engine.take_said().is_empty(), "taken once");
    }

    #[test]
    fn a_new_window_replaces_the_wakers_and_a_gone_one_holds_none() {
        let (engine, gui, commands) = link();
        let count =
            |n: &Arc<std::sync::atomic::AtomicUsize>| n.load(std::sync::atomic::Ordering::Relaxed);
        let (first, second) = (
            Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        );
        let f = Arc::clone(&first);
        gui.set_waker(move || {
            f.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        });
        engine.touched(DeviceId(uuid::Uuid::nil()), Control::Button(1));
        // The window crashed: nothing wakes it, and the controller closes what it had open.
        gui.forget_window();
        gui.window_gone();
        engine.touched(DeviceId(uuid::Uuid::nil()), Control::Button(2));
        assert_eq!((count(&first), count(&second)), (1, 0));
        assert!(commands.try_iter().any(|c| c == Command::LedCanvas(false)));
        // The new window's waker is the one called.
        let s = Arc::clone(&second);
        gui.set_waker(move || {
            s.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        });
        engine.touched(DeviceId(uuid::Uuid::nil()), Control::Button(3));
        assert_eq!((count(&first), count(&second)), (1, 1));
    }

    #[test]
    fn only_off_calls_when_off() {
        let (engine, gui, _commands) = link();
        let offs = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let o = Arc::clone(&offs);
        gui.when_off(move || {
            o.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        });
        for state in [
            EngineState::Starting,
            EngineState::On,
            EngineState::Stopping,
        ] {
            engine.set_state(state, None);
        }
        assert_eq!(offs.load(std::sync::atomic::Ordering::Relaxed), 0);
        engine.set_state(EngineState::Off, Some("vJoy busy".into()));
        assert_eq!(offs.load(std::sync::atomic::Ordering::Relaxed), 1);
    }

    #[test]
    fn notices_arrive_in_order() {
        let (engine, gui, _commands) = link();
        engine.notice(Notice::BindingsNotSaved { error: "a".into() });
        engine.notice(Notice::BindingsNotSaved { error: "b".into() });
        let got: Vec<String> = gui
            .notices
            .try_iter()
            .map(|t| match t.notice {
                Notice::BindingsNotSaved { error } => error,
                other => format!("{other:?}"),
            })
            .collect();
        assert_eq!(got, ["a", "b"]);
    }
}
