//! The probe on Windows: the device list (DirectInput's, as SideStick sees them), the steps on the console, the
//! readings (`sidestick_input::hid_record::Reader`) into one file next to the exe.

use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use sidestick_input::directinput::DirectInput;
use sidestick_input::hid_record::Reader;
use sidestick_input::record::header;
use sidestick_input::{DeviceInfo, InputBackend};

use crate::steps::{
    STEPS, Span, counted, file_head, file_name, hidden_message, moved, stamp, step_line,
};

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// How long a device plugged back in may take to show up again.
const BACK_WITHIN: Duration = Duration::from_secs(15);

pub fn main() -> i32 {
    println!("sidestick-probe {VERSION}");
    println!(
        "Records one game controller's raw readings, step by step, into a file for the SideStick team."
    );
    println!("Nothing on your PC or the device is changed.");
    println!();
    let lines = enter_lines();
    let code = match run(&lines) {
        Ok(path) => {
            println!();
            println!("All done. The readings are in:");
            println!("  {}", path.display());
            println!("Please send us that file. Thank you!");
            0
        }
        Err(e) => {
            println!();
            println!("Stopped: {e}");
            1
        }
    };
    println!();
    println!("Press Enter to close.");
    let _ = next_enter(&lines);
    code
}

/// How long after a prompt (or a step's start) an Enter still counts as the one before, doubled.
const DOUBLED: Duration = Duration::from_millis(500);

/// The next Enter pressed from now: one pressed earlier (during a timed step) or in this prompt's first half second
/// (the step before ended by a double Enter, the second coming after the first drain) is
/// dropped, so it can't answer this prompt (the replug would pass at once, nothing unplugged).
fn next_enter(lines: &Receiver<String>) -> Result<String, String> {
    let asked = Instant::now();
    loop {
        let line = lines.recv().map_err(|_| "no keyboard input".to_string())?;
        if asked.elapsed() >= DOUBLED {
            return Ok(line);
        }
    }
}

/// Each line typed, as it comes (a thread of its own, so a step's reading stops on Enter).
fn enter_lines() -> Receiver<String> {
    let (send, receive) = channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines() {
            if send.send(line.unwrap_or_default()).is_err() {
                break;
            }
        }
    });
    receive
}

fn game_controllers() -> Result<Vec<DeviceInfo>, String> {
    let mut di = DirectInput::new().map_err(|e| format!("DirectInput didn't start: {e}"))?;
    let devices = di
        .devices()
        .map_err(|e| format!("can't list the devices: {e}"))?;
    Ok(devices
        .into_iter()
        .filter(|d| !d.is_vjoy() && d.path.is_some())
        .collect())
}

/// The game controllers Windows has that this exe can't see: HidHide hides them from it.
fn hidden_note(seen: &[DeviceInfo]) -> Option<String> {
    let present = sidestick_input::hidhide::present_game_controllers();
    let hidden = sidestick_input::hidden(&present, seen);
    if hidden.is_empty() {
        return None;
    }
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "sidestick-probe.exe".into());
    // Its list read when we may (it may be added in HidHide's window, not saved yet).
    let listed = sidestick_input::hidhide::config().map(|c| c.whitelists_us());
    Some(hidden_message(hidden.len(), &exe, listed))
}

