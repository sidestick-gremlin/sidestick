//! The cycle's editor (DESIGN.md "The cycle", its editor; sketch `docs/gui/cycle-editor.html`), in the action editors'
//! centered overlay ([`crate::action_editor`]): changes apply at once, Cancel puts it back. Its rows in the style
//! guide's steps list ([`crate::steps_list`]), one a line, numbered (row 1 the one armed at load); a click on a row's
//! chip, or a double click on the row, opens its own card over the editor (the key editor's keyboard for a key). "Add row ›" a list: vJoy button, key, mouse button.
//! Two notes under the list: the step fires when you let go; what a hold does (O13). The pure parts:
//! [`crate::cycle_rows`].

use std::cell::{Cell, RefCell};

use eframe::egui::{self, RichText};
use sidestick_core::cycle::{CycleRow, Hold, Plays};
use sidestick_core::level::Level;
use sidestick_core::macros::{Macro, Step, Target};
use sidestick_core::output::{VJoyButton, VJoyId};
use sidestick_core::profile::{Action, ActionKind};

use crate::cycle_rows as logic;
use crate::cycle_sync as sync;
use crate::i18n::Words;
use crate::steps_list::{self, ListEdit};
use crate::target_form::Kind;
use crate::target_ui::{self, Picked};
use crate::theme::{DARK, HINT, Hint};

pub const WIDTH: f32 = 460.0;

/// What the cycle editor remembers between frames (dropped with the window).
#[derive(Debug, Clone, Default)]
pub struct CycleEditState {
    /// The row whose picker is open.
    open: Option<usize>,
    /// The rows as they were before the open row's card opened, one just added not in them: what its Cancel puts back.
    before: Vec<CycleRow>,
    /// The open row's card.
    card: crate::target_ui::CardState,
    /// The same on a row that sets an axis, and which row that is.
    axis: crate::set_axis_form::SetAxisState,
    axis_row: Option<usize>,
    /// The rows as this editor left them last frame: changed under it (an undo), its picker closes.
    last: Option<Vec<CycleRow>>,
    /// Why Done waits (fewer than two rows, a row past the input's last value): the editor's changes wait in it, Esc does nothing, Cancel
    /// puts back the last good version. None: Done closes.
    pub done_reason: Option<String>,
}

impl CycleEditState {
    /// A row's picker is open: its card takes Escape, not the editor.
    pub fn typing(&self) -> bool {
        self.open.is_some()
    }

    /// A command renamed meanwhile: what the open card's Cancel puts back follows.
    pub fn renamed(&mut self, game: &str, old: &str, new: &str) {
        let mut was = Action::new(ActionKind::Cycle {
            rows: std::mem::take(&mut self.before),
        });
        crate::catalogue::follow_rename(&mut was, game, old, new);
        if let ActionKind::Cycle { rows } = was.kind {
            self.before = rows;
        }
    }

    /// A key row's keyboard is open and reads the real keys (Off).
    pub fn keys_live(&self) -> bool {
        self.open.is_some() && self.card.key.live()
    }

    /// The open card closes.
    pub fn close(&mut self) {
        self.open = None;
        self.reset_card();
    }

    fn reset_card(&mut self) {
        self.card.reset();
        self.axis = Default::default();
        self.axis_row = None;
    }

    /// Ctrl + turn on `input`, for the axis the open row sets, if it does. Its card stays: this change is its own.
    pub fn touched(
        &mut self,
        view: &crate::model::DeviceView,
        input: sidestick_core::input::InputRef,
        rows: &mut [CycleRow],
    ) {
        let row = self.open.and_then(|i| rows.get_mut(i));
        if let Some(set) = row.and_then(|r| r.set_axis_mut()) {
            self.axis.touched(view, input, set);
            self.last = Some(rows.to_vec());
        }
    }

    /// Whether the open row sets an axis.
    pub fn is_on_an_axis(&self, rows: &[CycleRow]) -> bool {
        (self.open.and_then(|i| rows.get(i))).is_some_and(|r| r.set_axis().is_some())
    }
}

