//! What each screen shows (DESIGN.md "The Screen action"): the Screen actions that hold at a step, resolved once the axes are
//! driven, so a value is this step's. A level, as an LED: it comes and goes with its stack.
//!
//! On one screen, one action shows: the top mode's that has one running (two in one mode, G27: the last in the profile, C10), its words
//! and its light. **One state for both**: which of its two texts shows says which of its light's two lists plays.

use std::cmp::Reverse;
use std::sync::Arc;
use std::time::Duration;

use super::{AxisKey, Evaluator, LedClaims, LedShown, Outputs, put_plan};
use crate::input::{Control, InputRef, InputValue};
use crate::led::Color;
use crate::modifier::{Modifier, ModifierKind};
use crate::profile::{ActionKind, ModeId, Profile, zone_of};
use crate::saturation::Saturation;
use crate::screen::{
    DeviceScreen, Ends, Face, Icon, OwnPicture, Scale, ScreenId, ScreenShow, Shows, Source,
    ValueLook, steady,
};
use crate::stepped::{output_decimals, place_decimals, stepped_of, trim_decimals};
use crate::times::TimeOf;
use crate::travel::{Reading, Travel, shown_range};

/// A Screen action worked out at prepare: nothing of the profile is read, no text made, on a step.
#[derive(Debug)]
pub(super) struct ScreenPlan {
    on: DeviceScreen,
    stack: usize,
    pub second: Second,
    reads: Reads,
    source: Source,
    /// The second text.
    again: Arc<str>,
    name: Arc<str>,
    unit: Arc<str>,
    /// After exactly 1 ("notch").
    unit_one: Arc<str>,
    decimals: u8,
    /// A text's: the words are its name.
    drawing: Drawing,
    look: ValueLook,
    /// A game's number's own, typed by the user.
    scale: Option<Scale>,
    marks: Arc<[(i64, i64)]>,
    background: Option<Color>,
    stays: Option<Duration>,
    /// What it reads is moved by steps: it never trembles, so its number follows each click, with no margin.
    steps: bool,
}

/// What a text is the name of.
#[derive(Debug)]
enum Drawing {
    None,
    Icon(Icon),
    /// The user's own, the first text's and the second's.
    Pictures([OwnPicture; 2]),
}

/// When a Screen's second text shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Second {
    /// It has none.
    Never,
    /// Each press shows the other one (a button, a hat).
    Press,
    /// While its input is on (a zone, a game's state).
    On,
}

#[derive(Debug)]
enum Reads {
    Text(Arc<str>),
    /// What the game gets: the stack's live axis output, this one (its last) when none is.
    Output(AxisKey),
    /// What these saturations or these trims, one knob's, make of their outputs (the last that has one in it now), up to `max` %.
    Amount {
        of: ModifierKind,
        on: Vec<(AxisKey, (usize, usize))>,
        max: i64,
        /// Built into them: 0 % while none is in an output. Else on the knob, a dash while it's away.
        built_in: bool,
    },
    /// An axis where it is, or a game's value.
    Input(Reading),
    Number,
}

/// What a Screen action keeps between steps.
#[derive(Debug, Default)]
pub(super) struct ScreenState {
    /// It held at the last step: what a short dropout keeps (D15).
    pub on: bool,
    /// Its second text showed.
    second: bool,
    /// The number drawn, in last digits.
    drawn: Option<i64>,
    /// What it can read, or has read since On.
    widest: Option<(i64, i64)>,
}

