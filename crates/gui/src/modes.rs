//! The mode tree editor (DESIGN.md "GUI", the mode tree editor; sketch `docs/gui/mode-tree-editor.html`),
//! opened by the gear beside "Modes" on the actions page, floating over it, the rest dimmed, as the curve editor: a
//! top-down tree, Default at the root, "+" beside a mode for a sibling and under it for a child, drag and drop to change
//! a parent (asked first), and a side panel for the selected mode:
//! parent, what it changes, the inputs switching to it, the LED layer (later), rename, start mode, color, delete.
//! Every edit is a [`ModeCommand`]; the layout and the words are in [`crate::mode_tree`].

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, Vec2,
};
use sidestick_core::level::Level;
use sidestick_core::profile::{ItemId, MODE_PALETTE, ModeId};

use crate::i18n::Words;
use crate::look::TextSize;
use crate::mode_tree::{self, Place};
use crate::model::{Command, DeviceView, ModeCommand, ModeLine};
use crate::theme::{self, DARK, Hint, OUTLINE, RADIUS};

const NODE: Vec2 = Vec2::new(112.0, 44.0);
/// From one column to the next, and one row to the next: room for the sibling "+" and the child "+".
const STEP: Vec2 = Vec2::new(150.0, 92.0);
const PLUS: Vec2 = Vec2::new(22.0, 18.0);
const PANEL_WIDTH: f32 = 230.0;
/// The tree's room at least, however small the tree (Default alone).
const TREE_MIN: Vec2 = Vec2::new(380.0, 220.0);

#[derive(Default)]
pub(crate) struct ModesUi {
    open: bool,
    /// By hidden ID, as everything kept from one frame to the next: an add, a delete or
    /// Ctrl+Z renumbers the modes, never the IDs.
    selected: ItemId,
    /// The name being typed (Rename, or a mode just added).
    renaming: Option<String>,
    /// The name field's text to select as it shows (a mode just added, Rename clicked): typing replaces it.
    select_name: bool,
    /// A "+" clicked: the modes there were. The one the view brings with an ID not among them is the new one (IDs
    /// are never reused), selected and named.
    pending: Option<Vec<ItemId>>,
    /// A drop to confirm: the mode and its new parent.
    ask_move: Option<(ItemId, ItemId)>,
    ask_delete: Option<ItemId>,
    /// "LED layer" clicked: the LED canvas opens through that mode (its hidden ID); the tree editor stays under it.
    pub(crate) led_layer: Option<ItemId>,
    /// The walk "Modes, the tree" (DESIGN.md "Each editor's help" point 6): (1) Default, (2) the selected mode with its
    /// "+" buttons, (3) the side panel, (4) "LED layer"; the card as the fallback, and its "?" by Done.
    pub(crate) walk: crate::walk_spots::WalkSpots,
    /// The walk points at "LED layer": its button lit, nothing opened (the window sets it each frame).
    pub(crate) light_led_layer: bool,
}

impl ModesUi {
    pub(crate) fn open(&mut self) {
        *self = Self {
            open: true,
            ..Self::default()
        };
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn close(&mut self) {
        self.open = false;
    }

    /// An edit refused: a "+" waiting for its new mode stops waiting.
    pub(crate) fn refused(&mut self) {
        self.pending = None;
    }

    /// Its walk while it's open, nothing over it (the LED canvas opened from it has its own).
    pub(crate) fn walk_name(&self) -> Option<&'static str> {
        self.open.then_some("walk_mode_tree")
    }

    /// Its "?" clicked: its walk again.
    pub(crate) fn take_walk_again(&mut self) -> Option<&'static str> {
        (self.open && self.walk.take_again()).then_some("walk_mode_tree")
    }
}

