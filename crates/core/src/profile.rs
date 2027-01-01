//! Profiles, action stacks and actions (DESIGN.md "Action stacks").
//!
//! Milestone 1 has one flat list of stacks per profile. Room is left for what comes next:
//! - modes (milestone 2+): a profile will hold a tree of modes, each with its own stacks; today's stacks
//!   become the default mode's,
//! - conditions (milestone 2): `when` on [`Action`] and on [`Stack`] ([`crate::condition`]),
//! - more action kinds (converters, keyboard, macros, mode switches, LEDs): new [`ActionKind`] variants;
//!   LEDs are [`ActionKind::Led`].

use std::fmt;
use std::sync::Arc;

use crate::axis::{AxisRange, AxisSetup};
use crate::button::{ButtonSetup, Press};
use crate::condition::{ConditionProblem, Conditions};
use crate::input::{Control, DeviceId, InputRef};
use crate::keys::{KeyCombo, MouseButton};
use crate::led::{Color, DeviceLed, KeyPart, LedId, LedSequence, LedState};
use crate::macros::{Macro, Repeat};
use crate::output::{VJOY_MAX_BUTTONS, VJOY_MAX_HATS, VJoyAxis, VJoyButton, VJoyHat, VJoyId};
use crate::saturation::Saturation;
use crate::travel::{Reading, Travel};
use crate::trim::Trim;

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub name: String,
    /// Glob patterns of the game executables this profile is linked to (DESIGN.md "Profiles linked to
    /// executables"). Empty for a generic profile.
    pub executables: Vec<String>,
    /// The modes the user made (DESIGN.md "Modes"). The default mode, the root of the tree, isn't in the
    /// list: it's [`ModeId::DEFAULT`], and `modes[i]` is `ModeId(i + 1)`.
    pub modes: Vec<Mode>,
    /// The game states' configs (IDEAS.md "The game state layer"): one more mode layer, between the default mode and the
    /// user's modes, picked by the game, never in the mode tree. Their order is their priority, the first wins.
    /// `game_states[i]` is [`ModeId::game_state`]`(i)`.
    pub game_states: Vec<GameState>,
    /// The base mode when the profile becomes active (EDGE_CASES M10).
    pub start_mode: ModeId,
    pub stacks: Vec<Stack>,
    /// The zones, with their hidden IDs and names: zone `i` is defined by [`ActionKind::Zone`] actions (one per
    /// mode it lives in) and read as [`zone_input`]`(i)`.
    pub zones: Vec<ZoneName>,
    /// The merged axes: merge `i` is read as [`merge_input`]`(i)` (EDGE_CASES T2).
    pub merges: Vec<Merge>,
    /// The axes moved by steps (DESIGN.md "Encoder to axis"): axis `i` is read as [`crate::stepped::stepped_input`]`(i)`.
    pub stepped: Vec<crate::stepped::SteppedAxis>,
    /// The game devices' inputs the profile reads, by name ([`crate::game`]).
    pub games: Vec<crate::game::GameInputs>,
    /// The LED colors the modes paint (DESIGN.md "LED control", step 3): the default mode's are the profile's.
    pub mode_leds: Vec<ModeLed>,
    /// The LED sequences, by name (step 4): what `sequence = "…"` refers to, kept for writing them back.
    pub led_sequences: Vec<Arc<LedSequence>>,
    /// The LED groups (DESIGN.md "The LED canvas", point 5): named LEDs of one device, a target like an LED.
    pub led_groups: Vec<LedGroup>,
    /// The devices whose groups this profile has its own copy of (the others': the device's, mounted at load).
    pub own_led_groups: std::collections::BTreeSet<DeviceId>,
    /// The devices listed in `[[device]]` (with or without stacks).
    pub device_list: Vec<ProfileDevice>,
    /// The presets' shared conditions in this profile (DESIGN.md "A preset's condition, shared in a profile"):
    /// each linked action holds its ID ([`Action::shared`]) and a copy of its list in its own `when`.
    pub shared: Vec<crate::shared::SharedCondition>,
    /// Where this PC's calibrated axes rest, slipped in at load ([`crate::axis_rest::mount`]): never written to the profile.
    pub axis_rests: std::collections::BTreeMap<InputRef, crate::calibration::Rest>,
    /// This PC's devices whose buttons each have a light of their own, slipped in with the rests: never written to the profile.
    pub lit_buttons: std::collections::BTreeSet<DeviceId>,
    /// The next hidden ID to give ([`Profile::new_id`]): IDs are never reused in a profile (EDGE_CASES Z11 a).
    pub next_id: u32,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            name: String::new(),
            executables: Vec::new(),
            modes: Vec::new(),
            game_states: Vec::new(),
            start_mode: ModeId::DEFAULT,
            stacks: Vec::new(),
            zones: Vec::new(),
            merges: Vec::new(),
            stepped: Vec::new(),
            games: Vec::new(),
            mode_leds: Vec::new(),
            led_sequences: Vec::new(),
            led_groups: Vec::new(),
            own_led_groups: Default::default(),
            shared: Vec::new(),
            axis_rests: Default::default(),
            lit_buttons: Default::default(),
            device_list: Vec::new(),
            // As a file with no ID reads: 0 is the default mode's.
            next_id: 1,
        }
    }
}

/// A hidden ID (DESIGN.md "Identity and names"): who a zone, a mode or a merge is, whatever its name or its place.
/// Given by [`Profile::new_id`], never reused in a profile (Z11 a). The model points at zones, modes and merges by
/// their place (fast, renumbered on every edit); the ID is what stays, for Live edit and the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct ItemId(pub u32);

impl ItemId {
    /// The default mode's: the root of every profile, never given by the counter.
    pub const DEFAULT_MODE: ItemId = ItemId(0);
}

/// A zone: its hidden ID and its name, the same in every mode it lives in (Z11 b, c).
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneName {
    pub id: ItemId,
    pub name: String,
    /// A zone on a game number: the unit its range is typed in ("knots"). Read only while the add-on says that unit.
    pub unit: Option<String>,
}

impl fmt::Display for ZoneName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

/// One LED color a mode paints (on an LED or a group), on the LEDs no live button claims.
#[derive(Debug, Clone, PartialEq)]
pub struct ModeLed {
    pub mode: ModeId,
    pub target: LedTarget,
    pub show: LedState,
}

/// What an LED action or a mode's color sets: one LED, or a group of one device's LEDs (DESIGN.md "The LED
/// canvas", point 5). Between actions a pressed one beats a released one, then an LED's own setting beats its
/// group's; in a mode's colors its own beats its group's (EDGE_CASES G7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LedTarget {
    Led(DeviceLed),
    /// A group, by its hidden ID; its device kept beside it (a group is one device's).
    Group {
        device: DeviceId,
        id: ItemId,
    },
    /// "All LEDs" (DESIGN.md "The LED canvas", point 17): every placed LED of every device with an LED setup, found
    /// when it plays, so a device set up later is in it. App signals only for now: a profile refuses it at load.
    All,
    /// "This key": in a Screen action's light, the key it shows on, whichever that is (DESIGN.md "The Screen action", point 8),
    /// so it follows "Show on"; in any other light, its input's own ([`Profile::own_light`]; none: nothing). In a preset, each lights
    /// its own. Or that part of it: a light without it lights nothing.
    ThisKey(KeyPart),
}

impl LedTarget {
    /// The whole of "This key".
    pub const THIS_KEY: LedTarget = LedTarget::ThisKey(KeyPart::Background);

    /// The device it's on; none for "All LEDs".
    pub fn device(&self) -> Option<DeviceId> {
        match self {
            LedTarget::Led(l) => Some(l.device),
            LedTarget::Group { device, .. } => Some(*device),
            LedTarget::All | LedTarget::ThisKey(_) => None,
        }
    }

    /// "This key" as the LED it is, that `light` ([`Profile::this_key`]); any other target as it is.
    pub fn on_key(self, light: Option<DeviceLed>) -> Self {
        match (self, light) {
            (LedTarget::ThisKey(part), Some(DeviceLed { device, led })) => {
                (led.part(part)).map_or(self, |led| LedTarget::Led(DeviceLed { device, led }))
            }
            (target, _) => target,
        }
    }

    /// Set through a group (or "All LEDs"): an LED's own line beats it (G7).
    pub fn is_group(&self) -> bool {
        matches!(self, LedTarget::Group { .. } | LedTarget::All)
    }

    /// An action's list in a line, `onboard:3, group g3`: for the CLI and logs.
    pub fn list_text(targets: impl IntoIterator<Item = LedTarget>) -> String {
        targets
            .into_iter()
            .map(|t| t.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl fmt::Display for LedTarget {
    /// `onboard:3`, or `group g3` (its name is the profile's).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LedTarget::Led(l) => l.led.fmt(f),
            LedTarget::Group { id, .. } => write!(f, "group g{}", id.0),
            LedTarget::All => f.write_str("all LEDs"),
            LedTarget::ThisKey(part) => match part.word() {
                None => f.write_str("this key"),
                Some(part) => write!(f, "this key's {part}"),
            },
        }
    }
}

impl From<DeviceLed> for LedTarget {
    fn from(led: DeviceLed) -> Self {
        LedTarget::Led(led)
    }
}

/// A named group of one device's LEDs (DESIGN.md "The LED canvas", point 5). An LED is in one group at most.
/// The device's groups live in the bindings, shared by every profile; a profile may have its own copy of a
/// device's groups instead (all or nothing per device).
#[derive(Debug, Clone, PartialEq)]
pub struct LedGroup {
    /// By device: a device's groups have their own IDs (the bindings'), a profile's copy the profile's.
    pub id: ItemId,
    /// Unique on its device, case aside.
    pub name: String,
    pub device: DeviceId,
    pub leds: Vec<LedId>,
    /// In a profile's copy: the device group it was copied from (going back to the device's groups moves what
    /// uses it back there).
    pub origin: Option<ItemId>,
    /// The device's, slipped into the profile at load (`led_layout::mount_groups`): never written to the profile.
    pub mounted: bool,
}

/// Two axes merged into one virtual axis (EDGE_CASES T2, T3), in every mode.
#[derive(Debug, Clone, PartialEq)]
pub struct Merge {
    pub id: ItemId,
    pub name: String,
    /// Two device axes, or one and an axis moved by steps (a trimmed stick).
    pub from: [InputRef; 2],
    pub how: MergeHow,
    /// Its sources are one-sided even if no axis action of theirs says so (toe brakes read only here).
    pub one_sided: bool,
    /// Its switch, per mode (DESIGN.md "Merges in the GUI and in modes"): only the modes that say
    /// otherwise than their parent, in mode order; a mode with no entry follows its parent, Default merged. In the
    /// file: `modes = { Ground = false }`. Read with [`Profile::merge_state`].
    pub modes: Vec<(ModeId, bool)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeHow {
    /// The one further from its rest.
    Max,
    /// The first source drives the low half, the second the high half; both at once cancel out (T3).
    CenterSplit,
}

/// How merge `i` is read, by stacks and conditions: an axis of a virtual device of its own.
pub fn merge_input(i: usize) -> InputRef {
    InputRef {
        device: DeviceId(uuid::Uuid::from_u128(DeviceId::MERGES - i as u128)),
        control: Control::Axis(crate::input::Axis::X),
    }
}

/// Which merge a device is, if it is one.
pub fn merge_index(device: DeviceId) -> Option<usize> {
    let i = DeviceId::MERGES - device.0.as_u128();
    (i < 1 << 16).then_some(i as usize)
}

/// Which merge an input is, if it is one.
pub fn merge_of(input: InputRef) -> Option<usize> {
    merge_index(input.device)
}

/// A mode, by position: [`ModeId::DEFAULT`] (0) is the default mode, `ModeId(i + 1)` is `Profile::modes[i]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct ModeId(pub usize);

impl ModeId {
    pub const DEFAULT: ModeId = ModeId(0);

    /// Game state config `i` ([`Profile::game_states`]): numbered far above any mode of the tree, so a tree edit
    /// renumbering its modes never moves one.
    pub const fn game_state(i: usize) -> ModeId {
        ModeId(GAME_STATE_BASE + i)
    }