/// What the editor reads from the view.
pub struct CycleView<'a> {
    /// The input's words ("Button 5").
    pub input: String,
    /// Every vJoy button an action presses: a new vJoy row takes another.
    pub used: &'a [VJoyButton],
    /// The vJoy device a new vJoy row goes to when the cycle has none (the input's, `Profile::pick_vjoy`).
    pub vjoy: VJoyId,
    /// Off: the real keys light a key row's keyboard.
    pub off: bool,
    /// Every game input the view knows: what "Follows ⌄" offers (step 5).
    pub games: &'a [crate::model::GameLine],
    /// The add-ons' names by their device ("MSFS").
    pub addons: &'a [(sidestick_core::input::DeviceId, String)],
    /// The profile's add-ons that take commands (P22): a row can send one of their one-shots (held commands, call 4).
    pub commands: &'a [crate::model::AddonCommands],
    /// The axes moved by steps a row can set, and their devices.
    pub view: &'a crate::model::DeviceView,
}

/// The whole body: the title, the rows, "Add row ›", the two notes. `others`: the stack's other actions (a long press
/// there takes the hold).
pub fn whole(
    ui: &mut egui::Ui,
    w: &Words,
    v: &CycleView,
    others: &[Action],
    action: &mut Action,
    st: &mut CycleEditState,
) {
    let hold = Hold::of(
        others.iter().chain(std::iter::once(&*action)),
        &crate::default_times::now(),
    );
    let ActionKind::Cycle { rows } = &mut action.kind else {
        return;
    };
    if st.last.as_ref().is_some_and(|l| l != rows) {
        st.close();
    }
    ui.label(RichText::new(w.get("cycle_editor.title", &[("input", &v.input)])).strong());
    // "Follows ⌄" (step 5; DESIGN.md "Its editor, synced to the game"): the input picked once for the cycle, its values
    // dealt to the rows in order. Shown only with an add-on giving inputs with values, or one already followed.
    let all = sync::followables(v.games);
    let follows = sync::following(rows, &all, v.games).cloned();
    if sync::shown(&all, follows.as_ref()) {
        ui.add_space(8.0);
        if let Some(to) = follows_line(ui, w, v, &all, follows.as_ref(), st.open.is_none()) {
            sync::deal(rows, to.as_ref());
            st.close();
        }
    }
    let follows = sync::following(rows, &all, v.games).cloned();
    let values = sync::row_values(rows, follows.as_ref(), v.games);
    ui.add_space(8.0);
    let n = rows.len();
    // A row's card open over it: the list waits, grayed (the row's editor is its own card).
    let busy = st.open.is_some();
    let open = Cell::new(st.open);
    let list = RefCell::new(&mut *rows);
    let edit = steps_list::rows(
        ui,
        w,
        egui::Id::unique("cycle-rows"),
        n,
        // Any row goes, the last too: Done waits for two.
        ("cycle_editor.empty", "cycle_editor.keep"),
        !busy,
        // Numbered, row 1 (the one armed at load) in the hints' blue (the sketch); synced, the game says which is armed.
        |i| {
            RichText::new((i + 1).to_string())
                .color(if i == 0 && values.is_none() {
                    HINT
                } else {
                    DARK.faint
                })
                .monospace()
        },
        |_| true,
        |ui, i| {
            let list = list.borrow();
            let target = list[i].click().map(|(target, _)| target);
            let (sign, words) = match (list[i].set_axis(), target) {
                (Some(set), _) => ("⇅", said(v, set).row(w)),
                (None, Some(target)) => (icon(target), target_words(w, v.commands, target)),
                (None, None) => return,
            };
            ui.label(RichText::new(sign).color(DARK.faint));
            let chip = egui::Button::new(RichText::new(words)).frame_when_inactive(false);
            if ui
                .add_enabled(!busy, chip)
                .hint(w.get("cycle_editor.chip_hint", &[]))
                .clicked()
            {
                open.set(Some(i));
            }
            // No axis, or deleted since: that row does nothing (EDGE_CASES T21).
            if list[i].set_axis().is_some_and(|s| s.axis.is_none()) {
                let orange = crate::theme::level(Level::Orange);
                ui.label(RichText::new("⚠").color(orange))
                    .hint(w.get("set_axis.nothing", &[]));
            }
            if let Some(Target::Game(c, act)) = target {
                crate::value_ui::step_words(ui, w, v.commands, c, *act);
            }
            // The value it leaves the game in: "→ Up"; orange past the last value or for a word gone.
            if let Some(value) = values.as_ref().and_then(|v| v.get(i)) {
                let (text, orange) = match value {
                    sync::RowValue::Value(word) => (word.clone(), false),
                    sync::RowValue::Gone(word) => {
                        (w.get("cycle_editor.value_gone", &[("word", word)]), true)
                    }
                    sync::RowValue::NoValue => (w.get("cycle_editor.value_none", &[]), true),
                };
                ui.label(RichText::new("→").color(DARK.faint));
                let color = if orange {
                    crate::theme::level(sidestick_core::level::Level::Orange)
                } else {
                    DARK.muted
                };
                ui.label(RichText::new(text).color(color));
            }
        },
        |_, _| {},
    );
    if st.open.is_none() && open.get().is_some() {
        st.before = rows.clone();
    }
    st.open = open.get();
    match edit {
        // The values stay with their places, the rows move: a dragged row takes its new
        // place's value, a delete moves those under it up and drops the last place's value. Unsynced, no value moves.
        Some(ListEdit::Move { from, to }) => {
            sync::move_row(rows, from, to);
            st.close();
        }
        Some(ListEdit::Delete(i)) if i < rows.len() => {
            sync::delete_row(rows, i);
            st.close();
        }
        Some(ListEdit::Open(i)) => {
            st.close();
            st.before = rows.clone();
            st.open = Some(i);
        }
        Some(ListEdit::Delete(_)) | None => {}
    }
    if st.open.is_none() {
        st.reset_card();
    }
    // A value with no row says so right under the last row, where its row would be; the
    // orange lines stay under "Add row ›".
    let shown_lines = sync::following(rows, &all, v.games)
        .map(|f| sync::lines(w, rows, f, &addon_name(v, f.device), v.games));
    if let Some((lines, _)) = &shown_lines {
        for line in lines.iter().filter(|l| l.level == Level::Yellow) {
            level(ui, line);
        }
    }
    // "Add row ›" under the list: the kinds then the add-ons, as a macro's; a new row goes at the end, then drags where it
    // belongs. A key or a mouse button opens its picker at once (it starts on one to change).
    // Synced (step 5): the new row takes the first of the input's values no row has yet, else "no value" (orange, Done
    // waits).
    ui.add_space(4.0);
    ui.add_enabled_ui(!busy, |ui| {
        ui.menu_button(w.get("cycle_editor.add_row", &[]), |ui| {
            let what = crate::catalogue_ui::For::CycleRow;
            // With an axis moved by steps in the profile only: no other can be set (DESIGN.md "Set an axis").
            let mut axis = false;
            let axes = |ui: &mut egui::Ui| {
                axis =
                    !v.view.stepped.is_empty() && ui.button(w.get("set_axis.row", &[])).clicked();
                if axis {
                    ui.close();
                }
            };
            let picked = target_ui::list(ui, w, &logic::KINDS, axes, v.commands, what);
            let mut row = match &picked {
                _ if axis => crate::set_axis_form::new_row(rows),
                None => return,
                Some(Picked::Kind(kind)) => logic::new_row(*kind, rows, v.used, v.vjoy),
                Some(Picked::Command(c)) => {
                    let addon = v.commands.iter().find(|a| a.signature == c.game);
                    let act = addon.map_or_else(Default::default, |a| logic::next_act(rows, a, c));
                    CycleRow::tap(Target::Game(c.clone(), act))
                }
            };
            row.sets = sync::next_value(rows, follows.as_ref());
            st.close();
            st.before = rows.clone();
            rows.push(row);
            // A vJoy button is a free one already: nothing to change.
            if !matches!(picked, Some(Picked::Kind(Kind::VJoy))) {
                st.open = Some(rows.len() - 1);
            }
        });
    });
    // The lines under the list, the worst first (the sketch; their words in `cycle_sync::lines`).
    let follows = sync::following(rows, &all, v.games).cloned();
    st.done_reason = None;
    if let Some(f) = &follows {
        let (lines, done) = sync::lines(w, rows, f, &addon_name(v, f.device), v.games);
        for line in lines.iter().filter(|l| l.level != Level::Yellow) {
            level(ui, line);
        }
        st.done_reason = done;
    }
    if sync::too_few(rows) {
        st.done_reason = Some(w.get("cycle_editor.keep", &[]));
    }
    // A half-tagged cycle the file can't hold never leaves the editor (DESIGN.md: Done grayed, Esc does nothing).
    if st.done_reason.is_none() && sync::waits(rows) {
        st.done_reason = Some(w.get("cycle_editor.value_none", &[]));
    }
    // The two notes (DESIGN.md "The cycle", its editor): when it steps, and what a hold does.
    ui.add_space(8.0);
    let release = if follows.is_some() {
        "cycle_editor.note_release_synced"
    } else {
        "cycle_editor.note_release"
    };
    note(ui, &w.get(release, &[]));
    let seconds = |t: std::time::Duration| crate::describe::number(w, t.as_secs_f64());
    note(
        ui,
        &match hold {
            Hold::Resets(t) => w.get("cycle_editor.note_reset", &[("seconds", &seconds(t))]),
            Hold::GivenWay(t) => w.get("cycle_editor.note_given", &[("seconds", &seconds(t))]),
        },
    );
    // The open row's own card, over this editor (the conditions editor's light editor floats the same way).
    if let Some(i) = st.open.filter(|&i| i < rows.len()) {
        let answer = row_card(ui.ctx(), w, v, i, &mut rows[i], st);
        if answer == target_ui::Answer::Cancel {
            *rows = std::mem::take(&mut st.before);
        }
        if answer != target_ui::Answer::Open {
            st.close();
        }
    }
    st.last = Some(rows.clone());
}

