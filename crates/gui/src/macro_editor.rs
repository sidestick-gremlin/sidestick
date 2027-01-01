//! The stack's macro editor (DESIGN.md "The stack editor", point 9; sketch `docs/gui/macro-editor.html`), in the
//! action editors' centered overlay ([`crate::action_editor`]): changes apply at once, Cancel puts it back.
//! Its steps as one tree, in the sketch's look: a tap names its target and how long it's held (faint: the app's
//! default), "LShift, held while:" holds its target while
//! the steps nested under it run, a wait. Kept as the LED presets, PC-wide: the button's own, Load preset, Save as
//! preset, Detach, "Edit for all N buttons" with its own undo, rename, delete. The repeat is the button's, never the
//! preset's ("On Button 5: runs once · repeat…"). Record / Stop and "Use default timings" ([`crate::macro_record`]); "▶ Try it", a dry run lighting each step in its own time ([`crate::macro_try`]). The pure parts:
//! [`crate::macro_steps`].

use std::time::Duration;

use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke};
use sidestick_core::input::{Control, InputRef};
use sidestick_core::level::Level;
use sidestick_core::macros::{Macro, Repeat, RepeatStop, Step, Target, Wait};
use sidestick_core::output::{VJoyButton, VJoyId};
use sidestick_core::preset_store::{PresetId, PresetLink};
use sidestick_core::profile::{Action, ActionKind};
use sidestick_core::stack_edit::{StackAt, StackEdit};
use sidestick_core::times::TimeOf;

use crate::i18n::Words;
use crate::look::TextSize;
use crate::macro_steps::{self as logic, Drop, Undo};
use crate::model::{Command, DeviceTab, MacroPresetLine};
use crate::theme::{self, DARK, Hint, OUTLINE, RADIUS, ZONE, level as level_color};

pub const WIDTH: f32 = 640.0;
/// A step's row height, and the room between the editor's parts.
const ROW: f32 = 28.0;
const GAP: f32 = 12.0;
const LOAD_LIST: f32 = 280.0;
/// A nested list's step in.
const INDENT: f32 = 22.0;

/// What the macro editor remembers between frames (dropped with the window).
#[derive(Debug, Clone, Default)]
pub struct MacroEditState {
    /// The step whose target panel is open (its path: the groups' places from the top, then its own).
    open: Option<Vec<usize>>,
    /// A device button picked by Ctrl + press (as in the conditions editor), for the next frame.
    picked: Option<InputRef>,
    /// The steps as this editor left them last frame: changed under it, its panel closes.
    last: Option<Vec<Step>>,
    /// The steps as they were before the open step's card opened, one just added not in them: what its Cancel puts back.
    before: Vec<Step>,
    /// The open step's card.
    card: crate::target_ui::CardState,
    /// The open step is a key step (its keyboard drawn last frame): only then does the editor widen.
    key_open: bool,
    /// The preset edited for every button: its ID, its name (a rename shows at once), its own undo.
    preset_edit: Option<(PresetId, String, Undo<Macro>)>,
    naming: Option<String>,
    deleting: Option<PresetId>,
    renaming: Option<String>,
    select_name: bool,
    /// Record clicked (O step 3): the keys and device buttons pressed become steps until Stop or Esc.
    recording: Option<crate::macro_record::MacroRecorder>,
    /// "▶ Try it" clicked (O step 4): a dry run lighting each step in its own time, until its end, Stop or Esc.
    trying: Option<crate::macro_try::TryRun>,
    /// Esc stopped a recording or a dry run and is still down: Esc stays ours until it's let go, so its auto-repeat
    /// doesn't close the editor right after.
    esc_held: bool,
    /// The first faint time the user can edit, this frame: the "faint" tip's anchor (DESIGN.md "Faint or own values").
    pub faint_at: Option<egui::Rect>,
}

impl MacroEditState {
    /// A name or a key being typed: Escape is the field's.
    pub fn typing(&self) -> bool {
        self.renaming.is_some()
            || self.naming.is_some()
            || self.open.is_some()
            || self.recording.is_some()
            || self.trying.is_some()
            || self.esc_held
    }

    /// Ctrl + press on a device's button (DESIGN.md "GUI", point 5: one concept, one way): the open step presses it,
    /// or a new tap of it ends the macro. Other inputs do nothing here.
    pub fn pick(&mut self, input: InputRef) {
        if matches!(input.control, Control::Button(_)) {
            self.picked = Some(input);
        }
    }

    pub fn recording(&self) -> bool {
        self.recording.is_some()
    }

    /// A command renamed meanwhile: what the open card's Cancel puts back follows.
    pub fn renamed(&mut self, game: &str, old: &str, new: &str) {
        let mut was = Action::new(ActionKind::Macro {
            steps: Macro::new(std::mem::take(&mut self.before)),
            preset: None,
            was_preset: None,
            repeat: None,
        });
        crate::catalogue::follow_rename(&mut was, game, old, new);
        if let ActionKind::Macro { steps, .. } = was.kind {
            self.before = steps.steps().to_vec();
        }
    }

    /// A key step's keyboard is open and reads the real keys (Off).
    pub fn keys_live(&self) -> bool {
        self.open.is_some() && self.card.key.live()
    }

    /// The open key step's keyboard width (0 with none open, or another kind of step open): the macro editor widens for it.
    pub fn key_width(&self) -> f32 {
        if self.open.is_some() && self.key_open {
            crate::key_editor::width(&self.card.key)
        } else {
            0.0
        }
    }

    pub fn editing_preset(&self) -> bool {
        self.preset_edit.is_some()
    }

    /// Cancel: a preset edited for every button back to how it was.
    pub fn cancel_preset(&mut self) -> Option<Command> {
        let (id, _, undo) = self.preset_edit.as_mut()?;
        let steps = undo.back_to_start()?;
        Some(Command::EditMacroPreset { id: *id, steps })
    }
}

