//! This PC's device bindings file: which physical device each internal device ID means.

use std::collections::BTreeMap;

use serde::Deserialize;
use uuid::Uuid;

use super::{ConfigError, FORMAT_VERSION, FileAxis, axis_name, check_version, float, string};
use crate::bindings::{Binding, Bindings, Fingerprint, LedPlace, Unit};
use crate::calibration::{AxisCalibration, AxisKind, AxisSetupState, DeviceCalibration};
use crate::game::typed::KeptTyped;
use crate::input::{Axis, DeviceId};
use crate::led::{Color, LedId};
use crate::profile::{ItemId, LedGroup};
use crate::which_device::Pick;

/// Reads a bindings file (format version [`FORMAT_VERSION`]), reporting every problem at once.
pub fn parse_bindings(text: &str) -> Result<Bindings, ConfigError> {
    check_version(text)?;
    let file: FileBindings = toml::from_str(text).map_err(ConfigError::Syntax)?;
    let mut problems = Vec::new();
    let mut bindings = Bindings::default();
    for (n, d) in (1..).zip(file.device) {
        let Ok(uuid) = Uuid::parse_str(&d.id) else {
            problems.push(format!("device {n}: `{}` isn't a valid device ID", d.id));
            continue;
        };
        let id = DeviceId(uuid);
        if bindings.get(id).is_some() {
            problems.push(format!("device {n}: ID {id} is used twice"));
            continue;
        }
        let mut leds = BTreeMap::new();
        for (led, color) in &d.leds {
            match (LedId::parse_whole(led), color.parse::<Color>()) {
                (Ok(led), Ok(color)) => {
                    leds.insert(led, color);
                }
                (Err(e), _) | (_, Err(e)) => problems.push(format!("device {n}, LEDs: {e}")),
            }
        }
        // The LED canvas's layout (point 3): `[[device.led]]`, `led`, `name`, `at = [column, row]`.
        let mut led_layout = BTreeMap::new();
        for p in &d.led_layout {
            match LedId::parse_whole(&p.led) {
                Ok(led) => {
                    let place = LedPlace {
                        name: p.name.clone().filter(|n| !n.trim().is_empty()),
                        at: p.at.map(|[c, r]| (c, r)),
                    };
                    if led_layout.insert(led, place).is_some() {
                        problems.push(format!("device {n}, LED {led}: placed twice"));
                    }
                }
                Err(e) => problems.push(format!("device {n}, LED layout: {e}")),
            }
        }
        // Its LED groups (point 5): `[[device.led_group]]`, `id = "g1"`, `name`, `leds`; an LED in one at most.
        let mut led_groups: Vec<LedGroup> = Vec::new();
        let mut group_colors = BTreeMap::new();
        for g in &d.led_groups {
            let at = format!("device {n}, LED group \"{}\"", g.name);
            // The profiles' own rule: a group copied into a profile ("Use this profile's own groups") reads there too.
            let gid = match super::profile::parse_group_id(&g.id) {
                Ok(id) => id.0,
                Err(e) => {
                    problems.push(format!("{at}: {e}"));
                    continue;
                }
            };
            if g.name.trim().is_empty()
                || led_groups
                    .iter()
                    .any(|o| crate::same_name(o.name.trim(), g.name.trim()))
            {
                problems.push(format!("{at}: needs a name of its own"));
            }
            if led_groups.iter().any(|o| o.id.0 == gid) {
                problems.push(format!("{at}: its ID is used twice"));
            }
            let mut members = Vec::new();
            for l in &g.leds {
                match LedId::parse_whole(l) {
                    Ok(led)
                        if led_groups.iter().any(|o| o.leds.contains(&led))
                            || members.contains(&led) =>
                    {
                        problems.push(format!("{at}: {led} is in a group already"));
                    }
                    Ok(led) => members.push(led),
                    Err(e) => problems.push(format!("{at}: {e}")),
                }
            }
            // Its color in the device's own colors (point 6): its LEDs' baseline, under their own.
            if let Some(c) = &g.color {
                match c.parse::<Color>() {
                    Ok(c) => {
                        group_colors.insert(ItemId(gid), c);
                    }
                    Err(e) => problems.push(format!("{at}: {e}")),
                }
            }
            led_groups.push(LedGroup {
                id: ItemId(gid),
                name: g.name.clone(),
                device: id,
                leds: members,
                origin: None,
                mounted: false,
            });
        }
        // Its axes' calibration (point 9, step 4): `[device.axis.x]`, `kind`, `ends`, `band`, `filter`, or
        // `skipped = true`. A device with a serial has it under its `[[unit]]` instead (H4; below), read here too
        // from a file written before.
        let calibration = calibration(&d.axis, &format!("device {n}"), &mut problems);
        // Its color in the GUI: absent in a file from before, given on the next write.
        let color = match d.color.as_deref().map(str::parse::<Color>) {
            Some(Ok(c)) => Some(c),
            Some(Err(e)) => {
                problems.push(format!("device {n}: color: {e}"));
                None
            }
            None => None,
        };
        let next_group = (led_groups.iter().map(|g| g.id.0 + 1))
            .chain(d.next_group)
            .max()
            .unwrap_or(1);
        bindings.devices.push(Binding {
            id,
            label: d.label,
            fingerprint: Fingerprint {
                vid: d.vid,
                pid: d.pid,
                name: d.name,
                serial: d.serial,
                interface: d.interface,
                path: d.path,
                axes: d.axes.into_iter().map(Axis::from).collect(),
                buttons: d.buttons,
                hats: d.hats,
            },
            leds,
            led_layout,
            led_groups,
            group_colors,
            next_group,
            no_leds: d.no_leds,
            calibration,
            not_used: d.not_used,
            buzz: d.buzz,
            color,
            pick: match (d.was, d.picked_new) {
                (Some(was), _) => Some(Pick::Known(Box::new(was.into()))),
                (None, true) => Some(Pick::New),
                (None, false) => None,
            },
        });
    }
    // The units' calibrations (H4): `[[unit]]`, `vid`, `serial`, `[unit.axis.x]`. A place's own unit's goes on the
    // place (over a `[device.axis]` left from before); the others are kept for when they're plugged in again.
    // Every key read counts for "listed twice", the places' too: a second `[[unit]]` would overwrite a place's own (H4).
    let mut read = std::collections::BTreeSet::new();
    for (n, u) in (1..).zip(file.unit) {
        let at = format!("unit {n} ({})", u.serial);
        let key = Unit {
            vid: u.vid,
            serial: u.serial,
        };
        let c = calibration(&u.axis, &at, &mut problems);
        if !read.insert(key.clone()) {
            problems.push(format!("{at}: listed twice"));
            continue;
        }
        let place = (bindings.devices.iter())
            .find(|b| bindings.unit_of(b).as_ref() == Some(&key))
            .map(|b| b.id);
        match place.and_then(|id| bindings.devices.iter_mut().find(|b| b.id == id)) {
            Some(b) => b.calibration = c,
            None => {
                bindings.units.insert(key, c);
            }
        }
    }
    for (n, a) in (1..).zip(file.addon) {
        let controls = read_controls(&a, &mut bindings.skipped);
        if !controls.is_empty() {
            bindings
                .addon_controls
                .insert(a.signature.clone(), controls);
        }
        if let Some(label) = a.label.filter(|l| !l.trim().is_empty()) {
            bindings.addon_labels.insert(a.signature.clone(), label);
        }
        // An unknown word (a newer build's) is forgotten: only a hint for the next profile load.
        if let Some(last) = a
            .last
            .as_deref()
            .and_then(crate::game::addon::LastTry::from_word)
        {
            bindings.addon_last.insert(a.signature.clone(), last);
        }
        if let Some(needs) = a.needs.filter(|n| !n.trim().is_empty()) {
            bindings.addon_needs.insert(a.signature.clone(), needs);
        }
        let at = format!("add-on {}", a.signature);
        let (typed, kept) = read_list(
            &a.typed,
            &format!("{at}, name"),
            &mut bindings.skipped,
            |t: super::typed::FileTyped, at| t.read(at),
            |a, b| a.name == b.name,
            |t| &t.name,
        );
        let (values, values_kept) = read_list(
            &a.value,
            &format!("{at}, value"),
            &mut bindings.skipped,
            |v: super::own::FileOwn, at| v.read(at),
            |a, b| a.name.eq_ignore_ascii_case(&b.name),
            |v| &v.name,
        );
        if !values.is_empty() {
            bindings.addon_values.insert(a.signature.clone(), values);
        }
        if !values_kept.is_empty() {
            (bindings.addon_values_kept).insert(a.signature.clone(), values_kept);
        }
        if !typed.is_empty() {
            bindings.addon_typed.insert(a.signature.clone(), typed);
        }
        if !kept.is_empty() {
            bindings.addon_typed_kept.insert(a.signature.clone(), kept);
        }
        match a.color.parse::<Color>() {
            Ok(c) => {
                bindings.addons.insert(a.signature, c);
            }
            Err(e) => problems.push(format!("add-on {n} ({}): color: {e}", a.signature)),
        }
    }
    if problems.is_empty() {
        Ok(bindings)
    } else {
        Err(ConfigError::Invalid(problems))
    }
}

