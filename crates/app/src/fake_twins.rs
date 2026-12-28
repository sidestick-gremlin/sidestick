//! `-Fake twins`, for trying "Tell them apart" without twins (DESIGN.md "Identical devices", point 1). **Dev builds
//! only**, and **on an APPDATA copy only**: it rewrites the copy's files.
//!
//! Two bound devices, a left MT-50CM3 and a right WarBRD, are listed as twins: the same USB IDs and name (the
//! WarBRD's), no serial, their controls masked to the counts they share; their real ports and inputs kept. It hooks at
//! the device listing (the backdoor's, [`apply`]: every place reads that), so `pretend::apply` (the doctor's facts
//! only) isn't enough. At start the copy's two bindings get the same fingerprints, and their checkup baseline and
//! health move from their units (both have a serial) to their places, as twins have them, so naming them moves those
//! too. `bindings.toml` is saved first: if `checkup.toml` fails after it, a second start finds the two already faked
//! and moves nothing, their baselines left under their units (a fresh copy fixes it).
//!
//! `twins` keeps their labels (the dropdown case); `twins_unnamed` gives both the device's name, as twins bound on sight
//! have (the name field case, D20); `twins_moved` keeps their labels but tells the WarBRD's binding an old USB port, as if
//! it had been plugged elsewhere since (D1): named, yet the app can't tell which is which.

// Only `pretend::start` starts it, in a dev build.
#![cfg_attr(not(debug_assertions), allow(dead_code))]

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use sidestick_core::bindings::{Bindings, Fingerprint};
use sidestick_core::input::Axis;
use sidestick_doctor::checkup::BaselineKey;
use sidestick_input::DeviceInfo;

/// The shape both are listed with, and their real USB paths.
#[derive(Debug, Clone)]
struct Shape {
    paths: Vec<String>,
    vid: u16,
    pid: u16,
    name: String,
    interface: Option<u8>,
    axes: Vec<Axis>,
    buttons: u16,
    hats: u8,
}

static FAKE: OnceLock<Shape> = OnceLock::new();

/// The fault's names in `SIDESTICK_DOCTOR_FAKE` (taken out of the doctor's list: they aren't the doctor's facts, and a
/// random run never picks them).
pub const NAMES: [&str; 3] = ["twins", "twins_unnamed", "twins_moved"];

/// Starts the fault on the copy: refused, loudly, outside an APPDATA copy.
pub fn start(name: &str) -> Result<(), String> {
    let unnamed = name == "twins_unnamed";
    let moved_port = name == "twins_moved";
    let dir = crate::profiles::app_dir();
    if !on_a_copy(&dir) {
        return Err(format!(
            "-Fake twins rewrites bindings.toml, checkup.toml and health.toml: refused on the real folder ({}). Run it on an APPDATA copy.",
            dir.display()
        ));
    }
    let path = crate::bindings::default_path();
    let mut bindings = crate::bindings::load(&path)?;
    let shape = pick(&bindings).ok_or(
        "-Fake twins: no LEFT MT-50CM3 and RIGHT WarBRD in this copy's bindings.toml (or already faked another way)",
    )?;
    let mut moved = Vec::new();
    for b in &mut bindings.devices {
        let Some(p) = b.fingerprint.path.clone() else {
            continue;
        };
        if !shape.paths.contains(&p) {
            continue;
        }
        if let Some(unit) = bindings_unit(&b.fingerprint) {
            moved.push((unit, b.id));
        }
        b.fingerprint = faked(&shape, &b.fingerprint);
        // `twins_moved`: the WarBRD's binding remembers another port, so it's a "maybe" now (D1).
        if moved_port && shape.paths.get(1) == Some(&p) {
            b.fingerprint.path = Some(format!("{p}-an-old-port"));
        }
        if unnamed {
            b.label.clone_from(&shape.name);
        }
    }
    crate::bindings::save(&path, &bindings)?;
    crate::checkup::try_update(|k| rekey(&mut k.baselines, &moved))?;
    crate::health::try_update(|h| rekey(&mut h.units, &moved))?;
    let line = format!(
        "PRETEND: -Fake twins: {} listed as two \"{}\" with no serial ({} axes, {} buttons{}); this copy's bindings, checkup and health rewritten to match.",
        shape.paths.len(),
        shape.name,
        shape.axes.len(),
        shape.buttons,
        match name {
            "twins_unnamed" => ", both named after it",
            "twins_moved" => ", the WarBRD's binding on an old port",
            _ => "",
        }
    );
    println!("{line}");
    crate::session_log::note(&line);
    let _ = FAKE.set(shape);
    Ok(())
}

