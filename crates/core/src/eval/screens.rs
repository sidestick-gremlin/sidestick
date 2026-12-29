//! What each screen shows (DESIGN.md "The Screen action"): the Screen actions that hold at a step, resolved once the axes are
//! driven, so a value is this step's. A level, as an LED: it comes and goes with its stack and its conditions.
//!
//! On one screen, one action shows. The key's own stack is the base, the other inputs' go over it; among them, from the top: one of
//! a mode's own stack before one of a mode under it, one that comes and goes before one always there, the last in the profile
//! (C10). The same order inside the key's own stack.

use std::cmp::Reverse;
use std::sync::Arc;
use std::time::Duration;

use super::{AxisKey, Evaluator, Outputs};
use crate::input::{Control, InputRef, InputValue};
use crate::led::Color;
use crate::profile::{ActionKind, ModeId, Profile};
use crate::screen::{DeviceScreen, Face, ScreenId, ScreenShow, Shows, colors, steady};
use crate::times::TimeOf;
use crate::travel::{Reading, Travel};

/// A Screen action worked out at prepare: nothing of the profile is read, no text made, on a step.
#[derive(Debug)]
pub(super) struct ScreenPlan {
    on: DeviceScreen,
    /// On the screen's own key: the base.
    own: bool,
    comes_and_goes: bool,
    stack: usize,
    reads: Reads,
    name: Arc<str>,
    unit: Arc<str>,
    /// After exactly 1 ("notch").
    unit_one: Arc<str>,
    decimals: u8,
    color: Option<Color>,
    background: Option<Color>,
    blink: Option<Duration>,
    stays: Option<Duration>,
}

#[derive(Debug)]
enum Reads {
    Text(Arc<str>),
    /// What the game gets: the stack's live axis output, this one (its last) when none is.
    Output(AxisKey),
    /// An axis where it is, or a game's value.
    Input(Reading),
    Number,
}

/// What a Screen action keeps between steps.
#[derive(Debug, Default)]
pub(super) struct ScreenState {
    /// It held at the last step: what a short dropout keeps (D15).
    pub on: bool,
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
}

#[derive(Debug, Clone, Copy)]
pub(super) enum ClaimReads {
    /// Its device briefly away (D15): as it showed.
    Kept,
    /// Its input's value now, and the last axis output live in its stack.
    Now(Option<InputValue>, Option<AxisKey>),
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
            let (reads, name, decimals) = match &screen.shows {
                Shows::Text(t) => (Reads::Text(text(t, on.screen)), "", 0),
                Shows::Value {
                    name,
                    raw,
                    decimals,
                } => {
                    let where_it_is = || Reads::Input(profile.reading(stack.input));
                    match stack.input.control {
                        Control::Number(_) => (Reads::Number, name.as_str(), *decimals),
                        _ if *raw => (where_it_is(), name.as_str(), 0),
                        _ => (
                            output().map_or_else(where_it_is, Reads::Output),
                            name.as_str(),
                            0,
                        ),
                    }
                }
            };
            self.screen_slots.push(first[s] + a);
            let (unit, unit_one) = unit_of(profile, stack.input);
            self.screen_plans[first[s] + a] = Some(ScreenPlan {
                on,
                own: on.input() == Some(stack.input),
                comes_and_goes: profile.screen_comes_and_goes(s, a),
                stack: s,
                reads,
                name: name.trim().into(),
                unit,
                unit_one,
                decimals,
                color: screen.color,
                background: screen.background,
                blink: screen.blink.map(|b| b.length(&self.times)),
                stays: (on.screen.is_strip()).then(|| self.times.or(screen.stays, TimeOf::Strip)),
            });
        }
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

    /// Whether the action in `slot` held at the last step.
    pub(super) fn screen_was_on(&self, slot: usize) -> bool {
        self.screens.get(slot).is_some_and(|s| s.on)
    }

    /// Every claim's number, then what each screen shows.
    pub(super) fn show_screens(&mut self, claims: &mut [Claim], out: &mut Outputs) {
        for &slot in &self.screen_slots {
            self.screens[slot].on = false;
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
                (p.on, !p.own, Reverse(mode), p.comes_and_goes, c.slot)
            })
        });
        let on = |c: &Claim| plan(c).map(|p| p.on);
        for group in claims.chunk_by(|a, b| on(a) == on(b)) {
            let Some((top, under)) = group.split_last() else {
                continue;
            };
            let Some(shows) = plan(top) else {
                continue;
            };
            // A color it doesn't set is the key's own, never another input's hidden there.
            let own = under.iter().rev().filter_map(plan).filter(|p| p.own);
            let (color, background) = colors(
                std::iter::once(shows)
                    .chain(own)
                    .map(|p| (p.color, p.background)),
            );
            let state = &self.screens[top.slot];
            let face = match &shows.reads {
                // Nothing to say on a strip: its bar, whatever is under.
                Reads::Text(t) if t.is_empty() => continue,
                Reads::Text(t) => Face::Text(t.clone()),
                _ => Face::Value {
                    name: shows.name.clone(),
                    unit: match state.drawn == Some(10i64.pow(u32::from(shows.decimals))) {
                        true => shows.unit_one.clone(),
                        false => shows.unit.clone(),
                    },
                    number: state.drawn,
                    decimals: shows.decimals,
                    widest: state.widest.unwrap_or_default(),
                },
            };
            out.screens.insert(
                shows.on,
                Some(ScreenShow {
                    face,
                    color,
                    background,
                    blink: shows.blink,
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
        let state = &mut self.screens[claim.slot];
        state.on = true;
        let ClaimReads::Now(value, live) = claim.reads else {
            return;
        };
        let percent = |reading: Reading| match reading {
            None => (-100, 100),
            Some(_) => (0, 100),
        };
        let number = match (&plan.reads, value) {
            (Reads::Text(_), _) => return,
            (Reads::Output(last), value) => {
                let key = live.unwrap_or(*last);
                let (now, rest) = match key {
                    AxisKey::VJoy(a) => (out.axes.get(&a).copied(), 0.0),
                    AxisKey::Game(i) => (
                        out.game_axes.get(i as usize).copied(),
                        self.game_rests.get(i as usize).copied().unwrap_or(0.0),
                    ),
                };
                // As the live output reads it; a game's axis resting at an end (a throttle) too.
                let one_sided = self.driven_axes.get(&key).is_some_and(|a| a.one_sided)
                    || f64::abs(rest) >= 1.0;
                let reading = one_sided.then_some(false);
                state.widest = Some(percent(reading));
                now.filter(|_| value.is_some())
                    .map(|v| Travel::from_raw(v.clamp(-1.0, 1.0)).shown(reading))
            }
            (Reads::Input(reading), value) => {
                state.widest = Some(percent(*reading));
                match value {
                    Some(InputValue::Axis(v)) => {
                        Some(Travel::from_raw(v.clamp(-1.0, 1.0)).shown(*reading))
                    }
                    _ => None,
                }
            }
            (Reads::Number, Some(InputValue::Number(v))) => {
                Some(v * 10f64.powi(i32::from(plan.decimals)))
            }
            (Reads::Number, _) => None,
        };
        state.drawn = number.map(|v| steady(state.drawn, v));
        if matches!(plan.reads, Reads::Number) {
            // Not known: the widest read since On, from 0 to 100 at least.
            let (low, high) = state
                .widest
                .unwrap_or((0, 100 * 10i64.pow(u32::from(plan.decimals))));
            let n = state.drawn.unwrap_or(0);
            state.widest = Some((low.min(n), high.max(n)));
        }
    }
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
