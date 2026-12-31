//! `led`: list the devices whose LEDs we can set, set one, blink one to find it, put them back to default.

use std::io::{self, Write};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use sidestick_core::bindings::Bindings;
use sidestick_core::led::{Color, LedId, LoupedeckLed};
use sidestick_core::notice::Unreached;
use sidestick_input::loupedeck::hub;
pub use sidestick_output::brand::find_interface;
use sidestick_output::brand::{self, LedBrand, LedInterface, Pairing, pick, same_device};
use sidestick_output::led::{LedBackend, LedError};
use sidestick_output::virpil::{VENDOR_PAGE, read_led_report};

use crate::bindings;
use crate::devices::{catch_ctrl_c, stopped};

/// Every HID interface of the brands whose LEDs we know, and the Loupedecks' serial ports: what a device's LEDs are
/// found in.
pub fn interfaces() -> Vec<LedInterface> {
    let mut found = brand::interfaces();
    found.extend(hub::list().into_iter().map(|d| LedInterface {
        // The port its inputs come from: twins told apart by it.
        parent: Some(d.instance.clone()),
        path: d.instance,
        vid: d.vid,
        pid: d.pid,
        product: d.product,
        serial: d.serial,
        usage_page: 0,
        usage: 0,
        output_len: 0,
        feature_len: 0,
        feature_reports: Vec::new(),
        sent_pages: Vec::new(),
    }));
    found
}

/// Opens the LEDs of the device this interface belongs to.
pub fn open_leds(i: &LedInterface) -> Result<Box<dyn LedBackend + Send>, LedError> {
    match i.brand() {
        Some(LedBrand::Loupedeck) => {
            let lights = hub::Lights::of(&i.path).ok_or(LedError::NotFound)?;
            Ok(Box::new(LoupedeckLeds(lights)))
        }
        _ => brand::open(i),
    }
}

/// A Loupedeck's lights, through the thread that holds its port.
struct LoupedeckLeds(hub::Lights);

impl LedBackend for LoupedeckLeds {
    fn set(&mut self, changes: &[(LedId, Color)]) -> Result<(), LedError> {
        let ours: Vec<(LoupedeckLed, Option<Color>)> = (changes.iter())
            .map(|&(led, color)| match led {
                LedId::Loupedeck(l) => Ok((l, Some(color))),
                _ => Err(LedError::WrongBrand(led)),
            })
            .collect::<Result<_, _>>()?;
        self.0.set(ours).then_some(()).ok_or(LedError::NotFound)
    }

    fn reset(&mut self) -> Result<(), LedError> {
        // The parts of its keys too, or a frame would stay at Off.
        (self.0.set(LoupedeckLed::every().map(|l| (l, None))))
            .then_some(())
            .ok_or(LedError::NotFound)
    }
}

/// The LED interfaces, in a stable order (by product ID, then serial): `led` numbers them from 1.
fn led_devices() -> Vec<LedInterface> {
    let mut found: Vec<LedInterface> = interfaces()
        .into_iter()
        .filter(|i| i.takes_leds())
        .collect();
    found.sort_by(|a, b| (a.pid, &a.serial).cmp(&(b.pid, &b.serial)));
    found
}

/// The device's binding, if it's bound: the one this interface was paired to (twins: [`pick`]), else one with its USB
/// IDs. `all`: every interface of the known brands plugged in.
fn binding_index(bindings: &Bindings, i: &LedInterface, all: &[LedInterface]) -> Option<usize> {
    (bindings.devices.iter())
        .position(|b| find_interface(&b.fingerprint, all).is_ok_and(|p| p.path == i.path))
        .or_else(|| (bindings.devices.iter()).position(|b| same_device(&b.fingerprint, i)))
}

fn describe(i: &LedInterface, bindings: &Bindings, all: &[LedInterface]) -> String {
    let label = binding_index(bindings, i, all).map(|n| bindings.devices[n].label.as_str());
    let name = match label {
        Some(l) if l != i.product => format!("{l} ({})", i.product),
        _ => i.product.clone(),
    };
    format!("{name}, PID {:04X}", i.pid)
}

