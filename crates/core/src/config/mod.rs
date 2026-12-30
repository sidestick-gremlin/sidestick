//! Profile and bindings files: TOML, each with its format version. The reference example is `docs/examples/profile.toml`; a test
//! reads it, so it always matches what [`parse_profile`] accepts.
//!
//! The file layout is mirrored by private `File*` types, converted to and from the core model. So the model
//! can change without changing the file format by accident, and a new format version gets its own
//! migration step (DESIGN.md "Files, storage and import / export").
//!
//! Loading reports every problem it finds at once (with the stack and action it's in), so a hand-edited
//! file can be fixed in one go.
//!
//! - [`profile`](self::profile): profile files (stacks, actions, axis settings, conditions).
//! - [`bindings`](self::bindings): this PC's device bindings file.
//! - [`settings`](self::settings): the app's settings file.
//! - here: what they share (format version, errors, axis names).

use std::fmt;

use serde::Deserialize;
use toml::Value;

use crate::input::Axis;

mod bindings;
mod file_time;
pub(crate) mod old_times;
mod own;
mod profile;
mod settings;
mod typed;

pub use bindings::{parse_bindings, write_bindings};
pub use profile::{
    Outline, parse_led_preset, parse_macro_preset, parse_preset, parse_profile,
    parse_profile_seeded, parse_saturation_preset, parse_signal, profile_outline, write_led_preset,
    write_macro_preset, write_preset, write_profile, write_saturation_preset, write_signal,
};
pub use settings::{
    CheckupSetting, DoctorSettings, Drawing, GuiSettings, Settings, WindowPlace, led_model,
    parse_settings,
};

/// The file format of the bindings and the settings this version reads and writes.
pub const FORMAT_VERSION: u32 = 1;

/// The file format of the profiles, the presets and the app signals: 2 since the default times, where a wait, a repeat or a
/// blink says when it's at the default ([`old_times`]). Format 1 is read too.
pub const PROFILE_FORMAT: u32 = 2;

#[derive(Debug)]
pub enum ConfigError {
    /// Not valid TOML, or a field with the wrong type or name. The message points at the line.
    Syntax(toml::de::Error),
    /// No `format = …` line.
    MissingFormat,
    /// A format this version doesn't know (written by a newer version of the app), and the newest it does.
    UnsupportedFormat(u32, u32),
    /// Valid TOML, but settings that can't work. One message per problem.
    Invalid(Vec<String>),
}

/// A TOML mistake's line and its reason, out of the parser's own message: its first line places it, its last one says why; between them
/// the text is drawn for a fixed-width font. None: another message.
pub fn toml_mistake(error: &str) -> Option<(&str, &str)> {
    let (_, at) = error.split_once("TOML parse error at line ")?;
    let line = at.split(',').next()?;
    let why = at.lines().rfind(|l| !l.trim().is_empty())?;
    line.parse::<u32>().ok()?;
    Some((line, why))
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(e) => write!(f, "{e}"),
            Self::MissingFormat => write!(
                f,
                "missing `format = {FORMAT_VERSION}` at the top of the file"
            ),
            Self::UnsupportedFormat(v, up_to) => write!(
                f,
                "file format {v} is newer than this version of the app understands (up to {up_to})"
            ),
            Self::Invalid(problems) => write!(f, "{}", problems.join("\n")),
        }
    }
}

impl std::error::Error for ConfigError {}

/// Checks the `format` line of a bindings or settings file.
fn check_version(text: &str) -> Result<(), ConfigError> {
    version_up_to(text, FORMAT_VERSION).map(|_| ())
}

/// The `format` line, read leniently: a newer file may have fields this version would reject.
fn version_up_to(text: &str, up_to: u32) -> Result<u32, ConfigError> {
    #[derive(Deserialize)]
    struct Version {
        format: Option<u32>,
    }
    let version: Version = toml::from_str(text).map_err(ConfigError::Syntax)?;
    match version.format {
        None => Err(ConfigError::MissingFormat),
        Some(v) if (1..=up_to).contains(&v) => Ok(v),
        Some(v) => Err(ConfigError::UnsupportedFormat(v, up_to)),
    }
}

/// Reads a profile, a preset or an app signal: one from before the default times is read as it says, then again with what it
/// left at the default said so ([`old_times`]).
fn read_profile_file<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, ConfigError> {
    let version = version_up_to(text, PROFILE_FORMAT)?;
    // Its mistakes point at their line in the file, whatever its format.
    let file = toml::from_str(text).map_err(ConfigError::Syntax)?;
    if version >= PROFILE_FORMAT {
        return Ok(file);
    }
    let mut table: toml::Table = toml::from_str(text).map_err(ConfigError::Syntax)?;
    old_times::at_the_default(&mut table);
    T::deserialize(table).map_err(ConfigError::Syntax)
}

fn string(s: &str) -> String {
    Value::String(s.to_owned()).to_string()
}

fn float(x: f64) -> String {
    Value::Float(x).to_string()
}

/// An axis's name in profile files (`"x"`, `"slider0"`, …).
pub fn axis_name(axis: Axis) -> &'static str {
    FileAxis::from(axis).name()
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
enum FileAxis {
    X,
    Y,
    Z,
    Rx,
    Ry,
    Rz,
    Slider0,
    Slider1,
}

impl FileAxis {
    fn name(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Y => "y",
            Self::Z => "z",
            Self::Rx => "rx",
            Self::Ry => "ry",
            Self::Rz => "rz",
            Self::Slider0 => "slider0",
            Self::Slider1 => "slider1",
        }
    }
}

impl From<FileAxis> for Axis {
    fn from(a: FileAxis) -> Self {
        match a {
            FileAxis::X => Axis::X,
            FileAxis::Y => Axis::Y,
            FileAxis::Z => Axis::Z,
            FileAxis::Rx => Axis::Rx,
            FileAxis::Ry => Axis::Ry,
            FileAxis::Rz => Axis::Rz,
            FileAxis::Slider0 => Axis::Slider0,
            FileAxis::Slider1 => Axis::Slider1,
        }
    }
}

impl From<Axis> for FileAxis {
    fn from(a: Axis) -> Self {
        match a {
            Axis::X => FileAxis::X,
            Axis::Y => FileAxis::Y,
            Axis::Z => FileAxis::Z,
            Axis::Rx => FileAxis::Rx,
            Axis::Ry => FileAxis::Ry,
            Axis::Rz => FileAxis::Rz,
            Axis::Slider0 => FileAxis::Slider0,
            Axis::Slider1 => FileAxis::Slider1,
        }
    }
}
