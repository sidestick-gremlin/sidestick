//! The cycle synced to the game, its editor's pure part (DESIGN.md "The cycle", "Its editor, synced to the game"; sketch
//! `docs/gui/cycle-sync.html`): what "Follows ⌄" offers, the values dealt to the rows 1 for 1 in the input's order, the
//! rows moved, deleted and added with the values staying by place, and what the editor says under the list. No egui:
//! tested anywhere. Drawn by [`crate::cycle_editor`].

use sidestick_core::cycle::{CycleRow, Plays};
use sidestick_core::input::{DeviceId, InputRef};

use sidestick_core::level::Level;

use crate::i18n::Words;
use crate::model::{GameLine, GameName, NameCheck};

/// One input a cycle can follow: a game state with its values, in the input's order (its add-on's table; for a name of
/// the user's, its rows in the "+ Add…" form: the view gives them in that order).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Followable {
    pub device: DeviceId,
    /// Its key ("GEAR HANDLE POSITION", "L:XMLVAR_Gear_Lever").
    pub state: String,
    /// Its add-on's name for it ("Gear handle"), its key otherwise.
    pub label: String,
    /// Its values now, by word: a word its add-on's list or the user's name no longer has is left out (a row on it shows
    /// it gone).
    pub values: Vec<(String, InputRef)>,
    /// One of the user's names: under their heading in the menu.
    pub yours: bool,
    /// Its add-on is on this PC.
    pub here: bool,
}

/// Every input with values the view knows, in its order: the add-ons' states and the user's names with words. One whose
/// words are all gone stays (a cycle following it shows them gone); the menu leaves it out.
pub fn followables(games: &[GameLine]) -> Vec<Followable> {
    let mut out: Vec<Followable> = Vec::new();
    for g in games {
        let GameName::State { state, is } = &g.name else {
            continue;
        };
        let at = match (out.iter()).position(|f| f.device == g.input.device && f.state == *state) {
            Some(at) => at,
            None => {
                out.push(Followable {
                    device: g.input.device,
                    state: state.clone(),
                    label: g.label.clone().unwrap_or_else(|| state.clone()),
                    values: Vec::new(),
                    yours: g.yours,
                    here: g.check != NameCheck::NotChecked,
                });
                out.len() - 1
            }
        };
        if g.check != NameCheck::Missing {
            out[at].values.push((is.clone(), g.input));
        }
    }
    out
}

/// What "Follows ⌄" offers: the inputs with values of the profile's add-ons on this PC (EDGE_CASES P22: one that isn't in the
/// profile is never read).
pub fn offered(all: &[Followable], in_profile: impl Fn(DeviceId) -> bool) -> Vec<Followable> {
    (all.iter())
        .filter(|f| f.here && !f.values.is_empty() && in_profile(f.device))
        .cloned()
        .collect()
}

/// Whether "Follows ⌄" shows: there's something to follow, or the cycle already follows an input.
pub fn shown(offered: &[Followable], following: Option<&Followable>) -> bool {
    following.is_some() || !offered.is_empty()
}

/// The input the cycle follows: the one its first tag with a game line names (a tag with none, not reachable from the GUI,
/// skipped rather than the cycle read as following nothing). None: it counts the presses.
pub fn following<'a>(
    rows: &[CycleRow],
    all: &'a [Followable],
    games: &[GameLine],
) -> Option<&'a Followable> {
    let (tag, line) = (rows.iter().filter_map(|r| r.sets))
        .find_map(|tag| Some((tag, games.iter().find(|g| g.input == tag)?)))?;
    let GameName::State { state, .. } = &line.name else {
        return None;
    };
    all.iter()
        .find(|f| f.device == tag.device && f.state == *state)
}

/// "Follows" picked: the values dealt afresh, row 1 the first, and so on; past the last value none (orange). Nothing:
/// every tag gone, the cycle counts the presses.
pub fn deal(rows: &mut [CycleRow], to: Option<&Followable>) {
    for (i, r) in rows.iter_mut().enumerate() {
        r.sets = to.and_then(|f| f.values.get(i)).map(|&(_, input)| input);
    }
}

/// A row dragged: its button moves, the values stay with their places.
pub fn move_row(rows: &mut [CycleRow], from: usize, to: usize) {
    if from >= rows.len() || to >= rows.len() || from == to {
        return;
    }
    let tags: Vec<Option<InputRef>> = rows.iter().map(|r| r.sets).collect();
    let row = rows[from].clone();
    let mut list: Vec<CycleRow> = rows.to_vec();
    list.remove(from);
    list.insert(to, row);
    for ((r, new), tag) in rows.iter_mut().zip(list).zip(tags) {
        *r = CycleRow {
            plays: new.plays,
            sets: tag,
        };
    }
}

