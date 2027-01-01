//! Evaluation: the current input state, run through a profile, gives the value of every output.
//!
//! Every output the profile targets gets a value each time, so nothing is left stuck:
//! - an output nothing drives (device offline, EDGE_CASES D4, actions disabled or their conditions false)
//!   is neutral: button released, hat centered, axis centered (the low end when every mapping to it is
//!   one-sided);
//! - several inputs on one output (EDGE_CASES O1): a button is pressed if any of them is pressed; an axis
//!   takes the value of the last action in the profile that's live (input there, conditions true, C10).
//!
//! Conditions (DESIGN.md "Conditions (core)", milestone 2) need memory, kept by [`Evaluator`]:
//! - a button or hat action that got the press keeps its output until the input is released, whatever the
//!   conditions do meanwhile (C1, C11);
//! - when the mapping that drives an axis changes (a condition, or the device going offline), the output
//!   eases to the new value over the handover ([`TimeOf::Handover`]) instead of jumping (C2, C9);
//! - a zone lets go only [`HYSTERESIS`] beyond its range (C3, Z3);
//! - a condition keeps its last value during a dropout, then reads the input's rest state, its `not` applying
//!   (C5, C13);
//! - a device briefly offline keeps its state, outputs neutral; past [`GRACE`] it's gone and that state
//!   resets (D15, D16, M12, `offline`).

mod axes;
mod conditions;
mod cycles;
mod edit;
mod led_plan;
pub use led_plan::preview as led_preview;
pub use led_plan::signal_plan;
mod macros;
mod merges;
pub use merges::merge_value;
pub(crate) mod modes;
mod offline;
mod prepare;
mod screens;
mod skip;
mod stepped;
pub use stepped::{Read as SteppedRead, Stepped};
mod waits;
pub use skip::StepGate;
mod zones;

#[cfg(test)]
mod tests;

pub use offline::{GRACE, GameGone, GameGoneWhy, Gone};
pub use zones::in_zone;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use crate::axis::{Smoother, Smoothing};
use crate::button::{PressTracker, PulseTrain};
use crate::game::command::{GameSend, SendOn};
use crate::game::value::{Act, HoldAt, StepAct, ValueCommand, play};
use crate::input::{DeviceId, HatValue, InputRef, InputValue};
use crate::keys::{KeyCombo, MouseButton};
use crate::led::{Color, DeviceLed, LedState};
use crate::macros::{Macro, Repeat};
use crate::modes::ModeState;
use crate::modifier::ModifierKind;
use crate::output::{VJoyAxis, VJoyButton, VJoyHat};
use crate::profile::{ActionKind, Profile, Switch, part_travel};
use crate::saturation::Saturation;
use crate::times::{TimeOf, Times};
use crate::trim::Trim;
use led_plan::{LedPlan, PlanLed};
use modes::{effective_stacks, led_paint};
use prepare::Inputs;
use screens::{Claim, ClaimReads, Second, Turn};

/// The latest value of every input we know about. Inputs of offline devices are simply absent.
pub type InputState = HashMap<InputRef, InputValue>;

/// How far beyond its range an axis must go before an axis-range condition turns false (C3, C12).
pub const HYSTERESIS: f64 = 0.02;
/// How often to step while smoothing eases an axis with no new input.
const SMOOTHING_STEP: Duration = Duration::from_millis(5);

/// The value of every output a profile targets.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Outputs {
    /// -1.0 ..= 1.0; the output backend scales it to vJoy's range.
    pub axes: BTreeMap<VJoyAxis, f64>,
    pub buttons: BTreeMap<VJoyButton, bool>,
    pub hats: BTreeMap<VJoyHat, HatValue>,
    /// Keys and combinations held (several on one combination: held if any of them is).
    pub keys: BTreeMap<KeyCombo, bool>,
    /// Mouse buttons held (not the wheel).
    pub mouse: BTreeMap<MouseButton, bool>,
    /// Wheel steps at this step: up is positive.
    pub wheel: i32,
    /// Every game axis's value now, -1 to 1, by its place in [`Evaluator::game_axes`] (output to the game, its axes): a
    /// level, as vJoy's axes, the add-on's writer sending only a change. One an earlier profile drove eases to its rest
    /// and stays there.
    pub game_axes: Vec<f64>,
    /// The places in [`Self::game_axes`] that aren't sent. Those that give way (K16): nothing drives them and another axis on the
    /// same thing in the game does (the general throttle and an engine's), their way to the rest would take the engines with it.
    /// And those nothing has driven yet: a mixture mapped only in a mode not entered, at its rest, would stop the engine.
    pub game_yields: Vec<u32>,
    /// The game commands going out at this step ([`crate::game::command`]): events, never merged, in the order their
    /// actions turned on or off. Their names in [`Evaluator::commands`].
    pub game: Vec<crate::game::command::GameSend>,
    /// The held game commands (holdable or "while held") held at this step, by their place in [`Evaluator::commands`]: a
    /// level, as vJoy's buttons (IDEAS.md "Held commands", the review's point 1). The app compares it from step to step
    /// and sends `start` and `stop`, so every way of letting go (a macro stopped, a dropout, a switch, Off) stops it. A
    /// value held ("Hold at") with its number: two buttons on one, the last pressed's (IDEAS.md "Value commands", point 16).
    pub game_held: BTreeMap<u32, Option<HoldAt>>,
    /// Steps of the cockpit's brightness asked for at this step, up positive (DESIGN.md "Brightness"): the app moves the level.
    pub brightness: i32,
    /// What each LED the profile drives shows: None when no action holds it and none has an `off` color,
    /// so it falls back to the device's baseline (DESIGN.md "LED control", G6).
    pub leds: BTreeMap<DeviceLed, Option<LedState>>,
    /// For each LED an action sets: since when (this clock) that action shows its look, pressed or its `off`, so
    /// every LED of its list blinks and plays in step, one covered for a while too (G14). The others (a mode's
    /// colors) count from when their state changed, as the LED thread sees it.
    /// A list, not a map: pushed as the LEDs are set (cheaper on every update than a map); a later entry for an LED
    /// replaces an earlier one ([`Outputs::led_start`]).
    pub led_since: Vec<(DeviceLed, Duration)>,
    /// What's under an LED whose look blinks with no second-half color of its own (DESIGN.md "The LED canvas",
    /// point 16): a weaker action's color, else the mode's; none listed: the device's own, else off (the LED thread).
    pub led_under: Vec<(DeviceLed, Color)>,
    /// What each screen the profile points at shows (DESIGN.md "The Screen action"): None when no action holds it, so it shows
    /// its own (a key its number). A level: the app hands it on only when it changed.
    pub screens: BTreeMap<crate::screen::DeviceScreen, Option<crate::screen::ScreenShow>>,
}

impl Outputs {
    /// When the look an LED shows started (G14): None for a mode's color or the baseline.
    pub fn led_start(&self, led: DeviceLed) -> Option<Duration> {
        (self.led_since.iter().rev())
            .find(|(l, _)| *l == led)
            .map(|(_, t)| *t)
    }
}

/// A cycle action's setup, worked out at prepare (DESIGN.md "The cycle").
#[derive(Debug, Clone, PartialEq)]
struct CycleSlot {
    /// The other cycles sharing its position: the same rows on the same input, in any mode (a
    /// child mode overriding the button doesn't put the gear out of step at a switch).
    peers: Vec<usize>,
    /// The slot whose queue holds the group's clicks (the lowest): one queue, so two rows are never held at once.
    leader: usize,
    /// A release before this long steps the cycle; a longer press is a hold.
    limit: Duration,
    /// A hold re-arms row 1, unless a long-press action on the same stack takes the hold (and its threshold is the
    /// limit).
    resets: bool,
}

/// A cycle's armed row and when it last moved: a cycle and its peer in one stack move once per step.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct CycleAt {
    row: usize,
    moved: Option<Duration>,
    /// Synced to the game (step 5): the row its tags last said the game is at (None: none on, or not read yet). A change
    /// of it arms the row after; the same reading again moves nothing.
    seen: Option<usize>,
}

/// One run of a macro, started by a macro action.
#[derive(Debug, Clone)]
struct MacroRun {
    /// The action that started it: (stack, action).
    action: (usize, usize),
    /// Its steps, copied at the press (a live edit keeps the run only if they're the same).
    steps: Macro,
    /// The macro preset it plays (lower case): one run of a preset at a time, from any button (Q1).
    preset: Option<String>,
    /// When this run starts (later than now for a repeat waiting its time); a wait linked to the game moves it, so `now -
    /// start` stays where the run is on its timeline (frozen, answered early: IDEAS.md "The waits on the game").
    start: Duration,
    /// Where it was on its timeline at `start` (moved on by a wait answered early, held by a frozen one).
    base: Duration,
    /// When it really started: the repeat counts its "every" from there.
    began: Duration,
    /// Its waits linked to the game, as this profile reads them, in the timeline's order ([`Macro::game_waits`]).
    waits: Vec<waits::WaitCheck>,
    /// The waits linked to the game it got past.
    passed: usize,
    /// Where it stands on its timeline while a wait is frozen (the game talks without answering, or is quiet): `start` is
    /// set again from it when it moves on.
    frozen: Option<Duration>,
    /// The fallback of the wait it's in.
    clock: waits::WaitClock,
    /// How far it was at the last step, to count wheel steps once.
    last: Option<Duration>,
    /// Its button is held (for a repeat while held).
    held: bool,
    repeat: Option<Repeating>,
}