/// The floating card, while open: "Profile › Modes", the tree with the hint under it, the side panel, Done.
pub(crate) fn show(
    ctx: &egui::Context,
    w: &Words,
    view: &DeviceView,
    profile: &str,
    mu: &mut ModesUi,
    out: &mut Vec<Command>,
) {
    mu.walk.clear();
    if !mu.open {
        return;
    }
    let lines = &view.modes;
    // A "+" clicked: once the view has the new mode, select it and name it.
    if let Some(before) = &mu.pending
        && let Some(new) = lines.iter().find(|l| !before.contains(&l.mode.key))
    {
        mu.pending = None;
        mu.selected = new.mode.key;
        mu.renaming = Some(new.mode.name.clone());
        mu.select_name = true;
    }
    if line(lines, mu.selected).is_none() {
        mu.selected = ItemId::DEFAULT_MODE;
        mu.renaming = None;
    }
    // Escape closes it, unless it's for the name field or a question.
    let asking = mu.ask_move.is_some() || mu.ask_delete.is_some();
    if !asking && mu.renaming.is_none() && theme::escape_closes(ctx) {
        mu.open = false;
        return;
    }
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::unique("modes-shade"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_black_alpha(150));
        });
    let (places, columns) = mode_tree::layout(lines);
    let rows = places.iter().map(|p| p.row).max().unwrap_or(0) + 1;
    let tree_size = Vec2::new(
        columns as f32 * STEP.x + PLUS.x,
        (rows - 1) as f32 * STEP.y + NODE.y + PLUS.y + 12.0,
    );
    // A fixed size, as the Settings and Tutorials overlay (with one mode or three, the card would be so
    // small its hint slides under its buttons): the window's width and height less the same margins, the tree scrolling
    // inside. Its card: the tree, a gap, the side panel, the frame's margins.
    let width = (screen.width() - 160.0).clamp(720.0, 1100.0);
    let room = (screen.height() - 160.0 - 100.0).max(320.0);
    let tree_room = Vec2::new(width - 36.0 - 16.0 - PANEL_WIDTH, room - 80.0).max(TREE_MIN);
    egui::Area::new(egui::Id::unique("modes"))
        .order(egui::Order::Foreground)
        .pivot(Align2::CENTER_CENTER)
        .fixed_pos(screen.center())
        .show(ctx, |ui| {
            let card = Frame::new()
                .fill(DARK.card)
                .stroke(Stroke::new(OUTLINE * 0.5, DARK.muted))
                .corner_radius(CornerRadius::same(RADIUS))
                .inner_margin(Margin::symmetric(18, 16))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{profile} ›")).color(DARK.muted));
                        ui.label(RichText::new(w.get("modes.title", &[])).strong());
                    });
                    ui.add_space(12.0);
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(tree_room.x);
                            egui::ScrollArea::both()
                                .id_salt("mode-tree")
                                .max_height(tree_room.y)
                                .min_scrolled_height(tree_room.y)
                                .auto_shrink([false, false])
                                .show(ui, |ui| tree(ui, w, lines, &places, tree_size, mu, out));
                        });
                        ui.add_space(16.0);
                        if let Some(l) = line(lines, mu.selected) {
                            ui.vertical(|ui| side_panel(ui, w, lines, l, mu, out));
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        // The hint wraps beside the buttons, never under them.
                        let hint = Vec2::new((ui.available_width() - 120.0).max(120.0), 0.0);
                        ui.allocate_ui(hint, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(w.get("modes.hint", &[])).color(DARK.muted),
                                )
                                .wrap(),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button(w.get("modes.done", &[])).clicked() {
                                mu.open = false;
                            }
                            // Its walk again, before Done (as every editor's).
                            let help = ui
                                .button(w.get("tip.help", &[]))
                                .hint(w.get("tip.walk.again", &[]));
                            if help.clicked() {
                                mu.walk.ask_again();
                            }
                        });
                    });
                });
            mu.walk.whole(card.response.rect);
        });
    ask_move(ctx, w, lines, mu, out);
    ask_delete(ctx, w, view, mu, out);
}

