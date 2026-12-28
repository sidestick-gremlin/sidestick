//! An LED action's lines worked out per LED, once per profile (DESIGN.md "The LED canvas", point 16): each LED it
//! names gets one look (a color, a blink or a sequence) and the time from the press when it starts, so a step only
//! picks among plans, as it picked among looks before. Nothing new on the update path.
//!
//! **A wait linked to the game** (IDEAS.md "The waits on the game") cuts a list into segments: each line's times count
//! from its segment's start, known only once the wait before it is over (the game answered, or its fallback ran out while
//! the game was away). A line before the wait ends with it, as with any wait. A list with none is one segment, as before.

use std::sync::Arc;
use std::time::Duration;

use super::waits::WaitCheck;
use crate::led::{DeviceLed, LedSequence, LedState, LedStep};
use crate::profile::{LedLine, LedTarget, Profile};

/// What one LED of an action shows, from `at` after the press (or the release, for `off`).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PlanLed {
    pub led: DeviceLed,
    /// Set through its group (G7: an LED's own line beats its group's, between actions too).
    pub group: bool,
    /// The segment it's in: 0 before the list's first wait linked to the game.
    pub segment: usize,
    /// Its first line's time, from its segment's start: before it the action leaves the LED to what's under.
    pub at: Duration,
    /// When it ends and the action leaves the LED to what's under again: every line at the end of the first wait after
    /// it. None: it stays (in a segment before a wait linked to the game: until that wait is over). An LED can have
    /// several, one after the other.
    pub until: Option<Duration>,
    pub show: LedState,
}

/// A wait linked to the game in an LED list, the end of its segment.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PlanWait {
    /// When it starts, from its segment's start.
    pub at: Duration,
    pub fallback: Duration,
    pub check: WaitCheck,
}

/// A default wait nobody filled in ([`LedLine::timed`]): the app's own.
const LED_WAIT: Duration = crate::times::TimeOf::LedWait.built_in();

/// An LED action's two lists, per LED, and their waits linked to the game (none: the fast path, as before).
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct LedPlan {
    pub on: Vec<PlanLed>,
    pub off: Vec<PlanLed>,
    pub on_waits: Vec<PlanWait>,
    pub off_waits: Vec<PlanWait>,
}

impl LedPlan {
    pub fn new(profile: &Profile, lines: &[LedLine], off: &[LedLine]) -> Self {
        let (on, on_waits) = plan(profile, lines);
        let (off, off_waits) = plan(profile, off);
        Self {
            on,
            off,
            on_waits,
            off_waits,
        }
    }

    /// A condition's light: one segment, a wait linked to the game played as a plain one (its fallback). Only an LED
    /// action's lists offer the link (IDEAS.md "The waits on the game", the second review's point 8); a light linked to
    /// an LED preset holding one plays it so.
    pub fn plain(profile: &Profile, lines: &[LedLine]) -> Vec<PlanLed> {
        plan_with(
            lines,
            &|t| profile.list_leds(std::slice::from_ref(t)).collect(),
            true,
        )
    }
}

/// An LED, set through its group or not, with its events (time, look; None: back to what's under), in line order.
type Events = Vec<((DeviceLed, bool), Vec<(Duration, Option<LedState>)>)>;

/// Per LED: its own lines if it has any, else its group's, for the whole action; in time order, a later line replacing
/// what an earlier one shows from its time on (a sequence cut short there). **Every line ends with the first wait after
/// it**: then the LED shows what's under; a line with no wait after it stays. Cut into segments at each wait linked to
/// the game.
fn plan(profile: &Profile, lines: &[LedLine]) -> (Vec<PlanLed>, Vec<PlanWait>) {
    let leds_of = |t: &LedTarget| profile.list_leds(std::slice::from_ref(t)).collect();
    let mut waits = Vec::new();
    let mut segments: Vec<Events> = Vec::new();
    let mut from = 0;
    for (i, line) in lines.iter().enumerate() {
        if let LedLine::Wait(fallback, Some(until)) = line {
            let chunk = &lines[from..i];
            waits.push(PlanWait {
                at: chunk.iter().map(wait_of).sum(),
                fallback: fallback.unwrap_or(LED_WAIT),
                check: WaitCheck::new(profile, until),
            });
            segments.push(events(chunk, &leds_of, true));
            from = i + 1;
        }
    }
    segments.push(events(&lines[from..], &leds_of, true));
    let own = own_leds(segments.iter().flatten());
    let leds = (segments.into_iter().enumerate())
        .flat_map(|(segment, events)| finish(events, segment, &own))
        .collect();
    (leds, waits)
}

