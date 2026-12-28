//! One device's setup, its logic (DESIGN.md "The doctor" point 9, step 4; sketch: `docs/gui/device-setup.html`):
//! the pages, the capture's four moves and their timers, what each axis has done so far, and the results with the
//! user's choices, turned into the device's calibration. No egui here, so it's tested anywhere; the window is
//! `device_setup.rs`.

use std::collections::BTreeMap;
use std::time::Duration;

use sidestick_core::calibration::{
    self, AxisCalibration, AxisKind, AxisSetupState, Capture, Choices, DeviceCalibration, Findings,
    RestPasses, Sample, Settles,
};
use sidestick_core::input::{Axis, DeviceId};

use crate::model::CaptureSample;

/// The slides before the capture (their words: `device_setup.slide<n>_*`).
pub const SLIDES: usize = 2;

/// The capture's four moves, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Move {
    /// Hands off: where each axis rests, and its noise.
    Rest,
    /// Every axis to its limits.
    Limits,
    /// Push and let go a few times from each side.
    LetGo,
    /// Slow moves around the rest zone: the jump check.
    Slow,
}

impl Move {
    pub const ALL: [Move; 4] = [Move::Rest, Move::Limits, Move::LetGo, Move::Slow];

    /// How long it lasts at least before Next: hands off counts down; the others run an open timer, each axis
    /// saying what it still needs (a global timer would say "good" before some axes are touched).
    pub fn least(self) -> Duration {
        match self {
            // Between 6 and 9 s: seconds of readings even after a slow open.
            Move::Rest => Duration::from_secs(7),
            Move::Limits | Move::LetGo | Move::Slow => Duration::from_secs(2),
        }
    }

    /// Timed (a countdown shows): only hands off.
    pub fn timed(self) -> bool {
        self == Move::Rest
    }

    fn next(self) -> Option<Move> {
        match self {
            Move::Rest => Some(Move::Limits),
            Move::Limits => Some(Move::LetGo),
            Move::LetGo => Some(Move::Slow),
            Move::Slow => None,
        }
    }
}

/// Where the setup is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Slide(usize),
    Capture(Move),
    Results,
}

/// Let-gos asked for on each side (the sketch's "three times on each side").
pub const LET_GOS: usize = 3;
/// Passes through the rest asked for in "around the rest" (out and back, either side).
pub const PASSES: usize = 6;

/// What one axis has done in the current move, for its status line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// Hands off: nothing to do.
    Still,
    /// To the limits: the low end and the high end reached; `moved`: it moved at all.
    Ends { low: bool, high: bool, moved: bool },
    /// Let go: from below and from above so far, and from which sides it's asked (an axis resting at an end is let
    /// go from the other side only).
    LetGos {
        below: usize,
        above: usize,
        need_below: bool,
        need_above: bool,
    },
    /// Around the rest: passes so far.
    Passes(usize),
    /// Nothing asked of this axis in this move: one resting at an end has no middle to pass through (a slider's passes
    /// couldn't be made).
    NotNeeded,
}

impl Progress {
    /// An axis not let go in "let go from each side": shown gray, not done in green (it stays where left, H10).
    pub fn left_alone(self) -> bool {
        matches!(
            self,
            Progress::LetGos {
                below: 0,
                above: 0,
                ..
            }
        )
    }

    pub fn done(self) -> bool {
        match self {
            Progress::Still | Progress::NotNeeded => true,
            Progress::Ends { low, high, .. } => low && high,
            Progress::LetGos {
                below,
                above,
                need_below,
                need_above,
            } => {
                // Not let go at all: it stays where left (H10), never holds the move up.
                below + above == 0
                    || ((!need_below || below >= LET_GOS) && (!need_above || above >= LET_GOS))
            }
            Progress::Passes(n) => n >= PASSES,
        }
    }
}
/// An end counts as reached this close to the stop (raw: 5 % of the travel) in "to the limits".
const REACHED: f64 = 0.1;

/// One device's setup while it's open.
#[derive(Debug, Clone)]
pub struct Flow {
    pub device: DeviceId,
    /// Its axes, as the device has them.
    pub axes: Vec<Axis>,
    pub page: Page,
    /// When the current move started (the GUI's clock, seconds).
    started: f64,
    /// Each axis's readings, move by move.
    captures: BTreeMap<Axis, Capture>,
    /// Each axis's latest reading (raw), for the live dots.
    pub last: BTreeMap<Axis, f64>,
    /// How far each axis has gone in "to the limits": (lowest, highest).
    pub seen: BTreeMap<Axis, (f64, f64)>,
    /// The results, once the capture ended (or was stopped).
    pub results: Option<Results>,
    /// The capture was stopped before its end.
    pub stopped: bool,
    /// Opened on a device already set up: its saved setup as results, to tweak without a new capture;
    /// "Capture again" for a full one.
    pub reopened: bool,
    /// The X / Y pairs drawn on a pad (the stick seen from above) rather than as two bars.
    pub pads: Vec<(Axis, Axis)>,
    /// Per axis, kept as readings come (a frame never walks a whole move again): where it
    /// rested during hands off (lowest, highest), its let-gos so far, its passes so far.
    rest: BTreeMap<Axis, (f64, f64)>,
    settles: BTreeMap<Axis, Settles>,
    passes: BTreeMap<Axis, RestPasses>,
    /// When the last reading came (the GUI's clock): none for a second while capturing, the window says so.
    last_reading: f64,
    /// "Capture again" on some axes: the device's whole axis list and its results before, kept while
    /// those alone are captured; their new results go back among them at the end.
    again_one: Option<(Vec<Axis>, Option<Results>, bool)>,
    /// The axes touched in the last hands off, which started again: its page names them until it ends.
    pub touched: Vec<Axis>,
    /// Hands off's tries so far (0 the first): the finder's measure starts again with each (`set_capture_round`).
    pub round: u32,
    /// Next was clicked with no axis let go: the window asks whether to go on anyway ([`Flow::next_or_ask`]).
    pub asking_free: bool,
    /// The axes ignored before this capture (H25): still ignored in its results, so a dead axis doesn't turn yellow
    /// again at each recalibration.
    keep_ignored: std::collections::BTreeSet<Axis>,
    /// The axes still touched at hands off's last try (H22): no rest, no noise; "touched at rest" on the results.
    pub touched_at_rest: Vec<Axis>,
}

/// No reading for this long while capturing (seconds): the window says it waits for the device (a slow open, or
/// unplugged).
pub const SILENT: f64 = 1.0;

/// Hands off's tries before it goes on with the axes still touched (H22).
pub const HANDS_OFF_TRIES: u32 = 3;

impl Flow {
    /// A device already set up (an axis calibrated or skipped): straight to its results, rebuilt from what's saved, so
    /// the user tweaks its rest zones without a new capture. The live dots run as on the results.
    pub fn reopen(device: DeviceId, axes: Vec<Axis>, saved: &DeviceCalibration, now: f64) -> Self {
        let mut f = Self::new(device, axes, true, now);
        f.reopened = true;
        f.page = Page::Results;
        f.results = Some(Results {
            axes: (f.axes.iter())
                .map(|&axis| AxisResult::saved(axis, saved.get(&axis)))
                .collect(),
        });
        f.keep_ignored = (saved.iter())
            .filter(|(_, s)| **s == AxisSetupState::Ignored)
            .map(|(&a, _)| a)
            .collect();
        f
    }

