//! Profile files: `[profile]`, then one `[[stack]]` per input with its `[[stack.action]]`s, and their
//! conditions (`when` / `when_any`).

mod actions;
mod convert;
mod ids;

/// An LED group's ID as a profile reads it ("g1"; never "g0" or "g+3"), for the bindings' groups too.
pub(in crate::config) fn parse_group_id(text: &str) -> Result<crate::profile::ItemId, String> {
    ids::parse_id(ids::Kind::Group, text)
}
mod macros;
// Temporary: see its first line.
mod old_screen;
mod outline;
mod setups;
mod write;

#[cfg(test)]
mod tests;

use serde::Deserialize;
use toml::Value;
use uuid::Uuid;

use super::file_time::FileTime;
use super::{ConfigError, FileAxis, read_profile_file};
use crate::led_preset::LedPreset;
use crate::preset::Preset;
use crate::profile::Profile;
use crate::times::Period;

use convert::convert;
pub use outline::{Outline, profile_outline};
use setups::axis_setup;
pub use write::{
    write_led_preset, write_macro_preset, write_preset, write_profile, write_saturation_preset,
    write_signal,
};

pub fn parse_profile(text: &str) -> Result<Profile, ConfigError> {
    parse_profile_seeded(text, &[])
}

/// A profile as [`parse_profile`] reads it, each game it reads numbered from its seed first: the GUI's
/// copy, its game inputs in their add-on's list order (`addon.toml`), the same whatever order the file names them
/// in, so a save (which reads the file back) never renumbers what the view shows. The engine's copy is read the same way (one
/// numbering); only what the profile reads is fed ([`crate::profile::Profile::game_reads`]).
pub fn parse_profile_seeded(
    text: &str,
    seeds: &[crate::game::GameInputs],
) -> Result<Profile, ConfigError> {
    let file: FileProfile = read_profile_file(text)?;
    let mut problems = Vec::new();
    let profile = convert(file, &mut problems, seeds);
    // Model checks number stacks and actions by position, which only matches the file once nothing was left
    // out by the conversion.
    if problems.is_empty() {
        problems.extend(profile.validate().iter().map(ToString::to_string));
    }
    if problems.is_empty() {
        Ok(profile)
    } else {
        Err(ConfigError::Invalid(problems))
    }
}

/// A preset file: `format`, then `[preset]` with its `name` and the axis settings of an action (range,
/// deadzone, curve, invert, limit, smoothing), nothing else.
pub fn parse_preset(text: &str) -> Result<Preset, ConfigError> {
    let file: FilePresetFile = read_profile_file(text)?;
    let p = file.preset;
    if p.name.trim().is_empty() {
        return Err(ConfigError::Invalid(vec!["a preset needs a name".into()]));
    }
    let as_action = FileAction {
        range: p.range,
        deadzone: p.deadzone,
        curve: p.curve,
        invert: p.invert,
        limit: p.limit,
        smoothing: p.smoothing,
        smoothing_ms: p.smoothing_ms,
        ..FileAction::default()
    };
    let setup = axis_setup(&as_action).map_err(|e| ConfigError::Invalid(vec![e]))?;
    Ok(Preset {
        id: p.id.unwrap_or_default(),
        name: p.name,
        setup,
    })
}

/// An LED preset file: `format`, then `[led_preset]` with its `name`, `leds`, `leds_off` and `toggle`. Its targets name
/// the device's own LEDs and groups (a group by the device's ID for it): it isn't any profile's.
pub fn parse_led_preset(text: &str) -> Result<LedPreset, ConfigError> {
    let file: FileLedPresetFile = read_profile_file(text)?;
    let p = file.led_preset;
    let invalid = |e: String| ConfigError::Invalid(vec![e]);
    if p.name.trim().is_empty() {
        return Err(invalid("an LED preset needs a name".into()));
    }
    if (p.leds.iter().chain(&p.leds_off)).any(|l| l.sequence.is_some()) {
        return Err(invalid(
            "an LED preset is any profile's: no `sequence` (a profile's), its lines and waits say it".into(),
        ));
    }
    let none = std::collections::BTreeSet::new();
    let groups = actions::LedGroups {
        list: &[],
        own: &none,
        all_leds: false,
    };
    let lines = actions::led_lines(&p.leds, &[], groups).map_err(invalid)?;
    let off = actions::led_lines(&p.leds_off, &[], groups).map_err(invalid)?;
    if !(lines.iter().chain(&off)).any(|l| !l.targets().is_empty()) {
        return Err(invalid(
            "an LED preset needs at least one line with its `targets`".into(),
        ));
    }
    Ok(LedPreset {
        id: p.id.unwrap_or_default(),
        name: p.name.trim().to_string(),
        lines,
        off,
        toggle: p.toggle,
        on_press: p.on_press,
    })
}

/// An app signal's file (DESIGN.md "The LED canvas", point 17): `format`, then `[signal]` with which one and its
/// `leds`. Its targets name the device's own LEDs and groups, or "All LEDs" (`{ all = true }`).
pub fn parse_signal(
    text: &str,
) -> Result<(crate::signal::AppSignal, Vec<crate::profile::LedLine>), ConfigError> {
    let file: FileSignalFile = read_profile_file(text)?;
    let s = file.signal;
    let invalid = |e: String| ConfigError::Invalid(vec![e]);
    let signal = crate::signal::AppSignal::from_key(&s.signal)
        .ok_or_else(|| invalid(format!("no app signal called \"{}\"", s.signal)))?;
    if s.leds.iter().any(|l| l.sequence.is_some()) {
        return Err(invalid(
            "an app signal is no profile's: no `sequence`, its lines and waits say it".into(),
        ));
    }
    let none = std::collections::BTreeSet::new();
    let groups = actions::LedGroups {
        list: &[],
        own: &none,
        all_leds: true,
    };
    let lines = actions::led_lines(&s.leds, &[], groups).map_err(invalid)?;
    if !lines.iter().any(|l| !l.targets().is_empty()) {
        return Err(invalid(
            "an app signal needs at least one line with its `targets`".into(),
        ));
    }
    Ok((signal, lines))
}

