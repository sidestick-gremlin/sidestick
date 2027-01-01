//! A saturation's window (DESIGN.md "Saturation", point 7; sketch `docs/gui/saturation.html`): the preset's line, the graph
//! with the curve alone dashed under it, what moves it, its maximum. Its body, in the action editor's frame; its rules are
//! in [`crate::saturation_form`].

use std::time::Duration;

use eframe::egui::{
    self, Align, CornerRadius, Layout, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2,
};
use sidestick_core::input::InputRef;
use sidestick_core::level::Level;
use sidestick_core::profile::{Action, ActionKind};
use sidestick_core::saturation::Saturation;
use sidestick_core::stack_edit::StackAt;

use crate::i18n::Words;
use crate::input_field::{self, Asked};
use crate::model::{Command, DeviceView, LiveInputs, SaturationPresetLine};
use crate::saturation_form::{self as form, PresetEdit, Refused, SaturationState, Shaped};
use crate::slider::{self, Slid};
use crate::theme::{self, DARK, Hint, RADIUS, ZONE};

pub const WIDTH: f32 = 620.0;
pub const GRAPH: f32 = 230.0;
/// The right side: the field, the slider and its number line up.
pub const FIELD: f32 = 350.0;
/// The "Load preset" list's width, and with the key each one shows on.
const LOAD_LIST: f32 = 260.0;
const LOAD_KEYS: f32 = 400.0;

/// What the window reads from the device view, a trim's too.
pub struct SaturationView<'a> {
    pub view: &'a DeviceView,
    pub live: &'a LiveInputs,
    /// Its output in words: "vJoy 1 X".
    pub target: String,
    /// The curve it acts on now. None: its output has none.
    pub curve: Option<Shaped>,
    /// The axis now, in device space.
    pub axis: Option<f64>,
    /// How many axes of this profile link its preset.
    pub linked: usize,
}

/// The whole body.
#[allow(clippy::too_many_arguments)] // as the other editors' bodies
pub fn whole(
    ui: &mut egui::Ui,
    w: &Words,
    v: &SaturationView,
    others: &[Action],
    (at, index): (StackAt, usize),
    action: &mut Action,
    sent: &mut Action,
    state: &mut SaturationState,
    pending: &mut Vec<Command>,
) {
    let presets = v.view.saturation_presets.as_slice();
    head(ui, w, v, others, action, state);
    if let Some(id) = state.deleting {
        confirm_delete(ui, w, presets, id, action, sent, state, pending);
    }
    naming(ui, w, presets, (at, index), action, sent, state, pending);
    linked(ui, w, presets, action, state, pending);
    ui.add_space(10.0);
    let Some(s) = Saturation::of(action).cloned() else {
        return;
    };
    // Its own clock: a stepped axis moved here repeats as the engine's, whatever the frames do.
    let now = Duration::from_secs_f64(ui.input(|i| i.time).max(0.0));
    let (knob, next) = match s.by {
        Some(by) => state.knob(v.view, v.live, by, now),
        None => (None, None),
    };
    if let Some(next) = next {
        ui.ctx().request_repaint_after(next.saturating_sub(now));
    }
    let strength = s.strength(knob.unwrap_or(0.0));
    state.amount = form::Amount {
        now: strength * 100.0,
        max: s.max,
        decimals: form::amount_decimals(v.view, s.by, s.max),
    };
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(GRAPH);
            graph(ui, w, v, 0, |curve, raw| curve.at(raw, strength));
        });
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.set_width(FIELD);
            let says = (s.preset.is_some() && v.linked > 1)
                .then(|| w.count("saturation.same_on", v.linked, &[]));
            moved_by(ui, w, v.view, action, state, says);
            ui.add_space(14.0);
            maximum(ui, w, v, action, state);
            ui.add_space(14.0);
            if let Some(curve) = &v.curve {
                ui.label(form::now(w, curve, s.by.is_some(), strength));
            }
        });
    });
    preset_changes(ui, w, presets, action, sent, state, pending);
}

