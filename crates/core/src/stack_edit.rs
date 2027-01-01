//! Editing an input's stack from the device view (DESIGN.md "The stack editor"): add an action (with a
//! sensible target picked here, not in the GUI), remove, disable, reorder within an output's group (point 7),
//! replace (the editors), and a zone's range (point 8). Each edit is one change to the profile: the controller
//! checks, saves and keeps it for Ctrl+Z, as any other edit.
//!
//! A stack is named by its mode, its input and which of that input's stacks in that mode it is (a profile may
//! give an input several). The edits never touch an inherited stack: the device view makes it the mode's own
//! first ("Copy" / "New").

use std::fmt;

use crate::axis::{AxisRange, AxisSetup};
use serde::Deserialize;

use crate::button::{ButtonSetup, Press, Pulse, PulseOn};
use crate::calibration::{Rest, Rests};
use crate::input::{Axis, Control, InputRef};
use crate::keys::{KeyCombo, MouseButton};
use crate::modifier::Modifier;
use crate::output::{VJOY_MAX_BUTTONS, VJoyAxis, VJoyButton, VJoyId};
use crate::profile::{
    Action, ActionKind, AxisTarget, MergeHow, ModeId, NumberRange, Profile, Stack, Switch, Zone,
    ZoneName, fits_a_game_input, zone_input, zone_of,
};
use crate::saturation::{Saturation, can_move};
use crate::travel::{Travel, from_shown_range};
use crate::trim::Trim;

/// Which stack: the `block`-th stack of `input` in `mode` (usually 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StackAt {
    pub mode: ModeId,
    pub input: InputRef,
    pub block: usize,
}

/// What "+ Add" offers (DESIGN.md "The stack editor", point 1); the target is picked here ([`Profile::pick`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewAction {
    /// An axis: a vJoy axis.
    AxisOutput,
    /// A button (or a zone): a vJoy button, held.
    VJoyButton,
    /// A button (or a zone): a key, F13 to start with (no game binds it): its editor opens at once.
    Key,
    /// A button (or a zone): a mouse button, the middle one to start with.
    Mouse,
    /// A button (or a zone): a temporary switch to the first mode under the stack's (else back to the
    /// parent); its own group at the bottom.
    Switch,
    /// An axis: a new zone holding a first action of its own (its own stack, in the same mode).
    Zone(NewZoneAction),
    /// One more action on the output of the `n`-th action (the "+" on an output's heading): a second curve
    /// with conditions, a pulse next to a hold.
    Another(usize),
    /// A button (or a zone): an LED action (DESIGN.md "The LED canvas", point 16), one per stack, above the mode
    /// switch; its first line shows this LED (or group) green.
    Led(crate::profile::LedTarget),
    /// A button (or a zone): a macro of its own (DESIGN.md "The stack editor", point 9), one tap of F13 to start with
    /// (no game binds it): its editor opens at once.
    Macro,
    /// A real button (not a zone): a cycle of its own (DESIGN.md "The cycle"), two rows of the first free vJoy
    /// buttons to start with: its editor opens at once.
    Cycle,
    /// A real button (not a zone): the cockpit's brightness, up to start with (DESIGN.md "Brightness").
    Brightness,
    /// A real button (not a zone), in a profile with an axis moved by steps: that axis put at a place, none picked yet, 0 %
    /// (DESIGN.md "Set an axis").
    SetAxis,
    /// On the `n`-th action's axis output: how strong it is, moved by nothing yet (the output's "+"; DESIGN.md "Saturation").
    /// One per output (T16).
    Saturation(usize),
    /// On the `n`-th action's axis output: what another axis adds to it, moved by nothing yet (DESIGN.md "Trim"). One per output.
    Trim(usize),
    /// Any input: what a device's screen shows of it (DESIGN.md "The Screen action"), on this screen (a key's own; None: the
    /// user picks it). One per stack from here, the others by its group's "+".
    Screen(Option<crate::screen::DeviceScreen>),
}

/// What a new zone starts with: "+ Add" › "Zone" offers a button's actions, the zone made with the one picked as
/// its first (a zone that only presses a key no longer starts with a vJoy button to delete).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewZoneAction {
    VJoyButton,
    Key,
    Mouse,
    Switch,
    Led(crate::profile::LedTarget),
    Macro,
    /// No action: a zone only a condition reads (a game input's: the conditions editor has no
    /// "Ctrl + input" to make one there).
    Empty,
}

impl NewZoneAction {
    /// The same action, added to a button's (or a zone's) stack; none for [`Self::Empty`].
    pub fn action(self) -> Option<NewAction> {
        Some(match self {
            Self::VJoyButton => NewAction::VJoyButton,
            Self::Key => NewAction::Key,
            Self::Mouse => NewAction::Mouse,
            Self::Switch => NewAction::Switch,
            Self::Led(target) => NewAction::Led(target),
            Self::Macro => NewAction::Macro,
            Self::Empty => return None,
        })
    }
}

/// One edit of one stack.
#[derive(Debug, Clone, PartialEq)]
pub enum StackEdit {
    Add(NewAction),
    /// Added with the user's own default for that kind ("Set as default", `settings.toml`): no editor.
    AddStyled(NewAction, NewStyle),
    /// A game command (output to the game: "+ Add" › the add-on › a command), sent on press: no style, a command has no
    /// "How it acts". Apart from [`NewAction`], which stays `Copy`: a command carries its names.
    /// A value's comes with its number (its add-on's first choice: [`crate::game::value::ValueCommand::first`]): never one without.
    AddGame(crate::game::command::GameCommand, crate::game::value::Act),
    /// A game's axis (output to the game, its axes: "+ Add" › the add-on › an axis) on an axis: an axis action to it.
    AddGameAxis(crate::game::command::GameAxis),
    /// A new zone on an axis whose first action sends a game command ("+ Add" › "Zone" › the add-on › a command): sent as
    /// the zone is entered, as a button's press. Apart from [`NewZoneAction`], which stays `Copy`.
    AddZoneGame(crate::game::command::GameCommand, crate::game::value::Act),
    /// The `n`-th action goes (a zone: its own stacks too, when nothing else reads it).
    Remove(usize),
    /// Every action on the `n`-th action's output goes at once (the output line's Delete).
    RemoveOutput(usize),
    /// A disabled action stays in the stack but does nothing.
    Enable(usize, bool),
    /// The `from`-th action moves to `to`'s place; only among the actions driving the same output (C10).
    Move {
        from: usize,
        to: usize,
    },
    /// The `n`-th action as an editor left it. Its link to a shared condition is kept whatever the editor's copy
    /// says; a preset just put on it after another action links it (DESIGN.md "A preset's condition, shared in a
    /// profile").
    Replace(usize, Box<Action>),
    /// The `n`-th action back as its editor found it (Cancel): its link too.
    Restore(usize, Box<Action>),
    /// The `action`-th action's link to its preset's shared condition: "Same as the other 6 axes", "Use its own
    /// condition", "Use no condition" (A7).
    Shared {
        action: usize,
        edit: crate::shared::SharedEdit,
    },
    /// The `n`-th action, a zone, gets this range, in device space (Z2: the GUI converts what it shows).
    ZoneRange {
        action: usize,
        low: Travel,
        high: Travel,
    },
    /// The `n`-th action, a zone on a game number, gets this range in its unit and its own let-go margin (None: the
    /// add-on's). Both ends empty: no range yet, never on.
    NumberRange {
        action: usize,
        range: NumberRange,
    },
    /// The `n`-th action's zone on a game number is typed in this unit from now on, its numbers kept ("Use km/h", Z13: no
    /// conversion, the user checks them). The unit is the zone's: every mode's range of it takes it.
    ZoneUnit {
        action: usize,
        unit: String,
    },
    /// The `n`-th action's zone gets this name (the zone panel), in every mode it lives in (Z11 c). Nothing else
    /// changes: everything reads it by its place, and Live edit matches it by its hidden ID, so nothing resets.
    ZoneName {
        action: usize,
        name: String,
    },
    /// "Split" (T1, T7; sketch `docs/gui/merges-and-splits.html` view 4): two axis actions, one per part (device
    /// space, low to high), each on its vJoy axis. Each part rests at its end nearest the other one, set once
    /// here with `invert`: the low part is inverted (rests at its high end), the high part isn't. They replace the
    /// output that sent the whole axis ([`SplitTakes`], T15).
    Split {
        low: (Travel, Travel),
        high: (Travel, Travel),
        /// Their outputs, low part first ([`Profile::split_start`] picks them).
        to: [VJoyAxis; 2],
    },
    /// Every action of the stack driving the `n`-th action's vJoy axis drives `to` instead (the output line's
    /// menu: one menu per object, so two curves on one output move together).
    AxisOutput {
        action: usize,
        to: VJoyAxis,
    },
    /// The stack's conditions (`action` None) or one of its actions', as the conditions editor left them (task K).
    When {
        action: Option<usize>,
        when: crate::condition::Conditions,
    },
}

