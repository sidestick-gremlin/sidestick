//! The controls catalogue drawn (`docs/gui/controls-catalogue.html`): its menus in "+ Add" and the editors, the book on an
//! add-on's card, and its window, floating over home, the device view or an editor. What it shows and asks is
//! [`crate::catalogue`]'s.

use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Key, Layout, Margin, Modifiers, RichText, Stroke,
    Vec2,
};
use sidestick_core::game::addon::Mark;
use sidestick_core::game::command::{GameAxis, GameCommand};
use sidestick_core::game::controls::{Control, ControlKind};
use sidestick_core::game::own::{UsedFor, UserValue};
use sidestick_core::game::value::Amount;
use sidestick_core::input::DeviceId;
use sidestick_core::level::Level;

use crate::catalogue::{
    self as cat, CatalogueView, Edit, Fits, MoveTo, Named, PickRow, PickState, Picked, Row, Window,
};
use crate::i18n::Words;
use crate::model::{AddonCommands, Command, GameNow};
use crate::own_form::{Field, OwnForm, Trying};
use crate::theme::{self, DARK, Hint, OUTLINE, RADIUS};

/// One list's width, and the least it gets when both share the narrowest window (720 wide).
const LIST: f32 = 430.0;
const LIST_MIN: f32 = 330.0;
/// Between the two lists.
const GAP: f32 = 16.0;
/// The menus' categories scroll past this, "Manage catalogue…" staying in sight (the window's pass, point 13).
const MENU_HEIGHT: f32 = 330.0;

/// What a menu or an editor asks: this add-on's window, on one of its controls (`rename`: its name's field open).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub device: DeviceId,
    pub control: Option<String>,
    pub rename: bool,
    /// Asked from a button's or an axis's menu.
    pub used_for: Option<UsedFor>,
}

/// The note's one type and one id: egui keys its memory by both.
fn note_id() -> egui::Id {
    egui::Id::unique("sidestick-catalogue-ask")
}

/// Asks for the window, from wherever a menu is; the window's frame takes it ([`take`]).
pub fn ask(ctx: &egui::Context, note: Ask) {
    ctx.data_mut(|d| d.insert_temp(note_id(), Some(note)));
}

pub fn take(ctx: &egui::Context) -> Option<Ask> {
    ctx.data_mut(|d| d.remove_temp::<Option<Ask>>(note_id()))
        .flatten()
}

/// An add-on's controls in a menu: each category opening its own, then "Manage catalogue…". `each` draws one and says
/// whether it's picked.
fn menu<T: Copy>(
    ui: &mut egui::Ui,
    w: &Words,
    addon: &AddonCommands,
    used_for: UsedFor,
    groups: Vec<(Option<&str>, Vec<T>)>,
    mut each: impl FnMut(&mut egui::Ui, T) -> bool,
) -> Option<T> {
    let mut picked = None;
    egui::ScrollArea::vertical()
        .max_height(MENU_HEIGHT)
        .show(ui, |ui| {
            for (category, list) in groups {
                ui.menu_button(cat::category_words(w, category), |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(MENU_HEIGHT)
                        .show(ui, |ui| {
                            for c in list {
                                if each(ui, c) {
                                    picked = Some(c);
                                }
                            }
                        });
                });
            }
        });
    if addon.manages {
        ui.separator();
        if ui.button(w.get("catalogue.manage", &[])).clicked() {
            ask(
                ui.ctx(),
                Ask {
                    device: addon.device,
                    control: None,
                    rename: false,
                    used_for: Some(used_for),
                },
            );
            ui.close();
        }
    }
    picked
}

/// What a menu's command is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum For {
    Button,
    /// No value a button can only hold.
    MacroStep,
    /// Neither, nor a held command (held commands, call 4).
    CycleRow,
}

/// A button's: the command picked.
pub fn command_menu(
    ui: &mut egui::Ui,
    w: &Words,
    addon: &AddonCommands,
    now: Option<&GameCommand>,
    what: For,
) -> Option<GameCommand> {
    let mut groups = addon.groups();
    for (_, list) in &mut groups {
        list.retain(|c| match what {
            For::Button => true,
            For::MacroStep => addon.fits_a_step(c),
            For::CycleRow => !c.held && addon.fits_a_step(c),
        });
    }
    groups.retain(|(_, list)| !list.is_empty());
    menu(ui, w, addon, UsedFor::Button, groups, |ui, c| {
        let on = now.is_some_and(|n| n.game == addon.signature && addon.is(c, n));
        ui.add(egui::Button::selectable(on, &c.label)).clicked()
    })
    .map(|c| c.command.clone())
}

