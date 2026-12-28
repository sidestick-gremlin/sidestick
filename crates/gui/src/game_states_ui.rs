//! The Game states editor (IDEAS.md "The game state layer", point 6; sketch `docs/gui/game-states-tab.html`), opened by
//! the Game states tab's gear as a floating card over the actions page, the twin of the mode tree editor: flat, the
//! order the priority (drag to reorder), the side panel a mode's (rename, what it changes, color, delete) plus **Used
//! for**: one line per entry, its values only, a pen and a bin. The pen opens the conditions editor's entry variant
//! ([`entry_editor`]): the add-on's states only, all of them true, nothing else. Every edit is a
//! [`ModeCommand`]; the pure part is in [`crate::game_states`].

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, RichText, Sense, Stroke,
    Vec2,
};
use sidestick_core::condition::{Condition, Conditions, Reads, Test};
use sidestick_core::input::InputRef;
use sidestick_core::level::Level;
use sidestick_core::profile::{ItemId, MODE_PALETTE};

use crate::i18n::Words;
use crate::model::{Command, ConfigLine, DeviceView, LiveInputs, ModeCommand};
use crate::theme::{self, DARK, Hint, OUTLINE, RADIUS};

const LIST_WIDTH: f32 = 260.0;
/// The background of the one in charge, and of an entry true now: its color, faint (as the tab's active modes).
const LIT: f32 = 0.18;
/// The entry editor: as wide as the conditions editor.
const ENTRY_WIDTH: f32 = 540.0;

#[derive(Default)]
pub(crate) struct GameStatesUi {
    open: bool,
    /// By hidden ID: a move, an add or a delete renumbers the configs, never their IDs.
    selected: Option<ItemId>,
    /// The name being typed (Rename, or a game state just added).
    renaming: Option<String>,
    select_name: bool,
    /// "+ New game state" clicked: the configs there were. The one the view brings that isn't among them is the new
    /// one, selected and named.
    pending: Option<Vec<ItemId>>,
    ask_delete: Option<ItemId>,
    /// An entry open in the conditions editor's entry variant.
    entry: Option<EntryEdit>,
}

/// An entry being edited: nothing is sent before Done.
struct EntryEdit {
    config: ItemId,
    /// As opened (None: a new one): named by its content in the command, never by its place.
    was: Option<Vec<InputRef>>,
    draft: Vec<InputRef>,
}

