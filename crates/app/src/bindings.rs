//! The bindings file of this PC, and `bind` / `unbind`.
//!
//! The file lives in `%APPDATA%\SideStick\bindings.toml` (per user and machine, never shared with a
//! profile, D8). `--bindings <file>` uses another one, for tests.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sidestick_core::bindings::{Bindings, Fingerprint, LedPlace, Match, match_devices};
use sidestick_core::config::{axis_name, parse_bindings, write_bindings};
use sidestick_core::input::{Axis, DeviceId};
use sidestick_core::led::{LedId, LoupedeckLed};
use sidestick_input::devices::Devices;
use sidestick_input::{DeviceInfo, InputBackend};
use uuid::Uuid;

/// The default bindings file.
pub fn default_path() -> PathBuf {
    let base = std::env::var_os("APPDATA").map_or_else(|| PathBuf::from("."), PathBuf::from);
    base.join("SideStick").join("bindings.toml")
}

/// The bindings in this file; none if it doesn't exist yet.
pub fn load(path: &Path) -> Result<Bindings, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse_bindings(&text)
            .map(|b| without_unreadable(b, sidestick_core::build::for_everyone()))
            .map(placed_already)
            .map(colored)
            .map_err(|e| format!("{}:\n{e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Bindings::default()),
        Err(e) => Err(format!("can't read {}: {e}", path.display())),
    }
}

/// The names of the user's that can't be read (`[[addon.typed]]`, written by hand or by another build): a version for everyone
/// lets them go by itself, said once in the session log, gone from the file at its next save (the session's first save
/// keeps the file as it was, `bindings.toml.bak`). Tester and dev builds keep them, each with its line and its bin.
fn without_unreadable(mut bindings: Bindings, everyone: bool) -> Bindings {
    if !everyone {
        return bindings;
    }
    static SAID: std::sync::Mutex<std::collections::BTreeSet<String>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    for kept in std::mem::take(&mut bindings.addon_typed_kept).into_values() {
        for k in kept {
            let new = (SAID.lock())
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(k.why.clone());
            if new {
                crate::session_log::quiet(&format!(
                    "game: a name of the user's can't be read, dropped: {}",
                    k.why
                ));
            }
        }
    }
    bindings
}

/// A model whose LEDs never change (a DualSense) gets them on the canvas at once ("Placed already", DESIGN.md "LED
/// control", "Sony"): its layout filled in while it has none, written with the next save. Its LED setup is then done.
fn placed_already(mut bindings: Bindings) -> Bindings {
    place_fixed(&mut bindings);
    bindings
}

/// [`placed_already`] on bindings in memory: a pad bound mid-session gets its layout at once, not at the next start.
pub(crate) fn place_fixed(bindings: &mut Bindings) {
    for b in &mut bindings.devices {
        if b.no_leds {
            continue;
        }
        let f = &b.fingerprint;
        if let Some(layout) = sidestick_output::brand::fixed_layout(f.vid, f.pid) {
            if !b.led_layout.is_empty() {
                place_touch_keys(&mut b.led_layout, layout);
                continue;
            }
            for (led, at) in layout {
                b.led_layout.insert(
                    led,
                    sidestick_core::bindings::LedPlace {
                        name: None,
                        at: Some(at),
                    },
                );
            }
        }
    }
}

/// A Loupedeck set up while only its round buttons were LEDs gets its touch keys too. The round buttons go to their row under
/// them when nobody moved one; else they stay, the keys under everything. Any other device: nothing.
fn place_touch_keys(layout: &mut BTreeMap<LedId, LedPlace>, fixed: Vec<(LedId, (i32, i32))>) {
    let is = |led: &LedId, key| match led {
        LedId::Loupedeck(LoupedeckLed::Key(_)) => key,
        LedId::Loupedeck(LoupedeckLed::Round(_)) => !key,
        _ => false,
    };
    if !layout.keys().any(|l| is(l, false)) || layout.keys().any(|l| is(l, true)) {
        return;
    }
    let first = |led: &LedId| match led {
        LedId::Loupedeck(LoupedeckLed::Round(n)) => Some((i32::from(*n), 0)),
        _ => None,
    };
    let as_placed = (layout.iter()).all(|(led, place)| place.at == first(led));
    let low = layout.values().filter_map(|p| p.at).map(|at| at.1).max();
    let down = if as_placed {
        0
    } else {
        low.map_or(0, |y| y + 1)
    };
    for (led, (x, y)) in fixed {
        if is(&led, true) {
            let at = Some((x, y + down));
            layout.insert(led, LedPlace { name: None, at });
        } else if as_placed && let Some(place) = layout.get_mut(&led) {
            place.at = Some((x, y));
        }
    }
}