/// What their units kept, under their places now (twins have no serial: `checkup::key_of` gives the place).
fn rekey<V>(
    map: &mut std::collections::BTreeMap<BaselineKey, V>,
    moved: &[(
        sidestick_core::bindings::Unit,
        sidestick_core::input::DeviceId,
    )],
) {
    for (unit, id) in moved {
        if let Some(v) = map.remove(&BaselineKey::Unit(unit.clone())) {
            map.insert(BaselineKey::Place(*id), v);
        }
    }
}

/// The listing, faked: the two devices as twins (every place reads the backdoor's listing).
pub fn apply(listed: &mut [DeviceInfo]) {
    let Some(shape) = FAKE.get() else {
        return;
    };
    for d in listed {
        if d.path.as_ref().is_some_and(|p| shape.paths.contains(p)) {
            d.vid = shape.vid;
            d.pid = shape.pid;
            d.name.clone_from(&shape.name);
            d.product.clone_from(&shape.name);
            d.serial = None;
            d.interface = shape.interface;
            d.axes.clone_from(&shape.axes);
            d.buttons = shape.buttons;
            d.hats = shape.hats;
        }
    }
}

/// The two to fake: the MT-50CM3 and the WarBRD (by their names), or two already faked (the same name, no serial).
fn pick(bindings: &Bindings) -> Option<Shape> {
    let find = |part: &str| {
        (bindings.devices.iter())
            .map(|b| &b.fingerprint)
            .filter(|f| f.name.contains(part) && f.path.is_some())
            .collect::<Vec<_>>()
    };
    let (left, right) = match (&find("MT-50CM3")[..], &find("WarBRD")[..]) {
        ([l], [r]) => (*l, *r),
        ([], [a, b]) if a.serial.is_none() && b.serial.is_none() => (*a, *b),
        _ => return None,
    };
    let axes = (right.axes.iter())
        .filter(|a| left.axes.contains(a))
        .copied()
        .collect();
    Some(Shape {
        paths: [left, right]
            .iter()
            .filter_map(|f| f.path.clone())
            .collect(),
        vid: right.vid,
        pid: right.pid,
        name: right.name.clone(),
        interface: right.interface,
        axes,
        buttons: left.buttons.min(right.buttons),
        hats: left.hats.min(right.hats),
    })
}

fn faked(shape: &Shape, f: &Fingerprint) -> Fingerprint {
    Fingerprint {
        vid: shape.vid,
        pid: shape.pid,
        name: shape.name.clone(),
        serial: None,
        interface: shape.interface,
        path: f.path.clone(),
        axes: shape.axes.clone(),
        buttons: shape.buttons,
        hats: shape.hats,
    }
}

/// The unit its baseline and health were kept under before (a serial: H4).
fn bindings_unit(f: &Fingerprint) -> Option<sidestick_core::bindings::Unit> {
    f.unit()
}

/// The app folder isn't the real one: Windows' own roaming folder (its known folder, not `APPDATA`, the variable the
/// test scripts point elsewhere) holds the real `SideStick`.
fn on_a_copy(dir: &Path) -> bool {
    let Some(real) = roaming().map(|r| r.join("SideStick")) else {
        return false;
    };
    let norm = |p: &Path| {
        let s = p.to_string_lossy().replace('/', "\\").to_lowercase();
        s.trim_end_matches('\\').to_string()
    };
    norm(dir) != norm(&real)
}

fn roaming() -> Option<PathBuf> {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_RoamingAppData, SHGetKnownFolderPath};
    unsafe {
        let mut path = std::ptr::null_mut();
        if SHGetKnownFolderPath(&FOLDERID_RoamingAppData, 0, std::ptr::null_mut(), &mut path) == 0 {
            let len = (0..).take_while(|&i| *path.add(i) != 0).count();
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(path, len));
            CoTaskMemFree(path.cast());
            Some(PathBuf::from(s))
        } else {
            CoTaskMemFree(path.cast());
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_real_roaming_folder_is_never_a_copy() {
        let real = roaming().unwrap().join("SideStick");
        assert!(!on_a_copy(&real));
        assert!(!on_a_copy(Path::new(
            &format!("{}\\", real.display()).to_uppercase()
        )));
        assert!(on_a_copy(Path::new(r"D:\a copy\appdata\SideStick")));
    }
}
