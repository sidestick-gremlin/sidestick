//! The doctor's probes of the system, on Windows: vJoy through its DLL, HidHide through its driver, the programs
//! running, who runs as administrator. All read-only (DESIGN.md "The doctor", point 7). The devices and the
//! profile's facts come from the app (the engine feeds the doctor).

use std::collections::{BTreeMap, HashMap};

use sidestick_core::output::VJoyId;
use sidestick_game_detect::windows::process::{self, Proc};
use sidestick_input::hidhide::{self, Config, Status};
use sidestick_output::VJoyStatus;
use sidestick_output::vjoy::VJoy;

use crate::facts::{GameFacts, HidHideFacts, Holder, VjoyDevice, VjoyFacts};

/// vJoy as it is now: installed, enabled, its versions, each configured device's layout and holder. A device we
/// hold ourselves (while On) isn't held by "another program".
pub fn vjoy(running: &HashMap<u32, Proc>) -> VjoyFacts {
    let Ok(vjoy) = VJoy::load() else {
        return VjoyFacts::NotInstalled;
    };
    if !vjoy.enabled() {
        return VjoyFacts::Disabled;
    }
    let v = vjoy.versions();
    if !v.matching() {
        return VjoyFacts::Mismatch {
            dll: v.dll,
            driver: v.driver,
        };
    }
    let devices: BTreeMap<VJoyId, VjoyDevice> = (vjoy.devices().into_iter())
        .map(|d| {
            let held_by = match d.status {
                VJoyStatus::Busy { owner } if owner != Some(std::process::id()) => Some(Holder {
                    pid: owner,
                    // The list names a program run as administrator too (its snapshot needs no handle on it);
                    // one started after it was taken is looked up in a fresh one.
                    program: owner.and_then(|p| match running.get(&p) {
                        Some(proc) => Some(proc.name.clone()),
                        None => process::snapshot().remove(&p).map(|proc| proc.name),
                    }),
                }),
                _ => None,
            };
            let device = VjoyDevice {
                axes: d.axes.into_iter().collect(),
                buttons: d.buttons,
                hats: d.hats,
                held_by,
            };
            (d.id, device)
        })
        .collect();
    VjoyFacts::Ready {
        driver: v.driver,
        devices,
    }
}

/// HidHide's state, with its settings when they read (`None` then: the app finds hidden devices another way).
pub fn hidhide() -> (HidHideFacts, Option<Config>) {
    let (facts, config, _) = hidhide_or_busy(&HashMap::new());
    (facts, config)
}

/// HidHide's own program (its window).
const HIDHIDE_WINDOW: &str = "HidHideClient.exe";

/// [`hidhide`], and whether the read was refused because HidHide's own window is open (DESIGN.md "The doctor", the
/// probes: "busy", not "unreadable"): its driver takes one reader at a time. Told apart by its
/// program running (`running`); the refusal's error goes in the third value, for the session log.
pub fn hidhide_or_busy(running: &HashMap<u32, Proc>) -> (HidHideFacts, Option<Config>, Busy) {
    match hidhide::status() {
        Status::NotInstalled => (HidHideFacts::NotInstalled, None, Busy::No),
        Status::Stopped => (HidHideFacts::Stopped, None, Busy::No),
        Status::Running => match hidhide::read() {
            Ok(config) => {
                let whitelisted = config.whitelists_us();
                let facts = HidHideFacts::Read {
                    active: config.active,
                    whitelisted,
                };
                (facts, Some(config), Busy::No)
            }
            Err(error) => {
                let window =
                    (running.values()).any(|p| p.name.eq_ignore_ascii_case(HIDHIDE_WINDOW));
                let busy = if window { Busy::Yes(error) } else { Busy::No };
                (HidHideFacts::Unreadable, None, busy)
            }
        },
    }
}

/// Whether HidHide's window kept us from reading it, with the error the read got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Busy {
    No,
    Yes(u32),
}

/// The device makers' programs that also set LEDs, running now (G2; the brand entry's `SetsLeds`: Virpil's configurator
/// and LED tool).
pub fn vendor_tools(running: &HashMap<u32, Proc>) -> Vec<String> {
    use sidestick_core::brand::{Role, programs_with};
    let mut found: Vec<String> = (running.values())
        .filter_map(|p| programs_with(Role::SetsLeds).find(|(_, tool)| tool.is(&p.name)))
        .map(|(_, tool)| tool.exe.to_string())
        .collect();
    found.sort();
    found.dedup();
    found
}

/// The programs running now, by pid.
pub fn running() -> HashMap<u32, Proc> {
    process::snapshot()
}

/// SideStick runs as administrator.
pub fn app_elevated() -> bool {
    process::we_run_as_admin()
}

/// A game in front, by its pid and exe name: whether it runs as administrator.
pub fn game(pid: u32, name: &str) -> GameFacts {
    GameFacts {
        name: name.to_string(),
        elevated: process::process_info(pid).elevated,
    }
}
