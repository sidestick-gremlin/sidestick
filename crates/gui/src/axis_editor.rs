//! The axis action editor's body (DESIGN.md "The stack editor", point 4; `docs/gui/axis-editor.html`): on
//! the left the curve graph, on the right the setup lines in the engine's order (range, smoothing, deadzones,
//! curve, invert, output limit), each edited in place. It sits in the same centered overlay as the button
//! editors ([`crate::action_editor`]): changes apply at once (a dragged point once the mouse is up), Ctrl+Z
//! undoes, "Done" only closes. The curve's points are dragged on the graph, which shows the live dot; presets are loaded
//! and saved here.

use eframe::egui::{self, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use sidestick_core::axis::{AxisRange, AxisSetup};
use sidestick_core::profile::{Action, ActionKind};
use sidestick_core::stack_edit::StackAt;

use crate::axis_lines::{self as lines, CurveChoice};
use crate::describe;
use crate::i18n::Words;
use crate::model::{Command, PresetLine};
use crate::theme::{DARK, Hint, ZONE, level as level_color};
use sidestick_core::level::Level;

/// 1.5 times the first take's graph, the window widened with it.
pub const WIDTH: f32 = 620.0;
const GRAPH: f32 = 270.0;
/// The "Load preset" list's width.
const LOAD_LIST: f32 = 260.0;

/// What the editor remembers between frames: the last refused value, said under the lines; the point being
/// dragged; the new preset's name while it's typed; the linked preset being edited, with its undo (dropped
/// with the window).
#[derive(Debug, Clone, Default)]
pub struct AxisState {
    refused: Option<&'static str>,
    dragging: Option<usize>,
    naming: Option<String>,
    focused: bool,
    preset_edit: Option<lines::PresetEdit>,
    /// The preset whose ✕ was clicked, waiting for its confirmation.
    deleting: Option<sidestick_core::preset_store::PresetId>,
    /// The preset's new name while it's typed (editing the preset, "Rename" clicked).
    renaming: Option<String>,
    /// The name field's text to select as it shows.
    select_name: bool,
    /// This frame's spots for the curve walk (DESIGN.md "Each editor's help"): the curve kinds' lines, the graph,
    /// the setup lines, the whole editor.
    walk_curve: Option<Rect>,
    walk_graph: Option<Rect>,
    walk_lines: Option<Rect>,
    walk_card: Option<Rect>,
    /// Its "?" (the walk's last step points at it).
    walk_help: Option<Rect>,
    /// Its "?" clicked: the walk from its first step (taken by the window).
    pub walk_again: bool,
}

impl AxisState {
    /// A preset's new name is being typed: Escape is the field's.
    pub fn renaming(&self) -> bool {
        self.renaming.is_some() || self.naming.is_some()
    }
}

/// The whole editor's body: the title and the presets, then the graph and the lines. An axis linked to a
/// preset shows them grayed: "Copy to edit here" gives this axis its own copy, "Edit for every axis" changes
/// the preset itself (J3b), with the window's own Ctrl+Z.
#[allow(clippy::too_many_arguments)]
pub fn whole(
    ui: &mut egui::Ui,
    w: &Words,
    presets: &[PresetLine],
    others: &[Action],
    addons: &[crate::model::AddonCommands],
    (at, index): (StackAt, usize),
    action: &mut Action,
    sent: &mut Action,
    state: &mut AxisState,
    pending: &mut Vec<Command>,
    live: Option<f64>,
    (range_followed, rest_calibrated): (Option<AxisRange>, bool),
) {
    let ActionKind::Axis { target, .. } = &action.kind else {
        return;
    };
    let to = match target {
        sidestick_core::profile::AxisTarget::VJoy(a) => crate::model::Target::VJoyAxis(*a),
        // Its add-on's name and the axis's; not on this PC, its signature and key (never blank).
        sidestick_core::profile::AxisTarget::Game(g) => {
            let addon = addons.iter().find(|a| a.signature == g.game);
            crate::model::Target::GameAxis {
                addon: addon.map_or_else(|| g.game.clone(), |a| a.name.clone()),
                axis: addon
                    .map_or(g.name.as_str(), |a| a.axis_label(&g.name))
                    .to_string(),
            }
        }
    };
    let to = describe::target(w, &to);
    ui.horizontal(|ui| {
        ui.label(RichText::new(w.get("device.axis_editor.title", &[("target", &to)])).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if action.preset.is_none()
                && state.naming.is_none()
                && ui
                    .button(w.get("device.axis_editor.save_preset", &[]))
                    .clicked()
            {
                state.naming = Some(String::new());
            }
            ui.add_enabled_ui(!presets.is_empty(), |ui| {
                ui.menu_button(w.get("device.axis_editor.load_preset", &[]), |ui| {
                    // The ✕ aligned on the right of every line, the list its own width (not
                    // the editor's: a menu takes whatever width it's given).
                    for p in presets {
                        let used = w.count("device.axis_editor.used_by", p.used_by, &[]);
                        // Already on this output in this stack: the same action twice.
                        let link = sidestick_core::preset_store::PresetLink {
                            id: Some(p.id),
                            name: p.name.clone(),
                        };
                        let taken = sidestick_core::preset_store::taken_in(others, action, &link);
                        // The whole line loads it, ✕ deletes it after a confirmation:
                        // `theme::list_row`.
                        let line =
                            crate::theme::list_row(ui, p.id, LOAD_LIST, false, !taken, |ui| {
                                let name = RichText::new(format!("{} · {used}", p.name));
                                let name = match taken {
                                    true => name.color(DARK.faint),
                                    false => name,
                                };
                                ui.add(egui::Label::new(name).selectable(false));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if crate::theme::list_icon(
                                            ui,
                                            "✕",
                                            crate::theme::DARK.muted,
                                        )
                                        .hint(w.get("device.axis_editor.delete_preset_hint", &[]))
                                        .clicked()
                                        {
                                            state.deleting = Some(p.id);
                                            ui.close();
                                        }
                                    },
                                );
                            });
                        let line = match taken {
                            true => line.hint(w.get("device.axis_editor.preset_taken", &[])),
                            false => {
                                crate::theme::used_hint(line, crate::used_list::list(w, &p.uses))
                            }
                        };
                        if line.clicked() {
                            lines::load_preset(action, p);
                            state.naming = None;
                            state.preset_edit = None;
                            ui.close();
                        }
                    }
                })
                .response
                .disabled_hint(w.get("device.axis_editor.no_presets", &[]));
            });
        });
    });
    if let Some(id) = state.deleting {
        confirm_delete(ui, w, presets, id, action, sent, state, pending);
    }
    let first = state.naming_first();
    if let Some(name) = &mut state.naming {
        let mut done = false;
        ui.horizontal(|ui| {
            name_label(ui, w, "device.axis_editor.preset_name");
            // As the LED and macro editors': Enter saves (the field gives up the keyboard on
            // it), Escape drops the new name and the editor stays.
            let edit = crate::theme::name_field(ui, name, 160.0, first);
            if crate::theme::escape_closes_name(ui, &edit) {
                done = true;
            }
            let free = lines::name_free(presets, name);
            let enter = (edit.has_focus() || edit.lost_focus())
                && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui
                .add_enabled(
                    free,
                    egui::Button::new(w.get("device.axis_editor.save", &[])),
                )
                .clicked()
                || (enter && free)
            {
                pending.extend(lines::save_as(action, sent, at, index, name));
                done = true;
            }
            if !name.trim().is_empty() && !free {
                ui.label(
                    RichText::new(w.get("device.axis_editor.name_taken", &[]))
                        .color(level_color(Level::Orange)),
                );
            }
        });
        if done {
            state.naming = None;
        }
    }
    if let Some(link) = action.preset.clone() {
        let found = lines::line_of(presets, &link);
        // Its name as it is now (a rename since only changed the preset's file).
        let name = found.map_or(link.name.clone(), |p| p.name.clone());
        let used = found.map_or(0, |p| p.used_by);
        ui.horizontal(|ui| {
            let key = if state.preset_edit.is_some() {
                "device.axis_editor.editing_preset"
            } else {
                "device.axis_editor.linked"
            };
            ui.label(RichText::new(w.get(key, &[("name", &name)])).color(DARK.faint));
            // "used by N" in green, so it pops; a missing preset says so, in red (a no-go), and
            // can't be edited for anyone (only copied here, to fix it).
            if found.is_some() {
                let text = w.count("device.axis_editor.used_by", used, &[]);
                crate::theme::used_label(
                    ui,
                    RichText::new(text).color(level_color(Level::Green)),
                    crate::used_list::list(w, found.map_or(&[][..], |p| p.uses.as_slice())),
                );
            } else {
                let text = w.get("device.axis_editor.missing", &[]);
                ui.add(crate::theme::Signed::new(Level::Red, text));
            }
            if ui
                .button(w.get("device.axis_editor.make_own", &[]))
                .hint(w.get("device.axis_editor.make_own_hint", &[]))
                .clicked()
            {
                lines::make_own(action);
                state.preset_edit = None;
            }
            if state.preset_edit.is_none()
                && let Some(p) = found
                && let ActionKind::Axis { setup, .. } = &action.kind
                && ui
                    .button(w.count("device.axis_editor.edit_preset", used, &[]))
                    .hint(w.get("device.axis_editor.edit_preset_hint", &[]))
                    .clicked()
            {
                state.preset_edit = Some(lines::PresetEdit::start(p.id, &name, setup));
            }
            // Editing the preset: its name too.
            if state.preset_edit.is_some()
                && state.renaming.is_none()
                && ui
                    .button(w.get("device.axis_editor.rename_preset", &[]))
                    .clicked()
            {
                state.renaming = Some(name.clone());
                state.select_name = true;
            }
        });
        if let Some(p) = found {
            rename_preset(ui, w, presets, p.id, action, state, pending);
        }
    }
    ui.add_space(8.0);
    let editable = action.preset.is_none() || state.preset_edit.is_some();
    // A preset's Range is the preset's, a part's its own (T1).
    let own = action.preset.is_none() && action.part.is_none();
    let calibration = (
        range_followed.filter(|_| own),
        rest_calibrated && action.part.is_none(),
    );
    if let ActionKind::Axis { setup, .. } = &mut action.kind {
        ui.add_enabled_ui(editable, |ui| body(ui, w, setup, state, live, calibration))
            .response
            .disabled_hint(w.get("device.axis_editor.linked_hint", &[]));
        if let Some(edit) = &mut state.preset_edit {
            let file = presets.iter().find(|p| p.id == edit.id).map(|p| &p.setup);
            preset_changes(ui, w, edit, setup, file, pending);
        }
    }
    if state.preset_edit.is_some() {
        // The preset's changes go out as preset edits, never as this axis's: the profile only links it.
        *sent = action.clone();
    }
}

