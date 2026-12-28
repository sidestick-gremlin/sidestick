//! `list` and `monitor`: the input devices we can see, and their live values.

use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use sidestick_core::config::axis_name;
use sidestick_core::input::{Axis, HatValue};
use sidestick_input::devices::{Device, Devices};
use sidestick_input::{DeviceInfo, InputBackend, InputDevice, InputError};

use crate::bindings::Status;
use windows_sys::Win32::System::Console::{
    ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode, GetStdHandle, STD_OUTPUT_HANDLE,
    SetConsoleCtrlHandler, SetConsoleMode,
};

static STOP: AtomicBool = AtomicBool::new(false);
/// The program has cleaned up after a stop ([`cleaned_up`]).
static CLEANED_UP: AtomicBool = AtomicBool::new(false);

/// Ctrl+C or Ctrl+Break: a stop. The console window closing: a stop too, but Windows ends the process as soon as
/// this returns, so wait for the cleanup (vJoy neutral, LEDs handed back, G1), a few seconds at most (Windows gives
/// 5). A logoff or a shutdown never comes here: Windows sends those to a console program only when it doesn't load
/// user32, and ours does (the window, game detection). `run` in a terminal gets no clean stop at a logoff; the GUI
/// catches it with its own hidden window (`sidestick_gui::shutdown`, EDGE_CASES E5).
unsafe extern "system" fn on_ctrl(kind: u32) -> i32 {
    STOP.store(true, Ordering::SeqCst);
    // CTRL_CLOSE_EVENT, CTRL_LOGOFF_EVENT, CTRL_SHUTDOWN_EVENT (the last two never come: above).
    if matches!(kind, 2 | 5 | 6) {
        let start = std::time::Instant::now();
        while !CLEANED_UP.load(Ordering::SeqCst)
            && start.elapsed() < std::time::Duration::from_millis(4_000)
        {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    1
}

/// Says the cleanup after a stop is done: a window closing can end the process now.
pub fn cleaned_up() {
    CLEANED_UP.store(true, Ordering::SeqCst);
}

/// From now on, Ctrl+C sets [`stopped`] instead of killing the process, so we can clean up.
pub fn catch_ctrl_c() {
    unsafe { SetConsoleCtrlHandler(Some(on_ctrl), 1) };
}

pub fn stopped() -> bool {
    STOP.load(Ordering::SeqCst)
}

/// A stop asked by the GUI ("Switch off"): the same as Ctrl+C for `run`.
pub fn request_stop() {
    STOP.store(true, Ordering::SeqCst);
}

/// Before the GUI starts `run` again: no stop pending, no cleanup done yet.
pub fn clear_stop() {
    STOP.store(false, Ordering::SeqCst);
    CLEANED_UP.store(false, Ordering::SeqCst);
}

pub fn list(bindings: &Path) -> Result<(), String> {
    let scan = crate::bindings::scan(bindings)?;
    let inputs = &scan.devices;
    for notice in &scan.notices {
        println!("Changed since last time (still bound): {notice}");
        println!();
    }
    println!("Input devices");
    println!();
    if inputs.is_empty() {
        println!("No input devices found (see HidHide below).");
        println!();
    }
    for (n, (d, status)) in (1..).zip(inputs.iter().zip(&scan.status)) {
        println!("{n}. {}", d.name);
        match status {
            Status::Bound(id) => println!("   bound:     \"{}\" ({id})", scan.label(*id)),
            Status::New => println!("   bound:     not yet (`sidestick bind {n}`)"),
            Status::Maybe(ids) => {
                for id in ids {
                    println!(
                        "   bound:     maybe \"{}\" ({id}), changed. If it is: `sidestick bind {n} --id {id}`",
                        scan.label(*id)
                    );
                }
            }
        }
        if d.product != d.name {
            println!("   product:   {}", d.product);
        }
        println!("   USB IDs:   VID {:04X}, PID {:04X}", d.vid, d.pid);
        println!("   controls:  {}", controls(d));
        println!("   serial:    {}", d.serial.as_deref().unwrap_or("(none)"));
        if let Some(i) = d.interface {
            println!("   interface: {i}");
        }
        println!("   path:      {}", d.path.as_deref().unwrap_or("(unknown)"));
        println!();
    }
    let hidden = crate::hidhide::hidden_devices(inputs, &scan.bindings);
    for id in scan.offline() {
        let why = if hidden
            .iter()
            .any(|h| h.bound.as_ref().is_some_and(|(b, _)| *b == id))
        {
            "hidden from this app by HidHide"
        } else {
            "not connected"
        };
        println!("Bound but {why}: \"{}\" ({id})", scan.label(id));
        println!();
    }
    crate::hidhide::print_report(inputs, &scan.bindings);
    crate::vjoy::list();
    Ok(())
}

pub fn monitor(include_vjoy: bool, interval_ms: u64) -> Result<(), InputError> {
    let mut backend = Devices::new()?;
    let infos: Vec<_> = backend
        .devices()?
        .into_iter()
        .filter(|d| include_vjoy || !d.is_vjoy())
        .collect();
    if infos.is_empty() {
        println!("No devices to monitor. `sidestick list` says why.");
        return Ok(());
    }
    let mut devices: Vec<Device> = Vec::new();
    for info in &infos {
        devices.push(backend.open(info)?);
    }

    catch_ctrl_c();
    unsafe {
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut mode = 0;
        if GetConsoleMode(out, &mut mode) != 0 {
            SetConsoleMode(out, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
        }
    }
    let mut stdout = io::stdout().lock();
    // Alternate screen, cursor hidden: the view redraws in place and the terminal is left as it was.
    let _ = write!(stdout, "\x1b[?1049h\x1b[?25l");
    let mut screen = String::new();
    while !stopped() {
        screen.clear();
        screen.push_str("\x1b[H");
        line(
            &mut screen,
            "Live input values. Ctrl+C to stop. (Devices plugged in later aren't shown yet.)",
        );
        line(&mut screen, "");
        for (n, device) in (1..).zip(devices.iter_mut()) {
            draw(&mut screen, n, device);
        }
        screen.push_str("\x1b[J");
        let _ = stdout.write_all(screen.as_bytes());
        let _ = stdout.flush();
        thread::sleep(Duration::from_millis(interval_ms));
    }
    let _ = write!(stdout, "\x1b[?25h\x1b[?1049l");
    let _ = stdout.flush();
    Ok(())
}

fn draw(screen: &mut String, n: usize, device: &mut Device) {
    let name = device.info().name.clone();
    let snapshot = match device.poll() {
        Ok(s) => s,
        Err(e) => {
            line(screen, &format!("{n}. {name}: {e}"));
            line(screen, "");
            return;
        }
    };
    line(screen, &format!("{n}. {name}"));
    for &(axis, v) in &snapshot.axes {
        line(
            screen,
            &format!("   {:<8} {v:+.3}  {}", axis_name(axis), bar(v)),
        );
    }
    if !snapshot.buttons.is_empty() {
        let pressed: Vec<String> = (1..)
            .zip(&snapshot.buttons)
            .filter(|&(_, &b)| b)
            .map(|(i, _)| i.to_string())
            .collect();
        let pressed = if pressed.is_empty() {
            "-".to_string()
        } else {
            pressed.join(" ")
        };
        line(
            screen,
            &format!("   buttons pressed ({}): {pressed}", snapshot.buttons.len()),
        );
    }
    for (i, h) in (1..).zip(&snapshot.hats) {
        let v = match h {
            HatValue::Centered => "centered".to_string(),
            HatValue::Direction(d) => format!("{:.2}°", f64::from(*d) / 100.0),
        };
        line(screen, &format!("   hat {i}: {v}"));
    }
    line(screen, "");
}

/// A line of the view, clearing whatever the previous frame left after it.
fn line(screen: &mut String, text: &str) {
    let _ = write!(screen, "{text}\x1b[K\r\n");
}

/// -1 … 1 as a 41-character gauge, the center marked.
fn bar(v: f64) -> String {
    const HALF: i32 = 20;
    let pos = (v.clamp(-1.0, 1.0) * f64::from(HALF)).round() as i32;
    (-HALF..=HALF)
        .map(|i| {
            if i == pos {
                '#'
            } else if i == 0 {
                '|'
            } else {
                '-'
            }
        })
        .collect()
}

fn controls(d: &DeviceInfo) -> String {
    controls_summary(&d.axes, d.buttons, d.hats)
}

/// "6 axes (x y z rx ry slider0), 35 buttons, 0 hats"
pub fn controls_summary(axes: &[Axis], buttons: u16, hats: u8) -> String {
    let names: Vec<&str> = axes.iter().map(|&a| axis_name(a)).collect();
    format!(
        "{} ({}), {}, {}",
        count(axes.len(), "axis", "axes"),
        names.join(" "),
        count(buttons.into(), "button", "buttons"),
        count(hats.into(), "hat", "hats")
    )
}

pub fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}