fn note(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).color(DARK.muted).small());
}

/// An axis a row sets, in words.
fn said(v: &CycleView, set: &sidestick_core::set_axis::SetAxis) -> crate::set_axis_form::Said {
    crate::set_axis_form::Said::of(set, |axis| {
        let i = sidestick_core::stepped::stepped_of(axis)?;
        Some(v.view.stepped.get(i)?.spec.name.clone())
    })
}

/// A row's kind, as the macro editor's icons.
fn icon(target: &Target) -> &'static str {
    match target {
        Target::Key(_) => "⌨",
        Target::Mouse(_) => "🖱",
        Target::VJoy(_) | Target::Device(_) => "▣",
        Target::Game(..) => "➚",
    }
}

/// A row's chip: "vJoy 1 · 21", "G", "Left click".
fn target_words(w: &Words, addons: &[crate::model::AddonCommands], target: &Target) -> String {
    match target {
        Target::VJoy(b) => w.get(
            "cycle_editor.vjoy",
            &[
                ("device", &b.device.0.to_string()),
                ("n", &b.button.to_string()),
            ],
        ),
        Target::Key(k) => k.to_string(),
        Target::Mouse(m) => crate::describe::cycle_rows(w, &[logic::RowWord::Mouse(*m)]),
        Target::Device(_) => String::new(),
        Target::Game(c, _) => crate::value_ui::command_words(addons, c),
    }
}