/// How a new action of one kind starts, when the user set it as their default ("Set as default" in its editor;
/// kept in `settings.toml`, `[gui.new_actions.<kind>]`): what it does, inverted, which presses. Its target is
/// still picked for each new action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewStyle {
    pub how: StyleHow,
    #[serde(default)]
    pub inverted: bool,
    #[serde(default)]
    pub presses: Presses,
}

/// What a new action does: a button's behavior, or how a mode switch switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StyleHow {
    Held,
    /// A button's toggle, or a switch from one press to the next.
    Toggle,
    ClickPress,
    ClickRelease,
    ClickBoth,
    /// A switch for good.
    Hard,
    /// A switch while held.
    Temporary,
    /// A switch back to the parent mode.
    Parent,
}

/// Which presses a new action reacts to (the thresholds are the usual ones).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Presses {
    #[default]
    Any,
    Short,
    Long,
}

impl StyleHow {
    /// As written in `settings.toml`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Held => "held",
            Self::Toggle => "toggle",
            Self::ClickPress => "click_press",
            Self::ClickRelease => "click_release",
            Self::ClickBoth => "click_both",
            Self::Hard => "hard",
            Self::Temporary => "temporary",
            Self::Parent => "parent",
        }
    }
}

impl Presses {
    pub fn name(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::Short => "short",
            Self::Long => "long",
        }
    }
}

impl NewAction {
    /// Its name in `settings.toml` when it can have a default style (a button's actions).
    pub fn style_key(self) -> Option<&'static str> {
        Some(match self {
            Self::VJoyButton => "vjoy_button",
            Self::Key => "key",
            Self::Mouse => "mouse",
            Self::Switch => "switch",
            // A zone's first action: its kind's default.
            Self::Zone(first) => return first.action()?.style_key(),
            _ => return None,
        })
    }
}

impl NewStyle {
    /// The style of an action, as its editor left it (None: not a button's action).
    pub fn of(action: &Action) -> Option<Self> {
        let presses = match action.press {
            Press::Any => Presses::Any,
            Press::Short(_) => Presses::Short,
            Press::Long(_) => Presses::Long,
        };
        let (how, inverted) = match &action.kind {
            ActionKind::Button { setup, .. }
            | ActionKind::Key { setup, .. }
            | ActionKind::Mouse { setup, .. }
            | ActionKind::Game { setup, .. } => {
                let how = match (setup.toggle, setup.pulse.map(|p| p.on)) {
                    (true, _) => StyleHow::Toggle,
                    (_, Some(PulseOn::Press)) => StyleHow::ClickPress,
                    (_, Some(PulseOn::Release)) => StyleHow::ClickRelease,
                    (_, Some(PulseOn::Both)) => StyleHow::ClickBoth,
                    _ => StyleHow::Held,
                };
                (how, setup.invert)
            }
            ActionKind::Switch(s) => (
                match s {
                    Switch::Hard(_) => StyleHow::Hard,
                    Switch::Temporary(_) => StyleHow::Temporary,
                    Switch::Toggle(_) => StyleHow::Toggle,
                    Switch::Parent => StyleHow::Parent,
                },
                false,
            ),
            _ => return None,
        };
        Some(Self {
            how,
            inverted,
            presses,
        })
    }

    /// Gives a new action this style; what doesn't fit its kind is left as it is (a switch's mode stays the one
    /// picked for it; a switch with no mode to go to stays "back to parent").
    pub fn apply(&self, action: &mut Action) {
        action.press = match self.presses {
            Presses::Any => Press::Any,
            Presses::Short => Press::Short(None),
            Presses::Long => Press::Long(None),
        };
        match &mut action.kind {
            ActionKind::Button { setup, .. }
            | ActionKind::Key { setup, .. }
            | ActionKind::Mouse { setup, .. }
            | ActionKind::Game { setup, .. } => {
                let pulse = |on| Some(Pulse { on, length: None });
                let (toggle, pulse) = match self.how {
                    StyleHow::Toggle => (true, None),
                    StyleHow::ClickPress => (false, pulse(PulseOn::Press)),
                    StyleHow::ClickRelease => (false, pulse(PulseOn::Release)),
                    StyleHow::ClickBoth => (false, pulse(PulseOn::Both)),
                    _ => (false, None),
                };
                // A short press is already a click: no pulse with it (the profile refuses one).
                let pulse = pulse.filter(|_| self.presses != Presses::Short);
                *setup = ButtonSetup {
                    invert: self.inverted,
                    pulse,
                    toggle,
                };
            }
            ActionKind::Switch(s) => {
                let mode = match *s {
                    Switch::Hard(m) | Switch::Temporary(m) | Switch::Toggle(m) => Some(m),
                    Switch::Parent => None,
                };
                *s = match (self.how, mode) {
                    (StyleHow::Parent, _) | (_, None) => Switch::Parent,
                    (StyleHow::Hard, Some(m)) => Switch::Hard(m),
                    (StyleHow::Toggle, Some(m)) => Switch::Toggle(m),
                    (_, Some(m)) => Switch::Temporary(m),
                };
            }
            _ => {}
        }
    }
}

/// The output a "Split" takes from its axis (EDGE_CASES T15): the first one, turned on, sending the whole
/// axis to vJoy, with every curve on it. Another vJoy axis, a game's, a part from an earlier split and an output that's off stay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitTakes {
    pub from: VJoyAxis,
    /// The curves that go with it.
    pub curves: usize,
    /// They're more than one plain straight curve: the creator says they go.
    pub shaped: bool,
    /// The low part keeps the output: inverted, the game had its full there. Else the high part does.
    pub low: bool,
}

/// What the Split creator starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitStart {
    /// The parts' outputs, low part first: the one taken and a free one, or two free ones.
    pub to: [VJoyAxis; 2],
    pub takes: Option<SplitTakes>,
}

/// The vJoy axis an action sends its whole axis to.
fn whole_vjoy(a: &Action) -> Option<VJoyAxis> {
    match &a.kind {
        ActionKind::Axis { target, .. } if a.part.is_none() => target.vjoy(),
        _ => None,
    }
}

/// Whether an axis action has a preset or settings of its own; its range and which way round aside, a split keeps those.
fn is_shaped(a: &Action) -> bool {
    let ActionKind::Axis { setup, .. } = &a.kind else {
        return false;
    };
    let plain = AxisSetup {
        range: setup.range,
        invert: setup.invert,
        ..AxisSetup::default()
    };
    a.preset.is_some() || a.was_preset.is_some() || *setup != plain
}

/// What this PC says of a new output: the vJoy devices set up here for its pick (empty: not known), and where its
/// axis rests.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThisPc {
    /// Each with the axes it has.
    pub set_up: std::collections::BTreeMap<VJoyId, Vec<Axis>>,
    /// Those the user leaves alone (`[vjoy] leave_alone`): nothing new goes there by itself.
    pub left_alone: std::collections::BTreeSet<VJoyId>,
    /// Where each device's axes rest, by its calibration.
    pub rests: std::collections::BTreeMap<crate::input::DeviceId, Rests>,
}

