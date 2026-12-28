//! Game inputs by name (game telemetry 3b, PR 3): what the GUI says for one ("hull", "gear is deployed") and where an
//! add-on's live values land on the GUI's own lines. Pure: no egui, tested anywhere.

use sidestick_core::input::{InputRef, InputValue};

use crate::i18n::Words;
use crate::model::{GameLine, GameName, LiveInputs};

/// The game input `input` is, if it is one the view knows.
pub fn find(games: &[GameLine], input: InputRef) -> Option<&GameLine> {
    games.iter().find(|g| g.input == input)
}

/// "Hull", "Engine count is 2": its add-on's name for it when its list has one, its key otherwise ("gear is deployed");
/// a state's value with a capital.
pub fn name(w: &Words, line: &GameLine) -> String {
    let label = line.label.as_deref();
    match &line.name {
        GameName::Value(v) | GameName::Number(v) => {
            w.get("device.game_value", &[("name", label.unwrap_or(v))])
        }
        GameName::State { state, is } => w.get(
            "device.game_state",
            &[("state", label.unwrap_or(state)), ("is", &capital(is))],
        ),
    }
}

/// An add-on's inputs sorted by name as shown, A to Z; its list file's order stays underneath. Anything else (a stick's
/// inputs, an input the view has no name for) keeps its order, after the named ones. Case aside; the language's accents
/// not folded.
/// `yours_apart`: the user's names after the add-on's own, each part A to Z (the device view, under
/// "Your readings"); else one list (the pickers).
pub fn by_name<'a, T>(
    w: &Words,
    games: &[GameLine],
    items: &'a [T],
    yours_apart: bool,
    input: impl Fn(&T) -> Option<InputRef>,
) -> Vec<&'a T> {
    let mut out: Vec<(Option<(bool, String)>, &T)> = (items.iter())
        .map(|t| {
            let key = (input(t))
                .filter(|i| i.device.is_game())
                .and_then(|i| find(games, i))
                .map(|g| (yours_apart && g.yours, sort_name(w, g)));
            (key, t)
        })
        .collect();
    if out.iter().all(|(k, _)| k.is_none()) {
        return items.iter().collect();
    }
    out.sort_by(|a, b| match (&a.0, &b.0) {
        (Some(x), Some(y)) => x.cmp(y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });
    out.into_iter().map(|(_, t)| t).collect()
}

/// What [`by_name`] sorts on: a state by its own name only, so its values stay together in their list's order
/// (retracted, deploying, deployed: an order of their own; the sort is stable); anything else by its name as shown.
fn sort_name(w: &Words, line: &GameLine) -> String {
    match &line.name {
        GameName::State { state, .. } => line.label.as_deref().unwrap_or(state).to_lowercase(),
        _ => name(w, line).to_lowercase(),
    }
}