pub fn faint(ui: &mut egui::Ui, w: &Words, key: &str) {
    ui.label(RichText::new(w.get(key, &[])).color(DARK.faint));
}

/// "Saturation → vJoy 1 X", "Load preset" and "Save as preset".
fn head(
    ui: &mut egui::Ui,
    w: &Words,
    v: &SaturationView,
    others: &[Action],
    action: &mut Action,
    state: &mut SaturationState,
) {
    let presets = v.view.saturation_presets.as_slice();
    ui.horizontal(|ui| {
        ui.label(RichText::new(w.get("saturation.title", &[("target", &v.target)])).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let own = Saturation::of(action).is_some_and(|s| s.preset.is_none());
            if own
                && state.naming.is_none()
                && (ui.button(w.get("device.axis_editor.save_preset", &[]))).clicked()
            {
                state.naming = Some(String::new());
                state.select_name = true;
            }
            ui.add_enabled_ui(!presets.is_empty(), |ui| {
                ui.menu_button(w.get("device.axis_editor.load_preset", &[]), |ui| {
                    // Which key each shows on, in a profile with screens.
                    let keys = !v.view.screens.devices.is_empty();
                    for p in presets {
                        load_line(ui, w, p, keys, others, action, state);
                    }
                })
                .response
                .disabled_hint(w.get("saturation.no_presets", &[]));
            });
        });
    });
}

/// One line of "Load preset": the whole line loads it, its ✕ deletes it after a question.
fn load_line(
    ui: &mut egui::Ui,
    w: &Words,
    p: &SaturationPresetLine,
    keys: bool,
    others: &[Action],
    action: &mut Action,
    state: &mut SaturationState,
) {
    let link = sidestick_core::preset_store::PresetLink::of(&p.preset);
    // Already on this output in this stack: the same action twice.
    let taken = sidestick_core::preset_store::taken_in(others, action, &link);
    let width = if keys { LOAD_KEYS } else { LOAD_LIST };
    let line = theme::list_row(ui, p.preset.id, width, false, !taken, |ui| {
        let max = w.get("saturation.percent", &[("n", &p.preset.max.to_string())]);
        let used = w.count("device.axis_editor.used_by", p.used_by, &[]);
        let shows = keys.then(|| {
            let on = p.screen.as_ref().and_then(|s| s.on);
            on.map_or_else(
                || w.get("saturation.no_key", &[]),
                |on| {
                    let key = crate::screen_form::screen_name(w, on.screen);
                    w.get("saturation.shows_on", &[("key", &key)])
                },
            )
        });
        let parts = [Some(p.preset.name.clone()), Some(max), Some(used), shows];
        let parts: Vec<String> = parts.into_iter().flatten().collect();
        let name = RichText::new(parts.join(" · "));
        let name = match taken {
            true => name.color(DARK.faint),
            false => name,
        };
        ui.add(egui::Label::new(name).selectable(false));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if theme::list_icon(ui, "✕", DARK.muted)
                .hint(w.get("device.axis_editor.delete_preset_hint", &[]))
                .clicked()
            {
                state.deleting = Some(p.preset.id);
                ui.close();
            }
        });
    });
    let line = match taken {
        true => line.hint(w.get("device.axis_editor.preset_taken", &[])),
        false => theme::used_hint(line, crate::used_list::list(w, &p.uses)),
    };
    if line.clicked() {
        form::load(action, p);
        // Nothing moves it here: the field records, as on a new one.
        state.recording = Saturation::of(action).is_some_and(|s| s.by.is_none());
        state.refused = None;
        state.naming = None;
        state.editing = None;
        state.typed = None;
        ui.close();
    }
}