/// The preset's new name while it's typed (its "Rename" clicked): OK or Enter renames it (its file only: every link
/// is by its ID), Escape leaves it.
fn rename_preset(
    ui: &mut egui::Ui,
    w: &Words,
    presets: &[PresetLine],
    id: sidestick_core::preset_store::PresetId,
    action: &mut Action,
    state: &mut AxisState,
    pending: &mut Vec<Command>,
) {
    let old = (presets.iter().find(|p| p.id == id)).map_or("", |p| p.name.as_str());
    if state.preset_edit.is_none() {
        state.renaming = None;
    }
    let select = std::mem::take(&mut state.select_name);
    let Some(new) = &mut state.renaming else {
        return;
    };
    let free = lines::rename_free(presets, id, new);
    let mut ok = false;
    let mut escape = false;
    ui.horizontal(|ui| {
        name_label(ui, w, "device.axis_editor.preset_name");
        let edit = crate::theme::name_field(ui, new, 160.0, select);
        let (enter, esc) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Escape),
            )
        });
        escape = esc && crate::theme::escape_closes_name(ui, &edit);
        ok = ui
            .add_enabled(
                free,
                egui::Button::new(w.get("device.axis_editor.rename_ok", &[])),
            )
            .clicked()
            || (enter && free && (edit.has_focus() || edit.lost_focus()));
        if !new.trim().is_empty() && !free {
            ui.label(
                RichText::new(w.get("device.axis_editor.name_taken", &[]))
                    .color(level_color(Level::Orange)),
            );
        }
    });
    if ok {
        let new = new.trim().to_string();
        if new != old {
            // The preset's file only: the link is by ID, its name beside it only shown.
            pending.push(Command::RenamePreset {
                id,
                new: new.clone(),
            });
            if let Some(l) = &mut action.preset {
                l.name = new.clone();
            }
            if let Some(edit) = &mut state.preset_edit {
                edit.name = new;
            }
        }
        state.renaming = None;
    } else if escape {
        state.renaming = None;
    }
}

