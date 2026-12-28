//! The pretend switch in the app (DESIGN.md "The doctor", point 9, step 3, "Tested like a new user"): the faults
//! `SIDESTICK_DOCTOR_FAKE` asks for, laid over every light check's facts, and which are still there. **Dev builds
//! only**: a release build never reads the variable (compiled out), and it's never in a release's docs.
//!
//! A fault goes once its card's helper was clicked and the window got the focus back (as if fixed there), or at once
//! for a helper inside the app ("Got it") and for the card's dev-only "Pretend it's fixed". **In pretend mode our
//! vJoy control fakes its changes** (it could really add vJoy devices: R6): it shows the vJoy devices as the faults
//! make them, and its vJoy jobs only wait a moment, then fix the fault.

use std::collections::BTreeSet;
use std::sync::Mutex;

use sidestick_doctor::Check;
use sidestick_doctor::facts::{Facts, VjoyNeeds};
use sidestick_doctor::pretend::Pretend;

use crate::session_log;

struct State {
    pretend: Pretend,
    /// Not checked yet: a random run's seed, its faults picked at the first light check among those that show on this
    /// setup (`Fault::shows`), or a named list said "shows nothing here" then.
    first: Option<Option<u64>>,
    /// Cards whose helper was clicked: fixed when the window gets the focus back.
    pending: BTreeSet<Check>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn state() -> std::sync::MutexGuard<'static, Option<State>> {
    STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Reads `SIDESTICK_DOCTOR_FAKE` (dev builds only) and says the faults picked, in the terminal and the session log.
/// `Err`: the value doesn't read (the app starts without faults).
pub fn start() -> Result<(), String> {
    #[cfg(debug_assertions)]
    {
        let Ok(value) = std::env::var("SIDESTICK_DOCTOR_FAKE") else {
            return Ok(());
        };
        // `twins` (or `twins_unnamed`): the device listing's fault, not the doctor's ("Tell them apart"); refused
        // outside an APPDATA copy, loudly: the app doesn't start (it rewrites the copy's files).
        let (twins, rest): (Vec<&str>, Vec<&str>) = (value.split(',').map(str::trim))
            .filter(|n| !n.is_empty())
            .partition(|n| crate::fake_twins::NAMES.contains(n));
        if let Some(name) = twins.first() {
            if let Err(e) = crate::fake_twins::start(name) {
                let line = format!("PRETEND: REFUSED: {e}");
                eprintln!("{line}");
                session_log::note(&line);
                std::process::exit(2);
            }
            if rest.is_empty() {
                return Ok(());
            }
        }
        let value = rest.join(",");
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        let mut pretend = Pretend::parse(&value, now)?;
        let line = match pretend.seed {
            Some(seed) => {
                pretend.faults.clear();
                format!(
                    "PRETEND: a random run (seed:{seed} replays it on this setup), its faults picked at the first check among those that show here. vJoy and HidHide aren't touched; our vJoy control fakes its changes."
                )
            }
            None => format!(
                "PRETEND: the doctor's faults: {}. vJoy and HidHide aren't touched; our vJoy control fakes its changes.",
                pretend.names().join(", ")
            ),
        };
        let first = Some(pretend.seed);
        println!("{line}");
        session_log::note(&line);
        *state() = Some(State {
            pretend,
            first,
            pending: BTreeSet::new(),
        });
    }
    Ok(())
}

/// The faults laid over a light check's facts (none outside pretend mode).
pub fn apply(facts: &mut Facts, needs: &VjoyNeeds) {
    if let Some(s) = state().as_mut() {
        if let Some(seed) = s.first.take() {
            pick(s, seed, facts, needs);
        }
        s.pretend.apply(facts, needs);
        // The "Mystery panel" answered ("No thanks", "Copy", "Send by email"): asked, as a real one would be.
        for i in &mut facts.leds.interfaces {
            i.asked |= crate::doctor::led_asked(i.usb.0, i.usb.1);
        }
    }
}

/// The first light check: a random run picks its faults among those that show on this setup; a named fault that shows
/// nothing here is said (no profile: `required_away` has no device to take).
fn pick(s: &mut State, seed: Option<u64>, facts: &Facts, needs: &VjoyNeeds) {
    let line = match seed {
        Some(seed) => {
            s.pretend = Pretend::random_among(seed, |f| f.shows(facts, needs));
            format!(
                "PRETEND: the doctor's faults: {}",
                s.pretend.names().join(", ")
            )
        }
        None => {
            let idle: Vec<&str> = (s.pretend.faults.iter())
                .filter(|f| !f.shows(facts, needs))
                .map(|f| f.name())
                .collect();
            match idle.is_empty() {
                true => return,
                false => format!("PRETEND: shows nothing on this setup: {}", idle.join(", ")),
            }
        }
    };
    println!("{line}");
    session_log::note(&line);
}

/// The checks a fault shows on now: their cards get the dev-only "Pretend it's fixed".
pub fn checks() -> Vec<Check> {
    state()
        .as_ref()
        .map_or_else(Vec::new, |s| s.pretend.checks().into_iter().collect())
}

/// A pretend card's helper clicked (HidHide's window): fixed once the window gets the focus back.
pub fn helper_clicked(check: Check) {
    if let Some(s) = state().as_mut() {
        s.pending.insert(check);
    }
}

/// The window got the focus back: the cards whose helper was clicked are fixed.
pub fn focus_back() {
    let mut guard = state();
    let Some(s) = guard.as_mut() else {
        return;
    };
    for check in std::mem::take(&mut s.pending) {
        fixed_in(s, check);
    }
}

/// A pretend card fixed now (an in-app helper, or its "Pretend it's fixed").
pub fn fixed(check: Check) {
    if let Some(s) = state().as_mut() {
        fixed_in(s, check);
    }
}

fn fixed_in(s: &mut State, check: Check) {
    if let Some(fault) = s.pretend.fix(check) {
        session_log::note(&format!(
            "PRETEND: {} fixed; left: {}",
            fault.name(),
            match s.pretend.names() {
                n if n.is_empty() => "none".to_string(),
                n => n.join(", "),
            }
        ));
    }
}

/// In pretend mode (dev builds, `SIDESTICK_DOCTOR_FAKE` set): our vJoy control's changes are faked.
pub fn on() -> bool {
    state().is_some()
}

/// The vJoy faults laid over the layouts our vJoy control reads, so it shows what the doctor says.
pub fn layouts(
    layouts: &mut std::collections::BTreeMap<
        sidestick_core::output::VJoyId,
        sidestick_core::passthrough::Layout,
    >,
    profile: &sidestick_core::profile::Profile,
) {
    if let Some(s) = state().as_ref() {
        s.pretend
            .apply_to_layouts(layouts, &crate::doctor::needs(profile));
    }
}

/// As [`apply`] on the launch's facts not all in yet (the waiter's rows): a random run's faults are picked on the whole
/// check only, so they show from its report on.
pub fn apply_partial(facts: &mut Facts, needs: &VjoyNeeds) {
    if let Some(s) = state().as_ref() {
        s.pretend.apply(facts, needs);
        for i in &mut facts.leds.interfaces {
            i.asked |= crate::doctor::led_asked(i.usb.0, i.usb.1);
        }
    }
}

/// The doctor's "Turn vJoy on", faked: a moment as if vJoy restarted, then the first click of a launch is as if the
/// admin prompt was declined (the button stays) and the next fixes `vjoy_disabled`; with `SIDESTICK_TURN_ON_FAILS` set,
/// it fails (the card then says to do it by hand, no button). vJoy is never touched (R6).
pub fn turn_vjoy_on() -> crate::vjoy_config::TurnedOn {
    static TRIED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    std::thread::sleep(std::time::Duration::from_secs(3));
    if std::env::var_os("SIDESTICK_TURN_ON_FAILS").is_some() {
        session_log::note("PRETEND: Turn vJoy on fails (SIDESTICK_TURN_ON_FAILS)");
        return crate::vjoy_config::TurnedOn::Failed("pretend: asked to fail".into());
    }
    if !TRIED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        session_log::note("PRETEND: Turn vJoy on's admin prompt declined the first time");
        return crate::vjoy_config::TurnedOn::Declined;
    }
    fixed(Check::VjoyInstalled);
    crate::vjoy_config::TurnedOn::On
}

/// Our vJoy control's "Let SideStick do it" or "Open vJoy's settings", faked: a moment as if vJoy restarted, then
/// the vJoy faults are fixed. vJoy is never touched (R6).
pub fn vjoy_job(settings: bool, ids: Vec<u8>) -> sidestick_gui::model::VJoyOutcome {
    std::thread::sleep(std::time::Duration::from_secs(3));
    fixed(Check::VjoyFits);
    match settings {
        true => sidestick_gui::model::VJoyOutcome::SettingsClosed,
        false => sidestick_gui::model::VJoyOutcome::Added {
            ids,
            backup: "(pretend: nothing changed)".to_string(),
        },
    }
}