/// An axis's: one the profile already drives dimmed with its reason, still free to pick (K10: two writers fight).
pub fn axis_menu(
    ui: &mut egui::Ui,
    w: &Words,
    addon: &AddonCommands,
    driven: &[GameAxis],
) -> Option<GameAxis> {
    let groups = addon.axis_groups();
    menu(ui, w, addon, UsedFor::Axis, groups, |ui, a| {
        let used = (driven.iter()).any(|g| g.game == addon.signature && g.name == a.key);
        let text = RichText::new(&a.label);
        match used {
            true => ui
                .button(text.color(DARK.faint.gamma_multiply(0.7)))
                .hint(w.get("device.add_game_axis_driven", &[])),
            false => ui.button(text),
        }
        .clicked()
    })
    .and_then(|a| addon.axis_target(a))
}

/// An editor's command, picked again from its add-on's menu: the action editor's, a macro step's, a cycle row's. None: not on
/// this PC, its name alone.
pub fn command_picker(
    ui: &mut egui::Ui,
    w: &Words,
    addon: Option<&AddonCommands>,
    command: &mut GameCommand,
    what: For,
) {
    let shown = addon.map_or(command.name.as_str(), |a| a.label(command));
    let r = theme::picker(ui, RichText::new(shown));
    let Some(addon) = addon else {
        return;
    };
    let picked = egui::Popup::menu(&r).show(|ui| command_menu(ui, w, addon, Some(&*command), what));
    if let Some(c) = picked.and_then(|r| r.inner) {
        *command = c;
        ui.close();
    }
}

/// Beside an action editor's command: "Rename" on one typed by hand, "Add to my catalogue" on one this PC lacks (a shared
/// profile's, or removed here: it works all the same).
pub fn command_extras(
    ui: &mut egui::Ui,
    w: &Words,
    addon: &AddonCommands,
    command: &GameCommand,
    out: &mut Vec<Command>,
) {
    let Some(entry) = addon.entry(command) else {
        return;
    };
    if addon.has(command) {
        if entry.by_hand
            && ui
                .button(w.get("device.editor.rename", &[]))
                .hint(w.get("device.editor.rename_hint", &[]))
                .clicked()
        {
            ask(
                ui.ctx(),
                Ask {
                    device: addon.device,
                    control: Some(entry.command.name.clone()),
                    rename: true,
                    used_for: None,
                },
            );
        }
    } else if addon.manages
        && !entry.hidden
        // One a button can do nothing with (the ailerons): an axis's, here by hand.
        && addon.value_of(command).is_none_or(|v| !v.does.is_empty())
        && ui
            .button(w.get("catalogue.add_mine", &[]))
            .hint(w.get("catalogue.add_mine_hint", &[]))
            .clicked()
    {
        out.push(Command::Catalogue {
            device: addon.device,
            ask: 0,
            edit: Edit::AddCopy {
                command: entry.command.clone(),
                mark: entry.mark,
            },
        });
    }
}

/// What the window needs besides its catalogue.
pub struct Around<'a> {
    pub answers: &'a [cat::Answer],
    /// What the add-on says now, while On.
    pub now: Option<&'a GameNow>,
    /// Its game answers: a name is asked of it only then (not connected: nothing said).
    pub connected: bool,
    /// Whether "Try it" can send.
    pub trying: Trying,
    /// The user's own values it had no room for since Switch on: sent nowhere, said under "Send".
    pub no_room: &'a [String],
}

/// What became of the window this frame.
#[derive(Debug, Default, PartialEq)]
pub struct Shown {
    pub closed: bool,
    /// A control renamed, the old name and the new: an editor open under the window follows.
    pub renamed: Vec<(String, String)>,
}

