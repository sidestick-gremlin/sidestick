//! What lights a key in a Screen's window, without egui (tested anywhere): a list per part, "+", "×", another input's LED action edited
//! over the window, and where the Screen is in its stack once an action above it is gone (DESIGN.md "The Screen action", point 8; sketch
//! `docs/gui/screen-looks.html`).

use std::time::{Duration, Instant};

use sidestick_core::input::InputRef;
use sidestick_core::led::{Color, DeviceLed, KeyPart, LedState};
use sidestick_core::profile::{Action, ActionKind, LedLine, LedTarget, ModeId, zone_of};
use sidestick_core::screen::layout::{HEIGHT, seen};
use sidestick_core::screen::{DeviceScreen, Screen, Shows, ValueLook};
use sidestick_core::stack_edit::{NewAction, StackAt, StackEdit};

use crate::i18n::Words;
use crate::led_steps::{ends_on, leds_of, own_light, part_led};
use crate::model::{ActionLine, Command, DeviceView, Group, InputStack, KeyLit, LitBy, StackBlock};
use crate::screen_form as form;

/// How long the view may take to show an edit.
const SHOWN_IN: Duration = Duration::from_secs(2);

/// What the lists remember between frames.
#[derive(Debug, Clone, Default)]
pub struct LightsState {
    /// The part whose "+" list is open: Ctrl + press fills it.
    pub adding: Option<KeyPart>,
    /// A "+" list to open: a part of the picture nothing lights, clicked.
    pub open: Option<KeyPart>,
    /// The list open closes: an input was pressed.
    pub close: bool,
    pub find: String,
    pub refused: Option<Refused>,
    /// "+" on an input whose stack is another mode's, asked first (EDGE_CASES G31).
    pub ask: Option<Ask>,
    pending: Option<Pending>,
    /// Another input's LED action, edited over the window.
    pub other: Option<Other>,
    /// The light pointed at: the picture shows the key with it.
    pub pointed: Option<LightAt>,
    /// LED actions gone whole, for the Screen's own place ([`Place::removed`]).
    pub removed: Vec<Gone>,
    /// What "+" made since the window opened, each input's as it was before: a new Screen cancelled takes it away.
    added: Vec<Added>,
}

/// An input "+" lit from, and what it had before.
#[derive(Debug, Clone, PartialEq)]
struct Added {
    mode: ModeId,
    input: InputRef,
    made: Made,
    original: Action,
}

/// Which light: its stack, its action, what it's part of.
pub type LightAt = (StackAt, Option<usize>, LitBy);

pub fn at(l: &KeyLit) -> LightAt {
    (l.at, l.index, l.by)
}

/// Why "+" didn't take an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// It moves an axis by steps: its own stack doesn't run.
    Steps,
    /// Its device isn't in the profile.
    Away,
}

/// Whose stack takes the light: the mode it's in, a copy here, a new one here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    There,
    Copy,
    New,
}

/// "+" on an inherited input, waiting for the answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub stack: InputStack,
    /// The Screen's mode.
    mode: ModeId,
    target: LedTarget,
    part: KeyPart,
}

/// An LED action just added: its editor opens once the view shows it.
#[derive(Debug, Clone, PartialEq)]
struct Pending {
    mode: ModeId,
    input: InputRef,
    made: Made,
    part: KeyPart,
    since: Instant,
}

/// What "+" made for a light, that Cancel takes away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Made {
    /// A line at most: the action was there.
    Line,
    Action,
    /// The mode's own copy of the stack.
    Copy,
}

/// Why "+" added nothing to the LED action it opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Note {
    /// It's a preset's: a line more would change every button using it.
    Preset,
    /// It's turned off: nothing of it lights.
    Off,
}

/// What a click on a choice of "+" did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picked {
    /// The Screen's own input: its own light.
    Own,
    Done,
}

impl LightsState {
    /// Something is open over the window.
    pub fn busy(&self) -> bool {
        self.other.is_some() || self.ask.is_some() || self.pending.is_some()
    }

