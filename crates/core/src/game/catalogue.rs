//! An add-on's catalogue (IDEAS.md "The add-on's catalogue"): every name its game can read and every command it takes, by
//! the game's own name, with the game's category, in a file the add-on ships beside its `addon.toml` (`catalogue.toml`,
//! generated: MSFS's by its repo's `tools/catalogue.ps1`, from the SDK's docs). It only feeds "Type a name"'s name field:
//! suggestions as the user types, the categories to browse when the field is empty. Game-agnostic: the add-on ships its
//! list, SideStick draws it.
//!
//! **Two sides** (points 9 and 10): what the game reads (its variables, `[[category]]`'s `reads`; a settable one is
//! "both", sent later as a value) and the commands it takes (its events, `[[command_category]]`'s `sends`: "out"
//! only), an event that takes a value marked `value` (`AXIS_THROTTLE_SET`: an axis's, never a button's). Each field asks
//! for its own side, so an input's never lists a command, a button's never a variable nor a value. The commands sit in an
//! array of their own, so a build that knows only `reads` passes over them whole.
//!
//! **Facts only**: a name, a unit, a category, whether the game lets it be set, the sims it's for and where its page is.
//! No description (the maker's words are linked, never copied: point 2): the file has no field for one, and an unknown
//! field refuses the file.
//!
//! Read once, the first time an add-on's page shows ("Type a name" and its catalogue are never on the hot path); a
//! search runs through a few thousand names per key, well under a millisecond.

use serde::Deserialize;

/// The file's format this build reads.
pub const FORMAT: u32 = 1;
/// The file's name, beside the add-on's `addon.toml`.
pub const FILE: &str = "catalogue.toml";

/// An add-on's catalogue.
#[derive(Debug, Clone, PartialEq)]
pub struct Catalogue {
    /// Where the reads' pages are: a category's page is `docs` + its `page`.
    pub docs: String,
    /// Where the commands' pages are (MSFS's events have a part of the docs of their own); `docs` when the file has none.
    pub command_docs: String,
    /// The reads' categories, then the commands', each in the file's order (the game's docs' own).
    pub categories: Vec<Category>,
}

/// What a name is to the game: one it reads, or a command it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// A variable the game reads (an input's field).
    Reads,
    /// A command the game takes, no value: "out" only (a button's or a macro step's field).
    Sends,
    /// An event that takes a value (an axis's, a value command's: not offered yet, value commands' planning pass).
    Values,
}

/// One of the game's categories: its name as the game's docs say it, its page, its side, its names.
#[derive(Debug, Clone, PartialEq)]
pub struct Category {
    pub name: String,
    pub page: String,
    pub side: Side,
    pub entries: Vec<Entry>,
}

/// One name the game reads, or one command it takes.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The game's name, without its number for a numbered one ("GENERAL ENG RPM", "GEAR_TOGGLE").
    pub name: String,
    /// The unit the game takes for it ("bool", "knots"); empty for a command.
    pub unit: String,
    /// One per engine, light…: the name takes a number (`GENERAL ENG RPM:1`).
    pub numbered: bool,
    /// The game lets it be set too (a value sent, later).
    pub settable: bool,
    /// A command that takes a value (`AXIS_THROTTLE_SET`, `GEAR_SET`): [`Side::Values`]'s, never a button's.
    pub value: bool,
    /// The sims it's for (the file's default when it says none).
    pub sims: Vec<String>,
}

impl Entry {
    /// A yes/no: its values are 0 and 1 (the form fills them; any other kind's values are the maker's words, never
    /// ours to fill).
    pub fn is_bool(&self) -> bool {
        self.unit.eq_ignore_ascii_case("bool")
    }

    /// The name as the field shows it: `GENERAL ENG RPM:n` for a numbered one.
    pub fn shown(&self) -> String {
        if self.numbered {
            format!("{}:n", self.name)
        } else {
            self.name.clone()
        }
    }

    /// The name with its number, as the game takes it (`GENERAL ENG RPM:1`).
    pub fn with_number(&self, n: u32) -> String {
        format!("{}:{n}", self.name)
    }
}

/// A search's hit: where the entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub category: usize,
    pub entry: usize,
}

#[derive(Deserialize)]
struct FileIn {
    format: u32,
    sims: Vec<String>,
    docs: String,
    command_docs: Option<String>,
    #[serde(default)]
    category: Vec<CategoryIn>,
    #[serde(default)]
    command_category: Vec<CommandCategoryIn>,
}