/// A row deleted: those under it move up into the places above, the values staying; the last place's value goes.
pub fn delete_row(rows: &mut Vec<CycleRow>, i: usize) {
    if i >= rows.len() {
        return;
    }
    let tags: Vec<Option<InputRef>> = rows.iter().map(|r| r.sets).collect();
    rows.remove(i);
    for (r, tag) in rows.iter_mut().zip(tags) {
        r.sets = tag;
    }
}

/// The value a row added gets: the first of the input's values no row has yet; none past them.
pub fn next_value(rows: &[CycleRow], following: Option<&Followable>) -> Option<InputRef> {
    let f = following?;
    let taken: Vec<InputRef> = rows.iter().filter_map(|r| r.sets).collect();
    (f.values.iter())
        .map(|&(_, input)| input)
        .find(|i| !taken.contains(i))
}

/// What a row of a synced cycle shows after its chip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowValue {
    /// "→ Up".
    Value(String),
    /// "→ ⚠ Off, gone", orange: a word its input no longer has (never shifted onto another button).
    Gone(String),
    /// "→ ⚠ no value", orange: past the input's last value.
    NoValue,
}

/// Each row's value, None when the cycle follows nothing.
pub fn row_values(
    rows: &[CycleRow],
    following: Option<&Followable>,
    games: &[GameLine],
) -> Option<Vec<RowValue>> {
    let f = following?;
    Some(
        (rows.iter())
            .map(|r| match r.sets {
                None => RowValue::NoValue,
                Some(tag) => match f.values.iter().find(|(_, i)| *i == tag) {
                    Some((word, _)) => RowValue::Value(word.clone()),
                    // A word gone, read from the view's line (the profile keeps the word it reads). No line at all (not
                    // reachable from the GUI): no value, never "⚠ , gone".
                    None => word_of(games, tag).map_or(RowValue::NoValue, RowValue::Gone),
                },
            })
            .collect(),
    )
}

fn word_of(games: &[GameLine], tag: InputRef) -> Option<String> {
    match &games.iter().find(|g| g.input == tag)?.name {
        GameName::State { is, .. } => Some(is.clone()),
        _ => None,
    }
}

/// What the editor says under the list, the worst first.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Levels {
    /// Rows past the last value ("no value"): how many to remove. Done waits.
    pub extra: usize,
    /// The words gone, each with its row (counted from 1).
    pub gone: Vec<(String, usize)>,
    /// The values no row has (yellow): the cycle can't tell where the game is then.
    pub unrowed: Vec<String>,
    /// Its add-on isn't on this PC: the cycle counts the presses.
    pub away: bool,
}

pub fn levels(rows: &[CycleRow], following: Option<&Followable>, games: &[GameLine]) -> Levels {
    let (Some(f), Some(values)) = (following, row_values(rows, following, games)) else {
        return Levels::default();
    };
    let taken: Vec<InputRef> = rows.iter().filter_map(|r| r.sets).collect();
    Levels {
        extra: values.iter().filter(|v| **v == RowValue::NoValue).count(),
        gone: (values.iter().enumerate())
            .filter_map(|(i, v)| match v {
                RowValue::Gone(w) => Some((w.clone(), i + 1)),
                _ => None,
            })
            .collect(),
        unrowed: (f.values.iter())
            .filter(|(_, i)| !taken.contains(i))
            .map(|(w, _)| w.clone())
            .collect(),
        away: !f.here,
    }
}

/// The file holds no cycle of fewer than two rows nor a half-tagged one: while it has too few, or a row has no value beside tagged
/// ones, the editor's changes wait in it (Done grayed, Esc does nothing, Cancel puts back the cycle as the editor opened it).
pub fn waits(rows: &[CycleRow]) -> bool {
    too_few(rows) || half_tagged(rows)
}

pub fn too_few(rows: &[CycleRow]) -> bool {
    rows.len() < sidestick_core::cycle::MIN_ROWS
}

fn half_tagged(rows: &[CycleRow]) -> bool {
    let tagged = rows.iter().filter(|r| r.sets.is_some()).count();
    tagged != 0 && tagged != rows.len()
}

/// One line under the editor's list: its level, its title (said in its level's color) and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub level: Level,
    pub title: Option<String>,
    pub text: String,
}

impl Line {
    fn new(level: Level, text: String) -> Self {
        Self {
            level,
            title: None,
            text,
        }
    }