/// A name being typed: its field, `ok` and why it can't be. Some(true): done; Some(false): dropped.
fn name_line(
    ui: &mut egui::Ui,
    w: &Words,
    name: &mut String,
    free: bool,
    select: bool,
    ok: &str,
) -> Option<bool> {
    let mut answer = None;
    ui.horizontal(|ui| {
        faint(ui, w, "device.axis_editor.preset_name");
        let edit = theme::name_field(ui, name, 160.0, select);
        if theme::escape_closes_name(ui, &edit) {
            answer = Some(false);
        }
        let enter = (edit.has_focus() || edit.lost_focus())
            && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let ok = ui.add_enabled(free, egui::Button::new(w.get(ok, &[])));
        if ok.clicked() || (enter && free) {
            answer = Some(true);
        }
        if !name.trim().is_empty() && !free {
            let taken = w.get("device.axis_editor.name_taken", &[]);
            ui.label(RichText::new(taken).color(theme::level(Level::Orange)));
        }
    });
    answer
}

#[allow(clippy::too_many_arguments)]
fn naming(
    ui: &mut egui::Ui,
    w: &Words,
    presets: &[SaturationPresetLine],
    (at, index): (StackAt, usize),
    action: &mut Action,
    sent: &mut Action,
    state: &mut SaturationState,
    pending: &mut Vec<Command>,
) {
    let Some(name) = &mut state.naming else {
        return;
    };
    let select = std::mem::take(&mut state.select_name);
    let free = form::name_free(presets, name, None);
    match name_line(ui, w, name, free, select, "device.axis_editor.save") {
        Some(true) => {
            pending.extend(form::save_as(action, sent, at, index, name));
            state.naming = None;
        }
        Some(false) => state.naming = None,
        None => {}
    }
}

/// `Preset "Strong" · used by 3 axes`, "Edit for all 3 axes", "Rename". No "Detach": an axis that wants its own takes the saturation off
/// and adds a new one.
fn linked(
    ui: &mut egui::Ui,
    w: &Words,
    presets: &[SaturationPresetLine],
    action: &mut Action,
    state: &mut SaturationState,
    pending: &mut Vec<Command>,
) {
    let Some((link, max)) = Saturation::of(action).and_then(|s| Some((s.preset.clone()?, s.max)))
    else {
        state.renaming = None;
        return;
    };
    let found = form::line_of(presets, &link);
    let name = found.map_or(link.name.clone(), |p| p.preset.name.clone());
    ui.horizontal(|ui| {
        let key = match state.editing {
            Some(_) => "device.axis_editor.editing_preset",
            None => "device.axis_editor.linked",
        };
        ui.label(RichText::new(w.get(key, &[("name", &name)])).color(DARK.faint));
        match found {
            Some(p) => {
                let text = w.count("device.axis_editor.used_by", p.used_by, &[]);
                let text = RichText::new(text).color(theme::level(Level::Green));
                theme::used_label(ui, text, crate::used_list::list(w, &p.uses));
            }
            // The curve alone meanwhile: orange, not a no-go.
            None => {
                let text = w.get("device.axis_editor.missing", &[]);
                ui.add(theme::Signed::new(Level::Orange, text));
            }
        }
        let Some(p) = found else { return };
        if state.editing.is_none()
            && ui
                .button(w.count("device.axis_editor.edit_preset", p.used_by, &[]))
                .hint(w.get("device.axis_editor.edit_preset_hint", &[]))
                .clicked()
        {
            state.editing = Some(PresetEdit::start(p.preset.id, max));
        }
        if state.editing.is_some()
            && state.renaming.is_none()
            && (ui.button(w.get("device.axis_editor.rename_preset", &[]))).clicked()
        {
            state.renaming = Some(name.clone());
            state.select_name = true;
        }
    });
    if state.editing.is_none() {
        state.renaming = None;
    }
    let (Some(p), Some(new)) = (found, &mut state.renaming) else {
        return;
    };
    let select = std::mem::take(&mut state.select_name);
    let free = form::name_free(presets, new, Some(p.preset.id));
    match name_line(ui, w, new, free, select, "device.axis_editor.rename_ok") {
        Some(true) => {
            let new = new.trim().to_string();
            if new != name {
                // The preset's file only: the link is by its ID, its name beside it only shown.
                let id = p.preset.id;
                pending.push(Command::RenameSaturationPreset { id, new });
            }
            state.renaming = None;
        }
        Some(false) => state.renaming = None,
        None => {}
    }
}

