//! The editors of a stack's actions (DESIGN.md "The stack editor", points 2 and 4): a vJoy button, a key, a
//! mouse button, a mode switch, an axis's curve (its body in [`crate::axis_editor`]). An overlay centered in the GUI, the rest darkened but the line being edited.
//! **Changes apply at once** (each one an edit, Ctrl+Z undoes it); "Done" closes, "Cancel" puts back what it was
//! when opened; a click outside closes nothing. Same for the axis editor (point 4).

use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, Pos2, RichText, Stroke};
use sidestick_core::button::{ButtonSetup, Press, Pulse, PulseOn};
use sidestick_core::keys::MouseButton;
use sidestick_core::modifier::Modifier;
use sidestick_core::output::{VJOY_MAX_BUTTONS, VJoyId};
use sidestick_core::profile::{Action, ActionKind, ModeId, Switch};
use sidestick_core::stack_edit::{NewStyle, StackAt, StackEdit};

use crate::axis_editor::{self, AxisState};
use crate::describe;
use crate::i18n::Words;
use crate::model::{Command, ModeLine, PresetLine};
use crate::theme::{DARK, Hint, OUTLINE, RADIUS, YELLOW};

const WIDTH: f32 = 420.0;

/// An editor open on one action.
#[derive(Debug, Clone)]
pub struct Editor {
    pub at: StackAt,
    pub index: usize,
    /// The stack's other actions, as the view shows them (each frame): Load preset grays a preset one of them already has
    /// on this output (never the same action twice in one stack).
    pub others: Vec<Action>,
    /// The add-ons that take commands, as the view has them (each frame): a game command's list (output to the game).
    pub addons: std::sync::Arc<Vec<crate::model::AddonCommands>>,
    /// The game axes the profile drives, by the add-on's keys (each frame): a value's editor says an axis has it too.
    pub driven: Vec<sidestick_core::game::command::GameAxis>,
    /// The Range its axis's calibration gives a plain mapping (each frame).
    pub range_followed: Option<sidestick_core::axis::AxisRange>,
    /// Its calibration says where it rests: Range's hints then don't.
    pub rest_calibrated: bool,
    /// A value's numbers while another choice is looked at.
    value: crate::value_form::Kept,
    action: Action,
    /// The action as last sent: a change goes out once the mouse is up (a dragged number is one edit, not
    /// one per frame and one file save each).
    sent: Action,
    /// The key editor (a key press): its pick, its keyboard, the real keys.
    key: crate::key_editor::KeyEditState,
    /// The app is Off (each frame): the real keys light the key editor.
    pub off: bool,
    /// Just added (its kind, as in `settings.toml`): "Set as default" shows.
    fresh: Option<&'static str>,
    as_default: bool,
    axis: AxisState,
    /// Commands to send after this frame's own edit (a preset saved once the setup is sent).
    pending: Vec<Command>,
    /// Since when its last change is on its way (until the view shows it): meanwhile it doesn't follow the view.
    waiting: Option<std::time::Instant>,
    /// The action as it was when the editor opened: what Cancel puts back.
    original: Action,
    /// "Conditions (n)" clicked (task K): the device view opens the conditions editor over this one.
    pub conditions_asked: bool,
    /// Opened on an action just added: Cancel removes it.
    added: bool,
    /// Cancel was clicked: its edit goes as a Restore, the link to a shared condition put back as it was too.
    restoring: bool,
    /// The LED action's editor (point 16).
    led: crate::led_action_editor::LedEditState,
    /// The macro's editor (point 9).
    mac: crate::macro_editor::MacroEditState,
    /// The cycle's editor (DESIGN.md "The cycle").
    cyc: crate::cycle_editor::CycleEditState,
    /// "Set an axis to…" (DESIGN.md "Set an axis").
    set: crate::set_axis_form::SetAxisState,
    /// The saturation's window, the trim's too (DESIGN.md "Saturation", "Trim").
    sat: crate::saturation_form::SaturationState,
    /// The Screen's window (DESIGN.md "The Screen action").
    scr: crate::screen_form::ScreenState,
    /// Where the Screen is in its stack, and where the view still has it.
    place: crate::key_lights::Place,
    in_view: (StackAt, usize),
}

impl Editor {
    pub fn new(at: StackAt, index: usize, action: Action) -> Self {
        let sent = action.clone();
        // A copy left by a deleted preset: opening its editor is the user seeing it, so its orange line goes.
        // The edit goes out like any change (the action differs from what was sent).
        let mut action = action;
        action.was_preset = None;
        if let ActionKind::Led { was_preset, .. } | ActionKind::Macro { was_preset, .. } =
            &mut action.kind
        {
            *was_preset = None;
        }
        if let ActionKind::Saturation(s) = &mut action.kind {
            s.was_preset = None;
        }
        if let Some(s) = action.kind.screen_mut() {
            s.light.was_preset = None;
        }
        let original = action.clone();
        let set = match &action.kind {
            ActionKind::SetAxis(s) => crate::set_axis_form::SetAxisState::open(s),
            _ => Default::default(),
        };
        Self {
            set,
            sat: crate::saturation_form::SaturationState::open(&action),
            scr: crate::screen_form::ScreenState::open(&action),
            place: Default::default(),
            in_view: (at, index),
            at,
            index,
            others: Vec::new(),
            addons: Default::default(),
            driven: Vec::new(),
            range_followed: None,
            rest_calibrated: false,
            value: Default::default(),
            sent,
            action,
            key: Default::default(),
            off: false,
            fresh: None,
            as_default: false,
            axis: AxisState::default(),
            pending: Vec::new(),
            waiting: None,
            original,
            conditions_asked: false,
            added: false,
            restoring: false,
            led: Default::default(),
            mac: Default::default(),
            cyc: Default::default(),
        }
    }

    /// An editor on an action just added: it offers "Set as default".
    pub fn fresh(mut self, kind: Option<&'static str>) -> Self {
        self.fresh = kind;
        self.added = true;
        self
    }

