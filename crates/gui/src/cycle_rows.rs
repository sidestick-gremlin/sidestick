//! The cycle editor's pure parts (DESIGN.md "The cycle", its editor; sketch `docs/gui/cycle-editor.html`): a row added
//! by "Add row ›", its vJoy button a free one, and the rows as the closed card says them ("21 → 22 → G → Left click").
//! The egui part: [`crate::cycle_editor`].

use sidestick_core::cycle::CycleRow;
use sidestick_core::game::command::GameCommand;
use sidestick_core::game::value::{StepAct, ValueCommand};
use sidestick_core::input::InputRef;
use sidestick_core::keys::MouseButton;
use sidestick_core::macros::Target;
use sidestick_core::output::{VJOY_MAX_BUTTONS, VJoyButton, VJoyId};
use sidestick_core::profile::ActionKind;

use crate::target_form::{self, Kind};

/// What "Add row ›" offers before the add-ons. No device's button in a row.
pub const KINDS: [Kind; 3] = [Kind::VJoy, Kind::Key, Kind::Mouse];

/// The mouse buttons a row can click: the wheel isn't a click (refused when read, `sidestick_core::cycle::check_rows`).
pub const MOUSE: [MouseButton; 5] = [
    MouseButton::Left,
    MouseButton::Right,
    MouseButton::Middle,
    MouseButton::Back,
    MouseButton::Forward,
];

/// A new row of `kind` after `rows`. A vJoy button: on the vJoy device of the cycle's last vJoy row (else vJoy 1), the
/// first button neither `used` in the profile nor in the rows being edited (their copy isn't the profile's yet). A key
/// or a mouse button: one to change at once (its picker opens).
pub fn new_row(kind: Kind, rows: &[CycleRow], used: &[VJoyButton], fallback: VJoyId) -> CycleRow {
    CycleRow::tap(match kind {
        // A device's button is never offered.
        Kind::VJoy | Kind::Device => {
            let in_rows: Vec<VJoyButton> = (rows.iter())
                .filter_map(|r| match r.click()?.0 {
                    Target::VJoy(b) => Some(*b),
                    _ => None,
                })
                .collect();
            let device = in_rows.last().map_or(fallback, |b| b.device);
            let taken = |button| {
                let b = VJoyButton { device, button };
                used.contains(&b) || in_rows.contains(&b)
            };
            let button = (1..=VJOY_MAX_BUTTONS).find(|&n| !taken(n)).unwrap_or(1);
            Target::VJoy(VJoyButton { device, button })
        }
        Kind::Key => target_form::new_key(),
        Kind::Mouse => target_form::new_mouse(),
    })
}

/// A row as the closed card says it: a vJoy button by its number, a key by its name, a mouse button as a click.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RowWord {
    VJoy(u16),
    Key(String),
    Mouse(MouseButton),
    /// A command to a game, by its name.
    Command(String),
    /// A game value, by its name, and what the row does with it.
    Value {
        name: String,
        act: StepAct,
        unit: Option<crate::value_form::Unit>,
    },
    /// An axis put at a place.
    Axis(crate::set_axis_form::Said),
}

/// `value`: the game value a command is, if it's one; `axis`: an axis's name.
pub fn words<'a>(
    rows: &[CycleRow],
    value: impl Fn(&GameCommand) -> Option<&'a ValueCommand>,
    axis: impl Fn(InputRef) -> Option<String>,
) -> Vec<RowWord> {
    (rows.iter())
        .filter_map(|r| {
            if let Some(set) = r.set_axis() {
                return Some(RowWord::Axis(crate::set_axis_form::Said::of(set, &axis)));
            }
            Some(match r.click()?.0 {
                Target::VJoy(b) => RowWord::VJoy(b.button),
                Target::Key(k) => RowWord::Key(k.to_string()),
                Target::Mouse(m) => RowWord::Mouse(*m),
                Target::Game(c, StepAct::Send) => RowWord::Command(c.name.clone()),
                Target::Game(c, act) => {
                    let v = value(c);
                    RowWord::Value {
                        name: v.map_or(&c.name, |v| &v.event).clone(),
                        act: *act,
                        unit: v.map(crate::value_form::Unit::of),
                    }
                }
                Target::Device(_) => return None,
            })
        })
        .collect()
}

/// What a new row sending `command` does with it: as the last row when it's on the same control (the flaps' next notch is one
/// number away: the sketch), else the add-on's first choice.
pub fn next_act(
    rows: &[CycleRow],
    addon: &crate::model::AddonCommands,
    command: &GameCommand,
) -> StepAct {
    let last = rows.last().and_then(|r| r.click());
    match last {
        Some((Target::Game(c, act), _))
            if c.game == command.game && addon.label(c) == addon.label(command) =>
        {
            *act
        }
        _ => addon.first_step(command),
    }
}