/// A preset being edited: its Ctrl+Z / Ctrl+Y here (taken before the window's, which undo profile edits), its
/// changes sent once the mouse is up, and the footnote saying how long its undo lasts.
fn preset_changes(
    ui: &mut egui::Ui,
    w: &Words,
    edit: &mut lines::PresetEdit,
    setup: &mut AxisSetup,
    file: Option<&AxisSetup>,
    pending: &mut Vec<Command>,
) {
    let (undo, redo) = ui.input_mut(|i| {
        let redo = i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y)
            || i.consume_key(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::Z,
            );
        (i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z), redo)
    });
    let held = ui.input(|i| i.pointer.any_down());
    let sent = if undo {
        edit.undo(setup)
    } else if redo {
        edit.redo(setup)
    } else if !held {
        edit.changed(setup, file)
    } else {
        None
    };
    pending.extend(sent);
    ui.add_space(6.0);
    ui.label(RichText::new(w.get("device.axis_editor.preset_undo", &[])).color(DARK.faint));
}

/// The ✕'s confirmation: how many axes it affects, over every profile; each keeps its own copy.
/// This axis, if linked to it, becomes its own copy here at once (the app does the same in the
/// files), so the editor never sends the link back.
#[allow(clippy::too_many_arguments)]
fn confirm_delete(
    ui: &mut egui::Ui,
    w: &Words,
    presets: &[PresetLine],
    id: sidestick_core::preset_store::PresetId,
    action: &mut Action,
    sent: &mut Action,
    state: &mut AxisState,
    pending: &mut Vec<Command>,
) {
    let Some(line) = presets.iter().find(|p| p.id == id) else {
        state.deleting = None;
        return;
    };
    let (name, used, profiles) = (line.name.as_str(), line.used_by, line.profiles);
    // A question takes the level of what it warns about (DESIGN.md GUI "Levels"): deleting a preset in use leaves
    // its axes with a missing preset (red); an unused one only asks (yellow).
    let delete_level = if used == 0 { Level::Yellow } else { Level::Red };
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, level_color(delete_level)))
        .corner_radius(egui::CornerRadius::same(crate::theme::RADIUS))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            let question = w.get("device.axis_editor.delete_question", &[("name", name)]);
            ui.label(RichText::new(question).strong());
            let effect = if used == 0 {
                w.get("device.axis_editor.delete_unused", &[])
            } else {
                w.get(
                    "device.axis_editor.delete_effect",
                    &[
                        ("axes", &w.count("device.axis_editor.axes", used, &[])),
                        (
                            "profiles",
                            &w.count("device.axis_editor.profiles", profiles, &[]),
                        ),
                    ],
                )
            };
            ui.label(RichText::new(effect).color(DARK.faint));
            ui.horizontal(|ui| {
                if ui
                    .button(
                        RichText::new(w.get("device.axis_editor.delete", &[]))
                            .color(level_color(delete_level)),
                    )
                    .clicked()
                {
                    pending.push(Command::DeletePreset(id));
                    if action.preset.as_ref().is_some_and(|l| l.id == Some(id)) {
                        lines::make_own(action);
                        *sent = action.clone();
                        state.preset_edit = None;
                    }
                    state.deleting = None;
                }
                if ui.button(w.get("device.axis_editor.cancel", &[])).clicked() {
                    state.deleting = None;
                }
            });
        });
    ui.add_space(6.0);
}