#[derive(Debug, Clone, Copy)]
struct Repeating {
    repeat: Repeat,
    /// Runs done so far.
    runs: u32,
    /// No run after the current one (toggled off, a mode change).
    stopping: bool,
}

/// An axis output, as the evaluator keeps it: a vJoy axis, or a game axis by its place in [`Evaluator::game_axes`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AxisKey {
    VJoy(VJoyAxis),
    Game(u32),
}

/// A stack (by position), and one of its actions or the stack itself (`None`).
type Place = (usize, Option<usize>);

/// No real action has this place: an axis whose driver it is eases to whatever drives it next, or to its rest.
const NOBODY: Option<(usize, usize)> = Some((usize::MAX, usize::MAX));

/// A modifier at work on a driver: its action in the driver's stack, and the axis moving it.
type Moved = (usize, InputRef);

/// A driver's saturation, then its trim.
type Modified = [Option<Moved>; 2];

/// What its saturation, then its trim, make of it, a share of 1: the strength, then what's added in the output's own %.
type Much = [f64; 2];

/// What drives an axis output at a step.
#[derive(Debug, Clone, Copy)]
struct Drive {
    /// (stack, action).
    key: (usize, usize),
    value: f64,
    modified: Modified,
    /// In `value` already.
    much: Much,
}

/// A saturation's or a trim's action worked out at prepare.
#[derive(Debug, Clone, Copy)]
struct ModifierSlot {
    /// The output it acts on. None: it drives nothing (its add-on away).
    key: Option<AxisKey>,
    /// Where its knob was at the last step it could be read: what a short dropout keeps (D15).
    held: Option<f64>,
}

/// Who drives an axis output now, and the ease towards it.
#[derive(Debug, Clone, Copy)]
struct AxisOut {
    /// The action driving it (stack, action), `None` when nothing does.
    driver: Option<(usize, usize)>,
    /// The saturation and the trim at work on it: another one, or none, eases as another driver does (C2).
    modified: Modified,
    /// What they have made of it: a screen says it. Kept with it (M20).
    much: Much,
    /// The stack that drove it when its mode was left: it keeps its value (M20) until it's driven again, that stack is back
    /// in charge, its input is gone or the profile is another. Its `driver` is None meanwhile.
    kept: Option<usize>,
    /// Where its last driver wanted it: what's kept, even left halfway through an ease.
    aim: f64,
    /// Driven at least once: a game axis isn't sent before ([`Outputs::game_yields`]).
    driven: bool,
    /// What it showed last.
    value: f64,
    /// Where the current ease started, and when; None when no handover is easing.
    from: f64,
    since: Option<Duration>,
    /// Where it rests (a vJoy axis), as the profile that drove it last said ([`Profile::action_rest`]).
    rest: f64,
    /// A game axis that gave way to another on the same thing ([`Outputs::game_yields`]), until it's driven again.
    yields: bool,
}

/// An axis output the profile drives, worked out once per profile ([`Evaluator::prepare`]).
#[derive(Debug, Clone, Copy, PartialEq)]
struct DrivenAxis {
    /// Every mapping to it is one-sided: read 0 … 100 %.
    one_sided: bool,
    /// Where it rests, a vJoy axis (a game's: where its add-on says).
    rest: f64,
}

