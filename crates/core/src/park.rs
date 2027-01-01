//! Parking a device's stacks when it leaves a profile, and bringing them back (DESIGN.md "GUI", use case 3, "The
//! card's … menu"; EDGE_CASES P16, P17).
//!
//! The archive sits next to the profile, `<profile>.parked` (not `.toml`: the profiles folder loads every
//! `.toml`). It keeps, per removed device, its stacks as a profile writes them, so by hidden ID (modes, zones) or
//! name (macros, LED sequences), never by index: indexes change as the profile does. With them, the modes, macros and LED
//! sequences they use, to recreate what was deleted meanwhile (P17). Bringing back splices them into the
//! profile's own text and reads the result as a profile: everything is checked in context, as a hand edit
//! would be.

use std::collections::BTreeSet;

use toml::{Table, Value};

use crate::config::ConfigError;
use crate::config::{parse_profile, write_profile};
use crate::input::{DeviceId, InputRef};
use crate::led::LedState;
use crate::profile::{ActionKind, ModeId, Profile, ProfileDevice, Switch, zone_of};

/// The archive's format, as `format` in profiles.
pub const ARCHIVE_FORMAT: i64 = 2;

/// What a profile's tables are called in the file, for the parts a parked device keeps.
const STACKS: &str = "stack";
const MODES: &str = "mode";
const MACROS: &str = "macro";
const SEQUENCES: &str = "led_sequence";
/// The user's own values its stacks use: their copy says the parked numbers are raw ([`crate::game::own`]).
const VALUES: &str = "value";
const PARTS: [&str; 5] = [STACKS, MODES, MACROS, SEQUENCES, VALUES];

/// A profile's archive: the devices parked from it, the latest first is not implied (file order).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Archive {
    pub devices: Vec<ParkedDevice>,
}

/// One removed device: when, and its parts as a profile writes them.
#[derive(Debug, Clone, PartialEq)]
pub struct ParkedDevice {
    pub device: DeviceId,
    /// As the app writes it ("2026-11-04"); shown, never read.
    pub date: String,
    /// `stack`, and the `mode`, `macro`, `led_sequence` and `value` entries its stacks use.
    parts: Table,
}

impl ParkedDevice {
    /// How many stacks it keeps (zone stacks included).
    pub fn stacks(&self) -> usize {
        self.parts
            .get(STACKS)
            .and_then(Value::as_array)
            .map_or(0, Vec::len)
    }
}

impl Archive {
    pub fn get(&self, device: DeviceId) -> Option<&ParkedDevice> {
        self.devices.iter().find(|d| d.device == device)
    }

    /// Puts a newly parked device in; one parked earlier is replaced (its stacks stay in the archive's numbered
    /// backups).
    pub fn put(&mut self, parked: ParkedDevice) {
        self.devices.retain(|d| d.device != parked.device);
        self.devices.push(parked);
    }

    pub fn take(&mut self, device: DeviceId) -> Option<ParkedDevice> {
        let i = self.devices.iter().position(|d| d.device == device)?;
        Some(self.devices.remove(i))
    }

    /// A name of the user's renamed on this PC ("Type a name" point 8, EDGE_CASES P20): every place a
    /// parked stack names it (`{ game = …, state = …, is = … }`, `value`, `number`) takes `new`, a state's words by `words`
    /// (old word, new word; a word removed stays, shown missing when brought back). Whether anything changed; refused,
    /// nothing changed, when a word removed that a parked stack reads would take another's place.
    pub fn rename_typed(
        &mut self,
        signature: &str,
        old: &str,
        new: &str,
        words: &[(String, String)],
    ) -> Result<bool, crate::game::TypedClash> {
        // A parked stack already reading the new name: bringing it back would make two inputs one.
        if new != old && self.reads_typed(signature, new) {
            return Err(crate::game::TypedClash::Parked);
        }
        // A word a parked stack reads, not renamed itself, that another word is renamed onto (a word removed, its name
        // taken): refused as a profile refuses it, never two words made one.
        let mut read = Vec::new();
        self.each_ref(signature, old, &mut |t, key| {
            if key == "state"
                && let Some(is) = t.get("is").and_then(Value::as_str)
            {
                read.push(is.to_string());
            }
        });
        // `from` exactly, as the rename below finds it (a word the stack reads is the definition's own spelling); `to`
        // case aside, as a clash between two words is (two rules, on purpose).
        if let Some(w) = read.iter().find(|w| {
            !words.iter().any(|(from, _)| from == *w)
                && words.iter().any(|(_, to)| to.eq_ignore_ascii_case(w))
        }) {
            return Err(crate::game::TypedClash::Word(w.clone()));
        }
        let mut changed = false;
        self.each_ref(signature, old, &mut |t, key| {
            if old != new {
                t.insert(key.into(), Value::String(new.into()));
                changed = true;
            }
            if key == "state"
                && let Some(Value::String(is)) = t.get_mut("is")
                && let Some((_, to)) = words.iter().find(|(from, _)| from == is)
                && to != is
            {
                *is = to.clone();
                changed = true;
            }
        });
        Ok(changed)
    }