    /// A game state's config, not a mode of the tree.
    pub fn is_game_state(self) -> bool {
        self.0 >= GAME_STATE_BASE
    }
}

/// Where the game states' numbers start ([`ModeId::game_state`]).
const GAME_STATE_BASE: usize = 1 << 20;

/// A game state's config (IDEAS.md "The game state layer"): a mode of its own layer, holding only its differences,
/// active while one of its rows matches: every game input of the row on (a state's value: "category is airplane" and
/// "engine-type is turboprop"). Flat: its parent is the default mode, nothing inherits from it, no switch targets it.
#[derive(Debug, Clone, PartialEq)]
pub struct GameState {
    /// Its ID, name and color (its parent always the default mode).
    pub mode: Mode,
    /// What it's used for, as rows of game inputs (state values, read as buttons, one game per row): a row with every
    /// input on makes it a candidate (two refinements together, "turboprop + 2 engines"). Never an
    /// empty row (refused at load: it would always match), each state at most once in a row and one game per row (the
    /// file can't say otherwise; the writer relies on it: the GUI that builds rows must keep it). Each row sorted, no
    /// row twice.
    pub used_for: Vec<Vec<InputRef>>,
}

/// The name of the default mode in files and on screen.
pub const DEFAULT_MODE_NAME: &str = "Default";

/// The modes' colors when none is picked: muted, away from the notifications' red, orange, green and blue
/// (DESIGN.md "Editing across modes" (e)). The default mode takes the first. A mode with no picked color (from before the
/// GUI wrote one) takes `id % len`; one added since has its color written down.
pub const MODE_PALETTE: [Color; 16] = [
    Color::rgb(0x70, 0x62, 0xeb),
    Color::rgb(0x23, 0xbc, 0x9f),
    Color::rgb(0xd3, 0x9b, 0x2c),
    Color::rgb(0xde, 0x52, 0xb4),
    Color::rgb(0x52, 0x98, 0xce),
    Color::rgb(0xa8, 0xba, 0x36),
    Color::rgb(0xb0, 0x6a, 0xd9),
    Color::rgb(0x40, 0xc4, 0xd8),
    Color::rgb(0xa4, 0x75, 0x51),
    // An orange: a gray-blue was too close to the GUI's grays.
    Color::rgb(0xe5, 0x7a, 0x35),
    Color::rgb(0x8e, 0x5f, 0x86),
    Color::rgb(0x4f, 0x9e, 0x9a),
    Color::rgb(0xb8, 0xa0, 0x7a),
    Color::rgb(0x7c, 0x8c, 0xd8),
    Color::rgb(0xc9, 0x6f, 0x8f),
    Color::rgb(0x76, 0x86, 0x3c),
];

/// A device the profile lists in `[[device]]`: one it uses without a stack yet ("Add to profile"), or one
/// whose absence shouldn't block Switch on (DESIGN.md "GUI", use case 1, go / no-go (d)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProfileDevice {
    pub id: DeviceId,
    /// Missing, it never blocks (an orange light); required by default.
    pub optional: bool,
    /// "Not now" in the pre-map (DESIGN.md "Pre-map", 3): left for the user to map by hand, not new any more.
    pub mapped_by_hand: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mode {
    pub id: ItemId,
    pub name: String,
    /// The mode it inherits from: the default mode when not given.
    pub parent: ModeId,
    /// Its color in the GUI (DESIGN.md "Editing across modes" (e)); None: from [`MODE_PALETTE`] by its place.
    pub color: Option<Color>,
}

/// What a switch action does when its button is pressed (DESIGN.md "Mode switching").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    /// The base layer becomes this mode, and stays.
    Hard(ModeId),
    /// An overlay while the button is held.
    Temporary(ModeId),
    /// An overlay from one press to the next.
    Toggle(ModeId),
    /// Back to the active mode under the current one (M8, M9).
    Parent,
}

/// The action stack of one input: its actions run top to bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct Stack {
    pub input: InputRef,
    /// The mode the stack belongs to.
    pub mode: ModeId,
    pub actions: Vec<Action>,
    /// When the stack runs at all: if false, none of its actions do, whatever their own conditions say.
    pub when: Conditions,
}

impl Stack {
    /// Every light of its conditions (DESIGN.md "A condition's light"): its own, then its actions' in order (a linked
    /// action's copy of its shared condition's too). Empty ones included: a caller skips them by their lines.
    pub fn lights(&self) -> impl Iterator<Item = &[LedLine]> {
        std::iter::once(self.when.light.as_slice())
            .chain(self.actions.iter().map(|a| a.when.light.as_slice()))
    }

    /// [`Stack::lights`], to change.
    pub fn lights_mut(&mut self) -> impl Iterator<Item = &mut Vec<LedLine>> {
        std::iter::once(&mut self.when.light)
            .chain(self.actions.iter_mut().map(|a| &mut a.when.light))
    }

    /// Every LED target it names: its LED actions' and its Screens' (both lists) and its lights'.
    pub fn led_targets(&self) -> impl Iterator<Item = LedTarget> {
        (self.actions.iter().flat_map(|a| a.kind.led_targets()))
            .chain((self.lights().flatten().flat_map(LedLine::targets)).copied())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    /// A disabled action stays in the stack but does nothing.
    pub enabled: bool,
    pub kind: ActionKind,
    /// When the action runs, within its stack.
    pub when: Conditions,
    /// Which presses of its button it reacts to (button and mode-switch actions only).
    pub press: Press,
    /// The axis preset it uses, by its ID (axis actions only; [`crate::preset_store::PresetLink`]): its setup comes from the preset, mounted when
    /// the profile loads ([`crate::preset::mount`]).
    pub preset: Option<crate::preset_store::PresetLink>,
    /// The part of its axis an axis action reads, in device space (Z2), low to high: a split (T1). It's read as a
    /// one-sided axis of its own, resting at its low end; `invert` turns it around (T7).
    pub part: Option<(Travel, Travel)>,
    /// The preset this axis used before that preset was deleted (axis actions only, never with `preset`): it
    /// kept the preset's setup as its own copy, and the GUI marks its line in orange until its editor is opened
    /// ([`crate::preset::delete`]).
    pub was_preset: Option<String>,
    /// The shared condition it's linked to, by its hidden ID (axis actions only): its `when` is then a copy of that
    /// condition's, kept the same by [`Profile::sync_shared`], and the file holds only the link. Never both a link
    /// and conditions of its own.
    pub shared: Option<ItemId>,
}

impl Action {
    pub fn new(kind: ActionKind) -> Self {
        Self {
            enabled: true,
            kind,
            when: Conditions::default(),
            press: Press::Any,
            preset: None,
            part: None,
            was_preset: None,
            shared: None,
        }
    }
}

/// Where an axis action's value goes: a vJoy axis, or a game's axis through its add-on (output to the game, its axes).
/// Both go through the same curve, the same handover (C2) and the last live action wins (C10); a game axis rests where
/// its add-on says (K11).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AxisTarget {
    VJoy(VJoyAxis),
    Game(crate::game::command::GameAxis),
}

impl AxisTarget {
    /// Its vJoy axis, if it is one.
    pub fn vjoy(&self) -> Option<VJoyAxis> {
        match self {
            Self::VJoy(a) => Some(*a),
            Self::Game(_) => None,
        }
    }

    /// The one it is, whatever the profile calls it: a value by its add-on's key (`throttle` and `THROTTLE_AXIS_SET_EX1`).
    pub fn one(&self, games: &[crate::game::GameInputs]) -> Self {
        match self {
            Self::Game(g) => (games.iter().find(|x| x.signature == g.game))
                .map_or_else(|| self.clone(), |x| Self::Game(x.one_axis(g))),
            Self::VJoy(_) => self.clone(),
        }
    }

    /// Its vJoy device, if it is a vJoy axis.
    pub fn vjoy_device(&self) -> Option<crate::output::VJoyId> {
        self.vjoy().map(|a| a.device)
    }
}

impl From<VJoyAxis> for AxisTarget {
    fn from(a: VJoyAxis) -> Self {
        Self::VJoy(a)
    }
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum ActionKind {
    /// Axis → a vJoy axis or a game's axis ([`AxisTarget`]), through deadzones, curve and invert.
    Axis {
        setup: AxisSetup,
        target: AxisTarget,
    },
    /// Axis → how strong one of its outputs is, moved by another axis ([`crate::saturation`]). It drives nothing itself.
    Saturation(crate::saturation::Saturation),
    /// Axis → what another axis adds to one of its outputs ([`crate::trim`]). It drives nothing itself.
    Trim(crate::trim::Trim),
    /// Button → vJoy button: held, inverted or pulses ([`ButtonSetup`]).
    Button {
        setup: ButtonSetup,
        target: VJoyButton,
    },
    /// Hat → vJoy hat, position for position.
    Hat { target: VJoyHat },
    /// Button → a mode switch.
    Switch(Switch),
    /// Button → a keyboard key or combination (`key = "LCtrl+F1"`), with every button behavior.
    Key { setup: ButtonSetup, keys: KeyCombo },
    /// Button → a mouse button or a wheel step, with every button behavior (a wheel step is a click per
    /// press).
    Mouse {
        setup: ButtonSetup,
        button: MouseButton,
    },
    /// Button → a command sent to a game through its add-on, with every button behavior ([`crate::game::command`]):
    /// sent when the output turns on, or on and off. Never on a game's own input.
    Game {
        setup: ButtonSetup,
        command: crate::game::command::GameCommand,
        act: crate::game::value::Act,
    },
    /// Button → runs a macro, once per press or repeated (Q6). The macro is the button's own, or linked to a macro
    /// preset (DESIGN.md "The stack editor", point 9, kept as the LED presets): `steps` a copy of it, mounted at load
    /// ([`crate::macro_preset::mount`]). The repeat is the button's, never the preset's.
    Macro {
        steps: Macro,
        repeat: Option<Repeat>,
        /// Linked to a macro preset, by its ID.
        preset: Option<crate::preset_store::PresetLink>,
        /// Its own copy of a deleted preset, by that preset's name.
        was_preset: Option<String>,
    },
    /// Axis → a zone, a virtual button with its own stack.
    Zone(Zone),
    /// Button → a cycle (DESIGN.md "The cycle"): one row per press, in turn, played on the release; a hold re-arms
    /// row 1. Each row a container of macro steps, a single tap for now ([`crate::cycle::check_rows`]).
    Cycle { rows: Vec<crate::cycle::CycleRow> },
    /// Button → the cockpit's brightness, a step up or down per press, repeated while held (DESIGN.md "Brightness"). It asks
    /// for a step, the app keeps the level: two buttons and the slider never fight.
    Brightness { turn: crate::brightness::Turn },
    /// Button → an axis moved by steps put at a place ([`crate::set_axis`]), once per press. It drives nothing itself.
    SetAxis(crate::set_axis::SetAxis),
    /// Any input → what a device's screen shows ([`crate::screen`]): its value or a text.
    Screen(crate::screen::Screen),
    /// Button → a small macro for LEDs (DESIGN.md "The LED canvas", point 16): `lines` play while on, top to bottom,
    /// each with its own targets (LEDs and groups, any device), waits moving time on; `off` while not on (a
    /// toggle's "Press again"; empty: what's under, G6). Every LED of the action counts from the press (G15).
    /// Never without a target (G14: the last one gone takes the action).
    Led {
        setup: ButtonSetup,
        lines: Vec<LedLine>,
        off: Vec<LedLine>,
        /// Linked to an LED preset (DESIGN.md "The LED canvas", point 16), by its ID as curves are: `lines`, `off`
        /// and the toggle are a copy of it, mounted at load ([`crate::led_preset::mount`]).
        preset: Option<crate::preset_store::PresetLink>,
        /// Its own copy of a deleted preset, by that preset's name (the GUI says so, as for a curve).
        was_preset: Option<String>,
        /// Not a toggle: "On each press", each press plays `lines` from the start, to its end, and
        /// its last look stays until the next one; else "While held", released: what's under (or `off`).
        on_press: bool,
    },
}

/// One line of an LED action: what some LEDs show from now on, or a wait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedLine {
    Show {
        targets: Vec<LedTarget>,
        show: LedState,
    },
    /// A wait (None: this PC's default LED wait). A time only: what follows the game is a light on the game's own state.
    Wait(Option<std::time::Duration>),
}

impl LedLine {
    pub fn targets(&self) -> &[LedTarget] {
        match self {
            LedLine::Show { targets, .. } => targets,
            LedLine::Wait(..) => &[],
        }
    }

    /// With this PC's times filled in: what's worked out to be played.
    pub fn timed(&self, times: &crate::times::Times) -> Self {
        match self {
            Self::Show { targets, show } => Self::Show {
                targets: targets.clone(),
                show: show.timed(times),
            },
            Self::Wait(d) => Self::Wait(Some(times.or(*d, crate::times::TimeOf::LedWait))),
        }
    }
}