/// Each device without a color (an older file) gets the first free one in the bindings' order, the same at every read,
/// written with the next save (as [`placed_already`]).
fn colored(mut bindings: Bindings) -> Bindings {
    bindings.fill_colors();
    bindings
}

/// A bound device's color in the GUI (a gray for one not bound).
pub fn color(bindings: &Bindings, id: DeviceId) -> sidestick_core::led::Color {
    (bindings.devices.iter().find(|b| b.id == id))
        .and_then(|b| b.color)
        .unwrap_or(sidestick_core::led::Color::rgb(0x8a, 0x94, 0xa6))
}

/// Saved, a numbered backup the first time this session (the LED canvas's work lives here).
pub fn save(path: &Path, bindings: &Bindings) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    }
    crate::safe_write::save(path, write_bindings(bindings))
        .map_err(|e| format!("can't write {}: {e}", path.display()))
}

/// One device's fingerprint refreshed in the file as it is now (the engine, a device back at a new USB path): the
/// rest stays as the file says, whatever the GUI wrote since the engine read it.
pub fn refresh_fingerprint(
    path: &Path,
    id: DeviceId,
    fingerprint: Fingerprint,
) -> Result<(), String> {
    let mut bindings = load(path)?;
    if bindings.rebind(id, fingerprint) {
        save(path, &bindings)?;
    }
    Ok(())
}

/// The writer's thread: the refreshes to it, its failures back, its handle.
type Worker = (
    std::sync::mpsc::Sender<(DeviceId, Fingerprint)>,
    std::sync::mpsc::Receiver<String>,
    std::thread::JoinHandle<()>,
);

/// [`refresh_fingerprint`] on a thread of its own, for the engine (the read, the backup and the rename's retries take
/// up to ~200 ms on a reconnect, which would stall every device's input meanwhile). One thread, the refreshes in their
/// order, so two never read and write the file over each other. Started at the first refresh; it ends with the last
/// refresh written when the writer goes (a shutdown keeps it).
pub struct FingerprintWriter {
    path: PathBuf,
    worker: Option<Worker>,
    /// Refreshes written on the engine's thread (no thread to be had) that failed.
    failed_here: Vec<String>,
}

impl FingerprintWriter {
    pub fn new(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            worker: None,
            failed_here: Vec::new(),
        }
    }

    /// Hands a refresh over: never waits.
    pub fn refresh(&mut self, id: DeviceId, fingerprint: Fingerprint) {
        if self.worker.is_none() {
            let (to_worker, jobs) = std::sync::mpsc::channel::<(DeviceId, Fingerprint)>();
            let (to_engine, errors) = std::sync::mpsc::channel();
            let path = self.path.clone();
            let spawned = std::thread::Builder::new()
                .name("fingerprint writer".into())
                .spawn(move || {
                    for (id, fingerprint) in jobs {
                        if let Err(e) = refresh_fingerprint(&path, id, fingerprint) {
                            let _ = to_engine.send(e);
                        }
                    }
                });
            match spawned {
                Ok(handle) => self.worker = Some((to_worker, errors, handle)),
                // No thread to be had: written here, as before.
                Err(_) => {
                    if let Err(e) = refresh_fingerprint(&self.path, id, fingerprint) {
                        self.failed_here.push(e);
                    }
                    return;
                }
            }
        }
        if let Some((jobs, ..)) = &self.worker {
            let _ = jobs.send((id, fingerprint));
        }
    }

    /// The refreshes that failed since last asked (to tell the user): never waits.
    pub fn failed(&mut self) -> Vec<String> {
        let mut out = std::mem::take(&mut self.failed_here);
        if let Some((_, errors, _)) = &self.worker {
            out.extend(errors.try_iter());
        }
        out
    }
}

impl Drop for FingerprintWriter {
    fn drop(&mut self) {
        if let Some((jobs, _, handle)) = self.worker.take() {
            drop(jobs);
            let _ = handle.join();
        }
    }
}

/// What a connected device is, for the bindings.
#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Bound(DeviceId),
    /// Could be one of these bound devices, changed: the user confirms with `bind --id`.
    Maybe(Vec<DeviceId>),
    New,
}