/// The ✕'s question: how many axes, over every profile; each keeps its own copy.
#[allow(clippy::too_many_arguments)]
fn confirm_delete(
    ui: &mut egui::Ui,
    w: &Words,
    presets: &[SaturationPresetLine],
    id: sidestick_core::preset_store::PresetId,
    action: &mut Action,
    sent: &mut Action,
    state: &mut SaturationState,
    pending: &mut Vec<Command>,
) {
    let Some(p) = presets.iter().find(|p| p.preset.id == id) else {
        state.deleting = None;
        return;
    };
    let level = theme::level(match p.used_by {
        0 => Level::Yellow,
        _ => Level::Red,
    });
    egui::Frame::new()
        .stroke(Stroke::new(1.0, level))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            let question = [("name", p.preset.name.as_str())];
            let question = w.get("device.axis_editor.delete_question", &question);
            ui.label(RichText::new(question).strong());
            let effect = match p.used_by {
                0 => w.get("device.axis_editor.delete_unused", &[]),
                n => {
                    let axes = w.count("device.axis_editor.axes", n, &[]);
                    let profiles = w.count("device.axis_editor.profiles", p.profiles, &[]);
                    let args = [("axes", axes.as_str()), ("profiles", profiles.as_str())];
                    w.get("saturation.delete_effect", &args)
                }
            };
            ui.label(RichText::new(effect).color(DARK.faint));
            for goes in
                crate::screen_form::goes_with_preset(w, p.screen.as_ref(), p.shown_elsewhere)
            {
                ui.label(goes);
            }
            ui.horizontal(|ui| {
                let delete = RichText::new(w.get("device.axis_editor.delete", &[])).color(level);
                if ui.button(delete).clicked() {
                    pending.push(Command::DeleteSaturationPreset(id));
                    let link = Saturation::of(action).and_then(|s| s.preset.as_ref());
                    if link.is_some_and(|l| l.is(&p.preset)) {
                        form::deleted(action);
                        *sent = action.clone();
                        state.editing = None;
                    }
                    state.deleting = None;
                }
                if (ui.button(w.get("device.axis_editor.cancel", &[]))).clicked() {
                    state.deleting = None;
                }
            });
        });
    ui.add_space(6.0);
}

/// "Moved by", a trim's too: the field, and under it how to fill it, why it wasn't, or `kept` (that the others follow).
pub fn moved_by(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    action: &mut Action,
    state: &mut SaturationState,
    kept: Option<String>,
) {
    let trims = matches!(action.kind, ActionKind::Trim(_));
    let Some(moved) = sidestick_core::modifier::by_mut(action) else {
        return;
    };
    faint(ui, w, "saturation.moved_by");
    let by = moved.map(|by| by_words(w, view, by));
    let empty = w.get("input_field.empty", &[]);
    match input_field::show(ui, w, FIELD, by.as_deref(), &empty, state.recording) {
        Some(Asked::Record) => state.record(),
        Some(Asked::Clear) => {
            *moved = None;
            state.refused = None;
        }
        None => {}
    }
    ui.add_space(4.0);
    let refused = state.refused.filter(|_| state.recording).map(|r| match r {
        Refused::Itself if trims => w.get("trim.itself", &[]),
        Refused::Itself => w.get("saturation.itself", &[]),
        Refused::Trims(i) => {
            let place = (view.trims.get(i))
                .map_or_else(String::new, |t| crate::device::moved_words(w, &t.line));
            w.get("trim.taken", &[("place", &place)])
        }
        Refused::NotAnAxis => {
            let make = w.get("stepped.add", &[]);
            w.get("saturation.not_an_axis", &[("make", &make)])
        }
    });
    let says = if state.recording {
        w.get("saturation.record", &[])
    } else {
        // Its line kept, so nothing moves as it comes and goes.
        kept.unwrap_or_else(|| " ".to_string())
    };
    input_field::says(ui, &says, refused);
}