    /// "+" takes `input` for the part `part` of the key `key`, `this` the Screen's place.
    pub fn pick(
        &mut self,
        view: &DeviceView,
        this: StackAt,
        (key, part): (DeviceLed, KeyPart),
        input: InputRef,
        out: &mut Vec<Command>,
    ) -> Picked {
        self.refused = None;
        if input == this.input {
            return Picked::Own;
        }
        let zone = zone_of(input).is_some();
        if input.control.reads_as_axis() && !zone {
            // An axis that moves under the hand is let by.
            return Picked::Done;
        }
        if view.screens.steps.contains(&input) {
            self.refused = Some(Refused::Steps);
            return Picked::Done;
        }
        if !zone && !(view.devices.iter()).any(|d| d.id == input.device && d.used) {
            self.refused = Some(Refused::Away);
            return Picked::Done;
        }
        (self.adding, self.close) = (None, true);
        let Some(led) = part_led(key, part) else {
            return Picked::Done;
        };
        // "This key" where it's the input's own: it follows it, in a copy or a preset.
        let target = match own_light(&view.leds, input) == Some(key) {
            true => LedTarget::ThisKey(part),
            false => LedTarget::Led(led),
        };
        let Some(stack) = view.screens.stacks.iter().find(|s| s.at.input == input) else {
            let at = StackAt {
                input,
                block: 0,
                ..this
            };
            self.add((at, None), target, part, Made::Action, out);
            return Picked::Done;
        };
        if let Some((index, action)) = &stack.led {
            let note = match &action.kind {
                ActionKind::Led {
                    preset: Some(_), ..
                } => Some(Note::Preset),
                _ => (!action.enabled).then_some(Note::Off),
            };
            let has = step_of(view, action, own_light(&view.leds, input), led).is_some();
            if note.is_some() || has {
                let mut other = Other::new((stack.at, *index), action, part, Made::Line);
                other.note = note;
                self.other = Some(other);
                return Picked::Done;
            }
        }
        if stack.at.mode != this.mode {
            self.ask = Some(Ask {
                stack: stack.clone(),
                mode: this.mode,
                target,
                part,
            });
            return Picked::Done;
        }
        let made = match stack.led {
            Some(_) => Made::Line,
            None => Made::Action,
        };
        self.add((stack.at, stack.led.as_ref()), target, part, made, out);
        Picked::Done
    }

    /// The answer to [`Ask`]; None: Cancel.
    pub fn answer(&mut self, answer: Option<Answer>, out: &mut Vec<Command>) {
        let (Some(ask), Some(answer)) = (self.ask.take(), answer) else {
            return;
        };
        let input = ask.stack.at.input;
        let here = StackAt {
            mode: ask.mode,
            ..ask.stack.at
        };
        let led = ask.stack.led.as_ref();
        let (place, made) = match answer {
            Answer::There if led.is_some() => ((ask.stack.at, led), Made::Line),
            Answer::There => ((ask.stack.at, None), Made::Action),
            Answer::Copy => {
                out.push(Command::CopyStack {
                    mode: ask.mode,
                    input,
                });
                ((here, led), Made::Copy)
            }
            Answer::New => {
                out.push(Command::NewStack {
                    mode: ask.mode,
                    input,
                });
                ((StackAt { block: 0, ..here }, None), Made::Action)
            }
        };
        self.add(place, ask.target, ask.part, made, out);
    }

    /// A line more in the LED action there, else a new one.
    fn add(
        &mut self,
        (at, led): (StackAt, Option<&(usize, Action)>),
        target: LedTarget,
        part: KeyPart,
        made: Made,
        out: &mut Vec<Command>,
    ) {
        if let Some((index, action)) = led {
            let mut other = Other::new((at, *index), action, part, made);
            other.plus = true;
            if let ActionKind::Led { lines, .. } = &mut other.action.kind {
                lines.push(new_line(target));
            }
            self.other = Some(other);
            return;
        }
        out.push(Command::StackEdit {
            at,
            edit: StackEdit::Add(NewAction::Led(target)),
        });
        self.pending = Some(Pending {
            mode: at.mode,
            input: at.input,
            made,
            part,
            since: Instant::now(),
        });
    }

