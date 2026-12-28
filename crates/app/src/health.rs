//! Live health's file, `%APPDATA%\SideStick\health.toml` (DESIGN.md "Live health, its first case", point 8; the
//! pure part is `sidestick_doctor::health`): each unit's issue switches, "Ignore its health" and its last sessions'
//! spikes. Read at Switch on (which axes the engine filters, which devices it doesn't watch), written at switch-off (the
//! session's spikes) and by the device's file (a switch moved, Off only). The same pattern as `checkup.toml`: read once
//! per launch, every change read again from disk and written under one lock, a garbled file kept aside, an unreadable
//! one never written over.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use sidestick_core::bindings::Bindings;
use sidestick_core::input::{Axis, DeviceId};
use sidestick_doctor::health::{Health, HealthKey, UnitHealth};

use crate::profiles::app_dir;

pub fn path() -> PathBuf {
    app_dir().join("health.toml")
}

static KEPT: Mutex<Option<Health>> = Mutex::new(None);
/// Bumped at each change through [`update`]: how the finder sees a switch moved (H20: rebuilt when it moves).
static CHANGES: AtomicU64 = AtomicU64::new(0);

/// How many changes [`update`] made so far (an atomic load).
pub fn changes() -> u64 {
    CHANGES.load(Ordering::Relaxed)
}

/// The file as it is (nothing yet, not parsed or not readable now: empty).
pub fn load() -> Health {
    let Ok(mut kept) = KEPT.lock() else {
        return read_at(&path()).unwrap_or_default();
    };
    if let Some(k) = kept.as_ref() {
        return k.clone();
    }
    match read_at(&path()) {
        Ok(k) => kept.insert(k).clone(),
        Err(_) => Health::default(),
    }
}

/// Where a device's health is kept: as its baseline, its unit, else its place. `None`: not bound.
pub fn key_of(bindings: &Bindings, id: DeviceId) -> Option<HealthKey> {
    crate::checkup::key_of(bindings, id)
}

/// A device's health as kept (nothing yet: the default).
pub fn of(bindings: &Bindings, id: DeviceId) -> UnitHealth {
    key_of(bindings, id)
        .and_then(|k| load().units.get(&k).cloned())
        .unwrap_or_default()
}

/// What a device's spike watch reads (DESIGN.md "Live health, its first case", points 2, 4, 5), the same for the
/// engine while On and the finder while Off (H20): its calibrated axes, each with whether "Filter spikes" is on, and
/// its tick from its calibration's report rate. None: not bound, its health ignored or no axis calibrated.
pub struct SpikePlan {
    pub axes: Vec<(Axis, bool)>,
    pub tick: Duration,
    /// Whether its calibration measured a report rate (else the tick is the fallback's).
    pub rate_measured: bool,
}

pub fn spike_plan(bindings: &Bindings, id: DeviceId) -> Option<SpikePlan> {
    let b = bindings.get(id)?;
    let health = of(bindings, id);
    if health.ignored {
        return None;
    }
    let filtered: std::collections::BTreeSet<_> = health.filtered().collect();
    let axes: Vec<_> = (b.calibration.iter())
        .filter(|(_, s)| {
            matches!(
                s,
                sidestick_core::calibration::AxisSetupState::Calibrated(_)
            )
        })
        .map(|(&a, _)| (a, filtered.contains(&a)))
        .collect();
    if axes.is_empty() {
        return None;
    }
    let rate = (crate::checkup::key_of(bindings, id)).and_then(|k| {
        crate::checkup::load()
            .baselines
            .get(&k)
            .and_then(|b| b.rate)
    });
    Some(SpikePlan {
        axes,
        tick: sidestick_core::health::tick_of(rate),
        rate_measured: rate.is_some(),
    })
}
#[derive(Debug)]
struct Unreadable;

