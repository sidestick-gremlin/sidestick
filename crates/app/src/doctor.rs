//! The doctor in the app (DESIGN.md "The doctor", point 9, step 1): the light check on the system probes
//! (`sidestick_doctor::windows`) and the facts only the app knows (the profile, the devices: the engine feeds the
//! doctor), `sidestick doctor`, and its findings as notifications.
//!
//! - [`Ask`]: what the app tells the light check, put together on the caller's thread (cheap); the probes run on
//!   a short-lived thread of their own ([`Watch`]), never on the engine's path.
//! - [`Watch`]: runs it once its inputs (the device map, the profile, who's online, the game in front) stay the
//!   same for [`CALM`], and hands back the notifications: what appeared, got worse or was fixed since the last
//!   check. One last report per process ([`LAST`]): the window's controller (Off) and the engine (On) take turns.
//! - English wording ([`english`]) for the CLI; the GUI words them from its translation files.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use sidestick_core::bindings::Bindings;
use sidestick_core::game::addon::Refusal;
use sidestick_core::game::addon::{FileTrouble, FileWarning};
use sidestick_core::input::DeviceId;
use sidestick_core::level::Level;
use sidestick_core::notice::Notice;
use sidestick_core::output::Output;
use sidestick_core::profile::{ActionKind, Profile};
use sidestick_core::setup::{AddonProblem, Change, HeldBy, Problem};
use sidestick_doctor::facts::{
    AdminFacts, DeviceFacts, HidHideFacts, IdenticalSet, LedFacts, LedKind, UsedDevice, VjoyFacts,
};
use sidestick_doctor::report::{Outcome, Status};
use sidestick_doctor::{Check, CheckupState, Group, Probes, Report, Told, VjoyNeeds};
use sidestick_gui::model::ShareOf;
use sidestick_input::DeviceInfo;
use sidestick_input::hidhide::Config;

use crate::session_log;

/// How long the inputs stay the same before the light check runs: a device plugged in comes as a burst of changes
/// (DESIGN.md "The doctor", point 3: ~500 ms).
pub const CALM: Duration = Duration::from_millis(500);

/// The last report of this process: the window's controller and the engine take turns, and neither says again what
/// the other said. Each Switch on and each Off starts a new turn: a job started in an older turn (the engine's,
/// still running at Off; the controller's, at Switch on) is dropped, its report and its notifications, so it can't
/// overwrite the newer side's.
static LAST: Mutex<Last> = Mutex::new(Last {
    turn: 0,
    report: None,
});

struct Last {
    turn: u64,
    report: Option<Report>,
}

/// The engine's turn with the doctor, for as long as it's On: a new turn when it starts and again when it ends,
/// however it ends (a return or a panic unwinding).
pub struct EngineTurn(());

impl EngineTurn {
    pub fn begin() -> Self {
        new_turn();
        EngineTurn(())
    }
}

impl Drop for EngineTurn {
    fn drop(&mut self) {
        new_turn();
    }
}

fn new_turn() {
    lock().turn += 1;
}

fn turn() -> u64 {
    lock().turn
}

/// A device the profile uses, as the light check needs it.
#[derive(Debug, Clone)]
pub struct Used {
    pub id: DeviceId,
    pub required: bool,
    pub vid: u16,
    pub pid: u16,
    pub interface: Option<u8>,
    pub serial: bool,
    /// Another program has its port (a Loupedeck's: EDGE_CASES D36). Which one, the check's thread finds.
    pub busy: bool,
    /// One like it is plugged in, to say which it is ("Which device is this?").
    pub doubt: bool,
}

/// What the app tells the light check (the rest it probes). Owned: it goes to the check's thread.
#[derive(Debug, Clone, Default)]
pub struct Ask {
    pub told: Told,
    pub used: Vec<Used>,
    /// The devices plugged in that the profile doesn't use, held by another program; one ignored never (H14).
    pub held_unused: Vec<DeviceId>,
    /// The devices online: the engine's while On, the device map's while Off.
    pub online: BTreeSet<DeviceId>,
    /// The latest listing: what's plugged in that we can see.
    pub listed: Vec<DeviceInfo>,
    /// Listed devices no binding has (by instance): new ones.
    pub unbound: Vec<String>,
    /// The game in front (pid, exe name), when the profile sends keys or mouse buttons.
    pub game: Option<(u32, String)>,
    /// The profile or a device's own colors drive LEDs: the vendor tools matter.
    pub uses_leds: bool,
    /// Away for less than the grace while Off: orange first (the engine says it while On).
    pub recent: BTreeSet<DeviceId>,
    /// Devices online whose axes aren't all calibrated, and whose LEDs aren't set up: the onboarding's two yellow
    /// cards.
    pub need_setup: NeedSetup,
    /// The listed devices (by instance) whose LED interface the device map found: twins the USB parent paired.
    pub leds_found: BTreeSet<String>,
    /// The listed devices bound now (by instance), with their binding and label: twins told apart ("Tell them apart")
    /// are all bound, their labels all different.
    pub bound: BTreeMap<String, (DeviceId, String)>,
}

/// What changes the light check's result: the light check runs again once it changed and settled.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Key {
    pub map: u64,
    pub profile: Option<String>,
    /// The profile's devices and whether each is needed: ticking one optional checks again at once.
    pub needed: Vec<(DeviceId, bool)>,
    pub online: Vec<DeviceId>,
    /// The devices another program holds, and which: closed for another one, the words change.
    pub held: Vec<(DeviceId, HeldBy)>,
    /// The program in front (its pid): a game, or a tool just started.
    pub front: Option<u32>,
    pub vjoy_changing: bool,
    /// `bindings.toml` doesn't load.
    pub bindings: Option<Problem>,
    /// The devices away for less than the grace: past it, the check runs again (orange to red).
    pub recent: Vec<DeviceId>,
    /// A device's setup applied: its card goes at once.
    pub need_setup: NeedSetup,
    /// The devices bound now and their labels: twins named check again at once (a name alone moves no device).
    pub bound: Vec<(DeviceId, String)>,
    /// The add-ons: a state changing (connected, stopped) checks again at once.
    pub addons: sidestick_doctor::facts::AddonFacts,
}

impl Ask {
    /// From the profile, the bindings, the device map's snapshot and who's online. On the engine's thread while On: it lists
    /// nothing and waits for nothing.
    pub fn new(
        profile: Option<&Profile>,
        bindings: &Bindings,
        map: &crate::device_map::Snapshot,
        online: BTreeSet<DeviceId>,
    ) -> Self {
        let plugged: Vec<_> = map.listed.iter().map(DeviceInfo::fingerprint).collect();
        let doubts = sidestick_core::which_device::doubts(bindings, &plugged);
        let used = profile.map_or_else(Vec::new, |p| {
            (p.devices().into_iter())
                .map(|id| {
                    let f = bindings.get(id).map(|b| &b.fingerprint);
                    Used {
                        id,
                        required: !p.is_optional(id),
                        vid: f.map_or(0, |f| f.vid),
                        pid: f.map_or(0, |f| f.pid),
                        interface: f.and_then(|f| f.interface),
                        serial: f.is_some_and(|f| f.serial.is_some()),
                        busy: (f.and_then(|f| f.path.as_deref())).is_some_and(crate::holder::busy),
                        doubt: doubts.any(id),
                    }
                })
                .collect()
        });
        let unbound = (map.listed.iter())
            .filter(|d| {
                !map.map
                    .iter()
                    .any(|(_, e)| e.reading.instance == d.instance)
            })
            .map(|d| d.instance.clone())
            .collect();
        let bound = (map.map.iter())
            .filter(|(_, e)| map.listed.iter().any(|d| d.instance == e.reading.instance))
            .filter_map(|(id, e)| {
                let label = bindings.get(id)?.both_names();
                Some((e.reading.instance.clone(), (id, label)))
            })
            .collect();
        let held_unused = (map.map.iter())
            .filter(|(id, _)| !used.iter().any(|u| u.id == *id))
            .filter(|(id, _)| bindings.get(*id).is_some_and(|b| !b.not_used))
            .filter(|(_, e)| map.listed.iter().any(|d| d.instance == e.reading.instance))
            .filter(|(_, e)| crate::holder::busy(&e.reading.instance))
            .map(|(id, _)| id)
            .collect();
        let need_setup = need_setup(bindings, &online);
        let leds_found = (map.map.iter())
            .filter(|(_, e)| e.leds.is_some())
            .map(|(_, e)| e.reading.instance.clone())
            .collect();
        let uses_leds = profile.is_some_and(|p| !p.leds().is_empty())
            || !crate::led_thread::LedThread::baseline(
                bindings,
                profile.map(|p| p.members()).as_ref(),
            )
            .is_empty();
        Self {
            told: Told {
                needs: profile.map(needs).unwrap_or_default(),
                checkup: kept().checkup_state(),
                checkup_found: crate::checkup::found(bindings),
                vjoy_changing: false,
                bindings: bindings_unread(),
                waits_kept: waits_kept(),
                // The add-ons: the caller's (home while Off, the engine while On).
                addons: Default::default(),
            },
            used,
            held_unused,
            online,
            listed: map.listed.clone(),
            unbound,
            game: None,
            need_setup,
            uses_leds,
            recent: BTreeSet::new(),
            leds_found,
            bound,
        }
    }

    /// The devices another program holds, and which. Never on the engine's thread ([`crate::holder::who`]).
    fn held(&self) -> Vec<(DeviceId, HeldBy)> {
        (self.used.iter().filter(|u| u.busy).map(|u| u.id))
            .chain(self.held_unused.iter().copied())
            .map(|id| (id, crate::holder::who()))
            .collect()
    }

    /// What it depends on, to run again when that changes. While Off alone: the engine makes its own.
    pub fn key(&self, map: u64, profile: Option<&Profile>) -> Key {
        Key {
            map,
            profile: profile.map(|p| p.name.clone()),
            needed: profile.map_or_else(Vec::new, needed),
            online: self.online.iter().copied().collect(),
            held: self.held(),
            front: self.game.as_ref().map(|g| g.0),
            vjoy_changing: self.told.vjoy_changing,
            bindings: self.told.bindings.clone(),
            recent: self.recent.iter().copied().collect(),
            need_setup: self.need_setup.clone(),
            bound: self.bound.values().cloned().collect(),
            addons: self.told.addons.clone(),
        }
    }
}

/// The devices whose setup isn't finished, each list in the bindings' order (DESIGN.md "The doctor" point 9, step 4).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NeedSetup {
    /// Axes not all calibrated (a skipped axis counts): "Axes to calibrate".
    pub axes: Vec<DeviceId>,
    /// LEDs we can set (a Virpil) not set up yet: "LEDs to set up".
    pub leds: Vec<DeviceId>,
}

/// The devices online whose setup isn't finished; a device ignored ("Ignore this device") never (H14).
pub fn need_setup(bindings: &Bindings, online: &BTreeSet<DeviceId>) -> NeedSetup {
    let here = || (bindings.devices.iter()).filter(|b| online.contains(&b.id) && !b.not_used);
    NeedSetup {
        axes: here()
            // A touch strip has nothing to calibrate.
            .filter(|b| !sidestick_core::brand::is_panel(b.fingerprint.vid))
            .filter(|b| {
                !sidestick_core::calibration::fully_calibrated(&b.calibration, &b.fingerprint.axes)
            })
            .map(|b| b.id)
            .collect(),
        leds: here()
            .filter(|b| has_leds(b) && !b.led_setup_done())
            .map(|b| b.id)
            .collect(),
    }
}

/// Its LEDs can be set: a Virpil device (the list of known models will tell the ones without, later).
pub fn has_leds(b: &sidestick_core::bindings::Binding) -> bool {
    sidestick_output::brand::has_leds(b.fingerprint.vid, b.fingerprint.pid)
}

/// The profile's devices, each with whether it's needed (not ticked optional): part of the light check's [`Key`].
pub fn needed(profile: &Profile) -> Vec<(DeviceId, bool)> {
    (profile.devices().into_iter())
        .map(|id| (id, !profile.is_optional(id)))
        .collect()
}

/// What the profile writes to vJoy: its axes, buttons and hats, its macros' vJoy buttons too.
pub fn needs(profile: &Profile) -> VjoyNeeds {
    let actions = (profile.stacks.iter())
        .flat_map(|s| &s.actions)
        .filter_map(|a| match &a.kind {
            ActionKind::Axis { target, .. } => target.vjoy().map(Output::VJoyAxis),
            ActionKind::Button { target, .. } => Some(Output::VJoyButton(*target)),
            ActionKind::Hat { target } => Some(Output::VJoyHat(*target)),
            _ => None,
        });
    let macros = profile.macro_vjoy_buttons().map(Output::VJoyButton);
    VjoyNeeds::from_outputs(actions.chain(macros).collect::<Vec<_>>())
}

/// The programs running, as `sidestick_doctor::windows::running` lists them (shared by the launch's probes).
type RunningNow =
    std::sync::Arc<std::collections::HashMap<u32, sidestick_game_detect::windows::process::Proc>>;

/// The probes: the system's from `sidestick_doctor::windows`, the devices from [`Ask`].
struct AppProbes {
    ask: Ask,
    running: RunningNow,
    config: Option<Config>,
    /// HidHide's window kept us from reading it.
    busy: bool,
}

/// HidHide's last good reading, kept while its window is open (its driver takes one reader at a time).
static HIDHIDE_READ: Mutex<Option<(HidHideFacts, Option<Config>)>> = Mutex::new(None);
/// HidHide's window is open now: the doctor reads again every [`BUSY_AGAIN`] until it's closed.
static HIDHIDE_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Off HidHide's whitelist while it hides, now or until a moment ago: the devices arrive in our list after.
#[derive(Debug, Clone, Copy)]
enum Blind {
    Now,
    /// Whitelisted since this look.
    Cleared(Instant),
}
static BLIND_AT: Mutex<Option<Blind>> = Mutex::new(None);
/// The game controllers HidHide hid from us at the last blind look.
static HID_AT_BLIND: Mutex<Vec<sidestick_input::UsbIds>> = Mutex::new(Vec::new());
/// How long the devices' setup waits for them to arrive after the whitelist is fixed.
const ARRIVING_FOR: Duration = Duration::from_secs(10);
/// How often HidHide is read again while its window is open (or while we're blind): a driver query, off the hot path.
const BUSY_AGAIN: Duration = Duration::from_secs(2);

