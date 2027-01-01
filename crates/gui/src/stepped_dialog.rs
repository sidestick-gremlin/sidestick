//! The dialog of an axis moved by steps (DESIGN.md "Encoder to axis"; sketch `docs/gui/encoder-to-axis.html`): its name, its
//! buttons, its step and the "Try it" bar. Its rules are in [`crate::stepped_form`].

use std::time::Duration;

use eframe::egui::{self, Align, CornerRadius, Layout, Rect, RichText, Sense, Stroke, pos2, vec2};
use sidestick_core::level::Level;
use sidestick_core::modifier::ModifierKind;

use crate::describe;
use crate::dialog::{self, Kind};
use crate::i18n::Words;
use crate::input_field::{self, Asked};
use crate::model::{Command, DeviceView, LiveInputs, SteppedCommand};
use crate::slider::{self, Slid};
use crate::stepped_form::{FIELDS, Field, FormProblem, Refused, SteppedForm};
use crate::theme::{self, DARK, Hint, MERGED, OUTLINE, YELLOW};

const WIDTH: f32 = 500.0;
/// The fields' width: names, buttons, the step and the bar line up.
const FIELD: f32 = 350.0;

/// The dialog. Returns false once it closes.
pub fn show(
    ctx: &egui::Context,
    w: &Words,
    view: &DeviceView,
    live: &LiveInputs,
    form: &mut SteppedForm,
    out: &mut Vec<Command>,
) -> bool {
    if form.confirm_delete {
        return delete(ctx, w, view, form, out);
    }
    dialog::show(ctx, "stepped-dialog", DARK.muted, WIDTH, Kind::Form, |ui| {
        let title = if form.editing.is_some() {
            w.get("stepped.title", &[("name", form.name.trim())])
        } else {
            w.get("stepped.title_new", &[])
        };
        dialog::title(ui, title);
        ui.label(RichText::new(w.get("stepped.context", &[])).color(DARK.muted));
        ui.add_space(10.0);
        let problem = form.problem(view);
        // The "up" and "down" fields' rows: the swap sits between them.
        let mut rows = [Rect::NOTHING; 2];
        egui::Grid::new("stepped-buttons")
            .num_columns(2)
            .min_col_width(64.0)
            .spacing([10.0, 8.0])
            .show(ui, |ui| {
                ui.label(RichText::new(w.get("stepped.name", &[])).color(DARK.faint));
                let taken = problem == Some(FormProblem::NameTaken);
                let orange = taken.then(|| theme::level(Level::Orange));
                theme::outlined(ui, orange, |ui| {
                    input_field::name(ui, &mut form.name, FIELD)
                });
                ui.end_row();
                for field in FIELDS {
                    let word = match field {
                        Field::Up => "stepped.up",
                        Field::Down => "stepped.down",
                        Field::Reset => "stepped.reset",
                    };
                    ui.label(RichText::new(w.get(word, &[])).color(DARK.faint));
                    let row = ui
                        .scope(|ui| button_field(ui, w, view, form, field))
                        .response
                        .rect;
                    if let Some(place) = rows.get_mut(field as usize) {
                        *place = row;
                    }
                    ui.end_row();
                }
            });
        if form.can_swap() {
            let [up, down] = rows;
            let center = pos2(up.right() + 18.0, (up.center().y + down.center().y) / 2.0);
            let rect = Rect::from_center_size(center, vec2(20.0, 20.0));
            let swap = theme::icon_at(
                ui,
                ui.scope_id().with("swap"),
                rect,
                theme::Icon::Swap,
                true,
            );
            if swap.hint(w.get("stepped.swap", &[])).clicked() {
                form.swap();
            }
        }
        ui.add_space(6.0);
        let says = match form.waiting {
            Some(_) => "stepped.press",
            None => "stepped.reset_says",
        };
        let refused = form.refused.as_ref().map(|r| match r {
            Refused::Elsewhere(name) => w.get("stepped.elsewhere", &[("name", name)]),
        });
        input_field::says(ui, &w.get(says, &[]), refused);
        ui.add_space(12.0);
        egui::Grid::new("stepped-step")
            .num_columns(2)
            .min_col_width(64.0)
            .spacing([10.0, 8.0])
            .show(ui, |ui| {
                ui.label(RichText::new(w.get("stepped.step", &[])).color(DARK.faint));
                step(ui, w, form);
                ui.end_row();
                ui.label("");
                clicks(ui, w, form);
                ui.end_row();
                ui.label(RichText::new(w.get("stepped.try", &[])).color(DARK.faint));
                // Its own clock: the axis's repeat as the engine's, whatever the frames do.
                let now = Duration::from_secs_f64(ui.input(|i| i.time).max(0.0));
                let (value, next) = form.try_it(live, now);
                if let Some(next) = next {
                    ui.ctx().request_repaint_after(next.saturating_sub(now));
                }
                bar(ui, w, value);
                ui.end_row();
            });
        // Always its line, so the dialog doesn't move as it comes and goes.
        let (word, color) = match problem {
            Some(FormProblem::NoName) => ("stepped.no_name", DARK.muted),
            Some(FormProblem::NameTaken) => ("stepped.name_taken", theme::level(Level::Orange)),
            Some(FormProblem::Missing) | None => ("", DARK.muted),
        };
        let says = match word {
            "" => " ".to_string(),
            word => w.get(word, &[]),
        };
        ui.add_space(4.0);
        ui.label(RichText::new(says).color(color));
        ui.add_space(4.0);
        ui.separator();
        let mut open = true;
        ui.horizontal(|ui| {
            if form.editing.is_some() && ui.button(w.get("stepped.delete", &[])).clicked() {
                form.confirm_delete = true;
            }
            let (done, cancel) = dialog::buttons(ui, w.get("stepped.cancel", &[]), |ui| {
                let done = egui::Button::new(w.get("stepped.done", &[]));
                ui.add_enabled(problem.is_none(), done).clicked()
            });
            if done && let Some(command) = form.done(view) {
                out.push(Command::Stepped(command));
                open = false;
            }
            if cancel {
                open = false;
            }
        });
        open
    })
}