    /// Each frame: the action just added opens once the view shows it, the one open follows the profile's (an undo) and closes when it's
    /// gone from it. `editing`: its preset is edited for all.
    pub fn follow(&mut self, view: &DeviceView, held: bool, editing: bool) {
        let shown = |mode, input| {
            (view.screens.stacks.iter()).find(|s| (s.at.mode, s.at.input) == (mode, input))
        };
        if let Some(p) = &self.pending {
            let there = shown(p.mode, p.input).and_then(|s| Some((s.at, s.led.as_ref()?)));
            if let Some((at, (index, action))) = there {
                let mut other = Other::new((at, *index), action, p.part, p.made);
                other.plus = true;
                self.other = Some(other);
                self.pending = None;
            } else if p.since.elapsed() > SHOWN_IN {
                self.pending = None;
            }
        }
        if let Some(o) = &mut self.other {
            let now = shown(o.at.mode, o.at.input).and_then(|s| Some((s.at, s.led.as_ref()?)));
            if !o.follow(now.map(|(at, (i, a))| (at, *i, a)), held, editing) {
                self.other = None;
            }
        }
    }

    /// The editor open is done with: what "+" made is kept in mind, the first time on an input.
    pub fn close_other(&mut self) {
        let Some(o) = self.other.take().filter(|o| o.plus) else {
            return;
        };
        let (mode, input) = (o.at.mode, o.at.input);
        if !(self.added.iter()).any(|a| (a.mode, a.input) == (mode, input)) {
            self.added.push(Added {
                mode,
                input,
                made: o.made,
                original: o.original,
            });
        }
    }

    /// A new Screen is cancelled: what "+" made for it goes too, an LED action that was there back as it was. One gone meanwhile (Ctrl+Z,
    /// "×") is let be.
    pub fn undo_added(&mut self, view: &DeviceView) -> Vec<Command> {
        let mut out = Vec::new();
        for a in std::mem::take(&mut self.added) {
            let place = (a.mode, a.input);
            let stack = (view.screens.stacks.iter()).find(|s| (s.at.mode, s.at.input) == place);
            let Some((at, index)) = stack.and_then(|s| Some((s.at, s.led.as_ref()?.0))) else {
                continue;
            };
            out.push(match a.made {
                Made::Copy => Command::UseParentStack {
                    mode: a.mode,
                    input: a.input,
                },
                Made::Action => Command::StackEdit {
                    at,
                    edit: StackEdit::Remove(index),
                },
                Made::Line => Command::StackEdit {
                    at,
                    edit: StackEdit::Restore(index, Box::new(a.original)),
                },
            });
        }
        out
    }

    /// The editor open is cancelled: what's sent for it.
    pub fn cancel_other(&mut self, view: &DeviceView, editing: bool) -> Vec<Command> {
        let Some(o) = self.other.take() else {
            return Vec::new();
        };
        if o.made == Made::Action {
            self.gone(view, (o.at, o.index));
        }
        o.cancel(editing).into_iter().collect()
    }

    /// "×": the part taken off its LED action, which goes when it lights nothing else.
    pub fn take_off(&mut self, view: &DeviceView, l: &KeyLit, out: &mut Vec<Command>) {
        let Some((index, action)) = editable(view, l) else {
            return;
        };
        let edit = match without(view, action, l) {
            Some(left) => StackEdit::Replace(*index, Box::new(left)),
            None => {
                self.gone(view, (l.at, *index));
                StackEdit::Remove(*index)
            }
        };
        out.push(Command::StackEdit { at: l.at, edit });
        self.pointed = None;
    }