    /// The kind and its new default style, when "Set as default" was ticked.
    /// The conditions of the action being edited (its "Conditions (n)").
    pub fn when(&self) -> &sidestick_core::condition::Conditions {
        &self.action.when
    }

    pub fn chosen_default(&self) -> Option<(&'static str, NewStyle)> {
        self.fresh
            .filter(|_| self.as_default)
            .zip(NewStyle::of(&self.action))
    }

    /// Cancel: the action as it was when the editor opened (sent like any change, so Ctrl+Z still gets it
    /// back), and a preset edited for every axis back to what it was too.
    pub fn cancel(&mut self) {
        self.pending.extend(self.axis.cancel_preset());
        self.pending.extend(self.led.cancel_preset());
        self.pending.extend(self.mac.cancel_preset());
        let sat = self.sat.editing.as_mut();
        self.pending.extend(sat.and_then(|e| e.back_to_start()));
        if self.added {
            // Never wanted: it goes, as one more edit (Ctrl+Z brings it back).
            self.sent = self.action.clone();
            self.pending.push(Command::StackEdit {
                at: self.at,
                edit: StackEdit::Remove(self.index),
            });
            return;
        }
        // A preset renamed meanwhile (not undone by Cancel: every link was renamed): the link keeps its new name.
        if let (
            ActionKind::Macro { preset: now, .. } | ActionKind::Led { preset: now, .. },
            ActionKind::Macro { preset: was, .. } | ActionKind::Led { preset: was, .. },
        ) = (&self.action.kind, &mut self.original.kind)
            && now.is_some()
            && was.is_some()
        {
            was.clone_from(now);
        }
        if let (Some(now), Some(was)) = (self.action.kind.screen(), self.original.kind.screen_mut())
        {
            crate::screen_form::keep_name(&now.light, &mut was.light);
        }
        self.action = self.original.clone();
        self.restoring = true;
        // Its maximum comes back through the preset's file; what moves it, as this axis's edit.
        if self.sat.editing.is_some()
            && let (ActionKind::Saturation(sent), ActionKind::Saturation(now)) =
                (&mut self.sent.kind, &self.action.kind)
        {
            sent.max = now.max;
        }
        if self.axis.editing_preset() || self.led.editing_preset() || self.mac.editing_preset() {
            // The preset's setup comes back through the preset's file, not as this axis's edit.
            let was = std::mem::replace(&mut self.sent, self.action.clone());
            // A macro's repeat is the button's, though: changed meanwhile, it goes back as this button's edit.
            if let (ActionKind::Macro { repeat: s, .. }, ActionKind::Macro { repeat: w, .. }) =
                (&mut self.sent.kind, &was.kind)
            {
                *s = *w;
            }
        }
    }

    /// A command of the user's renamed meanwhile (its "Rename", or the add-on page's pen): every button followed, so do
    /// the editor's copies, Cancel's included (never the old name put back: no longer one of the user's).
    pub fn typed_renamed(&mut self, game: &str, old: &str, new: &str) {
        for action in [&mut self.action, &mut self.sent, &mut self.original] {
            crate::catalogue::follow_rename(action, game, old, new);
        }
        // And what an open card's Cancel puts back.
        self.mac.renamed(game, old, new);
        self.cyc.renamed(game, old, new);
    }

    /// The action as the view shows it now (the profile's): an undo, a redo or a refused edit shows here too (the editor
    /// keeps its own copy: Ctrl+Z would seem dropped). Followed only once its own last change reached the profile (or a
    /// second passed: refused), never mid-drag nor while a preset is edited (its changes go to the preset's file, not the
    /// profile).
    pub fn follow(&mut self, shown: &Action, held: bool) {
        if held
            || self.axis.editing_preset()
            || self.led.editing_preset()
            || self.mac.editing_preset()
            || self.sat.editing.is_some()
            || self.action != self.sent
        {
            return;
        }
        if let Some(since) = self.waiting {
            if *shown != self.sent && since.elapsed() < std::time::Duration::from_secs(1) {
                return;
            }
            self.waiting = None;
        }
        if *shown != self.sent {
            self.action = shown.clone();
            self.sent = shown.clone();
        }
    }

    /// A cycle it can't save yet (a row with no value): its changes wait in the editor.
    pub fn holds_cycle(&self) -> bool {
        matches!(&self.action.kind, ActionKind::Cycle { rows } if crate::cycle_sync::waits(rows))
    }

    /// Ctrl+Z on a cycle held in the editor (a row with no value, not saved): it goes back to its last saved version, the
    /// one before the hold; true when it did (the Ctrl+Z is used). The next Ctrl+Z undoes as usual.
    pub fn undo_held(&mut self) -> bool {
        let held = self.holds_cycle();
        if held && self.action != self.sent {
            self.action = self.sent.clone();
            self.cyc.close();
        }
        held
    }

    /// A macro's editor: it takes Ctrl + press (as the conditions editor).
    pub fn is_macro(&self) -> bool {
        matches!(self.action.kind, ActionKind::Macro { .. })
    }

    /// A saturation's or a trim's window: Ctrl + move or turn fills its field, the view stays.
    pub fn is_modifier(&self) -> bool {
        Modifier::of(&self.action).is_some()
    }

    /// "Set an axis to…", or a cycle's row that does, open: Ctrl + turn fills its field, the view stays.
    pub fn sets_an_axis(&self) -> bool {
        match &self.action.kind {
            ActionKind::SetAxis(_) => true,
            ActionKind::Cycle { rows } => self.cyc.is_on_an_axis(rows),
            _ => false,
        }
    }

    /// A Screen just added on a game's value or number has its name above it to start with ("Airspeed").
    pub fn name_screen(&mut self, called: Option<String>) {
        if let (ActionKind::Screen(s), Some(called)) = (&mut self.action.kind, called)
            && let sidestick_core::screen::Shows::Value { name, .. } = &mut s.shows
            && name.is_empty()
        {
            *name = (called.chars())
                .take(sidestick_core::screen::NAME_MOST)
                .collect();
        }
    }