    /// Whether a parked stack names `name` of `signature`'s game: "Read by" counts its profile too (the bin's question
    /// asks first). Read only, nothing cloned: the device view asks it per name and profile.
    pub fn reads_typed(&self, signature: &str, name: &str) -> bool {
        fn names(v: &Value, signature: &str, name: &str) -> bool {
            match v {
                Value::Table(t) => {
                    (t.get("game").and_then(Value::as_str) == Some(signature)
                        && (names_in(t).iter())
                            .any(|k| t.get(*k).and_then(Value::as_str) == Some(name)))
                        || t.iter().any(|(_, x)| names(x, signature, name))
                }
                Value::Array(a) => a.iter().any(|x| names(x, signature, name)),
                _ => false,
            }
        }
        (self.devices.iter())
            .flat_map(|d| d.parts.iter())
            .any(|(_, v)| names(v, signature, name))
    }

    /// The parked devices with a stack using a control of `signature`'s game ([`crate::profile::Profile::control_uses`]): what
    /// it sends by the event (`name`) or the add-on's key (`command`), an axis by its key.
    pub fn control_uses(
        &self,
        signature: &str,
        control: &crate::game::controls::ControlId,
    ) -> Vec<DeviceId> {
        fn uses(v: &Value, signature: &str, c: &crate::game::controls::ControlId) -> bool {
            match v {
                Value::Table(t) => {
                    let at = |k: &str| t.get(k).and_then(Value::as_str);
                    (at("game") == Some(signature)
                        && (at("name").is_some_and(|n| c.is_event(n))
                            || at("command").is_some_and(|k| c.is_command_key(k))
                            || at("game_axis").is_some_and(|k| c.is_axis_key(k))))
                        || t.iter().any(|(_, x)| uses(x, signature, c))
                }
                Value::Array(a) => a.iter().any(|x| uses(x, signature, c)),
                _ => false,
            }
        }
        (self.devices.iter())
            .filter(|d| d.parts.iter().any(|(_, v)| uses(v, signature, control)))
            .map(|d| d.device)
            .collect()
    }

    /// Calls `f` on every place a parked part names `old` of `signature`'s game (`{ game = …, state = old, … }`, `value`,
    /// `number`), with the key naming it.
    fn each_ref(&mut self, signature: &str, old: &str, f: &mut impl FnMut(&mut Table, &str)) {
        fn walk(v: &mut Value, signature: &str, old: &str, f: &mut impl FnMut(&mut Table, &str)) {
            match v {
                Value::Table(t) => {
                    if t.get("game").and_then(Value::as_str) == Some(signature)
                        && let Some(key) = (names_in(t).iter().copied())
                            .find(|k| t.get(*k).and_then(Value::as_str) == Some(old))
                    {
                        f(t, key);
                    }
                    for (_, x) in t.iter_mut() {
                        walk(x, signature, old, f);
                    }
                }
                Value::Array(a) => {
                    for x in a {
                        walk(x, signature, old, f);
                    }
                }
                _ => {}
            }
        }
        for d in &mut self.devices {
            for (_, v) in d.parts.iter_mut() {
                walk(v, signature, old, f);
            }
        }
    }
}

/// Where a parked table names a name of the user's: what it reads, or a command it sends. Not one with a number, nor a
/// value's settings: a value of the user's own ([`crate::game::own`]), which may share its name with one that's read.
fn names_in(t: &Table) -> &'static [&'static str] {
    let own = ["set", "hold", "step", "for"]
        .iter()
        .any(|k| t.contains_key(*k));
    match own {
        true => &["state", "value", "number"],
        false => &["state", "value", "number", "name"],
    }
}

