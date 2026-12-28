//! A name of the user's ("Type a name", [`crate::game::typed`]) in a file: the same table in `bindings.toml`
//! (`[[addon.typed]]`, this PC's) and in a profile (`[[typed]]` with its `game = "msfs"`, the copy it carries for
//! another PC):
//!
//! ```toml
//! [[addon.typed]]
//! name = "L:XMLVAR_Gear_Lever"
//! values = [{ at = 0.0, is = "Up" }, { at = 1.0, is = "Off" }, { at = 2.0, is = "Down" }]
//!
//! [[addon.typed]]
//! name = "L:Shield"
//! unit = "percent over 100"   # optional: the add-on's own default when left out
//! range = [0.0, 1.0]
//!
//! [[addon.typed]]
//! name = "TURB ENG N1:1"      # neither values nor a range: a plain number
//!
//! [[addon.typed]]
//! name = "GEAR_TOGGLE"
//! sends = "event"            # not read: a command sent by a button (output to the game)
//! ```

use serde::Deserialize;

use super::{float, string};
use crate::game::typed::{TypedKind, TypedName, TypedValue};

/// Tolerant of fields it doesn't know, as `[[addon]]` is: an older build reads a newer one's `bindings.toml`.
#[derive(Deserialize)]
pub(crate) struct FileTyped {
    /// In a profile only: the add-on it's for, by its signature.
    #[serde(default)]
    pub(crate) game: Option<String>,
    name: String,
    #[serde(default)]
    unit: Option<String>,
    #[serde(default)]
    values: Vec<FileTypedValue>,
    #[serde(default)]
    range: Option<[f64; 2]>,
    /// `"event"`: a command it sends, not a name it reads. An older build ignores the field and reads the name (its game
    /// says it doesn't know it: orange), never worse.
    #[serde(default)]
    sends: Option<String>,
    /// A command's mark (`"holdable"`, `"while-held"`; `"one-shot"` the default, never written). Build 11 ignores it and drops it
    /// at its next save, with `sends` (its change log line).
    #[serde(default)]
    mark: Option<String>,
}

#[derive(Deserialize)]
struct FileTypedValue {
    at: f64,
    is: String,
}

impl FileTyped {
    /// The name it says, or what's wrong with it (`at`: where, in the CLI's English).
    pub(crate) fn read(&self, at: &str) -> Result<TypedName, String> {
        if self.mark.is_some() && self.sends.as_deref() != Some("event") {
            return Err(format!(
                "{at}: a mark is a command's only (`sends = \"event\"`)"
            ));
        }
        let kind = match self.sends.as_deref() {
            None => None,
            Some("event")
                if self.values.is_empty() && self.range.is_none() && self.unit.is_none() =>
            {
                let mark = match self.mark.as_deref() {
                    None => crate::game::addon::Mark::OneShot,
                    Some(word) => crate::game::addon::Mark::from_word(word).ok_or_else(|| {
                        format!(
                            "{at}: mark = \"{word}\": \"one-shot\", \"holdable\" or \"while-held\""
                        )
                    })?,
                };
                Some(TypedKind::Command(mark))
            }
            Some("event") => {
                return Err(format!(
                    "{at}: a command (`sends = \"event\"`) has no unit, values or range"
                ));
            }
            Some(other) => {
                return Err(format!("{at}: sends = \"{other}\": only \"event\" for now"));
            }
        };
        let kind = match kind {
            Some(kind) => kind,
            None => match (self.values.is_empty(), self.range) {
                (true, None) => TypedKind::Plain,
                (true, Some([min, max])) => TypedKind::Range { min, max },
                (false, None) => TypedKind::Values(
                    (self.values.iter())
                        .map(|v| TypedValue {
                            at: v.at,
                            is: v.is.clone(),
                        })
                        .collect(),
                ),
                (false, Some(_)) => return Err(format!("{at}: values or a range, not both")),
            },
        };
        let typed = TypedName::new(&self.name, self.unit.as_deref(), kind);
        match typed.problems().first() {
            None => Ok(typed),
            Some(p) => Err(format!("{at} \"{}\": {p:?}", typed.name)),
        }
    }
}

/// One `[[<table>]]` table (`addon.typed`, `typed`), with its game in a profile.
/// A table that couldn't be read, as lines to write back under its header ([`crate::game::typed::KeptTyped`]): one
/// `key = value` a line, each value inline (`values = [{ at = 0, is = "Up" }]`), never a sub-table of its own, which
/// would land outside it. None when it isn't a table.
pub(crate) fn kept_text(value: &toml::Value) -> Option<String> {
    let table = value.as_table()?;
    let mut out = String::new();
    for (key, value) in table {
        let bare = !key.is_empty()
            && (key.chars()).all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        let key = match bare {
            true => key.clone(),
            false => string(key),
        };
        out += &format!("{key} = {value}\n");
    }
    Some(out)
}

pub(crate) fn write(out: &mut String, table: &str, game: Option<&str>, typed: &TypedName) {
    *out += &format!("\n[[{table}]]\n");
    if let Some(game) = game {
        *out += &format!("game = {}\n", string(game));
    }
    *out += &format!("name = {}\n", string(&typed.name));
    if let Some(unit) = &typed.unit {
        *out += &format!("unit = {}\n", string(unit));
    }
    match &typed.kind {
        TypedKind::Plain => {}
        TypedKind::Command(mark) => {
            *out += "sends = \"event\"\n";
            if mark.is_held() {
                *out += &format!("mark = \"{}\"\n", mark.word());
            }
        }
        TypedKind::Range { min, max } => {
            *out += &format!("range = [{}, {}]\n", float(*min), float(*max))
        }
        TypedKind::Values(values) => {
            let values: Vec<String> = (values.iter())
                .map(|v| format!("{{ at = {}, is = {} }}", float(v.at), string(&v.is)))
                .collect();
            *out += &format!("values = [{}]\n", values.join(", "));
        }
    }
}
