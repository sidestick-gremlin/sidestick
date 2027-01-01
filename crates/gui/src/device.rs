//! The device view (read-only, Off; DESIGN.md "GUI": device view, modes and layers; the base look
//! `docs/gui/device-view.html`). The header ("← Home", the engine switch), the location bar (mode › device ›
//! input), then three columns: the mode tree and the devices, the inputs with their summaries, the stack.
//! It shows the controller's [`DeviceView`] and sends [`Command::Look`] when the user goes somewhere else.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, Pos2, RichText, Sense, Shape,
    Stroke, Vec2,
};
use sidestick_core::input::{Control, DeviceId, InputRef};
use sidestick_core::led::Color;
use sidestick_core::level::Level;
use sidestick_core::modifier::{Modifier, ModifierKind};
use sidestick_core::profile::merge_input;
use sidestick_core::stepped::stepped_input;

use crate::action_editor::{self, Editor};
use crate::add_list::Entry;
use crate::condition_form::{self, ConditionForm};
use crate::describe;
use crate::i18n::Words;
use crate::merge_form::MergeForm;
use crate::model::{
    Command, DeviceView, EngineState, LiveInputs, Look, NameCheck, NumberZone, StackBlock,
    StackView, Touch, UnitCheck, ZoneBlock,
};
use crate::new_action::{Next, next_of, shown_action};
use crate::split_form::SplitForm;
use crate::stepped_form::SteppedForm;
use crate::theme::{self, DARK, Hint, MERGED, OUTLINE, RADIUS, YELLOW};
use crate::zone_bar::{self, ZoneKey};
use sidestick_core::stack_edit::{NewAction, NewStyle, NewZoneAction, StackAt, StackEdit};
use sidestick_core::travel::from_shown_range;

const LEFT_WIDTH: f32 = 190.0;
const GAP: f32 = 12.0;
/// Space between the columns' bottom edge and the status bar.
const COLUMNS_GAP_BELOW: f32 = 12.0;
/// How much a selected mode or device is tinted with its color.
const TINT: f32 = 0.12;
/// Cards (DESIGN.md GUI "Cards", sketch `docs/gui/cards-device-view.html`): what reads as one thing
/// sits on a slightly lighter background with a light outline, the cards well apart.
const CARD_GAP: f32 = 8.0;
const CARD_OUTLINE: Color32 = Color32::from_rgba_premultiplied(26, 26, 26, 26);

/// A card's frame: the lighter background, the light outline (or `selected`'s color), rounded.
fn card(selected: Option<Color32>) -> Frame {
    Frame::new()
        .fill(DARK.card)
        .stroke(Stroke::new(OUTLINE, selected.unwrap_or(CARD_OUTLINE)))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::symmetric(10, 6))
}

/// How far a name's words sit in under its card ("Type a name": a property, not an entry).
const WORD_INDENT: f32 = 16.0;

/// `add` drawn `indent` in from the left (none: as it is).
fn indented<R>(ui: &mut egui::Ui, indent: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    if indent <= 0.0 {
        return add(ui);
    }
    ui.horizontal(|ui| {
        ui.add_space(indent - ui.spacing().item_spacing.x);
        add(ui)
    })
    .inner
}

/// A clickable card in a list (an input, a device): its outline in `selected`'s color when it's the one shown.
fn card_row(
    ui: &mut egui::Ui,
    selected: Option<Color32>,
    add: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    // Clear of the scroll bar on the right (it would sit on the selected row's outline).
    let width = ui.available_width();
    card(selected)
        .show(ui, |ui| {
            ui.set_width(width - 30.0);
            add(ui);
        })
        .response
        .interact(Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// How long a touched input stays lit (press to find).
const LIT_FOR: Duration = Duration::from_millis(1500);
/// The width of the Edit / Copy / New buttons over an inherited stack.
const BLUR_BUTTON: f32 = 120.0;

/// What the device view keeps between frames: where it looks, the input touched
/// last (press to find); and this frame's tip anchors (DESIGN.md "Tutorials").
#[derive(Debug, Default)]
pub struct DeviceUi {
    pub look: Look,
    /// The live views' axes and zones, as last handed over (set each frame).
    pub live: std::sync::Arc<LiveInputs>,
    /// The engine's mix, as last handed over (set each frame): the active modes lit in the tree while On, and the
    /// view following them (live views step 5).
    pub mix: std::sync::Arc<crate::model::LiveMix>,
    /// The add-ons the profile reads, while On, on the breadcrumb's right (set each frame).
    pub addons: Vec<crate::addon_words::Crumb>,
    /// The active modes last seen while On, and the view following them.
    modes: crate::mode_follow::ModeFollow,
    /// The devices' list's height as drawn last frame: kept at the left column's bottom.
    devices_height: f32,
    /// The mode tree's "···" clicked this frame: the window opens the mode tree editor over the view.
    pub edit_modes: bool,
    /// The Game states tab's gear clicked this frame: the window opens the Game states editor over the view.
    pub edit_game_states: bool,
    /// The left column shows the Game states tab (else the mode tree): it follows the mode looked through (a config:
    /// Game states) each time that changes, and a click on a tab.
    states_tab: bool,
    /// The mode looked through when the tab was last chosen.
    tab_for: Option<sidestick_core::profile::ModeId>,
    pub anchors: std::collections::BTreeMap<&'static str, egui::Rect>,
    /// "Modes on the actions page" points at an inherited stack's buttons: they stay up without a hover (the walk's
    /// shade takes the pointer). The window sets it each frame.
    pub hold_hover: bool,
    /// The same walk's demo (its third tip): the inherited stack drawn as this mode's own new stack, a preview
    /// (`mode_walk::preview`). The window sets it each frame.
    pub modes_demo: bool,
    /// The last touch seen, by its number.
    seen_touch: u64,
    /// A Ctrl + press for the open editor, its click's other buttons waited for.
    click: crate::one_click::OneClick,
    seen_landing: u64,
    /// The input lit, since when.
    lit: Option<(DeviceId, Control, Instant)>,
    /// The lit input was found on purpose (Ctrl + press): only then is it scrolled into view (a VPC axis that also
    /// presses a button would make the list jump to the button and back).
    lit_found: bool,
    /// The zones' range bars.
    bars: zone_bar::Bars,
    /// The zone whose "…" panel is open, and its name as typed.
    zone_panel: Option<ZoneKey>,
    /// Hold inputs is on (the window sets it each frame): "Edge here" works.
    pub held: bool,
    /// Hold inputs' key combination as the user sees it (the window sets it each frame).
    pub hold_key: String,
    zone_name: Option<String>,
    /// A number zone's fields as typed ("Above", "Under", its margin) and whether Advanced is open; None: from the view.
    number_fields: Option<NumberFields>,
    /// A new number zone's panel: "Above" takes the focus once.
    focus_above: bool,
    /// Where each zone was drawn this frame.
    zone_rects: HashMap<ZoneKey, egui::Rect>,
    /// Each zone's title and range bar this frame: the zone walk's spots.
    zone_parts: HashMap<ZoneKey, (egui::Rect, egui::Rect)>,
    /// The zone walk's spots, on the first zone the user can edit (DESIGN.md "Each editor's help" point 6).
    zone_walk: crate::walk_spots::WalkSpots,
    /// "Modes on the actions page"'s spots (a profile with two modes or more): (1) the tree and the stack's color line,
    /// (2) the inherited stack's three buttons, (3) the demo stack, (4) the gear.
    modes_walk: crate::walk_spots::WalkSpots,
    /// The conditions editor's walk spots and its "?".
    conditions_walk: crate::walk_spots::WalkSpots,
    /// "After the pre-map"'s spots (a device the pre-map put on vJoy): (1) an axis's output, (2) a button's line, (3)
    /// the whole page.
    premap_walk: crate::walk_spots::WalkSpots,
    /// The user clicked into the device view since it opened, or since a walk of the view ended (the window sets
    /// it): a walk of the view never starts by itself.
    pub touched: bool,
    /// The editor open on a button's action, and one to open once its action shows.
    editor: Option<Editor>,
    open_new: Option<OpenNew>,
    /// Where each action line was drawn this frame (the editor leaves it bright).
    line_rects: HashMap<ZoneKey, egui::Rect>,
    /// Where each output's card (its line and its actions) was drawn: its "···" shows while the pointer is over it.
    card_rects: HashMap<ZoneKey, egui::Rect>,
    /// The user's default styles for new actions, by kind ("Set as default").
    styles: std::collections::BTreeMap<String, NewStyle>,
    /// The merge dialog, open (DESIGN.md "Merges in the GUI and in modes").
    pub merge_form: Option<MergeForm>,
    /// The dialog of an axis moved by steps, open (DESIGN.md "Encoder to axis").
    pub stepped_form: Option<SteppedForm>,
    /// The Split creator, open.
    split_form: Option<SplitForm>,
    /// "Use {parent}'s stack?", asked.
    use_parent: Option<crate::stack_form::UseParent>,
    /// The first "+ Add" of an input in a child mode, waiting for "in {parent} or here only?".
    first_add: Option<(crate::stack_form::FirstAdd, Option<OpenNew>)>,
    /// The conditions editor, open (task K).
    conditions: Option<ConditionForm>,
    /// Its light's editor, open over it (DESIGN.md "A condition's light").
    condition_light: Option<crate::conditions_editor::LightEdit>,
    /// "Edit zone" from the conditions editor, under way.
    zone_trip: Option<ZoneTrip>,
    /// The "+ Add…" form, open ("Type a name", point 8).
    typed_form: Option<crate::typed_form::Form>,
    /// The form's last Add or Save number (its outcome comes back with it), and an "Add it" sent with its name: refused, it
    /// opens the form to say why.
    typed_ask: u32,
    typed_add_it: Option<(
        u32,
        sidestick_core::input::DeviceId,
        sidestick_core::game::typed::TypedName,
    )>,
    /// The bin's question, asked: the add-on, the name, the question.
    typed_bin: Option<(DeviceId, String, String)>,
    /// The engine was On last frame: a Switch on asks the form's name again.
    typed_was_on: bool,
    /// Each add-on's state while On (the window sets it each frame): the form says "Checked when {game} runs" otherwise.
    pub addon_states: Vec<(DeviceId, sidestick_core::game::addon::AddonState)>,
}

impl DeviceUi {
    /// The topmost open editor's walk (`tutorial::WALKS`): the conditions editor over the action editor under it. The
    /// window shows it before any tip. None while "Edit zone" is under way from the conditions editor.
    pub fn editor_walk(&self) -> Option<&'static str> {
        if self.conditions.is_some() {
            return self.zone_trip.is_none().then_some("walk_conditions");
        }
        self.editor.as_ref().and_then(Editor::walk)
    }

    /// The topmost open editor's "?" clicked: its walk, again.
    pub fn take_walk_again(&mut self) -> Option<&'static str> {
        let walk = self.editor_walk()?;
        let asked = match walk {
            "walk_conditions" => self.conditions_walk.take_again(),
            _ => self.editor.as_mut().is_some_and(Editor::take_walk_again),
        };
        asked.then_some(walk)
    }

    /// A zone the user can edit is on the view, nothing open over it: the zone walk can show.
    pub fn zone_shown(&self) -> bool {
        self.zone_walk.at(0).is_some()
    }

    /// A device the pre-map put on vJoy is on the view, nothing open over it: "After the pre-map" can show.
    pub fn premap_shown(&self) -> bool {
        self.premap_walk.at(crate::premap_walk::PAGE).is_some()
    }

    /// The profile has two modes or more, the tree on the view, nothing open over it: the mode walk can show.
    pub fn modes_shown(&self) -> bool {
        self.modes_walk.at(0).is_some()
    }

    /// `walk`'s spot for `step` this frame.
    pub fn walk_at(&self, walk: &str, step: usize) -> Option<egui::Rect> {
        match walk {
            "walk_conditions" => self.conditions_walk.at(step),
            "walk_zone" => self.zone_walk.at(step),
            "walk_premap" => self.premap_walk.at(step),
            "walk_modes_page" => self.modes_walk.at(step),
            _ => self.editor.as_ref().and_then(|e| e.walk_at(step)),
        }
    }

    /// A new frame: the view's walk spots are drawn again (none while home shows).
    pub fn clear_walks(&mut self) {
        self.zone_walk.clear();
        self.modes_walk.clear();
        self.premap_walk.clear();
        self.zone_parts.clear();
    }

    /// "After the pre-map" under way: the view on the axis or the button its `step` points at, in Default
    /// (`premap_walk::next_look`), one step a frame as each view comes back.
    pub fn premap_walk_look(&mut self, view: &DeviceView, step: usize, out: &mut Vec<Command>) {
        if view.asked != self.look {
            return;
        }
        if let Some(look) = crate::premap_walk::next_look(view, step) {
            self.go(look, out);
        }
    }

    /// "Modes on the actions page" under way: the view through the newest mode, on an inherited input
    /// (`mode_walk::next_look`), one step a frame as each view comes back.
    pub fn modes_walk_look(&mut self, view: &DeviceView, out: &mut Vec<Command>) {
        if view.asked != self.look {
            return;
        }
        if let Some(look) = crate::mode_walk::next_look(view) {
            self.go(look, out);
        }
    }

    /// The conditions editor is open: it has no undo of its own, so Ctrl+Z waits.
    pub(crate) fn conditions_open(&self) -> bool {
        self.conditions.is_some()
    }

    pub fn with_styles(styles: std::collections::BTreeMap<String, NewStyle>) -> Self {
        Self {
            styles,
            ..Self::default()
        }
    }

    /// A finger landed on a strip's part: with Ctrl, a Screen's window takes it, nothing else does.
    pub fn take_landing(
        &mut self,
        landing: Option<crate::model::Landing>,
        jump: bool,
        view: &DeviceView,
    ) {
        let Some(l) = landing.filter(|l| l.n > self.seen_landing) else {
            return;
        };
        self.seen_landing = l.n;
        if let Some(editor) = &mut self.editor
            && jump
            && self.conditions.is_none()
        {
            editor.landed(view, l.on);
        }
    }

    /// A touch from press to find: lights its input; with Ctrl held, the view jumps there (DESIGN.md
    /// "GUI", views and navigation, point 7). Only the profile's devices count. True when it took a new one.
    /// An editor with an input to fill takes it instead and the view stays: a button once its click is over ([`crate::one_click`]).
    pub fn take_touch(
        &mut self,
        touches: &[Touch],
        jump: bool,
        view: &DeviceView,
        out: &mut Vec<Command>,
    ) -> bool {
        let seen = self.seen_touch;
        self.seen_touch = touches.last().map_or(seen, |t| t.n.max(seen));
        let new = (touches.iter())
            .filter(|t| t.n > seen && view.devices.iter().any(|d| d.id == t.device));
        let last = new.clone().next_back();
        if let Some(t) = last {
            self.lit = Some((t.device, t.control, Instant::now()));
        }
        if self.fills_from_press() {
            self.lit_found &= last.is_none();
            for t in new.filter(|_| jump) {
                let input = InputRef {
                    device: t.device,
                    control: t.control,
                };
                match t.control {
                    Control::Button(_) => self.click.press(input, t.at),
                    _ => self.fill(view, input),
                }
            }
            if let Some(input) = self.click.take(Instant::now()) {
                self.fill(view, input);
            }
            return last.is_some();
        }
        self.click.forget();
        let Some(t) = last else { return false };
        self.lit_found = jump;
        if jump {
            self.go(
                Look {
                    device: Some(t.device),
                    input: Some(t.control),
                    ..self.look
                },
                out,
            );
        }
        true
    }

    /// How long until a Ctrl + press fills its field: the window draws again then.
    pub fn click_in(&self) -> Option<Duration> {
        self.click.left(Instant::now())
    }

    /// Whether what's open takes an input with Ctrl + press: the conditions editor, a macro's, a saturation's, a trim's or a Screen's,
    /// an axis set by a button, a dialog with input fields.
    fn fills_from_press(&self) -> bool {
        let editor =
            |e: &Editor| e.is_macro() || e.is_modifier() || e.is_screen() || e.sets_an_axis();
        self.conditions.is_some()
            || self.editor.as_ref().is_some_and(editor)
            || self.stepped_form.is_some()
            || self.merge_form.is_some()
    }

    /// Ctrl + press (or move, or turn) on `input`, for what's open. The conditions editor first: it opens over the others
    /// (DESIGN.md "GUI", point 5).
    fn fill(&mut self, view: &DeviceView, input: InputRef) {
        if let Some(form) = &mut self.conditions {
            form.picked(input, &self.live);
            return;
        }
        if let Some(editor) = &mut self.editor {
            if editor.is_macro() {
                editor.pick(input);
                return;
            }
            if editor.is_modifier() || editor.is_screen() || editor.sets_an_axis() {
                editor.touched(view, input);
                return;
            }
        }
        if let Some(form) = &mut self.stepped_form {
            form.pressed(view, input);
        }
        if let Some(form) = &mut self.merge_form {
            form.touched(view, input);
        }
    }

    /// The device lit by the last touch and how much (1 just touched, fading to 0): home lights its card.
    pub fn lit_device(&self) -> Option<(DeviceId, f32)> {
        let (device, _, _) = self.lit?;
        Some((device, self.lit(device, None))).filter(|&(_, glow)| glow > 0.0)
    }

    /// How lit `device` (and `control`, if given) is now: 1 just touched, fading to 0.
    fn lit(&self, device: DeviceId, control: Option<Control>) -> f32 {
        match self.lit {
            Some((d, c, at)) if d == device && control.is_none_or(|x| x == c) => {
                (1.0 - at.elapsed().as_secs_f32() / LIT_FOR.as_secs_f32()).max(0.0)
            }
            _ => 0.0,
        }
    }

    /// Look somewhere else: kept here, and sent to the controller, which builds the view for it.
    fn go(&mut self, look: Look, out: &mut Vec<Command>) {
        if look != self.look {
            self.look = look;
            out.push(Command::Look(look));
        }
    }

    /// Ctrl + click in the live output: `show`, the input lit and scrolled to in the inputs list, as Ctrl + press does
    /// (else its actions show with its row out of sight).
    pub fn find(
        &mut self,
        place: crate::home::Place,
        modes: &[crate::model::ModeLine],
        out: &mut Vec<Command>,
    ) {
        let (_, input) = place;
        self.lit = Some((input.device, input.control, Instant::now()));
        self.lit_found = true;
        self.show(place, modes, out);
    }

    /// A place named by go / no-go (a missing preset's input): that mode, device and input. `modes`: the view's, to
    /// name the mode by its hidden ID.
    pub fn show(
        &mut self,
        (mode, input): crate::home::Place,
        modes: &[crate::model::ModeLine],
        out: &mut Vec<Command>,
    ) {
        let key = modes.iter().find(|l| l.mode.id == mode).map(|l| l.mode.key);
        self.go(
            Look {
                mode: key,
                live: false,
                held: false,
                device: Some(input.device),
                input: Some(input.control),
            },
            out,
        );
    }

    /// A "+ Add" item that opens a dialog: the Split creator on `at` (a merge is made from the input's "···").
    fn open_dialog(&mut self, pick: Option<AddPick>, view: &DeviceView, at: StackAt) {
        match pick {
            Some(AddPick::Split) => {
                let start = view.splits.get(at.block);
                self.split_form = start.map(|s| SplitForm::new(at, view.reading, *s))
            }
            None => {}
        }
    }

    /// Look through `mode` (its hidden ID), not following the engine (the LED canvas's layers).
    pub fn look_mode(&mut self, mode: sidestick_core::profile::ItemId, out: &mut Vec<Command>) {
        let look = Look {
            mode: Some(mode),
            live: false,
            ..self.look
        };
        self.go(look, out);
    }

    /// The editor holds a cycle it can't save yet (a row with no value).
    pub fn holds_cycle(&self) -> bool {
        self.editor.as_ref().is_some_and(Editor::holds_cycle)
    }

    /// Ctrl+Z on a cycle the editor holds: back to its last saved version (true: the Ctrl+Z is used here).
    pub fn undo_held(&mut self) -> bool {
        self.editor.as_mut().is_some_and(Editor::undo_held)
    }

    /// A command of the user's renamed in the controls catalogue over this view: an editor open on it follows.
    pub fn command_renamed(&mut self, game: &str, old: &str, new: &str) {
        if let Some(editor) = &mut self.editor {
            editor.typed_renamed(game, old, new);
        }
    }

    /// The window left the device view without its shade (the tray's Switch off, a toast, the LED editor's go-home): the
    /// "+ Add…" form closes, its name forgotten by the add-on while On, the bin's question with it (else it stays,
    /// "Checking…" forever after an Off and On).
    pub fn left(&mut self, on: bool, out: &mut Vec<Command>) {
        if let Some(mut form) = self.typed_form.take()
            && let Some(def) = form.closing().filter(|_| on)
        {
            out.push(Command::TypedTry {
                device: form.device,
                def,
            });
        }
        self.typed_bin = None;
        self.typed_add_it = None;
        self.typed_was_on = on;
    }

    /// A device card's click on home: open that device.
    pub fn open(&mut self, device: sidestick_core::input::DeviceId, out: &mut Vec<Command>) {
        let look = Look {
            device: Some(device),
            input: None,
            ..self.look
        };
        self.look = look;
        out.push(Command::Look(look));
    }
}

/// What the header asks the window.
pub enum Go {
    Home,
    /// Switch on clicked while only "anyway" allows it: the window asks first.
    Confirm,
    /// A link in go / no-go clicked: look there.
    Place(crate::home::Goto),
}

/// The header: "← Home" on the left, the engine's switch on the right. "Switch on" keeps the view. Go / no-go shows here
/// too, under the switch, as on home: refused, the switch is grayed; "anyway" asks first.
#[allow(clippy::too_many_arguments)]
pub fn header(
    ui: &mut egui::Ui,
    w: &Words,
    home: &crate::model::HomeView,
    (state, why): (EngineState, Option<&str>),
    issues: &mut crate::issues::Issues,
    live: &crate::live::LiveUi,
    anchors: &mut std::collections::BTreeMap<&'static str, egui::Rect>,
    out: &mut Vec<Command>,
) -> Option<Go> {
    let mut go = None;
    ui.horizontal(|ui| {
        if ui.button(w.get("device.home", &[])).clicked() {
            go = Some(Go::Home);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (command, hint) = match state {
                EngineState::Off | EngineState::Stopping => (Command::SwitchOn, "engine.click_on"),
                _ => (Command::SwitchOff, "engine.click_off"),
            };
            let enabled = match state {
                EngineState::Stopping => false,
                EngineState::Off => true,
                _ => true,
            };
            crate::live::held_line(ui, w, live, out);
            // The on-air button right of the switch, as on home (DESIGN.md "Live output display", point 1).
            crate::live::on_air(ui, w, state, live, anchors);
            ui.add_space(4.0);
            // Refused by the setup: a click opens the doctor.
            let hint = match state == EngineState::Off
                && home.verdict.as_ref().is_some_and(|v| !v.allows(true))
            {
                true => "engine.click_on_refused",
                false => hint,
            };
            let switch = crate::home::engine_switch(ui, state, enabled)
                .hint(w.get(hint, &[]))
                .disabled_hint(w.get("go.see_why", &[]));
            if switch.clicked() {
                if crate::home::needs_confirming(home, command == Command::SwitchOn) {
                    go = Some(Go::Confirm);
                } else {
                    // Switched on here, the view stays: On is live editing.
                    out.push(command);
                }
            }
            crate::home::state_label(ui, w, home, issues, state, switch.rect);
            if let Some(place) =
                crate::home::go_no_go(ui.ctx(), w, home, issues, (state, why), switch.rect, out)
            {
                go = Some(Go::Place(place));
            }
        });
    });
    go
}

fn color(c: Color) -> Color32 {
    Color32::from_rgb(c.r, c.g, c.b)
}

