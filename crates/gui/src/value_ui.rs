//! A game value's line drawn (the sketches `docs/gui/value-command-editor.html` and `value-command-rows.html`): its choice,
//! a step's way, its number, "Wrap around". The same line in a button's editor, a macro's step and a cycle's row; what it
//! offers and says is [`crate::value_form`]'s.

use eframe::egui::{self, RichText};
use sidestick_core::game::command::GameCommand;
use sidestick_core::game::value::{Act, Amount, StepAct, ValueCommand, ValueProblem};
use sidestick_core::level::Level;

use crate::i18n::Words;
use crate::model::AddonCommands;
use crate::theme::{self, DARK, Hint};
use crate::value_form::{self as form, Choice, Kept, Place};

/// The choice and its number, in the caller's row: "Set to" alone on a value with nothing else to pick. One that can't play
/// (no number, a choice it doesn't offer) has none picked: a click on one mends it.
pub fn line(
    ui: &mut egui::Ui,
    w: &Words,
    v: &ValueCommand,
    act: &mut Act,
    kept: &mut Kept,
    place: Place,
) {
    let offered = form::choices(v, place);
    if offered.is_empty() {
        return;
    }
    let now = Choice::of(*act).and_then(|c| offered.iter().position(|o| *o == c));
    match (&offered[..], now) {
        ([only], Some(_)) => {
            ui.label(RichText::new(only.words(w)).color(DARK.faint));
        }
        _ => {
            let words: Vec<String> = offered.iter().map(|c| c.words(w)).collect();
            let picked = ui.push_id("choice", |ui| {
                theme::segmented(ui, &words, now.unwrap_or(usize::MAX))
            });
            if let Some(i) = picked.inner {
                *act = kept.pick(v, *act, offered[i]);
            }
        }
    }
    if now.is_none() {
        return;
    }
    if let Some(up) = form::goes_up(*act) {
        let words = [w.get("value.up", &[]), w.get("value.down", &[])];
        let picked = ui.push_id("way", |ui| {
            theme::segmented(ui, &words, usize::from(!up)).is_some()
        });
        if picked.inner {
            *act = form::turned(*act, !up);
        }
    }
    let Some(n) = form::amount(*act) else {
        return;
    };
    if v.switch {
        let words = [form::on_off(w, true), form::on_off(w, false)];
        let picked = ui.push_id("on-off", |ui| {
            theme::segmented(ui, &words, usize::from(n.is_zero()))
        });
        if let Some(i) = picked.inner {
            let to = if i == 0 { 1000 } else { 0 };
            *act = form::with_amount(v, *act, Amount::thousandths(to));
        }
        return;
    }
    if let Some(to) = number(ui, v, *act, n) {
        *act = form::with_amount(v, *act, to);
    }
}

/// "Let go, then" and its number, under a "Hold at" on one of the user's own values: where it goes at the release.
pub fn let_go(ui: &mut egui::Ui, w: &Words, v: &ValueCommand, act: &mut Act) {
    let Some(now) = form::lets_go(v, *act) else {
        return;
    };
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(w.get("value.let_go", &[])).color(DARK.muted));
        let to = ui.push_id("let-go", |ui| number(ui, v, *act, now)).inner;
        if let Some(to) = to {
            *act = form::letting_go(v, *act, to);
        }
    });
}

/// The number, dragged or typed: one typed goes in once the field is left (each digit would be an edit, and "1013" clamped
/// at its "1").
fn number(ui: &mut egui::Ui, v: &ValueCommand, act: Act, n: Amount) -> Option<Amount> {
    let mut x = n.as_f64();
    let of = v.clone();
    let field = egui::DragValue::new(&mut x)
        .speed(form::drag_speed(v, act))
        .max_decimals(form::drag_places(v))
        .update_while_editing(false)
        .custom_formatter(|x, _| Amount::new(x).unwrap_or(n).to_string())
        .custom_parser(move |text| form::typed_for(&of, text))
        .suffix(form::Unit::of(v).suffix());
    let changed = ui.add(field).changed();
    Amount::new(x).filter(|_| changed)
}

/// "Wrap around": a step's, on a value that goes round only.
pub fn wrap(ui: &mut egui::Ui, w: &Words, v: &ValueCommand, act: &mut Act) {
    if let Act::Step { wrap, .. } = act
        && v.span.round
    {
        ui.checkbox(wrap, w.get("value.wrap", &[]));
    }
}

/// The line of a macro's step or a cycle's row under its command, "Wrap around" beside it. `was`: the command before this frame's pick, another one starting
/// with its own first number.
pub fn step(
    ui: &mut egui::Ui,
    w: &Words,
    addon: Option<&AddonCommands>,
    (command, was): (&GameCommand, &GameCommand),
    act: &mut StepAct,
    kept: &mut Kept,
) {
    if command != was {
        *act = addon.map_or_else(StepAct::default, |a| a.first_step(command));
    }
    let Some(addon) = addon else {
        return;
    };
    let mut now = Act::from(*act);
    if let Some(why) = addon.problem(command, now) {
        ui.add_space(8.0);
        problem(ui, w, why, &mut now);
    }
    if let Some(v) = addon.value_of(command) {
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            line(ui, w, v, &mut now, kept, Place::Step);
            wrap(ui, w, v, &mut now);
        });
    }
    *act = now.into();
}

/// What a step does with its number, at the right of its command in a list; orange when it sends nothing.
pub fn step_words(
    ui: &mut egui::Ui,
    w: &Words,
    addons: &[AddonCommands],
    command: &GameCommand,
    act: StepAct,
) {
    let addon = addons.iter().find(|a| a.signature == command.game);
    let unit = (addon.and_then(|a| a.value_of(command))).map(form::Unit::of);
    if let Some(what) = form::row_words(w, unit.as_ref(), act) {
        ui.label(RichText::new(what).color(DARK.text).strong());
    }
    if let Some(why) = addon.and_then(|a| a.problem(command, act.into())) {
        ui.label(RichText::new("⚠").color(theme::level(Level::Orange)))
            .hint(form::problem_words(w, why));
    }
}

/// "MSFS · FLAPS_SET": a step's or a row's command as its add-on names it; not on this PC, as the profile does.
pub fn command_words(addons: &[AddonCommands], command: &GameCommand) -> String {
    match addons.iter().find(|a| a.signature == command.game) {
        Some(a) => format!("{} · {}", a.name, a.label(command)),
        None => format!("{} · {}", command.game, command.name),
    }
}

/// Why it sends nothing, in orange; "Remove its number" on a command that takes none.
pub fn problem(ui: &mut egui::Ui, w: &Words, why: ValueProblem, act: &mut Act) {
    ui.add(theme::Signed::new(
        Level::Orange,
        form::problem_words(w, why),
    ));
    if why == ValueProblem::TakesNone && ui.button(w.get("value.remove_number", &[])).clicked() {
        *act = Act::default();
    }
}