/// What the editor reads from the view.
pub struct MacroView<'a> {
    pub presets: &'a [MacroPresetLine],
    /// The input's words ("Button 5", "zone Forward").
    pub input: String,
    /// The devices a device-button step can press (with their names and buttons).
    pub devices: &'a [DeviceTab],
    /// The input's device: a new device-button step starts on it.
    pub device: sidestick_core::input::DeviceId,
    /// Off: Record is allowed (nothing may reach the game while recording).
    pub off: bool,
    /// The device buttons held now, while recording.
    pub held: Vec<InputRef>,
    /// The profile's add-ons that take commands (P22: only those in it): a step can send one ("Game command").
    pub addons: &'a [crate::model::AddonCommands],
    /// What a wait row can be linked to (IDEAS.md "The waits on the game"): the profile's add-ons' inputs.
    pub wait_addons: &'a [crate::wait_link::WaitAddon],
}

/// Something clicked this frame, done once the steps are written back.
enum Do {
    Load(MacroPresetLine),
    SaveAs(String),
    Detach,
    EditPreset,
}

/// The whole body: the title and the presets, the steps, the repeat line.
#[allow(clippy::too_many_arguments)]
pub fn whole(
    ui: &mut egui::Ui,
    w: &Words,
    v: &MacroView,
    others: &[Action],
    (at, index): (StackAt, usize),
    action: &mut Action,
    sent: &mut Action,
    st: &mut MacroEditState,
    pending: &mut Vec<Command>,
) {
    let ActionKind::Macro {
        steps,
        preset,
        repeat,
        ..
    } = &action.kind
    else {
        return;
    };
    let linked = preset.clone();
    let found = (linked.as_ref()).and_then(|l| v.presets.iter().find(|p| l.is(&p.preset)));
    let mut work: Vec<Step> = steps.steps().to_vec();
    st.faint_at = None;
    if st.esc_held {
        let esc = sidestick_core::keys::Key::Named(sidestick_core::keys::NamedKey::Escape);
        st.esc_held = crate::action_editor::keys_down().contains(&esc);
    }
    if st.recording.is_some() {
        match record(ui, w, v, st) {
            Some(done) => work = done,
            None => return,
        }
    }
    let lit = trying(ui, &work, st);
    // Ctrl+Z or Ctrl+Y, wherever it lands (a field, the preset's undo, the profile's): the open panel closes.
    if ui.input(|i| {
        i.modifiers.command && (i.key_pressed(egui::Key::Z) || i.key_pressed(egui::Key::Y))
    }) {
        st.open = None;
    }
    // The steps changed under the editor (an undo, a redo, the profile followed): the open panel closes, so it never
    // applies its key to another step.
    if st.last.as_ref().is_some_and(|l| *l != work) {
        st.open = None;
        st.trying = None;
    }
    let mut rep = *repeat;
    let mut todo = None;
    header(
        ui,
        w,
        v,
        (others, &*action),
        linked.as_ref(),
        logic::count(&work),
        st,
        &mut todo,
        pending,
    );
    let editable = linked.is_none() || st.preset_edit.is_some();
    // Nothing edited while a dry run plays: its rows are the steps as they were when it started.
    let editable_now = editable && st.trying.is_none();
    // Ctrl + press on a device's button: the open step presses it, else a new tap of it at the end. Not while
    // ▶ Try it plays (else a new row lands beside the old steps still playing).
    if let Some(input) = st.picked.take().filter(|_| editable_now) {
        let open = st.open.clone();
        match open.as_deref().and_then(|p| logic::step_mut(&mut work, p)) {
            Some(Step::Tap { target, .. } | Step::Hold { target, .. }) => {
                *target = Target::Device(input);
            }
            _ => work.push(Step::tap(Target::Device(input))),
        }
    }
    ui.add_space(GAP);
    ui.add_enabled_ui(editable_now, |ui| tree_ui(ui, w, v, &mut work, st, &lit));
    ui.add_space(GAP * 0.5);
    // "Add entry ›", what it presses first: the kinds then each add-on with its catalogue, as the cycle's "Add row ›".
    // "Add wait" beside it, a button of its own. A new step goes at the end, then drags where it belongs (onto a tap:
    // held while).
    // The hint centered on its own line, the buttons below it.
    if editable {
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(w.get("macro_editor.add_step_hint", &[])).color(DARK.faint));
        });
        ui.add_space(GAP * 0.5);
        ui.horizontal(|ui| {
            let new = ui
                .add_enabled_ui(editable_now, |ui| add_entry(ui, w, v))
                .inner;
            if let Some(target) = new {
                let before = work.clone();
                work.push(Step::tap(target));
                // Its card open, to change it at once.
                open_panel(st, vec![work.len() - 1], before);
            }
            let wait = egui::Button::new(w.get("macro_editor.add_wait", &[]));
            if ui.add_enabled(editable_now, wait).clicked() {
                work.push(logic::new_wait());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                timing_buttons(ui, w, v, &mut work, st, true);
            });
        });
    } else {
        // A linked preset: Record and Use default timings there, grayed, saying why; Try it still plays it.
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                timing_buttons(ui, w, v, &mut work, st, false);
            });
        });
    }
    ui.add_space(GAP);
    // The repeat is the button's: grayed while the preset is edited (Ctrl+Z there is the preset's), back with "Done
    // with the preset".
    let editing = st.preset_edit.is_some();
    ui.add_enabled_ui(!editing, |ui| repeat_line(ui, w, v, &mut rep))
        .response
        .disabled_hint(w.get("macro_editor.repeat_while_preset", &[]));
    if let Some((id, _, undo)) = &mut st.preset_edit {
        let before = work.clone();
        preset_undo(
            ui,
            w,
            *id,
            undo,
            &mut work,
            found.map(|p| &p.preset.steps),
            pending,
        );
        // The preset's own undo changed the steps: the open panel closes too.
        if work != before {
            st.open = None;
        }
    }
    // The steps written back on the action (worked out again only when they changed).
    if let ActionKind::Macro { steps, repeat, .. } = &mut action.kind {
        if steps.steps() != work.as_slice() {
            *steps = Macro::new(work.clone());
        }
        *repeat = rep;
    }
    st.last = Some(work.clone());
    if let Some((_, name, _)) = &st.preset_edit {
        // The preset's changes go out as preset edits, never as this button's: the profile only links it, so what was
        // sent takes its steps (and its name, renamed meanwhile: the app renamed every link already). Its repeat is the
        // button's own, though: left out here, a repeat changed meanwhile goes out as this button's edit the usual way
        // (once the mouse is up; Cancel takes it back), never as one edit per frame.
        for a in [&mut *action, &mut *sent] {
            if let ActionKind::Macro {
                preset: Some(l), ..
            } = &mut a.kind
            {
                l.name = name.clone();
            }
        }
        if let (ActionKind::Macro { steps: now, .. }, ActionKind::Macro { steps: was, .. }) =
            (&action.kind, &mut sent.kind)
        {
            *was = now.clone();
        }
    }
    match todo {
        Some(Do::Load(p)) => {
            if let ActionKind::Macro {
                steps,
                preset,
                was_preset,
                ..
            } = &mut action.kind
            {
                *steps = p.preset.steps.clone();
                *preset = Some(PresetLink::of(&p.preset));
                *was_preset = None;
            }
            st.preset_edit = None;
            st.open = None;
        }
        Some(Do::SaveAs(name)) => {
            // The steps as they are now first (the preset is made from the profile's action), then the preset.
            if action != sent {
                pending.push(Command::StackEdit {
                    at,
                    edit: StackEdit::Replace(index, Box::new(action.clone())),
                });
            }
            let id = sidestick_core::preset_store::new_id();
            pending.push(Command::SaveMacroPreset {
                at,
                index,
                id,
                name: name.trim().to_string(),
            });
            if let ActionKind::Macro { preset, .. } = &mut action.kind {
                *preset = Some(PresetLink {
                    id: Some(id),
                    name: name.trim().to_string(),
                });
            }
            *sent = action.clone();
        }
        Some(Do::Detach) => {
            if let ActionKind::Macro { preset, .. } = &mut action.kind {
                *preset = None;
            }
            st.preset_edit = None;
        }
        Some(Do::EditPreset) => {
            if let Some(p) = found {
                st.preset_edit = Some((
                    p.preset.id,
                    p.preset.name.clone(),
                    Undo::start(Macro::new(work)),
                ));
            }
        }
        None => {}
    }
}

