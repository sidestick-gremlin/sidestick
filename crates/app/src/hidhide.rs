//! What HidHide does to this app: shown by `list`, and by `run` when a device it needs is hidden (D5).

use sidestick_core::bindings::Bindings;
use sidestick_core::input::DeviceId;
use sidestick_input::hidhide::{self, Status};
use sidestick_input::{DeviceInfo, UsbIds, hidden};

/// A game controller hidden from this app, and the bound device it probably is.
#[derive(Debug)]
pub struct Hidden {
    pub ids: UsbIds,
    pub bound: Option<(DeviceId, String)>,
}

/// The game controllers hidden from us, given the ones DirectInput shows (`seen`).
pub fn hidden_devices(seen: &[DeviceInfo], bindings: &Bindings) -> Vec<Hidden> {
    if hidhide::status() != Status::Running {
        return Vec::new();
    }
    hidden(&hidhide::present_game_controllers(), seen)
        .into_iter()
        .map(|ids| {
            let bound = bindings
                .devices
                .iter()
                .find(|b| {
                    b.fingerprint.vid == ids.vid
                        && b.fingerprint.pid == ids.pid
                        && b.fingerprint.interface == ids.interface
                })
                .map(|b| (b.id, b.both_names()));
            Hidden { ids, bound }
        })
        .collect()
}

/// The HidHide part of `list`.
pub fn print_report(seen: &[DeviceInfo], bindings: &Bindings) {
    println!("HidHide");
    println!();
    match hidhide::status() {
        Status::NotInstalled => {
            println!("   not installed: games see your physical devices as well as the vJoy ones.");
        }
        Status::Stopped => {
            println!(
                "   installed but not running: games see your physical devices as well as the vJoy ones."
            );
        }
        Status::Running => {
            let hidden = hidden_devices(seen, bindings);
            if hidden.is_empty() {
                println!("   running, and hides nothing from this app.");
            } else {
                println!(
                    "   running, and hides {} from this app:",
                    crate::devices::count(hidden.len(), "game controller", "game controllers")
                );
                for h in &hidden {
                    println!("   - {}", describe(h));
                }
                println!(
                    "   To use them, add this exe to HidHide's whitelist (HidHide Configuration Client,"
                );
                println!("   Applications tab):");
                println!("   {}", exe_path());
            }
        }
    }
    println!();
}

/// "VID 3344, PID 40D7 (bound: "RIGHT VPC Stick WarBRD")"
pub fn describe(h: &Hidden) -> String {
    let ids = format!("VID {:04X}, PID {:04X}", h.ids.vid, h.ids.pid);
    match &h.bound {
        Some((_, label)) => format!("{ids} (bound: \"{label}\")"),
        None => ids,
    }
}

pub fn exe_path() -> String {
    std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "SideStick.exe".to_string())
}