/// A Screen action that holds at this step.
#[derive(Debug, Clone, Copy)]
pub(super) struct Claim {
    pub slot: usize,
    pub reads: ClaimReads,
    /// What its light showed at the last step.
    pub light: Option<LedShown>,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum ClaimReads {
    /// Its device briefly away (D15): as it showed.
    Kept,
    /// Its input's value now, and the last axis output live in its stack.
    Now(Option<InputValue>, Option<AxisKey>, Turn),
}

/// Which of its texts shows at this step.
#[derive(Debug, Clone, Copy)]
pub(super) struct Turn {
    pub second: bool,
    /// A press just turned it.
    pub pressed: bool,
    /// Its input is a game's and it's on: its light beats a press (G7).
    pub game: bool,
}

/// Where the lights go: the LEDs set at this step, and when the next one is to come.
pub(super) struct Lights<'a> {
    pub set: &'a mut LedClaims,
    pub wake: &'a mut Option<Duration>,
    pub now: Duration,
}

impl Evaluator {
    /// Once per profile, after the axes' keys ([`Evaluator::axis_key`]). Empty lists when the profile shows nothing.
    pub(super) fn prepare_screens(&mut self, profile: &Profile, neutral: &mut Outputs) {
        self.screen_plans.clear();
        self.screens.clear();
        self.screen_slots.clear();
        self.screen_order.clear();
        self.screen_claims.clear();
        if profile.screens().next().is_none() {
            return;
        }
        let first = self.first.clone();
        let slots = first.last().copied().unwrap_or(0);
        self.screen_plans.resize_with(slots, || None);
        self.screens.resize_with(slots, Default::default);
        for (s, a, screen) in profile.screens() {
            let Some(on) = screen.on else {
                continue;
            };
            neutral.screens.insert(on, None);
            let stack = &profile.stacks[s];
            // Its stack's last output that's on: what it reads when none is live, at its rest.
            let output = || {
                (stack.actions.iter().enumerate().rev())
                    .filter(|(_, x)| x.enabled && matches!(x.kind, ActionKind::Axis { .. }))
                    .find_map(|(i, _)| self.axis_key[first[s] + i])
            };
            let own = Modifier::of(&stack.actions[a]);
            let (look, ends) = match &screen.shows {
                Shows::Value { look, ends, .. } => (*look, *ends),
                _ => (ValueLook::Number, Ends::default()),
            };
            let drawing = match &screen.shows {
                Shows::Text(_) | Shows::Value { .. } => Drawing::None,
                Shows::Icon { icon, .. } => Drawing::Icon(icon.clone()),
                Shows::Picture {
                    picture, second, ..
                } => {
                    let second = second.as_ref().unwrap_or(picture);
                    Drawing::Pictures([picture, second].map(OwnPicture::clone))
                }
            };
            let (reads, name, decimals) = match &screen.shows {
                Shows::Value { name, .. } if own.is_some() => {
                    (self.reads_own(profile, (s, a)), name.as_str(), 0)
                }
                Shows::Text(t) => (Reads::Text(text(t, on.screen)), "", 0),
                Shows::Icon { name, .. } | Shows::Picture { name, .. } => {
                    (Reads::Text(name.trim().into()), "", 0)
                }
                Shows::Value {
                    name,
                    raw,
                    decimals,
                    ..
                } => {
                    let where_it_is = || Reads::Input(profile.reading(stack.input));
                    let trimmed = || self.reads_trim(profile, stack.input);
                    match stack.input.control {
                        Control::Number(_) => (Reads::Number, name.as_str(), *decimals),
                        _ if *raw => (where_it_is(), name.as_str(), 0),
                        _ => (
                            (output().map(Reads::Output))
                                .or_else(trimmed)
                                .unwrap_or_else(where_it_is),
                            name.as_str(),
                            0,
                        ),
                    }
                }
            };
            // On an axis moved by steps, enough decimals for each click to show.
            let moving = own.map_or(Some(stack.input), |m| m.by);
            let moved = moving.and_then(stepped_of);
            let decimals = match moved.and_then(|i| profile.stepped.get(i)) {
                Some(moved) => self.click_decimals(profile, s, moved.clicks, &reads),
                None => decimals,
            };
            self.screen_slots.push(first[s] + a);
            let marks = match look.has_marks() {
                true => marks(profile, s, &reads, decimals),
                false => Arc::default(),
            };
            let (unit, unit_one) = unit_of(profile, stack.input);
            self.screen_plans[first[s] + a] = Some(ScreenPlan {
                on,
                stack: s,
                second: match &screen.again {
                    None => Second::Never,
                    Some(_) if zone_of(stack.input).is_some() || stack.input.device.is_game() => {
                        Second::On
                    }
                    Some(_) => Second::Press,
                },
                again: match (&screen.again, &reads) {
                    // Empty: the same words, only the light changes.
                    (Some(t), Reads::Text(first)) if t.trim().is_empty() => first.clone(),
                    (Some(t), _) => t.trim().into(),
                    (None, _) => "".into(),
                },
                source: match &reads {
                    Reads::Output(_) => Source::Made(stack.mode, stack.input, None),
                    Reads::Amount { of, .. } => Source::Made(stack.mode, stack.input, Some(*of)),
                    Reads::Text(_) | Reads::Input(_) | Reads::Number => Source::Input(stack.input),
                },
                reads,
                name: name.trim().into(),
                unit,
                unit_one,
                decimals,
                drawing,
                look,
                scale: ends.scale(decimals),
                marks,
                background: screen.background,
                stays: (on.screen.is_strip()).then(|| self.times.or(screen.stays, TimeOf::Strip)),
                steps: moved.is_some(),
            });
        }
    }