/// A line's time: a wait's (linked or not), nothing for a line that shows.
fn wait_of(line: &LedLine) -> Duration {
    match line {
        LedLine::Wait(d, _) => d.unwrap_or(LED_WAIT),
        LedLine::Show { .. } => Duration::ZERO,
    }
}

/// [`plan`] in one segment (a wait linked to the game played as a plain one), the LEDs of each target found by
/// `leds_of`; `lines_end`: every line ends with the wait after it (an LED action), or stays until the next line naming
/// its LED (an app signal, played over everything).
fn plan_with(
    lines: &[LedLine],
    leds_of: &dyn Fn(&LedTarget) -> Vec<DeviceLed>,
    lines_end: bool,
) -> Vec<PlanLed> {
    let events = events(lines, leds_of, lines_end);
    let own = own_leds(events.iter());
    finish(events, 0, &own)
}

/// The LEDs a list names on their own (not only through a group): their group's lines don't reach them (G7).
fn own_leds<'a>(
    events: impl Iterator<Item = &'a ((DeviceLed, bool), Vec<(Duration, Option<LedState>)>)>,
) -> std::collections::BTreeSet<DeviceLed> {
    events
        .filter(|((_, group), _)| !group)
        .map(|((led, _), _)| *led)
        .collect()
}

/// Each LED's events through `lines`, a wait linked to the game counted as a plain one.
fn events(
    lines: &[LedLine],
    leds_of: &dyn Fn(&LedTarget) -> Vec<DeviceLed>,
    lines_end: bool,
) -> Events {
    let mut events: Events = Vec::new();
    let mut t = Duration::ZERO;
    // The LEDs whose last line waits for the next wait to end (every line of an LED action).
    let mut ending: Vec<(DeviceLed, bool)> = Vec::new();
    for line in lines {
        match line {
            LedLine::Wait(d, _) => {
                t += d.unwrap_or(LED_WAIT);
                for key in ending.drain(..) {
                    if let Some((_, list)) = events.iter_mut().find(|(k, _)| *k == key) {
                        list.push((t, None));
                    }
                }
            }
            LedLine::Show { targets, show } => {
                for target in targets {
                    let group = target.is_group();
                    for led in leds_of(target) {
                        let key = (led, group);
                        let list = match events.iter_mut().find(|(k, _)| *k == key) {
                            Some((_, list)) => list,
                            None => {
                                events.push((key, Vec::new()));
                                &mut events.last_mut().expect("just pushed").1
                            }
                        };
                        // Lines come in time order: only one at the same time is replaced (a blink's end too: a
                        // line right after its wait wins).
                        list.retain(|(at, _)| *at < t);
                        list.push((t, Some(show.clone())));
                        ending.retain(|k| *k != key);
                        if lines_end {
                            ending.push(key);
                        }
                    }
                }
            }
        }
    }
    events
}

/// One segment's events as plans, its LEDs named on their own (`own`, in the whole list) dropping their group's lines.
fn finish(
    events: Events,
    segment: usize,
    own: &std::collections::BTreeSet<DeviceLed>,
) -> Vec<PlanLed> {
    let mut out = Vec::new();
    for ((led, group), list) in events {
        if group && own.contains(&led) {
            continue;
        }
        // One look per stretch between two ends.
        let mut stretch: Vec<(Duration, LedState)> = Vec::new();
        for (at, show) in list {
            match show {
                Some(show) => stretch.push((at, show)),
                None => {
                    if let Some((from, show)) = look(std::mem::take(&mut stretch)) {
                        out.push(PlanLed {
                            led,
                            group,
                            segment,
                            at: from,
                            until: Some(at),
                            show,
                        });
                    }
                }
            }
        }
        if let Some((at, show)) = look(stretch) {
            out.push(PlanLed {
                led,
                group,
                segment,
                at,
                until: None,
                show,
            });
        }
    }
    out
}