    fn gone(&mut self, view: &DeviceView, (at, index): (StackAt, usize)) {
        let stack = view.screens.stacks.iter().find(|s| s.at == at);
        self.removed.push(Gone {
            at,
            index,
            alone: stack.is_some_and(|s| s.alone),
        });
    }
}

fn new_line(target: LedTarget) -> LedLine {
    LedLine::Show {
        targets: vec![target],
        show: LedState::Solid(crate::led_steps::NEW_COLOR),
    }
}

/// Another input's LED action, edited over the Screen's window: each change saved at once, Cancel puts it back.
#[derive(Debug, Clone)]
pub struct Other {
    pub at: StackAt,
    pub index: usize,
    pub action: Action,
    /// As last sent.
    pub sent: Action,
    /// As it was before "+" or the click: what Cancel puts back.
    original: Action,
    made: Made,
    /// Opened by "+" adding to it, not by a click on a light.
    plus: bool,
    waiting: Option<Instant>,
    /// The view has shown it: gone from it, it closes.
    seen: bool,
    since: Instant,
    pub part: KeyPart,
    pub note: Option<Note>,
    /// Just opened: put on top of the window, on the step that lights the part.
    pub fresh: bool,
}

impl Other {
    fn new((at, index): (StackAt, usize), action: &Action, part: KeyPart, made: Made) -> Self {
        let mut original = action.clone();
        // Seen by the user now: its orange line goes, as in any editor.
        if let ActionKind::Led { was_preset, .. } = &mut original.kind {
            *was_preset = None;
        }
        Self {
            at,
            index,
            action: original.clone(),
            sent: action.clone(),
            original,
            made,
            plus: false,
            waiting: None,
            seen: false,
            since: Instant::now(),
            part,
            note: None,
            fresh: true,
        }
    }

    /// A light of the list, clicked.
    pub fn open(l: &KeyLit, (index, action): &(usize, Action)) -> Self {
        Self::new((l.at, *index), action, l.part, Made::Line)
    }

    /// The action as the profile has it now (None: not there). False: gone, nothing left to edit.
    fn follow(
        &mut self,
        shown: Option<(StackAt, usize, &Action)>,
        held: bool,
        editing: bool,
    ) -> bool {
        let Some((at, index, shown)) = shown else {
            return !self.seen && self.since.elapsed() < SHOWN_IN;
        };
        (self.seen, self.at, self.index) = (true, at, index);
        if held || editing || self.action != self.sent {
            return true;
        }
        if let Some(since) = self.waiting {
            if *shown != self.sent && since.elapsed() < Duration::from_secs(1) {
                return true;
            }
            self.waiting = None;
        }
        if *shown != self.sent {
            self.action = shown.clone();
            self.sent = shown.clone();
        }
        true
    }

    /// Its change to send, once the mouse is up.
    pub fn change(&mut self, held: bool) -> Option<Command> {
        if held || self.action == self.sent {
            return None;
        }
        self.sent = self.action.clone();
        self.waiting = Some(Instant::now());
        Some(Command::StackEdit {
            at: self.at,
            edit: StackEdit::Replace(self.index, Box::new(self.action.clone())),
        })
    }

    fn cancel(mut self, editing: bool) -> Option<Command> {
        let edit = match self.made {
            Made::Action => StackEdit::Remove(self.index),
            Made::Copy => {
                return Some(Command::UseParentStack {
                    mode: self.at.mode,
                    input: self.at.input,
                });
            }
            Made::Line => {
                if let (
                    ActionKind::Led {
                        preset: Some(now), ..
                    },
                    ActionKind::Led {
                        preset: Some(was), ..
                    },
                ) = (&self.action.kind, &mut self.original.kind)
                    && now.id == was.id
                {
                    // Renamed meanwhile, every link followed. Edited for all, its lists come back through its file.
                    was.clone_from(now);
                    if editing {
                        return None;
                    }
                }
                if self.sent == self.original {
                    return None;
                }
                StackEdit::Restore(self.index, Box::new(self.original))
            }
        };
        Some(Command::StackEdit { at: self.at, edit })
    }
}

