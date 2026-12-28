//! Which other program holds a device only one can use (a Loupedeck's port, EDGE_CASES D36). Windows doesn't say who has a serial
//! port: Logitech's software is named when it runs, "another app" otherwise. SideStick never closes it: it may drive another of the
//! user's devices.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use sidestick_core::setup::HeldBy;
use sidestick_input::loupedeck::hub;

/// The programs running are listed again this often, and only while a device is held.
const AGAIN: Duration = Duration::from_secs(5);

/// Logitech's software for the Loupedeck: its background part keeps the port, its window closed or not.
const LOGITECH: [&str; 2] = ["logipluginservice", "loupedeck"];

/// Another program holds this device, by its instance. Nothing is listed: the engine may ask.
pub fn busy(instance: &str) -> bool {
    hub::busy(instance)
}

/// Who holds this device. None: nobody else. As [`who`], never on the engine's thread.
pub fn of(instance: &str) -> Option<HeldBy> {
    busy(instance).then(who)
}

/// Which program holds a device known to be held: the PC's programs are listed, too slow for the engine's thread.
pub fn who() -> HeldBy {
    static LAST: Mutex<Option<(Instant, HeldBy)>> = Mutex::new(None);
    let mut last = LAST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((at, by)) = *last
        && at.elapsed() < AGAIN
    {
        return by;
    }
    let programs = sidestick_game_detect::windows::process::snapshot();
    let by = named(programs.values().map(|p| p.name.as_str()));
    *last = Some((Instant::now(), by));
    by
}

fn named<'a>(mut programs: impl Iterator<Item = &'a str>) -> HeldBy {
    let logitech = programs.any(|name| {
        let name = name.to_lowercase();
        LOGITECH.contains(&name.strip_suffix(".exe").unwrap_or(&name))
    });
    match logitech {
        true => HeldBy::Logitech,
        false => HeldBy::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logitechs_software_is_named_with_its_window_closed_too() {
        let by = |names: &[&str]| named(names.iter().copied());
        assert_eq!(
            by(&["explorer.exe", "LogiPluginService.exe"]),
            HeldBy::Logitech
        );
        assert_eq!(by(&["Loupedeck.exe"]), HeldBy::Logitech);
        // Logitech's other programs don't take it.
        assert_eq!(by(&["lghub.exe", "LogiOptionsPlus.exe"]), HeldBy::Other);
        assert_eq!(by(&[]), HeldBy::Other);
    }
}