    /// A Screen just added on a key another input's Screen has in this mode: it starts with no key and says who has it.
    pub fn key_taken(&mut self, view: &crate::model::DeviceView) {
        (self.scr).opened_on_taken(&view.screens, (self.at, self.index), &self.action);
    }

    /// Each frame, a Screen's window, a saturation's or a trim's: its place in its stack followed, as is another input's LED action
    /// open over it.
    pub fn stay(&mut self, view: &crate::model::DeviceView, held: bool) {
        let mut this = (self.at, self.index);
        let screens = if self.is_screen() {
            crate::key_lights::screens_of(view, self.at)
        } else if self.is_modifier() {
            crate::key_lights::modifiers_of(view, self.at)
        } else {
            return;
        };
        self.in_view = self.place.follow(&mut this, &screens);
        (self.at, self.index) = this;
        (self.scr.lights).follow(view, held, self.led.editing_preset());
    }

    /// Its action's new place isn't in the view yet: what's there is another one.
    pub fn moving(&self) -> bool {
        self.place.moving()
    }

    /// A link of the Screen's window clicked: the mode and the input to go to, the window closed.
    pub fn take_go(
        &mut self,
    ) -> Option<(
        sidestick_core::profile::ItemId,
        sidestick_core::input::InputRef,
    )> {
        self.scr.go.take()
    }

    /// A Screen's window: Ctrl + press fills its field, the view stays.
    pub fn is_screen(&self) -> bool {
        matches!(self.action.kind, ActionKind::Screen(_))
    }

    /// The view stays on its modes: a Screen's window, or the one of a saturation's or a trim's own.
    pub fn holds_modes(&self) -> bool {
        self.is_screen() || self.scr.window
    }

    /// Ctrl + a finger on a strip's part, for a Screen's window, a saturation's or a trim's.
    pub fn landed(
        &mut self,
        view: &crate::model::DeviceView,
        on: sidestick_core::screen::DeviceScreen,
    ) {
        (self.scr).landed(&view.screens, self.in_view, on, &mut self.action);
    }

    /// Ctrl + move or turn on an input, for a saturation's or a trim's window.
    pub fn touched(
        &mut self,
        view: &crate::model::DeviceView,
        input: sidestick_core::input::InputRef,
    ) {
        let set = match &mut self.action.kind {
            ActionKind::SetAxis(s) => Some((s, &mut self.set)),
            ActionKind::Cycle { rows } => self.cyc.sets(rows),
            _ => None,
        };
        if let Some((set, state)) = set {
            state.touched(view, input, set);
            return;
        }
        if self.scr.lights.adding.is_some() {
            let out = &mut self.pending;
            (self.scr).add_light(view, self.in_view, input, &mut self.action, out);
            return;
        }
        (self.scr).touched(&view.screens, self.in_view, input, &mut self.action);
        self.sat
            .touched(view, self.at.input, input, &mut self.action);
    }

    /// The "faint" tip's anchor: a macro's first faint time the user can edit, this frame.
    pub fn faint_at(&self) -> Option<eframe::egui::Rect> {
        self.mac.faint_at.filter(|_| self.is_macro())
    }

    /// The editor's guided walk (`tutorial::WALKS`), if it has one: the curve editor's.
    pub fn walk(&self) -> Option<&'static str> {
        matches!(self.action.kind, ActionKind::Axis { .. }).then_some("walk_curve")
    }

    /// The editor's "?" was clicked since last asked: its walk again, from the start.
    pub fn take_walk_again(&mut self) -> bool {
        std::mem::take(&mut self.axis.walk_again)
    }

    /// The walk's spot for `step` this frame.
    pub fn walk_at(&self, step: usize) -> Option<eframe::egui::Rect> {
        self.walk().and(self.axis.walk_at(step))
    }

    /// Ctrl + press on a device's button, for a macro's editor.
    pub fn pick(&mut self, input: sidestick_core::input::InputRef) {
        self.mac.pick(input);
    }

    /// Whether this editor knows how to edit that action (the others: their own editors, later).
    pub fn fits(action: &Action) -> bool {
        matches!(
            action.kind,
            ActionKind::Axis { .. }
                | ActionKind::Button { .. }
                | ActionKind::Key { .. }
                | ActionKind::Mouse { .. }
                | ActionKind::Game { .. }
                | ActionKind::Switch(_)
                | ActionKind::Led { .. }
                | ActionKind::Macro { .. }
                | ActionKind::Cycle { .. }
                | ActionKind::Brightness { .. }
                | ActionKind::SetAxis(_)
                | ActionKind::Saturation(_)
                | ActionKind::Trim(_)
                | ActionKind::Screen(_)
        )
    }
}

/// The behaviors a button's action can have, as one choice (DESIGN.md "Buttons").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Behavior {
    Held,
    Toggle,
    PulsePress,
    PulseRelease,
    PulseBoth,
}

impl Behavior {
    fn of(s: &ButtonSetup) -> Self {
        match (s.toggle, s.pulse.map(|p| p.on)) {
            (true, _) => Self::Toggle,
            (_, Some(PulseOn::Press)) => Self::PulsePress,
            (_, Some(PulseOn::Release)) => Self::PulseRelease,
            (_, Some(PulseOn::Both)) => Self::PulseBoth,
            _ => Self::Held,
        }
    }

    /// The setup with this behavior; a pulse keeps its length if it had one.
    fn apply(self, s: &mut ButtonSetup) {
        let length = s.pulse.and_then(|p| p.length);
        let pulse = |on| Some(Pulse { on, length });
        (s.toggle, s.pulse) = match self {
            Self::Held => (false, None),
            Self::Toggle => (true, None),
            Self::PulsePress => (false, pulse(PulseOn::Press)),
            Self::PulseRelease => (false, pulse(PulseOn::Release)),
            Self::PulseBoth => (false, pulse(PulseOn::Both)),
        };
    }