impl AxisState {
    /// A linked preset is being edited for every axis (its changes go to the preset's file).
    pub fn editing_preset(&self) -> bool {
        self.preset_edit.is_some()
    }

    /// Cancel: the preset being edited back to what it was when its editing began, if it changed.
    pub fn cancel_preset(&mut self) -> Option<Command> {
        self.preset_edit.as_mut()?.back_to_start()
    }

    /// True once, the frame the name field opens (it takes the keyboard).
    fn naming_first(&mut self) -> bool {
        let first = self.naming.as_deref() == Some("") && !self.focused;
        self.focused = self.naming.is_some();
        first
    }
}

fn name_label(ui: &mut egui::Ui, w: &Words, key: &str) {
    ui.label(RichText::new(w.get(key, &[])).color(DARK.faint));
}

pub fn body(
    ui: &mut egui::Ui,
    w: &Words,
    setup: &mut AxisSetup,
    state: &mut AxisState,
    live: Option<f64>,
    calibration: (Option<AxisRange>, bool),
) {
    state.walk_curve = None;
    let card = ui.horizontal_top(|ui| {
        let left = ui.vertical(|ui| {
            graph(ui, w, setup, state, live);
            // The center lock, for a centered curve through points (no snapping).
            if setup.range == AxisRange::Centered && lines::points(setup).is_some() {
                let mut locked = lines::center_locked(setup);
                ui.checkbox(&mut locked, w.get("device.axis_editor.lock_center", &[]))
                    .hint(w.get("device.axis_editor.lock_center_hint", &[]));
                lines::set_center_lock(setup, locked);
            }
        });
        state.walk_graph = Some(left.response.rect);
        ui.add_space(14.0);
        let right = ui.vertical(|ui| setup_lines(ui, w, setup, state, calibration));
        state.walk_lines = Some(right.response.rect);
    });
    state.walk_card = Some(card.response.rect);
}

