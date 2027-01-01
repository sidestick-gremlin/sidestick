//! What a macro's step or a cycle's row presses, drawn: the "Add" list and the card of one, the same for both editors.
//! The list says the kind, the card only its setting.

use eframe::egui::{self, CornerRadius, RichText, Stroke};
use sidestick_core::game::command::GameCommand;
use sidestick_core::input::Control;
use sidestick_core::keys::MouseButton;
use sidestick_core::macros::Target;
use sidestick_core::output::{VJOY_MAX_BUTTONS, VJoyButton, VJoyId};

use crate::catalogue_ui::{self, For};
use crate::i18n::Words;
use crate::model::{AddonCommands, DeviceTab};
use crate::target_form::Kind;
use crate::theme::{DARK, OUTLINE, RADIUS};

/// A card's width (a key's: its keyboard's).
pub const WIDTH: f32 = 360.0;

/// What's picked in an "Add" list.
pub enum Picked {
    Kind(Kind),
    Command(GameCommand),
}

/// An "Add" list's entries: the kinds, its editor's `own`, then each add-on that takes commands, under its name with its
/// catalogue, as "+ Add" on a button.
pub fn list(
    ui: &mut egui::Ui,
    w: &Words,
    kinds: &[Kind],
    own: impl FnOnce(&mut egui::Ui),
    addons: &[AddonCommands],
    what: For,
) -> Option<Picked> {
    let mut picked = None;
    for &kind in kinds {
        if ui.button(w.get(kind.word(), &[])).clicked() {
            picked = Some(Picked::Kind(kind));
            ui.close();
        }
    }
    own(ui);
    for addon in (addons.iter()).filter(|a| !a.commands.is_empty() || a.manages) {
        ui.menu_button(&addon.name, |ui| {
            if let Some(c) = catalogue_ui::command_menu(ui, w, addon, None, what) {
                picked = Some(Picked::Command(c));
            }
        });
    }
    picked
}

/// "Key", "MSFS": what the card is about.
pub fn title(w: &Words, addons: &[AddonCommands], target: &Target) -> String {
    match (Kind::of(target), target) {
        (Some(kind), _) => w.get(kind.word(), &[]),
        // Not on this PC: as the profile names it.
        (None, Target::Game(c, _)) => (addons.iter())
            .find(|a| a.signature == c.game)
            .map_or_else(|| c.game.clone(), |a| a.name.clone()),
        (None, _) => String::new(),
    }
}

/// What a card reads from its editor's view.
pub struct Around<'a> {
    pub addons: &'a [AddonCommands],
    /// The devices a button can be pressed on; empty for a cycle's row.
    pub devices: &'a [DeviceTab],
    /// Off: the real keys light a key's keyboard.
    pub off: bool,
    /// A macro's step or a cycle's row: which commands and mouse buttons it can send.
    pub what: For,
}

/// What a card remembers while it's open.
#[derive(Debug, Clone, Default)]
pub struct CardState {
    pub key: crate::key_editor::KeyEditState,
    /// A game value's numbers while another choice is looked at.
    value: crate::value_form::Kept,
}

impl CardState {
    /// Another one opens, or none any more.
    pub fn reset(&mut self) {
        self.key.reset();
        self.value = Default::default();
    }
}

/// How a card stands after a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Open,
    Done,
    /// Cancel or Escape: its editor puts back what it had as the card opened, one just added gone.
    Cancel,
}

/// The card, centered over its editor (never inside the list), as big as what's in it:
/// `title`, the target's own setting, Done and Cancel.
pub fn card(
    ctx: &egui::Context,
    id: &'static str,
    w: &Words,
    title: String,
    around: &Around,
    target: &mut Target,
    st: &mut CardState,
) -> Answer {
    let width = match target {
        Target::Key(_) => crate::key_editor::width(&st.key),
        _ => WIDTH,
    };
    framed(ctx, id, w, title, width, |ui| {
        setting(ui, w, around, target, st)
    })
}

/// [`card`] around any setting.
pub fn framed(
    ctx: &egui::Context,
    id: &'static str,
    w: &Words,
    title: String,
    width: f32,
    setting: impl FnOnce(&mut egui::Ui),
) -> Answer {
    let id = egui::Id::unique(id);
    // Not an open list's nor a field's Escape, nor that of a window over it (the catalogue's).
    let own = egui::LayerId::new(egui::Order::Foreground, id);
    let mut answer = match crate::theme::escape_closes_layer(ctx, Some(own)) {
        true => Answer::Cancel,
        false => Answer::Open,
    };
    let area = egui::Area::new(id)
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(DARK.card)
                .stroke(Stroke::new(OUTLINE * 0.5, DARK.muted))
                .corner_radius(CornerRadius::same(RADIUS))
                .inner_margin(egui::Margin::symmetric(18, 16))
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.label(RichText::new(title).strong());
                    ui.add_space(8.0);
                    setting(ui);
                    ui.add_space(10.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        let hint = Some(w.get("device.editor.cancel_hint", &[]));
                        let cancel = w.get("device.editor.cancel", &[]);
                        let (done, cancel) =
                            crate::dialog::buttons_hinted(ui, cancel, hint, |ui| {
                                ui.button(w.get("device.editor.done", &[])).clicked()
                            });
                        if done {
                            answer = Answer::Done;
                        }
                        if cancel {
                            answer = Answer::Cancel;
                        }
                    });
                });
        });
    // Over its editor, which takes no click while it's open: clicked, the editor would rise above it and the card be lost
    // behind, the list grayed (the conditions' light editor's way). Not while one of its lists is open: on top every
    // frame, the card would hide its own list.
    if !egui::Popup::is_any_open(ctx) {
        ctx.move_to_top(area.response.layer_id);
    }
    crate::theme::block_under(ctx, area.response.layer_id);
    answer
}