/// The LED action a light of the list is, when its editor opens here. None: a condition's light, another Screen's, a second LED action
/// written by hand in one stack (G13): a click goes there.
pub fn editable<'a>(view: &'a DeviceView, l: &KeyLit) -> Option<&'a (usize, Action)> {
    if l.by != LitBy::Leds {
        return None;
    }
    let stack = view.screens.stacks.iter().find(|s| s.at == l.at)?;
    stack.led.as_ref().filter(|(i, _)| Some(*i) == l.index)
}

/// Whether "×" shows: never on a light from a group or a preset, it would change lights the user doesn't see here; nor when a
/// condition's light on the action would go with it.
pub fn can_take_off(view: &DeviceView, l: &KeyLit) -> bool {
    l.group.is_none()
        && !l.preset
        && editable(view, l)
            .is_some_and(|(_, a)| a.when.light.is_empty() || without(view, a, l).is_some())
}

/// The LED action with this light's part taken off. None: it lights nothing else.
fn without(view: &DeviceView, action: &Action, l: &KeyLit) -> Option<Action> {
    let led = part_led(l.on.light()?, l.part)?;
    let own = own_light(&view.leds, l.at.input);
    let mut action = action.clone();
    let (lines, off) = action.kind.led_lists_mut()?;
    drop_led(lines, own, led);
    drop_led(off, own, led);
    (lines.iter().chain(off.iter()))
        .any(|l| !l.targets().is_empty())
        .then_some(action)
}

/// `led` out of a list's lines, a line left with nothing gone.
pub fn drop_led(list: &mut Vec<LedLine>, own: Option<DeviceLed>, led: DeviceLed) {
    list.retain_mut(|l| match l {
        LedLine::Show { targets, .. } => {
            targets.retain(|t| t.on_key(own) != LedTarget::Led(led));
            !targets.is_empty()
        }
        LedLine::Wait(..) => true,
    });
}

/// The step that lights `led`, the last one there: in its "on" list (true) first, else in its "off" one.
pub fn step_of(
    view: &DeviceView,
    action: &Action,
    own: Option<DeviceLed>,
    led: DeviceLed,
) -> Option<(bool, usize)> {
    let (lines, off) = action.kind.led_lists();
    let last = |list: &[LedLine]| {
        (list.iter()).rposition(|l| (l.targets().iter()).any(|t| covers(view, t, own, led)))
    };
    (last(lines).map(|i| (true, i))).or_else(|| last(off).map(|i| (false, i)))
}

fn covers(view: &DeviceView, t: &LedTarget, own: Option<DeviceLed>, led: DeviceLed) -> bool {
    leds_of(&view.leds, &t.on_key(own)).contains(&led)
}

/// What `led` shows with a step of a list open: the list played up to the wait after that step; none open, to its end.
pub fn at_step(
    view: &DeviceView,
    list: &[LedLine],
    step: Option<usize>,
    own: Option<DeviceLed>,
    led: DeviceLed,
) -> Option<LedState> {
    let end = step.and_then(|n| {
        let wait = |l: &LedLine| matches!(l, LedLine::Wait(..));
        Some(n + 1 + list.get(n + 1..)?.iter().position(wait)?)
    });
    let list = &list[..end.unwrap_or(list.len())];
    ends_on(list, |t| covers(view, t, own, led)).map(LedState::settled)
}

/// A light of a list.
#[derive(Debug, Clone)]
pub struct Row<'a> {
    /// None: the Screen's own.
    pub lit: Option<&'a KeyLit>,
    /// Its color, or one for each state, off then on (None: nothing in that one).
    pub looks: Vec<Option<LedState>>,
}