/// Runs a profile step after step, keeping what conditions need between steps.
///
/// It refers to stacks and actions by their position: use a new one when the profile changes.
#[derive(Debug, Default)]
pub struct Evaluator {
    /// Conditions that held at the last step they could be read: (place, condition). A device briefly away keeps
    /// them (C5).
    cond_held: HashSet<(Place, usize)>,
    /// Per stack: where its actions' state starts in the per-action lists (`first[s] + a`), and one more at
    /// the end, the number of actions. Built once per profile ([`Evaluator::prepare`]), like the next two.
    first: Vec<usize>,
    /// The neutral value of every target the profile's actions and macros can press.
    neutral: Outputs,
    /// Per axis output the profile drives: how it's read and where it rests.
    driven_axes: BTreeMap<AxisKey, DrivenAxis>,
    /// How many profiles (or edits of one) were prepared: a caller reading what depends on the profile sees a change.
    prepared: u64,
    /// Per action: a button or hat action that got the press, until its input is released (C1).
    pressed: Vec<bool>,
    /// Per stack: whether its button was pressed (or its hat off center) at the last step.
    was_active: Vec<bool>,
    axes: HashMap<AxisKey, AxisOut>,
    /// Per action: an axis action's output, worked out at prepare (no game axis's name hashed on a step).
    axis_key: Vec<Option<AxisKey>>,
    /// The game axes any profile so far drove (output to the game, its axes), each once and never forgotten (an axis an
    /// earlier profile drove goes to its rest): what [`Outputs::game_axes`] is indexed by.
    game_axes: Vec<crate::game::command::GameAxis>,
    /// Each game axis's rest as its add-on declares it (K11), by its place in [`Self::game_axes`]; 0 when not said.
    game_rests: Vec<f64>,
    /// The rests the add-ons declare ([`Evaluator::set_game_rests`]).
    declared_rests: BTreeMap<crate::game::command::GameAxis, f64>,
    /// The rests of the user's own values, as the profiles run so far said them (their add-on's file doesn't).
    own_rests: BTreeMap<crate::game::command::GameAxis, f64>,
    /// The game axes moving the same thing, by pairs, as the add-ons say it (`covers`: [`Evaluator::set_game_shared`]).
    declared_shared: Vec<(
        crate::game::command::GameAxis,
        crate::game::command::GameAxis,
    )>,
    /// Those pairs by place in [`Self::game_axes`], both ways, in order: (one, the other). Nearly always empty.
    game_shared: Vec<(u32, u32)>,
    /// The active modes; None until the first step, which starts in the profile's start mode (M10).
    modes: Option<ModeState>,
    /// Per stack: whether its mode is the one in charge of its input now. None: to work out again.
    effective: Option<Vec<bool>>,
    /// The modes changed in the last step, after its zones were read (they come first: a zone can switch a mode): the
    /// new mode's zones show on the next step, asked for at once (M18).
    zones_stale: bool,
    /// The buttons held at the last step, to see presses for the mode switches.
    was_held: HashSet<InputRef>,
    /// The modes changed since [`Evaluator::take_modes_changed`] was last asked.
    modes_changed: bool,
    /// Per button and switch action: its button as it sees it (inverted or not), and its press so far.
    trackers: Vec<Option<PressTracker>>,
    /// Per button action with a pulse or a short press: the clicks running or queued.
    pulses: Vec<Option<PulseTrain>>,
    /// Per action: a toggle that is on.
    toggled: Vec<bool>,
    /// The game commands the profile sends, each once, worked out at prepare: what [`Outputs::game`] points at.
    commands: Vec<crate::game::command::GameCommand>,
    /// What the profile calls each of them (`gear_toggle` and `GEAR_TOGGLE` are one, [`crate::game::GameInputs::one_control`]),
    /// with its place in [`Self::commands`]: worked out as the profile is prepared.
    command_places: Vec<(crate::game::command::GameCommand, usize)>,
    /// Per action: a game command's place in [`Self::commands`]; None for any other action, or one to an add-on away.
    game_command: Vec<Option<u32>>,
    /// Per command in [`Self::commands`]: its mark is held (holdable or "while held"), read at prepare from the profile's
    /// games (K14: never stored in an action).
    command_held: Vec<bool>,
    /// Per command in [`Self::commands`]: the value it is, if it takes a number (its range, what a button may do with it).
    command_value: Vec<Option<ValueCommand>>,
    /// Per action: what a game action plays, its number fitted, worked out at prepare.
    game_act: Vec<Act>,
    /// Per action: a "Hold at"'s turn among the presses, the latest the highest: the last pressed wins.
    held_since: Vec<u64>,
    /// The last turn given.
    held_turn: u64,
    /// Per action: when a "Step" or a "Brightness" held down steps again.
    step_next: Vec<Option<Duration>>,
    /// Held commands of a macro's step begun and over between two steps (a late wake), played late as a tap: (place in
    /// [`Self::commands`], when it's let go). Nearly always empty.
    late_taps: Vec<(u32, Duration)>,
    /// Per action: a cycle leader's row pressed at the last step, for a one-shot sent once at its click's start.
    cycle_pressed: Vec<Option<usize>>,
    /// The actions sending a held command, holding a value or stepping one (the brightness too), worked out at prepare (a handful at most), and per action whether the step reached
    /// it: one latched but not reached (its stack frozen in a dropout, out of effect, skipped) is let go and waits for a new
    /// press, never started again on its return.
    held_slots: Vec<usize>,
    game_seen: Vec<bool>,
    /// The add-ons the profile sends to or reads without having them in (P22, [`Profile::addons_away`]), at prepare:
    /// nothing sent to them, their values read as nothing. Nearly always empty.
    addons_away: Vec<crate::input::DeviceId>,
    /// Per action: a game command's output at the last step; None when unknown (a start, a new profile or edit, its
    /// device gone): the next change from there sends nothing.
    game_was: Vec<Option<bool>>,
    /// Per action: an "on and off" command whose "on" went out and whose "off" hasn't yet: the "off" follows it.
    game_on: Vec<bool>,
    /// Per action: a cycle's setup (DESIGN.md "The cycle"), worked out at prepare; None for any other action.
    cycles: Vec<Option<CycleSlot>>,
    /// Per action: a cycle's armed row, kept the same in its peers.
    cycle_at: Vec<CycleAt>,
    /// Per action: a cycle's clicks running or queued (its group's leader's only).
    cycle_clicks: Vec<crate::cycle::Clicks>,
    /// The cycles leading their group, (slot, stack, action), worked out at prepare: their clicks go out after the
    /// stacks.
    cycle_leaders: Vec<(usize, usize, usize)>,
    /// The cycles synced to the game (step 5), by their group's leader, with their rows' tags: looked at each step, before
    /// the stacks (in any mode, the game in front or not, its conditions aside: the position follows the game).
    cycle_tags: Vec<(usize, Vec<InputRef>)>,
    /// Per action: a zone action whose axis is in the zone.
    zone_in: Vec<bool>,
    /// Per action: a zone on a game number, its let-go margin; None when it is never on (a wrong unit, Z13, or no range
    /// yet) or isn't a number zone. Worked out at prepare ([`Profile::number_margin`]), never per step.
    number_margins: Vec<Option<f64>>,
    /// The macros running, one per macro action at most.
    runs: Vec<MacroRun>,
    /// The profile's game isn't in front: a press starts no macro, none is queued (Q11).
    away: bool,
    /// The axes zones and conditions read as one-sided (Z2); None until the first step of a profile.
    one_sided: Option<HashMap<InputRef, bool>>,
    /// How each merge's sources rest when they don't say ([`Profile::merge_rest`]), worked out with the profile.
    merge_rests: Vec<crate::travel::Reading>,
    /// Per axis action with smoothing: its filter.
    smoothers: Vec<Option<Smoother>>,
    /// Per action: a saturation or a trim (DESIGN.md "Saturation", "Trim"), None for any other. Empty when the profile has none.
    modifiers: Vec<Option<ModifierSlot>>,
    /// Per action: where an axis action's stroke rests, for the saturation on it. Empty when the profile has none.
    rests: Vec<crate::saturation::Rest>,
    /// The devices present at the last step (any of their inputs there). Kept across profiles.
    seen: Vec<DeviceId>,
    /// The devices present at this step: kept only to reuse its memory, like the next two.
    present: Vec<DeviceId>,
    /// Per stepped axis: where it is, and its buttons ([`stepped`]).
    stepped: Vec<Stepped>,
    /// Per stepped axis: whether it's on in the active modes, worked out with `effective`.
    stepped_on: Vec<bool>,
    /// A press of the last step set one of them somewhere else: what reads it follows on the next step, asked for at once.
    stepped_set: bool,
    /// The buttons whose press at this step a stepped axis counted: not played on their own stacks. Nearly always empty.
    spent: Vec<InputRef>,
    /// The stepped axes' inputs, and the zones on them: SideStick's own, never frozen by a dropout (T6).
    own: HashSet<InputRef>,
    /// The merges', stepped axes' and zones' inputs at this step.
    extra: InputState,
    /// The zones' buttons at the last step (what a zone's gate reads of zones), then at this one.
    zone_buttons: Vec<(InputRef, bool)>,
    /// This step's zone buttons while they're worked out: kept only to reuse its memory.
    zone_next: Vec<(InputRef, bool)>,
    /// The devices briefly offline, since when (D15): their state frozen until they're back or gone.
    missing: HashMap<DeviceId, Duration>,
    /// The devices back from a brief dropout at this step (D16).
    returned: HashSet<DeviceId>,
    /// The devices that counted as gone, not yet asked for.
    gone_news: Vec<Gone>,
    /// The game devices that counted as gone, not yet asked for: their own news, not a stick's red flag.
    game_news: Vec<GameGone>,
    /// The games closed since the last step ([`Evaluator::game_closed`]): gone at the next one.
    closing: Vec<DeviceId>,
    /// A game closed at this step: the game state's pick is taken at once, nothing half-updated to wait for (M17).
    game_closed_now: bool,
    /// Per zone and merge input: the devices of its axes (D15).
    virtual_sources: HashMap<InputRef, Vec<DeviceId>>,
    /// The LEDs actions set at this step, how strongly and what's under them ([`LedClaims`]).
    leds_held: LedClaims,
    /// The LED colors the active modes paint on the LEDs no live button claims, worked out with `effective`.
    paint: Vec<(DeviceLed, LedState)>,
    /// Per action: an LED action that was on since the profile started (its `off_sequence` may play).
    led_was_on: Vec<bool>,
    /// Per action: what an LED action showed at the last step (the state, held or its `off`, since when), kept
    /// while its device is briefly offline (D15): no LED changes during a dropout, so nothing replays after it.
    /// The same look at the next step keeps its start: its whole list on one clock (G14).
    led_shown: Vec<Option<LedShown>>,
    /// Per stack: its input is a game's (a state, a zone on its value), so its LEDs beat a press (G7).
    game_stacks: Vec<bool>,
    /// Per action: an LED action's lines worked out per LED (DESIGN.md "The LED canvas", point 16), at prepare.
    led_plans: Vec<Option<LedPlan>>,
    /// Per action, then per stack: its conditions' light (DESIGN.md "A condition's light"), worked out per LED at
    /// prepare (None: no light), and what it showed.
    light_plans: Vec<Option<Vec<PlanLed>>>,
    stack_light_plans: Vec<Option<Vec<PlanLed>>>,
    lights: Vec<LightState>,
    stack_lights: Vec<LightState>,
    /// Per action: a Screen action worked out at prepare, None for any other, and what it keeps. Both empty when the profile
    /// has none, as the next two.
    screen_plans: Vec<Option<screens::ScreenPlan>>,
    screens: Vec<screens::ScreenState>,
    /// The places of those pointing at a screen: a handful among all the actions.
    screen_slots: Vec<usize>,
    /// Per stack: its mode's place in the search order, worked out with `effective`.
    screen_order: Vec<usize>,
    /// The Screen actions holding at a step: kept only to reuse its memory.
    screen_claims: Vec<Claim>,
    /// The earliest LED line still to come at the last step: [`Evaluator::next_change`] wakes for it.
    led_wake: Option<Duration>,
    /// This PC's default times, what an action at its default follows ([`Evaluator::set_times`]).
    times: Times,
    /// Grows each time something other than a step changes what the next step gives (a profile, an edit, the game
    /// away or back, macros stopped): the step skip ([`StepGate`]) steps again after one.
    touched: u64,
}

/// Where a command the profile names stands among the engine's ([`Evaluator::commands`]). None: to an add-on away.
fn place_of(
    places: &[(crate::game::command::GameCommand, usize)],
    command: &crate::game::command::GameCommand,
) -> Option<usize> {
    (places.iter())
        .find(|(c, _)| c == command)
        .map(|(_, at)| *at)
}

impl Evaluator {
    /// What a macro's step or a cycle's row sends to the command at `at`, its number fitted. None: nothing (a held command, a
    /// value with no number, a choice not offered).
    fn step_plays(&self, at: usize, act: StepAct) -> Option<StepAct> {
        let plays = play(self.command_value[at].as_ref(), act.into()).ok()?;
        (!self.command_held[at]).then_some(plays.into())
    }
}

/// How strongly an LED action sets an LED at a step, strongest first: a game's input that's on (`game`, not a look kept
/// after it: "On each press", a toggle), its own action
/// held, its group's held, its own `off`, its group's `off` (EDGE_CASES G7: the game beats a press, a pressed one beats a
/// released one, then an LED's own setting beats its group's). A game's `off` is as any `off`. Among equals the last one
/// wins (C10).
pub fn led_rank(group: bool, held: bool, game: bool) -> u8 {
    u8::from(held && game) * 4 + u8::from(held) * 2 + u8::from(!group)
}

/// What an LED action showed at a step: held or its `off` (`settled`: an `off` before it was ever on, its last
/// step at once), and since when (G15).
#[derive(Debug, Clone, Copy, PartialEq)]
struct LedShown {
    held: bool,
    /// A game's input that's on plays it: it beats a press (G7). Read again at each step, kept while its device is offline.
    game: bool,
    settled: bool,
    since: Duration,
}

