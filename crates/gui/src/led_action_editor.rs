//! The stack's LED action editor (DESIGN.md "The LED canvas", point 16; sketch `docs/gui/led-action-editor.html`),
//! in the action editors' centered overlay ([`crate::action_editor`]): changes apply at once, Cancel puts it back.
//! A small macro for LEDs: "Press" (always there) and "Press again" (grayed until its toggle box is ticked), each a
//! steps list ([`crate::steps_list`], the macro editor's parts) of lines with their targets, picked on a small
//! read-only canvas, and waits. "Show on the device" (▶) plays a card's list once through the canvas's cover. Presets
//! as curve presets, PC-wide: Load preset, Save as preset, Detach, "Edit for all N buttons" with its own undo,
//! rename, delete. The pure parts: [`crate::led_steps`].

use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use sidestick_core::input::DeviceId;
use sidestick_core::led::{Color, DeviceLed, KeyPart, LedState};
use sidestick_core::led_preset::LedPreset;
use sidestick_core::level::Level;
use sidestick_core::preset_store::{PresetId, PresetLink};
use sidestick_core::profile::{Action, ActionKind, LedLine, LedTarget};
use sidestick_core::stack_edit::{StackAt, StackEdit};
use sidestick_core::times::TimeOf;

use crate::i18n::Words;
use crate::led_steps::{self as logic, Blink, PresetEdit};
use crate::look::TextSize;
use crate::model::{Command, LedCanvas, LedCover, LedPresetLine};
use crate::screen_form::ScreenState;
use crate::steps_list::{self, ListEdit};
use crate::theme::{self, DARK, Hint, OUTLINE, RADIUS, ZONE, level as level_color};

pub const WIDTH: f32 = 540.0;
/// The small canvas: a cell per grid step, its squares.
const CELL: f32 = 26.0;
const SQUARE: f32 = 16.0;
const LOAD_LIST: f32 = 280.0;

/// The two lists (cards).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    Press,
    Again,
}

/// What a line's panel, open under it, picks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Panel {
    Targets,
    Look,
}

/// What the LED editor remembers between frames (dropped with the window).
#[derive(Debug, Clone, Default)]
pub struct LedEditState {
    /// The line whose panel is open.
    open: Option<(Which, usize, Panel)>,
    /// The device the target picker shows.
    device: Option<DeviceId>,
    /// The key clicked last on it: its parts under the canvas.
    key: Option<DeviceLed>,
    /// "Press again"'s lines while its box is unticked (kept until the window closes: ticked again, they're back).
    kept_off: Vec<LedLine>,
    preset_edit: Option<PresetEdit>,
    naming: Option<String>,
    deleting: Option<PresetId>,
    renaming: Option<String>,
    select_name: bool,
    /// "Show on the device" playing: since when, and until when after that.
    player: Option<(Instant, Duration)>,
}

impl LedEditState {
    /// A name being typed: Escape is the field's.
    pub fn typing(&self) -> bool {
        self.renaming.is_some() || self.naming.is_some()
    }

    pub fn editing_preset(&self) -> bool {
        self.preset_edit.is_some()
    }

    /// Opens a step's colors: in the "Press" list or in "Press again"'s.
    pub fn open_step(&mut self, (press, i): (bool, usize)) {
        let which = if press { Which::Press } else { Which::Again };
        self.open = Some((which, i, Panel::Look));
    }

    /// The step open: in the "Press" list or not, its place.
    fn step(&self) -> Option<(bool, usize)> {
        (self.open).map(|(which, i, _)| (which == Which::Press, i))
    }

    /// Cancel: a preset edited for every button back to how it was.
    pub fn cancel_preset(&mut self) -> Option<Command> {
        self.preset_edit
            .as_mut()
            .and_then(PresetEdit::back_to_start)
    }

    /// The window closes: a list playing on the device stops, the LEDs handed back.
    pub fn stop(&mut self, out: &mut Vec<Command>) {
        if self.player.take().is_some() {
            out.push(Command::LedCover(LedCover::default()));
            out.push(Command::LedCanvas(false));
        }
    }
}

/// What the editor reads from the view.
pub struct LedView<'a> {
    pub canvases: &'a [LedCanvas],
    pub presets: &'a [LedPresetLine],
    /// The input's words ("Button 5", "zone Forward").
    pub input: String,
    /// The input's device (a zone's: its axis's): the target picker starts on it, names on it go without it.
    pub device: DeviceId,
    /// An app signal's editor (point 17): "All LEDs" offered, a blink's dark half dark.
    pub signal: bool,
    /// "This key": the LED of the key a Screen shows on, else the input's own. None: not offered, a line that names it lights nothing.
    pub this_key: Option<DeviceLed>,
    /// The keys that show a number in this mode: elsewhere a line on a key's data lights nothing, its chip says so (EDGE_CASES G32).
    pub values: Vec<DeviceLed>,
    /// Over a Screen's window: the picture of its key, for the step open (in the "Press" list or not, its place).
    pub picture: Option<&'a KeyPicture<'a>>,
    /// Over a Screen's window: the title of the Screen's own light's.
    pub title: Option<String>,
    /// Why "+" added nothing to this light, in orange.
    pub note: Option<String>,
}

/// Draws a key's small picture beside an LED editor's title ([`LedView::picture`]).
pub type KeyPicture<'a> = dyn Fn(&mut egui::Ui, Option<(bool, usize)>) + 'a;

/// Something clicked this frame, done once the lists are written back.
enum Do {
    Load(LedPresetLine),
    SaveAs(String),
    Detach,
    EditPreset,
}