/// One LED's events as one look and its start: the look itself when there's one, else a sequence of them (each
/// sequence among them played until the next event).
fn look(list: Vec<(Duration, LedState)>) -> Option<(Duration, LedState)> {
    let start = list.first()?.0;
    if list.len() == 1 {
        return list.into_iter().next();
    }
    let mut steps: Vec<LedStep> = Vec::new();
    let mut ends = list.iter().skip(1).map(|(t, _)| Some(*t)).chain([None]);
    for (t, show) in &list {
        let end = ends.next().flatten();
        let mut push = |show: &LedState, from: Duration, length: Option<Duration>| {
            let length = match (length, end) {
                (Some(l), Some(e)) => Some(l.min(e.saturating_sub(from))),
                (None, Some(e)) => Some(e.saturating_sub(from)),
                (l, None) => l,
            };
            steps.push(LedStep {
                show: show.clone(),
                length,
            });
        };
        match show {
            LedState::Sequence(seq) => {
                let mut from = *t;
                for step in &seq.steps {
                    if end.is_some_and(|e| from >= e) {
                        break;
                    }
                    push(&step.show, from, step.length);
                    match step.length {
                        Some(l) => from += l,
                        None => break,
                    }
                }
            }
            _ => push(show, *t, None),
        }
    }
    // A zero-length step plays nothing; the last one stays.
    steps.retain(|s| s.length != Some(Duration::ZERO));
    // The same look again right after (a color repeated after a wait to keep it, now that every line ends at the next
    // wait): one step, so it doesn't restart (a blink keeps its beat).
    let mut merged: Vec<LedStep> = Vec::with_capacity(steps.len());
    for step in steps {
        match merged.last_mut() {
            Some(prev) if prev.show == step.show => {
                prev.length = prev.length.zip(step.length).map(|(a, b)| a + b);
            }
            _ => merged.push(step),
        }
    }
    let mut steps = merged;
    if let Some(last) = steps.last_mut() {
        last.length = None;
    }
    if steps.len() == 1 {
        return steps.pop().map(|s| (start, s.show));
    }
    Some((
        start,
        LedState::Sequence(Arc::new(LedSequence {
            name: String::new(),
            steps,
        })),
    ))
}

/// An app signal's lines per LED (DESIGN.md "The LED canvas", point 17): each LED's look and its first line's time
/// from the signal's start, as an LED action's (an LED's own line beats its group's and "All LEDs"). The LED thread
/// plays them over everything.
pub fn signal_plan(
    lines: &[LedLine],
    leds_of: &dyn Fn(&LedTarget) -> Vec<DeviceLed>,
) -> Vec<(DeviceLed, Duration, LedState)> {
    // Played over everything: a blink keeps ending until a line names its LED again.
    plan_with(lines, leds_of, false)
        .into_iter()
        .map(|p| (p.led, p.at, p.show))
        .collect()
}