/// Blind now, or whitelisted a moment ago with the devices' wait still running (plus one more look to end it): the
/// doctor looks again every [`BUSY_AGAIN`] meanwhile.
/// Also while the last report still says the devices are arriving, whatever the clock: only a later look can lift
/// the veil, and a look past the wait, or one whose result was dropped, must not leave it up for good.
fn blind_watched() -> bool {
    let arriving_shown = (lock().report.as_ref()).is_some_and(|r| {
        r.findings()
            .any(|(_, f)| f.problem == sidestick_core::setup::Problem::DevicesArriving)
    });
    let blind = *BLIND_AT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    keep_watching(blind, Instant::now(), arriving_shown)
}

/// [`blind_watched`]'s timing, pure: blind now; whitelisted less than the wait plus one more look ago; or the last
/// report still showing the devices arriving.
fn keep_watching(blind: Option<Blind>, now: Instant, arriving_shown: bool) -> bool {
    arriving_shown
        || match blind {
            Some(Blind::Now) => true,
            Some(Blind::Cleared(at)) => {
                now.saturating_duration_since(at) < ARRIVING_FOR + BUSY_AGAIN
            }
            None => false,
        }
}

impl Probes for AppProbes {
    fn vjoy(&mut self) -> VjoyFacts {
        sidestick_doctor::windows::vjoy(&self.running)
    }

    fn hidhide(&mut self) -> HidHideFacts {
        use sidestick_doctor::windows::Busy;
        let (facts, config, busy) = sidestick_doctor::windows::hidhide_or_busy(&self.running);
        let mut kept = HIDHIDE_READ
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match busy {
            // HidHide's window open: what was read last stands ("busy", not "unreadable").
            Busy::Yes(error) => {
                if !HIDHIDE_BUSY.swap(true, Ordering::Relaxed) {
                    session_log::quiet(&format!(
                        "doctor: HidHide's window is open, its driver refused our read (error {error:#010x}): \
                         the last reading kept"
                    ));
                }
                self.busy = true;
                match kept.clone() {
                    Some((facts, config)) => {
                        self.config = config;
                        facts
                    }
                    None => facts,
                }
            }
            Busy::No => {
                HIDHIDE_BUSY.store(false, Ordering::Relaxed);
                if matches!(facts, HidHideFacts::Read { .. }) {
                    *kept = Some((facts.clone(), config.clone()));
                }
                self.config = config;
                facts
            }
        }
    }

    fn hidhide_busy(&mut self) -> bool {
        self.busy
    }

    fn devices(&mut self) -> DeviceFacts {
        let ask = &self.ask;
        // Windows' own list, only when a device we use isn't online (it says "plugged in but hidden from us").
        let present = (ask.used.iter().any(|u| !ask.online.contains(&u.id)))
            .then(sidestick_input::hidhide::present_game_controllers)
            .unwrap_or_default();
        let used = (ask.used.iter())
            .map(|u| UsedDevice {
                id: u.id,
                required: u.required,
                online: ask.online.contains(&u.id),
                recent: ask.recent.contains(&u.id),
                plugged_in: ask.online.contains(&u.id)
                    || present
                        .iter()
                        .any(|p| p.vid == u.vid && p.pid == u.pid && p.interface == u.interface),
                hidden: self
                    .config
                    .as_ref()
                    .map(|c| c.hides(u.vid, u.pid, u.interface)),
                panel: sidestick_core::brand::is_panel(u.vid),
                busy: u.busy.then(crate::holder::who),
                doubt: u.doubt,
            })
            .collect();
        // Nothing used to judge by (a new user's start): the game controllers HidHide hides from us, when we're
        // not on its whitelist. Windows' list only then: a SetupAPI walk, off the hot path.
        let not_whitelisted = (self.config.as_ref()).filter(|c| c.active && !c.whitelists_us());
        // Blind until just now (not on HidHide's whitelist): the devices take a few seconds to reach our list and be
        // bound; the setup waits for them meanwhile, ARRIVING_FOR at most (a device that never shows doesn't hold
        // first run).
        let mut blind = BLIND_AT
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Counted from the first look that finds us whitelisted, not the last that found us blind: the user may take a
        // while in HidHide between the two (9 of the 10 s gone before we looked again).
        match (not_whitelisted, *blind) {
            (Some(c), _) => {
                *blind = Some(Blind::Now);
                // The controllers HidHide hides from us now: only they are on their way once we're whitelisted (one
                // DirectInput never lists held the whole wait at every fix).
                let hid: Vec<sidestick_input::UsbIds> =
                    (sidestick_input::hidhide::present_game_controllers().into_iter())
                        .filter(|p| !p.is_vjoy() && c.hides(p.vid, p.pid, p.interface))
                        .collect();
                *HID_AT_BLIND
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = hid;
            }
            (None, Some(Blind::Now)) => *blind = Some(Blind::Cleared(Instant::now())),
            _ => {}
        }
        let arriving = match *blind {
            Some(Blind::Cleared(at)) if at.elapsed() < ARRIVING_FOR => {
                let hid = HID_AT_BLIND
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .clone();
                let is = |l: &sidestick_input::DeviceInfo, p: &sidestick_input::UsbIds| {
                    l.vid == p.vid && l.pid == p.pid && l.interface == p.interface
                };
                let present = sidestick_input::hidhide::present_game_controllers();
                // Not in our list yet, or listed and not bound yet.
                let unseen = (present.iter())
                    .filter(|p| hid.contains(p))
                    .filter(|p| !ask.listed.iter().any(|l| is(l, p)))
                    .count();
                let unbound = (ask.listed.iter())
                    .filter(|l| ask.unbound.contains(&l.instance))
                    .filter(|l| hid.iter().any(|p| is(l, p)))
                    .count();
                unseen + unbound
            }
            _ => 0,
        };
        drop(blind);
        let hidden_from_us = match not_whitelisted {
            Some(c) if ask.used.is_empty() => {
                (sidestick_input::hidhide::present_game_controllers().iter())
                    .filter(|p| !p.is_vjoy() && c.hides(p.vid, p.pid, p.interface))
                    .filter(|p| {
                        !(ask.listed.iter())
                            .any(|l| l.vid == p.vid && l.pid == p.pid && l.interface == p.interface)
                    })
                    .count()
            }
            _ => 0,
        };
        let controllers = match ask.used.is_empty() {
            true => (ask.listed.iter())
                .filter(|l| !l.is_vjoy() && !sidestick_core::brand::is_panel(l.vid))
                .count(),
            false => 0,
        };
        DeviceFacts {
            used,
            held_unused: held_unused(ask),
            hidden_from_us,
            controllers,
            hiding_unsure: (self.config.as_ref()).is_some_and(|c| c.has_unread_entries()),
            arriving,
            identical: identical(&ask.listed, &ask.used, &ask.leds_found, &ask.bound),
            dropouts: unsteady(),
            need_axes: ask.need_setup.axes.clone(),
            need_leds: ask.need_setup.leds.clone(),
            unlisted: false,
            no_answer: false,
        }
    }

    fn leds(&mut self) -> LedFacts {
        let mut models: Vec<(u16, u16)> =
            (self.ask.listed.iter()).map(|d| (d.vid, d.pid)).collect();
        models.sort_unstable();
        models.dedup();
        LedFacts {
            // The models plugged in, sorted by their HID interfaces: a brand we know says nothing here.
            interfaces: (led_models(&models).into_iter())
                .filter_map(|((vid, pid), product, support)| {
                    use sidestick_output::share::LedSupport;
                    let kind = match support? {
                        LedSupport::Brand => LedKind::Known,
                        LedSupport::Standard => LedKind::Standard,
                        LedSupport::Unknown => LedKind::Unknown,
                    };
                    Some(sidestick_doctor::facts::LedInterface {
                        product,
                        usb: (vid, pid),
                        kind,
                        asked: led_asked(vid, pid),
                    })
                })
                .collect(),
            vendor_tools: match self.ask.uses_leds {
                true => sidestick_doctor::windows::vendor_tools(&self.running),
                false => Vec::new(),
            },
        }
    }

    fn admin(&mut self) -> AdminFacts {
        AdminFacts {
            app: sidestick_doctor::windows::app_elevated(),
            // The engine keeps the last game in front: not once it no longer runs.
            game: (self.ask.game.as_ref())
                .filter(|(pid, _)| self.running.contains_key(pid))
                .map(|(pid, name)| sidestick_doctor::windows::game(*pid, name)),
        }
    }

    fn last_session(&mut self) -> Option<sidestick_doctor::LastSession> {
        // Read once, at start (`run` tells the crash itself at Switch on); "Got it" marks it seen.
        crate::last_session::get()
    }
}

/// Identical devices plugged in, with no serial to tell them apart: by product, and whether one drives a
/// device the profile requires, and whether some have no LEDs found (`leds_found`: the USB parent pairs twins).
/// **Told apart** ("Tell them apart", DESIGN.md "Identical devices" point 1): every one bound (`bound`, by instance) and
/// their labels all different, so the profile knows which is which: no card. One on a new port (not bound) or twins
/// bound on sight (one label): the card, with its button on the first one bound.
fn identical(
    listed: &[DeviceInfo],
    used: &[Used],
    leds_found: &BTreeSet<String>,
    bound: &BTreeMap<String, (DeviceId, String)>,
) -> Vec<IdenticalSet> {
    // (USB IDs, interface, product, how many, how many with their LEDs found, their instances)
    type Set = (u16, u16, Option<u8>, String, usize, usize, Vec<String>);
    let mut sets: Vec<Set> = Vec::new();
    for d in listed.iter().filter(|d| d.serial.is_none()) {
        let found = usize::from(leds_found.contains(&d.instance));
        match sets
            .iter_mut()
            .find(|s| (s.0, s.1, s.2) == (d.vid, d.pid, d.interface))
        {
            Some(s) => {
                s.4 += 1;
                s.5 += found;
                s.6.push(d.instance.clone());
            }
            None => sets.push((
                d.vid,
                d.pid,
                d.interface,
                d.product.clone(),
                1,
                found,
                vec![d.instance.clone()],
            )),
        }
    }
    let told_apart = |instances: &[String]| {
        let labels: Option<BTreeSet<String>> = (instances.iter())
            .map(|i| bound.get(i).map(|(_, l)| l.trim().to_lowercase()))
            .collect();
        labels.is_some_and(|l| l.len() == instances.len())
    };
    (sets.into_iter())
        .filter(|s| s.4 > 1 && !told_apart(&s.6))
        .map(
            |(vid, pid, interface, product, count, found, instances)| IdenticalSet {
                twin: instances.iter().find_map(|i| bound.get(i).map(|b| b.0)),
                product,
                count,
                // "No LED control until then" only while the USB parent hasn't paired them all.
                leds: sidestick_output::brand::LedBrand::of(vid).is_some() && found < count,
                drives_required: used.iter().any(|u| {
                    u.required && !u.serial && (u.vid, u.pid, u.interface) == (vid, pid, interface)
                }),
            },
        )
        .collect()
}

/// The probes, one of a kind at a time in the process (`sidestick_doctor::slot`; DESIGN.md "The doctor", watched all
/// session): the launch's and every light check's. A hung one keeps its slot until it answers; the next check waits on it.
static VJOY_PROBE: sidestick_doctor::slot::Slot<VjoyFacts> =
    sidestick_doctor::slot::Slot::new("vJoy");
/// HidHide's reading, whether its window kept us from it, and what the devices' probe needs from it.
type HidHideRead = (HidHideFacts, bool, RunningNow, Option<Config>);
static HIDHIDE_PROBE: sidestick_doctor::slot::Slot<HidHideRead> =
    sidestick_doctor::slot::Slot::new("HidHide");
static DEVICES_PROBE: sidestick_doctor::slot::Slot<(DeviceFacts, LedFacts)> =
    sidestick_doctor::slot::Slot::new("devices");
static ADMIN_PROBE: sidestick_doctor::slot::Slot<AdminFacts> =
    sidestick_doctor::slot::Slot::new("administrator");

/// A probe still runs past its limit: the doctor checks again every [`BUSY_AGAIN`], so its late answer ends the wait.
/// Atomics only: the engine's loop asks it.
fn probes_hung() -> bool {
    VJOY_PROBE.busy() || HIDHIDE_PROBE.busy() || DEVICES_PROBE.busy() || ADMIN_PROBE.busy()
}

/// HidHide read on a worker: its facts, whether busy, and the programs running and its settings for the devices.
fn hidhide_probe(running: RunningNow) -> HidHideRead {
    let mut probes = AppProbes {
        ask: Ask::default(),
        running,
        config: None,
        busy: false,
    };
    let facts = probes.hidhide();
    (facts, probes.busy, probes.running, probes.config)
}

/// A slot's answer for this check (asked at `asked`), waited for until `until`. None past its limit, or its probe
/// stopped without one (a panic): `late` names it. An answer from a probe started before, a hung one's, asks one more
/// check (it was made with an older check's inputs).
fn got<T: Send + 'static>(
    slot: &'static sidestick_doctor::slot::Slot<T>,
    until: Instant,
    asked: Instant,
    name: &'static str,
    late: &mut Vec<String>,
) -> Option<T> {
    let Some(a) = slot.wait(until) else {
        late.push(match slot.busy() {
            true => name.to_string(),
            false => format!("{name} (its probe stopped)"),
        });
        return None;
    };
    if a.started < asked {
        session_log::quiet(&format!(
            "doctor: {name} answered at last, {:.1} s after its probe started",
            a.started.elapsed().as_secs_f64()
        ));
        CHECK_AGAIN.store(true, Ordering::Relaxed);
    }
    Some(a.value)
}