/// The card's orange line: a new cycle left with no row, its editor never done (the app closed under it).
pub fn warning(kind: &ActionKind) -> Option<crate::model::LineWarning> {
    matches!(kind, ActionKind::Cycle { rows } if rows.is_empty())
        .then_some(crate::model::LineWarning::NoRows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::keys::KeyCombo;

    fn vjoy(device: u8, button: u16) -> VJoyButton {
        VJoyButton {
            device: VJoyId(device),
            button,
        }
    }

    fn row(b: VJoyButton) -> CycleRow {
        CycleRow::tap(Target::VJoy(b))
    }

    #[test]
    fn a_new_vjoy_row_takes_a_button_free_in_the_profile_and_the_rows() {
        let rows = [row(vjoy(2, 1)), row(vjoy(2, 3))];
        let used = [vjoy(2, 2), vjoy(2, 4), vjoy(1, 5)];
        assert_eq!(
            new_row(Kind::VJoy, &rows, &used, VJoyId(1)),
            row(vjoy(2, 5)),
            "the rows' vJoy device; 1 to 4 taken"
        );
        assert_eq!(
            new_row(Kind::VJoy, &[], &used, VJoyId(3)),
            row(vjoy(3, 1)),
            "the input's vJoy device"
        );
    }

    #[test]
    fn a_key_or_a_mouse_row_starts_on_one_to_change() {
        assert_eq!(
            new_row(Kind::Key, &[], &[], VJoyId(1)),
            CycleRow::tap(target_form::new_key())
        );
        assert_eq!(
            new_row(Kind::Mouse, &[], &[], VJoyId(1)),
            CycleRow::tap(Target::Mouse(MouseButton::Left))
        );
        assert!(!MOUSE.contains(&MouseButton::WheelUp));
        // Each kind's new row is one the profile takes.
        let rows: Vec<CycleRow> = (KINDS.iter())
            .map(|&k| new_row(k, &[], &[], VJoyId(1)))
            .collect();
        assert_eq!(sidestick_core::cycle::check_rows(&rows), Ok(()));
    }

    #[test]
    fn a_cycle_waits_for_two_rows() {
        let one = [row(vjoy(1, 21))];
        let two = [row(vjoy(1, 21)), row(vjoy(1, 22))];
        for (rows, waits) in [(&[][..], true), (&one[..], true), (&two[..], false)] {
            assert_eq!(crate::cycle_sync::waits(rows), waits);
        }
        let cycle = |rows: &[CycleRow]| ActionKind::Cycle {
            rows: rows.to_vec(),
        };
        let none = Some(crate::model::LineWarning::NoRows);
        assert_eq!(warning(&cycle(&[])), none);
        assert_eq!(warning(&cycle(&two)), None);
    }

    #[test]
    fn the_card_says_each_row_by_its_kind() {
        let rows = [
            row(vjoy(1, 21)),
            CycleRow::tap(Target::Key(KeyCombo::parse("G").unwrap())),
            CycleRow::tap(Target::Mouse(MouseButton::Left)),
        ];
        assert_eq!(
            words(&rows, |_| None, |_| None),
            [
                RowWord::VJoy(21),
                RowWord::Key("G".into()),
                RowWord::Mouse(MouseButton::Left)
            ]
        );
        // A value's rows: its name once, a mixed cycle each its own; a new row starts from the last one's.
        use sidestick_core::game::value::Amount;
        let set = |name: &str, to| {
            let c = GameCommand::typed("msfs", name).unwrap();
            CycleRow::tap(Target::Game(c, StepAct::Set(Amount::new(to).unwrap())))
        };
        let w = crate::i18n::Words::english();
        let knob = |_| Some("Knob".to_string());
        let said =
            |rows: &[CycleRow]| crate::describe::cycle_rows(&w, &words(rows, |_| None, knob));
        let flaps = [set("FLAPS_SET", 0.0), set("FLAPS_SET", 33.0)];
        assert_eq!(said(&flaps), "FLAPS_SET: 0 → 33");
        let mixed = [flaps[1].clone(), row(vjoy(1, 21))];
        assert_eq!(said(&mixed), "FLAPS_SET 33 → 21");
        // Axes set, the same.
        let put = |to| -> CycleRow {
            let axis = Some(sidestick_core::stepped::stepped_input(0));
            sidestick_core::set_axis::SetAxis { axis, to }.into()
        };
        let presets = [put(21.0), put(-15.5), put(0.0)];
        assert_eq!(said(&presets), "Knob: 21 % → -15.5 % → 0 %");
        assert_eq!(said(&[put(21.0), row(vjoy(1, 7))]), "Knob 21 % → 7");
    }
}