impl LedShown {
    /// The look at this step: the one before kept, its start too, when it's the same; else it starts now.
    fn next(before: Option<LedShown>, held: bool, settled: bool, now: Duration) -> LedShown {
        match before {
            Some(b) if b.held == held && b.settled == settled => b,
            _ => LedShown {
                held,
                game: false,
                settled,
                since: now,
            },
        }
    }
}

/// A condition's light between steps (DESIGN.md "A condition's light").
#[derive(Debug, Clone, Copy, Default)]
struct LightState {
    /// What it showed at the last step: None while off.
    shown: Option<LedShown>,
    /// Whether its conditions held at the last step they were read; None before the first (a start).
    was_true: Option<bool>,
}

/// A condition's light at this step: lit while its conditions `hold` and what carries them `runs` (C17), as a held
/// button's LED action is (its rank, the last one in profile order winning). Turned true while it runs: its list plays
/// from the start; true at a start (the first step, a new profile, what carries it starting to run while it holds: a
/// mode entered, an action enabled): its list's end at once, as an LED action pressed at a start.
#[allow(clippy::too_many_arguments)] // the step's LED parts, as `put_plan`
fn light_step(
    state: &mut LightState,
    (plan, game): (&[PlanLed], bool),
    holds: bool,
    runs: bool,
    now: Duration,
    out: &mut Outputs,
    set: &mut LedClaims,
    wake: &mut Option<Duration>,
) {
    let was_true = state.was_true.replace(holds);
    if !(holds && runs) {
        state.shown = None;
        return;
    }
    let settled = match state.shown {
        Some(s) => s.settled,
        None => was_true != Some(false),
    };
    let mut shown = LedShown::next(state.shown, true, settled, now);
    shown.game = game;
    put_plan(out, set, plan, shown, now, wake);
    state.shown = Some(shown);
}

/// The LEDs actions set at a step: how strongly ([`led_rank`]: a weaker one doesn't replace them), and the strongest
/// one under each contested LED (a blink's second half shows it: what's under, DESIGN.md "The LED canvas", point 16).
#[derive(Debug, Default)]
struct LedClaims {
    rank: HashMap<DeviceLed, u8>,
    /// Its color only (what a blink's second half shows), no look cloned: contested LEDs go through here every update.
    below: HashMap<DeviceLed, (u8, Color)>,
    /// One of those colors comes from a sequence, so it changes as it plays: the step skip steps on (the next
    /// step reads it again).
    timed: bool,
}

impl LedClaims {
    fn clear(&mut self) {
        self.rank.clear();
        self.below.clear();
        self.timed = false;
    }

    /// A look that lost an LED, with its rank and how long it has run: its color now kept if it's the strongest
    /// loser so far (among equals the last).
    fn under(&mut self, led: DeviceLed, rank: u8, show: &LedState, ran: Duration) {
        let color = show.own_color_at(ran);
        self.timed |= matches!(show, LedState::Sequence(_));
        match self.below.entry(led) {
            std::collections::hash_map::Entry::Occupied(mut e) if e.get().0 <= rank => {
                e.insert((rank, color));
            }
            std::collections::hash_map::Entry::Occupied(_) => {}
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert((rank, color));
            }
        }
    }
}

/// Whether a look shows what's under it at times: a blink with no second-half color of its own, or a sequence
/// with one.
fn shows_under(show: &LedState) -> bool {
    match show {
        LedState::Blink { between, .. } => between.is_none(),
        LedState::Sequence(s) => s.steps.iter().any(|step| shows_under(&step.show)),
        LedState::Solid(_) => false,
    }
}

/// An LED action sets each LED of its plan whose first line's time has come, unless a stronger one set it at this
/// step (its rank from the line it comes through and from what plays it, G7); one still to come leaves its LED to what's under and goes
/// into `wake`.
fn put_plan(
    out: &mut Outputs,
    set: &mut LedClaims,
    plan: &[PlanLed],
    shown: LedShown,
    now: Duration,
    wake: &mut Option<Duration>,
) {
    for p in plan {
        let (show, start) = if shown.settled {
            // The list's end: a stretch that ends (a blink, at its wait's end) is over by then.
            if p.until.is_some() {
                continue;
            }
            (p.show.settled(), shown.since)
        } else {
            let start = shown.since + p.at;
            if start > now {
                *wake = Some(wake.map_or(start, |w| w.min(start)));
                continue;
            }
            if let Some(until) = p.until {
                // Over: what's under shows. Else woken at its end.
                let end = shown.since + until;
                if end <= now {
                    continue;
                }
                *wake = Some(wake.map_or(end, |w| w.min(end)));
            }
            (p.show.clone(), start)
        };
        let rank = led_rank(p.group, shown.held, shown.game);
        // One lookup in the claims, one in the outputs: this runs for every LED an action sets, every update.
        let top = match set.rank.entry(p.led) {
            std::collections::hash_map::Entry::Occupied(mut e) => {
                let top = *e.get();
                if top > rank {
                    set.under(p.led, rank, &show, now.saturating_sub(start));
                    continue;
                }
                e.insert(rank);
                Some(top)
            }
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(rank);
                None
            }
        };
        let old = out.leds.insert(p.led, Some(show)).flatten();
        if let (Some(top), Some(old)) = (top, old) {
            // When the look it replaces started: the last start pushed for this LED.
            let old_start = (out.led_since.iter().rev())
                .find(|(l, _)| *l == p.led)
                .map_or(now, |(_, t)| *t);
            set.under(p.led, top, &old, now.saturating_sub(old_start));
        }
        out.led_since.push((p.led, start));
    }
}

/// One step without memory: what the profile gives for these inputs right now, as a first step would.
pub fn evaluate(profile: &Profile, inputs: &InputState) -> Outputs {
    Evaluator::default().step(profile, inputs, Duration::ZERO)
}

impl Evaluator {
    /// This PC's default times, at Switch on and each time the settings change while On: as a live edit, what's on stays on
    /// (a macro running ends with the times it started with). `profile`: the one that plays.
    pub fn set_times(&mut self, times: Times, profile: &Profile) {
        if times != self.times {
            self.times = times;
            self.edit_profile(profile, profile);
        }
    }

