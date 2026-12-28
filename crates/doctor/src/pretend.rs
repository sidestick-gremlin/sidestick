//! The pretend switch (DESIGN.md "The doctor", point 9, step 3, "Tested like a new user"): faults laid over the
//! real probes' facts, so first run and the doctor are walked as on a broken PC without touching vJoy or HidHide.
//! Pure: the app reads `SIDESTICK_DOCTOR_FAKE` in dev builds only and keeps which faults are still there.
//!
//! Safe by construction: the light check also checks the real facts and each check keeps the worse
//! ([`crate::Report::worse_of`]), so whatever a fault changes, a pretend run never says better than the real PC.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use sidestick_core::input::DeviceId;
use sidestick_core::notice::{Helper, StopCause};
use sidestick_core::output::VJoyId;
use sidestick_core::passthrough::Layout;
use sidestick_core::setup::{Holder, LastEnd, LastSession};

use crate::check::Check;
use crate::facts::{
    Facts, GameFacts, HidHideFacts, IdenticalSet, LedInterface, LedKind, VjoyFacts, VjoyNeeds,
};
use crate::report::Report;

/// One fault the pretend switch can lay over the facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Fault {
    VjoyMissing,
    VjoyDisabled,
    VjoyMismatch,
    VjoyLegacy,
    /// No vJoy device enabled.
    VjoyNoDevice,
    /// A vJoy device the profile uses held by another program (Joystick Gremlin).
    VjoyHeld,
    /// A vJoy device lacking an axis or buttons the profile writes to.
    VjoyTooSmall,
    HidHideMissing,
    HidHideStopped,
    HidHideOff,
    /// Our exe not on HidHide's whitelist, a used device hidden from us too: red.
    NotWhitelisted,
    /// A used device not hidden from games.
    NotHidden,
    HidHideUnreadable,
    RequiredAway,
    OptionalAway,
    /// Two identical devices without serial, driving nothing required.
    Identical,
    /// Two identical devices without serial, one driving a required device.
    IdenticalRequired,
    /// A used device's axes not calibrated yet: the setup's asking toast ("Toasts that stack", step 3).
    AxesToCalibrate,
    Dropouts,
    /// vJoy didn't answer 3 times this session: the card of a wait that keeps coming.
    WaitsKept,
    LedUnknown,
    VendorTool,
    AppAdmin,
    GameAdmin,
    /// A crash file not seen, two older ones beside it ("Something went wrong").
    Crashed,
    /// A helper crashed twice: its crash file and its stop.
    CrashedTwice,
    /// It switched off by itself (vJoy stopped answering), the app ended right after.
    StoppedVjoy,
    /// No end line, nothing crashed (a power cut): a gray note.
    EndedBadly,
    /// The checkup's and the calibration's findings (one at a time: one per check): a used device at 125 Hz,
    SlowReports,
    /// a used device not signaling its data (D14),
    NotSignaling,
    /// vJoy 1 written and never read back,
    VjoyNoReadBack,
    /// the device list taking 1.8 s,
    SlowList,
    /// a used device's X axis 2.5 times noisier than at its calibration.
    Noisier,
}

impl Fault {
    pub const ALL: [Fault; 33] = [
        Fault::VjoyMissing,
        Fault::VjoyDisabled,
        Fault::VjoyMismatch,
        Fault::VjoyLegacy,
        Fault::VjoyNoDevice,
        Fault::VjoyHeld,
        Fault::VjoyTooSmall,
        Fault::HidHideMissing,
        Fault::HidHideStopped,
        Fault::HidHideOff,
        Fault::NotWhitelisted,
        Fault::NotHidden,
        Fault::HidHideUnreadable,
        Fault::RequiredAway,
        Fault::OptionalAway,
        Fault::Identical,
        Fault::IdenticalRequired,
        Fault::AxesToCalibrate,
        Fault::WaitsKept,
        Fault::Dropouts,
        Fault::LedUnknown,
        Fault::VendorTool,
        Fault::AppAdmin,
        Fault::GameAdmin,
        Fault::Crashed,
        Fault::CrashedTwice,
        Fault::StoppedVjoy,
        Fault::EndedBadly,
        Fault::SlowReports,
        Fault::NotSignaling,
        Fault::VjoyNoReadBack,
        Fault::SlowList,
        Fault::Noisier,
    ];