/// The title, Load preset and Save as preset; a linked button's line ("Gear down · used by 2 buttons", Detach, Edit for
/// all N buttons, Rename); the name being typed; the ✕'s question.
#[allow(clippy::too_many_arguments)]
fn header(
    ui: &mut egui::Ui,
    w: &Words,
    v: &MacroView,
    (others, action): (&[Action], &Action),
    linked: Option<&PresetLink>,
    count: usize,
    st: &mut MacroEditState,
    todo: &mut Option<Do>,
    pending: &mut Vec<Command>,
) {
    ui.horizontal(|ui| {
        let found = linked.and_then(|l| v.presets.iter().find(|p| l.is(&p.preset)));
        let title = match (linked, found) {
            (_, Some(p)) => w.get("macro_editor.title_preset", &[("name", &p.preset.name)]),
            (Some(l), None) => w.get("macro_editor.title_preset", &[("name", &l.name)]),
            (None, None) => w.get("macro_editor.title_own", &[("input", &v.input)]),
        };
        ui.label(RichText::new(title).strong());
        ui.label(RichText::new(w.count("macro_editor.steps", count, &[])).color(DARK.faint));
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
                        let used = w.count("leds_action.used_by", p.used_by, &[]);
                        // Already on another action of this stack: the same action twice.
                        let taken = sidestick_core::preset_store::taken_in(
                            others,
                            action,
                            &PresetLink::of(&p.preset),
                        );
                        // The whole line loads it, ✕ deletes it: `theme::list_row`.
                        let line = crate::theme::list_row(
                            ui,
                            p.preset.id,
                            LOAD_LIST,
                            false,
                            !taken,
                            |ui| {
                                let name = RichText::new(format!("{} · {used}", p.preset.name));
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
                                        .hint(w.get("leds_action.delete_preset_hint", &[]))
                                        .clicked()
                                        {
                                            st.deleting = Some(p.preset.id);
                                            ui.close();
                                        }
                                    },
                                );
                            },
                        );
                        let line = match taken {
                            true => line.hint(w.get("device.axis_editor.preset_taken", &[])),
                            false => {
                                crate::theme::used_hint(line, crate::used_list::list(w, &p.uses))
                            }
                        };
                        if line.clicked() {
                            *todo = Some(Do::Load(p.clone()));
                            st.naming = None;
                            ui.close();
                        }
                    }
                })
                .response
                .disabled_hint(w.get("macro_editor.no_presets", &[]));
            });
        });
    });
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
    let used = found.map_or(0, |p| p.used_by);
    ui.horizontal(|ui| {
        let key = if st.preset_edit.is_some() {
            "device.axis_editor.editing_preset"
        } else {
            "device.axis_editor.linked"
        };
        ui.label(RichText::new(w.get(key, &[("name", name)])).color(DARK.faint));
        if found.is_some() {
            let text = w.count("leds_action.used_by", used, &[]);
            crate::theme::used_label(
                ui,
                RichText::new(text).color(level_color(Level::Green)),
                crate::used_list::list(w, found.map_or(&[][..], |p| p.uses.as_slice())),
            );
        } else {
            // Missing: its button does nothing, orange (not a no-go).
            let text = w.get("macro_editor.missing", &[]);
            ui.add(crate::theme::Signed::new(Level::Orange, text));
        }
        // A missing preset has no steps to keep: Detach grayed, Load preset is the way out.
        if ui
            .add_enabled(
                found.is_some(),
                egui::Button::new(w.get("leds_action.detach", &[])),
            )
            .hint(w.get("leds_action.detach_hint", &[]))
            .disabled_hint(w.get("macro_editor.detach_missing", &[]))
            .clicked()
        {
            *todo = Some(Do::Detach);
        }
        if st.preset_edit.is_none()
            && found.is_some()
            && ui
                .button(w.count("leds_action.edit_preset", used, &[]))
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
        // Out of "Edit for all", the editor staying open. Its changes are on the preset already.
        if st.preset_edit.is_some()
            && ui
                .button(w.get("macro_editor.done_preset", &[]))
                .hint(w.get("macro_editor.done_preset_hint", &[]))
                .clicked()
        {
            st.preset_edit = None;
            st.renaming = None;
        }
    });
    if let Some(p) = found {
        rename(ui, w, v, p.preset.id, name, st, pending);
    }
}