    /// Its title and text in one ("Down has no row: when the game…"): the card's hover.
    pub fn words(&self) -> String {
        match &self.title {
            Some(t) => format!("{t} {}", self.text),
            None => self.text.clone(),
        }
    }
}

/// The lines under the editor's list in words, the worst first, each at its level, and Done's reason when it waits:
/// rows past the last value, a word gone, its add-on away (orange), values with no row (yellow). `addon`: its add-on's
/// name ("MSFS"). The stack's card shows the first on hover.
pub fn lines(
    w: &Words,
    rows: &[CycleRow],
    f: &Followable,
    addon: &str,
    games: &[GameLine],
) -> (Vec<Line>, Option<String>) {
    let l = levels(rows, Some(f), games);
    // "1 value", "2 values": its own plural, apart from {n} (the rows to remove).
    let values_n = w.count("cycle_editor.follows_values", f.values.len(), &[]);
    let rows_n = rows.len().to_string();
    let args = [
        ("input", f.label.as_str()),
        ("values", values_n.as_str()),
        ("rows", rows_n.as_str()),
    ];
    let mut out = Vec::new();
    let mut done = None;
    if l.extra > 0 {
        out.push(Line::new(
            Level::Orange,
            w.count("cycle_editor.level_extra", l.extra, &args),
        ));
        done = Some(w.count("cycle_editor.done_extra", l.extra, &args));
    }
    for (word, row) in &l.gone {
        // Every word gone: the menu no longer offers {input}, so "pick it again" can't be done.
        let key = match (f.yours, f.values.is_empty()) {
            (true, false) => "cycle_editor.level_gone_yours",
            (false, false) => "cycle_editor.level_gone",
            (true, true) => "cycle_editor.level_gone_all_yours",
            (false, true) => "cycle_editor.level_gone_all",
        };
        let row = row.to_string();
        let args = [
            ("word", word.as_str()),
            ("input", f.label.as_str()),
            ("row", row.as_str()),
            ("addon", addon),
        ];
        out.push(Line::new(Level::Orange, w.get(key, &args)));
    }
    if l.away {
        out.push(Line::new(
            Level::Orange,
            w.get("cycle_editor.level_away", &[("addon", addon)]),
        ));
    }
    if !l.unrowed.is_empty() {
        // Its title in yellow, "Down has no row:" (one line all quiet would go unnoticed).
        let title = w.count(
            "cycle_editor.level_unrowed_title",
            l.unrowed.len(),
            &[("values", &w.list(&l.unrowed))],
        );
        out.push(Line {
            level: Level::Yellow,
            title: Some(title),
            text: w.get("cycle_editor.level_unrowed", &[]),
        });
    }
    (out, done)
}

/// Rows standing for their tags alone (the stack's card has the tags, not the steps).
pub fn tagged(tags: &[Option<InputRef>]) -> Vec<CycleRow> {
    (tags.iter())
        .map(|&sets| CycleRow {
            plays: Plays::Steps(sidestick_core::macros::Macro::new(Vec::new())),
            sets,
        })
        .collect()
}

/// The add-ons by their tab's name ("MSFS"), else their game: "Follows ⌄" groups the inputs by add-on.
pub fn addon_names(devices: &[crate::model::DeviceTab]) -> Vec<(DeviceId, String)> {
    (devices.iter())
        .filter_map(|d| {
            let game = d.addon.as_ref()?;
            let name = if d.label.is_empty() { game } else { &d.label };
            Some((d.id, name.clone()))
        })
        .collect()
}

/// The stack card's title for a cycle following the game: "follows Gear lever", and its first problem's line (the ⚠'s
/// hover; DESIGN.md "Its card in the stack"). None: it counts the presses.
pub fn card(
    w: &Words,
    tags: &[Option<InputRef>],
    games: &[GameLine],
    addons: &[(DeviceId, String)],
) -> Option<(String, Option<String>)> {
    let rows = tagged(tags);
    let all = followables(games);
    let f = following(&rows, &all, games)?;
    let addon = (addons.iter())
        .find(|(d, _)| *d == f.device)
        .map_or_else(|| f.device.to_string(), |(_, n)| n.clone());
    let (lines, _) = lines(w, &rows, f, &addon, games);
    let problem = (lines.into_iter())
        .find(|l| l.level == Level::Orange)
        .map(|l| l.words());
    Some((
        w.get("cycle_editor.card_follows", &[("input", &f.label)]),
        problem,
    ))
}

#[cfg(test)]
mod tests;