/// The connected input devices, the bindings, and what each device is.
#[derive(Debug)]
pub struct Scan {
    pub devices: Vec<DeviceInfo>,
    pub status: Vec<Status>,
    pub bindings: Bindings,
    /// Bound devices whose controls changed since last time (D11), to tell the user.
    pub notices: Vec<String>,
    /// Those without a serial taken as the same on another USB port (D39), to tell the user.
    pub other_port: Vec<DeviceId>,
}

impl Scan {
    pub fn label(&self, id: DeviceId) -> &str {
        self.bindings.get(id).map_or("?", |b| b.label.as_str())
    }

    /// Bound devices that aren't connected now.
    pub fn offline(&self) -> Vec<DeviceId> {
        self.bindings
            .devices
            .iter()
            .map(|b| b.id)
            .filter(|id| {
                !self.status.iter().any(|s| match s {
                    Status::Bound(b) => b == id,
                    Status::Maybe(ids) => ids.contains(id),
                    Status::New => false,
                })
            })
            .collect()
    }
}

/// Reads the devices and the bindings file, and matches them. A device found for sure whose fingerprint
/// changed a little (another USB port, say) gets its fingerprint refreshed in the file.
pub fn scan(path: &Path) -> Result<Scan, String> {
    let mut backend = Devices::new().map_err(|e| e.to_string())?;
    let devices: Vec<DeviceInfo> = backend
        .devices()
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|d| !d.is_vjoy())
        .collect();
    match_listed(path, devices)
}

/// [`scan`] with the devices already listed (vJoy's left out): the fast part, the bindings file read and matched
/// (written when a fingerprint is refreshed). Home while Off lists on a thread of its own (DirectInput's listing takes
/// up to 4 s with a game polling the devices) and matches here, on the controller's thread, the one that writes the
/// bindings.
pub fn match_listed(path: &Path, devices: Vec<DeviceInfo>) -> Result<Scan, String> {
    let mut bindings = load(path)?;
    let fingerprints: Vec<_> = devices.iter().map(DeviceInfo::fingerprint).collect();
    let matches = match_devices(&bindings, &fingerprints);

    let mut status = vec![Status::New; devices.len()];
    let mut refreshed = false;
    let mut notices = Vec::new();
    let mut other_port = Vec::new();
    for (&id, m) in &matches {
        match m {
            Match::Bound(i) => {
                status[*i] = Status::Bound(id);
                let new = &fingerprints[*i];
                if let Some(old) = bindings.get(id).map(|b| b.fingerprint.clone())
                    && old != *new
                {
                    if let Some(notice) = controls_changed(&devices[*i].name, &old, new) {
                        notices.push(notice);
                    }
                    if old.on_another_port(new) {
                        other_port.push(id);
                    }
                    bindings.rebind(id, new.clone());
                    refreshed = true;
                }
            }
            Match::Ask(candidates) => {
                for &i in candidates {
                    match &mut status[i] {
                        Status::Maybe(ids) => ids.push(id),
                        s @ Status::New => *s = Status::Maybe(vec![id]),
                        Status::Bound(_) => {}
                    }
                }
            }
            Match::Offline => {}
        }
    }
    if refreshed {
        save(path, &bindings)?;
    }
    Ok(Scan {
        devices,
        status,
        bindings,
        notices,
        other_port,
    })
}