// ---- File layout ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileProfile {
    #[allow(dead_code)] // read by the version check
    format: u32,
    profile: FileHeader,
    #[serde(default)]
    device: Vec<FileDevice>,
    #[serde(default)]
    game: Vec<FileGame>,
    #[serde(default)]
    mode: Vec<FileMode>,
    /// The game states' configs (IDEAS.md "The game state layer"), in their order: their priority.
    #[serde(default)]
    game_state: Vec<FileGameState>,
    #[serde(default, rename = "macro")]
    macros: Vec<FileMacro>,
    #[serde(default, rename = "led_sequence")]
    led_sequences: Vec<FileLedSequence>,
    #[serde(default, rename = "led_group")]
    led_groups: Vec<FileLedGroup>,
    #[serde(default, rename = "merge")]
    merges: Vec<FileMerge>,
    #[serde(default, rename = "stepped_axis")]
    stepped: Vec<FileStepped>,
    #[serde(default, rename = "shared_condition")]
    shared: Vec<FileShared>,
    /// The names of the user's it reads ("Type a name"), their definitions carried for another PC (point 5).
    #[serde(default)]
    typed: Vec<crate::config::typed::FileTyped>,
    /// The user's own values it uses, with their settings: their numbers in it are raw ([`crate::game::own`]).
    #[serde(default)]
    value: Vec<crate::config::own::FileOwn>,
    #[serde(default)]
    stack: Vec<FileStack>,
}

/// `[[led_group]]`: named LEDs of one device (DESIGN.md "The LED canvas", point 5): `id = "g3"`, `name`, `device`,
/// `leds = ["onboard:1", …]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileLedGroup {
    id: String,
    name: String,
    device: Uuid,
    #[serde(default)]
    leds: Vec<String>,
    /// The device group it was copied from.
    copied_from: Option<String>,
}

/// `[[led_sequence]]`: a name and its steps (LED step 4): `{ color = "red", blink_ms = 300, ms = 4000 }`, …,
/// the last one without `ms` (it stays).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileLedSequence {
    name: String,
    #[serde(default)]
    steps: Vec<FileLedStep>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileLedStep {
    color: String,
    blink: Option<FileBlink>,
    blink_ms: Option<u64>,
    blink_off: Option<String>,
    ms: Option<u64>,
}

/// `[[macro]]`: a name and its steps.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileMacro {
    #[serde(default)]
    id: Option<Uuid>,
    name: String,
    #[serde(default)]
    steps: Vec<FileStep>,
}

/// `[[shared_condition]]`: a preset's condition shared in the profile (DESIGN.md "A preset's condition, shared in a
/// profile"): `id = "c5"`, `preset = { id = "…", name = "Precision" }` (left out once the preset is deleted), `when` or `when_any`. Its
/// actions say `shared_condition = "c5"`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileShared {
    id: String,
    preset: Option<FileLink>,
    #[serde(default)]
    when: Vec<FileCondition>,
    #[serde(default)]
    when_any: Vec<FileCondition>,
    /// Its light (DESIGN.md "A condition's light"): lines as an LED action's `leds`.
    light: Option<Vec<FileLedLine>>,
    /// Or its light linked to an LED preset (`{ id = "…", name = "…" }`): its lines are the preset's, mounted at load.
    light_preset: Option<FileLink>,
    /// The LED preset its light used before that preset was deleted (its own copy since).
    light_was_preset: Option<String>,
}

/// `[[merge]]`: two axes into one virtual axis (T2): `id`, `name`, `from = [{ device = "…", axis = "z" }, …]`,
/// `how = "max"` or `"center-split"`, `range = "one-sided"` for sources read only here, and its switch
/// where a mode says otherwise than its parent: `modes = { m2 = false }` (by the modes' IDs).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileMerge {
    id: String,
    name: String,
    from: Vec<FileInput>,
    how: FileMergeHow,
    range: Option<FileRange>,
    #[serde(default)]
    modes: std::collections::BTreeMap<String, bool>,
}

/// `[[stepped_axis]]`: an axis moved by steps (DESIGN.md "Encoder to axis"): `id = "sa5"`, `name`, `up = { device = "…",
/// button = 28 }`, `down`, `reset` (optional), `clicks = 100` from end to end, and its switch as a merge's: `modes = { m2 =
/// false }`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileStepped {
    id: String,
    name: String,
    up: FileInput,
    down: FileInput,
    reset: Option<FileInput>,
    clicks: u16,
    #[serde(default)]
    modes: std::collections::BTreeMap<String, bool>,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
enum FileMergeHow {
    /// "Both added", in a profile from before the trims: taken out as it loads (EDGE_CASES T18).
    Sum,
    Max,
    CenterSplit,
}