/// One light check at a time in the process: two waiting on one probe, the second would find its answer taken and
/// call it "didn't answer" (the Off watch's last check still running as the engine's first starts, at Switch on).
static CHECKING: Mutex<()> = Mutex::new(());

/// Runs the light check now, on this thread (the CLI's `doctor`, a [`Watch`]'s thread; never the engine's loop). Each
/// probe runs on a worker of its own and gets [`PROBE_WAIT`], as at the launch (watched all session): past it, "didn't
/// answer" (vJoy, HidHide, the devices' details) or taken as "no" (the administrator). The last session was read at
/// start.
pub fn check(ask: Ask, before: Option<&Report>) -> Report {
    let _one = CHECKING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let t = Instant::now();
    let told = ask.told.clone();
    let until = t + PROBE_WAIT;
    let mut late = Vec::new();
    // The programs running, one look for all the probes.
    let running: RunningNow = std::sync::Arc::new(sidestick_doctor::windows::running());
    let now = std::sync::Arc::clone(&running);
    VJOY_PROBE.start(move || {
        test_hang("vjoy");
        sidestick_doctor::windows::vjoy(&now)
    });
    let now = std::sync::Arc::clone(&running);
    HIDHIDE_PROBE.start(move || {
        test_hang("hidhide");
        hidhide_probe(now)
    });
    let (now, game) = (std::sync::Arc::clone(&running), ask.game.clone());
    ADMIN_PROBE.start(move || AdminFacts {
        app: sidestick_doctor::windows::app_elevated(),
        // The engine keeps the last game in front: not once it no longer runs.
        game: game
            .filter(|(pid, _)| now.contains_key(pid))
            .map(|(pid, name)| sidestick_doctor::windows::game(pid, &name)),
    });
    let vjoy = got(&VJOY_PROBE, until, t, "vJoy", &mut late).unwrap_or(VjoyFacts::NoAnswer);
    let (hidhide, busy, config) = match got(&HIDHIDE_PROBE, until, t, "HidHide", &mut late) {
        Some((facts, busy, _, config)) => (facts, busy, config),
        None => (HidHideFacts::NoAnswer, false, None),
    };
    // The devices read HidHide's settings: their clock starts once it answered or its wait is over, as at the launch.
    let listed = listed_only(&ask);
    let devices_from = Instant::now();
    DEVICES_PROBE.start(move || {
        test_hang("devices");
        let mut probes = AppProbes {
            ask,
            running,
            config,
            busy: false,
        };
        (probes.devices(), probes.leds())
    });
    let (devices, leds) = got(
        &DEVICES_PROBE,
        devices_from + PROBE_WAIT,
        t,
        "the devices",
        &mut late,
    )
    .unwrap_or((listed, LedFacts::default()));
    // Windows' own answer: nothing to say if it doesn't come, taken as "no".
    let admin = got(&ADMIN_PROBE, until, t, "the administrator", &mut late).unwrap_or_default();
    if !late.is_empty() {
        session_log::note(&format!(
            "doctor: {} didn't answer within {} s",
            late.join(", "),
            PROBE_WAIT.as_secs()
        ));
    }
    let gathered = sidestick_doctor::Gathered {
        vjoy: Some(vjoy),
        hidhide: Some((hidhide, busy)),
        devices: Some(devices),
        leds: Some(leds),
        admin: Some(admin),
        last_session: Some(crate::last_session::get()),
    };
    let report = sidestick_doctor::light_check_on(gathered.facts(&told), &told, before, |facts| {
        crate::pretend::apply(facts, &told.needs)
    });
    log_report(&report, t);
    report
}

fn log_report(report: &Report, since: Instant) {
    let s = report.summary();
    session_log::quiet(&format!(
        "doctor: light check in {} ms, {} to fix, {} notes",
        since.elapsed().as_millis(),
        s.to_fix,
        s.notes
    ));
}

/// The notifications for `now` after `before`: at the start (none before), what's to fix; then what appeared,
/// got worse or was fixed (a note fixed says nothing). The last session and the checkup say nothing here (`run`
/// says the crash itself; the checkup comes with the window); an unknown LED model's question has its own toast in
/// the window, only while Off (DESIGN.md "LED control", unknown devices).
pub fn notices(before: Option<&Report>, now: &Report) -> Vec<Notice> {
    // The dropouts and the waits that keep coming have their own notification, once Off (`dropouts`, `waits_said`).
    let quiet = |c: Check| {
        matches!(
            c,
            Check::LastSession
                // Its own notification, On or Off (`Notice::BindingsUnreadable`).
                | Check::BindingsRead
                | Check::Checkup
                | Check::DevicesSteady
                | Check::VjoySteady
                | Check::HidHideSteady
                | Check::LedInterfaces
        )
    };
    // No notification of their own: HidHide's window open, a quiet grey line; the devices out of sight, HidHide's card
    // tells that story (one story, one toast).
    let silent = |f: &sidestick_doctor::Finding| {
        matches!(
            f.problem,
            sidestick_core::setup::Problem::HidHideBusy
                | sidestick_core::setup::Problem::DevicesArriving
                | sidestick_core::setup::Problem::DevicesOutOfSight { .. }
                // An add-on's outage: its own notice tells it, one red flag per outage; a toast at each step
                // (waits, restarting, stopped) would undo that. What no notice says (can't start, as admin, another
                // version, missing names) is said here.
                | sidestick_core::setup::Problem::Addon {
                    what: AddonProblem::Waits
                        | AddonProblem::Restarting
                        | AddonProblem::Stopped
                        | AddonProblem::NoData,
                    ..
                }
        )
    };
    let setup = |check: Check, f: &sidestick_doctor::Finding, change| Notice::Setup {
        check,
        problem: f.problem.clone(),
        level: f.level,
        change,
    };
    let Some(before) = before else {
        return (now.results.iter())
            .filter(|r| !quiet(r.check))
            .flat_map(|r| match &r.outcome {
                Outcome::Checked(found) => found.iter().map(|f| (r.check, f)).collect(),
                Outcome::Waits(_) => Vec::new(),
            })
            .filter(|(_, f)| f.level.to_fix() && !silent(f))
            .map(|(check, f)| setup(check, f, Change::Found))
            .collect();
    };
    let c = now.changes(before);
    let found = (c.appeared.iter()).map(|(check, f)| (check, f, Change::Found));
    let worse = (c.worse.iter()).map(|(check, f)| (check, f, Change::Worse));
    // Better but still to fix (red → orange): said, so its toast takes the red one's place.
    let better = (c.better.iter())
        .filter(|(_, f)| f.level.to_fix())
        .map(|(check, f)| (check, f, Change::Better));
    let fixed = (c.fixed.iter())
        .filter(|(_, f)| f.level.to_fix())
        .map(|(check, f)| (check, f, Change::Fixed));
    (found.chain(worse).chain(better).chain(fixed))
        .filter(|(check, ..)| !quiet(**check))
        .filter(|(_, f, _)| !silent(f))
        .map(|(check, f, change)| setup(*check, f, change))
        .collect()
}

/// Runs the check, says what changed since the process's last report, and keeps this one; nothing if the turn
/// changed meanwhile. The probes run without the lock: [`last`] never waits on them.
fn check_and_tell(ask: Ask, turn: u64) -> Vec<Notice> {
    let before = {
        let last = lock();
        if last.turn != turn {
            return Vec::new();
        }
        last.report.clone()
    };
    let now = check(ask, before.as_ref());
    keep_and_tell(before, now, turn)
}

/// Keeps `now` as the process's last report and says what changed since `before`; nothing if the turn changed since
/// the check started.
fn keep_and_tell(before: Option<Report>, now: Report, turn: u64) -> Vec<Notice> {
    let mut last = lock();
    if last.turn != turn {
        drop(last);
        session_log::quiet("doctor: a light check from an older turn (On / Off) dropped");
        return Vec::new();
    }
    let said = {
        let mut waits = waits();
        let cards = waits.kept();
        for e in waits.seen(&sidestick_doctor::waits::running(&now), Instant::now()) {
            session_log::quiet(&format!(
                "doctor: {:?} ended after {:.1} s ({} this session, {:.1} s in all)",
                e.wait,
                e.lasted.as_secs_f64(),
                e.times,
                e.in_all.as_secs_f64()
            ));
        }
        // A card came up or grew with this report, which was checked before: one more check shows it (the doctor, the
        // footer), as "Got it" asks one.
        if waits.kept() != cards {
            CHECK_AGAIN.store(true, Ordering::Relaxed);
        }
        waits.hush(notices(before.as_ref(), &now))
    };
    last.report = Some(now);
    said
}

/// One more light check is due (a wait's card moved, or a hung probe answered at last with an older check's inputs):
/// [`Watch::look`] checks again.
static CHECK_AGAIN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The session's waits (DESIGN.md "The doctor", "A wait that keeps coming becomes a finding"): counted from each report
/// ([`keep_and_tell`]), their cards in the doctor's facts ([`Told::waits_kept`]). A lock taken once per light check.
static WAITS: Mutex<sidestick_doctor::waits::Waits> =
    Mutex::new(sidestick_doctor::waits::Waits::new());

fn waits() -> std::sync::MutexGuard<'static, sidestick_doctor::waits::Waits> {
    WAITS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// `bindings.toml` not loading, as home last read it ([`Problem::BindingsUnreadable`]): the checks while Off and On both say it.
static BINDINGS_UNREAD: std::sync::Mutex<Option<Problem>> = std::sync::Mutex::new(None);

pub fn set_bindings_unread(problem: Option<Problem>) {
    *(BINDINGS_UNREAD.lock()).unwrap_or_else(std::sync::PoisonError::into_inner) = problem;
}

pub fn bindings_unread() -> Option<Problem> {
    (BINDINGS_UNREAD.lock())
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// The waits whose card is up (the doctor's facts).
pub fn waits_kept() -> Vec<(sidestick_core::setup::Wait, u32, u32)> {
    waits().kept()
}

/// "Got it" on a wait's card: cleared until it comes again.
pub fn got_it_wait(wait: sidestick_core::setup::Wait) {
    waits().got_it(wait);
}

/// Once Off, with the dropouts: the waits' cards, each said once, again only when it came again.
pub fn waits_said() -> Vec<Notice> {
    let said = waits().to_say();
    for n in &said {
        session_log::quiet(&format!("doctor: said {n:?}"));
    }
    said
}

fn lock() -> std::sync::MutexGuard<'static, Last> {
    LAST.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The process's last report (the window's controller's while Off, the engine's while On): a copy, the lock held
/// only to clone it.
pub fn last() -> Option<Report> {
    lock().report.clone()
}

/// A light check has given its verdict this launch: Switch on waits for it (`gui`'s `ON_WAITS`).
pub fn checked() -> bool {
    lock().report.is_some()
}

/// How long each launch probe has to answer (vJoy, HidHide, the administrator, the last session from the launch; the
/// devices' from the device map's first look). Past it, it lands as a problem ("vJoy didn't answer"), the waiter
/// reaches 100 % and the doctor opens on it. The same length as Switch on's own wait (`gui`'s `ON_WAITS`), but not the
/// same clock: the devices' counts from when their probe starts reading (after the listing, up to 15 s, and HidHide's
/// handoff, up to this), so the launch can run past `ON_WAITS` and Switch on then goes without the verdict (the old
/// fallback, logged). The device listing keeps its own 15 s (`device_map::START_WAIT`).
pub const PROBE_WAIT: Duration = Duration::from_secs(10);

/// The devices plugged in that the profile doesn't use, held by another program, and which.
fn held_unused(ask: &Ask) -> Vec<(DeviceId, HeldBy)> {
    (ask.held_unused.iter())
        .map(|&id| (id, crate::holder::who()))
        .collect()
}

/// The devices as the listing alone tells them, their details unread (`no_answer`): the used ones online or not, none
/// known hidden (that needs Windows' plugged-in list and HidHide's settings), so a used one not listed reads offline.
fn listed_only(ask: &Ask) -> DeviceFacts {
    DeviceFacts {
        used: (ask.used.iter())
            .map(|u| {
                let online = ask.online.contains(&u.id);
                UsedDevice {
                    id: u.id,
                    required: u.required,
                    online,
                    recent: ask.recent.contains(&u.id),
                    plugged_in: online,
                    hidden: None,
                    panel: sidestick_core::brand::is_panel(u.vid),
                    busy: u.busy.then(crate::holder::who),
                    doubt: u.doubt,
                }
            })
            .collect(),
        held_unused: held_unused(ask),
        no_answer: true,
        ..Default::default()
    }
}

/// Which launch probes are past [`PROBE_WAIT`]: the ones started with the launch (`since_start`), and the devices'
/// (`since_devices`: since their probe started reading, `None` before).
fn past_limit(since_start: Duration, since_devices: Option<Duration>) -> (bool, bool) {
    (
        since_start >= PROBE_WAIT,
        since_devices.is_some_and(|d| d >= PROBE_WAIT),
    )
}

/// What one of the launch's probes found.
enum Got {
    /// The devices' probe has started reading (HidHide's handoff in, or its wait over): their clock starts.
    DevicesStarted(Instant),
    Admin(AdminFacts),
    LastSession(Option<sidestick_doctor::LastSession>),
}

/// HidHide's launch probe hands the devices' probe what it read (their "hidden" reads HidHide's settings) and the
/// programs running.
type Handoff = std::sync::Arc<(
    Mutex<Option<(RunningNow, Option<Config>)>>,
    std::sync::Condvar,
)>;