/// `bind`: gives devices (by their number in `list`) an internal ID, or points an existing ID at one.
pub fn bind(
    path: &Path,
    numbers: &[usize],
    all: bool,
    id: Option<Uuid>,
    label: Option<String>,
) -> Result<(), String> {
    let mut scan = scan(path)?;
    for notice in &scan.notices {
        println!("Changed since last time (still bound): {notice}");
    }
    let count = scan.devices.len();
    let numbers: Vec<usize> = if all {
        (1..=count)
            .filter(|&n| !matches!(scan.status[n - 1], Status::Bound(_)))
            .collect()
    } else {
        numbers.to_vec()
    };
    if let Some(&bad) = numbers.iter().find(|&&n| n == 0 || n > count) {
        return Err(format!(
            "there's no device {bad}: `sidestick list` numbers them 1 to {count}"
        ));
    }
    if numbers.len() > 1 && (id.is_some() || label.is_some()) {
        return Err("--id and --label work with one device at a time".into());
    }
    if numbers.is_empty() {
        println!("Every connected device is already bound.");
        return Ok(());
    }

    for &n in &numbers {
        let device = &scan.devices[n - 1];
        let fingerprint = device.fingerprint();
        match (id, &scan.status[n - 1]) {
            (Some(id), status) => {
                let id = DeviceId(id);
                // In doubt: the user confirms it, as "Which device is this?" does (its calibration kept, a way back).
                let bound = match status {
                    Status::Maybe(ids) if ids.contains(&id) => {
                        scan.bindings.confirm(id, fingerprint)
                    }
                    _ => scan.bindings.rebind(id, fingerprint),
                };
                if !bound {
                    return Err(format!("no bound device has the ID {id}"));
                }
                if let Some(l) = &label {
                    rename(&mut scan.bindings, id, l);
                }
                println!(
                    "{n}. {} is now \"{}\" ({id}). Its mappings follow it.",
                    device.name,
                    scan.label(id)
                );
            }
            (None, Status::Bound(id)) => {
                let id = *id;
                if let Some(l) = &label {
                    rename(&mut scan.bindings, id, l);
                    println!("{n}. {} is now labeled \"{l}\" ({id}).", device.name);
                } else {
                    println!(
                        "{n}. {} is already bound: \"{}\" ({id}).",
                        device.name,
                        scan.label(id)
                    );
                }
            }
            (None, status) => {
                if let Status::Maybe(ids) = status {
                    let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
                    println!(
                        "{n}. {} could be a device bound before ({}); binding it as a new one. \
                         To keep the old ID and its mappings instead: `sidestick bind {n} --id <ID>`.",
                        device.name,
                        ids.join(", ")
                    );
                }
                let label = label.clone().unwrap_or_else(|| device.name.clone());
                let id = scan.bindings.add(label.clone(), fingerprint);
                println!("{n}. {} bound: \"{label}\" ({id}).", device.name);
            }
        }
    }
    save(path, &scan.bindings)?;
    println!("Saved in {}", path.display());
    Ok(())
}

/// `unbind`: forgets a device ID. Profiles that use it will see that device as offline.
pub fn unbind(path: &Path, id: Uuid) -> Result<(), String> {
    let mut bindings = load(path)?;
    let id = DeviceId(id);
    let label = bindings.get(id).map(|b| b.label.clone());
    if !bindings.remove(id) {
        return Err(format!("no bound device has the ID {id}"));
    }
    save(path, &bindings)?;
    println!(
        "Forgot \"{}\" ({id}). Saved in {}",
        label.unwrap_or_default(),
        path.display()
    );
    Ok(())
}

fn rename(bindings: &mut Bindings, id: DeviceId, label: &str) {
    if let Some(b) = bindings.devices.iter_mut().find(|b| b.id == id) {
        b.label = label.to_string();
    }
}

/// "RIGHT VPC Stick WarBRD: 30 → 31 buttons", when a bound device's controls changed (D11).
pub fn controls_changed(name: &str, old: &Fingerprint, new: &Fingerprint) -> Option<String> {
    let mut changes = Vec::new();
    if old.axes != new.axes {
        let names = |axes: &[Axis]| -> String {
            let n: Vec<&str> = axes.iter().map(|&a| axis_name(a)).collect();
            format!("({})", n.join(" "))
        };
        changes.push(format!("axes {} → {}", names(&old.axes), names(&new.axes)));
    }
    if old.buttons != new.buttons {
        changes.push(format!("{} → {} buttons", old.buttons, new.buttons));
    }
    if old.hats != new.hats {
        changes.push(format!("{} → {} hats", old.hats, new.hats));
    }
    let lost = old.axes.iter().any(|a| !new.axes.contains(a))
        || new.buttons < old.buttons
        || new.hats < old.hats;
    let warning = if lost {
        ". Mappings to the inputs it lost will do nothing"
    } else {
        ""
    };
    (!changes.is_empty()).then(|| format!("{name}: {}{warning}", changes.join(", ")))
}

#[cfg(test)]
mod place_tests {
    use super::*;
    use sidestick_core::bindings::Fingerprint;