    const ALL: [(Self, &'static str); 5] = [
        (Self::Held, "device.how.held"),
        (Self::Toggle, "device.how.toggle"),
        (Self::PulsePress, "device.how.pulse_press"),
        (Self::PulseRelease, "device.how.pulse_release"),
        (Self::PulseBoth, "device.how.pulse_both"),
    ];
}

const MOUSE: [MouseButton; 7] = [
    MouseButton::Left,
    MouseButton::Right,
    MouseButton::Middle,
    MouseButton::Back,
    MouseButton::Forward,
    MouseButton::WheelUp,
    MouseButton::WheelDown,
];

/// Draws the editor; returns false once closed (Done, Esc, a click on the dark part). `line`: where the edited
/// line is on screen, left bright.
/// `live`: the stick now, for the curve's live dot.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ctx: &egui::Context,
    w: &Words,
    modes: &[ModeLine],
    presets: &[PresetLine],
    editor: &mut Editor,
    line: Option<egui::Rect>,
    out: &mut Vec<Command>,
    live: Option<f64>,
    note: Option<&str>,
    led: Option<&crate::led_action_editor::LedView>,
    mac: Option<&crate::macro_editor::MacroView>,
    cyc: Option<&crate::cycle_editor::CycleView>,
    sat: Option<&crate::saturation_editor::SaturationView>,
    scr: Option<&crate::screen_editor::ScreenView>,
) -> bool {
    // Recording keys (the macro editor's Record), or the key editor reading the real keys (while Off): the keys are
    // theirs, nothing else in the window reacts to them (Ctrl+Z, Tab, Enter on a button). Esc keeps its job in the key
    // editor (it closes it); Alt+F4 never reaches egui (Windows' own close).
    let keys_live = editor.key.live() || editor.mac.keys_live() || editor.cyc.keys_live();
    let recording = editor.mac.recording();
    if recording || keys_live {
        crate::theme::note_keys_taken(ctx);
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                egui::Event::Key {
                    key: egui::Key::Escape,
                    ..
                } => !recording,
                egui::Event::Key { .. }
                | egui::Event::Text(_)
                | egui::Event::Copy
                | egui::Event::Cut
                | egui::Event::Paste(_) => false,
                _ => true,
            });
            i.modifiers = egui::Modifiers::default();
            i.keys_down.clear();
        });
    }
    // Escape closes it, unless it's for a preset's new name, an open dropdown's or a field's (else it would close
    // the editor and keep what was typed).
    // A cycle row's open card takes it itself (its Cancel), as a macro's step's.
    let cyc_typing = editor.cyc.typing();
    // A cycle whose rows can't be saved yet (a row past its input's last value): Esc does nothing, as Done;
    // Cancel puts back the cycle as the editor opened it.
    // Read from the rows themselves, never last frame's reason: Cancel's restore goes out the frame it's clicked.
    let cycle_waits = |editor: &Editor| matches!(&editor.action.kind, ActionKind::Cycle { rows } if crate::cycle_sync::waits(rows));
    let mut open = editor.scr.light.is_some()
        || editor.scr.window
        || editor.scr.lights.busy()
        || editor.axis.renaming()
        || editor.led.typing()
        || editor.mac.typing()
        || cyc_typing
        || editor.sat.typing()
        || cycle_waits(editor)
        || !crate::theme::escape_closes(ctx);
    shade(ctx, line, "editor-shade");
    // A saturation's or a trim's own screen: its amount, as its window had it last.
    let own = (scr.zip(sat).filter(|_| editor.is_modifier())).map(|(v, sat)| {
        let [what, title] = match editor.action.kind {
            ActionKind::Trim(_) => ["trim.add", "trim.screen_title"],
            _ => ["saturation.add", "saturation.screen_title"],
        };
        let what = w.get(what, &[]);
        let preset = sidestick_core::saturation::Saturation::of(&editor.action)
            .and_then(|s| s.preset.as_ref());
        editor.scr.called = preset.map_or_else(|| what.clone(), |l| l.name.clone());
        let view = crate::screen_editor::ScreenView {
            input: what,
            amount: Some(editor.sat.amount),
            ..v.clone()
        };
        let title = w.get(title, &[("target", &sat.target)]);
        let same = (preset.is_some() && sat.linked > 1)
            .then(|| w.count("saturation.same_on", sat.linked, &[]));
        (view, title, same)
    });
    let scr = own.as_ref().map(|o| &o.0).or(scr);
    let were = (editor.sat.recording, editor.scr.recording);
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::unique("editor"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(screen.center())
        .show(ctx, |ui| {
            Frame::new()
                .fill(DARK.card)
                .stroke(Stroke::new(OUTLINE * 0.5, DARK.muted))
                .corner_radius(CornerRadius::same(RADIUS))
                .inner_margin(Margin::symmetric(18, 16))
                .show(ui, |ui| {
                    ui.set_width(match editor.action.kind {
                        ActionKind::Axis { .. } => axis_editor::WIDTH,
                        ActionKind::Led { .. } => crate::led_action_editor::WIDTH,
                        ActionKind::Macro { .. } => {
                            // Room for an open key step's keyboard, its panel stepped in.
                            crate::macro_editor::WIDTH.max(editor.mac.key_width() + 60.0)
                        }
                        ActionKind::Cycle { .. } => crate::cycle_editor::WIDTH,
                        ActionKind::Saturation(_) | ActionKind::Trim(_) => {
                            crate::saturation_editor::WIDTH
                        }
                        ActionKind::Screen(_) => crate::screen_editor::WIDTH,
                        ActionKind::Key { .. } => WIDTH.max(crate::key_editor::width(&editor.key)),
                        _ => WIDTH,
                    });
                    match (&editor.action.kind, led, mac) {
                        (ActionKind::Saturation(_), _, _) if let Some(v) = sat => {
                            crate::saturation_editor::whole(
                                ui,
                                w,
                                v,
                                &editor.others,
                                (editor.at, editor.index),
                                &mut editor.action,
                                &mut editor.sent,
                                &mut editor.sat,
                                &mut editor.pending,
                            );
                        }
                        (ActionKind::Trim(_), _, _) if let Some(v) = sat => {
                            crate::trim_editor::whole(
                                ui,
                                w,
                                v,
                                &mut editor.action,
                                &mut editor.sat,
                            );
                        }
                        (ActionKind::Screen(_), _, _) if let Some(v) = scr => {
                            crate::screen_editor::whole(
                                ui,
                                w,
                                v,
                                &editor.others,
                                editor.in_view,
                                &mut editor.action,
                                &mut editor.scr,
                                &mut editor.pending,
                            );
                            // A link of it: the window closes as with Done, what changed kept.
                            open &= editor.scr.go.is_none();
                        }
                        (ActionKind::Cycle { .. }, _, _) if let Some(v) = cyc => {
                            crate::cycle_editor::whole(
                                ui,
                                w,
                                v,
                                &editor.others,
                                &mut editor.action,
                                &mut editor.cyc,
                            );
                        }
                        (ActionKind::SetAxis(_), _, _) if let Some(v) = cyc => {
                            set_axis(ui, w, v, &mut editor.action, &mut editor.set);
                        }
                        (ActionKind::Led { .. }, Some(v), _) => crate::led_action_editor::whole(
                            ui,
                            w,
                            v,
                            (editor.at, editor.index),
                            &mut editor.action,
                            &mut editor.sent,
                            &mut editor.led,
                            &mut editor.pending,
                        ),
                        (ActionKind::Macro { .. }, _, Some(v)) => crate::macro_editor::whole(
                            ui,
                            w,
                            v,
                            &editor.others,
                            (editor.at, editor.index),
                            &mut editor.action,
                            &mut editor.sent,
                            &mut editor.mac,
                            &mut editor.pending,
                        ),
                        _ => body(ui, w, modes, presets, editor, live),
                    }
                    if let Some((v, _, same)) = &own {
                        crate::screen_editor::built_in(
                            ui,
                            w,
                            v,
                            editor.in_view,
                            &mut editor.action,
                            &mut editor.scr,
                            same.clone(),
                        );
                        // Two fields, one blue at a time.
                        if editor.scr.recording && !were.1 {
                            (editor.sat.recording, editor.sat.refused) = (false, None);
                        } else if editor.sat.recording && !were.0 {
                            (editor.scr.recording, editor.scr.refused) = (false, None);
                        }
                        open &= editor.scr.go.is_none();
                    }
                    // A footnote: its preset's shared condition, "when … · same on 6 axes" (here rather than on the stack's
                    // card).
                    if let Some(note) = note {
                        ui.add_space(6.0);
                        ui.label(RichText::new(note).color(YELLOW));
                    }
                    ui.add_space(10.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        // Its conditions (DESIGN.md "The stack editor", point 4): the conditions editor over this one.
                        // None on a Screen: one per key and mode, its mode decides.
                        let n = editor.action.when.list.len().to_string();
                        if !matches!(editor.action.kind, ActionKind::Screen(_))
                            && ui
                                .button(w.get("conditions.in_editor", &[("n", &n)]))
                                .clicked()
                        {
                            editor.conditions_asked = true;
                        }
                        if editor.fresh.is_some() {
                            ui.checkbox(
                                &mut editor.as_default,
                                w.get("device.editor.as_default", &[]),
                            )
                            .hint(w.get("device.editor.as_default_hint", &[]));
                        }
                        // Done first, Cancel last on the right.
                        let hint = Some(w.get("device.editor.cancel_hint", &[]));
                        let cancel = w.get("device.editor.cancel", &[]);
                        let (done, cancel) =
                            crate::dialog::buttons_hinted(ui, cancel, hint, |ui| {
                                // The editor's walk again, before Done.
                                if editor.walk().is_some() {
                                    let help = ui
                                        .button(w.get("tip.help", &[]))
                                        .hint(w.get("tip.walk.again", &[]));
                                    editor.axis.help(help.rect, help.clicked());
                                }
                                // Grayed while the cycle waits, its reason on hover.
                                let reason =
                                    (matches!(editor.action.kind, ActionKind::Cycle { .. }))
                                        .then(|| editor.cyc.done_reason.clone())
                                        .flatten();
                                let done = ui.add_enabled(
                                    reason.is_none(),
                                    egui::Button::new(w.get("device.editor.done", &[])),
                                );
                                match reason {
                                    Some(why) => done.disabled_hint(why).clicked(),
                                    None => done.clicked(),
                                }
                            });
                        if done {
                            open = false;
                        }
                        if cancel {
                            // A Screen that never was: nor were the lights made for it.
                            if editor.added
                                && let Some(v) = scr
                            {
                                let lights = editor.scr.lights.undo_added(v.view);
                                editor.pending.extend(lights);
                            }
                            editor.cancel();
                            open = false;
                        }
                    });
                });
        });
    if let Some((v, title, same)) = &own
        && editor.scr.window
    {
        crate::screen_editor::name_window(
            ctx,
            w,
            v,
            title,
            same.clone(),
            editor.in_view,
            &mut editor.action,
            &mut editor.scr,
            &mut editor.pending,
        );
        // A link of it closes both.
        open = editor.scr.go.is_none();
    }
    // A Screen's LED editor, over its window, or another input's: it closes first.
    let held = ctx.input(|i| i.pointer.any_down());
    if let Some(v) = scr
        && editor.scr.light.is_some()
    {
        crate::screen_editor::light_editor(
            ctx,
            w,
            v,
            &editor.others,
            (editor.at, editor.index),
            &mut editor.action,
            &mut editor.sent,
            &mut editor.scr,
            &mut editor.led,
            &mut editor.pending,
        );
        open = true;
    } else if let Some(v) = scr
        && editor.scr.lights.busy()
    {
        crate::screen_editor::other_light(
            ctx,
            w,
            &v.since(&editor.scr),
            &editor.others,
            editor.in_view,
            &editor.action,
            &mut editor.scr.lights,
            &mut editor.led,
            held,
            &mut editor.pending,
        );
        open = true;
    }
    // A cycle the file can't hold waits in the editor: nothing sent until it can be (or Cancel puts it back).
    if editor.action != editor.sent && (!held || !open) && !cycle_waits(editor) {
        editor.sent = editor.action.clone();
        editor.waiting = Some(std::time::Instant::now());
        out.push(Command::StackEdit {
            at: editor.at,
            edit: if std::mem::take(&mut editor.restoring) {
                StackEdit::Restore(editor.index, Box::new(editor.action.clone()))
            } else {
                StackEdit::Replace(editor.index, Box::new(editor.action.clone()))
            },
        });
    }
    if !open {
        editor.led.stop(&mut editor.pending);
    }
    out.append(&mut editor.pending);
    // An LED action above the Screen went with what was just sent: the next edits go to the Screen's new place.
    for gone in std::mem::take(&mut editor.scr.lights.removed) {
        let mut this = (editor.at, editor.index);
        editor.place.removed(&mut this, gone);
        (editor.at, editor.index) = this;
    }
    open
}