pub fn parse_archive(text: &str) -> Result<Archive, ConfigError> {
    let mut table: Table = toml::from_str(text).map_err(ConfigError::Syntax)?;
    let bad = |why: String| ConfigError::Invalid(vec![why]);
    match table.get("format").and_then(Value::as_integer) {
        Some(ARCHIVE_FORMAT) => {}
        // From before the default times: its parts go back into a profile that says what's at the default.
        Some(1) => crate::config::old_times::at_the_default(&mut table),
        _ => return Err(bad(format!("needs `format = {ARCHIVE_FORMAT}`"))),
    }
    let mut devices = Vec::new();
    for (i, entry) in table
        .get("parked")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        let at = format!("parked device {}", i + 1);
        let entry = entry
            .as_table()
            .ok_or_else(|| bad(format!("{at}: not a table")))?;
        let device = entry
            .get("device")
            .and_then(Value::as_str)
            .and_then(|s| uuid::Uuid::parse_str(s).ok())
            .map(DeviceId)
            .ok_or_else(|| bad(format!("{at}: needs `device` (its ID)")))?;
        let date = entry
            .get("date")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let mut parts = Table::new();
        for (key, value) in entry {
            match key.as_str() {
                "device" | "date" => {}
                k if PARTS.contains(&k) && value.is_array() => {
                    parts.insert(key.clone(), value.clone());
                }
                k => return Err(bad(format!("{at}: unknown `{k}`"))),
            }
        }
        devices.push(ParkedDevice {
            device,
            date,
            parts,
        });
    }
    Ok(Archive { devices })
}

/// The archive as a file, each part in a profile's own shape (`[[parked.stack]]`, `[[parked.stack.action]]`,
/// inline tables), so it reads like the profile it came from.
pub fn write_archive(archive: &Archive) -> String {
    let mut out = format!(
        "# The stacks of devices removed from the profile next to this file, kept to bring them back.\n\
         # Written by SideStick: a profile's tables, under `[[parked]]`.\n\nformat = {ARCHIVE_FORMAT}\n"
    );
    for d in &archive.devices {
        out += &format!(
            "\n[[parked]]\ndevice = {}\ndate = {}\n",
            inline(&Value::String(d.device.0.to_string())),
            inline(&Value::String(d.date.clone()))
        );
        for key in PARTS {
            for entry in d
                .parts
                .get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some(t) = entry.as_table() {
                    write_table(&mut out, &format!("parked.{key}"), t);
                }
            }
        }
    }
    out
}

/// `[[path]]`, its values, then its actions as `[[path.action]]` (the only tables a profile writes as headers
/// below a stack).
fn write_table(out: &mut String, path: &str, table: &Table) {
    *out += &format!("\n[[{path}]]\n");
    // `from` first, as a profile writes it.
    let mut keys: Vec<&String> = table.keys().filter(|k| *k != "action").collect();
    keys.sort_by_key(|k| (k.as_str() != "from", k.as_str() != "name"));
    for k in keys {
        *out += &format!("{} = {}\n", key(k), inline(&table[k.as_str()]));
    }
    for action in table
        .get("action")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(t) = action.as_table() {
            write_table(out, &format!("{path}.action"), t);
        }
    }
}

fn key(k: &str) -> String {
    let bare = !k.is_empty()
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if bare {
        k.to_string()
    } else {
        inline(&Value::String(k.to_string()))
    }
}