/// The window, a frame of it.
pub fn show(
    ctx: &egui::Context,
    w: &Words,
    view: &CatalogueView,
    win: &mut Window,
    around: &Around,
    asks: &mut u32,
    out: &mut Vec<Command>,
) -> Shown {
    let renamed = win.heard(view, around.answers);
    win.follow(view);
    win.game_says(around.now.and_then(|n| n.trial.as_ref()));
    let mut edits: Vec<Edit> = Vec::new();
    let mut to_try = None;
    let screen = ctx.content_rect();
    let room = screen.width() - 32.0 - 2.0 * 16.0;
    let both = 2.0 * LIST + GAP;
    let list = match win.picking {
        true => ((both.min(room) - GAP) / 2.0).max(LIST_MIN),
        false => LIST.min(room),
    };
    let width = match win.picking {
        true => 2.0 * list + GAP,
        false => list,
    };
    // One height whatever the lists hold: the window never jumps under the mouse.
    let height = (screen.height() - 250.0).clamp(150.0, 460.0);
    let unknown = around.now.map(|n| &n.unknown);
    let open = crate::dialog::show(
        ctx,
        "catalogue",
        DARK.muted,
        width + 32.0,
        crate::dialog::Kind::Overlay,
        |ui| {
            let mut close = false;
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.horizontal(|ui| {
                crate::dialog::title(ui, w.get("catalogue.title", &[("game", &view.game)]));
                ui.label(
                    RichText::new(w.count("catalogue.count", view.controls.len(), &[]))
                        .color(DARK.faint),
                );
            });
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                column(ui, "mine", list, |ui| {
                    if let Some(form) = &mut win.own {
                        form.told_room(around.no_room);
                    }
                    to_try = mine(
                        ui,
                        w,
                        view,
                        win,
                        (list, height),
                        (unknown, around.trying),
                        &mut edits,
                    );
                });
                if win.picking {
                    column(ui, "theirs", list, |ui| {
                        theirs(ui, w, view, win, (list, height), &mut edits);
                    });
                }
            });
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    close = ui.button(w.get("catalogue.close", &[])).clicked();
                    if let Some(why) = &win.refused {
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            let said = cat::refusal_words(w, &view.game, why);
                            let said = RichText::new(said).color(theme::level(Level::Orange));
                            ui.add(egui::Label::new(said).wrap());
                        });
                    }
                });
            });
            !close
        },
    );
    if let Some(yes) = question(ctx, w, win) {
        edits.extend(win.answer(yes));
    }
    // Its own Ctrl+Z, back to its opening; a field being typed in keeps its own.
    if win.question.is_none() && !ctx.egui_wants_keyboard_input() {
        let (undo, redo) = ctx.input_mut(|i| {
            let redo = i.consume_key(Modifiers::COMMAND, Key::Y)
                || i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
            (i.consume_key(Modifiers::COMMAND, Key::Z), redo)
        });
        edits.extend(undo.then_some(Edit::Undo));
        edits.extend(redo.then_some(Edit::Redo));
    }
    if !open {
        win.close();
    }
    let mut send = |edit| {
        *asks += 1;
        out.push(Command::Catalogue {
            device: view.device,
            ask: *asks,
            edit,
        });
        *asks
    };
    for edit in edits {
        let ask = send(edit.clone());
        win.sent(ask, &edit);
    }
    let closed = win.closes();
    if closed {
        send(Edit::Close);
    }
    if let Some((name, to)) = to_try {
        out.push(Command::OwnTry {
            device: view.device,
            name,
            to,
        });
    }
    // A name typed by hand asked of its game, one at a time; none once closed.
    if let Some(def) = win.asks_game(view, around.connected, !closed) {
        out.push(Command::TypedTry {
            device: view.device,
            def,
        });
    }
    Shown { closed, renamed }
}

/// One of the two lists' columns, its width fixed.
fn column(ui: &mut egui::Ui, salt: &str, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.push_id(salt, |ui| {
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            add(ui);
        });
    });
}

/// The user's list: its tools, its search, its categories. What "Try it" sends, once per click.
fn mine(
    ui: &mut egui::Ui,
    w: &Words,
    view: &CatalogueView,
    win: &mut Window,
    (width, height): (f32, f32),
    (unknown, trying): (Option<&std::collections::BTreeSet<String>>, Trying),
    edits: &mut Vec<Edit>,
) -> Option<(String, Amount)> {
    ui.horizontal(|ui| match win.multi {
        true => {
            let n = win.selected.len();
            let mut typed = false;
            let picked = edits.len();
            ui.label(RichText::new(w.count("catalogue.selected", n, &[])).color(DARK.muted));
            ui.add_enabled_ui(n > 0, |ui| {
                let ids = || win.selected.iter().cloned().collect::<Vec<_>>();
                let mut new = false;
                ui.menu_button(format!("{} ▾", w.get("catalogue.move_to", &[])), |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(MENU_HEIGHT)
                        .show(ui, |ui| {
                            for c in &view.categories {
                                let name = cat::category_words(w, c.label.as_deref());
                                if ui.button(name).clicked() {
                                    typed = true;
                                    let to = MoveTo::There(c.key.clone());
                                    edits.push(Edit::Move { ids: ids(), to });
                                }
                            }
                        });
                    ui.separator();
                    new = ui
                        .button(w.get("catalogue.new_category_for", &[]))
                        .clicked();
                });
                if ui.button(w.get("catalogue.remove", &[])).clicked() {
                    typed = true;
                    edits.push(Window::remove(ids()));
                }
                // A name being typed goes first.
                if typed || new {
                    let name = win.named(view);
                    edits.splice(picked..picked, name);
                }
                if new {
                    win.name(Named::NewForPicked, "");
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(w.get("catalogue.done", &[])).clicked() {
                    edits.extend(win.named(view));
                    win.select_multiple(false);
                }
            });
        }
        false => {
            // A name being typed is taken first: these clicks would drop it.
            if ui.button(w.get("catalogue.select", &[])).clicked() {
                edits.extend(win.named(view));
                win.select_multiple(true);
            }
            if ui.button(w.get("catalogue.new_category", &[])).clicked() {
                edits.extend(win.named(view));
                win.search.clear();
                win.name(Named::NewCategory, "");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // On the right, beside the list it opens.
                let add = egui::Button::new(w.get("catalogue.add", &[])).selected(win.picking);
                if ui.add(add).clicked() {
                    win.picking = !win.picking;
                }
            });
        }
    });
    search(ui, w, &mut win.search, "catalogue.search", width);
    let mut clicked = Clicks::default();
    egui::ScrollArea::vertical()
        .id_salt("mine-list")
        .auto_shrink([false, false])
        .min_scrolled_height(height)
        .max_height(height)
        .show(ui, |ui| {
            // The bar's lane, never over the rows.
            let width = width - 14.0;
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 2.0;
            if matches!(
                win.naming.as_ref().map(|n| &n.what),
                Some(Named::NewCategory | Named::NewForPicked)
            ) {
                naming(ui, w, win, width * 0.7, &mut clicked);
            }
            let rows = win.rows(view);
            if rows.is_empty() {
                ui.label(RichText::new(w.get("catalogue.nothing", &[])).color(DARK.faint));
            }
            for row in rows {
                match row {
                    Row::Category { .. } => category(ui, w, win, row, width, &mut clicked),
                    Row::Empty(_) => {
                        ui.horizontal(|ui| {
                            ui.add_space(26.0);
                            let text = w.get("catalogue.empty", &[]);
                            ui.label(RichText::new(text).color(DARK.faint).italics());
                        });
                    }
                    Row::Control(c) => {
                        let gone = win.is_unknown(&c.id, unknown);
                        let marks = (gone, Fits::of(&view.file, c));
                        control(ui, w, view, win, c, marks, width, &mut clicked);
                        if win.open.as_deref() == Some(c.id.as_str()) && !win.multi {
                            settings(ui, w, view, win, c, (gone, trying), width, &mut clicked);
                        }
                    }
                }
            }
        });
    let name = (clicked.named).and_then(|taken| win.leaves(view, taken));
    let first = name.clone();
    edits.extend(name);
    edits.extend(clicked.own.into_iter().map(Edit::Own));
    match clicked.on {
        Some(Click::Fold(key)) => win.fold(&key),
        Some(Click::PickCategory(key)) => win.pick_category(view, &key),
        Some(Click::Control(id)) => win.click(&id),
        Some(Click::Name(what, text)) => win.name(what, &text),
        Some(Click::Ask(edit)) => edits.push(Window::after(first.as_ref(), edit)),
        None => {}
    }
    clicked.to_try
}