impl ThisPc {
    /// Where an axis rests, by its device's calibration. None: not calibrated, or not a device's own axis.
    pub fn rest(&self, input: InputRef) -> Option<Rest> {
        match input.control {
            Control::Axis(a) => self.rests.get(&input.device)?.get(&a).copied(),
            _ => None,
        }
    }

    /// Whether this axis is there, as far as this PC is known.
    fn has(&self, a: VJoyAxis) -> bool {
        (self.set_up.get(&a.device)).is_none_or(|axes| axes.contains(&a.axis))
    }
}

/// What a profile drives on vJoy, seen from one of its devices.
#[derive(Default)]
struct Driven {
    /// The vJoy devices it drives, with how many actions.
    own: std::collections::BTreeMap<VJoyId, usize>,
    /// Those the others drive.
    others: std::collections::BTreeSet<VJoyId>,
    /// Every vJoy axis driven, by any device.
    axes: Vec<VJoyAxis>,
}

impl Driven {
    /// Its own, the one it drives most first (the lowest of two alike).
    fn most_first(&self) -> Vec<VJoyId> {
        let mut own: Vec<VJoyId> = self.own.keys().copied().collect();
        own.sort_by_key(|d| std::cmp::Reverse(self.own[d]));
        own
    }
}

/// Why an edit couldn't be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StackEditError {
    NoSuchMode,
    /// No such stack (the view was older than the profile): nothing changed.
    NoSuchStack,
    NoSuchAction,
    /// The input's stack comes from a mode up the tree: make it this mode's own first (Copy / New).
    Inherited,
    /// That action doesn't fit that input (a vJoy axis on a button).
    DoesNotFit,
    /// A move across outputs means nothing (DESIGN.md "The stack editor", point 7).
    OtherOutput,
    NotAZone,
    /// A zone's range outside the axis's travel, or empty.
    BadRange,
    /// A zone name empty, or another zone's.
    BadName,
    /// The `n`-th condition can't be: it reads an axis or a merge (read through its zones), a zone that isn't there, a
    /// hat without a direction.
    BadCondition(usize),
    /// Not linked to a shared condition, or no shared condition to link to (the view was older than the profile).
    NoSharedCondition,
    /// A zone on a game number with no unit to type it in: its add-on's list isn't on this PC.
    NoUnit,
    /// Another action of the stack already has that preset on that output: the same action twice.
    SamePresetTwice,
}

impl fmt::Display for StackEditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoSuchMode => "that mode isn't in the profile any more",
            Self::NoSuchStack => "that stack isn't in the profile any more",
            Self::NoSuchAction => "that action isn't in the stack any more",
            Self::Inherited => "that stack comes from another mode: copy it here first",
            Self::DoesNotFit => "that action doesn't fit that input",
            Self::OtherOutput => "actions only move among those driving the same output",
            Self::NotAZone => "that action isn't a zone",
            Self::BadRange => "a zone's range must be inside the axis's travel and not empty",
            Self::BadName => "a zone needs a name of its own",
            Self::BadCondition(_) => {
                "a condition reads a button, a hat direction or a zone (an axis through its zones)"
            }
            Self::NoUnit => "a zone on a game number needs its add-on, for the unit",
            Self::NoSharedCondition => "that action has no shared condition to use",
            Self::SamePresetTwice => "another action of this stack already has that preset there",
        })
    }
}

impl std::error::Error for StackEditError {}

/// The output an action drives, to group and reorder: None for zones (each its own group) and mode switches
/// (their own group at the bottom, compared by kind).
#[derive(Debug, Clone, PartialEq, Eq)]
enum OutputKey {
    Axis(AxisTarget),
    VJoyButton(VJoyButton),
    Other(String),
    Switch,
}

/// A game's control by the one it is, whatever the profile calls it (`throttle` and `THROTTLE_AXIS_SET_EX1`): the view shows one
/// output for both.
fn output_key(games: &[crate::game::GameInputs], kind: &ActionKind) -> Option<OutputKey> {
    Some(match kind {
        ActionKind::Axis { target, .. } => OutputKey::Axis(target.one(games)),
        // In its output's group.
        ActionKind::Saturation(Saturation { target, .. })
        | ActionKind::Trim(Trim { target, .. }) => OutputKey::Axis(target.one(games)),
        ActionKind::Button { target, .. } => OutputKey::VJoyButton(*target),
        ActionKind::Hat { target } => OutputKey::Other(format!("hat {target:?}")),
        ActionKind::Key { keys, .. } => OutputKey::Other(format!("key {keys}")),
        ActionKind::Mouse { button, .. } => OutputKey::Other(format!("mouse {button:?}")),
        ActionKind::Game { command, .. } => {
            let one = (games.iter().find(|g| g.signature == command.game))
                .map_or_else(|| command.clone(), |g| g.one_control(command));
            OutputKey::Other(format!(
                "game {} {}{}",
                one.game,
                if one.typed { "name " } else { "" },
                one.name
            ))
        }
        ActionKind::Led { lines, .. } => OutputKey::Other(format!("led {lines:?}")),
        ActionKind::Macro { steps, preset, .. } => {
            OutputKey::Other(format!("macro {preset:?} {:?}", steps.steps()))
        }
        ActionKind::Cycle { rows } => OutputKey::Other(format!("cycle {rows:?}")),
        ActionKind::Brightness { turn } => OutputKey::Other(format!("brightness {}", turn.word())),
        ActionKind::SetAxis(s) => OutputKey::Other(format!("set {s:?}")),
        ActionKind::Switch(_) => OutputKey::Switch,
        // One group whatever they show.
        ActionKind::Screen(_) => OutputKey::Other("screen".into()),
        _ => return None,
    })
}

/// The new zone's range as shown (DESIGN.md "The stack editor", point 8): the top 10 % of a one-sided axis, the
/// top 20 % of a centered one (80-100 %, on -100 … 100); stored in device space.
const NEW_ZONE_ONE_SIDED: (f64, f64) = (90.0, 100.0);
const NEW_ZONE_CENTERED: (f64, f64) = (80.0, 100.0);

impl Profile {
    /// [`Profile::edit_stack_here`] with nothing known of this PC's vJoy devices.
    pub fn edit_stack(&mut self, at: StackAt, edit: StackEdit) -> Result<(), StackEditError> {
        self.edit_stack_here(at, edit, &ThisPc::default())
    }

    /// Makes one edit, a new output placed on the vJoy devices `here`. On an error, the profile is as it was.
    pub fn edit_stack_here(
        &mut self,
        at: StackAt,
        edit: StackEdit,
        here: &ThisPc,
    ) -> Result<(), StackEditError> {
        if !self.mode_known(at.mode) {
            return Err(StackEditError::NoSuchMode);
        }
        // Taken before a first stack is made below: a refused edit leaves no empty stack behind (it would show "does
        // nothing here" and stop inheriting in a child mode).
        let before = self.clone();
        let index = match self.stack_index(at) {
            Some(i) => i,
            // Adding to an input with no stack anywhere up the tree: its first stack, here.
            None if matches!(
                edit,
                StackEdit::Add(_)
                    | StackEdit::AddStyled(..)
                    | StackEdit::AddGame(..)
                    | StackEdit::AddGameAxis(..)
                    | StackEdit::AddZoneGame(..)
                    | StackEdit::Split { .. }
            ) && at.block == 0 =>
            {
                if self.inherited_from(at.input, at.mode).is_some() {
                    return Err(StackEditError::Inherited);
                }
                self.stacks.push(Stack {
                    input: at.input,
                    mode: at.mode,
                    actions: Vec::new(),
                    when: Default::default(),
                });
                self.stacks.len() - 1
            }
            None if matches!(edit, StackEdit::When { .. })
                && self.inherited_from(at.input, at.mode).is_some() =>
            {
                return Err(StackEditError::Inherited);
            }
            None => return Err(StackEditError::NoSuchStack),
        };
        let done = self.edit_at(index, at, edit, here);
        if done.is_err() {
            *self = before;
        } else {
            self.keep_read_devices(&before.members());
            self.sync_shared();
            self.settle_trims();
        }
        done
    }