/// A mode by its hidden ID.
fn line(lines: &[ModeLine], key: ItemId) -> Option<&ModeLine> {
    lines.iter().find(|l| l.mode.key == key)
}

fn color(c: sidestick_core::led::Color) -> Color32 {
    Color32::from_rgb(c.r, c.g, c.b)
}

fn tree(
    ui: &mut egui::Ui,
    w: &Words,
    lines: &[ModeLine],
    places: &[Place],
    size: Vec2,
    mu: &mut ModesUi,
    out: &mut Vec<Command>,
) {
    // Centered across its room when narrower (Default in the middle, for readability).
    let width = ui.available_width().max(size.x);
    let (area, _) = ui.allocate_exact_size(Vec2::new(width, size.y), Sense::hover());
    let origin = area.min + Vec2::new((width - size.x) / 2.0, 0.0);
    let at = |p: &Place| {
        Rect::from_min_size(
            origin + Vec2::new(p.column * STEP.x, p.row as f32 * STEP.y),
            NODE,
        )
    };
    // The lines first, under the nodes: down from the parent, across, down to the child.
    let stroke = Stroke::new(1.0, DARK.faint);
    for p in places {
        let Some(parent) = p.parent.and_then(|m| places.iter().find(|q| q.mode == m)) else {
            continue;
        };
        let (from, to) = (at(parent), at(p));
        let mid = from.bottom() + (to.top() - from.bottom()) / 2.0;
        let painter = ui.painter();
        painter.line_segment(
            [from.center_bottom(), Pos2::new(from.center().x, mid)],
            stroke,
        );
        painter.line_segment(
            [
                Pos2::new(from.center().x, mid),
                Pos2::new(to.center().x, mid),
            ],
            stroke,
        );
        painter.line_segment([Pos2::new(to.center().x, mid), to.center_top()], stroke);
    }
    let dragging = egui::DragAndDrop::has_payload_of_type::<ItemId>(ui.ctx());
    let place_of = |key: ItemId| line(lines, key).map(|l| l.mode.id);
    for p in places {
        let Some(l) = lines.iter().find(|l| l.mode.id == p.mode) else {
            continue;
        };
        let rect = at(p);
        let r = ui.interact(
            rect,
            ui.scope_id().with(("mode", p.mode.0)),
            Sense::click_and_drag(),
        );
        let key = l.mode.key;
        if r.clicked() && mu.selected != key {
            mu.selected = key;
            mu.renaming = None;
        }
        // The root can't move.
        if l.parent.is_some() {
            r.dnd_set_drag_payload(key);
            if r.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }
        }
        let fits = |m: &ItemId| place_of(*m).is_some_and(|m| mode_tree::can_drop(lines, m, p.mode));
        let target = r.dnd_hover_payload::<ItemId>().is_some_and(|m| fits(&m));
        if let Some(m) = r.dnd_release_payload::<ItemId>().filter(|m| fits(m)) {
            mu.ask_move = Some((*m, key));
        }
        let selected = mu.selected == key;
        // The walk: (1) Default; (2) the selected mode with its "+" buttons (they show on it, no hover needed).
        if l.parent.is_none() {
            mu.walk.mark(0, rect);
        }
        if selected {
            mu.walk.mark(1, rect);
        }
        let tint = color(l.mode.color);
        let painter = ui.painter();
        let fill = if selected {
            DARK.card.lerp_to_gamma(tint, 0.18)
        } else {
            DARK.card
        };
        painter.rect_filled(rect, CornerRadius::same(RADIUS), fill);
        let outline = if target {
            Stroke::new(2.0, DARK.ok)
        } else if selected {
            Stroke::new(1.5, tint)
        } else {
            Stroke::new(OUTLINE, DARK.line)
        };
        painter.rect_stroke(
            rect,
            CornerRadius::same(RADIUS),
            outline,
            StrokeKind::Inside,
        );
        // Being dragged: dimmed where it was.
        let dim = dragging && r.dragged();
        let text = if dim { DARK.faint } else { DARK.text };
        painter.circle_filled(rect.left_center() + Vec2::new(12.0, -7.0), 4.0, tint);
        painter.text(
            rect.center_top() + Vec2::new(4.0, 15.0),
            Align2::CENTER_CENTER,
            &l.mode.name,
            crate::theme::font(TextSize::Heading),
            text,
        );
        let sub = if l.start {
            w.get("modes.start", &[])
        } else {
            w.count("modes.inputs", l.changes.0, &[])
        };
        painter.text(
            rect.center_bottom() + Vec2::new(0.0, -12.0),
            Align2::CENTER_CENTER,
            sub,
            crate::theme::font(TextSize::Body),
            DARK.muted,
        );
        // The "+" buttons, on the selected mode and the one hovered (not while dragging).
        if dragging || !(selected || r.hovered()) {
            continue;
        }
        let new_name = w.get("modes.new_name", &[]);
        if let Some(parent) = l.parent.as_ref().map(|q| q.id) {
            let beside =
                Rect::from_min_size(rect.right_center() + Vec2::new(6.0, -PLUS.y / 2.0), PLUS);
            if selected {
                mu.walk.mark(1, beside);
            }
            if plus(ui, beside, ("beside", p.mode.0))
                .hint(w.get("modes.add_sibling", &[]))
                .clicked()
            {
                add(lines, parent, Some(p.mode), new_name.clone(), mu, out);
            }
        }
        let under = Rect::from_min_size(rect.center_bottom() + Vec2::new(-PLUS.x / 2.0, 6.0), PLUS);
        if selected {
            mu.walk.mark(1, under);
        }
        if plus(ui, under, ("under", p.mode.0))
            .hint(w.get("modes.add_child", &[]))
            .clicked()
        {
            add(lines, p.mode, None, new_name, mu, out);
        }
    }
}