/// A name for a new preset (`own` None) or the new name of the preset `own`: not empty, no other macro preset's (case
/// aside).
fn name_free(presets: &[MacroPresetLine], name: &str, own: Option<PresetId>) -> bool {
    let others = (presets.iter())
        .filter(|p| Some(p.preset.id) != own)
        .map(|p| p.preset.name.as_str());
    sidestick_core::name_free(name, others)
}

/// The preset's new name while it's typed: OK or Enter renames it everywhere, Escape leaves it.
fn rename(
    ui: &mut egui::Ui,
    w: &Words,
    v: &MacroView,
    id: PresetId,
    old: &str,
    st: &mut MacroEditState,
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
            pending.push(Command::RenameMacroPreset {
                id,
                new: new.clone(),
            });
            if let Some((_, name, _)) = &mut st.preset_edit {
                *name = new;
            }
        }
        st.renaming = None;
    } else if escape {
        st.renaming = None;
    }
}

/// The ✕'s question: how many buttons, in how many profiles; each keeps its steps as its own copy. This button, if
/// linked to it, is detached here at once, so the editor never sends the link back.
#[allow(clippy::too_many_arguments)]
fn confirm_delete(
    ui: &mut egui::Ui,
    w: &Words,
    v: &MacroView,
    id: PresetId,
    linked: Option<&PresetLink>,
    st: &mut MacroEditState,
    todo: &mut Option<Do>,
    pending: &mut Vec<Command>,
) {
    let Some(line) = v.presets.iter().find(|p| p.preset.id == id) else {
        st.deleting = None;
        return;
    };
    let (name, used, profiles) = (line.preset.name.as_str(), line.used_by, line.profiles);
    // Nothing in game changes: yellow, a question.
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
                    "macro_editor.delete_effect",
                    &[
                        ("buttons", &w.count("leds_action.buttons", used, &[])),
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
                    pending.push(Command::DeleteMacroPreset(id));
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
    id: PresetId,
    undo: &mut Undo<Macro>,
    work: &mut Vec<Step>,
    file: Option<&Macro>,
    pending: &mut Vec<Command>,
) {
    let (back, ahead) = ui.input_mut(|i| {
        let redo = i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y)
            || i.consume_key(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::Z,
            );
        (i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z), redo)
    });
    let held = ui.input(|i| i.pointer.any_down());
    let mut now = Macro::new(work.clone());
    let sent = if back {
        undo.undo(&mut now)
    } else if ahead {
        undo.redo(&mut now)
    } else if !held {
        undo.changed(&now, file)
    } else {
        None
    };
    if back || ahead {
        *work = now.steps().to_vec();
    }
    pending.extend(sent.map(|steps| Command::EditMacroPreset { id, steps }));
    ui.add_space(4.0);
    ui.label(RichText::new(w.get("leds_action.preset_undo", &[])).color(DARK.faint));
}

/// A row dragged: its step's path.
#[derive(Debug, Clone)]
struct Dragged(Vec<usize>);

/// What a row asked this frame, done once every row is drawn.
enum RowDo {
    Move(Vec<usize>, Drop),
    Delete(Vec<usize>),
    Toggle(Vec<usize>),
}

/// Record, "Use default timings" (O step 3) and "▶ Try it" (O step 4), laid right to left as the sketch reads them left
/// to right: Try it at the right (Stop in its place while it plays), "Use default timings", then Record (Stop in its
/// place while recording). `editable`: not a linked preset (Record and Use default timings grayed, saying why).
fn timing_buttons(
    ui: &mut egui::Ui,
    w: &Words,
    v: &MacroView,
    work: &mut Vec<Step>,
    st: &mut MacroEditState,
    editable: bool,
) {
    let playing = st.trying.is_some();
    if playing {
        let stop =
            egui::Button::new(w.get("macro_editor.stop", &[])).stroke(Stroke::new(OUTLINE, ZONE));
        if ui
            .add(stop)
            .hint(w.get("macro_editor.try_stop_hint", &[]))
            .clicked()
        {
            st.trying = None;
        }
    } else if ui
        .add_enabled(
            !work.is_empty(),
            egui::Button::new(w.get("macro_editor.try", &[])),
        )
        .hint(w.get("macro_editor.try_hint", &[]))
        .disabled_hint(w.get("macro_editor.try_empty", &[]))
        .clicked()
    {
        st.open = None;
        let now = Duration::from_secs_f64(ui.input(|i| i.time));
        st.trying = Some(crate::macro_try::TryRun::new(
            work,
            now,
            &crate::default_times::now(),
        ));
    }
    let preset_hint = |hint: &str| {
        if editable {
            w.get(hint, &[])
        } else {
            w.get("macro_editor.record_preset", &[])
        }
    };
    let own = sidestick_core::macros::has_own_timings(work);
    if ui
        .add_enabled(
            editable && own && !playing,
            egui::Button::new(w.get("macro_editor.default_timings", &[])),
        )
        .hint(w.get("macro_editor.default_timings_hint", &[]))
        .disabled_hint(preset_hint("macro_editor.default_timings_hint"))
        .clicked()
    {
        *work = sidestick_core::macros::default_timings(work);
        st.open = None;
    }
    let record = (
        theme::sign_atom(crate::look::RECORD, level_color(Level::Red), TextSize::Body),
        w.get("macro_editor.record", &[]),
    );
    let r = ui
        .add_enabled(editable && v.off && !playing, egui::Button::new(record))
        .hint(w.get("macro_editor.record_hint", &[]))
        .disabled_hint(if playing {
            w.get("macro_editor.record_trying", &[])
        } else {
            preset_hint("macro_editor.record_off_only")
        });
    if r.clicked() {
        st.open = None;
        let down = crate::macro_record::targets_down(&crate::action_editor::keys_down(), &v.held);
        st.recording = Some(crate::macro_record::MacroRecorder::new(work.clone(), down));
    }
}