/// The user's tables of one kind (`[[addon.typed]]`, `[[addon.value]]`), and those that couldn't be read. A bad one is
/// skipped and said, the rest of the file kept: typed by hand, or a later build's looser limits. Each table read on its
/// own, so a wrong shape (`name = 5`) costs that table only; kept as it was (never dropped by us, the
/// user removes it).
fn read_list<F: serde::de::DeserializeOwned, T>(
    tables: &[toml::Value],
    what: &str,
    skipped: &mut Vec<String>,
    read: impl Fn(F, &str) -> Result<T, String>,
    same: impl Fn(&T, &T) -> bool,
    name: impl Fn(&T) -> &str,
) -> (Vec<T>, Vec<KeptTyped>) {
    let mut fine: Vec<T> = Vec::new();
    let mut kept: Vec<KeptTyped> = Vec::new();
    for v in tables {
        // Its place as written back (a kept one where it was): the reason reads the same after a save. By the add-on's
        // signature, not its place among the add-ons (the file's order isn't kept).
        let place = fine.len() + kept.len();
        let at = format!("{what} {}", place + 1);
        let one = (v.clone().try_into::<F>())
            .map_err(|e| format!("{at}: {}", e.message().trim()))
            .and_then(|t| read(t, &at));
        let why = match one {
            Ok(t) if fine.iter().any(|x| same(x, &t)) => {
                format!("{at}: \"{}\" twice", name(&t))
            }
            Ok(t) => {
                fine.push(t);
                continue;
            }
            Err(e) => e,
        };
        skipped.push(why.clone());
        // Not a table at all (`typed = [1]`): nothing to write back under its header; said, then gone.
        if let Some(text) = super::typed::kept_text(v) {
            kept.push(KeptTyped {
                at: place,
                text,
                why,
            });
        }
    }
    (fine, kept)
}

/// [`read_list`]'s tables written, the ones that couldn't be read back in their places, as they were.
fn write_list<T>(
    out: &mut String,
    table: &str,
    fine: Option<&Vec<T>>,
    kept: Option<&Vec<KeptTyped>>,
    write: impl Fn(&mut String, &T),
) {
    let mut fine = fine.into_iter().flatten();
    let mut kept = kept.into_iter().flatten().peekable();
    let put_back = |out: &mut String, k: &KeptTyped| {
        *out += &format!("\n[[{table}]]\n{}", k.text);
    };
    for place in 0.. {
        if let Some(k) = kept.next_if(|k| k.at <= place) {
            put_back(out, k);
        } else if let Some(t) = fine.next() {
            write(out, t);
        } else {
            // Those read all out: the kept ones left (past the end, once some were removed), in order.
            kept.for_each(|k| put_back(out, k));
            break;
        }
    }
}

/// A fingerprint's keys, a device's own or what it was before a pick (`[device.was]`).
fn write_fingerprint(out: &mut String, f: &Fingerprint) {
    *out += &format!(
        "vid = 0x{:04X}\npid = 0x{:04X}\nname = {}\n",
        f.vid,
        f.pid,
        string(&f.name)
    );
    if let Some(serial) = &f.serial {
        *out += &format!("serial = {}\n", string(serial));
    }
    if let Some(interface) = f.interface {
        *out += &format!("interface = {interface}\n");
    }
    if let Some(path) = &f.path {
        *out += &format!("path = {}\n", string(path));
    }
    let axes: Vec<String> = (f.axes.iter())
        .map(|&a| format!("\"{}\"", axis_name(a)))
        .collect();
    *out += &format!(
        "axes = [{}]\nbuttons = {}\nhats = {}\n",
        axes.join(", "),
        f.buttons,
        f.hats
    );
}