fn plus(ui: &mut egui::Ui, rect: Rect, salt: (&str, usize)) -> egui::Response {
    let r = ui.interact(rect, ui.scope_id().with(salt), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), DARK.bg);
    let line = if r.hovered() { DARK.text } else { DARK.line };
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(OUTLINE, line),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "+",
        crate::theme::font(TextSize::Body),
        DARK.muted,
    );
    r
}

fn add(
    lines: &[ModeLine],
    parent: ModeId,
    after: Option<ModeId>,
    name: String,
    mu: &mut ModesUi,
    out: &mut Vec<Command>,
) {
    mu.pending = Some(lines.iter().map(|l| l.mode.key).collect());
    mu.renaming = None;
    out.push(Command::Mode(ModeCommand::Add {
        parent,
        after,
        name,
    }));
}

/// Whether `name` can go to `mode`: not empty, no other mode's, never "Default" (case aside).
fn name_free(lines: &[ModeLine], mode: ModeId, name: &str) -> bool {
    let others = (lines.iter())
        .filter(|l| l.mode.id != mode || l.parent.is_none())
        .map(|l| l.mode.name.as_str());
    sidestick_core::name_free(name, others)
}

fn side_panel(
    ui: &mut egui::Ui,
    w: &Words,
    lines: &[ModeLine],
    l: &ModeLine,
    mu: &mut ModesUi,
    out: &mut Vec<Command>,
) {
    let mode = l.mode.id;
    let root = l.parent.is_none();
    let panel = Frame::new()
        .fill(DARK.panel)
        .stroke(Stroke::new(OUTLINE, DARK.line))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(PANEL_WIDTH - 24.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            // The name, or the field renaming it, its button on the same line (Rename inline with
            // the name, like OK while renaming): Enter keeps it, Escape leaves it as it was.
            if let Some(name) = &mut mu.renaming {
                let select = std::mem::take(&mut mu.select_name);
                let mut ok = false;
                let free = name_free(lines, mode, name);
                ui.horizontal(|ui| {
                    let width = ui.available_width() - 44.0;
                    let edit = theme::name_field(ui, name, width, select);
                    if !select && !edit.has_focus() && !edit.lost_focus() {
                        edit.request_focus();
                    }
                    ok = ui
                        .add_enabled(free, egui::Button::new(w.get("modes.rename_ok", &[])))
                        .clicked();
                });
                if !free && !name.trim().is_empty() {
                    ui.label(
                        RichText::new(w.get("modes.name_taken", &[]))
                            .color(theme::level(Level::Orange)),
                    );
                }
                let (enter, escape) = ui.input(|i| {
                    (
                        i.key_pressed(egui::Key::Enter),
                        i.key_pressed(egui::Key::Escape),
                    )
                });
                if (ok || enter) && free {
                    if name.trim() != l.mode.name {
                        out.push(Command::Mode(ModeCommand::Rename {
                            mode,
                            name: name.trim().to_string(),
                        }));
                    }
                    mu.renaming = None;
                } else if escape {
                    mu.renaming = None;
                }
            } else {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&l.mode.name).strong());
                    if !root {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button(w.get("modes.rename", &[])).clicked() {
                                mu.renaming = Some(l.mode.name.clone());
                                mu.select_name = true;
                            }
                        });
                    }
                });
            }
            let parent = match &l.parent {
                Some(p) => w.get("modes.parent", &[("parent", &p.name)]),
                None => w.get("modes.root", &[]),
            };
            ui.label(RichText::new(parent).color(DARK.muted));
            let (inputs, devices) = l.changes;
            let changes = if inputs == 0 {
                w.get("modes.changes_none", &[])
            } else {
                w.get(
                    "modes.changes",
                    &[
                        ("inputs", &w.count("modes.inputs", inputs, &[])),
                        ("devices", &w.count("modes.devices", devices, &[])),
                    ],
                )
            };
            ui.label(RichText::new(changes).color(DARK.muted));
            if !root {
                let switched = if l.switched_by == 0 {
                    w.get("modes.switched_by_none", &[])
                } else {
                    w.count("modes.switched_by", l.switched_by, &[])
                };
                ui.label(RichText::new(switched).color(DARK.muted));
            }
            ui.add_space(4.0);
            // The mode's LED colors (DESIGN.md "The LED canvas", point 14): the LED canvas through this mode.
            // Lit in the hints' sky blue while the mode walk points at it.
            let mut layer = egui::Button::new(w.get("modes.led_layer", &[]));
            if mu.light_led_layer {
                layer = layer.stroke(Stroke::new(OUTLINE, theme::HINT));
            }
            let layer = ui.add(layer).hint(w.get("modes.led_layer_hint", &[]));
            mu.walk.mark(3, layer.rect);
            if layer.clicked() {
                mu.led_layer = Some(l.mode.key);
            }
            if ui
                .add_enabled(!l.start, egui::Button::new(w.get("modes.make_start", &[])))
                .disabled_hint(w.get("modes.is_start", &[]))
                .clicked()
            {
                out.push(Command::Mode(ModeCommand::Start(mode)));
            }
            // Its color, from the swatches. Default's isn't in the file: not picked here.
            if !root {
                ui.add_space(4.0);
                ui.label(RichText::new(w.get("modes.color_title", &[])).color(DARK.muted));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for c in MODE_PALETTE {
                        let r = theme::swatch(ui, c, c == l.mode.color);
                        if r.clicked() && c != l.mode.color {
                            out.push(Command::Mode(ModeCommand::Color { mode, color: c }));
                        }
                    }
                });
                ui.add_space(4.0);
                let red = theme::level(Level::Red);
                if ui
                    .add(egui::Button::new(
                        RichText::new(w.get("modes.delete", &[])).color(red),
                    ))
                    .clicked()
                {
                    mu.ask_delete = Some(l.mode.key);
                    out.push(Command::DeleteQuestion(Some(l.mode.key)));
                }
            }
        });
    // The walk's third step: the side panel (name, color, start mode).
    mu.walk.mark(2, panel.response.rect);
}