/// A row's own card, centered over the cycle editor: "Row 3 · Key", then its vJoy device and button, its key (the key
/// editor's keyboard) or its mouse button, Done and Cancel at the bottom right.
fn row_card(
    ctx: &egui::Context,
    w: &Words,
    v: &CycleView,
    i: usize,
    row: &mut CycleRow,
    st: &mut CycleEditState,
) -> target_ui::Answer {
    let n = (i + 1).to_string();
    if let Some(set) = row.set_axis_mut() {
        if st.axis_row != Some(i) {
            st.axis = crate::set_axis_form::SetAxisState::open(set);
            st.axis_row = Some(i);
        }
        let kind = w.get("set_axis.row", &[]);
        let title = w.get("cycle_editor.row_title", &[("n", &n), ("kind", &kind)]);
        let (id, width) = ("cycle-axis-card", target_ui::WIDTH);
        return target_ui::framed(ctx, id, w, title, width, |ui| {
            crate::set_axis_ui::settings(ui, w, v.view, set, &mut st.axis);
        });
    }
    let Some((target, _)) = row.click() else {
        return target_ui::Answer::Done;
    };
    let mut target = target.clone();
    let kind = target_ui::title(w, v.commands, &target);
    let title = w.get("cycle_editor.row_title", &[("n", &n), ("kind", &kind)]);
    let around = target_ui::Around {
        addons: v.commands,
        devices: &[],
        off: v.off,
        what: crate::catalogue_ui::For::CycleRow,
    };
    let id = "cycle-row-card";
    let answer = target_ui::card(ctx, id, w, title, &around, &mut target, &mut st.card);
    // Its own hold kept (a hand-written one), its target changed.
    if row.click().map(|(t, _)| t) != Some(&target) {
        let hold = row.click().and_then(|(_, hold)| hold);
        // Its value kept too (step 5: a row's value stays with its place).
        *row = CycleRow {
            plays: Plays::Steps(Macro::new(vec![Step::Tap { target, hold }])),
            sets: row.sets,
        };
    }
    answer
}

/// An add-on by its name on this PC's view ("MSFS"), its device otherwise.
fn addon_name(v: &CycleView, device: sidestick_core::input::DeviceId) -> String {
    (v.addons.iter())
        .find(|(d, _)| *d == device)
        .map_or_else(|| device.to_string(), |(_, n)| n.clone())
}