/// The launch's light check (DESIGN.md "GUI", "Loading at launch"): the probes that don't need the device map (vJoy,
/// HidHide, who runs as administrator, the last session) start at once, beside DirectInput's listing, each on a thread
/// of its own (vJoy's DLL or HidHide's driver may hang); the devices' and the LEDs' once the map's first look is in
/// ([`Launch::listed`]). Each fact as it comes goes to the waiter (`sidestick_doctor::landing`: a row once it can't change);
/// the report once all are in is the process's first, as any light check's: its notices, the footer, Switch on's
/// verdict. A partial report never reaches [`LAST`] (`ON_WAITS` reads it).
pub struct Launch {
    got: std::sync::mpsc::Receiver<Got>,
    send: std::sync::mpsc::Sender<Got>,
    handoff: Handoff,
    gathered: sidestick_doctor::Gathered,
    told: Told,
    /// The inputs once the map's look is in (the devices' probe started).
    key: Option<Key>,
    /// When the devices' probe started reading, past HidHide's handoff: their [`PROBE_WAIT`] counts from there, not
    /// from the listing (a hung HidHide holds them up to its own limit).
    devices_started: Option<Instant>,
    /// What the listing alone says of the devices, for when their reading hangs (the used ones online or not).
    listed_only: Option<DeviceFacts>,
    turn: u64,
    started: Instant,
    /// A probe timed out: the doctor asks again right after the launch.
    timed_out: bool,
    /// Facts filled in outside a probe's answer since the last pump (the listing's wait over).
    changed: bool,
    view: sidestick_gui::model::LaunchView,
    /// The report is in.
    done: bool,
}

impl Launch {
    /// Starts the probes that don't need the device map. `told`: the profile's needs, read before the map's look;
    /// `devices`: the waiter's device chips; `shown`: the waiter shows at all.
    pub fn begin(
        told: Told,
        devices: Vec<(DeviceId, String, bool)>,
        shown: bool,
        engine: &sidestick_gui::model::EngineSide,
    ) -> Self {
        let (send, got) = std::sync::mpsc::channel();
        let handoff: Handoff = Default::default();
        let (tx, hand) = (send.clone(), std::sync::Arc::clone(&handoff));
        let spawned = std::thread::Builder::new()
            .name("doctor (launch)".into())
            .spawn(move || probe_at_once(&tx, &hand));
        if let Err(e) = spawned {
            session_log::quiet(&format!("doctor: the launch's probes didn't start: {e}"));
        }
        let launch = Self {
            got,
            send,
            handoff,
            gathered: Default::default(),
            told,
            key: None,
            devices_started: None,
            listed_only: None,
            turn: turn(),
            started: Instant::now(),
            timed_out: false,
            changed: false,
            view: sidestick_gui::model::LaunchView {
                shown,
                devices,
                ..Default::default()
            },
            done: false,
        };
        engine.show_launch(launch.view.clone());
        launch
    }

    /// The device map's first look is in: the devices' and the LEDs' probes start (once HidHide's answered).
    pub fn listed(
        &mut self,
        key: Key,
        ask: Ask,
        devices: Vec<(DeviceId, String, bool)>,
        engine: &sidestick_gui::model::EngineSide,
    ) {
        if self.key.is_some() {
            return;
        }
        self.told = ask.told.clone();
        self.key = Some(key);
        self.listed_only = Some(listed_only(&ask));
        let (tx, hand) = (self.send.clone(), std::sync::Arc::clone(&self.handoff));
        // HidHide's answer is waited for until its own time limit: past it, the devices are read without its settings.
        let until = self.started + PROBE_WAIT;
        let started = DEVICES_PROBE.start(move || {
            let (lock, landed) = &*hand;
            let mut read = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            while read.is_none() && Instant::now() < until {
                read = landed
                    .wait_timeout(read, until.saturating_duration_since(Instant::now()))
                    .map_or_else(|e| e.into_inner().0, |(g, _)| g);
            }
            // Their clock starts here, before anything of theirs that may hang (the fallback's `running` too).
            let _ = tx.send(Got::DevicesStarted(Instant::now()));
            let (running, config) = read.clone().unwrap_or_else(|| {
                (
                    std::sync::Arc::new(sidestick_doctor::windows::running()),
                    None,
                )
            });
            drop(read);
            test_slow("devices");
            let mut probes = AppProbes {
                ask,
                running,
                config,
                busy: false,
            };
            (probes.devices(), probes.leds())
        });
        if !started {
            session_log::quiet(
                "doctor: the devices' probe didn't start (one already runs, or no thread)",
            );
            // Nothing will answer: they land at once, so the waiter still reaches its end.
            self.gathered.devices = self.listed_only.clone();
            self.gathered.leds = Some(LedFacts::default());
            self.timed_out = true;
            self.changed = true;
        }
        self.view.progress.listed = true;
        self.view.devices = devices;
        engine.show_launch(self.view.clone());
    }

    /// Takes what the probes found since, says it to the waiter, and once all is in makes the report: its notices
    /// then.
    pub fn pump(&mut self, engine: &sidestick_gui::model::EngineSide) -> Vec<Notice> {
        let mut new = false;
        // The slots' answers, while the launch is on (once its report is made, a late one is the next check's).
        if !self.done {
            let ms = self.started.elapsed().as_millis();
            let mut took = |what: &str| {
                session_log::quiet(&format!("doctor: the launch's {what} in {ms} ms"));
                new = true;
            };
            if let Some(a) = VJOY_PROBE.take() {
                self.gathered.vjoy = Some(a.value);
                took("vJoy");
            }
            if let Some(a) = HIDHIDE_PROBE.take() {
                self.gathered.hidhide = Some((a.value.0, a.value.1));
                took("HidHide");
            }
            if let Some(a) = DEVICES_PROBE.take() {
                self.gathered.devices = Some(a.value.0);
                self.gathered.leds = Some(a.value.1);
                took("devices and LEDs");
            }
        }
        while let Ok(got) = self.got.try_recv() {
            let ms = self.started.elapsed().as_millis();
            let what = match got {
                Got::DevicesStarted(at) => {
                    self.devices_started = Some(at);
                    continue;
                }
                Got::Admin(f) => {
                    self.gathered.admin = Some(f);
                    "administrator"
                }
                Got::LastSession(c) => {
                    // What the start found, for a report (DESIGN.md "The doctor" point 9, step 5).
                    session_log::quiet(&format!("last session: {c:?}"));
                    self.gathered.last_session = Some(c);
                    "last session"
                }
            };
            session_log::quiet(&format!("doctor: the launch's {what} in {ms} ms"));
            new = true;
        }
        new |= self.time_out() | std::mem::take(&mut self.changed);
        if !new || self.done {
            return Vec::new();
        }
        let mut said = Vec::new();
        let landing = match self.gathered.complete() {
            false => sidestick_doctor::landing::landing(&self.gathered, &self.told, |f| {
                crate::pretend::apply_partial(f, &self.told.needs)
            }),
            true => {
                let before = lock().report.clone();
                let now = sidestick_doctor::light_check_on(
                    self.gathered.facts(&self.told),
                    &self.told,
                    before.as_ref(),
                    |f| crate::pretend::apply(f, &self.told.needs),
                );
                log_report(&now, self.started);
                self.done = true;
                said = keep_and_tell(before, now.clone(), self.turn);
                sidestick_doctor::Landing {
                    landed: Group::ALL.to_vec(),
                    report: now,
                }
            }
        };
        for group in &landing.landed {
            if let Some(row) = sidestick_gui::loading::Row::of(*group)
                && !self.view.progress.order.contains(&row)
            {
                self.view.progress.order.push(row);
            }
        }
        self.view.landing = Some(landing);
        engine.show_launch(self.view.clone());
        said
    }

    /// The probes past their time limit ([`PROBE_WAIT`]) land as "didn't answer"; whether any did now.
    fn time_out(&mut self) -> bool {
        let g = &mut self.gathered;
        let (late, devices_late) = past_limit(
            self.started.elapsed(),
            self.devices_started.map(|t| t.elapsed()),
        );
        let mut gone = Vec::new();
        if late && g.vjoy.is_none() {
            g.vjoy = Some(VjoyFacts::NoAnswer);
            gone.push("vJoy");
        }
        if late && g.hidhide.is_none() {
            g.hidhide = Some((HidHideFacts::NoAnswer, false));
            gone.push("HidHide");
        }
        // Windows' own answers: nothing to say if they don't come, they're taken as "no".
        if late && g.admin.is_none() {
            g.admin = Some(AdminFacts::default());
            gone.push("the administrator");
        }
        if late && g.last_session.is_none() {
            g.last_session = Some(None);
            gone.push("the last session");
        }
        if devices_late && g.devices.is_none() {
            // The listing came: Windows did list them, their details' reading hangs.
            g.devices = Some(self.listed_only.clone().unwrap_or_default());
            g.leds = Some(LedFacts::default());
            gone.push("the devices");
        }
        if gone.is_empty() {
            return false;
        }
        self.timed_out = true;
        session_log::note(&format!(
            "doctor: at the launch, {} didn't answer within {} s",
            gone.join(", "),
            PROBE_WAIT.as_secs()
        ));
        true
    }

    /// The device map's first look didn't come within its wait: the devices land as "Windows didn't list your
    /// devices".
    pub fn unlisted(&mut self, key: Key, engine: &sidestick_gui::model::EngineSide) {
        if self.key.is_some() {
            return;
        }
        self.key = Some(key);
        self.gathered.devices = Some(DeviceFacts {
            unlisted: true,
            ..Default::default()
        });
        self.gathered.leds = Some(LedFacts::default());
        self.timed_out = true;
        session_log::note(&format!(
            "doctor: Windows didn't list the devices within {} s",
            crate::device_map::START_WAIT.as_secs()
        ));
        self.view.progress.listed = true;
        self.changed = true;
        engine.show_launch(self.view.clone());
    }

    /// A probe timed out: the doctor asks again once the launch is over (it answers then, or still doesn't).
    pub fn timed_out(&self) -> bool {
        self.timed_out
    }

    /// The first home is handed over: the profile's row lands.
    pub fn profile_in(&mut self, engine: &sidestick_gui::model::EngineSide) {
        let row = sidestick_gui::loading::Row::Profile;
        if !self.view.progress.order.contains(&row) {
            self.view.progress.order.push(row);
            engine.show_launch(self.view.clone());
        }
    }

    /// Its report is in.
    pub fn done(&self) -> bool {
        self.done
    }

    /// The device map's look is in (the devices' probe started).
    pub fn is_listed(&self) -> bool {
        self.key.is_some()
    }

    /// The inputs it checked, once the map's look is in.
    pub fn key(&self) -> Option<Key> {
        self.key.clone()
    }
}

/// The launch's probes that don't need the device map: vJoy and HidHide each on a thread of their own, then who runs as
/// administrator and the last session here.
fn probe_at_once(send: &std::sync::mpsc::Sender<Got>, handoff: &Handoff) {
    let running: RunningNow = std::sync::Arc::new(sidestick_doctor::windows::running());
    // vJoy and HidHide on workers through their slots ([`check`]'s too), each answer taken by [`Launch::pump`].
    let now = std::sync::Arc::clone(&running);
    VJOY_PROBE.start(move || {
        test_slow("vjoy");
        sidestick_doctor::windows::vjoy(&now)
    });
    let (now, hand) = (
        std::sync::Arc::clone(&running),
        std::sync::Arc::clone(handoff),
    );
    HIDHIDE_PROBE.start(move || {
        test_slow("hidhide");
        let read = hidhide_probe(now);
        let (lock, landed) = &*hand;
        *lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) =
            Some((std::sync::Arc::clone(&read.2), read.3.clone()));
        landed.notify_all();
        read
    });
    // The game in front comes later (the engine's, while On): none at the launch.
    test_slow("administrator");
    let _ = send.send(Got::Admin(AdminFacts {
        app: sidestick_doctor::windows::app_elevated(),
        game: None,
    }));
    let _ = send.send(Got::LastSession(crate::last_session::get()));
}

/// Testing the waiter (COMMANDS.md; dev builds only): `SIDESTICK_LAUNCH_SLOW=vjoy=6000,hidhide=20000` holds these
/// launch probes that many milliseconds (`vjoy`, `hidhide`, `administrator`, `devices`; `listing`: the device map's first look), as a slow or hanging driver
/// would.
pub(crate) fn test_slow(probe: &str) {
    #[cfg(debug_assertions)]
    if let Ok(value) = std::env::var("SIDESTICK_LAUNCH_SLOW")
        && let Some(ms) = (value.split(','))
            .filter_map(|p| p.split_once('='))
            .find(|(name, _)| name.trim() == probe)
            .and_then(|(_, ms)| ms.trim().parse::<u64>().ok())
    {
        session_log::quiet(&format!(
            "doctor: SIDESTICK_LAUNCH_SLOW holds the launch's {probe} {ms} ms"
        ));
        std::thread::sleep(Duration::from_millis(ms));
    }
    #[cfg(not(debug_assertions))]
    let _ = probe;
}

/// Testing a wait that keeps coming (COMMANDS.md; dev builds only): `SIDESTICK_PROBE_HANG=vjoy=3` holds the first 3 vJoy
/// probes of the light checks after the launch past [`PROBE_WAIT`], as a driver that freezes now and then would (`hidhide`,
/// `devices` too).
fn test_hang(probe: &str) {
    #[cfg(debug_assertions)]
    if let Ok(value) = std::env::var("SIDESTICK_PROBE_HANG")
        && let Some(n) = (value.split(','))
            .filter_map(|p| p.split_once('='))
            .find(|(name, _)| name.trim() == probe)
            .and_then(|(_, n)| n.trim().parse::<u32>().ok())
    {
        static HUNG: Mutex<BTreeMap<String, u32>> = Mutex::new(BTreeMap::new());
        let mut hung = HUNG
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let done = hung.entry(probe.to_string()).or_default();
        if *done < n {
            *done += 1;
            let k = *done;
            drop(hung);
            session_log::quiet(&format!(
                "doctor: SIDESTICK_PROBE_HANG holds {probe}'s probe {k} of {n} past its limit"
            ));
            std::thread::sleep(PROBE_WAIT + Duration::from_secs(3));
        }
    }
    #[cfg(not(debug_assertions))]
    let _ = probe;
}