impl GameStatesUi {
    pub(crate) fn open(&mut self) {
        *self = Self {
            open: true,
            ..Self::default()
        };
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// An edit refused: "+ New game state" stops waiting.
    pub(crate) fn refused(&mut self) {
        self.pending = None;
    }
}

fn line(lines: &[ConfigLine], key: ItemId) -> Option<&ConfigLine> {
    lines.iter().find(|l| l.mode.key == key)
}

fn color(c: sidestick_core::led::Color) -> Color32 {
    Color32::from_rgb(c.r, c.g, c.b)
}

/// One set of names with the modes.
fn name_free(view: &DeviceView, key: ItemId, name: &str) -> bool {
    let name = name.trim().to_lowercase();
    !name.is_empty()
        && (view.modes.iter().map(|l| &l.mode))
            .chain(view.game_states.iter().map(|l| &l.mode))
            .all(|m| m.key == key || m.name.trim().to_lowercase() != name)
}

/// The floating card, while open: "Profile › Game states", the list, the side panel, the hint and Done.
#[allow(clippy::too_many_arguments)] // the view, its live states and the one in charge
pub(crate) fn show(
    ctx: &egui::Context,
    w: &Words,
    view: &DeviceView,
    live: &LiveInputs,
    active: Option<ItemId>,
    profile: &str,
    gu: &mut GameStatesUi,
    out: &mut Vec<Command>,
) {
    if !gu.open {
        return;
    }
    let lines = &view.game_states;
    if let Some(before) = &gu.pending
        && let Some(new) = lines.iter().find(|l| !before.contains(&l.mode.key))
    {
        gu.pending = None;
        gu.selected = Some(new.mode.key);
        gu.renaming = Some(new.mode.name.clone());
        gu.select_name = true;
    }
    if gu.selected.is_none_or(|k| line(lines, k).is_none()) {
        gu.selected = lines.first().map(|l| l.mode.key);
        gu.renaming = None;
    }
    let asking = gu.ask_delete.is_some() || gu.entry.is_some();
    if !asking && gu.renaming.is_none() && theme::escape_closes(ctx) {
        gu.open = false;
        return;
    }
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::unique("game-states-shade"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_black_alpha(150));
        });
    // A fixed size, as the Settings overlay and the mode tree editor: the window's width and
    // height less the same margins, the list and the side panel scrolling inside.
    let width = (screen.width() - 160.0).clamp(720.0, 1100.0);
    let room = (screen.height() - 160.0 - 100.0).max(320.0);
    let panel_width = width - 36.0 - LIST_WIDTH - 16.0;
    egui::Area::new(egui::Id::unique("game-states"))
        .order(egui::Order::Foreground)
        .pivot(Align2::CENTER_CENTER)
        .fixed_pos(screen.center())
        .show(ctx, |ui| {
            Frame::new()
                .fill(DARK.card)
                .stroke(Stroke::new(OUTLINE * 0.5, DARK.muted))
                .corner_radius(CornerRadius::same(RADIUS))
                .inner_margin(Margin::symmetric(18, 16))
                .show(ui, |ui| {
                    ui.set_width(width - 36.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{profile} ›")).color(DARK.muted));
                        ui.label(RichText::new(w.get("game_states.title", &[])).strong());
                    });
                    ui.add_space(12.0);
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(LIST_WIDTH);
                            egui::ScrollArea::vertical()
                                .id_salt("game-states-list")
                                .min_scrolled_height(room)
                                .max_height(room)
                                .auto_shrink([false, false])
                                .show(ui, |ui| list(ui, w, view, active, gu, out));
                        });
                        ui.add_space(16.0);
                        ui.vertical(|ui| {
                            ui.set_width(panel_width);
                            egui::ScrollArea::vertical()
                                .id_salt("game-states-panel")
                                .min_scrolled_height(room)
                                .max_height(room)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    if let Some(l) = gu.selected.and_then(|k| line(lines, k)) {
                                        side_panel(ui, w, view, live, active, l, gu, out);
                                    }
                                });
                        });
                    });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let hint = Vec2::new((ui.available_width() - 90.0).max(120.0), 0.0);
                        ui.allocate_ui(hint, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(w.get("game_states.hint", &[])).color(DARK.muted),
                                )
                                .wrap(),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button(w.get("modes.done", &[])).clicked() {
                                gu.open = false;
                            }
                        });
                    });
                });
        });
    ask_delete(ctx, w, view, gu, out);
    if let Some(edit) = &mut gu.entry {
        let name = line(lines, edit.config).map_or(String::new(), |l| l.mode.name.clone());
        let config = line(lines, edit.config).map(|l| l.mode.id);
        match (entry_editor(ctx, w, view, live, &name, edit), config) {
            (EntryDone::Open, Some(_)) => {}
            (EntryDone::Done, Some(config)) => {
                let edit = gu.entry.take().expect("open");
                // Only a change is sent (a new entry left empty is nothing).
                if edit.was.as_deref() != Some(edit.draft.as_slice())
                    && !(edit.was.is_none() && edit.draft.is_empty())
                {
                    out.push(Command::Mode(ModeCommand::Entry {
                        config,
                        was: edit.was,
                        entry: edit.draft,
                    }));
                }
            }
            // Cancelled, or its game state gone meanwhile.
            _ => gu.entry = None,
        }
    }
}