/// The view below the header.
pub fn body(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    has_profile: bool,
    state: EngineState,
    dui: &mut DeviceUi,
    out: &mut Vec<Command>,
) {
    follow(view, state, dui, out);
    if dui.lit.is_some_and(|(_, _, at)| at.elapsed() < LIT_FOR) {
        ui.ctx().request_repaint_after(Duration::from_millis(30));
    }
    let device = view
        .device
        .and_then(|id| view.devices.iter().find(|d| d.id == id));
    let device_color = device.map_or(DARK.line, |d| theme::device(d.color));
    // With game states: the one in charge while On, else Default (Off too).
    let charge = if view.game_states.is_empty() {
        None
    } else {
        (dui.mix.game_state.clone())
            .filter(|_| state == EngineState::On)
            .or_else(|| {
                view.modes.first().map(|d| crate::model::LiveLayer {
                    key: d.mode.key,
                    name: d.mode.name.clone(),
                    color: d.mode.color,
                })
            })
    };
    location(ui, w, view, device_color, charge.as_ref(), &dui.addons);
    if !has_profile {
        ui.label(RichText::new(w.get("device.no_profile", &[])).color(DARK.muted));
        ui.add_space(8.0);
    }
    // Three columns in fixed rectangles (egui takes an allocated size as a minimum: a long line would push the
    // stack column off the window).
    // The columns end a little above the status bar, their bottom edge drawn.
    let area = ui.available_rect_before_wrap();
    let area = area.with_max_y(area.max.y - COLUMNS_GAP_BELOW);
    let rest = (area.width() - LEFT_WIDTH - 2.0 * GAP).max(200.0);
    let inputs_width = rest * 0.46;
    let column = |x: f32, width: f32| {
        egui::Rect::from_min_size(
            Pos2::new(area.left() + x, area.top()),
            Vec2::new(width, area.height()),
        )
    };
    let left = column(0.0, LEFT_WIDTH);
    let middle = column(LEFT_WIDTH + GAP, inputs_width);
    let right = column(LEFT_WIDTH + 2.0 * GAP + inputs_width, rest - inputs_width);
    // The devices kept at the column's bottom: they don't move with the list above them. Their
    // height as drawn last frame (a first guess before), at most half the column (then they scroll too).
    let guess = 30.0 + view.in_profile().count() as f32 * 40.0;
    let devices_h = (if dui.devices_height > 0.0 {
        dui.devices_height
    } else {
        guess
    })
    .min(left.height() * 0.5);
    let top = egui::Rect::from_min_max(
        left.min,
        Pos2::new(left.right(), left.bottom() - devices_h - 12.0),
    );
    let bottom =
        egui::Rect::from_min_max(Pos2::new(left.left(), left.bottom() - devices_h), left.max);
    in_rect(ui, top, |ui| {
        // The mode rows and the cards end short of the bar (`mode_row`, `card_row`).
        theme::own_scroll_room(ui);
        egui::ScrollArea::vertical()
            .id_salt("left")
            .show(ui, |ui| left_column(ui, w, view, dui, out));
    });
    in_rect(ui, bottom, |ui| {
        theme::own_scroll_room(ui);
        egui::ScrollArea::vertical()
            .id_salt("left devices")
            .show(ui, |ui| {
                devices_list(ui, w, view, dui, out);
                let h = ui.min_rect().height();
                if (h - dui.devices_height).abs() > 0.5 {
                    dui.devices_height = h;
                    ui.ctx().request_repaint();
                }
            });
    });
    // Stacks are edited while Off or On (the controller checks again).
    let editing = has_profile && matches!(state, EngineState::Off | EngineState::On);
    in_rect(ui, middle, |ui| {
        theme::own_scroll_room(ui);
        inputs(ui, w, view, device_color, editing, dui, out)
    });
    // "Modes on the actions page": its demo (third tip) draws the inherited stack as this mode's own new one, a preview:
    // drawn with editing off, through a scratch DeviceUi whose commands are dropped, under the walk's shade (which takes
    // every click). Nothing reaches the profile, the engine or the undo list.
    let demo = (dui.modes_demo)
        .then(|| (view.stack.as_ref()).and_then(|s| crate::mode_walk::preview(view, s)))
        .flatten();
    // Its second tip lights the whole stack too, its three buttons in it: the grayed stack stays readable.
    if view.modes.len() >= 2 {
        dui.modes_walk.mark(1, right);
        dui.modes_walk.mark(2, right);
    }
    in_rect(ui, right, |ui| {
        trail(ui, "stack", device_color, |ui| match (&demo, &view.stack) {
            (Some(p), _) => {
                let mut scratch = DeviceUi::default();
                let mut dropped = Vec::new();
                stack_column(ui, w, view, p, view.mode, false, &mut scratch, &mut dropped);
            }
            (None, Some(stack)) => stack_column(ui, w, view, stack, view.mode, editing, dui, out),
            (None, None) => {
                moves(ui, w, view, dui, out);
                screens_here(ui, w, view, dui, out);
                if view.moves.is_empty() {
                    ui.label(RichText::new(w.get("device.nothing", &[])).color(DARK.muted));
                }
                // Nothing anywhere up the tree: "+ Add" gives the input its first stack, here (a merged
                // source's goes on its merge).
                if let (true, Some(device), Some(control)) = (editing, view.device, view.input) {
                    ui.add_space(8.0);
                    let line = view.inputs.iter().find(|l| l.control == control);
                    let merge = line.and_then(|l| l.merge.as_ref()).filter(|t| t.here);
                    let stepped = line.and_then(|l| l.stepped.as_ref()).filter(|t| t.here);
                    let input = match (merge, stepped) {
                        (Some(t), _) => merge_input(t.index),
                        (_, Some(t)) => stepped_input(t.index),
                        _ => InputRef { device, control },
                    };
                    let at = StackAt {
                        mode: view.mode,
                        input,
                        block: 0,
                    };
                    // In a child mode, the pick waits for "in {parent} or here only?".
                    let parent = view
                        .modes
                        .iter()
                        .find(|m| m.mode.id == view.mode)
                        .and_then(|m| m.parent.clone());
                    let (mut picked, mut opened) = (Vec::new(), None);
                    let pick = add_menu(
                        ui,
                        w,
                        at,
                        "device.add",
                        Next::default(),
                        led_offer(view, at, None),
                        new_zone(view, at),
                        crate::screen_form::from_game(view, at.input),
                        view,
                        view.brightness,
                        screen_offer(view, at, None),
                        &dui.styles,
                        &mut picked,
                        &mut opened,
                    );
                    match parent {
                        Some(parent) if !picked.is_empty() => {
                            let ask = crate::stack_form::FirstAdd {
                                commands: picked,
                                parent,
                            };
                            dui.first_add = Some((ask, opened));
                        }
                        _ => {
                            out.extend(picked);
                            if opened.is_some() {
                                dui.open_new = opened;
                            }
                        }
                    }
                    dui.open_dialog(pick, view, at);
                }
            }
        });
    });
    // An inherited stack blurs on hover and brings Edit / Copy / New, Off and On alike:
    // while On it copies into the mode shown, as Off does.
    if let (true, true, Some(stack), Some(device)) =
        (editing, has_profile, &view.stack, view.device)
        && stack.from.id != view.mode
        && demo.is_none()
    {
        let hovered = ui.rect_contains_pointer(right) || dui.hold_hover;
        if hovered {
            blur(ui, w, view, stack, device, right, dui, out);
        }
    }
    // The Split creator (Off or On), on "Device · input".
    if let Some(form) = &mut dui.split_form {
        let device = view
            .devices
            .iter()
            .find(|d| Some(d.id) == view.device)
            .map_or("", |d| d.label.as_str());
        let place = format!(
            "{device} · {}",
            describe::input_at(w, &view.games, form.at.input)
        );
        if !(editing && crate::split_dialog::show(ui.ctx(), w, &place, &view.driven, form, out)) {
            dui.split_form = None;
        }
    }
    // The merge dialogs (Off or On).
    if let Some(form) = &mut dui.merge_form
        && !(editing && crate::merge_dialog::show(ui.ctx(), w, view, form, out))
    {
        dui.merge_form = None;
    }
    if let Some(form) = &mut dui.stepped_form
        && !(editing && crate::stepped_dialog::show(ui.ctx(), w, view, &dui.live, form, out))
    {
        dui.stepped_form = None;
    }
    // The stack header's questions: named with the input and the mode looked at.
    let input_name = view.input.map_or_else(String::new, |c| named(w, view, c));
    let here_name = view
        .modes
        .iter()
        .find(|m| m.mode.id == view.mode)
        .map_or_else(String::new, |m| m.mode.name.clone());
    let names = (input_name.as_str(), here_name.as_str());
    if let Some(ask) = &dui.use_parent {
        use crate::stack_dialog::Answer;
        let answer = if editing {
            crate::stack_dialog::use_parent(ui.ctx(), w, ask, names)
        } else {
            Some(Answer::Cancel)
        };
        if let Some(answer) = answer
            && let Some(ask) = dui.use_parent.take()
            && matches!(answer, Answer::Parent)
        {
            // The view stays (moving to the parent is confusing).
            out.push(ask.command());
        }
    }
    if let Some((ask, _)) = &dui.first_add {
        use crate::stack_dialog::Answer;
        let answer = if editing {
            crate::stack_dialog::first_add(ui.ctx(), w, ask, names)
        } else {
            Some(Answer::Cancel)
        };
        if let Some(answer) = answer
            && let Some((ask, opened)) = dui.first_add.take()
        {
            match answer {
                Answer::Parent => {
                    let parent = ask.parent.id;
                    let parent_key = ask.parent.key;
                    out.extend(ask.answer(true));
                    dui.open_new = opened.map(|mut o| {
                        o.at.mode = parent;
                        o
                    });
                    dui.go(
                        Look {
                            mode: Some(parent_key),
                            live: false,
                            held: false,
                            device: view.device,
                            input: view.input,
                        },
                        out,
                    );
                }
                Answer::Here => {
                    out.extend(ask.answer(false));
                    if opened.is_some() {
                        dui.open_new = opened;
                    }
                }
                Answer::Cancel => {}
            }
        }
    }
    // "Edit zone" from the conditions editor (task K): the view goes to the zone's axis (a merge's first axis), opens
    // its panel there, then comes back once it's closed; the editor waits meanwhile.
    if let Some(z) = dui.conditions.as_mut().and_then(|f| f.edit_zone.take())
        && let Some(axis) = view.zones.get(z).and_then(|zone| zone.axis)
    {
        let shown = view.shown_on(axis);
        let back = dui.look;
        dui.zone_trip = Some(ZoneTrip {
            zone: z,
            back,
            open: false,
            since: Instant::now(),
        });
        dui.go(
            Look {
                device: Some(shown.device),
                input: Some(shown.control),
                live: false,
                ..back
            },
            out,
        );
    }
    if let Some(trip) = dui.zone_trip {
        if !trip.open {
            let key = view.stack.iter().flat_map(|s| &s.blocks).find_map(|b| {
                let at = b.at?;
                (b.zones.iter())
                    .find(|zone| zone.zone == trip.zone)
                    .map(|zone| (at, zone.action))
            });
            if let Some(key) = key {
                dui.zone_panel = Some(key);
                dui.zone_trip = Some(ZoneTrip { open: true, ..trip });
            } else if trip.since.elapsed() > Duration::from_secs(2) {
                dui.zone_trip = None;
                dui.go(trip.back, out);
            }
        } else if dui.zone_panel.is_none() {
            dui.zone_trip = None;
            dui.go(trip.back, out);
        }
    }
    typed_name(ui.ctx(), w, view, state, dui, out);
    // A zone's "…" panel: centered, floating.
    if let Some(key) = dui.zone_panel {
        let over = egui::Rect::from_min_max(left.min, Pos2::new(middle.right(), area.bottom()));
        zone_panel(ui.ctx(), w, view, key, over, dui, out);
    }
    // A new zone on a game number: its panel opens once the view shows it, "Above" focused (the sketch's "A new zone").
    if let Some(o) = dui.open_new.as_ref().filter(|o| o.number) {
        if let Some(key) = o.zone(view) {
            dui.zone_panel = Some(key);
            dui.zone_name = None;
            dui.number_fields = None;
            dui.focus_above = true;
            dui.open_new = None;
        } else if o.since.elapsed() > Duration::from_secs(2) {
            dui.open_new = None;
        }
    }
    // An action just added (a key, the mouse, a switch): its editor opens once the view shows it.
    if let Some(o) = &dui.open_new {
        let shown = o.stack(view).and_then(|at| {
            let (index, action) = o.action(view, at)?;
            Editor::fits(&action).then_some((at, index, action))
        });
        if let Some((at, index, action)) = shown {
            let mut editor = Editor::new(at, index, action).fresh(o.fresh);
            editor.name_screen(crate::game_lines::find(&view.games, at.input).map(|g| {
                g.label
                    .clone()
                    .unwrap_or_else(|| crate::game_lines::name(w, g))
            }));
            editor.key_taken(view);
            dui.editor = Some(editor);
            dui.open_new = None;
        } else if o.since.elapsed() > Duration::from_secs(2) {
            dui.open_new = None;
        }
    }
    // While its conditions are edited over it ("Conditions (n)"), the action editor steps aside: back on Done.
    if dui.conditions.is_none()
        && let Some(editor) = &mut dui.editor
    {
        // A Screen moves in its stack as an LED action above it goes or comes back.
        editor.stay(view, ui.input(|i| i.pointer.any_down()));
        // The profile's version, so an undo or redo shows in the open editor.
        if !editor.moving()
            && let Some(shown) = shown_action(view, editor.at, editor.index)
        {
            editor.follow(&shown, ui.input(|i| i.pointer.any_down()));
        }
        editor.others = stack_others(view, editor.at, editor.index);
        editor.addons = std::sync::Arc::clone(&view.addon_commands);
        editor.driven.clone_from(&view.game_driven);
        editor.range_followed = view.range_followed;
        editor.rest_calibrated = view.rest_calibrated;
        let line = dui.line_rects.get(&(editor.at, editor.index)).copied();
        // The stick now, for the curve's live dot (point 4); a merge worked out from its sources.
        let live = condition_form::axis_value(editor.at.input, &dui.live, view);
        // Linked to its preset's shared condition: the editor says so in a footnote.
        let note = shown_shared(view, editor.at, editor.index)
            .filter(|s| s.linked)
            .map(|s| shared_words(w, view, editor.when(), Some(s.uses)));
        // The LED action's editor reads the canvases and the LED presets (point 16).
        let led = led_view(w, view, editor.at);
        let mut mac = macro_view(w, view, editor.at);
        // Record (O step 3): only while Off; the device buttons held now, read as the live views read them.
        mac.off = state == EngineState::Off;
        editor.off = mac.off;
        mac.held = dui.live.buttons.iter().copied().collect();
        // The cycle's editor: the input in words, the vJoy buttons used (a new row takes another).
        // The add-ons by their tab's name ("MSFS"): "Follows ⌄" groups the inputs by add-on (step 5).
        let addons = crate::cycle_sync::addon_names(&view.devices);
        let cyc = crate::cycle_editor::CycleView {
            input: mac.input.clone(),
            used: &view.vjoy_buttons,
            vjoy: view.vjoy_for.unwrap_or(sidestick_core::output::VJoyId(1)),
            off: mac.off,
            games: &view.games,
            addons: &addons,
            commands: &view.addon_commands,
            view,
        };
        let sat = modifier_view(w, view, &dui.live, editor.at, editor.index, live);
        let scr = screen_view(w, view, &dui.live, editor.at, live);
        if !editing
            || !action_editor::show(
                ui.ctx(),
                w,
                &view.modes,
                &view.presets,
                editor,
                line,
                out,
                live,
                note.as_deref(),
                Some(&led),
                Some(&mac),
                Some(&cyc),
                sat.as_ref(),
                Some(&scr),
            )
        {
            // "Set as default" ticked: new ones of that kind start like this from now on.
            if let Some((kind, style)) = editor.chosen_default() {
                dui.styles.insert(kind.to_string(), style);
                out.push(Command::SaveNewStyle(kind.to_string(), style));
            }
            let go = editor.take_go();
            dui.editor = None;
            if let Some((mode, place)) = go {
                let look = Look {
                    mode: Some(mode),
                    live: false,
                    held: false,
                    device: Some(place.device),
                    input: Some(place.control),
                };
                dui.go(look, out);
            }
        } else if editor.conditions_asked {
            editor.conditions_asked = false;
            let title = action_title(w, view, editor.at, editor.index);
            let form =
                ConditionForm::new(editor.at, Some(editor.index), title, editor.when().clone());
            dui.conditions = Some(form);
        }
    }
    // The conditions editor (task K): what it edits left bright, a zone's card or an action's line.
    if dui.zone_trip.is_none()
        && let Some(form) = &mut dui.conditions
    {
        let line = form.action.and_then(|i| {
            (dui.line_rects.get(&(form.at, i)))
                .or_else(|| dui.zone_rects.get(&(form.at, i)))
                .copied()
        });
        if !editing
            || !crate::conditions_editor::show(
                ui.ctx(),
                w,
                view,
                &dui.live,
                form,
                line,
                (&led_view(w, view, form.at), &mut dui.condition_light),
                &mut dui.conditions_walk,
                out,
            )
        {
            // Closed without its own close (no longer editable): the group it opened is closed all the same.
            if !editing && !form.made.is_empty() {
                out.push(Command::EditGroup(false));
            }
            dui.conditions = None;
            dui.condition_light = None;
        }
    }
    // The zone walk's spots (DESIGN.md "Each editor's help" point 6): the first zone the user can edit, none while its
    // panel, an editor or a dialog is open. (1) its bar, (2) its actions, (3) its bar again, (4) its title (the panel).
    dui.zone_walk.clear();
    let dialog = dui.zone_panel.is_some()
        || dui.editor.is_some()
        || dui.conditions.is_some()
        || dui.merge_form.is_some()
        || dui.stepped_form.is_some()
        || dui.use_parent.is_some()
        || dui.first_add.is_some()
        || dui.split_form.is_some();
    if dialog {
        dui.modes_walk.clear();
    }
    if editing
        && !dialog
        && let Some(key) = view
            .stack
            .iter()
            .flat_map(|s| &s.blocks)
            .filter(|_| view.stack.as_ref().is_some_and(|s| s.from.id == view.mode))
            .find_map(|b| {
                let at = b.at?;
                (b.zones.iter())
                    .map(|z| (at, z.action))
                    .find(|k| dui.zone_parts.contains_key(k) && dui.zone_rects.contains_key(k))
            })
    {
        let card = dui.zone_rects[&key];
        let (head, bar) = dui.zone_parts[&key];
        dui.zone_walk.whole(card);
        dui.zone_walk.mark(0, bar);
        let body = egui::Rect::from_min_max(Pos2::new(card.left(), bar.bottom()), card.max);
        if body.height() > 8.0 {
            dui.zone_walk.mark(1, body);
        }
        dui.zone_walk.mark(2, bar);
        dui.zone_walk.mark(3, head);
    }
    // The other editing tips wait too while a zone's panel, an editor or a dialog is open.
    if dialog {
        for tip in ["curves", "driven", "shared"] {
            dui.anchors.remove(tip);
        }
    }
    // "After the pre-map"'s spots (DESIGN.md "Each editor's help" point 6): up on a device the pre-map put on vJoy (by its
    // inputs, not by the stack shown: the walk moves the view between its tips), none while a panel, an editor or a dialog
    // is open. (1) the axis's output, (2) the button's line, (3) the whole page.
    if editing && !dialog && crate::premap_walk::up(view) {
        dui.premap_walk.whole(area);
        for (step, anchor) in [
            (crate::premap_walk::AXIS, "premap_output"),
            (crate::premap_walk::BUTTON, "premap_button"),
        ] {
            if let Some(&r) = dui.anchors.get(anchor) {
                dui.premap_walk.mark(step, r);
            }
        }
    }
    // The faint values' tip (DESIGN.md "Faint or own values"): the first time one shows in an editor, over it.
    dui.anchors.remove("faint");
    if editing
        && dui.conditions.is_none()
        && let Some(rect) = dui.editor.as_ref().and_then(|e| e.faint_at())
    {
        dui.anchors.insert("faint", rect);
    }
    ui.allocate_rect(area, Sense::hover());
}

/// A zone's panel (DESIGN.md "The stack editor", point 8; sketch `docs/gui/zone-editor.html`): its name with
/// "used by N", the bigger bar with the axis's other zones faint, conditions and "Advanced" (later), Done. Centered,
/// floating; the rest of the GUI is darkened but the zone.
#[allow(clippy::too_many_arguments)]
fn zone_panel(
    ctx: &egui::Context,
    w: &Words,
    view: &DeviceView,
    key: ZoneKey,
    over: egui::Rect,
    dui: &mut DeviceUi,
    out: &mut Vec<Command>,
) {
    let found = view.stack.iter().flat_map(|s| &s.blocks).find_map(|b| {
        (b.at == Some(key.0))
            .then(|| b.zones.iter().find(|z| z.action == key.1).map(|z| (b, z)))
            .flatten()
    });
    let Some((block, zone)) = found else {
        dui.zone_panel = None;
        dui.zone_name = None;
        dui.number_fields = None;
        return;
    };
    // Escape: not while a field is typed in (its old value comes back, then a second Escape closes), a dropdown is
    // open or a question is over it.
    let mut close = crate::theme::escape_closes(ctx);
    // The shade: everything but the zone, which stays bright beside the panel. A click on it closes the panel.
    let screen = ctx.content_rect();
    let hole = dui.zone_rects.get(&key).map_or(
        egui::Rect::from_min_size(screen.min, egui::Vec2::ZERO),
        |r| r.expand(4.0),
    );
    egui::Area::new(egui::Id::unique("zone-shade"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let shade = Color32::from_black_alpha(140);
            ui.allocate_exact_size(screen.size(), Sense::hover());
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
                    ui.painter().rect_filled(r, 0.0, shade);
                    // A click beside it lands on the shade and does nothing: the panel holds a form and stays open
                    // (DESIGN.md "Dialogs and the keys").
                    ui.interact(r, egui::Id::unique(("zone-shade", i)), Sense::click());
                }
            }
        });
    let width = over.width().min(480.0);
    let name_now = dui.zone_name.get_or_insert_with(|| zone.name.clone());
    let mut rename = None;
    let mut range = None;
    // A number zone's edits: its range and margin, "Use km/h".
    let mut number_edit = None;
    let mut unit_edit = None;
    // The conditions editor, opened from the panel's button: the panel closes, the editor opens in its place.
    let mut open_conditions = None;
    // Centered on the screen when it opens, then floating: drag it by its background.
    egui::Area::new(egui::Id::unique(("zone-panel", key.0, key.1)))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(screen.center())
        .movable(true)
        .show(ctx, |ui| {
            Frame::new()
                .fill(DARK.card)
                .stroke(Stroke::new(OUTLINE * 0.5, DARK.muted))
                .corner_radius(CornerRadius::same(RADIUS))
                .inner_margin(Margin::symmetric(16, 14))
                .show(ui, |ui| {
                    ui.set_width(width - 32.0);
                    // A zone on a game number: its range typed in the number's unit, no bar (sketch
                    // `docs/gui/number-zone-editor.html`).
                    if let Some(number) = &zone.number {
                        // Read again when the view moved under them (an undo, a send): Done never sends a stale text.
                        if (dui.number_fields.as_ref())
                            .is_none_or(|f| f.from != NumberFields::source(number))
                        {
                            let advanced = dui.number_fields.as_ref().is_some_and(|f| f.advanced);
                            let mut fresh = NumberFields::of(number);
                            fresh.advanced |= advanced;
                            dui.number_fields = Some(fresh);
                        }
                        let fields = dui
                            .number_fields
                            .get_or_insert_with(|| NumberFields::of(number));
                        let focus = std::mem::take(&mut dui.focus_above);
                        let done =
                            number_body(ui, w, view, key, zone, number, (name_now, fields, focus));
                        rename = done.rename;
                        number_edit = done.range;
                        unit_edit = done.unit;
                        open_conditions = done.conditions;
                        close |= done.close;
                        return;
                    }
                    // The context, everything else being dark: "Zone · VMAX throttle Throttle · one-sided, 0 … 100 %".
                    let device = view
                        .device
                        .and_then(|id| view.devices.iter().find(|d| d.id == id));
                    let place = format!(
                        "{} {}",
                        device.map_or("", |d| d.label.as_str()),
                        describe::input_at(w, &view.games, key.0.input)
                    );
                    let travel = if zone.one_sided {
                        "device.zone_panel.one_sided"
                    } else {
                        "device.zone_panel.centered"
                    };
                    ui.label(
                        RichText::new(w.get(
                            "device.zone_panel.context",
                            &[("place", &place), ("travel", &w.get(travel, &[]))],
                        ))
                        .color(DARK.muted),
                    );
                    ui.add_space(6.0);
                    rename = zone_name_row(ui, w, name_now, zone);
                    ui.add_space(8.0);
                    let others: Vec<(f64, f64, String)> = block
                        .zones
                        .iter()
                        .filter(|z| z.action != key.1)
                        .map(|z| (z.low, z.high, z.name.clone()))
                        .collect();
                    let live = zone_live(&mut dui.bars, &dui.live, view, key, zone);
                    range = zone_bar::bar(
                        ui,
                        &mut dui.bars,
                        key,
                        (zone.low, zone.high),
                        zone.one_sided,
                        true,
                        &others,
                        true,
                        live,
                    )
                    // Shown in the axis's reading, stored in device space (Z2).
                    .map(|r| from_shown_range(r, zone.reading));
                    // "Edge here" (DESIGN.md "Hold inputs" (4)): the whole zone moves, its nearest edge on the held
                    // position. Grayed while nothing is held.
                    let held_at = (dui.held)
                        .then(|| condition_form::axis_value(key.0.input, &dui.live, view))
                        .flatten()
                        .map(sidestick_core::travel::Travel::from_raw);
                    ui.add_space(4.0);
                    let button = ui.add_enabled(
                        held_at.is_some(),
                        egui::Button::new(w.get("device.zone_panel.edge_here", &[])),
                    );
                    let button = match held_at {
                        Some(at) => {
                            let shown = w.number(at.shown(zone.reading), 0);
                            button
                                .hint(w.get("device.zone_panel.edge_here_hint", &[("at", &shown)]))
                        }
                        None => button.disabled_hint(w.get(
                            "device.zone_panel.edge_here_first",
                            &[("key", &dui.hold_key)],
                        )),
                    };
                    if button.clicked()
                        && let Some(at) = held_at
                    {
                        let now = from_shown_range((zone.low, zone.high), zone.reading);
                        range = Some(sidestick_core::travel::edge_here(now, at));
                    }
                    ui.add_space(6.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        // The conditions editor for this zone, as its menu opens it.
                        if ui
                            .button(w.get("device.zone_panel.conditions", &[]))
                            .clicked()
                        {
                            open_conditions = Some(zone_conditions(w, view, key, zone));
                        }
                        ui.add_enabled(
                            false,
                            egui::Button::new(w.get("device.zone_panel.advanced", &[])),
                        )
                        .disabled_hint(w.get("device.zone_panel.advanced_later", &[]));
                        // 1 % of the travel on every axis, as Z3 says it (never "2 %" on a
                        // centered axis: the same distance in the bar's own numbers).
                        let margin = "1";
                        ui.label(
                            RichText::new(
                                w.get("device.zone_panel.lets_go", &[("margin", margin)]),
                            )
                            .color(DARK.faint),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button(w.get("device.zone_panel.done", &[])).clicked() {
                                close = true;
                            }
                        });
                    });
                });
        });
    let at = Some(key.0);
    if let Some(name) = rename {
        out.push(Command::StackEdit {
            at: key.0,
            edit: StackEdit::ZoneName {
                action: key.1,
                name,
            },
        });
    }
    if let Some((low, high)) = range
        && let Some(at) = at
    {
        out.push(Command::StackEdit {
            at,
            edit: StackEdit::ZoneRange {
                action: key.1,
                low,
                high,
            },
        });
    }
    if let Some(range) = number_edit {
        out.push(Command::StackEdit {
            at: key.0,
            edit: StackEdit::NumberRange {
                action: key.1,
                range,
            },
        });
    }
    if let Some(unit) = unit_edit {
        out.push(Command::StackEdit {
            at: key.0,
            edit: StackEdit::ZoneUnit {
                action: key.1,
                unit,
            },
        });
        // Its words change with it: the fields are read again from the view.
        dui.number_fields = None;
    }
    if let Some(form) = open_conditions {
        dui.conditions = Some(form);
        close = true;
    }
    if close {
        dui.zone_panel = None;
        dui.zone_name = None;
        dui.number_fields = None;
        dui.focus_above = false;
        dui.bars.release();
    }
}