/// The red "offline" findings of the last report, said again as the game comes to the front (the start is
/// usually before the game: its sound would be missed).
pub fn still_offline() -> Vec<Notice> {
    let last = lock();
    let Some(r) = last.report.as_ref() else {
        return Vec::new();
    };
    match r.outcome(Check::DevicesOnline) {
        Outcome::Checked(found) => (found.iter())
            .filter(|f| f.level == Level::Red)
            .map(|f| Notice::Setup {
                check: Check::DevicesOnline,
                problem: f.problem.clone(),
                level: f.level,
                change: Change::Found,
            })
            .collect(),
        Outcome::Waits(_) => Vec::new(),
    }
}

/// From how many dropouts in a session a device is said to drop.
pub const DROPOUTS: u32 = 3;

/// Each device's dropouts this session, and how many were said already: the engine counts, the controller says them
/// once Off (DESIGN.md "The doctor", point 3). A lock taken only when a device drops, never per update.
static DROPS: Mutex<std::collections::BTreeMap<DeviceId, (u32, u32)>> =
    Mutex::new(std::collections::BTreeMap::new());

/// A device dropped out, at `left` (Off: counted at its return within the grace). `vid`: its USB vendor ID, if known.
/// Not counted while its maker's configurator was in front, or up to 3 s before (D25): it still shows gone and back,
/// the session log says why; the gap is logged on every dropout of such a maker's device, to tune the margin.
pub fn dropped(device: DeviceId, vid: Option<u16>, left: Instant) {
    if let Some((brand, excuse)) = vid.and_then(|v| crate::vendor_front::excuse(v, left)) {
        use sidestick_doctor::vendor_front::Excuse;
        let why = match excuse {
            Excuse::InFront => "its maker's configurator in front".to_string(),
            Excuse::LeftBefore(gap) => {
                format!(
                    "its maker's configurator left the front {:.1} s before",
                    gap.as_secs_f64()
                )
            }
            Excuse::Counted {
                last_left: Some(gap),
            } => {
                format!(
                    "its maker's configurator last in front {:.1} s before",
                    gap.as_secs_f64()
                )
            }
            Excuse::Counted { last_left: None } => {
                "its maker's configurator not in front".to_string()
            }
        };
        if !excuse.counts() {
            session_log::quiet(&format!(
                "doctor: {device} ({}) dropped out, not counted: {why} (D25)",
                brand.name()
            ));
            return;
        }
        session_log::quiet(&format!("doctor: {device} ({}): {why}", brand.name()));
    }
    let mut drops = DROPS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let entry = &mut drops.entry(device).or_default().0;
    *entry += 1;
    let count = *entry;
    drop(drops);
    session_log::quiet(&format!(
        "doctor: {device} dropped out ({count} this session)"
    ));
}

/// How many times a device dropped out since the app started (its file's "Connection" row).
pub fn dropouts_of(device: DeviceId) -> u32 {
    (DROPS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner))
    .get(&device)
    .map_or(0, |d| d.0)
}

/// Once Off: the devices that dropped [`DROPOUTS`] times or more, each said again only when its count grew.
pub fn dropouts() -> Vec<Notice> {
    let mut drops = DROPS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let said = say_dropouts(&mut drops);
    drop(drops);
    for n in &said {
        session_log::quiet(&format!("doctor: said {n:?}"));
    }
    said
}

fn say_dropouts(drops: &mut std::collections::BTreeMap<DeviceId, (u32, u32)>) -> Vec<Notice> {
    (drops.iter_mut())
        .filter(|(_, (times, said))| *times >= DROPOUTS && times > said)
        .map(|(&device, (times, said))| {
            *said = *times;
            Notice::Dropouts {
                device,
                times: *times,
            }
        })
        .collect()
}

/// "Got it" on a device's dropouts: the count it was given at (cleared until it drops again).
static GOT_IT: Mutex<std::collections::BTreeMap<DeviceId, u32>> =
    Mutex::new(std::collections::BTreeMap::new());

/// The doctor's facts: the devices that dropped [`DROPOUTS`] times or more this session, not "Got it" since.
pub fn unsteady() -> Vec<(DeviceId, u32)> {
    let drops = DROPS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let got = GOT_IT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    (drops.iter())
        .map(|(&d, &(times, _))| (d, times))
        .filter(|&(d, times)| times >= DROPOUTS && got.get(&d).is_none_or(|&g| times > g))
        .collect()
}

/// "Got it" on a device's dropouts card.
pub fn got_it(device: DeviceId) {
    let times = (DROPS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner))
    .get(&device)
    .map_or(0, |d| d.0);
    (GOT_IT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner))
    .insert(device, times);
}

/// Runs the light check when its inputs changed and settled, on a thread of its own.
#[derive(Default)]
pub struct Watch {
    key: Option<Key>,
    since: Option<Instant>,
    /// A change not checked yet.
    due: bool,
    job: Option<JoinHandle<Vec<Notice>>>,
    /// A run ended since [`Watch::take_ended`] last asked: home is built again at once (the window's lines).
    ended: bool,
}

impl Watch {
    /// A run ended since the last time this was asked.
    pub fn take_ended(&mut self) -> bool {
        std::mem::take(&mut self.ended)
    }

    /// The launch's light check ended ([`Launch`]), on the inputs of `key`: this watch takes over from there (no
    /// second check right after it), and home is built again with its report.
    /// `again`: a probe timed out, so the doctor asks again after the calm.
    pub fn launched(&mut self, key: Key, again: bool) {
        self.key = Some(key);
        self.since = Some(Instant::now());
        self.due = again;
        self.ended = true;
    }

    /// Checks again after the calm, the inputs unchanged (the window got the focus back: a program may have started).
    pub fn again(&mut self) {
        self.since = Some(Instant::now());
        self.due = true;
    }

    /// Looks: `key` what the check depends on now, `ask` the inputs when it runs. The notifications once a run ends.
    pub fn look(&mut self, key: Key, ask: impl FnOnce() -> Ask) -> Vec<Notice> {
        if self.key.as_ref() != Some(&key) {
            self.key = Some(key);
            self.since = Some(Instant::now());
            self.due = true;
        }
        let mut said = Vec::new();
        if self.job.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(job) = self.job.take()
        {
            said = job.join().unwrap_or_default();
            self.ended = true;
            if CHECK_AGAIN.swap(false, Ordering::Relaxed) {
                self.again();
            }
        }
        // HidHide's window open, or us off its whitelist (fixing it changes none of the key's inputs, so no
        // look came for 9 s): read again every few seconds, so the doctor sees the change.
        if !self.due
            && self.job.is_none()
            && (HIDHIDE_BUSY.load(Ordering::Relaxed) || blind_watched() || probes_hung())
            && self.since.is_some_and(|t| t.elapsed() >= BUSY_AGAIN)
        {
            self.again();
        }
        let settled = self.since.is_some_and(|t| t.elapsed() >= CALM);
        if self.due && settled && self.job.is_none() {
            self.due = false;
            let ask = ask();
            let turn = turn();
            self.job = std::thread::Builder::new()
                .name("doctor".into())
                .spawn(move || check_and_tell(ask, turn))
                .ok();
        }
        said
    }
}

/// Where reports go by email (DESIGN.md "Releases and reporting", "Reporting", point 5): a mailbox of its own.
pub const REPORT_ADDRESS: &str = "sidestick@ktall.org";

/// "Send by email" (DESIGN.md "LED control", unknown devices): a new email in the user's mail app, to us, with this
/// subject; the text rides on the clipboard (a `mailto:` body is cut past ~2,000 characters in some mail apps). The
/// outcome goes back to the dialog typed; why none opened, for the session log.
///
/// Windows is asked first whether anything takes `mailto:`: its app ID answers for a classic app and a Store app alike
/// ("Brave" for `https`, an AUMID for `ms-settings`; checked on a real PC), its command as a second try. A
/// choice pointing at a mail app since removed (the `mailto:` of that PC) has no app ID, and its command is
/// `OpenWith.exe`, Windows' "pick an app" box: no mail app, no launch. Dev builds: `SIDESTICK_FAKE_MAIL=opened` or
/// `none` says that without asking Windows or opening anything.
pub fn open_mail(subject: &str) -> (sidestick_gui::model::MailOutcome, Option<String>) {
    use sidestick_gui::model::MailOutcome;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    #[cfg(debug_assertions)]
    match std::env::var("SIDESTICK_FAKE_MAIL").as_deref() {
        Ok("opened") => return (MailOutcome::Opened, None),
        Ok("none") => {
            return (
                MailOutcome::NoMailApp,
                Some("SIDESTICK_FAKE_MAIL=none".into()),
            );
        }
        _ => {}
    }
    if let Err(why) = scheme_app("mailto") {
        return (MailOutcome::NoMailApp, Some(why));
    }
    let link = mailto(REPORT_ADDRESS, subject);
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (verb, file) = (wide("open"), wide(&link));
    let done = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    match done as isize > 32 {
        true => (MailOutcome::Opened, None),
        false => (
            MailOutcome::NoMailApp,
            Some(format!("ShellExecute said {}", done as isize)),
        ),
    }
}

/// A web page in the user's browser ("Open a GitHub issue"). `Err`: why not, for the session log. Dev builds:
/// `SIDESTICK_FAKE_BROWSER=none` says none opened, without opening anything.
pub fn open_link(url: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    #[cfg(debug_assertions)]
    if std::env::var("SIDESTICK_FAKE_BROWSER").as_deref() == Ok("none") {
        return Err("SIDESTICK_FAKE_BROWSER=none".into());
    }
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (verb, file) = (wide("open"), wide(url));
    let done = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    match done as isize > 32 {
        true => Ok(()),
        false => Err(format!("ShellExecute said {}", done as isize)),
    }
}

/// What takes this scheme (`mailto`) on this PC (its app ID or its command), or why nothing does.
fn scheme_app(scheme: &str) -> Result<String, String> {
    use windows_sys::Win32::UI::Shell::{
        ASSOCF_IS_PROTOCOL, ASSOCSTR_APPID, ASSOCSTR_COMMAND, AssocQueryStringW,
    };
    let wide: Vec<u16> = scheme.encode_utf16().chain([0]).collect();
    let mut last = String::new();
    for what in [ASSOCSTR_APPID, ASSOCSTR_COMMAND] {
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let hr = unsafe {
            AssocQueryStringW(
                ASSOCF_IS_PROTOCOL,
                what,
                wide.as_ptr(),
                std::ptr::null(),
                buf.as_mut_ptr(),
                &mut len,
            )
        };
        let found =
            String::from_utf16_lossy(&buf[..(len as usize).saturating_sub(1).min(buf.len())]);
        // Windows' own "pick an app" box answers for a scheme nothing takes (`OpenWith.exe "%1"`, as seen for `mailto:`).
        let picker = found.to_ascii_lowercase().contains("openwith.exe");
        if hr >= 0 && !found.trim().is_empty() && !picker {
            return Ok(found);
        }
        last = match picker {
            true => "only Windows' pick-an-app box".to_string(),
            false => format!("0x{hr:08X}"),
        };
    }
    Err(format!("nothing takes {scheme}: ({last})"))
}

/// `mailto:to?subject=…`, the subject percent-encoded (RFC 6068): letters, digits and `-._~` as they are.
fn mailto(to: &str, subject: &str) -> String {
    let mut s = format!("mailto:{to}?subject=");
    for b in subject.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                s.push(b as char)
            }
            _ => s.push_str(&format!("%{b:02X}")),
        }
    }
    s
}

/// The doctor's "Open HidHide" (DESIGN.md "The doctor", point 4): HidHide's own window, through the shell (it asks
/// for admin rights itself). We never drive HidHide: the user sets it up there. `Err`: why it couldn't open. Dev builds:
/// `SIDESTICK_FAKE_HIDHIDE=fail` says it didn't, without starting it.
/// Windows' Game Controllers panel (`joy.cpl`): the doctor's button on a vJoy device with a calibration in Windows.
/// Through `control.exe`: a `.cpl` doesn't answer the shell's plain "open" (nothing opened).
pub fn open_game_controllers() -> Result<(), String> {
    std::process::Command::new("control.exe")
        .arg("joy.cpl")
        .spawn()
        .map(drop)
        .map_err(|e| format!("Windows couldn't start control.exe joy.cpl: {e}"))
}

pub fn open_hidhide() -> Result<(), String> {
    #[cfg(debug_assertions)]
    if std::env::var("SIDESTICK_FAKE_HIDHIDE").as_deref() == Ok("fail") {
        return Err("SIDESTICK_FAKE_HIDHIDE=fail".into());
    }
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let folder = registry_string(r"SOFTWARE\Nefarius Software Solutions e.U.\HidHide", "Path")
        .ok_or("HidHide's folder isn't in the registry")?;
    let exe = Path::new(&folder).join(r"x64\HidHideClient.exe");
    if !exe.exists() {
        return Err(format!("no {}", exe.display()));
    }
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (verb, file) = (wide("open"), wide(&exe.display().to_string()));
    let done = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // Above 32: started (or the admin prompt is up).
    match done as isize > 32 {
        true => Ok(()),
        false => Err(format!(
            "Windows couldn't start {} ({})",
            exe.display(),
            done as isize
        )),
    }
}

/// A string value under HKEY_LOCAL_MACHINE.
fn registry_string(key: &str, value: &str) -> Option<String> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let key_w: Vec<u16> = key.encode_utf16().chain([0]).collect();
    let value_w: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let mut buffer = vec![0u16; 1024];
    let mut size = (buffer.len() * 2) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key_w.as_ptr(),
            value_w.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if result != ERROR_SUCCESS {
        return None;
    }
    let len = (size as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buffer[..len.min(buffer.len())]))
}

