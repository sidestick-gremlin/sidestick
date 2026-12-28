//! One profile as one text file, and back (DESIGN.md "Files, storage and import / export").
//!
//! **The file** (`<name>.sidestick.toml`): a few top-level strings, each a whole file of ours as the app writes it (the
//! profile, its parked stacks, the devices it needs as a bindings file), then one `[[preset]]` per preset it links.
//! Strings, not tables: the file reads like the profile itself, and each part goes back through the real parser.
//! The devices carry **no serial and no USB path** (the unit's and the PC's) and nothing of the unit (calibration,
//! baselines, LEDs' colors); the LED groups the profile uses travel as **the profile's own copy** (the copy switch,
//! "The LED canvas" point 3), so a linked LED preset finds them through the copy's `origin`.
//!
//! **Import** is in two steps, both pure: [`plan`] finds each device on this PC ([`Found`]: kept, found, a tie to ask
//! about, missing), [`apply`] takes the answers and gives the files to write. No I/O here: the app reads and writes.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::Deserialize;
use uuid::Uuid;

use crate::bindings::{Binding, Bindings};
use crate::config::{self, ConfigError};
use crate::input::DeviceId;
use crate::led_preset::LedPreset;
use crate::macro_preset::MacroPreset;
use crate::preset::{Preset, Presets};
use crate::preset_store::{self, PresetKind, Store};
use crate::saturation::SaturationPreset;

/// The export file's own format (each part inside keeps its own `format`).
pub const FORMAT: u32 = 1;

/// What the file says it is.
const KIND: &str = "SideStick profile";

/// The biggest file an import reads (the file is untrusted: mail, Discord). A big profile is a few hundred KB.
pub const MAX_BYTES: usize = 8 * 1024 * 1024;

/// The file's name ends so.
pub const EXTENSION: &str = ".sidestick.toml";

/// A preset's kind, by its folder's name (`PresetKind::KIND`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Folder {
    Curves,
    Leds,
    Macros,
    Saturations,
}

impl Folder {
    pub const ALL: [Folder; 4] = [
        Folder::Curves,
        Folder::Leds,
        Folder::Macros,
        Folder::Saturations,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Folder::Curves => Preset::KIND,
            Folder::Leds => LedPreset::KIND,
            Folder::Macros => MacroPreset::KIND,
            Folder::Saturations => SaturationPreset::KIND,
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.name() == name)
    }
}

/// One preset in the file: its kind and its file's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePreset {
    pub folder: Folder,
    pub text: String,
}

/// An export file, read or about to be written.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportFile {
    /// The profile's file.
    pub profile: String,
    /// Its parked stacks' file, if it has one.
    pub parked: Option<String>,
    /// The devices it needs: label and fingerprint (no serial, no path), under the sender's IDs.
    pub devices: Vec<Binding>,
    pub presets: Vec<FilePreset>,
}