/// The whole body: the title and the presets, the two cards, the footer.
#[allow(clippy::too_many_arguments)]
pub fn whole(
    ui: &mut egui::Ui,
    w: &Words,
    v: &LedView,
    (at, index): (StackAt, usize),
    action: &mut Action,
    sent: &mut Action,
    st: &mut LedEditState,
    pending: &mut Vec<Command>,
) {
    let ActionKind::Led {
        setup,
        lines,
        off,
        preset,
        on_press,
        ..
    } = &action.kind
    else {
        return;
    };
    let linked = preset.clone();
    let found = (linked.as_ref()).and_then(|l| v.presets.iter().find(|p| l.is(&p.preset)));
    let mut work = LedPreset {
        id: found.map(|p| p.preset.id).unwrap_or_default(),
        name: found.map_or_else(
            || linked.clone().map(|l| l.name).unwrap_or_default(),
            |p| p.preset.name.clone(),
        ),
        lines: lines.clone(),
        off: off.clone(),
        toggle: setup.toggle,
        on_press: *on_press,
    };
    let mut todo = None;
    header(ui, w, v, false, linked.as_ref(), st, &mut todo, pending);
    // Renamed while edited for every button: the link follows (the app renamed every link already), so the header finds
    // it and a later edit carries the new name.
    if let Some(edit) = &st.preset_edit {
        for a in [&mut *action, &mut *sent] {
            if let ActionKind::Led {
                preset: Some(l), ..
            } = &mut a.kind
            {
                l.name = edit.name.clone();
            }
        }
    }
    let editable = linked.is_none() || st.preset_edit.is_some();
    // The player: back to what was there once it's done.
    if let Some((since, until)) = st.player {
        if since.elapsed() >= until {
            st.stop(pending);
        } else {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
    }
    ui.add_space(6.0);
    card(ui, w, v, Which::Press, &mut work, editable, st, pending);
    ui.add_space(6.0);
    card(ui, w, v, Which::Again, &mut work, editable, st, pending);
    // The footer follows the toggle (point 16).
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        let (key, more) = if work.toggle {
            ("leds_action.footer_toggle", None)
        } else if work.on_press {
            ("leds_action.footer_press", Some("leds_action.footer_stays"))
        } else {
            (
                "leds_action.footer_held",
                Some("leds_action.footer_released"),
            )
        };
        ui.label(RichText::new(w.get(key, &[("input", &v.input)])).color(DARK.muted));
        if let Some(more) = more {
            ui.label(RichText::new(w.get(more, &[])).color(DARK.faint));
        }
        // Every line lasts until the wait under it: said once, where the footer says how it plays.
        ui.label(RichText::new(w.get("leds_action.footer_waits", &[])).color(DARK.faint));
    });
    if let Some(edit) = &mut st.preset_edit {
        preset_undo(ui, w, edit, &mut work, found.map(|p| &p.preset), pending);
    }
    // The lists written back on the action.
    if let ActionKind::Led {
        setup,
        lines,
        off,
        on_press,
        ..
    } = &mut action.kind
    {
        *lines = work.lines.clone();
        *off = work.off.clone();
        setup.toggle = work.toggle;
        *on_press = work.on_press;
    }
    if st.preset_edit.is_some() {
        // The preset's changes go out as preset edits, never as this button's: the profile only links it.
        *sent = action.clone();
    }
    match todo {
        Some(Do::Load(p)) => {
            if let ActionKind::Led {
                setup,
                lines,
                off,
                preset,
                was_preset,
                on_press,
            } = &mut action.kind
            {
                *lines = p.preset.lines.clone();
                *off = p.preset.off.clone();
                setup.toggle = p.preset.toggle;
                *on_press = p.preset.on_press;
                *preset = Some(PresetLink::of(&p.preset));
                *was_preset = None;
            }
            st.preset_edit = None;
            st.kept_off.clear();
            st.open = None;
        }
        Some(Do::SaveAs(name)) => {
            // The lists as they are now first (the preset is made from the profile's action), then the preset.
            if action != sent {
                pending.push(Command::StackEdit {
                    at,
                    edit: StackEdit::Replace(index, Box::new(action.clone())),
                });
            }
            let id = sidestick_core::preset_store::new_id();
            pending.push(Command::SaveLedPreset {
                at,
                index,
                id,
                name: name.trim().to_string(),
            });
            if let ActionKind::Led { preset, .. } = &mut action.kind {
                *preset = Some(PresetLink {
                    id: Some(id),
                    name: name.trim().to_string(),
                });
            }
            *sent = action.clone();
        }
        Some(Do::Detach) => {
            if let ActionKind::Led { preset, .. } = &mut action.kind {
                *preset = None;
            }
            st.preset_edit = None;
        }
        Some(Do::EditPreset) => {
            st.preset_edit = Some(PresetEdit::start(work.clone()));
        }
        None => {}
    }
}

/// An app signal's editor (DESIGN.md "The LED canvas", point 17): the LED action editor trimmed. One steps list, "while
/// it lasts" (`when`), with its ▶ Show on the device (as the signal plays it, its blinks' dark halves dark); no "Press
/// again", no "On each press" / "While held", no presets. `lines` edited in place.
pub fn signal_body(
    ui: &mut egui::Ui,
    w: &Words,
    v: &LedView,
    when: &str,
    lines: &mut Vec<LedLine>,
    st: &mut LedEditState,
    pending: &mut Vec<Command>,
) {
    if let Some((since, until)) = st.player {
        if since.elapsed() >= until {
            st.stop(pending);
        } else {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
    }
    let mut work = LedPreset {
        id: PresetId::nil(),
        name: String::new(),
        lines: std::mem::take(lines),
        off: Vec::new(),
        toggle: false,
        on_press: false,
    };
    egui::Frame::new()
        // The window's own grey, outlined as the window.
        .stroke(Stroke::new(OUTLINE, DARK.line))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(when).strong().color(DARK.muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let play = ui
                        .add_enabled(
                            !work.lines.is_empty(),
                            egui::Button::new(w.get("leds_action.show", &[])),
                        )
                        .hint(w.get("leds_action.show_hint", &[]));
                    if play.clicked() {
                        let (cover, until) = logic::show_signal_cover(&work.lines, v.canvases);
                        pending.push(Command::LedCanvas(true));
                        pending.push(Command::LedCover(cover));
                        st.player = Some((Instant::now(), until));
                    }
                });
            });
            steps(ui, w, v, Which::Press, &mut work, st);
        });
    *lines = work.lines;
}