    /// **The last entry removed, the stack dies**: an input back to its default look (no
    /// header, no "does nothing here"), inheriting again in a child mode. An empty stack made on purpose ("New")
    /// stays until an entry is added and removed.
    fn drop_if_empty(&mut self, index: usize) {
        if !self.stacks[index].actions.is_empty() {
            return;
        }
        let input = self.stacks.remove(index).input;
        if let Some(z) = zone_of(input) {
            self.drop_dead_zone(z);
        }
    }

    /// **An empty zone is a dead zone** (as stacks): with no stack left in any mode and no
    /// condition reading it, a zone goes from every stack defining it, with its name. A stack left empty by that
    /// dies too. A zone a condition reads stays: it's a trigger, in use.
    pub(crate) fn drop_dead_zone(&mut self, zone: usize) {
        let input = zone_input(zone);
        if self.stacks.iter().any(|s| s.input == input) || self.read_by_condition(input) {
            return;
        }
        let members = self.members();
        let defines = |a: &Action| matches!(&a.kind, ActionKind::Zone(z) if z.zone == zone);
        let emptied: Vec<bool> = self
            .stacks
            .iter_mut()
            .map(|s| {
                let had = s.actions.iter().any(defines);
                s.actions.retain(|a| !defines(a));
                had && s.actions.is_empty()
            })
            .collect();
        let mut i = 0;
        self.stacks.retain(|_| {
            i += 1;
            !emptied[i - 1]
        });
        self.keep_read_devices(&members);
        self.drop_zone_if_unused(zone);
    }

    /// Where the profile's stack number `index` sits, as the device view names it: its mode, its input, which of
    /// that input's stacks in that mode (the reverse of finding a stack by its place).
    pub fn stack_at(&self, index: usize) -> Option<StackAt> {
        let stack = self.stacks.get(index)?;
        let block = (self.stacks[..index].iter())
            .filter(|s| s.input == stack.input && s.mode == stack.mode)
            .count();
        Some(StackAt {
            mode: stack.mode,
            input: stack.input,
            block,
        })
    }

    /// The profile's stack the device view names `at`, by its place in `stacks`.
    pub fn stack_index(&self, at: StackAt) -> Option<usize> {
        self.stacks
            .iter()
            .enumerate()
            .filter(|(_, s)| s.input == at.input && s.mode == at.mode)
            .nth(at.block)
            .map(|(i, _)| i)
    }

    fn edit_at(
        &mut self,
        index: usize,
        at: StackAt,
        edit: StackEdit,
        here: &ThisPc,
    ) -> Result<(), StackEditError> {
        let len = self.stacks[index].actions.len();
        let check = |n: usize| {
            if n < len {
                Ok(())
            } else {
                Err(StackEditError::NoSuchAction)
            }
        };
        match edit {
            StackEdit::Add(new) => self.add(index, at, new, here).map(|_| ()),
            StackEdit::AddGameAxis(axis) => self.add_game_axis(index, at, axis, here).map(|_| ()),
            StackEdit::AddZoneGame(command, act) => {
                // Never on a game's own input (it sends nothing), checked before the zone is made.
                if self.from_game(at.input) {
                    return Err(StackEditError::DoesNotFit);
                }
                self.add(index, at, NewAction::Zone(NewZoneAction::Empty), here)?;
                // The zone's own stack, right after its axis's (`add_zone`).
                let zone_at = StackAt {
                    mode: at.mode,
                    input: self.stacks[index + 1].input,
                    block: 0,
                };
                self.add_game(index + 1, zone_at, command, act).map(|_| ())
            }
            StackEdit::AddGame(command, act) => self.add_game(index, at, command, act).map(|_| ()),
            StackEdit::AddStyled(new, style) => {
                match self.add(index, at, new, here)? {
                    Some(i) => style.apply(&mut self.stacks[index].actions[i]),
                    // A new zone: its first action, in its own stack right after the axis's.
                    None if matches!(new, NewAction::Zone(_)) => {
                        style.apply(&mut self.stacks[index + 1].actions[0]);
                    }
                    None => {}
                }
                Ok(())
            }
            StackEdit::Remove(n) => {
                check(n)?;
                let removed = self.stacks[index].actions.remove(n);
                self.drop_lone_modifiers(index);
                self.drop_if_empty(index);
                if let ActionKind::Zone(z) = removed.kind {
                    self.drop_zone_if_unused(z.zone);
                }
                Ok(())
            }
            StackEdit::RemoveOutput(n) => {
                check(n)?;
                let key = output_key(&self.games, &self.stacks[index].actions[n].kind);
                if key.is_none() {
                    return Err(StackEditError::DoesNotFit);
                }
                self.stacks[index]
                    .actions
                    .retain(|a| output_key(&self.games, &a.kind) != key);
                self.drop_if_empty(index);
                Ok(())
            }
            StackEdit::Enable(n, on) => {
                check(n)?;
                self.stacks[index].actions[n].enabled = on;
                Ok(())
            }
            StackEdit::Move { from, to } => {
                check(from)?;
                check(to)?;
                let actions = &mut self.stacks[index].actions;
                let key = output_key(&self.games, &actions[from].kind);
                if key.is_none() || key != output_key(&self.games, &actions[to].kind) {
                    return Err(StackEditError::OtherOutput);
                }
                let a = actions.remove(from);
                actions.insert(to, a);
                Ok(())
            }
            StackEdit::Replace(n, action) => {
                check(n)?;
                if !fits(at.input, &action.kind)
                    || (self.from_game(at.input) && !fits_a_game_input(&action.kind))
                {
                    return Err(StackEditError::DoesNotFit);
                }
                // A preset newly on it (or a new output for it) that another action of the stack already has there:
                // refused. One already doubled in a file stays editable.
                let actions = &self.stacks[index].actions;
                if crate::preset_store::twice_in_stack(actions, Some(n), &action)
                    && !crate::preset_store::twice_in_stack(actions, Some(n), &actions[n])
                {
                    return Err(StackEditError::SamePresetTwice);
                }
                let old = self.stacks[index].actions[n].clone();
                let mut action = action;
                if let Some(s) = action.kind.screen_mut() {
                    s.tidy();
                }
                self.replace_keeping_link(index, n, *action);
                self.follow_edit(index, n, &old);
                let by = |a: &Action| Trim::of(a).and_then(|t| t.by);
                if let Some(knob) = by(&self.stacks[index].actions[n])
                    && by(&old) != Some(knob)
                {
                    self.screens_stay_on(knob);
                }
                // A wait linked in the editor (IDEAS.md "The waits on the game"): what it reads numbered, so it's fed.
                self.number_waits();
                Ok(())
            }
            StackEdit::Restore(n, action) => {
                check(n)?;
                if !fits(at.input, &action.kind)
                    || (self.from_game(at.input) && !fits_a_game_input(&action.kind))
                {
                    return Err(StackEditError::DoesNotFit);
                }
                let old = self.stacks[index].actions[n].clone();
                self.restore(index, n, *action);
                self.follow_edit(index, n, &old);
                Ok(())
            }
            StackEdit::Shared { action, edit } => {
                check(action)?;
                let old = (self.edit_shared(index, action, edit))
                    .ok_or(StackEditError::NoSharedCondition)?;
                self.drop_unread(&old);
                Ok(())
            }
            StackEdit::ZoneRange { action, low, high } => {
                check(action)?;
                let ActionKind::Zone(z) = &mut self.stacks[index].actions[action].kind else {
                    return Err(StackEditError::NotAZone);
                };
                if !(low.is_valid() && high.is_valid() && low.0 < high.0) {
                    return Err(StackEditError::BadRange);
                }
                z.low = low;
                z.high = high;
                Ok(())
            }
            StackEdit::NumberRange { action, range } => {
                check(action)?;
                let ActionKind::Zone(z) = &mut self.stacks[index].actions[action].kind else {
                    return Err(StackEditError::NotAZone);
                };
                let Some(number) = &mut z.number else {
                    return Err(StackEditError::NotAZone);
                };
                if !range.is_valid() {
                    return Err(StackEditError::BadRange);
                }
                *number = range;
                Ok(())
            }
            StackEdit::ZoneUnit { action, unit } => {
                check(action)?;
                let ActionKind::Zone(z) = &self.stacks[index].actions[action].kind else {
                    return Err(StackEditError::NotAZone);
                };
                if z.number.is_none() || crate::game::link::key(&unit).is_err() {
                    return Err(StackEditError::NotAZone);
                }
                let zone = z.zone;
                let name = self.zones.get_mut(zone).ok_or(StackEditError::NotAZone)?;
                name.unit = Some(unit);
                Ok(())
            }
            StackEdit::Split { low, high, to } => {
                let taken = self.split_takes(index);
                let ok = |(a, b): (Travel, Travel)| {
                    (0.0..=100.0).contains(&a.0) && (0.0..=100.0).contains(&b.0) && a.0 < b.0
                };
                if !ok(low) || !ok(high) || low.1.0 > high.0.0 {
                    return Err(StackEditError::BadRange);
                }
                let mut place = 0;
                let mut parts = Vec::new();
                for (part, invert, to) in [(low, true, to[0]), (high, false, to[1])] {
                    let i = self
                        .add(index, at, NewAction::AxisOutput, here)?
                        .ok_or(StackEditError::DoesNotFit)?;
                    // Out again at once: both go in together below.
                    let mut a = self.stacks[index].actions.remove(i);
                    a.part = Some(part);
                    if let ActionKind::Axis { setup, target } = &mut a.kind {
                        setup.invert = invert;
                        *target = to.into();
                    }
                    parts.push(a);
                    place = i;
                }
                let Some((takes, when)) = taken else {
                    self.stacks[index].actions.splice(place..place, parts);
                    return Ok(());
                };
                let kept = to[usize::from(!takes.low)];
                // The part keeping the output comes last: a Screen's "what the game gets" goes on reading it.
                if takes.low {
                    parts.reverse();
                }
                for a in &mut parts {
                    a.when = when.clone();
                }
                // A condition's light: once is enough.
                parts[0].when.clear_light();
                let actions = &mut self.stacks[index].actions;
                let goes = |a: &Action| whole_vjoy(a) == Some(takes.from);
                let place = actions.iter().position(goes).unwrap_or(place);
                actions.retain(|a| !goes(a));
                actions.splice(place..place, parts);
                self.follow_output(index, &takes.from.into(), &kept.into());
                Ok(())
            }
            StackEdit::AxisOutput { action, to } => {
                check(action)?;
                let ActionKind::Axis { target: from, .. } =
                    self.stacks[index].actions[action].kind.clone()
                else {
                    return Err(StackEditError::DoesNotFit);
                };
                for a in &mut self.stacks[index].actions {
                    if let ActionKind::Axis { target, .. } = &mut a.kind
                        && *target == from
                    {
                        *target = to.into();
                    }
                }
                self.follow_output(index, &from, &to.into());
                Ok(())
            }
            StackEdit::When { action, when } => self.set_when(index, action, when),
            StackEdit::ZoneName { action, name } => {
                check(action)?;
                let ActionKind::Zone(z) = &self.stacks[index].actions[action].kind else {
                    return Err(StackEditError::NotAZone);
                };
                let zone = z.zone;
                let name = name.trim().to_string();
                let taken = self
                    .zones
                    .iter()
                    .enumerate()
                    .any(|(i, n)| i != zone && crate::same_name(&n.name, &name));
                if name.is_empty() || taken || zone >= self.zones.len() {
                    return Err(StackEditError::BadName);
                }
                let old = std::mem::replace(&mut self.zones[zone].name, name.clone());
                // A wait linked to it reads it by name (IDEAS.md "The waits on the game"): it follows.
                self.edit_waits(|u| {
                    if let crate::macros::UntilReads::Zone(z) = &mut u.reads
                        && crate::same_name(z, &old)
                    {
                        z.clone_from(&name);
                    }
                });
                self.relink();
                Ok(())
            }
        }
    }