/// The bindings as a file.
pub fn write_bindings(bindings: &Bindings) -> String {
    let mut out = format!(
        "# Device bindings for this PC: which physical device each device ID in the profiles means.\n\
         # Written by SideStick. Safe to edit, but `sidestick bind` is easier.\n\
         format = {FORMAT_VERSION}\n"
    );
    for b in &bindings.devices {
        out += &format!(
            "\n[[device]]\nid = \"{}\"\nlabel = {}\n",
            b.id,
            string(&b.label)
        );
        write_fingerprint(&mut out, &b.fingerprint);
        // A plain key: before the device's tables.
        if b.next_group > 1 {
            out += &format!("next_group = {}\n", b.next_group);
        }
        if b.no_leds {
            out += "no_leds = true\n";
        }
        if b.not_used {
            out += "not_used = true\n";
        }
        if b.buzz {
            out += "buzz = true\n";
        }
        if let Some(c) = b.color {
            out += &format!("color = {}\n", string(&c.to_string()));
        }
        match &b.pick {
            Some(Pick::New) => out += "picked_new = true\n",
            Some(Pick::Known(was)) => {
                out += "[device.was]\n";
                write_fingerprint(&mut out, was);
            }
            None => {}
        }
        // Its axes' calibration (the device's setup): one table per axis; under its `[[unit]]` when it has a serial
        // (H4: the unit's, below).
        if bindings.unit_of(b).is_none() {
            write_calibration(&mut out, "device", &b.calibration);
        }
        // The LED baseline: `sidestick led baseline` sets it.
        if !b.leds.is_empty() {
            out += "[device.leds]\n";
            for (led, color) in &b.leds {
                out += &format!("\"{led}\" = \"{color}\"\n");
            }
        }
        // The LED canvas's layout (`sidestick gui`, the LED canvas).
        for (led, p) in &b.led_layout {
            out += &format!("[[device.led]]\nled = \"{led}\"\n");
            if let Some(name) = &p.name {
                out += &format!("name = {}\n", string(name));
            }
            if let Some((c, r)) = p.at {
                out += &format!("at = [{c}, {r}]\n");
            }
        }
        for g in &b.led_groups {
            let leds: Vec<String> = g.leds.iter().map(|l| format!("\"{l}\"")).collect();
            out += &format!(
                "[[device.led_group]]\nid = \"g{}\"\nname = {}\nleds = [{}]\n",
                g.id.0,
                string(&g.name),
                leds.join(", ")
            );
            if let Some(c) = b.group_colors.get(&g.id) {
                out += &format!("color = \"{c}\"\n");
            }
        }
    }
    // The units' calibrations (H4), the places' own units first: kept for good, a few lines each.
    // A place's unit wins over one parked under the same key, even with nothing calibrated: each key written once (else
    // the parked one, read back, becomes the place's).
    let placed: Vec<(Unit, &DeviceCalibration)> = (bindings.devices.iter())
        .filter_map(|b| bindings.unit_of(b).map(|u| (u, &b.calibration)))
        .collect();
    let taken: std::collections::BTreeSet<&Unit> = placed.iter().map(|(u, _)| u).collect();
    let parked = (bindings.units.iter())
        .filter(|(u, _)| !taken.contains(u))
        .map(|(u, c)| (u.clone(), c));
    let units: Vec<(Unit, &DeviceCalibration)> = (placed.iter().cloned())
        .chain(parked)
        .filter(|(_, c)| !c.is_empty())
        .collect();
    for (u, c) in units {
        out += &format!(
            "\n[[unit]]\nvid = 0x{:04X}\nserial = {}\n",
            u.vid,
            string(&u.serial)
        );
        write_calibration(&mut out, "unit", c);
    }
    // Only when there's one: an older build refuses a table it doesn't know.
    for (signature, c) in &bindings.addons {
        out += &format!(
            "\n[[addon]]\nsignature = {}\ncolor = {}\n",
            string(signature),
            string(&c.to_string())
        );
        if let Some(label) = bindings.addon_labels.get(signature) {
            out += &format!("label = {}\n", string(label));
        }
        if let Some(needs) = bindings.addon_needs.get(signature) {
            out += &format!("needs = {}\n", string(needs));
        }
        if let Some(last) = bindings.addon_last.get(signature) {
            out += &format!("last = {}\n", string(last.word()));
        }
        if let Some(c) = bindings.addon_controls.get(signature) {
            write_controls(&mut out, c);
        }
        write_list(
            &mut out,
            "addon.typed",
            bindings.addon_typed.get(signature),
            bindings.addon_typed_kept.get(signature),
            |out, t| super::typed::write(out, "addon.typed", None, t),
        );
        write_list(
            &mut out,
            "addon.value",
            bindings.addon_values.get(signature),
            bindings.addon_values_kept.get(signature),
            |out, v| super::own::write(out, "addon.value", None, v),
        );
    }
    out
}

/// An add-on's controls catalogue on this PC (never in a profile):
///
/// ```toml
/// removed = ["GEAR_UP"]          # the add-on's own, removed
///
/// [addon.placed]                 # each control's category
/// GEAR_TOGGLE = "gear"
///
/// [[addon.category]]
/// key = "gear"
/// label = "Undercarriage"        # renamed (one of the user's own: its name); neither: it stays, even empty
///
/// [[addon.category]]
/// key = "lights"
/// binned = true
/// ```
fn write_controls(out: &mut String, c: &crate::game::controls::Controls) {
    if !c.removed.is_empty() {
        let removed: Vec<String> = c.removed.iter().map(|r| string(r)).collect();
        *out += &format!("removed = [{}]\n", removed.join(", "));
    }
    if !c.placed.is_empty() {
        *out += "\n[addon.placed]\n";
        for (id, category) in &c.placed {
            *out += &format!("{} = {}\n", string(id), string(category));
        }
    }
    for (key, category) in &c.categories {
        *out += &format!("\n[[addon.category]]\nkey = {}\n", string(key));
        if let Some(label) = &category.label {
            *out += &format!("label = {}\n", string(label));
        }
        if category.binned {
            *out += "binned = true\n";
        }
    }
}

/// What [`write_controls`] wrote. A part of another shape (a hand edit, a later build's) is passed over and said, the rest
/// of the file kept.
fn read_controls(a: &FileAddon, skipped: &mut Vec<String>) -> crate::game::controls::Controls {
    use crate::game::controls::{Controls, UserCategory};
    #[derive(Deserialize)]
    struct Category {
        key: String,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        binned: bool,
    }
    fn part<T: serde::de::DeserializeOwned + Default>(
        v: &Option<toml::Value>,
        what: &str,
        signature: &str,
        skipped: &mut Vec<String>,
    ) -> T {
        let Some(v) = v else {
            return T::default();
        };
        v.clone().try_into().unwrap_or_else(|e: toml::de::Error| {
            skipped.push(format!(
                "add-on {signature}, {what}: {}",
                e.message().trim()
            ));
            T::default()
        })
    }
    let categories: Vec<Category> = part(&a.category, "category", &a.signature, skipped);
    Controls {
        removed: part(&a.removed, "removed", &a.signature, skipped),
        placed: part(&a.placed, "placed", &a.signature, skipped),
        categories: (categories.into_iter())
            .map(|c| {
                let category = UserCategory {
                    label: c.label.filter(|l| !l.trim().is_empty()),
                    binned: c.binned,
                };
                (c.key, category)
            })
            .collect(),
    }
}

/// One table per axis, `[<table>.axis.x]`.
fn write_calibration(out: &mut String, table: &str, calibration: &DeviceCalibration) {
    for (&axis, state) in calibration {
        *out += &format!("[{table}.axis.{}]\n", axis_name(axis));
        match state {
            AxisSetupState::Skipped => *out += "skipped = true\n",
            AxisSetupState::Ignored => *out += "ignored = true\n",
            AxisSetupState::Calibrated(c) => {
                let (lo, hi) = c.ends();
                let (a, z) = c.band();
                *out += &format!(
                    "kind = \"{}\"\nends = [{}, {}]\n",
                    kind_name(c.kind()),
                    raw(lo),
                    raw(hi)
                );
                if c.has_zone() {
                    *out += &format!("band = [{}, {}]\n", raw(a), raw(z));
                }
                if c.filter() > 0.0 {
                    *out += &format!("filter = {}\n", raw(c.filter()));
                }
            }
        }
    }
}