/// A condition's light's editor body (DESIGN.md "A condition's light"): the presets header as an LED action's (Load
/// preset, Save as preset, Detach, "Edit for all"), then its one list ("Press" only: a light has no press to answer).
/// A linked light shows its preset's list, edited only through "Edit for all"; a preset with a toggle or "Press again"
/// says those are ignored here. `when` (the conditions editor's draft) edited in place: its lines and its link.
pub fn light_body(
    ui: &mut egui::Ui,
    w: &Words,
    v: &LedView,
    label: &str,
    when: &mut sidestick_core::condition::Conditions,
    st: &mut LedEditState,
    pending: &mut Vec<Command>,
) {
    let linked = when.light_preset.clone();
    let found = (linked.as_ref()).and_then(|l| v.presets.iter().find(|p| l.is(&p.preset)));
    // The preset's other parts ride along untouched, so "Edit for all" from a light never drops a button's toggle.
    let mut work = LedPreset {
        id: found.map(|p| p.preset.id).unwrap_or_default(),
        name: found.map_or_else(
            || linked.clone().map(|l| l.name).unwrap_or_default(),
            |p| p.preset.name.clone(),
        ),
        lines: std::mem::take(&mut when.light),
        off: found.map(|p| p.preset.off.clone()).unwrap_or_default(),
        toggle: found.is_some_and(|p| p.preset.toggle),
        on_press: found.is_some_and(|p| p.preset.on_press),
    };
    let mut todo = None;
    header(ui, w, v, true, linked.as_ref(), st, &mut todo, pending);
    if let Some(edit) = &st.preset_edit
        && let Some(l) = &mut when.light_preset
    {
        l.name = edit.name.clone();
    }
    if found.is_some_and(|p| sidestick_core::led_preset::more_than_a_light(&p.preset)) {
        ui.label(RichText::new(w.get("leds_action.light_only_press", &[])).color(DARK.faint))
            .hint(w.get("leds_action.light_only_press_hint", &[]));
    }
    let editable = linked.is_none() || st.preset_edit.is_some();
    if let Some((since, until)) = st.player {
        if since.elapsed() >= until {
            st.stop(pending);
        } else {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
    }
    ui.add_space(6.0);
    let head = (label, "");
    named_card(
        ui,
        w,
        v,
        Which::Press,
        head,
        &mut work,
        editable,
        st,
        pending,
    );
    if let Some(edit) = &mut st.preset_edit {
        preset_undo(ui, w, edit, &mut work, found.map(|p| &p.preset), pending);
    }
    when.light = work.lines.clone();
    match todo {
        Some(Do::Load(p)) => {
            when.light = p.preset.lines.clone();
            when.light_preset = Some(PresetLink::of(&p.preset));
            when.light_was_preset = None;
            st.preset_edit = None;
            st.open = None;
        }
        Some(Do::SaveAs(name)) => {
            let id = sidestick_core::preset_store::new_id();
            let name = name.trim().to_string();
            pending.push(Command::SaveLightPreset {
                id,
                name: name.clone(),
                lines: when.light.clone(),
            });
            when.light_preset = Some(PresetLink { id: Some(id), name });
            when.light_was_preset = None;
        }
        Some(Do::Detach) => {
            when.light_preset = None;
            st.preset_edit = None;
        }
        Some(Do::EditPreset) => {
            st.preset_edit = Some(PresetEdit::start(work));
        }
        None => {}
    }
}

/// A Screen's light's editor body (DESIGN.md "The Screen action", point 8): the presets header, then a card per text, named after it, in
/// the order they show: the Screen decides when each is lit, so no toggle and no "On each press". The second text's list is a preset's
/// "Press". `again`: its input can have a second text.
#[allow(clippy::too_many_arguments)]
pub fn screen_body(
    ui: &mut egui::Ui,
    w: &Words,
    v: &LedView,
    (at, index): (StackAt, usize),
    again: bool,
    action: &mut Action,
    sent: &mut Action,
    scr: &mut ScreenState,
    st: &mut LedEditState,
    pending: &mut Vec<Command>,
) {
    let ActionKind::Screen(s) = &mut action.kind else {
        return;
    };
    let linked = s.light.preset.clone();
    let found = (linked.as_ref()).and_then(|l| v.presets.iter().find(|p| l.is(&p.preset)));
    let two = s.again.is_some();
    // With one text it's a preset's "Press" that shows: its other parts ride along untouched, as in a condition's light.
    let (lines, off) = match two {
        true => (s.light.lines.clone(), s.light.off.clone()),
        false => (
            s.light.off.clone(),
            found.map(|p| p.preset.off.clone()).unwrap_or_default(),
        ),
    };
    let mut work = LedPreset {
        id: found.map(|p| p.preset.id).unwrap_or_default(),
        name: found.map_or_else(
            || linked.clone().map(|l| l.name).unwrap_or_default(),
            |p| p.preset.name.clone(),
        ),
        lines,
        off,
        toggle: found.is_some_and(|p| p.preset.toggle),
        on_press: found.is_some_and(|p| p.preset.on_press),
    };
    let mut todo = None;
    header(ui, w, v, true, linked.as_ref(), st, &mut todo, pending);
    if let Some(edit) = &st.preset_edit
        && let Some(l) = &mut s.light.preset
    {
        l.name = edit.name.clone();
    }
    if !two && found.is_some_and(|p| p.preset.toggle || !p.preset.off.is_empty()) {
        ui.label(RichText::new(w.get("screen.led_only_press", &[])).color(DARK.faint))
            .hint(w.get("screen.led_only_press_hint", &[]));
    }
    let editable = linked.is_none() || st.preset_edit.is_some();
    if let Some((since, until)) = st.player {
        if since.elapsed() >= until {
            st.stop(pending);
        } else {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
    }
    let cards = crate::screen_form::cards(w, at, s);
    let which: &[Which] = match two {
        true => &[Which::Again, Which::Press],
        false => &[Which::Press],
    };
    for (&which, (name, when)) in which.iter().zip(&cards) {
        ui.add_space(6.0);
        named_card(
            ui,
            w,
            v,
            which,
            (name, when),
            &mut work,
            editable,
            st,
            pending,
        );
    }
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        let lit = match s.shows.is_value() {
            true => "screen.led_lit_value",
            false => "screen.led_lit",
        };
        ui.label(RichText::new(w.get(lit, &[])).color(DARK.muted));
        ui.label(RichText::new(w.get("leds_action.footer_waits", &[])).color(DARK.faint));
    });
    if let Some(edit) = &mut st.preset_edit {
        // A first text's light is a toggle's "Press again": without it the preset's buttons would never play it.
        if two && !work.off.is_empty() {
            (work.toggle, work.on_press) = (true, false);
        }
        preset_undo(ui, w, edit, &mut work, found.map(|p| &p.preset), pending);
    }
    (s.light.lines, s.light.off) = match two {
        true => (work.lines.clone(), work.off.clone()),
        false => (Vec::new(), work.lines.clone()),
    };
    if st.preset_edit.is_some() {
        // The preset's changes go out as preset edits, never as this Screen's: the profile only links it.
        *sent = action.clone();
    }
    let ActionKind::Screen(s) = &mut action.kind else {
        return;
    };
    match todo {
        Some(Do::Load(p)) => {
            scr.load_preset(s, &p.preset, again);
            st.preset_edit = None;
            st.open = None;
        }
        Some(Do::SaveAs(name)) => {
            // The lists as they are now first (the preset is made from the profile's action), then the preset.
            let id = sidestick_core::preset_store::new_id();
            let name = name.trim().to_string();
            let now = action.clone();
            if now != *sent {
                pending.push(Command::StackEdit {
                    at,
                    edit: StackEdit::Replace(index, Box::new(now)),
                });
            }
            pending.push(Command::SaveLedPreset {
                at,
                index,
                id,
                name: name.clone(),
            });
            if let ActionKind::Screen(s) = &mut action.kind {
                s.light.preset = Some(PresetLink { id: Some(id), name });
            }
            *sent = action.clone();
        }
        Some(Do::Detach) => {
            s.light.preset = None;
            st.preset_edit = None;
        }
        Some(Do::EditPreset) => {
            st.preset_edit = Some(PresetEdit::start(work));
        }
        None => {}
    }
}

/// A card that plays when something else decides (a condition, a Screen's text): its name, when it's lit, ▶ Show on the device, its steps.
#[allow(clippy::too_many_arguments)]
fn named_card(
    ui: &mut egui::Ui,
    w: &Words,
    v: &LedView,
    which: Which,
    (name, when): (&str, &str),
    work: &mut LedPreset,
    editable: bool,
    st: &mut LedEditState,
    pending: &mut Vec<Command>,
) {
    egui::Frame::new()
        // The window's own grey, outlined as the window.
        .stroke(Stroke::new(OUTLINE, DARK.line))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let list = match which {
                        Which::Press => &work.lines,
                        Which::Again => &work.off,
                    };
                    let play = ui
                        .add_enabled(
                            !list.is_empty(),
                            egui::Button::new(w.get("leds_action.show", &[])),
                        )
                        .hint(w.get("leds_action.show_hint", &[]));
                    if play.clicked() {
                        let list = logic::on_key(list, v.this_key);
                        let (cover, until) = logic::show_cover(&list, v.canvases);
                        pending.push(Command::LedCanvas(true));
                        pending.push(Command::LedCover(cover));
                        st.player = Some((Instant::now(), until));
                    }
                    // What's left is the name's, a long text cut short.
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let name = RichText::new(name).strong().color(DARK.muted);
                        ui.add(egui::Label::new(name).truncate());
                        if !when.is_empty() {
                            let when = RichText::new(format!("· {when}")).color(DARK.faint);
                            ui.add(egui::Label::new(when).truncate());
                        }
                    });
                });
            });
            ui.add_enabled_ui(editable, |ui| {
                steps(ui, w, v, which, work, st);
            });
        });
}