/// The configs in their order: its place, its color, its name; dragged onto another, it takes that one's place. While On,
/// the one the game picked has the background in its color, as in the tab.
fn list(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    active: Option<ItemId>,
    gu: &mut GameStatesUi,
    out: &mut Vec<Command>,
) {
    ui.spacing_mut().item_spacing.y = 6.0;
    let dragging = egui::DragAndDrop::has_payload_of_type::<ItemId>(ui.ctx());
    for (i, l) in view.game_states.iter().enumerate() {
        let selected = gu.selected == Some(l.mode.key);
        let c = color(l.mode.color);
        let fill = if active == Some(l.mode.key) {
            c.gamma_multiply(LIT)
        } else {
            DARK.card
        };
        let frame = Frame::new()
            .inner_margin(Margin::symmetric(8, 6))
            .corner_radius(CornerRadius::same(RADIUS))
            .fill(fill)
            .stroke(Stroke::new(OUTLINE, if selected { c } else { DARK.line }));
        let inner = frame.show(ui, |ui| {
            ui.set_width(LIST_WIDTH - 18.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}", i + 1)).color(DARK.faint));
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 4.5, c);
                let text = RichText::new(&l.mode.name);
                ui.label(if selected { text.color(c) } else { text });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new("⋮⋮").color(DARK.faint));
                });
            });
        });
        // In charge: lit and striped, a reminder it's the add-on's part.
        if active == Some(l.mode.key) {
            theme::addon_stripes(ui.painter(), inner.response.rect, f32::from(RADIUS));
        }
        let r = ui
            .interact(
                inner.response.rect,
                ui.scope_id().with(("game-state-row", l.mode.key)),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(if dragging {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::Grab
            });
        if r.clicked() && !selected {
            gu.selected = Some(l.mode.key);
            gu.renaming = None;
        }
        if r.drag_started() {
            egui::DragAndDrop::set_payload(ui.ctx(), l.mode.key);
        }
        // A drop on this row: the dragged one takes its place.
        if let Some(key) = r.dnd_release_payload::<ItemId>()
            && *key != l.mode.key
            && let Some(dragged) = line(&view.game_states, *key)
        {
            out.push(Command::Mode(ModeCommand::MoveGameState {
                config: dragged.mode.id,
                to: i,
            }));
        }
        if dragging && r.contains_pointer() {
            ui.painter().rect_stroke(
                inner.response.rect,
                CornerRadius::same(RADIUS),
                Stroke::new(OUTLINE, theme::HINT),
                egui::StrokeKind::Outside,
            );
        }
    }
    if ui.button(w.get("game_states.new", &[])).clicked() {
        gu.pending = Some(view.game_states.iter().map(|l| l.mode.key).collect());
        out.push(Command::Mode(ModeCommand::AddGameState {
            name: w.get("game_states.new_name", &[]),
        }));
    }
}

#[allow(clippy::too_many_arguments)] // the view, the live states and the one in charge
fn side_panel(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    live: &LiveInputs,
    active: Option<ItemId>,
    l: &ConfigLine,
    gu: &mut GameStatesUi,
    out: &mut Vec<Command>,
) {
    let mode = l.mode.id;
    Frame::new()
        .fill(DARK.panel)
        .stroke(Stroke::new(OUTLINE, DARK.line))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width() - 24.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            // The name, or the field renaming it (as the mode tree editor's).
            if let Some(name) = &mut gu.renaming {
                let select = std::mem::take(&mut gu.select_name);
                let free = name_free(view, l.mode.key, name);
                let mut ok = false;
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
                        RichText::new(w.get("game_states.name_taken", &[]))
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
                    gu.renaming = None;
                } else if escape {
                    gu.renaming = None;
                }
            } else {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&l.mode.name).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(w.get("modes.rename", &[])).clicked() {
                            gu.renaming = Some(l.mode.name.clone());
                            gu.select_name = true;
                        }
                    });
                });
            }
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
            // While On: in charge, or which one is and why (else a higher one matching too takes
            // over and nothing says so).
            let matches = (l.entries.iter()).any(|e| entry_true(view, live, e));
            match active.and_then(|k| line(&view.game_states, k)) {
                Some(a) if a.mode.key == l.mode.key => {
                    ui.label(
                        RichText::new(w.get("game_states.in_charge", &[]))
                            .color(color(l.mode.color)),
                    );
                }
                Some(a) if matches => {
                    ui.label(
                        RichText::new(w.get("game_states.beaten", &[("other", &a.mode.name)]))
                            .color(theme::level(Level::Orange)),
                    );
                }
                _ => {}
            }
            ui.add_space(6.0);
            // Used for: one line per entry, its values only, the pen and the bin on the right.
            ui.label(RichText::new(w.get("game_states.used_for", &[])).strong());
            let c = color(l.mode.color);
            for entry in &l.entries {
                let row = Frame::new()
                    .inner_margin(Margin {
                        left: 8,
                        right: 4,
                        top: 2,
                        bottom: 2,
                    })
                    .corner_radius(CornerRadius::same(RADIUS))
                    // True now: lit.
                    .fill(if entry_true(view, live, entry) {
                        c.gamma_multiply(LIT)
                    } else {
                        DARK.card
                    })
                    .stroke(Stroke::new(OUTLINE * 0.5, DARK.line))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(crate::game_states::entry_text(&view.games, entry));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if theme::bin(ui)
                                    .hint(w.get("game_states.remove_entry", &[]))
                                    .clicked()
                                {
                                    out.push(Command::Mode(ModeCommand::Entry {
                                        config: mode,
                                        was: Some(entry.clone()),
                                        entry: Vec::new(),
                                    }));
                                }
                                if ui
                                    .button(RichText::new("✎").color(DARK.muted))
                                    .hint(w.get("game_states.edit_entry", &[]))
                                    .clicked()
                                {
                                    gu.entry = Some(EntryEdit {
                                        config: l.mode.key,
                                        was: Some(entry.clone()),
                                        draft: entry.clone(),
                                    });
                                }
                            });
                        });
                    });
                // Its color on the left edge, as the sketch's.
                let r = row.response.rect;
                // True now: striped too.
                if entry_true(view, live, entry) {
                    theme::addon_stripes(ui.painter(), r, f32::from(RADIUS));
                }
                ui.painter().rect_filled(
                    egui::Rect::from_min_max(r.min, egui::pos2(r.min.x + 3.0, r.max.y)),
                    CornerRadius::same(RADIUS),
                    c,
                );
            }
            let states = crate::game_states::has_states(&view.games);
            let add = ui
                .add_enabled(states, egui::Button::new(w.get("game_states.add", &[])))
                .disabled_hint(w.get("game_states.add_none", &[]));
            if add.clicked() {
                gu.entry = Some(EntryEdit {
                    config: l.mode.key,
                    was: None,
                    draft: Vec::new(),
                });
            }
            ui.label(
                RichText::new(w.get("game_states.used_any", &[]))
                    .small()
                    .color(DARK.faint),
            );
            ui.add_space(6.0);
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
                gu.ask_delete = Some(l.mode.key);
                out.push(Command::DeleteQuestion(Some(l.mode.key)));
            }
        });
}