    /// The outputs for these inputs, at time `now` (any clock, as long as it only goes forward).
    pub fn step(&mut self, profile: &Profile, inputs: &InputState, now: Duration) -> Outputs {
        // Another profile without `new_profile()` first (no path does it today): started fresh, rather than its
        // per-action lists read out of bounds (the action count checked too). Cheap: a length and a sum of lengths.
        if self.one_sided.is_some()
            && (self.first.len() != profile.stacks.len() + 1
                || self.first.last().copied()
                    != Some(profile.stacks.iter().map(|s| s.actions.len()).sum()))
        {
            self.new_profile();
        }
        // How zones and conditions read their axis (Z2): known once the profile is loaded, presets mounted.
        if self.one_sided.is_none() {
            self.one_sided = Some(profile.one_sided_axes());
            self.find_sources(profile);
            self.prepare(profile);
        }
        // An add-on away (P22: sent to or read, not in the profile): its values read as nothing, as a device not in the
        // profile, even while another loaded profile runs it. A copy only then (a broken profile, its findings say so).
        let without_away: InputState;
        // A look first: an away add-on whose game isn't sending (the usual case) costs no copy.
        let inputs = if self.addons_away.is_empty()
            || !inputs.keys().any(|i| self.addons_away.contains(&i.device))
        {
            inputs
        } else {
            without_away = (inputs.iter())
                .filter(|(i, _)| !self.addons_away.contains(&i.device))
                .map(|(i, v)| (*i, *v))
                .collect();
            &without_away
        };
        let mut present = std::mem::take(&mut self.present);
        present.clear();
        for input in inputs.keys() {
            let d = input.device;
            // A handful of devices: a look through a short list beats hashing each input.
            if !present.contains(&d) && !d.is_virtual() {
                present.push(d);
            }
        }
        self.track_devices(profile, &present, now);
        self.present = present;
        // Merges are axes like any other from here on (zones can read them too), and zones are buttons like
        // any other: stacks, conditions and modes read them. Both on the side of the devices' inputs.
        let mut extra = std::mem::take(&mut self.extra);
        extra.clear();
        // The stepped axes first: a merge can read one. With none left (the last deleted, another profile), no press is spent.
        self.spent.clear();
        self.stepped_set = false;
        if !profile.stepped.is_empty() {
            self.add_stepped(profile, inputs, now, &mut extra);
        }
        if !profile.merges.is_empty() {
            self.add_merges(profile, inputs, &mut extra);
        }
        if !profile.zones.is_empty() {
            self.add_zones(profile, inputs, &mut extra);
        }
        let inputs = Inputs {
            real: inputs,
            extra: &extra,
        };
        // Cycles synced to the game (step 5): the game's state arms their next row, before any press is read.
        if !self.cycle_tags.is_empty() {
            self.sync_cycles(inputs);
        }
        let mut out = self.neutral.clone();
        // Before the step's own mode bookkeeping: an overlay let go or a toggle pressed again is a mode change too (Q6).
        let modes_before = self.active_modes();
        let used_up = self.before_step(profile, inputs, now);
        // The stacks in charge to work out again: the modes changed in this step, after the zones were read.
        self.zones_stale = self.effective.is_none() && !profile.zones.is_empty();
        // Put back after the stacks: nothing in between changes the modes.
        let effective = self.take_effective(profile);
        let mut switches: Vec<(Switch, InputRef)> = Vec::new();
        let mut leds_held = std::mem::take(&mut self.leds_held);
        // The earliest LED line still to come (an LED first named after a wait).
        let mut led_wake: Option<Duration> = None;
        leds_held.clear();
        // Macros (DESIGN.md "Macros, as built"): what their runs hold now goes to the outputs; the device
        // buttons they press run those buttons' stacks, nothing else (Q5).
        // A run frozen at a wait on the game whose stack is out of charge ends there (Q12).
        let simulated = self.run_macros(now, &mut out, false, Some(&effective), inputs);

        // The last live action per axis output wins (C10).
        let mut drivers: BTreeMap<AxisKey, Drive> = BTreeMap::new();
        // A stack's axis actions that drive (their input, what they give) and its modifiers at work, if it has any: put together
        // once all are seen.
        let mut driving: Vec<(AxisKey, usize, f64, f64)> = Vec::new();
        let mut modifying: Vec<(AxisKey, ModifierKind, Moved, f64)> = Vec::new();
        let mut showing = std::mem::take(&mut self.screen_claims);
        showing.clear();
        // A device back from a brief dropout: rare, so not looked for on every stack otherwise.
        let any_returned = !self.returned.is_empty();
        for &slot in &self.held_slots {
            self.game_seen[slot] = false;
        }
        for (s, stack) in profile.stacks.iter().enumerate() {
            let first = self.first[s];
            let game = self.game_stacks[s];
            // Every condition is looked at on every step, so hysteresis stays right.
            let stack_holds = self.holds(&stack.when, (s, None), inputs);
            let stack_ok = stack_holds && effective[s];
            // Its conditions' light, before its actions' (profile order).
            if let Some(plan) = &self.stack_light_plans[s] {
                light_step(
                    &mut self.stack_lights[s],
                    (plan, game),
                    stack_holds,
                    effective[s],
                    now,
                    &mut out,
                    &mut leds_held,
                    &mut led_wake,
                );
            }
            let mut physical = inputs.get(&stack.input).copied();
            // Its click moved a stepped axis: not a press for its own stack, even played late.
            if self.spent.contains(&stack.input) {
                physical = physical.map(|_| InputValue::Button(false));
            }
            // A macro pressing this button runs its stack too (but not its mode switches, Q5).
            let value = if simulated.contains(&stack.input) {
                Some(InputValue::Button(true))
            } else {
                physical
            };
            let active = matches!(
                value,
                Some(InputValue::Button(true)) | Some(InputValue::Hat(HatValue::Direction(_)))
            );
            if value.is_none() && self.frozen(stack.input) {
                // A brief dropout (D15): outputs neutral, the state kept for its return. A macro repeating
                // while held stops, as on a release.
                // Its "was active" stays as it was.
                for run in self.runs.iter_mut().filter(|r| r.action.0 == s) {
                    run.held = false;
                }
                // LEDs keep what they showed, as the state is kept; a sequence doesn't start again on the return.
                if stack_ok {
                    for slot in first..first + stack.actions.len() {
                        // Its actions' lights too, as they showed.
                        if let (Some(shown), Some(plan)) =
                            (self.lights[slot].shown, &self.light_plans[slot])
                        {
                            put_plan(&mut out, &mut leds_held, plan, shown, now, &mut led_wake);
                        }
                        let shows = self.screen_was_on(slot);
                        if let (Some(shown), Some(plan)) =
                            (self.led_shown[slot], &self.led_plans[slot])
                            && !shows
                        {
                            let list = if shown.held { &plan.on } else { &plan.off };
                            put_plan(&mut out, &mut leds_held, list, shown, now, &mut led_wake);
                        }
                        // What it shows on a screen too, its number and its light with it.
                        if stack.actions[slot - first].enabled && shows {
                            let (reads, light) = (ClaimReads::Kept, self.led_shown[slot]);
                            showing.push(Claim { slot, reads, light });
                        }
                    }
                }
                continue;
            }
            if any_returned
                && !self.own.contains(&stack.input)
                && self
                    .devices(&stack.input)
                    .iter()
                    .any(|d| self.returned.contains(d))
            {
                for t in self.trackers[first..first + stack.actions.len()]
                    .iter_mut()
                    .flatten()
                {
                    t.back();
                }
            }
            let pressed_now = active && !self.was_active[s];
            self.was_active[s] = active;
            // Its Screen actions that hold, read once its axis output is known: the last live one.
            let shown_from = showing.len();
            let mut live_axis = None;

            for (a, action) in stack.actions.iter().enumerate() {
                let action_ok = self.holds(&action.when, (s, Some(a)), inputs);
                let live = stack_ok && action_ok && action.enabled;
                let key = (s, a);
                let slot = first + a;
                // Its conditions' light (a linked action's: its shared condition's), lit while it runs (C17).
                if let Some(plan) = &self.light_plans[slot] {
                    light_step(
                        &mut self.lights[slot],
                        (plan, game),
                        action_ok,
                        stack_ok && action.enabled,
                        now,
                        &mut out,
                        &mut leds_held,
                        &mut led_wake,
                    );
                }
                // What it showed at the last step: the same look keeps its start (G14).
                let mut led_before = self.led_shown[slot].take();
                // An LED action "On each press": a press plays its list from the start, its last look
                // stays until the next press.
                let latched = matches!(&action.kind, ActionKind::Led { setup, on_press: true, .. }
                    if !setup.toggle && setup.pulse.is_none());
                // An LED action whose input is found pressed at a start (the first step, a new profile, an action a live
                // edit added, a device back), not pressed now: its list's end at once (DESIGN.md point 16, "An input
                // already pressed at a start": the gear lever down at Switch on shows green, no blink first).
                let mut led_at_start = false;
                // An LED action become live with its input already on (a mode entered while held): counted as a press.
                let mut entered_held = false;
                // A button action's press seen at a start (the first step, a device back): no game command goes out on it.
                let mut start_edge = false;
                // A press just turned a Screen's text.
                let mut turned = false;
                // A button action sees its input through its setup (inverted or not); the others as it is.
                let button = match value {
                    Some(InputValue::Button(b)) => Some(b),
                    _ => None,
                };
                let (on, pressed_now) = match &action.kind {
                    // Keys and mouse buttons behave like vJoy buttons, only their output differs.
                    ActionKind::Button { setup, .. }
                    | ActionKind::Key { setup, .. }
                    | ActionKind::Mouse { setup, .. }
                    | ActionKind::Game { setup, .. }
                    | ActionKind::Led { setup, .. } => {
                        // Offline: released, inverted or not (O7).
                        let seen = button.map(|b| b != setup.invert);
                        let e = self.trackers[slot].get_or_insert_default().step(
                            seen,
                            action.press.timed(&self.times),
                            now,
                        );
                        start_edge = e.rose && !e.rose_real;
                        if live {
                            // A wheel step is a click per press: no held, no pulse, no toggle.
                            if let ActionKind::Mouse { button, .. } = &action.kind
                                && button.is_wheel()
                                && (e.rose_real || e.short)
                            {
                                out.wheel += if *button == MouseButton::WheelUp {
                                    1
                                } else {
                                    -1
                                };
                            }
                            // Only real changes make pulses and toggles: not the first step, nor a device
                            // coming back (X8, D17).
                            if let Some(pulse) = setup.pulse {
                                let fires = (e.rose_real && pulse.on.fires(true))
                                    || (e.fell_real && pulse.on.fires(false));
                                if fires {
                                    let length = self.times.or(pulse.length, TimeOf::ButtonPress);
                                    self.pulses[slot].get_or_insert_default().add(now, length);
                                }
                            }
                            // Held at a start, not pressed now. A toggle doesn't count it (as its vJoy toggle
                            // on the same button: the two never disagree), "On each press" latches on.
                            let mut at_start = e.rose && !e.rose_real;
                            // **A mode entered while its input is held** is a start too, for an
                            // LED action: on, not just pressed, never seen pressed while live (C1 keeps vJoy, keys and
                            // macros from it; LEDs only show state). Its list's end at once, never a replay: the
                            // Master Arm LED lit with its switch on, not dark until the next press.
                            let is_led = matches!(action.kind, ActionKind::Led { .. });
                            let seen = if latched {
                                self.toggled[slot]
                            } else {
                                self.pressed[slot]
                            };
                            if is_led && !setup.toggle && e.on && !e.rose && !seen {
                                at_start = true;
                                entered_held = true;
                            }
                            // Not for a toggle: unchanged at a start, its "Press" list not cut to its end (an on toggle,
                            // its device back while held, skipped its blink).
                            led_at_start = at_start && !setup.toggle && is_led;
                            if setup.toggle && (e.rose_real || e.short) {
                                self.toggled[slot] = !self.toggled[slot];
                            } else if latched && (e.rose_real || e.short) {
                                self.toggled[slot] = true;
                                led_before = None;
                            } else if latched && at_start {
                                self.toggled[slot] = true;
                            } else if e.short && setup.pulse.is_none() {
                                // A short press is a click on its release (O10).
                                let length = self.times.get(TimeOf::ButtonPress);
                                self.pulses[slot].get_or_insert_default().add(now, length);
                            }
                        }
                        (e.on, e.rose || entered_held)
                    }
                    ActionKind::Cycle { rows } => {
                        // Out and back in, not cloned: nothing allocated on a step.
                        if let Some(setup) = self.cycles[slot].take() {
                            let e = self.trackers[slot].get_or_insert_default().step(
                                button,
                                crate::button::Press::Short(Some(setup.limit)),
                                now,
                            );
                            // Real releases only (not one held at a start, X8); never while the game is away: the
                            // position never moves without its click going out (as a macro, Q11).
                            if live && !self.away {
                                self.step_cycle(profile, slot, rows, &setup, e, now);
                            }
                            self.cycles[slot] = Some(setup);
                        }
                        (false, false)
                    }
                    // A step per press; held, more after a pause (never one held at a start, X8). From its press to its
                    // release, whatever conditions and modes do (C1), a late wake stepping once.
                    ActionKind::Brightness { turn } => {
                        let e = self.trackers[slot].get_or_insert_default().step(
                            button,
                            action.press.timed(&self.times),
                            now,
                        );
                        let next = &mut self.step_next[slot];
                        if live && (e.rose_real || e.short) {
                            out.brightness += turn.steps();
                            // As a keyboard's key (DESIGN.md "Brightness"), slower than a "Step": a level is only ten steps.
                            *next = (e.on).then_some(now + self.times.get(TimeOf::StepPause));
                        } else if !e.on || !action.enabled {
                            *next = None;
                        } else if next.is_some_and(|t| now >= t) {
                            out.brightness += turn.steps();
                            *next = Some(now + self.times.get(TimeOf::BrightnessEvery));
                        }
                        self.game_seen[slot] = true;
                        (e.on, e.rose)
                    }
                    // Once per press (never one held at a start, X8).
                    ActionKind::SetAxis(set) => {
                        let e = self.trackers[slot].get_or_insert_default().step(
                            button,
                            action.press.timed(&self.times),
                            now,
                        );
                        if live && (e.rose_real || e.short) {
                            self.set_stepped(profile, set);
                        }
                        (e.on, e.rose)
                    }
                    ActionKind::Switch(_) => {
                        // Mode switches read the physical button: a macro's press doesn't switch modes (Q5).
                        let physical_button = match physical {
                            Some(InputValue::Button(b)) => Some(b),
                            _ => None,
                        };
                        let e = self.trackers[slot].get_or_insert_default().step(
                            physical_button,
                            action.press.timed(&self.times),
                            now,
                        );
                        (e.on, e.rose || e.short)
                    }
                    ActionKind::Macro {
                        steps,
                        repeat,
                        preset,
                        ..
                    } => {
                        let e = self.trackers[slot].get_or_insert_default().step(
                            button,
                            action.press.timed(&self.times),
                            now,
                        );
                        // Like a click: only a real press starts it (not one held at the start, X8).
                        if live && (e.rose_real || e.short) {
                            let preset = preset.as_ref().map(crate::preset_store::PresetLink::key);
                            self.press_macro(profile, key, steps, preset.as_deref(), *repeat, now);
                        }
                        if let Some(run) = self.runs.iter_mut().find(|r| r.action == key) {
                            run.held = button == Some(true);
                        }
                        (e.on, e.rose)
                    }
                    // A Screen's two texts: each press shows the other one, as a toggle (never one held at a start, X8).
                    ActionKind::Screen(_) if self.screen_second(slot) == Second::Press => {
                        let e = self.trackers[slot].get_or_insert_default().step(
                            value.is_some().then_some(active),
                            action.press.timed(&self.times),
                            now,
                        );
                        if live && (e.rose_real || e.short) {
                            self.toggled[slot] = !self.toggled[slot];
                            turned = true;
                        }
                        (e.on, e.rose)
                    }
                    _ => (active, pressed_now),
                };
                // Release follows press (C1, C11): an action keeps its output while the input stays active.
                if !on || !action.enabled {
                    self.pressed[slot] = false;
                } else if pressed_now && live {
                    self.pressed[slot] = true;
                }
                let got_press = self.pressed[slot];

                // An action of the wrong kind for its input does nothing (Profile::validate reports it).
                match (&action.kind, value) {
                    (ActionKind::Axis { setup, .. }, Some(InputValue::Axis(v))) => {
                        // Smoothing follows the input even while the action isn't live, so it doesn't
                        // jump when it becomes live.
                        let v = if setup.smoothing == Smoothing::Off {
                            v
                        } else {
                            self.smoothers[slot]
                                .get_or_insert_with(|| Smoother::new(v, now))
                                .step(v, now, setup.smoothing.length(&self.times))
                        };
                        if live {
                            let out = match action.part {
                                Some(part) => setup.apply_travel(part_travel(v, part)),
                                None => setup.apply(v),
                            };
                            if let Some(k) = self.axis_key[slot] {
                                let drive = Drive {
                                    key,
                                    value: out,
                                    modified: [None; 2],
                                    much: [0.0; 2],
                                };
                                drivers.insert(k, drive);
                                live_axis = Some(k);
                                if !self.modifiers.is_empty() {
                                    driving.push((k, a, v, out));
                                }
                            }
                        }
                    }
                    (
                        kind @ (ActionKind::Saturation(Saturation { by, .. })
                        | ActionKind::Trim(Trim { by, .. })),
                        _,
                    ) => {
                        // The key it shows on, as long as its stack runs: 0 % while its conditions don't hold.
                        if stack_ok && action.enabled && self.shows_on_a_screen(slot) {
                            let turn = Turn {
                                second: false,
                                pressed: false,
                                game: false,
                            };
                            showing.push(Claim {
                                slot,
                                reads: ClaimReads::Now(value, None, turn),
                                light: led_before,
                            });
                        }
                        // Its knob read raw, as a merge reads its sources; briefly away, as it was.
                        let knob = by.and_then(|by| match inputs.get(&by) {
                            Some(InputValue::Axis(v)) => Some(*v),
                            _ => (self.frozen(by))
                                .then(|| self.modifiers[slot].and_then(|x| x.held))
                                .flatten(),
                        });
                        if let Some(x) = &mut self.modifiers[slot] {
                            x.held = knob;
                            if live && let (Some(k), Some(by), Some(knob)) = (x.key, *by, knob) {
                                let (kind, much) = match kind {
                                    ActionKind::Trim(t) => (ModifierKind::Trim, t.offset(knob)),
                                    ActionKind::Saturation(s) => {
                                        (ModifierKind::Saturation, s.strength(knob))
                                    }
                                    _ => continue,
                                };
                                modifying.push((k, kind, (a, by), much));
                            }
                        }
                    }
                    (ActionKind::Screen(x), value) => {
                        // On a zone: as long as the zone is, not where it's out (its gate closed, a mode with its own stack
                        // for its axis).
                        if live
                            && x.on.is_some()
                            && (active
                                || self.zone_in_play(profile, stack.input, &effective, inputs))
                        {
                            let second = match self.screen_second(slot) {
                                Second::Never => false,
                                Second::Press => self.toggled[slot],
                                Second::On => active,
                            };
                            let turn = Turn {
                                second,
                                pressed: turned,
                                game: game && second,
                            };
                            showing.push(Claim {
                                slot,
                                reads: ClaimReads::Now(value, None, turn),
                                light: led_before,
                            });
                        }
                    }
                    (ActionKind::Axis { .. }, _) => {
                        // Offline: starts again from the first value when it's back.
                        self.smoothers[slot] = None;
                    }
                    (
                        ActionKind::Button { setup, .. }
                        | ActionKind::Key { setup, .. }
                        | ActionKind::Mouse { setup, .. }
                        | ActionKind::Game { setup, .. }
                        | ActionKind::Led { setup, .. },
                        _,
                    ) => {
                        // A started pulse runs to its end, whatever conditions and modes do (O8).
                        let pulsing = self.pulses[slot].as_mut().is_some_and(|t| t.pressed(now));
                        let held = if setup.toggle {
                            // A toggle stays on while its device is offline, but its output is released
                            // meanwhile (D4).
                            button.is_some() && self.toggled[slot]
                        } else if latched {
                            button.is_some() && self.toggled[slot]
                        } else {
                            setup.pulse.is_none() && got_press
                        };
                        // A game command: an event on its output's edges, as a vJoy button's level would change (IDEAS.md
                        // "Output to the game", the review's point 2). Only an edge it made while in effect sends: not a
                        // start (the first step, a device back, a new profile or edit, its stack coming into effect), not
                        // its device gone. A held command (holdable, "while held"): a level from a real press to its
                        // release, never started by an edge nobody made (held at Switch on, a switch, a device back:
                        // IDEAS.md "Held commands"); no "Sends" (call 1). Stopped by any step that doesn't reach it
                        // (after the stacks).
                        if let ActionKind::Game { .. } = &action.kind
                            && let Some(command) = self.game_command[slot]
                            && (self.command_held[command as usize]
                                || self.game_act[slot].is_hold())
                        {
                            let level = pulsing || held;
                            let known = button.is_some();
                            if !known || !level {
                                self.game_on[slot] = false;
                            } else if live && !start_edge && self.game_was[slot] == Some(false) {
                                self.game_on[slot] = true;
                                self.held_turn += 1;
                                self.held_since[slot] = self.held_turn;
                            }
                            self.game_seen[slot] = true;
                            self.game_was[slot] = known.then_some(level);
                        } else if let ActionKind::Game { .. } = &action.kind
                            && let Some(command) = self.game_command[slot]
                        {
                            let act = self.game_act[slot];
                            let send = act.send_on();
                            let push = |out: &mut Outputs, on| {
                                out.game.push(GameSend {
                                    command,
                                    on,
                                    act: act.into(),
                                });
                            };
                            let level = pulsing || held;
                            let known = button.is_some();
                            let was = self.game_was[slot];
                            // Its release sends: "on press and release", or "on release" alone.
                            let both = matches!(send, SendOn::OnAndOff | SendOn::OnRelease);
                            if !known {
                                // Its device gone: nothing sent (a two-way switch's toggle would flip the game), its "on"
                                // forgotten.
                                self.game_on[slot] = false;
                            } else if level && live && !start_edge && was == Some(false) {
                                // "On release": nothing on the press, its release then follows it always.
                                if send != SendOn::OnRelease {
                                    push(&mut out, true);
                                }
                                self.game_on[slot] = both;
                                // A step held down goes on: a button held, or an axis in its zone until it leaves (K15).
                                // Never a toggle left on, a click, nor a switch resting on (inverted).
                                let goes_on = held && !setup.toggle && !setup.invert;
                                if matches!(act, Act::Step { .. }) && goes_on {
                                    self.step_next[slot] =
                                        Some(now + self.times.get(TimeOf::StepPause));
                                }
                            } else if !level
                                && both
                                && (self.game_on[slot] || (live && was == Some(true)))
                            {
                                // The "off" of an "on" that went out follows it always (its mode left, its conditions false
                                // or the action disabled meanwhile, as a vJoy button lets go: C1, O8); any other real
                                // "off" while live too (a two-way switch flipped back).
                                push(&mut out, false);
                                self.game_on[slot] = false;
                            }
                            // From its press to its release (C1), a late wake stepping once, never a burst.
                            if !known || !level {
                                self.step_next[slot] = None;
                            } else if self.step_next[slot].is_some_and(|t| now >= t) {
                                push(&mut out, true);
                                self.step_next[slot] =
                                    Some(now + self.times.get(TimeOf::StepEvery));
                            }
                            self.game_seen[slot] = true;
                            // Known even out of effect: there a press turns nothing on (C1) and a release still pairs with its
                            // "on"; a reset there lost the first real press after a mode came into effect (found with "on release").
                            self.game_was[slot] = known.then_some(level);
                        }
                        if pulsing || held {
                            match &action.kind {
                                ActionKind::Button { target, .. } => {
                                    out.buttons.insert(*target, true);
                                }
                                // Its neutral is there already: no copy of the keys.
                                ActionKind::Key { keys, .. } => {
                                    if let Some(held) = out.keys.get_mut(keys) {
                                        *held = true;
                                    }
                                }
                                ActionKind::Mouse { button, .. } if !button.is_wheel() => {
                                    out.mouse.insert(*button, true);
                                }
                                // Several actions holding one LED: the last one wins (C10).
                                // The game beats a press, a pressed one a released one, an LED's own action its group's (G7).
                                ActionKind::Led { .. } => {
                                    // Pressed at a start: its end, kept so while it stays on; a real press (its look
                                    // cleared above, or released before) plays the list in full.
                                    let settled = led_at_start
                                        || led_before.is_some_and(|b| b.held && b.settled);
                                    let mut shown = LedShown::next(led_before, true, settled, now);
                                    // Not a look kept once the game's input is off: any press shows over it.
                                    shown.game = game && on;
                                    if let Some(plan) = &self.led_plans[slot] {
                                        put_plan(
                                            &mut out,
                                            &mut leds_held,
                                            &plan.on,
                                            shown,
                                            now,
                                            &mut led_wake,
                                        );
                                    }
                                    self.led_was_on[slot] = true;
                                    self.led_shown[slot] = Some(shown);
                                }
                                _ => {}
                            }
                        } else if let ActionKind::Led { off, .. } = &action.kind
                            && !off.is_empty()
                            && live
                            && let Some(plan) = &self.led_plans[slot]
                        {
                            // An `off` sequence plays only after the LED was on: before, its last step (a start
                            // doesn't play "gear going up").
                            let settled = !self.led_was_on[slot];
                            let shown = LedShown::next(led_before, false, settled, now);
                            put_plan(
                                &mut out,
                                &mut leds_held,
                                &plan.off,
                                shown,
                                now,
                                &mut led_wake,
                            );
                            self.led_shown[slot] = Some(shown);
                        }
                    }
                    (ActionKind::Hat { target }, Some(InputValue::Hat(hat))) if got_press => {
                        out.hats.insert(*target, hat);
                    }
                    (ActionKind::Switch(switch), Some(InputValue::Button(_)))
                        if pressed_now && live && !used_up.contains(&stack.input) =>
                    {
                        switches.push((*switch, stack.input));
                    }
                    _ => {}
                }
            }
            for c in &mut showing[shown_from..] {
                if let ClaimReads::Now(_, axis, _) = &mut c.reads {
                    *axis = live_axis;
                }
            }
            // Its modifiers, on whichever curve drives their output, wherever they sit: the curve shaped by the saturation, then
            // the trim added.
            if !modifying.is_empty() {
                for &(k, a, v, plain) in &driving {
                    let on = |kind| {
                        (modifying.iter().rev().find(|x| x.0 == k && x.1 == kind))
                            .map(|&(.., by, much)| (by, much))
                    };
                    let (saturated, trimmed) =
                        (on(ModifierKind::Saturation), on(ModifierKind::Trim));
                    let action = &stack.actions[a];
                    let ActionKind::Axis { setup, .. } = &action.kind else {
                        continue;
                    };
                    if saturated.is_none() && trimmed.is_none() {
                        continue;
                    }
                    let mut value = match saturated {
                        Some((_, strength)) => {
                            let rest = self.rests[first + a];
                            crate::saturation::apply(setup, action.part, rest, v, strength)
                        }
                        None => plain,
                    };
                    if let Some((_, offset)) = trimmed {
                        let one_sided = self.reads_one_sided(k);
                        value = crate::trim::apply(setup, action.part, value, offset, one_sided);
                    }
                    let drive = Drive {
                        key: (s, a),
                        value,
                        modified: [saturated.map(|x| x.0), trimmed.map(|x| x.0)],
                        much: [saturated, trimmed].map(|x| x.map_or(0.0, |x| x.1)),
                    };
                    drivers.insert(k, drive);
                }
            }
            driving.clear();
            modifying.clear();
        }
        // A held command latched but not reached this step: let go, until a new press.
        let mut held_by: BTreeMap<u32, u64> = BTreeMap::new();
        for &slot in &self.held_slots {
            if !self.game_seen[slot] {
                self.game_on[slot] = false;
                self.game_was[slot] = None;
                self.step_next[slot] = None;
                continue;
            }
            let Some(command) = self.game_command[slot].filter(|_| self.game_on[slot]) else {
                continue;
            };
            let at = match self.game_act[slot] {
                Act::Hold(at) => Some(at),
                _ => None,
            };
            // Two buttons on one value: the last pressed's number, the other's again when it's let go.
            let turn = held_by.entry(command).or_insert(0);
            if self.held_since[slot] >= *turn {
                *turn = self.held_since[slot];
                out.game_held.insert(command, at);
            }
        }
        // The cycles' clicks, once every stack has stepped: a group's queue is its leader's, whichever of its stacks
        // took the press this step (O15). A started click runs to its end, whatever conditions and modes do (O8); a
        // device briefly offline holds nothing (D4).
        let leaders = std::mem::take(&mut self.cycle_leaders);
        for &(slot, s, a) in &leaders {
            let stack = &profile.stacks[s];
            if inputs.get(&stack.input).is_none() {
                continue;
            }
            let ActionKind::Cycle { rows } = &stack.actions[a].kind else {
                continue;
            };
            let pressed = self.cycle_clicks[slot].pressed(now);
            // A click just started (none at the last step, or another row): a one-shot sends then, once.
            let started = pressed.is_some() && self.cycle_pressed[slot] != pressed;
            self.cycle_pressed[slot] = pressed;
            if let Some(row) = pressed
                && let Some((target, _)) = rows.get(row).and_then(|r| r.click())
            {
                match target {
                    // A held one plays as a tap: held for its click, start and stop (K14).
                    crate::macros::Target::Game(command, act) => {
                        if let Some(at) = place_of(&self.command_places, command) {
                            if self.command_held[at] {
                                out.game_held.insert(at as u32, None);
                            } else if started && let Some(act) = self.step_plays(at, *act) {
                                out.game.push(GameSend {
                                    command: at as u32,
                                    on: true,
                                    act,
                                });
                            }
                        }
                    }
                    crate::macros::Target::VJoy(b) => {
                        out.buttons.insert(*b, true);
                    }
                    crate::macros::Target::Key(k) => {
                        if let Some(held) = out.keys.get_mut(k) {
                            *held = true;
                        }
                    }
                    crate::macros::Target::Mouse(m) => {
                        out.mouse.insert(*m, true);
                    }
                    // Refused when read (crate::cycle::check_rows).
                    crate::macros::Target::Device(_) => {}
                }
            }
        }
        self.cycle_leaders = leaders;
        // Before the switches: a stack out of charge in this step is a mode change.
        let left = |s: usize| effective.get(s) == Some(&false);
        let gone = |s: usize| {
            (profile.stacks.get(s)).is_none_or(|stack| inputs.get(&stack.input).is_none())
        };
        self.drive_axes(&drivers, now, &mut out, left, gone);
        self.effective = Some(effective);
        // After the axes: a value shown is this step's.
        if !self.screen_plans.is_empty() {
            let mut lights = screens::Lights {
                set: &mut leds_held,
                wake: &mut led_wake,
                now,
            };
            self.show_screens(&mut showing, &mut out, &mut lights);
        }
        self.screen_claims = showing;
        self.led_wake = led_wake;
        // The modes paint the LEDs no live button claims (DESIGN.md "LED control", step 3).
        // What's under an action's blink (its second half): a weaker action's look, else the mode's color.
        for (&led, &(_, under)) in &leds_held.below {
            if out
                .leds
                .get(&led)
                .is_some_and(|s| s.as_ref().is_some_and(shows_under))
            {
                out.led_under.push((led, under));
            }
        }
        for (led, show) in &self.paint {
            match out.leds.get_mut(led) {
                Some(state @ None) => *state = Some(show.clone()),
                Some(Some(top)) if shows_under(top) && !leds_held.below.contains_key(led) => {
                    out.led_under
                        .push((*led, show.color_at(Duration::ZERO, Color::OFF)));
                }
                _ => {}
            }
        }
        // In one order whatever the claims' map did: only a real change reaches the LED thread.
        out.led_under.sort_unstable_by_key(|(l, _)| *l);
        self.leds_held = leds_held;
        for pulse in &mut self.pulses {
            if pulse.as_ref().is_some_and(PulseTrain::is_empty) {
                *pulse = None;
            }
        }
        // Macros started by this step's presses go out now, not a step later (their device presses: next step).
        self.run_macros(now, &mut out, true, None, inputs);
        self.late_taps.retain(|&(_, end)| now < end);
        for &(command, _) in &self.late_taps {
            out.game_held.entry(command).or_insert(None);
        }
        // A "Set to" or a "Step" on a value being held is dropped: the hold wins (IDEAS.md "Value commands", answer 15).
        // What one value covers (a general throttle, each engine) is the add-on's to know.
        if !out.game.is_empty() && !out.game_held.is_empty() {
            let held = std::mem::take(&mut out.game_held);
            (out.game).retain(|s| s.act == StepAct::Send || !held.contains_key(&s.command));
            out.game_held = held;
        }
        self.extra = extra;
        self.apply_switches(profile, &switches);
        // A mode change stops repeating macros, after their current run (Q6).
        if self.active_modes() != modes_before {
            for run in &mut self.runs {
                if let Some(r) = &mut run.repeat {
                    r.stopping = true;
                }
            }
        }
        out
    }