fn faint(ui: &mut egui::Ui, w: &Words, key: &str) {
    ui.label(RichText::new(w.get(key, &[])).color(DARK.faint));
}

fn setting(ui: &mut egui::Ui, w: &Words, around: &Around, target: &mut Target, st: &mut CardState) {
    match target {
        // The key editor (DESIGN.md "Picking the keys"), as the key press action's.
        Target::Key(keys) => crate::key_editor::keys_ui(ui, w, keys, &mut st.key, around.off),
        Target::Mouse(button) => {
            // The wheel isn't a click: a macro's only (`cycle_rows::MOUSE`).
            let wheel = [MouseButton::WheelUp, MouseButton::WheelDown];
            let wheel = wheel.iter().filter(|_| around.what == For::MacroStep);
            egui::ComboBox::from_id_salt("target-mouse")
                .selected_text(crate::describe::mouse(w, *button))
                .show_ui(ui, |ui| {
                    for &b in crate::cycle_rows::MOUSE.iter().chain(wheel) {
                        ui.selectable_value(button, b, crate::describe::mouse(w, b));
                    }
                });
        }
        Target::VJoy(b) => vjoy(ui, w, b),
        Target::Device(input) => {
            ui.horizontal(|ui| {
                let on = around.devices.iter().find(|d| d.id == input.device);
                let name = on.map_or_else(
                    || w.get("macro_editor.device_gone", &[]),
                    |d| d.label.clone(),
                );
                let most = on.map_or(128, |d| d.buttons.max(1));
                egui::ComboBox::from_id_salt("target-device")
                    .selected_text(name)
                    .show_ui(ui, |ui| {
                        // A real device's buttons only: an add-on has none to press.
                        for d in around.devices.iter().filter(|d| d.addon.is_none()) {
                            ui.selectable_value(&mut input.device, d.id, d.label.as_str());
                        }
                    });
                let mut n = match input.control {
                    Control::Button(n) => n,
                    _ => 1,
                };
                faint(ui, w, "device.editor.button");
                let field = egui::DragValue::new(&mut n)
                    .range(1..=most)
                    .clamp_existing_to_range(false);
                if ui.add(field).changed() {
                    input.control = Control::Button(n);
                }
            });
            ui.add_space(4.0);
            let hint = RichText::new(w.get("macro_editor.device_hint", &[])).color(DARK.faint);
            ui.add(egui::Label::new(hint).wrap());
        }
        Target::Game(command, act) => {
            let was = command.clone();
            let addon = (around.addons.iter()).find(|a| a.signature == command.game);
            catalogue_ui::command_picker(ui, w, addon, command, around.what);
            crate::value_ui::step(ui, w, addon, (command, &was), act, &mut st.value);
            let held = addon.is_some_and(|a| a.is_held(command));
            // How it plays (IDEAS.md "Held commands", calls 3 and 4): held for its step or sent once at its start; a held one
            // left in a row (its mark changed, a hand-written file) plays as a tap, said in orange (K14).
            let (word, color) = match (around.what, held) {
                (For::CycleRow, false) => return,
                (For::CycleRow, true) => (
                    "cycle_editor.held_tap",
                    crate::theme::level(sidestick_core::level::Level::Orange),
                ),
                (_, true) => ("macro_editor.game_held", DARK.muted),
                (_, false) => ("macro_editor.game_once", DARK.muted),
            };
            ui.add_space(4.0);
            let said = RichText::new(w.get(word, &[])).color(color).small();
            ui.add(egui::Label::new(said).wrap());
        }
    }
}

fn vjoy(ui: &mut egui::Ui, w: &Words, b: &mut VJoyButton) {
    ui.horizontal(|ui| {
        faint(ui, w, "device.editor.vjoy_device");
        ui.add(
            egui::DragValue::new(&mut b.device.0)
                .range(VJoyId::MIN..=VJoyId::MAX)
                .clamp_existing_to_range(false),
        );
        faint(ui, w, "device.editor.button");
        ui.add(
            egui::DragValue::new(&mut b.button)
                .range(1..=VJOY_MAX_BUTTONS)
                .clamp_existing_to_range(false),
        );
    });
}