    /// Its name in `SIDESTICK_DOCTOR_FAKE` and in the printed list.
    pub fn name(self) -> &'static str {
        match self {
            Fault::VjoyMissing => "no_vjoy",
            Fault::VjoyDisabled => "vjoy_disabled",
            Fault::VjoyMismatch => "vjoy_mismatch",
            Fault::VjoyLegacy => "old_vjoy",
            Fault::VjoyNoDevice => "no_vjoy_device",
            Fault::VjoyHeld => "vjoy_held",
            Fault::VjoyTooSmall => "vjoy_too_small",
            Fault::HidHideMissing => "no_hidhide",
            Fault::HidHideStopped => "hidhide_stopped",
            Fault::HidHideOff => "hidhide_off",
            Fault::NotWhitelisted => "not_whitelisted",
            Fault::NotHidden => "not_hidden",
            Fault::HidHideUnreadable => "hidhide_unreadable",
            Fault::RequiredAway => "required_away",
            Fault::OptionalAway => "optional_away",
            Fault::Identical => "identical",
            Fault::IdenticalRequired => "identical_required",
            Fault::AxesToCalibrate => "axes_to_calibrate",
            Fault::WaitsKept => "waits_kept",
            Fault::Dropouts => "dropouts",
            Fault::LedUnknown => "led_unknown",
            Fault::VendorTool => "vendor_tool",
            Fault::AppAdmin => "app_admin",
            Fault::GameAdmin => "game_admin",
            Fault::Crashed => "crashed",
            Fault::CrashedTwice => "crashed_twice",
            Fault::StoppedVjoy => "stopped_vjoy",
            Fault::EndedBadly => "ended_badly",
            Fault::SlowReports => "slow_reports",
            Fault::NotSignaling => "not_signaling",
            Fault::VjoyNoReadBack => "vjoy_no_read_back",
            Fault::SlowList => "slow_list",
            Fault::Noisier => "noisier",
        }
    }

    pub fn from_name(name: &str) -> Option<Fault> {
        Fault::ALL.into_iter().find(|f| f.name() == name)
    }

    /// Shows something on this setup: laid alone over `facts`, the light check finds more or worse than without it.
    /// A fault picked as red must show a red here. No profile: `required_away` has no device to take, `vjoy_held` holds a
    /// vJoy device nothing uses (yellow); no HidHide: `hidhide_off` has nothing to switch off.
    pub fn shows(self, facts: &Facts, needs: &VjoyNeeds) -> bool {
        let mut faked = facts.clone();
        apply(self, &mut faked, needs, &OnceLock::new());
        let real = Report::evaluate(facts, needs);
        let both = Report::worse_of(real.clone(), Report::evaluate(&faked, needs));
        let reds = |r: &Report| r.findings().filter(|(_, f)| f.level.blocks_on()).count();
        match self.red() {
            true => reds(&both) > reds(&real),
            false => both.results != real.results,
        }
    }

    /// The check whose card shows it: a card of that check is "fixed" by its helper or the dev-only line.
    pub fn check(self) -> Check {
        match self {
            Fault::VjoyMissing | Fault::VjoyDisabled | Fault::VjoyMismatch => Check::VjoyInstalled,
            Fault::VjoyLegacy => Check::VjoyFork,
            Fault::VjoyHeld => Check::VjoyFree,
            Fault::VjoyNoDevice | Fault::VjoyTooSmall => Check::VjoyFits,
            Fault::HidHideMissing | Fault::HidHideStopped => Check::HidHideInstalled,
            Fault::NotWhitelisted => Check::Whitelisted,
            Fault::HidHideOff | Fault::NotHidden | Fault::HidHideUnreadable => Check::DevicesHidden,
            Fault::RequiredAway | Fault::OptionalAway => Check::DevicesOnline,
            Fault::Identical | Fault::IdenticalRequired => Check::DevicesDistinct,
            Fault::AxesToCalibrate => Check::DevicesSetUp,
            Fault::WaitsKept => Check::VjoySteady,
            Fault::Dropouts => Check::DevicesSteady,
            Fault::LedUnknown => Check::LedInterfaces,
            Fault::VendorTool => Check::LedVendorTools,
            Fault::AppAdmin => Check::AppElevated,
            Fault::GameAdmin => Check::GameElevated,
            Fault::Crashed | Fault::CrashedTwice | Fault::StoppedVjoy | Fault::EndedBadly => {
                Check::LastSession
            }
            Fault::SlowReports
            | Fault::NotSignaling
            | Fault::VjoyNoReadBack
            | Fault::SlowList
            | Fault::Noisier => Check::Checkup,
        }
    }

    /// Faults that can't come together (at most one per check, and consistent: no vJoy, no vJoy device held).
    fn excludes(self, other: Fault) -> bool {
        use Fault::*;
        let vjoy_gone = |f| matches!(f, VjoyMissing | VjoyDisabled | VjoyMismatch);
        let vjoy_devices = |f| matches!(f, VjoyNoDevice | VjoyHeld | VjoyTooSmall);
        let hidhide_gone = |f| matches!(f, HidHideMissing | HidHideStopped | HidHideUnreadable);
        let one_way = |a: Fault, b: Fault| {
            (vjoy_gone(a) && (b == VjoyLegacy || vjoy_devices(b)))
                || (a == VjoyNoDevice && matches!(b, VjoyHeld | VjoyTooSmall))
                || (hidhide_gone(a) && matches!(b, HidHideOff | NotWhitelisted | NotHidden))
                || (a == HidHideOff && matches!(b, NotHidden | NotWhitelisted))
                || (a == NotWhitelisted && b == NotHidden)
                || (a == AppAdmin && b == GameAdmin)
        };
        self != other
            && (self.check() == other.check() || one_way(self, other) || one_way(other, self))
    }

    /// Mostly red (vJoy, HidHide hiding us, a required device): the random pick keeps one or two of them.
    fn red(self) -> bool {
        matches!(
            self,
            Fault::VjoyMissing
                | Fault::VjoyDisabled
                | Fault::VjoyMismatch
                | Fault::VjoyNoDevice
                | Fault::VjoyHeld
                | Fault::VjoyTooSmall
                | Fault::NotWhitelisted
                | Fault::HidHideUnreadable
                | Fault::RequiredAway
                | Fault::IdenticalRequired
        )
    }
}