/// The title, Load preset and Save as preset; a linked button's line ("Gear · used by 2 buttons", Detach, Edit for
/// all N buttons, Rename); the name being typed; the ✕'s question.
#[allow(clippy::too_many_arguments)]
fn header(
    ui: &mut egui::Ui,
    w: &Words,
    v: &LedView,
    light: bool,
    linked: Option<&PresetLink>,
    st: &mut LedEditState,
    todo: &mut Option<Do>,
    pending: &mut Vec<Command>,
) {
    let Some(picture) = v.picture else {
        header_lines(ui, w, v, light, linked, st, todo, pending);
        return;
    };
    ui.horizontal_top(|ui| {
        picture(ui, st.step());
        ui.add_space(8.0);
        ui.vertical(|ui| header_lines(ui, w, v, light, linked, st, todo, pending));
    });
}

#[allow(clippy::too_many_arguments)]
fn header_lines(
    ui: &mut egui::Ui,
    w: &Words,
    v: &LedView,
    light: bool,
    linked: Option<&PresetLink>,
    st: &mut LedEditState,
    todo: &mut Option<Do>,
    pending: &mut Vec<Command>,
) {
    if let Some(title) = &v.title {
        ui.add(egui::Label::new(RichText::new(title).strong()).truncate());
    }
    ui.horizontal(|ui| {
        if !light {
            ui.label(RichText::new(w.get("leds_action.title", &[("input", &v.input)])).strong());
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if linked.is_none()
                && st.naming.is_none()
                && ui
                    .button(w.get("device.axis_editor.save_preset", &[]))
                    .clicked()
            {
                st.naming = Some(String::new());
                st.select_name = true;
            }
            ui.add_enabled_ui(!v.presets.is_empty(), |ui| {
                ui.menu_button(w.get("device.axis_editor.load_preset", &[]), |ui| {
                    for p in v.presets {
                        let used = logic::used_by(w, p.used_by, p.lights);
                        // The whole line loads it, ✕ deletes it: `theme::list_row`.
                        let line =
                            crate::theme::list_row(ui, p.preset.id, LOAD_LIST, false, true, |ui| {
                                let name = format!("{} · {used}", p.preset.name);
                                ui.add(egui::Label::new(name).selectable(false));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if crate::theme::list_icon(
                                            ui,
                                            "✕",
                                            crate::theme::DARK.muted,
                                        )
                                        .hint(w.get("leds_action.delete_preset_hint", &[]))
                                        .clicked()
                                        {
                                            st.deleting = Some(p.preset.id);
                                            ui.close();
                                        }
                                    },
                                );
                            });
                        if crate::theme::used_hint(line, crate::used_list::list(w, &p.uses))
                            .clicked()
                        {
                            *todo = Some(Do::Load(p.clone()));
                            st.naming = None;
                            ui.close();
                        }
                    }
                })
                .response
                .disabled_hint(w.get("leds_action.no_presets", &[]));
            });
        });
    });
    if let Some(note) = &v.note {
        ui.add(crate::theme::Signed::new(Level::Orange, note).wrap());
    }
    if let Some(id) = st.deleting {
        confirm_delete(ui, w, v, id, linked, st, todo, pending);
    }
    let select = std::mem::take(&mut st.select_name);
    if let Some(name) = &mut st.naming {
        let mut done = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(w.get("device.axis_editor.preset_name", &[])).color(DARK.faint));
            let edit = crate::theme::name_field(ui, name, 160.0, select);
            let free = name_free(v.presets, name, None);
            let (enter, esc) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::Enter),
                    i.key_pressed(egui::Key::Escape),
                )
            });
            let focused = edit.has_focus() || edit.lost_focus();
            if ui
                .add_enabled(
                    free,
                    egui::Button::new(w.get("device.axis_editor.save", &[])),
                )
                .clicked()
                || (enter && free && focused)
            {
                *todo = Some(Do::SaveAs(name.clone()));
                done = true;
            }
            if esc && crate::theme::escape_closes_name(ui, &edit) {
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
            st.naming = None;
        }
    }
    let Some(link) = linked else {
        return;
    };
    let found = v.presets.iter().find(|p| link.is(&p.preset));
    // Its name as it is now (a rename since only changed the preset's file).
    let name = found.map_or(link.name.as_str(), |p| p.preset.name.as_str());
    let (used, lights) = found.map_or((0, 0), |p| (p.used_by, p.lights));
    ui.horizontal(|ui| {
        let key = if st.preset_edit.is_some() {
            "device.axis_editor.editing_preset"
        } else {
            "device.axis_editor.linked"
        };
        ui.label(RichText::new(w.get(key, &[("name", name)])).color(DARK.faint));
        if found.is_some() {
            let text = logic::used_by(w, used, lights);
            crate::theme::used_label(
                ui,
                RichText::new(text).color(level_color(Level::Green)),
                crate::used_list::list(w, found.map_or(&[][..], |p| p.uses.as_slice())),
            );
        } else {
            // Missing: its LEDs stay dark, orange (not a no-go, unlike a curve's).
            let text = w.get("leds_action.missing", &[]);
            ui.add(crate::theme::Signed::new(Level::Orange, text));
        }
        if ui
            .button(w.get("leds_action.detach", &[]))
            .hint(w.get(
                if light {
                    "leds_action.light_detach_hint"
                } else {
                    "leds_action.detach_hint"
                },
                &[],
            ))
            .clicked()
        {
            *todo = Some(Do::Detach);
        }
        if st.preset_edit.is_none()
            && found.is_some()
            && ui
                .button(logic::edit_for_all(w, used, lights))
                .hint(w.get("leds_action.edit_preset_hint", &[]))
                .clicked()
        {
            *todo = Some(Do::EditPreset);
        }
        if st.preset_edit.is_some()
            && st.renaming.is_none()
            && ui
                .button(w.get("device.axis_editor.rename_preset", &[]))
                .clicked()
        {
            st.renaming = Some(name.to_string());
            st.select_name = true;
        }
    });
    if let Some(p) = found {
        rename(ui, w, v, p.preset.id, name, st, pending);
    }
}

/// A name for a new preset (`own` None) or the new name of the preset `own`: not empty, no other LED preset's (case
/// aside).
fn name_free(presets: &[LedPresetLine], name: &str, own: Option<PresetId>) -> bool {
    let others = (presets.iter())
        .filter(|p| Some(p.preset.id) != own)
        .map(|p| p.preset.name.as_str());
    sidestick_core::name_free(name, others)
}

/// The preset's new name while it's typed: OK or Enter renames it everywhere, Escape leaves it.
fn rename(
    ui: &mut egui::Ui,
    w: &Words,
    v: &LedView,
    id: PresetId,
    old: &str,
    st: &mut LedEditState,
    pending: &mut Vec<Command>,
) {
    if st.preset_edit.is_none() {
        st.renaming = None;
    }
    let select = std::mem::take(&mut st.select_name);
    let Some(new) = &mut st.renaming else {
        return;
    };
    let free = name_free(v.presets, new, Some(id));
    let (mut ok, mut escape) = (false, false);
    ui.horizontal(|ui| {
        ui.label(RichText::new(w.get("device.axis_editor.preset_name", &[])).color(DARK.faint));
        let edit = crate::theme::name_field(ui, new, 160.0, select);
        let (enter, esc) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Escape),
            )
        });
        let focused = edit.has_focus() || edit.lost_focus();
        escape = esc && crate::theme::escape_closes_name(ui, &edit);
        ok = ui
            .add_enabled(
                free,
                egui::Button::new(w.get("device.axis_editor.rename_ok", &[])),
            )
            .clicked()
            || (enter && free && focused);
        // As the axis editor's: a taken name says so, not only a greyed OK.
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
            pending.push(Command::RenameLedPreset {
                id,
                new: new.clone(),
            });
            if let Some(edit) = &mut st.preset_edit {
                edit.name = new;
            }
        }
        st.renaming = None;
    } else if escape {
        st.renaming = None;
    }
}

