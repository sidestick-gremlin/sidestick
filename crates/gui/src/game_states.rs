//! The Game states tab's pure part (IDEAS.md "The game state layer", point 6; sketch `docs/gui/game-states-tab.html`):
//! a config's entries in words ("Airplane piston 2"), its line under the name ("Airplane piston 2 +1 more"), its
//! tooltip, and what the conditions editor offers for an entry (the add-on's states, one value per state, one game).
//! No egui: tested anywhere.

use sidestick_core::input::{DeviceId, InputRef};

use crate::i18n::Words;
use crate::model::{GameLine, GameName};

/// An entry in one line, in the add-on's state order, the first letter up: its values alone when each can only be one
/// state's ("Airplane piston 2": its values only); a value other states have too ("yes", "on",
/// "helicopter") with its state's name, after a comma ("Yes" alone says nothing of "on-ground"):
/// "Airplane piston 2, on-ground yes". An input the view doesn't know is left out.
pub fn entry_text(games: &[GameLine], entry: &[InputRef]) -> String {
    let mut values: Vec<(usize, &str, &str)> = (entry.iter())
        .filter_map(|&i| {
            let at = games.iter().position(|g| g.input == i)?;
            match &games[at].name {
                GameName::State { state, is } => Some((at, state.as_str(), is.as_str())),
                _ => None,
            }
        })
        .collect();
    values.sort_unstable();
    // Another state of the same add-on has this value too.
    // A state its add-on marks `plain` reads its values alone (the MSFS category: "Helicopter").
    let shared = |at: usize, state: &str, is: &str| {
        !games[at].plain && (games.iter()).any(|g| {
            g.input.device == games[at].input.device
                && matches!(&g.name, GameName::State { state: s, is: v } if s != state && v == is)
        })
    };
    let alone: Vec<&str> = (values.iter())
        .filter(|(at, s, v)| !shared(*at, s, v))
        .map(|(_, _, v)| *v)
        .collect();
    let named = (values.iter())
        .filter(|(at, s, v)| shared(*at, s, v))
        // With its add-on's name for the state ("On ground yes"), its key otherwise.
        .map(|(at, s, v)| format!("{} {v}", games[*at].label.as_deref().unwrap_or(s)));
    let text = (!alone.is_empty())
        .then(|| alone.join(" "))
        .into_iter()
        .chain(named)
        .collect::<Vec<_>>()
        .join(", ");
    let mut chars = text.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// The line under a config's name on the actions page: its first entry, the others counted; "Used for nothing yet".
pub fn summary(w: &Words, games: &[GameLine], entries: &[Vec<InputRef>]) -> String {
    match entries {
        [] => w.get("game_states.unused", &[]),
        [one] => entry_text(games, one),
        [first, rest @ ..] => w.get(
            "game_states.more",
            &[
                ("entry", &entry_text(games, first)),
                ("n", &rest.len().to_string()),
            ],
        ),
    }
}

/// Every entry, one a line, "or" between them: the tooltip on a config's name.
pub fn tooltip(w: &Words, games: &[GameLine], entries: &[Vec<InputRef>]) -> String {
    let or = w.get("game_states.or", &[]);
    (entries.iter())
        .map(|e| entry_text(games, e))
        .collect::<Vec<_>>()
        .join(&format!("\n{or} "))
}

/// One state the conditions editor offers for an entry, with its values (its add-on's inputs), in the add-on's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateChoice {
    pub device: DeviceId,
    pub state: String,
    /// Its add-on's name for it ("Engine count"), its key otherwise.
    pub label: String,
    pub values: Vec<(String, InputRef)>,
}

/// What "+ Condition" offers in an entry: the add-ons' states by name, A to Z, each one's values in
/// its list's order (retracted, deploying, deployed: an order of their own); once the entry holds a value, only its
/// game's (one game per entry), and never a state it already holds (one value per state).
pub fn choices(games: &[GameLine], draft: &[InputRef]) -> Vec<StateChoice> {
    let state_of = |i: InputRef| {
        (games.iter())
            .find(|g| g.input == i)
            .and_then(|g| match &g.name {
                GameName::State { state, .. } => Some(state.as_str()),
                _ => None,
            })
    };
    let game = draft.first().map(|i| i.device);
    let held: Vec<&str> = draft.iter().filter_map(|&i| state_of(i)).collect();
    let mut out: Vec<StateChoice> = Vec::new();
    for g in games {
        let GameName::State { state, is } = &g.name else {
            continue;
        };
        if game.is_some_and(|d| d != g.input.device) || held.contains(&state.as_str()) {
            continue;
        }
        match (out.iter_mut()).find(|c| c.device == g.input.device && c.state == *state) {
            Some(c) => c.values.push((is.clone(), g.input)),
            None => out.push(StateChoice {
                device: g.input.device,
                state: state.clone(),
                label: g.label.clone().unwrap_or_else(|| state.clone()),
                values: vec![(is.clone(), g.input)],
            }),
        }
    }
    out.sort_by_cached_key(|c| c.label.to_lowercase());
    out
}

/// Whether any add-on gives states to pick: else "+ Add…" is grayed with its hint (no add-on installed).
pub fn has_states(games: &[GameLine]) -> bool {
    (games.iter()).any(|g| matches!(g.name, GameName::State { .. }))
}