/// A value on one line: `{ device = "…", axis = "y" }`, `[50, 100]`.
fn inline(v: &Value) -> String {
    match v {
        Value::Array(list) => {
            let items: Vec<String> = list.iter().map(inline).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Table(t) => {
            let items: Vec<String> = t
                .iter()
                .map(|(k, v)| format!("{} = {}", key(k), inline(v)))
                .collect();
            if items.is_empty() {
                "{}".into()
            } else {
                format!("{{ {} }}", items.join(", "))
            }
        }
        other => other.to_string(),
    }
}

/// The zones only `device` defines: they leave with it.
fn leaving(profile: &Profile, device: DeviceId) -> BTreeSet<usize> {
    let mut defined_here = BTreeSet::new();
    let mut defined_elsewhere = BTreeSet::new();
    for stack in &profile.stacks {
        for action in &stack.actions {
            if let ActionKind::Zone(z) = &action.kind {
                if stack.input.device == device {
                    defined_here.insert(z.zone);
                } else {
                    defined_elsewhere.insert(z.zone);
                }
            }
        }
    }
    defined_here
        .difference(&defined_elsewhere)
        .copied()
        .collect()
}

fn parked_stack(device: DeviceId, leaving: &BTreeSet<usize>, s: &crate::profile::Stack) -> bool {
    s.input.device == device || zone_of(s.input).is_some_and(|z| leaving.contains(&z))
}

/// The profile without the device, and what's parked: its stacks in every mode, and the stacks of the zones
/// only it defines. What reads it from elsewhere (a condition, a merge, an LED action) stays: false, still or
/// dark while it's away (C5). Never refused: a condition reading a zone that leaves is broken (P16, C13; the GUI asks first, with
/// [`crate::go::newly_broken`]).
pub fn park(profile: &Profile, device: DeviceId, date: &str) -> (Profile, ParkedDevice) {
    let leaving = leaving(profile, device);
    let (parked, kept): (Vec<_>, Vec<_>) = profile
        .stacks
        .iter()
        .cloned()
        .partition(|s| parked_stack(device, &leaving, s));
    let mut rest = profile.clone();
    rest.stacks = kept;
    rest.device_list.retain(|d| d.id != device);
    // The leaving zones' names go (highest first: each renumbers those after it), breaking what reads them.
    for &z in leaving.iter().rev() {
        rest.drop_zone_if_unused(z);
    }

    let mut mini = profile.clone();
    mini.stacks = parked;
    mini.device_list.clear();
    let written: Table = toml::from_str(&write_profile(&mini)).unwrap_or_default();
    let (modes, macros, sequences) = used(&mini);
    let mut parts = Table::new();
    let keep = |key: &str, names: &BTreeSet<String>| -> Option<Value> {
        let list: Vec<Value> = written
            .get(key)?
            .as_array()?
            .iter()
            .filter(|v| name_of(v).is_some_and(|n| names.contains(&n.to_lowercase())))
            .cloned()
            .collect();
        (!list.is_empty()).then_some(Value::Array(list))
    };
    if let Some(stacks) = written.get(STACKS) {
        parts.insert(STACKS.into(), stacks.clone());
    }
    // Written for those the parked stacks use only.
    if let Some(values) = written.get(VALUES) {
        parts.insert(VALUES.into(), values.clone());
    }
    for (key, names) in [(MODES, &modes), (MACROS, &macros), (SEQUENCES, &sequences)] {
        if let Some(list) = keep(key, names) {
            parts.insert(key.into(), list);
        }
    }
    (
        rest,
        ParkedDevice {
            device,
            date: date.to_string(),
            parts,
        },
    )
}

/// The axes moved by steps that are the device's own, by their places: every button that moves them is on it. One with a button on
/// another device is the profile's.
pub fn own_axes(profile: &Profile, device: DeviceId) -> Vec<usize> {
    (profile.stepped.iter().enumerate())
        .filter(|(_, a)| a.buttons().all(|b| b.device == device))
        .map(|(i, _)| i)
        .collect()
}

/// "Add without them": the device back in the profile with nothing it had there. Its own axes go as "Delete…" takes them, with their
/// stacks and the merges reading them; a saturation or a trim they moved stays on its axis, moved by nothing. They were still there,
/// so that bringing the device back finds what they move.
pub fn start_afresh(profile: &Profile, device: DeviceId) -> Profile {
    let mut p = profile.clone();
    // The last first: each one gone renumbers those after it.
    for i in own_axes(profile, device).into_iter().rev() {
        // Its place was just looked up.
        let _ = p.delete_stepped(i);
    }
    if !p.device_list.iter().any(|d| d.id == device) {
        p.device_list.push(ProfileDevice {
            id: device,
            optional: false,
            mapped_by_hand: false,
        });
    }
    p
}

/// How many times the profile reads a device from elsewhere than its own stacks: conditions, merge sources, stepped axes, what
/// moves a saturation or a trim, LED actions, mode LED colors and what its screens show. For a removed device's card: they're off (false, still, dark) while it's out.
pub fn read_elsewhere(profile: &Profile, device: DeviceId) -> usize {
    let elsewhere = profile.stacks.iter().filter(|s| s.input.device != device);
    let conditions = elsewhere
        .clone()
        .flat_map(|s| std::iter::once(&s.when).chain(s.actions.iter().map(|a| &a.when)))
        .flat_map(|w| &w.list)
        .filter(|c| c.input.input().is_some_and(|i| i.device == device))
        .count();
    let leds = elsewhere
        .flat_map(|s| &s.actions)
        .filter(|a| a.kind.led_targets().any(|t| t.device() == Some(device)))
        .count();
    let merges = profile
        .merges
        .iter()
        .flat_map(|m| m.from)
        .filter(|i| i.device == device)
        .count();
    let stepped = (profile.stepped.iter())
        .flat_map(crate::stepped::SteppedAxis::buttons)
        .filter(|i| i.device == device)
        .count();
    let mode_leds = profile
        .mode_leds
        .iter()
        .filter(|l| l.target.device() == Some(device))
        .count();
    let movers = (profile.stacks.iter().filter(|s| s.input.device != device))
        .flat_map(|s| &s.actions)
        .filter_map(|a| crate::modifier::Modifier::of(a)?.by)
        .filter(|by| by.device == device)
        .count();
    let screens = (profile.screens())
        .filter(|&(s, _, x)| {
            profile.stacks[s].input.device != device && x.on.is_some_and(|on| on.device == device)
        })
        .count();
    conditions + leds + merges + stepped + movers + mode_leds + screens
}

/// The modes (with their parents), macros and LED sequences a profile's stacks use, lower-cased.
fn used(profile: &Profile) -> (BTreeSet<String>, BTreeSet<String>, BTreeSet<String>) {
    let mut modes: BTreeSet<ModeId> = BTreeSet::new();
    // Macros travel in their actions now (O): none to bring back by name (an older parked file's list still reads).
    let macros = BTreeSet::new();
    let mut sequences = BTreeSet::new();
    let mut sequence = |s: &LedState| {
        if let LedState::Sequence(seq) = s {
            sequences.insert(seq.name.to_lowercase());
        }
    };
    for stack in &profile.stacks {
        modes.insert(stack.mode);
        for action in &stack.actions {
            match &action.kind {
                ActionKind::Switch(Switch::Hard(m) | Switch::Temporary(m) | Switch::Toggle(m)) => {
                    modes.insert(*m);
                }
                kind => kind.led_shows().for_each(&mut sequence),
            }
        }
        // The lights' sequences too (DESIGN.md "A condition's light").
        for line in stack.lights().flatten() {
            if let crate::profile::LedLine::Show { show, .. } = line {
                sequence(show);
            }
        }
    }
    // Their parents, which come back with them.
    let mut todo: Vec<ModeId> = modes.iter().copied().collect();
    while let Some(m) = todo.pop() {
        if let Some(mode) = m.0.checked_sub(1).and_then(|i| profile.modes.get(i))
            && modes.insert(mode.parent)
        {
            todo.push(mode.parent);
        }
    }
    modes.remove(&ModeId::DEFAULT);
    // A recreated mode brings its LED colors, and the sequences they show.
    for led in profile.mode_leds.iter().filter(|l| modes.contains(&l.mode)) {
        sequence(&led.show);
    }
    let modes = modes
        .iter()
        .map(|&m| profile.mode_name(m).to_lowercase())
        .collect();
    (modes, macros, sequences)
}

fn name_of(v: &Value) -> Option<&str> {
    v.get("name")?.as_str()
}

/// A parked stack on an input (in a mode) that got a new stack meanwhile: bringing back asks which to keep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clash {
    /// The input, as in the profile brought back ([`crate::profile::zone_of`] for a zone's).
    pub input: InputRef,
    /// The zone's name for a zone's stack.
    pub zone: Option<String>,
    /// The mode, None for the default one.
    pub mode: Option<String>,
}