/// The editors' shade (DESIGN.md "The stack editor", point 2): the whole GUI darkened but `line`, what is edited,
/// left bright and outlined. A click on the dark part does nothing.
pub(crate) fn shade(ctx: &egui::Context, line: Option<egui::Rect>, id: &'static str) {
    let screen = ctx.content_rect();
    let hole = line.map_or(
        egui::Rect::from_min_size(screen.min, egui::Vec2::ZERO),
        |r| r.expand(3.0),
    );
    egui::Area::new(egui::Id::unique(id))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            // The shade takes the whole screen (an empty area isn't drawn), the clicks below decide.
            ui.allocate_exact_size(screen.size(), egui::Sense::hover());
            let around = [
                egui::Rect::from_min_max(screen.min, Pos2::new(screen.max.x, hole.min.y)),
                egui::Rect::from_min_max(Pos2::new(screen.min.x, hole.max.y), screen.max),
                egui::Rect::from_min_max(
                    Pos2::new(screen.min.x, hole.min.y),
                    Pos2::new(hole.min.x, hole.max.y),
                ),
                egui::Rect::from_min_max(
                    Pos2::new(hole.max.x, hole.min.y),
                    Pos2::new(screen.max.x, hole.max.y),
                ),
            ];
            for (i, r) in around.into_iter().enumerate() {
                if r.is_finite() && r.is_positive() {
                    ui.painter()
                        .rect_filled(r, 0.0, Color32::from_black_alpha(150));
                    // A click on the dark part does nothing: Done or Cancel close it.
                    ui.interact(r, egui::Id::unique((id, i)), egui::Sense::click());
                }
            }
            if hole.is_finite() && hole.is_positive() {
                ui.painter().rect_stroke(
                    hole,
                    CornerRadius::same(RADIUS),
                    Stroke::new(1.0, DARK.muted),
                    egui::StrokeKind::Outside,
                );
            }
        });
}