/// While recording (sketch view 2): "● Recording · press keys or device buttons", the steps as they come, Stop in
/// Record's place. The steps once it stops (Stop, Esc, our window no longer in front: what it reads is only ours while
/// in front), written back as any edit; None while it goes on (nothing written meanwhile, so no edit per frame).
fn record(
    ui: &mut egui::Ui,
    w: &Words,
    v: &MacroView,
    st: &mut MacroEditState,
) -> Option<Vec<Step>> {
    use sidestick_core::keys::{Key, NamedKey};
    let now = Duration::from_secs_f64(ui.input(|i| i.time));
    let keys = crate::action_editor::keys_down();
    let pressed = |k: NamedKey| keys.contains(&Key::Named(k));
    // Alt+F4 would quit (Off) or ask the quit question (On): not while recording (the tray's Quit still closes it).
    if (pressed(NamedKey::LAlt) || pressed(NamedKey::RAlt))
        && ui.input(|i| i.viewport().close_requested())
    {
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::CancelClose);
    }
    // Ctrl + press is recorded as Ctrl and that button, not picked.
    st.picked = None;
    st.open = None;
    // Our window no longer in front (Alt+Tab out), or the app switched On meanwhile (mapped buttons would send real
    // keys, read back as steps): it stops with this frame unread and the presses still down dropped, not let go, so
    // Alt+Tab records nothing.
    let lost = !ui.input(|i| i.focused) || !v.off;
    let mut stop = pressed(NamedKey::Escape) || lost;
    st.esc_held = pressed(NamedKey::Escape);
    let rec = st.recording.as_mut()?;
    if lost {
        rec.drop_open();
    } else {
        rec.update(crate::macro_record::targets_down(&keys, &v.held), now);
    }
    let mut shown = rec.steps(now);
    let red = level_color(Level::Red);
    ui.horizontal(|ui| {
        theme::sign_px(
            ui,
            &crate::look::RECORD,
            red,
            crate::look::sign_px(TextSize::Body.px()),
        );
        ui.label(RichText::new(w.get("macro_editor.recording", &[])).strong());
        ui.label(RichText::new(w.get("macro_editor.recording_hint", &[])).color(DARK.faint));
    });
    ui.add_space(GAP);
    ui.add_enabled_ui(false, |ui| tree_ui(ui, w, v, &mut shown, st, &[]));
    ui.add_space(GAP * 0.5);
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_enabled(false, egui::Button::new(w.get("macro_editor.try", &[])));
            ui.add_enabled(
                false,
                egui::Button::new(w.get("macro_editor.default_timings", &[])),
            );
            let stop_button = egui::Button::new(w.get("macro_editor.stop", &[]))
                .stroke(Stroke::new(OUTLINE, red));
            if ui
                .add(stop_button)
                .hint(w.get("macro_editor.stop_hint", &[]))
                .clicked()
            {
                stop = true;
            }
        });
    });
    // Each frame while recording: the keys are read as they go.
    ui.ctx().request_repaint();
    if !stop {
        return None;
    }
    st.recording = None;
    Some(shown)
}

/// While "▶ Try it" plays: the rows lit now (a step and the groups around it), nothing sent anywhere. Its end, Stop
/// (in Try it's place) or Esc ends it; it plays the same while On (it sends nothing). Empty when not playing.
fn trying(ui: &egui::Ui, work: &[Step], st: &mut MacroEditState) -> Vec<Vec<usize>> {
    let Some(run) = &st.trying else {
        return Vec::new();
    };
    let now = Duration::from_secs_f64(ui.input(|i| i.time));
    let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
    if run.over(now) || work.is_empty() || esc {
        st.trying = None;
        st.esc_held = esc;
        return Vec::new();
    }
    // Each frame while it plays: the rows light in their own time.
    ui.ctx().request_repaint();
    run.lit(now)
}