/// The ✕'s question: how many buttons, in how many profiles; each keeps its steps as its own copy. This button, if
/// linked to it, is detached here at once (the app marks the files' copies), so the editor never sends the link back.
#[allow(clippy::too_many_arguments)]
fn confirm_delete(
    ui: &mut egui::Ui,
    w: &Words,
    v: &LedView,
    id: PresetId,
    linked: Option<&PresetLink>,
    st: &mut LedEditState,
    todo: &mut Option<Do>,
    pending: &mut Vec<Command>,
) {
    let Some(line) = v.presets.iter().find(|p| p.preset.id == id) else {
        st.deleting = None;
        return;
    };
    let (name, used, profiles) = (
        line.preset.name.as_str(),
        line.used_by + line.lights,
        line.profiles,
    );
    // Nothing on the device changes: yellow, a question.
    let level = Level::Yellow;
    egui::Frame::new()
        .stroke(Stroke::new(1.0, level_color(level)))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            let question = w.get("device.axis_editor.delete_question", &[("name", name)]);
            ui.label(RichText::new(question).strong());
            let effect = if used == 0 {
                w.get("device.axis_editor.delete_unused", &[])
            } else {
                w.get(
                    "leds_action.delete_effect",
                    &[
                        ("buttons", &logic::holders(w, line.used_by, line.lights)),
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
                            .color(level_color(level)),
                    )
                    .clicked()
                {
                    pending.push(Command::DeleteLedPreset(id));
                    if linked.is_some_and(|l| l.id == Some(id)) {
                        *todo = Some(Do::Detach);
                    }
                    st.deleting = None;
                }
                if ui.button(w.get("device.axis_editor.cancel", &[])).clicked() {
                    st.deleting = None;
                }
            });
        });
    ui.add_space(6.0);
}

/// A preset being edited: its Ctrl+Z / Ctrl+Y here (taken before the window's), its changes sent once the mouse is
/// up, and the footnote saying how long its undo lasts.
fn preset_undo(
    ui: &mut egui::Ui,
    w: &Words,
    edit: &mut PresetEdit,
    work: &mut LedPreset,
    file: Option<&LedPreset>,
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
        edit.undo(work)
    } else if redo {
        edit.redo(work)
    } else if !held {
        edit.changed(work, file)
    } else {
        None
    };
    pending.extend(sent);
    ui.add_space(4.0);
    ui.label(RichText::new(w.get("leds_action.preset_undo", &[])).color(DARK.faint));
}

/// One card: its head ("Press", or "Press again" with the toggle box), ▶ Show on the device, its steps, "+ Step".
#[allow(clippy::too_many_arguments)]
fn card(
    ui: &mut egui::Ui,
    w: &Words,
    v: &LedView,
    which: Which,
    work: &mut LedPreset,
    editable: bool,
    st: &mut LedEditState,
    pending: &mut Vec<Command>,
) {
    let on = which == Which::Press || work.toggle;
    // A card that plays outlined in sky blue: Press always, Press again when ticked.
    let outline = if on { theme::HINT } else { DARK.line };
    egui::Frame::new()
        // The window's own grey, outlined as the window.
        .stroke(Stroke::new(OUTLINE, outline))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                match which {
                    Which::Press => {
                        ui.label(
                            RichText::new(w.get("device.led_press", &[]))
                                .strong()
                                .color(DARK.muted),
                        );
                        // Not a toggle: how it plays: "On each press" (to its end, it
                        // stays) or "While held" (released: what's under, Master Arm on a latch).
                        if !work.toggle {
                            ui.add_enabled_ui(editable, |ui| {
                                ui.selectable_value(
                                    &mut work.on_press,
                                    true,
                                    RichText::new(w.get("leds_action.on_press", &[])),
                                )
                                .hint(w.get("leds_action.on_press_hint", &[]));
                                ui.selectable_value(
                                    &mut work.on_press,
                                    false,
                                    RichText::new(w.get("leds_action.while_held", &[])),
                                )
                                .hint(w.get("leds_action.while_held_hint", &[]));
                            });
                        }
                    }
                    Which::Again => {
                        let mut toggle = work.toggle;
                        let r = ui.add_enabled(
                            editable,
                            egui::Checkbox::new(
                                &mut toggle,
                                RichText::new(w.get("device.led_press_again", &[])).strong(),
                            ),
                        );
                        r.hint(w.get("leds_action.toggle_hint", &[]));
                        let note = if work.toggle {
                            "leds_action.again_on"
                        } else {
                            "leds_action.again_off"
                        };
                        ui.label(RichText::new(w.get(note, &[])).color(DARK.faint));
                        if toggle != work.toggle {
                            flip_toggle(work, toggle, st);
                        }
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let list = match which {
                        Which::Press => &work.lines,
                        Which::Again => &work.off,
                    };
                    let play = ui
                        .add_enabled(
                            on && !list.is_empty(),
                            egui::Button::new(w.get("leds_action.show", &[])),
                        )
                        .hint(w.get("leds_action.show_hint", &[]));
                    if play.clicked() {
                        let list = logic::on_key(list, v.this_key);
                        let (cover, until) = logic::show_cover(&list, v.canvases);
                        pending.push(Command::LedCanvas(true));
                        pending.push(Command::LedCover(cover));
                        st.player = Some((Instant::now(), until));
                    }
                });
            });
            ui.add_enabled_ui(editable && on, |ui| {
                steps(ui, w, v, which, work, st);
            });
        });
}

/// The toggle box ticked or unticked: "Press again"'s lines kept aside while unticked, back when ticked (a first line
/// on "Press"'s last targets, off, when it has none).
fn flip_toggle(work: &mut LedPreset, toggle: bool, st: &mut LedEditState) {
    work.toggle = toggle;
    if toggle {
        // A first "Press again" starts empty: what's under shows (a pre-filled `off` step would
        // paint the LEDs dark over the mode's and the device's colors).
        if work.off.is_empty() {
            work.off = std::mem::take(&mut st.kept_off);
        }
    } else {
        st.kept_off = std::mem::take(&mut work.off);
    }
    if st.open.is_some_and(|(w, _, _)| w == Which::Again) {
        st.open = None;
    }
}

