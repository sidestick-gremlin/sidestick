//! The light check as its facts come in (DESIGN.md "GUI", "Loading at launch"): the launch's waiter shows each group's
//! row as soon as it can't change any more. A group **lands** once every fact its checks read is in, those of the
//! checks they wait for too ([`Group::reads`]): HidHide's red reads the devices, so HidHide lands after
//! them. One evaluator: the report so far is [`Report::evaluate`] on the facts in, the others as on a bare
//! PC; only the landed groups' lines are shown ([`Landing`]).

use std::collections::BTreeSet;

use crate::check::{Check, Group};
use crate::facts::{AdminFacts, DeviceFacts, Facts, HidHideFacts, LedFacts, VjoyFacts};
use crate::report::Report;
use crate::{Probes, Told};

/// One kind of fact, one probe each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Fact {
    /// vJoy's DLL and driver, its devices.
    Vjoy,
    /// HidHide's settings (and whether its window kept us from reading them).
    HidHide,
    /// The devices: the profile's, Windows' list, the new ones (after the device map's first look).
    Devices,
    /// The LED interfaces plugged in, the vendor tools running (after the device map's first look).
    Leds,
    /// Who runs as administrator.
    Admin,
    /// The last session's crash file.
    LastSession,
}

impl Fact {
    pub const ALL: [Fact; 6] = [
        Fact::Vjoy,
        Fact::HidHide,
        Fact::Devices,
        Fact::Leds,
        Fact::Admin,
        Fact::LastSession,
    ];
}

/// What a check reads (`Check` lives in core, its facts here).
pub trait CheckReads {
    fn reads(self) -> &'static [Fact];
    fn reads_all(self, into: &mut BTreeSet<Fact>);
}

impl CheckReads for Check {
    /// The facts this check reads itself (`rules.rs`); what the app is told (the profile's needs, the checkup, a
    /// vJoy change) is known from the start. Pinned by the landing tests: a fact left out here shows as a row that
    /// changes after it landed.
    fn reads(self) -> &'static [Fact] {
        match self {
            // Told by the app.
            Check::BindingsRead
            | Check::Addons
            | Check::VjoyChanging
            | Check::Checkup
            | Check::VjoySteady
            | Check::HidHideSteady => &[],
            Check::VjoyInstalled | Check::VjoyFork | Check::VjoyFree | Check::VjoyFits => {
                &[Fact::Vjoy]
            }
            Check::HidHideInstalled => &[Fact::HidHide],
            // Red only when it hides a device we use; the devices' "hidden from us" reads HidHide.
            Check::Whitelisted | Check::DevicesHidden | Check::DevicesOnline => {
                &[Fact::HidHide, Fact::Devices]
            }
            Check::DevicesSteady
            | Check::DevicesDistinct
            | Check::DevicesSetUp
            | Check::LedsSetUp => &[Fact::Devices],
            Check::LedInterfaces | Check::LedVendorTools => &[Fact::Leds],
            Check::AppElevated | Check::GameElevated => &[Fact::Admin],
            Check::LastSession => &[Fact::LastSession],
        }
    }

    /// What it reads and what the checks it waits for read, all the way down.
    fn reads_all(self, into: &mut BTreeSet<Fact>) {
        into.extend(self.reads());
        for dep in self.depends_on() {
            dep.reads_all(into);
        }
    }
}

/// What a group's row reads (`Group` lives in core, its facts here).
pub trait GroupReads {
    fn reads(self) -> BTreeSet<Fact>;
}

impl GroupReads for Group {
    /// Every fact its row needs before it lands: its checks', and those of the checks they wait for (the devices'
    /// setup waits for vJoy and HidHide, so Devices and LEDs land after both).
    fn reads(self) -> BTreeSet<Fact> {
        let mut facts = BTreeSet::new();
        for check in self.checks() {
            check.reads_all(&mut facts);
        }
        facts
    }
}

/// The facts in so far, each kind once its probe answered.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gathered {
    pub vjoy: Option<VjoyFacts>,
    /// HidHide's reading, and whether its window kept us from reading it ([`Probes::hidhide_busy`]).
    pub hidhide: Option<(HidHideFacts, bool)>,
    pub devices: Option<DeviceFacts>,
    pub leds: Option<LedFacts>,
    pub admin: Option<AdminFacts>,
    pub last_session: Option<Option<sidestick_core::setup::LastSession>>,
}

impl Gathered {
    /// Every probe asked in turn (the CLI's `doctor`, every light check after the launch).
    pub fn probe(probes: &mut dyn Probes) -> Self {
        let vjoy = probes.vjoy();
        // HidHide before the devices: their probe reads HidHide's settings.
        let hidhide = probes.hidhide();
        let busy = probes.hidhide_busy();
        Self {
            vjoy: Some(vjoy),
            hidhide: Some((hidhide, busy)),
            devices: Some(probes.devices()),
            leds: Some(probes.leds()),
            admin: Some(probes.admin()),
            last_session: Some(probes.last_session()),
        }
    }

    pub fn has(&self, fact: Fact) -> bool {
        match fact {
            Fact::Vjoy => self.vjoy.is_some(),
            Fact::HidHide => self.hidhide.is_some(),
            Fact::Devices => self.devices.is_some(),
            Fact::Leds => self.leds.is_some(),
            Fact::Admin => self.admin.is_some(),
            Fact::LastSession => self.last_session.is_some(),
        }
    }

    /// Its row can't change any more with this run's facts.
    pub fn landed(&self, group: Group) -> bool {
        group.reads().into_iter().all(|f| self.has(f))
    }

    /// Every fact is in: the light check's report can be made.
    pub fn complete(&self) -> bool {
        Fact::ALL.into_iter().all(|f| self.has(f))
    }

    /// The facts, with what isn't in yet as on a bare PC (nothing installed, no device, no crash): never read by a
    /// landed group's row.
    pub fn facts(&self, told: &Told) -> Facts {
        let (hidhide, hidhide_busy) = self
            .hidhide
            .clone()
            .unwrap_or((HidHideFacts::NotInstalled, false));
        Facts {
            vjoy: self.vjoy.clone().unwrap_or(VjoyFacts::NotInstalled),
            vjoy_changing: told.vjoy_changing,
            bindings: told.bindings.clone(),
            waits_kept: told.waits_kept.clone(),
            hidhide,
            hidhide_busy,
            devices: self.devices.clone().unwrap_or_default(),
            leds: self.leds.clone().unwrap_or_default(),
            admin: self.admin.clone().unwrap_or_default(),
            last_session: self.last_session.flatten(),
            checkup: told.checkup,
            checkup_found: told.checkup_found.clone(),
            addons: told.addons.clone(),
        }
    }
}

/// The light check so far: the report on the facts in, and the groups whose rows it can show. Never the doctor's
/// verdict (Switch on waits for the whole report, [`crate::light_check_on`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Landing {
    pub report: Report,
    /// In [`Group::ALL`]'s order.
    pub landed: Vec<Group>,
}

impl Landing {
    pub fn landed(&self, group: Group) -> bool {
        self.landed.contains(&group)
    }
}

/// The report so far on `gathered`, `adjust` laid over the facts as for the whole check (the pretend switch).
pub fn landing(gathered: &Gathered, told: &Told, adjust: impl FnOnce(&mut Facts)) -> Landing {
    Landing {
        report: crate::light_check_on(gathered.facts(told), told, None, adjust),
        landed: (Group::ALL.into_iter())
            .filter(|g| gathered.landed(*g))
            .collect(),
    }
}