/// "Twins has: …, All will be removed with it": the mode tree editor's question (EDGE_CASES M13), a game state having
/// no children nor a start.
fn ask_delete(
    ctx: &egui::Context,
    w: &Words,
    view: &DeviceView,
    gu: &mut GameStatesUi,
    out: &mut Vec<Command>,
) {
    let Some(key) = gu.ask_delete else {
        return;
    };
    let Some(l) = line(&view.game_states, key) else {
        gu.ask_delete = None;
        out.push(Command::DeleteQuestion(None));
        return;
    };
    let Some((_, report)) = view.delete.as_ref().filter(|(k, _)| *k == key) else {
        return;
    };
    let red = theme::level(Level::Red);
    let kind = crate::dialog::Kind::Question;
    let open = crate::dialog::show(ctx, "game-state-delete", red, 372.0, kind, |ui| {
        let said = crate::mode_tree::delete_text(w, &view.modes, report);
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
        gu.ask_delete = None;
        out.push(Command::DeleteQuestion(None));
    }
}

enum EntryDone {
    Open,
    Done,
    Cancelled,
}

/// The conditions editor's entry variant: one row per value with its
/// live state, "+ Condition" listing only the add-ons' states (one value per state, one game), "Now:" and Done. Left
/// out, because an entry can't hold them: ALL / ANY (always all), Invert, the light, Ctrl + press.
fn entry_editor(
    ctx: &egui::Context,
    w: &Words,
    view: &DeviceView,
    live: &LiveInputs,
    name: &str,
    edit: &mut EntryEdit,
) -> EntryDone {
    let mut done = EntryDone::Open;
    if theme::escape_closes(ctx) {
        return EntryDone::Cancelled;
    }
    crate::action_editor::shade(ctx, None, "entry-shade");
    let screen = ctx.content_rect();
    let held = |i: InputRef| Condition {
        input: Reads::Input(i),
        test: Test::Held,
        not: false,
    };
    egui::Area::new(egui::Id::unique("entry-editor"))
        .order(egui::Order::Foreground)
        .pivot(Align2::CENTER_CENTER)
        .fixed_pos(screen.center())
        .show(ctx, |ui| {
            Frame::new()
                .fill(DARK.card)
                .stroke(Stroke::new(OUTLINE * 0.5, DARK.muted))
                .corner_radius(CornerRadius::same(RADIUS))
                .inner_margin(Margin::symmetric(18, 16))
                .show(ui, |ui| {
                    ui.set_width(ENTRY_WIDTH);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(w.get("conditions.title", &[])).strong());
                        let title = w.get("game_states.entry_title", &[("name", name)]);
                        ui.label(RichText::new(format!("· {title}")).color(DARK.muted));
                    });
                    ui.add_space(14.0);
                    let mut remove = None;
                    for (i, &input) in edit.draft.iter().enumerate() {
                        ui.horizontal(|ui| {
                            // "MSFS telemetry · category is airplane": its place says it all ("held" would read oddly).
                            let words = crate::condition_form::row_words(w, &held(input), view);
                            ui.label(words.place);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if theme::bin(ui)
                                    .hint(w.get("conditions.delete", &[]))
                                    .clicked()
                                {
                                    remove = Some(i);
                                }
                                let holds =
                                    crate::condition_form::row_holds(&held(input), live, view);
                                ui.label(
                                    RichText::new(crate::condition_form::truth(w, holds))
                                        .color(truth_color(holds)),
                                );
                            });
                        });
                        ui.separator();
                    }
                    if let Some(i) = remove {
                        edit.draft.remove(i);
                    }
                    ui.add_space(6.0);
                    ui.menu_button(w.get("conditions.add", &[]), |ui| {
                        add_menu(ui, w, view, edit)
                    });
                    ui.add_space(14.0);
                    ui.separator();
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let when = Conditions {
                            list: edit.draft.iter().map(|&i| held(i)).collect(),
                            ..Default::default()
                        };
                        let (before, now, after, holds) =
                            crate::condition_form::result(w, &when, live, view);
                        let gap = ui.spacing().item_spacing.x;
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.label(RichText::new(before).color(DARK.muted));
                        ui.label(RichText::new(now).color(truth_color(holds)));
                        ui.label(RichText::new(after).color(DARK.muted));
                        ui.spacing_mut().item_spacing.x = gap;
                        let (go, cancel) =
                            crate::dialog::buttons(ui, w.get("device.editor.cancel", &[]), |ui| {
                                ui.button(w.get("device.editor.done", &[])).clicked()
                            });
                        if go {
                            done = EntryDone::Done;
                        } else if cancel {
                            done = EntryDone::Cancelled;
                        }
                    });
                    if edit.draft.is_empty() && edit.was.is_some() {
                        ui.label(
                            RichText::new(w.get("game_states.entry_empty", &[]))
                                .small()
                                .color(DARK.faint),
                        );
                    }
                });
        });
    ctx.request_repaint_after(std::time::Duration::from_millis(50));
    done
}