impl ActionKind {
    /// The step lists it plays: a macro's steps, a cycle's rows' (not one that sets an axis); none for any other action.
    pub fn step_lists(&self) -> impl Iterator<Item = &Macro> {
        let steps = match self {
            ActionKind::Macro { steps, .. } => Some(steps),
            _ => None,
        };
        let rows: &[crate::cycle::CycleRow] = match self {
            ActionKind::Cycle { rows } => rows,
            _ => &[],
        };
        (steps.into_iter()).chain(rows.iter().filter_map(|r| r.steps()))
    }

    /// An LED action's two lists, or a Screen's light's (its second text's, then its first's); none for any other action.
    pub fn led_lists(&self) -> (&[LedLine], &[LedLine]) {
        match self {
            ActionKind::Led { lines, off, .. } => (lines, off),
            _ => match self.screen() {
                Some(s) => (&s.light.lines, &s.light.off),
                None => (&[], &[]),
            },
        }
    }

    /// [`Self::led_lists`], to change. None: it has none.
    pub fn led_lists_mut(&mut self) -> Option<(&mut Vec<LedLine>, &mut Vec<LedLine>)> {
        match self {
            ActionKind::Led { lines, off, .. } => Some((lines, off)),
            _ => {
                let s = self.screen_mut()?;
                Some((&mut s.light.lines, &mut s.light.off))
            }
        }
    }

    /// Every target its LED lists name (one twice when two lines name it), a Screen's "This key" as the LED it is.
    pub fn led_targets(&self) -> impl Iterator<Item = LedTarget> {
        let light = self.screen().and_then(|s| s.key_light());
        let (lines, off) = self.led_lists();
        (lines.iter().chain(off))
            .flat_map(LedLine::targets)
            .map(move |t| t.on_key(light))
    }

    /// Every look its LED lists show.
    pub fn led_shows(&self) -> impl Iterator<Item = &LedState> {
        let (lines, off) = self.led_lists();
        lines.iter().chain(off).filter_map(|l| match l {
            LedLine::Show { show, .. } => Some(show),
            LedLine::Wait(..) => None,
        })
    }
}

/// An axis zone (DESIGN.md "Zones, as built"): a virtual button, pressed while the axis is in `low ..= high`,
/// in device space (Z2, [`crate::travel`]), with the conditions' hysteresis. It follows its stack's mode, and
/// obeys its axis's stack conditions and its own action's (Z9): a closed gate takes it out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zone {
    pub zone: usize,
    pub low: Travel,
    pub high: Travel,
    /// Its axis reads one-sided even if no axis action says so (an axis used only for zones): how the GUI shows it.
    pub one_sided: bool,
    /// On a game number ([`Control::Number`]): its range in the number's unit (the zone's [`ZoneName::unit`]),
    /// `low` and `high` unused. None on an axis or a game value.
    pub number: Option<NumberRange>,
}

/// A zone on a game number (IDEAS.md "The MSFS add-on, its first step", point 6): in its unit, either end open ("above
/// 250 kt": no high), with a let-go margin of its own or the add-on's default for that number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumberRange {
    pub low: Option<f64>,
    pub high: Option<f64>,
    /// How far past an end the number goes before the zone lets go (5 kt: on at 250, off below 245). None: the add-on's
    /// default for that number ([`crate::game::GameNumber::margin`]), 0 when unknown.
    pub margin: Option<f64>,
}

impl NumberRange {
    /// Neither end typed yet ("no range yet", the zone panel's fresh zone): never on.
    pub const EMPTY: Self = Self {
        low: None,
        high: None,
        margin: None,
    };

    /// Whether the file and the zone panel take it: finite ends, the low one under the high one, a margin of 0 or more.
    /// Both ends empty is a zone with no range yet (never on).
    pub fn is_valid(&self) -> bool {
        let finite = |x: Option<f64>| x.is_none_or(f64::is_finite);
        let ordered = match (self.low, self.high) {
            (Some(l), Some(h)) => l < h,
            _ => true,
        };
        let margin = self.margin.is_none_or(|m| m.is_finite() && m >= 0.0);
        finite(self.low) && finite(self.high) && ordered && margin
    }

    /// No end typed: never on.
    pub fn is_empty(&self) -> bool {
        self.low.is_none() && self.high.is_none()
    }
}

/// The travel along a part of an axis (T1), 0.0 at its low end ..= 1.0 at its high end, from the axis's raw
/// value (device space). A part always rests at its low end, whatever the axis's reading (a view setting):
/// `invert` turns it around (T7).
pub fn part_travel(value: f64, (low, high): (Travel, Travel)) -> f64 {
    let (low, high) = (low.raw(), high.raw());
    if low >= high {
        return 0.0;
    }
    ((value - low) / (high - low)).clamp(0.0, 1.0)
}

/// How zone `i` is read, by stacks and conditions: a button of [`DeviceId::ZONES`].
pub fn zone_input(i: usize) -> InputRef {
    InputRef {
        device: DeviceId::ZONES,
        control: Control::Button(u16::try_from(i + 1).unwrap_or(u16::MAX)),
    }
}

/// What a game's input may hold: what shows (LEDs, screens), a value's or a number's zones, and a mode switch (it changes
/// the user's own setup, it sends nothing). No vJoy, key, mouse or macro: an arbitrary rule, not an engine limit
/// (automation goes in a container under one of the user's own controls, a later step).
pub fn fits_a_game_input(kind: &ActionKind) -> bool {
    matches!(
        kind,
        ActionKind::Led { .. }
            | ActionKind::Screen(_)
            | ActionKind::Zone(_)
            | ActionKind::Switch(_)
    )
}

/// Which zone an input is, if it is one.
pub fn zone_of(input: InputRef) -> Option<usize> {
    match (input.device, input.control) {
        (DeviceId::ZONES, Control::Button(n)) if n > 0 => Some(usize::from(n) - 1),
        _ => None,
    }
}

/// Something in a profile that can't work.
#[derive(Debug, Clone, PartialEq)]
pub enum ProfileError {
    /// An action of one kind on an input of another (e.g. a button action on an axis).
    KindMismatch { stack: usize, action: usize },
    VJoyDeviceOutOfRange {
        stack: usize,
        action: usize,
        device: u8,
    },
    VJoyButtonOutOfRange {
        stack: usize,
        action: usize,
        button: u16,
    },
    VJoyHatOutOfRange {
        stack: usize,
        action: usize,
        hat: u8,
    },
    /// Input button or hat number 0 (they're numbered from 1).
    InputNumberZero { stack: usize },
    /// A mode switch that isn't the stack's last action (DESIGN.md "Action stacks").
    SwitchNotLast { stack: usize, action: usize },
    /// More than one mode switch in a stack.
    TwoSwitches { stack: usize },
    /// The same zone defined twice in one mode.
    ZoneTwice { stack: usize, action: usize },
    /// Macros that start each other in a loop, through the device buttons they press (Q1).
    MacroLoop { chain: String },
    /// An action on a game's input (its own, or a zone of one of its values) that sends something: a game input only
    /// shows.
    SendsFromGame { stack: usize, action: usize },
    /// A condition that can't work. `action` is None for the stack's own conditions.
    Condition {
        stack: usize,
        action: Option<usize>,
        condition: usize,
        problem: ConditionProblem,
    },
}

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Stack and action positions are shown from 1, like everything else the user sees.
        match *self {
            Self::KindMismatch { stack, action } => write!(
                f,
                "stack {}, action {}: action kind doesn't match the input (axis, button or hat)",
                stack + 1,
                action + 1
            ),
            Self::VJoyDeviceOutOfRange {
                stack,
                action,
                device,
            } => write!(
                f,
                "stack {}, action {}: vJoy device {device} doesn't exist (1 to {})",
                stack + 1,
                action + 1,
                VJoyId::MAX
            ),
            Self::VJoyButtonOutOfRange {
                stack,
                action,
                button,
            } => write!(
                f,
                "stack {}, action {}: vJoy button {button} doesn't exist (1 to {VJOY_MAX_BUTTONS})",
                stack + 1,
                action + 1
            ),
            Self::VJoyHatOutOfRange { stack, action, hat } => write!(
                f,
                "stack {}, action {}: vJoy hat {hat} doesn't exist (1 to {VJOY_MAX_HATS})",
                stack + 1,
                action + 1
            ),
            Self::SendsFromGame { stack, action } => write!(
                f,
                "stack {}, action {}: a game input sends nothing (an LED, a zone or a mode switch only)",
                stack + 1,
                action + 1
            ),
            Self::SwitchNotLast { stack, action } => write!(
                f,
                "stack {}, action {}: a mode switch must be the last action of its stack",
                stack + 1,
                action + 1
            ),
            Self::TwoSwitches { stack } => {
                write!(f, "stack {}: one mode switch per stack at most", stack + 1)
            }
            Self::MacroLoop { ref chain } => write!(
                f,
                "macros in a loop: {chain} (a macro pressing a device button whose stack starts it again, in \n                 any mode): every chain must end"
            ),
            Self::ZoneTwice { stack, action } => write!(
                f,
                "stack {}, action {}: this zone is already defined in this mode",
                stack + 1,
                action + 1
            ),
            Self::InputNumberZero { stack } => {
                write!(
                    f,
                    "stack {}: buttons and hats are numbered from 1",
                    stack + 1
                )
            }
            Self::Condition {
                stack,
                action,
                condition,
                problem,
            } => {
                write!(f, "stack {}", stack + 1)?;
                if let Some(a) = action {
                    write!(f, ", action {}", a + 1)?;
                }
                let why = match problem {
                    ConditionProblem::WrongInput => {
                        "a condition reads a button, a hat (with `direction`) or a zone, never an axis or a merge (read through its zones)"
                    }
                    ConditionProblem::NumberZero => "buttons and hats are numbered from 1",
                };
                write!(f, ", condition {}: {why}", condition + 1)
            }
        }
    }
}

impl std::error::Error for ProfileError {}

impl Profile {
    /// Every key or combination the profile sends, from its actions and its macros.
    pub fn key_combos(&self) -> Vec<KeyCombo> {
        let from_actions =
            self.stacks
                .iter()
                .flat_map(|s| &s.actions)
                .filter_map(|a| match &a.kind {
                    ActionKind::Key { keys, .. } => Some(keys.clone()),
                    _ => None,
                });
        let from_macros = self
            .macros()
            .flat_map(Macro::targets)
            .filter_map(|t| match t {
                crate::macros::Target::Key(k) => Some(k.clone()),
                _ => None,
            });
        from_actions.chain(from_macros).collect()
    }