fn run(lines: &Receiver<String>) -> Result<PathBuf, String> {
    let devices = game_controllers()?;
    if devices.is_empty() {
        return Err(hidden_note(&devices).unwrap_or_else(|| "no game controller found.".into()));
    }
    if let Some(note) = hidden_note(&devices) {
        println!("Note: {note}");
        println!();
    }
    println!("Game controllers:");
    for (n, d) in devices.iter().enumerate() {
        println!("  {}. {}", n + 1, describe(d));
    }
    let device = loop {
        println!("Which one? Type its number, then Enter:");
        let line = lines.recv().map_err(|_| "no keyboard input".to_string())?;
        match line.trim().parse::<usize>() {
            Ok(n) if (1..=devices.len()).contains(&n) => break devices[n - 1].clone(),
            _ => println!("Not a number from the list."),
        }
    };
    let path = device.path.clone().unwrap_or_default();
    let mut reader = Reader::open(&path)?;
    if reader.axes.is_empty() {
        return Err(format!("{} has no axis to read.", device.name));
    }
    let names: Vec<String> = reader.axes.iter().map(|a| a.name.clone()).collect();

    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    let out = dir.join(file_name(
        device.vid,
        device.pid,
        device.interface,
        &stamp(unix),
    ));
    let file = std::fs::File::create(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut file = std::io::BufWriter::new(file);
    let io = |e: std::io::Error| format!("writing the file: {e}");
    file.write_all(
        file_head(
            VERSION,
            &device.product,
            device.vid,
            device.pid,
            device.interface,
        )
        .as_bytes(),
    )
    .map_err(io)?;
    file.write_all(header(&device.product, None, &reader.axes).as_bytes())
        .map_err(io)?;

    println!();
    println!(
        "Have the control we asked about ready. {} steps; Enter starts each one.",
        STEPS.len()
    );
    for (i, step) in STEPS.iter().enumerate() {
        let n = i + 1;
        println!();
        println!("Step {n} of {}: {}", STEPS.len(), step.title);
        println!("  {}", step.say);
        if step.replug {
            println!("  Press Enter once it's plugged back in.");
            next_enter(lines)?;
            let (started, count) = (reader.started, reader.count);
            drop(reader);
            reader = reopen(&device)?;
            // One clock and one count for the whole file (both would start again at 0 otherwise).
            (reader.started, reader.count) = (started, count);
            if reader.axes.iter().map(|a| &a.name).ne(names.iter()) {
                return Err("the device came back different: plug in the same one".into());
            }
            println!("  Found it again. Don't touch it.");
        } else {
            println!("  Press Enter to start.");
            next_enter(lines)?;
        }
        file.write_all(step_line(n, step).as_bytes()).map_err(io)?;
        let until = step.timed.map(|d| reader.started.elapsed() + d);
        match step.timed {
            Some(d) => println!("  Reading for {} seconds...", d.as_secs()),
            None => println!("  Reading. Press Enter when done."),
        }
        let mut spans = vec![Span::default(); names.len()];
        let mut shown = Instant::now();
        let mut count = 0u64;
        // An Enter in the step's first half second is the start's, doubled: dropped, it doesn't end the step.
        let began = Instant::now();
        let stop =
            || step.timed.is_none() && lines.try_recv().is_ok() && began.elapsed() >= DOUBLED;
        reader.read(&mut file, until, &stop, &mut |report| {
            for (span, raw) in spans.iter_mut().zip(&report.raw) {
                if let Some(raw) = raw {
                    span.push(*raw);
                }
            }
            count += 1;
            if shown.elapsed() > Duration::from_millis(250) {
                print!("\r  {count} readings");
                let _ = std::io::stdout().flush();
                shown = Instant::now();
            }
        })?;
        println!("\r  {count} readings. {}", moved(&names, &spans));
    }
    file.write_all(b"# end\n").map_err(io)?;
    file.flush().map_err(io)?;
    Ok(out)
}

/// "VelocityOne Flight · 10F5:7001 · interface 0 · 3 axes, 20 buttons, 2 hats": twins of one name told apart by their
/// interface and what they have.
fn describe(d: &DeviceInfo) -> String {
    let mi = d
        .interface
        .map_or(String::new(), |n| format!(" · interface {n}"));
    format!(
        "{} · {:04X}:{:04X}{mi} · {}, {}, {}",
        d.name,
        d.vid,
        d.pid,
        counted(d.axes.len(), "axis", "axes"),
        counted(usize::from(d.buttons), "button", "buttons"),
        counted(usize::from(d.hats), "hat", "hats")
    )
}

/// The same device plugged back in: same USB IDs and interface, opened again (its path may change with the port).
fn reopen(device: &DeviceInfo) -> Result<Reader, String> {
    let since = Instant::now();
    loop {
        let found = game_controllers()?
            .into_iter()
            .find(|d| (d.vid, d.pid, d.interface) == (device.vid, device.pid, device.interface));
        if let Some(path) = found.and_then(|d| d.path)
            && let Ok(reader) = Reader::open(&path)
        {
            return Ok(reader);
        }
        if since.elapsed() > BACK_WITHIN {
            return Err(format!(
                "{} didn't come back within {} seconds.",
                device.name,
                BACK_WITHIN.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}