/// An axis in words: "Loupedeck Live · Strength knob", "VMAX · Z axis".
pub fn by_words(w: &Words, view: &DeviceView, by: InputRef) -> String {
    let stepped = sidestick_core::stepped::stepped_of(by).and_then(|i| view.stepped.get(i));
    let device = stepped.map_or(by.device, |a| a.spec.up.device);
    let device = (view.devices.iter()).find(|d| d.id == device);
    let device = device.map_or("", |d| d.label.as_str());
    let input = match stepped {
        Some(a) => a.spec.name.clone(),
        None => crate::describe::input(w, by.control),
    };
    w.get("merge.axis", &[("device", device), ("input", &input)])
}

/// "Maximum", a trim's too: the slider and its number.
pub fn max_slider(ui: &mut egui::Ui, w: &Words, max: &mut u8, state: &mut SaturationState) {
    faint(ui, w, "saturation.maximum");
    ui.allocate_ui_with_layout(
        Vec2::new(FIELD, 22.0),
        Layout::right_to_left(Align::Center),
        |ui| {
            ui.label("%");
            let mut text = (state.typed.clone()).unwrap_or_else(|| max.to_string());
            let edit = egui::TextEdit::singleline(&mut text)
                .desired_width(36.0)
                .align(egui::Align2::RIGHT_CENTER);
            let field = ui.add(edit);
            if field.changed()
                && let Some(typed) = state.typed_max(text)
            {
                *max = typed;
            }
            if field.lost_focus() {
                state.typed = None;
            }
            ui.label("±");
            let width = ui.available_width();
            let slid = match slider::rail(ui, width, form::slider(*max)) {
                Some(Slid::To(at)) => Some(form::slid_to(at)),
                Some(Slid::Steps(steps)) => Some(form::slid_by(*max, steps)),
                None => None,
            };
            if let Some(slid) = slid {
                *max = slid;
                state.typed = None;
            }
        },
    );
}

/// "Maximum": the slider and its number, then what each end does. Locked while it's a preset's.
fn maximum(
    ui: &mut egui::Ui,
    w: &Words,
    v: &SaturationView,
    action: &mut Action,
    state: &mut SaturationState,
) {
    let ActionKind::Saturation(s) = &mut action.kind else {
        return;
    };
    let editable = s.preset.is_none() || state.editing.is_some();
    ui.add_enabled_ui(editable, |ui| max_slider(ui, w, &mut s.max, state))
        .response
        .disabled_hint(w.get("saturation.linked_hint", &[]));
    let Some(curve) = &v.curve else { return };
    ui.add_space(4.0);
    let up = w.number(curve.full_at(s.strength(1.0)), 0);
    let down = w.number(100.0 - f64::from(s.max), 0);
    for (key, n) in [("saturation.end_up", up), ("saturation.end_down", down)] {
        ui.label(RichText::new(w.get(key, &[("n", &n)])).color(DARK.faint));
    }
}