pub fn list(bindings_path: &Path) -> Result<(), String> {
    let bindings = bindings::load(bindings_path).unwrap_or_default();
    let all = interfaces();
    let leds = led_devices();
    println!("Devices with LEDs we can set");
    println!();
    if leds.is_empty() {
        println!("   None found.");
    }
    for (n, i) in (1..).zip(&leds) {
        println!("{n:>3}. {}", describe(i, &bindings, &all));
    }
    // How each bound device's LEDs are found; two plugged-in devices a binding can't tell apart: `run` drives
    // neither's LEDs.
    if !leds.is_empty() {
        println!();
    }
    for b in &bindings.devices {
        let how = match pick(&b.fingerprint, &all) {
            Ok((_, Pairing::OnlyOne)) => "LEDs found: the only one with its USB IDs",
            Ok((_, Pairing::Serial)) => "LEDs found by its serial",
            Ok((_, Pairing::UsbParent)) => {
                "LEDs found by its USB parent (a twin without a serial plugged in)"
            }
            Err(Unreached::Ambiguous) => {
                "more than one device above has its USB IDs, no serial and Windows' device tree doesn't \
                 tell them apart: `run` drives no LEDs on them (which is which isn't known)"
            }
            Err(Unreached::NotFound) => continue,
        };
        println!("     {}: {how}", b.label);
    }
    // A Virpil device with no LED interface: an unknown firmware, or one without LEDs. Never written to.
    let mut others: Vec<&LedInterface> = all
        .iter()
        .filter(|i| i.usage_page == VENDOR_PAGE && !i.takes_leds())
        .collect();
    others.sort_by_key(|i| i.pid);
    if !others.is_empty() {
        println!();
        println!("Vendor interfaces we leave alone (not the LED report we know):");
        for i in others {
            println!(
                "     {}, feature reports (ID: bytes) {:?}, longest {} bytes",
                describe(i, &bindings, &all),
                i.feature_reports,
                i.feature_len
            );
        }
    }
    Ok(())
}

fn open(device: usize) -> Result<(Box<dyn LedBackend + Send>, LedInterface), String> {
    let leds = led_devices();
    let i = device
        .checked_sub(1)
        .and_then(|n| leds.get(n))
        .ok_or_else(|| {
            format!(
                "no device {device}: `sidestick led list` shows {} of them",
                leds.len()
            )
        })?
        .clone();
    // A command holds a Loupedeck's port itself, for as long as it runs.
    if i.brand() == Some(LedBrand::Loupedeck) {
        hub::hold(hub::list().iter().filter(|d| d.instance == i.path));
        hub::settle();
    }
    let backend = open_leds(&i).map_err(|e| e.to_string())?;
    Ok((backend, i))
}

fn err(e: LedError) -> String {
    e.to_string()
}

pub fn set(bindings_path: &Path, device: usize, led: LedId, color: Color) -> Result<(), String> {
    let bindings = bindings::load(bindings_path).unwrap_or_default();
    let (mut backend, i) = open(device)?;
    backend.set(&[(led, color)]).map_err(err)?;
    println!(
        "{}: LED {led} set to {color}. `sidestick led reset {device}` puts the device's own colors back.",
        describe(&i, &bindings, &interfaces())
    );
    Ok(())
}

pub fn reset(bindings_path: &Path, device: usize) -> Result<(), String> {
    let bindings = bindings::load(bindings_path).unwrap_or_default();
    let (mut backend, i) = open(device)?;
    backend.reset().map_err(err)?;
    println!(
        "{}: LEDs back to the device's own colors.",
        describe(&i, &bindings, &interfaces())
    );
    Ok(())
}

/// Blinks one LED (white, half a second on, half off) until Ctrl+C, then puts the device's LEDs back.
pub fn identify(
    bindings_path: &Path,
    device: usize,
    led: LedId,
    seconds: Option<f64>,
) -> Result<(), String> {
    let bindings = bindings::load(bindings_path).unwrap_or_default();
    let (mut backend, i) = open(device)?;
    catch_ctrl_c();
    println!(
        "{}: blinking LED {led} white. Ctrl+C to stop.",
        describe(&i, &bindings, &interfaces())
    );
    let start = Instant::now();
    let mut was = None;
    let mut result = Ok(());
    let (mut sends, mut sending, mut longest) = (0u32, Duration::ZERO, Duration::ZERO);
    while !stopped() && seconds.is_none_or(|s| start.elapsed().as_secs_f64() < s) {
        let on = start.elapsed().as_secs_f64().fract() < 0.5;
        // Only the changes go to the device.
        if was != Some(on) {
            was = Some(on);
            let color = if on {
                Color::rgb(255, 255, 255)
            } else {
                Color::OFF
            };
            let t = Instant::now();
            let sent = backend.set(&[(led, color)]);
            let took = t.elapsed();
            sends += 1;
            sending += took;
            longest = longest.max(took);
            if let Err(e) = sent {
                result = Err(err(e));
                break;
            }
            print!("\r   {}   ", if on { "on " } else { "off" });
            let _ = io::stdout().flush();
        }
        thread::sleep(Duration::from_millis(20));
    }
    let reset = backend.reset().map_err(err);
    println!("\nLEDs back to the device's own colors.");
    if sends > 0 {
        println!(
            "{sends} LED reports, {:.2} ms each on average, {:.2} ms the longest.",
            sending.as_secs_f64() * 1000.0 / f64::from(sends),
            longest.as_secs_f64() * 1000.0
        );
    }
    result.and(reset)
}

