//! The merge dialogs (sketch `docs/gui/merges-and-splits.html`, views 2 and 3): creating or editing a merge. Their
//! rules are in [`crate::merge_form`].

use eframe::egui::{self, CornerRadius, Frame, Margin, RichText, Sense, Stroke};
use sidestick_core::input::InputRef;
use sidestick_core::profile::MergeHow;

use sidestick_core::level::Level;

use crate::describe;
use crate::dialog::{self, Kind};
use crate::i18n::Words;
use crate::input_field::{self, Asked};
use crate::merge_form::{FormProblem, HOWS, MergeForm};
use crate::model::{Command, DeviceView, MergeCommand};
use crate::theme::{DARK, Hint, MERGED, OUTLINE, RADIUS, YELLOW};

const WIDTH: f32 = 480.0;
/// The fields' width.
const FIELD: f32 = 330.0;

/// "Pedals · Z axis"; an axis moved by steps, its name.
pub fn axis_name(w: &Words, view: &DeviceView, input: InputRef) -> String {
    if let Some(name) = view.made_name(input) {
        return name.to_string();
    }
    let device = view
        .axes
        .iter()
        .find(|a| a.input == input)
        .map_or_else(String::new, |a| a.device.clone());
    w.get(
        "merge.axis",
        &[
            ("device", &device),
            ("input", &describe::input(w, input.control)),
        ],
    )
}

fn how_key(how: MergeHow) -> &'static str {
    match how {
        MergeHow::CenterSplit => "each_way",
        MergeHow::Max => "furthest",
        MergeHow::Sum => "added",
    }
}

/// One method to pick: its name, what it does, outlined in green when picked.
fn choice(ui: &mut egui::Ui, title: &str, hint: &str, on: bool) -> bool {
    let stroke = if on {
        Stroke::new(OUTLINE, MERGED)
    } else {
        Stroke::new(OUTLINE * 0.5, DARK.line)
    };
    let inner = Frame::new()
        .stroke(stroke)
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).strong());
            ui.label(RichText::new(hint).color(DARK.muted));
        });
    ui.interact(
        inner.response.rect,
        ui.scope_id().with(title),
        Sense::click(),
    )
    .clicked()
}

/// The merge dialog: name, the two axes, how they combine; Unmerge (asked first), Cancel, Done. Returns false
/// once it closes.
pub fn show(
    ctx: &egui::Context,
    w: &Words,
    view: &DeviceView,
    form: &mut MergeForm,
    out: &mut Vec<Command>,
) -> bool {
    if form.confirm_unmerge {
        return unmerge(ctx, w, view, form, out);
    }
    if let Some(other) = form.ask_start {
        return start(ctx, w, view, form, other, out);
    }
    dialog::show(ctx, "merge-dialog", DARK.muted, WIDTH, Kind::Form, |ui| {
        let title = if form.editing.is_some() {
            w.get("merge.title", &[("name", form.name.trim())])
        } else {
            w.get("merge.title_new", &[])
        };
        dialog::title(ui, title);
        let taken = form.problem(view) == Some(FormProblem::NameTaken);
        ui.label(RichText::new(w.get("merge.context", &[])).color(DARK.muted));
        ui.add_space(8.0);
        egui::Grid::new("merge-fields")
            .num_columns(2)
            .spacing([10.0, 8.0])
            .show(ui, |ui| {
                ui.label(RichText::new(w.get("merge.name", &[])).color(DARK.faint));
                let orange = taken.then(|| crate::theme::level(Level::Orange));
                crate::theme::outlined(ui, orange, |ui| {
                    input_field::name(ui, &mut form.name, FIELD)
                });
                ui.end_row();
                for (n, key) in ["merge.first", "merge.second"].into_iter().enumerate() {
                    ui.label(RichText::new(w.get(key, &[])).color(DARK.faint));
                    let input = form.from[n].map(|i| axis_name(w, view, i));
                    let empty = w.get("input_field.empty", &[]);
                    let recording = form.waiting == Some(n);
                    match input_field::show(ui, w, FIELD, input.as_deref(), &empty, recording) {
                        Some(Asked::Record) => form.record(n),
                        Some(Asked::Clear) => form.clear(n),
                        None => {}
                    }
                    ui.end_row();
                }
            });
        ui.add_space(6.0);
        // Its line always there, so the dialog doesn't move as it comes and goes.
        let says = match form.waiting {
            None => " ".to_string(),
            Some(_) if view.stepped.is_empty() => w.get("merge.move", &[]),
            Some(_) => w.get("merge.move_or_turn", &[]),
        };
        let refused = (form.refused.as_ref()).map(|m| w.get("merge.elsewhere", &[("name", m)]));
        input_field::says(ui, &says, refused);
        ui.add_space(8.0);
        ui.label(RichText::new(w.get("merge.how", &[])).color(DARK.faint));
        for how in HOWS {
            let key = how_key(how);
            let title = w.get(&format!("merge.{key}"), &[]);
            let hint = w.get(&format!("merge.{key}_hint"), &[]);
            if choice(ui, &title, &hint, form.how == how) {
                form.how = how;
            }
        }
        let problem = form.problem(view);
        if let Some(p) = problem.filter(|p| *p != FormProblem::Missing) {
            let key = match p {
                FormProblem::NameTaken => "merge.name_taken",
                _ => "merge.no_name",
            };
            // A name taken in orange, as everywhere; the others are hints.
            let color = if p == FormProblem::NameTaken {
                crate::theme::level(Level::Orange)
            } else {
                DARK.muted
            };
            ui.label(RichText::new(w.get(key, &[])).color(color));
        }
        ui.add_space(10.0);
        ui.separator();
        let mut open = true;
        ui.horizontal(|ui| {
            if form.editing.is_some()
                && ui
                    .button(w.get("merge.unmerge", &[]))
                    .hint(w.get("merge.unmerge_hint", &[]))
                    .clicked()
            {
                form.confirm_unmerge = true;
            }
            let (done, cancel) = dialog::buttons(ui, w.get("merge.cancel", &[]), |ui| {
                ui.add_enabled(
                    problem.is_none(),
                    egui::Button::new(w.get("merge.done", &[])),
                )
                .clicked()
            });
            if done {
                if let Some(other) = form.start_question(view) {
                    form.ask_start = Some(other);
                } else if let Some(command) = form.done(view) {
                    out.push(Command::Merge(command));
                    open = false;
                }
            }
            if cancel {
                open = false;
            }
        });
        open
    })
}