    /// The `n`-th action of the stack was edited, `old` before: what a modifier has to follow ([`crate::modifier`]).
    fn follow_edit(&mut self, index: usize, n: usize, old: &Action) {
        self.follow_linked(index, n, old);
        self.keep_new_mover(index, n, old);
        if let (ActionKind::Axis { target: from, .. }, ActionKind::Axis { target: to, .. }) =
            (&old.kind, &self.stacks[index].actions[n].kind)
            && from != to
        {
            let to = to.clone();
            self.follow_output(index, from, &to);
        }
    }

    /// Adds an axis action to a game's axis on an axis (output to the game, its axes): never on a game's own input,
    /// never on a button; its Range as a vJoy axis's ([`Profile::new_axis_setup`]). Before the mode switch.
    /// Returns where it went.
    fn add_game_axis(
        &mut self,
        index: usize,
        at: StackAt,
        axis: crate::game::command::GameAxis,
        here: &ThisPc,
    ) -> Result<usize, StackEditError> {
        if self.from_game(at.input) || !matches!(at.input.control, Control::Axis(_)) {
            return Err(StackEditError::DoesNotFit);
        }
        let action = Action::new(ActionKind::Axis {
            setup: self.new_axis_setup(at.input, here),
            target: AxisTarget::Game(axis),
        });
        let actions = &mut self.stacks[index].actions;
        let at_end = (actions.iter())
            .position(|a| matches!(a.kind, ActionKind::Switch(_)))
            .unwrap_or(actions.len());
        actions.insert(at_end, action);
        Ok(at_end)
    }

    /// Adds a game command to a button (or a zone): never on a game's own input, never on an axis; before the mode
    /// switch, as any button action. Returns where it went.
    fn add_game(
        &mut self,
        index: usize,
        at: StackAt,
        command: crate::game::command::GameCommand,
        act: crate::game::value::Act,
    ) -> Result<usize, StackEditError> {
        if self.from_game(at.input)
            || (at.input.control.reads_as_axis() && zone_of(at.input).is_none())
        {
            return Err(StackEditError::DoesNotFit);
        }
        let action = Action::new(ActionKind::Game {
            setup: ButtonSetup::default(),
            command,
            act,
        });
        let actions = &mut self.stacks[index].actions;
        let at_end = (actions.iter())
            .position(|a| matches!(a.kind, ActionKind::Switch(_)))
            .unwrap_or(actions.len());
        actions.insert(at_end, action);
        Ok(at_end)
    }