fn truth_color(holds: bool) -> Color32 {
    if holds {
        theme::level(Level::Green)
    } else {
        theme::level(Level::Orange)
    }
}

/// "+ Condition" in an entry: by add-on, then its states, then their values ([`crate::game_states::choices`]).
fn add_menu(ui: &mut egui::Ui, w: &Words, view: &DeviceView, edit: &mut EntryEdit) {
    let choices = crate::game_states::choices(&view.games, &edit.draft);
    for d in view.in_profile().filter(|d| d.addon.is_some()) {
        let mine: Vec<_> = choices.iter().filter(|c| c.device == d.id).collect();
        if mine.is_empty() {
            continue;
        }
        ui.menu_button(&d.label, |ui| {
            for c in mine {
                ui.menu_button(&c.label, |ui| {
                    for (value, input) in &c.values {
                        // Its add-on's name, the value with a capital: "Engine count is 2".
                        let is = crate::game_lines::capital(value);
                        let text = w.get("device.game_state", &[("state", &c.label), ("is", &is)]);
                        if ui.button(text).clicked() {
                            edit.draft.push(*input);
                            ui.close();
                        }
                    }
                });
            }
        });
    }
}

/// Whether every value of an entry is the game's now (the add-on parked while Off: never).
fn entry_true(view: &DeviceView, live: &LiveInputs, entry: &[InputRef]) -> bool {
    let when = Conditions {
        list: (entry.iter())
            .map(|&i| Condition {
                input: Reads::Input(i),
                test: Test::Held,
                not: false,
            })
            .collect(),
        ..Default::default()
    };
    !entry.is_empty() && crate::condition_form::holds(&when, live, view)
}