    /// The LEDs a target sets: the LED itself, or its group's (none for a group that isn't there). No copy:
    /// the evaluator asks on every update. None for "All LEDs", which a profile never holds (refused at load), and for
    /// "This key", which only its Screen knows ([`LedTarget::on_key`]).
    pub fn target_leds<'a>(&'a self, target: &'a LedTarget) -> Option<(DeviceId, &'a [LedId])> {
        match target {
            LedTarget::Led(l) => Some((l.device, std::slice::from_ref(&l.led))),
            LedTarget::Group { device, id } => Some((
                *device,
                self.led_group(*device, *id)
                    .map_or(&[][..], |g| g.leds.as_slice()),
            )),
            LedTarget::All | LedTarget::ThisKey(_) => None,
        }
    }

    /// [`Profile::target_leds`] one LED at a time.
    fn target_list(&self, target: LedTarget) -> impl Iterator<Item = DeviceLed> + '_ {
        let (one, group) = match target {
            LedTarget::Led(led) => (Some(led), None),
            LedTarget::Group { device, id } => (None, self.led_group(device, id)),
            LedTarget::All | LedTarget::ThisKey(_) => (None, None),
        };
        let device = |g: &LedGroup| g.device;
        one.into_iter().chain(group.into_iter().flat_map(move |g| {
            let device = device(g);
            g.leds.iter().map(move |&led| DeviceLed { device, led })
        }))
    }

    /// Every LED a list of targets sets, a group's one by one, in the list's order (an LED twice when it's there on
    /// its own and through its group).
    pub fn list_leds<'a, T: std::borrow::Borrow<LedTarget>>(
        &'a self,
        targets: impl IntoIterator<Item = T> + 'a,
    ) -> impl Iterator<Item = DeviceLed> + 'a {
        (targets.into_iter()).flat_map(|t| self.target_list(*t.borrow()))
    }

    /// The light on the input itself: a Loupedeck's round button's or touch key's. None: a stick's button, an axis, a zone.
    pub fn own_light(&self, input: InputRef) -> Option<DeviceLed> {
        let Control::Button(n) = input.control else {
            return None;
        };
        let led = crate::led::LoupedeckLed::of_button(n)?;
        (self.lit_buttons.contains(&input.device)).then_some(DeviceLed {
            device: input.device,
            led: crate::led::LedId::Loupedeck(led),
        })
    }

    /// "This key" in an action on `input`: the key a Screen shows on, else the input's own light (EDGE_CASES G29).
    pub fn this_key(&self, input: InputRef, action: &ActionKind) -> Option<DeviceLed> {
        match action.screen() {
            Some(s) => s.key_light(),
            None => self.own_light(input),
        }
    }

    /// Whether a target sets this LED.
    pub fn target_covers(&self, target: &LedTarget, led: DeviceLed) -> bool {
        self.target_leds(target)
            .is_some_and(|(device, leds)| device == led.device && leds.contains(&led.led))
    }

    /// A group of a device, by its hidden ID.
    pub fn led_group(&self, device: DeviceId, id: ItemId) -> Option<&LedGroup> {
        self.led_groups
            .iter()
            .find(|g| g.device == device && g.id == id)
    }

    /// The group an LED is in, if any.
    pub fn group_of(&self, led: DeviceLed) -> Option<&LedGroup> {
        self.led_groups
            .iter()
            .find(|g| g.device == led.device && g.leds.contains(&led.led))
    }

    /// Every device LED the profile drives: its actions' and its modes', a group's LEDs one by one.
    pub fn leds(&self) -> std::collections::BTreeSet<DeviceLed> {
        self.stacks
            .iter()
            .flat_map(Stack::led_targets)
            .chain(self.mode_leds.iter().map(|m| m.target))
            .flat_map(|t| self.target_list(t))
            .collect()
    }

    /// LEDs with nothing to fall back to (G6): an action drives them, none of their actions has an `off`
    /// color, their stack's mode (and its parents, the profile's own colors included) doesn't paint them,
    /// and their device's baseline doesn't list them. They go off on release. One line each.
    pub fn led_warnings(&self, bindings: &crate::bindings::Bindings) -> Vec<String> {
        // Covered: an action has an `off` color, or its stack's mode (or one of its parents) paints the LED.
        let mut has_off: std::collections::BTreeMap<DeviceLed, bool> = Default::default();
        for stack in &self.stacks {
            let painted = |led: DeviceLed| {
                let mut painted = false;
                let mut mode = Some(stack.mode);
                // One step more than the tree's depth: a config sits outside it, its parent the default mode.
                for _ in 0..=self.modes.len() + 1 {
                    let Some(m) = mode else { break };
                    painted |= self
                        .mode_leds
                        .iter()
                        .any(|l| l.mode == m && self.target_covers(&l.target, led));
                    mode = self.mode_parent(m);
                }
                painted
            };
            for action in &stack.actions {
                if let ActionKind::Led { lines, off, .. } = &action.kind {
                    // An LED its `off` lines name has something to fall back to.
                    let offs: std::collections::BTreeSet<DeviceLed> = self
                        .list_leds(off.iter().flat_map(LedLine::targets))
                        .collect();
                    for led in self.list_leds(lines.iter().flat_map(LedLine::targets)) {
                        *has_off.entry(led).or_default() |= offs.contains(&led) || painted(led);
                    }
                }
            }
            // A light has no `off` list (DESIGN.md "A condition's light"): false, what's under.
            for led in self.list_leds(stack.lights().flatten().flat_map(LedLine::targets)) {
                *has_off.entry(led).or_default() |= painted(led);
            }
        }
        has_off
            .into_iter()
            // A key's part let go isn't dark: its number is black or white again, its frame gone.
            .filter(|&(led, off)| !off && !led.led.is_part())
            .filter_map(|(target, _)| {
                let binding = bindings.get(target.device);
                let in_profile = self
                    .mode_leds
                    .iter()
                    .any(|m| m.mode == ModeId::DEFAULT && self.target_covers(&m.target, target));
                if in_profile || binding.is_some_and(|b| b.baseline().contains_key(&target.led)) {
                    return None;
                }
                let device = binding.map_or_else(|| target.device.to_string(), |b| b.label.clone());
                Some(format!(
                    "LED {} of {device}: no baseline color and no `off` color, it goes off when released \
                     (`sidestick led baseline` sets one)",
                    target.led
                ))
            })
            .collect()
    }

    /// Whether any input of a profile device does something: an action of any kind, keys too (the onboarding's "mapped"
    /// tip; DESIGN.md "The doctor", point 5).
    pub fn maps_anything(&self) -> bool {
        (self.stacks.iter()).any(|s| s.input.device.is_physical() && !s.actions.is_empty())
    }

    /// Whether the profile sends keys or mouse buttons (actions or macros).
    pub fn uses_keyboard(&self) -> bool {
        let actions = self
            .stacks
            .iter()
            .flat_map(|s| &s.actions)
            .any(|a| matches!(a.kind, ActionKind::Key { .. } | ActionKind::Mouse { .. }));
        let macros = self.macros().flat_map(Macro::targets).any(|t| {
            matches!(
                t,
                crate::macros::Target::Key(_) | crate::macros::Target::Mouse(_)
            )
        });
        actions || macros
    }

    /// The input a zone is on (its axis, or a game's value), by the zone's own. None: not a zone, or on nothing any more.
    pub fn zone_on(&self, zone: InputRef) -> Option<InputRef> {
        let z = zone_of(zone)?;
        let on = |a: &Action| matches!(&a.kind, ActionKind::Zone(zone) if zone.zone == z);
        (self.stacks.iter())
            .find(|s| s.actions.iter().any(on))
            .map(|s| s.input)
    }

    /// Whether an input comes from a game: a game device's own, or a zone of one of its values (the hull's
    /// "under 25 %": its stack is the game's too). Its stack only shows ([`fits_a_game_input`]).
    pub fn from_game(&self, input: InputRef) -> bool {
        if input.device.is_game() {
            return true;
        }
        let Some(z) = zone_of(input) else {
            return false;
        };
        (self.stacks.iter()).any(|s| {
            s.input.device.is_game()
                && (s.actions.iter())
                    .any(|a| matches!(&a.kind, ActionKind::Zone(zone) if zone.zone == z))
        })
    }

    /// A game device's input, by name: its game and what it reads. None for any other input.
    pub fn game_name(
        &self,
        input: InputRef,
    ) -> Option<(&crate::game::GameInputs, crate::game::GameInput<'_>)> {
        if !input.device.is_game() {
            return None;
        }
        let game = self.games.iter().find(|g| g.device == input.device)?;
        Some((game, game.name_of(input.control)?))
    }

    /// Whether the profile reads a name of the user's of a game ("Type a name"): a stack, a condition, a merge or a game
    /// state reading it, or one of its words.
    pub fn reads_typed(&self, signature: &str, name: &str) -> bool {
        let Some(game) = self.games.iter().find(|g| g.signature == signature) else {
            return false;
        };
        (self.game_reads().into_iter())
            .filter(|i| i.device == game.device)
            .any(|i| match game.name_of(i.control) {
                Some(crate::game::GameInput::Value(n) | crate::game::GameInput::Number(n)) => {
                    n == name
                }
                Some(crate::game::GameInput::State { state, .. }) => state == name,
                None => false,
            })
    }

    /// A name of the user's renamed or edited on this PC, in this profile ([`crate::game::GameInputs::rename_typed`]):
    /// whatever reads it follows. Whether the profile reads it: only then is it changed (and saved); one that doesn't
    /// is read again with this PC's names. Refused, nothing changed: see [`crate::game::TypedClash`].
    pub fn rename_typed(
        &mut self,
        signature: &str,
        old: &str,
        new: &crate::game::typed::TypedName,
        words: &[(String, String)],
    ) -> Result<bool, crate::game::TypedClash> {
        // The profile carries its own copy of the new name (a shared profile's, this PC lacking it): refused even when it
        // doesn't read the old one, else this PC's definition would silently win there.
        let copy = (self.games.iter())
            .filter(|g| g.signature == signature)
            .any(|g| g.typed(&new.name).is_some_and(|t| !t.here));
        if new.name != old && copy {
            return Err(crate::game::TypedClash::Name);
        }
        // A command of the user's: every button sending it follows (it reads nothing). By its name, case aside.
        if self.sends_typed(signature, old) {
            let sent = |name: &str| name.eq_ignore_ascii_case(old);
            for a in self.stacks.iter_mut().flat_map(|s| &mut s.actions) {
                if let ActionKind::Game { command, .. } = &mut a.kind
                    && command.typed
                    && command.game == signature
                    && sent(&command.name)
                {
                    command.name.clone_from(&new.name);
                }
                // A macro step (a button's own or a mounted preset's copy) or a cycle row sending it.
                let mut follow = |t: &mut crate::macros::Target| {
                    if let crate::macros::Target::Game(command, _) = t
                        && command.typed
                        && command.game == signature
                        && sent(&command.name)
                    {
                        command.name.clone_from(&new.name);
                    }
                };
                match &mut a.kind {
                    ActionKind::Macro { steps, .. } => steps.edit_targets(&mut follow),
                    ActionKind::Cycle { rows } => {
                        for steps in rows.iter_mut().filter_map(|r| r.steps_mut()) {
                            steps.edit_targets(&mut follow);
                        }
                    }
                    _ => {}
                }
            }
            if let Some(game) = self.games.iter_mut().find(|g| g.signature == signature) {
                // As this profile spells it.
                let known = game.typed.iter().find(|t| sent(&t.def.name));
                let known = known.map_or(old.to_string(), |t| t.def.name.clone());
                game.rename_typed(&known, new, words, |_| false)?;
            }
            return Ok(true);
        }
        if !self.reads_typed(signature, old) {
            return Ok(false);
        }
        let reads = self.game_reads();
        let Some(game) = self.games.iter_mut().find(|g| g.signature == signature) else {
            return Ok(false);
        };
        let device = game.device;
        game.rename_typed(old, new, words, |control| {
            reads.contains(&InputRef { device, control })
        })?;
        // A wait linked to it reads it by name (IDEAS.md "The waits on the game"): it follows, its word too.
        self.edit_waits(|u| {
            if let crate::macros::UntilReads::State { game, state, is } = &mut u.reads
                && game == signature
                && state == old
            {
                state.clone_from(&new.name);
                if let Some((_, to)) = words.iter().find(|(from, _)| from == is) {
                    is.clone_from(to);
                }
            }
        });
        Ok(true)
    }

    /// The devices in the profile: listed in `[[device]]` or with stacks of their own. A device only read from
    /// elsewhere (a condition, a merge, an LED) isn't: it was removed, or never added ([`crate::park`]).
    pub fn members(&self) -> std::collections::BTreeSet<DeviceId> {
        let stacks = self.stacks.iter().map(|s| s.input.device);
        let listed = self.device_list.iter().map(|d| d.id);
        stacks.chain(listed).filter(|d| d.is_physical()).collect()
    }

    /// The devices of `before` ([`Self::members`] before an edit) whose last own mapping it took, still read by a merge, a stepped
    /// axis, a saturation or a trim, stay in the profile: without them those would stop in silence. Not for a device removed on
    /// purpose ([`crate::park`]).
    pub(crate) fn keep_read_devices(&mut self, before: &std::collections::BTreeSet<DeviceId>) {
        let members = self.members();
        for &id in before.difference(&members) {
            let merged = self.merges.iter().flat_map(|m| m.from);
            let stepping = self.stepped.iter().flat_map(|s| s.buttons());
            let moving = self.movers();
            if merged.chain(stepping).chain(moving).any(|i| i.device == id) {
                self.device_list.push(ProfileDevice {
                    id,
                    optional: false,
                    mapped_by_hand: false,
                });
            }
        }
    }

    /// The add-ons (game devices) in the profile: **as a device is** (EDGE_CASES P22): listed in
    /// `[[game]]` (added with its card's ⊕) or with stacks of its own, sent to or not. Only these are started, read and
    /// sent to; one sent a command or read by a condition without being in is away ([`Self::addons_away`]). Kept apart
    /// from [`Self::members`] and [`Self::devices`], which stay physical (pre-map, bindings, HidHide, the missing
    /// block at Switch on): an add-on never blocks Switch on (IDEAS.md "Step 1, PR 3", points 5 and 10).
    pub fn addons(&self) -> std::collections::BTreeSet<DeviceId> {
        let listed = self.device_list.iter().map(|d| d.id);
        let own = self.stacks.iter().map(|s| s.input.device);
        listed.chain(own).filter(|d| d.is_game()).collect()
    }

    /// Whether `device`, an add-on, is in the profile ([`Self::addons`]), with no allocation: the engine asks it every step.
    pub fn has_addon(&self, device: DeviceId) -> bool {
        self.device_list.iter().any(|d| d.id == device)
            || self.stacks.iter().any(|s| s.input.device == device)
    }

    /// The add-ons the profile sends to or reads without having them in (P22: removed from it, or never added; a build
    /// 11 profile sent to one without adding it): nothing goes to them nor comes from them, as for a device not in the
    /// profile (its commands and game axes send nothing, its states read as off), each place a finding.
    pub fn addons_away(&self) -> std::collections::BTreeSet<DeviceId> {
        let members = self.addons();
        let read = (self.game_reads().into_iter()).map(|i| i.device);
        (self.command_games().chain(read))
            .filter(|d| d.is_game() && !members.contains(d))
            .collect()
    }

    /// Whether one of its buttons sends `name`, a command of the user's, to the add-on `game` (its signature), case aside. Not
    /// a value of their own ([`crate::game::own`]): the same name may be read too, and each goes its own way.
    pub fn sends_typed(&self, game: &str, name: &str) -> bool {
        if (self.games.iter()).any(|g| g.signature == game && g.own(name).is_some()) {
            return false;
        }
        let event = crate::game::controls::ControlId::event(name);
        (self.stacks.iter().flat_map(|s| &s.actions)).any(|a| action_sends(&a.kind, game, &event))
    }

    /// Whether the profile's file carries a copy of `def`, a command of `game`'s: one it sends by its name (another PC may
    /// lack it), or by the add-on's old key when this PC's way of acting isn't the add-on's: removed from the catalogue
    /// here, its buttons go on acting so.
    pub fn carries_command(
        &self,
        game: &crate::game::GameInputs,
        def: &crate::game::typed::TypedName,
    ) -> bool {
        self.sends_typed(&game.signature, &def.name)
            || game.changed_key(def).is_some_and(|key| {
                let by_key = crate::game::controls::ControlId::key(key);
                !self.control_uses(&game.signature, &by_key).is_empty()
            })
    }

    /// Every game command it sends and how it acts, once each: what a change of this PC's catalogue may change under it.
    pub fn sent_marks(
        &self,
    ) -> std::collections::BTreeMap<crate::game::command::GameCommand, crate::game::addon::Mark>
    {
        let actions = (self.stacks.iter().flat_map(|s| &s.actions)).filter_map(|a| match &a.kind {
            ActionKind::Game { command, .. } => Some(command),
            _ => None,
        });
        let steps = (self.macros().flat_map(Macro::targets)).filter_map(|t| match t {
            crate::macros::Target::Game(command, _) => Some(command),
            _ => None,
        });
        (actions.chain(steps))
            .map(|c| (c.clone(), self.mark_of(c)))
            .collect()
    }

    /// The user's own values it uses, with their settings here: what a change of this PC's may change under it, as
    /// [`Self::sent_marks`].
    pub fn own_settings(&self) -> Vec<(String, crate::game::own::UserValue)> {
        (self.games.iter())
            .flat_map(|g| self.own_used(g).map(|v| (g.signature.clone(), v.clone())))
            .collect()
    }

    /// The inputs using a control of `game`'s (its signature), each once, in the stacks' order: a button's action, a zone's,
    /// a macro's step, a cycle's row, an axis's (the controls catalogue's remove question: "A320 · Throttle, button 12").
    pub fn control_uses(
        &self,
        game: &str,
        control: &crate::game::controls::ControlId,
    ) -> Vec<InputRef> {
        let mut uses = Vec::new();
        for s in &self.stacks {
            if !uses.contains(&s.input)
                && s.actions
                    .iter()
                    .any(|a| action_sends(&a.kind, game, control))
            {
                uses.push(s.input);
            }
        }
        uses
    }

    /// `command` as the one control it is ([`crate::game::GameInputs::one_control`]). An add-on not in the profile's games: itself.
    pub fn one_control(
        &self,
        command: &crate::game::command::GameCommand,
    ) -> crate::game::command::GameCommand {
        (self.games.iter())
            .find(|g| g.signature == command.game)
            .map_or_else(|| command.clone(), |g| g.one_control(command))
    }

    /// `axis` as the one it is ([`crate::game::GameInputs::one_axis`]). An add-on not in the profile's games: itself.
    pub fn one_axis(
        &self,
        axis: &crate::game::command::GameAxis,
    ) -> crate::game::command::GameAxis {
        (self.games.iter())
            .find(|g| g.signature == axis.game)
            .map_or_else(|| axis.clone(), |g| g.one_axis(axis))
    }

    /// The value `command` is here ([`crate::game::GameInputs::value_of`]).
    pub fn value_of(
        &self,
        command: &crate::game::command::GameCommand,
    ) -> Option<&crate::game::value::ValueCommand> {
        (self.games.iter().find(|g| g.signature == command.game))?.value_of(command)
    }

    /// The user's own values of `game`'s it uses, a button's or an axis's: what its file carries a copy of.
    pub fn own_used<'a>(
        &'a self,
        game: &'a crate::game::GameInputs,
    ) -> impl Iterator<Item = &'a crate::game::own::UserValue> {
        (game.own.iter())
            .filter(|o| !o.theirs)
            .map(|o| &o.def)
            .filter(|v| {
                let id = crate::game::controls::ControlId::own(&v.name);
                !self.control_uses(&game.signature, &id).is_empty()
            })
    }

    /// Whose numbers this profile has, for a value of the user's own (this PC's) that the add-on measured since: raw when it
    /// carries its copy or doesn't use it yet; the add-on's when it uses it without a copy, the user's own then left out
    /// here (IDEAS.md "The user's own values", the review's point 1). Once, as its file is read.
    pub(crate) fn settle_values(&mut self) {
        let theirs: Vec<Vec<bool>> = (self.games.iter())
            .map(|g| {
                let ours = |o: &crate::game::own::OwnValue| {
                    let v = (g.value_commands.iter()).find(|v| v.is_named(&o.def.name));
                    v.is_some_and(|v| {
                        let id = crate::game::controls::ControlId::value(v);
                        !self.control_uses(&g.signature, &id).is_empty()
                    })
                };
                (g.own.iter()).map(|o| !o.carried && ours(o)).collect()
            })
            .collect();
        for (g, theirs) in self.games.iter_mut().zip(theirs) {
            for (o, theirs) in g.own.iter_mut().zip(theirs) {
                o.theirs = theirs;
            }
        }
    }

    /// The value `axis` drives, if it is one's ([`crate::game::GameInputs::axis_value`]).
    pub fn axis_value(
        &self,
        axis: &crate::game::command::GameAxis,
    ) -> Option<&crate::game::value::ValueCommand> {
        (self.games.iter().find(|g| g.signature == axis.game))?.axis_value(axis)
    }

    /// Whether `axis` drives nothing: a value that's a button's only.
    pub fn axis_refused(&self, axis: &crate::game::command::GameAxis) -> bool {
        self.axis_value(axis).is_some_and(|v| !v.takes_axis())
    }

    /// What sends nothing because its number is missing, not taken or not offered, or its value is no axis's: each action
    /// (stack, action), once, with why; a macro's step's or a cycle row's too. A finding: the profile runs, its line orange. Empty for an add-on not in
    /// the profile or not on this PC, which says so itself.
    pub fn value_problems(&self) -> Vec<(usize, usize, crate::game::value::ValueProblem)> {
        use crate::game::value::play;
        let problem = |command: &crate::game::command::GameCommand, act| {
            let known = (self.games.iter()).any(|g| g.signature == command.game);
            known
                .then(|| play(self.value_of(command), act).err())
                .flatten()
        };
        let mut found = Vec::new();
        for (s, stack) in self.stacks.iter().enumerate() {
            for (a, action) in stack.actions.iter().enumerate() {
                let first = match &action.kind {
                    ActionKind::Game { command, act, .. } => problem(command, *act),
                    ActionKind::Axis {
                        target: AxisTarget::Game(g),
                        ..
                    } => self
                        .axis_refused(g)
                        .then_some(crate::game::value::ValueProblem::NotAnAxis),
                    kind => (kind.step_lists().flat_map(Macro::targets)).find_map(|t| match t {
                        crate::macros::Target::Game(command, act) => {
                            problem(command, (*act).into())
                        }
                        _ => None,
                    }),
                };
                found.extend(first.map(|why| (s, a, why)));
            }
        }
        found
    }

    /// How `command` behaves (its add-on's list or a typed command's own mark, read live: K14). An add-on not in the profile's
    /// games: a one-shot.
    pub fn mark_of(&self, command: &crate::game::command::GameCommand) -> crate::game::addon::Mark {
        (self.games.iter())
            .find(|g| g.signature == command.game)
            .map(|g| g.mark_of(command))
            .unwrap_or_default()
    }

    /// The add-ons its game commands and game axes go to (output to the game).
    pub fn command_games(&self) -> impl Iterator<Item = DeviceId> + '_ {
        (self.stacks.iter().flat_map(|s| &s.actions))
            .filter_map(|a| match &a.kind {
                ActionKind::Game { command, .. } => Some(DeviceId::game(&command.game)),
                ActionKind::Axis {
                    target: AxisTarget::Game(g),
                    ..
                } => Some(DeviceId::game(&g.game)),
                _ => None,
            })
            .chain(
                self.macros()
                    .flat_map(Macro::targets)
                    .filter_map(|t| match t {
                        crate::macros::Target::Game(command, _) => {
                            Some(DeviceId::game(&command.game))
                        }
                        _ => None,
                    }),
            )
    }

    /// A number zone's let-go margin on `input` (a game number): the zone's own, else the add-on's default for that
    /// number, else 0. None when the zone is never on: its unit isn't the number's (typed in knots, the add-on's list now
    /// says another: Z13, [`Self::wrong_unit`]), or no range is typed yet. Worked out at a load, a switch or an edit
    /// ([`crate::eval::Evaluator`]'s prepare), never per step; the GUI asks it too.
    pub fn number_margin(&self, input: InputRef, zone: &Zone) -> Option<f64> {
        let range = zone.number?;
        if range.is_empty() || self.wrong_unit(input, zone).is_some() {
            return None;
        }
        let number = (self.games.iter())
            .find(|g| g.device == input.device)
            .and_then(|g| g.number_of(input.control));
        Some(
            range
                .margin
                .or(number.and_then(|n| n.margin))
                .unwrap_or(0.0),
        )
    }

    /// A number zone on `input` typed in a unit its add-on's list no longer says (Z13): the unit the list says now ("Use
    /// km/h"). None when the units match, or nothing says one (no add-on's list here: not checked).
    pub fn wrong_unit(&self, input: InputRef, zone: &Zone) -> Option<&str> {
        zone.number?;
        let expected = (self.games.iter())
            .find(|g| g.device == input.device)
            .and_then(|g| g.number_of(input.control))
            .and_then(|n| n.unit.as_deref())?;
        let unit = self.zones.get(zone.zone).and_then(|z| z.unit.as_deref())?;
        (expected != unit).then_some(expected)
    }

    /// The game inputs the profile reads: its stacks', its merges' sources', its conditions', its cycles' tags and its
    /// game states' configs', sorted, each once.
    /// Its games number more (each add-on's whole list, seeded: the GUI's numbers and the engine's are one); only
    /// these are fed ([`crate::game::link::GameLink::feed`]). Worked out at a load, a switch or an edit, never per
    /// step.
    pub fn game_reads(&self) -> Vec<InputRef> {
        let stacks = self.stacks.iter().map(|s| s.input);
        let merges = self.merges.iter().flat_map(|m| m.from);
        let conditions = self.conditions().filter_map(|(_, c)| c.input.input());
        // A shared condition's own list (its linked actions hold copies, but it's written on its own too).
        let shared = (self.shared.iter())
            .flat_map(|s| s.when.list.iter())
            .filter_map(|c| c.input.input());
        let conditions = conditions.chain(shared);
        // What picks a game state's config, read even when no stack reads it.
        let game_states = self
            .game_states
            .iter()
            .flat_map(|g| g.used_for.iter().flatten().copied());
        // A cycle synced to the game (step 5): the states its rows set.
        let cycles = (self.stacks.iter())
            .flat_map(|s| &s.actions)
            .filter_map(|a| match &a.kind {
                ActionKind::Cycle { rows } => Some(rows.iter().filter_map(|r| r.sets)),
                _ => None,
            })
            .flatten();
        // A wait linked to the game (IDEAS.md "The waits on the game", the first review's point 4): what it waits for is
        // fed too.
        let waits = self.wait_reads();
        let reads: std::collections::BTreeSet<InputRef> = stacks
            .chain(merges)
            .chain(conditions)
            .chain(game_states)
            .chain(cycles)
            .chain(waits)
            .filter(|i| i.device.is_game())
            .collect();
        reads.into_iter().collect()
    }

    /// The physical devices the profile reads: its stacks', its merges' and stepped axes' sources, what moves its
    /// saturations or trims and its conditions'.
    pub fn devices(&self) -> std::collections::BTreeSet<DeviceId> {
        let stacks = self.stacks.iter().map(|s| s.input.device);
        let listed = self.device_list.iter().map(|d| d.id);
        let merges = self.merges.iter().flat_map(|m| m.from).map(|i| i.device);
        let stepped = (self.stepped.iter()).flat_map(|a| a.buttons().map(|b| b.device));
        let movers = self.movers().map(|i| i.device);
        let conditions = self
            .conditions()
            .filter_map(|(_, c)| c.input.input())
            .map(|i| i.device);
        stacks
            .chain(listed)
            .chain(merges)
            .chain(stepped)
            .chain(movers)
            .chain(conditions)
            .filter(|d| d.is_physical())
            .collect()
    }

    /// The vJoy buttons the macros press.
    /// Every macro, in its action (a button's own or a preset's mounted copy) and every cycle's row (its steps): all
    /// that presses targets through steps, for the neutral outputs, the keys and the vJoy buttons used.
    pub fn macros(&self) -> impl Iterator<Item = &Macro> {
        self.stacks
            .iter()
            .flat_map(|s| &s.actions)
            .flat_map(|a| a.kind.step_lists())
    }

    pub fn macro_vjoy_buttons(&self) -> impl Iterator<Item = VJoyButton> + '_ {
        self.macros()
            .flat_map(Macro::targets)
            .filter_map(|t| match t {
                crate::macros::Target::VJoy(b) => Some(*b),
                _ => None,
            })
    }

    /// How each axis reads ([`Reading`]): how the GUI shows places on it.
    pub fn reading(&self, input: InputRef) -> Reading {
        self.one_sided_axes().get(&input).copied()
    }

    /// The axes that read one-sided, each with whether it rests at the high stop: every axis action on them is
    /// one-sided (at least one; resting high when they're all inverted), or, on an axis with no axis action, one
    /// of its zones says so (resting low, Z2). Exact once presets are mounted. Only a view: places are stored in
    /// device space ([`crate::travel`]).
    pub fn one_sided_axes(&self) -> std::collections::HashMap<InputRef, bool> {
        let mut seen: std::collections::HashMap<InputRef, (bool, bool)> = Default::default();
        let mut inverted: std::collections::HashMap<InputRef, bool> = Default::default();
        let mut forced = std::collections::HashSet::new();
        for stack in &self.stacks {
            for action in &stack.actions {
                match &action.kind {
                    ActionKind::Axis { setup, .. } => {
                        let (one, centered) = seen.entry(stack.input).or_default();
                        if setup.range == AxisRange::OneSided {
                            *one = true;
                            *inverted.entry(stack.input).or_insert(true) &= setup.invert;
                        } else {
                            *centered = true;
                        }
                    }
                    ActionKind::Zone(z) if z.one_sided => {
                        forced.insert(stack.input);
                    }
                    _ => {}
                }
            }
        }
        let mut out: std::collections::HashMap<InputRef, bool> = seen
            .iter()
            .filter(|&(_, &(one, centered))| one && !centered)
            .map(|(input, _)| (*input, inverted.get(input).copied().unwrap_or(false)))
            .collect();
        for input in forced.into_iter().filter(|i| !seen.contains_key(i)) {
            out.insert(input, false);
        }
        out
    }

    /// How a merge's sources rest when their own stacks don't say (`Some(true)`: at the high stop): at the low one when the
    /// merge says one-sided, else by what the merge drives. **A game axis resting at its low end (a throttle) counts its
    /// levers from there** (T12): from the middle, a lever parked near idle holds the other until that one
    /// passes the opposite side, then jumps. Its action inverted: levers that rest high. None: centered, or both sources
    /// say it themselves (an axis moved by steps says nothing of it, T13). Worked out at load, never per step.
    pub fn merge_rest(&self, i: usize) -> Reading {
        let m = &self.merges[i];
        if m.one_sided {
            return Some(false);
        }
        if m.how == MergeHow::CenterSplit {
            return None;
        }
        let input = merge_input(i);
        let mut high = None;
        for a in (self.stacks.iter().filter(|s| s.input == input)).flat_map(|s| &s.actions) {
            // A part of the travel (a split) says nothing of its rest.
            if let ActionKind::Axis {
                setup,
                target: AxisTarget::Game(g),
            } = &a.kind
                && a.part.is_none()
                && (self.games.iter()).any(|x| x.signature == g.game && x.rests_low(&x.one_axis(g)))
            {
                high = Some(high.unwrap_or(true) && setup.invert);
            }
        }
        high.filter(|_| {
            let says = self.one_sided_axes();
            !(m.from.iter())
                .all(|f| says.contains_key(f) && crate::stepped::stepped_of(*f).is_none())
        })
    }

    /// Whether merge `i` rests at one end: it says so, what it drives does, or its sources do. For the profile's summary.
    pub fn merge_one_sided(&self, i: usize) -> bool {
        self.merge_rest(i).is_some()
            || Self::rest_together(self.merges[i].from, |i| self.reading(i).is_some())
    }

    /// Whether a merge's sources all rest at one end, by `rests`: an axis moved by steps has no say (T13), unless there's
    /// nothing else.
    pub(crate) fn rest_together(from: [InputRef; 2], rests: impl Fn(InputRef) -> bool) -> bool {
        let knob = |i: &InputRef| crate::stepped::stepped_of(*i).is_some();
        let all_knobs = from.iter().all(knob);
        (from.iter())
            .filter(|i| all_knobs || !knob(i))
            .all(|i| rests(*i))
    }

    /// The vJoy devices this device drives (in every mode): a home card's "vJoy 1, 2". Through its own stacks, the
    /// merges it's part of, the axes it steps and the zones those define (a merged axis's zones too): a device whose only job is a merge
    /// still drives the merge's vJoy.
    pub fn vjoy_of(&self, device: DeviceId) -> std::collections::BTreeSet<VJoyId> {
        let mut via = self.made_from(device);
        let drives =
            |input: InputRef, via: &[InputRef]| input.device == device || via.contains(&input);
        // The zones its stacks define, then theirs, until nothing new.
        loop {
            let zones: Vec<InputRef> = self
                .stacks
                .iter()
                .filter(|s| drives(s.input, &via))
                .flat_map(|s| &s.actions)
                .filter_map(|a| match &a.kind {
                    ActionKind::Zone(z) => Some(zone_input(z.zone)),
                    _ => None,
                })
                .filter(|z| !via.contains(z))
                .collect();
            if zones.is_empty() {
                break;
            }
            via.extend(zones);
        }
        self.stacks
            .iter()
            .filter(|s| drives(s.input, &via))
            .flat_map(|s| &s.actions)
            .filter_map(|a| match &a.kind {
                ActionKind::Axis { target, .. } => target.vjoy_device(),
                ActionKind::Button { target, .. } => Some(target.device),
                ActionKind::Hat { target } => Some(target.device),
                _ => None,
            })
            .collect()
    }

    /// Whether the profile marks this device optional (`[[device]]`, `optional = true`).
    pub fn is_optional(&self, id: DeviceId) -> bool {
        self.device_list.iter().any(|d| d.id == id && d.optional)
    }

    /// The device card's "Optional" tick (DESIGN.md "GUI" use case 1, go / no-go (d)): `optional` on
    /// its `[[device]]` entry, one added if it had none (a device used through its stacks only).
    pub fn set_optional(&mut self, id: DeviceId, optional: bool) {
        match self.device_list.iter_mut().find(|d| d.id == id) {
            Some(d) => d.optional = optional,
            None if optional => self.device_list.push(ProfileDevice {
                id,
                optional: true,
                mapped_by_hand: false,
            }),
            None => {}
        }
    }

    /// A mode of the tree or a game state's config, by its number; None for the default mode (or a number that's
    /// neither).
    pub fn mode_entry(&self, id: ModeId) -> Option<&Mode> {
        if id.is_game_state() {
            self.game_states
                .get(id.0 - GAME_STATE_BASE)
                .map(|g| &g.mode)
        } else {
            id.0.checked_sub(1).and_then(|i| self.modes.get(i))
        }
    }

    /// Whether `id` is the default mode, a mode of the tree or a game state's config: where a stack can be edited.
    pub fn mode_known(&self, id: ModeId) -> bool {
        id == ModeId::DEFAULT || self.mode_entry(id).is_some()
    }

    /// A mode of the tree, the default mode or a game state's config, by its hidden ID (what the GUI keeps between
    /// frames: an edit renumbers modes, never IDs).
    pub fn mode_of_key(&self, key: ItemId) -> Option<ModeId> {
        (0..=self.modes.len())
            .map(ModeId)
            .chain(self.game_state_ids())
            .find(|&m| self.mode_id(m) == key)
    }

    /// The game states' configs' numbers, in their order (their priority).
    pub fn game_state_ids(&self) -> impl Iterator<Item = ModeId> + use<> {
        (0..self.game_states.len()).map(ModeId::game_state)
    }

    /// The game state config the game picks now: the first, in their order, with a row whose inputs are all on (`on`).
    pub fn pick_game_state(&self, on: impl Fn(InputRef) -> bool) -> Option<ModeId> {
        (self.game_states.iter())
            .position(|g| {
                (g.used_for.iter()).any(|row| !row.is_empty() && row.iter().all(|&i| on(i)))
            })
            .map(ModeId::game_state)
    }

    /// A mode's color: picked, or from [`MODE_PALETTE`] by its place.
    pub fn mode_color(&self, id: ModeId) -> Color {
        self.mode_entry(id)
            .and_then(|m| m.color)
            .unwrap_or(MODE_PALETTE[id.0 % MODE_PALETTE.len()])
    }

    /// A mode's name: "Default" for the default mode.
    pub fn mode_name(&self, id: ModeId) -> &str {
        match self.mode_entry(id) {
            Some(m) => &m.name,
            None => DEFAULT_MODE_NAME,
        }
    }

    /// A mode's hidden ID.
    pub fn mode_id(&self, id: ModeId) -> ItemId {
        match self.mode_entry(id) {
            Some(m) => m.id,
            None => ItemId::DEFAULT_MODE,
        }
    }

    /// A new hidden ID, never given before in this profile (Z11 a).
    pub fn new_id(&mut self) -> ItemId {
        let id = ItemId(self.next_id.max(1));
        self.next_id = id.0 + 1;
        id
    }

    /// The zones' names, in their order.
    pub fn zone_names(&self) -> Vec<&str> {
        self.zones.iter().map(|z| z.name.as_str()).collect()
    }

    /// A zone's name, by its place ("" for none).
    pub fn zone_name(&self, zone: usize) -> &str {
        self.zones.get(zone).map_or("", |z| z.name.as_str())
    }

    /// A zone's place, by its name (case aside: names are unique, DESIGN.md "Identity and names").
    pub fn zone_named(&self, name: &str) -> Option<usize> {
        self.zones
            .iter()
            .position(|z| crate::same_name(&z.name, name))
    }

    /// A mode's parent; the default mode has none.
    pub fn mode_parent(&self, id: ModeId) -> Option<ModeId> {
        self.mode_entry(id).map(|m| m.parent)
    }

    /// How deep a mode sits in the tree: 0 for the default mode, 1 for its children, …
    pub fn mode_level(&self, id: ModeId) -> usize {
        let mut level = 0;
        let mut current = id;
        while let Some(parent) = self.mode_parent(current) {
            level += 1;
            current = parent;
            if level > self.modes.len() {
                break; // a loop: refused when loading, never followed forever
            }
        }
        level
    }

    /// The modes an input's stack is looked for in when looking through `mode` alone (the GUI's mode lens, Off):
    /// the mode, its parent, … up to the default mode. The first one with a stack for an input is in charge,
    /// as the engine picks with `mode` as its only active mode (DESIGN.md "Modes, as built").
    pub fn lens(&self, mode: ModeId) -> Vec<ModeId> {
        let mut order = vec![mode];
        let mut current = mode;
        while let Some(parent) = self.mode_parent(current) {
            if order.contains(&parent) {
                break; // a loop: refused when loading, never followed forever
            }
            order.push(parent);
            current = parent;
        }
        order
    }

    /// Whether `mode` is `ancestor` or one of its descendants.
    pub fn mode_is_within(&self, mode: ModeId, ancestor: ModeId) -> bool {
        let mut current = Some(mode);
        for _ in 0..=self.modes.len() {
            match current {
                Some(m) if m == ancestor => return true,
                Some(m) => current = self.mode_parent(m),
                None => return false,
            }
        }
        false
    }

    /// Exchanges two vJoy devices everywhere in the profile: what went to `a` goes to `b`, and the other way
    /// round (EDGE_CASES V5: Star Citizen renumbering its joysticks). Each vJoy output moves with its device,
    /// so nothing collides. Returns how many actions changed (a macro's step counts as one).
    pub fn swap_vjoy(&mut self, a: VJoyId, b: VJoyId) -> usize {
        let swap = |id: &mut VJoyId| {
            if *id == a {
                *id = b;
                true
            } else if *id == b {
                *id = a;
                true
            } else {
                false
            }
        };
        let mut changed = 0;
        for action in self.stacks.iter_mut().flat_map(|s| &mut s.actions) {
            let moved = match &mut action.kind {
                ActionKind::Axis {
                    target: AxisTarget::VJoy(target),
                    ..
                } => swap(&mut target.device),
                ActionKind::Axis { .. } => false,
                // It goes with its curves, which count.
                ActionKind::Saturation(Saturation { target, .. })
                | ActionKind::Trim(Trim { target, .. }) => {
                    if let AxisTarget::VJoy(target) = target {
                        swap(&mut target.device);
                    }
                    false
                }
                ActionKind::Button { target, .. } => swap(&mut target.device),
                ActionKind::Hat { target } => swap(&mut target.device),
                ActionKind::Game { .. } => false,
                ActionKind::Switch(_)
                | ActionKind::Zone(_)
                | ActionKind::Key { .. }
                | ActionKind::Mouse { .. }
                | ActionKind::Brightness { .. }
                | ActionKind::SetAxis(_)
                | ActionKind::Screen(_)
                | ActionKind::Led { .. } => false,
                // A macro's vJoy buttons too, or they stay behind. A preset is the PC's: a linked macro whose buttons
                // move becomes its own copy (detached).
                ActionKind::Macro { steps, preset, .. } => {
                    let mut moved = 0;
                    steps.edit_targets(|t| {
                        if let crate::macros::Target::VJoy(b) = t {
                            moved += usize::from(swap(&mut b.device));
                        }
                    });
                    if moved > 0 {
                        *preset = None;
                    }
                    changed += moved;
                    false
                }
                ActionKind::Cycle { rows } => {
                    for steps in rows.iter_mut().filter_map(|r| r.steps_mut()) {
                        steps.edit_targets(|t| {
                            if let crate::macros::Target::VJoy(b) = t {
                                changed += usize::from(swap(&mut b.device));
                            }
                        });
                    }
                    false
                }
            };
            changed += usize::from(moved);
        }
        changed
    }

    /// Things that work but probably aren't meant, one line each: a vJoy axis that only conditional mappings
    /// drive rests at neutral whenever none of their conditions holds (EDGE_CASES C9).
    pub fn warnings(&self) -> Vec<String> {
        let mut all_conditional: std::collections::BTreeMap<AxisTarget, bool> = Default::default();
        for stack in &self.stacks {
            for action in stack.actions.iter().filter(|a| a.enabled) {
                if let ActionKind::Axis { target, .. } = &action.kind {
                    let conditional = !stack.when.is_empty() || !action.when.is_empty();
                    *all_conditional
                        .entry(target.one(&self.games))
                        .or_insert(true) &= conditional;
                }
            }
        }
        let mut warnings: Vec<String> = all_conditional
            .into_iter()
            .filter(|&(_, c)| c)
            .map(|(t, _)| {
                let name = match t {
                    AxisTarget::VJoy(t) => format!(
                        "vJoy {} axis {}",
                        t.device.0,
                        crate::config::axis_name(t.axis)
                    ),
                    AxisTarget::Game(g) => format!("{} axis {}", g.game, g.name),
                };
                format!(
                    "{name}: every mapping to it has a condition, so it rests at neutral whenever none of them \
                     holds (add one without a condition before them)"
                )
            })
            .collect();
        // A zone that no stack and no condition reads does nothing.
        for (i, name) in self.zones.iter().enumerate() {
            let input = zone_input(i);
            let read =
                self.stacks.iter().any(|s| s.input == input) || self.read_by_condition(input);
            if !read {
                warnings.push(format!(
                    "zone \"{name}\": no stack (`from = {{ zone = … }}`) and no condition reads it, so it does nothing"
                ));
            }
        }
        // A broken condition (C13): what it reads isn't in the profile, so it reads as off.
        for (at, gone) in self.broken_conditions() {
            let action = at
                .action
                .map_or(String::new(), |a| format!(", action {}", a + 1));
            warnings.push(format!(
                "stack {}{action}, condition {}: no zone \"{}\" in the profile, so it reads as off (with `not`, it holds)",
                at.stack + 1,
                at.condition + 1,
                gone.name
            ));
        }
        // A mode no switch turns on, and that isn't the start mode, can never be active.
        let reachable: std::collections::BTreeSet<ModeId> = self
            .stacks
            .iter()
            .flat_map(|s| &s.actions)
            .filter_map(|a| match a.kind {
                ActionKind::Switch(Switch::Hard(m) | Switch::Temporary(m) | Switch::Toggle(m)) => {
                    Some(m)
                }
                _ => None,
            })
            .chain([self.start_mode])
            .collect();
        for i in 0..self.modes.len() {
            let id = ModeId(i + 1);
            if !reachable.contains(&id) {
                warnings.push(format!(
                    "mode \"{}\": no switch turns it on, and it isn't the start mode, so it's \
                     never active",
                    self.mode_name(id)
                ));
            }
        }
        warnings
    }

    /// Every problem in the profile, in order (empty if it's fine). Axis settings are valid by construction.
    /// Whether vJoy devices actually exist with enough room is checked against the live vJoy setup, not here.
    pub fn validate(&self) -> Vec<ProfileError> {
        let mut errors = Vec::new();
        for (s, stack) in self.stacks.iter().enumerate() {
            let from_game = self.from_game(stack.input);
            if matches!(stack.input.control, Control::Button(0) | Control::Hat(0)) {
                errors.push(ProfileError::InputNumberZero { stack: s });
            }
            check_conditions(&stack.when, s, None, &mut errors);
            // Mode switches: at most one, and last, so every other action of an input event runs in the mode
            // that was active when it happened (DESIGN.md "Action stacks").
            let switches: Vec<usize> = stack
                .actions
                .iter()
                .enumerate()
                .filter(|(_, a)| matches!(a.kind, ActionKind::Switch(_)))
                .map(|(i, _)| i)
                .collect();
            if switches.len() > 1 {
                errors.push(ProfileError::TwoSwitches { stack: s });
            } else if let Some(&i) = switches.first()
                && i + 1 != stack.actions.len()
            {
                errors.push(ProfileError::SwitchNotLast {
                    stack: s,
                    action: i,
                });
            }
            for (a, action) in stack.actions.iter().enumerate() {
                check_conditions(&action.when, s, Some(a), &mut errors);
                if from_game && !fits_a_game_input(&action.kind) {
                    errors.push(ProfileError::SendsFromGame {
                        stack: s,
                        action: a,
                    });
                }
                let (matches_input, device) = match (&action.kind, stack.input.control) {
                    (ActionKind::Axis { target, .. }, c) => {
                        (matches!(c, Control::Axis(_)), target.vjoy_device())
                    }
                    (
                        ActionKind::Saturation(Saturation { target, .. })
                        | ActionKind::Trim(Trim { target, .. }),
                        c,
                    ) => (matches!(c, Control::Axis(_)), target.vjoy_device()),
                    (ActionKind::Macro { .. }, c) => (matches!(c, Control::Button(_)), None),
                    // A real button only: resting in a zone would read as a hold.
                    (
                        ActionKind::Cycle { .. }
                        | ActionKind::Brightness { .. }
                        | ActionKind::SetAxis(_),
                        c,
                    ) => (
                        matches!(c, Control::Button(_)) && zone_of(stack.input).is_none(),
                        None,
                    ),
                    (
                        ActionKind::Key { .. }
                        | ActionKind::Mouse { .. }
                        | ActionKind::Game { .. }
                        | ActionKind::Led { .. },
                        c,
                    ) => (matches!(c, Control::Button(_)), None),
                    // On any input: a value on one that has a value, a text on all.
                    (ActionKind::Screen(x), _) => (x.fits(stack.input), None),
                    // Its conditions, and its axis stack's, gate the zone (Z9).
                    // A number zone (in a unit) on a game number only, a % zone never on one.
                    (ActionKind::Zone(z), c) => (
                        c.reads_as_axis() && matches!(c, Control::Number(_)) == z.number.is_some(),
                        None,
                    ),
                    // Switches only on buttons, for now (DESIGN.md "Modes, as built").
                    (ActionKind::Switch(_), c) => (matches!(c, Control::Button(_)), None),
                    (ActionKind::Button { target, .. }, c) => {
                        if !(1..=VJOY_MAX_BUTTONS).contains(&target.button) {
                            errors.push(ProfileError::VJoyButtonOutOfRange {
                                stack: s,
                                action: a,
                                button: target.button,
                            });
                        }
                        (matches!(c, Control::Button(_)), Some(target.device))
                    }
                    (ActionKind::Hat { target }, c) => {
                        if !(1..=VJOY_MAX_HATS).contains(&target.hat) {
                            errors.push(ProfileError::VJoyHatOutOfRange {
                                stack: s,
                                action: a,
                                hat: target.hat,
                            });
                        }
                        (matches!(c, Control::Hat(_)), Some(target.device))
                    }
                };
                if !matches_input {
                    errors.push(ProfileError::KindMismatch {
                        stack: s,
                        action: a,
                    });
                }
                if let Some(device) = device
                    && !device.is_valid()
                {
                    errors.push(ProfileError::VJoyDeviceOutOfRange {
                        stack: s,
                        action: a,
                        device: device.0,
                    });
                }
            }
        }
        // No macro loops (Q1): a macro pressing a device button whose stack (in any mode) starts a macro that
        // leads back to it. Conservative: every mode counts, so a chain that can't happen in practice is refused
        // too, but predictably.
        // The macro actions, each a node: (its stack's input, its macro, its preset).
        let all: Vec<(InputRef, &Macro, Option<&str>)> = (self.stacks.iter())
            .flat_map(|s| s.actions.iter().map(move |a| (s.input, a)))
            .filter_map(|(input, a)| match &a.kind {
                ActionKind::Macro { steps, preset, .. } => {
                    Some((input, steps, preset.as_ref().map(|l| l.name.as_str())))
                }
                _ => None,
            })
            .collect();
        let next: Vec<Vec<usize>> = (all.iter())
            .map(|(_, m, _)| {
                m.device_buttons()
                    .flat_map(|pressed| {
                        (all.iter().enumerate())
                            .filter(move |(_, (input, _, _))| *input == pressed)
                            .map(|(j, _)| j)
                    })
                    .collect()
            })
            .collect();
        if let Some(chain) = macro_loop(&next) {
            let names: Vec<String> = chain
                .iter()
                .map(|&i| match all[i] {
                    (_, _, Some(preset)) => format!("\"{preset}\""),
                    (input, _, None) => match input.control {
                        Control::Button(n) => format!("button {n}'s macro"),
                        other => format!("{other:?}'s macro"),
                    },
                })
                .collect();
            errors.push(ProfileError::MacroLoop {
                chain: names.join(" → "),
            });
        }
        // One definition of a zone per mode.
        let mut defined: std::collections::HashSet<(ModeId, usize)> = Default::default();
        for (s, stack) in self.stacks.iter().enumerate() {
            for (a, action) in stack.actions.iter().enumerate() {
                if let ActionKind::Zone(z) = action.kind
                    && !defined.insert((stack.mode, z.zone))
                {
                    errors.push(ProfileError::ZoneTwice {
                        stack: s,
                        action: a,
                    });
                }
            }
        }
        errors
    }
}