/// A card's lines, each with its panel when open, then "+ Step (LEDs · wait)".
fn steps(
    ui: &mut egui::Ui,
    w: &Words,
    v: &LedView,
    which: Which,
    work: &mut LedPreset,
    st: &mut LedEditState,
) {
    let enabled = ui.is_enabled();
    let (list, other) = match which {
        Which::Press => (&mut work.lines, &work.off),
        Which::Again => (&mut work.off, &work.lines),
    };
    let shown = list.clone();
    let icon = |i: usize| match &shown[i] {
        LedLine::Show { show, .. } => RichText::new("●").color(dot_color(logic::first_color(show))),
        LedLine::Wait(..) => RichText::new("⏱").color(DARK.muted),
    };
    // The last line with targets stays (an LED action names one at least): its 🗑 and Delete grayed.
    let other_targets = other.iter().any(|l| !l.targets().is_empty());
    let deletable = |i: usize| {
        other_targets
            || shown[i].targets().is_empty()
            || (shown.iter().enumerate()).any(|(j, l)| j != i && !l.targets().is_empty())
    };
    let open = std::cell::Cell::new(st.open);
    let device = std::cell::Cell::new((st.device, st.key));
    let list_cell = std::cell::RefCell::new(&mut *list);
    let edit = steps_list::rows(
        ui,
        w,
        egui::Id::unique(("led-steps", which as u8)),
        shown.len(),
        (
            match which {
                Which::Press if !other_targets => "steps.empty",
                _ => "leds_action.again_empty",
            },
            "leds_action.keep_one",
        ),
        enabled,
        icon,
        deletable,
        |ui, i| {
            let mut list = list_cell.borrow_mut();
            let mut o = open.get();
            line_row(ui, w, v, which, i, &mut list[i], &mut o);
            open.set(o);
        },
        |ui, i| {
            let mut list = list_cell.borrow_mut();
            let mut o = open.get();
            let mut d = device.get();
            match o {
                Some((wh, at, Panel::Targets)) if wh == which && at == i => {
                    if let LedLine::Show { targets, .. } = &mut list[i] {
                        targets_panel(ui, w, v, targets, &mut d, &mut o);
                    }
                }
                Some((wh, at, Panel::Look)) if wh == which && at == i => {
                    if let LedLine::Show { show, .. } = &mut list[i] {
                        look_panel(ui, w, show, v.signal, &mut o);
                    }
                }
                _ => {}
            }
            open.set(o);
            device.set(d);
        },
    );
    st.open = open.get();
    (st.device, st.key) = device.get();
    match edit {
        Some(ListEdit::Move { from, to }) => {
            logic::move_step(list, from, to);
            st.open = None;
        }
        // Grayed above for the last line with targets; checked again here all the same.
        Some(ListEdit::Delete(i)) if deletable(i) => {
            list.remove(i);
            st.open = None;
        }
        Some(ListEdit::Delete(_) | ListEdit::Open(_)) | None => {}
    }
    // "Add LEDs" and "Add wait" under the list, as the macro editor's "Add entry" and "Add wait": a new step goes at
    // the end, then drags where it belongs.
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let first = (v.this_key.map(|_| LedTarget::THIS_KEY))
            .or_else(|| logic::first_target(v.canvases, v.device, v.signal));
        let new = logic::new_show(list, other, first);
        let leds = ui.add_enabled(
            new.is_some(),
            egui::Button::new(w.get("leds_action.add_leds", &[])),
        );
        if let (true, Some(line)) = (leds.clicked(), new) {
            list.push(line);
            st.open = Some((which, list.len() - 1, Panel::Look));
        }
        if ui.button(w.get("leds_action.add_wait", &[])).clicked() {
            list.push(LedLine::Wait(None));
        }
    });
}

/// How many of a line's LEDs show as chips before "+N others".
const SHOWN_TARGETS: usize = 2;

/// One line: its targets as chips (a click opens the small canvas), then its look (a click opens the colors); a
/// wait, its length.
fn line_row(
    ui: &mut egui::Ui,
    w: &Words,
    v: &LedView,
    which: Which,
    i: usize,
    line: &mut LedLine,
    open: &mut Option<(Which, usize, Panel)>,
) {
    match line {
        LedLine::Show { targets, show } => {
            let mut take_off = None;
            // The first two, then "+N others" (else a long line of chips); a deleted group always shows, to
            // be taken off.
            let mut folded: Vec<String> = Vec::new();
            for (k, t) in targets.iter().enumerate() {
                let no_data = !v.signal && logic::no_data(t, v.this_key, &v.values);
                if let LedTarget::ThisKey(part) = *t {
                    let text = RichText::new(w.get(logic::this_key_word(part), &[]));
                    // A part this light doesn't have lights nothing either (G29), nor data with no number (G32).
                    let lit = t.on_key(v.this_key) != *t;
                    let (text, hint) = match (lit, v.this_key) {
                        (true, _) if no_data => (
                            text.color(level_color(Level::Orange)),
                            "leds_action.no_data",
                        ),
                        (true, _) => (text, "leds_action.targets_hint"),
                        (false, light) => (
                            text.color(level_color(Level::Orange)),
                            match light {
                                Some(_) => "leds_action.this_key_no_part",
                                None => "leds_action.this_key_none",
                            },
                        ),
                    };
                    if ui
                        .add(egui::Button::new(text))
                        .hint(w.get(hint, &[]))
                        .clicked()
                    {
                        *open = toggled(*open, (which, i, Panel::Targets));
                    }
                    continue;
                }
                let (name, gone) = match logic::target_name(w, v.canvases, t, Some(v.device)) {
                    Some(n) => (n, false),
                    None => (w.get("leds_action.group_gone", &[]), true),
                };
                let name = match t {
                    LedTarget::Group { .. } if !gone => {
                        w.get("leds_action.group", &[("name", &name)])
                    }
                    _ => name,
                };
                if k >= SHOWN_TARGETS && !gone && !no_data {
                    folded.push(name);
                    continue;
                }
                let text = RichText::new(name);
                let text = if gone || no_data {
                    text.color(level_color(Level::Orange))
                } else {
                    text
                };
                // A deleted group is on no canvas to untick: a click takes it off the line.
                let hint = if gone {
                    "leds_action.group_gone_hint"
                } else if no_data {
                    "leds_action.no_data"
                } else {
                    "leds_action.targets_hint"
                };
                if ui
                    .add(egui::Button::new(text))
                    .hint(w.get(hint, &[]))
                    .clicked()
                {
                    if gone {
                        take_off = Some(k);
                    } else {
                        *open = toggled(*open, (which, i, Panel::Targets));
                    }
                }
            }
            if !folded.is_empty() {
                let more = w.count("leds_action.more_targets", folded.len(), &[]);
                if ui
                    .add(egui::Button::new(RichText::new(more)))
                    .hint(folded.join(
                        "
",
                    ))
                    .clicked()
                {
                    *open = toggled(*open, (which, i, Panel::Targets));
                }
            }
            if let Some(k) = take_off {
                targets.remove(k);
            }
            let words = logic::look_words(w, show);
            if ui
                .add(egui::Button::new(RichText::new(words)).frame_when_inactive(false))
                .hint(w.get("leds_action.look_hint", &[]))
                .clicked()
            {
                *open = toggled(*open, (which, i, Panel::Look));
            }
        }
        LedLine::Wait(d) => {
            ui.label(RichText::new(w.get("leds_action.wait", &[])));
            crate::time_box::show(ui, w, d, TimeOf::LedWait);
        }
    }
}

/// A panel open again closes; another opens instead.
fn toggled(
    open: Option<(Which, usize, Panel)>,
    this: (Which, usize, Panel),
) -> Option<(Which, usize, Panel)> {
    (open != Some(this)).then_some(this)
}