#[derive(Deserialize)]
struct CategoryIn {
    name: String,
    page: String,
    #[serde(default)]
    reads: Vec<EntryIn>,
}

#[derive(Deserialize)]
struct EntryIn {
    name: String,
    unit: String,
    #[serde(default)]
    numbered: bool,
    #[serde(default)]
    settable: bool,
    sims: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct CommandCategoryIn {
    name: String,
    page: String,
    #[serde(default)]
    sends: Vec<CommandIn>,
}

#[derive(Deserialize)]
struct CommandIn {
    name: String,
    #[serde(default)]
    value: bool,
    sims: Option<Vec<String>>,
}

/// The fields each level of the file has (format 1): [`Catalogue::parse_strict`] refuses any other.
const TOP_FIELDS: &[&str] = &[
    "format",
    "sims",
    "docs",
    "command_docs",
    "category",
    "command_category",
];
const CATEGORY_FIELDS: &[&str] = &["name", "page", "reads"];
const ENTRY_FIELDS: &[&str] = &["name", "unit", "numbered", "settable", "sims"];
const COMMAND_CATEGORY_FIELDS: &[&str] = &["name", "page", "sends"];
const COMMAND_FIELDS: &[&str] = &["name", "value", "sims"];

/// An entry is on `side`: its category's side, a command's split by whether it takes a value.
fn on_side(c: &Category, e: &Entry, side: Side) -> bool {
    match side {
        Side::Reads => c.side == Side::Reads,
        Side::Sends => c.side == Side::Sends && !e.value,
        Side::Values => c.side == Side::Sends && e.value,
    }
}

/// Whether `name` has every word typed, in any order ("toggle gear" finds `GEAR_TOGGLE`, for the
/// controls catalogue's two lists), case aside, an underscore as a space. Nothing typed: every name.
pub fn has_words(name: &str, typed: &str) -> bool {
    let name = plain(name);
    plain(typed).split_whitespace().all(|w| name.contains(w))
}

/// A name as the search compares it: capitals, an underscore as a space (`GEAR_TOGGLE` is the words "GEAR TOGGLE").
fn plain(name: &str) -> String {
    name.trim().to_ascii_uppercase().replace('_', " ")
}

impl Catalogue {
    /// The file read, or why not (in the CLI's English: the session log's line). A later format is refused, as an
    /// `addon.toml`'s is. **Lenient**: a field it doesn't know is passed over, so a later add-on's catalogue (a page
    /// per sim, …) still gives this build its suggestions. Fields are added within format 1; a bump only for a shape an
    /// older build would misread (it then reads nothing).
    pub fn parse(text: &str) -> Result<Self, String> {
        let file: FileIn = toml::from_str(text).map_err(|e| e.message().to_string())?;
        if file.format > FORMAT {
            return Err(format!(
                "format {}: this build reads up to {FORMAT}",
                file.format
            ));
        }
        let sims = |s: Option<Vec<String>>| s.unwrap_or_else(|| file.sims.clone());
        let mut categories: Vec<Category> = Vec::new();
        for c in file.category {
            let entries = (c.reads.into_iter())
                .map(|e| Entry {
                    name: e.name,
                    unit: e.unit,
                    numbered: e.numbered,
                    settable: e.settable,
                    value: false,
                    sims: sims(e.sims),
                })
                .collect();
            categories.push(Category {
                name: c.name,
                page: c.page,
                side: Side::Reads,
                entries,
            });
        }
        for c in file.command_category {
            let entries = (c.sends.into_iter())
                .map(|e| Entry {
                    name: e.name,
                    unit: String::new(),
                    numbered: false,
                    settable: false,
                    value: e.value,
                    sims: sims(e.sims),
                })
                .collect();
            categories.push(Category {
                name: c.name,
                page: c.page,
                side: Side::Sends,
                entries,
            });
        }
        Ok(Self {
            command_docs: file.command_docs.unwrap_or_else(|| file.docs.clone()),
            docs: file.docs,
            categories,
        })
    }