/// The first letter up: a state's value as shown ("Airplane").
pub fn capital(s: &str) -> String {
    let mut chars = s.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// `live` with each add-on's values on the GUI's lines (its numbers, [`GameLine::input`]): a value as an axis, a
/// state's value as a button held while it is the state's. The engine sends them by name: what the add-on says, read or
/// not by the profile.
pub fn live(live: &LiveInputs, games: &[GameLine]) -> LiveInputs {
    let mut out = live.clone();
    for g in games {
        let Some(now) = live.games.get(&g.input.device) else {
            continue;
        };
        match &g.name {
            GameName::Value(v) => {
                if let Some(&x) = now.values.get(v) {
                    out.axes.insert(g.input, x);
                }
            }
            GameName::State { state, is } => {
                if now.states.get(state) == Some(is) {
                    out.buttons.insert(g.input);
                }
            }
            GameName::Number(n) => {
                if let Some(&x) = now.numbers.get(n) {
                    out.numbers.insert(g.input, x);
                }
            }
        }
    }
    out
}

/// One game input's value now, as a device's (the condition form's live state).
pub fn value(live: &LiveInputs, line: &GameLine) -> Option<InputValue> {
    let now = live.games.get(&line.input.device)?;
    match &line.name {
        GameName::Value(v) => now.values.get(v).map(|&x| InputValue::Axis(x)),
        GameName::State { state, is } => now.states.get(state).map(|s| InputValue::Button(s == is)),
        GameName::Number(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use sidestick_core::input::{Control, DeviceId};

    use super::*;
    use crate::model::{GameNow, NameCheck};

    /// An add-on's inputs A to Z by the name shown (its label when it has one), case aside; a stick's and one with no
    /// name kept in their order, after.
    #[test]
    fn an_add_ons_inputs_list_by_name() {
        let w = Words::english();
        let mut speed = line(Control::Value(3), GameName::Value("speed".into()));
        speed.label = Some("Airspeed".into());
        let gear = line(
            Control::Button(1),
            GameName::State {
                state: "gear".into(),
                is: "down".into(),
            },
        );
        let hull = line(Control::Value(1), GameName::Value("hull".into()));
        // A state's values keep their list's order ("up" before "down" here), not A to Z.
        let up = line(
            Control::Button(0),
            GameName::State {
                state: "gear".into(),
                is: "up".into(),
            },
        );
        let games = [hull, gear, speed, up];
        let at = |c: Control| InputRef {
            device: DeviceId::game("star-citizen"),
            control: c,
        };
        let items = [
            Control::Value(1),
            Control::Value(9),
            Control::Button(0),
            Control::Button(1),
            Control::Value(3),
        ];
        let order = by_name(&w, &games, &items, false, |&c| Some(at(c)));
        assert_eq!(
            order,
            [&items[4], &items[2], &items[3], &items[0], &items[1]]
        );
        let stick = DeviceId(uuid::Uuid::from_u128(1));
        let order = by_name(&w, &games, &items, false, |&c| {
            Some(InputRef {
                device: stick,
                control: c,
            })
        });
        assert_eq!(
            order,
            items.iter().collect::<Vec<_>>(),
            "a stick's own order"
        );
        // One of the user's names ("Altimeter"): among the others in a picker, after the add-on's own in the device
        // view, each part A to Z.
        let mut alt = line(Control::Value(5), GameName::Value("ALT".into()));
        alt.label = Some("Altimeter".into());
        alt.yours = true;
        let mut fuel = line(Control::Value(6), GameName::Value("FUEL".into()));
        fuel.yours = true;
        let games = [games.to_vec(), vec![alt, fuel]].concat();
        let items = [
            Control::Value(6),
            Control::Value(1),
            Control::Value(5),
            Control::Value(3),
        ];
        let one = by_name(&w, &games, &items, false, |&c| Some(at(c)));
        assert_eq!(one, [&items[3], &items[2], &items[0], &items[1]]);
        let apart = by_name(&w, &games, &items, true, |&c| Some(at(c)));
        assert_eq!(apart, [&items[3], &items[1], &items[2], &items[0]]);
    }

    fn line(control: Control, name: GameName) -> GameLine {
        GameLine {
            input: InputRef {
                device: DeviceId::game("star-citizen"),
                control,
            },
            name,
            check: NameCheck::There,
            label: None,
            plain: false,
            yours: false,
            unit: None,
        }
    }

    #[test]
    fn an_add_ons_values_land_on_the_guis_lines_by_name() {
        let hull = line(Control::Value(2), GameName::Value("hull".into()));
        let fuel = line(Control::Value(1), GameName::Value("fuel".into()));
        let deployed = line(
            Control::Button(2),
            GameName::State {
                state: "gear".into(),
                is: "deployed".into(),
            },
        );
        let retracted = line(
            Control::Button(1),
            GameName::State {
                state: "gear".into(),
                is: "retracted".into(),
            },
        );
        let games = [
            hull.clone(),
            fuel.clone(),
            deployed.clone(),
            retracted.clone(),
        ];
        let mut now = LiveInputs::default();
        let mut sc = GameNow::default();
        sc.values.insert("hull".into(), 0.5);
        sc.states.insert("gear".into(), "deployed".into());
        now.games.insert(hull.input.device, sc);
        let out = live(&now, &games);
        assert_eq!(out.axes.get(&hull.input), Some(&0.5));
        assert!(!out.axes.contains_key(&fuel.input), "not set yet: no value");
        assert!(out.buttons.contains(&deployed.input));
        assert!(!out.buttons.contains(&retracted.input));
        assert_eq!(value(&now, &retracted), Some(InputValue::Button(false)));
        assert_eq!(value(&now, &fuel), None);
    }

    /// A number lands on its line in its unit (the input line's "232 kt").
    #[test]
    fn a_number_lands_on_its_line_in_its_unit() {
        let speed = line(Control::Number(1), GameName::Number("airspeed".into()));
        let mut now = LiveInputs::default();
        let mut sim = GameNow::default();
        sim.numbers.insert("airspeed".into(), 232.0);
        now.games.insert(speed.input.device, sim);
        let out = live(&now, std::slice::from_ref(&speed));
        assert_eq!(out.numbers.get(&speed.input), Some(&232.0));
        assert!(out.axes.is_empty(), "never an axis");
    }
}