/// "Type a name" (IDEAS.md points 7 and 8): the "+ Add…" form while open, an "Add it" refused opening it, the bin's
/// question. The form closes when the view leaves its add-on (its name forgotten by the add-on).
fn typed_name(
    ctx: &egui::Context,
    w: &Words,
    view: &DeviceView,
    state: EngineState,
    dui: &mut DeviceUi,
    out: &mut Vec<Command>,
) {
    use crate::typed_form::Form;
    let on = state == EngineState::On;
    let typed = view.typed.as_ref();
    // "Add it" refused (taken, 64 names): the form opens on it as an Add, saying why.
    // On the device it was asked for (not the view's current one).
    // Only on its own add-on's page: elsewhere the form would open and close at once, the refusal never seen; it waits.
    if let (Some((ask, device, def)), Some(t)) = (&dui.typed_add_it, typed)
        && view.device == Some(*device)
        && let Some(o) = t.outcome.as_ref().filter(|o| o.ask == *ask)
    {
        if let Some(refused) = &o.refused {
            let mut form = Form::edit(*device, def);
            form.old = None;
            form.refused = Some(refused.clone());
            dui.typed_form = Some(form);
        }
        dui.typed_add_it = None;
    }
    if let Some(form) = dui.typed_form.as_mut() {
        // Its add-on's own page only.
        let its = typed.filter(|_| view.device == Some(form.device));
        let open = match its {
            Some(t) => {
                if on && !dui.typed_was_on {
                    form.ask_again();
                }
                let around = crate::typed_form_ui::Around {
                    state: (dui.addon_states.iter())
                        .find(|(d, _)| *d == form.device)
                        .map(|(_, s)| s),
                    live: &dui.live,
                    on,
                    games: &view.games,
                };
                crate::typed_form_ui::show(ctx, w, t, form, &around, &mut dui.typed_ask, out)
            }
            None => {
                if let Some(def) = form.closing().filter(|_| on) {
                    out.push(Command::TypedTry {
                        device: form.device,
                        def,
                    });
                }
                false
            }
        };
        if !open {
            dui.typed_form = None;
        }
    }
    dui.typed_was_on = on;
    if let Some((device, name, question)) = &dui.typed_bin {
        match crate::typed_form_ui::bin_question(ctx, w, question) {
            Some(true) => {
                out.push(Command::TypedRemove {
                    device: *device,
                    name: name.clone(),
                });
                dui.typed_bin = None;
            }
            Some(false) => dui.typed_bin = None,
            None => {}
        }
    }
}

/// A click on the list's "Your readings" (`typed_form_ui::ListClick`), done.
fn typed_click(
    w: &Words,
    view: &DeviceView,
    click: crate::typed_form_ui::ListClick,
    dui: &mut DeviceUi,
    out: &mut Vec<Command>,
) {
    use crate::typed_form::Form;
    use crate::typed_form_ui::ListClick;
    let Some(device) = view.device else {
        return;
    };
    match click {
        ListClick::Add => dui.typed_form = Some(Form::new(device)),
        ListClick::Edit(def) => dui.typed_form = Some(Form::edit(device, &def)),
        ListClick::Remove { name, read_by } => {
            match crate::typed_form::bin_question(w, &name, &read_by) {
                Some(q) => dui.typed_bin = Some((device, name, q)),
                None => out.push(Command::TypedRemove { device, name }),
            }
        }
        ListClick::AddIt(def) => {
            dui.typed_ask += 1;
            dui.typed_add_it = Some((dui.typed_ask, device, def.clone()));
            out.push(Command::TypedPut {
                device,
                ask: dui.typed_ask,
                old: None,
                def,
                words: Vec::new(),
            });
        }
        ListClick::RemoveKept(at) => out.push(Command::TypedRemoveKept { device, at }),
    }
}

/// The zone panel's Name row with "used by N", and "Renamed in every mode" when it lives in several. Returns the new
/// name once typed (focus lost or Enter).
fn zone_name_row(
    ui: &mut egui::Ui,
    w: &Words,
    name_now: &mut String,
    zone: &ZoneBlock,
) -> Option<String> {
    let mut rename = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new(w.get("device.zone_panel.name", &[])).color(DARK.faint));
        let edit = crate::theme::name_field(ui, name_now, 160.0, false);
        let done = !crate::theme::escaped(ui, &edit)
            && (edit.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)));
        if done && name_now.trim() != zone.name {
            rename = Some(name_now.trim().to_string());
        }
        let used = w.count("device.zone_panel.used_by", zone.used_by, &[]);
        crate::theme::used_label(
            ui,
            RichText::new(used).color(DARK.faint),
            crate::used_list::list(w, &zone.uses),
        );
    });
    // A rename applies in every mode the zone lives in (Z11 c), and resets nothing, even while On.
    if zone.modes.len() > 1 {
        let modes = w.list(&zone.modes);
        ui.label(
            RichText::new(w.get("device.zone_panel.every_mode", &[("modes", &modes)]))
                .color(DARK.faint),
        );
    }
    rename
}

/// The conditions editor for a zone, as its menu opens it.
fn zone_conditions(w: &Words, view: &DeviceView, key: ZoneKey, zone: &ZoneBlock) -> ConditionForm {
    let device = (view.devices.iter())
        .find(|d| Some(d.id) == view.device)
        .map_or("", |d| d.label.as_str());
    let place = format!(
        "{device} · {}",
        describe::input_at(w, &view.games, key.0.input)
    );
    let title = w.get(
        "conditions.level_zone",
        &[("name", &zone.name), ("input", &place)],
    );
    ConditionForm::new(key.0, Some(zone.action), title, zone.when.clone())
}

/// A number zone's fields as typed, and whether Advanced is open.
#[derive(Debug, Clone, Default)]
struct NumberFields {
    low: String,
    high: String,
    margin: String,
    advanced: bool,
    /// The zone's numbers they were read from.
    from: (Option<f64>, Option<f64>, Option<f64>),
}

impl NumberFields {
    fn source(zone: &NumberZone) -> (Option<f64>, Option<f64>, Option<f64>) {
        (zone.low, zone.high, zone.margin)
    }

    fn of(zone: &NumberZone) -> Self {
        Self {
            from: Self::source(zone),
            low: crate::number_zone::field_text(zone.low),
            high: crate::number_zone::field_text(zone.high),
            margin: crate::number_zone::field_text(zone.margin),
            // Open when the zone has a margin of its own: it shows.
            advanced: zone.margin.is_some(),
        }
    }
}

/// What a number zone's panel did this frame.
#[derive(Default)]
struct NumberDone {
    rename: Option<String>,
    range: Option<sidestick_core::profile::NumberRange>,
    unit: Option<String>,
    conditions: Option<ConditionForm>,
    close: bool,
}

/// A number zone's panel (sketch `docs/gui/number-zone-editor.html`): the context, Name, the wrong unit's notice (Z13),
/// "Above" and "Under" in its unit, the result line, Advanced's let-go margin, Conditions and Done. No bar, no "Edge
/// here". A field's change is sent once typed (focus lost, Enter, Done) and valid; the result line says why not.
fn number_body(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    key: ZoneKey,
    zone: &ZoneBlock,
    number: &NumberZone,
    (name_now, fields, focus): (&mut String, &mut NumberFields, bool),
) -> NumberDone {
    use crate::number_zone as nz;
    let mut done = NumberDone::default();
    let orange = theme::level(Level::Orange);
    let wrong = match &number.check {
        UnitCheck::Wrong { unit, words } => Some((unit, words)),
        _ => None,
    };
    let device = (view.devices.iter())
        .find(|d| Some(d.id) == view.device)
        .map_or("", |d| d.label.as_str());
    let place = format!(
        "{device} {}",
        describe::input_at(w, &view.games, key.0.input)
    );
    // "Zone · MSFS Airspeed · in kt", the unit orange when the add-on now says another (Z13).
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let context = w.get(
            "number_zone.context",
            &[("place", &place), ("unit", "\u{1}")],
        );
        let (before, after) = context.split_once('\u{1}').unwrap_or((&context, ""));
        ui.label(RichText::new(before).color(DARK.muted));
        let unit = RichText::new(&number.words.many);
        ui.label(if wrong.is_some() {
            unit.color(orange)
        } else {
            unit.color(DARK.muted)
        });
        ui.label(RichText::new(after).color(DARK.muted));
        // No add-on here at all (a number its installed add-on lacks says so on its input line: C13).
        let absent = crate::game_lines::find(&view.games, key.0.input)
            .is_none_or(|g| g.check == NameCheck::NotChecked);
        if number.check == UnitCheck::NotChecked && absent {
            ui.label(
                RichText::new(format!(
                    " {}",
                    w.get("number_zone.not_checked", &[("game", device)])
                ))
                .color(DARK.faint),
            );
        }
    });
    ui.add_space(6.0);
    done.rename = zone_name_row(ui, w, name_now, zone);
    // Z13: the zone is off until it takes the add-on's unit; its numbers kept (no conversion: game-specific).
    if let Some((unit, words)) = wrong {
        ui.add_space(6.0);
        Frame::new()
            .stroke(Stroke::new(OUTLINE, orange))
            .corner_radius(CornerRadius::same(RADIUS))
            .inner_margin(Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let label = (view.games.iter())
                    .find(|g| g.input == key.0.input)
                    .map(|g| crate::game_lines::name(w, g))
                    .unwrap_or_default();
                let title = w.get(
                    "number_zone.wrong_title",
                    &[("number", &label), ("unit", &words.many)],
                );
                ui.add(theme::Signed::new(Level::Orange, title));
                ui.label(
                    RichText::new(w.get(
                        "number_zone.wrong_detail",
                        &[("typed", &number.words.many), ("unit", &words.many)],
                    ))
                    .color(DARK.muted),
                );
                // One unit per zone: every mode's range of it takes the new one, said here.
                if zone.modes.len() > 1 {
                    ui.label(
                        RichText::new(w.get(
                            "number_zone.use_unit_modes",
                            &[("modes", &w.list(&zone.modes))],
                        ))
                        .color(DARK.faint),
                    );
                }
                // In a row of its own: a right-to-left layout straight in the frame takes all the height left, and the
                // floating panel grows every frame.
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .button(w.get("number_zone.use_unit", &[("unit", &words.many)]))
                            .clicked()
                        {
                            done.unit = Some(unit.clone());
                        }
                    });
                });
            });
    }
    ui.add_space(6.0);
    let unit_color = if wrong.is_some() { orange } else { DARK.muted };
    let mut typed = false;
    // The labels' column, as wide as the longest in this language ("En dessous de").
    let label_width = ["number_zone.above", "number_zone.under"]
        .iter()
        .map(|k| {
            let text = w.get(k, &[]);
            ui.painter()
                .layout_no_wrap(
                    text,
                    crate::theme::font(crate::look::TextSize::Body),
                    DARK.faint,
                )
                .size()
                .x
        })
        .fold(52.0_f32, f32::max)
        + 10.0;
    let mut field_row =
        |ui: &mut egui::Ui, label: &str, text: &mut String, focus: bool, note: Option<String>| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(label_width, 18.0), Sense::hover());
                ui.painter().text(
                    r.left_center(),
                    egui::Align2::LEFT_CENTER,
                    w.get(label, &[]),
                    crate::theme::font(crate::look::TextSize::Body),
                    DARK.faint,
                );
                let edit = crate::theme::name_field(ui, text, 80.0, focus);
                typed |= !crate::theme::escaped(ui, &edit)
                    && (edit.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)));
                let shown = nz::read(text, number.whole);
                let x = match shown {
                    nz::Typed::Number(x) => x,
                    _ => 0.0,
                };
                ui.label(RichText::new(nz::unit(&number.words, x)).color(unit_color));
                if let Some(note) = note {
                    ui.label(RichText::new(note).color(DARK.faint));
                }
            });
        };
    field_row(ui, "number_zone.above", &mut fields.low, focus, None);
    field_row(
        ui,
        "number_zone.under",
        &mut fields.high,
        false,
        Some(w.get("number_zone.either_empty", &[])),
    );
    let low = nz::read(&fields.low, number.whole);
    let high = nz::read(&fields.high, number.whole);
    let own = nz::read(&fields.margin, false);
    // The result line: what the zone does, or why nothing is sent (orange).
    let (line, flagged) = nz::result(w, number, low, high, own);
    ui.add_space(4.0);
    Frame::new()
        .fill(DARK.panel)
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let text = RichText::new(line);
            ui.label(if flagged {
                text.color(orange)
            } else {
                text.color(DARK.muted)
            });
        });
    // Advanced: the let-go margin, the add-on's default faint in the field, a typed one the zone's own.
    if fields.advanced {
        ui.add_space(4.0);
        Frame::new()
            .stroke(Stroke::new(OUTLINE * 0.5, DARK.line))
            .corner_radius(CornerRadius::same(RADIUS))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    // "Hysteresis: [5] kt", the add-on's default faint in the field, said on hover.
                    ui.label(RichText::new(w.get("number_zone.hysteresis", &[])).color(DARK.faint));
                    let default = nz::shown(w, number.default_margin.unwrap_or(0.0));
                    // In the field as it's typed (a point, every language); the hover's sentence in the language's.
                    let faint = nz::field_text(Some(number.default_margin.unwrap_or(0.0)));
                    let edit = egui::TextEdit::singleline(&mut fields.margin)
                        .desired_width(80.0)
                        .hint_text(RichText::new(&faint).color(DARK.faint))
                        .show(ui)
                        .response
                        .response;
                    // Escape puts back what it had, as Above and Under.
                    crate::theme::put_back_on_escape(ui, &edit, &mut fields.margin);
                    let edit =
                        edit.hint(w.get("number_zone.hysteresis_hint", &[("margin", &default)]));
                    typed |= !crate::theme::escaped(ui, &edit)
                        && (edit.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)));
                    let m = match own {
                        nz::Typed::Number(m) => m,
                        _ => nz::margin(number),
                    };
                    ui.label(RichText::new(nz::unit(&number.words, m)).color(unit_color));
                });
            });
    }
    ui.add_space(6.0);
    ui.separator();
    ui.horizontal(|ui| {
        if ui
            .button(w.get("device.zone_panel.conditions", &[]))
            .clicked()
        {
            done.conditions = Some(zone_conditions(w, view, key, zone));
        }
        let advanced = ui.add(
            egui::Button::new(w.get("device.zone_panel.advanced", &[])).selected(fields.advanced),
        );
        if advanced.clicked() {
            fields.advanced = !fields.advanced;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button(w.get("device.zone_panel.done", &[])).clicked() {
                done.close = true;
            }
        });
    });
    if typed || done.close || done.conditions.is_some() {
        done.range = nz::edit(number, low, high, own);
    }
    done
}

/// The hover over a stack from another mode: the stack dimmed (egui can't blur: a veil of the background over
/// it reads the same), three buttons stacked vertically: Edit (in its own mode), Copy (here), New (empty here).
/// Their rectangle is the stack tip's anchor.
#[allow(clippy::too_many_arguments)]
fn blur(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    stack: &StackView,
    device: DeviceId,
    column: egui::Rect,
    dui: &mut DeviceUi,
    out: &mut Vec<Command>,
) {
    ui.painter()
        .rect_filled(column.shrink(1.0), 0.0, DARK.bg.gamma_multiply(0.82));
    let looked = view
        .modes
        .iter()
        .find(|m| m.mode.id == view.mode)
        .map_or(String::new(), |m| m.mode.name.clone());
    let owner = stack.from.name.as_str();
    let height = 3.0 * 30.0 + 2.0 * 8.0;
    // Centered in the column under a discreet header (a hover menu sits in the middle of its
    // space and says what it's about).
    let header = ui.painter().layout(
        w.get("device.inherited_header", &[("mode", owner)]),
        crate::theme::font(crate::look::TextSize::Body),
        DARK.faint,
        (column.width() - 32.0).max(80.0),
    );
    let total = header.size().y + 12.0 + height;
    let first = (column.center().y - total / 2.0).max(column.top() + 8.0);
    ui.painter().galley(
        Pos2::new(column.center().x - header.size().x / 2.0, first),
        header.clone(),
        DARK.faint,
    );
    let top = first + header.size().y + 12.0;
    let buttons = egui::Rect::from_min_size(
        Pos2::new(column.center().x - BLUR_BUTTON / 2.0, top),
        Vec2::new(BLUR_BUTTON, height),
    );
    // A merged source's stack is its merge's: Copy and New go there, no question (T9).
    let input = stack.input;
    let mut y = buttons.top();
    let mut button = |ui: &mut egui::Ui, word: &str, hint: &str, mode: &str| {
        let r =
            egui::Rect::from_min_size(Pos2::new(buttons.left(), y), Vec2::new(BLUR_BUTTON, 30.0));
        y += 38.0;
        ui.put(r, egui::Button::new(w.get(word, &[])))
            .hint(w.get(hint, &[("mode", mode)]))
            .clicked()
    };
    if button(ui, "device.edit", "device.card_edit_hint", owner) {
        dui.go(
            Look {
                mode: Some(stack.from.key),
                live: false,
                held: false,
                device: Some(device),
                input: Some(stack.control),
            },
            out,
        );
    }
    if button(ui, "device.copy", "device.copy_hint", &looked) {
        out.push(Command::CopyStack {
            mode: view.mode,
            input,
        });
    }
    if button(ui, "device.new", "device.new_hint", &looked) {
        out.push(Command::NewStack {
            mode: view.mode,
            input,
        });
    }
    // "Modes on the actions page"'s second step: the three buttons.
    dui.modes_walk.mark(1, buttons);
}

/// A column drawn in `rect` and clipped to it.
fn in_rect(ui: &mut egui::Ui, rect: egui::Rect, add: impl FnOnce(&mut egui::Ui)) {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
    );
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    add(&mut child);
}

/// The location bar: "Combat › WarBRD › X axis", the mode and the device in their colors, a bar in the
/// device's color on its left.
/// On its right, while On, the game state the game picked: "Microsoft Flight Simulator telemetry › Twins", striped as the
/// add-on's part, a bar in its color on the right edge (symmetric to the location).
fn location(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    device_color: Color32,
    charge: Option<&crate::model::LiveLayer>,
    addons: &[crate::addon_words::Crumb],
) {
    // A mode of the tree or a game state (looked through, it's the lens).
    let mode = (view.modes.iter().map(|m| &m.mode))
        .chain(view.game_states.iter().map(|g| &g.mode))
        .find(|m| m.id == view.mode);
    // The game state in charge and its add-on's name (its entries' device, as its card).
    let charge = charge.map(|layer| {
        // Default (none in charge): the add-on the game states read.
        let addon = (view.game_states.iter())
            .find(|g| g.mode.key == layer.key && !g.entries.is_empty())
            .or_else(|| view.game_states.iter().find(|g| !g.entries.is_empty()))
            .and_then(|g| g.entries.first()?.first())
            .and_then(|i| view.devices.iter().find(|d| d.id == i.device))
            .map(|d| d.label.as_str());
        (addon, layer)
    });
    let mut right = None;
    let device = view
        .device
        .and_then(|id| view.devices.iter().find(|d| d.id == id));
    let response = Frame::new()
        .inner_margin(Margin {
            left: 12,
            right: 10,
            top: 4,
            bottom: 4,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let sep = || RichText::new(w.get("device.crumb", &[])).color(DARK.muted);
                if let Some(m) = mode {
                    ui.label(RichText::new(&m.name).color(color(m.color)));
                }
                if let Some(d) = device {
                    ui.label(sep());
                    ui.label(RichText::new(&d.label).color(device_color));
                }
                if let Some(c) = view.input {
                    ui.label(sep());
                    ui.label(RichText::new(named(w, view, c)).color(DARK.muted));
                }
                if charge.is_some() || !addons.is_empty() {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(10.0);
                        let mut rect: Option<egui::Rect> = None;
                        if let Some((addon, layer)) = &charge {
                            let r = ui.label(RichText::new(&layer.name).color(color(layer.color)));
                            rect = Some(r.rect);
                            // While On, the add-ons below name themselves; Off, the one the game states read.
                            let name = addon.filter(|_| addons.is_empty());
                            if name.is_some() || !addons.is_empty() {
                                // Right to left, a label's outer spaces are lost: spaced by hand.
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(w.get("device.crumb", &[]).trim())
                                        .color(DARK.muted),
                                );
                                ui.add_space(4.0);
                            }
                            if let Some(a) = name {
                                let r = ui.label(RichText::new(a).color(DARK.muted));
                                rect = rect.map(|x| x.union(r.rect));
                            }
                        }
                        // Each add-on the profile reads, "MSFS listening"; right to left, so the
                        // last first.
                        for (i, a) in addons.iter().rev().enumerate() {
                            if i > 0 {
                                ui.add_space(12.0);
                            }
                            let word =
                                ui.label(RichText::new(&a.word).color(theme::level(a.level)));
                            let mut part = word.rect;
                            if let Some(why) = &a.why {
                                word.on_hover_text(why);
                            }
                            ui.add_space(4.0);
                            part =
                                part.union(ui.label(RichText::new(&a.name).color(DARK.muted)).rect);
                            rect = Some(rect.map_or(part, |x| x.union(part)));
                        }
                        right = rect.map(|r| (r, charge.map(|(_, l)| color(l.color))));
                    });
                }
            });
        })
        .response;
    let r = response.rect;
    // An add-on's view: striped as its card (3b, PR 3); with the game state on the right, only that part is.
    let whole = charge.is_none() && device.is_some_and(|d| d.addon.is_some());
    if whole {
        theme::addon_stripes(ui.painter(), r, 0.0);
    }
    ui.painter().rect_filled(
        egui::Rect::from_min_max(r.left_top(), Pos2::new(r.left() + 3.0, r.bottom())),
        0.0,
        device_color,
    );
    if let Some((part, c)) = right {
        if !whole {
            let part =
                egui::Rect::from_min_max(Pos2::new(part.left() - 12.0, r.top()), r.right_bottom());
            theme::addon_stripes(ui.painter(), part, 0.0);
        }
        // The game state's color on the edge; the add-ons alone have none.
        if let Some(c) = c {
            ui.painter().rect_filled(
                egui::Rect::from_min_max(Pos2::new(r.right() - 3.0, r.top()), r.right_bottom()),
                0.0,
                c,
            );
        }
    }
    ui.add_space(10.0);
}