#[cfg(test)]
mod tests {
    use sidestick_core::input::Control;

    use super::*;
    use crate::model::NameCheck;

    fn line(game: &str, n: u16, state: &str, is: &str) -> GameLine {
        GameLine {
            input: InputRef {
                device: DeviceId::game(game),
                control: Control::Button(n),
            },
            name: GameName::State {
                state: state.into(),
                is: is.into(),
            },
            check: NameCheck::There,
            label: None,
            plain: false,
            yours: false,
            unit: None,
        }
    }

    /// The MSFS add-on's real order (`addons/msfs/addon.toml`): category, engine type, engine count; then another game.
    fn games() -> Vec<GameLine> {
        vec![
            line("msfs", 5, "category", "airplane"),
            line("msfs", 6, "category", "helicopter"),
            line("msfs", 1, "engine-type", "piston"),
            line("msfs", 2, "engine-type", "turboprop"),
            line("msfs", 3, "engine-count", "1"),
            line("msfs", 4, "engine-count", "2"),
            line("sc", 1, "seat", "turret"),
            line("msfs", 7, "on-ground", "no"),
            line("msfs", 8, "on-ground", "yes"),
            line("msfs", 9, "retractable", "no"),
            line("msfs", 10, "retractable", "yes"),
        ]
    }

    fn at(games: &[GameLine], n: usize) -> InputRef {
        games[n].input
    }

    #[test]
    fn an_entry_reads_its_values_in_the_add_ons_order() {
        let g = games();
        // Given in any order (the profile keeps a row sorted by its numbers): read in the states' order.
        let twin_piston = [at(&g, 5), at(&g, 0), at(&g, 2)];
        assert_eq!(entry_text(&g, &twin_piston), "Airplane piston 2");
        assert_eq!(entry_text(&g, &[at(&g, 1)]), "Helicopter");
        // A value other states share says its state ("Yes" alone says nothing).
        assert_eq!(entry_text(&g, &[at(&g, 8)]), "On-ground yes");
        assert_eq!(
            entry_text(&g, &[at(&g, 8), at(&g, 5), at(&g, 2), at(&g, 0)]),
            "Airplane piston 2, on-ground yes"
        );
        assert_eq!(entry_text(&g, &[]), "");
    }

    /// With the add-on's names: a shared value says its state's name. The real MSFS list shares
    /// "helicopter" between the category and the engine type: it says which.
    #[test]
    fn a_shared_value_says_its_states_name() {
        let named = |mut l: GameLine, label: &str| {
            l.label = Some(label.into());
            l
        };
        let g = vec![
            named(line("msfs", 1, "category", "airplane"), "Aircraft category"),
            named(
                line("msfs", 2, "category", "helicopter"),
                "Aircraft category",
            ),
            named(line("msfs", 3, "engine-type", "piston"), "Engine type"),
            named(line("msfs", 4, "engine-type", "helicopter"), "Engine type"),
            named(line("msfs", 5, "on-ground", "no"), "On ground"),
            named(line("msfs", 6, "on-ground", "yes"), "On ground"),
            named(line("msfs", 7, "retractable", "yes"), "Retractable gear"),
        ];
        assert_eq!(entry_text(&g, &[g[5].input]), "On ground yes");
        assert_eq!(
            entry_text(&g, &[g[1].input]),
            "Aircraft category helicopter"
        );
        assert_eq!(entry_text(&g, &[g[0].input, g[2].input]), "Airplane piston");
        assert_eq!(choices(&g, &[])[1].label, "Engine type");
        let w = Words::english();
        assert_eq!(crate::game_lines::name(&w, &g[5]), "On ground is Yes");
    }

    #[test]
    fn the_line_under_a_name_counts_the_others() {
        let w = Words::english();
        let g = games();
        let entries = vec![
            vec![at(&g, 0), at(&g, 5), at(&g, 2)],
            vec![at(&g, 0), at(&g, 5), at(&g, 3)],
        ];
        assert_eq!(summary(&w, &g, &entries), "Airplane piston 2 +1 more");
        assert_eq!(summary(&w, &g, &entries[..1]), "Airplane piston 2");
        assert_eq!(summary(&w, &g, &[]), "Used for nothing yet");
        assert_eq!(
            tooltip(&w, &g, &entries),
            "Airplane piston 2\nor Airplane turboprop 2"
        );
    }

    #[test]
    fn an_entry_is_offered_one_game_and_each_state_once() {
        let g = games();
        let states = |draft: &[InputRef]| {
            (choices(&g, draft).into_iter())
                .map(|c| c.state)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            states(&[]),
            [
                "category",
                "engine-count",
                "engine-type",
                "on-ground",
                "retractable",
                "seat"
            ],
            "every add-on's, A to Z by name (\"Aircraft category\", \"engine-count\", \"Engine type\"…)"
        );
        assert_eq!(
            states(&[at(&g, 0)]),
            ["engine-count", "engine-type", "on-ground", "retractable"],
            "its game's, the category gone"
        );
        let category = &choices(&g, &[])[0];
        assert_eq!(
            (category.values.iter())
                .map(|(v, _)| v.as_str())
                .collect::<Vec<_>>(),
            ["airplane", "helicopter"]
        );
        assert!(has_states(&g));
        assert!(!has_states(&[]));
    }
}