    /// `skip_slides`: straight to the capture (the results' "Capture again", a whole new capture of every axis).
    pub fn new(device: DeviceId, axes: Vec<Axis>, skip_slides: bool, now: f64) -> Self {
        let pads = pads(&axes);
        Self {
            device,
            page: if skip_slides {
                Page::Capture(Move::Rest)
            } else {
                Page::Slide(0)
            },
            started: now,
            captures: axes.iter().map(|&a| (a, Capture::default())).collect(),
            axes,
            last: BTreeMap::new(),
            seen: BTreeMap::new(),
            results: None,
            stopped: false,
            reopened: false,
            pads,
            rest: BTreeMap::new(),
            settles: BTreeMap::new(),
            passes: BTreeMap::new(),
            last_reading: now,
            again_one: None,
            touched: Vec::new(),
            round: 0,
            asking_free: false,
            keep_ignored: Default::default(),
            touched_at_rest: Vec::new(),
        }
    }

    /// No reading for [`SILENT`] while capturing: the device isn't sending (its open is slow, or it was unplugged).
    pub fn silent(&self, now: f64) -> bool {
        self.capturing() && now - self.last_reading > SILENT
    }

    /// Each frame, before the timers: hands off counts down only once readings come (with a slow open, 3-4 s with a game
    /// running, it would move on having measured nothing).
    pub fn tick(&mut self, now: f64) {
        if self.page == Page::Capture(Move::Rest) && self.rest.is_empty() {
            self.started = now;
        }
    }

    /// The axes a "Capture again" for some runs its moves for; empty for every axis (the finder's record marks it,
    /// `sidestick_core::capture_keep::ONLY`).
    pub fn only(&self) -> &[Axis] {
        if self.again_one.is_some() {
            &self.axes
        } else {
            &[]
        }
    }

    /// The device is being captured: a move or the results (their live dots) show.
    pub fn capturing(&self) -> bool {
        matches!(self.page, Page::Capture(_) | Page::Results)
    }

    /// The finder's readings since the last frame: the live dots always, the current move's capture while one runs.
    pub fn feed(&mut self, samples: &[CaptureSample], now: f64) {
        if !samples.is_empty() {
            self.last_reading = now;
        }
        for &(at, axis, v) in samples {
            self.last.insert(axis, v);
            let Page::Capture(m) = self.page else {
                continue;
            };
            let Some(c) = self.captures.get_mut(&axis) else {
                continue;
            };
            let sample: Sample = (at, v);
            let rest = self.rest.get(&axis).copied();
            let noise = rest.map_or(0.0, |(lo, hi)| (hi - lo) / 2.0);
            match m {
                Move::Rest => {
                    c.rest.push(sample);
                    let r = self.rest.entry(axis).or_insert((v, v));
                    *r = (r.0.min(v), r.1.max(v));
                }
                Move::Limits => {
                    c.limits.push(sample);
                    let s = self.seen.entry(axis).or_insert((v, v));
                    *s = (s.0.min(v), s.1.max(v));
                }
                Move::LetGo => {
                    c.let_go.push(sample);
                    (self.settles.entry(axis))
                        .or_insert_with(|| Settles::new(noise))
                        .push(sample);
                }
                Move::Slow => {
                    c.slow.push(sample);
                    if let Some(rest) = rest {
                        (self.passes.entry(axis))
                            .or_insert_with(|| RestPasses::new(rest, noise))
                            .push(v);
                    }
                }
            }
            // The range reached, shown on every move after hands off.
            if m != Move::Rest {
                let s = self.seen.entry(axis).or_insert((v, v));
                *s = (s.0.min(v), s.1.max(v));
            }
        }
    }

    /// Next on a slide or a move: the next one, or the results after the last move.
    pub fn next(&mut self, now: f64) {
        self.started = now;
        // Hands off done: its spikes left out; touched, it starts again (point 11).
        if self.page == Page::Capture(Move::Rest) && !self.end_hands_off(now) {
            return;
        }
        self.page = match self.page {
            Page::Slide(i) if i + 1 < SLIDES => Page::Slide(i + 1),
            Page::Slide(_) => Page::Capture(Move::Rest),
            Page::Capture(m) => match m.next() {
                Some(m) => Page::Capture(m),
                None => {
                    self.finish();
                    Page::Results
                }
            },
            Page::Results => Page::Results,
        };
    }

    /// Next, from the button: in "let go from each side" with no axis let go, it asks first (`asking_free`: every axis
    /// would stay where left).
    pub fn next_or_ask(&mut self, now: f64) {
        if self.page == Page::Capture(Move::LetGo) && self.nothing_let_go() {
            self.asking_free = true;
        } else {
            self.next(now);
        }
    }

    /// Back on a slide (the first one has none).
    pub fn back(&mut self) {
        if let Page::Slide(i) = self.page {
            self.page = Page::Slide(i.saturating_sub(1));
        }
    }

    /// Stop, at any moment of the capture: the results with what's there ("not measured" for the rest).
    pub fn stop(&mut self) {
        if self.page == Page::Capture(Move::Rest) {
            self.clean_rest();
        }
        self.stopped = true;
        self.finish();
        self.page = Page::Results;
    }

    /// Hands off's readings, their spikes left out by the watch's own definition, the device's axes together
    /// (DESIGN.md "Live health", point 11): each axis's capture and its rest for the next moves' live landings and
    /// passes. Returns the axes touched (spread past `TOUCHED` all the same).
    fn clean_rest(&mut self) -> Vec<Axis> {
        let rests: BTreeMap<Axis, Vec<Sample>> = (self.captures.iter())
            .map(|(&a, c)| (a, c.rest.clone()))
            .collect();
        let clean = calibration::rest_without_spikes(&rests);
        let touched = calibration::touched(&clean);
        self.rest.clear();
        for (axis, kept) in clean {
            let v = kept.iter().map(|s| s.1);
            if let (Some(lo), Some(hi)) = (v.clone().reduce(f64::min), v.reduce(f64::max)) {
                self.rest.insert(axis, (lo, hi));
            }
            if let Some(c) = self.captures.get_mut(&axis) {
                c.rest = kept;
            }
        }
        touched
    }