    /// Which stacks are in charge, kept between updates, worked out again after a mode change together with the
    /// modes' LED colors: one place, so the colors never lag behind the stacks.
    pub(super) fn take_effective(&mut self, profile: &Profile) -> Vec<bool> {
        match self.effective.take() {
            Some(e) => e,
            None => {
                self.paint = led_paint(profile, self.modes.as_ref(), &self.times);
                self.stepped_on = stepped::stepped_on(profile, self.modes.as_ref());
                self.order_screens(profile);
                effective_stacks(profile, self.modes.as_ref())
            }
        }
    }

    /// When an output may change next without any input changing (a pulse starting or ending, a long press
    /// reaching its threshold), so the caller can step again in time.
    pub fn next_change(&self, now: Duration) -> Option<Duration> {
        let pulses = self
            .pulses
            .iter()
            .flatten()
            .filter_map(|t| t.next_change(now));
        let presses = self
            .trackers
            .iter()
            .flatten()
            .filter_map(|t| t.next_change(now));
        let macros = self.runs.iter().filter_map(|r| {
            // Frozen at a wait on the game: woken by the game's news (an input), never by the clock.
            if r.frozen.is_some() {
                return None;
            }
            if now < r.start {
                return Some(r.start);
            }
            // On its timeline from `base`, at its anchor `start`.
            Some(r.start + (r.steps.next_change(r.at(now))? - r.base))
        });
        // Smoothing still easing: look again soon.
        let easing = self
            .smoothers
            .iter()
            .flatten()
            .any(|s| !s.settled())
            .then_some(now + SMOOTHING_STEP);
        // An axis easing (a handover, or back to rest after a switch): its next value soon.
        let axes = self.axes_easing().then_some(now + SMOOTHING_STEP);
        // A device briefly offline turns gone (D15).
        let gone = self.missing.values().map(|&since| (since + GRACE).max(now));
        let cycles = self.cycle_clicks.iter().filter_map(|c| c.next_change(now));
        pulses
            .chain(presses)
            .chain(cycles)
            .chain(macros)
            .chain(easing)
            .chain(axes)
            .chain(gone)
            // A step held down.
            .chain(
                (self
                    .held_slots
                    .iter()
                    .filter_map(|&slot| self.step_next[slot]))
                .map(|t| t.max(now)),
            )
            // A stepped axis's button held down.
            .chain(self.stepped_next().map(|t| t.max(now)))
            .chain(self.late_taps.iter().map(|&(_, end)| end.max(now)))
            // An LED first named after a wait (DESIGN.md "The LED canvas", point 16).
            .chain(self.led_wake.filter(|&t| t > now))
            // A game state's pick waiting to be taken (M17).
            .chain(self.modes.as_ref().and_then(ModeState::game_state_due))
            // A mode change's zones and stacks (M18): the next step at once, never "until an input moves". In the game's
            // pick the stacks follow in the same step but its zones were read before; a switch action comes at the step's
            // end, its stacks left for the next.
            .chain((self.zones_stale || self.effective.is_none()).then_some(now))
            // An axis a button just set.
            .chain(self.stepped_set.then_some(now))
            .min()
    }