fn label(ui: &mut egui::Ui, w: &Words, key: &str) {
    ui.label(RichText::new(w.get(key, &[])).color(DARK.faint));
}

fn body(
    ui: &mut egui::Ui,
    w: &Words,
    modes: &[ModeLine],
    presets: &[PresetLine],
    ed: &mut Editor,
    live: Option<f64>,
) {
    if matches!(ed.action.kind, ActionKind::Axis { .. }) {
        axis_editor::whole(
            ui,
            w,
            presets,
            &ed.others,
            &ed.addons,
            (ed.at, ed.index),
            &mut ed.action,
            &mut ed.sent,
            &mut ed.axis,
            &mut ed.pending,
            live,
            (ed.range_followed, ed.rest_calibrated),
        );
        return;
    }
    let title = match &ed.action.kind {
        ActionKind::Button { .. } => w.get("device.add_vjoy_button", &[]),
        ActionKind::Key { .. } => w.get("device.add_key", &[]),
        ActionKind::Mouse { .. } => w.get("device.add_mouse", &[]),
        ActionKind::Brightness { .. } => w.get("device.add_brightness", &[]),
        ActionKind::Screen(_) => w.get("screen.name", &[]),
        // A game command: its add-on's name, as "+ Add" shows it ("MSFS").
        ActionKind::Game { command, .. } => (ed.addons.iter())
            .find(|a| a.signature == command.game)
            .map_or_else(|| command.game.clone(), |a| a.name.clone()),
        _ => w.get("device.add_switch", &[]),
    };
    ui.label(RichText::new(title).strong());
    ui.add_space(8.0);
    let press = &mut ed.action.press;
    match &mut ed.action.kind {
        ActionKind::Button { setup, target } => {
            ui.horizontal(|ui| {
                label(ui, w, "device.editor.vjoy_device");
                ui.add(egui::DragValue::new(&mut target.device.0).range(VJoyId::MIN..=VJoyId::MAX));
                label(ui, w, "device.editor.button");
                ui.add(egui::DragValue::new(&mut target.button).range(1..=VJOY_MAX_BUTTONS));
            });
            button_parts(ui, w, setup, press);
        }
        ActionKind::Key { setup, keys } => {
            // The key editor (DESIGN.md "Picking the keys"): no Record and no typed name any more.
            crate::key_editor::keys_ui(ui, w, keys, &mut ed.key, ed.off);
            ui.add_space(6.0);
            button_parts(ui, w, setup, press);
        }
        ActionKind::Mouse { setup, button } => {
            ui.horizontal(|ui| {
                label(ui, w, "device.editor.mouse");
                egui::ComboBox::from_id_salt("editor-mouse")
                    .selected_text(describe::mouse(w, *button))
                    .show_ui(ui, |ui| {
                        for b in MOUSE {
                            ui.selectable_value(button, b, describe::mouse(w, b));
                        }
                    });
            });
            button_parts(ui, w, setup, press);
        }
        ActionKind::Game {
            setup,
            command,
            act,
        } => {
            game_command(
                ui,
                w,
                (&ed.addons, &ed.driven),
                command,
                act,
                &mut ed.value,
                &mut ed.pending,
            );
            // No "How it acts" for a command ("Sends" says it all); a hand-written toggle or pulse
            // stays as written. Which presses, still: a short and a long press can send two commands.
            press_choice(ui, w, press);
            if matches!(press, Press::Short(_)) {
                setup.pulse = None;
            }
        }
        ActionKind::Brightness { turn } => {
            use sidestick_core::brightness::Turn;
            ui.horizontal(|ui| {
                ui.radio_value(turn, Turn::Up, w.get("device.editor.brightness_up", &[]));
                ui.radio_value(
                    turn,
                    Turn::Down,
                    w.get("device.editor.brightness_down", &[]),
                );
            });
            press_choice(ui, w, press);
            // A short press ends at its release: nothing held to go on.
            if !matches!(press, Press::Short(_)) {
                ui.add_space(6.0);
                label(ui, w, "device.editor.brightness_held");
            }
        }
        ActionKind::Switch(switch) => {
            switch_choice(ui, w, modes, switch);
            press_choice(ui, w, press);
        }
        _ => {}
    }
}

