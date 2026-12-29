//! `passthrough`: writes the basic remap profile, each device straight to a vJoy device.

use std::collections::BTreeMap;
use std::path::Path;

use sidestick_core::bindings::Bindings;
use sidestick_core::calibration::{Rests, rests};
use sidestick_core::config::{parse_profile, write_profile};
use sidestick_core::input::DeviceId;
use sidestick_core::output::VJoyId;
use sidestick_core::passthrough::{Current, Layout, Source, add_new as add, passthrough};
use sidestick_output::vjoy::VJoy;

use crate::bindings::{Status, save, scan};

/// `pairs`: (device number in `list`, vJoy device). Empty: device 1 → vJoy 1, 2 → 2, … when there are
/// enough vJoy devices.
pub fn run(
    bindings: &Path,
    pairs: &[(usize, u8)],
    out: &Path,
    name: &str,
    force: bool,
) -> Result<(), String> {
    if out.exists() && !force {
        return Err(format!(
            "{} already exists (--force to replace it)",
            out.display()
        ));
    }
    let mut scan = scan(bindings)?;
    for notice in &scan.notices {
        println!("Changed since last time (still bound): {notice}");
    }
    let vjoy = vjoy_layouts()?;

    let count = scan.devices.len();
    let pairs: Vec<(usize, u8)> = if pairs.is_empty() {
        if count > vjoy.len() {
            let example: Vec<String> = (1..=count)
                .map(|n| format!("{n}={}", n.min(vjoy.len()).max(1)))
                .collect();
            return Err(format!(
                "{count} devices but {} vJoy devices: say where each one goes, e.g. \
                 `sidestick passthrough {}`",
                vjoy.len(),
                example.join(" ")
            ));
        }
        (1..=count).zip(vjoy.keys().map(|v| v.0)).collect()
    } else {
        pairs.to_vec()
    };

    let mut sources = Vec::new();
    let mut bound_now = false;
    for &(n, target) in &pairs {
        if n == 0 || n > count {
            return Err(format!(
                "there's no device {n}: `sidestick list` numbers them 1 to {count}"
            ));
        }
        let device = &scan.devices[n - 1];
        let id = match &scan.status[n - 1] {
            Status::Bound(id) => *id,
            Status::Maybe(_) => {
                return Err(format!(
                    "{n}. {} looks like a device bound before that changed: confirm it first \
                     (`sidestick list` shows how)",
                    device.name
                ));
            }
            Status::New => {
                let id = scan.bindings.add(device.name.clone(), device.fingerprint());
                println!("{n}. {} bound: \"{}\" ({id}).", device.name, device.name);
                bound_now = true;
                id
            }
        };
        sources.push(Source {
            device: id,
            label: format!("{n}. {}", device.name),
            layout: Layout {
                axes: device.axes.clone(),
                buttons: device.buttons,
                hats: device.hats,
            },
            rests: rests_of(&scan.bindings, id),
            target: VJoyId(target),
        });
    }
    if bound_now {
        save(bindings, &scan.bindings)?;
    }

    let result = passthrough(name, &sources, &vjoy)?;
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    }
    crate::safe_write::write(out, write_profile(&result.profile))
        .map_err(|e| format!("can't write {}: {e}", out.display()))?;
    for (&(n, target), source) in pairs.iter().zip(&sources) {
        let stacks = result
            .profile
            .stacks
            .iter()
            .filter(|s| s.input.device == source.device)
            .count();
        println!(
            "{n}. {} → vJoy {target}: {}",
            scan.devices[n - 1].name,
            crate::devices::count(stacks, "control", "controls")
        );
    }
    for line in &result.left_out {
        println!("Left out: {line}");
    }
    println!("Saved in {}", out.display());
    Ok(())
}

/// `passthrough --add-new`: maps the inputs the profile doesn't use yet, each on its device's own vJoy
/// device, and says what it added. The old file is kept next to it as `.bak`.
pub fn add_new(bindings: &Path, profile_path: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(profile_path)
        .map_err(|e| format!("can't read {}: {e}", profile_path.display()))?;
    let profile = parse_profile(&text).map_err(|e| format!("{}:\n{e}", profile_path.display()))?;
    let scan = scan(bindings)?;
    for notice in &scan.notices {
        println!("Changed since last time (still bound): {notice}");
    }
    let current: Vec<Current> = scan
        .devices
        .iter()
        .zip(&scan.status)
        .filter_map(|(d, status)| match status {
            Status::Bound(id) => Some(Current {
                device: *id,
                label: scan.label(*id).to_string(),
                layout: Layout {
                    axes: d.axes.clone(),
                    buttons: d.buttons,
                    hats: d.hats,
                },
                rests: rests_of(&scan.bindings, *id),
            }),
            _ => None,
        })
        .collect();
    let result = add(&profile, &current, &vjoy_layouts()?)?;

    for line in &result.skipped {
        println!("Not touched: {line}");
    }
    for line in &result.left_out {
        println!("Left out: {line}");
    }
    if result.added.is_empty() {
        println!(
            "Nothing new to map: the profile already uses every input of its connected devices."
        );
        return Ok(());
    }
    let backup = crate::safe_write::backup_path(profile_path, 1);
    crate::safe_write::rewrite(profile_path, write_profile(&result.profile))
        .map_err(|e| format!("can't write {}: {e}", profile_path.display()))?;
    println!(
        "Added {} (check in game):",
        crate::devices::count(result.added.len(), "mapping", "mappings")
    );
    for line in &result.added {
        println!("   {line}");
    }
    println!(
        "Saved in {} (the old one is {})",
        profile_path.display(),
        backup.display()
    );
    Ok(())
}

/// Where a device's axes rest, by its calibration.
fn rests_of(bindings: &Bindings, id: DeviceId) -> Rests {
    (bindings.get(id)).map_or_else(Default::default, |b| rests(&b.calibration))
}

/// Every configured vJoy device's controls.
fn vjoy_layouts() -> Result<BTreeMap<VJoyId, Layout>, String> {
    let vjoy = VJoy::load().map_err(|e| e.to_string())?;
    Ok(vjoy
        .devices()
        .into_iter()
        .map(|d| {
            (
                d.id,
                Layout {
                    axes: d.axes,
                    buttons: d.buttons,
                    hats: d.hats,
                },
            )
        })
        .collect())
}