/// A condition's light in a few words, for its button in the conditions editor (DESIGN.md "A condition's light"): its
/// first look ("green", "red, blinking fast") and its dot, "+2" for more lines that show something.
pub fn light_summary(w: &Words, lines: &[LedLine]) -> (Option<Color32>, String) {
    let mut shows = lines.iter().filter_map(|l| match l {
        LedLine::Show { show, .. } => Some(show),
        LedLine::Wait(..) => None,
    });
    let Some(first) = shows.next() else {
        return (None, String::new());
    };
    let more = shows.count();
    let mut words = logic::look_words(w, first);
    if more > 0 {
        words += &format!(" +{more}");
    }
    (Some(dot_color(logic::first_color(first))), words)
}

fn dot_color(c: Color) -> Color32 {
    if c == Color::OFF {
        DARK.line
    } else {
        Color32::from_rgb(c.r, c.g, c.b)
    }
}

/// The colors (the picker of point 7) and the blink: none, slow or fast with this PC's lengths, their hint saying a blink's dark
/// half shows what's under (a hint, nothing on the line).
fn look_panel(
    ui: &mut egui::Ui,
    w: &Words,
    show: &mut LedState,
    signal: bool,
    open: &mut Option<(Which, usize, Panel)>,
) {
    // In a signal a blink's dark half is dark, never what's under (point 17).
    let blink_hint = if signal {
        "leds_action.blink_hint_signal"
    } else {
        "leds_action.blink_hint"
    };
    let (mut color, mut blink) = logic::look(show).unwrap_or((logic::first_color(show), Blink::No));
    let custom = logic::look(show).is_none();
    let before = (color, blink);
    panel_frame(ui, |ui| {
        if custom {
            ui.label(RichText::new(w.get("leds_action.custom_hint", &[])).color(DARK.faint));
        }
        const SWATCH: f32 = 18.0;
        for row in crate::led_canvas::picker() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for c in row {
                    let (rect, r) = ui.allocate_exact_size(Vec2::splat(SWATCH), Sense::click());
                    let Some(c) = c else { continue };
                    let painter = ui.painter();
                    painter.rect_filled(rect, CornerRadius::same(4), swatch_fill(c));
                    if c == Color::OFF {
                        painter.rect_stroke(
                            rect,
                            CornerRadius::same(4),
                            Stroke::new(OUTLINE, DARK.faint),
                            egui::StrokeKind::Inside,
                        );
                    }
                    if c == color && !custom {
                        painter.rect_stroke(
                            rect.expand(2.0),
                            CornerRadius::same(5),
                            Stroke::new(1.6, DARK.text),
                            egui::StrokeKind::Outside,
                        );
                    }
                    let r = r
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .hint(crate::led_canvas::color_name(w, c));
                    if r.clicked() {
                        color = c;
                    }
                }
            });
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let times = crate::default_times::now();
            let words = |b| logic::blink_words(w, b, &times);
            ui.selectable_value(&mut blink, Blink::No, words(Blink::No));
            for b in [Blink::Slow, Blink::Fast] {
                ui.selectable_value(&mut blink, b, words(b))
                    .hint(w.get(blink_hint, &[]));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(w.get("device.editor.done", &[])).clicked() {
                    *open = None;
                }
            });
        });
    });
    if (color, blink) != before {
        *show = logic::with_look(color, blink);
    }
}

fn swatch_fill(c: Color) -> Color32 {
    if c == Color::OFF {
        Color32::from_rgb(8, 8, 8)
    } else {
        Color32::from_rgb(c.r, c.g, c.b)
    }
}

fn panel_frame(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        egui::Frame::new()
            .fill(DARK.card)
            .stroke(Stroke::new(OUTLINE * 0.5, DARK.muted))
            .corner_radius(CornerRadius::same(RADIUS))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.vertical(add);
            });
    });
}

/// The targets picked on a small canvas (point 16): a device switcher (starting on the input's device; a device
/// without its LED setup grayed, "Set up its LEDs"; one with no LEDs not listed), its placed LEDs and its groups as
/// frames, read-only. A click on an LED or a group's name puts it in the line or takes it out (one stays); a group
/// picked shows its LEDs as included, not pickable alone.
fn targets_panel(
    ui: &mut egui::Ui,
    w: &Words,
    v: &LedView,
    targets: &mut Vec<LedTarget>,
    (device, key): &mut (Option<DeviceId>, Option<DeviceLed>),
    open: &mut Option<(Which, usize, Panel)>,
) {
    // The line's own devices, even one no longer offered (left the profile): listed so their targets can be taken off.
    // A line can hold several (not only the first target's).
    let own = logic::line_devices(v.canvases, targets);
    let offered = |c: &LedCanvas| logic::offered(c, v.signal) || own.contains(&c.device);
    let shown = device
        .filter(|d| (v.canvases.iter()).any(|c| c.device == *d && c.setup_done && offered(c)))
        // The line's own device first, else the input's.
        .or(own.first().copied())
        .or_else(|| logic::picker_device(v.canvases, v.device, v.signal));
    *device = shown;
    panel_frame(ui, |ui| {
        ui.horizontal(|ui| {
            let label = shown
                .and_then(|d| v.canvases.iter().find(|c| c.device == d))
                .map_or_else(String::new, |c| c.label.clone());
            egui::ComboBox::from_id_salt("led-target-device")
                .selected_text(label)
                .show_ui(ui, |ui| {
                    for c in (v.canvases.iter()).filter(|c| !c.no_leds && offered(c)) {
                        if c.setup_done {
                            ui.selectable_value(device, Some(c.device), &c.label);
                        } else {
                            let text = w.get("leds_action.set_up", &[("device", &c.label)]);
                            ui.add_enabled(false, egui::Button::new(text))
                                .disabled_hint(w.get("leds_action.set_up_hint", &[]));
                        }
                    }
                });
            ui.label(RichText::new(w.get("leds_action.pick_hint", &[])).color(DARK.faint));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(w.get("device.editor.done", &[])).clicked() {
                    *open = None;
                }
            });
        });
        // "All LEDs" (point 17), in a signal: every placed LED of every device set up, a device set up later too.
        if v.signal {
            let all = targets.contains(&LedTarget::All);
            let text = RichText::new(w.get("leds_action.all_leds", &[]));
            let text = if all { text.color(ZONE) } else { text };
            if ui
                .selectable_label(all, text)
                .hint(w.get("leds_action.all_leds_hint", &[]))
                .clicked()
            {
                logic::flip_target(targets, LedTarget::All);
            }
        }
        // "This key" (a Screen's light): said here too, its key may be on another device than the one shown. On an input with no key, only
        // to take it off.
        let parts = logic::this_key_parts(targets, v.this_key);
        if parts == [KeyPart::Background] {
            let this = targets.contains(&LedTarget::THIS_KEY);
            let hint = match v.this_key {
                Some(_) => "leds_action.this_key_hint",
                None => "leds_action.this_key_none",
            };
            let word = w.get("leds_action.this_key", &[]);
            if pick(ui, this, word, w.get(hint, &[])) {
                logic::flip_target(targets, LedTarget::THIS_KEY);
            }
        } else if !parts.is_empty() {
            let name = w.get("leds_action.this_key", &[]);
            key_parts(ui, w, &name, &parts, targets, LedTarget::ThisKey);
        }
        let Some(c) = shown.and_then(|d| v.canvases.iter().find(|c| c.device == d)) else {
            return;
        };
        board(ui, w, c, v, targets, key);
        // The key, then its part: the one clicked last, else the first the line has here. This one's own are above.
        let on = |t: &LedTarget| match t {
            LedTarget::Led(l) if l.device == c.device => {
                let led = l.led.key_and_part().0;
                Some(DeviceLed { led, ..*l })
            }
            _ => None,
        };
        let key = (key.filter(|k| k.device == c.device)).or_else(|| targets.iter().find_map(on));
        let has = |k: &DeviceLed| logic::part_led(*k, KeyPart::Ring).is_some();
        if let Some(k) = key.filter(|k| !v.signal && v.this_key != Some(*k) && has(k)) {
            let named = c.spots.iter().find(|s| s.led == k.led);
            let name = named.and_then(|s| s.name.clone());
            let name = name.unwrap_or_else(|| k.led.to_string());
            key_parts(ui, w, &name, &KeyPart::ALL, targets, |p| {
                LedTarget::Led(logic::part_led(k, p).unwrap_or(k))
            });
        }
    });
}