/// Whether an action uses a control of `game`'s: its own command, an axis it drives, a macro's step or a cycle's row.
fn action_sends(kind: &ActionKind, game: &str, control: &crate::game::controls::ControlId) -> bool {
    let is = |c: &crate::game::command::GameCommand| c.game == game && control.is_command(c);
    match kind {
        ActionKind::Game { command, .. } => is(command),
        ActionKind::Axis {
            target: AxisTarget::Game(a),
            ..
        } => a.game == game && control.is_axis_key(&a.name),
        _ => (kind.step_lists().flat_map(Macro::targets))
            .any(|t| matches!(t, crate::macros::Target::Game(c, _) if is(c))),
    }
}

/// A loop in "macro i can start macro j", as the chain of macros back to the first one (`[a, b, a]`).
fn macro_loop(next: &[Vec<usize>]) -> Option<Vec<usize>> {
    // Depth first, with the path so far: a macro already on the path closes a loop.
    fn visit(
        i: usize,
        next: &[Vec<usize>],
        path: &mut Vec<usize>,
        done: &mut [bool],
    ) -> Option<Vec<usize>> {
        if let Some(at) = path.iter().position(|&p| p == i) {
            let mut chain = path[at..].to_vec();
            chain.push(i);
            return Some(chain);
        }
        if done[i] {
            return None;
        }
        path.push(i);
        for &j in &next[i] {
            if let Some(chain) = visit(j, next, path, done) {
                return Some(chain);
            }
        }
        path.pop();
        done[i] = true;
        None
    }
    let mut done = vec![false; next.len()];
    (0..next.len()).find_map(|i| visit(i, next, &mut Vec::new(), &mut done))
}