/// `sidestick doctor`: the light check, in English. `Err` when something blocks Switch on.
pub fn run_cli(bindings_path: &Path, profile: Option<&Profile>) -> Result<(), String> {
    let map = crate::device_map::start(bindings_path);
    let bindings = crate::bindings::load(bindings_path)?;
    let online = (bindings.devices.iter())
        .map(|b| b.id)
        .filter(|&id| map.present(id).is_some())
        .collect();
    let mut ask = Ask::new(profile, &bindings, &map, online);
    // The game in front doesn't matter here: the terminal is in front.
    ask.game = None;
    // SideStick's own window has them: not another program, and there.
    if sidestick_gui::single::another_runs() {
        for u in ask.used.iter_mut().filter(|u| u.busy) {
            u.busy = false;
            ask.online.insert(u.id);
        }
        ask.held_unused.clear();
    }
    // The add-ons as while Off: the CLI runs none. Their warnings before a real try: the picks looked at once.
    let found = crate::addons::found();
    let admin = crate::addons::admin();
    let pick_on_disk =
        |s: &str| (bindings.addon_needs.get(s)).map(|p| std::path::Path::new(p).is_file());
    let states = (found.addons.iter()).map(|a| {
        (
            a.device,
            a.file.game.clone(),
            crate::addons::off_state(a, admin).warned(crate::addons::file_warning(
                a,
                &bindings,
                pick_on_disk,
            )),
            Vec::new(),
            a.file.needs.as_ref().map(|n| n.name.clone()),
        )
    });
    ask.told.addons = crate::addons::doctor_facts(profile, states, &found.refused);
    let report = check(ask, None);
    let label = |id: DeviceId| crate::run::label_in(&bindings, id);
    match profile {
        Some(p) => println!("The doctor, for profile \"{}\"", p.name),
        None => println!("The doctor (no profile: only the setup)"),
    }
    println!();
    println!("{}", listing(&report, &label));
    match report.switch_on() {
        sidestick_doctor::SwitchOn::Go => Ok(()),
        sidestick_doctor::SwitchOn::Refused { anyway: true } => {
            Err("Switch on is refused for now (\"Switch on anyway\" is possible).".to_string())
        }
        sidestick_doctor::SwitchOn::Refused { anyway: false } => {
            Err("Switch on is refused until the red lines are fixed.".to_string())
        }
    }
}

/// The report's summary ("2 things to fix · 1 note"), in the CLI's English.
pub fn summary(report: &Report) -> String {
    let s = report.summary();
    format!(
        "{}{}",
        match s.to_fix {
            0 => "All good".to_string(),
            1 => "1 thing to fix".to_string(),
            n => format!("{n} things to fix"),
        },
        match s.notes {
            0 => String::new(),
            1 => " · 1 note".to_string(),
            n => format!(" · {n} notes"),
        }
    )
}

/// The doctor's findings in the CLI's English: the summary, then each group's line and its cards (`sidestick doctor`,
/// the report).
pub fn listing(report: &Report, label: &dyn Fn(DeviceId) -> String) -> String {
    let mut out = summary(report);
    out.push('\n');
    for line in report.lines() {
        let state = match line.status {
            Status::Ok => "OK".to_string(),
            Status::Note => "OK".to_string(),
            Status::Orange => "to review".to_string(),
            Status::Yellow => "to set up".to_string(),
            Status::Red => "to fix".to_string(),
            Status::Waits(dep) => format!("waits for {}", check_name(dep)),
        };
        out.push_str(&format!("\n{} ({state})\n", group_name(line.group)));
        for card in report.cards(line.group) {
            out.push_str(&format!(
                "   {} {}\n",
                level_mark(card.finding.level),
                english(&card.finding.problem, label)
            ));
        }
    }
    out
}

fn level_mark(level: Level) -> &'static str {
    match level {
        Level::Red => "[red]   ",
        Level::Orange | Level::Yellow => "[orange]",
        _ => "[note]  ",
    }
}

fn group_name(g: Group) -> &'static str {
    match g {
        Group::Bindings => "bindings.toml",
        Group::Vjoy => "vJoy",
        Group::HidHide => "HidHide",
        Group::Devices => "Devices",
        Group::Leds => "LEDs",
        Group::Addons => "Add-ons",
        Group::Administrator => "Administrator",
        Group::LastSession => "Last session",
        Group::Checkup => "Checkup",
    }
}

fn check_name(c: Check) -> &'static str {
    match c.group() {
        Group::Vjoy if c == Check::VjoyChanging => "the vJoy change",
        g => group_name(g),
    }
}

fn vjoy_version(v: u16) -> String {
    sidestick_output::vjoy::version_string(v)
}

/// A finding in the CLI's English. `label`: a device's name.
pub fn english(problem: &Problem, label: &dyn Fn(DeviceId) -> String) -> String {
    let exe = crate::hidhide::exe_path();
    match problem {
        Problem::VjoyMissing => {
            "vJoy isn't installed: install the maintained fork (BrunnerInnovation/vJoy)."
                .to_string()
        }
        Problem::VjoyDisabled => "vJoy is installed but its driver is off: tick Enable vJoy in vJoy's configuration tool.".to_string(),
        Problem::VjoyNoAnswer => {
            "vJoy didn't answer (its driver may be stuck): asked again by itself.".to_string()
        }
        Problem::HidHideNoAnswer => {
            "HidHide didn't answer: whether games still see your devices is unknown.".to_string()
        }
        Problem::DevicesUnlisted => {
            "Windows didn't list the devices (a game or a driver may be holding them).".to_string()
        }
        Problem::DevicesNoAnswer => {
            "Couldn't finish checking the devices (online, but reading their details hangs): asked again by itself."
                .to_string()
        }
        Problem::VjoyMismatch { dll, driver } => format!(
            "vJoy's DLL ({}) and its driver ({}) aren't the same version: reinstall vJoy.",
            vjoy_version(*dll),
            vjoy_version(*driver)
        ),
        Problem::VjoyLegacy { driver } => format!(
            "vJoy {} is the old abandoned vJoy: the maintained fork (BrunnerInnovation/vJoy) is signed for Windows 10 and 11.",
            vjoy_version(*driver)
        ),
        Problem::VjoyChanging => "vJoy is being changed: wait until it's done.".to_string(),
        Problem::VjoyHeld {
            device,
            holder,
            used,
        } => {
            let who = match (&holder.program, holder.pid) {
                (Some(p), _) => p.clone(),
                (None, Some(pid)) => format!("another program (process {pid})"),
                (None, None) => "another program".to_string(),
            };
            let what = match used {
                true => "Close it to use this profile.",
                false => {
                    "This profile doesn't use it, but two programs feeding vJoy at once can clash: better close it."
                }
            };
            format!("{who} is using vJoy {}. {what}", device.0)
        }
        Problem::VjoyDeviceMissing { device } => {
            format!("vJoy {} isn't set up, and the profile drives it.", device.0)
        }
        Problem::VjoyTooSmall {
            device,
            axes,
            buttons,
            hats,
        } => {
            let mut lacks = Vec::new();
            if !axes.is_empty() {
                let names: Vec<String> = axes
                    .iter()
                    .map(|&a| sidestick_core::config::axis_name(a).to_string())
                    .collect();
                lacks.push(format!("the axes {}", names.join(", ")));
            }
            if let Some(b) = buttons {
                lacks.push(format!("{b} buttons"));
            }
            if let Some(h) = hats {
                lacks.push(format!("{h} hats"));
            }
            format!(
                "vJoy {} lacks what the profile writes to it: it needs {}.",
                device.0,
                lacks.join(", ")
            )
        }
        Problem::HidHideMissing => {
            "HidHide isn't installed: games see your devices as well as vJoy.".to_string()
        }
        Problem::HidHideStopped => {
            "HidHide is installed but its driver isn't loaded: restart Windows and re-install HidHide if it stays."
                .to_string()
        }
        Problem::NotWhitelisted { blocking: true } => {
            format!("HidHide hides your devices from this app: add {exe} to its whitelist.")
        }
        Problem::HidHideStillOpen => {
            format!(
                "HidHide's window is still open: once {exe} is on its whitelist, close it so we can read it."
            )
        }
        Problem::NotWhitelisted { blocking: false } => format!(
            "This app isn't on HidHide's whitelist: once it hides a device, we won't see it. Add {exe}."
        ),
        Problem::HiddenFromUs { device } => format!(
            "{} is hidden from this app by HidHide: add {exe} to its whitelist.",
            label(*device)
        ),
        Problem::NotHidden { device } => format!(
            "{} isn't hidden from games: they see it as well as vJoy.",
            label(*device)
        ),
        Problem::DevicesOutOfSight { devices } => {
            format!("{devices} device(s) out of sight: HidHide hides them from SideStick (see HidHide).")
        }
        Problem::HidHideOff { devices } => {
            format!("HidHide is off: your {devices} device(s) are visible to games.")
        }
        Problem::HidHideUnreadable => {
            "HidHide's settings couldn't be read: check by hand that your devices are hidden."
                .to_string()
        }
        Problem::HidHideBusy => {
            "HidHide's window is open: SideStick reads it again once you close it.".to_string()
        }
        Problem::DevicesArriving => "Looking for your devices...".to_string(),
        Problem::DeviceOffline {
            device,
            doubt: true,
            ..
        } => format!(
            "One like {} is plugged in: it stays offline until you say which one it is, on its card.",
            label(*device)
        ),
        Problem::DeviceOffline {
            device, required, ..
        } => format!(
            "{}{} isn't plugged in: what it drives does nothing.",
            label(*device),
            if *required { "" } else { " (optional)" }
        ),
        Problem::DeviceBusy { device, by, .. } => {
            let how = match by {
                HeldBy::Logitech => {
                    "Logitech's software: quit it from its icon near the clock (closing its window isn't enough)"
                }
                HeldBy::Other => "another program: close it",
            };
            format!(
                "{} is held by {how}, SideStick takes it by itself.",
                label(*device)
            )
        }
        Problem::Dropouts { device, times } => format!(
            "{} dropped out {times} times this session: try another USB port or a powered hub.",
            label(*device)
        ),
        Problem::WaitsKeepComing { wait, times, secs } => {
            let what = match wait {
                sidestick_core::setup::Wait::VjoyNoAnswer => "vJoy didn't answer",
                sidestick_core::setup::Wait::HidHideNoAnswer => "HidHide didn't answer",
                sidestick_core::setup::Wait::DevicesUnlisted => "Windows didn't list the devices",
                sidestick_core::setup::Wait::DevicesNoAnswer => "the devices didn't answer",
            };
            format!("{what} {times} times this session ({secs} s in all): restarting Windows usually frees it.")
        }
        Problem::IdenticalDevices {
            product,
            count,
            leds,
            ..
        } => format!(
            "{count} \"{product}\" with no serial: which is which isn't known{}. The window tells them apart: \"Tell them apart…\" on the doctor's card or in a twin's cog menu.",
            if *leds { " (no LEDs on them yet)" } else { "" }
        ),
        Problem::AxesToCalibrate { devices } => {
            let names: Vec<String> = devices.iter().map(|d| label(*d)).collect();
            format!(
                "Axes to calibrate: {} (the window's doctor sets them up).",
                names.join(", ")
            )
        }
        Problem::LedsToSetUp { devices } => {
            let names: Vec<String> = devices.iter().map(|d| label(*d)).collect();
            format!(
                "LEDs to set up: {} (the window's doctor sets them up).",
                names.join(", ")
            )
        }
        Problem::LedStandard { product } => {
            format!("\"{product}\" has standard LEDs (not in our library, they work).")
        }
        Problem::LedUnknown { product, .. } => {
            format!("\"{product}\" has LEDs we don't know yet.")
        }
        Problem::LedVendorTool { program } => format!(
            "{program} is running: it sets LEDs too, the last one to write wins (close it for ours)."
        ),
        Problem::Addon { game, what, .. } => match what {
            AddonProblem::Waits => format!("{game} telemetry waits for {game}."),
            AddonProblem::Restarting => format!("{game} telemetry crashed: started again after its wait."),
            AddonProblem::Stopped => {
                format!("{game} telemetry stopped: it kept crashing. Start it again from its card on home.")
            }
            AddonProblem::NotWhileAdmin => format!(
                "{game} telemetry is off: SideStick runs as administrator and never starts an add-on then."
            ),
            AddonProblem::CantStart => format!(
                "{game} telemetry can't start: its program isn't in its folder (or isn't the one its list names)."
            ),
            AddonProblem::NeedsFile {
                file,
                trouble: FileTrouble::NotFound,
            } => format!(
                "{game} telemetry can't find {file} in {game}'s folder: point at it with Find it… on its card."
            ),
            AddonProblem::NeedsFile {
                file,
                trouble: FileTrouble::WontLoad,
            } => format!(
                "{game} telemetry found {file} but can't load it (maybe a wrong version): point at another one with Find it… on its card."
            ),
            AddonProblem::FileWarning { file, warning } => match warning {
                FileWarning::PickGone => format!(
                    "{game} telemetry: the {file} it was pointed at is gone. Point at it again with Find it… on its card."
                ),
                FileWarning::Last(FileTrouble::NotFound) => format!(
                    "{game} telemetry couldn't find {file} last time: point at it with Find it… on its card."
                ),
                FileWarning::Last(FileTrouble::WontLoad) => format!(
                    "{game} telemetry couldn't load {file} last time (maybe a wrong version): point at another one with Find it… on its card."
                ),
            },
            AddonProblem::OtherVersion { theirs } => format!(
                "{game} telemetry speaks version {theirs}, this SideStick speaks {}: check the releases page.",
                sidestick_core::game::link::VERSION
            ),
            AddonProblem::NoData => format!("No data from {game}'s server."),
            AddonProblem::Missing(names) => format!(
                "The profile reads names {game} telemetry doesn't have: {}.",
                names.join(", ")
            ),
        },
        Problem::AddonFolder { folder, why } => format!(
            "The add-ons folder's \"{folder}\" isn't run: {}",
            match why {
                Refusal::Unreadable(why) => format!("its addon.toml doesn't read ({why})."),
                Refusal::NotOurs(s) => format!("\"{s}\" isn't one of ours."),
                Refusal::Twice(s) => format!("another folder holds \"{s}\" too, neither runs."),
            }
        ),
        Problem::AppElevated => {
            "SideStick runs as administrator: it never needs to (and it breaks \
             the single copy). Close it, then start it normally."
                .to_string()
        }
        Problem::GameElevated { game, sure } => format!(
            "{game} {}: Windows won't let our keys and mouse buttons reach it (vJoy still works). Bind \
             those actions to vJoy buttons instead.",
            if *sure {
                "runs as administrator"
            } else {
                "may run as administrator (Windows won't say)"
            }
        ),
        Problem::LastSession(s) => last_session_english(s),
        // No path: a report carries this.
        Problem::BindingsUnreadable { error, .. } => {
            match sidestick_core::config::toml_mistake(error) {
                Some((line, why)) => format!("bindings.toml doesn't load, line {line}: {why}."),
                None => "bindings.toml doesn't load.".to_string(),
            }
        }
        Problem::CheckupNotRun => "The checkup (the deep probes and baselines) hasn't run yet.".to_string(),
        Problem::CheckupLater => "The checkup was put off (\"Later\").".to_string(),
        Problem::SlowReports { device, hz } => format!(
            "{} reports only {hz} times a second (its calibration measured it): try another USB port.",
            label(*device)
        ),
        Problem::NotSignaling { device } => format!(
            "{} doesn't signal its data (D14): it's read every millisecond instead.",
            label(*device)
        ),
        Problem::Noisier {
            device,
            axis,
            tenths,
        } => format!(
            "{}: {} shakes {:.1} times more at rest than at its calibration.",
            label(*device),
            sidestick_core::config::axis_name(*axis),
            f64::from(*tenths) / 10.0
        ),
        Problem::VjoyNoReadBack { device } => format!(
            "vJoy {} was written and never read back: games won't see it either.",
            device.0
        ),
        Problem::VjoyCalibrated { device } => format!(
            "vJoy {} has a calibration in Windows: games get it rescaled (reset it in joy.cpl, every vJoy Device).",
            device.0
        ),
        Problem::SlowDeviceList { ms } => {
            format!("Windows took {ms} ms to list or open the devices (a ghost device or a driver).")
        }
    }
}