/// A button's field: the one it has, recorded with Ctrl + press.
fn button_field(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    form: &mut SteppedForm,
    field: Field,
) {
    let input = form.button(field).map(|b| {
        let device = view.devices.iter().find(|d| d.id == b.device);
        let device = device.map_or("", |d| d.label.as_str());
        let input = describe::input(w, b.control);
        w.get("merge.axis", &[("device", device), ("input", &input)])
    });
    let empty = match field {
        Field::Reset => w.get("stepped.none", &[]),
        Field::Up | Field::Down => w.get("input_field.empty", &[]),
    };
    let recording = form.waiting == Some(field);
    match input_field::show(ui, w, FIELD, input.as_deref(), &empty, recording) {
        Some(Asked::Record) => form.record(field),
        Some(Asked::Clear) => form.clear(field),
        None => {}
    }
}

/// "Fine", the slider, "Coarse".
fn step(ui: &mut egui::Ui, w: &Words, form: &mut SteppedForm) {
    ui.allocate_ui_with_layout(
        vec2(FIELD, 18.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.label(RichText::new(w.get("stepped.fine", &[])).color(DARK.faint));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(w.get("stepped.coarse", &[])).color(DARK.faint));
                match slider::rail(ui, ui.available_width(), form.slider()) {
                    Some(Slid::To(at)) => form.slide_to(at),
                    Some(Slid::Steps(steps)) => form.slide_by(steps),
                    None => {}
                }
            });
        },
    );
}

/// "End to end in [100] clicks", and what it makes of the step and the held speed.
fn clicks(ui: &mut egui::Ui, w: &Words, form: &mut SteppedForm) {
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            // The number's place is the language's: the words around it are one sentence.
            let line = w.get("stepped.clicks", &[("n", "\u{1}")]);
            let (before, after) = line.split_once('\u{1}').unwrap_or((&line, ""));
            ui.label(before.trim_end());
            let edit = egui::TextEdit::singleline(&mut form.typed)
                .desired_width(44.0)
                .align(egui::Align2::RIGHT_CENTER);
            let field = ui.add(edit);
            if field.changed() {
                form.typed_changed();
            }
            if field.lost_focus() {
                form.set_clicks(form.clicks);
            }
            ui.label(after.trim_start());
        });
        let (step, held) = form.swept();
        let decimals = if step.fract() == 0.0 { 0 } else { 2 };
        let swept = w.measure(
            "stepped.swept",
            held,
            &[
                ("step", &w.number(step, decimals)),
                ("seconds", &w.number(held, usize::from(held.fract() != 0.0))),
            ],
        );
        ui.label(RichText::new(swept).color(DARK.faint));
    });
}