/// How a mode's row in the tree is marked (live views step 5).
#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Plain,
    /// Active in the engine.
    Background,
    /// Looked through.
    Outline,
    Both,
}

/// A mode's row in the tree, the background (active) and the outline (looked through) apart.
fn mode_row(
    ui: &mut egui::Ui,
    c: Color32,
    mark: Mark,
    add: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    let (stroke, fill) = match mark {
        Mark::Plain => (Color32::TRANSPARENT, Color32::TRANSPARENT),
        Mark::Background => (Color32::TRANSPARENT, c.gamma_multiply(TINT)),
        Mark::Outline => (c, Color32::TRANSPARENT),
        Mark::Both => (c, c.gamma_multiply(TINT)),
    };
    let frame = Frame::new()
        .inner_margin(Margin::symmetric(8, 4))
        .corner_radius(CornerRadius::same(RADIUS))
        .stroke(Stroke::new(OUTLINE, stroke))
        .fill(fill);
    let width = ui.available_width();
    let response = frame
        .show(ui, |ui| {
            ui.set_width(width - 28.0);
            add(ui);
        })
        .response
        .interact(Sense::click());
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One of the left column's two tabs (Modes | Game states): its name, underlined in the hints' blue when shown. True
/// when clicked while not shown.
fn tab(ui: &mut egui::Ui, text: &str, shown: bool) -> bool {
    let color = if shown { DARK.text } else { DARK.faint };
    let r = ui
        .add(egui::Label::new(RichText::new(text).color(color)).sense(Sense::click()))
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if shown {
        let y = r.rect.bottom() + 2.0;
        ui.painter().line_segment(
            [Pos2::new(r.rect.left(), y), Pos2::new(r.rect.right(), y)],
            Stroke::new(2.0, theme::HINT),
        );
    }
    r.clicked() && !shown
}

/// The Game states tab: each config (on screen "a game state") as a mode's row, its first entry under its name, every
/// entry in its tooltip; picked, a lens as a mode is (that config over Default). While On, the config in charge has the
/// background as the active modes do. The order is the priority: the editor's hint says so.
fn config_rows(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    dui: &mut DeviceUi,
    on: bool,
    out: &mut Vec<Command>,
) {
    // The column's background striped below the tabs, as the add-on's part, down to the devices
    // and as wide as the rows, empty too.
    let top = ui.cursor().min;
    let stripes = |ui: &egui::Ui| {
        let right = ui.min_rect().right().max(ui.max_rect().right() - 12.0);
        let column = egui::Rect::from_min_max(top, Pos2::new(right, ui.clip_rect().bottom()));
        theme::addon_stripes(ui.painter(), column, f32::from(RADIUS));
    };
    if view.game_states.is_empty() {
        // Inside the stripes, inset as a row's text.
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(8.0);
            ui.label(RichText::new(w.get("game_states.none", &[])).color(DARK.faint));
        });
        stripes(ui);
        return;
    }
    for line in &view.game_states {
        let selected = line.mode.id == view.mode;
        let active = dui.mix.game_state.as_ref().map(|l| l.key) == Some(line.mode.key);
        let c = color(line.mode.color);
        let mark = match (on, selected, active) {
            (false, true, _) | (true, true, true) => Mark::Both,
            (true, true, false) => Mark::Outline,
            (true, false, true) => Mark::Background,
            _ => Mark::Plain,
        };
        let r = mode_row(ui, c, mark, |ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    let (dot, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 4.5, c);
                    let text = RichText::new(&line.mode.name);
                    ui.label(if selected { text.color(c) } else { text });
                });
                let summary = crate::game_states::summary(w, &view.games, &line.entries);
                ui.label(RichText::new(summary).small().color(DARK.faint));
            });
        });
        let r = if line.entries.is_empty() {
            r
        } else {
            r.hint(crate::game_states::tooltip(w, &view.games, &line.entries))
        };
        if r.clicked() {
            dui.go(
                Look {
                    mode: Some(line.mode.key),
                    live: false,
                    ..dui.look
                },
                out,
            );
        }
    }
    stripes(ui);
}

/// Press to find: a row whose input (or device, `control` None) was just touched lights up in the device's
/// color, fading out; scrolled into view when it's fresh and was found on purpose (Ctrl + press).
fn lit(
    ui: &egui::Ui,
    r: &egui::Response,
    dui: &DeviceUi,
    device: DeviceId,
    control: Option<Control>,
    c: Color32,
) {
    let glow = dui.lit(device, control);
    if glow <= 0.0 {
        return;
    }
    ui.painter().rect_filled(
        r.rect,
        CornerRadius::same(RADIUS),
        c.gamma_multiply(0.3 * glow),
    );
    ui.painter().rect_stroke(
        r.rect,
        CornerRadius::same(RADIUS),
        Stroke::new(OUTLINE * 1.5, c.gamma_multiply(glow)),
        egui::StrokeKind::Inside,
    );
    // Its first half second, not its first frame only: another mode's view can arrive a few frames later.
    if glow > 2.0 / 3.0 && control.is_some() && dui.lit_found {
        r.scroll_to_me(None);
    }
}

/// While On, the view follows the devices' modes (live views step 5): from switching on, and again at
/// each mode switch after the user picked a mode to edit. Off, it stays on the mode shown. Held under a Screen's window.
fn follow(view: &DeviceView, state: EngineState, dui: &mut DeviceUi, out: &mut Vec<Command>) {
    let active: Vec<_> = if state == EngineState::On {
        // The game state's config in charge too: a change of aircraft is a switch the view follows.
        (dui.mix.layers.iter().chain(&dui.mix.game_state))
            .map(|l| l.key)
            .collect()
    } else {
        Vec::new()
    };
    let shown = (view.modes.iter().map(|l| &l.mode))
        .chain(view.game_states.iter().map(|l| &l.mode))
        .find(|m| m.id == view.mode)
        .map(|m| m.key);
    let hold = dui.editor.as_ref().is_some_and(Editor::holds_modes);
    if let Some(look) = dui.modes.next(active, hold, dui.look, shown) {
        dui.look = look;
        out.push(Command::Look(look));
    }
}

/// The mode tree (folder style, always open) with its "···" to the mode tree editor, then the
/// devices with their colors.
fn left_column(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    dui: &mut DeviceUi,
    out: &mut Vec<Command>,
) {
    ui.spacing_mut().item_spacing.y = 4.0;
    // The tab follows the mode looked through (a config: Game states) each time it changes; a click on a tab too.
    if dui.tab_for != Some(view.mode) {
        dui.tab_for = Some(view.mode);
        dui.states_tab = view.mode.is_game_state();
    }
    let tree_top = ui.cursor().min;
    let mut gear = None;
    ui.horizontal(|ui| {
        // Modes | Game states, each with its gear (IDEAS.md "The game state layer", the tab).
        if tab(ui, &w.get("device.modes", &[]), !dui.states_tab) {
            dui.states_tab = false;
        }
        // Only with an add-on in the profile to say them (P22), or some made already.
        if !view.game_states_shown() {
            dui.states_tab = false;
        } else if tab(ui, &w.get("device.game_states", &[]), dui.states_tab) {
            dui.states_tab = true;
        }
        // On the right, lined up with the rows' right edge: the rows end 12 points short, clear
        // of the scroll bar (`mode_row`).
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(12.0 - ui.spacing().item_spacing.x);
            // A gear.
            let hint = if dui.states_tab {
                "device.edit_game_states"
            } else {
                "device.edit_modes"
            };
            let g = theme::gear(ui).hint(w.get(hint, &[]));
            gear = Some(g.rect);
            if g.clicked() {
                if dui.states_tab {
                    dui.edit_game_states = true;
                } else {
                    dui.edit_modes = true;
                }
            }
        });
    });
    let on = !dui.modes.seen.is_empty();
    if dui.states_tab {
        config_rows(ui, w, view, dui, on, out);
        return;
    }
    // While On: the modes active in the engine get the background, several at once; the mode looked through the
    // outline. Off: the mode looked through as before (outline and background).
    for line in &view.modes {
        let selected = line.mode.id == view.mode;
        let active = dui.modes.seen.contains(&line.mode.key);
        let c = color(line.mode.color);
        let indent = 18.0 * line.depth as f32;
        ui.horizontal(|ui| {
            if indent > 0.0 {
                ui.add_space(indent - ui.spacing().item_spacing.x);
            }
            let mark = match (on, selected, active) {
                (false, true, _) | (true, true, true) => Mark::Both,
                (true, true, false) => Mark::Outline,
                (true, false, true) => Mark::Background,
                _ => Mark::Plain,
            };
            let r = mode_row(ui, c, mark, |ui| {
                ui.horizontal(|ui| {
                    let (dot, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 4.5, c);
                    let text = RichText::new(&line.mode.name);
                    ui.label(if selected { text.color(c) } else { text });
                });
            });
            if r.clicked() {
                dui.go(
                    // A mode picked: looked through, to edit it, until the next mode switch (live views step 5).
                    Look {
                        mode: Some(line.mode.key),
                        live: false,
                        ..dui.look
                    },
                    out,
                );
            }
        });
    }
    // "Modes on the actions page"'s spots (DESIGN.md "Each editor's help" point 6), a profile with two modes or more:
    // (1) the tree (with the stack's color line), (4) the gear.
    if view.modes.len() >= 2 {
        let tree = egui::Rect::from_min_max(
            tree_top,
            Pos2::new(ui.max_rect().right(), ui.min_rect().bottom()),
        );
        dui.modes_walk.whole(tree);
        dui.modes_walk.mark(0, tree);
        if let Some(gear) = gear {
            dui.modes_walk.mark(3, gear);
        }
    }
}

/// The devices with their colors, under either tab.
fn devices_list(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    dui: &mut DeviceUi,
    out: &mut Vec<Command>,
) {
    ui.label(RichText::new(w.get("device.devices", &[])).color(DARK.muted));
    ui.spacing_mut().item_spacing.y = CARD_GAP;
    for d in view.in_profile() {
        let c = theme::device(d.color);
        let selected = view.device == Some(d.id);
        let r = card_row(ui, selected.then_some(c), |ui| {
            let text = RichText::new(&d.label);
            ui.label(text.color(if selected { c } else { DARK.text }));
        });
        if d.addon.is_some() {
            theme::addon_stripes(ui.painter(), r.rect, f32::from(RADIUS));
        }
        lit(ui, &r, dui, d.id, None, c);
        if r.clicked() {
            dui.go(
                Look {
                    device: Some(d.id),
                    input: None,
                    ..dui.look
                },
                out,
            );
        }
    }
}

/// A column under the device's color line (the color trail): its cards under a line in the device's color, no
/// frame around them (the cards are the frames).
fn trail(ui: &mut egui::Ui, id: &str, device_color: Color32, add: impl FnOnce(&mut egui::Ui)) {
    let r = ui.max_rect();
    let inner = egui::Rect::from_min_max(r.left_top() + Vec2::new(0.0, 8.0), r.right_bottom());
    let mut content = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::top_down(Align::Min)),
    );
    content.set_clip_rect(inner.intersect(ui.clip_rect()));
    egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false])
        .show(&mut content, add);
    // The device color trail: its color on the column's top edge.
    ui.painter().rect_filled(
        egui::Rect::from_min_size(r.left_top(), Vec2::new(r.width(), 1.5)),
        0.0,
        device_color,
    );
}

/// The device's inputs, each with its one-line summary; grayed when its stack comes from another mode. A merged
/// axis carries its merge's status button on the right: green, merged in this mode; a gray ⓘ
/// note, not merged here. Its menu: Edit merge…, the switch for this mode, Delete merge…. An axis in no merge gets
/// the usual "···" on hover, with "Merge with another axis…"; a button that moves an axis by steps, or could, alike.
#[allow(clippy::too_many_arguments)]
fn inputs(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    device_color: Color32,
    editing: bool,
    dui: &mut DeviceUi,
    out: &mut Vec<Command>,
) {
    trail(ui, "inputs", device_color, |ui| {
        ui.spacing_mut().item_spacing.y = CARD_GAP;
        if view.inputs.is_empty() {
            ui.label(RichText::new(w.get("device.no_inputs", &[])).color(DARK.muted));
        }
        // An add-on's inputs A to Z by name; a stick's in its own order.
        let order = crate::game_lines::by_name(w, &view.games, &view.inputs, true, |l| {
            view.device.map(|device| InputRef {
                device,
                control: l.control,
            })
        });
        // "Your readings" under the add-on's own (IDEAS.md "Type a name", point 7; the sketch): a divider, a heading for a
        // name with values, the pen and the bin.
        let game_of = |control: Control| {
            let device = view.device?;
            crate::game_lines::find(&view.games, InputRef { device, control })
        };
        let marks = crate::typed_form::places(
            &order.iter().map(|l| game_of(l.control)).collect::<Vec<_>>(),
        );
        let unknown = (view.device)
            .and_then(|d| dui.live.games.get(&d))
            .map(|g| g.unknown.clone())
            .unwrap_or_default();
        let mut typed_click = None;
        for (line, mark) in order.into_iter().zip(marks) {
            if let Some(t) = view.typed.as_ref() {
                if mark.divider {
                    crate::typed_form_ui::divider(ui, w);
                }
                // A name with values: a gray card as an input's, its words under it.
                if let Some(name) = &mark.heading {
                    let gone = unknown.contains(name);
                    let width = ui.available_width();
                    card(None).show(ui, |ui| {
                        ui.set_width(width - 30.0);
                        typed_click = typed_click
                            .take()
                            .or(crate::typed_form_ui::name_tools(ui, w, t, name, gone, None));
                    });
                }
            }
            // A word under its heading: the word alone, its card indented and striped (a property, not
            // an entry).
            let word = (mark.word)
                .then(|| game_of(line.control))
                .flatten()
                .and_then(|g| match &g.name {
                    crate::model::GameName::State { is, .. } => {
                        Some(crate::game_lines::capital(is))
                    }
                    _ => None,
                });
            let yours_tag = (mark.tools.as_ref())
                .zip(view.typed.as_ref())
                .and_then(|(name, t)| {
                    let here = t.names.iter().find(|n| n.def.name == *name)?.here;
                    crate::typed_form_ui::tag(w, t, here, unknown.contains(name))
                });
            let selected = view.input == Some(line.control);
            let here = line.from.as_ref().is_some_and(|m| m.id == view.mode);
            // Its axis's stack shows on it, a merge's or a stepped one's: in green.
            let made = line.merge.as_ref().is_some_and(|t| t.here)
                || line.stepped.as_ref().is_some_and(|t| t.here);
            let status = made_status(w, line);
            let can_merge = editing
                && line.merge.is_none()
                && matches!(line.control, Control::Axis(_))
                && view.device.is_some_and(|d| !d.is_virtual());
            let can_step = editing
                && line.stepped.is_none()
                && matches!(line.control, Control::Button(_))
                && view.device.is_some_and(|d| d.is_physical());
            // Room on the right for the status button or the "···".
            let reserve = match &status {
                // The gray sign before a name not merged here.
                Some(s) => {
                    let sign = if made { 0.0 } else { 22.0 };
                    22.0 + sign + 6.5 * s.text.chars().count() as f32
                }
                None if can_merge || can_step => 24.0,
                None => 0.0,
            };
            // The pen and the bin on one of the user's names read as a number or a range.
            let reserve = reserve + if mark.tools.is_some() { 56.0 } else { 0.0 };
            // A game input its add-on's list doesn't have, or no add-on to check against (C13, 3b PR 3): grayed, tagged.
            let check = (view.device)
                .and_then(|device| {
                    let at = InputRef {
                        device,
                        control: line.control,
                    };
                    crate::game_lines::find(&view.games, at)
                })
                .map(|g| g.check)
                .filter(|c| *c != NameCheck::There);
            // A game number's value now, in its unit, on its line while On ("232 kt"; the sketch's input line).
            let number_now = view.device.and_then(|device| {
                let at = InputRef {
                    device,
                    control: line.control,
                };
                let x = *dui.live.numbers.get(&at)?;
                let words = crate::game_lines::find(&view.games, at)?.unit.as_ref()?;
                Some(format!(
                    "{} {}",
                    crate::number_zone::live(w, x),
                    crate::number_zone::unit(words, x)
                ))
            });
            let reserve = reserve
                + number_now
                    .as_ref()
                    .map_or(0.0, |t| 12.0 + 7.0 * t.chars().count() as f32);
            let r = indented(ui, if word.is_some() { WORD_INDENT } else { 0.0 }, |ui| {
                card_row(ui, selected.then_some(device_color), |ui| {
                    let name = word.clone().unwrap_or_else(|| named(w, view, line.control));
                    let mut summary = describe::summary(w, line);
                    if let Some(tag) = line.stepped.as_ref().filter(|t| t.here) {
                        summary = describe::stepped(w, tag);
                    }
                    if summary.is_empty() && line.from.is_some() {
                        // An empty stack: the input does nothing in this mode ("New").
                        summary = w.get("device.silenced", &[]);
                    }
                    let text = if line.gone || line.ignored || check.is_some() {
                        // Not on the device any more (D11): grayed, its tag before it.
                        let shown = if summary.is_empty() {
                            name
                        } else {
                            w.labeled(&name, &summary)
                        };
                        RichText::new(shown).color(DARK.faint)
                    } else if summary.is_empty() {
                        RichText::new(name).color(DARK.faint)
                    } else {
                        // The merge's stack, shown on both its axes (sketch view 1), or what the button does to its axis, in green.
                        let text = RichText::new(w.labeled(&name, &summary));
                        match (made, here) {
                            (true, true) => text.color(MERGED),
                            (true, false) => text.color(MERGED.gamma_multiply(0.6)),
                            (false, true) => text.color(DARK.text),
                            // Inherited: dimmed in the color of the mode its stack lives in (DESIGN.md "Device view").
                            (false, false) => {
                                text.color(line.from.as_ref().map_or(DARK.faint, |m| {
                                    let [r, g, b] = crate::inherited_tint::inherited([
                                        m.color.r, m.color.g, m.color.b,
                                    ]);
                                    Color32::from_rgb(r, g, b)
                                }))
                            }
                        }
                    };
                    let width = (ui.available_width() - reserve).max(40.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(width, 0.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            if line.gone {
                                let tag = w.get("device.gone_tag", &[]);
                                ui.add(theme::Signed::new(Level::Orange, tag));
                            } else if let Some(check) = check {
                                let game = (view.devices.iter())
                                    .find(|d| Some(d.id) == view.device)
                                    .map_or("", |d| d.label.as_str());
                                let (level, tag, hint) = match check {
                                    NameCheck::Missing => (
                                        Level::Orange,
                                        "device.game_missing_tag",
                                        "device.game_missing",
                                    ),
                                    _ => (
                                        Level::Gray,
                                        "device.game_not_checked_tag",
                                        "device.game_not_checked",
                                    ),
                                };
                                ui.add(theme::Signed::new(level, w.get(tag, &[])))
                                    .on_hover_text(w.get(hint, &[("game", game)]));
                            } else if let Some((tag, hover)) = &yours_tag {
                                ui.add(theme::Signed::new(Level::Orange, tag.clone()))
                                    .on_hover_text(hover.clone());
                            } else if line.ignored {
                                // H25: an ignored axis, still mapped or not; the setup's results untick it.
                                let tag = w.get("device.ignored_tag", &[]);
                                ui.add(theme::Signed::new(Level::Gray, tag))
                                    .on_hover_text(w.get("device.ignored_hint", &[]));
                            }
                            ui.add(egui::Label::new(text).truncate())
                        },
                    );
                })
            });
            if word.is_some() {
                theme::addon_stripes(ui.painter(), r.rect, f32::from(RADIUS));
            }
            if let (Some(name), Some(t)) = (&mark.tools, view.typed.as_ref()) {
                let gone = unknown.contains(name);
                typed_click = typed_click.or(crate::typed_form_ui::name_tools(
                    ui,
                    w,
                    t,
                    name,
                    gone,
                    Some(r.rect),
                ));
            }
            if let Some(now) = &number_now {
                ui.painter().text(
                    Pos2::new(
                        r.rect.right() - 10.0 - if mark.tools.is_some() { 56.0 } else { 0.0 },
                        r.rect.center().y,
                    ),
                    egui::Align2::RIGHT_CENTER,
                    now,
                    crate::theme::font(crate::look::TextSize::Body),
                    DARK.muted,
                );
            }
            if let Some(device) = view.device {
                lit(ui, &r, dui, device, Some(line.control), device_color);
            }
            let this = view.device.map(|device| InputRef {
                device,
                control: line.control,
            });
            if let Some(s) = &status {
                status_button(ui, w, view, s, r.rect, editing, dui, out);
            } else if let (true, Some(this)) = (can_merge || can_step, this) {
                let dots = theme::line_dots(
                    ui,
                    egui::Id::unique(("merge-dots", line.control)),
                    r.rect.shrink2(Vec2::new(4.0, 0.0)),
                );
                egui::Popup::menu(&dots).show(|ui| {
                    if can_step {
                        if ui.button(w.get("stepped.add", &[])).clicked() {
                            let name = w.get("stepped.default_name", &[]);
                            dui.stepped_form = Some(SteppedForm::create(view, this, &name));
                        }
                    } else if ui.button(w.get("merge.add", &[])).clicked() {
                        dui.merge_form = Some(MergeForm::create(
                            view,
                            this,
                            &w.get("merge.default_name", &[]),
                        ));
                    }
                });
            }
            let r = match &line.from {
                Some(m) if !here => r.hint(w.get("device.from", &[("mode", &m.name)])),
                _ => r,
            };
            if r.clicked() {
                dui.go(
                    Look {
                        input: Some(line.control),
                        device: view.device,
                        ..dui.look
                    },
                    out,
                );
            }
        }
        // Under the list: the tables that can't be read, "+ Add…".
        if let Some(t) = view.typed.as_ref() {
            typed_click = typed_click.or(crate::typed_form_ui::footer(ui, w, t));
        }
        if let Some(click) = typed_click {
            self::typed_click(w, view, click, dui, out);
        }
    });
}

/// What an input's status button is about: its merge, or the axis it moves by steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Made {
    Merge(usize),
    Stepped(usize),
}

/// Its status button's words and its menu's: on in this mode or not, each with its hint.
struct MadeWords {
    on: (&'static str, &'static str),
    off: (&'static str, &'static str),
    edit: &'static str,
    switch_off: &'static str,
    switch_on: &'static str,
    delete: &'static str,
}

struct Status {
    made: Made,
    here: bool,
    text: String,
    hint: String,
}