    /// Adds; returns where the new action went (None for a zone: it has its own stack).
    fn add(
        &mut self,
        index: usize,
        at: StackAt,
        new: NewAction,
        here: &ThisPc,
    ) -> Result<Option<usize>, StackEditError> {
        let control = at.input.control;
        // A game's input sends nothing: an LED, a mode switch, a value's or a number's zones,
        // another of what it already has.
        if self.from_game(at.input) {
            let shows = match new {
                // A zone of a game input: its first action the same, or none.
                NewAction::Led(_)
                | NewAction::Switch
                | NewAction::Zone(
                    NewZoneAction::Led(_) | NewZoneAction::Switch | NewZoneAction::Empty,
                ) => true,
                NewAction::Another(n) => {
                    (self.stacks[index].actions.get(n)).is_some_and(|a| fits_a_game_input(&a.kind))
                }
                _ => false,
            };
            if !shows {
                return Err(StackEditError::DoesNotFit);
            }
        }
        let action = match new {
            NewAction::AxisOutput => {
                let Control::Axis(axis) = control else {
                    return Err(StackEditError::DoesNotFit);
                };
                let to = self.pick_axis(at.input, axis, here);
                Action::new(ActionKind::Axis {
                    setup: self.new_axis_setup(at.input, here),
                    target: to.into(),
                })
            }
            NewAction::VJoyButton => {
                if control.reads_as_axis() && zone_of(at.input).is_none() {
                    return Err(StackEditError::DoesNotFit);
                }
                Action::new(self.new_button_for(at.input, at.input, here))
            }
            NewAction::Key | NewAction::Mouse | NewAction::Switch => {
                if control.reads_as_axis() && zone_of(at.input).is_none() {
                    return Err(StackEditError::DoesNotFit);
                }
                let kind = match new {
                    NewAction::Key => ActionKind::Key {
                        setup: ButtonSetup::default(),
                        keys: KeyCombo::parse("F13").map_err(|_| StackEditError::DoesNotFit)?,
                    },
                    NewAction::Mouse => ActionKind::Mouse {
                        setup: ButtonSetup::default(),
                        button: MouseButton::Middle,
                    },
                    _ => ActionKind::Switch(
                        (1..=self.modes.len())
                            .map(ModeId)
                            .find(|&m| self.mode_parent(m) == Some(at.mode))
                            .map_or(Switch::Parent, Switch::Temporary),
                    ),
                };
                if matches!(kind, ActionKind::Switch(_)) {
                    // At the very bottom, its own group.
                    self.stacks[index].actions.push(Action::new(kind));
                    return Ok(Some(self.stacks[index].actions.len() - 1));
                }
                Action::new(kind)
            }
            NewAction::Led(target) => {
                if control.reads_as_axis() && zone_of(at.input).is_none() {
                    return Err(StackEditError::DoesNotFit);
                }
                // One per stack (point 16; G13: a hand-written profile may have more, still played).
                if (self.stacks[index].actions.iter())
                    .any(|a| matches!(a.kind, ActionKind::Led { .. }))
                {
                    return Err(StackEditError::DoesNotFit);
                }
                Action::new(ActionKind::Led {
                    setup: ButtonSetup::default(),
                    lines: vec![crate::profile::LedLine::Show {
                        targets: vec![target],
                        show: crate::led::LedState::Solid(crate::led::Color::rgb(0, 255, 0)),
                    }],
                    off: Vec::new(),
                    preset: None,
                    was_preset: None,
                    // "On each press": the GUI's default. A game's state starts on "While held": kept lit once the
                    // state is off, a key would say what the game no longer does.
                    on_press: !at.input.device.is_game(),
                })
            }
            NewAction::Macro => {
                if control.reads_as_axis() && zone_of(at.input).is_none() {
                    return Err(StackEditError::DoesNotFit);
                }
                let f13 = KeyCombo::parse("F13").map_err(|_| StackEditError::DoesNotFit)?;
                Action::new(ActionKind::Macro {
                    steps: crate::macros::Macro::new(vec![crate::macros::Step::tap(
                        crate::macros::Target::Key(f13),
                    )]),
                    repeat: None,
                    preset: None,
                    was_preset: None,
                })
            }
            NewAction::Cycle => {
                // A real button only: resting in a zone would read as a hold.
                if !matches!(control, Control::Button(_)) || zone_of(at.input).is_some() {
                    return Err(StackEditError::DoesNotFit);
                }
                let device = self.pick_vjoy(at.input, here);
                let taken = self.driven_buttons(device);
                let rows = (1..=VJOY_MAX_BUTTONS)
                    .filter(|b| !taken.contains(b))
                    .chain([1, 2])
                    .take(crate::cycle::MIN_ROWS)
                    .map(|button| {
                        crate::cycle::CycleRow::tap(crate::macros::Target::VJoy(VJoyButton {
                            device,
                            button,
                        }))
                    })
                    .collect();
                Action::new(ActionKind::Cycle { rows })
            }
            NewAction::Brightness => {
                // A real button only: a lever resting in a zone would step on to the end.
                if !matches!(control, Control::Button(_)) || zone_of(at.input).is_some() {
                    return Err(StackEditError::DoesNotFit);
                }
                Action::new(ActionKind::Brightness {
                    turn: crate::brightness::Turn::Up,
                })
            }
            NewAction::SetAxis => {
                // A real button only: a zone on the same axis could set it back and forth without end.
                if !matches!(control, Control::Button(_))
                    || zone_of(at.input).is_some()
                    || self.stepped.is_empty()
                {
                    return Err(StackEditError::DoesNotFit);
                }
                Action::new(ActionKind::SetAxis(Default::default()))
            }
            NewAction::Screen(on) => {
                let has = |a: &Action| matches!(a.kind, ActionKind::Screen(_));
                if self.stacks[index].actions.iter().any(has) {
                    return Err(StackEditError::DoesNotFit);
                }
                let mut screen = crate::screen::Screen::new(at.input, on);
                self.screen_on_a_knob(at.input, &mut screen);
                Action::new(ActionKind::Screen(screen))
            }
            NewAction::Zone(first) => {
                if !control.reads_as_axis() || zone_of(at.input).is_some() {
                    return Err(StackEditError::DoesNotFit);
                }
                // A game number's zone is typed in its unit, the add-on's list's: none known here, no zone (Z15).
                if matches!(control, Control::Number(_)) && self.number_unit(at.input).is_none() {
                    return Err(StackEditError::NoUnit);
                }
                return self.add_zone(index, at, first, here).map(|()| None);
            }
            NewAction::Saturation(n) | NewAction::Trim(n) => {
                let actions = &mut self.stacks[index].actions;
                let ActionKind::Axis { target, .. } =
                    (actions.get(n).map(|a| &a.kind)).ok_or(StackEditError::NoSuchAction)?
                else {
                    return Err(StackEditError::DoesNotFit);
                };
                let target = target.clone();
                let new = Action::new(match new {
                    NewAction::Trim(_) => ActionKind::Trim(Trim::new(target)),
                    _ => ActionKind::Saturation(Saturation::new(target)),
                });
                let key = output_key(&self.games, &new.kind);
                let kind = |a: &Action| Modifier::of(a).map(|m| m.kind);
                let on = |a: &Action| output_key(&self.games, &a.kind) == key;
                if (actions.iter()).any(|a| on(a) && kind(a) == kind(&new)) {
                    return Err(StackEditError::DoesNotFit);
                }
                let last = actions.iter().rposition(on).unwrap_or(n);
                actions.insert(last + 1, new);
                return Ok(Some(last + 1));
            }
            NewAction::Another(n) => {
                let Some(model) = self.stacks[index].actions.get(n) else {
                    return Err(StackEditError::NoSuchAction);
                };
                if output_key(&self.games, &model.kind).is_none() {
                    return Err(StackEditError::DoesNotFit);
                }
                // Same output, plain setup: a second curve starts linear, a second button held.
                let kind = match &model.kind {
                    ActionKind::Axis { setup, target } => ActionKind::Axis {
                        setup: AxisSetup {
                            range: setup.range,
                            ..AxisSetup::default()
                        },
                        target: target.clone(),
                    },
                    ActionKind::Button { target, .. } => ActionKind::Button {
                        setup: ButtonSetup::default(),
                        target: *target,
                    },
                    ActionKind::Screen(s) => {
                        let mut s = s.clone();
                        self.screen_on_a_knob(at.input, &mut s);
                        ActionKind::Screen(s)
                    }
                    kind => kind.clone(),
                };
                // Right after the last action on that output: the group stays together.
                let key = output_key(&self.games, &kind);
                let actions = &mut self.stacks[index].actions;
                let last = actions
                    .iter()
                    .rposition(|a| output_key(&self.games, &a.kind) == key)
                    .unwrap_or(n);
                actions.insert(last + 1, Action::new(kind));
                return Ok(Some(last + 1));
            }
        };
        let actions = &mut self.stacks[index].actions;
        // Before the mode switch, which stays at the bottom (point 7).
        let at_end = actions
            .iter()
            .position(|a| matches!(a.kind, ActionKind::Switch(_)))
            .unwrap_or(actions.len());
        actions.insert(at_end, action);
        Ok(Some(at_end))
    }