/// What happened in the user's list, done once it's drawn: a click elsewhere takes the name typed, and is a click too (both
/// in one frame).
#[derive(Default)]
struct Clicks {
    /// The field typed in: taken, or given up (Escape: false).
    named: Option<bool>,
    /// The settings of a value of the user's own, a field left or a choice made: before the click that left it.
    own: Vec<UserValue>,
    /// "Send", in "Try it".
    to_try: Option<(String, Amount)>,
    on: Option<Click>,
}

enum Click {
    Fold(String),
    PickCategory(String),
    Control(String),
    Name(Named, String),
    Ask(Edit),
}

/// A search field over a list.
fn search(ui: &mut egui::Ui, w: &Words, text: &mut String, hint: &str, width: f32) {
    let hint = RichText::new(w.get(hint, &[])).color(DARK.faint);
    let r = ui.add(
        egui::TextEdit::singleline(text)
            .desired_width(width)
            .hint_text(hint),
    );
    theme::put_back_on_escape(ui, &r, text);
}

/// The field typed in place of a name: Enter or a click elsewhere takes it, Escape gives it up.
fn naming(ui: &mut egui::Ui, w: &Words, win: &mut Window, width: f32, clicked: &mut Clicks) {
    let Some(n) = &mut win.naming else {
        return;
    };
    let hint = match n.what {
        Named::Control(_) => "catalogue.control_name",
        _ => "catalogue.category_name",
    };
    let hint = RichText::new(w.get(hint, &[])).color(DARK.faint);
    let mut field = egui::TextEdit::singleline(&mut n.text)
        .desired_width(width)
        .hint_text(hint)
        .show(ui);
    if std::mem::take(&mut n.first) {
        field.response.request_focus();
        let end = egui::text::CCursor::new(n.text.chars().count());
        let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), end);
        field.state.cursor.set_char_range(Some(all));
        field.state.store(ui.ctx(), field.response.id);
        field.response.scroll_to_me(None);
        return;
    }
    if theme::escaped(ui, &field.response) {
        clicked.named = Some(false);
    } else if field.response.lost_focus() {
        clicked.named = Some(true);
    }
}

/// A box of "Select multiple".
fn tick(ui: &mut egui::Ui, picked: Picked) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect(
        rect,
        CornerRadius::same(3),
        if picked == Picked::None {
            DARK.panel
        } else {
            theme::SELECTED
        },
        Stroke::new(OUTLINE * 0.5, DARK.muted),
        egui::StrokeKind::Inside,
    );
    let at = |x: f32, y: f32| rect.lerp_inside(Vec2::new(x, y));
    let stroke = Stroke::new(1.6, DARK.text);
    match picked {
        Picked::All => {
            p.line_segment([at(0.22, 0.52), at(0.42, 0.74)], stroke);
            p.line_segment([at(0.42, 0.74), at(0.80, 0.28)], stroke);
        }
        Picked::Some => {
            p.line_segment([at(0.25, 0.5), at(0.75, 0.5)], stroke);
        }
        Picked::None => {}
    }
}