/// One step: a tap of a target (`{ key = "G" }`, `{ vjoy = 1, button = 3 }`, `{ mouse = "left" }`,
/// `{ device = "…", button = 5 }`, with `hold_ms`), `{ down = { … } }`, `{ up = { … } }` or `{ wait_ms = 200 }`.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct FileStep {
    key: Option<String>,
    mouse: Option<String>,
    vjoy: Option<u8>,
    device: Option<Uuid>,
    button: Option<u16>,
    /// A command to a game (`{ game = "msfs", command = "gear_toggle" }`, or `name = "GEAR_TOGGLE"` for one of the user's), as a
    /// button action's `to`. Build 11 refuses such a step, so the profile (IDEAS.md "Held commands", point 9).
    game: Option<String>,
    command: Option<String>,
    name: Option<String>,
    /// What a value does (IDEAS.md "Value commands"), one of: "Set to", "Hold at" (refused in a step) or "Step" (below 0: down),
    /// in its own unit; `wrap`: a step round the ends.
    set: Option<f64>,
    hold: Option<f64>,
    step: Option<f64>,
    wrap: Option<bool>,
    hold_ms: Option<u64>,
    wait_ms: Option<FileTime>,
    /// A wait linked to the game ([`FileWait`]). Build 11 refuses such a step, so the profile (IDEAS.md "The waits on the
    /// game", the second review's point 11).
    wait: Option<FileWait>,
    /// A wait recording made (`{ wait_ms = 340, recorded = true }`): "Use default timings" takes it away.
    recorded: Option<bool>,
    down: Option<Box<FileStep>>,
    up: Option<Box<FileStep>>,
    /// A cycle's row that sets an axis, its only step. Refused in a macro: a preset is the PC's, the axis its profile's.
    set_axis: Option<FileSetAxis>,
}

/// `repeat = "toggle"` (the default), `"held"`, or a number of runs.
#[derive(Deserialize, Clone, Copy)]
#[serde(untagged)]
enum FileRepeat {
    Stop(FileRepeatStop),
    Runs(u32),
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum FileRepeatStop {
    Toggle,
    Held,
}

/// `[[device]]`: a device the profile uses, `optional = true` if its absence shouldn't block Switch on,
/// `mapped_by_hand = true` if the user chose "Ignore" in the pre-map.
/// `[[game]]`: a game's telemetry add-on the profile uses (a member, as a device is), `optional = true` if it may be
/// missing without a red flag (IDEAS.md "Step 1, PR 3", point 5). By its signature, as its inputs name it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileGame {
    name: String,
    #[serde(default)]
    optional: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileDevice {
    id: Uuid,
    #[serde(default)]
    optional: bool,
    /// "Ignore" in the pre-map: the user maps it by hand, it doesn't light the Pre-map button again.
    #[serde(default)]
    mapped_by_hand: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileMode {
    id: String,
    name: String,
    parent: Option<String>,
    /// Its color in the GUI: a name or `#RRGGBB`.
    color: Option<String>,
    /// The LED colors this mode paints.
    #[serde(default)]
    leds: Vec<FileLed>,
}

/// A game state's config: `[[game_state]]`, a mode of its own layer, picked by the game (IDEAS.md "The game state
/// layer"). Its ID is a mode's (`"m7"`): stacks, LEDs and "mode is active" name it as they name a mode.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileGameState {
    id: String,
    name: String,
    color: Option<String>,
    /// What it's used for, a row each: `{ game = "msfs", state = "engine-type", is = "jet" }` for one value, `{ game =
    /// "msfs", is = { category = "airplane", engine-type = "turboprop" } }` for several (all of them).
    #[serde(default)]
    used_for: Vec<FileUsedFor>,
    /// The LED colors this config paints.
    #[serde(default)]
    leds: Vec<FileLed>,
}

/// One row a config is used for: a state's value (`state` and `is` a text), or several states' values together (`is`
/// a table of state = value, no `state`).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileUsedFor {
    game: String,
    state: Option<String>,
    is: FileIs,
}

/// A row's `is`: one value (with `state`) or a table of states' values.
#[derive(Deserialize)]
#[serde(untagged, expecting = "`is`: a text, or a table of states' values")]
enum FileIs {
    One(String),
    All(std::collections::BTreeMap<String, String>),
}

/// An LED color a mode (or the profile) paints: `{ device = "…", led = "onboard:1", color = "purple" }`,
/// optionally blinking; or `{ group = "g3", color = "purple" }`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileLed {
    device: Option<Uuid>,
    led: Option<String>,
    /// A group instead of an LED, by its ID.
    group: Option<String>,
    color: Option<String>,
    sequence: Option<String>,
    blink: Option<FileBlink>,
    blink_ms: Option<u64>,
    blink_off: Option<String>,
}

/// `{ hard = "m2" }`, `{ temporary = "m2" }`, `{ toggle = "m2" }` (a mode by its ID) or `"parent"`.
#[derive(Deserialize)]
#[serde(try_from = "Value")]
enum FileSwitch {
    Hard(String),
    Temporary(String),
    Toggle(String),
    Parent,
}

impl TryFrom<Value> for FileSwitch {
    type Error = String;