/// The faults in play, and the seed a random run came from (to replay it).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pretend {
    pub faults: BTreeSet<Fault>,
    pub seed: Option<u64>,
    /// The device `required_away` took away, kept: ticked "Optional", it becomes a gray note; the fault never jumps to
    /// the next required device.
    pub away: OnceLock<DeviceId>,
}

impl Pretend {
    /// `SIDESTICK_DOCTOR_FAKE`'s value: `random` (`now` seeds it), `seed:<n>` or a list of names
    /// (`no_hidhide,old_vjoy`).
    pub fn parse(value: &str, now: u64) -> Result<Pretend, String> {
        let value = value.trim();
        if value == "random" {
            return Ok(Pretend::random(now));
        }
        if let Some(n) = value.strip_prefix("seed:") {
            let seed = n.trim().parse().map_err(|_| format!("not a seed: {n}"))?;
            return Ok(Pretend::random(seed));
        }
        let mut faults = BTreeSet::new();
        for name in value.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            let fault = Fault::from_name(name).ok_or_else(|| {
                let names: Vec<&str> = Fault::ALL.iter().map(|f| f.name()).collect();
                format!("no fault named {name} (known: {})", names.join(", "))
            })?;
            if let Some(clash) = faults.iter().find(|f: &&Fault| f.excludes(fault)) {
                return Err(format!("{name} can't come with {}", clash.name()));
            }
            faults.insert(fault);
        }
        Ok(Pretend {
            faults,
            ..Pretend::default()
        })
    }

    /// A random run: one or two red faults and up to two others, consistent, the same for the same seed.
    pub fn random(seed: u64) -> Pretend {
        Pretend::random_among(seed, |_| true)
    }

    /// As [`Pretend::random`], picking only among the faults `can` keeps: the app keeps those that show on this PC's
    /// start ([`Fault::shows`]; on a brand-new start, no profile, it would pick faults with
    /// nothing to act on and first run would pass at once). The same seed on the same setup, the same run.
    pub fn random_among(seed: u64, can: impl Fn(Fault) -> bool) -> Pretend {
        let mut rng = Rng(seed | 1);
        let reds = 1 + rng.below(2);
        let others = rng.below(3);
        let mut faults = BTreeSet::new();
        for (count, red) in [(reds, true), (others, false)] {
            let mut pool: Vec<Fault> = (Fault::ALL.into_iter())
                .filter(|f| f.red() == red && can(*f))
                .collect();
            let mut added = 0;
            while added < count && !pool.is_empty() {
                let f = pool.swap_remove(rng.below(pool.len()));
                if faults.iter().all(|g: &Fault| !g.excludes(f)) {
                    faults.insert(f);
                    added += 1;
                }
            }
        }
        Pretend {
            faults,
            seed: Some(seed),
            ..Pretend::default()
        }
    }

    /// The faults, by name: printed in the terminal and the session log (not only the seed).
    pub fn names(&self) -> Vec<&'static str> {
        self.faults.iter().map(|f| f.name()).collect()
    }

    /// A card of `check` fixed (its helper clicked and the window back, or the dev-only line): its fault goes.
    pub fn fix(&mut self, check: Check) -> Option<Fault> {
        let fault = self.faults.iter().copied().find(|f| f.check() == check)?;
        self.faults.remove(&fault);
        Some(fault)
    }

    /// The checks a fault shows on now.
    pub fn checks(&self) -> BTreeSet<Check> {
        self.faults.iter().map(|f| f.check()).collect()
    }

    /// The faults on vJoy's devices laid over the vJoy layouts our vJoy control reads (the pre-map), so it shows what
    /// the doctor says (as close as possible to the real thing). Only takes away.
    pub fn apply_to_layouts(&self, layouts: &mut BTreeMap<VJoyId, Layout>, needs: &VjoyNeeds) {
        for fault in &self.faults {
            match fault {
                Fault::VjoyMissing | Fault::VjoyDisabled | Fault::VjoyNoDevice => layouts.clear(),
                Fault::VjoyTooSmall => {
                    if let Some((id, need)) =
                        needs.0.iter().find(|(id, _)| layouts.contains_key(id))
                        && let Some(l) = layouts.get_mut(id)
                    {
                        match need.axes.iter().next() {
                            Some(axis) => l.axes.retain(|a| a != axis),
                            None => l.buttons = l.buttons.min(need.buttons.saturating_sub(1)),
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Lays the faults over the real facts. A fault may change a fact a real problem comes from: the light check
    /// keeps the real one anyway ([`crate::light_check_with`]).
    pub fn apply(&self, facts: &mut Facts, needs: &VjoyNeeds) {
        for &fault in &self.faults {
            apply(fault, facts, needs, &self.away);
        }
    }
}

fn apply(fault: Fault, facts: &mut Facts, needs: &VjoyNeeds, away: &OnceLock<DeviceId>) {
    let used = &mut facts.devices.used;
    // A device the profile uses, required or not; none with no profile (a fault about it then shows nothing).
    let first_required = used.iter().position(|d| d.required);
    match fault {
        Fault::VjoyMissing => facts.vjoy = VjoyFacts::NotInstalled,
        Fault::VjoyDisabled => {
            if !matches!(facts.vjoy, VjoyFacts::NotInstalled) {
                facts.vjoy = VjoyFacts::Disabled;
            }
        }
        Fault::VjoyMismatch => {
            if let VjoyFacts::Ready { driver, .. } = facts.vjoy {
                facts.vjoy = VjoyFacts::Mismatch {
                    dll: driver.wrapping_sub(1),
                    driver,
                };
            }
        }
        Fault::VjoyLegacy => {
            if let VjoyFacts::Ready { driver, .. } = &mut facts.vjoy {
                *driver = (*driver).min(crate::facts::LAST_LEGACY_VJOY);
            }
        }
        Fault::VjoyNoDevice => {
            if let VjoyFacts::Ready { devices, .. } = &mut facts.vjoy {
                devices.clear();
            }
        }
        Fault::VjoyHeld => {
            if let VjoyFacts::Ready { devices, .. } = &mut facts.vjoy {
                let id = (needs.0.keys())
                    .find(|id| devices.contains_key(id))
                    .or(devices.keys().next())
                    .copied();
                if let Some(d) = id.and_then(|id| devices.get_mut(&id)) {
                    d.held_by.get_or_insert(Holder {
                        pid: Some(4242),
                        program: Some("joystick_gremlin.exe".into()),
                    });
                }
            }
        }
        Fault::VjoyTooSmall => {
            if let VjoyFacts::Ready { devices, .. } = &mut facts.vjoy
                && let Some((id, need)) = needs.0.iter().find(|(id, _)| devices.contains_key(id))
                && let Some(d) = devices.get_mut(id)
            {
                match need.axes.iter().next() {
                    Some(axis) => {
                        d.axes.remove(axis);
                    }
                    None => d.buttons = d.buttons.min(need.buttons.saturating_sub(1)),
                }
            }
        }
        Fault::HidHideMissing | Fault::HidHideStopped | Fault::HidHideUnreadable => {
            facts.hidhide = match fault {
                Fault::HidHideMissing => HidHideFacts::NotInstalled,
                Fault::HidHideStopped => HidHideFacts::Stopped,
                _ => HidHideFacts::Unreadable,
            };
            used.iter_mut().for_each(|d| d.hidden = None);
        }
        Fault::HidHideOff => {
            if let HidHideFacts::Read { active, .. } = &mut facts.hidhide {
                *active = false;
            }
        }
        Fault::NotWhitelisted => {
            if let HidHideFacts::Read {
                active,
                whitelisted,
            } = &mut facts.hidhide
            {
                *active = true;
                *whitelisted = false;
                // Hidden from us too: listed by Windows, unseen by DirectInput.
                if let Some(d) = used.first_mut() {
                    d.hidden = Some(true);
                    d.online = false;
                    d.plugged_in = true;
                } else {
                    // A brand-new user's start: no profile, the sticks hidden from us.
                    facts.devices.hidden_from_us = facts.devices.hidden_from_us.max(1);
                }
            }
        }
        Fault::NotHidden => {
            if let Some(d) = used.iter_mut().find(|d| d.online) {
                d.hidden = Some(false);
            }
        }
        Fault::RequiredAway => {
            // The first required device, picked once: ticked "Optional" later, it stays away, orange.
            if let Some(i) = first_required {
                away.get_or_init(|| used[i].id);
            }
            let picked = away.get().copied();
            if let Some(d) = picked.and_then(|id| used.iter_mut().find(|d| d.id == id)) {
                d.online = false;
                d.plugged_in = false;
                d.recent = false;
            }
        }
        Fault::OptionalAway => {
            if let Some(d) = used.iter_mut().rev().find(|d| d.online) {
                d.required = false;
                d.online = false;
                d.plugged_in = false;
            }
        }
        Fault::Identical | Fault::IdenticalRequired => facts.devices.identical.push(IdenticalSet {
            product: "VPC Stick WarBRD".into(),
            count: 2,
            drives_required: fault == Fault::IdenticalRequired,
            leds: true,
            twin: None,
        }),
        Fault::AxesToCalibrate => {
            if let Some(d) = used.first() {
                let id: DeviceId = d.id;
                if !facts.devices.need_axes.contains(&id) {
                    facts.devices.need_axes.push(id);
                }
            }
        }
        Fault::WaitsKept => {
            facts
                .waits_kept
                .push((sidestick_core::setup::Wait::VjoyNoAnswer, 3, 4))
        }
        Fault::Dropouts => {
            if let Some(d) = used.first() {
                let id: DeviceId = d.id;
                if !facts.devices.dropouts.iter().any(|(x, _)| *x == id) {
                    facts.devices.dropouts.push((id, 4));
                }
            }
        }
        Fault::LedUnknown => facts.leds.interfaces.push(LedInterface {
            product: "Mystery panel".into(),
            usb: (0x044F, 0xB687),
            kind: LedKind::Unknown,
            asked: false,
        }),
        Fault::VendorTool => {
            let tool = "VPC_LED_Control.exe".to_string();
            if !facts.leds.vendor_tools.contains(&tool) {
                facts.leds.vendor_tools.push(tool);
            }
        }
        Fault::AppAdmin => facts.admin.app = true,
        Fault::GameAdmin => {
            facts.admin.app = false;
            facts.admin.game = Some(GameFacts {
                name: "StarCitizen.exe".into(),
                elevated: Some(true),
            });
        }
        Fault::Crashed => {
            facts.last_session = last(LastEnd::Crashed {
                cause: None,
                more: 2,
            })
        }
        Fault::CrashedTwice => {
            facts.last_session = last(LastEnd::Crashed {
                cause: Some(StopCause::HelperTwice(Helper::DeviceListing)),
                more: 0,
            })
        }
        Fault::StoppedVjoy => {
            facts.last_session = last(LastEnd::Stopped(Some(StopCause::VJoyWrite)))
        }
        Fault::EndedBadly => facts.last_session = last(LastEnd::EndedBadly),
        Fault::SlowReports
        | Fault::NotSignaling
        | Fault::VjoyNoReadBack
        | Fault::SlowList
        | Fault::Noisier => {
            use crate::problem::{Finding, Level, Problem};
            let device = used.first().map(|d| d.id);
            let vjoy = needs.0.keys().next().copied().unwrap_or(VJoyId(1));
            let finding = match (fault, device) {
                (Fault::SlowReports, Some(device)) => {
                    Some((Level::Yellow, Problem::SlowReports { device, hz: 125 }))
                }
                (Fault::NotSignaling, Some(device)) => {
                    Some((Level::Gray, Problem::NotSignaling { device }))
                }
                (Fault::VjoyNoReadBack, _) => {
                    Some((Level::Orange, Problem::VjoyNoReadBack { device: vjoy }))
                }
                (Fault::SlowList, _) => Some((Level::Gray, Problem::SlowDeviceList { ms: 1800 })),
                (Fault::Noisier, Some(device)) => Some((
                    Level::Yellow,
                    Problem::Noisier {
                        device,
                        axis: sidestick_core::input::Axis::X,
                        tenths: 25,
                    },
                )),
                _ => None,
            };
            if let Some((level, problem)) = finding {
                facts.checkup_found.push(Finding { level, problem });
            }
        }
    }
}

/// A last session faked as not seen yet.
fn last(end: LastEnd) -> Option<LastSession> {
    Some(LastSession { end, seen: false })
}

/// xorshift64: enough for picking faults, no dependency.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_fault_has_a_name_that_reads_back() {
        for f in Fault::ALL {
            assert_eq!(Fault::from_name(f.name()), Some(f));
        }
    }

    #[test]
    fn a_list_parses_and_refuses_what_cant_go_together() {
        let p = Pretend::parse("no_hidhide, old_vjoy", 0).unwrap();
        assert_eq!(p.names(), ["old_vjoy", "no_hidhide"]);
        assert!(
            Pretend::parse("no_vjoy,old_vjoy", 0).is_err(),
            "no vJoy: no old one"
        );
        assert!(Pretend::parse("no_hidhide,not_whitelisted", 0).is_err());
        assert!(
            Pretend::parse("required_away,optional_away", 0).is_err(),
            "one per check"
        );
        assert!(Pretend::parse("nonsense", 0).is_err());
        assert_eq!(Pretend::parse("seed:42", 0).unwrap(), Pretend::random(42));
    }

    #[test]
    fn random_runs_are_consistent_replayable_and_mostly_red() {
        for seed in 1..500 {
            let p = Pretend::random(seed);
            assert_eq!(p, Pretend::random(seed), "the same seed, the same run");
            let reds = p.faults.iter().filter(|f| f.red()).count();
            assert!((1..=2).contains(&reds), "seed {seed}: {:?}", p.names());
            for a in &p.faults {
                for b in &p.faults {
                    assert!(
                        !a.excludes(*b),
                        "seed {seed}: {} with {}",
                        a.name(),
                        b.name()
                    );
                }
            }
        }
    }

    #[test]
    fn a_fixed_card_takes_its_fault_away() {
        let mut p = Pretend::parse("no_hidhide,crashed", 0).unwrap();
        assert_eq!(p.fix(Check::HidHideInstalled), Some(Fault::HidHideMissing));
        assert_eq!(p.fix(Check::HidHideInstalled), None);
        assert_eq!(p.names(), ["crashed"]);
    }

    #[test]
    fn our_vjoy_control_sees_the_vjoy_device_too_small_until_fixed() {
        use crate::facts::VjoyUse;
        use sidestick_core::input::Axis;
        let full = Layout {
            axes: vec![Axis::X, Axis::Y],
            buttons: 32,
            hats: 0,
        };
        let need = VjoyUse {
            axes: BTreeSet::from([Axis::Y]),
            buttons: 8,
            hats: 0,
        };
        let needs = VjoyNeeds(BTreeMap::from([(VJoyId(1), need)]));
        let mut p = Pretend::parse("vjoy_too_small", 0).unwrap();
        let mut layouts = BTreeMap::from([(VJoyId(1), full.clone())]);
        p.apply_to_layouts(&mut layouts, &needs);
        assert_eq!(layouts[&VJoyId(1)].axes, [Axis::X]);
        // Fixed: the layouts as they really are.
        p.fix(Check::VjoyFits);
        let mut layouts = BTreeMap::from([(VJoyId(1), full)]);
        p.apply_to_layouts(&mut layouts, &needs);
        assert_eq!(layouts[&VJoyId(1)].axes, [Axis::X, Axis::Y]);
    }
}