impl Made {
    fn words(self) -> &'static MadeWords {
        match self {
            Made::Merge(_) => &MadeWords {
                on: ("merge.status_on", "merge.status_on_hint"),
                off: ("merge.status_off", "merge.status_off_hint"),
                edit: "merge.edit",
                switch_off: "merge.switch_off",
                switch_on: "merge.switch_on",
                delete: "merge.unmerge_menu",
            },
            Made::Stepped(_) => &MadeWords {
                on: ("stepped.status_on", "stepped.status_on_hint"),
                off: ("stepped.status_off", "stepped.status_off_hint"),
                edit: "stepped.edit",
                switch_off: "stepped.switch_off",
                switch_on: "stepped.switch_on",
                delete: "stepped.delete_menu",
            },
        }
    }

    /// Its switch in `mode`.
    fn switch(self, mode: sidestick_core::profile::ModeId, on: bool) -> Command {
        use crate::model::{MergeCommand, SteppedCommand};
        match self {
            Made::Merge(index) => Command::Merge(MergeCommand::SetMerged { index, mode, on }),
            Made::Stepped(index) => Command::Stepped(SteppedCommand::Set { index, mode, on }),
        }
    }

    /// Its dialog, or straight its "Delete…" question.
    fn open(self, view: &DeviceView, delete: bool, dui: &mut DeviceUi) {
        match self {
            Made::Merge(index) => {
                if let Some(mut form) = MergeForm::edit(view, index) {
                    form.confirm_unmerge = delete;
                    form.unmerge_only = delete;
                    dui.merge_form = Some(form);
                }
            }
            Made::Stepped(index) => {
                if let Some(mut form) = SteppedForm::edit(view, index) {
                    form.confirm_delete = delete;
                    form.delete_only = delete;
                    dui.stepped_form = Some(form);
                }
            }
        }
    }
}

fn made_status(w: &Words, line: &crate::model::InputLine) -> Option<Status> {
    let (made, name, here) = match (&line.stepped, &line.merge) {
        (Some(t), _) => (Made::Stepped(t.index), &t.name, t.here),
        (None, Some(t)) => (Made::Merge(t.index), &t.name, t.here),
        (None, None) => return None,
    };
    let words = made.words();
    let (text, hint) = if here { words.on } else { words.off };
    let get = |word: &str| w.get(word, &[("name", name)]);
    Some(Status {
        made,
        here,
        text: get(text),
        hint: get(hint),
    })
}

/// The status button of an axis the profile made, on the right of its input's line: green while on in this mode, a gray
/// note when not; its menu while the stacks can be edited (Off or On).
#[allow(clippy::too_many_arguments)]
fn status_button(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    status: &Status,
    row: egui::Rect,
    editing: bool,
    dui: &mut DeviceUi,
    out: &mut Vec<Command>,
) {
    // Painted by hand, centered on the line, a faint fill on hover.
    let here = status.here;
    let color = if here { MERGED } else { DARK.muted };
    let galley = ui.painter().layout_no_wrap(
        status.text.clone(),
        crate::theme::font(crate::look::TextSize::Body),
        color,
    );
    // Off here: the gray sign before the name (DESIGN.md GUI "Levels": beside its text).
    let sign = (!here).then(|| crate::look::sign_px(crate::look::TextSize::Body.px()));
    let indent = sign.map_or(0.0, |d| {
        d + crate::look::TextSize::Body.px() * crate::look::SIGN_GAP
    });
    let size = Vec2::new(
        galley.size().x + indent + 14.0,
        galley.size().y.max(sign.unwrap_or(0.0)) + 6.0,
    );
    // The same gap on the right as above and below.
    let gap = ((row.height() - size.y) / 2.0).max(2.0);
    let rect = egui::Rect::from_center_size(
        Pos2::new(row.right() - gap - size.x / 2.0, row.center().y),
        size,
    );
    let id = egui::Id::unique(("made-status", status.made, row.top() as i32));
    let response = ui.interact(rect, id, Sense::click());
    let open_menu = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    let fill = if editing && (response.hovered() || open_menu) {
        color.gamma_multiply(0.15)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(RADIUS),
        fill,
        Stroke::new(OUTLINE * 0.5, color.gamma_multiply(0.6)),
        egui::StrokeKind::Inside,
    );
    if let Some(d) = sign {
        let c = Pos2::new(rect.left() + 7.0 + d / 2.0, rect.center().y);
        crate::theme::paint_sign(ui.painter(), c, d, &crate::look::sign(Level::Gray), color);
    }
    let at = rect.center() + Vec2::new(indent / 2.0, 0.0) - galley.size() / 2.0;
    ui.painter().galley(at, galley, color);
    let response = response.hint(status.hint.clone());
    if !editing {
        return;
    }
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let words = status.made.words();
    let mut open = None;
    egui::Popup::menu(&response).show(|ui| {
        if ui.button(w.get(words.edit, &[])).clicked() {
            open = Some(false);
        }
        let switch = if here {
            words.switch_off
        } else {
            words.switch_on
        };
        if ui.button(w.get(switch, &[])).clicked() {
            out.push(status.made.switch(view.mode, !here));
        }
        ui.separator();
        if ui.button(w.get(words.delete, &[])).clicked() {
            open = Some(true);
        }
    });
    if let Some(delete) = open {
        status.made.open(view, delete, dui);
    }
}

/// The selected input's stack: under the device's color line, a small gap then a slightly thicker line in the
/// color of the layer it comes from; the heading line; the output groups (what it drives, then how, quieter);
/// its zones; the mode switch at the bottom; the footnote for outputs driven elsewhere too.
#[allow(clippy::too_many_arguments)]
fn stack_column(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    stack: &StackView,
    looked: sidestick_core::profile::ModeId,
    editing: bool,
    dui: &mut DeviceUi,
    out: &mut Vec<Command>,
) {
    // The header between the device color and the mode color; a merge's menu is on the
    // input's status button.
    stack_header(ui, w, view, stack, looked, editing, dui);
    let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), Sense::hover());
    ui.painter().rect_filled(bar, 0.0, color(stack.from.color));
    let inherited = stack.from.id != looked;
    if inherited {
        ui.label(
            RichText::new(w.get("device.from", &[("mode", &stack.from.name)])).color(DARK.muted),
        );
    }
    // The mode walk's first step: the color line naming the mode the stack comes from (and its "from" line).
    dui.modes_walk.mark(
        0,
        bar.union(egui::Rect::from_min_size(
            bar.min,
            Vec2::new(bar.width(), ui.cursor().top() - bar.top()),
        )),
    );
    if stack.gone {
        // Its device doesn't have it any more (D11): said, with Remove.
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let what = named(w, view, stack.control);
            let text = w.get("device.gone", &[("input", &what)]);
            ui.add(theme::Signed::new(Level::Orange, text));
            if editing
                && ui
                    .button(w.get("device.gone_remove", &[]))
                    .on_hover_text(w.get("device.gone_remove_hint", &[]))
                    .clicked()
            {
                out.push(Command::RemoveInput(InputRef {
                    device: stack.input.device,
                    control: stack.control,
                }));
            }
        });
    }
    ui.add_space(6.0);
    // Gone from its device: grayed and not edited, like an inherited stack.
    let tones = Tones::new(inherited || stack.gone);
    let mut pick = None;
    let mut merge_them = None;
    // "Device · input", for the conditions editor's header.
    let device = (view.devices.iter())
        .find(|d| Some(d.id) == view.device)
        .map_or("", |d| d.label.as_str());
    let place = format!("{device} · {}", named(w, view, stack.control));
    moves(ui, w, view, dui, out);
    screens_here(ui, w, view, dui, out);
    for block in &stack.blocks {
        let empty = block.groups.is_empty() && block.zones.is_empty() && block.switch.is_none();
        if empty && view.moves.is_empty() {
            // An empty stack ("New"): the input does nothing in this mode (a knob moving a saturation does).
            ui.label(
                RichText::new(w.get("device.empty", &[("mode", &stack.from.name)]))
                    .color(tones.how),
            );
        }
        // Only the mode's own stacks are edited here; an inherited one goes through Edit / Copy / New first.
        let mut ed = Editing {
            on: editing && !inherited && !stack.gone,
            looked,
            bars: &mut dui.bars,
            panel: &mut dui.zone_panel,
            zone_rects: &mut dui.zone_rects,
            zone_parts: &mut dui.zone_parts,
            editor: &mut dui.editor,
            open_new: &mut dui.open_new,
            line_rects: &mut dui.line_rects,
            card_rects: &mut dui.card_rects,
            styles: &dui.styles,
            driven: &view.driven,
            live: &dui.live,
            merge_them: &mut merge_them,
            anchors: &mut dui.anchors,
            out: &mut *out,
            conditions: &mut dui.conditions,
            view,
            place: &place,
        };
        // No name: the inputs column says which input it is. The line stays where it says
        // something, between several stacks of one input, each with its conditions icon; a single stack's is in the header.
        if stack.blocks.len() > 1 {
            let head = heading(ui, (None, ""), &tones, false);
            let title = || w.get("conditions.level_stack", &[("input", &place)]);
            ed.funnel(ui, w, head.rect, &block.when, block.at, None, title);
        }
        block_body(ui, w, block, &tones, &mut ed, true);
        if let (true, Some(at)) = (ed.on, block.at) {
            ui.add_space(4.0);
            let picked = add_menu(
                ui,
                w,
                at,
                "device.add",
                next_of(Some(block)),
                led_offer(ed.view, at, Some(block)),
                new_zone(ed.view, at),
                crate::screen_form::from_game(ed.view, at.input),
                ed.view,
                ed.view.brightness,
                screen_offer(ed.view, at, Some(block)),
                ed.styles,
                ed.out,
                ed.open_new,
            );
            pick = pick.or(picked.map(|p| (p, at)));
        }
        ui.add_space(8.0);
    }
    if let Some((p, at)) = pick {
        dui.open_dialog(Some(p), view, at);
    }
    // "Merge them?": the one pushed furthest, the merge taking the stack of the one that wins today.
    if let Some((here, other, winner)) = merge_them {
        dui.merge_form = Some(MergeForm::both(
            view,
            [here, other],
            winner,
            &w.get("merge.default_name", &[]),
        ));
    }
}

/// "This key also shows" on a key's own card (DESIGN.md "The Screen action", point 4): what the other inputs put on its screen, a
/// click goes there. Nothing on any other input.
fn screens_here(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    dui: &mut DeviceUi,
    out: &mut Vec<Command>,
) {
    let lines = crate::screen_form::on_key(view);
    if lines.is_empty() {
        return;
    }
    let to = card(None)
        .show(ui, |ui| {
            crate::screen_editor::also_here(ui, w, view, &lines)
        })
        .inner;
    ui.add_space(CARD_GAP);
    if let Some(l) = to {
        let look = Look {
            mode: Some(l.mode),
            live: false,
            held: false,
            device: Some(l.place.device),
            input: Some(l.place.control),
        };
        dui.go(look, out);
    }
}

/// "Saturation of" and "Trim of" on the knob's own card (DESIGN.md "Saturation", point 8): the axes it moves, a click goes
/// there. Nothing on any other input.
fn moves(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    dui: &mut DeviceUi,
    out: &mut Vec<Command>,
) {
    if view.moves.is_empty() {
        return;
    }
    let mut to = None;
    card(None).show(ui, |ui| {
        ui.set_width(ui.available_width());
        for kind in ModifierKind::ALL {
            let mut lines = view.moves.iter().filter(|l| l.kind == kind).peekable();
            if lines.peek().is_some() {
                let of = match kind {
                    ModifierKind::Saturation => w.get("saturation.of", &[]),
                    ModifierKind::Trim => w.get("trim.of", &[]),
                };
                ui.label(RichText::new(of).color(DARK.text));
            }
            for line in lines {
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    let text = moved_words(w, line);
                    let text = RichText::new(text).color(DARK.muted);
                    let r = ui.add(egui::Label::new(text).sense(Sense::click()).truncate());
                    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
                    if r.hint(w.get("saturation.go", &[])).clicked() {
                        to = Some(line);
                    }
                });
            }
        }
    });
    ui.add_space(CARD_GAP);
    if let Some(line) = to {
        let look = Look {
            // The mode looked through already shows it when the line names none.
            mode: match line.place.mode {
                Some(_) => Some(line.mode),
                None => dui.look.mode,
            },
            live: dui.look.live && line.place.mode.is_none(),
            held: false,
            device: Some(line.at.device),
            input: Some(line.at.control),
        };
        dui.go(look, out);
    }
}

/// "WarBRD · X axis → vJoy 1 X", with its mode when it isn't the one looked through.
pub(crate) fn moved_words(w: &Words, line: &crate::model::MovedLine) -> String {
    let target = describe::target(w, &line.target);
    let place = crate::used_list::line(w, &line.place);
    w.get(
        "saturation.place",
        &[("place", &place), ("target", &target)],
    )
}

/// What a Screen's window reads for an action of the stack `at`.
fn screen_view<'a>(
    w: &Words,
    view: &'a DeviceView,
    live_inputs: &'a crate::model::LiveInputs,
    at: StackAt,
    axis: Option<f64>,
) -> crate::screen_editor::ScreenView<'a> {
    use crate::model::ScreenValue;
    let blocks = view.stack.iter().flat_map(|s| &s.blocks);
    let drives = (blocks.filter(|b| b.at == Some(at)).flat_map(|b| &b.groups))
        .flat_map(|g| &g.actions)
        .any(|a| a.enabled && matches!(a.how, crate::model::How::Axis { .. }));
    let zone = sidestick_core::profile::zone_of(at.input).and_then(|z| view.zones.get(z));
    let input = match (zone, view.input) {
        (Some(z), _) => w.get("device.zone", &[("name", &z.name)]),
        (None, Some(c)) => named(w, view, c),
        (None, None) => String::new(),
    };
    crate::screen_editor::ScreenView {
        view,
        live: live_inputs,
        input,
        stack: at,
        control: at.input.control,
        of: match at.input.control {
            Control::Value(_) | Control::Number(_) => ScreenValue::Game,
            _ if drives || crate::screen_form::trims(view, at.input) => ScreenValue::Output,
            _ => ScreenValue::Axis,
        },
        axis,
        amount: None,
        past: None,
    }
}

/// What the saturation's or the trim's window reads for the action at `index` of the stack `at` (None: not one): the curve it acts on now,
/// the one driving while On, else the last whose conditions hold.
fn modifier_view<'a>(
    w: &Words,
    view: &'a DeviceView,
    live: &'a LiveInputs,
    at: StackAt,
    index: usize,
    axis: Option<f64>,
) -> Option<crate::saturation_editor::SaturationView<'a>> {
    let blocks = view.stack.iter().flat_map(|s| &s.blocks);
    let group = (blocks.filter(|b| b.at == Some(at)))
        .flat_map(|b| &b.groups)
        .find(|g| g.modifiers.iter().any(|a| a.index == index))?;
    let linked = (group.modifiers.iter()).find_map(|a| match a.how {
        crate::model::How::Saturation { linked, .. } if a.index == index => Some(linked),
        _ => None,
    });
    let on = (group.actions.iter()).filter(|a| a.enabled);
    let driving = on
        .clone()
        .find(|a| live.winners.contains(&(at, a.index)))
        .or_else(|| {
            on.clone()
                .rfind(|a| condition_form::holds(&a.full.when, live, view))
        })
        .or(group.actions.first());
    let curve = driving.and_then(|a| match (&a.full.kind, &a.how) {
        (
            sidestick_core::profile::ActionKind::Axis { setup, .. },
            crate::model::How::Axis { rest, .. },
        ) => Some(crate::saturation_form::Shaped {
            setup: setup.clone(),
            part: a.full.part,
            rest: *rest,
        }),
        _ => None,
    });
    Some(crate::saturation_editor::SaturationView {
        view,
        live,
        target: describe::target(w, &group.target),
        curve,
        axis,
        linked: linked.unwrap_or(0),
    })
}

/// The stack's header, between the device color and the mode color: the input's name; a
/// merged axis's "merged into Rudder" in green with a "?" whose hint says which other axis shares it; a "···" with
/// "Use {parent}'s stack" while the mode looked at has a stack of its own (none in Default: nothing to give back); left of
/// it the whole input's conditions icon.
fn stack_header(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    stack: &StackView,
    looked: sidestick_core::profile::ModeId,
    editing: bool,
    dui: &mut DeviceUi,
) {
    let this = view.device.map(|device| InputRef {
        device,
        control: stack.control,
    });
    let merged = stack.merge.as_ref().filter(|t| t.here);
    let stepped = stack.stepped.as_ref().filter(|t| t.here);
    // The hint: "Merged with …" as its title, then what it means.
    let title = merged.and_then(|tag| {
        view.merges
            .get(tag.index)
            .and_then(|m| m.from.iter().find(|i| Some(**i) != this))
            .map(|other| {
                let other = crate::merge_dialog::axis_name(w, view, *other);
                w.get("merge.with_other", &[("other", &other)])
            })
    });
    let mut details = vec![w.get("merge.shared", &[])];
    if merged.is_some_and(|t| t.kept) {
        details.push(w.get("merge.kept", &[]));
    }
    // A button moving an axis by steps: which does what, whether it's merged further or not.
    let title = match stepped.and_then(|t| view.stepped.get(t.index)) {
        Some(a) => {
            details[0] = w.get("stepped.shared", &[]);
            if stepped.is_some_and(|t| t.kept) {
                details.truncate(1);
                details.push(w.get("stepped.kept", &[]));
            }
            Some(describe::stepped_buttons(w, &a.spec))
        }
        None => title,
    };
    let parent = view
        .modes
        .iter()
        .find(|m| m.mode.id == looked)
        .and_then(|m| m.parent.clone())
        .filter(|_| editing && stack.from.id == looked);
    ui.horizontal(|ui| {
        ui.label(RichText::new(named(w, view, stack.control)).color(DARK.text));
        if let Some(tag) = stepped {
            ui.label(RichText::new("·").color(DARK.faint));
            ui.label(RichText::new(describe::stepped_tag(w, tag)).color(MERGED));
        }
        if let Some(tag) = merged {
            ui.label(RichText::new("·").color(DARK.faint));
            ui.label(RichText::new(w.get("merge.tag", &[("name", &tag.name)])).color(MERGED));
        }
        // The whole input's conditions (task K): the stack's own, when it's edited here (its first stack).
        let first = (stack.blocks.first())
            .filter(|_| editing && stack.from.id == looked)
            .and_then(|b| b.at.map(|at| (at, b.when.clone())));
        let level = {
            let device = (view.devices.iter())
                .find(|d| Some(d.id) == view.device)
                .map_or("", |d| d.label.as_str());
            let place = format!("{device} · {}", named(w, view, stack.control));
            w.get("conditions.level_stack", &[("input", &place)])
        };
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let dotted = parent.is_some() || first.is_some();
            if dotted {
                let dots = theme::dots(ui, 14.0);
                egui::Popup::menu(&dots).show(|ui| {
                    if let Some((at, when)) = &first
                        && ui.button(w.get("conditions.menu", &[])).clicked()
                    {
                        let form = ConditionForm::new(*at, None, level.clone(), when.clone());
                        dui.conditions = Some(form);
                    }
                    if let Some(parent) = &parent {
                        let word = w.get("device.use_parent", &[("parent", &parent.name)]);
                        if ui.button(word).clicked() {
                            dui.use_parent = Some(crate::stack_form::UseParent {
                                mode: looked,
                                input: stack.input,
                                parent: parent.clone(),
                            });
                        }
                    }
                });
            }
            // A single stack's conditions; several (a hand-written profile) each have theirs on their own line.
            if let [block] = stack.blocks.as_slice()
                && !block.when.is_empty()
            {
                let holds = condition_form::holds(&block.when, &dui.live, view);
                let edit = first.as_ref().filter(|_| !stack.gone);
                // Lined up with the cards' own, "···" or not.
                ui.add_space(if dotted { 3.0 } else { 32.0 });
                let (rect, _) = ui.allocate_exact_size(Vec2::new(18.0, 14.0), Sense::hover());
                let id = egui::Id::unique(("funnel", "header", block.at));
                let hint = if holds {
                    "conditions.icon_true"
                } else {
                    "conditions.icon_false"
                };
                let r =
                    theme::funnel_in(ui, id, rect, holds, edit.is_some()).hint(w.get(hint, &[]));
                if let (true, Some((at, when))) = (r.clicked(), edit) {
                    dui.conditions = Some(ConditionForm::new(*at, None, level, when.clone()));
                }
            }
            if let Some(title) = &title {
                // A very dim frame on hover, just enough to catch the eye.
                let galley = ui.painter().layout_no_wrap(
                    "?".into(),
                    crate::theme::font(crate::look::TextSize::Body),
                    DARK.muted,
                );
                let size = Vec2::new(galley.size().x + 10.0, galley.size().y + 4.0);
                let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
                if response.hovered() {
                    ui.painter().rect(
                        rect,
                        CornerRadius::same(RADIUS),
                        DARK.line.gamma_multiply(0.5),
                        Stroke::new(OUTLINE * 0.5, DARK.line),
                        egui::StrokeKind::Inside,
                    );
                }
                ui.painter()
                    .galley(rect.center() - galley.size() / 2.0, galley, DARK.muted);
                response.titled_hint(title, &details.join("\n"));
            }
        });
    });
    ui.add_space(2.0);
}

/// The stack's colors: the output line a notch under full white, the actions a fainter gray;
/// everything grayed when the stack comes from another layer.
struct Tones {
    /// The stack comes from another mode: everything grayed, warnings too.
    inherited: bool,
    output: Color32,
    how: Color32,
    heading: Color32,
}

impl Tones {
    fn new(inherited: bool) -> Self {
        if inherited {
            Self {
                inherited,
                output: DARK.faint,
                how: DARK.faint.gamma_multiply(0.75),
                heading: DARK.faint,
            }
        } else {
            Self {
                inherited,
                output: DARK.text.gamma_multiply(0.9),
                how: DARK.muted.gamma_multiply(0.85),
                heading: DARK.text,
            }
        }
    }
}

/// Whether an action can have conditions of its own: not a Screen, one per key and mode.
fn takes_conditions(a: &sidestick_core::profile::Action) -> bool {
    sidestick_core::screen::Screen::of(a).is_none()
}

/// A heading: the name over a thin line (its conditions icon on its right, drawn by the caller: [`Editing::funnel`]).
/// Returns the whole row's response (a zone's heading takes a right click when `click`).
fn heading(
    ui: &mut egui::Ui,
    (kind, name): (Option<&str>, &str),
    tones: &Tones,
    click: bool,
) -> egui::Response {
    let row = ui.horizontal(|ui| {
        // A fixed word before the name ("Zone") in gray, the name standing out.
        if let Some(kind) = kind {
            ui.label(RichText::new(kind).color(tones.how));
        }
        ui.label(RichText::new(name).color(tones.heading).strong());
    });
    // The whole row, full width, takes the clicks (the name alone is a small target).
    let full = egui::Rect::from_min_max(
        Pos2::new(ui.max_rect().left(), row.response.rect.top()),
        Pos2::new(ui.max_rect().right(), row.response.rect.bottom()),
    );
    let sense = if click {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(full, row.response.id.with("row"), sense);
    let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hline(line.x_range(), line.center().y, Stroke::new(0.5, DARK.line));
    ui.add_space(4.0);
    response
}

/// Whether the stack being drawn is edited, and where its edits go.
struct Editing<'a> {
    on: bool,
    /// The mode looked through: a zone's stack from another mode isn't edited here.
    looked: sidestick_core::profile::ModeId,
    out: &'a mut Vec<Command>,
    bars: &'a mut zone_bar::Bars,
    /// The zone whose "…" panel is open.
    panel: &'a mut Option<ZoneKey>,
    /// Where each zone is on screen this frame (the panel leaves it bright; the zone tip's anchor).
    zone_rects: &'a mut HashMap<ZoneKey, egui::Rect>,
    /// Each zone's title and range bar (the zone walk's spots).
    zone_parts: &'a mut HashMap<ZoneKey, (egui::Rect, egui::Rect)>,
    editor: &'a mut Option<Editor>,
    open_new: &'a mut Option<OpenNew>,
    line_rects: &'a mut HashMap<ZoneKey, egui::Rect>,
    card_rects: &'a mut HashMap<ZoneKey, egui::Rect>,
    styles: &'a std::collections::BTreeMap<String, NewStyle>,
    /// The vJoy axes the profile drives: grayed in the output picker.
    driven: &'a [sidestick_core::output::VJoyAxis],
    /// "Merge them?" clicked: this axis and the one that always wins.
    merge_them: &'a mut Option<(InputRef, InputRef, InputRef)>,
    /// This frame's tip anchors.
    anchors: &'a mut std::collections::BTreeMap<&'static str, egui::Rect>,
    /// The live views' axes and zones (the zone bars' dot and lit zone).
    live: &'a LiveInputs,
    /// The conditions editor, opened from an icon or a menu (task K).
    conditions: &'a mut Option<ConditionForm>,
    /// The view: its zones and merges, as conditions read them (the icons' color, Off).
    view: &'a DeviceView,
    /// "Device · input": the conditions editor's header.
    place: &'a str,
}