    fn try_from(value: Value) -> Result<Self, String> {
        const EXPECTED: &str = "switch must be { hard = \"m2\" }, { temporary = \"m2\" }, { toggle = \"m2\" } (a mode by its ID) or \"parent\"";
        match value {
            Value::String(s) if s == "parent" => Ok(Self::Parent),
            Value::Table(t) if t.len() == 1 => {
                let (kind, mode) = t.into_iter().next().ok_or(EXPECTED)?;
                let Value::String(mode) = mode else {
                    return Err(EXPECTED.into());
                };
                match kind.as_str() {
                    "hard" => Ok(Self::Hard(mode)),
                    "temporary" => Ok(Self::Temporary(mode)),
                    "toggle" => Ok(Self::Toggle(mode)),
                    _ => Err(EXPECTED.into()),
                }
            }
            _ => Err(EXPECTED.into()),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileHeader {
    name: String,
    #[serde(default)]
    executables: Vec<String>,
    start_mode: Option<String>,
    /// The next hidden ID the app gives (Z11 a); past every ID in the file when left out.
    next_id: Option<u32>,
    /// The devices whose LED groups are this profile's own copy (`[[led_group]]`); the others use the device's.
    #[serde(default)]
    own_led_groups: Vec<Uuid>,
    /// The default mode's LED colors: the profile's own scheme, over the device baseline.
    #[serde(default)]
    leds: Vec<FileLed>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileStack {
    from: FileInput,
    mode: Option<String>,
    #[serde(default)]
    when: Vec<FileCondition>,
    #[serde(default)]
    when_any: Vec<FileCondition>,
    /// The light of its conditions (DESIGN.md "A condition's light").
    light: Option<Vec<FileLedLine>>,
    light_preset: Option<FileLink>,
    light_was_preset: Option<String>,
    #[serde(default)]
    action: Vec<FileAction>,
}

/// `{ device = "…", button = 3 }` (held), `{ zone = "z3" }` (the axis in that zone), `{ device = "…", hat = 1,
/// direction = "up" }`, with `not = true`. Never an axis range (zones only).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileCondition {
    device: Option<Uuid>,
    zone: Option<String>,
    axis: Option<FileAxis>,
    button: Option<u16>,
    hat: Option<u8>,
    direction: Option<FileHatDirection>,
    #[serde(default)]
    not: bool,
    /// The name a broken condition's zone last had (C14), written with its ID.
    was: Option<String>,
    /// A game device's state value: `{ game = "star-citizen", state = "gear", is = "deployed" }` ([`crate::game`]).
    game: Option<String>,
    value: Option<String>,
    state: Option<String>,
    is: Option<String>,
    number: Option<String>,
    /// Read only to refuse them with a message saying what to do instead (a zone): files from before zones only.
    #[serde(rename = "in")]
    range: Option<Value>,
    merge: Option<Value>,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum FileHatDirection {
    Up,
    Right,
    Down,
    Left,
}

impl From<FileHatDirection> for crate::condition::HatDirection {
    fn from(d: FileHatDirection) -> Self {
        match d {
            FileHatDirection::Up => Self::Up,
            FileHatDirection::Right => Self::Right,
            FileHatDirection::Down => Self::Down,
            FileHatDirection::Left => Self::Left,
        }
    }
}

/// `zone = { id = "z3", name = "Afterburner", in = [80, 100] }`, in %: 0 … 100 % of travel on a one-sided axis, -100 … 0 … 100
/// on a centered one (Z2).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
/// On a game number: `zone = { id = "z4", name = "Fast", at_least = 250, unit = "knots", margin = 5 }` (`at_most` for
/// the other end, either or both; `margin` left out: the add-on's default).
struct FileZone {
    id: String,
    name: String,
    #[serde(rename = "in")]
    limits: Option<[f64; 2]>,
    at_least: Option<f64>,
    at_most: Option<f64>,
    unit: Option<String>,
    margin: Option<f64>,
    /// For an axis with no axis action to say it's one-sided.
    range: Option<FileRange>,
}

/// `{ device = "…", axis = "x" }`, or `{ zone = "z3" }`, or `{ merge = "mg4" }`, or `{ stepped_axis = "sa5" }` (by their IDs).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileInput {
    device: Option<Uuid>,
    zone: Option<String>,
    merge: Option<String>,
    stepped_axis: Option<String>,
    axis: Option<FileAxis>,
    button: Option<u16>,
    hat: Option<u8>,
    /// A game device's input, by name ([`crate::game`]).
    game: Option<String>,
    value: Option<String>,
    state: Option<String>,
    is: Option<String>,
    number: Option<String>,
}

/// An axis output: `{ vjoy = 1, axis = "x" }` or `{ game = "msfs", game_axis = "throttle" }`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileAxisOutput {
    vjoy: Option<u8>,
    axis: Option<FileAxis>,
    game: Option<String>,
    game_axis: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileTarget {
    vjoy: Option<u8>,
    /// A command sent to a game through its add-on: `{ game = "msfs", command = "gear_toggle" }` (alone in `to`).
    game: Option<String>,
    command: Option<String>,
    /// Or a command of the user's, by the game's own name: `{ game = "msfs", name = "GEAR_TOGGLE" }` (one of their names
    /// that sends, `sends = "event"`).
    name: Option<String>,
    /// Or a game's axis an axis action drives: `{ game = "msfs", game_axis = "throttle" }` (alone in `to`).
    game_axis: Option<String>,
    /// What a value does (IDEAS.md "Value commands"), one of: "Set to", "Hold at" (an action's only) or "Step" (below 0: down),
    /// in its own unit; `wrap`: a step round the ends.
    set: Option<f64>,
    hold: Option<f64>,
    /// "Let go, then": where a `hold` lets go, a value of the user's own only.
    then: Option<f64>,
    step: Option<f64>,
    wrap: Option<bool>,
    axis: Option<FileAxis>,
    button: Option<u16>,
    hat: Option<u8>,
    /// A key or a combination: `"F1"`, `"LCtrl+F1"`.
    key: Option<String>,
    /// A mouse button or a wheel step: `"left"`, `"wheel-up"`.
    mouse: Option<String>,
    /// A macro, by its name.
    #[serde(rename = "macro")]
    macro_name: Option<String>,
    /// An LED: its device, the LED (`"onboard:3"`), its color while on and, optionally, when off.
    device: Option<Uuid>,
    led: Option<String>,
    /// Or a group of LEDs, by its ID (`"g3"`).
    group: Option<String>,
    /// Or a list of LEDs and groups, on one device or several: `targets = [{ device = "…", led =
    /// "onboard:3" }, { device = "…", group = "g3" }]`. Written for more than one; one is written as above.
    targets: Option<Vec<FileLedRef>>,
    color: Option<String>,
    off: Option<String>,
    /// An LED sequence instead of a color, and for when it's off (by their names).
    sequence: Option<String>,
    off_sequence: Option<String>,
}

/// One target of an LED action's list: `{ device = "…", led = "onboard:3" }` or `{ device = "…", group = "g3" }`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FileLedRef {
    device: Option<Uuid>,
    led: Option<String>,
    group: Option<String>,
    /// "All LEDs" (`all = true`): app signals only.
    all: Option<bool>,
    /// "This key" (`this_key = true`): the key a Screen shows on; in any other light, its input's own light. Or a part of
    /// it: `this_key = "data"`, `"ring"`.
    this_key: Option<toml::Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FilePresetFile {
    #[allow(dead_code)] // read by the version check
    format: u32,
    preset: FilePreset,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FilePreset {
    #[serde(default)]
    id: Option<Uuid>,
    name: String,
    range: Option<FileRange>,
    deadzone: Option<FileDeadzone>,
    curve: Option<FileCurve>,
    invert: Option<bool>,
    limit: Option<FileLimit>,
    smoothing: Option<bool>,
    smoothing_ms: Option<u64>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct FileAction {
    to: Option<FileTarget>,
    switch: Option<FileSwitch>,
    /// A game command's: when it goes out, `"on"` (the default) or `"on-and-off"`.
    send: Option<String>,
    enabled: Option<bool>,
    #[serde(default)]
    when: Vec<FileCondition>,
    #[serde(default)]
    when_any: Vec<FileCondition>,
    /// The light of its own conditions (DESIGN.md "A condition's light"); a linked action's is its shared condition's.
    light: Option<Vec<FileLedLine>>,
    /// Its light linked to an LED preset (not `led_preset`: that's an LED action's own link).
    light_preset: Option<FileLink>,
    light_was_preset: Option<String>,
    range: Option<FileRange>,
    deadzone: Option<FileDeadzone>,
    curve: Option<FileCurve>,
    invert: Option<bool>,
    limit: Option<FileLimit>,
    smoothing: Option<bool>,
    smoothing_ms: Option<u64>,
    preset: Option<FileLink>,
    /// The preset it used before that preset was deleted (an axis's own copy since, marked in the GUI).
    was_preset: Option<String>,
    /// Linked to a preset's shared condition, by its ID (`"c5"`): never with `when` / `when_any`.
    shared_condition: Option<String>,
    zone: Option<FileZone>,
    /// The part of its axis an axis action reads, in % (a split, T1).
    part: Option<[f64; 2]>,
    /// Repeat the macro this often (Q6), with `repeat` saying what stops it.
    repeat_ms: Option<FileTime>,
    repeat: Option<FileRepeat>,
    pulse: Option<FilePulse>,
    pulse_ms: Option<u64>,
    toggle: Option<bool>,
    /// An LED action: "On each press" (plays to its end, stays) instead of while held.
    on_press: Option<bool>,
    press: Option<FilePress>,
    press_ms: Option<u64>,
    /// An LED action blinks, one of the two default blinks.
    blink: Option<FileBlink>,
    /// An LED action blinks, this period.
    blink_ms: Option<u64>,
    /// The blink's second half: this color (default: what's under).
    blink_off: Option<String>,
    /// An LED action as lines (DESIGN.md "The LED canvas", point 16), and what it shows while off (a toggle's
    /// "Press again").
    leds: Option<Vec<FileLedLine>>,
    leds_off: Option<Vec<FileLedLine>>,
    /// Linked to an LED preset, by its ID (`{ id = "…", name = "Gear" }`; by name in older files): its lists and toggle
    /// are the preset's, mounted at load.
    led_preset: Option<FileLink>,
    /// A macro of its own (DESIGN.md "The stack editor", point 9): its steps, a group written as `down` / `up`.
    steps: Option<Vec<FileStep>>,
    /// Or linked to a macro preset, by its ID (as `led_preset`): its steps are the preset's, mounted at load.
    macro_preset: Option<FileLink>,
    /// A cycle (DESIGN.md "The cycle"): its rows, each a table of macro steps.
    rows: Option<Vec<FileCycleRow>>,
    /// The cockpit's brightness (DESIGN.md "Brightness"): `"up"` or `"down"`, a step per press.
    brightness: Option<String>,
    /// An axis moved by steps put at a place (DESIGN.md "Set an axis").
    set_axis: Option<FileSetAxis>,
    /// How strong an output of its axis is (DESIGN.md "Saturation"): the output as an axis action's `to`, `max` in %, `by` the axis
    /// that moves it, left out while nothing does.
    saturation: Option<FileAxisOutput>,
    max: Option<u8>,
    by: Option<FileInput>,
    /// Linked to a saturation preset, by its ID: `max` is the preset's, mounted at load.
    saturation_preset: Option<FileLink>,
    /// What another axis adds to an output of its axis (DESIGN.md "Trim"): as `saturation`, with `invert`.
    trim: Option<FileAxisOutput>,
    /// What a device's screen shows (DESIGN.md "The Screen action"). Beside a `saturation` or a `trim`, the key its amount shows on
    /// (DESIGN.md "A built-in screen").
    screen: Option<FileScreen>,
}

/// `screen = { on = { device = "…", button = 12 }, value = "output", name = "Trim" }`, or `text = "Lights\noff", again = { text =
/// "Lights\non", leds = [{ targets = [{ this_key = true }], color = "green" }] }`, `leds` beside `text` for the first one's light (or
/// `led_preset` for both). No `on`: not picked yet. On a strip: `on = { device = "…", strip = "left", part = "top" }, background =
/// "medium blue", stays_ms = 5000`. Its look: `icon = "airplane-landing"` beside a `text`, or `picture = "Master
/// arm-1f3a9c2e"`, the user's own, in `again` too; `look = "dial", turned = "left"` beside a `value`, `from = 0, to = 320`
/// too on a game's number.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct FileScreen {
    on: Option<FileScreenOn>,
    text: Option<String>,
    value: Option<FileScreenValue>,
    /// Beside a `text`, its name small on top.
    icon: Option<String>,
    /// The same, a picture of the user's own.
    picture: Option<String>,
    name: Option<String>,
    decimals: Option<u8>,
    /// Beside a `value`, with the side a dial is `turned` to and the two ends of a game's number.
    look: Option<FileLook>,
    turned: Option<FileTurned>,
    from: Option<f64>,
    to: Option<f64>,
    leds: Option<Vec<FileLedLine>>,
    again: Option<FileScreenAgain>,
    led_preset: Option<FileLink>,
    was_preset: Option<String>,
    background: Option<String>,
    stays_ms: Option<u64>,
    /// Of the version before its light, refused with what to do instead.
    color: Option<toml::Value>,
    blink: Option<toml::Value>,
    held: Option<toml::Value>,
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum FileLook {
    Number,
    Ring,
    Dial,
    Bar,
    Graph,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum FileTurned {
    Up,
    Right,
    Down,
    Left,
}

/// A Screen's second text and its light.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileScreenAgain {
    #[serde(default)]
    text: String,
    /// Another than the first text's.
    picture: Option<String>,
    leds: Option<Vec<FileLedLine>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileScreenOn {
    device: Uuid,
    button: Option<u16>,
    strip: Option<FileSide>,
    part: Option<FileThird>,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum FileSide {
    Left,
    Right,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum FileThird {
    Top,
    Middle,
    Bottom,
}

/// `"output"`: what the game gets. `"input"`: an axis where it is.
#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum FileScreenValue {
    Output,
    Input,
}

impl FileAction {
    fn is_saturation(&self) -> bool {
        self.saturation.is_some()
            || self.saturation_preset.is_some()
            || self.max.is_some()
            || self.by.is_some()
    }

    /// Nothing said but conditions. Every field by name: one added later says here whether it's its own.
    fn is_empty(&self) -> bool {
        let Self {
            when: _,
            when_any: _,
            to,
            switch,
            send,
            enabled,
            light,
            light_preset,
            light_was_preset,
            range,
            deadzone,
            curve,
            invert,
            limit,
            smoothing,
            smoothing_ms,
            preset,
            was_preset,
            shared_condition,
            zone,
            part,
            repeat_ms,
            repeat,
            pulse,
            pulse_ms,
            toggle,
            on_press,
            press,
            press_ms,
            blink,
            blink_ms,
            blink_off,
            leds,
            leds_off,
            led_preset,
            steps,
            macro_preset,
            rows,
            brightness,
            set_axis,
            saturation,
            max,
            by,
            saturation_preset,
            trim,
            screen,
        } = self;
        to.is_none()
            && switch.is_none()
            && send.is_none()
            && enabled.is_none()
            && light.is_none()
            && light_preset.is_none()
            && light_was_preset.is_none()
            && range.is_none()
            && deadzone.is_none()
            && curve.is_none()
            && invert.is_none()
            && limit.is_none()
            && smoothing.is_none()
            && smoothing_ms.is_none()
            && preset.is_none()
            && was_preset.is_none()
            && shared_condition.is_none()
            && zone.is_none()
            && part.is_none()
            && repeat_ms.is_none()
            && repeat.is_none()
            && pulse.is_none()
            && pulse_ms.is_none()
            && toggle.is_none()
            && on_press.is_none()
            && press.is_none()
            && press_ms.is_none()
            && blink.is_none()
            && blink_ms.is_none()
            && blink_off.is_none()
            && leds.is_none()
            && leds_off.is_none()
            && led_preset.is_none()
            && steps.is_none()
            && macro_preset.is_none()
            && rows.is_none()
            && brightness.is_none()
            && set_axis.is_none()
            && saturation.is_none()
            && max.is_none()
            && by.is_none()
            && saturation_preset.is_none()
            && trim.is_none()
            && screen.is_none()
    }
}

/// `{ stepped_axis = "sa5", to = 21 }`: the axis by its ID, left out while there's none, and its place in %.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileSetAxis {
    stepped_axis: Option<String>,
    to: f64,
}

/// A cycle's row: `{ steps = [ … ] }`, the macro's steps (a single tap for now), or one step that sets an axis.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileCycleRow {
    steps: Vec<FileStep>,
    /// The game state's value this row produces (step 5): `{ game = "msfs", state = "gear", is = "down" }`.
    sets: Option<FileStateValue>,
}

/// One value of a game state, by name: a cycle row's `sets`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileStateValue {
    game: String,
    state: String,
    is: String,
}

/// An LED preset file (DESIGN.md "The LED canvas", point 16): `format`, then `[led_preset]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileLedPresetFile {
    #[allow(dead_code)] // read by the version check
    format: u32,
    led_preset: FileLedPreset,
}

/// An app signal's file: `format`, then `[signal]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileSignalFile {
    #[allow(dead_code)] // read by the version check
    format: u32,
    signal: FileSignal,
}

/// `[signal]`: which (`signal = "inputs-held"`) and its `leds`, "All LEDs" allowed.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileSignal {
    signal: String,
    #[serde(default)]
    leds: Vec<FileLedLine>,
}

/// `[led_preset]`: `name`, `leds`, `leds_off`, `toggle`. Only the device's own LEDs and groups (no profile here: no
/// `sequence`, no profile's copy of a group).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileLedPreset {
    #[serde(default)]
    id: Option<Uuid>,
    name: String,
    #[serde(default)]
    leds: Vec<FileLedLine>,
    #[serde(default)]
    leds_off: Vec<FileLedLine>,
    #[serde(default)]
    toggle: bool,
    #[serde(default)]
    on_press: bool,
}