/// "Delete merge": asked first, a yellow warning: what goes, what comes back. Red when it
/// breaks conditions, listed (C13: told, then the user chooses).
fn unmerge(
    ctx: &egui::Context,
    w: &Words,
    view: &DeviceView,
    form: &mut MergeForm,
    out: &mut Vec<Command>,
) -> bool {
    let name = form.name.trim().to_string();
    let breaks = form
        .editing
        .and_then(|i| view.merges.get(i))
        .map_or(&[][..], |m| m.breaks.as_slice());
    let edge = if breaks.is_empty() {
        YELLOW
    } else {
        crate::theme::level(sidestick_core::level::Level::Red)
    };
    let label = |id: sidestick_core::input::DeviceId| {
        view.devices
            .iter()
            .find(|d| d.id == id)
            .map_or_else(|| id.to_string(), |d| d.label.clone())
    };
    let mut done = false;
    let shown = dialog::show(ctx, "merge-unmerge", edge, WIDTH, Kind::Question, |ui| {
        dialog::title(ui, w.get("merge.unmerge_title", &[("name", &name)]));
        ui.add_space(6.0);
        dialog::text(ui, w.get("merge.unmerge_question", &[("name", &name)]));
        if !breaks.is_empty() {
            ui.add_space(6.0);
            dialog::text(ui, w.get("merge.unmerge_breaks", &[]));
            ui.add_space(4.0);
            crate::home::broken_ui(ui, w, &label, breaks, false, &mut Vec::new());
        }
        ui.add_space(10.0);
        let (yes, cancel) = dialog::buttons(ui, w.get("merge.cancel", &[]), |ui| {
            let yes = egui::Button::new(RichText::new(w.get("merge.unmerge", &[])).color(edge))
                .stroke(Stroke::new(OUTLINE, edge));
            ui.add(yes).clicked()
        });
        if yes && let Some(index) = form.editing {
            out.push(Command::Merge(MergeCommand::Unmerge(index)));
            done = true;
        }
        !cancel
    });
    if done {
        return false;
    }
    // Cancel, Escape or a click beside it: from the menu, closed; from the edit dialog's own Delete, back to it.
    if !shown && !form.unmerge_only {
        form.confirm_unmerge = false;
        return true;
    }
    shown
}

/// "Done" on a merge that would start from an axis with no actions while the other has some: start from the
/// other's stack (the first button), or empty as picked. Cancel goes back to the dialog. Yellow: probably not
/// what was meant (DESIGN.md "Levels").
fn start(
    ctx: &egui::Context,
    w: &Words,
    view: &DeviceView,
    form: &mut MergeForm,
    other: InputRef,
    out: &mut Vec<Command>,
) -> bool {
    let picked = form
        .keep
        .map_or_else(String::new, |k| axis_name(w, view, k));
    let other_name = axis_name(w, view, other);
    let args = [("axis", picked.as_str()), ("other", other_name.as_str())];
    let mut done = None;
    let shown = dialog::show(ctx, "merge-start", YELLOW, WIDTH, Kind::Question, |ui| {
        dialog::title(ui, w.get("merge.start_title", &[]));
        ui.add_space(6.0);
        dialog::text(ui, w.get("merge.start_question", &args));
        ui.add_space(10.0);
        let (_, cancel) = dialog::buttons(ui, w.get("merge.cancel", &[]), |ui| {
            let from_other = egui::Button::new(w.get("merge.start_other", &args))
                .stroke(Stroke::new(OUTLINE, MERGED));
            if ui.add(from_other).clicked() {
                done = Some(Some(other));
            }
            if ui.button(w.get("merge.start_empty", &[])).clicked() {
                done = Some(None);
            }
        });
        !cancel
    });
    if let Some(choice) = done {
        if let Some(other) = choice {
            form.keep = Some(other);
        }
        if let Some(command) = form.done(view) {
            out.push(Command::Merge(command));
        }
        return false;
    }
    if !shown {
        // Escape or a click beside it: back to the dialog, nothing made.
        form.ask_start = None;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every way to merge has its title and hint (built from its key while running).
    #[test]
    fn every_merge_method_has_its_words() {
        let w = crate::i18n::Words::english();
        for how in crate::merge_form::HOWS {
            let key = how_key(how);
            for full in [format!("merge.{key}"), format!("merge.{key}_hint")] {
                assert!(w.keys().any(|k| k == full), "{full}");
            }
        }
    }
}