fn check_conditions(
    when: &Conditions,
    stack: usize,
    action: Option<usize>,
    errors: &mut Vec<ProfileError>,
) {
    for (c, condition) in when.list.iter().enumerate() {
        if let Some(problem) = condition.problem() {
            errors.push(ProfileError::Condition {
                stack,
                action,
                condition: c,
                problem,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::input::{Axis, DeviceId};

    #[test]
    fn the_needed_tick_sets_optional_and_lists_the_device_if_need_be() {
        let (a, b) = (DeviceId(Uuid::from_u128(1)), DeviceId(Uuid::from_u128(2)));
        let mut p = Profile {
            device_list: vec![ProfileDevice {
                id: a,
                optional: false,
                mapped_by_hand: true,
            }],
            ..Profile::default()
        };
        p.set_optional(a, true);
        assert!(p.is_optional(a));
        assert!(
            p.device_list[0].mapped_by_hand,
            "the rest of its entry kept"
        );
        // Used through its stacks only: listed now.
        p.set_optional(b, true);
        assert!(p.is_optional(b));
        p.set_optional(b, false);
        assert!(!p.is_optional(b));
        // Needed and not listed: nothing to write.
        let mut q = Profile::default();
        q.set_optional(b, false);
        assert!(q.device_list.is_empty());
    }

    fn input(control: Control) -> InputRef {
        InputRef {
            device: DeviceId(Uuid::from_u128(1)),
            control,
        }
    }

    fn vjoy_button(device: u8, button: u16) -> ActionKind {
        ActionKind::Button {
            setup: Default::default(),
            target: VJoyButton {
                device: VJoyId(device),
                button,
            },
        }
    }

    #[test]
    fn a_stack_with_an_action_maps_something() {
        let mut p = Profile::default();
        assert!(!p.maps_anything());
        p.stacks.push(Stack {
            when: Default::default(),
            mode: Default::default(),
            input: input(Control::Button(1)),
            actions: vec![],
        });
        assert!(!p.maps_anything(), "an empty stack");
        p.stacks[0].actions.push(Action::new(vjoy_button(1, 1)));
        assert!(p.maps_anything());
    }

    #[test]
    fn a_valid_profile_has_no_errors() {
        let profile = Profile {
            name: "test".into(),
            executables: vec![],
            game_states: Vec::new(),
            modes: vec![],
            start_mode: ModeId::DEFAULT,
            zones: vec![],
            merges: vec![],
            stepped: vec![],
            games: vec![],
            mode_leds: vec![],
            led_sequences: vec![],
            led_groups: vec![],
            own_led_groups: Default::default(),
            device_list: vec![],
            shared: vec![],
            axis_rests: Default::default(),
            lit_buttons: Default::default(),
            next_id: 1,
            stacks: vec![
                Stack {
                    when: Default::default(),
                    mode: Default::default(),
                    input: input(Control::Axis(Axis::X)),
                    actions: vec![Action::new(ActionKind::Axis {
                        setup: AxisSetup::default(),
                        target: VJoyAxis {
                            device: VJoyId(1),
                            axis: Axis::X,
                        }
                        .into(),
                    })],
                },
                Stack {
                    when: Default::default(),
                    mode: Default::default(),
                    input: input(Control::Button(1)),
                    actions: vec![Action::new(vjoy_button(2, 128))],
                },
                Stack {
                    when: Default::default(),
                    mode: Default::default(),
                    input: input(Control::Hat(1)),
                    actions: vec![Action::new(ActionKind::Hat {
                        target: VJoyHat {
                            device: VJoyId(16),
                            hat: 4,
                        },
                    })],
                },
            ],
        };
        assert_eq!(profile.validate(), vec![]);
    }

    #[test]
    fn mismatches_and_out_of_range_targets_are_reported() {
        let profile = Profile {
            name: "test".into(),
            executables: vec![],
            game_states: Vec::new(),
            modes: vec![],
            start_mode: ModeId::DEFAULT,
            zones: vec![],
            merges: vec![],
            stepped: vec![],
            games: vec![],
            mode_leds: vec![],
            led_sequences: vec![],
            led_groups: vec![],
            own_led_groups: Default::default(),
            device_list: vec![],
            shared: vec![],
            axis_rests: Default::default(),
            lit_buttons: Default::default(),
            next_id: 1,
            stacks: vec![
                Stack {
                    when: Default::default(),
                    mode: Default::default(),
                    input: input(Control::Axis(Axis::Y)),
                    actions: vec![Action::new(vjoy_button(1, 1))],
                },
                Stack {
                    when: Default::default(),
                    mode: Default::default(),
                    input: input(Control::Button(0)),
                    actions: vec![Action::new(vjoy_button(0, 129))],
                },
            ],
        };
        assert_eq!(
            profile.validate(),
            vec![
                ProfileError::KindMismatch {
                    stack: 0,
                    action: 0
                },
                ProfileError::InputNumberZero { stack: 1 },
                ProfileError::VJoyButtonOutOfRange {
                    stack: 1,
                    action: 0,
                    button: 129
                },
                ProfileError::VJoyDeviceOutOfRange {
                    stack: 1,
                    action: 0,
                    device: 0
                },
            ]
        );
    }

    #[test]
    fn swapping_two_vjoy_devices() {
        use crate::input::{Axis, DeviceId};
        let stack = |device: u8, vjoy: u8| Stack {
            when: Default::default(),
            mode: Default::default(),
            input: InputRef {
                device: DeviceId(uuid::Uuid::from_u128(device.into())),
                control: Control::Axis(Axis::X),
            },
            actions: vec![Action::new(ActionKind::Axis {
                setup: AxisSetup::default(),
                target: VJoyAxis {
                    device: VJoyId(vjoy),
                    axis: Axis::X,
                }
                .into(),
            })],
        };
        // A button holding vJoy 1 button 4 while it waits.
        let macro_stack = |preset: Option<&str>| Stack {
            when: Default::default(),
            mode: Default::default(),
            input: InputRef {
                device: DeviceId(uuid::Uuid::from_u128(9)),
                control: Control::Button(1),
            },
            actions: vec![Action::new(ActionKind::Macro {
                steps: crate::macros::Macro::new(vec![crate::macros::Step::Hold {
                    target: crate::macros::Target::VJoy(VJoyButton {
                        device: VJoyId(1),
                        button: 4,
                    }),
                    steps: vec![crate::macros::Step::wait(std::time::Duration::from_millis(
                        10,
                    ))],
                }]),
                repeat: None,
                preset: preset.map(crate::preset_store::PresetLink::by_name),
                was_preset: None,
            })],
        };
        let mut p = Profile {
            stacks: vec![stack(1, 1), stack(2, 2), stack(3, 3), macro_stack(None)],
            ..Profile::default()
        };
        assert_eq!(
            p.swap_vjoy(VJoyId(1), VJoyId(2)),
            3,
            "two stacks and the macro"
        );
        assert_eq!(p.macro_vjoy_buttons().next().unwrap().device, VJoyId(2));
        let targets: Vec<u8> = p
            .stacks
            .iter()
            .map(|s| match &s.actions[0].kind {
                ActionKind::Axis { target, .. } => target.vjoy_device().map_or(0, |d| d.0),
                _ => 0,
            })
            .collect();
        assert_eq!(targets, [2, 1, 3, 0]);
        // Swapping back gives the profile we started from.
        p.swap_vjoy(VJoyId(2), VJoyId(1));
        assert_eq!(
            p.stacks,
            vec![stack(1, 1), stack(2, 2), stack(3, 3), macro_stack(None)]
        );
        // A preset is the PC's: a linked macro whose buttons move keeps them as its own copy.
        let mut p = Profile {
            stacks: vec![macro_stack(Some("Gear"))],
            ..Profile::default()
        };
        p.swap_vjoy(VJoyId(1), VJoyId(2));
        assert!(matches!(
            &p.stacks[0].actions[0].kind,
            ActionKind::Macro { preset: None, .. }
        ));
    }

    #[test]
    fn mode_switch_rules_and_unreachable_modes() {
        use crate::input::DeviceId;
        let switch = |s: Switch| Action::new(ActionKind::Switch(s));
        let click = Action::new(ActionKind::Button {
            setup: Default::default(),
            target: VJoyButton {
                device: VJoyId(1),
                button: 1,
            },
        });
        let stack = |actions: Vec<Action>| Stack {
            input: InputRef {
                device: DeviceId(Uuid::from_u128(1)),
                control: Control::Button(1),
            },
            mode: ModeId::DEFAULT,
            actions,
            when: Default::default(),
        };
        let mut profile = Profile {
            modes: vec![
                Mode {
                    id: ItemId(1),
                    name: "Combat".into(),
                    parent: ModeId::DEFAULT,
                    color: None,
                },
                Mode {
                    id: ItemId(2),
                    name: "Lonely".into(),
                    parent: ModeId::DEFAULT,
                    color: None,
                },
            ],
            stacks: vec![
                stack(vec![click.clone(), switch(Switch::Toggle(ModeId(1)))]),
                stack(vec![switch(Switch::Parent), click.clone()]),
                stack(vec![switch(Switch::Parent), switch(Switch::Parent)]),
            ],
            ..Profile::default()
        };
        assert_eq!(
            profile.validate(),
            [
                ProfileError::SwitchNotLast {
                    stack: 1,
                    action: 0
                },
                ProfileError::TwoSwitches { stack: 2 },
            ]
        );
        let warnings = profile.warnings();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].starts_with("mode \"Lonely\": no switch turns it on"));
        // The start mode is reachable.
        profile.start_mode = ModeId(2);
        assert!(profile.warnings().is_empty());
    }

    #[test]
    fn the_lens_walks_up_to_the_default_mode() {
        let mode = |name: &str, parent: usize| Mode {
            id: ItemId::default(), // not read by the lens
            name: name.into(),
            parent: ModeId(parent),
            color: None,
        };
        // Default → Flight; Default → Combat → Missile.
        let profile = Profile {
            game_states: Vec::new(),
            modes: vec![mode("Flight", 0), mode("Combat", 0), mode("Missile", 2)],
            ..Profile::default()
        };
        assert_eq!(
            profile.lens(ModeId(3)),
            [ModeId(3), ModeId(2), ModeId::DEFAULT]
        );
        assert_eq!(profile.lens(ModeId(1)), [ModeId(1), ModeId::DEFAULT]);
        assert_eq!(profile.lens(ModeId::DEFAULT), [ModeId::DEFAULT]);
    }
}