/// The "Try it" bar (style.html): filled from the middle in the merge's green, its value on the right.
fn bar(ui: &mut egui::Ui, w: &Words, value: f64) {
    ui.allocate_ui_with_layout(
        vec2(FIELD, 18.0),
        Layout::right_to_left(Align::Center),
        |ui| {
            ui.allocate_ui_with_layout(
                vec2(52.0, 18.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    // A place of its own width: the bar never moves under the number.
                    ui.set_min_width(52.0);
                    let percent = value * 100.0;
                    let whole = (percent - percent.round()).abs() < 0.05;
                    let now = w.number(percent, usize::from(!whole));
                    ui.label(w.get("stepped.percent", &[("n", &now)]));
                },
            );
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
            let track = Rect::from_center_size(rect.center(), vec2(rect.width(), 6.0));
            let p = ui.painter();
            p.rect_filled(track, CornerRadius::same(3), DARK.line);
            let middle = track.center().x;
            let at = middle + value as f32 * track.width() / 2.0;
            let fill = Rect::from_x_y_ranges(middle.min(at)..=middle.max(at), track.y_range());
            p.rect_filled(fill, CornerRadius::same(3), MERGED);
            p.line_segment(
                [
                    pos2(middle, track.top() - 4.0),
                    pos2(middle, track.bottom() + 4.0),
                ],
                Stroke::new(1.0, DARK.faint),
            );
        },
    );
}

/// "Delete…": asked first, as a merge's: what goes, what comes back; red when it breaks conditions, listed (C13).
fn delete(
    ctx: &egui::Context,
    w: &Words,
    view: &DeviceView,
    form: &mut SteppedForm,
    out: &mut Vec<Command>,
) -> bool {
    let name = form.name.trim().to_string();
    let line = form.editing.and_then(|i| view.stepped.get(i));
    let breaks = line.map_or(&[][..], |a| a.breaks.as_slice());
    let edge = if breaks.is_empty() {
        YELLOW
    } else {
        theme::level(Level::Red)
    };
    let label = |id: sidestick_core::input::DeviceId| {
        (view.devices.iter())
            .find(|d| d.id == id)
            .map_or_else(|| id.to_string(), |d| d.label.clone())
    };
    let mut done = false;
    let shown = dialog::show(ctx, "stepped-delete", edge, WIDTH, Kind::Question, |ui| {
        dialog::title(ui, w.get("stepped.delete_title", &[("name", &name)]));
        ui.add_space(6.0);
        dialog::text(ui, w.get("stepped.delete_question", &[]));
        if let Some(merge) = line.and_then(|a| a.merge.as_ref()) {
            ui.add_space(6.0);
            dialog::text(ui, w.get("stepped.delete_merge", &[("merge", merge)]));
        }
        let moves = line.map_or(&[][..], |a| a.moves.as_slice());
        for kind in ModifierKind::ALL {
            let places: Vec<String> = (moves.iter().filter(|l| l.kind == kind))
                .map(|s| crate::device::moved_words(w, s))
                .collect();
            if places.is_empty() {
                continue;
            }
            ui.add_space(6.0);
            let key = match kind {
                ModifierKind::Saturation => "stepped.delete_saturates",
                ModifierKind::Trim => "stepped.delete_trims",
            };
            dialog::text(ui, w.get(key, &[("places", &w.list(&places))]));
        }
        if let Some(n) = line.map(|a| a.set_by).filter(|n| *n > 0) {
            ui.add_space(6.0);
            dialog::text(ui, w.count("stepped.delete_sets", n, &[]));
        }
        if !breaks.is_empty() {
            ui.add_space(6.0);
            dialog::text(ui, w.get("stepped.delete_breaks", &[]));
            ui.add_space(4.0);
            crate::home::broken_ui(ui, w, &label, breaks, false, &mut Vec::new());
        }
        ui.add_space(10.0);
        let (yes, cancel) = dialog::buttons(ui, w.get("stepped.cancel", &[]), |ui| {
            let yes = RichText::new(w.get("stepped.delete", &[])).color(edge);
            ui.add(egui::Button::new(yes).stroke(Stroke::new(OUTLINE, edge)))
                .clicked()
        });
        if yes && let Some(index) = form.editing {
            out.push(Command::Stepped(SteppedCommand::Delete(index)));
            done = true;
        }
        !cancel
    });
    if done {
        return false;
    }
    // Cancel, Escape or a click beside it: from the menu, closed; from the dialog's own Delete, back to it.
    if !shown && !form.delete_only {
        form.confirm_delete = false;
        return true;
    }
    shown
}