impl Editing<'_> {
    fn send(&mut self, at: Option<StackAt>, edit: StackEdit) {
        if let Some(at) = at {
            self.out.push(Command::StackEdit { at, edit });
        }
    }

    /// The conditions icon at the right end of `row` (DESIGN.md "GUI", point 6), none without conditions: green
    /// while they hold, gray while they don't (Off and On alike). A click opens the conditions editor on the stack
    /// `at` (`action` None) or one of its actions, `title` naming it in the header.
    #[allow(clippy::too_many_arguments)]
    fn funnel(
        &mut self,
        ui: &mut egui::Ui,
        w: &Words,
        row: egui::Rect,
        when: &sidestick_core::condition::Conditions,
        at: Option<StackAt>,
        action: Option<usize>,
        title: impl FnOnce() -> String,
    ) {
        if when.is_empty() {
            return;
        }
        let holds = condition_form::holds(when, self.live, self.view);
        let click = self.on && at.is_some();
        let id = egui::Id::unique(("funnel", at, action));
        let hint = if holds {
            "conditions.icon_true"
        } else {
            "conditions.icon_false"
        };
        let r = theme::funnel(ui, id, row, holds, click).hint(w.get(hint, &[]));
        if let (true, Some(at)) = (r.clicked(), at) {
            self.open_conditions(at, action, title(), when);
        }
    }

    fn open_conditions(
        &mut self,
        at: StackAt,
        action: Option<usize>,
        title: String,
        when: &sidestick_core::condition::Conditions,
    ) {
        *self.conditions = Some(ConditionForm::new(at, action, title, when.clone()));
    }

    /// The right click on an action's line: disable / enable, delete (DESIGN.md "The stack editor").
    /// `dots`: the card's "···" (shown on hover), which opens the same menu on a click (what
    /// can be clicked shows it).
    #[allow(clippy::too_many_arguments)]
    fn menu(
        &mut self,
        w: &Words,
        response: &egui::Response,
        dots: Option<&egui::Response>,
        at: Option<StackAt>,
        index: usize,
        enabled: bool,
        full: Option<&sidestick_core::profile::Action>,
        shared: Option<crate::model::SharedLine>,
        when: (&sidestick_core::condition::Conditions, String),
    ) {
        if !self.on {
            return;
        }
        // Its preset's shared condition (on the curve's own menu, so two curves
        // with a preset on one output each have theirs): "Use its own condition" on a linked curve, "Same as the
        // other 6 axes" on one using the preset with none.
        let shared_item = shared.map(|s| {
            use sidestick_core::shared::SharedEdit;
            if s.linked {
                (
                    w.get("shared.own", &[]),
                    "shared.own_hint",
                    SharedEdit::OwnCopy,
                )
            } else {
                (
                    w.count("shared.same", s.uses, &[]),
                    "shared.same_hint",
                    SharedEdit::Link,
                )
            }
        });
        // Its editor: "Edit…" in the menu, or a double-click on the line.
        let editable = full.filter(|a| Editor::fits(a));
        let mut edit = response.double_clicked();
        let mut picked = None;
        let mut conditions = false;
        let mut items = |ui: &mut egui::Ui| {
            if editable.is_some() && ui.button(w.get("device.edit_action", &[])).clicked() {
                edit = true;
            }
            // Its conditions (task K): the same editor as its icon's.
            if full.is_none_or(takes_conditions)
                && ui.button(w.get("conditions.menu", &[])).clicked()
            {
                conditions = true;
            }
            if let Some((text, hint, edit)) = &shared_item
                && ui.button(text).hint(w.get(hint, &[])).clicked()
            {
                picked = Some(StackEdit::Shared {
                    action: index,
                    edit: *edit,
                });
            }
            let word = if enabled {
                "device.disable"
            } else {
                "device.enable"
            };
            if ui.button(w.get(word, &[])).clicked() {
                picked = Some(StackEdit::Enable(index, !enabled));
            }
            if ui.button(w.get("device.delete", &[])).clicked() {
                picked = Some(StackEdit::Remove(index));
            }
        };
        response.context_menu(&mut items);
        if let Some(dots) = dots {
            egui::Popup::menu(dots).show(&mut items);
        }
        if let Some(edit) = picked {
            self.send(at, edit);
        }
        if let (true, Some(at), Some(action)) = (edit, at, editable) {
            *self.editor = Some(Editor::new(at, index, action.clone()));
        }
        if let (true, Some(at)) = (conditions, at) {
            let (when, title) = when;
            self.open_conditions(at, Some(index), title, when);
        }
    }
}

/// What a dragged action line carries: its stack, its output group (by its first action), its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Moving {
    at: StackAt,
    group: usize,
    from: usize,
}

/// Drag and drop within an output's group: the line dragged, a line where it would land (above the line
/// hovered when coming from below, under it when coming from above), the move on release.
fn reorder(
    ui: &egui::Ui,
    r: &egui::Response,
    at: StackAt,
    group: usize,
    index: usize,
    ed: &mut Editing,
) {
    r.dnd_set_drag_payload(Moving {
        at,
        group,
        from: index,
    });
    if r.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    let fits = |m: &Moving| m.at == at && m.group == group && m.from != index;
    if let Some(m) = r.dnd_hover_payload::<Moving>().filter(|m| fits(m)) {
        let y = if m.from > index {
            r.rect.top() - 1.0
        } else {
            r.rect.bottom() + 1.0
        };
        ui.painter()
            .hline(r.rect.x_range(), y, Stroke::new(2.0, crate::theme::ZONE));
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    if let Some(m) = r.dnd_release_payload::<Moving>().filter(|m| fits(m)) {
        ed.send(
            Some(at),
            StackEdit::Move {
                from: m.from,
                to: index,
            },
        );
    }
}

/// The other actions of the stack `at` than the `index`-th (its outputs' groups: where a preset can be twice), for
/// Load preset's "already in this stack".
fn stack_others(
    view: &DeviceView,
    at: StackAt,
    index: usize,
) -> Vec<sidestick_core::profile::Action> {
    let blocks = view.stack.iter().flat_map(|s| &s.blocks);
    let all = blocks.flat_map(|b| std::iter::once(b).chain(b.zones.iter().flat_map(|z| &z.blocks)));
    all.filter(|b| b.at == Some(at))
        .flat_map(|b| (b.groups.iter()).flat_map(|g| g.actions.iter().chain(&g.modifiers)))
        .filter(|a| a.index != index)
        .map(|a| a.full.clone())
        .collect()
}

/// A line of the stack that takes a right click.
fn line(ui: &mut egui::Ui, text: RichText, ed: &Editing) -> egui::Response {
    let sense = if ed.on {
        Sense::click()
    } else {
        Sense::hover()
    };
    ui.add(egui::Label::new(text).sense(sense))
}

/// `cards`: its outputs and zones each a card (a stack's top level); a zone's own stack inside its card stays flat.
/// The output's "+": one more curve, or the saturation or the trim it hasn't got, in a small menu; a curve at once when it has
/// both.
fn plus(
    ui: &mut egui::Ui,
    w: &Words,
    at: Option<StackAt>,
    group: &crate::model::Group,
    last: usize,
    ed: &mut Editing,
) {
    let button = egui::Button::new(RichText::new("+").color(DARK.muted)).frame_when_inactive(false);
    let r = ui.add(button);
    let mut curve = false;
    let missing: Vec<ModifierKind> = (ModifierKind::ALL.into_iter())
        .filter(|k| {
            let has = |a: &crate::model::ActionLine| Modifier::of(&a.full).map(|m| m.kind);
            !group.modifiers.iter().any(|a| has(a) == Some(*k))
        })
        .collect();
    if !missing.is_empty() {
        let r = r.hint(w.get("saturation.plus_hint", &[]));
        egui::Popup::menu(&r).show(|ui| {
            curve = (ui.button(w.get("saturation.add_curve", &[])))
                .hint(w.get("device.add_curve", &[]))
                .clicked();
            for kind in missing {
                let (add, hint, new) = match kind {
                    ModifierKind::Saturation => (
                        w.get("saturation.add", &[]),
                        w.get("saturation.add_hint", &[]),
                        NewAction::Saturation(last),
                    ),
                    ModifierKind::Trim => (
                        w.get("trim.add", &[]),
                        w.get("trim.add_hint", &[]),
                        NewAction::Trim(last),
                    ),
                };
                let clicked = ui.button(add).hint(hint).clicked();
                if let (true, Some(at)) = (clicked, at) {
                    ed.send(Some(at), StackEdit::Add(new));
                    // Its window opens once the view shows it.
                    *ed.open_new = Some(OpenNew {
                        modifier: Some(kind),
                        ..OpenNew::on(ed.view, at, last)
                    });
                }
            }
        });
    } else {
        curve = r.hint(w.get("device.add_curve", &[])).clicked();
    }
    if curve {
        ed.send(at, StackEdit::Add(NewAction::Another(last)));
    }
}

/// The Screen group's "+": one more, as the last one, its window opened to change it.
fn another_screen(
    ui: &mut egui::Ui,
    w: &Words,
    at: Option<StackAt>,
    last: usize,
    ed: &mut Editing,
) {
    let button = egui::Button::new(RichText::new("+").color(DARK.muted)).frame_when_inactive(false);
    let r = ui.add(button).hint(w.get("screen.add_plus", &[]));
    if let (true, Some(at)) = (r.clicked(), at) {
        ed.send(Some(at), StackEdit::Add(NewAction::Another(last)));
        *ed.open_new = Some(OpenNew::on(ed.view, at, last + 1));
    }
}

/// An output's saturation or trim, under its curves: its line, its menu and its conditions as any action's; in orange with nothing
/// that moves it, a click opening its window.
fn modifier_row(
    ui: &mut egui::Ui,
    w: &Words,
    at: Option<StackAt>,
    group: &crate::model::Group,
    a: &crate::model::ActionLine,
    tones: &Tones,
    ed: &mut Editing,
) {
    let mut open = false;
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        let words = describe::how(w, a);
        let r = line(ui, RichText::new(&words).color(tones.how), ed);
        let r = match ed.on {
            true => r.hint(w.get("device.line_hint", &[])),
            false => r,
        };
        if let Some(at) = at {
            ed.line_rects.insert((at, a.index), r.rect);
        }
        let action = format!("{} {words}", describe::target(w, &group.target));
        let title = w.get(
            "conditions.level_action",
            &[("action", &action), ("input", ed.place)],
        );
        let when = (&a.full.when, title.clone());
        let (index, full) = (a.index, Some(&a.full));
        ed.menu(w, &r, None, at, index, a.enabled, full, None, when);
        ed.funnel(ui, w, r.rect, &a.full.when, at, Some(index), || title);
        let unmoved = Modifier::of(&a.full).is_some_and(|m| m.by.is_none());
        if unmoved && a.enabled {
            let orange = match tones.inherited {
                true => tones.how,
                false => theme::level(Level::Orange),
            };
            let text = RichText::new(w.get("saturation.unmoved", &[])).color(orange);
            let label = egui::Label::new(text);
            if ed.on {
                let r = ui.add(label.sense(Sense::click()));
                open = r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
            } else {
                ui.add(label);
            }
        }
    });
    if let (true, Some(at)) = (open, at) {
        *ed.editor = Some(Editor::new(at, a.index, a.full.clone()));
    }
    let said = match &a.warning {
        Some(crate::model::LineWarning::SaturationPresetMissing(name)) => {
            w.get("saturation.preset_missing", &[("name", name)])
        }
        Some(crate::model::LineWarning::CopiedFromDeletedPreset(name)) => {
            w.get("device.copied_from_deleted_preset", &[("name", name)])
        }
        // Its key's light.
        Some(crate::model::LineWarning::LedPresetMissing(name)) => {
            w.get("device.led_preset_missing", &[("name", name)])
        }
        Some(crate::model::LineWarning::LedNotInProfile(device)) => {
            led_not_in_profile(w, device.as_deref())
        }
        _ => return,
    };
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        ui.add(theme::Signed::new(Level::Orange, said));
    });
}

fn block_body(
    ui: &mut egui::Ui,
    w: &Words,
    block: &StackBlock,
    tones: &Tones,
    ed: &mut Editing,
    cards: bool,
) {
    for g in &block.groups {
        let frame = if cards { card(None) } else { Frame::new() };
        let mut card_key = None;
        let shown = frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            let text = RichText::new(describe::target(w, &g.target)).color(tones.output);
            let card = g
                .actions
                .first()
                .and_then(|a| block.at.map(|at| (at, a.index)));
            // The card's background under its lines (last frame's place): a double click there opens its editor.
            let card_double = ed.on
                && card.is_some_and(|k| {
                    ed.card_rects.get(&k).is_some_and(|&r| {
                        ui.interact(r, egui::Id::unique(("card-bg", k.0, k.1)), Sense::click())
                            .double_clicked()
                    })
                });
            let output = match (&g.target, ed.on, g.actions.first()) {
                // The output line's own menu (one menu per object): a click picks another vJoy
                // device or axis, for every action on it; it shows a "▾" (what can be clicked shows it).
                (crate::model::Target::VJoyAxis(t), true, Some(first)) => {
                    let r = theme::picker(ui, text).hint(w.get("device.output_hint", &[]));
                    // "After the pre-map"'s first tip: this output, already a click.
                    ed.anchors.entry("premap_output").or_insert(r.rect);
                    if let Some(to) = axis_output_menu(w, &r, *t, ed.driven) {
                        ed.send(
                            block.at,
                            StackEdit::AxisOutput {
                                action: first.index,
                                to,
                            },
                        );
                    }
                    r
                }
                // A cycle following the game (step 5): "Cycle · follows Gear lever", ⚠ in orange on a problem with its
                // line on hover (DESIGN.md "The cycle", its card).
                (crate::model::Target::Cycle, _, Some(first))
                    if let crate::model::How::Cycle { sets, .. } = &first.how
                        && let Some((follows, problem)) = crate::cycle_sync::card(
                            w,
                            sets,
                            &ed.view.games,
                            &crate::cycle_sync::addon_names(&ed.view.devices),
                        ) =>
                {
                    let inner = ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(text);
                        ui.label(RichText::new(format!("· {follows}")).color(DARK.muted));
                        if let Some(why) = &problem {
                            ui.label(RichText::new("⚠").color(theme::level(Level::Orange)))
                                .hint(why);
                        }
                    });
                    let sense = if ed.on {
                        Sense::click()
                    } else {
                        Sense::hover()
                    };
                    inner.response.interact(sense)
                }
                _ => line(ui, text, ed),
            };
            // The card's menu, on a right click anywhere on its output line or on its "···" (shown on hover): Edit…
            // when it has one action with an editor, Conditions… (one place, the same on every
            // card), Delete for every action on it. Beside the "···", on hover, its two icons:
            // Edit and Delete. A double click anywhere on the card opens
            // its editor (an axis: the curve editor), not only on its lines.
            if ed.on
                && let (Some(first), Some(key)) = (g.actions.first(), card)
            {
                let last = ed.card_rects.get(&key).copied();
                let dots = theme::card_dots(
                    ui,
                    egui::Id::unique(("card-dots", key.0, key.1)),
                    output.rect,
                    last,
                );
                let single = (g.actions.len() == 1)
                    .then_some(&first.full)
                    .filter(|a| Editor::fits(a));
                let over = ui.rect_contains_pointer(output.rect)
                    || last.is_some_and(|c| ui.rect_contains_pointer(c));
                let shown = over
                    || egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&dots));
                let right = ui.max_rect().right() - 21.0;
                let slot = |n: f32| {
                    egui::Rect::from_min_size(
                        Pos2::new(right - 20.0 * n, output.rect.top()),
                        Vec2::new(20.0, output.rect.height().max(14.0)),
                    )
                };
                let mut delete = theme::icon_at(
                    ui,
                    egui::Id::unique(("card-bin", key.0, key.1)),
                    slot(1.0),
                    theme::Icon::Bin,
                    shown,
                )
                .hint(w.get(
                    if g.actions.len() > 1 {
                        "device.delete_all"
                    } else {
                        "device.delete"
                    },
                    &[],
                ))
                .clicked();
                let mut edit = single.is_some()
                    && (theme::icon_at(
                        ui,
                        egui::Id::unique(("card-pencil", key.0, key.1)),
                        slot(2.0),
                        theme::Icon::Pencil,
                        shown,
                    )
                    .hint(w.get("device.card_edit_hint", &[]))
                    .clicked()
                        || output.double_clicked()
                        || card_double);
                let mut conditions = None;
                let mut items = |ui: &mut egui::Ui| {
                    if single.is_some() && ui.button(w.get("device.edit_action", &[])).clicked() {
                        edit = true;
                    }
                    // One action: its conditions; several (curves on one axis): which one.
                    if let [a] = g.actions.as_slice() {
                        if takes_conditions(&a.full)
                            && ui.button(w.get("conditions.menu", &[])).clicked()
                        {
                            conditions = Some(a.index);
                        }
                    } else if g.actions.iter().all(|a| takes_conditions(&a.full)) {
                        ui.menu_button(w.get("conditions.menu", &[]), |ui| {
                            for a in &g.actions {
                                if ui.button(describe::how(w, a)).clicked() {
                                    conditions = Some(a.index);
                                }
                            }
                        });
                    }
                    let word = if g.actions.len() > 1 {
                        "device.delete_all"
                    } else {
                        "device.delete"
                    };
                    if ui.button(w.get(word, &[])).clicked() {
                        delete = true;
                    }
                };
                output.context_menu(&mut items);
                egui::Popup::menu(&dots).show(&mut items);
                if delete {
                    ed.send(block.at, StackEdit::RemoveOutput(first.index));
                }
                if let (true, Some(action)) = (edit, single) {
                    *ed.editor = Some(Editor::new(key.0, first.index, action.clone()));
                }
                if let Some(index) = conditions
                    && let Some(a) = g.actions.iter().find(|a| a.index == index)
                {
                    let action =
                        format!("{} {}", describe::target(w, &g.target), describe::how(w, a));
                    let title = w.get(
                        "conditions.level_action",
                        &[("action", &action), ("input", ed.place)],
                    );
                    ed.open_conditions(key.0, Some(index), title, &a.full.when);
                }
            }
            let axis = matches!(g.target, crate::model::Target::VJoyAxis(_));
            let mut group = output.rect;
            for a in &g.actions {
                let row = ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    let text = RichText::new(describe::how(w, a)).color(tones.how);
                    // Two or more actions on one output: drag one onto another to reorder them (point 7).
                    let movable = ed.on && g.actions.len() > 1;
                    // A cycle's rows in one line, cut with "…" at the card's width (DESIGN.md "The cycle", its card).
                    let cycle = matches!(a.how, crate::model::How::Cycle { .. }) && a.enabled;
                    let r = if movable || cycle {
                        // The normal pointer on hover; the grabbing hand only while dragging.
                        let sense = match (movable, ed.on) {
                            (true, _) => Sense::click_and_drag(),
                            (false, true) => Sense::click(),
                            (false, false) => Sense::hover(),
                        };
                        let label = egui::Label::new(text).sense(sense);
                        ui.add(if cycle { label.truncate() } else { label })
                    } else {
                        line(ui, text, ed)
                    };
                    // Its menu is a right click away: say so (it goes unnoticed).
                    let r = if ed.on {
                        r.hint(w.get("device.line_hint", &[]))
                    } else {
                        r
                    };
                    if let Some(at) = block.at {
                        ed.line_rects.insert((at, a.index), r.rect);
                        if movable {
                            reorder(ui, &r, at, g.actions[0].index, a.index, ed);
                        }
                    }
                    let action =
                        format!("{} {}", describe::target(w, &g.target), describe::how(w, a));
                    let title = w.get(
                        "conditions.level_action",
                        &[("action", &action), ("input", ed.place)],
                    );
                    let when = (&a.full.when, title.clone());
                    ed.menu(
                        w,
                        &r,
                        None,
                        block.at,
                        a.index,
                        a.enabled,
                        Some(&a.full),
                        a.shared,
                        when,
                    );
                    ed.funnel(ui, w, r.rect, &a.full.when, block.at, Some(a.index), || {
                        title
                    });
                    // A Screen's light: a swatch per text, in the order they show.
                    if let Some(s) = sidestick_core::screen::Screen::of(&a.full)
                        && crate::screen_form::has_light(s)
                    {
                        for list in crate::screen_form::lists(s) {
                            led_swatch(ui, crate::led_steps::swatch(list));
                        }
                    }
                    // "Now active" while On, only where the axis is contested: two or more actions
                    // on it, here or in other stacks; a lone curve always wins.
                    let contested = axis && (g.actions.len() > 1 || !g.also.is_empty());
                    if contested
                        && block
                            .at
                            .is_some_and(|at| ed.live.winners.contains(&(at, a.index)))
                    {
                        ui.label(RichText::new(w.get("device.now_active", &[])).color(DARK.ok));
                    }
                    // The "+" for one more curve on this axis (a second one with conditions): axis outputs only, on the
                    // last curve's line, not the output's (no other use is useful and clear).
                    let last = g.actions.last().is_some_and(|l| l.index == a.index);
                    let output = axis || matches!(g.target, crate::model::Target::GameAxis { .. });
                    if ed.on && last && output {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            plus(ui, w, block.at, g, a.index, ed);
                        });
                    }
                    if ed.on && last && g.target == crate::model::Target::Screen {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            another_screen(ui, w, block.at, a.index, ed);
                        });
                    }
                });
                group = group.union(row.response.rect);
                // A linked curve left alone in its stack (A7): a yellow line, "centered unless … is held", with "Use no
                // condition" (warn, let the user decide). Its "when … · same on 6 axes" is a
                // footnote in its curve editor, not on the card (clutter).
                if a.shared.is_some_and(|s| s.linked && s.alone) {
                    let text = shared_words(w, ed.view, &a.full.when, None);
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(12.0);
                        ui.label(RichText::new(text).color(if tones.inherited {
                            tones.how
                        } else {
                            YELLOW
                        }))
                        .hint(w.get("shared.alone_hint", &[]));
                        if ed.on {
                            let fix = egui::Button::new(
                                RichText::new(w.get("shared.use_none", &[])).color(YELLOW),
                            )
                            .stroke(Stroke::new(OUTLINE * 0.5, YELLOW));
                            if ui
                                .add(fix)
                                .hint(w.get("shared.use_none_hint", &[]))
                                .clicked()
                            {
                                ed.send(
                                    block.at,
                                    StackEdit::Shared {
                                        action: a.index,
                                        edit: sidestick_core::shared::SharedEdit::Unlink,
                                    },
                                );
                            }
                        }
                    });
                }
                // Its warning line, at its level (DESIGN.md GUI "Levels"): a copy left by a deleted
                // preset changed under the user (orange); a preset missing runs the axis straight, a no-go (red).
                if let Some(warning) = &a.warning {
                    use sidestick_core::level::Level;
                    let (text, level) = match warning {
                        crate::model::LineWarning::Value(why) => {
                            (crate::value_form::problem_words(w, *why), Level::Orange)
                        }
                        crate::model::LineWarning::ValueInSteps => {
                            (w.get("value.in_steps", &[]), Level::Orange)
                        }
                        crate::model::LineWarning::ValueInRows => {
                            (w.get("value.in_rows", &[]), Level::Orange)
                        }
                        crate::model::LineWarning::SetsNoAxis => {
                            (w.get("set_axis.nothing", &[]), Level::Orange)
                        }
                        crate::model::LineWarning::RowSetsNoAxis => {
                            (w.get("set_axis.row_nothing", &[]), Level::Orange)
                        }
                        crate::model::LineWarning::NoRows => {
                            (w.get("cycle_editor.nothing", &[]), Level::Orange)
                        }
                        crate::model::LineWarning::CopiedFromDeletedPreset(name) => (
                            w.get("device.copied_from_deleted_preset", &[("name", name)]),
                            Level::Orange,
                        ),
                        crate::model::LineWarning::PresetMissing(name) => (
                            w.get("device.preset_missing", &[("name", name)]),
                            Level::Red,
                        ),
                        crate::model::LineWarning::LedPresetMissing(name) => (
                            w.get("device.led_preset_missing", &[("name", name)]),
                            Level::Orange,
                        ),
                        crate::model::LineWarning::MacroPresetMissing(name) => (
                            w.get("device.macro_preset_missing", &[("name", name)]),
                            Level::Orange,
                        ),
                        crate::model::LineWarning::SaturationPresetMissing(name) => (
                            w.get("saturation.preset_missing", &[("name", name)]),
                            Level::Orange,
                        ),
                        crate::model::LineWarning::LedNotInProfile(device) => {
                            (led_not_in_profile(w, device.as_deref()), Level::Orange)
                        }
                    };
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        ui.add(crate::theme::Signed::new(level, text));
                    });
                }
                // "After the pre-map"'s second tip: the first line of a button's stack you can edit (a zone's
                // button action on an axis never).
                if ed.on && !axis && Editor::fits(&a.full) {
                    ed.anchors
                        .entry("premap_button")
                        .or_insert(row.response.rect);
                }
            }
            for a in &g.modifiers {
                modifier_row(ui, w, block.at, g, a, tones, ed);
            }
            card_key = card;
            if ed.on && axis && g.actions.len() > 1 {
                ed.anchors.entry("curves").or_insert(group);
            }
            // Another input drives this output too (C10): a yellow line right under it, on every stack involved,
            // saying who always wins when it's certain, with "Merge them?".
            if !g.also.is_empty() {
                let names: Vec<crate::model::Driver> =
                    g.also.iter().map(|(d, _)| d.clone()).collect();
                let loses = g.actions.iter().any(|a| a.driven_by.is_some());
                let key = if loses {
                    "device.never"
                } else if g.always_wins {
                    "device.wins"
                } else {
                    "device.shared"
                };
                let line = ui.horizontal_wrapped(|ui| {
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(describe::also_as(w, key, &g.target, &names))
                            .color(if tones.inherited { tones.how } else { YELLOW }),
                    );
                    // "Merge them?" for two device axes.
                    let here = block
                        .at
                        .map(|at| at.input)
                        .filter(|h| !h.device.is_virtual());
                    let other = match g.also.as_slice() {
                        [(_, o)] if !o.device.is_virtual() => Some(*o),
                        _ => None,
                    };
                    if let (true, true, Some(here), Some(other)) = (ed.on, axis, here, other) {
                        let merge = egui::Button::new(
                            RichText::new(w.get("device.merge_them", &[])).color(YELLOW),
                        )
                        .stroke(Stroke::new(OUTLINE * 0.5, YELLOW));
                        if ui.add(merge).clicked() {
                            // The merge takes the stack of the one that wins today.
                            let winner = if loses { other } else { here };
                            *ed.merge_them = Some((here, other, winner));
                        }
                    }
                });
                // Two axes: the last one wins, "Merge them?" (the "driven" tip). Buttons and hats: both press it
                // (the "shared" tip: the axis tip makes no sense on a button).
                if ed.on {
                    let tip = if axis { "driven" } else { "shared" };
                    ed.anchors.entry(tip).or_insert(line.response.rect);
                }
            }
        });
        // The whole gray card, its margins included: its icons on hover, a double click on
        // any empty part of it.
        if let Some(key) = card_key {
            ed.card_rects.insert(key, shown.response.rect);
        }
        ui.add_space(if cards { CARD_GAP } else { 2.0 });
    }
    for z in &block.zones {
        ui.add_space(if cards { 0.0 } else { 4.0 });
        // A zone is a stack inside the axis's stack: a card of its own at the top, else indented
        // with a bar on its left.
        let frame = if cards {
            card(None)
        } else {
            Frame::new().inner_margin(Margin {
                left: 12,
                right: 0,
                top: 2,
                bottom: 2,
            })
        };
        let response = frame
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                // A disabled zone: the whole card grayed; its menu still answers.
                if !z.enabled {
                    ui.multiply_opacity(0.4);
                }
                let kind = w.get("device.zone_word", &[]);
                // A double-click on the heading opens the zone's panel.
                let head = heading(ui, (Some(&kind), &z.name), tones, ed.on);
                // Its conditions gate the zone's button (the zone action's own, task K).
                let title = w.get(
                    "conditions.level_zone",
                    &[("name", &z.name), ("input", ed.place)],
                );
                ed.funnel(ui, w, head.rect, &z.when, block.at, Some(z.action), || {
                    title.clone()
                });
                // Read by conditions: said in green on the right of its name, before the icons' column.
                if z.used_by > 0 {
                    let text = w.count("conditions.trigger", z.used_by, &[]);
                    let at = Pos2::new(
                        ui.max_rect().right() - 21.0 - 18.0 - 6.0,
                        head.rect.center().y,
                    );
                    ui.painter().text(
                        at,
                        egui::Align2::RIGHT_CENTER,
                        text,
                        crate::theme::font(crate::look::TextSize::Body),
                        DARK.ok,
                    );
                }
                let head = if ed.on {
                    head.hint(w.get("device.zone_more", &[]))
                } else {
                    head
                };
                // Its "···" on hover opens the same menu as a right click on its title.
                let dots = block.at.filter(|_| ed.on).map(|at| {
                    theme::card_dots(
                        ui,
                        egui::Id::unique(("zone-dots", at, z.action)),
                        head.rect,
                        ed.zone_rects.get(&(at, z.action)).copied(),
                    )
                });
                let when = (&z.when, title);
                ed.menu(
                    w,
                    &head,
                    dots.as_ref(),
                    block.at,
                    z.action,
                    z.enabled,
                    None,
                    None,
                    when,
                );
                if let Some(at) = block.at {
                    let key = (at, z.action);
                    if ed.on && head.double_clicked() {
                        *ed.panel = Some(key);
                    }
                    // A number zone: one line, no bar (a number has no travel to draw): its dot lit while on, its range in
                    // words, orange with its tag for a wrong unit (Z13), gray "not checked" with no add-on here.
                    if let Some(number) = &z.number {
                        let top = ui.cursor().top();
                        number_line(ui, w, z, number, ed.live.zones_on.as_ref());
                        let line = egui::Rect::from_min_max(
                            Pos2::new(ui.max_rect().left(), top),
                            Pos2::new(ui.max_rect().right(), ui.min_rect().bottom()),
                        );
                        ed.zone_parts.insert(key, (head.rect, line));
                    } else {
                        // Its range bar, inline (point 8): applied on release; still while its panel is open.
                        let range = (z.low, z.high);
                        let live = ed.on && *ed.panel != Some(key);
                        let now = zone_live(ed.bars, ed.live, ed.view, key, z);
                        let top = ui.cursor().top();
                        if let Some((low, high)) = zone_bar::bar(
                            ui,
                            ed.bars,
                            key,
                            range,
                            z.one_sided,
                            false,
                            &[],
                            live,
                            now,
                        )
                        .map(|r| from_shown_range(r, z.reading))
                        {
                            ed.send(
                                Some(at),
                                StackEdit::ZoneRange {
                                    action: z.action,
                                    low,
                                    high,
                                },
                            );
                        }
                        let bar = egui::Rect::from_min_max(
                            Pos2::new(ui.max_rect().left(), top),
                            Pos2::new(ui.max_rect().right(), ui.min_rect().bottom()),
                        );
                        ed.zone_parts.insert(key, (head.rect, bar));
                    }
                }
                // Edited here when it lives in the mode looked through, or nowhere yet: a zone with no stack of its
                // own (only read by conditions) still gets its "+ Add to zone".
                let own = z.from.as_ref().is_none_or(|m| m.id == ed.looked);
                let was = ed.on;
                ed.on = was && own;
                for b in &z.blocks {
                    block_body(ui, w, b, tones, ed, false);
                }
                let first = z.blocks.first().and_then(|b| b.at).or(Some(StackAt {
                    mode: ed.looked,
                    input: sidestick_core::profile::zone_input(z.zone),
                    block: 0,
                }));
                if let (true, Some(at)) = (ed.on, first) {
                    let next = next_of(z.blocks.first());
                    add_menu(
                        ui,
                        w,
                        at,
                        "device.add_to_zone",
                        next,
                        led_offer(ed.view, at, z.blocks.first()),
                        // Not an axis: no zone to add.
                        (Vec::new(), LedOffer::NoLeds, true),
                        crate::screen_form::from_game(ed.view, at.input),
                        ed.view,
                        // A real button's only.
                        false,
                        screen_offer(ed.view, at, z.blocks.first()),
                        ed.styles,
                        ed.out,
                        ed.open_new,
                    );
                }
                ed.on = was;
            })
            .response;
        let r = response.rect;
        if let Some(at) = block.at {
            ed.zone_rects.insert((at, z.action), r);
        }
        if cards {
            ui.add_space(CARD_GAP);
        } else {
            ui.painter().rect_filled(
                egui::Rect::from_min_max(r.left_top(), Pos2::new(r.left() + 2.0, r.bottom())),
                0.0,
                DARK.line,
            );
        }
    }
    // The LED action (point 16): its own card at the bottom, above the mode switch.
    for a in &block.leds {
        led_card(ui, w, block, a, tones, ed, cards);
    }
    if let Some(s) = &block.switch {
        ui.add_space(6.0);
        dashed_rule(ui);
        ui.add_space(2.0);
        let r = line(
            ui,
            RichText::new(describe::switch(w, s)).color(tones.output),
            ed,
        );
        if let Some(at) = block.at {
            ed.line_rects.insert((at, s.action), r.rect);
        }
        let action = describe::switch(w, s);
        let title = w.get(
            "conditions.level_action",
            &[("action", &action), ("input", ed.place)],
        );
        let when = (&s.full.when, title.clone());
        ed.menu(
            w,
            &r,
            None,
            block.at,
            s.action,
            s.enabled,
            Some(&s.full),
            None,
            when,
        );
        ed.funnel(
            ui,
            w,
            r.rect,
            &s.full.when,
            block.at,
            Some(s.action),
            || title,
        );
    }
}

