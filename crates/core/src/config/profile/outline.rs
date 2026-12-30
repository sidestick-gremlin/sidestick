//! What can still be told of a profile that doesn't load (EDGE_CASES P24): its name, and which input each of its stacks is on,
//! so its problems name a button, not only "stack 17". Never played, never saved.

use toml::{Table, Value};

use crate::profile::Profile;

/// A broken profile's own name and its stacks' places.
#[derive(Debug, Default)]
pub struct Outline {
    /// None: not TOML, or no name in it.
    pub name: Option<String>,
    /// Its stacks in the file's order, each with its input and its zones, nothing else. None: not even that reads.
    pub stacks: Option<Profile>,
}

/// The file's outline: whatever its actions say, they aren't looked at (their zones aside: other stacks are on them).
pub fn profile_outline(text: &str) -> Outline {
    let Ok(file) = toml::from_str::<Table>(text) else {
        return Outline::default();
    };
    let name = (file.get("profile"))
        .and_then(|p| p.get("name")?.as_str())
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_string);
    Outline {
        name,
        stacks: stacks(&places(&file)),
    }
}

/// Its stacks, whatever else is wrong, as long as each is there: with one left out (its input doesn't read), the next ones would be
/// taken for another.
fn stacks(places: &Table) -> Option<Profile> {
    let count = places.get("stack")?.as_array()?.len();
    let text = toml::to_string(places).ok()?;
    let file: super::FileProfile = super::read_profile_file(&text).ok()?;
    let profile = super::convert(file, &mut Vec::new(), &[]);
    (profile.stacks.len() == count).then_some(profile)
}

/// The file with only what places a stack: its input, the zones and what an input can name.
fn places(file: &Table) -> Table {
    let only = |t: &Value, keys: &[&str]| -> Value {
        let kept = (t.as_table().into_iter().flatten())
            .filter(|(k, _)| keys.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()));
        Value::Table(kept.collect())
    };
    let list = |key: &str| {
        (file.get(key))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let mut out = Table::new();
    if let Some(format) = file.get("format") {
        out.insert("format".into(), format.clone());
    }
    let header = Table::from_iter([("name".to_string(), Value::from("outline"))]);
    out.insert("profile".into(), Value::Table(header));
    let modes = (list("mode").iter())
        .map(|m| only(m, &["id", "name", "parent"]))
        .collect();
    out.insert("mode".into(), Value::Array(modes));
    for key in ["game", "merge", "stepped_axis", "game_state"] {
        out.insert(key.into(), Value::Array(list(key)));
    }
    let stacks = (list("stack").iter())
        .map(|s| {
            let mut stack = only(s, &["from", "mode"]);
            let zones: Vec<Value> = (s.get("action").and_then(Value::as_array))
                .into_iter()
                .flatten()
                .filter(|a| a.get("zone").is_some())
                .map(|a| only(a, &["zone"]))
                .collect();
            if let (Some(t), false) = (stack.as_table_mut(), zones.is_empty()) {
                t.insert("action".into(), Value::Array(zones));
            }
            stack
        })
        .collect();
    out.insert("stack".into(), Value::Array(stacks));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Control;

    const STICK: &str = "00000000-0000-0000-0000-000000000001";

    #[test]
    fn a_broken_profile_still_says_its_name_and_where_its_stacks_are() {
        let text = format!(
            r#"
format = 2

[profile]
name = "Old wait"

[[mode]]
id = "m1"
name = "Combat"
color = "no such color"

[[stack]]
from = {{ device = "{STICK}", axis = "x" }}
[[stack.action]]
to = {{ vjoy = 99, axis = "x" }}
[[stack.action]]
zone = {{ id = "z1", name = "Fast", in = [50, 100] }}

[[stack]]
from = {{ zone = "z1" }}
[[stack.action]]
nonsense = true

[[stack]]
mode = "m1"
from = {{ device = "{STICK}", button = 3 }}
[[stack.action]]
leds = [{{ wait = {{ ms = 3000, until = {{ zone = "Fast" }} }} }}]
"#
        );
        assert!(super::super::parse_profile(&text).is_err());
        let o = profile_outline(&text);
        assert_eq!(o.name.as_deref(), Some("Old wait"));
        let p = o.stacks.expect("its places read");
        assert_eq!(p.stacks.len(), 3, "each in its place");
        assert_eq!(p.stacks[2].input.control, Control::Button(3));
        assert_eq!(p.zones[0].name, "Fast");
    }

    #[test]
    fn what_cant_be_told_is_left_out() {
        let none = profile_outline("this is not = = TOML");
        assert!(none.name.is_none() && none.stacks.is_none());
        // Its name reads, an input doesn't: no place, rather than another stack's.
        let half = profile_outline(
            "format = 2\n[profile]\nname = \"Half\"\n[[stack]]\nfrom = { button = 3 }\n",
        );
        assert_eq!(half.name.as_deref(), Some("Half"));
        assert!(half.stacks.is_none());
    }
}