    fn add_zone(
        &mut self,
        index: usize,
        at: StackAt,
        first: NewZoneAction,
        here: &ThisPc,
    ) -> Result<(), StackEditError> {
        let one_sided = self.axis_one_sided(at.input);
        let reading = self.reading(at.input);
        let shown = if reading.is_some() {
            NEW_ZONE_ONE_SIDED
        } else {
            NEW_ZONE_CENTERED
        };
        let (low, high) = from_shown_range(shown, reading);
        let zone = self.zones.len();
        let name = (1..)
            .map(|n| n.to_string())
            .find(|n| self.zone_named(n).is_none())
            .unwrap_or_default();
        let id = self.new_id();
        // On a game number: typed in the add-on's unit, no range yet (the zone panel opens with both fields empty).
        let unit = self.number_unit(at.input).map(str::to_string);
        let number = unit.is_some().then_some(NumberRange::EMPTY);
        self.zones.push(ZoneName { id, name, unit });
        self.relink();
        let actions = &mut self.stacks[index].actions;
        let at_end = actions
            .iter()
            .position(|a| matches!(a.kind, ActionKind::Switch(_)))
            .unwrap_or(actions.len());
        actions.insert(
            at_end,
            Action::new(ActionKind::Zone(Zone {
                zone,
                low,
                high,
                one_sided,
                number,
            })),
        );
        let input = zone_input(zone);
        // The zone's own stack, right after its axis's (the profile's order between inputs, C10).
        self.stacks.insert(
            index + 1,
            Stack {
                input,
                mode: at.mode,
                actions: Vec::new(),
                when: Default::default(),
            },
        );
        match first {
            // On the axis's vJoy device (the zone's input has none of its own).
            NewZoneAction::VJoyButton => {
                let kind = self.new_button_for(at.input, input, here);
                self.stacks[index + 1].actions.push(Action::new(kind));
            }
            other => {
                let zone_at = StackAt {
                    mode: at.mode,
                    input,
                    block: 0,
                };
                // Empty: the zone's stack stays empty (a condition reads it).
                if let Some(first) = other.action() {
                    self.add(index + 1, zone_at, first, here)?;
                }
            }
        }
        Ok(())
    }

    /// A zone gone from its axis: its name and its stacks go too, unless another zone action still defines it.
    /// Never kept for a condition reading it: that one becomes broken, with the name (C13).
    /// Later zones move down one place.
    pub(crate) fn drop_zone_if_unused(&mut self, zone: usize) {
        let input = zone_input(zone);
        let defined = self.stacks.iter().any(|s| {
            s.actions
                .iter()
                .any(|a| matches!(&a.kind, ActionKind::Zone(z) if z.zone == zone))
        });
        if defined || zone >= self.zones.len() {
            return;
        }
        self.stacks.retain(|s| s.input != input);
        let gone = self.zones.remove(zone);
        self.break_conditions(input, gone.id, &gone.name);
        let shift = |input: &mut InputRef| {
            if let Some(z) = zone_of(*input)
                && z > zone
            {
                *input = zone_input(z - 1);
            }
        };
        self.condition_inputs_mut(shift);
        for s in &mut self.stacks {
            shift(&mut s.input);
            for a in &mut s.actions {
                if let ActionKind::Zone(z) = &mut a.kind
                    && z.zone > zone
                {
                    z.zone -= 1;
                }
            }
        }
    }

    /// The unit a game number is in, as its add-on's list says it (seeded): what a new zone on it is typed in. None for
    /// anything else, or with no list here.
    pub fn number_unit(&self, input: InputRef) -> Option<&str> {
        (self.games.iter())
            .find(|g| g.device == input.device)?
            .number_of(input.control)?
            .unit
            .as_deref()
    }

    /// Whether an axis is one-sided, as the profile says it anywhere (an axis action's range or a zone's).
    pub fn axis_one_sided(&self, input: InputRef) -> bool {
        self.stacks
            .iter()
            .filter(|s| s.input == input)
            .flat_map(|s| &s.actions)
            .any(|a| match &a.kind {
                ActionKind::Axis { setup, .. } => setup.range == AxisRange::OneSided,
                ActionKind::Zone(z) => z.one_sided,
                _ => false,
            })
    }

    /// How the profile already reads an axis: one-sided as [`Self::axis_one_sided`] says it, centered when its axis actions
    /// all are. None: nothing says it yet.
    pub(crate) fn axis_range(&self, input: InputRef) -> Option<AxisRange> {
        if self.axis_one_sided(input) {
            return Some(AxisRange::OneSided);
        }
        (self.stacks.iter())
            .filter(|s| s.input == input)
            .flat_map(|s| &s.actions)
            .any(|a| matches!(a.kind, ActionKind::Axis { .. }))
            .then_some(AxisRange::Centered)
    }

    /// A new axis action's setup (DESIGN.md "Engine states: Off / On"): its calibration's ([`Rest::setup`]), unless
    /// something counts from the Range the profile already gives the axis (a merge, a saturation): that one then, as for an
    /// axis not calibrated. Else centered.
    fn new_axis_setup(&self, input: InputRef, here: &ThisPc) -> AxisSetup {
        match self.axis_range(input) {
            // Its plain mappings follow the calibration, this one with them.
            _ if here.rest(input).is_some() && self.range_is_free(input) => {
                here.rest(input).map(Rest::setup).unwrap_or_default()
            }
            Some(range) => AxisSetup {
                range,
                ..AxisSetup::default()
            },
            None => (self.merge_rests_low(input).then_some(Rest::Low))
                .or_else(|| here.rest(input))
                .map(Rest::setup)
                .unwrap_or_default(),
        }
    }

    /// Whether `input` is a merge that says it rests at its low end ("one each way" rests in the middle).
    fn merge_rests_low(&self, input: InputRef) -> bool {
        (crate::profile::merge_of(input).and_then(|i| self.merges.get(i)))
            .is_some_and(|m| m.one_sided && m.how != MergeHow::CenterSplit)
    }

    /// What `input`'s device drives on vJoy, and what the others do.
    fn vjoys_driven(&self, input: InputRef) -> Driven {
        let me = self.owner(input);
        let mut driven = Driven::default();
        for s in &self.stacks {
            let ours = me.is_some() && self.owner(s.input) == me;
            for a in &s.actions {
                let device = match &a.kind {
                    ActionKind::Axis { target, .. } => {
                        driven.axes.extend(target.vjoy());
                        target.vjoy().map(|t| t.device)
                    }
                    ActionKind::Button { target, .. } => Some(target.device),
                    ActionKind::Hat { target } => Some(target.device),
                    _ => None,
                };
                match device {
                    Some(d) if ours => *driven.own.entry(d).or_default() += 1,
                    Some(d) => _ = driven.others.insert(d),
                    None => {}
                }
            }
        }
        driven
    }

    /// The vJoy device for a physical device's new outputs: the one its stacks drive most; else one of its own (one vJoy
    /// device per physical device), the lowest that's `here` and nobody drives, else a new one. Never one left alone,
    /// unless its device is there already.
    pub fn pick_vjoy(&self, input: InputRef, here: &ThisPc) -> VJoyId {
        let driven = self.vjoys_driven(input);
        let lowest = |ok: &dyn Fn(&VJoyId) -> bool| {
            (here.set_up.keys().copied())
                .chain((VJoyId::MIN..=VJoyId::MAX).map(VJoyId))
                .find(|d| !here.left_alone.contains(d) && ok(d))
        };
        (driven.most_first().first().copied())
            .or_else(|| lowest(&|d| !driven.others.contains(d)))
            // Every one is driven: shared.
            .or_else(|| lowest(&|_| true))
            .unwrap_or(VJoyId(1))
    }

    /// The physical device an input belongs to: a zone's is its axis's, an axis moved by steps its "up" button's, a merge its
    /// first source's (else an axis made from a throttle's encoder goes on a vJoy device of its own).
    fn owner(&self, input: InputRef) -> Option<crate::input::DeviceId> {
        if let Some(zone) = zone_of(input) {
            let defines = |a: &Action| matches!(&a.kind, ActionKind::Zone(z) if z.zone == zone);
            let of = self.stacks.iter().find(|s| s.actions.iter().any(defines))?;
            // An axis's own stack: never a zone's.
            return (zone_of(of.input).is_none()).then(|| self.owner(of.input))?;
        }
        if let Some(i) = crate::stepped::stepped_of(input) {
            return self.stepped.get(i).map(|a| a.up.device);
        }
        if let Some(i) = crate::profile::merge_of(input) {
            // Never another merge, maybe an axis moved by steps.
            let first = self.merges.get(i)?.from[0];
            return match crate::stepped::stepped_of(first) {
                Some(i) => self.stepped.get(i).map(|a| a.up.device),
                None => Some(first.device),
            };
        }
        Some(input.device)
    }