/// The LED action's card (point 16; sketch `docs/gui/led-action-editor.html`, view 3): "LEDs", the preset's name when
/// it's one, "· toggle"; under it a swatch per list, the color its LEDs end on. Its menu, its icons on hover and a
/// double click open its editor, as the other cards.
fn led_card(
    ui: &mut egui::Ui,
    w: &Words,
    block: &StackBlock,
    a: &crate::model::ActionLine,
    tones: &Tones,
    ed: &mut Editing,
    cards: bool,
) {
    let sidestick_core::profile::ActionKind::Led {
        setup,
        lines,
        off,
        preset,
        ..
    } = &a.full.kind
    else {
        return;
    };
    let frame = if cards { card(None) } else { Frame::new() };
    let key = block.at.map(|at| (at, a.index));
    let shown = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        // The card's background (last frame's place), under everything laid on it after: a double click there opens
        // its editor; its icons and lines still take their own clicks.
        let card_double = ed.on
            && key.is_some_and(|k| {
                ed.card_rects.get(&k).is_some_and(|&c| {
                    ui.interact(c, egui::Id::unique(("led-bg", k.0, k.1)), Sense::click())
                        .double_clicked()
                })
            });
        let mut title = match preset {
            Some(l) => w.get("device.led_card_preset", &[("name", &l.name)]),
            None => w.get("device.led_card", &[]),
        };
        if setup.toggle {
            title = w.get("device.led_card_toggle", &[("title", &title)]);
        }
        let text = RichText::new(title).color(tones.output);
        let text = if a.enabled {
            text
        } else {
            text.strikethrough()
        };
        let r = line(ui, text, ed);
        let r = if ed.on {
            r.hint(w.get("device.line_hint", &[]))
        } else {
            r
        };
        // Its swatches: "Press", and "Press again" for a toggle.
        let row = ui.horizontal(|ui| {
            ui.add_space(12.0);
            let lists: &[(&str, &[sidestick_core::profile::LedLine])] = if setup.toggle {
                &[("device.led_press", lines), ("device.led_press_again", off)]
            } else {
                &[("device.led_press", lines)]
            };
            for (word, list) in lists {
                ui.label(RichText::new(w.get(word, &[])).color(tones.how));
                led_swatch(ui, crate::led_steps::swatch(list));
                ui.add_space(6.0);
            }
        });
        if let Some(key) = key {
            ed.line_rects.insert(key, r.rect.union(row.response.rect));
        }
        let place = w.get("device.led_card", &[]);
        let title = w.get(
            "conditions.level_action",
            &[("action", &place), ("input", ed.place)],
        );
        // Its icons on hover (Edit, Delete), as the other cards'.
        let mut edit = false;
        if ed.on
            && let Some(key) = key
        {
            let last = ed.card_rects.get(&key).copied();
            let over = ui.rect_contains_pointer(r.rect)
                || last.is_some_and(|c| ui.rect_contains_pointer(c));
            let right = ui.max_rect().right() - 21.0;
            let slot = |n: f32| {
                egui::Rect::from_min_size(
                    Pos2::new(right - 20.0 * n, r.rect.top()),
                    Vec2::new(20.0, r.rect.height().max(14.0)),
                )
            };
            let bin = theme::icon_at(
                ui,
                egui::Id::unique(("led-bin", key.0, key.1)),
                slot(1.0),
                theme::Icon::Bin,
                over,
            )
            .hint(w.get("device.delete", &[]));
            if bin.clicked() {
                ed.send(block.at, StackEdit::Remove(a.index));
            }
            edit = theme::icon_at(
                ui,
                egui::Id::unique(("led-pencil", key.0, key.1)),
                slot(2.0),
                theme::Icon::Pencil,
                over,
            )
            .hint(w.get("device.card_edit_hint", &[]))
            .clicked()
                || card_double
                || r.double_clicked();
        }
        let when = (&a.full.when, title.clone());
        ed.menu(
            w,
            &r,
            None,
            block.at,
            a.index,
            a.enabled,
            Some(&a.full),
            None,
            when,
        );
        ed.funnel(ui, w, r.rect, &a.full.when, block.at, Some(a.index), || {
            title
        });
        if let (true, Some((at, index))) = (edit, key) {
            *ed.editor = Some(Editor::new(at, index, a.full.clone()));
        }
        // Its warning line: a copy left by a deleted preset, a preset missing (orange: its LEDs stay dark).
        if let Some(warning) = &a.warning {
            use sidestick_core::level::Level;
            let text = match warning {
                // A game command's, a cycle's or an axis set's, never an LED's.
                crate::model::LineWarning::NoRows
                | crate::model::LineWarning::SetsNoAxis
                | crate::model::LineWarning::RowSetsNoAxis
                | crate::model::LineWarning::Value(_)
                | crate::model::LineWarning::ValueInSteps
                | crate::model::LineWarning::ValueInRows => String::new(),
                crate::model::LineWarning::CopiedFromDeletedPreset(name) => {
                    w.get("device.copied_from_deleted_preset", &[("name", name)])
                }
                crate::model::LineWarning::LedPresetMissing(name)
                | crate::model::LineWarning::PresetMissing(name) => {
                    w.get("device.led_preset_missing", &[("name", name)])
                }
                crate::model::LineWarning::MacroPresetMissing(name) => {
                    w.get("device.macro_preset_missing", &[("name", name)])
                }
                crate::model::LineWarning::SaturationPresetMissing(name) => {
                    w.get("saturation.preset_missing", &[("name", name)])
                }
                crate::model::LineWarning::LedNotInProfile(device) => {
                    led_not_in_profile(w, device.as_deref())
                }
            };
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                ui.add(crate::theme::Signed::new(Level::Orange, text));
            });
        }
    });
    if let Some(key) = key {
        ed.card_rects.insert(key, shown.response.rect);
    }
    ui.add_space(if cards { CARD_GAP } else { 2.0 });
}

/// A list's swatch: its last look's color, a blink drawn half dark; an empty square when it shows nothing.
pub(crate) fn led_swatch(ui: &mut egui::Ui, show: Option<&sidestick_core::led::LedState>) {
    use sidestick_core::led::LedState;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(11.0), Sense::hover());
    let painter = ui.painter();
    let round = egui::CornerRadius::same(3);
    if let Some(s) = show {
        let c = crate::led_steps::first_color(s);
        let fill = if c == Color::OFF {
            Color32::from_rgb(8, 8, 8)
        } else {
            color(c)
        };
        painter.rect_filled(rect, round, fill);
        if matches!(s, LedState::Blink { .. }) {
            let half = egui::Rect::from_min_max(rect.center_top(), rect.right_bottom());
            painter.rect_filled(half, round, Color32::from_black_alpha(170));
        }
    }
    painter.rect_stroke(
        rect,
        round,
        Stroke::new(OUTLINE * 0.5, DARK.muted),
        egui::StrokeKind::Inside,
    );
}

/// An editor to open as soon as the view shows the action just added there.
#[derive(Debug, Clone)]
struct OpenNew {
    /// The stack it went to; for a new zone, the axis's.
    at: StackAt,
    /// Its place there; a saturation's or a trim's: a curve's of its output.
    index: usize,
    /// What the view showed at that place when it was added: until the edit is in, that one is still there.
    was: Option<sidestick_core::profile::Action>,
    modifier: Option<ModifierKind>,
    since: Instant,
    /// Its kind's name in `settings.toml` (the editor's "Set as default").
    fresh: Option<&'static str>,
    /// A new zone's first action: the zones' names before it was added. The zone is the one on the axis `at` named
    /// none of them, found by name: its place can't be told beforehand, since the profile numbers zones in the
    /// order its file lists them (a new zone can come back eighth of eleven).
    zone_after: Option<Vec<String>>,
    /// A new zone on a game number: its panel opens, not its first action's editor.
    number: bool,
}

impl OpenNew {
    /// An action just added there, the view not showing it yet.
    fn on(view: &DeviceView, at: StackAt, index: usize) -> Self {
        Self {
            at,
            index,
            was: shown_action(view, at, index),
            modifier: None,
            since: Instant::now(),
            fresh: None,
            zone_after: None,
            number: false,
        }
    }

    /// A new zone on that axis: its first action, in the zone's own stack.
    fn in_zone(at: StackAt, before: Vec<String>) -> Self {
        Self {
            at,
            index: 0,
            was: None,
            modifier: None,
            since: Instant::now(),
            fresh: None,
            zone_after: Some(before),
            number: false,
        }
    }

    /// A new number zone's panel, once the view shows the zone: the zone named none of the names before it.
    fn zone(&self, view: &DeviceView) -> Option<ZoneKey> {
        let before = self.zone_after.as_ref()?;
        let blocks = view.stack.iter().flat_map(|s| &s.blocks);
        blocks
            .filter(|b| b.at == Some(self.at))
            .flat_map(|b| &b.zones)
            .find(|z| !before.contains(&z.name))
            .map(|z| (self.at, z.action))
    }

    /// Its place in that stack and the action, once the view shows it.
    fn action(
        &self,
        view: &DeviceView,
        at: StackAt,
    ) -> Option<(usize, sidestick_core::profile::Action)> {
        if let Some(kind) = self.modifier {
            let index = crate::new_action::modifier(view, at, self.index, kind)?;
            return Some((index, shown_action(view, at, index)?));
        }
        let action = crate::new_action::added(view, at, self.index, self.was.as_ref())?;
        Some((self.index, action))
    }

    /// The stack the editor opens on, once the view shows it.
    fn stack(&self, view: &DeviceView) -> Option<StackAt> {
        let Some(before) = &self.zone_after else {
            return Some(self.at);
        };
        let blocks = view.stack.iter().flat_map(|s| &s.blocks);
        blocks
            .filter(|b| b.at == Some(self.at))
            .flat_map(|b| &b.zones)
            .find(|z| !before.contains(&z.name))?
            .blocks
            .iter()
            .find_map(|b| b.at.filter(|at| at.mode == self.at.mode))
    }
}

/// What an entry of "+ Add" does.
enum Adds<'a> {
    Action(NewAction),
    /// The Split creator.
    Split,
    /// "Zone ›": the new zone's first action.
    Zone(AddList<'a>),
    /// Grayed.
    Nothing,
}

/// What a click in "+ Add" picked.
enum Added {
    Action(NewAction),
    Split,
    /// A game's axis (output to the game, its axes): its add-on › the axis.
    Axis(sidestick_core::game::command::GameAxis),
    /// A game command: its add-on › the command.
    Game(
        sidestick_core::game::command::GameCommand,
        sidestick_core::game::value::Act,
    ),
    /// A new zone sending one ("Zone" › the add-on › a command).
    ZoneGame(
        sidestick_core::game::command::GameCommand,
        sidestick_core::game::value::Act,
    ),
}

/// A menu of "+ Add": its entries, a dashed line, then the add-ons.
#[derive(Default)]
struct AddList<'a> {
    entries: Vec<Entry<Adds<'a>>>,
    addons: Vec<&'a crate::model::AddonCommands>,
    /// The add-ons offer their axes, not their commands.
    axes: bool,
}

impl AddList<'_> {
    fn sort(&mut self) {
        crate::add_list::sort(&mut self.entries);
        (self.addons).sort_by_cached_key(|a| crate::add_list::place(&a.name));
        for e in &mut self.entries {
            if let Adds::Zone(first) = &mut e.adds {
                first.sort();
            }
        }
    }

    fn show(
        &self,
        ui: &mut egui::Ui,
        w: &Words,
        driven: &[sidestick_core::game::command::GameAxis],
    ) -> Option<Added> {
        use crate::catalogue_ui::{For, axis_menu, command_menu};
        let mut added = None;
        for e in &self.entries {
            if let Some(why) = &e.off {
                ui.add_enabled(false, egui::Button::new(e.word.as_str()))
                    .disabled_hint(why);
                continue;
            }
            if let Adds::Zone(first) = &e.adds {
                ui.menu_button(e.word.as_str(), |ui| {
                    added = match first.show(ui, w, driven) {
                        Some(Added::Game(c, act)) => Some(Added::ZoneGame(c, act)),
                        other => other,
                    }
                    .or(added.take());
                });
                continue;
            }
            let mut r = ui.button(e.word.as_str());
            if let Some(hint) = &e.hint {
                r = r.hint(hint);
            }
            if r.clicked() {
                added = match &e.adds {
                    Adds::Action(new) => Some(Added::Action(*new)),
                    Adds::Split => Some(Added::Split),
                    Adds::Zone(_) | Adds::Nothing => None,
                };
            }
        }
        if !self.entries.is_empty() && !self.addons.is_empty() {
            ui.add_space(3.0);
            dashed_rule(ui);
            ui.add_space(3.0);
        }
        for addon in &self.addons {
            ui.menu_button(&addon.name, |ui| {
                if self.axes {
                    if let Some(a) = axis_menu(ui, w, addon, driven) {
                        added = Some(Added::Axis(a));
                    }
                } else if let Some(c) = command_menu(ui, w, addon, None, For::Button) {
                    let act = addon.first_act(&c);
                    added = Some(Added::Game(c, act));
                }
            });
        }
        added
    }
}

