//! `sidestick record`: one device's raw HID reports, every one, to a CSV. A dev tool, read only: the device is picked
//! as `list` numbers it (or by its label), opened for reading beside whatever else reads it. The reading is
//! `sidestick_input::hid_record`.

use std::path::{Path, PathBuf};

use crate::bindings::Status;

/// Records `device` (a number from `list`, or a bound device's label) for `seconds`, into `out` or the recordings
/// folder.
pub fn run(
    bindings: &Path,
    device: &str,
    seconds: f64,
    out: Option<PathBuf>,
) -> Result<(), String> {
    let scan = crate::bindings::scan(bindings)?;
    let picked = match device.parse::<usize>() {
        Ok(n) => scan.devices.get(n.wrapping_sub(1)).map(|d| (n, d)),
        Err(_) => {
            let want = device.to_lowercase();
            (1..)
                .zip(&scan.devices)
                .zip(&scan.status)
                .find_map(|((n, d), s)| {
                    let label = match s {
                        Status::Bound(id) => scan.label(*id).to_lowercase(),
                        _ => String::new(),
                    };
                    (label.contains(&want) || d.name.to_lowercase().contains(&want))
                        .then_some((n, d))
                })
        }
    };
    let Some((n, d)) = picked else {
        return Err(format!(
            "no device \"{device}\": `sidestick list` numbers them"
        ));
    };
    let Some(path) = d.path.as_deref() else {
        return Err(format!("{}: Windows gave no HID path for it", d.name));
    };
    let label = match &scan.status[n - 1] {
        Status::Bound(id) => scan.label(*id).to_string(),
        _ => d.name.clone(),
    };
    let out = match out {
        Some(out) => out,
        None => {
            let dir = crate::profiles::app_dir().join("recordings");
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let name: String = (label.chars())
                .map(|c| if c.is_alphanumeric() { c } else { '-' })
                .collect();
            dir.join(format!("record-{name}-{}.csv", crate::crash::stamp()))
        }
    };
    println!(
        "Recording {n}. {label} for {seconds} s: every report, into {}",
        crate::crash::shown(&out)
    );
    println!("Ctrl+C ends it early (the file is kept).");
    crate::devices::catch_ctrl_c();
    let summary =
        sidestick_input::hid_record::record(&label, path, seconds, &out, &crate::devices::stopped)?;
    println!("{}", summary.lines());
    Ok(())
}
