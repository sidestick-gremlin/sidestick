//! The doctor ("Valentino" in the design, "the doctor" to the user): checks the setup, says what's wrong in typed
//! results and how to fix it. Design: DESIGN.md "The doctor (Valentino)".
//!
//! Pure Rust, tested on any OS (fake setups):
//! - [`check`]: the checks ([`Check`]), their groups ([`Group`]), their fixed order and what each waits for.
//! - [`facts`]: what the probes found ([`Facts`]) and what the profile writes to vJoy ([`VjoyNeeds`]).
//! - [`problem`]: what a check found ([`Finding`], [`Problem`]), how bad ([`Level`]), its [`Helper`]s.
//! - [`report`]: the light check's [`Report`]: the window's lines, the icon's summary, the cards, Switch on's
//!   verdict and what changed since the last run.
//! - [`landing`]: the light check as its facts come in, each group's row once it can't change (the launch's waiter).
//!
//! The real probes of the system (vJoy's DLL, HidHide's driver, the programs running, who runs as administrator)
//! are in [`windows`]; the app puts the profile's and the devices' facts together (the engine feeds the doctor).
//! All read-only.

pub mod check;
pub mod checkup;
pub mod checkup_file;
pub mod facts;
pub mod health;
pub mod health_file;
pub mod landing;
pub mod pretend;
pub mod problem;
pub mod report;
mod rules;
pub mod slot;
pub mod vendor_front;
pub mod waits;
#[cfg(windows)]
pub mod windows;

pub use check::{Check, Group};
pub use facts::{CheckupState, Facts, VjoyNeeds};
pub use landing::{Fact, Gathered, Landing};
pub use problem::{Finding, Helper, LastEnd, LastSession, Level, Problem, Subject, group_of};
pub use report::{Report, SwitchOn};

/// Where the light check learns the setup. Read-only, fast (driver queries, the device list, HidHide's
/// settings): allowed while On.
pub trait Probes {
    fn vjoy(&mut self) -> facts::VjoyFacts;
    fn hidhide(&mut self) -> facts::HidHideFacts;
    /// HidHide's own window kept us from reading it (asked after [`Probes::hidhide`]): `hidhide` then gives what was
    /// read last (DESIGN.md "The doctor", the probes: "busy", not "unreadable").
    fn hidhide_busy(&mut self) -> bool {
        false
    }
    /// The devices the active profile uses, identical ones, new ones.
    fn devices(&mut self) -> facts::DeviceFacts;
    fn leds(&mut self) -> facts::LedFacts;
    fn admin(&mut self) -> facts::AdminFacts;
    /// What the last session left, when it didn't end normally: read once, at start.
    fn last_session(&mut self) -> Option<sidestick_core::setup::LastSession>;
}

/// What the light check is told rather than probing: the profile's needs, the checkup's state, a vJoy change
/// running.
#[derive(Debug, Clone, Default)]
pub struct Told {
    pub needs: VjoyNeeds,
    pub checkup: CheckupState,
    /// The checkup's and the calibrations' findings ([`Facts::checkup_found`]).
    pub checkup_found: Vec<Finding>,
    pub vjoy_changing: bool,
    /// `bindings.toml` doesn't load ([`Facts::bindings`]).
    pub bindings: Option<Problem>,
    /// The waits that kept coming this session ([`Facts::waits_kept`]).
    pub waits_kept: Vec<(sidestick_core::setup::Wait, u32, u32)>,
    /// The add-ons ([`Facts::addons`]).
    pub addons: crate::facts::AddonFacts,
}

/// The light check: gathers the facts, then runs every check on them. `before`, the last run: a check that
/// waits now keeps what it found then ([`Report::carry_from`]).
pub fn light_check(probes: &mut dyn Probes, told: &Told, before: Option<&Report>) -> Report {
    light_check_with(probes, told, before, |_| {})
}

/// As [`light_check`], `adjust` changing the facts before the checks run (the pretend switch's faults: dev builds).
/// When it changed them, the real facts are checked too and each check keeps the worse ([`Report::worse_of`]): a
/// fault can only add.
pub fn light_check_with(
    probes: &mut dyn Probes,
    told: &Told,
    before: Option<&Report>,
    adjust: impl FnOnce(&mut Facts),
) -> Report {
    let facts = Gathered::probe(probes).facts(told);
    light_check_on(facts, told, before, adjust)
}

/// As [`light_check_with`], on facts already gathered (the launch's, probed as they could: [`landing`]).
pub fn light_check_on(
    mut facts: Facts,
    told: &Told,
    before: Option<&Report>,
    adjust: impl FnOnce(&mut Facts),
) -> Report {
    let real = facts.clone();
    adjust(&mut facts);
    let report = match facts == real {
        true => Report::evaluate(&facts, &told.needs),
        false => Report::worse_of(
            Report::evaluate(&real, &told.needs),
            Report::evaluate(&facts, &told.needs),
        ),
    };
    match before {
        Some(before) => report.carry_from(before),
        None => report,
    }
}