impl AxisState {
    /// Its "?", by Done: where it is this frame and whether it was clicked (the walk again).
    pub fn help(&mut self, at: Rect, clicked: bool) {
        self.walk_help = Some(at);
        self.walk_again |= clicked;
    }

    /// The curve walk's spot for `step` this frame (DESIGN.md "Each editor's help"): (1) straight and soft center,
    /// with the graph, where the stick's dot moves; (2) the rest of the lines; (3) "edit points" and the graph; (4) the
    /// whole editor. A spot missing (an editor shape without that line): the whole editor, so the walk always shows.
    pub fn walk_at(&self, step: usize) -> Option<Rect> {
        let with_graph = |r: Option<Rect>| match (r, self.walk_graph) {
            (Some(r), Some(g)) => Some(r.union(g)),
            _ => None,
        };
        let spot = match step {
            0 | 2 => with_graph(self.walk_curve),
            1 => self.walk_lines,
            _ => self.walk_help,
        };
        spot.or(self.walk_card)
    }
}

/// How close the pointer must be to catch a point, in pixels.
const CATCH: f32 = 9.0;
/// Room round the plot, so the handles on its edges show whole.
const MARGIN: f32 = 8.0;

/// The curve as the game gets it, every step applied; the deadzones as faint bands. **Shaped by hand only after
/// "edit points"** (DESIGN.md "Each editor's help": a tester dragged a straight curve's points at
/// once): a straight or soft center curve only shows. Through points, they're dragged (an end only up and down), a
/// double-click adds one, a right-click removes a middle one.
fn graph(
    ui: &mut egui::Ui,
    w: &Words,
    setup: &mut AxisSetup,
    state: &mut AxisState,
    live: Option<f64>,
) {
    // A margin round the plot: an end handle sits on a corner, whole and easy to catch,
    // instead of clipped to a quarter and caught from inside the box only.
    let (outer, response) =
        ui.allocate_exact_size(Vec2::splat(GRAPH + 2.0 * MARGIN), Sense::click_and_drag());
    let rect = outer.shrink(MARGIN);
    let at = |(x, y): (f64, f64)| {
        Pos2::new(
            rect.left() + (x as f32 + 1.0) / 2.0 * rect.width(),
            rect.bottom() - (y as f32 + 1.0) / 2.0 * rect.height(),
        )
    };
    let on_graph = |pos: Pos2| {
        (
            f64::from((pos.x - rect.left()) / rect.width() * 2.0 - 1.0),
            f64::from((rect.bottom() - pos.y) / rect.height() * 2.0 - 1.0),
        )
    };
    let editable = setup.curve_low.is_none() && lines::points(setup).is_some();
    let pointer = response.interact_pointer_pos().or(response.hover_pos());
    let near = |setup: &AxisSetup| -> Option<usize> {
        let pos = pointer?;
        lines::handles(setup)
            .into_iter()
            .map(|p| at(lines::to_graph(setup, p)).distance(pos))
            .enumerate()
            .filter(|(_, d)| *d <= CATCH)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    };
    if editable {
        if response.drag_started() {
            state.dragging = near(setup).map(|i| lines::grab_handle(setup, i));
        }
        if let (Some(i), Some(pos)) = (state.dragging, pointer)
            && response.dragged()
        {
            let mut to = lines::from_graph(setup, on_graph(pos));
            // The center lock: the point on the center line only slides along it.
            if lines::center_locked(setup) && lines::on_center_line(setup, i) {
                to.1 = 0.0;
            }
            lines::move_point(setup, i, to);
        }
        if response.drag_stopped() {
            state.dragging = None;
        }
        if response.double_clicked()
            && let Some(pos) = pointer
            && near(setup).is_none()
        {
            // Close to the center line, with no center point yet: it becomes the center point.
            let line_y = at(lines::to_graph(setup, (0.0, 0.0))).y;
            let near_line = (pos.y - line_y).abs() <= CATCH;
            lines::add_point_near_center(
                setup,
                lines::from_graph(setup, on_graph(pos)).0,
                near_line,
            );
        }
        if response.secondary_clicked()
            && let Some(i) = near(setup)
        {
            lines::remove_point(setup, i);
        }
        if state.dragging.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if near(setup).is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        response.hint(w.get("device.axis_editor.graph_hint", &[]));
    } else if setup.curve_low.is_none() {
        response.hint(w.get("device.axis_editor.graph_locked_hint", &[]));
    }
    let hot = match editable {
        true => state.dragging.or_else(|| near(setup)),
        false => None,
    };
    let p = ui.painter_at(outer);
    let at = |x: f64, y: f64| at((x, y));
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(0.5, DARK.muted),
        egui::StrokeKind::Inside,
    );
    for (a, b) in lines::dead_bands(setup) {
        let band = Rect::from_x_y_ranges(at(a, 0.0).x..=at(b, 0.0).x, rect.y_range());
        p.rect_filled(band, 0.0, DARK.faint.gamma_multiply(0.15));
    }
    let faint = Stroke::new(0.5, DARK.muted);
    p.extend(Shape::dashed_line(
        &[at(0.0, -1.0), at(0.0, 1.0)],
        faint,
        2.0,
        3.0,
    ));
    p.extend(Shape::dashed_line(
        &[at(-1.0, 0.0), at(1.0, 0.0)],
        faint,
        2.0,
        3.0,
    ));
    let curve: Vec<Pos2> = lines::samples(setup, 120)
        .into_iter()
        .map(|(x, y)| at(x, y))
        .collect();
    p.add(Shape::line(curve, Stroke::new(2.0, ZONE)));
    // The points the curve goes through, where the game gets them; the one under the pointer filled; the center
    // point in its own color, for quick reading.
    let center = lines::center_point(setup);
    // No handles while it only shows: nothing that invites a drag.
    let handles = match editable {
        true => lines::handles(setup),
        false => Vec::new(),
    };
    for (i, pt) in handles.into_iter().enumerate() {
        let (x, y) = lines::to_graph(setup, pt);
        let color = if center == Some(i) {
            crate::theme::CENTER
        } else {
            ZONE
        };
        // The center point a little bigger, to stand out.
        let size = if center == Some(i) { 1.3 } else { 1.0 };
        if hot == Some(i) {
            p.circle_filled(at(x, y), 5.0 * size, color);
        } else {
            p.circle_stroke(at(x, y), 4.0 * size, Stroke::new(1.5 * size, color));
        }
    }
    // The stick now (point 4, Off and On): a dot on the curve, "in … → out …" in the corner.
    if let Some(raw) = live {
        let ((x, y), (i, o)) = lines::live_point(setup, raw);
        p.circle_filled(at(x, y), 5.0, DARK.bg);
        p.circle_filled(at(x, y), 4.0, DARK.text);
        let (i, o) = (format!("{i}"), format!("{o}"));
        p.text(
            rect.left_top() + Vec2::new(6.0, 4.0),
            egui::Align2::LEFT_TOP,
            w.get("device.axis_editor.live", &[("in", &i), ("out", &o)]),
            crate::theme::font(crate::look::TextSize::Body),
            DARK.muted,
        );
    }
}