/// "Missile will inherit from Flight instead of Combat: are you sure?".
fn ask_move(
    ctx: &egui::Context,
    w: &Words,
    lines: &[ModeLine],
    mu: &mut ModesUi,
    out: &mut Vec<Command>,
) {
    let Some((mode, parent)) = mu.ask_move else {
        return;
    };
    let (Some(l), Some(new)) = (line(lines, mode), line(lines, parent)) else {
        mu.ask_move = None;
        return;
    };
    let old = l.parent.as_ref().map_or("", |p| p.name.as_str());
    let kind = crate::dialog::Kind::Question;
    let open = crate::dialog::show(ctx, "mode-move", DARK.muted, 372.0, kind, |ui| {
        crate::dialog::title(ui, w.get("modes.move_title", &[]));
        ui.add_space(8.0);
        ui.label(w.get(
            "modes.move_question",
            &[
                ("mode", &l.mode.name),
                ("new", &new.mode.name),
                ("old", old),
            ],
        ));
        ui.add_space(8.0);
        let (go, cancel) = crate::dialog::buttons(ui, w.get("modes.cancel", &[]), |ui| {
            ui.button(w.get("modes.move", &[])).clicked()
        });
        if go {
            out.push(Command::Mode(ModeCommand::Move {
                mode: l.mode.id,
                parent: new.mode.id,
            }));
        }
        !go && !cancel
    });
    if !open {
        mu.ask_move = None;
    }
}