/// "Show on the device" (point 16): one list played once from now, each LED's look as one state, dark wherever the
/// action leaves it to what's under (nothing is under on the canvas's cover): before its first line, after a blink's
/// end; and when the last change happens (the last look then stays). `lines_end`: as the list plays (an LED action:
/// true; an app signal: false). `leds_of`: a target's LEDs as the profile reads them (the GUI has them from its
/// canvases).
pub fn preview(
    lines: &[LedLine],
    leds_of: &dyn Fn(&LedTarget) -> Vec<DeviceLed>,
    lines_end: bool,
) -> (Vec<(DeviceLed, LedState)>, Duration) {
    let dark = |length| LedStep {
        show: LedState::Solid(crate::led::Color::OFF),
        length,
    };
    let mut last = Duration::ZERO;
    let mut out: Vec<(DeviceLed, Vec<LedStep>, Duration)> = Vec::new();
    for p in plan_with(lines, leds_of, lines_end) {
        // An LED's stretches come one after the other: they make one list, `cursor` where it is so far.
        let i = match out.iter().position(|(led, _, _)| *led == p.led) {
            Some(i) => i,
            None => {
                out.push((p.led, Vec::new(), Duration::ZERO));
                out.len() - 1
            }
        };
        let (_, steps, cursor) = &mut out[i];
        if p.at > *cursor {
            steps.push(dark(Some(p.at - *cursor)));
        }
        let own: Vec<LedStep> = match &p.show {
            LedState::Sequence(seq) => seq.steps.clone(),
            show => vec![LedStep {
                show: show.clone(),
                length: None,
            }],
        };
        let mut end = p.at;
        for mut step in own {
            if let Some(u) = p.until {
                // Cut where the stretch ends.
                let left = u.saturating_sub(end);
                if left.is_zero() {
                    break;
                }
                step.length = Some(step.length.map_or(left, |l| l.min(left)));
            }
            end += step.length.unwrap_or_default();
            steps.push(step);
        }
        if let Some(u) = p.until {
            end = u;
            steps.push(dark(None));
        }
        *cursor = end;
        last = last.max(end);
    }
    let mut shows = Vec::new();
    for (led, mut steps, _) in out {
        // A dark end is only the last step once nothing comes after it.
        let mut i = 0;
        while i + 1 < steps.len() {
            if steps[i].length.is_none() {
                steps.remove(i);
            } else {
                i += 1;
            }
        }
        steps.retain(|s| s.length != Some(Duration::ZERO));
        let show = match <[LedStep; 1]>::try_from(steps) {
            Ok([only]) => only.show,
            Err(steps) => LedState::Sequence(Arc::new(LedSequence {
                name: String::new(),
                steps,
            })),
        };
        shows.push((led, show));
    }
    (shows, last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::DeviceId;
    use crate::led::{Color, LedId};
    use crate::times::Period;

    fn led(n: u8) -> DeviceLed {
        DeviceLed {
            device: DeviceId(uuid::Uuid::nil()),
            led: format!("onboard:{n}").parse::<LedId>().expect("an address"),
        }
    }

    #[test]
    fn a_preview_darkens_an_led_until_its_line_and_ends_at_the_last_change() {
        let red = LedState::Solid(Color::rgb(255, 0, 0));
        let green = LedState::Solid(Color::rgb(0, 255, 0));
        let lines = [
            LedLine::Show {
                targets: vec![LedTarget::Led(led(1))],
                show: red.clone(),
            },
            LedLine::Wait(Some(Duration::from_secs(4)), None),
            LedLine::Show {
                targets: vec![LedTarget::Led(led(1)), LedTarget::Led(led(2))],
                show: green.clone(),
            },
        ];
        let leds_of = |t: &LedTarget| match t {
            LedTarget::Led(l) => vec![*l],
            LedTarget::Group { .. } | LedTarget::All => Vec::new(),
        };
        let (shows, last) = preview(&lines, &leds_of, true);
        assert_eq!(last, Duration::from_secs(4));
        let of = |n| {
            shows
                .iter()
                .find(|(l, _)| *l == led(n))
                .map(|(_, s)| s.clone())
        };
        let Some(LedState::Sequence(one)) = of(1) else {
            panic!("{:?}", of(1))
        };
        assert_eq!(one.steps.len(), 2);
        assert_eq!(one.steps[0].show, red);
        assert_eq!(one.steps[1].show, green);
        let Some(LedState::Sequence(two)) = of(2) else {
            panic!("{:?}", of(2))
        };
        assert_eq!(two.steps[0].show, LedState::Solid(Color::OFF));
        assert_eq!(two.steps[0].length, Some(Duration::from_secs(4)));
        // One line, at once: the look itself, nothing to wait for.
        let (shows, last) = preview(&lines[..1], &leds_of, true);
        assert_eq!(shows, [(led(1), red)]);
        assert_eq!(last, Duration::ZERO);
    }

    #[test]
    fn a_blinks_end_shows_dark_in_a_preview_and_a_signal_keeps_blinking() {
        let blink = LedState::Blink {
            color: Color::rgb(255, 0, 0),
            period: Period::Own(Duration::from_millis(400)),
            between: None,
        };
        let lines = [
            LedLine::Show {
                targets: vec![LedTarget::Led(led(1))],
                show: blink.clone(),
            },
            LedLine::Wait(Some(Duration::from_secs(4)), None),
        ];
        let leds_of = |t: &LedTarget| match t {
            LedTarget::Led(l) => vec![*l],
            LedTarget::Group { .. } | LedTarget::All => Vec::new(),
        };
        let (shows, last) = preview(&lines, &leds_of, true);
        assert_eq!(last, Duration::from_secs(4), "its end is a change");
        let Some((_, LedState::Sequence(s))) = shows.first() else {
            panic!("{shows:?}")
        };
        let steps: Vec<_> = s.steps.iter().map(|s| (s.show.clone(), s.length)).collect();
        assert_eq!(
            steps,
            [
                (blink.clone(), Some(Duration::from_secs(4))),
                (LedState::Solid(Color::OFF), None)
            ]
        );
        // An app signal plays over everything: its blink stays until a line names the LED again.
        assert_eq!(
            signal_plan(&lines, &leds_of),
            [(led(1), Duration::ZERO, blink)]
        );
    }

    #[test]
    fn every_line_ends_at_the_next_wait_and_what_comes_after_the_last_stays() {
        // "Gear: blink red fast; wait 4 s; Gear green; wait 6 s": the blink 4 s, green 6 s, then what's under. A solid
        // color too, not only a blink.
        let blink = LedState::Blink {
            color: Color::rgb(255, 0, 0),
            period: Period::Own(Duration::from_millis(400)),
            between: None,
        };
        let green = LedState::Solid(Color::rgb(0, 255, 0));
        let white = LedState::Solid(Color::rgb(255, 255, 255));
        let show = |n, s: &LedState| LedLine::Show {
            targets: vec![LedTarget::Led(led(n))],
            show: s.clone(),
        };
        let s = Duration::from_secs;
        let lines = [
            show(1, &blink),
            show(2, &white),
            LedLine::Wait(Some(s(4)), None),
            show(1, &green),
            LedLine::Wait(Some(s(6)), None),
            show(3, &white),
        ];
        let leds_of = |t: &LedTarget| match t {
            LedTarget::Led(l) => vec![*l],
            LedTarget::Group { .. } | LedTarget::All => Vec::new(),
        };
        let plan = plan_with(&lines, &leds_of, true);
        let of = |n| -> Vec<(Duration, Option<Duration>, LedState)> {
            (plan.iter())
                .filter(|p| p.led == led(n))
                .map(|p| (p.at, p.until, p.show.clone()))
                .collect()
        };
        let Some((at, Some(until), LedState::Sequence(gear))) = of(1).pop() else {
            panic!("{:?}", of(1))
        };
        assert_eq!(
            (at, until),
            (s(0), s(10)),
            "blink then green, then what's under"
        );
        assert_eq!(gear.steps[0].length, Some(s(4)));
        assert_eq!(gear.steps[1].show, green);
        assert_eq!(
            of(2),
            [(s(0), Some(s(4)), white.clone())],
            "a solid color ends at the wait too"
        );
        assert_eq!(of(3), [(s(10), None, white)], "after the last wait: stays");
        // The same look written again after a wait, to keep it: one look, not restarted.
        let kept = [
            show(1, &blink),
            LedLine::Wait(Some(s(4)), None),
            show(1, &blink),
        ];
        let plan = plan_with(&kept, &leds_of, true);
        assert_eq!(plan.len(), 1);
        assert_eq!(
            (plan[0].at, plan[0].until, &plan[0].show),
            (s(0), None, &blink)
        );
    }
}