    /// What the saturation's or the trim's own screen shows (DESIGN.md "A built-in screen"): its real amount, its preset's other axes'
    /// too.
    fn reads_own(&self, profile: &Profile, (s, a): (usize, usize)) -> Reads {
        let action = &profile.stacks[s].actions[a];
        let trimmed =
            (crate::trim::Trim::of(action).and_then(|t| t.by)).map(|by| profile.trimmed_by(by));
        let linked = (Saturation::of(action).and_then(|x| x.preset.as_ref())).map(|link| {
            let all = profile.stacks.iter().enumerate();
            all.flat_map(|(s, x)| (0..x.actions.len()).map(move |a| (s, a)))
                .filter(|&(s, a)| {
                    Saturation::of(&profile.stacks[s].actions[a])
                        .is_some_and(|x| x.preset.as_ref() == Some(link))
                })
                .collect()
        });
        let places = trimmed.or(linked).unwrap_or_else(|| vec![(s, a)]);
        let of = match &action.kind {
            ActionKind::Trim(_) => ModifierKind::Trim,
            _ => ModifierKind::Saturation,
        };
        self.reads_amount(profile, of, &places, true)
    }

    fn reads_amount(
        &self,
        profile: &Profile,
        of: ModifierKind,
        places: &[(usize, usize)],
        built_in: bool,
    ) -> Reads {
        let max = (places.iter())
            .filter_map(|&(s, a)| Some(Modifier::of(&profile.stacks[s].actions[a])?.max))
            .max();
        let key = |&(s, a): &(usize, usize)| self.modifiers[self.first[s] + a]?.key;
        Reads::Amount {
            of,
            on: (places.iter())
                .filter_map(|at| Some((key(at)?, *at)))
                .collect(),
            max: max.unwrap_or(0).into(),
            built_in,
        }
    }

    /// What a Screen on `input` shows of the trims it moves (DESIGN.md "Trim", point 8), None when it moves none.
    fn reads_trim(&self, profile: &Profile, input: InputRef) -> Option<Reads> {
        let trims = profile.trimmed_by(input);
        (!trims.is_empty()).then(|| self.reads_amount(profile, ModifierKind::Trim, &trims, false))
    }