/// A line under the list at its level: ⚠ in orange, ➜ in yellow (the style guide's levels).
fn level(ui: &mut egui::Ui, line: &sync::Line) {
    let color = crate::theme::level(line.level);
    let sign = if line.level == Level::Yellow {
        "➜"
    } else {
        "⚠"
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(sign).color(color));
        // One sentence, its start in its level's color ("Down has no row:"), the rest quiet.
        if let Some(title) = &line.title {
            ui.label(RichText::new(title).color(color).small());
        }
        ui.label(RichText::new(&line.text).color(DARK.muted).small());
    });
}

/// "Follows ▾" (the style guide's value with a picker): "Nothing" (counting the presses), then each add-on › its inputs with
/// values, its own first, the user's names under their heading, each with its values faint ("Up, Down", "5 values").
/// Some(choice) when one is picked. The input followed, its add-on not on this PC: its name orange.
fn follows_line(
    ui: &mut egui::Ui,
    w: &Words,
    v: &CycleView,
    all: &[sync::Followable],
    follows: Option<&sync::Followable>,
    enabled: bool,
) -> Option<Option<sync::Followable>> {
    let mut picked = None;
    // One row as tall as the picker, each item centered in it (measured on a
    // screenshot): in a plain horizontal row an item is centered on the row's height as it is when it's drawn, and in
    // a row shorter than the picker (its text and its padding above and below) the picker can't be centered: it hung
    // 3 px lower than "Follows".
    let pad = ui.spacing().button_padding.y;
    let tall = ui.text_style_height(&egui::TextStyle::Button) + 2.0 * pad;
    let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y.max(tall));
    ui.allocate_ui_with_layout(
        row,
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.label(RichText::new(w.get("cycle_editor.follows", &[])).color(DARK.faint))
                .hint(w.get("cycle_editor.follows_hint", &[]));
            let shown = match follows {
                Some(f) => w.get(
                    "cycle_editor.follows_picked",
                    &[("addon", &addon_name(v, f.device)), ("input", &f.label)],
                ),
                None => w.get("cycle_editor.follows_nothing", &[]),
            };
            // The style guide's value with a picker ("▾"), its menu a popup (as the output line's).
            {
                if !enabled {
                    ui.disable();
                }
                let r = crate::theme::picker(ui, RichText::new(shown));
                if follows.is_some_and(|f| !f.here) {
                    ui.label(RichText::new("⚠").color(crate::theme::level(Level::Orange)));
                }
                egui::Popup::menu(&r).show(|ui| {
                    let nothing = egui::Button::new(w.get("cycle_editor.follows_nothing", &[]))
                        .right_text(
                            RichText::new(w.get("cycle_editor.follows_nothing_hint", &[]))
                                .color(DARK.faint),
                        );
                    if ui.add(nothing).clicked() {
                        picked = Some(None);
                        ui.close();
                    }
                    let mut devices: Vec<sidestick_core::input::DeviceId> = Vec::new();
                    for f in all.iter().filter(|f| f.here && !f.values.is_empty()) {
                        if !devices.contains(&f.device) {
                            devices.push(f.device);
                        }
                    }
                    for d in devices {
                        ui.menu_button(addon_name(v, d), |ui| {
                            let offered = |yours: bool| {
                                (all.iter()).filter(move |f| {
                                    f.device == d && f.yours == yours && !f.values.is_empty()
                                })
                            };
                            for f in offered(false) {
                                if entry(ui, w, f) {
                                    picked = Some(Some(f.clone()));
                                    ui.close();
                                }
                            }
                            if offered(true).next().is_some() {
                                ui.separator();
                                ui.label(
                                    RichText::new(w.get("cycle_editor.follows_yours", &[]))
                                        .color(DARK.faint)
                                        .small(),
                                );
                                for f in offered(true) {
                                    if entry(ui, w, f) {
                                        picked = Some(Some(f.clone()));
                                        ui.close();
                                    }
                                }
                            }
                        });
                    }
                });
            }
        },
    );
    picked
}

/// One input in the menu: its name, its values faint on the right (three at most by name, else counted).
fn entry(ui: &mut egui::Ui, w: &Words, f: &sync::Followable) -> bool {
    let values = if f.values.len() <= 3 {
        let words: Vec<&str> = f.values.iter().map(|(w, _)| w.as_str()).collect();
        w.list(&words)
    } else {
        w.count("cycle_editor.follows_values", f.values.len(), &[])
    };
    let button = egui::Button::new(&f.label).right_text(RichText::new(values).color(DARK.faint));
    ui.add(button).clicked()
}