/// The steps as one tree, in the sketch's look: a thin line above and below, each step a plain row lit under the
/// pointer, a group's steps right under it, stepped in behind a thin line. A row drags before or after another, into a
/// group (dropped on its middle) or to the end; its ✎ and 🗑 show on hover; right-click: Move up, Move down, Delete.
fn tree_ui(
    ui: &mut egui::Ui,
    w: &Words,
    v: &MacroView,
    work: &mut Vec<Step>,
    st: &mut MacroEditState,
    lit: &[Vec<usize>],
) {
    let editable = ui.is_enabled();
    let rows = logic::rows(work);
    let mut todo = None;
    let mut cancel = false;
    let width = ui.available_width();
    line(ui, width);
    for path in &rows {
        let on = lit.contains(path);
        row_ui(ui, w, v, work, path, (editable, on), st, &mut todo);
        if st.open.as_ref() == Some(path)
            && let Some(Step::Tap { target, .. } | Step::Hold { target, .. }) =
                logic::step_mut(work, path)
        {
            // Its own card, the cycle's row's.
            st.key_open = matches!(target, Target::Key(_));
            let around = crate::target_ui::Around {
                addons: v.addons,
                devices: v.devices,
                off: v.off,
                what: crate::catalogue_ui::For::MacroStep,
            };
            let title = crate::target_ui::title(w, v.addons, target);
            let id = "macro-step-card";
            use crate::target_ui::Answer;
            let answer =
                crate::target_ui::card(ui.ctx(), id, w, title, &around, target, &mut st.card);
            if answer != Answer::Open {
                st.open = None;
                cancel = answer == Answer::Cancel;
            }
        }
    }
    if cancel {
        *work = std::mem::take(&mut st.before);
    }
    // Below the last row: a drop there lands at the macro's end, out of every group.
    let (rect, end) = ui.allocate_exact_size(egui::vec2(width, 10.0), egui::Sense::hover());
    if end.dnd_hover_payload::<Dragged>().is_some() {
        ui.painter()
            .hline(rect.x_range(), rect.top() + 2.0, Stroke::new(2.0, ZONE));
    }
    if let Some(d) = end.dnd_release_payload::<Dragged>() {
        todo = Some(RowDo::Move(d.0.clone(), Drop::End));
    }
    line(ui, width);
    match todo {
        Some(RowDo::Move(from, to)) => {
            if logic::move_to(work, &from, &to) {
                st.open = None;
            }
        }
        Some(RowDo::Delete(path)) => {
            if logic::remove(work, &path) {
                st.open = None;
            }
        }
        Some(RowDo::Toggle(path)) => {
            if st.open.as_ref() == Some(&path) {
                st.open = None;
            } else if logic::step_mut(work, &path).is_some() {
                open_panel(st, path, work.clone());
            }
        }
        None => {}
    }
}

/// The list's thin line, above and below.
fn line(ui: &mut egui::Ui, width: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(OUTLINE * 0.5, DARK.line),
    );
}