    /// The decimals of a number on the `s`-th stack's screen, what it reads moved by `clicks` from end to end.
    fn click_decimals(&self, profile: &Profile, s: usize, clicks: u16, reads: &Reads) -> u8 {
        let actions = &profile.stacks[s].actions;
        let all = match reads {
            Reads::Text(_) | Reads::Number => return 0,
            Reads::Input(reading) => return place_decimals(reading.is_some(), clicks),
            Reads::Output(_) => (actions.iter())
                .filter_map(|a| match &a.kind {
                    ActionKind::Axis { setup, .. } if a.enabled => {
                        Some(output_decimals(setup, a.part.is_some(), clicks))
                    }
                    _ => None,
                })
                .max(),
            Reads::Amount { on, .. } => (on.iter())
                .filter_map(|&(_, (s, a))| Modifier::of(&profile.stacks[s].actions[a]))
                .map(|m| trim_decimals(m.max, clicks))
                .max(),
        };
        all.unwrap_or(0)
    }

    /// Whether an axis output reads from 0 to 100 %, as the live output shows it: one-sided, or a game's axis resting at an end (a
    /// throttle).
    pub(super) fn reads_one_sided(&self, key: AxisKey) -> bool {
        let rests_at_end = match key {
            AxisKey::VJoy(_) => false,
            AxisKey::Game(i) => (self.game_rests.get(i as usize)).is_some_and(|r| r.abs() >= 1.0),
        };
        rests_at_end || self.driven_axes.get(&key).is_some_and(|a| a.one_sided)
    }

    /// Per stack, its mode's place in the search order (the first in charge first), worked out with `effective`.
    pub(super) fn order_screens(&mut self, profile: &Profile) {
        if self.screen_plans.is_empty() {
            return;
        }
        let order: Vec<ModeId> = self.search_order(profile);
        self.screen_order = (profile.stacks.iter())
            .map(|s| (order.iter().position(|m| *m == s.mode)).unwrap_or(usize::MAX))
            .collect();
    }

    /// When the second text of the action in `slot` shows, if it's a Screen with one.
    pub(super) fn screen_second(&self, slot: usize) -> Second {
        (self.screen_plans.get(slot).and_then(Option::as_ref)).map_or(Second::Never, |p| p.second)
    }

    /// Whether the action in `slot` points at a screen.
    pub(super) fn shows_on_a_screen(&self, slot: usize) -> bool {
        self.screen_plans.get(slot).is_some_and(Option::is_some)
    }

    /// Whether the action in `slot` held at the last step.
    pub(super) fn screen_was_on(&self, slot: usize) -> bool {
        self.screens.get(slot).is_some_and(|s| s.on)
    }