/// One line of an LED action: `{ targets = [{ device = "…", led = "onboard:3" }, { device = "…", group = "g3" }],
/// color = "red", blink = "fast" }`, or `{ wait_ms = 4000 }`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileLedLine {
    targets: Option<Vec<FileLedRef>>,
    color: Option<String>,
    sequence: Option<String>,
    blink: Option<FileBlink>,
    blink_ms: Option<u64>,
    blink_off: Option<String>,
    wait_ms: Option<FileTime>,
    /// 0.9.2's wait linked to the game, a macro's only since: read as a plain one. **To delete with [`old_screen`].**
    wait: Option<FileOldLedWait>,
}

/// `wait = { ms = 3000, until = … }` in an LED list: its time is kept, what it waited for isn't looked at.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileOldLedWait {
    ms: FileTime,
    #[allow(dead_code)] // read and dropped
    until: serde::de::IgnoredAny,
}

/// A macro's wait linked to the game (IDEAS.md "The waits on the game"): `wait = { ms = 3000, until = { game = "msfs", state =
/// "gear", is = "down" } }`, its time the fallback; `until` reads what a condition reads, by name (`zone = "Fast"`, a zone
/// of the profile by its name: a preset's wait finds it in the profile it's used in), `not = true` for "is not".
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileWait {
    ms: FileTime,
    until: FileUntil,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileUntil {
    game: Option<String>,
    state: Option<String>,
    is: Option<String>,
    zone: Option<String>,
    #[serde(default)]
    not: bool,
}

impl FileWait {
    /// Its fallback within `range`, and what it waits for.
    fn convert(
        &self,
        range: &std::ops::RangeInclusive<u64>,
    ) -> Result<(Option<std::time::Duration>, crate::macros::Until), String> {
        use crate::macros::{Until, UntilReads};
        let length = self.ms.own("wait.ms", range)?;
        let named = |s: &Option<String>| {
            (s.as_deref().map(str::trim))
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let u = &self.until;
        let reads = match (
            named(&u.game),
            named(&u.state),
            named(&u.is),
            named(&u.zone),
        ) {
            (Some(game), Some(state), Some(is), None) => UntilReads::State { game, state, is },
            (None, None, None, Some(zone)) => UntilReads::Zone(zone),
            _ => {
                return Err("a wait's `until` reads a game state's value (`game`, `state` and `is`) or a zone \
                            (`zone = \"…\"`, by its name)"
                    .into());
            }
        };
        Ok((length, Until { reads, not: u.not }))
    }
}

/// The two default blinks (DESIGN.md "The LED canvas", point 16), this PC's times.
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum FileBlink {
    Slow,
    Fast,
}

impl From<FileBlink> for Period {
    fn from(b: FileBlink) -> Self {
        match b {
            FileBlink::Slow => Period::Slow,
            FileBlink::Fast => Period::Fast,
        }
    }
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum FilePress {
    Short,
    Long,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum FilePulse {
    Press,
    Release,
    Both,
}

#[derive(Deserialize, Default, Clone, Copy)]
#[serde(deny_unknown_fields)]
struct FileDeadzone {
    #[serde(default)]
    low_end: f64,
    #[serde(default)]
    center: FileCenter,
    #[serde(default)]
    high_end: f64,
}

/// `center = 0.05` (that much on each side of the middle) or `center = [-0.02, 0.08]` (a band anywhere).
#[derive(Deserialize, Clone, Copy)]
#[serde(untagged)]
enum FileCenter {
    Width(f64),
    Band([f64; 2]),
}

impl Default for FileCenter {
    fn default() -> Self {
        Self::Width(0.0)
    }
}

/// `limit = 0.8` (both sides) or `limit = { low = 0.6, high = 0.8 }`.
#[derive(Deserialize, Clone, Copy)]
#[serde(untagged)]
enum FileLimit {
    Both(f64),
    Sides { low: Option<f64>, high: Option<f64> },
}

/// `"linear"`, `{ expo = 0.3 }` or `{ points = [[x, y], …] }`. Read through a TOML value, so a mistake gets
/// one clear message instead of serde's "did not match any variant".
#[derive(Deserialize)]
#[serde(try_from = "Value")]
enum FileCurve {
    Linear,
    Expo(f64),
    /// Its points, and how round it is between them (softness, 0 ..= 1; 1 when left out).
    Points(Vec<[f64; 2]>, Option<f64>, Option<bool>),
    /// `{ low = …, high = … }`: one curve per side (a missing side is linear).
    Sides {
        low: Box<FileCurve>,
        high: Box<FileCurve>,
    },
}

impl TryFrom<Value> for FileCurve {
    type Error = String;

    fn try_from(value: Value) -> Result<Self, String> {
        const EXPECTED: &str = "curve must be \"linear\", { expo = 0.3 }, { points = [[x, y], ...] } (and \
                                `softness = 0.5` or `lock_center = false` if you like) or one per side: \
                                { low = …, high = … }";
        // Integers are fine where a number is expected: `[-1, -1]` as well as `[-1.0, -1.0]`.
        let number = |v: &Value| v.as_float().or_else(|| v.as_integer().map(|i| i as f64));
        match &value {
            Value::String(s) if s == "linear" => Ok(Self::Linear),
            Value::Table(t) if !t.is_empty() && t.keys().all(|k| k == "low" || k == "high") => {
                let side = |name: &str| match t.get(name) {
                    Some(v) => Self::try_from(v.clone()).map(Box::new),
                    None => Ok(Box::new(Self::Linear)),
                };
                Ok(Self::Sides {
                    low: side("low")?,
                    high: side("high")?,
                })
            }
            Value::Table(t)
                if t.contains_key("points")
                    && t.keys()
                        .all(|k| ["points", "softness", "lock_center"].contains(&k.as_str())) =>
            {
                let Some(Value::Array(points)) = t.get("points") else {
                    return Err(EXPECTED.into());
                };
                let lock = match t.get("lock_center") {
                    None => None,
                    Some(Value::Boolean(b)) => Some(*b),
                    Some(_) => return Err("`lock_center` is true or false".into()),
                };
                points
                    .iter()
                    .map(|p| match p.as_array().map(Vec::as_slice) {
                        Some([x, y]) => Some([number(x)?, number(y)?]),
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>()
                    .map(|p| Self::Points(p, t.get("softness").and_then(number), lock))
                    .ok_or_else(|| {
                        "curve points must be pairs of numbers, e.g. [[-1, -1], [0, 0], [1, 1]]"
                            .into()
                    })
            }
            Value::Table(t) if t.len() == 1 => match t.get("expo").and_then(number) {
                Some(k) => Ok(Self::Expo(k)),
                None => Err(EXPECTED.into()),
            },
            _ => Err(EXPECTED.into()),
        }
    }
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
enum FileRange {
    Centered,
    OneSided,
}

/// A macro preset file (DESIGN.md "The stack editor", point 9): `format`, then `[macro_preset]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileMacroPresetFile {
    #[allow(dead_code)] // read by the version check
    format: u32,
    macro_preset: FileMacro,
}

/// A macro preset file: `format`, then `[macro_preset]` with its `name` and `steps` (as a button's own).
pub fn parse_macro_preset(text: &str) -> Result<crate::macro_preset::MacroPreset, ConfigError> {
    let file: FileMacroPresetFile = read_profile_file(text)?;
    let p = file.macro_preset;
    let invalid = |e: String| ConfigError::Invalid(vec![e]);
    if p.name.trim().is_empty() {
        return Err(invalid("a macro preset needs a name".into()));
    }
    Ok(crate::macro_preset::MacroPreset {
        id: p.id.unwrap_or_default(),
        name: p.name,
        steps: macros::macro_steps(&p.steps).map_err(ConfigError::Invalid)?,
    })
}

/// A saturation preset file (DESIGN.md "Saturation"): `format`, then `[saturation_preset]` with its `name` and `max`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileSaturationPresetFile {
    #[allow(dead_code)] // read by the version check
    format: u32,
    saturation_preset: FileSaturationPreset,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileSaturationPreset {
    #[serde(default)]
    id: Option<Uuid>,
    name: String,
    max: u8,
}

pub fn parse_saturation_preset(
    text: &str,
) -> Result<crate::saturation::SaturationPreset, ConfigError> {
    let file: FileSaturationPresetFile = read_profile_file(text)?;
    let p = file.saturation_preset;
    let invalid = |e: String| ConfigError::Invalid(vec![e]);
    if p.name.trim().is_empty() {
        return Err(invalid("a saturation preset needs a name".into()));
    }
    Ok(crate::saturation::SaturationPreset {
        id: p.id.unwrap_or_default(),
        name: p.name,
        max: actions::saturation_max(p.max).map_err(invalid)?,
    })
}

/// The light fields of a file struct (`light`, `light_preset`, `light_was_preset`), borrowed.
macro_rules! file_light {
    ($f:expr) => {
        $crate::config::profile::FileLight {
            lines: $f.light.as_deref(),
            preset: $f.light_preset.as_ref(),
            was: $f.light_was_preset.as_deref(),
        }
    };
}
use file_light;

/// A condition list's light as written: its lines, or its link to an LED preset, and a deleted preset's mark.
#[derive(Clone, Copy)]
struct FileLight<'a> {
    lines: Option<&'a [FileLedLine]>,
    preset: Option<&'a FileLink>,
    was: Option<&'a str>,
}

/// A link to a preset (DESIGN.md "Identity and names", "Presets by ID"): `{ id = "…", name = "Soft stick" }`, only the
/// ID followed, the name for a reader; or a name alone (`"Soft stick"`: older files, and a preset missing since then),
/// found by name once at mount.
#[derive(Deserialize, Clone)]
#[serde(untagged)]
enum FileLink {
    Name(String),
    Id(FileLinkId),
}

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct FileLinkId {
    id: Uuid,
    #[serde(default)]
    name: String,
}

impl FileLink {
    /// None for an empty name with no ID: it names nothing.
    fn to_link(&self) -> Option<crate::preset_store::PresetLink> {
        match self {
            Self::Name(name) if name.trim().is_empty() => None,
            Self::Name(name) => Some(crate::preset_store::PresetLink::by_name(name.as_str())),
            Self::Id(l) => Some(crate::preset_store::PresetLink {
                id: Some(l.id),
                name: l.name.clone(),
            }),
        }
    }
}