/// The last session's finding in the CLI's English (DESIGN.md "The doctor" point 9, step 5).
fn last_session_english(s: &sidestick_doctor::LastSession) -> String {
    use sidestick_core::notice::StopCause;
    use sidestick_doctor::LastEnd;
    let cause = |c: Option<StopCause>| match c {
        Some(StopCause::HelperTwice(h)) => {
            format!("{} crashed twice", crate::notify::helper_name(h))
        }
        Some(StopCause::VJoyWrite) => "vJoy stopped answering".to_string(),
        Some(StopCause::WindowCrashes) => "the window crashed too often".to_string(),
        Some(StopCause::WindowWontOpen) => "a new window couldn't open".to_string(),
        None => "the cause isn't known".to_string(),
    };
    let seen = if s.seen { " (seen)" } else { "" };
    match s.end {
        LastEnd::Crashed { cause: c, more } => {
            let more = match more {
                0 => String::new(),
                n => format!(", and {n} more crash files before it"),
            };
            format!(
                "The last session crashed: {}{more}. Its crash file is in the crashes folder{seen}.",
                cause(c)
            )
        }
        LastEnd::Stopped(c) => {
            format!("The last session switched off by itself: {}{seen}.", cause(c))
        }
        LastEnd::EndedBadly => {
            "The last session didn't end normally (the PC restarted or lost power?); nothing crashed.".to_string()
        }
    }
}

/// The LED models plugged in and how each is known (DESIGN.md "LED control", unknown devices): read again only when
/// the models plugged in change, not at every light check (each look opens their HID interfaces).
fn led_models(models: &[(u16, u16)]) -> Vec<LedModel> {
    let mut cache = LED_MODELS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((seen, found)) = cache.as_ref()
        && seen.as_slice() == models
    {
        return found.clone();
    }
    let found = sidestick_output::brand::led_models(models);
    *cache = Some((models.to_vec(), found.clone()));
    found
}

/// The model has LEDs we can't drive yet, as the doctor's last look at the plugged models found (its LED check: an
/// unknown model, asked about or not). Not looked at yet, or unplugged since: no. Dev builds only:
/// `SIDESTICK_FAKE_UNKNOWN_LEDS=1` says yes for every model whose LEDs we don't drive ("Modes, the tree"'s last tip,
/// COMMANDS.md).
pub fn leds_unknown(vid: u16, pid: u16) -> bool {
    if cfg!(debug_assertions)
        && std::env::var_os("SIDESTICK_FAKE_UNKNOWN_LEDS").is_some()
        && !sidestick_output::brand::has_leds(vid, pid)
    {
        return true;
    }
    let cache = LED_MODELS.lock().unwrap_or_else(|e| e.into_inner());
    (cache.as_ref()).is_some_and(|(_, found)| {
        found.iter().any(|(usb, _, support)| {
            *usb == (vid, pid)
                && matches!(support, Some(sidestick_output::share::LedSupport::Unknown))
        })
    })
}

type LedModel = (
    (u16, u16),
    String,
    Option<sidestick_output::share::LedSupport>,
);

/// The models last looked at, and what was found.
type LedModels = (Vec<(u16, u16)>, Vec<LedModel>);

static LED_MODELS: Mutex<Option<LedModels>> = Mutex::new(None);

/// The LED models already asked "help us add it?" (`settings.toml [doctor] led_asked`): read once, then kept here as
/// the window answers.
static LED_ASKED: Mutex<Option<sidestick_core::config::DoctorSettings>> = Mutex::new(None);

fn led_asked_list<T>(f: impl FnOnce(&mut sidestick_core::config::DoctorSettings) -> T) -> T {
    let mut asked = LED_ASKED.lock().unwrap_or_else(|e| e.into_inner());
    let doctor = asked.get_or_insert_with(|| {
        crate::notify::load_settings()
            .map(|s| s.doctor)
            .unwrap_or_default()
    });
    f(doctor)
}

/// This model was asked already, answered either way: never again on this PC.
pub fn led_asked(vid: u16, pid: u16) -> bool {
    led_asked_list(|d| d.led_asked(vid, pid))
}

/// "No thanks", or the share sent or copied: kept for this launch (its file written by the caller).
pub fn keep_led_asked(vid: u16, pid: u16) {
    led_asked_list(|d| {
        if !d.led_asked(vid, pid) {
            d.led_asked
                .push(sidestick_core::config::led_model(vid, pid));
        }
    });
}

/// The share's text for each unknown model the report asks about (its dialog shows it in full): built once per model
/// and launch, as the dialog may open any time.
pub fn led_shares(report: &Report) -> Vec<sidestick_gui::model::LedShare> {
    let mut built = LED_SHARES.lock().unwrap_or_else(|e| e.into_inner());
    let mut out = Vec::new();
    for r in &report.results {
        let Outcome::Checked(found) = &r.outcome else {
            continue;
        };
        for f in found {
            let Problem::LedUnknown { product, usb, .. } = &f.problem else {
                continue;
            };
            let text = match built.iter().find(|(m, _)| m == usb) {
                Some((_, text)) => text.clone(),
                None => {
                    let Some(text) = share_text(usb.0, usb.1) else {
                        continue;
                    };
                    built.push((*usb, text.clone()));
                    text
                }
            };
            out.push(sidestick_gui::model::LedShare {
                usb: *usb,
                product: product.clone(),
                subject: sidestick_output::share::subject(product, usb.0, usb.1),
                text,
                to: REPORT_ADDRESS.to_string(),
                copy: share_outcome(ShareOf::Led(usb.0, usb.1), false),
                send: share_outcome(ShareOf::Led(usb.0, usb.1), true),
            });
        }
    }
    out
}

static LED_SHARES: Mutex<Vec<((u16, u16), String)>> = Mutex::new(Vec::new());

/// What was shared (an LED model, the report) and its button: "Copy" (`false`) or "Send by email" (`true`).
type ShareKey = (ShareOf, bool);

/// The last "Copy" and "Send by email" of each model and of the report this launch, and how each went.
static SHARE_OUTCOMES: Mutex<Vec<(ShareKey, sidestick_gui::model::ShareOutcome)>> =
    Mutex::new(Vec::new());

/// "Copy" (`send` false) or "Send by email" went this way for this model or the report: its dialog says so
/// (`LedShare::copy`, `ReportView::send`…).
pub fn keep_share_outcome(what: ShareOf, send: bool, outcome: sidestick_gui::model::ShareOutcome) {
    let mut kept = SHARE_OUTCOMES.lock().unwrap_or_else(|e| e.into_inner());
    kept.retain(|(k, _)| *k != (what, send));
    kept.push(((what, send), outcome));
}

pub fn share_outcome(what: ShareOf, send: bool) -> Option<sidestick_gui::model::ShareOutcome> {
    let kept = SHARE_OUTCOMES.lock().unwrap_or_else(|e| e.into_inner());
    kept.iter()
        .find(|(k, _)| *k == (what, send))
        .map(|(_, s)| *s)
}

/// The share's text for a model plugged in. The pretend switch's "Mystery panel" (dev builds) gets a sample device,
/// so its dialog can be tried without one.
fn share_text(vid: u16, pid: u16) -> Option<String> {
    let device = match sidestick_output::brand::share_device(vid, pid) {
        Some(device) => device,
        None if crate::pretend::checks().contains(&Check::LedInterfaces) => {
            sidestick_output::share::sample()
        }
        None => return None,
    };
    let date = crate::crash::stamp();
    let date = date.split('_').next().unwrap_or_default().to_string();
    Some(sidestick_output::share::text(
        &device,
        &sidestick_core::build::describe(),
        &date,
    ))
}

/// `sidestick doctor --share 044F:B687`: the share's text for that model, as its dialog shows it.
pub fn print_share(model: &str) -> std::process::ExitCode {
    let ids = model.split_once(':').and_then(|(v, p)| {
        Some((
            u16::from_str_radix(v, 16).ok()?,
            u16::from_str_radix(p, 16).ok()?,
        ))
    });
    let Some((vid, pid)) = ids else {
        eprintln!("give the model as VID:PID in hex, e.g. 044F:B687 (`sidestick list` shows them)");
        return std::process::ExitCode::FAILURE;
    };
    match share_text(vid, pid) {
        Some(text) => {
            print!("{text}");
            std::process::ExitCode::SUCCESS
        }
        None => {
            eprintln!("no device {vid:04X}:{pid:04X} plugged in");
            std::process::ExitCode::FAILURE
        }
    }
}

/// What the doctor keeps between launches (`[doctor]` in `settings.toml`) and the startup choices of its Startup line
/// (`[gui] start_on`, `start_in_tray`, `tray`): read once, on first use, then kept here as the window changes them
/// (DESIGN.md "The doctor", point 9, step 3). Unreadable settings: the defaults (first run), said at launch already.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Kept {
    pub first_run_done: bool,
    pub checkup: sidestick_core::config::CheckupSetting,
    pub start_on: bool,
    pub start_in_tray: bool,
    pub tray: bool,
}

impl Kept {
    pub fn from_settings(s: &sidestick_core::config::Settings) -> Self {
        Self {
            first_run_done: s.doctor.first_run_done,
            checkup: s.doctor.checkup,
            start_on: s.gui.start_on,
            start_in_tray: s.gui.start_in_tray,
            tray: s.gui.tray,
        }
    }