/// "Delete Combat?": what moves up and what goes with it (M13), then Ctrl+Z.
fn ask_delete(
    ctx: &egui::Context,
    w: &Words,
    view: &DeviceView,
    mu: &mut ModesUi,
    out: &mut Vec<Command>,
) {
    let Some(mode) = mu.ask_delete else {
        return;
    };
    let lines = &view.modes;
    let Some(l) = line(lines, mode) else {
        mu.ask_delete = None;
        out.push(Command::DeleteQuestion(None));
        return;
    };
    // Its report comes with the next view (asked when Delete was clicked).
    let Some((_, report)) = view.delete.as_ref().filter(|(key, _)| *key == mode) else {
        return;
    };
    let red = theme::level(Level::Red);
    let kind = crate::dialog::Kind::Question;
    let open = crate::dialog::show(ctx, "mode-delete", red, 372.0, kind, |ui| {
        // "Combat has:" one bullet each, "All will be removed with it. Are you sure?", then
        // what moves up.
        let said = mode_tree::delete_text(w, lines, report);
        let name = [("mode", l.mode.name.as_str())];
        if said.has.is_empty() {
            ui.label(RichText::new(w.get("modes.delete_sure", &name)).strong());
        } else {
            ui.label(w.get("modes.delete_has", &name));
            for s in &said.has {
                ui.label(format!("  •  {s}"));
            }
            ui.add_space(4.0);
            ui.label(RichText::new(w.get("modes.delete_all_go", &[])).strong());
        }
        if !said.notes.is_empty() {
            ui.add_space(4.0);
        }
        for s in &said.notes {
            ui.label(s);
        }
        ui.add_space(4.0);
        ui.label(RichText::new(w.get("modes.delete_undo", &[])).color(DARK.muted));
        ui.add_space(8.0);
        let (yes, cancel) = crate::dialog::buttons(ui, w.get("modes.cancel", &[]), |ui| {
            ui.button(RichText::new(w.get("modes.delete_confirm", &[])).color(red))
                .clicked()
        });
        if yes {
            out.push(Command::Mode(ModeCommand::Delete(l.mode.id)));
        }
        !yes && !cancel
    });
    if !open {
        mu.ask_delete = None;
        out.push(Command::DeleteQuestion(None));
    }
}