/// What a control is for: a round button, or a curve for an axis (both in one list).
/// A row's icons, a button's then an axis's, each in its own column: a value has both.
fn icons(ui: &mut egui::Ui, w: &Words, fits: Fits, color: Color32) {
    for (axis, on) in [(false, fits.button), (true, fits.axis)] {
        match on {
            true => kind(ui, w, axis, color),
            false => {
                ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
            }
        }
    }
}

fn kind(ui: &mut egui::Ui, w: &Words, axis: bool, color: Color32) {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
    let p = ui.painter();
    let stroke = Stroke::new(1.3, color);
    if axis {
        let at = |x: f32, y: f32| rect.lerp_inside(Vec2::new(x, y));
        let curve = [at(0.05, 0.9), at(0.6, 0.9), at(0.4, 0.1), at(0.95, 0.1)];
        p.add(egui::epaint::CubicBezierShape::from_points_stroke(
            curve,
            false,
            Color32::TRANSPARENT,
            stroke,
        ));
    } else {
        p.circle_stroke(rect.center(), 5.5, stroke);
        p.circle_filled(rect.center(), 2.6, color);
    }
    r.on_hover_text(w.get(
        if axis {
            "catalogue.for_axis"
        } else {
            "catalogue.for_button"
        },
        &[],
    ));
}

fn category(
    ui: &mut egui::Ui,
    w: &Words,
    win: &mut Window,
    row: Row,
    width: f32,
    clicked: &mut Clicks,
) {
    let Row::Category {
        key,
        label,
        count,
        shut,
        picked,
    } = row
    else {
        return;
    };
    let named = matches!(&win.naming, Some(n) if n.what == Named::Category(key.to_string()));
    if named {
        ui.horizontal(|ui| {
            ui.label(RichText::new("▾").color(DARK.muted));
            naming(ui, w, win, width * 0.6, clicked);
        });
        return;
    }
    let name = cat::category_words(w, label);
    let hovered = ui.rect_contains_pointer(egui::Rect::from_min_size(
        ui.cursor().min,
        Vec2::new(width, ui.spacing().interact_size.y),
    ));
    let multi = win.multi;
    let mut tool = None;
    let line = theme::list_row(ui, ("category", key), width, false, true, |ui| {
        if multi {
            tick(ui, picked);
        }
        let arrow = if shut { "▸" } else { "▾" };
        ui.label(RichText::new(arrow).color(DARK.muted));
        ui.label(RichText::new(&name).color(DARK.text).strong());
        ui.label(RichText::new(count.to_string()).color(DARK.faint));
        if hovered && !multi && cat::is_theirs(key) {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::bin(ui)
                    .hint(w.get("catalogue.bin_category", &[]))
                    .clicked()
                {
                    tool = Some(Click::Ask(Edit::BinCategory(key.to_string())));
                }
                if theme::icon(ui, theme::Icon::Pencil)
                    .hint(w.get("catalogue.rename_category", &[]))
                    .clicked()
                {
                    tool = Some(Click::Name(Named::Category(key.to_string()), name.clone()));
                }
            });
        }
    });
    if tool.is_some() {
        clicked.on = tool;
    } else if line.clicked() {
        clicked.on = Some(match multi {
            true => Click::PickCategory(key.to_string()),
            false => Click::Fold(key.to_string()),
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn control(
    ui: &mut egui::Ui,
    w: &Words,
    view: &CatalogueView,
    win: &mut Window,
    c: &Control,
    (gone, fits): (bool, Fits),
    width: f32,
    clicked: &mut Clicks,
) {
    let size = Vec2::new(width, ui.spacing().interact_size.y);
    let rect = egui::Rect::from_min_size(ui.cursor().min, size);
    if win.is_new(&c.id) {
        theme::added_stripes(ui.painter(), rect);
    }
    let selected = match win.multi {
        true => win.selected.contains(&c.id),
        false => win.open.as_deref() == Some(c.id.as_str()),
    };
    let line = theme::list_row(ui, ("control", &c.id), width, selected, true, |ui| {
        ui.add_space(18.0);
        if win.multi {
            tick(ui, if selected { Picked::All } else { Picked::None });
        }
        icons(ui, w, fits, DARK.muted);
        let note = cat::row_note(w, c, &view.file);
        name_and_note(ui, &c.name, gone, note);
    });
    // Until it's seen: the window's first frame only measures, a scroll asked there is lost.
    if win.show.as_deref() == Some(c.id.as_str()) {
        if ui.is_visible() && ui.clip_rect().contains_rect(line.rect) {
            win.show = None;
        } else {
            let at_once = egui::style::ScrollAnimation::none();
            ui.scroll_to_rect_animation(line.rect, Some(Align::Center), at_once);
            ui.ctx().request_repaint();
        }
    }
    if line.clicked() {
        clicked.on = Some(Click::Control(c.id.clone()));
    }
}

/// A row's name, cut when it's too long (whole on hover), and what it says at its right (orange: something left to do).
fn name_and_note(ui: &mut egui::Ui, name: &str, orange: bool, note: Option<(String, bool)>) {
    let color = match orange {
        true => theme::level(Level::Orange),
        false => DARK.text,
    };
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.add_space(4.0);
        if let Some((note, todo)) = note {
            let color = match todo {
                true => theme::level(Level::Orange),
                false => DARK.faint,
            };
            ui.label(RichText::new(note).color(color));
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.add(egui::Label::new(RichText::new(name).color(color)).truncate());
        });
    });
}