    /// The file read as [`Self::parse`], but **strict**: a field this format doesn't have refuses it. For the test of
    /// the shipped file, where it guards the licence (no `description`, no maker's words slipping in).
    pub fn parse_strict(text: &str) -> Result<Self, String> {
        let table: toml::Table = toml::from_str(text).map_err(|e| e.message().to_string())?;
        let unknown = |t: &toml::Table, known: &[&str], at: &str| -> Result<(), String> {
            match t.keys().find(|k| !known.contains(&k.as_str())) {
                Some(k) => Err(format!("{at}: unknown field `{k}`")),
                None => Ok(()),
            }
        };
        unknown(&table, TOP_FIELDS, "the file")?;
        let tables = |v: Option<&toml::Value>| -> Vec<toml::Table> {
            (v.and_then(toml::Value::as_array).into_iter().flatten())
                .filter_map(|v| v.as_table().cloned())
                .collect()
        };
        for (level, list, fields, entry_fields, at) in [
            (
                "category",
                "reads",
                CATEGORY_FIELDS,
                ENTRY_FIELDS,
                "category",
            ),
            (
                "command_category",
                "sends",
                COMMAND_CATEGORY_FIELDS,
                COMMAND_FIELDS,
                "command category",
            ),
        ] {
            for (i, c) in tables(table.get(level)).iter().enumerate() {
                unknown(c, fields, &format!("{at} {}", i + 1))?;
                for e in tables(c.get(list)) {
                    let name = e.get("name").and_then(toml::Value::as_str).unwrap_or("?");
                    unknown(&e, entry_fields, name)?;
                }
            }
        }
        Self::parse(text)
    }

    /// The entry a hit points at.
    pub fn entry(&self, hit: Hit) -> &Entry {
        &self.categories[hit.category].entries[hit.entry]
    }

    /// The categories with names on one side, each with its place in [`Self::categories`] (a [`Hit`]'s `category`).
    pub fn categories_of(&self, side: Side) -> impl Iterator<Item = (usize, &Category)> {
        (self.categories.iter().enumerate())
            .filter(move |(_, c)| c.entries.iter().any(|e| on_side(c, e, side)))
    }

    /// A category's names on one side, in its order.
    pub fn entries_of(&self, category: usize, side: Side) -> Vec<Hit> {
        let Some(c) = self.categories.get(category) else {
            return Vec::new();
        };
        (c.entries.iter().enumerate())
            .filter(|(_, e)| on_side(c, e, side))
            .map(|(entry, _)| Hit { category, entry })
            .collect()
    }

    /// How many names one side holds.
    pub fn len_of(&self, side: Side) -> usize {
        (self.categories.iter())
            .map(|c| c.entries.iter().filter(|e| on_side(c, e, side)).count())
            .sum()
    }

    /// How many names it holds, both sides.
    pub fn len(&self) -> usize {
        self.categories.iter().map(|c| c.entries.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// One side's names matching what's typed, a match anywhere in the name ("gear" finds "IS GEAR RETRACTABLE"), case
    /// and spaces as the game ignores them (case only: MSFS refuses a double space, the probe of 2026-12-18), an
    /// underscore as a space ("gear tog" finds `GEAR_TOGGLE`, "toggle" is a word of it). Best first: the name itself,
    /// then a name starting with it, then a word of it, then anywhere, then the words typed in another order ([`has_words`]);
    /// A to Z within each. A number typed after a colon
    /// ("GENERAL ENG RPM:2") still finds its numbered entry. Empty: nothing (the field browses the categories then).
    pub fn search(&self, typed: &str, side: Side) -> Vec<Hit> {
        let typed = plain(typed);
        // A number after a colon searches the numbered names only ("IS GEAR RETRACTABLE:1" suggests nothing: `find`
        // refuses it too).
        let (typed, numbered_only) = match typed.rsplit_once(':') {
            Some((name, n)) if !name.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => {
                (name.trim_end().to_string(), true)
            }
            _ => (typed, false),
        };
        if typed.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(u8, &str, Hit)> = Vec::new();
        for (ci, c) in self.categories_of(side) {
            for (ei, e) in c.entries.iter().enumerate() {
                if !on_side(c, e, side) || (numbered_only && !e.numbered) {
                    continue;
                }
                let name = plain(&e.name);
                let rank = match name.find(&typed) {
                    Some(_) if name == typed => 0,
                    Some(0) => 1,
                    Some(at) if name[..at].ends_with(' ') => 2,
                    Some(_) => 3,
                    None if has_words(&name, &typed) => 4,
                    None => continue,
                };
                hits.push((
                    rank,
                    &e.name,
                    Hit {
                        category: ci,
                        entry: ei,
                    },
                ));
            }
        }
        hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)));
        hits.into_iter().map(|(_, _, h)| h).collect()
    }