/// The axis as its curve makes it, dashed, and as the knob makes it now (`output` for a raw value), with the live point.
pub fn graph(
    ui: &mut egui::Ui,
    w: &Words,
    v: &SaturationView,
    decimals: u8,
    output: impl Fn(&Shaped, f64) -> f64,
) {
    const MARGIN: f32 = 6.0;
    let (outer, _) = ui.allocate_exact_size(Vec2::splat(GRAPH), Sense::hover());
    let rect = outer.shrink(MARGIN);
    let at = |(x, y): (f64, f64)| {
        Pos2::new(
            rect.left() + (x as f32 + 1.0) / 2.0 * rect.width(),
            rect.bottom() - (y as f32 + 1.0) / 2.0 * rect.height(),
        )
    };
    let p = ui.painter_at(outer);
    let edge = Stroke::new(0.5, DARK.muted);
    p.rect_stroke(rect, 0.0, edge, egui::StrokeKind::Inside);
    let Some(curve) = &v.curve else { return };
    if curve.rest == sidestick_core::saturation::Rest::Center {
        let (low, high) = curve.setup.deadzone.center_band();
        if high > low {
            let band = Rect::from_x_y_ranges(at((low, 0.0)).x..=at((high, 0.0)).x, rect.y_range());
            p.rect_filled(band, 0.0, DARK.faint.gamma_multiply(0.15));
        }
        for line in [[(0.0, -1.0), (0.0, 1.0)], [(-1.0, 0.0), (1.0, 0.0)]] {
            p.extend(Shape::dashed_line(&line.map(at), edge, 2.0, 3.0));
        }
    }
    let line = |output: &dyn Fn(f64) -> f64| -> Vec<Pos2> {
        form::line(output, 160).into_iter().map(at).collect()
    };
    p.extend(Shape::dashed_line(
        &line(&|x| curve.at(x, 0.0)),
        Stroke::new(1.5, DARK.faint),
        4.0,
        4.0,
    ));
    let now = |x| output(curve, x);
    p.add(Shape::line(line(&now), Stroke::new(2.0, ZONE)));
    // Always its line, so nothing moves as the axis is read.
    let mut says = " ".to_string();
    if let Some(raw) = v.axis {
        let raw = raw.clamp(-1.0, 1.0);
        let dot = at((raw, now(raw)));
        p.circle_filled(dot, 5.0, DARK.bg);
        p.circle_filled(dot, 4.0, DARK.text);
        let (i, o) = curve.shown(raw, now(raw), decimals);
        let (i, o) = (w.number(i, 0), w.number(o, decimals.into()));
        says = w.get("device.axis_editor.live", &[("in", &i), ("out", &o)]);
    }
    ui.label(RichText::new(says).color(DARK.muted));
}

/// The preset edited for every axis: its Ctrl+Z / Ctrl+Y here (before the window's), its maximum sent once the mouse is up.
fn preset_changes(
    ui: &mut egui::Ui,
    w: &Words,
    presets: &[SaturationPresetLine],
    action: &mut Action,
    sent: &mut Action,
    state: &mut SaturationState,
    pending: &mut Vec<Command>,
) {
    let (Some(edit), ActionKind::Saturation(s)) = (&mut state.editing, &mut action.kind) else {
        return;
    };
    use egui::{Key, Modifiers};
    let (undo, redo) = ui.input_mut(|i| {
        let redo = i.consume_key(Modifiers::COMMAND, Key::Y)
            || i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
        (i.consume_key(Modifiers::COMMAND, Key::Z), redo)
    });
    let held = ui.input(|i| i.pointer.any_down());
    let file = (presets.iter().find(|p| p.preset.id == edit.id)).map(|p| p.preset.max);
    let command = if undo {
        edit.undo(&mut s.max)
    } else if redo {
        edit.redo(&mut s.max)
    } else if !held {
        edit.changed(s.max, file)
    } else {
        None
    };
    if undo || redo {
        state.typed = None;
    }
    pending.extend(command);
    // The maximum goes out as the preset's, never as this axis's edit; what moves it is the profile's, sent as any.
    if let ActionKind::Saturation(sent) = &mut sent.kind {
        sent.max = s.max;
    }
    ui.add_space(6.0);
    faint(ui, w, "device.axis_editor.preset_undo");
}