    /// Hands off's end: false when an axis was touched, hands off then starting again from nothing (a touch is never
    /// the rest or the noise), the axes named on its page.
    fn end_hands_off(&mut self, now: f64) -> bool {
        self.touched = self.clean_rest();
        if self.touched.is_empty() {
            return true;
        }
        // From the third try it goes on (H22: an axis that always reads touched, a sensor that wide
        // at rest or a spike of a shape we don't catch): the axes touched have no rest, their zone comes from the
        // let-gos, no noise measured.
        if self.round + 1 >= HANDS_OFF_TRIES {
            for &a in &self.touched {
                if let Some(c) = self.captures.get_mut(&a) {
                    c.rest.clear();
                }
                self.rest.remove(&a);
            }
            self.touched_at_rest = std::mem::take(&mut self.touched);
            return true;
        }
        for c in self.captures.values_mut() {
            c.rest.clear();
        }
        // Empty: the countdown waits for the next reading (`tick`).
        self.rest.clear();
        self.started = now;
        self.round += 1;
        false
    }

    /// "Capture again" on the results: the axes ticked (a few at a time, a mini-stick set up
    /// wrong), every axis when none is; the four moves for those alone, the others keeping their results.
    pub fn again(&mut self, ticked: &[Axis], now: f64) {
        let some: Vec<Axis> = (self.axes.iter())
            .copied()
            .filter(|a| ticked.contains(a))
            .collect();
        // Ignored stays ignored in the new results (H25), as the results show it now.
        let keep_ignored = (self.results.iter())
            .flat_map(|r| &r.axes)
            .filter(|a| a.ignored)
            .map(|a| a.axis)
            .collect();
        if some.is_empty() || some.len() == self.axes.len() {
            *self = Self::new(self.device, std::mem::take(&mut self.axes), true, now);
            self.keep_ignored = keep_ignored;
            return;
        }
        let (all, results, reopened) = (
            std::mem::take(&mut self.axes),
            self.results.take(),
            self.reopened,
        );
        let stopped = self.stopped;
        *self = Self::new(self.device, some, true, now);
        self.reopened = reopened;
        self.again_one = Some((all, results, stopped));
        self.keep_ignored = keep_ignored;
    }

    /// The seconds left on a timed move (None on the others, and once it's up).
    pub fn left(&self, now: f64) -> Option<f64> {
        match self.page {
            Page::Capture(m) if m.timed() => {
                let left = m.least().as_secs_f64() - (now - self.started);
                (left > 0.0).then_some(left)
            }
            _ => None,
        }
    }

    /// Next can be clicked: a move's least time is up.
    pub fn can_next(&self, now: f64) -> bool {
        match self.page {
            Page::Capture(m) => now - self.started >= m.least().as_secs_f64(),
            _ => true,
        }
    }

    /// Every axis did what the move asks (Next is the main button then).
    pub fn move_done(&self, now: f64) -> bool {
        match self.page {
            Page::Capture(m) => {
                self.can_next(now)
                    && self.axes.iter().all(|&a| self.progress(a, m).done())
                    // Let go: Next is the main button once an axis was let go and each one let go has its count;
                    // with none, Next asks first ([`Flow::next_or_ask`]).
                    && (m != Move::LetGo || !self.nothing_let_go())
            }
            _ => true,
        }
    }

    /// The seconds since the move started (the open timer).
    pub fn elapsed(&self, now: f64) -> f64 {
        (now - self.started).max(0.0)
    }

    /// What `axis` has done in move `m` so far, from its own readings only.
    pub fn progress(&self, axis: Axis, m: Move) -> Progress {
        if !self.captures.contains_key(&axis) {
            return Progress::Still;
        }
        let rest = self.rest.get(&axis).copied();
        match m {
            Move::Rest => Progress::Still,
            Move::Limits => {
                let (low, high) = self.ends_reached(axis);
                let moved = self.seen.get(&axis).is_some_and(|&(lo, hi)| hi - lo > 0.2);
                Progress::Ends { low, high, moved }
            }
            Move::LetGo => {
                let (below, above) = self.let_gos(axis);
                // Resting at an end: let go from the other side only (resting low, it's pushed up: let go from above;
                // else the slider's 3/3 never goes green).
                let mid = rest.map_or(0.0, |(lo, hi)| (lo + hi) / 2.0);
                Progress::LetGos {
                    below,
                    above,
                    need_below: mid > -0.5,
                    need_above: mid < 0.5,
                }
            }
            // Touched at rest (H22): no rest to pass around.
            Move::Slow if self.touched_at_rest.contains(&axis) => Progress::NotNeeded,
            Move::Slow => match rest {
                Some((lo, hi)) if ((lo + hi) / 2.0).abs() > 0.5 => Progress::NotNeeded,
                _ => Progress::Passes(self.passes.get(&axis).map_or(0, RestPasses::passes)),
            },
        }
    }

    /// In "to the limits": whether each end was reached (the low one, the high one).
    pub fn ends_reached(&self, axis: Axis) -> (bool, bool) {
        self.seen.get(&axis).map_or((false, false), |&(lo, hi)| {
            (lo <= -1.0 + REACHED, hi >= 1.0 - REACHED)
        })
    }

    /// In "let go from each side": no axis let go at all (each would stay where left).
    pub fn nothing_let_go(&self) -> bool {
        self.axes.iter().all(|&a| self.let_gos(a) == (0, 0))
    }

    /// The let-gos made so far: (from below, from above).
    pub fn let_gos(&self, axis: Axis) -> (usize, usize) {
        let Some(s) = self.settles.get(&axis) else {
            return (0, 0);
        };
        // Rebounds only (H10's one rule, `calibration::rebound`): a throttle pushed and left counts nothing.
        let mid = self.rest.get(&axis).map(|&(lo, hi)| (lo + hi) / 2.0);
        let pushed = (s.found().iter())
            .filter(|s| mid.map_or(s.after_push, |mid| calibration::rebound(s, mid)));
        let above = pushed.clone().filter(|s| s.from_above).count();
        (pushed.count() - above, above)
    }

    /// The capture analyzed, axis by axis; suggestions pre-applied (the user can leave each one).
    fn finish(&mut self) {
        let axes: Vec<AxisResult> = (self.axes.iter())
            .map(|&axis| {
                let findings = self.captures.get(&axis).and_then(calibration::analyze);
                let choices = findings.as_ref().map(default_choices).unwrap_or_default();
                AxisResult {
                    axis,
                    findings,
                    choices,
                    skipped: false,
                    ignored: self.keep_ignored.contains(&axis),
                    dead: self.captures.get(&axis).is_some_and(calibration::dead),
                    touched_at_rest: self.touched_at_rest.contains(&axis),
                }
            })
            .collect();
        // One axis captured again: its new result among the others' (a stop with nothing measured keeps its old one).
        if let Some((all, before, stopped)) = self.again_one.take() {
            // The device's "stopped early" as it was: this axis's stop isn't the others'.
            self.stopped = stopped;
            let mut before = before.unwrap_or(Results { axes: Vec::new() });
            for new in axes.into_iter().filter(|a| a.findings.is_some() || a.dead) {
                match before.axes.iter_mut().find(|a| a.axis == new.axis) {
                    Some(old) => *old = new,
                    None => before.axes.push(new),
                }
            }
            self.pads = pads(&all);
            self.axes = all;
            self.results = Some(before);
            return;
        }
        self.results = Some(Results { axes });
    }
}