    /// A name of the user's that can't be read: gone by itself in a version for everyone, the others and the
    /// rest of the file as they were; kept with its line in a tester or dev build.
    #[test]
    fn a_name_that_cant_be_read_goes_by_itself_in_a_version_for_everyone() {
        let text = concat!(
            "format = 1\n\n[[addon]]\nsignature = \"msfs\"\ncolor = \"#010203\"\n",
            "\n[[addon.typed]]\nname = \"L:GOOD\"\n",
            "\n[[addon.typed]]\nname = 5\n",
            "\n[[addon.typed]]\nname = \"L:GOOD TOO\"\n",
        );
        let read = parse_bindings(text).unwrap();
        assert_eq!(read.addon_typed_kept["msfs"].len(), 1);
        assert_eq!(without_unreadable(read.clone(), false), read);
        let everyone = without_unreadable(read.clone(), true);
        assert!(everyone.addon_typed_kept.is_empty());
        assert_eq!(everyone.addon_typed, read.addon_typed);
        assert_eq!(everyone.addon_typed["msfs"].len(), 2);
        // Saved: only that table is gone, and nothing is skipped any more.
        assert!(write_bindings(&read).contains("name = 5"));
        let written = write_bindings(&everyone);
        assert!(!written.contains("name = 5"), "{written}");
        let saved = parse_bindings(&written).unwrap();
        assert!(saved.skipped.is_empty() && saved.addon_typed == read.addon_typed);
        assert_eq!(saved.addons, read.addons);
    }

    fn pad(pid: u16) -> Fingerprint {
        Fingerprint {
            vid: 0x054C,
            pid,
            name: "DualSense Wireless Controller".into(),
            serial: None,
            interface: None,
            path: None,
            axes: Vec::new(),
            buttons: 14,
            hats: 1,
        }
    }

    /// A Loupedeck set up before its touch keys were LEDs: they join, over its round buttons, names kept; under them all when the
    /// user moved one. Once.
    #[test]
    fn a_loupedeck_already_set_up_gets_its_touch_keys() {
        let led = |s: &str| s.parse::<LedId>().unwrap();
        let place = |layout: &mut BTreeMap<LedId, LedPlace>| {
            let fixed = sidestick_output::brand::fixed_layout(0x2EC2, 0x0004).unwrap();
            place_touch_keys(layout, fixed);
        };
        let old = || -> BTreeMap<LedId, LedPlace> {
            (0..8)
                .map(|n| {
                    let place = LedPlace {
                        name: (n == 2).then(|| "Gear".into()),
                        at: Some((n, 0)),
                    };
                    (led(&format!("round:{n}")), place)
                })
                .collect()
        };
        let mut plain = old();
        place(&mut plain);
        assert_eq!(plain.len(), 20);
        assert_eq!(plain[&led("round:2")].at, Some((2, 3)));
        assert_eq!(plain[&led("round:2")].name.as_deref(), Some("Gear"));
        assert_eq!(plain[&led("key:9")].at, Some((2, 0)));
        let once = plain.clone();
        place(&mut plain);
        assert_eq!(plain, once);

        let mut moved = old();
        moved.get_mut(&led("round:7")).unwrap().at = Some((3, 4));
        place(&mut moved);
        assert_eq!(moved[&led("round:0")].at, Some((0, 0)), "where they were");
        assert_eq!(moved[&led("key:9")].at, Some((2, 5)));
        let mut spots: Vec<_> = moved.values().map(|p| p.at).collect();
        spots.sort_unstable();
        spots.dedup();
        assert_eq!(spots.len(), 20, "one LED per spot");
    }

    /// A DualSense added mid-session gets its LEDs placed at once; one already set up, or said to have none, is left
    /// alone.
    #[test]
    fn a_pad_bound_now_gets_its_layout_now() {
        let mut bindings = Bindings::default();
        let fresh = bindings.add("Pad".into(), pad(0x0CE6));
        let moved = bindings.add("Pad 2".into(), pad(0x0CE6));
        let none = bindings.add("Pad 3".into(), pad(0x0CE6));
        let other = bindings.add("DualShock".into(), pad(0x09CC));
        let mine = sidestick_core::bindings::LedPlace {
            name: Some("Mine".into()),
            at: Some((9, 9)),
        };
        let lightbar = sidestick_core::led::LedId::Sony(sidestick_core::led::SonyLed::Lightbar);
        let get = |b: &Bindings, id| b.devices.iter().find(|d| d.id == id).unwrap().clone();
        for d in &mut bindings.devices {
            if d.id == moved {
                d.led_layout.insert(lightbar, mine.clone());
            } else if d.id == none {
                d.no_leds = true;
            }
        }
        place_fixed(&mut bindings);
        assert_eq!(
            get(&bindings, fresh).led_layout.len(),
            6,
            "the lightbar and five player LEDs"
        );
        assert_eq!(
            get(&bindings, moved).led_layout.len(),
            1,
            "its own layout kept"
        );
        assert!(get(&bindings, none).led_layout.is_empty());
        assert!(
            get(&bindings, other).led_layout.is_empty(),
            "a DualShock 4: not yet"
        );
    }
}