/// What lights the part of the Screen's key in this mode, the winner first (EDGE_CASES G7).
pub fn rows<'a>(
    view: &'a DeviceView,
    s: &Screen,
    this: (StackAt, usize),
    part: KeyPart,
) -> Vec<Row<'a>> {
    let Some(on) = s.on else {
        return Vec::new();
    };
    let mut rows: Vec<((u8, bool, usize), Row)> = (form::lit(&view.screens, on, this).enumerate())
        .filter(|(_, l)| l.part == part)
        .map(|(i, l)| {
            let [off, on] = l.looks.clone();
            let looks = match off {
                None => vec![on],
                off => vec![off, on],
            };
            // Among equals a Screen's wins, then the last one.
            let place = (l.rank, l.by == LitBy::Screen, i);
            (
                place,
                Row {
                    lit: Some(l),
                    looks,
                },
            )
        })
        .collect();
    if let Some((held, looks)) = own_looks(view, s, part) {
        let game = form::from_game(view, this.0.input);
        let rank = sidestick_core::eval::led_rank(false, held, game);
        rows.push(((rank, true, usize::MAX), Row { lit: None, looks }));
    }
    rows.sort_by_key(|(place, _)| std::cmp::Reverse(*place));
    rows.into_iter().map(|(_, row)| row).collect()
}

/// The Screen's own looks on a part, one per text, and whether its second text has one.
fn own_looks(
    view: &DeviceView,
    s: &Screen,
    part: KeyPart,
) -> Option<(bool, Vec<Option<LedState>>)> {
    let key = s.key_light()?;
    let led = part_led(key, part)?;
    let look = |list: &[LedLine]| {
        (list.iter().rev()).find_map(|l| match l {
            LedLine::Show { targets, show } => (targets.iter())
                .any(|t| covers(view, t, Some(key), led))
                .then(|| show.clone()),
            LedLine::Wait(..) => None,
        })
    };
    let first = look(&s.light.off);
    let second = s.again.as_ref().and_then(|_| look(&s.light.lines));
    if first.is_none() && second.is_none() {
        return None;
    }
    let held = second.is_some();
    Some(match s.again {
        Some(_) if first.is_none() => (held, vec![second]),
        Some(_) => (held, vec![first, second]),
        None => (false, vec![first]),
    })
}

/// The parts a Screen's key has with its look: no data on a text.
pub fn parts(s: &Screen) -> Vec<KeyPart> {
    (KeyPart::ALL.into_iter())
        .filter(|p| *p != KeyPart::Data || s.shows.has_data())
        .collect()
}

/// An input in words, its device's name first: "Throttle Button 5", "MSFS Gear is Up", "Zone Low".
pub fn input_name(w: &Words, view: &DeviceView, input: InputRef) -> String {
    if let Some(z) = zone_of(input) {
        let name = view.zones.get(z).map_or("", |z| z.name.as_str());
        return w.get("device.by_zone", &[("name", name)]);
    }
    let device = view.devices.iter().find(|d| d.id == input.device);
    let device = device.map_or("", |d| tab(d));
    let input = crate::describe::input_at(w, &view.games, input);
    w.get("device.by_input", &[("device", device), ("input", &input)])
}

/// The user's name for it, else the add-on's game in short, as the engine's side names it on a light's line.
fn tab(d: &crate::model::DeviceTab) -> &str {
    match d.label.as_str() {
        "" => &d.short,
        label => label,
    }
}

/// A light's name in the list: its input's, with what it is when it isn't that input's LED action or when the Screen is on it too.
pub fn name(w: &Words, view: &DeviceView, this: StackAt, l: &KeyLit) -> String {
    let input = form::from(w, view, &l.from, l.at.input);
    let key = match l.by {
        LitBy::Leds if l.at.input != this.input => return input,
        LitBy::Leds => "screen.light_leds",
        LitBy::Screen => "screen.light_screen",
        LitBy::Condition => "screen.light_condition",
    };
    w.get(key, &[("input", &input)])
}