/// The axes' calibration of a `[device.axis]` or `[unit.axis]`, its problems added under `at`.
fn calibration(
    axes: &BTreeMap<FileAxis, FileAxisCalibration>,
    at: &str,
    problems: &mut Vec<String>,
) -> DeviceCalibration {
    let mut calibration = DeviceCalibration::new();
    for (axis, c) in axes {
        let axis = Axis::from(*axis);
        match c.to_state() {
            Ok(state) => {
                calibration.insert(axis, state);
            }
            Err(e) => problems.push(format!("{at}, axis {}: {e}", axis_name(axis))),
        }
    }
    calibration
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileBindings {
    #[allow(dead_code)] // read by the version check
    format: u32,
    #[serde(default)]
    device: Vec<FileDevice>,
    /// The units' calibrations (H4).
    #[serde(default)]
    unit: Vec<FileUnit>,
    /// The add-ons' colors.
    #[serde(default)]
    addon: Vec<FileAddon>,
}

/// `[[addon]]`: a game telemetry add-on's look, by its signature. **Tolerant of fields it doesn't know**: all this PC's
/// hints (a color, a pick, a last try), so a newer build's additions don't make an older one refuse the whole file; an
/// older build that saves drops them (the pick asked again). The rest of the file stays strict: a silent drop there would
/// lose links or calibration.
#[derive(Deserialize)]
struct FileAddon {
    signature: String,
    color: String,
    /// The user's name for it (Rename…); none: its own.
    #[serde(default)]
    label: Option<String>,
    /// The file it needs, as the user pointed at it ("Find it…"): an absolute path.
    #[serde(default)]
    needs: Option<String>,
    /// Its last real try of that file: `found`, `cant-find` or `cant-load`.
    #[serde(default)]
    last: Option<String>,
    /// The names of the user's it reads on this PC ("Type a name"): `[[addon.typed]]`, each read on its own.
    #[serde(default)]
    typed: Vec<toml::Value>,
    /// The user's own values ([`crate::game::own`]): `[[addon.value]]`, each read on its own.
    #[serde(default)]
    value: Vec<toml::Value>,
    /// Its controls catalogue ([`crate::game::controls`]), each part read on its own: a wrong shape costs that part only.
    #[serde(default)]
    removed: Option<toml::Value>,
    #[serde(default)]
    placed: Option<toml::Value>,
    #[serde(default)]
    category: Option<toml::Value>,
}

/// `[[unit]]`: one physical unit's calibration, by its vendor ID and serial (H4).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileUnit {
    vid: u16,
    serial: String,
    #[serde(default)]
    axis: BTreeMap<FileAxis, FileAxisCalibration>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileDevice {
    id: String,
    label: String,
    vid: u16,
    pid: u16,
    name: String,
    serial: Option<String>,
    interface: Option<u8>,
    path: Option<String>,
    #[serde(default)]
    axes: Vec<FileAxis>,
    #[serde(default)]
    buttons: u16,
    #[serde(default)]
    hats: u8,
    /// The LED baseline: `"onboard:1" = "green"`.
    #[serde(default)]
    leds: BTreeMap<String, String>,
    #[serde(default, rename = "led")]
    led_layout: Vec<FileLedPlace>,
    #[serde(default, rename = "led_group")]
    led_groups: Vec<FileLedGroup>,
    /// The next group ID to give (past every group's when left out).
    next_group: Option<u32>,
    /// "This device has no LEDs" (point 14).
    #[serde(default)]
    no_leds: bool,
    /// "Ignore this device" (H14).
    #[serde(default)]
    not_used: bool,
    /// "Buzz on each key", a touch panel's.
    #[serde(default)]
    buzz: bool,
    /// Its color in the GUI: `#RRGGBB` (or a color's name).
    color: Option<String>,
    /// "A new device" in "Which device is this?" ([`Pick::New`]).
    #[serde(default)]
    picked_new: bool,
    /// What it was before it was picked there ([`Pick::Known`]).
    was: Option<FileFingerprint>,
    /// Its axes' calibration (DESIGN.md "The doctor" point 9, step 4).
    #[serde(default)]
    axis: BTreeMap<FileAxis, FileAxisCalibration>,
}

/// `[device.was]`: a fingerprint of its own, the device's fields under the same names.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileFingerprint {
    vid: u16,
    pid: u16,
    name: String,
    serial: Option<String>,
    interface: Option<u8>,
    path: Option<String>,
    #[serde(default)]
    axes: Vec<FileAxis>,
    #[serde(default)]
    buttons: u16,
    #[serde(default)]
    hats: u8,
}

impl From<FileFingerprint> for Fingerprint {
    fn from(f: FileFingerprint) -> Self {
        Self {
            vid: f.vid,
            pid: f.pid,
            name: f.name,
            serial: f.serial,
            interface: f.interface,
            path: f.path,
            axes: f.axes.into_iter().map(Axis::from).collect(),
            buttons: f.buttons,
            hats: f.hats,
        }
    }
}

/// `[device.axis.x]`: one axis's calibration, on the device's raw scale (-1 … 1).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileAxisCalibration {
    #[serde(default)]
    skipped: bool,
    #[serde(default)]
    ignored: bool,
    kind: Option<String>,
    ends: Option<[f64; 2]>,
    band: Option<[f64; 2]>,
    #[serde(default)]
    filter: f64,
}

impl FileAxisCalibration {
    fn to_state(&self) -> Result<AxisSetupState, String> {
        if self.ignored {
            return Ok(AxisSetupState::Ignored);
        }
        if self.skipped {
            return Ok(AxisSetupState::Skipped);
        }
        let kind = match self.kind.as_deref() {
            Some("centered") => AxisKind::Centered,
            Some("springs_low") => AxisKind::SpringsToEnd { high: false },
            Some("springs_high") => AxisKind::SpringsToEnd { high: true },
            Some("free") => AxisKind::Free,
            Some(k) => {
                return Err(format!(
                    "kind \"{k}\" isn't centered, springs_low, springs_high or free"
                ));
            }
            None => return Err("needs a kind, or skipped = true, or ignored = true".into()),
        };
        let [lo, hi] = self.ends.ok_or("needs its ends")?;
        let band = match (kind, self.band) {
            (_, Some([a, z])) => (a, z),
            // A free axis without a detent has none (a detent is a free axis's zone).
            (AxisKind::Free, None) => (lo, lo),
            (_, None) => return Err("needs its rest band".into()),
        };
        AxisCalibration::new(kind, (lo, hi), band, self.filter)
            .map(AxisSetupState::Calibrated)
            .map_err(|e| e.to_string())
    }
}

fn kind_name(kind: AxisKind) -> &'static str {
    match kind {
        AxisKind::Centered => "centered",
        AxisKind::SpringsToEnd { high: false } => "springs_low",
        AxisKind::SpringsToEnd { high: true } => "springs_high",
        AxisKind::Free => "free",
    }
}

/// A raw value as written: to 0.0001 (0.005 % of the travel), so the file stays readable.
fn raw(x: f64) -> String {
    float((x * 10_000.0).round() / 10_000.0)
}

/// `[[device.led_group]]`: one of the device's LED groups.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileLedGroup {
    id: String,
    name: String,
    #[serde(default)]
    leds: Vec<String>,
    /// Its color in the device's own colors (the device's baseline, under its LEDs' own).
    color: Option<String>,
}