/// A game command (output to the game): picked from its add-on's list (one not in it kept, by its key), and when it's sent:
/// on the press (the default), on the release or both.
/// Beside it, "Rename" on one typed by hand, "Add to my catalogue" on one this PC
/// lacks ([`crate::catalogue_ui::command_extras`]).
fn game_command(
    ui: &mut egui::Ui,
    w: &Words,
    (addons, driven): (
        &[crate::model::AddonCommands],
        &[sidestick_core::game::command::GameAxis],
    ),
    command: &mut sidestick_core::game::command::GameCommand,
    act: &mut sidestick_core::game::value::Act,
    kept: &mut crate::value_form::Kept,
    out: &mut Vec<Command>,
) {
    use crate::catalogue_ui::For;
    use sidestick_core::game::command::SendOn;
    use sidestick_core::game::value::Act;
    let was = command.clone();
    let at = addons.iter().position(|a| a.signature == command.game);
    let own = at.map_or(&[][..], |i| &addons[i..=i]);
    ui.horizontal(|ui| {
        label(ui, w, "device.editor.command");
        crate::catalogue_ui::command_picker(ui, w, own.first(), command, For::Button);
        if let [addon] = own {
            crate::catalogue_ui::command_extras(ui, w, addon, command, out);
        }
    });
    // Another control: a value starts with its own first number, never the one before it; "Sends" stays from a command to
    // another.
    let addon = own.first();
    let value = addon.and_then(|a| a.value_of(command));
    if *command != was && (value.is_some() || !matches!(act, Act::Send(_))) {
        *act = addon.map_or_else(Act::default, |a| a.first_act(command));
    }
    ui.add_space(6.0);
    if let Some(why) = addon.and_then(|a| a.problem(command, *act)) {
        crate::value_ui::problem(ui, w, why, act);
        ui.add_space(4.0);
    }
    if let (Some(a), Some(v)) = (addon, value) {
        let place = crate::value_form::Place::Button;
        ui.horizontal(|ui| crate::value_ui::line(ui, w, v, act, kept, place));
        crate::value_ui::wrap(ui, w, v, act);
        crate::value_ui::let_go(ui, w, v, act);
        let too = crate::value_form::driven(&a.values, v, &a.signature, driven);
        let said = crate::value_form::says(w, v, *act, too);
        if !said.is_empty() {
            ui.add_space(2.0);
            ui.add(egui::Label::new(RichText::new(said).color(DARK.muted)).wrap());
        }
        if let Act::Set { on_release, .. } = act {
            ui.add_space(6.0);
            label(ui, w, "device.editor.send");
            ui.horizontal(|ui| {
                ui.radio_value(on_release, false, w.get("device.editor.send_on", &[]));
                ui.radio_value(
                    on_release,
                    true,
                    w.get("device.editor.send_on_release", &[]),
                );
            });
        }
        return;
    }
    // A number on what isn't a value here: kept as written, its add-on away.
    let Act::Send(send) = act else {
        return;
    };
    // A held one (holdable, "while held"): no "Sends" (IDEAS.md "Held commands", call 1), its line instead.
    if own.iter().any(|a| a.is_held(command)) {
        ui.label(RichText::new(w.get("device.editor.held_command", &[])).color(DARK.muted));
        return;
    }
    label(ui, w, "device.editor.send");
    ui.horizontal(|ui| {
        ui.radio_value(send, SendOn::On, w.get("device.editor.send_on", &[]));
        ui.radio_value(
            send,
            SendOn::OnRelease,
            w.get("device.editor.send_on_release", &[]),
        );
        ui.radio_value(
            send,
            SendOn::OnAndOff,
            w.get("device.editor.send_on_and_off", &[]),
        );
    });
}

/// How it behaves, then which presses; a short press is already a click on its release (the profile refuses a pulse
/// with it), so the clicks are grayed then and a click falls back to held.
fn button_parts(ui: &mut egui::Ui, w: &Words, setup: &mut ButtonSetup, press: &mut Press) {
    behavior(ui, w, setup, matches!(press, Press::Short(_)));
    press_choice(ui, w, press);
    if matches!(press, Press::Short(_)) {
        setup.pulse = None;
    }
}