    /// A vJoy axis nobody drives, for something of `input`'s device, in this order: on the vJoy devices
    /// that device drives already (the one it drives most first), then on the others the profile drives, then on those only
    /// set up on this PC, then on a new one. `first` there if it's free. A device plugged in that drives none yet starts
    /// with one of its own ([`Profile::pick_vjoy`]). `beside`: before them all, on that one's vJoy device (a split's other
    /// part). None: all sixteen are full.
    fn free_axis(
        &self,
        input: InputRef,
        first: Axis,
        beside: Option<VJoyId>,
        but: &[VJoyAxis],
        here: &ThisPc,
    ) -> Option<VJoyAxis> {
        let driven = self.vjoys_driven(input);
        let mut mine: Vec<VJoyId> = beside.into_iter().chain(driven.most_first()).collect();
        if mine.is_empty() && input.device.is_physical() {
            mine.push(self.pick_vjoy(input, here));
        }
        let known = |d: &VJoyId| here.set_up.contains_key(d);
        let alone = |d: &VJoyId| here.left_alone.contains(d);
        let new = (VJoyId::MIN..=VJoyId::MAX).map(VJoyId).find(|d| {
            !driven.own.contains_key(d) && !driven.others.contains(d) && !known(d) && !alone(d)
        });
        // Not on this PC: only where the device is already, or when nothing is known of this PC's.
        let there = |d: &VJoyId| here.set_up.is_empty() || known(d);
        let next = (driven.others.iter().copied().filter(there))
            .chain(here.set_up.keys().copied())
            .chain(new)
            .filter(|d| !alone(d));
        mine.iter().copied().chain(next).find_map(|device| {
            (std::iter::once(first).chain(Axis::ALL))
                .map(|axis| VJoyAxis { device, axis })
                .find(|a| here.has(*a) && !driven.axes.contains(a) && !but.contains(a))
        })
    }

    /// Every vJoy button an action presses: a button action's, and those in a macro's steps or a cycle's rows. A new
    /// action, a new cycle's rows or a row added in its editor never gets one of these.
    pub fn used_vjoy_buttons(&self) -> Vec<VJoyButton> {
        self.stacks
            .iter()
            .flat_map(|s| &s.actions)
            .flat_map(|a| {
                let own = match &a.kind {
                    ActionKind::Button { target, .. } => Some(*target),
                    _ => None,
                };
                let played = (a.kind.step_lists().flat_map(crate::macros::Macro::targets))
                    .filter_map(|t| match t {
                        crate::macros::Target::VJoy(b) => Some(*b),
                        _ => None,
                    });
                own.into_iter().chain(played)
            })
            .collect()
    }

    fn driven_buttons(&self, device: VJoyId) -> Vec<u16> {
        (self.used_vjoy_buttons().into_iter())
            .filter(|b| b.device == device)
            .map(|b| b.button)
            .collect()
    }

    /// What a "Split" of the `s`-th stack takes, and its main curve's conditions, which both parts get: the curve that's
    /// always live, else the first one.
    fn split_takes(&self, s: usize) -> Option<(SplitTakes, crate::condition::Conditions)> {
        let actions = &self.stacks[s].actions;
        let from = actions.iter().filter(|a| a.enabled).find_map(whole_vjoy)?;
        let on = || (actions.iter()).filter(|a| whole_vjoy(a) == Some(from));
        let live = || on().filter(|a| a.enabled);
        let main = (live().rfind(|a| a.when.is_empty())).or_else(|| live().next())?;
        let ActionKind::Axis { setup, .. } = &main.kind else {
            return None;
        };
        let takes = SplitTakes {
            from,
            curves: on().count(),
            shaped: on().count() > 1 || on().any(is_shaped),
            low: setup.invert,
        };
        Some((takes, main.when.clone()))
    }

    /// What the Split creator starts with on the stack `at` (its first picks, changed there): the output it takes stays on
    /// the part where the game had its full, the other part goes on a free axis of the same vJoy device (that one full, where
    /// [`Profile::free_axis`] says). With none to take, two free ones: the axis's own first if free, on the device's vJoy device.
    pub fn split_start(&self, at: StackAt, here: &ThisPc) -> SplitStart {
        let input = at.input;
        let axis = match input.control {
            Control::Axis(a) => a,
            _ => Axis::X,
        };
        let takes = (self.stack_index(at))
            .and_then(|s| self.split_takes(s))
            .map(|(takes, _)| takes);
        let device = takes.map_or_else(|| self.pick_vjoy(input, here), |t| t.from.device);
        let beside = takes.map(|t| t.from.device);
        let mut parts: Vec<VJoyAxis> = takes.iter().map(|t| t.from).collect();
        // None free on any: one of them all the same, never the other part's.
        let mut pick = || {
            let all =
                || (std::iter::once(axis).chain(Axis::ALL)).map(|axis| VJoyAxis { device, axis });
            let a = (self.free_axis(input, axis, beside, &parts, here))
                .or_else(|| all().find(|a| !parts.contains(a)))
                .unwrap_or(VJoyAxis { device, axis });
            parts.push(a);
            a
        };
        let to = match takes {
            Some(t) if t.low => [t.from, pick()],
            Some(t) => [pick(), t.from],
            None => [pick(), pick()],
        };
        SplitStart { to, takes }
    }

    /// The axis for a new axis output: a free one ([`Profile::free_axis`]), else the same axis on the device's vJoy anyway
    /// (it then shares it: the footnote says so).
    fn pick_axis(&self, input: InputRef, axis: Axis, here: &ThisPc) -> VJoyAxis {
        let shared = || VJoyAxis {
            device: self.pick_vjoy(input, here),
            axis,
        };
        self.free_axis(input, axis, None, &[], here)
            .unwrap_or_else(shared)
    }

    /// A held vJoy button for `input` (owned by `device_of`'s device): its own number if free (button 5 →
    /// vJoy button 5), else the lowest free one.
    fn new_button_for(&self, device_of: InputRef, input: InputRef, here: &ThisPc) -> ActionKind {
        let device = self.pick_vjoy(device_of, here);
        let taken = self.driven_buttons(device);
        let own = match input.control {
            Control::Button(n) if zone_of(input).is_none() => Some(n),
            _ => None,
        };
        let button = own
            .into_iter()
            .chain(1..=VJOY_MAX_BUTTONS)
            .find(|b| !taken.contains(b))
            .unwrap_or(1);
        ActionKind::Button {
            setup: ButtonSetup::default(),
            target: VJoyButton { device, button },
        }
    }
}

/// Whether an action kind fits an input (a zone reads as a button).
fn fits(input: InputRef, kind: &ActionKind) -> bool {
    let control = input.control;
    match kind {
        // A real button only: resting in a zone would read as a hold.
        ActionKind::Cycle { .. } | ActionKind::Brightness { .. } | ActionKind::SetAxis(_) => {
            matches!(control, Control::Button(_))
                && zone_of(input).is_none()
                && kind.axes_set().all(|s| s.is_valid())
        }
        ActionKind::Axis { .. } => matches!(control, Control::Axis(_)),
        // Moved by another axis than its own.
        ActionKind::Saturation(Saturation { by, .. }) | ActionKind::Trim(Trim { by, .. }) => {
            matches!(control, Control::Axis(_)) && by.is_none_or(|by| by != input && can_move(by))
        }
        // A game value too: never sent to vJoy, read through its zones. A zone in a unit on a game number only.
        ActionKind::Zone(z) => {
            control.reads_as_axis() && matches!(control, Control::Number(_)) == z.number.is_some()
        }
        ActionKind::Hat { .. } => matches!(control, Control::Hat(_)),
        ActionKind::Screen(s) => s.fits(input),
        // An LED follows any input (an axis: lit while the action runs, as a zone's would).
        ActionKind::Led { .. } => true,
        _ => !control.reads_as_axis(),
    }
}

#[cfg(test)]
mod tests;