/// `led pair` (hidden): each device DirectInput lists of a brand whose LEDs we know, with the LED interface its USB
/// parent alone finds, next to how `run` finds it: the parent step checked on single devices, twins or not.
pub fn pair(bindings_path: &Path) -> Result<(), String> {
    let scan = bindings::scan(bindings_path)?;
    let all = interfaces();
    for d in scan
        .devices
        .iter()
        .filter(|d| LedBrand::of(d.vid).is_some())
    {
        let f = d.fingerprint();
        println!("{}, PID {:04X}", d.product, d.pid);
        println!(
            "   read from:  {}",
            f.path.as_deref().unwrap_or("(no path)")
        );
        println!(
            "   USB parent: {}",
            brand::input_parent(&f, &all).unwrap_or("(its interface isn't in the listing)")
        );
        let by_parent = brand::pair_by_parent(&f, &all);
        println!(
            "   LEDs by the parent: {}",
            by_parent.map_or("none", |i| i.path.as_str())
        );
        let used = pick(&f, &all);
        let same = match (&used, by_parent) {
            (Ok((i, _)), Some(p)) => i.path == p.path,
            _ => false,
        };
        match used {
            Ok((i, how)) => println!(
                "   `run` finds: {} ({how:?}){}",
                i.path,
                if same { ", the same" } else { ", NOT the same" }
            ),
            Err(why) => println!("   `run` finds: none ({why:?})"),
        }
        println!();
    }
    Ok(())
}

/// Reads the LED report of every Virpil vendor interface (changes nothing): what each firmware holds there.
pub fn probe() -> Result<(), String> {
    for i in (interfaces().iter())
        .filter(|i| i.brand() == Some(LedBrand::Virpil) && i.usage_page == VENDOR_PAGE)
    {
        println!(
            "{}, PID {:04X}: feature reports {:?}",
            i.product, i.pid, i.feature_reports
        );
        match read_led_report(i) {
            Ok(r) => {
                let last = r.iter().rposition(|&b| b != 0).unwrap_or(0);
                println!("   report 2: {:02X?}", &r[..(last + 1).max(8).min(r.len())]);
                println!("   last non-zero byte at {last}, buffer {} bytes", r.len());
            }
            Err(e) => println!("   report 2: {e}"),
        }
    }
    Ok(())
}

/// `led baseline <device> [<led> <color | none>]`: shows the device's baseline, or sets (or removes) one LED
/// of it. The baseline lives with the device's binding (DESIGN.md "LED control"), so the device must be bound.
pub fn baseline(
    bindings_path: &Path,
    device: usize,
    change: Option<(LedId, Option<Color>)>,
) -> Result<(), String> {
    let mut bindings = bindings::load(bindings_path)?;
    let leds = led_devices();
    let i = device
        .checked_sub(1)
        .and_then(|n| leds.get(n))
        .ok_or_else(|| {
            format!(
                "no device {device}: `sidestick led list` shows {} of them",
                leds.len()
            )
        })?;
    let all = interfaces();
    let name = describe(i, &bindings, &all);
    let index = binding_index(&bindings, i, &all).ok_or_else(|| {
        format!(
            "{name} isn't bound: `sidestick bind` it first (the baseline lives with its binding)"
        )
    })?;
    if let Some((led, color)) = change {
        led.whole()?;
        let ours = matches!(
            (i.brand(), led),
            (Some(LedBrand::Virpil), LedId::Virpil(_))
                | (Some(LedBrand::Sony), LedId::Sony(_))
                | (Some(LedBrand::Loupedeck), LedId::Loupedeck(_))
        );
        if !ours {
            return Err(format!("LED {led} isn't one of {name}'s"));
        }
        let leds = &mut bindings.devices[index].leds;
        match color {
            Some(c) => {
                leds.insert(led, c);
            }
            None => {
                leds.remove(&led);
            }
        }
        bindings::save(bindings_path, &bindings)?;
    }
    // Each LED's own color, else its group's (the device's own colors sets a group's).
    let leds = bindings.devices[index].baseline();
    if leds.is_empty() {
        println!(
            "{name}: no baseline: `run` leaves its LEDs as the device has them, until an action drives one."
        );
    } else {
        println!("{name}: baseline while `run` runs (the others are left as the device has them):");
        for (led, color) in &leds {
            println!("   {led} {color}");
        }
    }
    Ok(())
}