    /// The game commands the profile sends, each once: [`Outputs::game`]'s `command` is a place here.
    pub fn commands(&self) -> &[crate::game::command::GameCommand] {
        &self.commands
    }

    /// Another profile takes over: what conditions remember belongs to the old one and is dropped, but every
    /// axis output eases from where it is to its new value (C2), and the new profile's presses start fresh.
    pub fn new_profile(&mut self) {
        self.touched += 1;
        self.forget_left_axes();
        self.cond_held.clear();
        self.pressed.clear();
        self.was_active.clear();
        // No pulse carries over, and none fires on the swap itself (X8, O8).
        self.trackers.clear();
        self.toggled.clear();
        self.cycle_at.clear();
        self.game_was.clear();
        self.cycle_clicks.clear();
        self.cycle_tags.clear();
        self.zone_in.clear();
        // A profile switch stops every macro and lets go of what it held: the new profile starts clean.
        self.runs.clear();
        self.late_taps.clear();
        // Back to the middle (T6).
        self.stepped.clear();
        self.one_sided = None;
        self.smoothers.clear();
        self.pulses.clear();
        // Which devices are present or briefly offline is no profile state: it carries over (D15).
        // The new profile starts in its own start mode (M10).
        self.modes = None;
        self.effective = None;
        for state in self.axes.values_mut() {
            // No real action has this place: whatever drives it next is a change, hence eased.
            state.driver = NOBODY;
            state.kept = None;
        }
    }
}