    /// One side's entry for a name as the game takes it (`GENERAL ENG RPM:2` finds the numbered one), case ignored:
    /// what the field fills when a name is typed in full rather than picked. A numbered name without its number is
    /// found too: MSFS reads it as its first (the add-on's own `FLAPS HANDLE INDEX`).
    pub fn find(&self, name: &str, side: Side) -> Option<Hit> {
        let name = name.trim();
        let (bare, numbered) = match name.rsplit_once(':') {
            Some((n, i))
                if !n.is_empty() && !i.is_empty() && i.chars().all(|c| c.is_ascii_digit()) =>
            {
                (n.trim_end(), true)
            }
            _ => (name, false),
        };
        self.categories_of(side).find_map(|(ci, c)| {
            (c.entries.iter())
                .position(|e| {
                    on_side(c, e, side)
                        && (e.numbered || !numbered)
                        && e.name.eq_ignore_ascii_case(bare)
                })
                .map(|ei| Hit {
                    category: ci,
                    entry: ei,
                })
        })
    }

    /// A category's page (the ⓘ beside it).
    pub fn category_page(&self, category: usize) -> String {
        let c = &self.categories[category];
        let docs = match c.side {
            Side::Reads => &self.docs,
            Side::Sends | Side::Values => &self.command_docs,
        };
        format!("{docs}{}", c.page)
    }

