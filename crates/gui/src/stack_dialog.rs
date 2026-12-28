//! The stack header's two questions (DESIGN.md "Editing across modes" (g)): "Use {parent}'s
//! stack?" and, on the first "+ Add" of an input with no stack up the tree in a child mode, where it goes. Their
//! rules are in [`crate::stack_form`]. Both outlined in yellow: a bit more than a note.

use eframe::egui::{self, RichText, Stroke};

use crate::dialog::{self, Kind};
use crate::i18n::Words;
use crate::stack_form::{FirstAdd, UseParent};
use crate::theme::{OUTLINE, YELLOW};

const WIDTH: f32 = 440.0;

/// What a question answered: None while it's open.
pub enum Answer {
    /// "Use {parent}'s stack", or "In {parent}".
    Parent,
    /// "In {mode} only".
    Here,
    Cancel,
}

/// "Use Default's stack for X axis?": `Parent` confirms.
pub fn use_parent(
    ctx: &egui::Context,
    w: &Words,
    ask: &UseParent,
    (input, here): (&str, &str),
) -> Option<Answer> {
    let args = [
        ("parent", ask.parent.name.as_str()),
        ("input", input),
        ("mode", here),
    ];
    let mut answer = None;
    let shown = dialog::show(ctx, "use-parent", YELLOW, WIDTH, Kind::Question, |ui| {
        dialog::title(ui, w.get("device.use_parent_title", &args));
        ui.add_space(6.0);
        dialog::text(ui, w.get("device.use_parent_question", &args));
        ui.add_space(10.0);
        let (go, cancel) = dialog::buttons(ui, w.get("merge.cancel", &[]), |ui| {
            let go =
                egui::Button::new(RichText::new(w.get("device.use_parent", &args)).color(YELLOW))
                    .stroke(Stroke::new(OUTLINE, YELLOW));
            ui.add(go).clicked()
        });
        if go {
            answer = Some(Answer::Parent);
        }
        !cancel
    });
    if !shown {
        return Some(Answer::Cancel);
    }
    answer
}

/// "Nothing above Ground has a stack for X axis": in the parent, or here only.
pub fn first_add(
    ctx: &egui::Context,
    w: &Words,
    ask: &FirstAdd,
    (input, here): (&str, &str),
) -> Option<Answer> {
    let args = [
        ("parent", ask.parent.name.as_str()),
        ("input", input),
        ("mode", here),
    ];
    let mut answer = None;
    let shown = dialog::show(ctx, "first-add", YELLOW, WIDTH, Kind::Question, |ui| {
        dialog::title(ui, w.get("device.first_add_title", &args));
        ui.add_space(6.0);
        dialog::text(ui, w.get("device.first_add_question", &args));
        ui.add_space(10.0);
        let (_, cancel) = dialog::buttons(ui, w.get("merge.cancel", &[]), |ui| {
            let parent = egui::Button::new(w.get("device.first_add_parent", &args))
                .stroke(Stroke::new(OUTLINE, YELLOW));
            if ui.add(parent).clicked() {
                answer = Some(Answer::Parent);
            }
            if ui.button(w.get("device.first_add_here", &args)).clicked() {
                answer = Some(Answer::Here);
            }
        });
        !cancel
    });
    if !shown {
        return Some(Answer::Cancel);
    }
    answer
}