/// `[[device.led]]`: an LED on the canvas (DESIGN.md "The LED canvas", point 3).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileLedPlace {
    led: String,
    name: Option<String>,
    at: Option<[i32; 2]>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_bindings() -> Bindings {
        let mut b = Bindings::default();
        b.add(
            "Right stick".into(),
            Fingerprint {
                vid: 0x3344,
                pid: 0x40D7,
                name: "RIGHT VPC Stick WarBRD".into(),
                serial: Some("01234500".into()),
                interface: Some(0),
                path: Some(r"\?\hid#vid_3344&pid_40d7&mi_00#9&1b2c3d4&0&0000#{4d1e55b2}".into()),
                axes: vec![Axis::X, Axis::Y, Axis::Rx, Axis::Ry, Axis::Slider0],
                buttons: 30,
                hats: 0,
            },
        );
        b.add(
            "Rudder".into(),
            Fingerprint {
                vid: 0x3344,
                pid: 0x01F9,
                name: "VPC ACE-Torq Rudder".into(),
                serial: None,
                interface: None,
                path: None,
                axes: vec![Axis::Z],
                buttons: 0,
                hats: 0,
            },
        );
        b
    }

    /// A device's GUI color: written, read back, absent in a file from before until filled.
    /// Against the parser's real message, so another version of it that words it differently is seen.
    #[test]
    fn a_toml_mistake_is_its_line_and_why() {
        let e = parse_bindings("format = 1\noops\n")
            .unwrap_err()
            .to_string();
        let (line, why) = crate::config::toml_mistake(&e).unwrap();
        assert_eq!(line, "2");
        assert!(why.contains("expected `=`"), "{why}");
        assert_eq!(crate::config::toml_mistake("can't read it: locked"), None);
    }

    #[test]
    fn a_device_keeps_its_color() {
        let mut b = sample_bindings();
        let first = crate::profile::MODE_PALETTE[0];
        assert_eq!(b.devices[0].color, Some(first), "given when bound");
        b.devices[1].color = Some(crate::profile::MODE_PALETTE[9]);
        let text = write_bindings(&b);
        assert!(text.contains(&format!("color = \"{first}\"\n")), "{text}");
        assert_eq!(
            parse_bindings(&text).unwrap(),
            b,
            "the whole file round-trips"
        );
        // A file from before: no color, until the one fill (the app writes it then).
        let old = text.replace(&format!("color = \"{first}\"\n"), "");
        let mut read = parse_bindings(&old).unwrap();
        assert_eq!(read.devices[0].color, None);
        assert!(read.fill_colors());
        assert_eq!(read, b);
        assert!(!read.fill_colors(), "nothing left to fill");
        assert!(parse_bindings(&text.replace(&first.to_string(), "nope")).is_err());
    }

    /// An add-on's color by its signature: a free one, not a device's; kept; no `[[addon]]` table
    /// without one (an older build refuses a table it doesn't know).
    #[test]
    fn an_add_on_keeps_its_color_by_signature() {
        let mut b = sample_bindings();
        assert!(!write_bindings(&b).contains("[[addon]]"));
        let (c, new) = b.addon_color("fake");
        assert!(new);
        assert!(b.devices.iter().all(|d| d.color != Some(c)), "a free color");
        assert_eq!(b.addon_color("fake"), (c, false), "kept");
        // Its name (Rename…): kept by signature, empty gives its own back, never another device's.
        b.rename_addon("fake", "  My game ").unwrap();
        let read = parse_bindings(&write_bindings(&b)).unwrap();
        assert_eq!(
            read.addon_labels.get("fake").map(String::as_str),
            Some("My game")
        );
        b.rename_addon("fake", "").unwrap();
        assert!(b.addon_labels.is_empty());
        assert!(!write_bindings(&b).contains("My game"));
        let taken = b.devices[0].label.clone();
        assert!(b.rename_addon("fake", &taken).is_err(), "a device's name");
        assert_ne!(b.addon_color("other").0, c, "the next one another");
        // The file it needs ("Find it…"): kept by signature, a Windows path read back as written; an add-on with no
        // color yet given one, so its table is written.
        let path = r#"D:\Games\MSFS "2020"\SimConnect.dll"#;
        b.set_addon_needs("fresh", path);
        let read = parse_bindings(&write_bindings(&b)).unwrap();
        assert_eq!(
            read.addon_needs.get("fresh").map(String::as_str),
            Some(path)
        );
        let text = write_bindings(&b);
        assert_eq!(parse_bindings(&text).unwrap(), b, "{text}");
        // Its last try: kept by signature, written only when it changes, a table given a color if need be; a new
        // pick clears it; a word from a newer build forgotten.
        use crate::game::addon::{FileTrouble, LastTry};
        let cant_load = LastTry::Failed(FileTrouble::WontLoad);
        assert!(b.set_addon_last("other-fresh", cant_load));
        assert!(!b.set_addon_last("other-fresh", cant_load), "unchanged");
        let read = parse_bindings(&write_bindings(&b)).unwrap();
        assert_eq!(read.addon_last.get("other-fresh"), Some(&cant_load));
        assert_eq!(parse_bindings(&write_bindings(&b)).unwrap(), b);
        b.set_addon_last("fresh", LastTry::Found);
        b.set_addon_needs("fresh", path);
        assert!(!b.addon_last.contains_key("fresh"), "a pick clears it");
        let newer = write_bindings(&b).replace("\"cant-load\"", "\"some-day\"");
        assert!(parse_bindings(&newer).unwrap().addon_last.is_empty());
        // A field from a newer build in `[[addon]]`: read anyway, the rest of the file as before.
        let newer = write_bindings(&b).replace("[[addon]]\n", "[[addon]]\nsome_day = 3\n");
        assert!(newer.contains("some_day"), "{newer}");
        assert_eq!(parse_bindings(&newer).unwrap(), b);
        // Picked, then connected without it: forgotten.
        assert!(b.forget_addon_needs("fresh"));
        assert!(!b.forget_addon_needs("fresh"), "once");
        assert!(
            !parse_bindings(&write_bindings(&b))
                .unwrap()
                .addon_needs
                .contains_key("fresh")
        );
    }

    /// A part of a key has no place in the device's own colors, on its LED canvas or in a group.
    #[test]
    fn a_keys_parts_are_refused() {
        let text = write_bindings(&sample_bindings());
        for (at, line) in [
            ("LEDs", "[device.leds]\n\"key:9:data\" = \"red\"\n"),
            (
                "LED layout",
                "[[device.led]]\nled = \"key:9:ring\"\nat = [0, 0]\n",
            ),
            (
                "LED group",
                "[[device.led_group]]\nid = \"g1\"\nname = \"Gear\"\nleds = [\"key:9:data\"]\n",
            ),
        ] {
            let e = parse_bindings(&format!("{text}\n{line}"))
                .unwrap_err()
                .to_string();
            assert!(
                e.contains(at) && e.contains("is a part of a key"),
                "{at}: {e}"
            );
        }
    }

    #[test]
    fn bindings_round_trip() {
        let mut b = sample_bindings();
        b.devices[0]
            .leds
            .insert("onboard:1".parse().unwrap(), Color::rgb(0, 255, 0));
        b.devices[0]
            .leds
            .insert("slave:2".parse().unwrap(), Color::rgb(1, 2, 3));
        b.devices[0].led_layout.insert(
            "onboard:7".parse().unwrap(),
            LedPlace {
                name: Some("Gear".into()),
                at: Some((3, 1)),
            },
        );
        b.devices[0].led_layout.insert(
            "onboard:9".parse().unwrap(),
            LedPlace {
                name: Some("Lights".into()),
                at: None,
            },
        );
        assert!(b.devices[0].led_setup_done(), "an LED placed");
        b.devices[0].no_leds = true;
        b.devices[0].buzz = true;
        b.devices[0]
            .group_leds(&["onboard:7".parse().unwrap()], "Gear", |_| false)
            .unwrap();
        b.devices[0]
            .group_colors
            .insert(ItemId(1), Color::rgb(255, 0, 0));
        let text = write_bindings(&b);
        assert!(
            text.contains("leds = [\"onboard:7\"]\ncolor = \"red\"\n"),
            "{text}"
        );
        assert!(text.contains("no_leds = true\n"), "{text}");
        assert!(text.contains("buzz = true\n"), "{text}");
        assert!(!text.contains("not_used"), "written only when set: {text}");
        b.devices[0].not_used = true;
        let text = write_bindings(&b);
        assert!(text.contains("not_used = true\n"), "{text}");
        assert!(parse_bindings(&text).unwrap().devices[0].not_used);
        assert!(text.contains("next_group = 2\n"), "{text}");
        assert!(
            text.contains(
                "[[device.led_group]]\nid = \"g1\"\nname = \"Gear\"\nleds = [\"onboard:7\"]"
            ),
            "{text}"
        );
        assert!(
            text.contains("[[device.led]]\nled = \"onboard:7\"\nname = \"Gear\"\nat = [3, 1]"),
            "{text}"
        );
        assert!(text.contains("vid = 0x3344\npid = 0x40D7"), "{text}");
        assert!(text.contains("\"onboard:1\" = \"green\""), "{text}");
        assert_eq!(parse_bindings(&text).unwrap(), b);
        assert_eq!(parse_bindings("format = 1\n").unwrap(), Bindings::default());
    }

    #[test]
    fn a_devices_calibration_round_trips_and_bad_ones_are_named() {
        let mut b = sample_bindings();
        let cal = |kind, ends, band, filter| {
            AxisSetupState::Calibrated(AxisCalibration::new(kind, ends, band, filter).unwrap())
        };
        let c = &mut b.devices[1].calibration;
        c.insert(
            Axis::X,
            cal(AxisKind::Centered, (-0.98, 0.97), (-0.031, 0.025), 0.0),
        );
        c.insert(
            Axis::Rx,
            cal(
                AxisKind::SpringsToEnd { high: false },
                (-1.0, 1.0),
                (-1.0, -0.95),
                0.012,
            ),
        );
        c.insert(
            Axis::Slider0,
            cal(AxisKind::Free, (-1.0, 0.9), (0.0, 0.0), 0.0),
        );
        // A throttle's detent: a free axis with a zone keeps it.
        c.insert(
            Axis::Z,
            cal(AxisKind::Free, (-1.0, 1.0), (-0.02, 0.02), 0.0),
        );
        c.insert(Axis::Y, AxisSetupState::Skipped);
        c.insert(Axis::Rz, AxisSetupState::Ignored);
        let text = write_bindings(&b);
        assert!(
            text.contains(
                "[device.axis.z]\nkind = \"free\"\nends = [-1.0, 1.0]\nband = [-0.02, 0.02]\n"
            ),
            "{text}"
        );
        assert!(
            text.contains(
                "[device.axis.x]\nkind = \"centered\"\nends = [-0.98, 0.97]\nband = [-0.031, 0.025]\n"
            ),
            "{text}"
        );
        assert!(text.contains("[device.axis.y]\nskipped = true\n"), "{text}");
        assert!(
            text.contains("[device.axis.rz]\nignored = true\n"),
            "{text}"
        );
        assert!(text.contains("filter = 0.012\n"), "{text}");
        assert!(
            text.contains("[device.axis.slider0]\nkind = \"free\"\nends = [-1.0, 0.9]\n[")
                || text.contains("[device.axis.slider0]\nkind = \"free\"\nends = [-1.0, 0.9]\n\n")
                || text.ends_with("[device.axis.slider0]\nkind = \"free\"\nends = [-1.0, 0.9]\n"),
            "a free axis has no band: {text}"
        );
        assert_eq!(parse_bindings(&text).unwrap(), b);

        let bad = text.replace("band = [-0.031, 0.025]", "band = [0.5, 0.2]");
        let err = parse_bindings(&bad).unwrap_err().to_string();
        assert!(err.contains("device 2, axis x: its rest band"), "{err}");
        let bad = text.replace("kind = \"centered\"", "kind = \"wobbly\"");
        let err = parse_bindings(&bad).unwrap_err().to_string();
        assert!(err.contains("kind \"wobbly\""), "{err}");
    }

    #[test]
    fn a_zone_pulled_in_to_the_limit_still_loads() {
        // A band fitted to exactly 2 % of live travel, its ends off the file's 4-decimal grid, came back a hair short
        // after the save's rounding, and the axis was dropped at the next launch.
        let kinds = [
            AxisKind::Centered,
            AxisKind::Free,
            AxisKind::SpringsToEnd { high: false },
            AxisKind::SpringsToEnd { high: true },
        ];
        for i in 0..400 {
            let low = -0.97 + f64::from(i) * 0.000_013_7;
            let high = 0.93 + f64::from(i) * 0.000_021_3;
            for kind in kinds {
                // Both live sides at the limit: a zone dragged to the top, and one to the bottom.
                for band in [
                    (low + 0.04, high - 0.04),
                    (low + 0.04, low + 0.1),
                    (high - 0.1, high - 0.04),
                ] {
                    let mut b = sample_bindings();
                    let cal = AxisCalibration::new(kind, (low, high), band, 0.0).unwrap();
                    b.devices[1]
                        .calibration
                        .insert(Axis::X, AxisSetupState::Calibrated(cal));
                    let read = parse_bindings(&write_bindings(&b))
                        .unwrap_or_else(|e| panic!("{kind:?} {low} {high} {band:?}: {e}"));
                    assert!(
                        matches!(
                            read.devices[1].calibration.get(&Axis::X),
                            Some(AxisSetupState::Calibrated(_))
                        ),
                        "{kind:?} {low} {high} {band:?}: the axis was dropped"
                    );
                }
            }
        }
    }

    #[test]
    fn a_units_calibration_is_filed_under_its_serial_parked_ones_too() {
        // H4: the WarBRD has a serial, so its calibration is its unit's; another unit's waits for it to come back.
        let mut b = sample_bindings();
        b.devices[0]
            .calibration
            .insert(Axis::X, AxisSetupState::Skipped);
        b.units.insert(
            Unit {
                vid: 0x3344,
                serial: "01234999".into(),
            },
            [(Axis::Y, AxisSetupState::Skipped)].into(),
        );
        let text = write_bindings(&b);
        assert!(!text.contains("[device.axis"), "{text}");
        assert!(
            text.contains(
                "[[unit]]\nvid = 0x3344\nserial = \"01234500\"\n[unit.axis.x]\nskipped = true\n"
            ),
            "{text}"
        );
        assert!(
            text.contains("serial = \"01234999\"\n[unit.axis.y]\nskipped = true\n"),
            "{text}"
        );
        assert_eq!(parse_bindings(&text).unwrap(), b);
        // Listed twice: said.
        let twice = format!("{text}\n[[unit]]\nvid = 0x3344\nserial = \"01234999\"\n");
        let err = parse_bindings(&twice).unwrap_err().to_string();
        assert!(err.contains("listed twice"), "{err}");
    }

    #[test]
    fn a_calibration_from_before_moves_under_its_unit() {
        // A file written before H4: the calibration under the device, which has a serial. Read as the place's, then
        // written under its unit.
        let mut b = sample_bindings();
        b.devices[0]
            .calibration
            .insert(Axis::X, AxisSetupState::Skipped);
        let old = write_bindings(&b).replace(
            "\n[[unit]]\nvid = 0x3344\nserial = \"01234500\"\n[unit.axis.x]\nskipped = true\n",
            "",
        );
        // After the device's plain keys (its color the last of them), as the tables were written then.
        let color = format!("color = \"{}\"\n", crate::profile::MODE_PALETTE[0]);
        let old = old.replacen(
            &color,
            &format!("{color}[device.axis.x]\nskipped = true\n"),
            1,
        );
        let read = parse_bindings(&old).unwrap();
        assert_eq!(read, b, "{old}");
        assert!(write_bindings(&read).contains("[unit.axis.x]"));
    }

    #[test]
    fn a_serial_shared_by_two_places_keeps_each_calibration_on_its_place() {
        // A model whose every unit reports the same serial: no use as a key (H4).
        let mut b = sample_bindings();
        let mut twin = b.devices[0].fingerprint.clone();
        twin.path = Some("elsewhere".into());
        let id = b.add("Twin".into(), twin);
        b.devices[0]
            .calibration
            .insert(Axis::X, AxisSetupState::Skipped);
        let i = b.devices.iter().position(|d| d.id == id).unwrap();
        b.devices[i]
            .calibration
            .insert(Axis::Y, AxisSetupState::Skipped);
        let text = write_bindings(&b);
        assert!(!text.contains("[[unit]]"), "{text}");
        assert_eq!(parse_bindings(&text).unwrap(), b);
    }

    /// H4: P1 and P2 share serial "S", P3 has "Q", each calibrated; P3 then P2 removed. P2's
    /// calibration, parked under "S", came back from the file as P1's.
    #[test]
    fn a_place_never_gets_another_units_calibration_through_a_save() {
        let mut b = sample_bindings();
        let mut s = b.devices[0].fingerprint.clone();
        s.serial = Some("S".into());
        b.devices[0].fingerprint = s.clone();
        let p1 = b.devices[0].id;
        s.path = Some("elsewhere".into());
        let p2 = b.add("P2".into(), s.clone());
        s.serial = Some("Q".into());
        s.path = Some("third".into());
        let p3 = b.add("P3".into(), s);
        let set = |b: &mut Bindings, id, axis| {
            let d = b.devices.iter_mut().find(|d| d.id == id).unwrap();
            d.calibration.insert(axis, AxisSetupState::Skipped);
        };
        set(&mut b, p1, Axis::X);
        set(&mut b, p2, Axis::Y);
        set(&mut b, p3, Axis::X);
        b.remove(p3);
        b.remove(p2);
        let text = write_bindings(&b);
        let read = parse_bindings(&text).unwrap();
        let mine = &read.get(p1).unwrap().calibration;
        assert_eq!(
            mine.keys().copied().collect::<Vec<_>>(),
            vec![Axis::X],
            "{text}"
        );
        assert_eq!(read, b, "{text}");
        // A `[[unit]]` naming a place's own unit twice: said, not taken over the place's.
        let twice = format!("{text}\n[[unit]]\nvid = 0x3344\nserial = \"S\"\n");
        let err = parse_bindings(&twice).unwrap_err().to_string();
        assert!(err.contains("listed twice"), "{err}");
    }

    #[test]
    fn bindings_problems_are_all_reported() {
        let b = sample_bindings();
        let text = write_bindings(&b);
        let first_id = b.devices[0].id.to_string();
        let broken = text.replacen(&first_id, "not-an-id", 1);
        let err = parse_bindings(&broken).unwrap_err().to_string();
        assert!(
            err.contains("device 1: `not-an-id` isn't a valid device ID"),
            "{err}"
        );

        // The same ID twice.
        let second_id = b.devices[1].id.to_string();
        let twice = text.replace(&second_id, &b.devices[0].id.to_string());
        let err = parse_bindings(&twice).unwrap_err().to_string();
        assert!(
            err.contains("device 2: ID") && err.contains("used twice"),
            "{err}"
        );
    }

    #[test]
    fn a_devices_led_groups_follow_the_profiles_rules() {
        // "g0" refused as a profile refuses it; a name compared case aside, accents too.
        let base = write_bindings(&sample_bindings());
        let first = base.find("[[device]]").unwrap();
        let second = base[first + 1..]
            .find("[[device]]")
            .map_or(base.len(), |i| i + first + 1);
        // Groups on the first device.
        let groups = |g: &str| format!("{}{g}{}", &base[..second], &base[second..]);
        let group = |id: &str, name: &str| {
            format!("[[device.led_group]]\nid = \"{id}\"\nname = \"{name}\"\nleds = []\n")
        };
        let err = parse_bindings(&groups(&group("g0", "A")))
            .unwrap_err()
            .to_string();
        assert!(err.contains("0 is the default mode"), "{err}");
        let two = format!("{}{}", group("g1", "Équipe"), group("g2", "équipe"));
        let err = parse_bindings(&groups(&two)).unwrap_err().to_string();
        assert!(err.contains("needs a name of its own"), "{err}");
        let fine = format!("{}{}", group("g1", "Équipe"), group("g2", "Gear"));
        assert!(parse_bindings(&groups(&fine)).is_ok());
    }

    #[test]
    fn bindings_from_a_newer_version() {
        assert!(matches!(
            parse_bindings("format = 2\n[[device]]\nfuture = true\n"),
            Err(ConfigError::UnsupportedFormat(2, 1))
        ));
    }

    /// The names of the user's ("Type a name") kept per add-on on this PC, in their order, each kind round-tripping; one
    /// refused when taken (the user's or the add-on's own), wrong, or past the limit; an edit keeps its place.
    #[test]
    fn an_add_ons_names_of_the_users_round_trip() {
        use crate::game::addon::AddonFile;
        use crate::game::typed::{TypedKind, TypedName, TypedProblem, TypedValue};
        let own = AddonFile::parse(
            "format = 3\nsignature = \"msfs\"\ngame = \"MSFS\"\nreads = \"2020\"\nexe = \"m.exe\"\ntyped_names = true\n\n[[number]]\nkey = \"flaps\"\nname = \"Flaps\"\nunit = \"notch\"\nmargin = 0\n",
        )
        .unwrap();
        let lever = TypedName::new(
            "L:XMLVAR_Gear_Lever",
            None,
            TypedKind::Values(vec![
                TypedValue {
                    at: 0.0,
                    is: "Up \"1\"".into(),
                },
                TypedValue {
                    at: 2.5,
                    is: "Down".into(),
                },
            ]),
        );
        let shield = TypedName::new(
            "L:Shield",
            Some("percent over 100"),
            TypedKind::Range { min: 0.0, max: 1.0 },
        );
        let n1 = TypedName::new("TURB ENG N1:1", None, TypedKind::Plain);
        let mut b = sample_bindings();
        for t in [&lever, &shield, &n1] {
            b.put_typed(&own, t.clone(), None).unwrap();
        }
        let text = write_bindings(&b);
        assert!(text.contains("[[addon.typed]]\nname = \"L:Shield\"\nunit = \"percent over 100\"\nrange = [0.0, 1.0]\n"), "{text}");
        let read = parse_bindings(&text).unwrap();
        assert_eq!(read, b);
        assert_eq!(
            read.addon_typed["msfs"],
            [lever.clone(), shield.clone(), n1.clone()]
        );
        assert_eq!(
            b.put_typed(&own, n1.clone(), None),
            Err(vec![TypedProblem::Taken])
        );
        let flaps = TypedName::new("flaps", None, TypedKind::Plain);
        assert_eq!(
            b.put_typed(&own, flaps, None),
            Err(vec![TypedProblem::Taken]),
            "its own key"
        );
        let edited = TypedName::new("TURB ENG N1:2", None, TypedKind::Plain);
        b.put_typed(&own, edited.clone(), Some("TURB ENG N1:1"))
            .unwrap();
        assert_eq!(b.addon_typed["msfs"][2], edited, "in its place");
        // A rename onto another of this PC's names: taken (the rename across profiles checks this first).
        let onto = TypedName {
            name: "L:Shield".into(),
            ..edited.clone()
        };
        assert_eq!(
            b.put_typed(&own, onto, Some("TURB ENG N1:2")),
            Err(vec![TypedProblem::Taken])
        );
        assert!(b.remove_typed("msfs", "L:Shield"));
        assert!(!b.remove_typed("msfs", "L:Shield"), "once");
        for i in 2..crate::game::typed::MAX_TYPED {
            b.put_typed(
                &own,
                TypedName::new(&format!("A{i}"), None, TypedKind::Plain),
                None,
            )
            .unwrap();
        }
        let past = TypedName::new("ONE MORE", None, TypedKind::Plain);
        assert_eq!(
            b.put_typed(&own, past.clone(), None),
            Err(vec![TypedProblem::TooMany])
        );
        assert_eq!(
            b.put_typed(&own, past, Some("GONE")),
            Err(vec![TypedProblem::TooMany]),
            "replacing a name that isn't there adds one"
        );
        let mut none = own.clone();
        none.typed_names = false;
        let t = TypedName::new("FRESH", None, TypedKind::Plain);
        assert_eq!(
            b.put_typed(&none, t, Some("A2")),
            Err(vec![TypedProblem::NotTaken])
        );
        // Wrong by hand: that name skipped and said, the rest of the file kept; a field from a newer build read anyway.
        let both = text.replace(
            "range = [0.0, 1.0]",
            "range = [0.0, 1.0]\nvalues = [{ at = 0, is = \"x\" }]",
        );
        let kept = parse_bindings(&both).unwrap();
        assert_eq!(kept.addon_typed["msfs"], [lever.clone(), n1.clone()]);
        assert_eq!(kept.skipped.len(), 1, "{:?}", kept.skipped);
        assert!(kept.skipped[0].contains("name 2"), "{:?}", kept.skipped);
        let long = text.replace("is = \"Down\"", &format!("is = \"{}\"", "U".repeat(33)));
        let kept = parse_bindings(&long).unwrap();
        assert_eq!(kept.addon_typed["msfs"], [shield.clone(), n1.clone()]);
        assert_eq!(kept.skipped.len(), 1, "{:?}", kept.skipped);
        assert!(kept.devices == read.devices && kept.addons == read.addons);
        assert!(read.skipped.is_empty());
        let newer = text.replace("[[addon.typed]]\n", "[[addon.typed]]\nsome_day = 1\n");
        assert_eq!(parse_bindings(&newer).unwrap(), read);
    }

    /// A command of the user's (`sends = "event"`): written and read back, no unit; refused for an add-on
    /// that takes no commands; a `sends` this build doesn't know, or a command with values, skipped and said.
    #[test]
    fn a_command_of_the_users_round_trips() {
        use crate::game::addon::AddonFile;
        use crate::game::typed::{TypedKind, TypedName, TypedProblem};
        let own = AddonFile::parse(
            "format = 7\nsignature = \"msfs\"\ngame = \"MSFS\"\nreads = \"2020\"\nexe = \"m.exe\"\ntyped_names = true\ntyped_commands = true\n",
        )
        .unwrap();
        let gear = TypedName::new(
            "GEAR_TOGGLE",
            None,
            TypedKind::Command(crate::game::addon::Mark::OneShot),
        );
        let mut b = sample_bindings();
        b.put_typed(&own, gear.clone(), None).unwrap();
        let text = write_bindings(&b);
        assert!(
            text.contains("[[addon.typed]]\nname = \"GEAR_TOGGLE\"\nsends = \"event\"\n"),
            "{text}"
        );
        assert_eq!(
            parse_bindings(&text).unwrap().addon_typed["msfs"],
            std::slice::from_ref(&gear)
        );
        let mut reads_only = own.clone();
        reads_only.typed_commands = false;
        let flaps = TypedName::new(
            "FLAPS_UP",
            None,
            TypedKind::Command(crate::game::addon::Mark::OneShot),
        );
        assert_eq!(
            b.put_typed(&reads_only, flaps, None),
            Err(vec![TypedProblem::NotTaken])
        );
        for wrong in ["sends = \"value\"", "sends = \"event\"\nrange = [0.0, 1.0]"] {
            let kept = parse_bindings(&text.replace("sends = \"event\"", wrong)).unwrap();
            assert!(
                kept.addon_typed.get("msfs").is_none_or(|l| l.is_empty()),
                "{wrong}"
            );
            assert_eq!(kept.skipped.len(), 1, "{wrong}: {:?}", kept.skipped);
        }
    }

    /// A name of the user's that can't be read is kept as it was through every save (never dropped by
    /// us), under its own add-on and in its place among the others; a wrong shape (`name = 5`) costs that table only, not
    /// the file; a name twice keeps its second table too. A save is a fixed point: read again, the same bindings.
    #[test]
    fn a_name_of_the_users_that_cant_be_read_is_kept_through_saves() {
        use crate::game::typed::{TypedKind, TypedName};
        let plain = |n: &str| TypedName::new(n, None, TypedKind::Plain);
        let mut b = sample_bindings();
        b.addons.insert("msfs".into(), Color::rgb(1, 2, 3));
        b.addons.insert("fake".into(), Color::rgb(4, 5, 6));
        b.addon_typed
            .insert("msfs".into(), vec![plain("GOOD 1"), plain("GOOD 2")]);
        b.addon_typed.insert("fake".into(), vec![plain("FAKE N1")]);
        let clean = write_bindings(&b);
        let broken = concat!(
            "name = \"GOOD 1\"\n",
            "\n[[addon.typed]]\nname = 5\n",
            "\n[[addon.typed]]\nname = \"L:\\\"Q\\\" x\"\nrange = [0, 1]\n",
            "values = [{ at = 0, is = \"Up\" }, { at = 1, is = \"Down\" }]\n\"odd key\" = true\n",
            "\n[[addon.typed]]\nname = \"GOOD 1\"\n",
        );
        let text = clean.replacen("name = \"GOOD 1\"\n", broken, 1);
        assert_ne!(text, clean);
        let read = parse_bindings(&text).unwrap();
        assert_eq!(read.addon_typed, b.addon_typed, "the good ones all read");
        assert_eq!(read.skipped.len(), 3, "{:?}", read.skipped);
        assert!(!read.addon_typed_kept.contains_key("fake"));
        let kept = &read.addon_typed_kept["msfs"];
        assert_eq!(kept.iter().map(|k| k.at).collect::<Vec<_>>(), [1, 2, 3]);
        assert!(kept[0].why.contains("msfs, name 2"), "{:?}", kept[0].why);
        assert!(kept[2].why.contains("twice"), "{:?}", kept[2].why);
        // Saved (a device bound on sight, say), read again: the same bindings, the same text, each table in its place
        // with the same TOML as typed, still under msfs.
        let once = write_bindings(&read);
        let again = parse_bindings(&once).unwrap();
        assert_eq!(again, read);
        assert_eq!(write_bindings(&again), once);
        let msfs_tables = |t: &str| -> Vec<toml::Value> {
            let v: toml::Table = toml::from_str(t).unwrap();
            let addons = v["addon"].as_array().unwrap();
            assert_eq!(addons[0]["signature"].as_str(), Some("fake"));
            assert_eq!(addons[1]["signature"].as_str(), Some("msfs"));
            addons[1]["typed"].as_array().unwrap().clone()
        };
        assert_eq!(msfs_tables(&once), msfs_tables(&text), "{once}");
        assert!(once.contains("\"odd key\" = true\n"), "{once}");
        // Names removed (the bin, later): every kept table still written, in order. The second "GOOD 1", kept as a name
        // twice, reads as the name at the next load.
        let mut fewer = read.clone();
        assert!(fewer.remove_typed("msfs", "GOOD 1"));
        assert!(fewer.remove_typed("msfs", "GOOD 2"));
        let after = parse_bindings(&write_bindings(&fewer)).unwrap();
        assert_eq!(after.addon_typed["msfs"], [plain("GOOD 1")]);
        let texts = |b: &Bindings| -> Vec<String> {
            (b.addon_typed_kept["msfs"].iter())
                .map(|k| k.text.clone())
                .collect()
        };
        assert_eq!(texts(&after), texts(&read)[..2]);
    }
}