/// What bringing a device back would do, for the question ("bring back its N parked stacks?").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub stacks: usize,
    /// Asked per input: keep the new stack, or take the parked one.
    pub clashes: Vec<Clash>,
    /// Modes, macros and LED sequences that come back with them (deleted meanwhile, P17), by name.
    pub modes: Vec<String>,
    pub macros: Vec<String>,
    pub sequences: Vec<String>,
}

/// The profile with the device and its parked stacks back, every stack of it appended, before the clashes are
/// decided; and what came back with them.
fn splice(profile: &Profile, parked: &ParkedDevice) -> Result<(Profile, Preview), ConfigError> {
    let mut table: Table = toml::from_str(&write_profile(profile)).map_err(ConfigError::Syntax)?;
    // Who a mode is: its hidden ID (a mode renamed meanwhile is still there, DESIGN.md "Identity and names").
    // Macros and LED sequences: their names.
    let identity = |key: &str, v: &Value| -> Option<String> {
        let field = if key == MODES { "id" } else { "name" };
        let who = v.get(field)?.as_str()?.to_lowercase();
        // Two games may have a value of one name.
        let game = v.get("game").and_then(Value::as_str).unwrap_or_default();
        Some(format!("{game} {who}"))
    };
    let mut back = |key: &str| -> Vec<String> {
        let mut added = Vec::new();
        let Some(list) = parked.parts.get(key).and_then(Value::as_array) else {
            return added;
        };
        let Value::Array(into) = table.entry(key).or_insert_with(|| Value::Array(Vec::new()))
        else {
            return added;
        };
        for v in list {
            let (Some(name), Some(who)) = (name_of(v), identity(key, v)) else {
                continue;
            };
            let there = into.iter().any(|x| identity(key, x) == Some(who.clone()));
            if !there {
                added.push(name.to_string());
                into.push(v.clone());
            }
        }
        added
    };
    let modes = back(MODES);
    let macros = back(MACROS);
    let sequences = back(SEQUENCES);
    back(VALUES);
    if let Some(Value::Array(stacks)) = parked.parts.get(STACKS)
        && let Value::Array(into) = table
            .entry(STACKS)
            .or_insert_with(|| Value::Array(Vec::new()))
    {
        into.extend(stacks.iter().cloned());
    }
    let mut profile = parse_profile(&toml::to_string(&table).unwrap_or_default())?;
    if !profile.device_list.iter().any(|d| d.id == parked.device) {
        profile.device_list.push(ProfileDevice {
            id: parked.device,
            optional: false,
            mapped_by_hand: false,
        });
    }
    let first_parked = profile.stacks.len() - parked.stacks();
    let clashes = clashing(&profile, first_parked)
        .into_iter()
        .map(|i| {
            let s = &profile.stacks[i];
            Clash {
                input: s.input,
                zone: zone_of(s.input).map(|z| profile.zones[z].name.clone()),
                mode: (s.mode != ModeId::DEFAULT).then(|| profile.mode_name(s.mode).to_string()),
            }
        })
        .collect();
    let preview = Preview {
        stacks: parked.stacks(),
        clashes,
        modes,
        macros,
        sequences,
    };
    Ok((profile, preview))
}