fn read_at(path: &Path) -> Result<Health, Unreadable> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Health::default()),
        Err(e) => {
            crate::session_log::quiet(&format!(
                "health: health.toml not readable now ({e}): not written over"
            ));
            return Err(Unreadable);
        }
    };
    Ok(
        sidestick_doctor::health_file::parse(&text).unwrap_or_else(|e| {
            let aside = path.with_extension("toml.bad");
            let _ = std::fs::rename(path, &aside);
            crate::session_log::quiet(&format!(
                "health: health.toml not read ({e}): kept as {}, starting afresh",
                aside.display()
            ));
            Health::default()
        }),
    )
}

/// Changes the file: read again from disk, changed and written under one lock. Unreadable now: nothing written.
pub fn update(change: impl FnOnce(&mut Health)) {
    let mut cache = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(kept) = update_at(&path(), change) {
        *cache = Some(kept);
    }
    CHANGES.fetch_add(1, Ordering::Relaxed);
}

/// As [`update`], saying when it failed (the file unreadable now, or not saved): the copy kept in memory is changed only
/// once it's saved. "Tell them apart" says a failure in a notice, never silent.
pub fn try_update(change: impl FnOnce(&mut Health)) -> Result<(), String> {
    let mut cache = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    *cache = Some(try_update_at(&path(), change)?);
    CHANGES.fetch_add(1, Ordering::Relaxed);
    Ok(())
}

fn try_update_at(path: &Path, change: impl FnOnce(&mut Health)) -> Result<Health, String> {
    let mut kept = read_at(path).map_err(|_| "health.toml not readable now".to_string())?;
    change(&mut kept);
    crate::safe_write::write(path, sidestick_doctor::health_file::write(&kept))
        .map_err(|e| e.to_string())?;
    Ok(kept)
}

fn update_at(path: &Path, change: impl FnOnce(&mut Health)) -> Option<Health> {
    let mut kept = read_at(path).ok()?;
    change(&mut kept);
    let text = sidestick_doctor::health_file::write(&kept);
    if let Err(e) = crate::safe_write::write(path, text) {
        crate::session_log::quiet(&format!("health: health.toml not saved: {e}"));
    }
    Some(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::bindings::Unit;
    use sidestick_doctor::health::Switch;

    fn dir(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("sidestick-health-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn warbrd() -> HealthKey {
        HealthKey::Unit(Unit {
            vid: 13124,
            serial: "A1".into(),
        })
    }

    #[test]
    fn a_change_keeps_the_other_units() {
        let path = dir("keep").join("health.toml");
        update_at(&path, |h| {
            h.units.entry(warbrd()).or_default().ignored = true;
        });
        let kept = update_at(&path, |h| {
            let other = HealthKey::Place(DeviceId(uuid::Uuid::from_u128(3)));
            (h.units.entry(other).or_default().switches)
                .insert(sidestick_core::input::Axis::Ry, Switch::Treat);
        })
        .unwrap();
        assert_eq!(kept.units.len(), 2);
        assert!(kept.units[&warbrd()].ignored);
    }

    /// "Tell them apart": a write that fails says so, the file as it was (a read-only file here).
    #[test]
    fn a_failed_write_is_said_and_changes_nothing() {
        let path = dir("readonly").join("health.toml");
        update_at(&path, |h| {
            h.units.entry(warbrd()).or_default().ignored = true;
        });
        let before = std::fs::read_to_string(&path).unwrap();
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&path, perms.clone()).unwrap();
        let failed = try_update_at(&path, |h| h.units.clear());
        #[allow(clippy::permissions_set_readonly_false)]
        // Windows only (the app crate), a temp file
        perms.set_readonly(false);
        std::fs::set_permissions(&path, perms).unwrap();
        assert!(failed.is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
        assert!(try_update_at(&path, |h| h.units.clear()).is_ok());
    }

    #[test]
    fn a_garbled_file_is_kept_aside() {
        let d = dir("bad");
        let path = d.join("health.toml");
        std::fs::write(&path, "not toml [").unwrap();
        assert_eq!(read_at(&path).unwrap(), Health::default());
        assert!(d.join("health.toml.bad").exists());
    }
}