/// A control's settings, under it.
#[allow(clippy::too_many_arguments)]
fn settings(
    ui: &mut egui::Ui,
    w: &Words,
    view: &CatalogueView,
    win: &mut Window,
    c: &Control,
    (gone, trying): (bool, Trying),
    width: f32,
    clicked: &mut Clicks,
) {
    ui.horizontal(|ui| {
        ui.add_space(26.0);
        Frame::new()
            .fill(DARK.panel)
            .corner_radius(CornerRadius::same(RADIUS))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(width - 26.0 - 20.0 - 8.0);
                    ui.spacing_mut().item_spacing.y = 6.0;
                    if gone {
                        let said = w.get("typed_form.unknown", &[("game", &view.game)]);
                        ui.add(theme::Signed::new(Level::Orange, said));
                    }
                    match &c.kind {
                        // Ours are measured: what it takes, nothing to set (the second pass, point 11).
                        ControlKind::Value(key) => {
                            if let Some(v) = view.file.value_commands.iter().find(|v| v.key == *key)
                            {
                                let said = crate::value_form::takes(w, v);
                                ui.label(RichText::new(said).color(DARK.muted));
                            }
                        }
                        ControlKind::Own(_) => {
                            if let Some(form) = &mut win.own {
                                own_settings(ui, w, view, form, trying, clicked);
                            }
                        }
                        ControlKind::Axis(_) => {
                            let said = w.get("catalogue.axis_later", &[]);
                            ui.label(RichText::new(said).color(DARK.faint));
                        }
                        ControlKind::Button(_) if !c.picks_its_mark(&view.file) => {
                            let said = w.get("device.editor.held_command", &[]);
                            ui.label(RichText::new(said).color(DARK.muted));
                        }
                        &ControlKind::Button(mark) => {
                            let said = w.get("catalogue.acts", &[]);
                            ui.label(RichText::new(said).color(DARK.faint));
                            // A way its game doesn't take (picked before): shown, still picked.
                            let mut ways: Vec<Mark> = view.file.command_ways.clone();
                            if !ways.contains(&mark) {
                                ways.push(mark);
                            }
                            let words: Vec<String> =
                                ways.iter().map(|m| cat::mark_words(w, *m)).collect();
                            let at = ways.iter().position(|m| *m == mark).unwrap_or(0);
                            if let Some(i) = theme::segmented(ui, &words, at) {
                                clicked.on = Some(Click::Ask(Edit::Mark {
                                    id: c.id.clone(),
                                    mark: ways[i],
                                }));
                            }
                        }
                    }
                    if cat::can_rename(c) {
                        let what = Named::Control(c.id.clone());
                        if matches!(&win.naming, Some(n) if n.what == what) {
                            naming(ui, w, win, width * 0.7, clicked);
                        } else if ui
                            .button(w.get("device.editor.rename", &[]))
                            .hint(w.get("device.editor.rename_hint", &[]))
                            .clicked()
                        {
                            clicked.on = Some(Click::Name(what, c.id.clone()));
                        }
                    }
                });
            });
    });
}