/// One step's row: its kind, then a tap's target and time, a group's "LShift, held while:", a wait's length; ✎ and 🗑
/// on hover. Its background takes the drag before the row's own buttons are laid on it (last frame's place), so a chip
/// or a value still takes its own clicks.
#[allow(clippy::too_many_arguments)]
fn row_ui(
    ui: &mut egui::Ui,
    w: &Words,
    v: &MacroView,
    work: &mut Vec<Step>,
    path: &[usize],
    (editable, lit): (bool, bool),
    st: &mut MacroEditState,
    todo: &mut Option<RowDo>,
) {
    let _ = &st;
    let id = egui::Id::unique(("macro-row", path.to_vec()));
    let last: Option<egui::Rect> = ui.data(|d| d.get_temp(id));
    let sense = if editable {
        egui::Sense::click_and_drag()
    } else {
        egui::Sense::hover()
    };
    let bg = last.map(|r| ui.interact(r, id, sense));
    let hovered = last.is_some_and(|r| ui.rect_contains_pointer(r))
        || bg.as_ref().is_some_and(|b| b.dragged());
    if let (true, Some(r)) = (hovered && editable, last) {
        ui.painter()
            .rect_filled(r, CornerRadius::same(4), Color32::from_white_alpha(14));
    }
    // "▶ Try it" playing: this step (or a group around it) runs now.
    if let (true, Some(r)) = (lit, last) {
        ui.painter()
            .rect_filled(r, CornerRadius::same(4), ZONE.linear_multiply(0.25));
    }
    let depth = path.len() - 1;
    let Some(step) = logic::step_mut(work, path) else {
        return;
    };
    let is_wait = matches!(step, Step::Wait(_));
    // A step dropped into a top-level tap or group is held while (one level).
    let holds = depth == 0 && !is_wait;
    // A group with steps: a drop on its lower part lands first in it, where the line shows.
    let first_inside = matches!(step, Step::Hold { steps, .. } if !steps.is_empty()).then(|| {
        let mut p = path.to_vec();
        p.push(0);
        p
    });
    let row = ui
        .horizontal(|ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(ROW);
            ui.add_space(depth as f32 * INDENT + 6.0);
            ui.label(RichText::new(icon_of(step)).color(DARK.muted));
            match step {
                Step::Tap { target, hold } => {
                    if chip(ui, w, &target_words(w, v, target)) {
                        *todo = Some(RowDo::Toggle(path.to_vec()));
                    }
                    if let Target::Game(c, act) = &*target {
                        crate::value_ui::step_words(ui, w, v.addons, c, *act);
                    }
                    // Its time right after its target, at the left: only the icons go right.
                    let faint = hold_value(ui, w, hold);
                    if editable && st.faint_at.is_none() {
                        st.faint_at = faint;
                    }
                }
                Step::Hold { target, .. } => {
                    let words = w.get(
                        "macro_editor.held_while",
                        &[("target", &target_words(w, v, target))],
                    );
                    if chip(ui, w, &words) {
                        *todo = Some(RowDo::Toggle(path.to_vec()));
                    }
                    if let Target::Game(c, act) = &*target {
                        crate::value_ui::step_words(ui, w, v.addons, c, *act);
                    }
                }
                Step::Wait(wait) => {
                    // Linked to the game (IDEAS.md "The waits on the game"): "until Gear is down or 3000 ms", in a group "held
                    // until" (the second review, point 7: the user's choice made visible).
                    match &wait.until {
                        Some(u) => {
                            let key = if depth > 0 {
                                "macro_editor.held_until"
                            } else {
                                "macro_editor.until"
                            };
                            let what = crate::wait_link::words(w, u, v.wait_addons);
                            ui.label(RichText::new(w.get(key, &[("what", &what)])))
                                .hint(w.get("wait_link.linked_hint", &[]));
                        }
                        None => {
                            ui.label(RichText::new(w.get("macro_editor.wait", &[])));
                        }
                    }
                    wait_value(ui, w, wait);
                    if editable && crate::wait_link_ui::link(ui, w, v.wait_addons, &mut wait.until)
                    {
                        wait.recorded = false;
                    }
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let show = hovered && editable;
                let icon = |glyph: &str| {
                    egui::Button::new(RichText::new(glyph).color(DARK.muted))
                        .frame_when_inactive(false)
                };
                if ui
                    .add_visible(show, icon("🗑"))
                    .hint(w.get("macro_editor.delete_hint", &[]))
                    .clicked()
                {
                    *todo = Some(RowDo::Delete(path.to_vec()));
                }
                if ui
                    .add_visible(show && !is_wait, icon("✎"))
                    .hint(w.get("macro_editor.edit_hint", &[]))
                    .clicked()
                {
                    *todo = Some(RowDo::Toggle(path.to_vec()));
                }
            });
        })
        .response;
    let rect = row.rect;
    ui.data_mut(|d| d.insert_temp(id, rect));
    // A group's steps stepped in behind a thin line, one per level.
    for k in 0..depth {
        let x = rect.left() + 12.0 + k as f32 * INDENT;
        ui.painter()
            .vline(x, rect.y_range(), Stroke::new(OUTLINE * 0.5, DARK.faint));
    }
    let Some(bg) = bg.filter(|_| editable) else {
        return;
    };
    let bg = bg.hint(w.get("steps.handle_hint", &[]));
    bg.dnd_set_drag_payload(Dragged(path.to_vec()));
    if bg.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    } else if bg.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    let (i, parent) = (path[depth], &path[..depth]);
    bg.context_menu(|ui| {
        if ui
            .add_enabled(i > 0, egui::Button::new(w.get("steps.up", &[])))
            .clicked()
        {
            let mut before = parent.to_vec();
            before.push(i - 1);
            *todo = Some(RowDo::Move(path.to_vec(), Drop::Before(before)));
        }
        if ui.button(w.get("steps.down", &[])).clicked() {
            let mut next = parent.to_vec();
            next.push(i + 1);
            *todo = Some(RowDo::Move(path.to_vec(), Drop::After(next)));
        }
        if ui.button(w.get("steps.delete", &[])).clicked() {
            *todo = Some(RowDo::Delete(path.to_vec()));
        }
    });
    // A row dragged over this one: before it (its upper part), after it (its lower part), into it (a top-level tap's or
    // group's middle). Shown only where the move is allowed (tried on a copy: a few steps, while dragging only).
    let drop = drop_at(ui, rect, path, holds, first_inside);
    let fits = |d: &Dragged| logic::move_to(&mut work.clone(), &d.0, &drop);
    if bg.dnd_hover_payload::<Dragged>().is_some_and(|d| fits(&d)) {
        let left = rect.left() + depth as f32 * INDENT;
        let painter = ui.painter();
        match &drop {
            Drop::Before(p) if p.as_slice() == path => {
                painter.hline(left..=rect.right(), rect.top(), Stroke::new(2.0, ZONE));
            }
            // First in this group: under its line, one step in.
            Drop::Before(_) => {
                let inside = left + INDENT;
                painter.hline(inside..=rect.right(), rect.bottom(), Stroke::new(2.0, ZONE));
            }
            Drop::After(_) => {
                painter.hline(left..=rect.right(), rect.bottom(), Stroke::new(2.0, ZONE));
            }
            _ => {
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(4),
                    Stroke::new(1.5, ZONE),
                    egui::StrokeKind::Inside,
                );
            }
        }
    }
    if let Some(d) = bg.dnd_release_payload::<Dragged>().filter(|d| fits(d)) {
        *todo = Some(RowDo::Move(d.0.clone(), drop));
    }
}

/// Where a drop on this row lands, by the pointer's height on it: its middle holds it (`holds`: a top-level tap or group),
/// its lower part puts it after the row, or first in the group (`first_inside`: a group's first step).
fn drop_at(
    ui: &egui::Ui,
    rect: egui::Rect,
    path: &[usize],
    holds: bool,
    first_inside: Option<Vec<usize>>,
) -> Drop {
    let y = ui
        .ctx()
        .pointer_interact_pos()
        .map_or(rect.center().y, |p| p.y);
    let part = (y - rect.top()) / rect.height().max(1.0);
    if holds && (0.3..0.7).contains(&part) {
        Drop::Into(path.to_vec())
    } else if part < 0.5 {
        Drop::Before(path.to_vec())
    } else if let Some(first) = first_inside {
        Drop::Before(first)
    } else {
        Drop::After(path.to_vec())
    }
}

/// A step's target as a chip: true when clicked (its panel opens or closes).
fn chip(ui: &mut egui::Ui, w: &Words, words: &str) -> bool {
    ui.add(egui::Button::new(RichText::new(words)).frame_when_inactive(false))
        .hint(w.get("macro_editor.target_hint", &[]))
        .clicked()
}

fn icon_of(step: &Step) -> &'static str {
    match step {
        Step::Wait(_) => "⏱",
        Step::Tap { target, .. } | Step::Hold { target, .. } => match target {
            Target::Key(_) => "⌨",
            Target::Mouse(_) => "🖱",
            Target::VJoy(_) => "▣",
            Target::Device(_) => "◎",
            Target::Game(..) => "➚",
        },
    }
}