fn name(ui: &mut egui::Ui, w: &Words, key: &str) {
    ui.label(RichText::new(w.get(key, &[])).color(DARK.faint));
}

/// One setup line: its name (with its hint, if any), then its value.
fn line(
    ui: &mut egui::Ui,
    w: &Words,
    key: &str,
    hint: Option<&str>,
    add: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        let label = ui.add_sized(
            [96.0, 18.0],
            egui::Label::new(RichText::new(w.get(key, &[])).color(DARK.faint))
                .sense(Sense::hover()),
        );
        if let Some(hint) = hint {
            label.hint(w.get(hint, &[]));
        }
        add(ui);
    });
}

/// A value in %, dragged or typed; whole % (finer than that, the hand can't tell).
fn pct(ui: &mut egui::Ui, value: &mut f64, range: std::ops::RangeInclusive<f64>) -> bool {
    ui.add(
        egui::DragValue::new(value)
            .range(range)
            .speed(0.25)
            .max_decimals(0)
            .suffix(" %"),
    )
    .changed()
}

fn setup_lines(
    ui: &mut egui::Ui,
    w: &Words,
    s: &mut AxisSetup,
    state: &mut AxisState,
    (range_followed, rest_calibrated): (Option<AxisRange>, bool),
) {
    let mut refused = None;
    // The calibration's while nothing is drawn on it (DESIGN.md "Engine states: Off / On"): shown, not a choice.
    let follows = lines::follow_range(s, range_followed);
    // Range says where an axis rests only when no calibration does.
    let (centered, one_sided) = match rest_calibrated {
        true => (
            "device.axis_editor.centered_reads_hint",
            "device.axis_editor.one_sided_reads_hint",
        ),
        false => (
            "device.axis_editor.centered_hint",
            "device.axis_editor.one_sided_hint",
        ),
    };
    let range_hint = |key: &str| w.get(key, &[]);
    line(ui, w, "device.axis_editor.range", None, |ui| {
        let hint = w.get("device.axis_editor.range_followed_hint", &[]);
        ui.add_enabled_ui(!follows, |ui| {
            ui.radio_value(
                &mut s.range,
                AxisRange::Centered,
                w.get("device.axis_editor.centered", &[]),
            )
            .hint(range_hint(centered))
            .disabled_hint(&hint);
            ui.radio_value(
                &mut s.range,
                AxisRange::OneSided,
                w.get("device.axis_editor.one_sided", &[]),
            )
            .hint(range_hint(one_sided))
            .disabled_hint(&hint);
        });
        if follows {
            let text = w.get("device.axis_editor.range_followed", &[]);
            ui.label(RichText::new(text).color(DARK.faint)).hint(&hint);
        }
    });
    line(
        ui,
        w,
        "device.axis_editor.smoothing",
        Some("device.axis_editor.smoothing_hint"),
        |ui| {
            let mut on = lines::smoothing(s).is_some();
            if ui.checkbox(&mut on, "").changed() {
                lines::set_smoothing_on(s, on);
            }
            if let Some(before) = lines::smoothing(s) {
                let mut own = before;
                let of = sidestick_core::times::TimeOf::Smoothing;
                crate::time_box::show(ui, w, &mut own, of);
                if own != before {
                    lines::set_smoothing(s, own);
                }
            } else {
                name(ui, w, "device.axis_editor.off");
            }
        },
    );
    let (mut low, center, mut high) = lines::deadzones_pct(s);
    let mut center_now = center;
    let mut moved = false;
    match s.range {
        AxisRange::Centered => {
            line(
                ui,
                w,
                "device.axis_editor.deadzone_center",
                None,
                |ui| match &mut center_now {
                    Some(c) => moved |= pct(ui, c, 0.0..=50.0),
                    None => name(ui, w, "device.axis_editor.off_center"),
                },
            );
            line(
                ui,
                w,
                "device.axis_editor.deadzone_ends",
                Some("device.axis_editor.deadzone_ends_hint"),
                |ui| {
                    moved |= pct(ui, &mut low, 0.0..=50.0);
                    moved |= pct(ui, &mut high, 0.0..=50.0);
                },
            );
        }
        AxisRange::OneSided => {
            line(
                ui,
                w,
                "device.axis_editor.deadzone_rest",
                Some("device.axis_editor.deadzone_rest_hint"),
                |ui| {
                    moved |= pct(ui, &mut low, 0.0..=50.0);
                },
            );
            line(
                ui,
                w,
                "device.axis_editor.deadzone_full",
                Some("device.axis_editor.deadzone_full_hint"),
                |ui| {
                    moved |= pct(ui, &mut high, 0.0..=50.0);
                },
            );
        }
    }
    if moved && lines::set_deadzones(s, low, center_now, high).is_err() {
        refused = Some("device.axis_editor.refused_deadzones");
    }
    let curve_top = ui.cursor().min.y;
    line(ui, w, "device.axis_editor.curve", None, |ui| {
        if s.curve_low.is_some() {
            // Two curves, one per side: only a profile file sets that; the editor leaves it as it is.
            name(ui, w, "device.axis_editor.per_side");
            return;
        }
        let mut choice = CurveChoice::of(&s.curve);
        ui.radio_value(
            &mut choice,
            CurveChoice::Linear,
            w.get("device.axis_editor.linear", &[]),
        );
        ui.radio_value(
            &mut choice,
            CurveChoice::Expo,
            w.get("device.axis_editor.expo", &[]),
        )
        .hint(w.get("device.axis_editor.expo_hint", &[]));
        ui.radio_value(
            &mut choice,
            CurveChoice::Points,
            w.get("device.axis_editor.points", &[]),
        )
        .hint(w.get("device.axis_editor.points_hint", &[]));
        lines::choose_curve(s, choice);
    });
    // Softness, its own line under the curve kinds: a soft center's amount, or how round a
    // curve through points is between them.
    if s.curve_low.is_none() {
        if let Some(mut k) = lines::expo_pct(s) {
            line(
                ui,
                w,
                "device.axis_editor.softness",
                Some("device.axis_editor.expo_hint"),
                |ui| {
                    if pct(ui, &mut k, 0.0..=100.0) && lines::set_expo(s, k).is_err() {
                        refused = Some("device.axis_editor.refused_expo");
                    }
                },
            );
        } else if let Some(mut k) = lines::softness_pct(s) {
            line(
                ui,
                w,
                "device.axis_editor.softness",
                Some("device.axis_editor.softness_points_hint"),
                |ui| {
                    if pct(ui, &mut k, 0.0..=100.0) {
                        lines::set_softness(s, k);
                    }
                },
            );
        }
    }
    // The walk's curve spot (DESIGN.md "Each editor's help"): the curve kinds and their softness.
    let done = ui.min_rect();
    state.walk_curve = Some(Rect::from_x_y_ranges(
        done.x_range(),
        curve_top..=done.max.y,
    ));
    line(ui, w, "device.axis_editor.invert", None, |ui| {
        ui.checkbox(&mut s.invert, "");
    });
    // The output limit, one line per side on a centered axis.
    let (mut lo, mut hi) = lines::limit_pct(s);
    let mut changed = false;
    if s.range == AxisRange::Centered {
        line(
            ui,
            w,
            "device.axis_editor.limit_upper",
            Some("device.axis_editor.limit_hint"),
            |ui| changed |= pct(ui, &mut hi, 1.0..=100.0),
        );
        line(
            ui,
            w,
            "device.axis_editor.limit_lower",
            Some("device.axis_editor.limit_hint"),
            |ui| changed |= pct(ui, &mut lo, 1.0..=100.0),
        );
    } else {
        line(
            ui,
            w,
            "device.axis_editor.limit",
            Some("device.axis_editor.limit_hint"),
            |ui| changed |= pct(ui, &mut hi, 1.0..=100.0),
        );
        // One side only: both kept equal, as the profile wants it (`limit = 0.8`; an orange refusal
        // otherwise).
        lo = hi;
    }
    if changed && lines::set_limit(s, lo, hi).is_err() {
        refused = Some("device.axis_editor.refused_limit");
    }
    if refused.is_some() {
        state.refused = refused;
    } else if ui.input(|i| i.pointer.any_released()) {
        state.refused = None;
    }
    if let Some(key) = state.refused {
        ui.label(RichText::new(w.get(key, &[])).color(level_color(Level::Orange)));
    }
}