/// The settings of a value of the user's own (the sketch `docs/gui/own-values.html`): what it's for, an axis's ends and where
/// it rests, then "Try it" apart, on the add-ons' stripes.
fn own_settings(
    ui: &mut egui::Ui,
    w: &Words,
    view: &CatalogueView,
    form: &mut OwnForm,
    trying: Trying,
    clicked: &mut Clicks,
) {
    let top = ui.cursor().top();
    ui.label(RichText::new(w.get("own.what_for", &[])).color(DARK.faint));
    let types = [UsedFor::Button, UsedFor::Axis];
    let words = [w.get("own.a_button", &[]), w.get("own.an_axis", &[])];
    let at = (types.iter()).position(|t| form.used_for() == Some(*t));
    if let Some(i) = theme::segmented(ui, &words, at.unwrap_or(usize::MAX)) {
        clicked.own.extend(form.pick(types[i]));
    }
    match form.used_for() {
        None => return,
        Some(UsedFor::Button) => {
            let said = RichText::new(w.get("own.nothing_to_set", &[])).color(DARK.faint);
            ui.add(egui::Label::new(said).wrap());
        }
        Some(UsedFor::Axis) => {
            ui.add_space(2.0);
            egui::Grid::new("own-ends")
                .num_columns(3)
                .spacing(Vec2::new(10.0, 6.0))
                .show(ui, |ui| {
                    for field in Field::ALL {
                        let (name, says) = match field {
                            Field::Low => ("own.lowest", "own.lowest_says"),
                            Field::High => ("own.highest", "own.highest_says"),
                            Field::Rest => ("own.at_rest", "own.at_rest_says"),
                        };
                        ui.label(RichText::new(w.get(name, &[])).color(DARK.muted));
                        let hint = match field {
                            Field::Rest => form.rest_hint(),
                            _ => String::new(),
                        };
                        let wrong = form.is_wrong(field);
                        if number(ui, form.text(field), &hint, wrong).lost_focus() {
                            clicked.own.extend(form.left());
                        }
                        let says = RichText::new(w.get(says, &[])).color(DARK.faint);
                        ui.add(egui::Label::new(says).wrap());
                        ui.end_row();
                    }
                });
            if let Some(why) = form.problem_words(w) {
                ui.add(theme::Signed::new(Level::Orange, why));
            }
        }
    }
    ui.add_space(4.0);
    // Its stripes are drawn once its size is known, under what's in it.
    let under = ui.painter().add(egui::Shape::Noop);
    let r = Frame::new()
        .inner_margin(Margin::symmetric(8, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let ready = trying == Trying::Ready;
                let mut send = false;
                ui.add_enabled_ui(ready, |ui| {
                    ui.label(w.get("own.try_it", &[]));
                    let wrong = form.try_problem(w).is_some();
                    number(ui, &mut form.to_try, "", wrong);
                    let button = egui::Button::new(w.get("own.send", &[]));
                    let can = form.sends().is_some() && form.no_room_words(w).is_none();
                    send = ui.add_enabled(can, button).clicked();
                });
                if let Some(to) = form.sends().filter(|_| send) {
                    clicked.to_try = Some((form.name().to_string(), to));
                }
                if ready {
                    let said = trying.words(w, &view.game, &view.file);
                    ui.label(RichText::new(said).color(DARK.faint));
                }
            });
            // Why it's grayed: a line of its own, the only one that isn't.
            if trying != Trying::Ready {
                let said = trying.words(w, &view.game, &view.file);
                ui.add(egui::Label::new(RichText::new(said).color(DARK.muted)).wrap());
            }
            if let Some(why) = form.try_problem(w).or_else(|| form.no_room_words(w)) {
                ui.add(theme::Signed::new(Level::Orange, why));
            }
        });
    theme::addon_stripes_at(ui.painter(), under, r.response.rect, f32::from(RADIUS));
    // The settings a pick just opened, in sight down to their end: at once, only when they aren't (the list never moves under
    // the mouse for nothing). Once they have settled: a new grid's first frame only measures.
    let end = r.response.rect.bottom() + 8.0;
    let over = end - ui.clip_rect().bottom();
    form.drawn(end - top, over <= 0.5);
    if form.show > 0 {
        form.show -= 1;
        ui.ctx().request_repaint();
        if form.show == 0 && over > 0.0 {
            let none = egui::style::ScrollAnimation::none();
            ui.scroll_with_delta_animation(Vec2::new(0.0, -over), none);
        }
    }
}

/// A short number field, its outline orange when what's in it doesn't do.
fn number(ui: &mut egui::Ui, text: &mut String, hint: &str, wrong: bool) -> egui::Response {
    // Its width said to egui too: a grid gives a field the least it can.
    let size = Vec2::new(84.0, ui.spacing().interact_size.y);
    let r = ui.add_sized(
        size,
        egui::TextEdit::singleline(text)
            .desired_width(size.x)
            .align(egui::Align2::RIGHT_CENTER)
            .hint_text(RichText::new(hint).color(DARK.faint)),
    );
    theme::put_back_on_escape(ui, &r, text);
    if wrong && !r.has_focus() {
        ui.painter().rect_stroke(
            r.rect,
            CornerRadius::same(RADIUS),
            Stroke::new(OUTLINE, theme::level(Level::Orange)),
            egui::StrokeKind::Outside,
        );
    }
    r
}