/// What "+" offers under its search: the Screen's own input first, then the games' states and the zones, by name; not what lights the
/// part already. `own`: the Screen's input in words.
pub fn choices(
    w: &Words,
    view: &DeviceView,
    s: &Screen,
    this: (StackAt, usize),
    own: &str,
    part: KeyPart,
    find: &str,
) -> Vec<(InputRef, String)> {
    let rows = rows(view, s, this, part);
    let has = |input| {
        (rows.iter())
            .filter_map(|r| r.lit)
            .any(|l| l.by == LitBy::Leds && l.at.input == input)
    };
    let used = |id| (view.devices.iter()).find(|d| d.id == id && d.used);
    let states = (view.games.iter()).filter_map(|g| {
        use crate::model::NameCheck;
        used(g.input.device)?;
        let state = !g.input.control.reads_as_axis() && g.check != NameCheck::Missing;
        state.then(|| (g.input, input_name(w, view, g.input)))
    });
    let zones = (view.screens.zones.iter()).filter_map(|(input, on)| {
        let zone = view.zones.get(zone_of(*input)?)?;
        let axis = zone.axis.unwrap_or(*input);
        let axis = form::from(w, view, on, axis);
        let args = [("zone", zone.name.as_str()), ("axis", &axis)];
        Some((*input, w.get("screen.light_zone", &args)))
    });
    let mut all: Vec<_> = (states.chain(zones))
        .filter(|(input, _)| *input != this.0.input && !has(*input))
        .collect();
    all.sort_by_cached_key(|(_, name)| crate::add_list::place(name));
    if !rows.iter().any(|r| r.lit.is_none()) {
        let key = match s.again {
            Some(_) => own.to_string(),
            None => w.get("screen.light_always", &[("input", own)]),
        };
        all.insert(0, (this.0.input, key));
    }
    let find = crate::add_list::place(find.trim());
    all.retain(|(_, name)| crate::add_list::place(name).contains(&find));
    all
}

/// What a picture's part shows, the light on top first: a blink's dark half shows the next one.
pub fn stacked(
    view: &DeviceView,
    s: &Screen,
    this: (StackAt, usize),
    second: bool,
    pointed: Option<LightAt>,
    part: KeyPart,
) -> Vec<LedState> {
    let Some(on) = s.on else {
        return Vec::new();
    };
    let over = pointed.and_then(|p| {
        let l = form::lit(&view.screens, on, this).find(|l| at(l) == p && l.part == part)?;
        l.looks[1].clone().or_else(|| l.looks[0].clone())
    });
    (over.into_iter())
        .chain(form::light(view, s, second, part))
        .chain(under(view, on, part))
        .collect()
}

/// The modes' color or the device's own, under the background's lights.
pub fn under(view: &DeviceView, on: DeviceScreen, part: KeyPart) -> Option<LedState> {
    let paint = form::under(view, on).filter(|_| part == KeyPart::Background)?;
    Some(paint.show.clone())
}

/// The color of lights one over another at `now`, and when it next changes. None: no light.
pub fn color(stack: &[LedState], now: Duration) -> (Option<Color>, Option<Duration>) {
    let mut color = None;
    for show in stack.iter().rev() {
        color = Some(show.color_at(now, color.unwrap_or(Color::OFF)));
    }
    let next = stack.iter().filter_map(|l| l.next_change(now)).min();
    (color, next)
}

/// Which part of a key's picture is at (`x`, `y`), from 0 to 1 across what's seen of it.
pub fn part_at(s: &Screen, x: f32, y: f32) -> KeyPart {
    let side = seen(HEIGHT).width;
    if let Some(part) = sidestick_draw::part_at(&s.shows, x * side, y * side) {
        return part;
    }
    // Its number in the middle, or that and what's under it.
    let data = match &s.shows {
        Shows::Value {
            look: ValueLook::Number,
            ..
        } => 0.25..0.75,
        Shows::Value { .. } => 0.25..0.95,
        Shows::Text(_) | Shows::Icon { .. } | Shows::Picture { .. } => 0.0..0.0,
    };
    let edge = [x, y, 1.0 - x, 1.0 - y].into_iter().fold(1.0, f32::min) * side;
    // Wider than the frame drawn: a thin thing to point at.
    if edge < 9.0 {
        KeyPart::Ring
    } else if data.contains(&y) {
        KeyPart::Data
    } else {
        KeyPart::Background
    }
}