/// The X / Y pairs drawn on a pad.
fn pads(axes: &[Axis]) -> Vec<(Axis, Axis)> {
    [(Axis::X, Axis::Y), (Axis::Rx, Axis::Ry)]
        .into_iter()
        .filter(|(a, b)| axes.contains(a) && axes.contains(b))
        .collect()
}

/// What's pre-applied: the band and the ends always, a jump when there's one, the noise filter on a noisy axis.
fn default_choices(f: &Findings) -> Choices {
    Choices {
        kind: None,
        band: None,
        jump: f.has_jump(),
        filter: f.noisy(),
        ends: true,
    }
}

/// One axis on the results.
#[derive(Debug, Clone, PartialEq)]
pub struct AxisResult {
    pub axis: Axis,
    /// None: not measured (it didn't move, or the capture stopped before).
    pub findings: Option<Findings>,
    pub choices: Choices,
    /// "Skip this axis": done as far as the setup goes, the card stays yellow.
    pub skipped: bool,
    /// "Ignore this axis" (H25): a dead sensor or an axis never used; no yellow from it. Kept through a new capture.
    pub ignored: bool,
    /// Not one reading changed during this capture's moves (H25): "a dead sensor?", never ignored for the user.
    pub dead: bool,
    /// Still touched at hands off's last try (H22): its rest zone from its let-gos, no noise measured.
    pub touched_at_rest: bool,
}

impl AxisResult {
    /// An axis as saved: calibrated (its findings rebuilt from its calibration, its band and ends kept exactly),
    /// skipped, or not calibrated yet ("not measured").
    pub fn saved(axis: Axis, state: Option<&AxisSetupState>) -> Self {
        match state {
            Some(AxisSetupState::Calibrated(c)) => {
                // Rest at the band's middle and the noise at half the filter: applied again, the filter and the band
                // come back as they are (a band at least the rest ± the filter stays put).
                let mid = (c.band().0 + c.band().1) / 2.0;
                let findings = Findings {
                    kind: c.kind(),
                    rest: (mid, mid),
                    noise: c.filter() / 2.0,
                    ends: c.ends(),
                    jump: (None, None),
                    held_center: false,
                };
                Self {
                    axis,
                    choices: Choices {
                        kind: None,
                        // A zone saved zero wide (the throttle switched to "springs to the center", applied): reopened
                        // apart, from the suggestion. A free axis's none stays none.
                        band: (c.kind() == AxisKind::Free
                            || c.band().1 - c.band().0 > f64::EPSILON)
                            .then_some(c.band()),
                        jump: false,
                        filter: c.filter() > 0.0,
                        ends: true,
                    },
                    findings: Some(findings),
                    skipped: false,
                    ignored: false,
                    dead: false,
                    touched_at_rest: false,
                }
            }
            Some(AxisSetupState::Skipped) => Self {
                axis,
                findings: None,
                choices: Choices::default(),
                skipped: true,
                ignored: false,
                dead: false,
                touched_at_rest: false,
            },
            Some(AxisSetupState::Ignored) => Self {
                axis,
                findings: None,
                choices: Choices::default(),
                skipped: false,
                ignored: true,
                dead: false,
                touched_at_rest: false,
            },
            None => Self {
                axis,
                findings: None,
                choices: Choices::default(),
                skipped: false,
                ignored: false,
                dead: false,
                touched_at_rest: false,
            },
        }
    }

    /// The kind the user sees: theirs, else our guess.
    pub fn kind(&self) -> Option<AxisKind> {
        self.findings
            .as_ref()
            .map(|f| self.choices.kind.unwrap_or(f.kind))
    }

    /// What applying gives this axis (None: not measured, nothing changes).
    pub fn calibration(&self) -> Option<AxisCalibration> {
        self.findings.as_ref().map(|f| f.suggest(&self.choices))
    }

    /// The band shown and dragged: the user's, else our suggestion for the kind shown.
    pub fn band(&self) -> Option<(f64, f64)> {
        let f = self.findings.as_ref()?;
        Some(
            self.calibration()
                .map_or_else(|| f.suggested_band(f.kind), |c| c.band()),
        )
    }

    /// A kind picked: the band follows it (the user's dragged edges were for the other kind).
    pub fn set_kind(&mut self, kind: AxisKind) {
        self.choices.kind = Some(kind);
        self.choices.band = None;
    }

    /// It has a rest zone to show and drag: any kind but a free axis without a detent.
    pub fn has_zone(&self) -> bool {
        self.calibration().is_some_and(|c| c.has_zone())
    }

    /// "Add a rest zone" on a free axis (a detent): a default zone in the travel's middle, to drag.
    pub fn add_zone(&mut self) {
        if let Some(c) = self.calibration() {
            self.choices.band = Some(calibration::detent_zone(c.ends()));
        }
    }

    /// "Remove the rest zone": a free axis back to none.
    pub fn remove_zone(&mut self) {
        self.choices.band = None;
    }

    /// Done: calibrated as it stands, skipped or ignored (a green tick, gray when ignored; else a warning sign).
    pub fn done(&self) -> bool {
        self.skipped || self.ignored || self.findings.is_some()
    }
}

/// The results: every axis of the device.
#[derive(Debug, Clone, PartialEq)]
pub struct Results {
    pub axes: Vec<AxisResult>,
}

impl Results {
    /// "Apply all suggestions": every finding applied, nothing skipped.
    pub fn apply_all(&mut self) {
        for a in &mut self.axes {
            if let Some(f) = &a.findings {
                a.choices = Choices {
                    kind: a.choices.kind,
                    band: a.choices.band,
                    jump: f.has_jump(),
                    filter: f.noisy(),
                    ends: true,
                };
                a.skipped = false;
            }
        }
    }

    /// Axes still not done (neither measured nor skipped): the Apply button says so.
    pub fn left(&self) -> usize {
        self.axes.iter().filter(|a| !a.done()).count()
    }

    /// The device's calibration once applied: measured axes calibrated, skipped and ignored ones marked, the others as
    /// they were (a "not measured" axis keeps an earlier calibration; one no longer ignored and not measured goes back
    /// to not calibrated, H25: "unticked any time").
    pub fn calibration(&self, before: &DeviceCalibration) -> DeviceCalibration {
        let mut out = before.clone();
        for a in &self.axes {
            if a.ignored {
                out.insert(a.axis, AxisSetupState::Ignored);
            } else if a.skipped {
                out.insert(a.axis, AxisSetupState::Skipped);
            } else if let Some(c) = a.calibration() {
                out.insert(a.axis, AxisSetupState::Calibrated(c));
            } else if out.get(&a.axis) == Some(&AxisSetupState::Ignored) {
                out.remove(&a.axis);
            }
        }
        out
    }
}

/// A device's two setups, never chained: its axes' calibration, its LEDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Part {
    #[default]
    Axes,
    Leds,
}