/// A step's panel opens; a key step's key editor starts afresh, its pick from the step's keys.
fn open_panel(st: &mut MacroEditState, here: Vec<usize>, before: Vec<Step>) {
    st.before = before;
    st.card.reset();
    st.open = Some(here);
}

/// A wait's length; linked to the game, its fallback.
fn wait_value(ui: &mut egui::Ui, w: &Words, wait: &mut Wait) {
    let before = wait.length;
    let r = crate::time_box::show(ui, w, &mut wait.length, TimeOf::MacroWait);
    // A recorded wait says so (O step 3): changed by hand, it's the user's and stays through "Use default timings".
    if wait.recorded {
        r.hint(w.get("macro_editor.recorded_wait_hint", &[]));
    }
    if wait.length != before {
        wait.recorded = false;
    }
}

/// A tap's time: faint while it follows the app's default; typed, the step's own; right-click: Back to default (DESIGN.md
/// "Faint or own values"). Its place while faint (the "faint" tip's anchor).
fn hold_value(ui: &mut egui::Ui, w: &Words, hold: &mut Option<Duration>) -> Option<egui::Rect> {
    let faint = hold.is_none();
    let r = crate::time_box::show(ui, w, hold, TimeOf::MacroTap);
    faint.then_some(r.rect)
}

/// A target in words: "G", "Mouse right", "vJoy 1 button 3", "RIGHT VPC Stick WarBRD › Button 12".
fn target_words(w: &Words, v: &MacroView, t: &Target) -> String {
    match t {
        Target::Game(c, _) => crate::value_ui::command_words(v.addons, c),
        Target::Key(k) => k.to_string(),
        Target::Mouse(b) => crate::describe::mouse(w, *b),
        Target::VJoy(b) => crate::describe::target(w, &crate::model::Target::VJoyButton(*b)),
        Target::Device(input) => {
            let device = (v.devices.iter())
                .find(|d| d.id == input.device)
                .map_or_else(
                    || w.get("macro_editor.device_gone", &[]),
                    |d| d.label.clone(),
                );
            w.get(
                "macro_editor.device_button",
                &[
                    ("device", &device),
                    ("button", &crate::describe::input(w, input.control)),
                ],
            )
        }
    }
}

/// "Add entry ›": what the new step presses, to change at once.
fn add_entry(ui: &mut egui::Ui, w: &Words, v: &MacroView) -> Option<Target> {
    use crate::catalogue_ui::For;
    use crate::target_form::{self as form, Kind};
    use crate::target_ui::{Picked, list};
    const KINDS: [Kind; 4] = [Kind::Key, Kind::Mouse, Kind::VJoy, Kind::Device];
    let word = w.get("macro_editor.add_entry", &[]);
    let picked = ui
        .menu_button(word, |ui| {
            list(ui, w, &KINDS, |_| (), v.addons, For::MacroStep)
        })
        .inner??;
    Some(match picked {
        Picked::Kind(Kind::Key) => form::new_key(),
        Picked::Kind(Kind::Mouse) => form::new_mouse(),
        Picked::Kind(Kind::VJoy) => Target::VJoy(VJoyButton {
            device: VJoyId(1),
            button: 1,
        }),
        Picked::Kind(Kind::Device) => Target::Device(InputRef {
            device: v.device,
            control: Control::Button(1),
        }),
        Picked::Command(c) => {
            let addon = v.addons.iter().find(|a| a.signature == c.game);
            let act = addon.map_or_else(Default::default, |a| a.first_step(&c));
            Target::Game(c, act)
        }
    })
}

/// "On Button 5: runs once", or its repeat: every N ms, until pressed again, while held, or N times. The button's own,
/// never the preset's: editable while linked too.
fn repeat_line(ui: &mut egui::Ui, w: &Words, v: &MacroView, repeat: &mut Option<Repeat>) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(w.get("macro_editor.on", &[("input", &v.input)])).color(DARK.muted));
        let mut on = repeat.is_some();
        ui.selectable_value(
            &mut on,
            false,
            RichText::new(w.get("macro_editor.runs_once", &[])),
        );
        ui.selectable_value(
            &mut on,
            true,
            RichText::new(w.get("macro_editor.repeats", &[])),
        )
        .hint(w.get("macro_editor.repeat_hint", &[]));
        if on != repeat.is_some() {
            *repeat = on.then_some(Repeat {
                every: None,
                stop: RepeatStop::Toggle,
            });
        }
    });
    let Some(r) = repeat else {
        return;
    };
    ui.horizontal_wrapped(|ui| {
        ui.add_space(12.0);
        ui.label(RichText::new(w.get("macro_editor.every", &[])).color(DARK.faint));
        crate::time_box::show(ui, w, &mut r.every, TimeOf::MacroRepeat);
        let mut runs = match r.stop {
            RepeatStop::Runs(n) => n,
            _ => 3,
        };
        let mut stop = std::mem::discriminant(&r.stop);
        let toggle = std::mem::discriminant(&RepeatStop::Toggle);
        let held = std::mem::discriminant(&RepeatStop::Held);
        let counted = std::mem::discriminant(&RepeatStop::Runs(0));
        ui.selectable_value(
            &mut stop,
            toggle,
            RichText::new(w.get("macro_editor.until_pressed", &[])),
        );
        ui.selectable_value(
            &mut stop,
            held,
            RichText::new(w.get("macro_editor.while_held", &[])),
        );
        ui.selectable_value(
            &mut stop,
            counted,
            RichText::new(w.get("macro_editor.times", &[])),
        );
        if stop == counted {
            ui.add(
                egui::DragValue::new(&mut runs)
                    .range(1..=1000)
                    .clamp_existing_to_range(false),
            );
        }
        r.stop = if stop == toggle {
            RepeatStop::Toggle
        } else if stop == held {
            RepeatStop::Held
        } else {
            RepeatStop::Runs(runs)
        };
    });
}