/// Held / toggle / a click, and inverted (DESIGN.md "Buttons"). `short`: no clicks.
fn behavior(ui: &mut egui::Ui, w: &Words, setup: &mut ButtonSetup, short: bool) {
    ui.add_space(6.0);
    label(ui, w, "device.editor.behavior");
    let mut now = Behavior::of(setup);
    ui.horizontal_wrapped(|ui| {
        for (b, word) in Behavior::ALL {
            let click = !matches!(b, Behavior::Held | Behavior::Toggle);
            ui.add_enabled_ui(!(short && click), |ui| {
                ui.radio_value(&mut now, b, w.get(word, &[]))
                    .disabled_hint(w.get("device.editor.short_is_a_click", &[]));
            });
        }
    });
    if now != Behavior::of(setup) {
        now.apply(setup);
    }
    ui.checkbox(&mut setup.invert, w.get("device.editor.inverted", &[]))
        .hint(w.get("device.editor.inverted_hint", &[]));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PressKind {
    Any,
    Short,
    Long,
}

/// Every press, a short one or a long one (O9, O10).
fn press_choice(ui: &mut egui::Ui, w: &Words, press: &mut Press) {
    ui.add_space(6.0);
    label(ui, w, "device.editor.press");
    let was = match press {
        Press::Any => PressKind::Any,
        Press::Short(_) => PressKind::Short,
        Press::Long(_) => PressKind::Long,
    };
    let mut now = was;
    ui.horizontal(|ui| {
        ui.radio_value(
            &mut now,
            PressKind::Any,
            w.get("device.editor.press_any", &[]),
        );
        ui.radio_value(&mut now, PressKind::Short, w.get("device.how.short", &[]));
        ui.radio_value(&mut now, PressKind::Long, w.get("device.how.long", &[]));
    });
    if now != was {
        *press = match now {
            PressKind::Any => Press::Any,
            PressKind::Short => Press::Short(None),
            PressKind::Long => Press::Long(None),
        };
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SwitchKind {
    Hard,
    Temporary,
    Toggle,
    Parent,
}

/// "Set an axis to… · Button 21": its two settings, then which presses.
fn set_axis(
    ui: &mut egui::Ui,
    w: &Words,
    v: &crate::cycle_editor::CycleView,
    action: &mut Action,
    st: &mut crate::set_axis_form::SetAxisState,
) {
    let ActionKind::SetAxis(set) = &mut action.kind else {
        return;
    };
    let title = w.get("set_axis.title", &[("input", &v.input)]);
    ui.label(RichText::new(title).strong());
    ui.add_space(8.0);
    crate::set_axis_ui::settings(ui, w, v.view, set, st);
    ui.add_space(4.0);
    press_choice(ui, w, &mut action.press);
}

/// Which mode, and how: for good, while held, from one press to the next, back to the one under.
fn switch_choice(ui: &mut egui::Ui, w: &Words, modes: &[ModeLine], switch: &mut Switch) {
    let (was, mode) = match *switch {
        Switch::Hard(m) => (SwitchKind::Hard, Some(m)),
        Switch::Temporary(m) => (SwitchKind::Temporary, Some(m)),
        Switch::Toggle(m) => (SwitchKind::Toggle, Some(m)),
        Switch::Parent => (SwitchKind::Parent, None),
    };
    let mut kind = was;
    let mut mode = mode.unwrap_or_else(|| modes.get(1).map_or(ModeId::DEFAULT, |m| m.mode.id));
    label(ui, w, "device.editor.switch_how");
    ui.horizontal_wrapped(|ui| {
        ui.radio_value(
            &mut kind,
            SwitchKind::Hard,
            w.get("device.editor.switch_hard", &[]),
        );
        ui.radio_value(
            &mut kind,
            SwitchKind::Temporary,
            w.get("device.editor.switch_temporary", &[]),
        );
        ui.radio_value(
            &mut kind,
            SwitchKind::Toggle,
            w.get("device.editor.switch_toggle", &[]),
        );
        ui.radio_value(
            &mut kind,
            SwitchKind::Parent,
            w.get("device.editor.switch_parent", &[]),
        );
    });
    if kind != SwitchKind::Parent {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            label(ui, w, "device.editor.mode");
            let name = |id: ModeId| {
                modes
                    .iter()
                    .find(|m| m.mode.id == id)
                    .map_or(String::new(), |m| m.mode.name.clone())
            };
            egui::ComboBox::from_id_salt("editor-mode")
                .selected_text(name(mode))
                .show_ui(ui, |ui| {
                    for m in modes {
                        let indent = "   ".repeat(m.depth);
                        ui.selectable_value(
                            &mut mode,
                            m.mode.id,
                            format!("{indent}{}", m.mode.name),
                        );
                    }
                });
        });
    }
    *switch = match kind {
        SwitchKind::Hard => Switch::Hard(mode),
        SwitchKind::Temporary => Switch::Temporary(mode),
        SwitchKind::Toggle => Switch::Toggle(mode),
        SwitchKind::Parent => Switch::Parent,
    };
}

/// The keys down now, for the key editor and the macro editor's Record (only polled while they're open, our window
/// in front: no global keyboard hook). Windows' own state, so left and right Ctrl, F13 to F24 and the numpad are told apart (the numpad's Enter by [`crate::key_layout::enter_is_numpad`]), read on the start's layout; the mouse buttons left out.
pub(crate) fn keys_down() -> Vec<sidestick_core::keys::Key> {
    use crate::key_layout::{char_on_start_layout, enter_is_numpad, on_start_layout};
    use sidestick_core::keys::{Key, NamedKey};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    const VK_RETURN: u8 = 0x0D;
    let num_enter = enter_is_numpad();
    (0x08u8..=0xFE)
        // Shift, Ctrl and Alt without their side: their left or right key is read instead.
        .filter(|vk| !(0x10..=0x12).contains(vk))
        // SAFETY: a plain call on a key code.
        .filter(|&vk| unsafe { GetAsyncKeyState(i32::from(vk)) } as u16 & 0x8000 != 0)
        .filter_map(|vk| {
            if vk == VK_RETURN && num_enter {
                return Some(Key::Named(NamedKey::NumEnter));
            }
            // The labels are the start's layout: a real key is read on it too.
            let vk = on_start_layout(vk);
            Key::from_vk(vk).or_else(|| {
                // A key typing a character on this layout (é, ², -…): that character, as a typed name.
                char_on_start_layout(vk).map(|c| Key::Char(c.to_lowercase().next().unwrap_or(c)))
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn behaviors_round_trip_and_keep_a_pulse_length() {
        for (b, _) in Behavior::ALL {
            let mut s = ButtonSetup::default();
            b.apply(&mut s);
            assert_eq!(Behavior::of(&s), b);
        }
        let mut s = ButtonSetup {
            pulse: Some(Pulse {
                on: PulseOn::Press,
                length: Some(std::time::Duration::from_millis(250)),
            }),
            ..ButtonSetup::default()
        };
        Behavior::PulseRelease.apply(&mut s);
        let own = Some(std::time::Duration::from_millis(250));
        assert_eq!(s.pulse.unwrap().length, own);
        Behavior::Toggle.apply(&mut s);
        assert!(s.toggle && s.pulse.is_none());
    }
}