/// The doctor's "Axes to calibrate" or "LEDs to set up" (the onboarding): several devices' setup, one after the
/// other. The window asks for the next one once the last is finished; a setup closed without finishing ends the walk
/// (back to the doctor, the devices left still listed).
#[derive(Debug, Default)]
pub struct SetupTurn {
    pub part: Part,
    /// The devices asked, in order, kept once walked: the walk ends on a new one's card.
    asked: Vec<DeviceId>,
    left: std::collections::VecDeque<DeviceId>,
    total: usize,
    done: usize,
    /// Started and not ended yet: the end is said once (`next` gives `None` then).
    running: bool,
}

impl SetupTurn {
    pub fn start(&mut self, part: Part, devices: Vec<DeviceId>) {
        *self = Self {
            part,
            total: devices.len(),
            asked: devices.clone(),
            left: devices.into(),
            done: 0,
            running: true,
        };
    }

    /// A setup opened by hand (a card's "···" or its yellow line) ends the turn: nothing opens after it.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The setup shown was closed without finishing: nothing more opens, the end still said (the doctor comes back).
    pub fn stop(&mut self) {
        self.left.clear();
    }

    pub fn running(&self) -> bool {
        self.running
    }

    /// Where the walk ends: the first device asked that isn't in the profile yet and
    /// can be added (`addable`), its card's ⊕ pointed out; `None` leaves home as it is.
    pub fn ends_on(&self, addable: impl Fn(DeviceId) -> bool) -> Option<DeviceId> {
        self.asked.iter().copied().find(|&d| addable(d))
    }