#[derive(Debug)]
pub enum ExportError {
    /// Not one of our export files (another TOML file, a profile picked by mistake).
    NotExport,
    /// Written by a newer version of the app.
    Newer(u32),
    TooBig,
    /// A part that doesn't read: which one, and why.
    Part(&'static str, ConfigError),
    Syntax(String),
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotExport => write!(f, "not a SideStick profile export"),
            Self::Newer(v) => write!(
                f,
                "exported by a newer version of SideStick (format {v}, this one reads up to {FORMAT})"
            ),
            Self::TooBig => write!(f, "too big for a profile export"),
            Self::Part(part, e) => write!(f, "its {part} doesn't read: {e}"),
            Self::Syntax(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ExportError {}

// ---- Export ----

/// The export of a profile: its file's text, its parked stacks' file, the presets it links (their files) and this PC's
/// bindings. The devices it needs are every bound device it names (its stacks, modes, LEDs; the parked stacks and the
/// presets too). The device groups it uses become its own copy first; a profile using none goes out as it is.
pub fn export(
    profile_text: &str,
    parked: Option<&str>,
    presets: Vec<FilePreset>,
    bindings: &Bindings,
) -> Result<ExportFile, ExportError> {
    let mut profile =
        config::parse_profile(profile_text).map_err(|e| ExportError::Part("profile", e))?;
    if let Some(p) = parked {
        crate::park::parse_archive(p).map_err(|e| ExportError::Part("parked stacks", e))?;
    }
    let named = |id: DeviceId| {
        let s = id.0.to_string();
        profile_text.contains(&s)
            || parked.is_some_and(|p| p.contains(&s))
            || presets.iter().any(|p| p.text.contains(&s))
    };
    let needed: Vec<&Binding> = bindings.devices.iter().filter(|b| named(b.id)).collect();
    // The groups: a copy of each needed device's that has some and that the profile doesn't own yet.
    let to_copy: Vec<DeviceId> = (needed.iter())
        .filter(|b| !b.led_groups.is_empty() && !profile.owns_groups(b.id))
        .map(|b| b.id)
        .collect();
    let profile = if to_copy.is_empty() {
        profile_text.to_string()
    } else {
        crate::led_layout::mount_groups(&mut profile, bindings);
        for id in to_copy {
            profile.own_groups(id);
        }
        config::write_profile(&profile)
    };
    // Each preset once: a live one and its deleted copy can both answer a link (the live one comes first).
    let mut seen = BTreeSet::new();
    let mut kept = Vec::new();
    for p in presets {
        let (id, _) = parse_preset(p.folder, &p.text)?;
        if seen.insert((p.folder, id)) {
            kept.push(p);
        }
    }
    Ok(ExportFile {
        profile,
        parked: parked.map(str::to_string),
        devices: needed.into_iter().map(stripped).collect(),
        presets: kept,
    })
}

/// A binding as it travels: its ID, label and fingerprint without serial or path; nothing of the unit or the PC.
fn stripped(b: &Binding) -> Binding {
    let mut f = b.fingerprint.clone();
    f.serial = None;
    f.path = None;
    let mut out = Bindings::default();
    out.add(b.label.clone(), f);
    let mut binding = out.devices.remove(0);
    binding.id = b.id;
    binding.color = None;
    binding
}

/// A string as TOML: a literal block when it can be (it reads as the file it holds), else escaped.
fn block(text: &str) -> String {
    let literal_ok = !text.contains("'''")
        && text
            .chars()
            .all(|c| c == '\n' || c == '\r' || c == '\t' || !c.is_control());
    if literal_ok {
        format!("'''\n{text}'''")
    } else {
        toml::Value::String(text.to_string()).to_string()
    }
}

/// The file's text.
pub fn write(file: &ExportFile) -> String {
    let mut out = format!(
        "# A SideStick profile, exported. To use it: in SideStick, \"+ New\" › \"Import…\".\n\
         format = {FORMAT}\nkind = \"{KIND}\"\n"
    );
    out += &format!("\nprofile = {}\n", block(&file.profile));
    if let Some(p) = &file.parked {
        out += &format!("\nparked = {}\n", block(p));
    }
    let devices = Bindings {
        devices: file.devices.clone(),
        ..Default::default()
    };
    out += &format!("\ndevices = {}\n", block(&config::write_bindings(&devices)));
    for p in &file.presets {
        out += &format!(
            "\n[[preset]]\nkind = \"{}\"\nfile = {}\n",
            p.folder.name(),
            block(&p.text)
        );
    }
    out
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    // Checked above, from the table (a newer file may not read as this struct).
    #[allow(dead_code)]
    format: u32,
    #[allow(dead_code)]
    kind: String,
    profile: String,
    parked: Option<String>,
    devices: String,
    #[serde(default)]
    preset: Vec<RawPreset>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPreset {
    kind: String,
    file: String,
}

/// Reads an export file; each part is checked by its own parser before anything is planned.
pub fn read(text: &str) -> Result<ExportFile, ExportError> {
    if text.len() > MAX_BYTES {
        return Err(ExportError::TooBig);
    }
    let table: toml::Table = toml::from_str(text).map_err(|_| ExportError::NotExport)?;
    if table.get("kind").and_then(toml::Value::as_str) != Some(KIND) {
        return Err(ExportError::NotExport);
    }
    match table.get("format").and_then(toml::Value::as_integer) {
        Some(v) if v > i64::from(FORMAT) => return Err(ExportError::Newer(v as u32)),
        Some(v) if v >= 1 => {}
        _ => return Err(ExportError::NotExport),
    }
    let raw: RawFile = toml::from_str(text).map_err(|e| ExportError::Syntax(e.to_string()))?;
    config::parse_profile(&raw.profile).map_err(|e| ExportError::Part("profile", e))?;
    if let Some(p) = &raw.parked {
        crate::park::parse_archive(p).map_err(|e| ExportError::Part("parked stacks", e))?;
    }
    let devices = config::parse_bindings(&raw.devices)
        .map_err(|e| ExportError::Part("devices", e))?
        .devices
        .iter()
        // Again as they travel: a file edited by hand never brings a serial, a path or a unit's data here.
        .map(stripped)
        .collect();
    let mut presets = Vec::new();
    for p in raw.preset {
        let folder = Folder::from_name(&p.kind).ok_or_else(|| {
            ExportError::Syntax(format!("a preset of an unknown kind \"{}\"", p.kind))
        })?;
        parse_preset(folder, &p.file)?;
        presets.push(FilePreset {
            folder,
            text: p.file,
        });
    }
    Ok(ExportFile {
        profile: raw.profile,
        parked: raw.parked,
        devices,
        presets,
    })
}

// ---- Import: the plan ----

/// What became of one of the profile's devices on this PC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// This PC binds its ID already (your own export, imported back): kept.
    Kept,
    /// One device of this PC fits (the loose match, a tie broken by the name, then the product ID).
    One(DeviceId),
    /// Several still fit: asked at import (the CLI: missing).
    Tie(Vec<DeviceId>),
    /// None: it gets a binding of its own, offline, so its card says it's missing.
    Missing,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DevicePlan {
    /// As the file has it: the sender's ID, label and fingerprint.
    pub device: Binding,
    pub found: Found,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// The profile's name here: its own, or "Name (2)" when taken.
    pub name: String,
    pub devices: Vec<DevicePlan>,
}

impl Plan {
    /// The ties to ask about.
    pub fn ties(&self) -> impl Iterator<Item = &DevicePlan> {
        self.devices
            .iter()
            .filter(|d| matches!(d.found, Found::Tie(_)))
    }
}

/// The first of "Name", "Name (2)", "Name (3)"… that `taken` doesn't have (case aside).
pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_string();
    }
    (2..)
        .map(|n| format!("{name} ({n})"))
        .find(|n| !taken(n))
        .expect("a free name")
}

fn lower_set<'a>(names: impl IntoIterator<Item = &'a str>) -> BTreeSet<String> {
    names.into_iter().map(str::to_lowercase).collect()
}

/// Finds each device of the file on this PC (DESIGN.md: kept, then the loose match, a tie asked, else missing) and the
/// profile's name here. `names`: the profiles' names on this PC.
pub fn plan(file: &ExportFile, bindings: &Bindings, names: &[String]) -> Result<Plan, ExportError> {
    let profile =
        config::parse_profile(&file.profile).map_err(|e| ExportError::Part("profile", e))?;
    let taken = lower_set(names.iter().map(String::as_str));
    let name = free_name(&profile.name, |n| taken.contains(&n.to_lowercase()));

    let mut found: Vec<Option<Found>> = vec![None; file.devices.len()];
    let mut used: BTreeSet<DeviceId> = BTreeSet::new();
    // 1. Kept: the ID is bound here.
    for (i, d) in file.devices.iter().enumerate() {
        if bindings.get(d.id).is_some() {
            found[i] = Some(Found::Kept);
            used.insert(d.id);
        }
    }
    // 2. The loose match, the ones with a single candidate first, again until nothing changes: a device taken by one
    // leaves fewer for the others. A single candidate that is another's single one too isn't given: both are asked (the
    // other way round is a tie too).
    loop {
        let open: Vec<(usize, Vec<DeviceId>)> = (file.devices.iter().enumerate())
            .filter(|(i, _)| found[*i].is_none())
            .map(|(i, d)| (i, candidates(d, bindings, &used)))
            .collect();
        // Only another whose single candidate is the same: one with others left still gets one of them afterwards.
        let shared =
            |i: usize, c: DeviceId| (open.iter()).any(|(j, cands)| *j != i && cands[..] == [c]);
        let mut changed = false;
        for (i, cands) in &open {
            if let [one] = cands[..]
                && !used.contains(&one)
                && !shared(*i, one)
            {
                found[*i] = Some(Found::One(one));
                used.insert(one);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // 3. What's left: a tie or missing. Two ties may share candidates: the answers can't take one twice ([`apply`]).
    let devices = (file.devices.iter().zip(found))
        .map(|(d, f)| {
            let found = f.unwrap_or_else(|| match candidates(d, bindings, &used) {
                c if c.is_empty() => Found::Missing,
                c => Found::Tie(c),
            });
            DevicePlan {
                device: d.clone(),
                found,
            }
        })
        .collect();
    Ok(Plan { name, devices })
}

/// This PC's devices that may be `d`, not taken yet: the loose match, narrowed by the same name, then the same product
/// ID, when that leaves some.
fn candidates(d: &Binding, bindings: &Bindings, used: &BTreeSet<DeviceId>) -> Vec<DeviceId> {
    let f = &d.fingerprint;
    let all: Vec<&Binding> = (bindings.devices.iter())
        .filter(|b| !used.contains(&b.id))
        .filter(|b| f.loose_model(&b.fingerprint))
        .collect();
    fn narrow(list: Vec<&Binding>, same: impl Fn(&Binding) -> bool) -> Vec<&Binding> {
        let n: Vec<&Binding> = list.iter().copied().filter(|b| same(b)).collect();
        if n.is_empty() { list } else { n }
    }
    let by_name = narrow(all, |b| b.fingerprint.name == f.name);
    let by_pid = narrow(by_name, |b| b.fingerprint.pid == f.pid);
    by_pid.into_iter().map(|b| b.id).collect()
}

// ---- Import: applied ----

/// The files an import writes, and what it did.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub name: String,
    /// The profile's file, this PC's IDs in it.
    pub profile: String,
    pub parked: Option<String>,
    /// The presets to write (new here, or kept beside ours under a new ID and name).
    pub presets: Vec<FilePreset>,
    /// The presets this PC had already, the same: reused.
    pub reused: usize,
    /// The presets whose ID this PC has with other content: kept beside ours, renamed (the name in the file, the new one).
    pub renamed: Vec<(String, String)>,
    /// The bindings to add: the devices missing here (offline, under the sender's IDs).
    pub missing: Vec<Binding>,
    /// The devices found here: (the sender's label, this PC's device).
    pub found: Vec<(String, DeviceId)>,
}

/// The import with the ties answered (`picks`: the sender's device ID → this PC's device, or None, "Not this one").
/// A tie not answered, or answered with a device that isn't one of its candidates or that another device took, is
/// missing. `presets`: this PC's; `new_id` gives a new preset ID.
pub fn apply(
    file: &ExportFile,
    plan: &Plan,
    picks: &BTreeMap<DeviceId, Option<DeviceId>>,
    presets: &Presets,
    mut new_id: impl FnMut() -> Uuid,
) -> Result<Imported, ExportError> {
    let mut ids: BTreeMap<Uuid, Uuid> = BTreeMap::new();
    let mut taken: BTreeSet<DeviceId> = BTreeSet::new();
    let mut missing = Vec::new();
    let mut found = Vec::new();
    for d in &plan.devices {
        if let Found::One(here) = d.found {
            taken.insert(here);
        }
    }
    for d in &plan.devices {
        let here = match &d.found {
            Found::Kept => Some(d.device.id),
            Found::One(here) => Some(*here),
            Found::Tie(c) => match picks.get(&d.device.id) {
                Some(Some(p)) if c.contains(p) && taken.insert(*p) => Some(*p),
                _ => None,
            },
            Found::Missing => None,
        };
        match here {
            Some(here) => {
                if here != d.device.id {
                    ids.insert(d.device.id.0, here.0);
                }
                if d.found != Found::Kept {
                    found.push((d.device.label.clone(), here));
                }
            }
            None => missing.push(d.device.clone()),
        }
    }

    // The presets, this PC's device IDs in them first, then compared with ours.
    let mut out_presets = Vec::new();
    let (mut reused, mut renamed) = (0, Vec::new());
    let mut names_taken: BTreeMap<Folder, BTreeSet<String>> = BTreeMap::new();
    for p in &file.presets {
        let text = remap(&p.text, &ids);
        let (id, name) = parse_preset(p.folder, &text)?;
        let ours = preset_here(p.folder, presets, id);
        let taken_names = names_taken
            .entry(p.folder)
            .or_insert_with(|| preset_names(p.folder, presets));
        match ours {
            Some(ours) if ours == normal(p.folder, &text)? => reused += 1,
            Some(_) => {
                let new = new_id();
                let new_name = free_name(&name, |n| taken_names.contains(&n.to_lowercase()));
                taken_names.insert(new_name.to_lowercase());
                ids.insert(id, new);
                out_presets.push(FilePreset {
                    folder: p.folder,
                    text: renamed_preset(p.folder, &text, new, &new_name)?,
                });
                renamed.push((name, new_name));
            }
            None => {
                let new_name = free_name(&name, |n| taken_names.contains(&n.to_lowercase()));
                taken_names.insert(new_name.to_lowercase());
                let text = if new_name == name {
                    text
                } else {
                    renamed_preset(p.folder, &text, id, &new_name)?
                };
                out_presets.push(FilePreset {
                    folder: p.folder,
                    text,
                });
            }
        }
    }

    // The profile and its parked stacks, every ID mapped (devices, presets kept beside ours).
    let mut profile = config::parse_profile(&remap(&file.profile, &ids))
        .map_err(|e| ExportError::Part("profile", e))?;
    profile.name = plan.name.clone();
    let profile = config::write_profile(&profile);
    let parked = match &file.parked {
        Some(p) => {
            let p = remap(p, &ids);
            crate::park::parse_archive(&p).map_err(|e| ExportError::Part("parked stacks", e))?;
            Some(p)
        }
        None => None,
    };
    Ok(Imported {
        name: plan.name.clone(),
        profile,
        parked,
        presets: out_presets,
        reused,
        renamed,
        missing,
        found,
    })
}

/// Every ID of `ids` in `text` replaced, in one pass (an ID given never read again as another's).
pub fn remap(text: &str, ids: &BTreeMap<Uuid, Uuid>) -> String {
    const LEN: usize = 36;
    if ids.is_empty() {
        return text.to_string();
    }
    let keys: BTreeMap<String, String> = ids
        .iter()
        .map(|(from, to)| (from.to_string(), to.to_string()))
        .collect();
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(to) = rest
            .get(..LEN)
            .and_then(|head| keys.get(&head.to_ascii_lowercase()))
        {
            out += to;
            rest = &rest[LEN..];
        } else {
            let c = rest.chars().next().expect("not empty");
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

/// The game links another profile here has already (one game, one profile: DESIGN.md "The Games dialog", point 7) left
/// out of an imported profile: ours stay as they are. The profile's text without them, and the links left out.
pub fn drop_taken_links(
    profile: &str,
    taken: &[String],
) -> Result<(String, Vec<String>), ExportError> {
    let mut p = config::parse_profile(profile).map_err(|e| ExportError::Part("profile", e))?;
    let taken: BTreeSet<String> = taken.iter().map(|t| t.to_lowercase()).collect();
    let (dropped, kept): (Vec<String>, Vec<String>) = p
        .executables
        .drain(..)
        .partition(|e| taken.contains(&e.to_lowercase()));
    if dropped.is_empty() {
        return Ok((profile.to_string(), dropped));
    }
    p.executables = kept;
    Ok((config::write_profile(&p), dropped))
}

// ---- The three kinds, one way ----

fn parse_preset(folder: Folder, text: &str) -> Result<(Uuid, String), ExportError> {
    let part = |e| ExportError::Part("presets", e);
    Ok(match folder {
        Folder::Curves => {
            let p = config::parse_preset(text).map_err(part)?;
            (p.id(), p.name().to_string())
        }
        Folder::Leds => {
            let p = config::parse_led_preset(text).map_err(part)?;
            (p.id(), p.name().to_string())
        }
        Folder::Macros => {
            let p = config::parse_macro_preset(text).map_err(part)?;
            (p.id(), p.name().to_string())
        }
        Folder::Saturations => {
            let p = config::parse_saturation_preset(text).map_err(part)?;
            (p.id(), p.name().to_string())
        }
    })
}

/// A preset's text as the app writes it: how two are compared.
fn normal(folder: Folder, text: &str) -> Result<String, ExportError> {
    let part = |e| ExportError::Part("presets", e);
    Ok(match folder {
        Folder::Curves => config::write_preset(&config::parse_preset(text).map_err(part)?),
        Folder::Leds => config::write_led_preset(&config::parse_led_preset(text).map_err(part)?),
        Folder::Macros => {
            config::write_macro_preset(&config::parse_macro_preset(text).map_err(part)?)
        }
        Folder::Saturations => {
            config::write_saturation_preset(&config::parse_saturation_preset(text).map_err(part)?)
        }
    })
}

/// This PC's preset of that ID, as the app writes it.
fn preset_here(folder: Folder, presets: &Presets, id: Uuid) -> Option<String> {
    match folder {
        Folder::Curves => presets.curves.get(id).map(config::write_preset),
        Folder::Leds => presets.leds.get(id).map(config::write_led_preset),
        Folder::Macros => presets.macros.get(id).map(config::write_macro_preset),
        Folder::Saturations => (presets.saturations.get(id)).map(config::write_saturation_preset),
    }
}

fn names_of<K: PresetKind>(store: &Store<K>) -> BTreeSet<String> {
    store.iter().map(|p| p.name().to_lowercase()).collect()
}

fn preset_names(folder: Folder, presets: &Presets) -> BTreeSet<String> {
    match folder {
        Folder::Curves => names_of(&presets.curves),
        Folder::Leds => names_of(&presets.leds),
        Folder::Macros => names_of(&presets.macros),
        Folder::Saturations => names_of(&presets.saturations),
    }
}

fn renamed_preset(folder: Folder, text: &str, id: Uuid, name: &str) -> Result<String, ExportError> {
    fn set<K: PresetKind>(mut p: K, id: Uuid, name: &str) -> K {
        p.set_id(id);
        p.set_name(name.to_string());
        p
    }
    let part = |e| ExportError::Part("presets", e);
    Ok(match folder {
        Folder::Curves => {
            config::write_preset(&set(config::parse_preset(text).map_err(part)?, id, name))
        }
        Folder::Leds => config::write_led_preset(&set(
            config::parse_led_preset(text).map_err(part)?,
            id,
            name,
        )),
        Folder::Macros => config::write_macro_preset(&set(
            config::parse_macro_preset(text).map_err(part)?,
            id,
            name,
        )),
        Folder::Saturations => config::write_saturation_preset(&set(
            config::parse_saturation_preset(text).map_err(part)?,
            id,
            name,
        )),
    })
}

/// A new preset ID (the app's own).
pub fn new_preset_id() -> Uuid {
    preset_store::new_id()
}

#[cfg(test)]
mod tests;
