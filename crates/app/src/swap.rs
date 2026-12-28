//! `swap`: exchanges two vJoy devices in a profile (EDGE_CASES V5).
//!
//! Star Citizen renumbers its joysticks (js1, js2, …) now and then, and its bindings then land on the wrong
//! vJoy device. Swapping the two vJoy devices in the profile puts each physical device back where the game's
//! bindings expect it. vJoy itself isn't touched.

use std::collections::BTreeMap;
use std::path::Path;

use sidestick_core::config::{parse_profile, write_profile};
use sidestick_core::output::VJoyId;
use sidestick_core::profile::{ActionKind, AxisTarget, Profile};
use sidestick_output::vjoy::VJoy;

use crate::bindings::load;
use crate::vjoy::check_targets;

pub fn swap(bindings: &Path, profile_path: &Path, a: u8, b: u8, force: bool) -> Result<(), String> {
    if a == b {
        return Err(format!("vJoy {a} and vJoy {b} are the same device"));
    }
    let text = std::fs::read_to_string(profile_path)
        .map_err(|e| format!("can't read {}: {e}", profile_path.display()))?;
    let mut profile =
        parse_profile(&text).map_err(|e| format!("{}:\n{e}", profile_path.display()))?;
    let before = routes(&profile);

    let changed = profile.swap_vjoy(VJoyId(a), VJoyId(b));
    if changed == 0 {
        println!("The profile uses neither vJoy {a} nor vJoy {b}: nothing to swap.");
        return Ok(());
    }

    // Each vJoy device must have room for what it receives (vJoy 1 may have fewer buttons than vJoy 2).
    let vjoy = VJoy::load().map_err(|e| e.to_string())?.devices();
    let problems = check_targets(&profile, &vjoy);
    if !problems.is_empty() {
        for p in &problems {
            println!("After the swap: {p}");
        }
        if !force {
            return Err("not swapped (--force to swap anyway)".into());
        }
    }

    let backup = crate::safe_write::backup_path(profile_path, 1);
    crate::safe_write::rewrite(profile_path, write_profile(&profile))
        .map_err(|e| format!("can't write {}: {e}", profile_path.display()))?;

    let labels = load(bindings).unwrap_or_default();
    let label = |id| {
        labels
            .get(id)
            .map_or_else(|| id.to_string(), |d| d.label.clone())
    };
    println!(
        "Swapped vJoy {a} and vJoy {b}: {}.",
        crate::devices::count(changed, "mapping moved", "mappings moved")
    );
    let after = routes(&profile);
    for (device, old) in &before {
        let new = &after[device];
        if old != new {
            println!(
                "   {}: vJoy {} → vJoy {}",
                label(*device),
                list(old),
                list(new)
            );
        }
    }
    println!(
        "Saved in {} (the old one is {}). Restart `run` to use it.",
        profile_path.display(),
        backup.display()
    );
    Ok(())
}

/// Which vJoy devices each physical device goes to.
fn routes(profile: &Profile) -> BTreeMap<sidestick_core::input::DeviceId, Vec<u8>> {
    let mut out: BTreeMap<_, Vec<u8>> = BTreeMap::new();
    for stack in &profile.stacks {
        // Zones and merges aren't a device (they come from axes, listed with their devices), a game device isn't plugged in.
        if !stack.input.device.is_physical() {
            continue;
        }
        for action in &stack.actions {
            let vjoy = match &action.kind {
                ActionKind::Axis {
                    target: AxisTarget::VJoy(target),
                    ..
                } => target.device,
                ActionKind::Button { target, .. } => target.device,
                ActionKind::Hat { target } => target.device,
                _ => continue,
            };
            let list = out.entry(stack.input.device).or_default();
            if !list.contains(&vjoy.0) {
                list.push(vjoy.0);
                list.sort_unstable();
            }
        }
    }
    out
}

fn list(vjoy: &[u8]) -> String {
    let v: Vec<String> = vjoy.iter().map(ToString::to_string).collect();
    v.join(", ")
}