    /// Every claim's number, then what each screen shows, its light with it.
    pub(super) fn show_screens(
        &mut self,
        claims: &mut [Claim],
        out: &mut Outputs,
        lights: &mut Lights,
    ) {
        for &slot in &self.screen_slots {
            self.screens[slot].on = false;
            self.led_shown[slot] = None;
        }
        for c in claims.iter() {
            self.read_screen(c, out);
        }
        // One that doesn't hold starts afresh when it does: no margin around an old number.
        for &slot in &self.screen_slots {
            let state = &mut self.screens[slot];
            if !state.on {
                state.drawn = None;
            }
        }
        let plan = |c: &Claim| self.screen_plans[c.slot].as_ref();
        claims.sort_unstable_by_key(|c| {
            plan(c).map(|p| {
                let mode = self.screen_order.get(p.stack).copied();
                (p.on, Reverse(mode), c.slot)
            })
        });
        let on = |c: &Claim| plan(c).map(|p| p.on);
        for group in claims.chunk_by(|a, b| on(a) == on(b)) {
            let Some(top) = group.last() else {
                continue;
            };
            let Some(shows) = plan(top) else {
                continue;
            };
            let state = &self.screens[top.slot];
            // Its light, an LED action's list by which of its texts shows: the second's as a pressed one, the first's as a released one
            // (it covers a mode's colors, any press covers it).
            if let Some(lists) = &self.led_plans[top.slot] {
                let shown = match top.reads {
                    ClaimReads::Kept => top.light,
                    ClaimReads::Now(_, _, turn) => {
                        // It starts to show with no press now (On, a mode, a zone already on): its list's end, never a replay.
                        let settled = match top.light {
                            Some(was) if was.held == turn.second => was.settled,
                            Some(_) => false,
                            None => !turn.pressed,
                        };
                        let mut shown = LedShown::next(top.light, turn.second, settled, lights.now);
                        shown.game = turn.game;
                        Some(shown)
                    }
                };
                if let Some(shown) = shown {
                    let list = if shown.held { &lists.on } else { &lists.off };
                    put_plan(out, lights.set, list, shown, lights.now, lights.wake);
                }
                self.led_shown[top.slot] = shown;
            }
            let face = match &shows.reads {
                Reads::Text(first) => {
                    let text = if state.second { &shows.again } else { first };
                    let name = text.clone();
                    match &shows.drawing {
                        // Nothing to say on a strip: its bar.
                        Drawing::None if name.is_empty() => continue,
                        Drawing::None => Face::Text(name),
                        Drawing::Icon(icon) => Face::Icon {
                            icon: icon.clone(),
                            name,
                        },
                        Drawing::Pictures(both) => Face::Picture {
                            picture: both[usize::from(state.second)].clone(),
                            name,
                        },
                    }
                }
                _ => Face::Value {
                    source: shows.source,
                    name: shows.name.clone(),
                    unit: match state.drawn == Some(10i64.pow(u32::from(shows.decimals))) {
                        true => shows.unit_one.clone(),
                        false => shows.unit.clone(),
                    },
                    number: state.drawn,
                    plus: matches!(shows.reads, Reads::Amount { built_in: true, .. }),
                    decimals: shows.decimals,
                    widest: state.widest.unwrap_or_default(),
                    look: shows.look,
                    scale: match (&shows.reads, state.widest.unwrap_or_default()) {
                        (Reads::Number, read) => {
                            (shows.scale).unwrap_or_else(|| Scale::grown(read, shows.decimals))
                        }
                        (_, ends) => Scale::of(ends),
                    },
                    marks: shows.marks.clone(),
                },
            };
            out.screens.insert(
                shows.on,
                Some(ScreenShow {
                    face,
                    background: shows.background,
                    stays: shows.stays,
                }),
            );
        }
    }