/// An LED action gone whole: where it was, and whether it was all its stack had.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gone {
    pub at: StackAt,
    pub index: usize,
    pub alone: bool,
}

/// The Screens of `at`'s input in its mode, as the view shows them, in order.
pub fn screens_of(view: &DeviceView, at: StackAt) -> Vec<(StackAt, usize)> {
    places(view, at, |g| {
        (g.actions.iter())
            .filter(|a| Screen::of(&a.full).is_some())
            .collect()
    })
}

/// Its saturations and its trims, whether they show on a key or not.
pub fn modifiers_of(view: &DeviceView, at: StackAt) -> Vec<(StackAt, usize)> {
    places(view, at, |g| g.modifiers.iter().collect())
}

fn places(
    view: &DeviceView,
    at: StackAt,
    of: impl Fn(&Group) -> Vec<&ActionLine>,
) -> Vec<(StackAt, usize)> {
    let blocks = view.stack.iter().flat_map(|s| &s.blocks);
    let all = blocks.flat_map(|b| std::iter::once(b).chain(b.zones.iter().flat_map(|z| &z.blocks)));
    let screens =
        |b: &StackBlock| -> Vec<usize> { b.groups.iter().flat_map(&of).map(|a| a.index).collect() };
    let mut found: Vec<_> = all
        .filter_map(|b| Some((b.at?, b)))
        .filter(|(b, _)| (b.input, b.mode) == (at.input, at.mode))
        .flat_map(|(at, b)| screens(b).into_iter().map(move |i| (at, i)))
        .collect();
    found.sort_by_key(|(at, i)| (at.block, *i));
    found
}

/// Where the Screen being edited is: its place changes when an action above it in its own stack goes or comes back (an LED action
/// taken off, Ctrl+Z). Known by its rank among its input's Screens, which those never change: followed by its number alone, the window
/// would show the next action and its Cancel would write over it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Place {
    nth: Option<usize>,
    /// Moved here, the view not showing it yet.
    moved: Option<Instant>,
}

impl Place {
    /// `this` moved to where the view shows it (`screens`, [`screens_of`]). Where the view has it now, which is another place while an
    /// edit is on its way.
    pub fn follow(
        &mut self,
        this: &mut (StackAt, usize),
        screens: &[(StackAt, usize)],
    ) -> (StackAt, usize) {
        let nth = match self.nth {
            Some(n) => n,
            None => match screens.iter().position(|s| s == this) {
                Some(n) => *self.nth.insert(n),
                None => return *this,
            },
        };
        let Some(&shown) = screens.get(nth) else {
            return *this;
        };
        let late = |since: Instant| since.elapsed() > SHOWN_IN;
        if shown == *this || self.moved.is_none_or(late) {
            (*this, self.moved) = (shown, None);
        }
        shown
    }

    /// An edit of its own is on its way: what the view shows isn't it yet.
    pub fn moving(&self) -> bool {
        self.moved.is_some()
    }

    /// An action taken away: the edits sent next go to its new place at once.
    pub fn removed(&mut self, (at, index): &mut (StackAt, usize), gone: Gone) {
        if (gone.at.input, gone.at.mode) != (at.input, at.mode) {
            return;
        }
        if gone.at.block == at.block && gone.index < *index {
            *index -= 1;
        } else if gone.at.block < at.block && gone.alone {
            // Its stack went with it.
            at.block -= 1;
        } else {
            return;
        }
        self.moved = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests;