/// A choice in the target picker, colored when it's in the line. Whether it was clicked.
fn pick(ui: &mut egui::Ui, picked: bool, word: String, hint: String) -> bool {
    let text = RichText::new(word);
    let text = if picked { text.color(ZONE) } else { text };
    ui.selectable_label(picked, text).hint(hint).clicked()
}

/// A key's parts, each in the line or not (DESIGN.md "The Screen action", point 8): the key's name, then a choice each.
fn key_parts(
    ui: &mut egui::Ui,
    w: &Words,
    name: &str,
    parts: &[KeyPart],
    targets: &mut Vec<LedTarget>,
    target: impl Fn(KeyPart) -> LedTarget,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(name).color(DARK.faint));
        for &part in parts {
            let t = target(part);
            let [word, hint] = logic::part_words(part);
            if pick(ui, targets.contains(&t), w.get(word, &[]), w.get(hint, &[])) {
                logic::flip_target(targets, t);
            }
        }
    });
}

/// The small read-only canvas of one device: its placed LEDs, its groups (as the profile reads them) as frames.
/// `v.this_key`: a Screen's own key, outlined, picked as "This key". `key`: the one clicked last.
fn board(
    ui: &mut egui::Ui,
    w: &Words,
    c: &LedCanvas,
    v: &LedView,
    targets: &mut Vec<LedTarget>,
    key: &mut Option<DeviceLed>,
) {
    let this_key = v.this_key;
    let placed: Vec<_> = c.spots.iter().filter_map(|s| Some((s, s.at?))).collect();
    if placed.is_empty() {
        ui.label(RichText::new(w.get("leds_action.none_placed", &[])).color(DARK.faint));
        return;
    }
    let (x0, y0) = (
        placed.iter().map(|(_, a)| a.0).min().unwrap_or(0),
        placed.iter().map(|(_, a)| a.1).min().unwrap_or(0),
    );
    let (x1, y1) = (
        placed.iter().map(|(_, a)| a.0).max().unwrap_or(0),
        placed.iter().map(|(_, a)| a.1).max().unwrap_or(0),
    );
    // A row of room above for the groups' names.
    let size = Vec2::new(
        (x1 - x0 + 1) as f32 * CELL + 16.0,
        (y1 - y0 + 1) as f32 * CELL + 30.0,
    );
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
    let center = |at: (i32, i32)| {
        Pos2::new(
            area.left() + 8.0 + (at.0 - x0) as f32 * CELL + CELL / 2.0,
            area.top() + 22.0 + (at.1 - y0) as f32 * CELL + CELL / 2.0,
        )
    };
    let device = c.device;
    // "All LEDs" picked: every LED here is included, as through a group.
    let all = targets.contains(&LedTarget::All);
    let in_group = |id| all || targets.contains(&LedTarget::Group { device, id });
    let mut flip: Option<LedTarget> = None;
    // The groups: a frame around their placed LEDs, the name a click away.
    for g in logic::groups(c) {
        let members: Vec<Pos2> = placed
            .iter()
            .filter(|(s, _)| logic::group_of(c, s.led) == Some(g.id))
            .map(|(_, at)| center(*at))
            .collect();
        let Some(first) = members.first() else {
            continue;
        };
        let frame = members
            .iter()
            .fold(Rect::from_center_size(*first, Vec2::ZERO), |r, p| {
                r.union(Rect::from_center_size(*p, Vec2::ZERO))
            })
            .expand(SQUARE / 2.0 + 4.0);
        let picked = in_group(g.id);
        let stroke = if picked {
            Stroke::new(1.6, ZONE)
        } else {
            Stroke::new(OUTLINE, DARK.faint)
        };
        ui.painter().rect_stroke(
            frame,
            CornerRadius::same(4),
            stroke,
            egui::StrokeKind::Outside,
        );
        let font = crate::theme::font(TextSize::Small);
        let galley = ui.painter().layout_no_wrap(
            g.name.clone(),
            font,
            if picked { ZONE } else { DARK.muted },
        );
        let name = Rect::from_min_size(frame.left_top() - Vec2::new(0.0, 15.0), galley.size());
        ui.painter().galley(name.min, galley, DARK.muted);
        let r = ui
            .interact(
                name.expand(2.0),
                ui.scope_id().with(("led-group", g.id)),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .hint(w.get("leds_action.group_hint", &[("name", &g.name)]));
        if r.clicked() {
            flip = Some(LedTarget::Group { device, id: g.id });
        }
    }
    // The LEDs.
    for (s, at) in &placed {
        let rect = Rect::from_center_size(center(*at), Vec2::splat(SQUARE));
        let led = DeviceLed { device, led: s.led };
        let picked = logic::picked_parts(targets, led, this_key);
        let own = picked.contains(&KeyPart::Background);
        let through = all || logic::group_of(c, s.led).is_some_and(in_group);
        let fill = if own {
            ZONE
        } else if through {
            ZONE.gamma_multiply(0.35)
        } else {
            DARK.line
        };
        ui.painter().rect_filled(rect, CornerRadius::same(3), fill);
        // Its data or its ring only.
        if !own && !picked.is_empty() {
            let edge = Stroke::new(2.0, ZONE);
            let round = CornerRadius::same(3);
            (ui.painter()).rect_stroke(rect, round, edge, egui::StrokeKind::Inside);
        }
        let mut name = s.name.clone().unwrap_or_else(|| s.led.to_string());
        if this_key == Some(led) {
            let edge = Stroke::new(OUTLINE, DARK.text);
            let round = CornerRadius::same(4);
            (ui.painter()).rect_stroke(rect.expand(1.0), round, edge, egui::StrokeKind::Outside);
            let this = w.get("leds_action.this_key", &[]);
            name = format!("{this} ({name})");
        }
        let r = ui
            .interact(
                rect,
                ui.scope_id().with(("led-spot", s.led.to_string())),
                Sense::click(),
            )
            .hint(if through && !own {
                w.get("leds_action.included", &[("name", &name)])
            } else {
                name
            });
        // In a picked group: included, not pickable alone (point 16), unless it's picked alone already.
        // One with only its data or its ring picked shows them first: a second click picks the key.
        if r.clicked() {
            let first = *key != Some(led) && this_key != Some(led);
            *key = Some(led);
            if (own || !through) && !(first && !own && !picked.is_empty()) {
                flip = logic::spot_target(targets, led, KeyPart::Background, this_key);
            }
        }
        if !through || own {
            let _ = r.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    }
    if let Some(t) = flip {
        logic::flip_target(targets, t);
    }
}