    /// A claim's number now, and the widest it can be.
    fn read_screen(&mut self, claim: &Claim, out: &Outputs) {
        let Some(plan) = &self.screen_plans[claim.slot] else {
            return;
        };
        let ClaimReads::Now(value, live, turn) = claim.reads else {
            self.screens[claim.slot].on = true;
            return;
        };
        let output = match plan.reads {
            Reads::Output(last) => Some(live.unwrap_or(last)),
            _ => None,
        };
        let one_sided = output.is_some_and(|key| self.reads_one_sided(key));
        let state = &mut self.screens[claim.slot];
        state.on = true;
        state.second = turn.second;
        // In last digits.
        let ten = 10i64.pow(u32::from(plan.decimals));
        let percent = |reading: Reading| match reading {
            None => (-100 * ten, 100 * ten),
            Some(_) => (0, 100 * ten),
        };
        let digits = |v: f64| v * ten as f64;
        let number = match (&plan.reads, value) {
            (Reads::Text(_), _) => return,
            (Reads::Output(last), value) => {
                let key = live.unwrap_or(*last);
                let now = match key {
                    AxisKey::VJoy(a) => out.axes.get(&a).copied(),
                    AxisKey::Game(i) => out.game_axes.get(i as usize).copied(),
                };
                // As the live output reads it.
                let reading = one_sided.then_some(false);
                state.widest = Some(percent(reading));
                now.filter(|_| value.is_some())
                    .map(|v| digits(Travel::from_raw(v.clamp(-1.0, 1.0)).shown(reading)))
            }
            (
                Reads::Amount {
                    of,
                    on,
                    max,
                    built_in,
                },
                value,
            ) => {
                state.widest = Some((-max * ten, max * ten));
                let which = match of {
                    ModifierKind::Saturation => 0,
                    ModifierKind::Trim => 1,
                };
                let now = on.iter().rev().find_map(|(key, (s, a))| {
                    let x = self.axes.get(key)?;
                    // Its driver's stack, or the one that left it its value (M20).
                    let stack = x.driver.map(|d| d.0).or(x.kept);
                    let it = x.modified[which].is_some_and(|(by, _)| by == *a);
                    (stack == Some(*s) && it).then_some(x.much[which] * 100.0)
                });
                (value.is_some() || *built_in).then(|| digits(now.unwrap_or(0.0)))
            }
            (Reads::Input(reading), value) => {
                state.widest = Some(percent(*reading));
                match value {
                    Some(InputValue::Axis(v)) => {
                        Some(digits(Travel::from_raw(v.clamp(-1.0, 1.0)).shown(*reading)))
                    }
                    _ => None,
                }
            }
            (Reads::Number, Some(InputValue::Number(v))) => Some(digits(v)),
            (Reads::Number, _) => None,
        };
        let drawn = state.drawn.filter(|_| !plan.steps);
        state.drawn = number.map(|v| steady(drawn, v));
        if matches!(plan.reads, Reads::Number) {
            // What the user says it reads, else from 0 to 100 at least; then the widest read since On.
            let first = plan.scale.map_or((0, 100 * ten), |s| (s.low, s.high));
            let (low, high) = state.widest.unwrap_or(first);
            let n = state.drawn.unwrap_or(0);
            state.widest = Some((low.min(n), high.max(n)));
        }
    }
}

/// The zones of the `s`-th stack's input, in last digits of what its screen shows. None on what the game gets: a curve, a trim or a merge
/// moves it away from where the zones are.
fn marks(profile: &Profile, s: usize, reads: &Reads, decimals: u8) -> Arc<[(i64, i64)]> {
    let stack = &profile.stacks[s];
    let ten = 10f64.powi(i32::from(decimals));
    let digits = |v: f64| (v * ten).round() as i64;
    (stack.actions.iter())
        .filter(|a| a.enabled)
        .filter_map(|a| match &a.kind {
            ActionKind::Zone(z) => Some(z),
            _ => None,
        })
        .filter_map(|z| match reads {
            Reads::Input(reading) => {
                let (low, high) = shown_range((z.low, z.high), *reading);
                Some((digits(low), digits(high)))
            }
            Reads::Number => {
                // Never on, a zone says nothing: no range yet, another unit.
                profile.number_margin(stack.input, z)?;
                let range = z.number?;
                Some((
                    range.low.map_or(i64::MIN, digits),
                    range.high.map_or(i64::MAX, digits),
                ))
            }
            Reads::Text(_) | Reads::Output(_) | Reads::Amount { .. } => None,
        })
        .collect()
}

/// A text as drawn: empty, the key's number; on a strip, nothing.
fn text(text: &str, screen: ScreenId) -> Arc<str> {
    match (text.trim(), screen.number()) {
        ("", Some(n)) => n.to_string().into(),
        (t, _) => t.into(),
    }
}

/// The unit under a value, then after exactly 1: a game number's as its add-on says it, else %.
fn unit_of(profile: &Profile, input: InputRef) -> (Arc<str>, Arc<str>) {
    if !matches!(input.control, Control::Number(_)) {
        return ("%".into(), "%".into());
    }
    let number = (profile.games.iter())
        .find(|g| g.device == input.device)
        .and_then(|g| g.number_of(input.control));
    let word = number.and_then(|n| n.shown.as_deref().or(n.unit.as_deref()));
    let one = word.unwrap_or_default();
    let many = number.and_then(|n| n.shown_many.as_deref()).unwrap_or(one);
    (many.into(), one.into())
}
