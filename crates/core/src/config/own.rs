//! A value of the user's own in a file ([`crate::game::own`]): the same table in `bindings.toml` (`[[addon.value]]`, this
//! PC's, set up or not) and in a profile (`[[value]]` with its `game = "msfs"`, ready).

use serde::Deserialize;

use super::string;
use crate::game::own::{UsedFor, UserValue};
use crate::game::value::Amount;

/// Tolerant of fields it doesn't know, as `[[addon.typed]]` is.
#[derive(Deserialize)]
pub(crate) struct FileOwn {
    /// In a profile only: the add-on it's for, by its signature.
    #[serde(default)]
    pub(crate) game: Option<String>,
    name: String,
    #[serde(default, rename = "for")]
    used_for: Option<String>,
    #[serde(default)]
    range: Option<[f64; 2]>,
    /// One end while the other is missing.
    #[serde(default)]
    lowest: Option<f64>,
    #[serde(default)]
    highest: Option<f64>,
    #[serde(default)]
    rest: Option<f64>,
}

impl FileOwn {
    /// The value it says, or what's wrong with it (`at`: where, in the CLI's English).
    pub(crate) fn read(&self, at: &str) -> Result<UserValue, String> {
        let number = |v: Option<f64>| {
            v.map(|v| {
                Amount::new(v).ok_or_else(|| format!("{at}: {v} isn't a number a game takes"))
            })
            .transpose()
        };
        let used_for = (self.used_for.as_deref())
            .map(|w| {
                UsedFor::from_word(w)
                    .ok_or_else(|| format!("{at}: for = \"{w}\": \"button\" or \"axis\""))
            })
            .transpose()?;
        let (low, high) = match self.range {
            Some(_) if self.lowest.is_some() || self.highest.is_some() => {
                return Err(format!(
                    "{at}: `range`, or `lowest` or `highest` alone, not both"
                ));
            }
            Some([low, high]) => (Some(low), Some(high)),
            None => (self.lowest, self.highest),
        };
        let value = UserValue {
            used_for,
            low: number(low)?,
            high: number(high)?,
            at_rest: number(self.rest)?,
            ..UserValue::new(&self.name)
        };
        match value.name_problems().first() {
            None => Ok(value),
            Some(p) => Err(format!("{at} \"{}\": {p:?}", value.name)),
        }
    }
}

/// One `[[<table>]]` table (`addon.value`, `value`), with its game in a profile.
pub(crate) fn write(out: &mut String, table: &str, game: Option<&str>, v: &UserValue) {
    *out += &format!("\n[[{table}]]\n");
    if let Some(game) = game {
        *out += &format!("game = {}\n", string(game));
    }
    *out += &format!("name = {}\n", string(&v.name));
    if let Some(used_for) = v.used_for {
        *out += &format!("for = \"{}\"\n", used_for.word());
    }
    match (v.low, v.high) {
        (Some(low), Some(high)) => *out += &format!("range = [{low}, {high}]\n"),
        (Some(low), None) => *out += &format!("lowest = {low}\n"),
        (None, Some(high)) => *out += &format!("highest = {high}\n"),
        (None, None) => {}
    }
    if let Some(rest) = v.at_rest {
        *out += &format!("rest = {rest}\n");
    }
}