/// The parked stacks (from `first_parked` on) whose input and mode an earlier stack has too.
fn clashing(profile: &Profile, first_parked: usize) -> Vec<usize> {
    (first_parked..profile.stacks.len())
        .filter(|&i| {
            let p = &profile.stacks[i];
            profile.stacks[..first_parked]
                .iter()
                .any(|s| s.input == p.input && s.mode == p.mode)
        })
        .collect()
}

/// What bringing the device back would do, or why it can't (the profile it would make doesn't read: e.g. a
/// zone the parked stacks read was removed meanwhile).
pub fn preview(profile: &Profile, parked: &ParkedDevice) -> Result<Preview, ConfigError> {
    splice(profile, parked).map(|(_, p)| p)
}

/// The profile with the device back: its parked stacks, and the modes, macros and LED sequences deleted
/// meanwhile. `take_parked[i]` decides the `i`-th of [`Preview::clashes`]: the parked stack replaces the new one,
/// or (false, and for any missing) the new one stays and the parked one is dropped.
pub fn bring_back(
    profile: &Profile,
    parked: &ParkedDevice,
    take_parked: &[bool],
) -> Result<Profile, ConfigError> {
    let (mut back, _) = splice(profile, parked)?;
    let first_parked = back.stacks.len() - parked.stacks();
    let clashes = clashing(&back, first_parked);
    let mut drop = vec![false; back.stacks.len()];
    for (n, &i) in clashes.iter().enumerate() {
        if take_parked.get(n).copied().unwrap_or(false) {
            let (input, mode) = (back.stacks[i].input, back.stacks[i].mode);
            for (j, s) in back.stacks[..first_parked].iter().enumerate() {
                if s.input == input && s.mode == mode {
                    drop[j] = true;
                }
            }
        } else {
            drop[i] = true;
        }
    }
    let mut i = 0;
    back.stacks.retain(|_| {
        i += 1;
        !drop[i - 1]
    });
    // A parked stack dropped for a new one takes the stacks of the zones only it defined.
    let defined: BTreeSet<usize> = back
        .stacks
        .iter()
        .flat_map(|s| &s.actions)
        .filter_map(|a| match &a.kind {
            ActionKind::Zone(z) => Some(z.zone),
            _ => None,
        })
        .collect();
    back.stacks
        .retain(|s| zone_of(s.input).is_none_or(|z| defined.contains(&z)));
    // Read again: a condition may still read a zone defined nowhere now.
    parse_profile(&write_profile(&back))
}

#[cfg(test)]
mod tests;