    /// An entry's row on its category's page (the ⓘ beside a suggestion): the page and the name as its anchor.
    pub fn entry_page(&self, hit: Hit) -> String {
        let anchor = self.entry(hit).name.replace(' ', "%20");
        format!("{}#{anchor}", self.category_page(hit.category))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A handmade catalogue (never a page of the maker's: IDEAS.md "The catalogue's review", point 7).
    const FILE: &str = r#"
format = 1
sims = ["2020"]
docs = "https://example.org/docs/vars/"
command_docs = "https://example.org/docs/events/"

[[category]]
name = "Brake/Landing Gear"
page = "Gear.htm"
reads = [
  { name = "GEAR HANDLE POSITION", unit = "bool", settable = true },
  { name = "IS GEAR RETRACTABLE", unit = "bool" },
  { name = "GEAR POSITION", unit = "enum", numbered = true },
]

[[category]]
name = "Engine"
page = "Engine.htm"
reads = [
  { name = "GENERAL ENG RPM", unit = "rpm", numbered = true, sims = ["2020", "2024"] },
  { name = "ENG ON FIRE", unit = "bool", numbered = true },
  { name = "GEARBOX TEMPERATURE", unit = "celsius" },
]

[[command_category]]
name = "Misc."
page = "Misc_Events.htm"
sends = [
  { name = "GEAR_TOGGLE" },
  { name = "GEAR_UP" },
  { name = "TOGGLE_GEAR_PUMP", sims = ["2024"] },
  { name = "PARKING_BRAKES" },
  { name = "GEAR_SET", value = true },
  { name = "AXIS_THROTTLE_SET", value = true },
]
"#;

    fn names(c: &Catalogue, hits: &[Hit]) -> Vec<String> {
        hits.iter().map(|h| c.entry(*h).name.clone()).collect()
    }

    #[test]
    fn reads_the_file() {
        let c = Catalogue::parse(FILE).unwrap();
        assert_eq!(
            (
                c.len(),
                c.len_of(Side::Reads),
                c.len_of(Side::Sends),
                c.len_of(Side::Values)
            ),
            (12, 6, 4, 2)
        );
        assert_eq!(c.categories[0].name, "Brake/Landing Gear");
        let rpm = &c.categories[1].entries[0];
        assert!(rpm.numbered && !rpm.settable);
        assert_eq!(rpm.sims, ["2020", "2024"]);
        // The file's default for the others.
        assert_eq!(c.categories[0].entries[0].sims, ["2020"]);
        assert!(c.categories[0].entries[0].settable);
        // The commands after the reads, a side of their own, no unit.
        let sends: Vec<_> = c
            .categories_of(Side::Sends)
            .map(|(i, c)| (i, c.name.as_str()))
            .collect();
        assert_eq!(sends, [(2, "Misc.")]);
        let pump = &c.categories[2].entries[2];
        assert_eq!(
            (pump.unit.as_str(), pump.sims.as_slice()),
            ("", &["2024".to_string()][..])
        );
        assert_eq!(c.categories[2].entries[0].sims, ["2020"]);
    }

    #[test]
    fn a_file_with_reads_only() {
        // The reading side's file: no commands, their pages the reads' if one came without its own docs.
        let reads = (FILE.split("[[command_category]]").next().unwrap())
            .replace("command_docs = \"https://example.org/docs/events/\"\n", "");
        let c = Catalogue::parse(&reads).unwrap();
        assert_eq!(c.len_of(Side::Sends), 0);
        assert_eq!(c.command_docs, c.docs);
        assert!(Catalogue::parse_strict(&reads).is_ok());
    }

    #[test]
    fn no_description_and_no_later_format() {
        let with_words = FILE.replace(
            r#"unit = "celsius" }"#,
            r#"unit = "celsius", description = "the maker's words" }"#,
        );
        // The app reads past it (a later add-on's field); the shipped file's test refuses it (the licence).
        assert!(Catalogue::parse(&with_words).is_ok());
        let e = Catalogue::parse_strict(&with_words).unwrap_err();
        assert!(e.contains("`description`"), "{e}");
        let on_category = FILE.replacen("page = ", "blurb = \"x\"\npage = ", 1);
        assert!(Catalogue::parse(&on_category).is_ok());
        assert!(
            Catalogue::parse_strict(&on_category)
                .unwrap_err()
                .contains("category 1")
        );
        // The commands' side is guarded the same: no words on a command, nor a unit (a field it doesn't have).
        let on_command = FILE.replace(
            r#"{ name = "GEAR_UP" }"#,
            r#"{ name = "GEAR_UP", description = "the maker's words" }"#,
        );
        assert!(Catalogue::parse(&on_command).is_ok());
        let e = Catalogue::parse_strict(&on_command).unwrap_err();
        assert!(e.contains("GEAR_UP") && e.contains("`description`"), "{e}");
        let unit = FILE.replace(
            r#"{ name = "GEAR_UP" }"#,
            r#"{ name = "GEAR_UP", unit = "bool" }"#,
        );
        assert!(
            Catalogue::parse_strict(&unit)
                .unwrap_err()
                .contains("`unit`")
        );
        let on_command_category = FILE.replace(
            "page = \"Misc_Events.htm\"",
            "page = \"Misc_Events.htm\"\nblurb = \"x\"",
        );
        assert!(
            Catalogue::parse_strict(&on_command_category)
                .unwrap_err()
                .contains("command category 1")
        );
        assert!(Catalogue::parse_strict(FILE).is_ok());
        let later = FILE.replace("format = 1", "format = 2");
        assert!(Catalogue::parse(&later).unwrap_err().contains("format 2"));
    }

    #[test]
    fn search_finds_anywhere_best_first() {
        let c = Catalogue::parse(FILE).unwrap();
        // Starting with it first (A to Z), then a word of it, then inside a word; the reads only.
        assert_eq!(
            names(&c, &c.search("gear", Side::Reads)),
            [
                "GEAR HANDLE POSITION",
                "GEAR POSITION",
                "GEARBOX TEMPERATURE",
                "IS GEAR RETRACTABLE"
            ]
        );
        assert_eq!(
            names(&c, &c.search("  retract ", Side::Reads)),
            ["IS GEAR RETRACTABLE"]
        );
        assert_eq!(
            names(&c, &c.search("eng rpm:2", Side::Reads)),
            ["GENERAL ENG RPM"]
        );
        assert_eq!(
            names(&c, &c.search("ear p", Side::Reads)),
            [
                "GEAR POSITION",
                "GEAR HANDLE POSITION",
                "GEARBOX TEMPERATURE"
            ]
        );
        assert!(c.search("", Side::Reads).is_empty());
        assert!(c.search("L:XMLVAR_Gear", Side::Reads).is_empty());
    }

    #[test]
    fn search_a_command_by_its_words() {
        let c = Catalogue::parse(FILE).unwrap();
        // The commands only, an underscore a word's end: "gear" starts two, is a word of a third.
        assert_eq!(
            names(&c, &c.search("gear", Side::Sends)),
            ["GEAR_TOGGLE", "GEAR_UP", "TOGGLE_GEAR_PUMP"]
        );
        // Typed with a space or the underscore, the same.
        assert_eq!(
            names(&c, &c.search("gear tog", Side::Sends)),
            ["GEAR_TOGGLE", "TOGGLE_GEAR_PUMP"]
        );
        // In any order, after a name with the words as typed.
        assert_eq!(
            names(&c, &c.search("tog gear", Side::Sends)),
            names(&c, &c.search("gear tog", Side::Sends))
        );
        assert!(has_words("GEAR_TOGGLE", "toggle gear") && has_words("GEAR_TOGGLE", " "));
        assert!(!has_words("GEAR_TOGGLE", "toggle flaps"));
        assert_eq!(
            names(&c, &c.search("gear_tog", Side::Sends)),
            ["GEAR_TOGGLE", "TOGGLE_GEAR_PUMP"]
        );
        // A word of it before a match inside a word.
        assert_eq!(
            names(&c, &c.search("toggle", Side::Sends)),
            ["TOGGLE_GEAR_PUMP", "GEAR_TOGGLE"]
        );
        assert_eq!(
            names(&c, &c.search("brakes", Side::Sends)),
            ["PARKING_BRAKES"]
        );
        // The reads' side never lists a command, nor the commands' a variable.
        assert!(c.search("parking", Side::Reads).is_empty());
        assert!(c.search("retract", Side::Sends).is_empty());
    }

    /// A command taking a value: never a button's, its own side.
    #[test]
    fn a_value_is_never_a_command() {
        let c = Catalogue::parse(FILE).unwrap();
        assert_eq!(
            names(&c, &c.search("gear", Side::Sends)),
            ["GEAR_TOGGLE", "GEAR_UP", "TOGGLE_GEAR_PUMP"]
        );
        assert_eq!(names(&c, &c.search("gear", Side::Values)), ["GEAR_SET"]);
        assert!(c.search("throttle", Side::Sends).is_empty());
        assert!(c.find("AXIS_THROTTLE_SET", Side::Sends).is_none());
        assert!(c.find("axis_throttle_set", Side::Values).is_some());
        // Browsed: the category's commands only, its values apart.
        let names_in = |side| {
            (c.entries_of(2, side).iter())
                .map(|h| c.entry(*h).name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names_in(Side::Sends).len(), 4);
        assert_eq!(names_in(Side::Values), ["GEAR_SET", "AXIS_THROTTLE_SET"]);
        assert!(c.entries_of(0, Side::Sends).is_empty());
        assert!(c.entries_of(9, Side::Sends).is_empty());
        // A category with none on a side isn't one of that side's.
        assert_eq!(c.categories_of(Side::Values).count(), 1);
        assert_eq!(c.categories_of(Side::Reads).count(), 2);
    }

    #[test]
    fn find_takes_a_name_as_the_game_does() {
        let c = Catalogue::parse(FILE).unwrap();
        let rpm = c.find("general eng rpm:2", Side::Reads).unwrap();
        assert_eq!(c.entry(rpm).with_number(2), "GENERAL ENG RPM:2");
        assert_eq!(c.entry(rpm).shown(), "GENERAL ENG RPM:n");
        // A numbered name without its number too (MSFS reads its first); a plain one takes none.
        assert_eq!(c.find("GENERAL ENG RPM", Side::Reads), Some(rpm));
        assert!(c.find("IS GEAR RETRACTABLE:1", Side::Reads).is_none());
        assert!(
            c.entry(c.find("is gear retractable", Side::Reads).unwrap())
                .is_bool()
        );
        // The search agrees: a number searches the numbered names only.
        assert!(c.search("IS GEAR RETRACTABLE:1", Side::Reads).is_empty());
        assert_eq!(
            names(&c, &c.search("gear:1", Side::Reads)),
            ["GEAR POSITION"]
        );
        assert_eq!(
            names(&c, &c.search("eng rpm:3", Side::Reads)),
            ["GENERAL ENG RPM"]
        );
        // A command by its side only.
        assert_eq!(
            c.find("gear_toggle", Side::Sends),
            Some(Hit {
                category: 2,
                entry: 0
            })
        );
        assert!(c.find("GEAR_TOGGLE", Side::Reads).is_none());
        assert!(c.find("GEAR HANDLE POSITION", Side::Sends).is_none());
    }

    #[test]
    fn its_pages() {
        let c = Catalogue::parse(FILE).unwrap();
        let hit = c.find("GEAR HANDLE POSITION", Side::Reads).unwrap();
        assert_eq!(c.category_page(0), "https://example.org/docs/vars/Gear.htm");
        assert_eq!(
            c.entry_page(hit),
            "https://example.org/docs/vars/Gear.htm#GEAR%20HANDLE%20POSITION"
        );
        // A command's, under the commands' own docs.
        let gear = c.find("GEAR_TOGGLE", Side::Sends).unwrap();
        assert_eq!(
            c.entry_page(gear),
            "https://example.org/docs/events/Misc_Events.htm#GEAR_TOGGLE"
        );
    }
}