/// The add-on's list, beside the user's: a click adds.
fn theirs(
    ui: &mut egui::Ui,
    w: &Words,
    view: &CatalogueView,
    win: &mut Window,
    (width, height): (f32, f32),
    edits: &mut Vec<Edit>,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(w.get("catalogue.add_title", &[])).color(DARK.text));
        ui.label(RichText::new(w.get("catalogue.add_how", &[])).color(DARK.faint));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button(w.get("catalogue.close_list", &[])).clicked() {
                win.picking = false;
            }
        });
    });
    search(
        ui,
        w,
        &mut win.pick_search,
        "catalogue.search_theirs",
        width,
    );
    let rows = win.pick_rows(view);
    let row = ui.spacing().interact_size.y;
    ui.spacing_mut().item_spacing.y = 2.0;
    let page_name = |i: usize| (view.list.as_ref()).map_or("", |l| l.categories[i].name.as_str());
    egui::ScrollArea::vertical()
        .id_salt("their-list")
        .auto_shrink([false, false])
        .min_scrolled_height(height)
        .max_height(height)
        .show_rows(ui, row, rows.len(), |ui, range| {
            let width = width - 14.0;
            ui.set_width(width);
            for i in range {
                match &rows[i] {
                    PickRow::Page { page, open } => {
                        let line = theme::list_row(ui, ("page", page), width, false, true, |ui| {
                            let arrow = if *open { "▾" } else { "▸" };
                            ui.label(RichText::new(arrow).color(DARK.muted));
                            ui.label(RichText::new(page_name(*page)).color(DARK.text));
                        });
                        if line.clicked() {
                            win.page = (!open).then_some(*page);
                        }
                    }
                    PickRow::Name {
                        add,
                        name,
                        fits,
                        state,
                        page,
                    } => {
                        let page = page.map(|p| page_name(p).to_string());
                        let same = view.file.value_named(name).map_or("", |v| &v.event);
                        if pick(ui, w, name, *fits, *state, same, page, width) {
                            edits.push(Edit::Add {
                                name: add.clone(),
                                used_for: win.used_for,
                            });
                        }
                    }
                    PickRow::AsTyped { name, fits, state } => {
                        let said = w.get("catalogue.as_typed", &[("name", name)]);
                        let same = view.file.value_named(name).map_or("", |v| &v.event);
                        if pick(ui, w, &said, *fits, *state, same, None, width) {
                            edits.push(Edit::Add {
                                name: name.clone(),
                                used_for: win.used_for,
                            });
                        }
                    }
                    PickRow::Nothing => {
                        ui.label(RichText::new(w.get("catalogue.nothing", &[])).color(DARK.faint));
                    }
                }
            }
        });
}

/// A name of the add-on's list. True: clicked, to add. `same`: the control it's another name of ([`PickState::Same`]).
#[allow(clippy::too_many_arguments)]
fn pick(
    ui: &mut egui::Ui,
    w: &Words,
    name: &str,
    fits: Fits,
    state: PickState,
    same: &str,
    page: Option<String>,
    width: f32,
) -> bool {
    let faint = state != PickState::Addable;
    let line = theme::list_row(ui, ("pick", name), width, false, !faint, |ui| {
        ui.add_space(18.0);
        let color = if faint { DARK.faint } else { DARK.text };
        icons(ui, w, fits, if faint { DARK.faint } else { DARK.muted });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(4.0);
            if state == PickState::Here {
                ui.label(RichText::new("✔").color(DARK.muted));
            }
            if let Some(page) = page {
                ui.label(RichText::new(page).color(DARK.faint).small());
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(name).color(color)).truncate());
            });
        });
    });
    let line = match state {
        PickState::Addable => line,
        PickState::Here => line.on_hover_text(w.get("catalogue.here", &[])),
        PickState::Later => line.on_hover_text(w.get("catalogue.later", &[])),
        PickState::Same => line.on_hover_text(w.get("catalogue.same", &[("name", same)])),
    };
    state == PickState::Addable && line.clicked()
}

/// The remove question, once for all the picked ones: what's in use and by what (they keep working there).
fn question(ctx: &egui::Context, w: &Words, win: &Window) -> Option<bool> {
    let (ids, uses) = win.question.as_ref()?;
    let mut answer = None;
    let open = crate::dialog::show(
        ctx,
        "catalogue-remove",
        theme::level(Level::Orange),
        480.0,
        crate::dialog::Kind::Question,
        |ui| {
            crate::dialog::title(ui, w.count("catalogue.remove_question", ids.len(), &[]));
            ui.add_space(4.0);
            crate::dialog::text(ui, w.count("catalogue.in_use", uses.len(), &[]));
            egui::ScrollArea::vertical()
                .max_height(220.0)
                .show(ui, |ui| {
                    for u in uses {
                        let by: Vec<String> = u.uses.iter().map(|x| cat::use_words(w, x)).collect();
                        ui.label(RichText::new(&u.name).color(DARK.text));
                        ui.indent(&u.name, |ui| {
                            for line in by {
                                ui.add(
                                    egui::Label::new(RichText::new(line).color(DARK.muted)).wrap(),
                                );
                            }
                        });
                    }
                });
            ui.add_space(4.0);
            crate::dialog::text(ui, w.get("catalogue.keep_working", &[]));
            ui.add_space(8.0);
            let (yes, no) = crate::dialog::buttons(ui, w.get("catalogue.cancel", &[]), |ui| {
                ui.button(w.get("catalogue.remove", &[])).clicked()
            });
            if yes || no {
                answer = Some(yes);
            }
            answer.is_none()
        },
    );
    answer.or((!open).then_some(false))
}