    /// The light check's view of it.
    pub fn checkup_state(&self) -> CheckupState {
        use sidestick_core::config::CheckupSetting as S;
        match self.checkup {
            S::Never => CheckupState::NeverRun,
            S::Later => CheckupState::Later,
            S::Done => CheckupState::Done,
        }
    }
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

/// What's kept, read from `settings.toml` the first time.
pub fn kept() -> Kept {
    let mut kept = KEPT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *kept.get_or_insert_with(|| {
        crate::notify::load_settings()
            .map(|s| Kept::from_settings(&s))
            .unwrap_or_default()
    })
}

/// The window changed it (a startup choice, first run over): kept for this launch, its file written by the caller.
pub fn keep(change: impl FnOnce(&mut Kept)) {
    let mut now = kept();
    change(&mut now);
    *KEPT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(now);
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    /// D25: a Virpil device dropping while VPC_JOY_SETUP is in front leaves the count (the finding, the Connection row)
    /// alone; another maker's device dropping then counts.
    #[test]
    fn a_dropout_with_the_makers_configurator_in_front_is_not_counted() {
        use sidestick_core::brand::Brand;
        use sidestick_core::input::DeviceId;
        use std::time::{Duration, Instant};
        let virpil = DeviceId(uuid::Uuid::from_u128(0xD25_0001));
        let vkb = DeviceId(uuid::Uuid::from_u128(0xD25_0002));
        let now = Instant::now();
        let _forget = crate::vendor_front::Seeded;
        crate::vendor_front::seed(Some(Brand::Virpil), now - Duration::from_secs(1));
        super::dropped(virpil, Some(0x3344), now);
        assert_eq!(super::dropouts_of(virpil), 0, "VPC_JOY_SETUP in front");
        super::dropped(vkb, Some(0x231D), now);
        assert_eq!(super::dropouts_of(vkb), 1, "another maker's device counts");
        super::dropped(virpil, None, now);
        assert_eq!(super::dropouts_of(virpil), 1, "no vendor ID known: counted");
    }

    /// The real Windows lookup (this PC's own apps: not on CI). `cargo test -p sidestick-app scheme_app -- --ignored
    /// --nocapture` prints what takes `mailto:` here.
    #[test]
    #[ignore = "reads this PC's default apps"]
    fn scheme_app_finds_the_browser_and_nothing_for_a_made_up_scheme() {
        assert!(
            super::scheme_app("https").is_ok(),
            "{:?}",
            super::scheme_app("https")
        );
        assert!(super::scheme_app("sidestick-nope").is_err());
        assert!(super::scheme_app("ms-settings").is_ok(), "a Store app");
        println!("mailto: {:?}", super::scheme_app("mailto"));
    }

    use sidestick_doctor::facts::{AdminFacts, Facts, GameFacts};

    use super::*;

    /// Watched all session: a later light check's vJoy probe past its limit is "didn't answer"
    /// ([`check`]'s fallback); three of those in a session put the vJoy card up, on its steady line.
    #[test]
    fn a_vjoy_probe_past_its_limit_three_times_puts_its_card_up() {
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let mut late = Vec::new();
        let mut waits = sidestick_doctor::waits::Waits::new();
        for k in 0..3 {
            let mut hung = facts();
            // A probe that never answers: each check waits on it past its limit, none starts another.
            static HUNG: sidestick_doctor::slot::Slot<VjoyFacts> =
                sidestick_doctor::slot::Slot::new("test");
            HUNG.start(|| {
                loop {
                    std::thread::park();
                }
            });
            let now = Instant::now();
            hung.vjoy = got(&HUNG, now, now, "vJoy", &mut late).unwrap_or(VjoyFacts::NoAnswer);
            waits.seen(&sidestick_doctor::waits::running(&eval(&hung)), at(k * 20));
            // Its late answer: the wait's end.
            waits.seen(
                &sidestick_doctor::waits::running(&eval(&facts())),
                at(k * 20 + 12),
            );
        }
        assert_eq!(late, ["vJoy"; 3]);
        let mut f = facts();
        f.waits_kept = waits.kept();
        let card = (eval(&f).results.into_iter())
            .find(|r| r.check == Check::VjoySteady)
            .map(|r| r.outcome);
        assert!(
            matches!(
                &card,
                Some(sidestick_doctor::report::Outcome::Checked(found)) if matches!(
                    found.as_slice(),
                    [f] if f.problem == Problem::WaitsKeepComing {
                        wait: sidestick_core::setup::Wait::VjoyNoAnswer,
                        times: 3,
                        secs: 36,
                    }
                )
            ),
            "{card:?}"
        );
    }

    /// HidHide hangs, the listing is in at 0.25 s, the devices' probe only starts reading once HidHide's wait is over
    /// (10 s). Their own 10 s count from there, not from the listing.
    #[test]
    fn a_hung_hidhide_doesnt_cut_the_devices_short() {
        let s = Duration::from_secs_f64;
        // 10.3 s in: HidHide (and the rest) past their limit, the devices 0.3 s into theirs.
        assert_eq!(past_limit(s(10.3), Some(s(0.3))), (true, false));
        // Their probe not started yet: never late, however long the launch.
        assert_eq!(past_limit(s(30.0), None), (true, false));
        // Their own limit reached.
        assert_eq!(past_limit(s(20.0), Some(s(10.0))), (true, true));
        assert_eq!(past_limit(s(9.9), None), (false, false));
    }

    /// Twins without a serial: the card says "No LED control until then" only while the USB parent hasn't paired
    /// them all, and never for a brand whose LEDs we don't drive.
    #[test]
    fn twins_paired_by_their_usb_parent_keep_their_leds_on_the_card() {
        let twin = |instance: &str, vid: u16| DeviceInfo {
            instance: instance.into(),
            name: "Pad".into(),
            product: "Pad".into(),
            vid,
            pid: 0x0CE6,
            path: None,
            serial: None,
            interface: None,
            axes: Vec::new(),
            buttons: 0,
            hats: 0,
        };
        let listed = [twin("a", 0x054C), twin("b", 0x054C)];
        let found = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
        let leds = |ids: &[&str]| identical(&listed, &[], &found(ids), &BTreeMap::new())[0].leds;
        assert!(!leds(&["a", "b"]), "both paired");
        assert!(leds(&["a"]), "one not found");
        assert!(leds(&[]));
        let others = [twin("a", 0x044F), twin("b", 0x044F)];
        let set = identical(&others, &[], &found(&[]), &BTreeMap::new());
        assert_eq!((set.len(), set[0].count, set[0].leds), (1, 2, false));
    }

    /// Told apart ("Tell them apart"): every twin bound with a label of its own, no card; one label for both (bound on
    /// sight) or one not bound (a new port): the card, its button on the first bound.
    #[test]
    fn twins_told_apart_have_no_card() {
        let twin = |instance: &str| DeviceInfo {
            instance: instance.into(),
            name: "VPC WarBRD".into(),
            product: "VPC WarBRD".into(),
            vid: 0x3344,
            pid: 0x40D7,
            path: None,
            serial: None,
            interface: Some(0),
            axes: Vec::new(),
            buttons: 30,
            hats: 0,
        };
        let listed = [twin("a"), twin("b")];
        let id = |n| DeviceId(uuid::Uuid::from_u128(n));
        let bound = |labels: &[(&str, u128, &str)]| {
            (labels.iter())
                .map(|(i, n, l)| (i.to_string(), (id(*n), l.to_string())))
                .collect::<BTreeMap<_, _>>()
        };
        let sets = |b| identical(&listed, &[], &BTreeSet::new(), &b);
        assert!(sets(bound(&[("a", 1, "Left"), ("b", 2, "Right")])).is_empty());
        let same = sets(bound(&[("a", 1, "VPC WarBRD"), ("b", 2, "vpc warbrd ")]));
        assert_eq!(same[0].twin, Some(id(1)), "one label: the card, its button");
        let moved = sets(bound(&[("b", 2, "Right")]));
        assert_eq!(moved[0].twin, Some(id(2)), "one on a new port");
        assert_eq!(sets(BTreeMap::new())[0].twin, None, "none bound: no button");
    }

    #[test]
    fn the_email_link_carries_only_the_subject() {
        assert_eq!(
            mailto(
                "sidestick@ktall.org",
                "[SideStick report] LED details: TWCS (044F:B687)"
            ),
            "mailto:sidestick@ktall.org?subject=%5BSideStick%20report%5D%20LED%20details%3A%20TWCS%20%28044F%3AB687%29"
        );
        // The report's subject carries the user's own first line: nothing in it can cut or extend the link.
        assert_eq!(
            mailto("a@b.c", "x & y? #1 100% é · ok"),
            "mailto:a@b.c?subject=x%20%26%20y%3F%20%231%20100%25%20%C3%A9%20%C2%B7%20ok"
        );
    }

    /// A look past the wait (a slow run) or a dropped result left the veil up for good.
    #[test]
    fn the_blind_watch_runs_on_while_the_devices_still_show_arriving() {
        let t = Instant::now();
        let at = |s: u64| t + Duration::from_secs(s);
        assert!(!keep_watching(None, t, false));
        assert!(keep_watching(Some(Blind::Now), t, false));
        let cleared = Some(Blind::Cleared(t));
        assert!(
            keep_watching(cleared, at(11), false),
            "the wait and one more look"
        );
        assert!(!keep_watching(cleared, at(12), false), "then it stops");
        assert!(
            keep_watching(cleared, at(60), true),
            "not while the veil is up"
        );
        assert!(keep_watching(None, at(60), true));
    }

    fn facts() -> Facts {
        Facts {
            bindings: None,
            waits_kept: Vec::new(),
            addons: Default::default(),
            vjoy: VjoyFacts::Ready {
                driver: 0x222,
                devices: BTreeMap::new(),
            },
            vjoy_changing: false,
            hidhide: HidHideFacts::Read {
                active: true,
                whitelisted: true,
            },
            hidhide_busy: false,
            devices: DeviceFacts::default(),
            leds: LedFacts::default(),
            admin: AdminFacts::default(),
            last_session: Some(sidestick_doctor::LastSession {
                end: sidestick_doctor::LastEnd::Crashed {
                    cause: None,
                    more: 0,
                },
                seen: false,
            }),
            checkup: CheckupState::NeverRun,
            checkup_found: vec![],
        }
    }

    fn eval(f: &Facts) -> Report {
        Report::evaluate(f, &VjoyNeeds::default())
    }

    #[test]
    fn a_device_dropping_3_times_is_said_once_off_then_again_when_it_grows() {
        let d = DeviceId(uuid::Uuid::from_u128(1));
        let mut drops = std::collections::BTreeMap::new();
        drops.insert(d, (2, 0));
        assert!(
            say_dropouts(&mut drops).is_empty(),
            "twice: a cable knocked"
        );
        drops.get_mut(&d).unwrap().0 = 3;
        assert_eq!(
            say_dropouts(&mut drops),
            [Notice::Dropouts {
                device: d,
                times: 3
            }]
        );
        assert!(say_dropouts(&mut drops).is_empty(), "said once");
        drops.get_mut(&d).unwrap().0 = 4;
        assert_eq!(say_dropouts(&mut drops).len(), 1, "again: it grew");
    }

    /// An add-on's outage is its notice's story: never a doctor toast, at the start or after. What no notice says
    /// (can't start, as admin, another version, missing names) is a toast like any finding.
    #[test]
    fn an_add_ons_outage_is_its_notices_story_the_rest_a_toast() {
        use sidestick_core::game::addon::AddonState;
        let fact = |n: u128, state| sidestick_doctor::facts::AddonFact {
            device: DeviceId(uuid::Uuid::from_u128(n)),
            game: "Fake".into(),
            required: true,
            state,
            missing: Vec::new(),
            needs: None,
        };
        let with = |states: &[AddonState]| {
            let mut f = facts();
            f.last_session = None;
            f.checkup = CheckupState::Done;
            f.addons.used = (states.iter().enumerate())
                .map(|(i, s)| fact(i as u128 + 30, *s))
                .collect();
            eval(&f)
        };
        let addon_notices = |n: Vec<Notice>| -> Vec<AddonProblem> {
            (n.into_iter())
                .filter_map(|n| match n {
                    Notice::Setup {
                        problem: Problem::Addon { what, .. },
                        ..
                    } => Some(what),
                    _ => None,
                })
                .collect()
        };
        let quiet = [
            AddonState::Waiting,
            AddonState::Restarting { crashes: 1 },
            AddonState::Stopped,
        ];
        assert!(addon_notices(notices(None, &with(&quiet))).is_empty());
        let before = with(&[AddonState::Idle; 3]);
        assert!(addon_notices(notices(Some(&before), &with(&quiet))).is_empty());
        assert_eq!(
            addon_notices(notices(None, &with(&[AddonState::Broken]))),
            [AddonProblem::CantStart]
        );
    }

    #[test]
    fn at_the_start_only_whats_to_fix_is_said_and_never_the_crash_or_the_checkup() {
        let mut f = facts();
        f.devices.arriving = 1;
        assert!(
            notices(None, &eval(&f)).is_empty(),
            "notes and the crash file: nothing"
        );
        f.admin.app = true;
        let said = notices(None, &eval(&f));
        assert!(
            matches!(
                &said[..],
                [Notice::Setup {
                    problem: Problem::AppElevated,
                    change: Change::Found,
                    ..
                }]
            ),
            "{said:?}"
        );
    }

    /// Off HidHide's whitelist with a new user's controllers hidden: HidHide's red is said, the Devices' orange "out of
    /// sight" line isn't (one story, one toast), at the start and as it appears.
    #[test]
    fn devices_out_of_sight_never_notify_of_their_own() {
        let mut f = facts();
        f.hidhide = HidHideFacts::Read {
            active: true,
            whitelisted: false,
        };
        f.devices.hidden_from_us = 3;
        let report = eval(&f);
        assert_eq!(
            report.summary().to_fix,
            eval(&facts()).summary().to_fix + 2,
            "both counted in the summary"
        );
        for said in [
            notices(None, &report),
            notices(Some(&eval(&facts())), &report),
        ] {
            assert!(
                matches!(
                    &said[..],
                    [Notice::Setup {
                        problem: Problem::NotWhitelisted { .. },
                        ..
                    }]
                ),
                "{said:?}"
            );
        }
    }

    /// A finding's turns are one toast: keyed on the check, as `Report::changes` pairs them.
    /// HidHide not answering (orange) turning into HidHide stopped (red) is worse, in the same toast; its
    /// "fixed" must still end it.
    /// The devices not answering, worse into Windows not listing them, replace it.
    #[test]
    fn a_finding_s_turns_are_one_story_even_when_its_problem_changes() {
        let story = |said: &[Notice]| {
            assert_eq!(said.len(), 1, "{said:?}");
            said[0].story()
        };
        let mut no_answer = facts();
        no_answer.hidhide = HidHideFacts::NoAnswer;
        let mut stopped = facts();
        stopped.hidhide = HidHideFacts::Stopped;
        let first = story(&notices(Some(&eval(&facts())), &eval(&no_answer)));
        let worse = notices(Some(&eval(&no_answer)), &eval(&stopped));
        assert_eq!(story(&worse), first, "worse, the same story");
        let fixed = notices(Some(&eval(&stopped)), &eval(&facts()));
        assert_eq!(story(&fixed), first, "its fixed ends the first toast");

        let mut quiet = facts();
        quiet.devices.no_answer = true;
        let mut unlisted = quiet.clone();
        unlisted.devices.unlisted = true;
        let first = story(&notices(Some(&eval(&facts())), &eval(&quiet)));
        let worse = notices(Some(&eval(&quiet)), &eval(&unlisted));
        assert!(
            matches!(
                &worse[..],
                [Notice::Setup {
                    problem: Problem::DevicesUnlisted,
                    change: Change::Worse,
                    ..
                }]
            ),
            "{worse:?}"
        );
        assert_eq!(story(&worse), first, "in place, not a second toast");
    }

    #[test]
    fn then_what_appears_gets_worse_or_is_fixed_and_a_note_gone_says_nothing() {
        let before = facts();
        let mut now = facts();
        now.devices.arriving = 1;
        now.admin.game = Some(GameFacts {
            name: "StarCitizen.exe".into(),
            elevated: Some(true),
        });
        let said = notices(Some(&eval(&before)), &eval(&now));
        // The devices on their way: a note with no notification of its own.
        assert_eq!(said.len(), 1, "the game only: {said:?}");
        // Both gone: only the game's warning says "fixed".
        let said = notices(Some(&eval(&now)), &eval(&before));
        assert!(
            matches!(
                &said[..],
                [Notice::Setup {
                    problem: Problem::GameElevated { .. },
                    change: Change::Fixed,
                    ..
                }]
            ),
            "{said:?}"
        );
    }
}