    /// The next device to set up and its place ("2 of 3"), passing over the ones gone meanwhile (`here` false);
    /// `None` once they're all done: the turn is over (said once).
    pub fn next(&mut self, here: impl Fn(DeviceId) -> bool) -> Option<(DeviceId, (usize, usize))> {
        while let Some(d) = self.left.pop_front() {
            self.done += 1;
            if here(d) {
                return Some((d, (self.done, self.total)));
            }
        }
        self.running = false;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setup_turn_opens_each_device_then_ends_once() {
        let d = |n| DeviceId(uuid::Uuid::from_u128(n));
        let mut turn = SetupTurn::default();
        assert!(!turn.running());
        turn.start(Part::Axes, vec![d(1), d(2), d(3)]);
        assert_eq!(turn.next(|_| true), Some((d(1), (1, 3))));
        // Device 2 unplugged meanwhile: passed over, its place still counted.
        assert_eq!(turn.next(|x| x != d(2)), Some((d(3), (3, 3))));
        assert!(turn.running());
        assert_eq!(turn.next(|_| true), None);
        assert!(!turn.running(), "the end is said once");
        turn.start(Part::Leds, vec![d(1)]);
        assert_eq!(turn.part, Part::Leds);
        turn.clear();
        assert!(!turn.running(), "a setup opened by hand ends the turn");
    }

    #[test]
    fn the_walk_ends_on_the_first_device_asked_that_can_be_added() {
        let d = |n| DeviceId(uuid::Uuid::from_u128(n));
        let mut turn = SetupTurn::default();
        turn.start(Part::Axes, vec![d(1), d(2), d(3)]);
        while turn.next(|_| true).is_some() {}
        // 1 is in the profile already: the walk ends on 2.
        assert_eq!(turn.ends_on(|x| x != d(1)), Some(d(2)));
        assert_eq!(
            turn.ends_on(|_| false),
            None,
            "all in the profile: home as it is"
        );
    }

    #[test]
    fn a_setup_closed_without_finishing_ends_the_walk_and_the_end_is_still_said() {
        let d = |n| DeviceId(uuid::Uuid::from_u128(n));
        let mut turn = SetupTurn::default();
        turn.start(Part::Axes, vec![d(1), d(2), d(3)]);
        assert_eq!(turn.next(|_| true), Some((d(1), (1, 3))));
        turn.stop();
        assert!(turn.running(), "the doctor still comes back");
        assert_eq!(turn.next(|_| true), None, "nothing more opens");
        assert!(!turn.running());
    }

    fn device() -> DeviceId {
        DeviceId(uuid::Uuid::from_u128(7))
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// `n` readings of every axis at `v(i)`, 4 ms apart, from `t0` ms.
    fn feed(f: &mut Flow, t0: u64, n: u64, v: impl Fn(u64) -> f64) {
        let axes = f.axes.clone();
        let samples: Vec<CaptureSample> = (0..n)
            .flat_map(|i| axes.iter().map(move |&a| (ms(t0 + 4 * i), a, 0.0)))
            .map(|(t, a, _)| (t, a, v((t.as_millis() as u64 - t0) / 4)))
            .collect();
        f.feed(&samples, 0.0);
    }

    #[test]
    fn a_spike_during_hands_off_leaves_the_live_rest_alone() {
        let mut f = Flow::new(device(), vec![Axis::X], false, 0.0);
        for _ in 0..SLIDES {
            f.next(0.0);
        }
        // 500 readings at 0.001, one of them at an end (the WarBRD's Ry since its flash, H17).
        feed(&mut f, 0, 500, |i| if i == 250 { 1.0 } else { 0.001 });
        assert_eq!(
            f.rest.get(&Axis::X),
            Some(&(0.001, 1.0)),
            "raw while it runs"
        );
        f.next(7.0);
        assert_eq!(f.page, Page::Capture(Move::Limits));
        assert_eq!(
            f.rest.get(&Axis::X),
            Some(&(0.001, 0.001)),
            "the spike left out"
        );
        assert_eq!(f.captures[&Axis::X].rest.len(), 499);
        assert!(f.touched.is_empty());
    }

    #[test]
    fn a_touch_during_hands_off_starts_it_again() {
        let mut f = Flow::new(device(), vec![Axis::X, Axis::Y], false, 0.0);
        for _ in 0..SLIDES {
            f.next(0.0);
        }
        // A hand: 0.3 for 100 readings (no spike's one-reading jump).
        feed(&mut f, 0, 500, |i| {
            if (200..300).contains(&i) { 0.3 } else { 0.0 }
        });
        f.next(7.0);
        assert_eq!(f.page, Page::Capture(Move::Rest), "asked again");
        assert_eq!(f.touched, vec![Axis::X, Axis::Y]);
        assert_eq!(f.round, 1);
        assert!(
            f.captures.values().all(|c| c.rest.is_empty()),
            "nothing of the touch kept"
        );
        // The countdown waits for the next reading, then runs again.
        f.tick(8.0);
        assert!(f.left(8.0).is_some());
        feed(&mut f, 3000, 500, |_| 0.0);
        f.next(15.0);
        assert_eq!(f.page, Page::Capture(Move::Limits));
        assert!(f.touched.is_empty());
        assert_eq!(f.rest.get(&Axis::X), Some(&(0.0, 0.0)));
    }

    #[test]
    fn hands_off_goes_on_at_its_third_try() {
        // H22: X always reads touched (a sensor that wide at rest), Y is still.
        let mut f = Flow::new(device(), vec![Axis::X, Axis::Y], true, 0.0);
        let mut t = 0;
        for round in 0..HANDS_OFF_TRIES {
            f.tick(t as f64);
            let samples: Vec<CaptureSample> = (0..500u64)
                .flat_map(|i| {
                    let x = if (200..300).contains(&i) { 0.3 } else { 0.0 };
                    [(ms(t + 4 * i), Axis::X, x), (ms(t + 4 * i), Axis::Y, 0.01)]
                })
                .collect();
            f.feed(&samples, t as f64);
            t += 2000;
            f.next(t as f64);
            if round + 1 < HANDS_OFF_TRIES {
                assert_eq!(f.page, Page::Capture(Move::Rest), "try {}", round + 1);
            }
        }
        assert_eq!(f.page, Page::Capture(Move::Limits), "goes on at the third");
        assert_eq!(f.touched_at_rest, vec![Axis::X]);
        assert!(f.captures[&Axis::X].rest.is_empty(), "no rest from a touch");
        assert!(!f.rest.contains_key(&Axis::X));
        assert_eq!(
            f.rest.get(&Axis::Y),
            Some(&(0.01, 0.01)),
            "Y keeps its rest"
        );
        assert_eq!(f.progress(Axis::X, Move::Slow), Progress::NotNeeded);
        // The other moves as usual, X still jittering (±0.004, under a settle's 1 %; wider never settles without a
        // rest: H22's limit): its let-gos count without a rest, a zone comes out
        // of them, no noise filter suggested.
        let jitter = |i: u64| 0.004 * [-1.0, 1.0][i as usize % 2];
        feed(&mut f, t, 500, |i| (i as f64 / 50.0).sin() + jitter(i));
        f.next(t as f64);
        assert_eq!(f.page, Page::Capture(Move::LetGo));
        let wave = |i: u64| {
            let push = match i % 200 {
                0..40 => (i % 200) as f64 / 50.0,
                40..60 => 0.8 - 0.04 * ((i % 200) - 40) as f64,
                _ => 0.0,
            };
            let side = if (i / 200).is_multiple_of(2) {
                1.0
            } else {
                -1.0
            };
            push * side + jitter(i)
        };
        for chunk in 0..16 {
            feed(&mut f, 10_000 + chunk * 400, 100, |i| wave(chunk * 100 + i));
        }
        let (below, above) = f.let_gos(Axis::X);
        assert!(below >= 2 && above >= 2, "{below} {above}");
        f.next(30.0);
        f.next(40.0);
        let r = f.results.as_ref().unwrap();
        let x = &r.axes[0];
        assert!(x.touched_at_rest && !r.axes[1].touched_at_rest);
        let found = x.findings.as_ref().expect("measured from its let-gos");
        assert_eq!(found.kind, AxisKind::Centered);
        assert!(
            !found.noisy() && !x.choices.filter,
            "no filter without a rest"
        );
        assert!(x.has_zone());
    }

    #[test]
    fn an_ignored_axis_stays_ignored_through_every_capture() {
        // H25: a dead Z, ignored once, never yellow again at a recalibration.
        let mut f = measured();
        let rz = |f: &Flow| f.results.as_ref().unwrap().axes[2].clone();
        f.results.as_mut().unwrap().axes[2].ignored = true;
        assert!(rz(&f).done());
        let saved = f
            .results
            .as_ref()
            .unwrap()
            .calibration(&DeviceCalibration::new());
        assert_eq!(saved.get(&Axis::Rz), Some(&AxisSetupState::Ignored));
        let axes = vec![Axis::X, Axis::Y, Axis::Rz];
        assert!(calibration::fully_calibrated(&saved, &axes));
        // Reopened: ignored, done.
        let mut f = Flow::reopen(device(), axes.clone(), &saved, 0.0);
        assert!(rz(&f).ignored && rz(&f).done());
        // A partial "Capture again" of X: Rz still ignored.
        f.again(&[Axis::X], 0.0);
        feed(&mut f, 0, 500, |_| 0.0);
        f.next(7.0);
        feed(&mut f, 2000, 500, |i| (i as f64 / 50.0).sin());
        f.stop();
        assert!(rz(&f).ignored);
        // A full one: still ignored, even measured.
        f.again(&[], 0.0);
        feed(&mut f, 0, 500, |_| 0.0);
        f.next(7.0);
        feed(&mut f, 2000, 500, |i| (i as f64 / 50.0).sin());
        f.stop();
        assert!(rz(&f).ignored);
        assert_eq!(
            f.results
                .as_ref()
                .unwrap()
                .calibration(&saved)
                .get(&Axis::Rz),
            Some(&AxisSetupState::Ignored)
        );
        // Unticked with nothing measured: back to not calibrated (yellow), not ignored.
        let mut r = Flow::reopen(device(), axes.clone(), &saved, 0.0)
            .results
            .unwrap();
        r.axes[2].ignored = false;
        assert!(!r.axes[2].done());
        let after = r.calibration(&saved);
        assert_eq!(after.get(&Axis::Rz), None);
        assert!(!calibration::fully_calibrated(&after, &axes));
    }

    #[test]
    fn a_dead_axis_is_said_never_ignored() {
        let mut f = Flow::new(device(), vec![Axis::Z], true, 0.0);
        for (i, now) in [7.0, 20.0, 40.0, 60.0].into_iter().enumerate() {
            feed(&mut f, 2000 * i as u64, 500, |_| 0.25);
            f.next(now);
            f.asking_free = false;
        }
        assert_eq!(f.page, Page::Results);
        let z = &f.results.as_ref().unwrap().axes[0];
        assert!(z.dead && z.findings.is_none());
        assert!(!z.ignored && !z.done(), "the user ticks it, not us");
    }

    #[test]
    fn slides_then_the_four_moves_then_the_results() {
        let mut f = Flow::new(device(), vec![Axis::X, Axis::Y, Axis::Rz], false, 0.0);
        assert_eq!(f.pads, vec![(Axis::X, Axis::Y)]);
        assert!(!f.capturing());
        f.back();
        assert_eq!(f.page, Page::Slide(0));
        for _ in 0..SLIDES {
            f.next(0.0);
        }
        assert_eq!(f.page, Page::Capture(Move::Rest));
        assert!(f.capturing());
        assert!(!f.can_next(1.0), "hands off lasts 7 s");
        assert!(f.left(1.0).is_some_and(|l| (l - 6.0).abs() < 1e-9));
        feed(&mut f, 0, 500, |_| 0.001);
        assert!(f.can_next(7.0));
        assert_eq!(f.left(7.0), None);
        f.next(7.0);
        assert_eq!(f.page, Page::Capture(Move::Limits));
        assert!(!f.move_done(10.0), "no end reached yet");
        feed(&mut f, 2000, 500, |i| (i as f64 / 50.0).sin());
        assert_eq!(f.ends_reached(Axis::X), (true, true));
        assert!(f.move_done(10.0));
        f.next(10.0);
        f.next(20.0);
        f.next(30.0);
        assert_eq!(f.page, Page::Results);
        let r = f.results.as_ref().unwrap();
        assert!(r.axes.iter().all(|a| a.findings.is_some()), "{r:?}");
        assert_eq!(r.left(), 0);
    }

    #[test]
    fn a_stop_leaves_the_axes_without_data_not_measured() {
        let mut f = Flow::new(device(), vec![Axis::X, Axis::Slider0], true, 0.0);
        feed(&mut f, 0, 500, |_| 0.0);
        f.next(3.0);
        // Only X moved.
        let samples: Vec<CaptureSample> = (0..500u64)
            .flat_map(|i| {
                [
                    (ms(2000 + 4 * i), Axis::X, (i as f64 / 50.0).sin()),
                    (ms(2000 + 4 * i), Axis::Slider0, -1.0),
                ]
            })
            .collect();
        f.feed(&samples, 0.0);
        f.stop();
        assert!(f.stopped);
        let r = f.results.clone().unwrap();
        assert!(r.axes[0].findings.is_some());
        assert_eq!(r.axes[1].findings, None, "not measured");
        assert_eq!(r.left(), 1);
        let mut before = DeviceCalibration::new();
        before.insert(Axis::Slider0, AxisSetupState::Skipped);
        let after = r.calibration(&before);
        assert!(matches!(
            after.get(&Axis::X),
            Some(AxisSetupState::Calibrated(_))
        ));
        assert_eq!(
            after.get(&Axis::Slider0),
            Some(&AxisSetupState::Skipped),
            "kept as it was"
        );
    }

    #[test]
    fn a_skipped_axis_is_done_and_written_as_skipped() {
        let mut f = Flow::new(device(), vec![Axis::Rz], true, 0.0);
        f.stop();
        let mut r = f.results.unwrap();
        assert_eq!(r.left(), 1);
        r.axes[0].skipped = true;
        assert_eq!(r.left(), 0);
        let c = r.calibration(&DeviceCalibration::new());
        assert_eq!(c.get(&Axis::Rz), Some(&AxisSetupState::Skipped));
    }

    #[test]
    fn picking_a_kind_drops_the_dragged_band() {
        let mut f = Flow::new(device(), vec![Axis::X], true, 0.0);
        feed(&mut f, 0, 500, |_| 0.0);
        f.next(3.0);
        feed(&mut f, 2000, 500, |i| (i as f64 / 50.0).sin());
        f.stop();
        let mut r = f.results.unwrap();
        let a = &mut r.axes[0];
        a.choices.band = Some((-0.1, 0.1));
        assert_eq!(a.band(), Some((-0.1, 0.1)));
        a.set_kind(AxisKind::Free);
        assert_eq!(a.choices.band, None);
        assert_eq!(a.kind(), Some(AxisKind::Free));
    }

    #[test]
    fn a_device_set_up_reopens_on_its_saved_results() {
        let cal =
            AxisCalibration::new(AxisKind::Centered, (-0.98, 0.97), (0.01, 0.09), 0.012).unwrap();
        let mut saved = DeviceCalibration::new();
        saved.insert(Axis::X, AxisSetupState::Calibrated(cal));
        saved.insert(Axis::Y, AxisSetupState::Skipped);
        let f = Flow::reopen(device(), vec![Axis::X, Axis::Y, Axis::Rz], &saved, 0.0);
        assert!(f.reopened && f.capturing(), "the live dots run");
        assert_eq!(f.page, Page::Results);
        let r = f.results.as_ref().unwrap();
        assert_eq!(
            r.axes[0].calibration(),
            Some(cal),
            "applied again unchanged, it's the same"
        );
        assert!(r.axes[1].skipped);
        assert_eq!(r.axes[2].findings, None, "not calibrated yet");
        assert_eq!(r.calibration(&saved), saved);
        // "Capture again" from there: the full capture.
        let mut f = f;
        f.again(&[], 1.0);
        assert_eq!(f.page, Page::Capture(Move::Rest));
        assert!(!f.reopened);
    }

    #[test]
    fn hands_off_counts_down_from_the_first_reading() {
        let mut f = Flow::new(device(), vec![Axis::X], true, 0.0);
        // A slow open: nothing for 3.5 s.
        for t in [1.0, 2.0, 3.5] {
            f.tick(t);
        }
        assert!(f.silent(3.5), "the window says it waits");
        assert!(!f.can_next(3.5), "nothing measured yet");
        feed(&mut f, 3500, 10, |_| 0.0);
        f.last_reading = 3.5;
        f.tick(3.6);
        assert!(!f.silent(3.6));
        assert!(f.left(4.0).is_some_and(|l| (l - 6.5).abs() < 1e-9));
        assert!(f.can_next(10.5));
        assert!(f.silent(10.6), "unplugged: no reading for a second");
    }

    #[test]
    fn counts_kept_as_readings_come_match_the_whole_walk() {
        let mut f = Flow::new(device(), vec![Axis::X], true, 0.0);
        feed(&mut f, 0, 500, |i| 0.002 * [-1.0, 1.0][i as usize % 2]);
        f.next(3.0);
        f.next(4.0);
        assert_eq!(f.page, Page::Capture(Move::LetGo));
        // Pushed up then let go, pushed down then let go, in small chunks as frames take them.
        let wave = |i: u64| match i % 200 {
            0..40 => (i % 200) as f64 / 50.0,
            40..60 => 0.8 - 0.04 * ((i % 200) - 40) as f64,
            _ => 0.0,
        } * if (i / 200).is_multiple_of(2) { 1.0 } else { -1.0 };
        for chunk in 0..16 {
            feed(&mut f, 10_000 + chunk * 400, 100, |i| wave(chunk * 100 + i));
        }
        let c = &f.captures[&Axis::X];
        let walk = calibration::let_go_settles(&c.let_go, 0.002);
        let up = walk.iter().filter(|s| s.after_push && s.from_above).count();
        let all = walk.iter().filter(|s| s.after_push).count();
        assert!(all >= 4, "{walk:?}");
        assert_eq!(f.let_gos(Axis::X), (all - up, up));
        f.next(30.0);
        for chunk in 0..16 {
            feed(&mut f, 40_000 + chunk * 400, 100, |i| wave(chunk * 100 + i));
        }
        let c = &f.captures[&Axis::X];
        let passes = calibration::rest_passes(&c.slow, (-0.002, 0.002), 0.002);
        assert!(passes >= 4);
        assert_eq!(f.progress(Axis::X, Move::Slow), Progress::Passes(passes));
    }

    #[test]
    fn capture_again_starts_every_move_afresh() {
        let mut f = Flow::new(device(), vec![Axis::X], true, 0.0);
        feed(&mut f, 0, 10, |_| 0.3);
        f.stop();
        f.again(&[], 50.0);
        assert_eq!(f.page, Page::Capture(Move::Rest));
        assert!(f.results.is_none() && !f.stopped);
        assert_eq!(f.axes, vec![Axis::X]);
        assert!(!f.can_next(51.0));
    }

    /// Results of X, Y and Rz, from a stop after "to the limits" (each axis measured).
    fn measured() -> Flow {
        let mut f = Flow::new(device(), vec![Axis::X, Axis::Y, Axis::Rz], true, 0.0);
        feed(&mut f, 0, 500, |_| 0.0);
        f.next(7.0);
        feed(&mut f, 2000, 500, |i| (i as f64 / 50.0).sin());
        f.stop();
        f
    }

    /// The axes ticked are captured again, in the device's order; all or none ticked: every axis afresh.
    #[test]
    fn capture_again_takes_the_axes_ticked() {
        let mut f = measured();
        f.again(&[Axis::Rz, Axis::X], 50.0);
        assert_eq!(f.axes, vec![Axis::X, Axis::Rz]);
        f.stop();
        assert_eq!(f.axes, vec![Axis::X, Axis::Y, Axis::Rz]);
        f.again(&[Axis::X, Axis::Y, Axis::Rz], 60.0);
        assert!(f.results.is_none(), "all ticked: a whole new capture");
        assert_eq!(f.axes, vec![Axis::X, Axis::Y, Axis::Rz]);
    }

    /// "Capture again" with one axis ticked: the four moves for it alone, its new result among the
    /// others', which keep theirs (a dragged zone too).
    #[test]
    fn one_axis_captured_again_keeps_the_others_results() {
        let mut f = measured();
        let r = f.results.as_mut().unwrap();
        r.axes[0].choices.band = Some((-0.1, 0.1));
        r.axes[2].choices.band = Some((-0.2, 0.05));
        let before = f.results.clone().unwrap();
        f.again(&[Axis::Y], 50.0);
        assert_eq!(f.page, Page::Capture(Move::Rest));
        assert_eq!(f.axes, vec![Axis::Y], "only Y is asked to move");
        assert_eq!(f.only(), [Axis::Y], "the finder's record names it");
        assert!(f.pads.is_empty());
        feed(&mut f, 0, 500, |_| 0.5);
        f.next(57.0);
        feed(&mut f, 2000, 500, |i| (i as f64 / 50.0).sin());
        f.stop();
        assert_eq!(f.page, Page::Results);
        assert_eq!(f.axes, vec![Axis::X, Axis::Y, Axis::Rz]);
        assert!(f.only().is_empty(), "the results are every axis's");
        assert_eq!(f.pads, vec![(Axis::X, Axis::Y)]);
        let r = f.results.as_ref().unwrap();
        assert_eq!(r.axes.len(), 3);
        assert_eq!((&r.axes[0], &r.axes[2]), (&before.axes[0], &before.axes[2]));
        assert_ne!(r.axes[1], before.axes[1], "Y's result is the new capture's");
        assert_eq!(r.axes[1].axis, Axis::Y);

        // Stopped with nothing measured: Y keeps its result, and the device's "stopped early" stays as it was.
        f.stopped = false;
        let kept = f.results.clone();
        f.again(&[Axis::Y], 100.0);
        f.stop();
        assert_eq!(f.results, kept);
        assert!(!f.stopped);

        // None ticked, or every one: a full capture, nothing named.
        f.again(&[], 150.0);
        assert!(f.only().is_empty());
        f.stop();
        f.again(&[Axis::X, Axis::Y, Axis::Rz], 200.0);
        assert!(f.only().is_empty());
    }

    /// A zone saved zero wide (the throttle's bug, applied before the fix) reopens with its handles apart.
    #[test]
    fn a_zone_saved_zero_wide_reopens_apart() {
        let c = AxisCalibration::new(AxisKind::Centered, (-1.0, 1.0), (0.3, 0.3), 0.0).unwrap();
        let a = AxisResult::saved(Axis::Z, Some(&AxisSetupState::Calibrated(c)));
        let (lo, hi) = a.band().unwrap();
        assert!(hi - lo >= 0.02 - 1e-12, "{lo} {hi}");
        let free = AxisCalibration::new(AxisKind::Free, (-1.0, 1.0), (0.0, 0.0), 0.0).unwrap();
        let a = AxisResult::saved(Axis::Z, Some(&AxisSetupState::Calibrated(free)));
        assert!(!a.has_zone());
    }

    /// A free axis has no rest zone until "Add a rest zone" (a detent); a kind change resets it.
    #[test]
    fn a_free_axis_gets_a_rest_zone_only_when_added() {
        let f = measured();
        let mut a = f.results.unwrap().axes.remove(0);
        a.set_kind(AxisKind::Free);
        assert!(!a.has_zone());
        a.add_zone();
        assert!(a.has_zone());
        let (lo, hi) = a.band().unwrap();
        assert!(hi - lo > 0.1 && lo < 0.0 && hi > 0.0, "{lo} {hi}");
        assert!(a.calibration().unwrap().has_zone());
        a.remove_zone();
        assert!(!a.has_zone());
        a.add_zone();
        a.set_kind(AxisKind::Centered);
        a.set_kind(AxisKind::Free);
        assert!(!a.has_zone(), "the kind change reset it");
    }

    #[test]
    fn a_throttle_left_alone_never_holds_let_go_up() {
        // Free until a spring is seen (H10): X springs back, Z (a throttle) is pushed once and left.
        let mut f = Flow::new(device(), vec![Axis::X, Axis::Z], true, 0.0);
        feed(&mut f, 0, 500, |i| 0.002 * [-1.0, 1.0][i as usize % 2]);
        f.next(3.0);
        f.next(4.0);
        assert_eq!(f.page, Page::Capture(Move::LetGo));
        assert!(f.nothing_let_go());
        assert!(
            !f.move_done(10.0),
            "nothing let go: Next isn't the main button"
        );
        f.next_or_ask(10.0);
        assert!(f.asking_free, "Next asks first");
        assert_eq!(f.page, Page::Capture(Move::LetGo));
        f.asking_free = false;

        let wave = |i: u64| match i % 200 {
            0..40 => (i % 200) as f64 / 50.0,
            40..60 => 0.8 - 0.04 * ((i % 200) - 40) as f64,
            _ => 0.0,
        } * if (i / 200).is_multiple_of(2) { 1.0 } else { -1.0 };
        let throttle = |i: u64| (i as f64 / 50.0).min(0.6);
        for chunk in 0..16u64 {
            let samples: Vec<CaptureSample> = (0..100u64)
                .flat_map(|i| {
                    let (t, k) = (ms(10_000 + chunk * 400 + 4 * i), chunk * 100 + i);
                    [(t, Axis::X, wave(k)), (t, Axis::Z, throttle(k))]
                })
                .collect();
            f.feed(&samples, 0.0);
        }
        assert_eq!(f.let_gos(Axis::Z), (0, 0), "pushed and left: no rebound");
        let z = f.progress(Axis::Z, Move::LetGo);
        assert!(z.left_alone() && z.done(), "it never holds the move up");
        let (below, above) = f.let_gos(Axis::X);
        assert!(below >= LET_GOS && above >= LET_GOS, "{below} {above}");
        assert!(!f.nothing_let_go());
        assert!(
            f.move_done(30.0),
            "X has its let-gos: Next is the main button"
        );
        f.next_or_ask(30.0);
        assert!(!f.asking_free);
        assert_eq!(f.page, Page::Capture(Move::Slow));
    }
}