/// A faint dashed line across: above a stack's mode switch, above the add-ons in "+ Add".
fn dashed_rule(ui: &mut egui::Ui) {
    // A menu being measured takes the width of its words, not the line's.
    let width = match ui.is_sizing_pass() {
        true => 0.0,
        false => ui.available_width(),
    };
    let (dash, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
    ui.painter().extend(Shape::dashed_line(
        &[dash.left_center(), dash.right_center()],
        Stroke::new(OUTLINE * 0.5, DARK.muted),
        4.0,
        3.0,
    ));
}

/// "+ Add" and its menu, offering only what fits the input (DESIGN.md "The stack editor", point 1): an axis
/// gets an axis output, a zone (a submenu of a button's actions) and an LED; a button (or a zone) gets a vJoy
/// button, a key, the mouse, a macro, an LED and a mode switch. A key, the mouse and a switch open their editor
/// at once. Those whose editor isn't built yet show grayed.
/// `zone`: on an axis, the zones' names before the add (the new one found by name) and the LED its first action would light (DESIGN.md
/// "The stack editor", point 1).
#[allow(clippy::too_many_arguments)]
fn add_menu(
    ui: &mut egui::Ui,
    w: &Words,
    at: StackAt,
    label: &str,
    next: Next,
    led: LedOffer,
    zone: (Vec<String>, LedOffer, bool),
    game: bool,
    view: &DeviceView,
    brightness: bool,
    screen: ScreenOffer,
    styles: &std::collections::BTreeMap<String, NewStyle>,
    out: &mut Vec<Command>,
    open_new: &mut Option<OpenNew>,
) -> Option<AddPick> {
    let (addons, game_driven) = (&view.addon_commands, &view.game_driven);
    let axis = matches!(at.input.control, Control::Axis(_));
    // A hat only shows on a screen: its own output is the pre-map's.
    let hat = matches!(at.input.control, Control::Hat(_));
    if hat && screen == ScreenOffer::None {
        return None;
    }
    // A real button, never a zone's (resting in a zone reads as a hold): a cycle's and the brightness's.
    let button = matches!(at.input.control, Control::Button(_))
        && sidestick_core::profile::zone_of(at.input).is_none();
    let word = |key: &str| w.get(key, &[]);
    let entry = |key: &str, new: NewAction| Entry::new(word(key), Adds::Action(new));
    // The LED action (point 16): one per stack, a device with its LEDs set up to start on.
    let led_entry = |led: LedOffer, new: fn(sidestick_core::profile::LedTarget) -> NewAction| {
        let (adds, why) = match led {
            LedOffer::Offer(target) => (Adds::Action(new(target)), None),
            LedOffer::HasOne => (Adds::Nothing, Some(word("device.add_led_one"))),
            LedOffer::NoLeds => (Adds::Nothing, Some(word("device.add_led_none"))),
        };
        Entry::new(word("device.add_led"), adds).off(why)
    };
    // A new zone's stack has no LED action yet: only "no device has its LEDs set up".
    let zone_led = || {
        let led = match zone.1 {
            LedOffer::HasOne => LedOffer::NoLeds,
            led => led,
        };
        led_entry(led, |t| NewAction::Zone(NewZoneAction::Led(t)))
    };
    // Each add-on that takes commands, under its name (as vJoy's, not in vJoy's).
    let with_commands = || {
        (addons.iter())
            .filter(|a| !a.commands.is_empty() || a.manages)
            .collect::<Vec<_>>()
    };
    let mut list = AddList::default();
    if hat {
        // The screen alone, below.
    } else if game {
        // A game's input (or its zone's stack) only shows: its LED, and on a value or a number a zone that lights one (a number's
        // typed in its add-on's unit: none on this PC, no zone, Z15).
        if at.input.control.reads_as_axis() {
            // "Zone ›" and its first action, as on an axis: here an LED, a mode switch (the user's own
            // setup, nothing sent) or no action, for a condition (the conditions editor can't make a zone on a game input).
            let first = AddList {
                entries: vec![
                    zone_led(),
                    entry(
                        "device.add_zone_empty",
                        NewAction::Zone(NewZoneAction::Empty),
                    )
                    .hint(word("device.add_zone_empty_hint")),
                    entry("device.add_switch", NewAction::Zone(NewZoneAction::Switch)),
                ],
                ..AddList::default()
            };
            let why = (!zone.2).then(|| word("number_zone.no_unit"));
            list.entries
                .push(Entry::new(word("device.add_zone"), Adds::Zone(first)).off(why));
        } else {
            // A state's value or a zone's stack (a button): a mode switch.
            list.entries
                .push(entry("device.add_switch", NewAction::Switch));
        }
        list.entries.push(led_entry(led, NewAction::Led));
    } else if axis {
        // A button's actions, the zone made with the one picked as its first, the add-ons' commands too.
        let mut first = AddList {
            addons: with_commands(),
            ..AddList::default()
        };
        for (key, new) in [
            ("device.add_vjoy_button", NewZoneAction::VJoyButton),
            ("device.add_key", NewZoneAction::Key),
            ("device.add_mouse", NewZoneAction::Mouse),
            ("device.add_switch", NewZoneAction::Switch),
            ("device.add_macro", NewZoneAction::Macro),
        ] {
            first.entries.push(entry(key, NewAction::Zone(new)));
        }
        first.entries.push(zone_led());
        list.entries = vec![
            entry("device.add_axis", NewAction::AxisOutput),
            Entry::new(word("split.add"), Adds::Split),
            Entry::new(word("device.add_zone"), Adds::Zone(first)),
        ];
        // Each add-on with axes (output to the game, its axes).
        list.axes = true;
        list.addons = (addons.iter())
            .filter(|a| !a.axes.is_empty() || a.manages)
            .collect();
    } else {
        for (key, new) in [
            ("device.add_vjoy_button", NewAction::VJoyButton),
            ("device.add_key", NewAction::Key),
            ("device.add_mouse", NewAction::Mouse),
            ("device.add_switch", NewAction::Switch),
            ("device.add_macro", NewAction::Macro),
        ] {
            list.entries.push(entry(key, new));
        }
        list.entries.push(led_entry(led, NewAction::Led));
        if button {
            list.entries
                .push(entry("device.add_cycle", NewAction::Cycle));
        }
        // The cockpit's brightness (DESIGN.md "Brightness"), with a device that can follow.
        if button && brightness {
            list.entries
                .push(entry("device.add_brightness", NewAction::Brightness));
        }
        // With an axis moved by steps in the profile (DESIGN.md "Set an axis").
        if button && !view.stepped.is_empty() {
            list.entries
                .push(entry("set_axis.add", NewAction::SetAxis).hint(word("set_axis.add_hint")));
        }
        list.addons = with_commands();
    }
    // What a device's screen shows (DESIGN.md "The Screen action"): on any input, with a screen in the profile.
    match screen {
        ScreenOffer::Offer(on) => list
            .entries
            .push(entry("screen.add", NewAction::Screen(on)).hint(word("screen.add_hint"))),
        ScreenOffer::HasOne => list
            .entries
            .push(Entry::new(word("screen.add"), Adds::Nothing).off(Some(word("screen.add_one")))),
        ScreenOffer::None => {}
    }
    list.sort();
    let mut added = None;
    let label = RichText::new(w.get(label, &[])).color(DARK.muted);
    ui.menu_button(label, |ui| added = list.show(ui, w, game_driven));
    let (mut picked, mut picked_game, mut picked_axis, mut picked_zone_game, mut dialog) =
        (None, None, None, None, None);
    match added {
        Some(Added::Action(new)) => picked = Some(new),
        Some(Added::Split) => dialog = Some(AddPick::Split),
        Some(Added::Axis(a)) => picked_axis = Some(a),
        Some(Added::Game(c, act)) => picked_game = Some((c, act)),
        Some(Added::ZoneGame(c, act)) => picked_zone_game = Some((c, act)),
        None => {}
    }
    if let Some((command, act)) = picked_zone_game {
        // The zone's first action's editor at once, in its own stack, as for a command on a button ("Sends").
        out.push(Command::StackEdit {
            at,
            edit: StackEdit::AddZoneGame(command, act),
        });
        *open_new = Some(OpenNew::in_zone(at, zone.0));
        return dialog;
    }
    if let Some(axis) = picked_axis {
        // No editor at once, as "Single axis": its curve a double click away.
        out.push(Command::StackEdit {
            at,
            edit: StackEdit::AddGameAxis(axis),
        });
        return dialog;
    }
    if let Some((command, act)) = picked_game {
        // Its editor at once, with no "Set as default": a style can't carry "Sends" (on press, on release, both), and a
        // default would add it with no editor, silently on the press.
        out.push(Command::StackEdit {
            at,
            edit: StackEdit::AddGame(command, act),
        });
        *open_new = Some(OpenNew::on(view, at, next.action));
        return dialog;
    }
    if let Some(new) = picked {
        // A button's action opens its editor, unless the user set a default for that kind.
        let key = new.style_key();
        if let Some(style) = key.and_then(|k| styles.get(k)) {
            out.push(Command::StackEdit {
                at,
                edit: StackEdit::AddStyled(new, *style),
            });
            return dialog;
        }
        out.push(Command::StackEdit {
            at,
            edit: StackEdit::Add(new),
        });
        // The LED action's and the macro's editors open at once too (no default style of their own: a macro is more
        // than one key).
        match new {
            // A new zone: its first action's editor, in the zone's own stack (its only action), as "+ Add to zone"
            // would open it; a vJoy button first opens none, as before.
            // On a game number, the zone's panel instead, "Above" focused and empty (the sketch's "A new zone").
            NewAction::Zone(first) if first != NewZoneAction::VJoyButton => {
                *open_new = Some(OpenNew {
                    fresh: key,
                    number: matches!(at.input.control, Control::Number(_)),
                    ..OpenNew::in_zone(at, zone.0)
                });
            }
            NewAction::Zone(_) => {}
            _ if key.is_some()
                || matches!(
                    new,
                    NewAction::Led(_)
                        | NewAction::Macro
                        | NewAction::Cycle
                        | NewAction::Brightness
                        | NewAction::SetAxis
                        | NewAction::Screen(_)
                ) =>
            {
                let index = if new == NewAction::Switch {
                    next.switch
                } else {
                    next.action
                };
                *open_new = Some(OpenNew {
                    fresh: key,
                    ..OpenNew::on(view, at, index)
                });
            }
            _ => {}
        }
    }
    dialog
}

/// A "+ Add" item that opens a dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AddPick {
    Split,
}

/// What "+ Add" offers of the devices' screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScreenOffer {
    /// Offered, on the key's own screen (None: the user picks it).
    Offer(Option<sidestick_core::screen::DeviceScreen>),
    /// The stack has one: its group's "+" adds the others.
    HasOne,
    /// No device of the profile has a screen.
    None,
}

fn screen_offer(view: &DeviceView, at: StackAt, block: Option<&StackBlock>) -> ScreenOffer {
    let has = |b: &StackBlock| (b.groups.iter()).any(|g| g.target == crate::model::Target::Screen);
    if view.screens.devices.is_empty() {
        ScreenOffer::None
    } else if block.is_some_and(has) {
        ScreenOffer::HasOne
    } else {
        // Its own key, unless another input's Screen has it in this mode: the user picks another.
        let own = crate::screen_form::screen_at(&view.screens, at.input);
        ScreenOffer::Offer(own.filter(|on| {
            !(view.screens.lines.iter()).any(|l| l.screen.on == Some(*on) && l.at.mode == at.mode)
        }))
    }
}

/// What "+ Add" offers for an LED action (point 16).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LedOffer {
    /// Offered, its first line on this LED.
    Offer(sidestick_core::profile::LedTarget),
    /// The stack has one already (one per stack).
    HasOne,
    /// No device in the profile has its LEDs set up.
    NoLeds,
}

/// What the LED action editor reads for the stack `at`: the canvases, the LED presets, the input in words ("Button 5",
/// "zone Forward") and its device (a zone's: its axis's).
pub(crate) fn led_view<'a>(
    w: &Words,
    view: &'a DeviceView,
    at: StackAt,
) -> crate::led_action_editor::LedView<'a> {
    let (input, device) = match sidestick_core::profile::zone_of(at.input) {
        Some(z) => {
            let zone = view.zones.get(z);
            (
                w.get(
                    "device.zone",
                    &[("name", zone.map_or("", |z| z.name.as_str()))],
                ),
                zone.and_then(|z| z.axis)
                    .map_or(at.input.device, |a| a.device),
            )
        }
        None => (
            describe::input_at(w, &view.games, at.input),
            at.input.device,
        ),
    };
    crate::led_action_editor::LedView {
        canvases: &view.leds,
        presets: &view.led_presets,
        input,
        device,
        signal: false,
        this_key: crate::led_steps::own_light(&view.leds, at.input),
        values: crate::screen_form::values(&view.screens),
        picture: None,
        title: None,
        note: None,
    }
}

/// The LED action "+ Add" offers on the stack `at` (`block`: the stack as shown, if it has one).
fn led_offer(view: &DeviceView, at: StackAt, block: Option<&StackBlock>) -> LedOffer {
    if block.is_some_and(|b| !b.leds.is_empty()) {
        return LedOffer::HasOne;
    }
    if crate::led_steps::own_light(&view.leds, at.input).is_some() {
        return LedOffer::Offer(sidestick_core::profile::LedTarget::THIS_KEY);
    }
    // A zone's stack starts on its axis's device.
    let device = match sidestick_core::profile::zone_of(at.input) {
        Some(z) => view
            .zones
            .get(z)
            .and_then(|z| z.axis)
            .map_or(at.input.device, |a| a.device),
        None => at.input.device,
    };
    crate::led_steps::first_target(&view.leds, device, false)
        .map_or(LedOffer::NoLeds, LedOffer::Offer)
}

/// What "+ Add" › "Zone" needs on the axis `at`: the zones' names now (the new one is the one named none of
/// them), the LED offer of its fresh stack, on the axis's device (a merge's: its first axis's, as a zone's), and
/// whether a zone can be typed there: a game number needs its add-on's unit (Z15).
fn new_zone(view: &DeviceView, at: StackAt) -> (Vec<String>, LedOffer, bool) {
    let mut axis = at;
    axis.input = view.shown_on(at.input);
    let typed = !matches!(at.input.control, Control::Number(_))
        || crate::game_lines::find(&view.games, at.input).is_some_and(|g| g.unit.is_some());
    (
        view.zones.iter().map(|z| z.name.clone()).collect(),
        led_offer(view, axis, None),
        typed,
    )
}

/// The menu of an axis's output line: the vJoy device, then its axes. Returns the output picked.
pub(crate) fn axis_output_menu(
    w: &Words,
    line: &egui::Response,
    now: sidestick_core::output::VJoyAxis,
    driven: &[sidestick_core::output::VJoyAxis],
) -> Option<sidestick_core::output::VJoyAxis> {
    use sidestick_core::output::VJoyId;
    let mut picked = None;
    // Its own popup id: the output line's right-click menu uses the default one (they cancelled each other).
    egui::Popup::menu(line)
        .id(line.id.with("output-picker"))
        .show(|ui| {
            let mut to = now;
            ui.horizontal(|ui| {
                ui.label(RichText::new(w.get("device.editor.vjoy_device", &[])).color(DARK.faint));
                ui.add(egui::DragValue::new(&mut to.device.0).range(VJoyId::MIN..=VJoyId::MAX));
            });
            ui.horizontal_wrapped(|ui| {
                for a in sidestick_core::input::Axis::ALL {
                    // Already driven somewhere in the profile: gray, still free to pick.
                    let used = driven.contains(&sidestick_core::output::VJoyAxis {
                        device: to.device,
                        axis: a,
                    });
                    let name = RichText::new(describe::axis(w, a));
                    let name = if used && a != to.axis {
                        name.color(DARK.faint.gamma_multiply(0.7))
                    } else {
                        name
                    };
                    ui.selectable_value(&mut to.axis, a, name);
                }
            });
            if to != now {
                picked = Some(to);
            }
        });
    picked
}

/// A number zone's line in the stack (the sketch's): a dot lit while it's on (the engine's word: no number while Off), its
/// range in words in the zones' color, orange with the triangle for a wrong unit (Z13, C13's look), a gray "not checked"
/// with no add-on here.
fn number_line(
    ui: &mut egui::Ui,
    w: &Words,
    z: &ZoneBlock,
    number: &NumberZone,
    zones_on: Option<&std::collections::BTreeSet<usize>>,
) {
    let on =
        number.check != UnitCheck::NotChecked && zones_on.is_some_and(|on| on.contains(&z.zone));
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        let words = crate::number_zone::range_words(w, number);
        match &number.check {
            UnitCheck::Wrong { .. } => {
                let tag = w.get("number_zone.wrong_tag", &[]);
                ui.add(theme::Signed::new(Level::Orange, tag));
                ui.label(RichText::new(words).color(theme::level(Level::Orange)));
            }
            check => {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                let zone = crate::theme::ZONE;
                let color = if on { zone } else { DARK.line };
                if on {
                    ui.painter()
                        .circle_filled(r.center(), 6.0, zone.gamma_multiply(0.25));
                }
                ui.painter().circle_filled(r.center(), 4.0, color);
                ui.label(RichText::new(words).color(zone));
                if *check == UnitCheck::NotChecked {
                    ui.add(theme::Signed::new(
                        Level::Gray,
                        w.get("device.game_not_checked_tag", &[]),
                    ));
                }
            }
        }
    });
}

/// A zone bar's live view (DESIGN.md "GUI", point 8): where its axis is now, as shown, and
/// whether its button is on: the engine's word while On; while Off, the engine's own test on the axis (its gates
/// aside: nothing runs). None: its axis isn't read now (offline, the view not in front).
fn zone_live(
    bars: &mut zone_bar::Bars,
    live: &LiveInputs,
    view: &DeviceView,
    key: ZoneKey,
    zone: &ZoneBlock,
) -> Option<zone_bar::Live> {
    use sidestick_core::travel::{Travel, raw_range};
    let v = condition_form::axis_value(key.0.input, live, view)?;
    let on = match &live.zones_on {
        Some(on) => on.contains(&zone.zone),
        None => {
            let (low, high) = from_shown_range((zone.low, zone.high), zone.reading);
            let range = raw_range(low, high);
            bars.held(key, |was| {
                zone.enabled && sidestick_core::eval::in_zone(v, range, was)
            })
        }
    };
    Some(zone_bar::Live {
        at: Travel::from_raw(v).shown(zone.reading),
        on,
    })
}

/// "Edit zone" from the conditions editor: the zone, where the view was, whether its panel is open yet, since when
/// it's waited for.
#[derive(Debug, Clone, Copy)]
struct ZoneTrip {
    zone: usize,
    back: Look,
    open: bool,
    since: Instant,
}

/// The conditions editor's header for the action at `index` of the stack `at`, as the view shows it: `vJoy 1 Rz
/// curve "precision" · WarBRD · Z twist`.
fn action_title(w: &Words, view: &DeviceView, at: StackAt, index: usize) -> String {
    let device = (view.devices.iter())
        .find(|d| Some(d.id) == view.device)
        .map_or("", |d| d.label.as_str());
    let place = view
        .input
        .map_or_else(String::new, |c| format!("{device} · {}", named(w, view, c)));
    let blocks = view.stack.iter().flat_map(|s| &s.blocks);
    let all = blocks.flat_map(|b| std::iter::once(b).chain(b.zones.iter().flat_map(|z| &z.blocks)));
    let action = all.filter(|b| b.at == Some(at)).find_map(|b| {
        let line = (b.groups.iter()).find_map(|g| {
            (g.actions.iter().chain(&g.modifiers))
                .find(|a| a.index == index)
                .map(|a| format!("{} {}", describe::target(w, &g.target), describe::how(w, a)))
        });
        line.or_else(|| {
            (b.switch.as_ref())
                .filter(|s| s.action == index)
                .map(|s| describe::switch(w, s))
        })
    });
    w.get(
        "conditions.level_action",
        &[("action", &action.unwrap_or_default()), ("input", &place)],
    )
}

/// A shared condition's words, named as this view names devices and zones: the curve editor's footnote ("when Stick ·
/// Button 2 or Button 3 · same on 6 axes", `uses` given), A7's yellow "centered unless …" (None).
fn shared_words(
    w: &Words,
    view: &DeviceView,
    when: &sidestick_core::condition::Conditions,
    uses: Option<usize>,
) -> String {
    let device = |id: sidestick_core::input::DeviceId| {
        (view.devices.iter())
            .find(|d| d.id == id)
            .map(|d| d.label.clone())
    };
    let zone = |z: usize| (view.zones.get(z)).map(|z| (z.name.clone(), z.axis.map(|a| a.device)));
    let names = crate::shared_words::Names {
        device: &device,
        zone: &zone,
    };
    match uses {
        Some(n) => crate::shared_words::card(w, when, n, &names),
        None => crate::shared_words::alone(w, when, &names),
    }
}

/// The shared-condition state of the `index`-th action of the stack `at`, as the view shows it.
fn shown_shared(view: &DeviceView, at: StackAt, index: usize) -> Option<crate::model::SharedLine> {
    let blocks = view.stack.iter().flat_map(|s| &s.blocks);
    let all = blocks.flat_map(|b| std::iter::once(b).chain(b.zones.iter().flat_map(|z| &z.blocks)));
    all.filter(|b| b.at == Some(at))
        .flat_map(|b| b.groups.iter().flat_map(|g| &g.actions))
        .find(|a| a.index == index)
        .and_then(|a| a.shared)
}

/// What the macro editor reads for the stack `at` (point 9): the macro presets, the input in words, the devices a
/// device-button step can press.
fn macro_view<'a>(
    w: &Words,
    view: &'a DeviceView,
    at: StackAt,
) -> crate::macro_editor::MacroView<'a> {
    let led = led_view(w, view, at);
    crate::macro_editor::MacroView {
        presets: &view.macro_presets,
        input: led.input,
        devices: &view.devices,
        device: led.device,
        off: false,
        held: Vec::new(),
        addons: &view.addon_commands,
        wait_addons: &view.wait_addons,
    }
}

/// An input of the device looked at, by its name: a game input's ("hull", "gear is deployed": 3b, PR 3) or its kind and
/// number.
fn named(w: &Words, view: &DeviceView, control: Control) -> String {
    match view.device {
        Some(device) => describe::input_at(w, &view.games, InputRef { device, control }),
        None => describe::input(w, control),
    }
}

/// An LED action's orange line for a device out of the profile: by its name, or that it isn't on this PC at all.
fn led_not_in_profile(w: &Words, device: Option<&str>) -> String {
    match device {
        Some(device) => w.get("device.led_not_in_profile", &[("device", device)]),
        None => w.get("device.led_not_on_this_pc", &[]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window leaving the device view by the tray, a toast or the LED
    /// editor's go-home closes the "+ Add…" form, its name forgotten by the add-on while On; Off, nothing to tell it.
    #[test]
    fn leaving_the_view_closes_the_form() {
        let device = DeviceId::game("fake");
        let open = || {
            let mut form = crate::typed_form::Form::new(device);
            form.name = "L:A".into();
            assert!(form.trial_due(0.0, true).is_some(), "asked");
            form
        };
        let mut dui = DeviceUi {
            typed_form: Some(open()),
            ..DeviceUi::default()
        };
        let mut out = Vec::new();
        dui.left(true, &mut out);
        assert!(dui.typed_form.is_none());
        assert!(
            matches!(out[..], [Command::TypedTry { def: None, device: d }] if d == device),
            "{out:?}"
        );
        assert!(dui.typed_was_on, "Off and On again asks afresh");
        dui.typed_form = Some(open());
        let mut out = Vec::new();
        dui.left(false, &mut out);
        assert!(dui.typed_form.is_none() && out.is_empty());
    }

    /// One click pressing two buttons: the axis editor's field takes the second, the same click again the
    /// first; without an editor the view goes there at once.
    #[test]
    fn ctrl_press_waits_for_a_clicks_second_button_in_an_editor_only() {
        use crate::stepped_form::Field;
        use sidestick_core::input::DeviceId;
        let id = DeviceId(uuid::Uuid::from_u128(1));
        let button = |n| InputRef {
            device: id,
            control: Control::Button(n),
        };
        let tab = crate::model::DeviceTab {
            id,
            label: "Throttle".into(),
            color: sidestick_core::profile::MODE_PALETTE[0],
            used: true,
            buttons: 60,
            hats: 0,
            stacked: vec![],
            addon: None,
            signature: None,
            short: String::new(),
        };
        let view = DeviceView {
            devices: vec![tab],
            ..Default::default()
        };
        let mut n = 0;
        let mut touch = |button, ago| {
            n += 1;
            Touch {
                n,
                device: id,
                control: Control::Button(button),
                at: Instant::now() - Duration::from_millis(ago),
            }
        };
        let mut dui = DeviceUi::default();
        let mut out = Vec::new();
        assert!(dui.take_touch(&[touch(9, 0)], true, &view, &mut out));
        assert_eq!(dui.look.input, Some(Control::Button(9)), "at once");
        dui.stepped_form = Some(SteppedForm::create(&view, button(1), "Axis"));
        let field = |d: &DeviceUi| d.stepped_form.as_ref().unwrap().button(Field::Down);
        // Just pressed: it waits, the view stays.
        dui.take_touch(&[touch(3, 0)], true, &view, &mut out);
        assert_eq!((field(&dui), dui.click_in().is_some()), (None, true));
        dui.click.forget();
        let click = [touch(3, 60), touch(4, 45)];
        dui.take_touch(&click, true, &view, &mut out);
        assert_eq!(field(&dui), Some(button(4)));
        // Seen already: nothing more. Recorded again, the same click: the other one.
        dui.take_touch(&click, true, &view, &mut out);
        assert_eq!(field(&dui), Some(button(4)));
        let form = dui.stepped_form.as_mut().unwrap();
        form.clear(Field::Down);
        form.record(Field::Down);
        dui.take_touch(&[touch(3, 60), touch(4, 45)], true, &view, &mut out);
        assert_eq!(field(&dui), Some(button(3)));
        // Without Ctrl nothing is picked.
        let form = dui.stepped_form.as_mut().unwrap();
        form.record(Field::Down);
        dui.take_touch(&[touch(7, 60)], false, &view, &mut out);
        assert_eq!(field(&dui), Some(button(3)));
        assert_eq!(dui.look.input, Some(Control::Button(9)));
    }
}
