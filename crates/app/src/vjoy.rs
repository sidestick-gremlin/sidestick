//! The vJoy side of `list`, and `identify`.

use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use sidestick_core::config::axis_name;
use sidestick_core::eval::Outputs;
use sidestick_core::input::Axis;
use sidestick_core::output::{VJoyAxis, VJoyButton, VJoyId};
use sidestick_core::profile::{ActionKind, AxisTarget, Profile};
use sidestick_output::vjoy::{VJoy, VJoyOutput, version_string};
use sidestick_output::{HatKind, OutputBackend, OutputError, VJoyDevice, VJoyStatus};

use crate::devices::{catch_ctrl_c, controls_summary, stopped};
use sidestick_game_detect::windows::process::process_info;

pub fn list() {
    println!("vJoy devices (outputs)");
    println!();
    let vjoy = match VJoy::load() {
        Ok(v) => v,
        Err(e) => {
            println!("   {e}");
            return;
        }
    };
    let versions = vjoy.versions();
    let state = if vjoy.enabled() {
        "enabled"
    } else {
        "DISABLED"
    };
    println!("   vJoy {}, {state}", version_string(versions.driver));
    if !versions.matching() {
        println!(
            "   warning: the driver ({}) and its DLL ({}) are different versions",
            version_string(versions.driver),
            version_string(versions.dll)
        );
    }
    let devices = vjoy.devices();
    if devices.is_empty() {
        println!("   No vJoy device is configured.");
    }
    for d in devices {
        let hats = match (d.hats, d.hat_kind) {
            (0, _) => "",
            (_, HatKind::Continuous) => " (continuous)",
            (_, HatKind::Discrete) => " (4 directions)",
        };
        println!(
            "   vJoy {}: {}{hats}, {}",
            d.id.0,
            controls_summary(&d.axes, d.buttons, d.hats),
            status(d.status)
        );
    }
}

fn status(status: VJoyStatus) -> String {
    match status {
        VJoyStatus::Free => "free".into(),
        VJoyStatus::Ours => "held by us".into(),
        VJoyStatus::Busy { owner: Some(pid) } => format!("in use by {}", program(pid)),
        VJoyStatus::Busy { owner: None } => "in use by another program".into(),
        VJoyStatus::Missing => "missing".into(),
        VJoyStatus::Unknown => "status unknown".into(),
    }
}

/// "Joystick Gremlin.exe (process 1234)", or just the process number if we can't see its name.
pub fn program(pid: u32) -> String {
    let name = process_info(pid).path.and_then(|p| {
        Path::new(&p)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
    });
    match name {
        Some(name) => format!("{name} (process {pid})"),
        None => format!("process {pid}"),
    }
}

/// Moves one axis of a vJoy device back and forth and blinks one button, until Ctrl+C, so the device is
/// easy to spot in a game's binding screen (or in `monitor --vjoy`). `seconds` stops it by itself.
pub fn identify(
    device: u8,
    axis: Axis,
    button: u16,
    seconds: Option<f64>,
) -> Result<(), OutputError> {
    let id = VJoyId(device);
    let vjoy = VJoy::load()?;
    let busy = |e| match e {
        OutputError::Busy {
            id,
            owner: Some(pid),
        } => {
            eprintln!(
                "vJoy device {} is in use by {}: close it first.",
                id.0,
                program(pid)
            );
            e
        }
        e => e,
    };
    let mut output = VJoyOutput::open(vjoy, &[id]).map_err(busy)?;
    catch_ctrl_c();
    println!(
        "vJoy {device}: moving axis {} and blinking button {button}. Ctrl+C to stop.",
        axis_name(axis)
    );

    let start = Instant::now();
    let target_axis = VJoyAxis { device: id, axis };
    let target_button = VJoyButton { device: id, button };
    let mut outputs = Outputs::default();
    while !stopped() && seconds.is_none_or(|s| start.elapsed().as_secs_f64() < s) {
        let t = start.elapsed().as_secs_f64();
        // One full sweep every 4 s; the button is pressed for the first half of every second.
        let v = (t * std::f64::consts::TAU / 4.0).sin();
        let pressed = t.fract() < 0.5;
        outputs.axes.insert(target_axis, v);
        outputs.buttons.insert(target_button, pressed);
        output.write(&outputs)?;
        for event in output.take_events() {
            println!("\n{event}");
        }
        print!(
            "\r   axis {} {v:+.2}   button {button} {}   ",
            axis_name(axis),
            if pressed { "pressed " } else { "released" }
        );
        let _ = io::stdout().flush();
        thread::sleep(Duration::from_millis(20));
    }
    drop(output);
    println!("\nvJoy {device} is back to neutral and released.");
    Ok(())
}
/// Outputs the vJoy devices don't have (the vJoy health check).
pub fn check_targets(profile: &Profile, vjoy: &[VJoyDevice]) -> Vec<String> {
    let mut problems = BTreeSet::new();
    for action in profile.stacks.iter().flat_map(|s| &s.actions) {
        let (device, problem) = match &action.kind {
            ActionKind::Axis {
                target: AxisTarget::VJoy(target),
                ..
            } => (
                target.device,
                vjoy.iter()
                    .find(|d| d.id == target.device)
                    .filter(|d| !d.axes.contains(&target.axis))
                    .map(|_| {
                        format!(
                            "vJoy {} has no {} axis",
                            target.device.0,
                            sidestick_core::config::axis_name(target.axis)
                        )
                    }),
            ),
            ActionKind::Button { target, .. } => (
                target.device,
                vjoy.iter()
                    .find(|d| d.id == target.device)
                    .filter(|d| target.button > d.buttons)
                    .map(|d| {
                        format!(
                            "vJoy {} has {} buttons, the profile uses more",
                            target.device.0, d.buttons
                        )
                    }),
            ),
            ActionKind::Hat { target } => (
                target.device,
                vjoy.iter()
                    .find(|d| d.id == target.device)
                    .filter(|d| target.hat > d.hats)
                    .map(|d| {
                        format!(
                            "vJoy {} has {} hats, the profile uses more",
                            target.device.0, d.hats
                        )
                    }),
            ),
            _ => continue,
        };
        if !vjoy.iter().any(|d| d.id == device) {
            problems.insert(format!("vJoy device {} isn't configured", device.0));
        } else if let Some(p) = problem {
            problems.insert(format!("{p}: those outputs do nothing"));
        }
    }
    problems.into_iter().collect()
}
